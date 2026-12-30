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
- **Sixel**, decoded by us (`sixel.rs`): its colours by RGB and by hue, repeats, and clear where nothing is
  drawn. The cursor ends under it, where it began. XTSMGRAPHICS answers its colour registers and geometry from `sixel`'s own bounds.
- **iTerm2's inline images** (OSC 1337, whole or in parts), PNG and JPEG told apart by how they begin
  (`AsItBegins`), keeping their shape in the room they are given.
- **Three protocols, one store.** Each becomes a `Command`, then a picture and a placement, and nothing after
  that knows which it was.
- **Decoding is off the window and render threads**, on the reader's own with the lock let go
  (`latency.md`), so what a program writes after a picture finds it there.
- **PNG and JPEG by pure Rust decoders**, told the most it may allocate before it begins. The sides their headers
  claim are held to those of a `Picture` before anything is decoded, and bytes are counted before they are widened to RGBA.
- **A picture named by a file is read only if it is a regular file**, never a device or a pipe, and never
  over the size allowed. A temporary file is deleted after only where the protocol lets one be: in a
  temporary folder and named for it. Shared memory is deleted only when it was just written and holds the picture it was said to. An answer never says more than that it failed.
- **A budget for each session**, in the `Store` and again on the GPU. The picture unseen for longest goes
  first.

## Decided

- **Animation is not taken up** until something asks for it.
