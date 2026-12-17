# cliamp-plugin-jellyfish

A music visualizer for [cliamp](https://github.com/bjarneo/cliamp): a jellyfish that swims to the beat, drawn with Braille dots.

https://github.com/user-attachments/assets/6fd1dbba-b393-4b06-ae9c-2c9b7301c31d

## Features

- The jelly strokes on every beat and glides in between, faster music makes it swim faster
- A kick lights up the bell and runs a ring of light down it
- A snare sends light down the tentacles
- A hi-hat makes the glitter on the bell and the snow flash
- A drop makes it bloom for a few seconds and spin once around its axis
- Every tentacle follows one band of the spectrum
- Two small jellies further back answer each stroke
- 7 themes, or your own colors

## Requirements

- cliamp 3 or newer
- A font with Braille characters
- A terminal with true color (the `terminal` theme gets by with the palette colors)

## Install

```sh
cliamp plugins install konstantindenerz/cliamp-plugin-jellyfish
```

This downloads the prebuilt `jellyfish.wasm`, no Rust needed. Remove it with `cliamp plugins remove jellyfish`.

cliamp 2 runs Lua plugins. For it there is version 0.1.0, which gets no new features. It needs cliamp v2.5.0 or newer:

```sh
cliamp plugins install konstantindenerz/cliamp-plugin-jellyfish@v0.1.0
```

## Usage

| Key      | Action                       |
| -------- | ---------------------------- |
| `v`      | Next visualizer              |
| `Ctrl+V` | Pick a visualizer            |
| `V`      | Full screen                  |
| `Ctrl+T` | Next theme, while it's shown |

Press `v` until you get to `Jellyfish`. A low panel zooms in on the bell, a tall one shows the whole jelly. It looks best in full screen. To start with it, set `visualizer = "Jellyfish"` in `~/.config/cliamp/config.toml`.

`Ctrl+T` needs the `keymap` permission, which cliamp asks you about on install. It's the only one the plugin uses.

## Themes

| `abyss` | `moon` | `tokyo-night` |
| --- | --- | --- |
| ![abyss](assets/themes/abyss.png) | ![moon](assets/themes/moon.png) | ![tokyo-night](assets/themes/tokyo-night.png) |
| **`catppuccin`** | **`gruvbox`** | **`kode`** |
| ![catppuccin](assets/themes/catppuccin.png) | ![gruvbox](assets/themes/gruvbox.png) | ![kode](assets/themes/kode.png) |

`abyss` is the default. There is a seventh theme, `terminal`, which uses the colors of your terminal palette. It has no shades and no glow.

## Configuration

Run `cliamp setup jellyfish`, or edit `~/.config/cliamp/config.toml`:

```toml
[plugins.jellyfish]
theme = "abyss"
theme_key = "ctrl+t"  # "off" to disable
pulse = 1             # beat reaction, 0 to 2
tentacles = 16        # 6 to 24
company = 2           # small jellies in the back, 0 to 3
```

<details>
<summary>Custom colors</summary>

Any of these override the theme. The values are the ones of `abyss`.

```toml
[plugins.jellyfish]
top = "#5ad8ff"       # top of the bell
rim = "#9a6bff"       # rim of the bell, tips of the tentacles
core = "#ff5fa8"      # gonads, oral arms, pink glow
tentacle = "#c4f4ff"  # roots of the tentacles, the snow
small = "#ff7a6e"     # the small jellies
hot = "#f4fdff"       # flashes of the kicks, snares and hi-hats
drop = "#6dffc8"      # the bloom
back = "#000000"      # terminal background
glow = "#9a6bff"      # glow of the bell, "off" for none
```

Set `back` to your terminal background, the glow is mixed from it. A color can also be a palette index (0-255).

</details>

## Building

You need Rust and the cliamp 3 CLI.

```sh
cargo test
make check     # tests, build jellyfish.wasm, run it in the cliamp test host
make install
```

Errors go to `~/.config/cliamp/plugins.log`.

`probe` is the Go tool that recorded the drum tracks in `tests/data/bands`. The comment at the top of `probe/main.go` says how to run it.

## License

MIT
