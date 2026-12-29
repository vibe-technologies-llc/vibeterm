---
paths:
  - "crates/vibeterm-ui/**"
---

# The interface

- **`vibeterm-ui` is state and layout.** It takes events and a size and gives a list of `Shape`: rectangles,
  lines of text and icons, each with a colour out of the theme. It never draws, so it is tested without a
  GPU. A `Sketch` gathers them.
- **Drawn with the cells' passes and the cells' font**, in the same frame. No toolkit
  (`dependencies.md`).
- **`Tabs` is never empty.** A tab opens beside the focused one and takes the focus. Closing the focused one
  focuses whichever takes its place. Closing the last says `Closed::TheLast` and changes nothing: whether
  the window goes with it is the binary's to decide.
- **The interface wears the theme.** `Wear` works its colours out from the theme's background, foreground
  and accent, and moves each toward black or white until it can be read. So a theme of one's own needs
  nothing more to look whole, and a palette shipped is never changed for our sake.
- **The tab strip** (`Bar`) shows each title with its middle cut, since a path differs at its end, a mark
  for a bell or a notification not yet seen, and progress where a program tells it. Tabs are dragged to
  reorder them, and shrink before they scroll.
- **The settings `Panel` is a tab**, not a window over the terminal: appearance, font, cursor, window,
  terminal and keys. A change is seen at once and written to the settings file. There is no Apply, and each
  setting has a way back to its default. Nothing can be set there that the file cannot say.
- **The themes** are each shown as a small terminal wearing them, and one can be copied to edit.
- **Everything is reached by the keyboard**, with the focus always seen.
- **Nothing moves by itself.** Motion, should it come, is short, never in the way of a key, and none where
  the desktop asks for none.
