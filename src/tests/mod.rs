// The tests run the plugin natively against a fake of cliamp.
use crate::draw::DOT;
use crate::jelly::{Host, Jellyfish, Status};
use crate::state::BANDS;
use crate::theme::Config;
use Status::{Paused, Playing, Stopped};
use cliamp_plugin::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;

mod look;
mod music;
mod plugin;
mod swim;
mod theme;

pub const TICK: f64 = 0.05; // seconds per cliamp tick

// Fake is a fake cliamp.
#[derive(Default)]
pub struct Fake {
    pub clock: f64, // s
    // What the clock moves on every look at it, to make a render slow. 0 in
    // most tests, so it only moves when the test moves it.
    pub lag: f64,
    pub store: HashMap<String, Value>, // survives a restart
    pub said: Vec<String>,             // status messages
    pub warned: Vec<String>,           // warnings in the log
    pub keys: HashMap<String, String>, // bound keys and their descriptions
    pub taken: Vec<String>,            // keys cliamp reserves for itself
}

impl Host for Fake {
    fn now(&mut self) -> f64 {
        self.clock += self.lag;
        self.clock
    }

    fn recall(&mut self, key: &str) -> Value {
        self.store.get(key).cloned().unwrap_or(Value::Null)
    }

    fn remember(&mut self, key: &str, value: &str) {
        self.store.insert(key.to_string(), json!(value));
    }

    fn forget(&mut self) {
        self.store.clear();
    }

    // Like cliamp it lowercases the key and refuses reserved ones.
    fn bind(&mut self, key: &str, about: &str) -> Result<(), String> {
        let key = key.trim().to_lowercase();
        if self.taken.contains(&key) {
            return Err(format!("key reserved by cliamp: {key}"));
        }
        self.keys.insert(key, about.to_string());
        Ok(())
    }

    fn say(&mut self, text: &str) {
        self.said.push(text.to_string());
    }

    fn warn(&mut self, text: &str) {
        self.warned.push(text.to_string());
    }
}

// Harness is the plugin loaded into a fake cliamp.
pub struct Harness {
    pub host: Fake,
    pub jelly: Jellyfish,
    pub frame: u64,
}

// load starts the plugin with an empty store. config is its section of
// config.toml, as a JSON object of strings, or null.
pub fn load(config: Value) -> Harness {
    start(config, HashMap::new(), &[])
}

// start loads the plugin the way cliamp does on startup. store is what
// earlier runs left behind, taken are the keys cliamp reserves for itself.
pub fn start(config: Value, store: HashMap<String, Value>, taken: &[&str]) -> Harness {
    let mut host = Fake {
        store,
        taken: taken.iter().map(|key| key.to_string()).collect(),
        ..Fake::default()
    };
    let jelly = Jellyfish::new(&mut host, Config::from(config));
    Harness {
        host,
        jelly,
        frame: 0,
    }
}

// What the tests read of the big jelly and the music.
#[derive(Clone, Copy, Debug)]
pub struct Swimmer {
    pub last_kick: f64,
    pub beat: f64,
    pub confidence: f64,
    pub stroke_at: f64,
    pub y: f64,
    pub squeeze: f64,
}

impl Harness {
    pub fn draw(&mut self, bands: [f64; BANDS], rows: usize, cols: usize) -> String {
        self.jelly
            .render(&mut self.host, &bands, self.frame, rows, cols)
            .to_string()
    }

    // tick advances the clock by dt and renders. Like in cliamp, the frame
    // number goes up unless playback is paused.
    pub fn tick(&mut self, bands: [f64; BANDS], rows: usize, cols: usize, dt: f64) -> String {
        self.host.clock += dt;
        if self.jelly.status != Paused {
            self.frame += 1;
        }
        self.draw(bands, rows, cols)
    }

    pub fn status(&mut self, status: Status) {
        self.jelly.status = status;
    }

    // press triggers a key. Like cliamp it only delivers the keys the plugin
    // bound.
    pub fn press(&mut self, key: &str) {
        let bound = &self.host.keys;
        assert!(
            bound.contains_key(key),
            "key {key:?} is not bound; bound: {bound:?}"
        );
        self.jelly.next_theme(&mut self.host);
    }

    // call runs a command of the plugin, like `cliamp plugins call`.
    pub fn call(&mut self, name: &str, args: &[&str]) -> String {
        assert!(name == "theme", "no command {name:?}");
        self.jelly.theme_command(&mut self.host, args)
    }

    // restart calls init, as cliamp does when the visualizer is selected
    // again.
    pub fn restart(&mut self) {
        self.jelly.init();
    }

    // leave is what cliamp does when it switches to another visualizer.
    pub fn leave(&mut self) {
        self.jelly.leave();
    }

    pub fn swimmer(&self) -> Swimmer {
        let s = &self.jelly.s;
        Swimmer {
            last_kick: s.kick_at,
            beat: s.beat,
            confidence: s.confidence,
            stroke_at: s.hero.stroke_at,
            y: s.hero.y,
            squeeze: s.hero.c,
        }
    }
}

// music fakes the bands of a track at time sec: a kick on every beat, a
// snare on every other one, hats on the off-eighths. gain scales all of it.
//
// It sticks to libm, like the plugin: the golden frames depend on these
// numbers, and the float methods of std differ from one platform to the
// next.
pub fn music(bpm: f64, sec: f64, gain: f64) -> [f64; BANDS] {
    let beat = 60.0 / bpm;
    let since = |period: f64, offset: f64| libm::fmod(sec - offset + 100.0 * period, period);
    let kick = libm::exp(-since(beat, 0.0) / 0.08);
    let snare = libm::exp(-since(2.0 * beat, beat) / 0.06);
    let hat = libm::exp(-since(beat / 2.0, beat / 4.0) / 0.03);
    let swing = 0.85 + 0.15 * libm::sin(sec * 0.3);
    let tilt = 0.5 + 0.5 * libm::sin(sec * 0.11);
    let mut bands = [0.0; BANDS];
    for (i, band) in bands.iter_mut().enumerate() {
        let level = match i {
            0..3 => 0.3 + 0.55 * kick,
            3..6 => 0.25 + 0.5 * snare,
            _ => 0.15 + 0.2 * tilt + 0.45 * hat,
        };
        *band = f64::min(1.0, level * swing * gain);
    }
    bands
}

pub struct Step {
    pub status: Status,
    pub bands: [f64; BANDS],
}

// run turns the parts of a track into one step per cliamp tick. A part is
// its length in seconds, the status of the player and the gain of the music.
pub fn run(parts: &[(f64, Status, f64)]) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut sec = 0.0;
    for &(secs, status, gain) in parts {
        let end = sec + secs;
        while sec < end - 1e-9 {
            let mut bands = [0.0; BANDS];
            if status == Playing {
                bands = music(128.0, sec, gain);
            }
            steps.push(Step { status, bands });
            sec += TICK;
        }
    }
    steps
}

// scenes are short runs that together show every effect.
pub fn scenes() -> BTreeMap<&'static str, Vec<Step>> {
    BTreeMap::from([
        ("silence", run(&[(1.0, Playing, 0.0)])),
        ("music", run(&[(15.0, Playing, 1.0)])),
        ("drop", run(&[(6.0, Playing, 0.25), (6.0, Playing, 1.0)])),
        (
            "breaks",
            run(&[
                (5.0, Playing, 1.0),
                (1.5, Paused, 0.0),
                (3.0, Playing, 1.0),
                (1.0, Stopped, 0.0),
                (3.0, Playing, 1.0),
                (1.5, Playing, 0.0),
                (2.0, Playing, 1.0),
            ]),
        ),
    ])
}

// A track from tests/data/bands: the bands cliamp produced for each tick,
// and the times of its drum hits in seconds.
#[derive(Default)]
pub struct Recording {
    pub bpm: f64,
    pub kicks: Vec<f64>,
    pub snares: Vec<f64>,
    pub hats: Vec<f64>,
    pub bands: Vec<[f64; BANDS]>,
}

pub fn read_bands(path: &Path) -> Recording {
    let mut r = Recording::default();
    for line in fs::read_to_string(path).unwrap().lines() {
        let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
        let times = || -> Vec<f64> {
            let fields = rest.split_whitespace();
            fields.map(|field| field.parse().unwrap()).collect()
        };
        match key {
            _ if line.starts_with('#') => {}
            "bpm" => r.bpm = times()[0],
            "kicks" => r.kicks = times(),
            "snares" => r.snares = times(),
            "hats" => r.hats = times(),
            _ => {
                let mut bands = [0.0; BANDS];
                for (i, band) in bands.iter_mut().enumerate() {
                    let v = u16::from_str_radix(&line[3 * i..3 * i + 3], 16).unwrap();
                    *band = f64::from(v) / 4095.0;
                }
                r.bands.push(bands);
            }
        }
    }
    r
}

pub fn recording(name: &str) -> Recording {
    read_bands(&Path::new("tests/data/bands").join(format!("{name}.txt")))
}

// track replays a recording, looped to secs.
pub fn track(name: &str, secs: f64) -> Vec<Step> {
    let r = recording(name);
    (0..(secs / TICK) as usize)
        .map(|i| Step {
            status: Playing,
            bands: r.bands[i % r.bands.len()],
        })
        .collect()
}

// plain returns a frame without its color codes.
pub fn plain(out: &str) -> String {
    let mut text = String::new();
    let mut rest = out;
    while let Some((before, after)) = rest.split_once("\x1b[") {
        text.push_str(before);
        let code = after.trim_start_matches(|c: char| c.is_ascii_digit() || c == ';');
        rest = match code.strip_prefix('m') {
            Some(behind) => behind,
            None => {
                text.push('\x1b');
                after
            }
        };
    }
    text + rest
}

// check_frame fails unless out is rows lines of cols Braille cells with
// nothing but color codes in between.
pub fn check_frame(out: &str, rows: usize, cols: usize) {
    let text = plain(out);
    let lines: Vec<&str> = text.split('\n').collect();
    assert!(lines.len() == rows, "{} lines, want {rows}", lines.len());
    for line in lines {
        let cells = line.chars().count();
        assert!(cells == cols, "line has {cells} cells, want {cols}");
        for cell in line.chars() {
            assert!(
                ('\u{2800}'..='\u{28FF}').contains(&cell),
                "{cell:?} in the frame, want only Braille"
            );
        }
    }
}

pub type Rgb = [u8; 3];

// One character of a frame as a terminal shows it.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Cell {
    pub dots: u8,
    pub fg: Rgb,
    pub bg: Rgb,
}

// The 16 terminal colors used for the pictures: Tokyo Night.
pub const PALETTE: [Rgb; 16] = [
    [0x15, 0x16, 0x1e],
    [0xf7, 0x76, 0x8e],
    [0x9e, 0xce, 0x6a],
    [0xe0, 0xaf, 0x68],
    [0x7a, 0xa2, 0xf7],
    [0xbb, 0x9a, 0xf7],
    [0x7d, 0xcf, 0xff],
    [0xa9, 0xb1, 0xd6],
    [0x41, 0x48, 0x68],
    [0xff, 0x89, 0x9d],
    [0xb9, 0xf2, 0x7c],
    [0xff, 0x9e, 0x64],
    [0x8d, 0xb0, 0xff],
    [0xc7, 0xa9, 0xff],
    [0xa4, 0xda, 0xff],
    [0xc0, 0xca, 0xf5],
];

// The terminal background of the default theme.
pub const BLACK: Rgb = [0, 0, 0];

// The brightness of c as the eye sees it (Rec. 709).
pub fn luminance(c: Rgb) -> f64 {
    0.2126 * f64::from(c[0]) + 0.7152 * f64::from(c[1]) + 0.0722 * f64::from(c[2])
}

pub fn rgb(hex: &str) -> Rgb {
    let n = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap();
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}

// parse reads a frame the way a terminal would. Faint is drawn halfway to
// the background.
pub fn parse(out: &str, rows: usize, cols: usize, ground: Rgb) -> Vec<Vec<Cell>> {
    const TEXT: Rgb = [0xc0, 0xca, 0xf5];
    let mut grid = vec![vec![Cell::default(); cols]; rows];
    let (mut fg, mut bg, mut faint) = (TEXT, ground, false);
    let (mut x, mut y) = (0, 0);
    let mut rest = out;
    while let Some(cell) = rest.chars().next() {
        if let Some(code) = rest.strip_prefix("\x1b[") {
            let (args, behind) = code.split_once('m').unwrap();
            rest = behind;
            let args: Vec<usize> = args
                .split(';')
                .map(|field| field.parse().unwrap_or(0))
                .collect();
            let mut i = 0;
            while i < args.len() {
                match args[i] {
                    0 => (fg, bg, faint) = (TEXT, ground, false),
                    1 | 22 => faint = false,
                    2 => faint = true,
                    49 => bg = ground,
                    n @ 30..=37 => fg = PALETTE[n - 30],
                    n @ 90..=97 => fg = PALETTE[n - 82],
                    n @ (38 | 48) if args[i + 1] == 2 => {
                        let c = [args[i + 2] as u8, args[i + 3] as u8, args[i + 4] as u8];
                        if n == 38 {
                            fg = c;
                        } else {
                            bg = c;
                        }
                        i += 4;
                    }
                    38 | 48 => i += 2, // 256-color index: not in the palette, ignored
                    _ => {}
                }
                i += 1;
            }
            continue;
        }
        rest = &rest[cell.len_utf8()..];
        if cell == '\n' {
            (x, y) = (0, y + 1);
            continue;
        }
        let mut ink = fg;
        if faint {
            ink = std::array::from_fn(|i| ((u16::from(fg[i]) + u16::from(bg[i])) / 2) as u8);
        }
        if y < rows && x < cols {
            grid[y][x] = Cell {
                dots: (cell as u32 - 0x2800) as u8,
                fg: ink,
                bg,
            };
        }
        x += 1;
    }
    grid
}

const PX: usize = 4; // pixels per Braille dot

// picture renders a frame as rows of RGB pixels, 4 per Braille dot.
pub fn picture(out: &str, rows: usize, cols: usize, ground: Rgb) -> Vec<u8> {
    let width = cols * 2 * PX;
    let mut img = vec![0; width * rows * 4 * PX * 3];
    let mut set = |x: usize, y: usize, c: Rgb| {
        img[(y * width + x) * 3..][..3].copy_from_slice(&c);
    };
    for (y, line) in parse(out, rows, cols, ground).into_iter().enumerate() {
        for (x, c) in line.into_iter().enumerate() {
            for i in 0..8 * PX * PX {
                set(x * 2 * PX + i % (2 * PX), y * 4 * PX + i / (2 * PX), c.bg);
            }
            for (k, bit) in DOT.into_iter().enumerate() {
                if c.dots & bit != 0 {
                    for i in 0..(PX - 1) * (PX - 1) {
                        let (px, py) = (i % (PX - 1), i / (PX - 1));
                        set((x * 2 + k % 2) * PX + px, (y * 4 + k / 2) * PX + py, c.fg);
                    }
                }
            }
        }
    }
    img
}

// save writes the pixels of a picture as a PNG.
pub fn save(file: &Path, pixels: &[u8], width: usize) {
    let height = pixels.len() / 3 / width;
    let out = BufWriter::new(File::create(file).unwrap());
    let mut encoder = png::Encoder::new(out, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(pixels).unwrap();
    writer.finish().unwrap();
}
