---
paths:
  - "crates/vibeterm-vt/**"
  - "crates/vibeterm-pty/**"
---

# The terminal

## The child

- **`Session` is a child on a pseudo-terminal.** Its size is told before the child starts, in cells and
  pixels, so a program that asks at once is answered right. It ends when its child does, though something
  else still holds the terminal.
- **A child is told `TERM=xterm-256color`, `COLORTERM=truecolor` and its `TERM_PROGRAM`**, and inherits
  the rest but the activation token. That `TERM` has an entry on every host one can `ssh` to; what vibeterm
  does beyond it is found by asking the terminal. An entry of our own was weighed and passed over: it
  would be missing on every other host.
- **A child ignores no signal because vibeterm was started ignoring it.** A script starts what it puts in
  the background deaf to SIGINT, and that is inherited through `exec`. A handler is not, so
  `give_none_ignored` puts one over each ignored signal.

## The parser and the screen

- **The parser is ours**: the state machine of DEC's VT500, as Paul Williams drew it, with OSC, DCS and
  APC strings handed over whole. It takes any split of its input alike, holds no more than a set length
  of any string, and has a fast path for runs of plain text.
- **A `Cell` is 16 bytes** and holds one `char`. What joins it, its link and the colour of its underline are
  in `More`, a side table of the row, which `has_more` says to look in.
- **A `Colour` stays as the program said it** (`Default`, `Indexed`, `Direct`) and is resolved while drawing,
  so a change of theme recolours what is already on screen. What a program set by OSC 4 or 10 to 12 lies
  over the theme and outlives a change of it.
- **Width is counted by grapheme cluster** where a program asks for it (mode 2027), else by character.
- **Scrollback is rows packed** as they leave the screen (`Packed`), bounded by the lines kept. The
  alternate screen has none. A resize wraps lines again, and a `Mark` carries the cursor and the pictures
  to where their text went.
- **A shell that marks its prompts (OSC 133)** leaves `Marks` on the rows, with the code and the time of a
  command that ended, which go with them into the scrollback and over a resize. By them one goes from prompt
  to prompt, takes a command's output, sees beside a prompt how its command went, and is told when a long one
  ends. A new prompt also ends the progress and the work of a program that died without saying so.
- **Where the view stands is a line and a part of one.** `Glide` eases it toward where a scroll went, by the time
  it is told, and `scroll_finely` moves it by a finger's width. What is typed goes to the end at once
  (`show_the_end`), and output never glides.
- **A line has a number that never changes** while it is kept, so a selection, a match or a picture holds
  its place while more is written.
- **What is never answered**, since the answer is typed into the shell: the window's title, the clipboard
  (OSC 52 writes, and reading is passed over), and the checksum of a rectangle, which reads the screen.
- **A paste is stripped of control characters**, the end of a bracketed paste above all.
- **Everything a program sends is bounded**: string lengths, parameters, titles, links, pictures.

## Tests

- `random.rs` writes mutated sequences and pieces of a recorded session at a terminal that is resized,
  scrolled, searched and selected in. `VIBETERM_RANDOM_SECONDS` runs it for longer.
- `recorded.rs` replays each session in `tests/recorded`, in pieces of several sizes, and compares the
  screen with the one kept beside it.

**`esctest`** (ThomasDickey/esctest2, 2026-12-29, as `xterm`, VT level 4, DEC's margins): 406 pass and 190
fail. It reads the screen by the checksum above, so a driver of its own answered that for the run. What
fails, and why it stays:

| Tests | Why |
|---|---|
| rectangles: DECCARA, DECCRA, DECERA, DECFRA, DECRARA, DECSERA | VT420 commands; we say VT220, and no program met uses them |
| colours as CIE, TekHVC and RGBi, special colours (OSC 5) | nothing met uses them |
| window commands: move, iconify, maximize, a size | a program does not manage the person's window |
| titles read back, title modes | never answered |
| DECCOLM, DECSCL, the levels in DA | no 132-column switch and no older terminals played |
| ISO protection (SPA, EPA) | DEC's protection is kept, the other is not met |
| SGR read back | asked by a sequence of xterm's own |

`vttest` was not run.
