use crate::draw::{Canvas, MAX_LOD};
use crate::state::{BANDS, NEVER, State, TICK};
use crate::theme::{self, Colors, Config, THEMES, Theme};
use cliamp_plugin::Value;

pub const FRAME: f64 = 0.05; // assumed time between two frames when the clock is no help
const MAX_GAP: f64 = 0.25; // a longer wait than this is a break, not a slow frame
const MAX_STEPS: usize = 8; // a slow frame is made up for, up to 200 ms

// In a pause cliamp renders every 50 ms while its bands fall, then every
// 1.5 s, or every 200 ms while something else is going on, like a status
// message. The jelly slows down to a stop in that time, at most this far
// per frame.
const PAUSE_GAP: f64 = 0.25;
const PAUSE_STEPS: usize = 10;
const DRAW_GAP: f64 = 0.04; // s between two draws

// cliamp gives a frame 50 ms and closes the plugin if it takes longer. Two
// draws in a row slower than SLOW drop a level of detail, a draw faster than
// SWIFT brings one back. A big panel never draws that fast, so there a level
// comes back after STEADY draws in a row that were not slow. If that level
// turns out too slow again, the next try waits twice as long, up to a minute.
const SLOW: f64 = 0.03;
const SWIFT: f64 = 0.012;
const STEADY: u32 = 40;
const MAX_STEADY: u32 = 1200;

// What the plugin asks of cliamp. The tests bring their own.
pub trait Host {
    fn now(&mut self) -> f64; // s
    fn recall(&mut self, key: &str) -> Value;
    fn remember(&mut self, key: &str, value: &str);
    fn forget(&mut self);
    fn bind(&mut self, key: &str, about: &str) -> Result<(), String>;
    fn say(&mut self, text: &str);
    fn warn(&mut self, text: &str);
}

#[derive(Clone, Copy, PartialEq)]
pub enum Status {
    Playing,
    Paused,
    Stopped,
}

pub struct Jellyfish {
    pub status: Status,
    pub s: State,
    pub canvas: Canvas,
    config: Config,
    colors: Colors,
    unread: Vec<String>, // color keys that were warned about

    // The theme key saves its pick in the store, together with the theme the
    // config named at that time. On the next start the pick wins as long as
    // the config still names the same theme, so whichever changed last
    // counts.
    theme: &'static Theme,
    cfg_theme: String,

    // Time of the last render. Other visualizers bind the same key, so it
    // only counts while the jelly is on screen. leave runs when cliamp
    // switches to another visualizer and clears it.
    shown_at: f64,

    last_at: Option<f64>,
    last_frame: Option<u64>,
    backlog: f64,
    text: Option<String>, // the last frame drawn
    text_rows: usize,
    text_cols: usize,
    dirty: bool,
    drawn_at: f64,
    slow_draws: u32,
    // Draws in a row that were not slow, how many it takes to try more
    // detail, and whether the last change of the level was such a try.
    steady_draws: u32,
    patience: u32,
    tried: bool,
}

impl Jellyfish {
    pub fn new(host: &mut impl Host, config: Config) -> Jellyfish {
        let cfg_theme = config.get("theme").unwrap_or_default().to_string();
        let mut theme = &THEMES[0];
        let saved = host.recall("theme");
        if let Some(pick) = saved.as_str().and_then(theme::known)
            && host.recall("config").as_str() == Some(&cfg_theme)
        {
            theme = pick;
        } else {
            if !saved.is_null() {
                // The config changed since. Drop the pick, or it comes back
                // when the config is set back to the old theme.
                host.forget();
            }
            match theme::find_theme(&cfg_theme) {
                Ok(found) => theme = found,
                Err(unknown) if !unknown.is_empty() => {
                    host.warn(&format!("unknown theme {unknown}, using {}", theme.name));
                }
                Err(_) => {}
            }
        }
        let mut unread = Vec::new();
        let colors = apply_theme(host, theme, &config, &mut unread);

        // theme_key = "off" leaves the key unbound. The key is the first
        // word, so a comment after it is dropped and "ctrl+]" stays whole.
        let key = config.get("theme_key").unwrap_or("ctrl+t").to_lowercase();
        let (_, key) = theme::leading(&key, theme::space);
        let (key, _) = theme::leading(key, |c| !theme::space(c));
        if !key.is_empty()
            && key != "off"
            && let Err(err) = host.bind(key, "Next theme")
        {
            host.warn(&format!("can't bind {key}: {err}"));
        }

        // pulse scales how much of the beat shows: 0 is off, 2 is double.
        let pulse = theme::conf_num(&config, "pulse", 1.0, 0.0, 2.0);
        let tentacles = theme::conf_num(&config, "tentacles", 16.0, 6.0, 24.0).floor();
        let company = theme::conf_num(&config, "company", 2.0, 0.0, 3.0).floor();
        Jellyfish {
            status: Status::Playing,
            s: State::new(tentacles as usize, company as usize),
            canvas: Canvas::new(pulse),
            config,
            colors,
            unread,
            theme,
            cfg_theme,
            shown_at: NEVER,
            last_at: None,
            last_frame: None,
            backlog: 0.0,
            text: None,
            text_rows: 0,
            text_cols: 0,
            dirty: true,
            drawn_at: 0.0,
            slow_draws: 0,
            steady_draws: 0,
            patience: STEADY,
            tried: false,
        }
    }

    fn set_theme(&mut self, host: &mut impl Host, theme: &'static Theme) {
        self.theme = theme;
        self.colors = apply_theme(host, theme, &self.config, &mut self.unread);
        self.text = None;
        host.remember("theme", theme.name);
        host.remember("config", &self.cfg_theme);
        host.say(&format!("Jellyfish: {}", theme.title));
    }

    pub fn next_theme(&mut self, host: &mut impl Host) {
        // A paused or stopped player renders every 1.5 s, so one missing
        // frame doesn't mean the jelly is gone.
        if host.now() - self.shown_at > 3.0 {
            return;
        }
        if let Some(i) = THEMES.iter().position(|one| one.name == self.theme.name) {
            self.set_theme(host, &THEMES[(i + 1) % THEMES.len()]);
        }
    }

    // cliamp plugins call jellyfish theme [name]. The shell splits
    // "Tokyo Night" into two arguments.
    pub fn theme_command(&mut self, host: &mut impl Host, args: &[&str]) -> String {
        let asked = args.join(" ");
        if let Ok(theme) = theme::find_theme(&asked) {
            self.set_theme(host, theme);
            return theme.title.to_string();
        }
        let mut lines = Vec::new();
        if !asked.chars().all(theme::space) {
            lines.push(format!("unknown theme: {asked}"));
        }
        for known in &THEMES {
            let mark = if known.name == self.theme.name {
                "* "
            } else {
                "  "
            };
            lines.push(format!("{mark}{}", known.title));
        }
        lines.join("\n")
    }

    // init keeps the level of detail: the terminal is still as fast or slow.
    pub fn init(&mut self) {
        self.s.reset();
        self.text_rows = 0;
        self.text_cols = 0;
        self.last_at = None;
        self.last_frame = None;
        self.backlog = 0.0;
        self.dirty = true;
        self.slow_draws = 0;
    }

    pub fn leave(&mut self) {
        self.shown_at = NEVER;
    }

    pub fn render(
        &mut self,
        host: &mut impl Host,
        bands: &[f64; BANDS],
        frame: u64,
        rows: usize,
        cols: usize,
    ) -> &str {
        if rows == 0 || cols == 0 {
            return "";
        }

        let now = host.now();
        self.shown_at = now;
        // The simulation needs to know how much the panel shows.
        if rows != self.text_rows || cols != self.text_cols {
            self.canvas.resize(&mut self.s, rows, cols);
            self.text = None;
            self.text_rows = rows;
            self.text_cols = cols;
        }
        let paused = self.status == Status::Paused;
        if self.status == Status::Stopped {
            self.s.playing = false;
            self.last_at = None;
            self.s.quiet = f64::INFINITY; // whatever plays next is another track
        } else if paused || self.last_frame != Some(frame) {
            // cliamp also renders between its ticks, on a key press for
            // example. The bands are only new when the frame number is. A
            // pause holds the frame number.
            // The clock of cliamp counts whole milliseconds, so two renders
            // can share one. That is no time, not a break.
            let mut dt = self.last_at.map_or(FRAME, |at| now - at);
            let mut most = MAX_STEPS;
            let mut missed = 0.0;
            if paused {
                dt = if dt > 0.0 { dt.min(PAUSE_GAP) } else { FRAME };
                most = PAUSE_STEPS;
            } else if dt < 0.0 || dt > MAX_GAP {
                // After a pause nothing was missed: the music stood still.
                if self.s.playing && dt > MAX_GAP {
                    missed = dt - FRAME;
                }
                dt = FRAME;
                self.s.playing = false;
            }
            self.last_at = Some(now);
            self.last_frame = Some(frame);
            self.backlog += dt;
            let steps = usize::min(most, ((self.backlog + 1e-6) / TICK).floor() as usize);
            self.backlog -= steps as f64 * TICK;
            if self.backlog > TICK {
                self.backlog = 0.0;
            }
            let mut moved = false;
            if paused {
                for _ in 0..steps {
                    moved |= self.s.rest();
                }
            } else if steps > 0 {
                self.s.play(bands, steps, missed);
                moved = true;
            }
            self.dirty |= moved;
        }

        // cliamp shows 20 frames a second, so drawing more often is wasted.
        if self.text.is_none() || self.dirty && now - self.drawn_at >= DRAW_GAP {
            self.text = Some(self.canvas.draw(&self.s, &self.colors));
            let took = host.now() - now;
            if took > SLOW {
                self.slow_draws += 1;
                self.steady_draws = 0;
            } else {
                self.slow_draws = 0;
                self.steady_draws += 1;
            }
            let lod = &mut self.canvas.lod;
            if self.slow_draws > 1 && *lod < MAX_LOD {
                *lod += 1;
                self.slow_draws = 0;
                if self.tried {
                    self.patience = MAX_STEADY.min(2 * self.patience);
                    self.tried = false;
                }
            } else if took < SWIFT && *lod > 1 {
                *lod -= 1;
            } else if self.steady_draws >= self.patience {
                self.steady_draws = 0;
                if *lod > 1 {
                    *lod -= 1;
                    self.tried = true;
                } else {
                    self.patience = STEADY; // full detail holds
                    self.tried = false;
                }
            }
            self.dirty = false;
            self.drawn_at = now;
        }
        self.text.as_deref().expect("drawn above")
    }
}

// apply_theme with its warnings in the log.
fn apply_theme(
    host: &mut impl Host,
    theme: &Theme,
    config: &Config,
    unread: &mut Vec<String>,
) -> Colors {
    let (colors, warnings) = theme::apply_theme(theme, config, unread);
    for warning in warnings {
        host.warn(&warning);
    }
    colors
}
