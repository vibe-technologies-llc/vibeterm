---
paths:
  - "crates/vibeterm/**"
  - "crates/vibeterm-pty/**"
  - "crates/vibeterm-vt/**"
  - "crates/vibeterm-render/**"
  - "crates/vibeterm-vk/**"
---

# Latency

The first aim of the project. Where another rule disagrees with this one, this one wins.

## Built

`Grid` marks the rows written and `Grid::take_damage` hands them over once.

## Decided

**The budget.** From a key arriving to its bytes written to the pseudo-terminal: the same turn of the
loop. From a program's answer arriving to the frame showing it being handed to the compositor: before
the next refresh, where the GPU can. Nothing is measured yet, and no number is claimed until
something measures it.

**Threads.**

- *The window thread* reads Wayland, turns keys into bytes and writes them to the pseudo-terminal
  itself. It never waits for the GPU, a font, a file or a lock held for longer than a copy.
- *One reader a session* reads the pseudo-terminal in large pieces, parses them and writes the grid
  under that session's lock, letting go between pieces.
- *The render thread* takes the lock, copies the damaged rows, lets go, and then builds and presents.
- *Workers* decode pictures and rasterize glyphs a frame could not wait for.

A flood in one tab may not slow a key in it: the reader yields the lock to whoever waits, so the lock
is a fair one.

**When a frame is drawn.** Only when something changed: damage, the cursor, a selection, the interface.
An idle terminal draws nothing and wakes for nothing; a blinking cursor stops blinking after a while
without a key. Output after a key is drawn at once. A flood is drawn once a refresh. A program between
the start and the end of a synchronized update (mode 2026) is not drawn until its end, or a short time
limit, so one that dies midway does not freeze the picture.

**How it is presented.** Mailbox where offered, so handing over a frame never blocks and the newest one
is shown; else FIFO with one frame in flight. One frame is in flight either way. A hidden window is
drawn for no one: the compositor's frame callback says whether it is seen.

**Memory.** A frame allocates nothing once warm. Buffers are sized to the grid and kept.

**How it is measured.** A bench of the parser over recorded output, in bytes a second. A hidden command
that types into itself and times the key to the presentation the compositor reports. Both land with the
code they time, and a change to the path of a key says what it did to them.
