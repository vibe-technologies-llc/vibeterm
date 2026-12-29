---
paths:
  - "crates/vibeterm-image/**"
  - "crates/vibeterm-vt/**"
  - "crates/vibeterm-render/**"
---

# Pictures

## Built

- **`Picture` is RGBA of a checked size**: `Picture::from_rgba` refuses a side of zero or over the longest one
  allowed before any length is multiplied, and bytes that are not as many as the size says.
- **Kitty graphics**: sending in pieces, compressed or not, as bytes, a file, a temporary file or shared
  memory, in RGB, RGBA and PNG; placing with a crop, a size in cells, an offset and a depth; deleting by
  every letter; the query; answers as quiet as asked for.
- **Unicode placeholders.** A cell holding U+10EEEE (`PLACEHOLDER`) names its picture by its foreground
  colour and its row and column by combining marks, so the picture moves, scrolls and is erased as text is.
- **Decoding is off the window and render threads**, on the reader's own with the lock let go
  (`latency.md`), so what a program writes after a picture finds it there.
- **PNG by a pure Rust decoder**, told the most it may allocate before it begins.
- **A picture named by a file is read only if it is a regular file**, never a device or a pipe, and never
  over the size allowed. A temporary file is deleted after only where the protocol lets one be: in a
  temporary folder and named for it. An answer never says more than that it failed.
- **A budget for each session**, in the `Store` and again on the GPU. The picture unseen for longest goes
  first.

## Decided

- **Three protocols, one store.** Sixel and iTerm2's inline images come next. Each becomes pictures and
  placements, and nothing after that knows which it was. Sixel is ours, and JPEG a pure Rust decoder.
- **Animation is not taken up** until something asks for it.
