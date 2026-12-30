---
paths:
  - "crates/vibeterm-render/**"
  - "crates/vibeterm-vk/**"
  - "crates/vibeterm-font/**"
---

# Rendering

## Vulkan

- **Vulkan 1.3 is the least** (`BASELINE`), asked of the loader and of each device by number. It brings
  dynamic rendering and synchronization2 without extensions, and Mesa's llvmpipe has it, so tests draw
  without a GPU.
- **One pass, a handful of draws**: the ground, backgrounds, pictures below the text, glyphs, lines, pictures
  above it, the cursor, then the interface. Each `Batch` is instanced quads out of one storage buffer.
- **Only the rows damaged are written again** into that buffer, which stays mapped. The whole frame is
  drawn each time: at a terminal's cost that is cheaper than keeping old frames right. How many quads a row had is
  remembered (`filled`), so what is past them is not blanked again: the buffer lies across the bus. A layer is drawn only from the first
  row that has something in it to the last (`what_is_filled`), and not at all where none has.
- **A row is set only as far as it was written**, and what its cells wear is worked out once for a stretch that wears the
  same (`Worn`).
- **Text is blended in linear light** with a correction for its weight, so it is as heavy light on dark as
  dark on light; so a glyph's `Quad` says the colour behind it. Grey antialiasing only, since a compositor
  may scale or turn what we draw.
- **Pictures and coloured glyphs are stored premultiplied in linear light**, encoded back into
  `R8G8B8A8_SRGB` (`Texels::LinearPremultipliedSrgb`, `Ink::LinearPremultipliedSrgb`), so mipmaps,
  sampling and blending each read linear premultiplied texels and alpha multiplies once; opaque
  pictures upload as they are.
- **Shaders are Slang**, compiled to SPIR-V by `slangc` in a build script. `SLANGC` names one that is not on
  the path.
- **The device is the compositor's**, which it says through linux-dmabuf, then discrete last: a terminal
  should not wake a laptop's large GPU. `gpu` in the settings overrules it. Mesa's layer that chooses one too, by a
  connection of its own to the compositor, is left out (`leave_out_a_layer_by`), which saves over a millisecond of a start.
  That is said in the environment before there is a second thread, and no child is told it (`told_to_us_alone`).
- **A lost device or swapchain is built again**, and no session is lost with it. Want of GPU memory before
  an image is taken costs only the frame (`costs_a_frame`): unseen pictures are let go of and the frame is
  tried again after a wait that grows to a second, without end. Want of memory after an image is taken, or before
  the window ever drew, is mended as a lost device is, up to `MOST_REBUILDS` tries (`Mending`).
- **No image in time costs only the frame** (`Painted::NotInTime`): it is tried again after the same growing wait,
  with the same swapchain and the same semaphore, which a failed acquire leaves untouched.

## Glyphs

- **A cell is as wide as the font's `0` and as tall as its line** (`Metrics`), in whole pixels, so every glyph
  of a size falls on the same place of the pixel grid. Ascent and descent are each rounded up, and the
  spacing of the settings added, which gives the cells Alacritty has at the same size. How tall capitals are is
  measured on the letter itself (`capital_at`): old fonts such as DejaVu do not say, and text was centred by it.
- **Letters look as the desktop asks, and so as they do in Alacritty.** Fontconfig's `hinting` and `hintstyle`
  give `Hinting::None` or `Hinting::Slight`, which draw what FreeType does unhinted and by its light target. A
  default sharper than that made the same font look foreign beside every other program.
- **A letter can be fitted both ways** (`fitted.rs`), only where the settings ask. The font's own hints place
  its horizontals and an automatic hinter its stems; both move the same points, so the heights are taken from
  one and the sides from the other. `Hinting::Full` keeps the weight of a stem, `Hinting::Strong` makes it
  whole pixels.
- **Ligatures, where asked for**: a run of signs in one ink is shaped as one (`set_joined`) and kept by its text.
  Letters are never joined, and a run the font leaves alone is drawn letter by letter.
- **A damaged font is drawn badly and never forever.** `Shaper` has a bound to its work, and an outline or a picture many
  times the size asked for is refused before it is drawn (`is_within_reach`, `is_of_a_size_to_draw`), and so is a
  bitmap glyph whose claimed sides are far beyond its strike, before memory is taken for it. A face copied out of
  a collection is no longer than the file.
- **A monospace font is one that writes letters** (`Fonts::monospace`). Noto Color Emoji calls itself
  monospace and has digits, for its keycaps, so neither alone is believed. Every family fontconfig
  prefers is tried, in its order.
- **A font that cannot be read is passed over for the next.** A family whose plain face fails, or claims a cell
  outside what the size asked for allows (`gives_a_cell_of_a_usable_size`), is told of at info once and the next
  is taken; the first failure is the error only where none is left. A face that fails when a letter is looked for
  is remembered and not read again. Lines are no thicker than their cell.
- **U+FE0E asks for a font without colour**, and U+FE0F and emoji for one with it. Where only the other kind has
  the letter, it is drawn by that.
- **`Atlas`** holds glyphs rasterized by `swash`, keyed by letter, manner and room. Coverage and colour (emoji)
  are pages apart. A full one drops the page least lately used, and with it the copies to it still waiting
  (`forget_what_was_put`), since those of one frame have no order between them.
- **A frame that drops pages is set again**, up to `MOST_TRIES` times. The last try blanks what was set from a
  dropped page and asks to be drawn again at once (`wants_another_frame`), at most `MOST_REDRAWS` times in a row, so
  that a screen of more glyphs than the atlas holds does not spin.
- **A picture is refused only where `MOST_PICTURES` are in sight**: what a frame does not show is let go of first.
- **What a see-through window has under it is painted once.** The floor is cut out from under the cards, and padding
  of the theme's ground is left to the pane's, so it is as see-through as its cells.
- **A letter's slot is found without hashing it**: ASCII in a table, others in a small one by place (`Recent`), behind which
  stands the map whose hasher no program can play with. It is handed out by reference: a `Slot` copied out and read again in wider pieces
  than it was written in makes the processor wait for its own writes.
- **A `Typeface` is all that is chosen of a font**: its family, others for bold and italic (`Styles`), the weights, the
  features and what to fall back on first. With a feature asked for, a letter alone is shaped too, since that is where `zero` and
  its like show.
- **A letter or an accent the font lacks is found in another** by what each covers, read once in the background after the
  first frame. An accent goes there with its letter, and is left out where no font has both. A symbol
  is fitted by its ink, kept at its height, and may spill over a blank cell after it (`Room`): the
  bullets and spinners of harnesses are a cell wide and drawn for two.
- **Box drawing, blocks, braille, sextants, Powerline separators and the pieces of a progress bar are drawn by us**, never from the font,
  so they meet at any size.
- **A screen between two lines** has a row more, drawn shifted and clipped to the cells.
- **A pane on its way is moved as a whole** by its batches (`Look::moved`) and cut to its `Tile`, so its rows are not set
  again. Its ground, its veil and the edge of its card are drawn with it.
- **The ground of a full-screen program goes on through the padding** (`Surround`), corners included: above and below, each
  column takes the colour most of its rows have, and the sides those of the first and the last. So a panel at one side keeps
  its own, and a bar on the first or the last row, as the keys of htop, stays as tall as a row. On the first
  screen the padding stays the theme's, or a prompt with colours would bleed.
- **A cursor on its way** is a `Smear`: the hull of where it is and where its tail is, fainter toward the tail.
- **How commands went is drawn in the margin** (`Marks`) and never over the
  text: what is said at the end of a row is left out where the row is too long for it.
- **The interface has sizes of its own** (`Size`), each a glyph set. Its text is set by `Prose`, shared by the window
  thread that measures and the render thread that draws, and never reads a file: a letter its font lacks keeps a
  place of whole cells (`Sign::Elsewhere`) and is found when drawn.
- **Letters of the interface stand at quarters of a pixel** (`PARTS_OF_A_PIXEL`), each quarter drawn anew, or their
  spacing would be uneven. Where stems are fitted to the pixels they stand on whole ones.
- **`inked` resolves a cell's colours**, inverse, faint and hidden included.

## Tests

`suite` of `vibeterm-render` draws off screen with validation layers on, where any message is a failure. It
replays the recorded session and holds each frame, drawn from the damaged rows alone, to be the same bytes
as one drawn whole. No picture is kept to compare with, since the fonts of machines differ.
