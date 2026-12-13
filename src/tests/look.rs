// These write pictures and recordings to look at, instead of checking
// anything. Each needs its environment variable.
use super::{
    BLACK, PX, Rgb, Step, TICK, load, parse, picture, read_bands, rgb, run, save, scenes, track,
};
use crate::jelly::Status::Playing;
use cliamp_plugin::{Value, json};
use flate2::Compression;
use flate2::write::GzEncoder;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

// The themes with RGB colors and the background each is made for.
// terminal is missing because it has no RGB colors.
const THEMES: [(&str, &str); 6] = [
    ("abyss", "000000"),
    ("moon", "04060c"),
    ("tokyo-night", "1a1b26"),
    ("catppuccin", "1e1e2e"),
    ("gruvbox", "282828"),
    ("kode", "000000"),
];

// With SHOTS=dir this writes PNGs of a few frames, to check the picture
// without cliamp.
#[test]
#[ignore]
fn shots() {
    let Some(dir) = env::var_os("SHOTS").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).unwrap();
    // The scene, the size of the panel and the seconds into the scene.
    let shots: [(&str, usize, usize, &[f64]); 4] = [
        ("music", 140, 40, &[2.0, 4.2, 6.0, 8.75, 11.1, 14.0]),
        ("music", 76, 7, &[4.2, 8.75]),
        ("music", 100, 14, &[4.2, 8.75]),
        ("drop", 140, 40, &[6.2, 6.6, 7.5, 9.0]),
    ];
    for (scene, cols, rows, at) in shots {
        let mut h = load(Value::Null);
        let mut next = 0;
        for (i, s) in scenes()[scene].iter().enumerate() {
            h.status(s.status);
            let out = h.tick(s.bands, rows, cols, TICK);
            if next < at.len() && i as f64 * TICK >= at[next] {
                let name = format!("{scene}-{cols}x{rows}-{:04.1}.png", at[next]);
                let pixels = picture(&out, rows, cols, BLACK);
                save(&dir.join(&name), &pixels, cols * 2 * PX);
                println!("{name}: {:?}", h.swimmer());
                next += 1;
            }
        }
    }
}

// With THEMES=dir this writes the theme screenshots of the README.
#[test]
#[ignore]
fn gallery() {
    let Some(dir) = env::var_os("THEMES").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).unwrap();
    let (rows, cols) = (30, 90);
    for (name, back) in THEMES {
        let mut h = load(json!({"theme": name}));
        let mut out = String::new();
        for (i, s) in scenes()["music"].iter().enumerate() {
            if i as f64 * TICK > 8.6 {
                break;
            }
            out = h.tick(s.bands, rows, cols, TICK);
        }
        let pixels = picture(&out, rows, cols, rgb(back));
        save(&dir.join(format!("{name}.png")), &pixels, cols * 2 * PX);
    }
}

// A recording of a track, to play it back in a browser. frames holds three
// bytes per cell: its dots, and its foreground and background as indexes
// into fg and bg. Each frame is XORed with the one before, which packs much
// better, then it is all gzipped and in base64.
#[derive(Default)]
struct Recorded {
    name: String,
    about: String,
    cols: usize,
    rows: usize,
    count: usize,
    fg: Vec<String>,
    bg: Vec<String>,
    frames: String,
    // Per frame: 1 for a stroke, 2 kick, 4 snare, 8 hi-hat, 16 bloom.
    events: Vec<u8>,
}

impl Recorded {
    // The fields in the order they are declared.
    fn json(&self) -> String {
        let text = |s: &str| Value::from(s).to_string();
        let list = |l: &[String]| l.iter().map(|s| text(s)).collect::<Vec<_>>().join(",");
        let events: Vec<String> = self.events.iter().map(u8::to_string).collect();
        format!(
            r#"{{"name":{},"about":{},"cols":{},"rows":{},"count":{},"fg":[{}],"bg":[{}],"frames":{},"events":[{}]}}"#,
            text(&self.name),
            text(&self.about),
            self.cols,
            self.rows,
            self.count,
            list(&self.fg),
            list(&self.bg),
            text(&self.frames),
            events.join(","),
        )
    }
}

// What the events of a frame are read from: the stroke of the big jelly,
// the last kick, snare and hi-hat, and the drop.
fn hits(h: &super::Harness) -> (f64, [f64; 3], f64) {
    let s = &h.jelly.s;
    (
        s.hero.stroke_at,
        [s.kick_at, s.snare_at, s.hat_count as f64],
        s.drop,
    )
}

// With RECORD=file this plays a few tracks into the plugin and writes every
// frame. With BANDS=dir and CUTS=name@from-to,... it also records those
// parts of the band files written by the probe.
#[test]
#[ignore]
fn record() {
    let Some(file) = env::var_os("RECORD").map(PathBuf::from) else {
        return;
    };
    let (rows, cols, secs) = (34, 110, 24.0);
    struct Tune {
        name: String,
        about: String,
        steps: Vec<Step>,
        warm: usize, // steps that are played but not recorded
    }
    let tune = |name: &str, about: &str, steps| Tune {
        name: name.to_string(),
        about: about.to_string(),
        steps,
        warm: 0,
    };
    let mut tunes = vec![
        tune("lofi", "lo-fi, 75 BPM, soft drums", track("lofi", secs)),
        tune("house", "house, 128 BPM", track("house", secs)),
        tune("dnb", "drum and bass, 174 BPM", track("dnb", secs)),
        tune(
            "drop",
            "quiet, then a drop at 8 s",
            run(&[(8.0, Playing, 0.25), (16.0, Playing, 1.0)]),
        ),
        tune(
            "breaks",
            "pause, stop and silence",
            scenes().remove("breaks").unwrap(),
        ),
    ];
    let bands = env::var_os("BANDS").map(PathBuf::from);
    let cuts = env::var("CUTS").unwrap_or_default();
    for c in cuts.split(',') {
        let Some(bands) = &bands else { break };
        if c.is_empty() {
            break;
        }
        let (name, span) = c.split_once('@').unwrap_or((c, ""));
        let (a, b) = span.split_once('-').unwrap_or((span, ""));
        let from: f64 = a.parse().unwrap_or(0.0);
        let to: f64 = b.parse().unwrap_or(0.0);
        let r = read_bands(&bands.join(format!("{name}.txt")));
        // Ten seconds before the part warm the plugin up. They are played
        // but not recorded.
        let first = (((from - 10.0) / TICK) as i64).max(0) as usize;
        let end = ((to / TICK) as usize).min(r.bands.len());
        let steps = (first..end)
            .map(|i| Step {
                status: Playing,
                bands: r.bands[i],
            })
            .collect();
        let warm = (from / TICK) as usize - first;
        let about = format!("{name}, {from} to {to} s");
        tunes.push(Tune {
            name: name.to_string(),
            about,
            steps,
            warm,
        });
    }
    let mut all = Vec::new();
    for tr in tunes {
        let mut h = load(Value::Null);
        let mut rec = Recorded {
            name: tr.name.clone(),
            about: tr.about.clone(),
            cols,
            rows,
            ..Recorded::default()
        };
        let (mut fg, mut bg) = (HashMap::new(), HashMap::new());
        let index = |m: &mut HashMap<Rgb, usize>, list: &mut Vec<String>, c: Rgb| -> u8 {
            let i = *m.entry(c).or_insert_with(|| {
                list.push(format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]));
                list.len() - 1
            });
            assert!(i <= 255, "{}: more than 256 colors", tr.name);
            i as u8
        };
        let (mut raw, mut prev) = (Vec::new(), Vec::new());
        let mut last = hits(&h);
        for (i, s) in tr.steps.iter().enumerate() {
            h.status(s.status);
            let out = h.tick(s.bands, rows, cols, TICK);
            if i < tr.warm {
                last = hits(&h);
                continue;
            }
            let mut frame = Vec::new();
            for line in parse(&out, rows, cols, BLACK) {
                for c in line {
                    let f = index(&mut fg, &mut rec.fg, c.fg);
                    let b = index(&mut bg, &mut rec.bg, c.bg);
                    frame.extend([c.dots, f, b]);
                }
            }
            if prev.is_empty() {
                raw.extend_from_slice(&frame);
            } else {
                raw.extend(frame.iter().zip(&prev).map(|(a, b)| a ^ b));
            }
            prev = frame;
            let now = hits(&h);
            let mut event = 0;
            if now.0 != last.0 {
                event |= 1;
            }
            for (i, bit) in [2, 4, 8].into_iter().enumerate() {
                if now.1[i] != last.1[i] && (i != 2 || now.1[i] > last.1[i]) {
                    event |= bit;
                }
            }
            if now.2 > 0.5 {
                event |= 16;
            }
            rec.events.push(event);
            last = now;
            rec.count += 1;
        }
        let packed = gzip(&raw);
        rec.frames = base64(&packed);
        println!(
            "{}: {} frames, {} colors, {} kB",
            tr.name,
            rec.count,
            rec.fg.len() + rec.bg.len(),
            packed.len() / 1000
        );
        all.push(rec.json());
    }
    fs::write(file, format!("[{}]", all.join(","))).unwrap();
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut packer = GzEncoder::new(Vec::new(), Compression::best());
    packer.write_all(data).unwrap();
    packer.finish().unwrap()
}

fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = chunk.iter().fold(0, |n, &b| n << 8 | u32::from(b)) << (8 * (3 - chunk.len()));
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(ABC[(n >> (18 - 6 * k)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}
