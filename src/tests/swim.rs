use super::*;
use std::f64::consts::{PI, SQRT_2};
use std::fmt::Write as _;
use std::time::Instant;
use std::{env, iter, thread};

const GOLDEN: &str = "tests/data/frames.txt";
const SILENT: [f64; BANDS] = [0.0; BANDS];

// A part of a track: its length in s, the status of the player and the gain.
type Part = (f64, Status, f64);

// fold mirrors fold_period in the plugin: the beat it should settle on for a
// true beat period in seconds. The bands can't tell a beat from half or
// double of it, so the plugin takes the one between 0.35 and 0.71 s (85-170
// BPM), or between 0.55 and 1.1 s (55-110 BPM) for calm music.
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

// How far the tentacles and arms of all jellies reach from their bell, the
// least and the most of any coordinate. NaN if any is NaN.
fn ropes(h: &Harness) -> (f64, f64) {
    let s = &h.jelly.s;
    let (mut lo, mut hi) = (0.0_f64, 0.0_f64);
    for j in iter::once(&s.hero).chain(&s.company) {
        for r in j.tentacles.iter().chain(&j.arms) {
            for i in 0..r.n {
                for v in [r.x[i] - j.x, r.y[i] - j.y, r.z[i]] {
                    if v.is_nan() {
                        return (f64::NAN, f64::NAN);
                    }
                    (lo, hi) = (lo.min(v), hi.max(v));
                }
            }
        }
    }
    (lo, hi)
}

// Golden test: one hash per scene and panel size. Run with UPDATE=1 after a
// change that is meant to alter the picture.
#[test]
fn frames() {
    let update = env::var_os("UPDATE").is_some();
    let golden = fs::read_to_string(GOLDEN).unwrap_or_default();
    let want: HashMap<&str, &str> = golden
        .lines()
        .filter_map(|line| line.split_once(": "))
        .collect();

    let sizes = [(13, 3), (40, 1), (76, 7), (140, 40)];
    let names: Vec<&str> = scenes().into_keys().collect();
    let got: Vec<(String, String)> = thread::scope(|scope| {
        let runs: Vec<_> = names
            .iter()
            .flat_map(|&name| sizes.map(|size| (name, size)))
            .map(|(name, (cols, rows))| {
                scope.spawn(move || {
                    let mut h = load(Value::Null);
                    // FNV-1a over the frames, each followed by a 0.
                    let mut sum: u64 = 0xcbf29ce484222325;
                    for s in &scenes()[name] {
                        h.status(s.status);
                        let out = h.tick(s.bands, rows, cols, TICK);
                        for byte in out.bytes().chain(iter::once(0)) {
                            sum = (sum ^ u64::from(byte)).wrapping_mul(0x100000001b3);
                        }
                    }
                    (format!("{name} {cols}x{rows}"), format!("{sum:016x}"))
                })
            })
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });

    let mut recorded = String::new();
    let mut wrong = String::new();
    for (key, hash) in got {
        writeln!(recorded, "{key}: {hash}").unwrap();
        let want = want.get(key.as_str()).copied().unwrap_or("none");
        if hash != want {
            writeln!(wrong, "{key}: hash {hash}, want {want}").unwrap();
        }
    }
    if update {
        fs::write(GOLDEN, recorded).unwrap();
    } else {
        assert!(wrong.is_empty(), "\n{wrong}");
    }
}

// With music the jelly swims up, and the camera keeps it in view.
#[test]
fn swims_up() {
    let mut h = load(Value::Null);
    for i in 0..400 {
        h.tick(music(128.0, i as f64 * TICK, 1.0), 30, 100, TICK);
    }
    let y = h.swimmer().y;
    assert!(y <= -5.0, "the jelly rose {:.2} bell radii in 20 s", -y);
    let s = &h.jelly.s;
    let (x, y) = (s.hero.x - s.cam_x, s.hero.y - s.cam_y);
    assert!(
        x.abs() <= 1.0 && y.abs() <= 0.6,
        "the jelly is {x:.2}, {y:.2} bell radii off its place on the panel"
    );
}

// It swims in curves: to both sides and towards the camera and away, and
// still stays in view.
#[test]
fn swims_in_curves() {
    let mut h = load(Value::Null);
    let (mut lean, mut tip, mut near, mut far, mut off) =
        (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    for i in 0..1200 {
        h.tick(music(128.0, i as f64 * TICK, 1.0), 40, 140, TICK);
        let s = &h.jelly.s;
        lean = lean.max(s.hero.heading.abs());
        tip = tip.max(s.hero.tip.abs());
        (near, far) = (near.max(s.hero.z), far.min(s.hero.z));
        off = off.max((s.hero.x - s.cam_x).abs());
    }
    println!("lean {lean:.2}, tip {tip:.2}, z from {far:.2} to {near:.2}, {off:.2} off the middle");
    assert!(
        lean >= 0.4 && tip >= 0.4 && near >= 0.8 && far <= -0.8,
        "the path is too straight: lean {lean:.2}, tip {tip:.2}, z from {far:.2} to {near:.2}"
    );
    assert!(
        off <= 1.2,
        "the jelly got {off:.2} bell radii off the middle"
    );
}

// Faster music, further up: it strokes more often and harder.
#[test]
fn faster_songs_swim_faster() {
    let tempos = [85.0, 110.0, 125.0, 140.0, 165.0];
    let speed: Vec<f64> = thread::scope(|scope| {
        let runs: Vec<_> = tempos
            .map(|bpm| {
                scope.spawn(move || {
                    let mut h = load(Value::Null);
                    let mut from = 0.0;
                    for i in 0..800 {
                        h.tick(music(bpm, i as f64 * TICK, 1.0), 12, 60, TICK);
                        if i == 200 {
                            from = h.swimmer().y;
                        }
                    }
                    // Up is -y.
                    (from - h.swimmer().y) / 30.0
                })
            })
            .into_iter()
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    for (k, bpm) in tempos.into_iter().enumerate() {
        println!("{bpm:.0} BPM: {:.2} bell radii/s", speed[k]);
        if k > 0 {
            assert!(
                speed[k] > speed[k - 1] * 1.05,
                "{bpm:.0} BPM swims at {:.2} bell radii/s, not faster than {:.2}",
                speed[k],
                speed[k - 1]
            );
        }
    }
}

// To fast music it strokes on every beat, but it picks a new direction no
// more often than every two seconds, or it would wag from side to side.
#[test]
fn steers_calmly() {
    let mut h = load(Value::Null);
    let mut at = Vec::new();
    let mut last = h.jelly.s.hero.aim_heading;
    for i in 0..800 {
        h.tick(music(165.0, i as f64 * TICK, 1.0), 12, 60, TICK);
        let aim = h.jelly.s.hero.aim_heading;
        if aim != last {
            at.push(h.host.clock);
            last = aim;
        }
    }
    for pair in at.windows(2) {
        assert!(
            pair[1] - pair[0] >= 2.0,
            "new directions at {:.2} and {:.2} s",
            pair[0],
            pair[1]
        );
    }
    assert!(at.len() >= 8, "only {} new directions in 40 s", at.len());
}

// Before it trusts the beat it strokes on the kicks, and it takes its time
// for each of them instead of the short squeeze of a fast beat.
#[test]
fn strokes_without_a_beat() {
    let mut h = load(Value::Null);
    let (mut last, mut checked) = (h.swimmer().stroke_at, 0);
    for i in 0..200 {
        h.tick(music(160.0, i as f64 * TICK, 1.0), 12, 60, TICK);
        let now = h.swimmer();
        if now.stroke_at != last {
            last = now.stroke_at;
            let s = &h.jelly.s;
            if s.confidence < 0.5 {
                checked += 1;
                assert!(
                    s.hero.contract >= 0.29,
                    "a stroke at {:.2} s contracts in {:.2} s, without a beat",
                    h.host.clock,
                    s.hero.contract
                );
            }
        }
    }
    assert!(checked > 0, "no stroke before the beat was found");
}

// In silence it stops swimming and sinks a little.
#[test]
fn rests_in_silence() {
    let mut h = load(Value::Null);
    for i in 0..200 {
        h.tick(music(128.0, i as f64 * TICK, 1.0), 12, 60, TICK);
    }
    for _ in 0..40 {
        h.tick(SILENT, 12, 60, TICK);
    }
    let before = h.swimmer();
    for _ in 0..200 {
        h.tick(SILENT, 12, 60, TICK);
    }
    let after = h.swimmer();
    assert!(
        after.stroke_at == before.stroke_at && after.y > before.y,
        "in silence: {after:?}, before {before:?}"
    );
}

// In silence the bell stops pulsing too. It used to pulse on at the old
// tempo for eight seconds.
#[test]
fn no_pulse_in_silence() {
    let mut h = load(Value::Null);
    for i in 0..400 {
        h.tick(music(128.0, i as f64 * TICK, 1.0), 12, 60, TICK);
    }
    for i in 0..200 {
        h.tick(SILENT, 12, 60, TICK);
        let pulse = h.jelly.s.thump;
        assert!(
            i < 20 || pulse <= 0.05,
            "a pulse of {pulse:.2}, {:.2} s into the silence",
            (i + 1) as f64 * TICK
        );
    }
}

// A drop just before the sound stops: the strokes it still owes are
// forgotten. It used to push off once more, eight seconds into the silence.
#[test]
fn drop_ends_in_silence() {
    let mut h = load(Value::Null);
    let mut bloom = 0.0_f64;
    let mut last = h.swimmer().stroke_at;
    let parts = [
        (12.0, Playing, 0.25),
        (0.3, Playing, 1.0),
        (15.0, Playing, 0.0),
    ];
    for (i, s) in run(&parts).into_iter().enumerate() {
        h.tick(s.bands, 12, 60, TICK);
        bloom = bloom.max(h.jelly.s.drop);
        let now = h.swimmer().stroke_at;
        let quiet = i as f64 * TICK - 12.3;
        assert!(
            now == last || quiet <= 1.0,
            "a stroke {quiet:.2} s into the silence"
        );
        last = now;
    }
    assert!(
        bloom >= 0.9,
        "no drop to begin with: the bloom only reached {bloom:.2}"
    );
}

// After a stop or a few seconds of silence the next track is read like the
// first one. Lo-fi after techno used to swim at twice its tempo for twenty
// seconds, until the highs of the techno had left the averages.
#[test]
fn new_track() {
    let (techno, lofi) = (recording("techno"), recording("lofi"));
    thread::scope(|scope| {
        for (secs, status) in [(4.0, Playing), (1.0, Stopped)] {
            let (techno, lofi) = (&techno, &lofi);
            scope.spawn(move || {
                let mut h = load(Value::Null);
                for i in 0..600 {
                    h.tick(techno.bands[i % techno.bands.len()], 3, 20, TICK);
                }
                h.status(status);
                for _ in 0..(secs / TICK) as usize {
                    h.tick(SILENT, 3, 20, TICK);
                }
                h.status(Playing);
                for i in 0..200 {
                    h.tick(lofi.bands[i % lofi.bands.len()], 3, 20, TICK);
                }
                let want = fold(60.0 / lofi.bpm, true);
                let now = h.swimmer();
                assert!(
                    (now.beat - want).abs() <= 0.04 * want && now.confidence >= 0.5,
                    "ten seconds into the lo-fi after {secs} s {}: beat {:.2} s, confidence {:.2}; want {want:.2} s",
                    if status == Stopped { "stopped" } else { "of silence" },
                    now.beat,
                    now.confidence
                );
            });
        }
    });
}

// A hiccup of the terminal: no frame for 0.7 s while the music plays on.
// The jelly is still on the beat afterwards. It used to stroke between the
// beats for a few seconds.
#[test]
fn keeps_the_beat_through_a_stall() {
    let mut h = load(Value::Null);
    let beat = 60.0 / 128.0;
    let mut sec = 0.0;
    while sec < 20.0 {
        h.tick(music(128.0, sec, 1.0), 12, 60, TICK);
        sec += TICK;
    }
    sec += 0.7;
    h.host.clock += 0.7;
    let mut strokes = 0;
    let mut last = h.swimmer().stroke_at;
    let end = sec + 4.0;
    while sec < end {
        h.tick(music(128.0, sec, 1.0), 12, 60, TICK);
        let now = h.swimmer().stroke_at;
        if now != last {
            last = now;
            strokes += 1;
            let off = sec % beat;
            assert!(
                off <= 0.1 || off >= beat - 0.1,
                "a stroke {:.2} s after the stall is {:.2} s off the beat",
                sec - 20.7,
                off.min(beat - off)
            );
        }
        sec += TICK;
    }
    assert!(strokes >= 6, "{strokes} strokes in the 4 s after the stall");
}

// init resets everything: afterwards the plugin behaves like a fresh one.
#[test]
fn restart() {
    let (mut used, mut fresh) = (load(Value::Null), load(Value::Null));
    for i in 0..300 {
        used.tick(music(150.0, i as f64 * TICK, 1.0), 12, 60, TICK);
    }
    used.restart();
    for i in 0..240 {
        let bands = music(128.0, i as f64 * TICK, 1.0);
        let (a, b) = (
            used.tick(bands, 12, 60, TICK),
            fresh.tick(bands, 12, 60, TICK),
        );
        assert!(
            a == b,
            "tick {i} after init: {:?}, a fresh plugin has {:?}",
            used.swimmer(),
            fresh.swimmer()
        );
    }
}

#[test]
fn pause_and_stop() {
    fn play(h: &mut Harness, secs: f64) {
        let mut i = 0.0;
        while i * TICK < secs {
            h.tick(music(128.0, h.host.clock, 1.0), 12, 60, TICK);
            i += 1.0;
        }
    }
    let mut h = load(Value::Null);
    play(&mut h, 4.0);

    // In a pause nobody strokes. The jelly slows down to a stop within a
    // second, getting slower from frame to frame, then the picture stands
    // still. cliamp holds the frame number and renders every 50 ms while
    // the bands fall, then every 1.5 s, or every 200 ms while something
    // else is going on.
    h.status(Paused);
    let before = h.swimmer();
    let mut moves = Vec::new();
    let mut y = before.y;
    for _ in 0..20 {
        h.tick(SILENT, 12, 60, TICK);
        let now = h.swimmer().y;
        moves.push((now - y).abs());
        y = now;
    }
    assert!(
        moves[0] != 0.0 && moves[moves.len() - 1] == 0.0 && moves[12] < moves[2],
        "moves in the first second of a pause: {moves:.4?}"
    );
    for every in [0.2, 1.5] {
        let still = h.tick(SILENT, 12, 60, every);
        for _ in 0..5 {
            assert!(
                h.tick(SILENT, 12, 60, every) == still,
                "the picture moves in a pause with frames every {every:.1} s"
            );
        }
    }
    let now = h.swimmer();
    assert!(now.stroke_at == before.stroke_at, "a stroke in the pause");

    // Playing again, it moves again.
    h.status(Playing);
    let paused = h.tick(music(128.0, h.host.clock, 1.0), 12, 60, TICK);
    assert!(
        h.tick(music(128.0, h.host.clock, 1.0), 12, 60, TICK) != paused,
        "the picture stands still after the pause"
    );

    // A stop holds the picture.
    h.status(Playing);
    play(&mut h, 3.0);
    h.status(Stopped);
    let still = h.tick(SILENT, 12, 60, TICK);
    for _ in 0..5 {
        assert!(
            h.tick(SILENT, 12, 60, TICK) == still,
            "the frame changes while stopped"
        );
    }
}

// Slow draws lower the level of detail, fast ones bring it back.
#[test]
fn level_of_detail() {
    let mut h = load(Value::Null);
    h.host.lag = 0.035;
    for i in 0..40 {
        let out = h.tick(music(128.0, i as f64 * TICK, 1.0), 40, 140, TICK);
        check_frame(&out, 40, 140);
    }
    let lod = h.jelly.canvas.lod;
    assert!(lod == 4, "level of detail {lod} after slow draws, want 4");
    h.host.lag = 0.0;
    for i in 0..40 {
        let out = h.tick(music(128.0, (40 + i) as f64 * TICK, 1.0), 40, 140, TICK);
        check_frame(&out, 40, 140);
    }
    let lod = h.jelly.canvas.lod;
    assert!(lod == 1, "level of detail {lod} after fast draws, want 1");
}

// A big panel never draws fast enough for the quick way back. There the
// detail comes back step by step while the draws are not slow. If full detail
// is what makes them slow, it tries that less and less often.
#[test]
fn level_of_detail_on_a_big_panel() {
    let mut h = load(Value::Null);
    h.host.lag = 0.035;
    for i in 0..10 {
        h.tick(music(128.0, i as f64 * TICK, 1.0), 3, 20, TICK);
    }
    let lod = h.jelly.canvas.lod;
    assert!(lod == 4, "level of detail {lod} after slow draws, want 4");
    h.host.lag = 0.018;
    for i in 0..200 {
        h.tick(music(128.0, (10 + i) as f64 * TICK, 1.0), 3, 20, TICK);
    }
    let lod = h.jelly.canvas.lod;
    assert!(
        lod == 1,
        "level of detail {lod} after 200 draws of 18 ms, want 1"
    );

    // Half a minute on a terminal that is only slow at full detail.
    let (mut changes, mut last) = (0, h.jelly.canvas.lod);
    for i in 0..600 {
        h.host.lag = if last == 1 { 0.035 } else { 0.02 };
        h.tick(music(128.0, (210 + i) as f64 * TICK, 1.0), 3, 20, TICK);
        let now = h.jelly.canvas.lod;
        if now != last {
            (changes, last) = (changes + 1, now);
        }
    }
    println!("{changes} changes of the level in half a minute");
    assert!(
        changes <= 10,
        "the level of detail changed {changes} times in half a minute"
    );
}

// Bands that are not numbers cliamp should ever send don't break the picture.
#[test]
fn odd_bands() {
    let mut h = load(Value::Null);
    let odd = |values: &[f64]| {
        let mut bands = SILENT;
        bands[..values.len()].copy_from_slice(values);
        bands
    };
    let odd = [
        odd(&[f64::NAN, 1.0, 0.5]),
        odd(&[f64::INFINITY, f64::NEG_INFINITY]),
        odd(&[-3.0, 7.0, 0.2]),
    ];
    for i in 0..200 {
        let mut bands = music(128.0, i as f64 * TICK, 1.0);
        if i % 10 == 5 {
            bands = odd[i / 10 % odd.len()];
        }
        check_frame(&h.tick(bands, 12, 60, TICK), 12, 60);
    }
    let v = h.swimmer();
    assert!(!v.y.is_nan() && !v.squeeze.is_nan(), "{v:?}");
}

// A drop makes the jelly bloom and push off a few times in a row.
#[test]
fn drop_blooms() {
    let mut h = load(Value::Null);
    let mut at = Vec::new();
    let mut bloom = 0.0_f64;
    let mut last = h.swimmer().stroke_at;
    for (i, s) in scenes().remove("drop").unwrap().into_iter().enumerate() {
        let sec = i as f64 * TICK;
        h.status(s.status);
        h.tick(s.bands, 12, 60, TICK);
        let now = h.swimmer().stroke_at;
        if now != last && sec > 5.9 {
            at.push(h.host.clock);
        }
        last = now;
        let drop = h.jelly.s.drop;
        assert!(
            sec >= 5.9 || drop <= 0.0,
            "bloom at {:.2} s, before the drop",
            h.host.clock
        );
        if sec > 5.9 && sec < 8.0 {
            bloom = bloom.max(drop);
        }
    }
    assert!(bloom >= 0.9, "bloom only reaches {bloom:.2}");
    assert!(
        at.len() >= 3 && at[2] - at[0] <= 1.2,
        "strokes after the drop at {at:.2?}"
    );
}

// Music that comes back after a quieter part blooms too, also when it isn't
// a jump: a chorus after a verse, the beat after a break. The bloom lasts.
#[test]
fn lift_blooms() {
    // The parts of a track, and the time in s when the music comes back.
    let cases: [(&str, &[Part], f64); 4] = [
        ("chorus", &[(30.0, Playing, 0.6), (8.0, Playing, 1.0)], 30.0),
        (
            "break",
            &[
                (10.0, Playing, 1.0),
                (3.0, Playing, 0.35),
                (8.0, Playing, 1.0),
            ],
            13.0,
        ),
        (
            "silent break",
            &[
                (10.0, Playing, 1.0),
                (2.0, Playing, 0.0),
                (8.0, Playing, 1.0),
            ],
            12.0,
        ),
        (
            "break into silence",
            &[
                (10.0, Playing, 1.0),
                (3.0, Playing, 0.35),
                (0.5, Playing, 0.0),
                (8.0, Playing, 1.0),
            ],
            13.5,
        ),
    ];
    thread::scope(|scope| {
        for (name, parts, back) in cases {
            scope.spawn(move || {
                let mut h = load(Value::Null);
                let (mut first, mut long) = (-1.0, 0.0);
                for (i, s) in run(parts).into_iter().enumerate() {
                    h.tick(s.bands, 12, 60, TICK);
                    let sec = i as f64 * TICK;
                    if h.jelly.s.drop > 0.3 {
                        if first < 0.0 {
                            first = sec;
                        }
                        long = sec - first;
                    }
                }
                assert!(
                    first >= back && first <= back + 2.0,
                    "{name}: bloom at {first:.2} s, the music came back at {back:.0} s"
                );
                assert!(long >= 2.0, "{name}: bloom lasted {long:.2} s");
            });
        }
    });
}

// On a drop the bell spins once around its axis, within two seconds, and
// then turns no further than before.
#[test]
fn drop_spins() {
    let mut h = load(Value::Null);
    let (mut most, mut end) = (0.0_f64, -1.0);
    for (i, s) in run(&[(6.0, Playing, 0.25), (6.0, Playing, 1.0)])
        .into_iter()
        .enumerate()
    {
        h.tick(s.bands, 12, 60, TICK);
        let (twirl, sec) = (h.jelly.s.hero.twirl, i as f64 * TICK);
        assert!(
            sec >= 5.9 || twirl == 0.0,
            "it spins at {sec:.2} s, before the drop"
        );
        most = most.max(twirl);
        if sec > 6.0 && twirl == 0.0 && end < 0.0 && most > 0.0 {
            end = sec;
        }
    }
    println!("turned up to {most:.2} rad, done at {end:.2} s");
    assert!(
        most >= 2.0 * PI - 0.3 && (0.0..=8.0).contains(&end),
        "turned up to {most:.2} rad, done at {end:.2} s"
    );
}

// After a drop it strokes on the beat, three full strokes in a row, not in
// between the beats.
#[test]
fn drop_strokes_on_the_beat() {
    let mut h = load(Value::Null);
    let beat = 60.0 / 128.0;
    let mut at = Vec::new();
    let mut last = h.swimmer().stroke_at;
    for (i, s) in run(&[(6.0, Playing, 0.25), (4.0, Playing, 1.0)])
        .into_iter()
        .enumerate()
    {
        h.tick(s.bands, 12, 60, TICK);
        let sec = i as f64 * TICK;
        let now = h.swimmer().stroke_at;
        if now != last {
            last = now;
            if sec > 5.9 && sec < 8.0 {
                at.push(sec);
            }
        }
    }
    println!("strokes after the drop at {at:.2?}");
    assert!(at.len() >= 3, "strokes after the drop at {at:.2?}");
    for sec in at {
        let off = sec % beat;
        assert!(
            off <= 0.1 || off >= beat - 0.1,
            "a stroke at {sec:.2} s is {:.2} s off the beat",
            off.min(beat - off)
        );
    }
}

// In a bloom the lines of the bell stand out from the glow behind them at
// least as much as outside of one: it must not turn into a patch of green.
#[test]
fn bloom_keeps_the_lines() {
    let mut h = load(Value::Null);
    let mut gap = [0.0; 2];
    let mut n = [0; 2];
    for (i, s) in run(&[(6.0, Playing, 0.25), (8.0, Playing, 1.0)])
        .into_iter()
        .enumerate()
    {
        let out = h.tick(s.bands, 40, 140, TICK);
        if i < 100 {
            continue;
        }
        let k = usize::from(h.jelly.s.drop > 0.3);
        for row in parse(&out, 40, 140, BLACK) {
            for c in row {
                if c.dots != 0 && c.bg != BLACK {
                    gap[k] += (luminance(c.fg) - luminance(c.bg)).abs();
                    n[k] += 1;
                }
            }
        }
    }
    let (outside, inside) = (gap[0] / n[0] as f64, gap[1] / n[1] as f64);
    println!("lines against the glow: {outside:.1} outside a bloom, {inside:.1} in one");
    assert!(
        n[0] >= 1000 && n[1] >= 1000 && inside >= outside,
        "lines against the glow: {outside:.1} outside a bloom ({} cells), {inside:.1} in one ({} cells)",
        n[0],
        n[1]
    );
}

// Seen from the side the rings of the bell are thin and add little glow.
// The glass must not go dark then.
#[test]
fn side_view_keeps_its_glow() {
    let glow = |tip: f64| {
        let mut h = load(Value::Null);
        let mut sum = 0.0;
        for i in 0..200 {
            let hero = &mut h.jelly.s.hero;
            (hero.tip, hero.aim_tip) = (tip, tip);
            let out = h.tick(music(100.0, i as f64 * TICK, 1.0), 40, 140, TICK);
            if i < 80 {
                continue;
            }
            for row in parse(&out, 40, 140, BLACK) {
                for c in row {
                    sum += luminance(c.bg);
                }
            }
        }
        sum
    };
    let (usual, side) = thread::scope(|scope| {
        let usual = scope.spawn(|| glow(0.0));
        let side = scope.spawn(|| glow(0.32));
        (usual.join().unwrap(), side.join().unwrap())
    });
    println!(
        "glow from the side: {:.0}% of the usual",
        100.0 * side / usual
    );
    assert!(
        side >= 0.6 * usual,
        "glow from the side is {:.0}% of the usual",
        100.0 * side / usual
    );
}

// A kick makes the bell clearly brighter.
#[test]
fn kicks_show() {
    let mut h = load(Value::Null);
    let light = |out: &str| {
        let mut sum = 0.0;
        for row in parse(out, 40, 140, BLACK) {
            for c in row {
                if c.dots != 0 {
                    sum += c.fg.iter().map(|&v| f64::from(v)).sum::<f64>();
                }
            }
        }
        sum
    };
    // The frame before each kick was found against the one after it.
    let mut frames = Vec::new();
    let mut kicks = Vec::new();
    let mut last = h.swimmer().last_kick;
    for i in 0..400 {
        frames.push(h.tick(music(100.0, i as f64 * TICK, 1.0), 40, 140, TICK));
        let kick = h.swimmer().last_kick;
        if kick != last {
            last = kick;
            if i > 100 && i < 399 {
                kicks.push(i);
            }
        }
    }
    let (mut before, mut after) = (0.0, 0.0);
    for &i in &kicks {
        (before, after) = (
            before + light(&frames[i - 1]),
            after + light(&frames[i + 1]),
        );
    }
    let k = kicks.len() as f64;
    println!(
        "{} kicks: {:.0} before, {:.0} after",
        kicks.len(),
        before / k,
        after / k
    );
    assert!(
        kicks.len() >= 20 && after >= 1.08 * before,
        "{} kicks brighten the picture from {before:.0} to {after:.0}",
        kicks.len()
    );
}

// Older cliamp ticks every 16 ms with --visualizer-60fps. The plugin should
// still draw at most once per 40 ms and find the same kicks.
#[test]
fn fast_ticks() {
    fn run(dt: f64) -> (usize, usize) {
        let mut h = load(Value::Null);
        let (mut kicks, mut draws) = (0, 0);
        let (mut last, mut last_kick) = (String::new(), 0.0);
        let mut i = 0.0;
        while i * dt < 20.0 {
            let out = h.tick(music(128.0, i * dt, 1.0), 12, 60, dt);
            if out != last {
                draws += 1;
            }
            last = out;
            let at = h.swimmer().last_kick;
            if at != last_kick && at > 0.0 {
                kicks += 1;
            }
            last_kick = at;
            i += 1.0;
        }
        (kicks, draws)
    }
    let (kicks, _) = run(TICK);
    let (fast, draws) = run(0.016);
    assert!(
        draws <= 500 + 2,
        "{draws} draws in 20 s, want at most one per 40 ms"
    );
    assert!(
        fast.abs_diff(kicks) <= 2,
        "{fast} kicks at 16 ms ticks, {kicks} at 50 ms"
    );
}

// Five minutes of music: no NaN anywhere, the tentacles stay on their jelly
// and the tempo stays locked.
#[test]
fn long_run() {
    let mut h = load(Value::Null);
    for i in 0..6000 {
        h.tick(music(128.0, i as f64 * TICK, 1.0), 3, 20, TICK);
        if i % 500 == 0 {
            let (lo, hi) = ropes(&h);
            assert!(
                lo > -5.0 && hi < 5.0,
                "tick {i}: a tentacle reaches from {lo:.2} to {hi:.2} bell radii"
            );
        }
    }
    let state = h.swimmer();
    for v in [state.beat, state.confidence, state.y, state.squeeze] {
        assert!(v.is_finite(), "{state:?}");
    }
    assert!(state.confidence == 1.0, "after five minutes: {state:?}");
    for i in 0..20 {
        let out = h.tick(music(128.0, (6000 + i) as f64 * TICK, 1.0), 3, 20, TICK);
        check_frame(&out, 3, 20);
    }
}

// cliamp gives render 50 ms. A full-screen frame should stay well below
// that, also on a big screen. Run with
// cargo test --release full_screen -- --ignored --nocapture.
#[test]
#[ignore]
fn full_screen() {
    for (cols, rows) in [(140, 40), (300, 90)] {
        let mut h = load(Value::Null);
        for i in 0..200 {
            h.tick(music(128.0, i as f64 * TICK, 1.0), rows, cols, TICK);
        }
        let start = Instant::now();
        for i in 200..400 {
            h.tick(music(128.0, i as f64 * TICK, 1.0), rows, cols, TICK);
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0 / 200.0;
        println!("{cols}x{rows}: {ms:.3} ms per frame");
    }
}
