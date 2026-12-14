# cliamp-plugin-jellyfish


https://github.com/user-attachments/assets/6fd1dbba-b393-4b06-ae9c-2c9b7301c31d


A music visualizer plugin for [cliamp](https://github.com/bjarneo/cliamp): a glowing jellyfish that swims to the beat. It is drawn with Braille dots, the glow of its bell is a background tint behind them.

The jelly strokes on every beat and glides in between, and the camera rises with it through the marine snow. It swims in curves: every few seconds it picks a new direction and turns towards it while it glides, to the sides and also towards you and away, so it grows and shrinks and you see its bell from above or from below. Faster music makes it swim faster: it strokes more often, and the water and the snow flow faster. Lo-fi gives you a calm jelly with long glides, house one that is in a hurry. Above 120 BPM every other stroke squeezes the bell less, so it keeps a rhythm instead of flailing, but it pushes just as hard. On top of that:

- a kick lights up the bell and runs a ring of light down it
- a snare sends light down the tentacles, one half of them at a time, and lights the arms and the core
- a hi-hat makes the glitter on the bell and the snow flash
- a drop makes it bloom for a few seconds: the bell and its glow turn to the drop color, it pushes off a few times in a row and spins once around its axis. The music coming back after a break, or a part that is clearly louder than the rest, counts as a drop too
- a loud part of the track is brighter than a quiet one
- every tentacle follows one band of the spectrum and sways more while that band is loud
- each stroke leaves a ring of water behind that sinks away
- two small jellies further back answer each stroke a moment later

The tentacles and the four oral arms are chains of nodes that hang in the water, so they trail behind the bell after a stroke and settle again while it glides. The four horseshoes in the bell are the gonads of a moon jelly.

## Requirements

- cliamp 3 or newer, which runs plugins as WebAssembly. Until it is released, build cliamp from `main`, or use the [Lua version](#cliamp-2) on cliamp 2.
- A terminal font with the Braille block (U+2800 to U+28FF).
- A terminal with 24-bit color for the shades and the glow. The `terminal` theme gets by with the palette colors.

## Install

```sh
cliamp plugins install konstantindenerz/cliamp-plugin-jellyfish
```

Start cliamp and press `v` until you get to `Jellyfish`, or pick it with `Ctrl+V`. `V` toggles full screen. To start with it, set `visualizer = "Jellyfish"` in `config.toml`.

The command installs `jellyfish.wasm` from this repository, so you don't need Rust. To uninstall:

```sh
cliamp plugins remove jellyfish
```

### cliamp 2

cliamp 2 runs Lua plugins, and there the same command installs `jellyfish.lua`. That is version 0.1.0 of the plugin. It stays in the repository for as long as cliamp 2 is around, but it gets no new features. It needs cliamp v2.5.0 or newer, which hands plugins the audio as it plays. With an older one the reactions come early, and on fast music the jelly strokes off the beat. The tag gets you the same file even once it is gone from the repository:

```sh
cliamp plugins install konstantindenerz/cliamp-plugin-jellyfish@v0.1.0
```

cliamp 3 ignores the Lua file. After the update, run the install command again. Your settings and the theme you picked carry over, and you can delete `~/.config/cliamp/plugins/jellyfish.lua`.

## Themes

`Ctrl+T` switches to the next theme. The status bar shows its name and the choice is remembered. The key also shows up in the `Ctrl+K` list. It only works while the jelly is on screen, so other visualizers can use the same key.

| Theme         |                                               |
| ------------- | --------------------------------------------- |
| `abyss`       | ![abyss](assets/themes/abyss.png)             |
| `moon`        | ![moon](assets/themes/moon.png)               |
| `tokyo-night` | ![tokyo-night](assets/themes/tokyo-night.png) |
| `catppuccin`  | ![catppuccin](assets/themes/catppuccin.png)   |
| `gruvbox`     | ![gruvbox](assets/themes/gruvbox.png)         |
| `kode`        | ![kode](assets/themes/kode.png)               |

`abyss` is the default: a cyan bell that turns violet towards the rim, a pink core and an aqua bloom. `moon` is a pale moon jelly with lilac gonads. `catppuccin` is Mocha, `gruvbox` the dark variant. There is a seventh theme, `terminal`, which uses the colors of your terminal palette. It has no shades and no glow.

You can also set the theme in `~/.config/cliamp/config.toml`:

```toml
[plugins.jellyfish]
theme = "moon"
```

Spelling is flexible: `Tokyo Night`, `tokyo_night` and `tokyonight` all work, as do `catppuccin-mocha` and `gruvbox-dark`. An unknown name gives you the default theme and a warning in `~/.config/cliamp/plugins.log`. Between the key and the config, whichever you changed last wins.

From a shell, `cliamp plugins call jellyfish theme moon` switches the theme in the running player. Without a name it lists the themes.

The key needs the `keymap` permission, which `cliamp plugins install` and `cliamp plugins trust` show you. It is the only permission the plugin asks for.

## Configuration

Nothing is required. `cliamp setup jellyfish` has a form for the theme, its key, the pulse and the number of tentacles and small jellies. These are the optional keys of `config.toml` with their defaults:

```toml
[plugins.jellyfish]
theme = "abyss"
# Key that switches the theme, "off" for none.
theme_key = "ctrl+t"
# How strongly it lights up on the beat: 0 is off, 2 is double.
pulse = 1
# Tentacles of the big jelly, 6 to 24.
tentacles = 16
# Small jellies in the background, 0 to 3.
company = 2
```

To build your own theme, override any of these colors. The values here are the ones of `abyss`:

```toml
[plugins.jellyfish]
top = "#5ad8ff"      # top of the bell
rim = "#9a6bff"      # rim of the bell, tips of the tentacles
core = "#ff5fa8"     # gonads, oral arms, pink glow
tentacle = "#c4f4ff" # roots of the tentacles, the snow
small = "#ff7a6e"    # the small jellies
hot = "#f4fdff"      # flashes of the kicks, snares and hi-hats
drop = "#6dffc8"     # the bloom
back = "#000000"     # terminal background
glow = "#9a6bff"     # glow of the bell, the rim color if not set
```

Set `back` to your terminal background. The faint parts fade into it, and the glow is a background color somewhere between it and `glow`. If it doesn't match, the glow shows as dark or bright cells.

The `#` of a color may be left out. A color can also be a palette index (0-255) instead of `#rrggbb`. Such a color follows your terminal theme, but it can't be shaded: it is faint, normal or bright. A ramp between two palette colors switches halfway instead of blending. `glow = "off"` turns the glow off, and so does a palette color for `glow` or `core`.

## Notes

- The beat detection is the one of [Hack the Gibson](https://github.com/konstantindenerz/cliamp-plugin-hack-the-gibson). The tempo comes from how the whole spectrum rises and falls, and it is folded into 85 to 170 BPM, or 55 to 110 BPM for calm music (next to nothing above 6 kHz, like lo-fi). So drum and bass at 174 BPM swims like 87 BPM.
- Until the tempo is found it strokes on kicks, and to music without drums it strokes slowly on its own. In silence it stops and sinks.
- cliamp gives a plugin 50 ms per frame. A full-screen frame takes about 0.2 ms at 140x40 and 0.3 ms at 300x90 on an Apple M4 Max (`cargo test --release full_screen -- --ignored --nocapture`, run natively). If frames get slow anyway, the plugin draws less detail to keep up.
- A low panel zooms in on the bell, a tall one shows the whole jelly. It looks best in full screen.
- When playback is paused the water holds its breath: within a second everything slows down to a stop, and the picture stands still until you play on. cliamp redraws a paused plugin only every 1.5 s, so anything that kept moving would jump. When playback is stopped the picture stands still right away.

## Development

The plugin is a Rust crate that compiles to WebAssembly. Besides Rust you need the CLI of cliamp 3, which puts `plugin.json` and `setup.json` into the `.wasm` file:

```sh
make check    # tests, then build jellyfish.wasm and run it in the diagnostic host of cliamp
make install
```

rustup installs the toolchain and the WebAssembly target that `rust-toolchain.toml` names.

`jellyfish.wasm` in the repository root is the file `cliamp plugins install` downloads, so it is committed with every release. cliamp wants a new approval for every new build. `sdk/` is the Rust SDK that `cliamp plugins new` generates. Errors end up in `~/.config/cliamp/plugins.log`.

The tests run the plugin natively against a fake of the cliamp host:

```sh
cargo test
```

`tests/data/bands` contains what cliamp's spectrum analysis makes of synthetic drum tracks: the bands for each tick and the times of the drum hits. The tests check that the plugin finds the drums and the tempo in them, and that it strokes on the beat of each of them. `probe` recorded them. It mixes the tracks and runs them through cliamp's analysis. It needs a checkout of cliamp next to this repo (see its `go.mod`):

```sh
cd probe
go run . ../tests/data/bands    # re-record the bands
go run . -pcm music bands       # your own music: music/*.f32, mono, 44.1 kHz
```

`ffmpeg -i song.mp3 -ac 1 -ar 44100 -f f32le music/song.f32` makes such a file. `cargo test report -- --ignored --nocapture` prints what the jelly makes of each track: tempo, drums, drops, strokes per minute and how fast it swims. `BANDS=probe/bands` points it at your own.

After a change that is supposed to alter the picture, `UPDATE=1 cargo test frames` re-records the frame hashes in `tests/data/frames.txt`. The plugin takes sine, exponential and the like from the `libm` crate instead of the system, so the hashes are the same on every CPU and in the Wasm build.

To look at the picture without cliamp:

```sh
SHOTS=/tmp/shots cargo test shots -- --ignored              # a few frames as PNGs
THEMES=assets/themes cargo test gallery -- --ignored        # the theme screenshots
RECORD=/tmp/frames.json cargo test record -- --ignored      # every frame of a few tracks
```

`BANDS` and `CUTS` add parts of your own music to the recording, from the band files of the probe: `BANDS=probe/bands CUTS=song@60-84` records seconds 60 to 84 of `song.txt`.

## License

MIT
