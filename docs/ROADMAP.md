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

## 1. Put right

Faults read in the code, each still to be seen failing in a test of its own before it is mended.

- [S] F3 as xterm sends it, `SS3 R` and `CSI 1 ; n R` with a modifier, where the Kitty protocol is not asked for. Now it
  is `CSI 13 ~` in both, which the entry of `xterm-256color` does not know.
- [S] A folder with `#` or `?` in its name told whole by the bash and zsh we set up: they escape only `%` in OSC 7, and
  `file_in` cuts the path at either, so a new tab opens in another folder.
- [S] A Kitty picture never sent to its end gives way to a Sixel or iTerm2 one. Now `Store::arrived` adds the bytes of the
  other to it, and both are lost.
- [S] A question answered only by keys without Ctrl, Alt or Super. `Question::typed` looks at no modifier, so Ctrl+Y says yes
  to a paste that was asked about.
- [S] An accent the font lacks found in another font with its letter. `Typesetter::set` asks only for the first letter of
  a cluster, and the mark is dropped without a word.
- [S] What an input method composes drawn by cluster, and cut at the end of the row. `draw_composing` leaves out
  every mark that joins, and a text longer than the row runs on past the terminal.
- [S] The pointer without `wp_cursor_shape_manager_v1`: it is neither given a shape nor hidden while typing.
- [M] A GPU out of memory costs a frame, not the window. Only a picture is passed over for want of it; a buffer for
  what is drawn or sent ends the render thread, and the window's sessions with it.
- [M] The search off the window thread. For each letter typed it goes through the whole scrollback there, holding the
  terminal's lock, and a line that wraps without end has no bound to it.
- [S] The manual and the README put right: the settings are at version 2 and not 1, and the example for `open-tab` takes
  the chord of `fill-the-tab`.

Tests that are missing where a fault would go unseen:

- [M] A device lost while drawing: the window goes on, and gives up after so many tries.
- [M] What was closed brought back: its split, what it said meanwhile, and its end once the time is over.
- [S] Broken and cut JPEGs, and a small stream that unpacks beyond the bound, as PNG has already.
- [S] The clipboard with a peer that falls silent, sends too much or hangs up.

## 2. Lived in

What only use on real desktops shows. Done when nothing here is a guess any more.

- [S] Other compositors: Mutter, Hyprland, niri, and Sway beyond its input methods. Only KWin was tried, and so were tabs
  dragged between windows, which go another way where `xdg_toplevel_drag_manager_v1` is missing.
- [S] Input methods with IBus; Fcitx was tried in KWin with Pinyin and Anthy, in the terminal and in the palette.
- [S] Orca itself, by someone who uses it. What it is told was read back over AT-SPI by a script.
- [S] Longer harness sessions recorded, with an account: Gemini CLI, and Claude Code at work with pictures. The first
  screens of three are kept (`harnesses.md`).
- [S] Asking the harnesses that go by a terminal's name to know vibeterm's.
- [S] The menus of `vttest` not looked at yet (`terminal.md`).

## 3. Released

The recipes are in `packaging/`. The DEB, the RPM, the tarball and the Arch package of a release were each
built and installed in a container by hand; the workflows that do it have not run yet.

- [S] The `packages` and `release` workflows run once on GitHub, and what that shows put right.
- [S] The `vibeterm-git` PKGBUILD built from `master` once this is on it, and its `.SRCINFO`.
- [S] ARM64 builds of the same packages.
- [S] A Nix flake.
- [S] The Flatpak on Flathub, which builds without a network and so wants a list of every crate beside the manifest.
- [M] Profile-guided builds for every package and for an install from source: built once to measure, trained, and
  built again by what was seen, in one script the recipes share. What it trains on needs no window: the recorded sessions
  and the text of the parser's bench, and frames drawn off screen where there is a Vulkan device. It needs `llvm-profdata`
  of the compiler's own LLVM, and a build without it goes on as now. Kept only if the bench and `vibeterm latency` say it is
  faster.
- [S] The version in the AppStream metainfo held to the workspace's by the test that holds the recipes, and `rpmlint`
  able to fail the workflow, with what it is wrong about filtered by name.
- [S] A screen reader tried with the Flatpak, whose permissions do not name the accessibility bus.
- [M] The first release, 0.1.0. From then on settings and theme files are migrated, never broken.

## 4. What others have

What people coming from kitty, Ghostty, WezTerm, foot or Konsole will look for and not find, the most used first.

- [S] `--app-id`, `--title` and a size in cells on the command line, for the rules of a compositor.
- [S] A tab given a name of one's own, which no title replaces.
- [M] The scrollback, or the last command's output, opened in the editor or written to a file.
- [M] A search by regular expression, and switches for case and whole words.
- [L] Windows, tabs, splits and folders brought back at the next start, where the settings ask.
- [L] A running vibeterm told what to do from the command line: open a tab, split, send text, go to a tab, list them.
  The socket of `joining` takes only a launch now. What a program inside the terminal may ask is to be decided first.
- [M] Fingers on a touchscreen: a tap, a scroll, a selection. Only the pointer and the keyboard are heard.
- [M] What is typed sent to several panes at once, with a sign on each that hears it.
- [S] The ground behind a see-through window blurred, where the compositor offers it.
- [S] XTSMGRAPHICS answered, so that a program learns how large a Sixel and how many colours may be, and `Setulc`
  among the capabilities told by XTGETTCAP, since coloured underlines are drawn.

## Later

- [L] Profiles: a shell, a font and a theme under a name.
- [L] A window that drops down from the edge of the screen by a chord.
- [M] The other axes of a variable font, as width, slant and optical size. Only the weight is set.
- [M] Kitty pictures placed relative to another, once a program met uses it.
- [L] Colours managed by the compositor, for wide-gamut displays.
- [S] A tab closed last brought back too; now the window goes with it.
- [S] The settings read to a screen reader as a whole page; now only what has the keys is.
