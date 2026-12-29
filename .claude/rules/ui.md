---
paths:
  - "crates/vibeterm-ui/**"
---

# The interface

- **`vibeterm-ui` is state and layout.** It takes events and a size and gives a list of `Shape`: rectangles,
  lines of text and icons, each with a colour out of the theme. It never draws, so it is tested without a
  GPU. A `Sketch` gathers them.
- **Drawn with the cells' passes, in a font of its own** (`Fonts::interface`): Inter, else the desktop's
  sans-serif, else the terminal's. What shows a terminal, as a specimen or a theme's card, is written in the
  terminal's (`Size::is_of_the_terminal`).
- **Text is measured by what draws it.** `Measure` asks a `Ruler`, whose answer is the very `Line` the renderer
  draws, kerned and in whole pixels. A test without a font counts letters. Text drawn bold is measured bold.
- **In the same frame** as the cells. No toolkit
  (`dependencies.md`).
- **`Tabs` is never empty.** A tab opens beside the focused one and takes the focus. Closing the focused one
  focuses whichever takes its place. Closing the last says `Closed::TheLast` and changes nothing: whether
  the window goes with it is the binary's to decide.
- **The interface wears the theme.** `Wear` works its colours out from the theme's background, foreground
  and accent, and moves each toward black or white until it can be read. So a theme of one's own needs
  nothing more to look whole, and a palette shipped is never changed for our sake.
- **Five designs, one engine** (`Design`): `Rail`, `Hairline`, `Beside`, `Ledger` and `Island`, switched while
  it runs. A design says where things are and how they are drawn, never what they do: tabs, settings,
  questions, search and messages are the same state in each, and a test of one is run over `Design::ALL`.
- **`Chrome`** is the tabs and the window's buttons, and says which `Part` is under a point. What covers it
  for a while is a `Cover`, and never changes the size of the terminal: only the design and the settings in
  `Beside` do.
- **A tab is one `State`**, worked out from its mark and its work, and every design shows all of them. A title
  has its middle cut, since a path differs at its end. Tabs are dragged to reorder them.
- **A tag of `Hairline` lies over the text**, so it is shown for a few seconds after a tab begins to wait
  (`has_just_called`) and then leaves only its stroke.
- **What is asked is laid out in a `Room`**: the window, the terminal and, where the design has one, the place
  in the chrome that a question, a search or a message takes.
- **The settings `Panel` opens in place** and is no tab. Only in `Beside` does the terminal stay in use next
  to it, and a press in either gives it the keys. A change is seen at once and written to the settings file.
  There is no Apply, and each setting has a way back to its default. Nothing can be set there that the file
  cannot say.
- **Typing in the settings finds them** by name, by what they say and by their key in the file, and a chord
  struck finds the action it belongs to.
- **A theme pointed at is tried on** (`Panel::tries`) where the terminal is seen beside the settings, and is
  taken off by the next key, since what it was pointed at may have scrolled away. One can be copied to edit.
- **Everything is reached by the keyboard**, with the focus always seen where the keys go.
- **Letters are centred by their capitals** (`Letters::top_within`), on whole pixels, in every control.
- **What moves says so and does not move itself** (`Moving`). The interface is drawn only when it changes; the
  `Mover`, in the render thread, puts the moving shapes where they are at each frame and says when it needs
  the next.
- **Motion is short, never in the way of a key** (`latency.md`), can be turned off, and is none where the desktop
  asks for less (`IsStill`).
- **Work is shown along an edge of the screen** by a `Meter`, on the `Track` the design gives it: filled as
  far as it is, sweeping where no share is known, red where it failed, amber where it waits for the person.
