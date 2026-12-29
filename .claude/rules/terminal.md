---
paths:
  - "crates/vibeterm-vt/**"
  - "crates/vibeterm-pty/**"
---

# The terminal

## Built

- **`Session` is a child on a pseudo-terminal.** Its size is told before the child starts, in cells and
  pixels, so a program that asks at once is answered right. When the last program on the terminal is
  gone, Linux answers a read with EIO; `Session::read` says 0, the end.
- **A child is told `TERM=xterm-256color`, `COLORTERM=truecolor` and its `TERM_PROGRAM`**, and inherits
  the rest. That `TERM` has an entry on every host one can `ssh` to; what vibeterm does beyond it is
  found by asking the terminal.
- **`Grid` is rows of `Cell` with damage by the row.** A `Colour` stays as the program said it
  (`Default`, `Indexed`, `Direct`) and is resolved while drawing, so a change of theme recolours what is
  already on screen.

## Decided

- **The parser is ours**: the state machine of DEC's VT500, as Paul Williams drew it, with OSC, DCS and
  APC strings handed over whole. It takes any split of its input alike, holds no more than a set length
  of any string, and has a fast path for runs of plain text.
- **A cell must carry more than one character.** Emoji, combining marks and Kitty's image placeholders
  are a character and what joins it. `Cell::letter` is one `char` today and does not do; the common case
  stays inline and the rest goes to a side table of the row, so a cell stays small.
- **Width is counted by grapheme cluster** where a program asks for it (mode 2027), else by character.
- **Scrollback is a ring of rows**, packed once they leave the screen and bounded by
  `scrollback_lines`. The alternate screen has none. A resize wraps lines again.
- **What is never answered**, since the answer is typed into the shell: the window's title, and the
  clipboard (OSC 52 writes; reading is refused unless the person turned it on).
- **A paste is stripped of control characters**, the end of a bracketed paste above all.
- **Everything a program sends is bounded**: string lengths, parameters, titles, links, pictures.
