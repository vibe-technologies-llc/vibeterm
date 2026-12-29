---
paths:
  - "crates/vibeterm-wayland/**"
---

# Wayland

## Built

`Compositor::asked` connects and lists what is offered. `Protocol::SPOKEN` is every protocol vibeterm
speaks, each `Required` or `Welcome`; `vibeterm doctor` prints it. A protocol is added there before it
is used, and one that is `Welcome` has something said of how vibeterm goes without it.

## Decided

- **Decorations are always ours.** `xdg-decoration` is never asked for. The title bar is the tab strip,
  drawn by the renderer in the one surface with the cells, so a resize never shows the two apart.
- **The shadow and the edges one resizes by lie outside the window's geometry**, told with
  `xdg_surface.set_window_geometry`. They go where the window is maximized, tiled on that side or full
  screen, as do the rounded corners.
- **The buttons are the ones the compositor says it can do** (`wm_capabilities`).
- **Scale is fractional**: the buffer is in whole pixels and a viewport fits it to the surface. Without
  the protocol, the whole number the compositor prefers.
- **A size is taken when it is drawn.** A configure is acknowledged with the frame that has its size, and
  only the last of several is. The grid of a session is resized once the size has settled for a moment,
  the picture at once.
- **Keys**: a keymap read in Rust, compose included, and repeat by our own timer at the compositor's rate.
  Input methods through text-input-v3, the text being composed drawn at the cursor.
- **The clipboard is read and written without waiting**: a slow or silent peer on the pipe never holds the
  window thread.
- **The pointer is hidden while typing**, and is the theme's by the cursor-shape protocol.
