# Contributing

A dropped key is a defect in vibeterm, and so is a late frame. A change is held to both.

## Before you start

- What is planned is in `docs/ROADMAP.md`. For something larger than a fix, open an issue first, so
  the shape can be agreed before the work is done.
- `CLAUDE.md` is the map of the project. The design of each part is in `.claude/rules/`, one file a
  subject. Read the one for the code you touch; a change that makes a rule untrue changes the rule in
  the same commit.

## What you need

- Stable Rust, and nightly `rustfmt` for the formatter
- [`rust-formatter`](https://github.com/vibe-technologies-llc/rust-formatter),
  [`cargo-nextest`](https://nexte.st) and `cargo-audit`
- libwayland with its headers, and `pkg-config`
- `slangc`, on the path or named by `SLANGC`

## Writing the change

- No comments, in any language. What one would say goes into a name, a type or a function, and what
  belongs to the design goes into `.claude/rules/`. A test refuses a comment anywhere in the tree.
- Errors are a `thiserror` enum per crate, a variant for each failure carrying its typed values.
- `unsafe` lives in `vibeterm-vk` alone.
- A settings or theme file that loads today loads tomorrow: a change of format ships with a migration
  and a test of the older shape.
- A dependency is written with its full version, at the latest release, with only the features the
  code uses, and a pure Rust crate is chosen over one that builds C.

## Checking it

`cargo xtask check` runs the format, the advisories, clippy and every test, and is the gate before a
change lands. Tests run through `cargo nextest run`.

Commit messages are Conventional Commits in lower case: `fix(wayland): keep the size over a tile`.
