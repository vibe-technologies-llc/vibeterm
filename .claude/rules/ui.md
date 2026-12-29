---
paths:
  - "crates/vibeterm-ui/**"
---

# The interface

## Built

**`Tabs` is never empty.** A tab opens beside the focused one and takes the focus. Closing the focused one
focuses whichever takes its place. Closing the last says `Closed::TheLast` and changes nothing: whether
the window goes with it is the binary's to decide.

## Decided

- **`vibeterm-ui` is state and layout.** It takes events and a size and gives rectangles, lines of text
  and icons, each with a colour out of the theme. It never draws, so it is tested without a GPU.
- **Drawn with the cells' passes and the cells' fonts**, in the same frame. No toolkit
  (`dependencies.md`).
- **The interface wears the theme.** Its colours are worked out from the theme's background, foreground
  and accent, so a theme of one's own needs nothing more to look whole.
- **The tab strip** shows each title, a mark for a bell or a notification not yet seen, and progress where
  a program tells it. Tabs are dragged to reorder them, and shrink before they scroll.
- **The settings panel is a tab**, not a window over the terminal: appearance, font, cursor, window,
  terminal and keys. A change is seen at once and written to the settings file, whose comments, order and
  unknown keys are kept. There is no Apply, and each setting has a way back to its default. Nothing can
  be set there that the file cannot say.
- **The theme page** shows each theme as a small terminal wearing it, and can copy one to edit.
- **Everything is reached by the keyboard**, with the focus always seen.
- **Motion is short and never in the way of a key**, and none where the desktop asks for none.
