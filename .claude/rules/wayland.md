---
paths:
  - "crates/vibeterm-wayland/**"
---

# Wayland

- **`Protocol::SPOKEN` is every protocol vibeterm speaks**, each `Required` or `Welcome`; `vibeterm doctor`
  prints it. A protocol is added there before it is used, and one that is `Welcome` has something said of
  how vibeterm goes without it.
- **Decorations are always ours.** `xdg-decoration` is never asked for. The title bar is the tab strip, where the settings keep one (`ui.md`),
  drawn by the renderer in the one surface with the cells, so a resize never shows the two apart.
- **The shadow and the edges one resizes by lie outside the window's geometry**, in the `Margins`. They go
  where the window is maximized, tiled on that side or full screen, as do the rounded corners.
- **Background blur** uses ext-background-effect-v1 (`Shown::blur_radius`), set with the frame's surface
  state only when blur is on and the window is see-through, over the body with its rounded corners and
  without its shadow. KWin up to 6.8.4 reads that region from the window's frame rather than the surface
  (its 6.8 branch and master do not, and no release has that yet), and none says its version: under KWin, known by
  `org_kde_kwin_server_decoration_palette_manager`, the body is also sent at the surface's corner.
- **The buttons are the ones the compositor says it can do** (`wm_capabilities`).
- **A window to be maximized or full screen asks before its first commit** (`Begins`), so that its first configure has
  the size it is to have and nothing is drawn, nor any program started, at another.
- **Scale is fractional**: the buffer is in whole pixels and a viewport fits it to the surface. Without
  the protocol, the whole number the compositor prefers.
- **A size is taken when it is drawn.** `Canvas::prepare`, on the render thread, acknowledges a configure with
  the frame that has its size, and only the last of several. The first change of size after a rest
  resizes the grid at once; those that follow wait until the size has settled for a moment, the picture
  never. Geometry, regions and scale are sent only where they are not what was `told` last.
- **Keys**: a keymap read in Rust (`Keyboard`), compose included, and repeat by our own timer at the
  compositor's rate.
- **Input methods** through text-input-v3, the text being composed drawn at the cursor. The compositor answers
  each commit with a done, so `compose_at` commits only a place that changed: to answer a done with a commit
  is a loop without end. The process has one text input (`Clerk`), as compositors built on wlroots serve only one, and what it
  says is led to the window with the keys, where the text composed comes before the keys struck after it
  (`is_composed`).
- **The clipboard is read and written without waiting**: a slow or silent peer on the pipe never holds the
  window thread. What we copied ourselves is pasted without asking the compositor.
- **What is dropped goes to the pane under it**, where it was let go of and not where the keys were (`Source::Dropped`),
  and that pane is lit while it hangs there (`Event::Offered`). Files become quoted paths with a space after them. A
  giver that only lets its files be moved is taken from too, and is told we are done only once all was read.
- **What was copied belongs to the process** (`Clerk`), whose queue every window works off, so it is still handed out once
  the window it was copied in is gone. A copy carries a kind only we give (`kind_of_our_copy`): a selection without it is
  not ours, whatever we asked for.
- **A configure is acknowledged once** (`Canvas`): compositors built on wlroots end a client that says it twice.
- **Fingers that leave a touchpad are told of** (`Pointed::Lifted`), and only fingers: a wheel has no end to tell.
- **Touchscreen fingers** (`Touched`) are grouped by frame and filtered to our surface; serials from touches serve moves, drags and copies as a pointer's do.
- **The pointer is hidden while typing**, and is the theme's by the cursor-shape protocol, or loaded from
  the desktop's cursor theme over `wl_shm` where the protocol is absent (`Pointer`, `Themes`). The themes
  belong to the process (one per whole scale, kept on `Wire` with its `wl_shm`), since `wayland-cursor`
  never destroys a theme's pool or buffers on drop; each window owns only its cursor surface.
- **The renderer is dropped before the `Window`**, whose surface it draws on.
- **Every window shares one connection** (`Wire`) and has a queue and a seat of its own; the clipboard is the
  process's (`Clerk`). The
  compositor tells each seat of every surface, so `State` passes over what is of another window
  (`is_ours`). `Window` destroys all it made when dropped, since the connection outlives it.
- **A tab is dragged as data only this process can read** (`kind_of_a_tab`), and a window hung from that drag
  follows the pointer (`Carrier`, `Hung`). Without the protocol the tab stays where it is until it is let
  go of, and then opens a window or joins one,
  and a window with a single tab is only moved. A drag is destroyed only after the compositor said it is over.
