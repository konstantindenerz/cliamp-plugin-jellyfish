use Color::{Index, Rgb};
use cliamp_plugin::Value;

// A color is a ramp, a step along it and a level of light. The ramps run
// between two colors of the theme: the bell from its top to its rim, a
// tentacle from its root to its tip. Levels 1 to 6 go from faint to full,
// LIT is lightened towards white. A cell keeps the color of the brightest
// dot drawn into it.
pub const BELL: usize = 1;
pub const BLOOM: usize = 2;
pub const CORE: usize = 3;
pub const ARM: usize = 4;
pub const TENTACLE: usize = 5;
pub const SMALL: usize = 6;
pub const SNOW: usize = 7;
pub const HOT: usize = 8;
pub const STEPS: usize = 8;
pub const LIT: usize = 7;
pub const RAMP: usize = STEPS * LIT;

// The glow behind the bell is a background color per cell, mixed from two
// amounts: the glow of the bell and the pink of its core.
pub const GLOW_LEVELS: usize = 12;
pub const CORE_LEVELS: usize = 6;

pub const RESET: &str = "\x1b[0m";

// Shades from faint to full, as the share of the way from the background to
// the color.
const SHADES: [f64; 6] = [0.3, 0.42, 0.56, 0.72, 0.86, 1.0];
const GLOW_MAX: f64 = 0.4;
const CORE_MAX: f64 = 0.45;
// The drop color is far brighter than the rim, so in a bloom the glow takes
// only this much of it. More and the bell turns into one patch of green that
// hides its lines.
const BLOOM_SHARE: f64 = 0.75;

// Ends of each ramp, from BELL to HOT.
const ENDS: [(&str, &str); HOT] = [
    ("top", "rim"),
    ("drop", "core"),
    ("core", "rim"),
    ("core", "rim"),
    ("tentacle", "rim"),
    ("small", "tentacle"),
    ("tentacle", "top"),
    ("hot", "hot"),
];

// The config section of the plugin. cliamp hands over every value as a
// string.
pub struct Config(Value);

impl From<Value> for Config {
    fn from(value: Value) -> Config {
        Config(value)
    }
}

impl Config {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0[key].as_str()
    }
}

// Whitespace as config values know it, the vertical tab included.
pub fn space(c: char) -> bool {
    matches!(c, ' ' | '\t'..='\r')
}

// cliamp only strips a trailing "# comment" from quoted values, so config
// values are parsed by their leading part and the rest is ignored.
pub fn conf_num(config: &Config, key: &str, default: f64, lo: f64, hi: f64) -> f64 {
    let (_, value) = leading(config.get(key).unwrap_or_default(), space);
    let (n, _) = leading(value, |c| c.is_ascii_digit() || c == '.');
    lo.max(hi.min(n.parse().unwrap_or(default)))
}

// Splits text behind its leading chars of that kind.
pub fn leading(text: &str, kind: fn(char) -> bool) -> (&str, &str) {
    text.split_at(text.find(|c| !kind(c)).unwrap_or(text.len()))
}

// The escape sequences of a theme. color[ink] for ink 1..=HOT * RAMP, with
// color[0] empty. glow[a * (CORE_LEVELS + 1) + b] has a of GLOW_LEVELS and
// b of CORE_LEVELS, glow_bloom the same in the drop color.
pub struct Colors {
    pub color: Vec<String>,
    pub glow: Vec<String>,
    pub glow_bloom: Vec<String>,
    pub glow_on: bool,
}

// 0xrrggbb or a palette index.
#[derive(Clone, Copy)]
enum Color {
    Rgb(u32),
    Index(u8),
}

// A color to draw with: channels that may lie between two colors, or a
// palette index.
#[derive(Clone, Copy)]
enum Ink {
    Mix([f64; 3]),
    Palette(u8),
}

pub struct Theme {
    pub name: &'static str,
    pub title: &'static str,
    top: Color,
    rim: Color,
    core: Color,
    tentacle: Color,
    small: Color,
    hot: Color,
    drop: Color,
    back: u32,
}

impl Theme {
    fn color(&self, key: &str) -> Option<Color> {
        match key {
            "top" => Some(self.top),
            "rim" => Some(self.rim),
            "core" => Some(self.core),
            "tentacle" => Some(self.tentacle),
            "small" => Some(self.small),
            "hot" => Some(self.hot),
            "drop" => Some(self.drop),
            "back" => Some(Rgb(self.back)),
            _ => None,
        }
    }
}

// The themes, in the order the theme key cycles through. back is the
// terminal background the theme is made for. glow defaults to rim. Colors
// are hex, or palette indexes for "terminal".
pub static THEMES: [Theme; 7] = [
    Theme {
        name: "abyss",
        title: "Abyss",
        top: Rgb(0x5ad8ff),
        rim: Rgb(0x9a6bff),
        core: Rgb(0xff5fa8),
        tentacle: Rgb(0xc4f4ff),
        small: Rgb(0xff7a6e),
        hot: Rgb(0xf4fdff),
        drop: Rgb(0x6dffc8),
        back: 0x000000,
    },
    Theme {
        name: "moon",
        title: "Moon",
        top: Rgb(0xd4ecff),
        rim: Rgb(0x8fa8ff),
        core: Rgb(0xd39cff),
        tentacle: Rgb(0xeef6ff),
        small: Rgb(0x8fd8ff),
        hot: Rgb(0xffffff),
        drop: Rgb(0x8affd9),
        back: 0x04060c,
    },
    Theme {
        name: "tokyonight",
        title: "Tokyo Night",
        top: Rgb(0x7dcfff),
        rim: Rgb(0x7aa2f7),
        core: Rgb(0xf7768e),
        tentacle: Rgb(0xc0caf5),
        small: Rgb(0xe0af68),
        hot: Rgb(0xffffff),
        drop: Rgb(0x9ece6a),
        back: 0x1a1b26,
    },
    Theme {
        name: "catppuccin",
        title: "Catppuccin",
        top: Rgb(0x89dceb),
        rim: Rgb(0xb4befe),
        core: Rgb(0xf5c2e7),
        tentacle: Rgb(0xcdd6f4),
        small: Rgb(0xfab387),
        hot: Rgb(0xf9e2af),
        drop: Rgb(0xa6e3a1),
        back: 0x1e1e2e,
    },
    Theme {
        name: "gruvbox",
        title: "Gruvbox",
        top: Rgb(0x83a598),
        rim: Rgb(0xd3869b),
        core: Rgb(0xfb4934),
        tentacle: Rgb(0xebdbb2),
        small: Rgb(0xfe8019),
        hot: Rgb(0xfbf1c7),
        drop: Rgb(0xb8bb26),
        back: 0x282828,
    },
    Theme {
        name: "kode",
        title: "Kode",
        top: Rgb(0x58c6a2),
        rim: Rgb(0x9375ee),
        core: Rgb(0xee75d2),
        tentacle: Rgb(0xc8f5e6),
        small: Rgb(0xdeee75),
        hot: Rgb(0xffffff),
        drop: Rgb(0xdeee75),
        back: 0x000000,
    },
    Theme {
        name: "terminal",
        title: "Terminal",
        top: Index(6),
        rim: Index(4),
        core: Index(5),
        tentacle: Index(7),
        small: Index(1),
        hot: Index(15),
        drop: Index(2),
        back: 0x000000,
    },
];

// The theme of that exact name.
pub fn known(name: &str) -> Option<&'static Theme> {
    THEMES.iter().find(|theme| theme.name == name)
}

// "Tokyo Night", "tokyo-night" and "tokyonight" all match, and so does a
// name with a suffix like "catppuccin-mocha". Without a match it returns the
// normalized name.
pub fn find_theme(name: &str) -> Result<&'static Theme, String> {
    let name = name.to_ascii_lowercase();
    let (name, _) = leading(&name, |c| {
        c.is_ascii_alphanumeric() || space(c) || c == '_' || c == '-'
    });
    let name: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
    if let Some(theme) = known(&name) {
        return Ok(theme);
    }
    for theme in &THEMES {
        if theme.name.len() < name.len() && name.starts_with(theme.name) {
            return Ok(theme);
        }
    }
    Err(name)
}

fn hex_rgb(hex: u32) -> [f64; 3] {
    [hex >> 16, hex >> 8 & 255, hex & 255].map(f64::from)
}

// SGR parameter for palette color n.
fn palette(n: u8) -> String {
    match n {
        0..8 => (30 + n).to_string(),
        8..16 => (82 + n).to_string(),
        _ => format!("38;5;{n}"),
    }
}

// Six hex digits are a color, with or without #. A number on its own is a
// palette index. The end of the value counts as space.
fn parse_color(value: &str) -> Option<Color> {
    let (_, value) = leading(value, space);
    let digits = value.strip_prefix('#').unwrap_or(value);
    let (hex, _) = leading(digits, |c| c.is_ascii_hexdigit());
    if hex.len() == 6 {
        return u32::from_str_radix(hex, 16).ok().map(Rgb);
    }
    let (index, rest) = leading(value, |c| c.is_ascii_digit());
    if !index.is_empty() && rest.chars().next().is_none_or(space) {
        let index: f64 = index.parse().ok()?;
        return Some(Index(index.min(255.0) as u8));
    }
    None
}

// Returns the colors and the warnings to log. unread keeps the color keys
// that were warned about, so each one is only warned about once.
pub fn apply_theme(
    theme: &Theme,
    config: &Config,
    unread: &mut Vec<String>,
) -> (Colors, Vec<String>) {
    let mut warnings = Vec::new();

    // A color key of the config, "#rrggbb" or a palette index, falling back
    // to the theme. Returns None for an optional color that isn't set
    // anywhere.
    let mut read_color = |key: &str| {
        let value = config.get(key).unwrap_or_default();
        let color = parse_color(value).or_else(|| {
            // "#fff" or "red". Say so once, not on every theme change.
            if !value.chars().all(space) && !unread.iter().any(|one| one == key) {
                unread.push(key.to_string());
                warnings.push(format!(
                    "can't read the color {key}, using the one of the theme"
                ));
            }
            theme.color(key)
        });
        color.map(|color| match color {
            Rgb(hex) => Ink::Mix(hex_rgb(hex)),
            Index(n) => Ink::Palette(n),
        })
    };

    // Shades are mixed from the background so that faint dots fade into it.
    // That needs RGB, so a palette index for back is ignored.
    let back = match read_color("back") {
        Some(Ink::Mix(back)) => back,
        _ => hex_rgb(theme.back),
    };

    let fg = |ink: Ink, level: usize| match ink {
        Ink::Mix(c) => {
            let shade = SHADES[level.min(6) - 1];
            let white = if level == LIT { 0.5 } else { 0.0 };
            let mut ch = [0; 3];
            for i in 0..3 {
                let v = back[i] + (c[i] - back[i]) * shade;
                ch[i] = (v + (255.0 - v) * white + 0.5).floor() as i64;
            }
            format!("\x1b[22;38;2;{};{};{}m", ch[0], ch[1], ch[2])
        }
        // A palette color has no shades: faint, normal, bright, bold. Every
        // sequence starts with 22 because the one before may have set bold
        // or faint.
        Ink::Palette(n) => {
            let weight = if level <= 2 {
                "22;2;"
            } else if level == LIT {
                "22;1;"
            } else {
                "22;"
            };
            let n = if level >= 5 && n < 8 { n + 8 } else { n };
            format!("\x1b[{weight}{}m", palette(n))
        }
    };

    let mut ink = |key: &str| read_color(key).expect("every theme sets its colors");
    let top = ink("top");
    let rim = ink("rim");
    let core = ink("core");
    let tentacle = ink("tentacle");
    let small = ink("small");
    let hot = ink("hot");
    let drop = ink("drop");
    let named = |key: &str| match key {
        "top" => top,
        "rim" => rim,
        "core" => core,
        "tentacle" => tentacle,
        "small" => small,
        "hot" => hot,
        _ => drop,
    };

    let mut color = vec![String::new(); HOT * RAMP + 1];
    for (ramp, (a, b)) in ENDS.iter().enumerate() {
        let (a, b) = (named(a), named(b));
        for step in 0..STEPS {
            let c = match (a, b) {
                (Ink::Mix(a), Ink::Mix(b)) => {
                    let t = step as f64 / (STEPS - 1) as f64;
                    Ink::Mix([0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t))
                }
                // Palette colors can't be mixed, so the ramp switches
                // halfway.
                _ if step < STEPS / 2 => a,
                _ => b,
            };
            for level in 1..=LIT {
                color[ramp * RAMP + step * LIT + level] = fg(c, level);
            }
        }
    }

    let mut colors = Colors {
        color,
        glow: Vec::new(),
        glow_bloom: Vec::new(),
        glow_on: false,
    };

    // glow = "off" or a color; the default is the rim color. It is a
    // background color in shades, so it needs RGB.
    let mode = config.get("glow").unwrap_or_default().to_ascii_lowercase();
    let (_, mode) = leading(&mode, space);
    if mode.starts_with("off") {
        return (colors, warnings);
    }
    let (glow, core) = match (read_color("glow").unwrap_or(rim), core) {
        (Ink::Mix(glow), Ink::Mix(core)) => (glow, core),
        _ => return (colors, warnings),
    };
    let bloom = match drop {
        Ink::Mix(drop) => drop,
        Ink::Palette(_) => glow,
    };
    colors.glow_on = true;
    let mix = |tint: [f64; 3], a: f64, b: f64| {
        let mut ch = [0; 3];
        for i in 0..3 {
            let v = back[i] + (tint[i] - back[i]) * a + (core[i] - back[i]) * b;
            ch[i] = (v + 0.5).floor().clamp(0.0, 255.0) as i64;
        }
        format!("\x1b[48;2;{};{};{}m", ch[0], ch[1], ch[2])
    };
    for a in 0..=GLOW_LEVELS {
        for b in 0..=CORE_LEVELS {
            let share_a = GLOW_MAX * a as f64 / GLOW_LEVELS as f64;
            let share_b = CORE_MAX * b as f64 / CORE_LEVELS as f64;
            if a == 0 && b == 0 {
                colors.glow.push("\x1b[49m".to_string());
                colors.glow_bloom.push("\x1b[49m".to_string());
            } else {
                colors.glow.push(mix(glow, share_a, share_b));
                colors
                    .glow_bloom
                    .push(mix(bloom, BLOOM_SHARE * share_a, share_b));
            }
        }
    }
    (colors, warnings)
}
