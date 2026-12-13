use super::{TICK, check_frame, load, music};
use crate::state::BANDS;
use cliamp_plugin::{Frame, Value, json};
use std::thread;

#[test]
fn registers() {
    let meta: Value = include_str!("../../plugin.json").parse().unwrap();
    for (key, want) in [("name", "Jellyfish"), ("id", "jellyfish")] {
        assert_eq!(meta[key], want, "{key}");
    }
    assert_eq!(meta["visualizer"], true, "visualizer");
    // The crate and the manifest each name the version.
    assert_eq!(meta["version"], env!("CARGO_PKG_VERSION"), "version");
    // keymap is for the theme key. Nothing else should be requested.
    let permissions = &meta["permissions"];
    assert_eq!(
        *permissions,
        json!(["keymap"]),
        "permissions = {permissions}, want only keymap"
    );
    let commands = &meta["commands"];
    assert!(
        commands.as_array().unwrap().contains(&json!("theme")),
        "commands = {commands}, want theme among them"
    );
}

// The entry points, without a cliamp behind them: every host call fails, as
// most of them do in the diagnostic host.
#[test]
fn entry_points() {
    fn frame(number: u64, bands: &[f32]) -> Frame {
        Frame {
            rows: 10,
            cols: 80,
            number,
            bands: bands.to_vec(),
        }
    }
    fn text(out: Vec<u8>) -> String {
        String::from_utf8(out).unwrap()
    }
    // The plugin lives in its thread, so a new thread is a new instance.
    fn played(bands: Vec<f32>) -> String {
        let run = move || {
            let mut out = String::new();
            for number in 1..=40 {
                out = text(crate::draw(&frame(number, &bands)));
            }
            out
        };
        thread::spawn(run).join().unwrap()
    }

    // A frame may be the first call.
    check_frame(&text(crate::draw(&frame(1, &[0.5; BANDS]))), 10, 80);
    let init = crate::handle("vis.init", &json!({"rows": 10, "cols": 80}));
    assert_eq!(init, Ok(Value::Null), "vis.init");
    check_frame(&text(crate::draw(&frame(2, &[]))), 10, 80);

    let theme = |args: Value| crate::handle("command.theme", &args);
    assert_eq!(theme(json!(["tokyo", "night"])), Ok(json!("Tokyo Night")));
    crate::handle("key", &json!({"key": "ctrl+t"})).unwrap();
    let list = theme(json!([])).unwrap();
    let list = list.as_str().unwrap();
    assert!(list.contains("* Catppuccin"), "after the key:\n{list}");
    // Not while another visualizer is on screen.
    crate::handle("vis.destroy", &Value::Null).unwrap();
    crate::handle("key", &json!({"key": "ctrl+t"})).unwrap();
    let list = theme(json!([])).unwrap();
    let list = list.as_str().unwrap();
    assert!(list.contains("* Catppuccin"), "after leaving:\n{list}");

    let paused = crate::handle("playback.state", &json!({"status": "paused"}));
    assert_eq!(paused, Ok(Value::Null), "playback.state");
    let other = crate::handle("track.change", &json!({"title": "x"}));
    assert_eq!(other, Ok(Value::Null), "an event the plugin has no use for");

    // A band that is no number counts as silent.
    let mut bands = vec![0.6_f32; BANDS];
    bands[3] = 0.0;
    let silent = played(bands.clone());
    bands[3] = f32::NAN;
    assert!(played(bands) == silent, "a NaN band changes the frame");
}

#[test]
fn fits_panel() {
    for (cols, rows) in [
        (1, 1),
        (2, 1),
        (3, 2),
        (13, 3),
        (40, 1),
        (76, 7),
        (140, 40),
        (300, 90),
    ] {
        let mut h = load(Value::Null);
        for i in 0..60 {
            let out = h.tick(music(128.0, i as f64 * TICK, 1.0), rows, cols, TICK);
            check_frame(&out, rows, cols);
        }
    }
}
