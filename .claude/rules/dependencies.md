---
paths:
  - "**/Cargo.toml"
  - "clippy.toml"
  - "crates/vibeterm-vk/**"
---

# Dependencies and manifests

`crates/xtask/tests/manifests.rs` holds every manifest rule here.

- **Whole versions, only the features used.** A new dependency takes the latest, looked up with
  `cargo search` or `cargo info`. A git dependency names a `rev`.
- **Every version is pinned once in `[workspace.dependencies]`**; members write
  `foo.workspace = true`, workspace crates too. An unused pin fails.
- Members inherit `version`, `edition`, `license` and the lints. Every library sets `doctest = false`.
- New code goes in `crates/<name>/`, and its folders are exactly `workspace.members`.

## Pure Rust first

A C library only where no Rust crate covers it. What stays:

- **The Vulkan loader and driver**, through `ash` 0.38.0 (headers 1.3.281, none newer), loaded while
  running and never linked.
- **libwayland**, through the system backend of `wayland-client`: a Vulkan surface is made from its
  pointers, which the Rust backend does not have.

Choices, each with what was passed over:

- **Our own escape-sequence parser.** `vte` 0.15 swallows APC strings, and Kitty graphics are APC
  strings. `alacritty_terminal` brings that parser and a grid that is not ours to shape.
- **`fontdb`** finds fonts, reading fontconfig's files in Rust. `fontique` binds libfontconfig.
- **`swash`** for metrics, and for glyphs when they are drawn.
- **`pty-process`** starts a child on a pseudo-terminal behind a safe API, over `rustix`. Doing it here
  would take an `unsafe` step between fork and exec.
- **`clap`** for the command line. **`toml`** for settings and themes.

Weighed for what is not built, to be looked up again when it is: `kbvm` for keymaps (pure Rust, over
`xkbcommon` bindings), `harfrust` for shaping, `png` and `zune-jpeg` for pictures, `toml_edit` for
writing settings back, `slangc` run by a build script for shaders.

No GUI toolkit: the interface is a few rectangles and lines of text, and a toolkit brings a renderer,
a loop and frames of its own.

## The crate graph

`CLAUDE.md` draws it and `ALLOWED` in `crates/xtask/tests/layering.rs` is its table. A new edge changes
both in one commit, saying why.

## The unsafe exception

`unsafe_code = "forbid"` is never downgraded locally. Excepted, in `UNSAFE_EXCEPTIONS`: `vibeterm-vk`
alone. An `unsafe` block there is one foreign call whose preconditions the types made true, so no safe
function can be called wrongly. A further exception needs the owner's approval.
