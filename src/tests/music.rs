use super::{Harness, Recording, TICK, load, read_bands, recording};
use cliamp_plugin::{Value, json};
use std::env;
use std::f64::consts::SQRT_2;
use std::fs;
use std::path::PathBuf;

const WARM: f64 = 4.0; // seconds the plugin needs to learn the levels of a track

// strokes plays a recording, looped to secs, and returns when the big jelly
// pushed off, after the first warm seconds.
fn strokes(name: &str, secs: f64, warm: f64) -> Vec<f64> {
    let r = recording(name);
    let mut h = load(Value::Null);
    let mut at = Vec::new();
    let mut last = h.swimmer().stroke_at;
    for i in 0..(secs / TICK) as usize {
        h.tick(r.bands[i % r.bands.len()], 3, 20, TICK);
        let now = h.swimmer().stroke_at;
        if now != last {
            if h.host.clock >= warm {
                at.push(h.host.clock);
            }
            last = now;
        }
    }
    at
}

// fold mirrors fold_period in the plugin: the beat it should settle on for a
// true beat period in seconds. The bands can't tell a beat from half or double
// of it, so the plugin takes the one between 0.35 and 0.71 s (85-170 BPM), or
// between 0.55 and 1.1 s (55-110 BPM) for calm music.
fn fold(mut period: f64, calm: bool) -> f64 {
    let least = if calm { 0.55 } else { SQRT_2 / 4.0 };
    while period >= 2.0 * least {
        period /= 2.0;
    }
    while period < least {
        period *= 2.0;
    }
    period
}

// The times between one time and the next.
fn gaps(at: &[f64]) -> Vec<f64> {
    at.windows(2).map(|pair| pair[1] - pair[0]).collect()
}

fn median(xs: &[f64]) -> f64 {
    let mut sorted = xs.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted[sorted.len() / 2]
}

fn mean(xs: &[f64]) -> f64 {
    xs.iter().sum::<f64>() / xs.len() as f64
}

// What the plugin found last: kick, snare and the hat counter.
fn hits(h: &Harness) -> [f64; 3] {
    let s = &h.jelly.s;
    [s.kick_at, s.snare_at, s.hat_count as f64]
}

// A jelly strokes on every beat, so faster music makes it swim faster.
#[test]
fn strokes_with_the_tempo() {
    let tracks = [
        ("lofi", true),
        ("rock", false),
        ("house", false),
        ("techno", false),
        ("trap", false),
        ("dnb", false), // read at half its tempo
    ];
    let count: Vec<usize> = std::thread::scope(|scope| {
        let runs: Vec<_> = tracks
            .iter()
            .map(|&(name, calm)| {
                scope.spawn(move || {
                    let (secs, warm) = (60.0, 10.0);
                    let r = recording(name);
                    let at = strokes(name, secs, warm);
                    let mut gaps = gaps(&at);
                    assert!(
                        !gaps.is_empty(),
                        "{name}: {} strokes in {} s",
                        at.len(),
                        secs - warm
                    );
                    gaps.sort_by(f64::total_cmp);
                    let want = fold(60.0 / r.bpm, calm);
                    let median = gaps[gaps.len() / 2];
                    println!(
                        "{name}: {} strokes, median {median:.2} s, shortest {:.2} s; want {want:.2} s",
                        at.len(),
                        gaps[0]
                    );
                    assert!(
                        (median - want).abs() <= 0.06 * want,
                        "{name}: median gap between strokes {median:.2} s, want {want:.2} s"
                    );
                    assert!(gaps[0] >= 0.3, "{name}: two strokes {:.2} s apart", gaps[0]);
                    at.len()
                })
            })
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    // Each track is faster than the one before, except dnb.
    for i in 1..tracks.len() - 1 {
        let (a, b) = (count[i - 1], count[i]);
        assert!(
            b >= a,
            "{}: {b} strokes, fewer than {a} of {}",
            tracks[i].0,
            tracks[i - 1].0
        );
    }
}

// The strokes land on the beat: next to a kick or a snare of the track.
#[test]
fn strokes_on_the_beat() {
    for name in ["house", "techno", "rock"] {
        let r = recording(name);
        let at = strokes(name, 29.0, 10.0);
        let drums: Vec<f64> = [r.kicks, r.snares].concat();
        let near = at
            .iter()
            .filter(|&&s| drums.iter().any(|&k| (s - k).abs() < 0.1))
            .count();
        assert!(
            near >= at.len() * 9 / 10,
            "{name}: {near} of {} strokes next to a kick",
            at.len()
        );
    }
}

// Without drums it still swims, slowly.
#[test]
fn swims_without_drums() {
    let at = strokes("nodrums", 30.0, 5.0);
    assert!(
        (12..=30).contains(&at.len()),
        "{} strokes in 25 s of music without drums",
        at.len()
    );
}

// listen plays a recording to the plugin. It returns the times at which the
// plugin found kicks, snares and hi-hats, and the plugin after every tick.
fn listen(r: &Recording, mut each: impl FnMut(&Harness)) -> [Vec<f64>; 3] {
    let mut h = load(Value::Null);
    let mut found = [Vec::new(), Vec::new(), Vec::new()];
    let mut last = hits(&h);
    for &bands in &r.bands {
        h.tick(bands, 3, 20, TICK);
        let now = hits(&h);
        for i in 0..3 {
            // The hat counter goes down again when a hat turns out to be the
            // start of a snare.
            if now[i] != last[i] && (i != 2 || now[i] > last[i]) && h.host.clock >= WARM {
                found[i].push(h.host.clock);
            }
        }
        last = now;
        each(&h);
    }
    found
}

// matched counts the hits of a track from WARM on, and how many of them the
// plugin found. A hit counts as found if the plugin reacts within 160 ms.
fn matched(truth: &[f64], found: &[f64]) -> (usize, usize) {
    let (mut caught, mut total) = (0, 0);
    let mut used = vec![false; found.len()];
    for &at in truth {
        if at < WARM {
            continue;
        }
        total += 1;
        for (k, f) in found.iter().enumerate() {
            if !used[k] && (at - 0.03..=at + 0.16).contains(f) {
                used[k] = true;
                caught += 1;
                break;
            }
        }
    }
    (caught, total)
}

// tests/data/bands holds what the spectrum analysis of cliamp makes of
// synthetic drum tracks. The plugin has to find the drums and the tempo in
// them.
//
// 10 bands at 20 Hz can't separate everything: the body of a snare looks like
// a kick, so a lone snare also counts as kicks, and a track without a snare
// gets the odd snare from whatever else moves in the mids. Those cases have
// a share of 0, which checks nothing.
#[test]
fn hears_the_drums() {
    // The share of kicks, snares and hats that must be found; -1 = none may
    // be found. calm: nothing in the top bands, so the slow tempo range
    // applies.
    let tracks = [
        ("house", 0.95, 0.9, 0.0, false),
        ("techno", 0.95, 0.0, 0.0, false),
        ("rock", 0.95, 0.9, 0.0, false),
        ("dnb", 0.9, 0.85, 0.0, false),
        ("trap", 0.9, 0.9, 0.0, false),
        ("kick", 0.95, -1.0, -1.0, true),
        ("snare", 0.0, 0.95, -1.0, false),
        ("hats", -1.0, -1.0, 0.95, false),
        ("nodrums", -1.0, -1.0, -1.0, true),
        ("lofi", 0.75, 0.5, 0.0, true), // soft drums
    ];
    std::thread::scope(|scope| {
        for (name, kicks, snares, hats, calm) in tracks {
            scope.spawn(move || {
                let r = recording(name);
                let (mut beats, mut confidence) = (Vec::new(), Vec::new());
                let mut n = 0;
                let found = listen(&r, |h| {
                    // The tempo needs a while to settle, so skip the first
                    // quarter.
                    if 4 * n >= r.bands.len() {
                        let state = h.swimmer();
                        beats.push(state.beat);
                        confidence.push(state.confidence);
                    }
                    n += 1;
                });
                for ((drum, truth, share), found) in [
                    ("kicks", &r.kicks, kicks),
                    ("snares", &r.snares, snares),
                    ("hi-hats", &r.hats, hats),
                ]
                .into_iter()
                .zip(&found)
                {
                    let (caught, total) = matched(truth, found);
                    println!(
                        "{name}: {drum}: found {caught} of {total}, {} detections in total",
                        found.len()
                    );
                    assert!(
                        share >= 0.0 || found.is_empty(),
                        "{name}: {} {drum} detected, the track has none",
                        found.len()
                    );
                    assert!(
                        share <= 0.0 || caught as f64 >= share * total as f64,
                        "{name}: found {caught} of {total} {drum}, want {:.0}%",
                        100.0 * share
                    );
                }
                // Median beat and mean confidence over the rest.
                let (beat, want) = (median(&beats), fold(60.0 / r.bpm, calm));
                let mean = mean(&confidence);
                println!("{name}: beat {beat:.3} s, want {want:.3} s; confidence {mean:.2}");
                assert!(
                    (beat - want).abs() <= 0.04 * want && mean >= 0.75,
                    "{name}: beat {beat:.3} s, confidence {mean:.2}; want {want:.3} s and at least 0.75"
                );
            });
        }
    });
}

// The glow of the beat is high around the kicks and low in between, also
// where a kick wasn't detected. The pulse option scales how much of it is
// drawn.
#[test]
fn pulse_of_the_beat() {
    for name in ["house", "rock", "lofi"] {
        let r = recording(name);
        let mut h = load(Value::Null);
        let mut pulse = Vec::new();
        for &bands in &r.bands {
            h.tick(bands, 3, 20, TICK);
            pulse.push(h.jelly.s.thump);
        }
        // Every beat of the track from its first kick on, kick or not.
        let beat = 60.0 / r.bpm;
        let (mut on, mut off, mut beats) = (0.0, 0.0, 0);
        let mut at = r.kicks[0];
        while at < pulse.len() as f64 * TICK - beat {
            if at >= 8.0 {
                // The tempo hasn't locked before. The peak within 150 ms of
                // the beat, and the value half a beat later.
                let from = (at / TICK) as usize;
                let to = ((at + 0.15) / TICK) as usize;
                on += pulse[from..=to].iter().fold(0.0, |a: f64, &b| a.max(b));
                off += pulse[((at + beat / 2.0 + 0.1) / TICK) as usize];
                beats += 1;
            }
            at += beat;
        }
        let (on, off) = (on / beats as f64, off / beats as f64);
        println!("{name}: pulse {on:.2} on the beat, {off:.2} between two beats");
        assert!(
            on >= 0.5 && off <= 0.5 * on,
            "{name}: pulse {on:.2} on the beat and {off:.2} between two beats"
        );
    }

    // pulse = 0 has to make a visible difference.
    let r = recording("house");
    let (mut loud, mut mute) = (load(Value::Null), load(json!({"pulse": "0"})));
    let differs = r
        .bands
        .iter()
        .filter(|&&bands| loud.tick(bands, 26, 100, TICK) != mute.tick(bands, 26, 100, TICK))
        .count();
    assert!(
        differs >= r.bands.len() / 3,
        "pulse = 0 only changes {differs} of {} frames",
        r.bands.len()
    );
}

// Prints what the plugin makes of every recording in the directory BANDS,
// tests/data/bands by default: its tempo against the one of the file, and
// for each drum the hits it caught, the hits of the file and the detections
// that match none. Then how the jelly swam to it: its strokes, the drops it
// bloomed on and how fast it went, in bell radii per second. A recording of
// real music has no hit times, and its bpm may be half or double of what the
// plugin should find.
#[test]
#[ignore]
fn report() {
    let dir = env::var_os("BANDS").unwrap_or("tests/data/bands".into());
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|file| file.extension().is_some_and(|ext| ext == "txt"))
        .collect();
    files.sort();
    for file in files {
        let r = read_bands(&file);
        let (mut beats, mut confidence, mut speed) = (Vec::new(), Vec::new(), Vec::new());
        let (mut strokes, mut drops) = (Vec::new(), Vec::new());
        let (mut last_strokes, mut last_drop) = (0, f64::NEG_INFINITY);
        let found = listen(&r, |h| {
            let s = &h.jelly.s;
            let j = &s.hero;
            if j.strokes > last_strokes && h.host.clock >= WARM {
                strokes.push(h.host.clock);
            }
            if s.drop_at != last_drop {
                drops.push(h.host.clock);
            }
            (last_strokes, last_drop) = (j.strokes, s.drop_at);
            beats.push(s.beat);
            confidence.push(s.confidence);
            speed.push((j.vx * j.vx + j.vy * j.vy + j.vz * j.vz).sqrt());
        });
        let half = beats.len() / 2;
        let beat = median(&beats[half..]);
        let name = file.file_stem().unwrap().to_string_lossy();
        let bpm = if beat > 0.0 { 60.0 / beat } else { 0.0 };
        print!(
            "{name:12} {:5.1} bpm, found {bpm:5.1}, confidence {:.2}",
            r.bpm,
            mean(&confidence[half..])
        );
        for ((drum, truth), found) in [
            ("kicks", &r.kicks),
            ("snares", &r.snares),
            ("hats", &r.hats),
        ]
        .into_iter()
        .zip(&found)
        {
            let (caught, total) = matched(truth, found);
            print!(", {drum} {caught}/{total} +{}", found.len() - caught);
        }
        println!();
        let secs = r.bands.len() as f64 * TICK;
        let gap = if strokes.len() > 1 {
            median(&gaps(&strokes))
        } else {
            0.0
        };
        let drops: Vec<String> = drops.iter().map(|at| format!("{at:.0}s")).collect();
        println!(
            "{:12} strokes {:3.0} per minute (median gap {gap:.2} s), drops at {}, speed {:.2}",
            "",
            strokes.len() as f64 / (secs - WARM) * 60.0,
            if drops.is_empty() {
                "-".to_string()
            } else {
                drops.join(" ")
            },
            mean(&speed[half..])
        );
    }
}
