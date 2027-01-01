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
- **It shows what is at work.** A ring and the percent on the tab for progress, as of a `cargo build`, a mark on the tab of an agent that waits for
  you, and a notification when long work ends unwatched.
- **Smooth, where you want it.** Scrolling glides and the cursor can trail; typing never waits for either.
- **For everyone.** Screen readers hear the terminal, the tabs and the settings, and input methods compose where you type.
- **Yours.** A settings page that shows a font and its size before you choose them, a plain settings file
  beside it, and themes that are small TOML files.

It runs on Linux under Wayland, and nowhere else.

## Build

vibeterm needs a current stable Rust (1.101 or newer), [`slangc`](https://shader-slang.org) to compile its
shaders (Arch has it as `shader-slang`), libwayland with its headers, and a Vulkan 1.3 driver. Where
`slangc` is not on the path, `SLANGC` names it.

To install it for yourself, built for the processor you have:

```sh
sh packaging/trained.sh cargo install --locked --path crates/vibeterm
```

`packaging/trained.sh` first builds vibeterm once to see which of its code runs most, then runs the command it is given with
what it saw, which makes for a faster program and a build some two and a half times as long. It needs a Vulkan device
and `llvm-profdata` (rustup's `llvm-tools`) and says so where it goes on without. The `cargo install` alone works as well.

Or run it from the tree:

```sh
cargo run --release              # a window
cargo run --release -- doctor    # what the compositor, the GPU and the fonts offer
```

Recipes for Arch, Fedora, Debian, Flatpak and a plain tarball are in [`packaging/`](packaging). On Arch,
`cd packaging && makepkg -si` builds and installs `vibeterm-git` from `master`. With Nix flakes,
`nix profile install github:vibe-technologies-llc/vibeterm` installs it and `nix develop` opens a build shell.
For Flatpak, `flatpak-builder --user --install --force-clean build packaging/flatpak/org.vibeterm.Vibeterm.yml`
fetches the crates listed beside the manifest, then builds without a network and installs it.

## Use

`vibeterm -e PROGRAM ARGS` runs a program instead of a shell, `--working-directory FOLDER` says where, and
`--app-id ID`, `--title TITLE` and `--size COLUMNSxROWS` name and size the window for compositor rules.
`--maximized` or `--full-screen` opens it so, as `start` under `[window]` does for every new window.
`-o SECTION.KEY=VALUE`, as `-o theme=nord -o font.size=14`, sets something for that window alone.

Drag a tab, or a window with a single tab, near an edge of a terminal and it splits there; where it will land is
shown first. A pane is dragged by its title in the same way: to another edge, onto another pane to change places,
onto the tabs to become one, or out to a window of its own. Dividers are dragged too, and a double click on one
makes the panes even. The notification of an agent that waits has a button that goes straight to it.

`Type into every pane of the tab` (`type-in-all`) sends what is typed to every pane of a split tab, with a sign on
each that hears. What is typed at a hidden password prompt of this machine stays in that pane; a prompt on another
machine, seen through ssh, cannot be told from any other program.

Drop files on a terminal and their paths are typed there, quoted where they need it.

Drag a tab out of its window and it becomes a window that follows the pointer; drag it, or a window with a
single tab, onto the tabs of another window and it joins them. Whatever runs in it goes on. For this, all
windows share one process, and a second launch opens a window in the first; `--alone` starts one apart.
`vibeterm themes` and `vibeterm config` print the themes and the settings in effect.

### From the command line

A running vibeterm can be told what to do by another process of the same user started outside its panes:

- `vibeterm list` (and `--json`): list open windows, tabs and panes with ids that are never reused.
- `vibeterm open-tab` (`--window`, `--tab` or `--pane`, `--working-directory`, `-e PROGRAM ARGS`): open a tab and print its pane id.
- `vibeterm split` (`--side left|right|up|down`, `--pane`, `--working-directory`, `-e PROGRAM ARGS`): split a pane and print the new pane id.
- `vibeterm focus` (`--window`, `--tab` or `--pane`): go to a window, tab or pane.
- `vibeterm send` (`--pane`, `--enter`, `TEXT` or stdin): send text stripped of control characters as a paste is, never pressing Enter without `--enter`, and refused on panes that hide input, ask for a password or sit on a production host.

Without a target id, commands act on the focused pane of the window last used. Programs running inside a
pane are refused by default so nothing printed or run in a terminal can drive another pane;
`obeys-programs-inside = true` under `[terminal]` opens these commands to them. Plain launches
(`vibeterm` and `vibeterm -e`) from inside a pane work as ever.

| Keys | What they do |
|---|---|
| `Ctrl+Shift+P` | find anything to do: an action, a tab, a setting, a theme |
| right click, `Menu` | a menu of what can be done there: with a link, a path, a selection, a command's output, a tab, a pane or `+` |
| `Ctrl+Shift+T`, `Ctrl+Shift+W` | open a tab, close it or the pane in it |
| `Ctrl+Shift+Z` | bring back what was closed in the last ten seconds, still running |
| `Ctrl+Shift+D`, `Ctrl+Shift+E` | split to the right, downwards |
| `Ctrl+Alt+arrows` | go between panes; with `Shift` too, move the divider |
| `Ctrl+Shift+Enter` | let one pane fill the tab, and back |
| `Ctrl+Tab`, `Ctrl+Shift+Tab`, `Alt+1` to `Alt+9` | go between tabs |
| `Ctrl+Shift+J` | go to the tab that waits for you |
| `Ctrl+Shift+C`, `Ctrl+Shift+V` | copy, paste |
| `Ctrl+Shift+Space` | select with the keyboard: arrows or `hjkl`, `Shift` or `v` to select, `/` `?` `n` `N` to search, `Enter` to copy |
| `Ctrl+Shift+G`, `Ctrl+Shift+Y` | open, copy a link, a path or a commit by the letters shown on it, or what your own patterns find; `type-by-letters`, with no key of its own, puts it at the prompt |
| `Ctrl+Shift+S` | open a tab on the host the `ssh` of this one is on |
| `Ctrl+Shift+F` | search the scrollback (`Alt+C` case, `Alt+W` whole words, `Alt+R` regex) |
| `Ctrl+Alt+Shift+F` | search every tab, and go to the line |
| `Shift+PageUp`, `Shift+Home` | scroll back |
| `Ctrl+Shift+Left`, `Ctrl+Shift+Right` | go to the prompt before, after |
| `Ctrl+Shift+O` | copy the last command's output |
| `Ctrl+Shift+K` | forget the scrollback |
| `Ctrl++`, `Ctrl+-`, `Ctrl+0`, `Ctrl` and the wheel | the size of the text |
| `Ctrl+,` | the settings, where every key can be changed |

`Ctrl` and a click opens a link, or a path in your editor at the line written after it. A click in the line you are
typing puts the cursor there. A right click can extend the selection or paste instead (`right-click`). `Ctrl` with `Backspace` or `Delete` deletes one word, and of a path one piece. `Shift` keeps the mouse from a program that asked for it. `Alt` selects a
block.

A tab or a pane that `ssh`, `mosh` or a shell in a container leads elsewhere says where, in a colour that each host keeps
(`host-colours`). The menu of its tab gives the host another colour or marks it as production: a red line, and every paste asks
first. A rule can be for many hosts at once:

```toml
[hosts."prod-*"]
colour = "red"
production = true
```

Files dropped on a tab that `ssh` leads to a host are sent into the folder you are in there, after a question. A right click on a
path there downloads it into your downloads folder, and on the host can open its files in your file manager.
`Open sftp to the host this one is on`, in `Ctrl+Shift+P`, is a prompt of `sftp` in a tab. All of it goes through the `scp` and
`sftp` of your system, with the user, port, key and jump hosts the `ssh` was started with; a password, where one is needed, is asked
for again.

While you read back through a long output, its command stays at the top right and a press on it goes to where it began. What was
written meanwhile is counted at the bottom, and a press there goes to the end. The right click runs a command again, by putting it at the
prompt for you to send, and copies it with its output as Markdown.

`Save the tab as a layout`, in `Ctrl+Shift+P` or by a right click on `+`, keeps its panes, their folders and what runs in them
in `~/.config/vibeterm/layouts/`, and opens it all again from the same two places.

The tabs you are not on have a background each; `tabs = "lines"` parts them by lines instead.

The scroll bar is there while you scroll or point at it; `scrollbar` keeps it or leaves it out.

Going between prompts, copying output and the marks beside prompts need a shell that says where its prompts
are (OSC 133). fish does by itself, and vibeterm teaches bash and zsh as it starts them, without touching their
files; `shell-marks = false` leaves them alone.

### What is asked, and what is never done

- **A paste that would run at once, or hides characters, is shown before it goes anywhere.**
- **A path is given to your editor as it is, never to a shell**, and only if it is there. Of a file that might
  run as a program, only the folder is opened.
- **ssh is yours.** The hosts of `~/.ssh/config` are found by `Ctrl+Shift+P`. A link to a host asks first and can
  name nothing but a user, a host and a port. Nothing is copied to a host but the files you
  send, nothing is run on it, and no password is seen or kept. A second tab to the same host leaves out forwarded ports and agents, and refuses to repeat an option that
  runs a command. A connection that fails keeps its tab, and `Enter` tries again.
- **A program on another host cannot name files on yours**, for pictures or for paths.
- **The prompt of `sudo` is drawn with a lock and a dot for each letter**, and only where the kernel says the program
  asking runs as root. What you type goes to it alone; vibeterm keeps the count, not the letters.

## Settings

`Ctrl+,` opens them. They are kept in `~/.config/vibeterm/config.toml`, which is taken up as soon as it is
saved; whatever it leaves out keeps its default. `man vibeterm-config` lists every key.

A key may also be several strokes one after another, as `ctrl+a>c`, written in the file.

Typing in the settings finds one by its name, and striking a chord finds what it does. `Changed` lists only what you set. What
the right-click menu offers is picked there too, with the menu shown beside it.

```toml
theme = "vibe-dark"

[font]
family = "JetBrains Mono"
interface = "Inter"       # tabs and settings
size = 12
hinting = "desktop"       # or none, slight, full, strong
ligatures = false
features = "zero, ss01"
weight = 400
line-spacing = 0

[window]
columns = 110
lines = 32
padding = 8

[cursor]
shape = "beam"
motion = "glide"          # none, glide, trail

[keys]
open-tab = ["ctrl+shift+t", "ctrl+a>c"]   # or Ctrl+A, then C

[terminal]
scrollback-lines = 10000
editor = "nvim"           # or "code", or "ed {path}:{line}"
smooth-scrolling = true

[send]
"shift+enter" = "\u001b\r"

[labels]                  # what else is labelled on screen
issue = { pattern = '#(\d+)', address = 'https://example.org/issues/{}' }
```

## Themes

vibeterm ships `vibe-dark`, `vibe-light` and a dozen well-known ones: Carbonfox, Catppuccin, Dracula, Everforest,
Gruvbox, Kanagawa, Nord, Rosé Pine, Ruby Plum, Solarized, Tokyo Night. `theme = { dark = "vibe-dark", light
= "vibe-light" }` follows the desktop.

A theme of your own is a file in `~/.config/vibeterm/themes/`, named by its file name. The settings copy one
there to start from.

## Contributing

[`CONTRIBUTING.md`](CONTRIBUTING.md) says how a change is written and checked.

## Licence

GNU Affero General Public License, version 3 or later.
