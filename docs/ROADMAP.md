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

- [S] Other compositors: Mutter, Sway, Hyprland, niri. Only KWin was tried, and so were tabs dragged between
  windows, which go another way where `xdg_toplevel_drag_manager_v1` is missing.
- [M] One text input for the process and not for each window, its events led to the window they are for. By the source
  of wlroots a second window otherwise goes without an input method on Sway.
- [S] Input methods with IBus; Fcitx was tried in KWin with Pinyin and Anthy, in the terminal and in the palette.
- [S] Orca itself, by someone who uses it. What it is told was read back over AT-SPI by a script.
- [S] Longer harness sessions recorded, with an account: Gemini CLI, and Claude Code at work with pictures. The first
  screens of three are kept (`harnesses.md`).
- [S] Asking the harnesses that go by a terminal's name to know vibeterm's.
- [S] The menus of `vttest` not looked at yet (`terminal.md`).

## 2. Released

The recipes are in `packaging/`. The DEB, the RPM, the tarball and the Arch package of a release were each
built and installed in a container by hand; the workflows that do it have not run yet.

- [S] The `packages` and `release` workflows run once on GitHub, and what that shows put right.
- [S] The `vibeterm-git` PKGBUILD built from `master` once this is on it, and its `.SRCINFO`.
- [S] ARM64 builds of the same packages.
- [S] A Nix flake.
- [S] The Flatpak on Flathub, which builds without a network and so wants a list of every crate beside the manifest.
- [M] The first release, 0.1.0. From then on settings and theme files are migrated, never broken.

## Later

- [S] A tab closed last brought back too; now the window goes with it.
- [S] The settings read to a screen reader as a whole page; now only what has the keys is.
