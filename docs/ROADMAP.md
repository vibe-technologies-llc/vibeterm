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

- [S] `vibeterm latency` measured again on a quiet machine: the loop that draws has changed since (faults of the GPU
  mended, saved windows, typing into several panes).
- [S] Other compositors: Mutter, Hyprland, niri, and Sway beyond its input methods. Only KWin was tried, and so were tabs
  dragged between windows, which go another way where `xdg_toplevel_drag_manager_v1` is missing.
- [S] An idle window that wakes for nothing: a thread of the D-Bus library looks around twice a second while the desktop is
  heard, seen by counting the context switches of each thread.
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
- [S] ARM64 builds of the same packages.
- [S] The Flatpak on Flathub. The crates are listed beside the manifest and the build was tried without a network, by hand
  in a container; `flatpak-builder` itself has not run it since, and nothing was submitted.
- [M] Profile-guided builds for every package and for an install from source: built once to measure, trained, and
  built again by what was seen, in one script the recipes share. What it trains on needs no window: the recorded sessions
  and the text of the parser's bench, and frames drawn off screen where there is a Vulkan device. It needs `llvm-profdata`
  of the compiler's own LLVM, and a build without it goes on as now. Kept only if the bench and `vibeterm latency` say it is
  faster.
- [S] A screen reader tried with the Flatpak, whose permissions do not name the accessibility bus.
- [M] The first release, 0.1.0. From then on settings and theme files are migrated, never broken.

## 3. What others have

What people coming from kitty, Ghostty, WezTerm, foot or Konsole will look for and not find, the most used first.

- [L] A running vibeterm told what to do from the command line: open a tab, split, send text, go to a tab, list them.
  The socket of `joining` takes only a launch now. What a program inside the terminal may ask is to be decided first.

## Later

- [L] Profiles: a shell, a font and a theme under a name.
- [L] A window that drops down from the edge of the screen by a chord.
- [M] The other axes of a variable font, as width, slant and optical size. Only the weight is set.
- [M] Kitty pictures placed relative to another, once a program met uses it.
- [L] Colours managed by the compositor, for wide-gamut displays.
- [S] A tab closed last brought back too; now the window goes with it.
- [S] The settings read to a screen reader as a whole page; now only what has the keys is.
