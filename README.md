# vibeterm

A terminal for Wayland, drawn with Vulkan and built for low latency.

> **vibeterm is young.** It is used and tested, and has had no release.
> [`docs/ROADMAP.md`](docs/ROADMAP.md) says what is open.

- **Fast where you feel it.** A key pressed is on screen at the next refresh the hardware allows, and
  `vibeterm latency` measures it on yours.
- **Native.** A Wayland client with its own decorations, sharp at any scale, and Vulkan from the
  first pixel to the last.
- **At home with coding harnesses.** Claude Code and its like get their images, `Shift+Enter`,
  notifications and flicker-free redraws with nothing to configure.
- **Pictures in the terminal**, through the Kitty protocol, placeholders included.
- **Yours.** Tabs in the title bar, a settings panel beside a plain settings file, and themes that
  are small TOML files.

It runs on Linux under Wayland, and nowhere else.

## Build

vibeterm needs a current stable Rust (1.101 or newer), [`slangc`](https://shader-slang.org) to compile its
shaders (Arch has it as `shader-slang`), libwayland with its headers, and a Vulkan 1.3 driver. Where
`slangc` is not on the path, `SLANGC` names it.

To install it for yourself, built for the processor you have:

```sh
cargo install --locked --path crates/vibeterm
```

Or run it from the tree:

```sh
cargo run --release              # a window
cargo run --release -- doctor    # what the compositor, the GPU and the fonts offer
```

Recipes for Arch, Fedora, Debian and a plain tarball are in [`packaging/`](packaging).

## Use

`vibeterm -e PROGRAM ARGS` runs a program instead of a shell, and `--working-directory FOLDER` says where.
`vibeterm themes` and `vibeterm config` print the themes and the settings in effect.

| Keys | What they do |
|---|---|
| `Ctrl+Shift+T`, `Ctrl+Shift+W` | open a tab, close it |
| `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Alt+1` to `Alt+9` | go between tabs |
| `Ctrl+Shift+C`, `Ctrl+Shift+V` | copy, paste |
| `Ctrl+Shift+F` | search the scrollback |
| `Shift+PageUp`, `Shift+Home` | scroll back |
| `Ctrl++`, `Ctrl+-`, `Ctrl+0` | the size of the text |
| `Ctrl+,` | the settings, where every key can be changed |

`Ctrl` and a click opens a link. `Shift` keeps the mouse from a program that asked for it. `Alt` selects a
block.

## Settings

`Ctrl+,` opens them. They are kept in `~/.config/vibeterm/config.toml`, which is taken up as soon as it is
saved; whatever it leaves out keeps its default. `man vibeterm-config` lists every key.

```toml
theme = "vibe-dark"

[font]
family = "JetBrains Mono"
size = 12

[window]
padding = 8

[cursor]
shape = "beam"
blink = false

[keys]
open-tab = ["ctrl+shift+t", "ctrl+shift+enter"]

[terminal]
scrollback-lines = 10000
```

## Themes

vibeterm ships `vibe-dark`, `vibe-light` and a dozen well-known ones: Catppuccin, Dracula, Everforest,
Gruvbox, Kanagawa, Nord, Rosé Pine, Solarized, Tokyo Night. `theme = { dark = "vibe-dark", light =
"vibe-light" }` follows the desktop.

A theme of your own is a file in `~/.config/vibeterm/themes/`, named by its file name. The settings copy one
there to start from.

## Contributing

[`CONTRIBUTING.md`](CONTRIBUTING.md) says how a change is written and checked.

## Licence

GNU Affero General Public License, version 3 or later.
