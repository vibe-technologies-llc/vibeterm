---
paths:
  - "crates/vibeterm-render/**"
  - "crates/vibeterm-vk/**"
  - "crates/vibeterm-font/**"
---

# Rendering

## Built

- **Vulkan 1.3 is the least** (`BASELINE`), asked of the loader and of each device by number. It brings
  dynamic rendering and synchronization2 without extensions, and Mesa's llvmpipe has it, so tests draw
  without a GPU.
- **`inked` resolves a cell's colours** through the theme, inverse and hidden included.
- **A cell is as wide as the font's `0` and as tall as its line** (`Face::cell`), in whole pixels, so
  every glyph of a size falls on the same place of the pixel grid.
- **A monospace font is one that writes letters** (`Fonts::monospace`). Noto Color Emoji calls itself
  monospace and has digits, for its keycaps, so neither alone is believed.

## Decided

- **One pass, a handful of draws**: backgrounds, pictures below the text, glyphs, pictures above it, the
  cursor, then the interface. Each is instanced quads out of one storage buffer.
- **Only the rows damaged are written again** into that buffer, which stays mapped. The whole frame is
  drawn each time: at a terminal's cost that is cheaper than keeping old frames right.
- **Glyphs in an atlas**, rasterized by `swash`, keyed by font, glyph and size. Coverage and colour (emoji)
  are pages apart. A full page drops what was least lately used.
- **Box drawing, blocks, braille and Powerline separators are drawn by us**, never from the font, so they
  meet at any size.
- **Shaping by run, kept by row**, and skipped where a run is plain ASCII and the font has no ligatures.
- **Text is blended in linear light** with a correction for its weight, so it is as heavy light on dark as
  dark on light. Grey antialiasing only, since a compositor may scale or turn what we draw.
- **Shaders are Slang**, compiled to SPIR-V by `slangc` in a build script.
- **The device is chosen by the compositor's**, where the compositor says which it uses, then discrete
  last: a terminal should not wake a laptop's large GPU. A setting overrules it.
- **A lost device or swapchain is built again**, and no session is lost with it.
- **Validation layers in tests**, where any message is a failure.
