use super::*;

// THEMES mirrors THEMES in the plugin, in the order the theme key cycles
// through: name, title, top, rim, core, tentacle, small, hot, drop and back.
// terminal is missing because it has no RGB colors.
const THEMES: [[&str; 10]; 6] = [
    [
        "abyss", "Abyss", "5ad8ff", "9a6bff", "ff5fa8", "c4f4ff", "ff7a6e", "f4fdff", "6dffc8",
        "000000",
    ],
    [
        "moon", "Moon", "d4ecff", "8fa8ff", "d39cff", "eef6ff", "8fd8ff", "ffffff", "8affd9",
        "04060c",
    ],
    [
        "tokyo-night",
        "Tokyo Night",
        "7dcfff",
        "7aa2f7",
        "f7768e",
        "c0caf5",
        "e0af68",
        "ffffff",
        "9ece6a",
        "1a1b26",
    ],
    [
        "catppuccin",
        "Catppuccin",
        "89dceb",
        "b4befe",
        "f5c2e7",
        "cdd6f4",
        "fab387",
        "f9e2af",
        "a6e3a1",
        "1e1e2e",
    ],
    [
        "gruvbox", "Gruvbox", "83a598", "d3869b", "fb4934", "ebdbb2", "fe8019", "fbf1c7", "b8bb26",
        "282828",
    ],
    [
        "kode", "Kode", "58c6a2", "9375ee", "ee75d2", "c8f5e6", "deee75", "ffffff", "deee75",
        "000000",
    ],
];

// glowing tells whether out has a background color, the glow behind the
// bell.
fn glowing(out: &str) -> bool {
    out.split("\x1b[48;2;").skip(1).any(|rest| {
        let code = rest.trim_start_matches(|c: char| c.is_ascii_digit() || c == ';');
        code.len() < rest.len() && code.starts_with('m')
    })
}

// warm_up plays three seconds of music.
fn warm_up(h: &mut Harness) {
    for i in 0..60 {
        h.tick(music(128.0, i as f64 * TICK, 1.0), 12, 60, TICK);
    }
}

// next_frame returns the frame of the tick after warm_up.
fn next_frame(h: &mut Harness) -> String {
    h.tick(music(128.0, 3.0, 1.0), 12, 60, TICK)
}

// frame returns the frame after three seconds of music with a config.
fn frame(config: Value) -> String {
    let mut h = load(config);
    warm_up(&mut h);
    next_frame(&mut h)
}

// A theme looks exactly like its colors set one by one, and is found under
// every spelling of its name.
#[test]
fn themes() {
    for [name, _, top, rim, core, tentacle, small, hot, drop, back] in THEMES {
        let want = frame(json!({
            "top": format!("#{top}"), "rim": format!("#{rim}"), "core": format!("#{core}"),
            "tentacle": format!("#{tentacle}"), "small": format!("#{small}"),
            "hot": format!("#{hot}"), "drop": format!("#{drop}"), "back": format!("#{back}"),
        }));
        assert!(
            frame(json!({"theme": name})) == want,
            "theme {name:?} does not match its colors"
        );
        assert!(glowing(&want), "{name}: no glow behind the bell");
        check_frame(&want, 12, 60);
    }

    let tokyo = frame(json!({"theme": "tokyo-night"}));
    for name in [
        "Tokyo Night",
        "tokyonight",
        "TOKYO_NIGHT",
        " tokyo night  # the blue one",
        "tokyo-night-storm",
    ] {
        assert!(
            frame(json!({"theme": name})) == tokyo,
            "theme {name:?} should be tokyo-night"
        );
    }
    let plain = frame(Value::Null);
    assert!(
        frame(json!({"theme": "abyss"})) == plain,
        "the default theme should be abyss"
    );
    for name in ["no such theme", "", "#58c6a2", "tokyo", "7\x1b[2J"] {
        assert!(
            frame(json!({"theme": name})) == plain,
            "theme {name:?} should fall back to the default"
        );
    }
    assert!(tokyo != plain, "tokyo-night looks like the default theme");

    // A color in the config overrides the one of the theme.
    assert!(
        frame(json!({"theme": "tokyo-night", "top": "#102030"})) != tokyo,
        "top in the config does not override the theme"
    );

    // terminal uses palette colors and has no glow.
    let term = frame(json!({"theme": "terminal"}));
    assert!(
        term.contains("\x1b[22;36m") && !glowing(&term) && !term.contains("38;2;"),
        "the terminal theme does not use palette colors only"
    );

    // An unknown name is logged, an empty one is not.
    let warned = load(json!({"theme": "No Such Theme"})).host.warned;
    assert!(
        warned.len() == 1 && warned[0].contains("nosuchtheme"),
        "warnings for an unknown theme: {warned:?}"
    );
    let warned = load(Value::Null).host.warned;
    assert!(warned.is_empty(), "warnings without a config: {warned:?}");
}

#[test]
fn config() {
    // The config, what the frame has and whether it glows.
    for (name, config, has, glow) in [
        ("defaults", Value::Null, "\x1b[22;38;2;", true),
        ("no glow", json!({"glow": "off"}), "\x1b[22;38;2;", false),
        (
            "no glow, spelled Off",
            json!({"glow": "Off"}),
            "\x1b[22;38;2;",
            false,
        ),
        ("glow color", json!({"glow": "#ff0000"}), "\x1b[48;2;", true),
        ("palette glow", json!({"glow": "4"}), "\x1b[22;38;2;", false),
        // The glow takes the rim color, and a palette color has no shades.
        (
            "palette rim",
            json!({"top": "6", "rim": "6"}),
            "\x1b[22;36m",
            false,
        ),
        (
            "palette rim, glow color",
            json!({"rim": "6", "glow": "#3050ff"}),
            "\x1b[22;",
            true,
        ),
        (
            "comment after the value",
            json!({"top": "244  # gray", "pulse": "2 # double"}),
            "38;5;244m",
            true,
        ),
        (
            "junk",
            json!({
                "top": "abc", "rim": "#12", "core": "-5", "hot": "", "back": "7",
                "glow": "on", "tentacles": "many", "company": "-1", "pulse": "loud",
            }),
            "\x1b[22;38;2;",
            true,
        ),
        (
            "too big",
            json!({"top": "70000", "pulse": "99999999999", "tentacles": "1000", "company": "50"}),
            "38;5;255m",
            true,
        ),
        (
            "escape codes",
            json!({"top": "7\x1b]0;x\x07", "rim": "#ffffff\x1b[2J"}),
            "\x1b[22;",
            true,
        ),
        (
            "few tentacles",
            json!({"tentacles": "6", "company": "0"}),
            "\x1b[22;38;2;",
            true,
        ),
    ] {
        let out = frame(config);
        assert!(out.contains(has), "{name}: frame has no {has:?}");
        assert!(
            glowing(&out) == glow,
            "{name}: glow in the frame: {}, want {glow}",
            !glow
        );
        assert!(
            !out.contains("\x1b]") && !out.contains("\x1b[2J"),
            "{name}: an escape code from the config made it into the frame"
        );
        check_frame(&out, 12, 60);
    }
    // The counts are honored.
    let plain = frame(Value::Null);
    assert!(
        frame(json!({"tentacles": "6"})) != plain,
        "tentacles = 6 looks like the default"
    );
    assert!(
        frame(json!({"company": "0"})) != plain,
        "company = 0 looks like the default"
    );
    // The # of a hex color may be left out.
    assert!(
        frame(json!({"top": "1e1e2e"})) == frame(json!({"top": "#1e1e2e"})),
        r#"top = "1e1e2e" is not the color #1e1e2e"#
    );
    // A color that can't be read gives the one of the theme and a line in
    // the log, once and not again when the theme changes.
    for value in ["#fff", "red", "0x10", "5.5"] {
        let mut h = load(json!({"top": value}));
        warm_up(&mut h);
        assert!(
            next_frame(&mut h) == plain,
            "top = {value:?} changes the picture"
        );
        h.press("ctrl+t");
        let warned = &h.host.warned;
        assert!(
            warned.len() == 1 && warned[0].contains("top"),
            "warnings for top = {value:?}: {warned:?}"
        );
    }
    let warned = load(json!({"top": "244  # gray", "rim": "1e1e2e", "hot": ""}))
        .host
        .warned;
    assert!(
        warned.is_empty(),
        "warnings for colors that are fine: {warned:?}"
    );
}

// The theme key cycles through the themes, and the pick survives a restart.
// Between the key and the config, whichever changed last wins.
#[test]
fn theme_key() {
    // after returns the frame after three seconds of music and some presses.
    fn after(h: &mut Harness, presses: usize) -> String {
        warm_up(h);
        for _ in 0..presses {
            h.press("ctrl+t");
        }
        next_frame(h)
    }
    let names = [
        "abyss",
        "moon",
        "tokyo-night",
        "catppuccin",
        "gruvbox",
        "kode",
        "terminal",
    ];
    let titles = [
        "Abyss",
        "Moon",
        "Tokyo Night",
        "Catppuccin",
        "Gruvbox",
        "Kode",
        "Terminal",
    ];
    for presses in 0..names.len() + 2 {
        let want = names[presses % names.len()];
        let mut h = load(Value::Null);
        assert!(
            after(&mut h, presses) == after(&mut load(json!({"theme": want})), 0),
            "{presses} presses should give the theme {want}"
        );
        if presses > 0 {
            let said = h.host.said.last().unwrap();
            let title = titles[presses % names.len()];
            assert!(
                *said == format!("Jellyfish: {title}"),
                "status message after {presses} presses: {said:?}"
            );
        }
    }
    let h = load(Value::Null);
    let about = h.host.keys.get("ctrl+t").map(String::as_str);
    assert!(about == Some("Next theme"), "key description: {about:?}");

    // The new theme shows right away, also while stopped.
    let mut h = load(Value::Null);
    h.status(Stopped);
    let before = h.tick([0.0; BANDS], 12, 60, TICK);
    h.press("ctrl+t");
    assert!(
        h.tick([0.0; BANDS], 12, 60, TICK) != before,
        "a press does not show while stopped"
    );

    // Other visualizers bind the same key. While the jelly isn't on screen,
    // a press leaves its theme alone.
    let mut h = load(Value::Null);
    h.tick(music(128.0, 0.0, 1.0), 12, 60, TICK);
    h.host.clock += 5.0;
    h.press("ctrl+t");
    assert!(
        h.host.said.is_empty(),
        "a press switched the theme while the jelly was not on screen: {:?}",
        h.host.said
    );
    // Right after switching to another visualizer, too.
    let mut h = load(Value::Null);
    h.tick(music(128.0, 0.0, 1.0), 12, 60, TICK);
    h.leave();
    h.press("ctrl+t");
    assert!(
        h.host.said.is_empty(),
        "a press right after leaving the jelly switched its theme: {:?}",
        h.host.said
    );
    // Back on screen, the key works again.
    h.restart();
    h.tick(music(128.0, 0.0, 1.0), 12, 60, TICK);
    h.press("ctrl+t");
    assert!(
        h.host.said.len() == 1,
        "after coming back, a press gave {:?}",
        h.host.said
    );

    // The pick survives a restart. Every start gets the store the run before
    // it left behind.
    let mut h = load(Value::Null);
    h.tick(music(128.0, 0.0, 1.0), 12, 60, TICK);
    h.press("ctrl+t");
    h.press("ctrl+t");
    let two_on = after(&mut load(json!({"theme": names[2]})), 0);
    let mut h = start(Value::Null, h.host.store, &[]);
    assert!(
        after(&mut h, 0) == two_on,
        "the picked theme is gone after a restart"
    );
    // A config change after that wins, and a press after that wins again.
    let gruvbox = || json!({"theme": "gruvbox"});
    let mut h = start(gruvbox(), h.host.store, &[]);
    assert!(
        after(&mut h, 0) == after(&mut load(gruvbox()), 0),
        "the picked theme hides a later config change"
    );
    let mut h = start(gruvbox(), h.host.store, &[]);
    h.tick(music(128.0, 0.0, 1.0), 12, 60, TICK);
    h.press("ctrl+t");
    let kode = after(&mut load(json!({"theme": "kode"})), 0); // the one after gruvbox
    let mut h = start(gruvbox(), h.host.store, &[]);
    assert!(
        after(&mut h, 0) == kode,
        "a pick made after a config change is gone after a restart"
    );
    // A pick that lost against the config stays gone, also when the config
    // goes back to the theme it had when the pick was made.
    let mut h = load(gruvbox());
    h.tick(music(128.0, 0.0, 1.0), 12, 60, TICK);
    h.press("ctrl+t");
    let h = start(json!({"theme": "catppuccin"}), h.host.store, &[]);
    let mut h = start(gruvbox(), h.host.store, &[]);
    assert!(
        after(&mut h, 0) == after(&mut load(gruvbox()), 0),
        "an old pick came back when the config was set back"
    );
    // Junk in the store gives the default theme.
    for junk in [json!("no such theme"), json!(7), json!(true)] {
        let odd = HashMap::from([
            ("theme".to_string(), junk.clone()),
            ("config".to_string(), json!("")),
        ]);
        assert!(
            after(&mut start(Value::Null, odd, &[]), 0) == after(&mut load(Value::Null), 0),
            "{junk} in the store should give the default theme"
        );
    }

    // theme_key sets another key, or none. A key reserved by cliamp stays
    // unbound.
    let cases: [(&str, &[&str], &[&str]); 7] = [
        ("ctrl+n", &["ctrl+n"], &[]),
        (" Ctrl+N  # next", &["ctrl+n"], &[]),
        ("ctrl+]", &["ctrl+]"], &[]),
        ("alt+. # next", &["alt+."], &[]),
        ("off", &[], &[]),
        ("", &[], &[]),
        ("ctrl+t", &[], &["ctrl+t"]),
    ];
    for (key, want, taken) in cases {
        let mut h = start(json!({"theme_key": key}), HashMap::new(), taken);
        let bound: Vec<&String> = h.host.keys.keys().collect();
        assert!(
            bound == want,
            "theme_key {key:?} binds {bound:?}, want {want:?}"
        );
        check_frame(&h.tick(music(128.0, 0.0, 1.0), 12, 60, TICK), 12, 60);
    }
}

// `cliamp plugins call jellyfish theme [name]` sets a theme or lists them.
#[test]
fn theme_command() {
    let (mut h, mut want) = (load(Value::Null), load(json!({"theme": "tokyo-night"})));
    warm_up(&mut h);
    warm_up(&mut want);
    // The shell hands over the words of the name one by one.
    let out = h.call("theme", &["Tokyo", "Night"]);
    assert!(out == "Tokyo Night", "the command returned {out:?}");
    assert!(
        next_frame(&mut h) == next_frame(&mut want),
        "the command did not set the theme"
    );
    let list = h.call("theme", &[]);
    assert!(
        list.contains("* Tokyo Night") && list.contains("  Abyss"),
        "the command listed\n{list}"
    );
    // An unknown name says so and lists them too.
    let out = h.call("theme", &["No", "Such"]);
    assert!(
        out == format!("unknown theme: No Such\n{list}"),
        "an unknown name returned\n{out}"
    );
}
