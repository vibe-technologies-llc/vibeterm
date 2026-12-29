# vibeterm

A terminal for Wayland, drawn with Vulkan and built for low latency.

> **vibeterm is at its beginning.** The crates, checks and design are here; the window is not. Today
> it can tell you whether your machine will run it. [`docs/ROADMAP.md`](docs/ROADMAP.md) says what
> comes first.

What it is being built to be:

- **Fast where you feel it.** A key pressed is on screen at the next refresh the hardware allows.
- **Native.** A Wayland client with its own decorations, sharp at any scale, and Vulkan from the
  first pixel to the last.
- **At home with coding harnesses.** Claude Code and its like get their images, `Shift+Enter`,
  notifications and flicker-free redraws with nothing to configure.
- **Pictures in the terminal**, through the Kitty, Sixel and iTerm2 protocols.
- **Yours.** Tabs in the title bar, a settings panel beside a plain settings file, and themes that
  are small TOML files.

## Build

vibeterm needs a current stable Rust, libwayland with its headers, and a Vulkan 1.3 driver.

```sh
cargo run -- doctor    # what the compositor, the GPU and the fonts offer
cargo run -- themes    # the themes, the one in effect marked
cargo run -- config    # the settings in effect
```

To install it for yourself, built for the processor you have:

```sh
cargo install --locked --path crates/vibeterm
```

## Settings

`~/.config/vibeterm/config.toml`. Whatever it leaves out keeps its default.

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

[terminal]
scrollback-lines = 10000
```

## Themes

vibeterm ships `vibe-dark` and `vibe-light`. A theme of your own is a file in
`~/.config/vibeterm/themes/`, named by its file name; start from
[one of ours](crates/vibeterm-theme/themes/vibe-dark.toml).

## Contributing

[`CONTRIBUTING.md`](CONTRIBUTING.md) says how a change is written and checked.

## Licence

GNU Affero General Public License, version 3 or later.
