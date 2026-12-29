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

## 1. A shell in a window

Done when vibeterm can be used to build vibeterm.

- [M] The parser: DEC's state machine with UTF-8, CSI, OSC, DCS and APC, indifferent to where its input
  is split, every string bounded (`terminal.md`).
- [M] A cell that carries joined characters and stays small, with wide characters taking two
  (`terminal.md`). Before the screen, since everything after stands on it.
- [L] The screen: cursor, erasing, scrolling regions, tab stops, SGR, the alternate screen, the modes
  shells and editors use, and the answers to device queries.
- [L] The window: surface, configure, close, a plain title bar with its buttons, moving and resizing by
  its edges (`wayland.md`).
- [L] Vulkan to the window: device, swapchain, one frame in flight, and everything built again when the
  swapchain or the device is lost (`render.md`).
- [M] Glyphs: rasterizing, the atlas, fallback to other fonts for what the first one lacks.
- [S] The monospace font the desktop prefers: `fontdb` keeps only the first family fontconfig lists, so
  where that one is not installed the next is not tried, and any monospace font is taken.
- [M] Cells drawn: backgrounds, glyphs, underlines and the cursor, from the damaged rows alone.
- [M] The keyboard: keymap, compose, repeat, and the bytes xterm sends for each key.
- [M] The loop: the threads, their wakings and the fair lock (`latency.md`).

## 2. A daily terminal

- [M] Scrollback: the ring, scrolling by wheel and key, lines wrapped again on a resize.
- [M] Selection by character, word and line, the clipboard and the primary selection, and paste made
  safe.
- [M] The mouse told to programs, in cells and in pixels.
- [M] Tabs: a session each, the strip in the title bar, keys to open, close and go between them, a new
  one starting in the folder of the last (OSC 7).
- [S] A question before closing a tab where something still runs.
- [M] Fractional scale, and text sharp at every one.
- [M] Input methods.
- [M] Box drawing, blocks, braille and Powerline separators drawn by us.
- [M] Searching the scrollback.
- [S] Links: OSC 8 and those found in the text, opened with Ctrl.

## 3. At home with harnesses

Done when Claude Code runs with its pictures, keys and notifications, and nothing was configured. The
table in `harnesses.md` is the list.

- [S] The answers: XTVERSION, DECRQM, and the colours by OSC 10, 11 and 4.
- [S] Synchronized updates, with their time limit.
- [M] The Kitty keyboard protocol, every flag, and modifyOtherKeys beside it.
- [L] Kitty graphics: sending, placing, Unicode placeholders, deleting and the query (`images.md`).
- [S] Notifications by OSC 9, 99 and 777, sent to the desktop, and pressing one goes to its tab.
- [S] Progress on the tab, by OSC 9;4.
- [M] Harness sessions recorded and replayed as tests.
- [S] Asking the harnesses that go by a terminal's name to know vibeterm's.

## 4. Settings and themes

- [L] What the interface is made of: layout, text, buttons, switches, sliders, lists and text fields, all
  by keyboard too (`ui.md`).
- [L] The settings panel, written back to the file with its comments kept.
- [S] Settings and themes taken up when their files are saved.
- [S] A key in the settings nobody knows, told of with its line.
- [M] More themes shipped, and the page that shows and copies them.
- [M] Keys bound in the settings.
- [S] A light and a dark theme together, following the desktop, and programs told of the change
  (mode 2031).

## 5. Measured and proven

Each lands as soon as there is something for it to measure.

- [M] The latency from a key to its presentation, timed by a command of vibeterm's own (`latency.md`).
- [S] A bench of the parser over recorded output.
- [M] Fuzzing the parser, the screen and every picture decoder.
- [M] Drawing tests: a grid drawn by llvmpipe and compared with a picture kept, validation layers on.
- [M] The window tested in a compositor hosted without a screen.
- [M] `esctest` and `vttest`, with what fails and why written down.

## 6. Packaged and released

The first three wait for nothing but milestone 1, so that vibeterm can be installed and lived in early.
The recipes go in `packaging/`, laid out as Resonate's are, and all install the same files.

- [S] What every package installs beside the program: the desktop entry (a `TerminalEmulator`, its
  `StartupWMClass` the window's app id), the icon, the AppStream metainfo and the licence.
- [S] `vibeterm -e PROGRAM ARGS` and `--working-directory`, which desktops, file managers and
  `xdg-terminal-exec` start a terminal with, said in the desktop entry too.
- [S] Arch, from `master`: a `vibeterm-git` PKGBUILD that builds with the locked dependencies, runs the
  tests, adds `-C target-cpu=native` to `makepkg`'s `RUSTFLAGS` (`build.md`), and depends on `wayland` and `vulkan-icd-loader`, with a Vulkan driver and fonts for it to find.
  The loader is opened while running, so no tool that reads the program's links will name it.
- [S] Man pages for the command and for the settings file, and completions for bash, zsh and fish, written
  from the command line's own grammar so no package keeps a second list.
- [S] The terminfo question: stay with `xterm-256color`, or ship an entry of vibeterm's own and an answer for
  hosts that lack it. Staying is the recommendation, since it works over `ssh` everywhere.
- [M] Arch, from a release: a `vibeterm` PKGBUILD on the tagged source, built `native` as above, and a
  `vibeterm-bin` one on the `x86-64-v3` package, both for the AUR, with their checksums filled in by the release.
- [M] Fedora: an RPM spec, built in a Fedora container.
- [M] Debian and Ubuntu: a `.deb`, built on the oldest release supported so that its libc is old enough.
- [S] A tarball of the program and its files, for any other distribution.
- [M] Packages checked in CI: each one built, linted (`namcap`, `rpmlint`, `lintian`), installed in a clean
  container, and `vibeterm --version` run from it.
- [M] The release: a `vX.Y.Z` tag builds every package for `x86-64-v3`, with checksums, into a draft GitHub
  release. The version is said once, in the root manifest, and a tag that disagrees is refused.
- [S] ARM64 builds of the same packages.
- [S] A Nix flake.
- [M] The first release, 0.1.0. From then on settings and theme files are migrated, never broken.

## Later

- [M] Sixel and iTerm2's inline images.
- [M] Ligatures.
- [M] Splits within a tab.
- [M] Shell integration by OSC 133: going from prompt to prompt, selecting one command's output.
- [M] A screen reader told what is on screen.
- [M] A Flatpak, if a shell on the host can be had from inside the sandbox without giving up what the
  sandbox is for.
