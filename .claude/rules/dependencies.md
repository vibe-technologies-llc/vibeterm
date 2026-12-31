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
  pointers, which the Rust backend does not have. So `vibeterm-vk` takes the connection and the surface by
  `wayland-client`'s own types.

- **libFuzzer**, C++, through `libfuzzer-sys`, in `fuzz/` alone: a workspace apart, which nothing shipped or checked
  by the gate builds.

Choices, each with what was passed over:

- **Our own escape-sequence parser.** `vte` 0.15 swallows APC strings, and Kitty graphics are APC
  strings. `alacritty_terminal` brings that parser and a grid that is not ours to shape.
- **Fonts are found by us**: `fontconfig-parser` reads fontconfig's files, and `sfnt.rs` the few tables wanted
  of each font, in parallel. `fontdb` was used first and took 407 ms for 3200 faces where this takes 34, and
  it keeps only the first family fontconfig prefers. `fontique` binds libfontconfig.
- **`simdutf8`** tells whether long runs are UTF-8, several times faster than the standard library, which is asked again
  where it says no, to learn how far they are.
- **`swash`** for metrics and rasterizing, and **`skrifa`**, which it is built on, for the two hinters
  that `fitted.rs` joins and `swash` does not offer.
- **`harfrust`** for shaping, which reads a font's tables with the crate `skrifa` does. The shaper of `swash` has no end to the work it takes on: two fonts in
  a hundred with damaged tables kept it busy for good. `harfrust` gives up on its own.
- **`pty-process`** starts a child on a pseudo-terminal behind a safe API, over `rustix`. Doing it here
  would take an `unsafe` step between fork and exec.
- **`clap`** for the command line. **`toml`** for settings and themes.

- **`kbvm`** reads keymaps and compose files in pure Rust; `xkbcommon` binds the C library.
- **`wayland-cursor`** reads the desktop's cursor theme in pure Rust where `wp_cursor_shape_manager_v1` is
  absent, rather than linking libwayland-cursor.
- **`accesskit`** and **`accesskit_unix`** speak to screen readers in pure Rust, and are started only once the desktop
  reports accessibility enabled (`News::IsReadAloud`). They bring a `zbus` of an older major version beside ours, whose
  helper crates the audit calls unmaintained since they went into the newer one, and whose `blocking` 1.7.0 pool wakes
  its idle worker every 500 ms once used; deferring `Voice` keeps it off idle windows while no screen reader runs.
  Speaking AT-SPI ourselves would be a few thousand lines.
- **`zbus`** for notifications, their presses, the desktop's light or dark, reduced motion and accessibility status,
  without its proxies: a few calls and signals need none, and one `zbus::block_on` drives both sending and listening
  without spawning a helper thread. `futures-core` names the trait its streams have.
- **`toml_edit`** changes a settings file and keeps its comments; **`serde_ignored`** says which keys nobody read.
- **`png`**, **`zune-jpeg`**, **`flate2`** and **`base64`** for pictures.
- **`parking_lot`** for locks, and for the fair one a reader hands over.
- **`signal-hook`** puts a handler over a signal inherited as ignored (`terminal.md`), behind a safe API.
- **`regex`** searches the scrollback in pure Rust and linear time; backtracking rivals (`fancy-regex`, `pcre2`) were passed over since what is searched comes from programs.
- **`clap_mangen`** and **`clap_complete`** write the manual and the completions in the binary's build script.

**`slangc`** is a tool of the build and not a crate: Arch has it as `shader-slang`, and
`.github/install-slang.sh` fetches the version CI uses, by its checksum.

No GUI toolkit: the interface is a few rectangles and lines of text, and a toolkit brings a renderer,
a loop and frames of its own.

## The crate graph

`CLAUDE.md` draws it and `ALLOWED` in `crates/xtask/tests/layering.rs` is its table. A new edge changes
both in one commit, saying why.

## The unsafe exception

`unsafe_code = "forbid"` is never downgraded locally. Excepted, in `UNSAFE_EXCEPTIONS`: `vibeterm-vk`
alone. An `unsafe` block there is one foreign call whose preconditions the types made true, so no safe
function can be called wrongly. A further exception needs the owner's approval.
