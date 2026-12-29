# AGENTS.md

The guidance for this repository is in [`CLAUDE.md`](CLAUDE.md): what the project is, its crates,
what the layering protects and the commands. The design of each part is in `.claude/rules/`, one
file a subject; the table at the top of `CLAUDE.md` says which file covers which code. Read the ones
for the code you touch before changing it.

What holds everywhere:

- No comments, in any language. A test refuses them.
- `rust-formatter`, never `cargo fmt`. `cargo nextest run`, never `cargo test`.
- `cargo xtask check` passes before a push.
- A change that makes a rule false changes the rule in the same commit.
- A finished roadmap item is cut from `docs/ROADMAP.md`, never ticked.
