---
paths:
  - "crates/vibeterm-vt/**"
  - "crates/vibeterm-pty/**"
  - "crates/vibeterm-image/**"
---

# Coding harnesses

Claude Code, Codex and their like are who vibeterm is tried with first. They redraw much, ask the
terminal what it can do and act on the answers, so an answer left out costs a feature silently.

What Claude Code 2.1.358 was seen to ask as it starts, in the session recorded on 2026-12-29
(`tests/recorded` of `vibeterm-vt`), and what its strings show beside that. All of it is built.

| What it sends or asks | What it is | What we do |
|---|---|---|
| `CSI > 0 q` (XTVERSION) | the terminal's name and version | answer by our own name |
| `CSI ? 2026 $ p` (DECRQM) | whether updates can be synchronized | answer, and the mode |
| `CSI ? 1016 $ p` | whether the mouse is told in pixels | answer, and the mode |
| `CSI ? u`, `CSI > 5 u`, `CSI < u` | the Kitty keyboard protocol, asked, pushed and popped | all of it, so `Shift+Enter` is a key of its own |
| `CSI > 4 ; 2 m` | xterm's modifyOtherKeys | the older way to the same keys |
| `CSI 16 t` | the size of a cell in pixels | answer |
| OSC 11 | the background, to choose light or dark | answer from the theme in effect |
| Mode 2031 | to be told when light and dark change | told, as the theme changes |
| Kitty graphics, `a=q` | whether pictures can be shown | answer |
| Kitty graphics, `a=T,U=1` and `a=p,U=1` | pictures by Unicode placeholder | placeholders (`images.md`) |
| Kitty graphics, `t=d`, `t=f`, a shared-memory name, `f=24`, `f=32`, `f=100` | the ways and formats of sending | bytes, files, shared memory; RGB, RGBA, PNG |
| OSC 9, 99, 777 and BEL | notifications | a desktop notification when the tab is not looked at, a mark on the tab |
| OSC 9;4 | progress | a line under the name of the tab or the pane and a ring on the tab, or a pill in the pane where no share is told, the taskbar's |
| OSC 7501 | what it is doing, by the Program Status Protocol: asked with `?`, then idle, working, blocked, done, failed | answered; the same bar, a mark on the tab, and a notification when it waits or is done unwatched, with a button that goes to it, withdrawn once it is looked at |
| OSC 0 and 2 | the title | the tab's title |
| Focus events, bracketed paste | modes 1004 and 2004 | both |
| `wl-paste`, `wl-copy` | the clipboard, run as programs | `WAYLAND_DISPLAY` is in the child's environment |

**OSC 7501 is what shows Claude Code at work here.** It sends OSC 9;4 only to terminals it knows by name, and
reports by 7501 to any that answers its question at the start (tried on 2026-12-29 with 2.1.358, which then
sent `idle` and `working`). `Statuses` keeps a record for each id, and the most pressing one is shown. The
specification is at superlogical.com/rex/docs/build/program-status.

What follows from it:

- **It goes by the terminal's name in places.** Its text lists iTerm2, WezTerm, Ghostty, Kitty, Warp and
  Windows Terminal as having `Shift+Enter`, and it has a variable to force pictures on
  (`CLAUDE_CODE_FORCE_TERMINAL_IMAGES`). vibeterm answers by its own name and never passes itself off as
  another terminal; where a list leaves it out, the way is to ask for it to be added.
- **It redraws a tall region many times a second.** Synchronized updates and damage by the row are what
  keep that steady, and scrolling back while it writes does not jump.
- **A session is recorded and replayed as a test.** What a harness writes is kept as bytes beside the
  screen it should leave, so one that changed is noticed without running it. Kept so far are the first screens of
  Claude Code, Codex and OpenCode, each run without an account.
