---
paths:
  - "crates/xtask/**"
  - ".cargo/**"
  - ".config/**"
  - ".github/**"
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
step runs. A new step goes in `task.rs`, `USAGE` and `.github/workflows/ci.yml`.

What reads the tree runs as tests of its `suite`: `comments`, `manifests`, `layering`,
`processor` and `rules`. A
rule a machine can check becomes one of these: a library function returning findings, a test over the
tree, and tests over inputs that break it.

## Tests

- **Tests run through `cargo nextest run`, never `cargo test`**: each is a process of its own.
  `.config/nextest.toml` ends one that runs two minutes.
- **A test that needs the outside world passes over itself without it**, and a variable set to
  `required` makes that a failure: `VIBETERM_VULKAN_TESTS` (a Vulkan device; llvmpipe will do) and
  `VIBETERM_FONT_TESTS` (a monospace font, and Noto Color Emoji). CI sets both.

## CI

`.github/workflows/ci.yml` runs on `master` and on pull requests: `format`, `audit` and `test`, the last
with Mesa's software Vulkan. Actions are pinned to a whole version. Stable Rust is updated first, since
the runner's is often a release behind and the manifests are written for the current one. It builds for
`x86-64-v2` through `RUSTFLAGS`, which overrides the `target-cpu=native` of `.cargo/config.toml`: a cached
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

## Profiles

- `dev` optimizes every dependency, and `vibeterm-vt` and `vibeterm-image` a little, since a terminal
  that parses at `opt-level = 0` cannot be judged by using it.
- `release` is one codegen unit with fat LTO, and keeps no path of the machine that built it.
- `profiling` is `release` with symbols.
