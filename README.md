# cliamp-plugin-jellyfish

A music visualizer plugin for [cliamp](https://github.com/bjarneo/cliamp): a glowing jellyfish that swims to the beat. It is drawn with Braille dots, the glow of its bell is a background tint behind them.

The jelly strokes on the beat and glides in between, and the camera rises with it through the marine snow. It swims in curves: every few strokes it picks a new direction and turns towards it while it glides, to the sides and also towards you and away, so it grows and shrinks and you see its bell from above or from below. It strokes on every beat, so faster music makes it swim faster: it strokes more often, and the water and the snow flow faster. Lo-fi gives you a calm jelly with long glides, house one that is in a hurry. Above 120 BPM every other stroke squeezes the bell less, so it keeps a rhythm instead of flailing, but it pushes just as hard. On top of that:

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

- A cliamp that hands plugins the audio as it plays ([bjarneo/cliamp#738](https://github.com/bjarneo/cliamp/pull/738)). With an older one the plugin gets the audio in steps and ahead of the sound: the reactions come early, and on fast music it can read the beat wrong, so the jelly strokes off the beat. `delay_ms = 175` lines up the reactions, the beat needs the newer cliamp.
- A terminal font with the Braille block (U+2800 to U+28FF).
- A terminal with 24-bit color for the shades and the glow. The `terminal` theme gets by with the palette colors.

## Install

```sh
cliamp plugins install konstantindenerz/cliamp-plugin-jellyfish
```

Start cliamp and press `v` until you get to `Jellyfish`, or pick it with `Ctrl+V`. `V` toggles full screen. To start with it, set `visualizer = "Jellyfish"` in `config.toml`.

To uninstall:

```sh
cliamp plugins remove jellyfish
```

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

From a shell, `cliamp plugins call Jellyfish theme moon` switches the theme in the running player. Without a name it lists the themes.

The key needs the `keymap` permission, which `cliamp plugins install` and `cliamp plugins trust` show you. It is the only permission the plugin asks for.

## Configuration

Nothing is required. These are the optional keys with their defaults:

```toml
[plugins.jellyfish]
theme = "abyss"
# Key that switches the theme, "off" for none.
theme_key = "ctrl+t"
# Delay the reaction by this much if the jelly is ahead of the sound.
delay_ms = 0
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
hot = "#f4fdff"      # flashes of the hi-hats and snares
drop = "#6dffc8"     # the bloom
back = "#000000"     # terminal background
glow = "#9a6bff"     # glow of the bell, the rim color if not set
```

Set `back` to your terminal background. The faint parts fade into it, and the glow is a background color somewhere between it and `glow`. If it doesn't match, the glow shows as dark or bright cells.

The `#` of a color may be left out. A color can also be a palette index (0-255) instead of `#rrggbb`. Such a color follows your terminal theme, but it can't be shaded: it is faint, normal or bright. A ramp between two palette colors switches halfway instead of blending. `glow = "off"` turns the glow off, and so does a palette color for `glow` or `core`.

## Notes

- The beat detection is the one of [Hack the Gibson](https://github.com/konstantindenerz/cliamp-plugin-hack-the-gibson). The tempo comes from how the whole spectrum rises and falls, and it is folded into 85 to 170 BPM, or 55 to 110 BPM for calm music (next to nothing above 6 kHz, like lo-fi). So drum and bass at 174 BPM swims like 87 BPM.
- Until the tempo is found it strokes on kicks, and to music without drums it strokes slowly on its own. In silence it stops and sinks.
- cliamp gives a plugin 50 ms per frame. A full-screen frame takes about 14 ms at 140x40 and 21 ms at 300x90 on an Apple M4 Max (`go test -bench FullScreen`). If frames get slow, the plugin draws less detail to keep up.
- A low panel zooms in on the bell, a tall one shows the whole jelly. It looks best in full screen.
- When playback is paused the water holds its breath: within a second everything slows down to a stop, and the picture stands still until you play on. cliamp redraws a paused plugin only every 1.5 s, so anything that kept moving would jump. When playback is stopped the picture stands still right away.

## Development

```sh
cp jellyfish.lua ~/.config/cliamp/plugins/
cliamp plugins trust jellyfish
```

cliamp loads plugins on startup and wants the trust step again after every edit. Errors end up in `~/.config/cliamp/plugins.log`.

The tests run the plugin in gopher-lua, the Lua VM cliamp uses, against a fake of the cliamp API:

```sh
cd test && go test ./...
```

`test/testdata/bands` contains what cliamp's spectrum analysis makes of synthetic drum tracks, recorded with `test/probe`. The tests check that the plugin finds the drums and the tempo in them, and that it strokes on the beat of each of them.

The probe also runs your own music through cliamp's analysis and prints what the jelly makes of it: tempo, drums, drops, strokes per minute and how fast it swims. It is a module of its own because it needs a checkout of cliamp with [bjarneo/cliamp#738](https://github.com/bjarneo/cliamp/pull/738) next to this repository, see `test/probe/go.mod`.

```sh
mkdir /tmp/pcm
ffmpeg -i song.mp3 -ac 1 -ar 44100 -f f32le /tmp/pcm/song.f32
cd test/probe && go run . -pcm /tmp/pcm ../../jellyfish.lua
```

After a change that is supposed to alter the picture, `go test -run TestFrames -update` re-records the frame hashes in `test/testdata/frames_arm64.txt`. That test only runs on arm64: floating point results differ in the last bit between architectures, which can move a dot into the next cell, so CI runs on both and checks the hashes on arm64.

To look at the picture without cliamp:

```sh
go test -run TestShots -shots=/tmp/shots          # a few frames as PNGs
go test -run TestGallery -themes=../assets/themes # the theme screenshots
go test -run TestRecord -record=/tmp/frames.json  # every frame of a few tracks
```

`-bands` and `-cuts` add parts of your own music to the recording, from the band files the probe writes with `-bands`: `-bands=/tmp/bands -cuts=song@60-84` records seconds 60 to 84 of `song.txt`.

## License

MIT
