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
  drawn each time: at a terminal's cost that is cheaper than keeping old frames right.
- **Text is blended in linear light** with a correction for its weight, so it is as heavy light on dark as
  dark on light; so a glyph's `Quad` says the colour behind it. Grey antialiasing only, since a compositor
  may scale or turn what we draw.
- **Shaders are Slang**, compiled to SPIR-V by `slangc` in a build script. `SLANGC` names one that is not on
  the path.
- **The device is the compositor's**, which it says through linux-dmabuf, then discrete last: a terminal
  should not wake a laptop's large GPU. `gpu` in the settings overrules it.
- **A lost device or swapchain is built again**, and no session is lost with it.

## Glyphs

- **A cell is as wide as the font's `0` and as tall as its line** (`Metrics`), in whole pixels, so every glyph
  of a size falls on the same place of the pixel grid.
- **A monospace font is one that writes letters** (`Fonts::monospace`). Noto Color Emoji calls itself
  monospace and has digits, for its keycaps, so neither alone is believed. Every family fontconfig
  prefers is tried, in its order.
- **`Atlas`** holds glyphs rasterized by `swash`, keyed by letter, manner and room. Coverage and colour (emoji)
  are pages apart. A full one drops the page least lately used.
- **A letter the font lacks is found in another** by what each covers, read once in the background. A symbol
  is fitted by its ink, kept at its height, and may spill over a blank cell after it (`Room`): the
  bullets and spinners of harnesses are a cell wide and drawn for two.
- **Box drawing, blocks, braille, sextants and Powerline separators are drawn by us**, never from the font,
  so they meet at any size.
- **`inked` resolves a cell's colours**, inverse, faint and hidden included.

## Tests

`suite` of `vibeterm-render` draws off screen with validation layers on, where any message is a failure. It
replays the recorded session and holds each frame, drawn from the damaged rows alone, to be the same bytes
as one drawn whole. No picture is kept to compare with, since the fonts of machines differ.

## Decided

- **Ligatures**: shaping by run, kept by row, and skipped where a run is plain ASCII and the font has none.
