---
paths:
  - "crates/xtask/**"
  - ".cargo/**"
  - ".config/**"
  - ".github/**"
  - "fuzz/**"
  - "Cargo.toml"
  - "rust-toolchain.toml"
  - "rust-formatter.toml"
  - ".claude/settings.json"
---

# The gate, the checks and the profiles

## `cargo xtask`

`crates/xtask` is the repository's checks. It reaches no workspace crate, so a broken terminal never
stops the gate from building. `check` runs the format check, the advisories, clippy and the tests, from
the quickest to the slowest, and never rewrites what it checks. A missing tool is named before any
step runs. `flatpak-sources` writes `packaging/flatpak/cargo-sources.json` from `Cargo.lock`, held in
step by `the_flatpak_crate_list_matches_the_lock_file`. A new step goes in `task.rs`, `USAGE` and
`.github/workflows/ci.yml`.

What reads the tree runs as tests of its `suite`: `comments`, `manifests`, `layering`, `packages`,
`processor`, `rules`, `trained` and `workflows`. A
rule a machine can check becomes one of these: a library function returning findings, a test over the
tree, and tests over inputs that break it. `trained` runs `packaging/trained.sh` with a stub of every tool.

## Tests

- **Tests run through `cargo nextest run`, never `cargo test`**: each is a process of its own.
  `.config/nextest.toml` ends one that runs two minutes.
- **A test that needs the outside world passes over itself without it**, and a variable set to
  `required` makes that a failure: `VIBETERM_VULKAN_TESTS` (a Vulkan device; llvmpipe will do),
  `VIBETERM_FONT_TESTS` (a monospace font, and Noto Color Emoji) and `VIBETERM_WINDOW_TESTS` (KWin and
  `dbus-run-session`). CI sets all three.
- **The window is tested whole** (`crates/vibeterm/tests/windows.rs`): each test has a KWin of its own that no one
  sees, in a folder that is its home, its settings and its sockets (`Hosted`). `Hands` types and points through KWin's
  fake input, and what came of it is read from files the program inside writes. KWin tells when a window has the keys;
  nothing typed before that arrives. They pass with KWin 5.27 and 6.

## Fuzzing

`fuzz/` is a workspace of its own with its own `Cargo.lock`, so that neither nightly nor libFuzzer reaches the
build or the gate. It is run by hand, from the root, by `cargo-fuzz`:

```
mkdir -p fuzz/corpus/terminal fuzz/corpus/picture
cargo +nightly fuzz run terminal fuzz/corpus/terminal fuzz/seeds/terminal crates/vibeterm-vt/tests/recorded -- -max_total_time=60
cargo +nightly fuzz run picture fuzz/corpus/picture fuzz/seeds/picture -- -max_total_time=60
```

- **`terminal`** reads bytes as a program writes them, so a recording is a seed as it is. The byte 0xff, which no
  UTF-8 holds, is followed by three that say how the terminal is used: resized, scrolled, selected in, searched.
  Twice in a row it is written itself.
- **`picture`** is a byte for the format and whether it is compressed, one for each side, then what is decoded.
- **Neither opens a file.** What is fuzzed could name one, and a temporary one is deleted once read, so a job
  that `names_a_file` is refused.
- **What it finds becomes a test** by name beside the code, and the gate holds it from then on. The corpus and
  the artifacts are not committed; a seed is added for a protocol none of them speaks.
- `tests/random.rs` of `vibeterm-vt` stays: it is in the gate, and holds many lines at once to the same read byte by byte.

## CI

`.github/workflows/ci.yml` runs on `master` and on pull requests: `format`, `audit`, `test`, with Mesa's
software Vulkan, and `packages`. Actions are held to a whole version or a commit (`workflows`). Stable Rust is
updated first, since the runner's is often a release behind and the manifests are written for the current one. It
builds for `x86-64-v2` through `RUSTFLAGS`, which overrides the `target-cpu=native` of `.cargo/config.toml`: a cached
build must run on whatever machine the next run gets.

## The processor

**What is built or installed on a machine is built for that machine**, `target-cpu=native`; only what is
handed to others is built for a baseline.

- `cargo build`, `cargo run` and `cargo install --path crates/vibeterm` take it from `.cargo/config.toml`,
  held by `what_is_built_here_is_built_for_the_processor_here`.
- **`RUSTFLAGS` in the environment replaces that file's flags, never adds to them**, and `makepkg` exports
  its own. So a recipe a person builds from adds `-C target-cpu=native` to `RUSTFLAGS` itself.
  `cargo install --git` reads no configuration of ours either, and is not offered.
- A program built so may not start on another machine: it is never uploaded or cached for one.

## Packages

- **`packaging/install.sh` is the one list of what is installed** beside the program: the desktop entry, the
  icon, the AppStream metainfo, two manuals, completions for three shells, the README and the licence.
  Every recipe calls it.
- **The manual and the completions come from the command line's own grammar**, written by the binary's build
  script. `install.sh` finds them under the build folder.
- **Recipes**: `PKGBUILD` and its `.SRCINFO` (from `master`, built `native`; its `check()` skips
  `vibeterm-vk` and `vibeterm-font` because a clean build root has no GPU or chosen fonts), `flake.nix` and
  `flake.lock` at the root (for `x86_64-linux` and `aarch64-linux`, reading `Cargo.lock` directly and
  adding `vulkan-loader` to the binary's `RUNPATH` so `libvulkan.so.1` loads without touching
  `LD_LIBRARY_PATH`), `release/PKGBUILD` (a tagged source, `native`), `release/bin/PKGBUILD` (the tarball),
  `vibeterm.spec`, `deb/build.sh`, `tarball.sh`. The last four are built for `x86-64-v3`; the DEB and the tarball
  on Debian 12, where the libc is old enough, and the RPM on Fedora.
- **The RPM names packages of Fedora**: a monospace font by their names, since `font(:lang=en)` is met by any,
  and `cargo` and `rust` unless `--without distro_rust` says the compiler is rustup's, as in `packages.yml`.
- **The DEB does not say it provides `x-terminal-emulator`**: Debian asks `-T` of one, which our command line
  does not take.
- **The Flatpak** (`flatpak/org.vibeterm.Vibeterm.yml`) builds offline from `flatpak/cargo-sources.json`
  (written by `cargo xtask flatpak-sources`). It starts every program on the host (`start_on_the_host`), in the host's
  environment, and needs the permission that takes. So it is a way to install vibeterm and no sandbox around a
  shell. The host makes the terminal the program's own, which a program that already has one could not be given. What
  runs in it cannot be looked up, so the folder and the title are those the shell says. It names its processor in
  `build-options`, `x86-64-v3` or `generic`, or `.cargo/config.toml` would build it for the builder's own.
- **Every recipe but the flake builds through `packaging/trained.sh`**, which runs the cargo command it is given, `cargo install`
  too, with a profile of what the program does most. It builds the example `training` of the binary's crate to count, runs
  it and merges what it saw. Without an `llvm-profdata` of the compiler's own LLVM, a Vulkan device or a font it says so and
  builds as ever. A profile newer than what was trained is used again, so a DEB and a tarball train once.
  - **Its flags go by `CARGO_ENCODED_RUSTFLAGS`**, since a path in `RUSTFLAGS` is parted at its spaces, and it wins
    over `RUSTFLAGS`. It trains offline where the command it is given, or `CARGO_NET_OFFLINE`, says so.
  - **`training` is an example and not a bench**, since a bench is built to unwind and with the features of the tests, and
    a profile fits only the same crates built the same way.
  - **It runs the benches themselves**, so what matters has a bench. **All of it or nothing**: code that is linked and
    never runs in training is taken for cold and built small.
  - `check()` of `PKGBUILD` has a build folder of its own, or its tests would put an untrained program in the place of
    the one that is packaged.
  - What it gave on 2026-12-30, built for `x86-64-v3`: the parser 1 to 17 %, a full scrollback searched, wrapped and read 13 to
    26 % and copied 85 %, a frame 2 to 11 %; through a window, a harness 440 to 477 MB a second and many languages 395 to
    475. A PNG takes a fifth longer and a JPEG a twentieth. From a key to its presentation nothing changed that could
    be measured. The program is 4 % smaller.
- **The version is said once**, in the root manifest. A test holds the recipes and the AppStream metainfo to it, and a tag that disagrees
  is refused.
- `packages.yml` builds each, lints it, installs it in a clean container and runs it. `release.yml` does the
  same for a `v*` tag and drafts a release with the checksums and the recipes that carry them.

## Profiles

- `dev` optimizes every dependency, and `vibeterm-vt`, `vibeterm-image` and `vibeterm-font` a little, since a
  terminal that parses at `opt-level = 0` cannot be judged by using it. `swash` goes without checks for overflow, as it
  ships: it counts on wrapping where a font is damaged.
- `release` is one codegen unit with fat LTO, and keeps no path of the machine that built it.
- `profiling` is `release` with symbols.
