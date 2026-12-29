---
paths:
  - "crates/vibeterm-image/**"
  - "crates/vibeterm-vt/**"
  - "crates/vibeterm-render/**"
---

# Pictures

## Built

`Picture` is RGBA of a checked size: `Picture::from_rgba` refuses a side of zero or over the longest one
allowed before any length is multiplied, and bytes that are not as many as the size says.

## Decided

- **Three protocols, one store.** Kitty graphics first, since that is what harnesses use; then Sixel and
  iTerm2's inline images. Each becomes pictures and placements, and nothing after that knows which it
  was.
- **Kitty's Unicode placeholders come with the first version, not after it.** Claude Code draws with
  them. A cell holding U+10EEEE names its picture by its foreground colour and its row and column by
  combining marks, so the picture moves, scrolls and is erased as text is. This is why a cell must carry
  joined characters (`terminal.md`).
- **Decoding is off the window and render threads.** A cell shows its background until its picture is
  there.
- **PNG and JPEG by pure Rust decoders**, told the most they may allocate before they begin. Sixel is
  ours.
- **A picture named by a file is read only if it is a regular file**, never a device or a pipe, and never
  over the size allowed. A temporary file is deleted after only where the protocol lets one be: in a
  temporary folder and named for it. An answer never says more than that it failed.
- **A budget for each session**, on the GPU and off it. The picture unseen for longest goes first.
