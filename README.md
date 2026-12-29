# vibeterm

A terminal for Wayland, drawn with Vulkan and built for low latency.

> **vibeterm is young.** It is used and tested, and has had no release.
> [`docs/ROADMAP.md`](docs/ROADMAP.md) says what is open.

- **Fast where you feel it.** A key pressed is on screen at the next refresh the hardware allows, and
  `vibeterm latency` measures it on yours.
- **Native.** A Wayland client with its own decorations, sharp at any scale, and Vulkan from the
  first pixel to the last.
- **At home with coding harnesses.** Claude Code and its like get their images, `Shift+Enter`,
  notifications, progress and flicker-free redraws with nothing to configure.
- **Crisp text.** Stems and heights both land on whole pixels, as firmly as you set it, with cells the size
  Alacritty has.
- **Pictures in the terminal**, by the Kitty protocol, Sixel and iTerm2's.
- **It shows what is at work.** A bar along the top for progress, a mark on the tab of an agent that waits for
  you, and a notification when long work ends unwatched.
- **Smooth, where you want it.** Scrolling glides and the cursor can trail; typing never waits for either.
- **Yours.** Five designs of the whole interface to switch between, settings that show each change at once
  beside a plain settings file, and themes that are small TOML files.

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

Drag a tab, or a window with a single tab, near an edge of a terminal and it splits there; where it will land is
shown first. A pane is dragged by its title in the same way: to another edge, onto another pane to change places,
onto the tabs to become one, or out to a window of its own. Dividers are dragged too, and a double click on one
makes the panes even. The notification of an agent that waits has a button that goes straight to it.

Drag a tab out of its window and it becomes a window that follows the pointer; drag it, or a window with a
single tab, onto the tabs of another window and it joins them. Whatever runs in it goes on. For this, all
windows share one process, and a second launch opens a window in the first; `--alone` starts one apart.
`vibeterm themes` and `vibeterm config` print the themes and the settings in effect.

| Keys | What they do |
|---|---|
| `Ctrl+Shift+P` | find anything to do: an action, a tab, a setting, a theme |
| `Ctrl+Shift+T`, `Ctrl+Shift+W` | open a tab, close it or the pane in it |
| `Ctrl+Shift+Z` | bring back what was closed in the last ten seconds, still running |
| `Ctrl+Shift+D`, `Ctrl+Shift+E` | split to the right, downwards |
| `Ctrl+Alt+arrows` | go between panes; with `Shift` too, move the divider |
| `Ctrl+Shift+Enter` | let one pane fill the tab, and back |
| `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Alt+1` to `Alt+9` | go between tabs |
| `Ctrl+Shift+J` | go to the tab that waits for you |
| `Ctrl+Shift+C`, `Ctrl+Shift+V` | copy, paste |
| `Ctrl+Shift+F` | search the scrollback |
| `Shift+PageUp`, `Shift+Home` | scroll back |
| `Ctrl+Shift+Left`, `Ctrl+Shift+Right` | go to the prompt before, after |
| `Ctrl+Shift+O` | copy the last command's output |
| `Ctrl+Shift+K` | forget the scrollback |
| `Ctrl++`, `Ctrl+-`, `Ctrl+0` | the size of the text |
| `Ctrl+,` | the settings, where every key can be changed |

`Ctrl` and a click opens a link. `Shift` keeps the mouse from a program that asked for it. `Alt` selects a
block.

Going between prompts, copying output and the marks beside prompts need a shell that says where its prompts
are (OSC 133). fish does unasked.

## Settings

`Ctrl+,` opens them. They are kept in `~/.config/vibeterm/config.toml`, which is taken up as soon as it is
saved; whatever it leaves out keeps its default. `man vibeterm-config` lists every key.

Typing in the settings finds one by its name, and striking a chord finds what it does. How everything looks
is the first of them, `design`:

| Design | Tabs | Settings |
|---|---|---|
| `rail` | a column at the right that says what each tab is doing | in place of the terminal |
| `hairline` | a thin line above, which opens under the pointer | a palette to type in |
| `beside` | a strip above | beside the terminal, which shows each change |
| `ledger` | numbered cells along the bottom | a table of the file's own keys |
| `island` | one floating shape that turns into whatever is asked | tiles with a picture of each choice |

```toml
theme = "vibe-dark"

[font]
family = "JetBrains Mono"
interface = "Inter"       # tabs and settings
size = 12
hinting = "desktop"       # or none, slight, full, strong
ligatures = false
line-spacing = 0

[window]
columns = 110
lines = 32
padding = 8

[cursor]
shape = "beam"
motion = "glide"          # none, glide, trail

[keys]
open-tab = ["ctrl+shift+t", "ctrl+shift+enter"]

[terminal]
scrollback-lines = 10000
smooth-scrolling = true

[send]
"shift+enter" = "\u001b\r"
```

## Themes

vibeterm ships `vibe-dark`, `vibe-light` and a dozen well-known ones: Catppuccin, Dracula, Everforest,
Gruvbox, Kanagawa, Nord, Rosé Pine, Ruby Plum, Solarized, Tokyo Night. `theme = { dark = "vibe-dark", light
= "vibe-light" }` follows the desktop.

A theme of your own is a file in `~/.config/vibeterm/themes/`, named by its file name. The settings copy one
there to start from.

## Contributing

[`CONTRIBUTING.md`](CONTRIBUTING.md) says how a change is written and checked.

## Licence

GNU Affero General Public License, version 3 or later.
