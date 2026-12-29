# Roadmap

Open work only. An item is cut when it lands, never ticked; what it established goes into
`.claude/rules/`, and what it left over becomes an item of its own. The design behind an item is in the
rules file it names, under *Decided*.

`- [M] text`: complexity first, then what is to be built.

| Complexity | Meaning |
|---|---|
| `S` | one function or file, a test beside it |
| `M` | several modules of one crate, or a design choice inside it |
| `L` | several crates, a new subsystem or open-ended work |

The milestones are in order, and so are the items within each.

## 1. Lived in

What only use on real desktops shows. Done when nothing here is a guess any more.

- [M] The window tested in a compositor hosted without a screen, by the gate. It was driven by hand in
  KWin's virtual output: keys, pointer, resizing, scale, the clipboard, notifications. Nothing in the tree
  repeats it.
- [S] Other compositors: Mutter, Sway, Hyprland, niri. Only KWin was tried, and so were tabs dragged between
  windows, which go another way where `xdg_toplevel_drag_manager_v1` is missing.
- [S] Input methods with a real one (Fcitx, IBus), composing and all. The protocol is spoken and was tried
  with none.
- [S] Dragging files in from a file manager, tried by hand.
- [S] More harness sessions recorded: Codex, Gemini CLI, OpenCode, and a long one of Claude Code with
  pictures. One of Claude Code's first screen is kept (`harnesses.md`).
- [S] Asking the harnesses that go by a terminal's name to know vibeterm's.
- [S] `vttest`, with what fails and why written down as `esctest`'s is (`terminal.md`).
- [S] The latency on a real display, at its own rate, beside other terminals.

## 2. Released

The recipes are in `packaging/`. The DEB, the RPM, the tarball and the Arch package of a release were each
built and installed in a container by hand; the workflows that do it have not run yet.

- [S] The `packages` and `release` workflows run once on GitHub, and what that shows put right.
- [S] The `vibeterm-git` PKGBUILD built from `master` once this is on it, and its `.SRCINFO`.
- [S] ARM64 builds of the same packages.
- [S] A Nix flake.
- [M] The first release, 0.1.0. From then on settings and theme files are migrated, never broken.

## Later

- [S] A tab closed last brought back too; now the window goes with it.
- [S] OSC 133 for bash and zsh with nothing to set up; fish does it by itself.
- [S] A scroll that goes on after the finger leaves the touchpad.
- [S] Less memory: the fonts are read whole, and the scrollback could be packed tighter.
- [M] A screen reader told what is on screen.
- [M] A Flatpak, if a shell on the host can be had from inside the sandbox without giving up what the
  sandbox is for.
