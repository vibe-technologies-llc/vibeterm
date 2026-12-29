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

## Later

- [M] Sixel and iTerm2's inline images.
- [M] Ligatures.
- [M] Splits within a tab.
- [M] Shell integration by OSC 133: going from prompt to prompt, selecting one command's output.
- [M] A screen reader told what is on screen.
- [S] A desktop entry, an icon and the terminfo question, then packages for Arch, Fedora and Debian.
- [M] A first release.
