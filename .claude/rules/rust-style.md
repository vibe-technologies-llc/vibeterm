# Rust style

Strict: a violation is a defect.

## Formatting

- **`rust-formatter`, never `cargo fmt` or `rustfmt`**; `--check` is read-only. It formats the
  manifests too. `rust-formatter.toml` puts it on nightly, while `rust-toolchain.toml` keeps cargo on
  stable.
- Imports: `std`, external, `crate`; one `use` per root crate.
- Edition 2024 and its idioms; no `rust-version`.

## Comments

**Never write a comment**, invariants, protocol quirks and footguns included. Name the value, type the
constraint, extract the step, and put design in these files.

`no_source_in_the_workspace_carries_a_comment` (`crates/xtask/tests/comments.rs`) refuses one in any
`.rs`, `.slang`, `.toml`, `.sh`, `.yml` or `.nix` of the tree, and in the recipes, desktop entry, XML and manual pages of
`packaging/`. A new source language is added to `Tongue`
before its first file lands.

## Paragraphs

Statements are grouped by kind with a blank line between groups: the bindings, then the assertions,
then the next bindings. The subject under work is bound in a paragraph of its own. The flow of the
data wins where that reads better.

## Collections and sync

- **`parking_lot`, never `std::sync`'s `Mutex` or `RwLock`**: `clippy.toml` disallows both.
- **`ahash` only where no key comes from outside.** What a program sends (image ids, links, titles)
  is from outside and keeps the standard hasher.
- `BTreeMap` where the order is shown, as in the themes.

## Tests

- A test's name is a sentence saying what holds: `nothing_is_written_outside_the_grid`.
- Unit tests sit in a `tests` module beside the code. A crate's integration tests are one binary,
  `suite`, a module a file.
- A test pinning a rule owes an input that breaks it.

## Rules name code that exists

`every_name_a_rule_spells_as_code_is_written_in_the_source` (`crates/xtask/tests/rules.rs`) reads every
backticked name in `CLAUDE.md` and these files that is spelled as code is, and fails when no source
holds it. A name of another program or a protocol sits in the test's `WRITTEN_BY_OTHERS`, and one
listed there that no rule uses fails too. So what is under *Decided* is told in prose and names no
code.
