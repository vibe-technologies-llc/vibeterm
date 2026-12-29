---
paths:
  - "crates/vibeterm-vt/**"
  - "crates/vibeterm-pty/**"
  - "crates/vibeterm-image/**"
---

# Coding harnesses

Claude Code, Codex and their like are who vibeterm is tried with first. They redraw much, ask the
terminal what it can do and act on the answers, so an answer left out costs a feature silently.

None of this is built. What follows was read out of the strings of Claude Code 2.1.358 on 2026-12-29.
It shows what the program contains, not when it uses it; look again, and watch a real session, before
building on a line.

| What it sends or asks | What it is | What it needs of us |
|---|---|---|
| `CSI > 0 q` (XTVERSION) | the terminal's name and version | an answer naming vibeterm |
| `CSI ? 2026 $ p` (DECRQM) | whether updates can be synchronized | an answer, and the mode |
| `CSI ? 1016 $ p` | whether the mouse is told in pixels | an answer, and the mode |
| `CSI ? u`, `CSI > 1 u`, `CSI > 5 u`, `CSI < u` | the Kitty keyboard protocol, asked, pushed and popped | all of it, so `Shift+Enter` is a key of its own |
| `CSI > 4 ; 2 m` | xterm's modifyOtherKeys | the older way to the same keys |
| OSC 11 | the background, to choose light or dark | an answer from the theme in effect |
| Kitty graphics, `a=q` | whether pictures can be shown | an answer to the query |
| Kitty graphics, `a=T,U=1` and `a=p,U=1` | pictures by Unicode placeholder | placeholders, not only placements (`images.md`) |
| Kitty graphics, `t=d`, `t=f`, a shared-memory name, `f=24`, `f=32`, `f=100` | the ways and formats of sending | bytes, files, shared memory; RGB, RGBA, PNG |
| OSC 9, 99, 777 and BEL | notifications | a desktop notification when the tab is not being looked at |
| OSC 9;4 | progress | progress on the tab |
| OSC 0 and 2 | the title | the tab's title |
| Focus events, bracketed paste | modes 1004 and 2004 | both |
| `wl-paste`, `wl-copy` | the clipboard, run as programs | nothing but `WAYLAND_DISPLAY` in the child's environment |

What follows from it:

- **It goes by the terminal's name in places.** Its text lists iTerm2, WezTerm, Ghostty, Kitty, Warp and
  Windows Terminal as having `Shift+Enter`, and it has a variable to force pictures on
  (`CLAUDE_CODE_FORCE_TERMINAL_IMAGES`). vibeterm answers by its own name and never passes itself off as
  another terminal; where a list leaves it out, the way is to ask for it to be added.
- **It redraws a tall region many times a second.** Synchronized updates and damage by the row are what
  keep that steady, and scrolling back while it writes must not jump.
- **A session is recorded and replayed as a test.** What a harness writes is kept as bytes beside the
  screen it should leave, so one that changed is noticed without running it.
