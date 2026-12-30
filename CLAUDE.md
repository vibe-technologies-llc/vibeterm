# CLAUDE.md

Rules live in `.claude/rules/` and load where their `paths:` match:

| File | Scope | Covers |
|---|---|---|
| `rust-style.md` | always | formatting, imports, the no-comment rule and its test, paragraphs, collections, tests and their names, the check that rules name code that exists |
| `errors.md` | always | the `thiserror` architecture, findings against failures, the size guard |
| `dependencies.md` | `**/Cargo.toml`, `clippy.toml`, `vibeterm-vk` | version pinning, pure Rust first and the C that stays, what was passed over, the crate graph and its test, the `unsafe` exception |
| `build.md` | `crates/xtask`, `.cargo`, `.config`, `.github`, the root manifest | the gate (`cargo xtask`), nextest, CI, tests that need the outside world, the profiles |
| `latency.md` | the binary, `vibeterm-pty`, `vibeterm-vt`, `vibeterm-render`, `vibeterm-vk` | the budget, the threads, when a frame is drawn, how it is presented, how it is measured |
| `terminal.md` | `vibeterm-vt`, `vibeterm-pty` | the parser, the grid, damage, what a child is started with, what is never answered |
| `harnesses.md` | `vibeterm-vt`, `vibeterm-pty`, `vibeterm-image` | what Claude Code and its like ask of a terminal, and what each needs of us |
| `images.md` | `vibeterm-image`, `vibeterm-vt`, `vibeterm-render` | the image protocols, placeholders, decoding, budgets |
| `render.md` | `vibeterm-render`, `vibeterm-vk`, `vibeterm-font` | the Vulkan baseline, the passes, glyphs, colours |
| `wayland.md` | `vibeterm-wayland` | the protocols spoken, decorations, scale, input, the clipboard |
| `ui.md` | `vibeterm-ui` | tabs, the settings, what is asked, how the interface is drawn |
| `config.md` | `vibeterm-config`, `vibeterm-theme`, the binary | the settings file, its versions, theme files, where they are kept |

## Project

vibeterm is a terminal emulator for Wayland, rendered with Vulkan and nothing else. In order of
what wins when two of these disagree:

1. **Latency.** A key pressed is on screen at the next refresh the hardware allows.
2. **Correctness for the programs people run in it**, coding harnesses such as Claude Code first:
   their images, keys, notifications and flicker-free redraws work with nothing to configure.
3. **Throughput**, then looks: tabs, a settings panel and themes, in a window whose decorations are
   its own.

Linux and Wayland only. No X11, no server-side decorations, no OpenGL or CPU fallback renderer.

**It is young and whole**: a window with tabs, panes, a terminal, pictures, notifications, settings and themes. No
release has been made. A rules file says what the code does; what is settled and not written is under
*Decided*, and moves up in the commit that lands it.

`docs/ROADMAP.md` is the roadmap, open work only. A finished item is cut, never ticked; what it
established goes into a rules file, what it left over becomes an item of its own.

`AGENTS.md` points here for agents that do not load `.claude/rules/`.

## Architecture

```
vibeterm              bin: the command line, the loop, wiring
  ├── vibeterm-render     what is seen, turned into what the GPU draws
  │     ├── vibeterm-vk       Vulkan behind a safe API; the one crate with `unsafe`
  │     ├── vibeterm-font     finding fonts, cell metrics, shaping and rasterizing
  │     ├── vibeterm-ui       tabs, panes, chrome, settings: state and layout, no drawing
  │     └── vibeterm-vt       parser, grid, scrollback, modes, damage
  │           └── vibeterm-image    image protocols and decoding
  ├── vibeterm-wayland    connection, window, input, clipboard
  ├── vibeterm-pty        a child on a pseudo-terminal
  ├── vibeterm-config     the settings file and its migrations
  ├── vibeterm-theme      theme files and the shipped themes
  └── vibeterm-core       colours, sizes, positions, keys
xtask                 bin: the checks; reaches no workspace crate
```

`ALLOWED` in `crates/xtask/tests/layering.rs` is this graph as a table, and its tests hold it. An
edge the table allows need not be declared until code uses it.

What the layering protects:

- **The terminal knows nothing of the window or the GPU.** `vibeterm-vt` takes bytes and gives a
  `Grid` and its damage, so it is tested, fuzzed and timed with neither.
- **The interface knows nothing of the GPU.** `vibeterm-ui` says what is where; `vibeterm-render`
  draws it with the same passes as the cells.
- **Only `vibeterm-vk` holds `unsafe`** and only `vibeterm-render` and the binary reach it.
- **Only the binary knows every crate.** It owns the threads, and nothing calls back into it. One process
  holds every window (`latency.md`).

## Commands

- **`cargo xtask check` is the gate before a push**: format check, `cargo audit`, clippy with
  warnings refused, and every test. `fmt`, `audit`, `lint`, `test` and `help` are its parts.
- **Tests run through `cargo nextest run`, never `cargo test`**. One test:
  `cargo nextest run -p vibeterm-vt <name>`.
- `rust-formatter` formats, never `cargo fmt`.
- `cargo run -- doctor` says what the compositor, the GPU and the fonts offer. An agent's shell does
  not inherit the desktop session: set `WAYLAND_DISPLAY` to the socket in `$XDG_RUNTIME_DIR` first.
- `cargo run -- themes`, `cargo run -- config`: the themes, and the settings in effect.
- `cargo run --release -- latency` times keys to their presentation; `cargo bench -p vibeterm-vt` the parser
  and the scrollback, `cargo bench -p vibeterm-render` a frame.
- `cargo +nightly fuzz run terminal`, or `picture`, fuzzes what a program writes; the seeds to give it are in `build.md`.
- The build runs `slangc` (Arch's `shader-slang`); `SLANGC` names one that is not on the path.
- **To try a change, never run it in the person's session**: `kwin_wayland --virtual --socket NAME` hosts one
  unseen. Give vibeterm an `XDG_CONFIG_HOME` that is absolute, or it writes to the real settings, and a
  `HOME` and `HISTFILE` of its own, or its shell writes to the real history.

## Commits

Conventional Commits in lower case, `type(scope): imperative line`, the scope the crate without its
prefix: `feat(vt): keep a line's wrap over a resize`.
