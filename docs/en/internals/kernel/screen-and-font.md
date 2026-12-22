---
title: "Screen and font"
description: "The 320×240 RGB565 screen, rectangle transfers, the gray-level blending of the Nwasabi Pixels font and the conversion format to RGBA."
---

# Screen and font

## The screen

`Display` is an array of `320 × 240` pixels of 16 bits **RGB565** (5 bits of red, 6 of green, 5 of blue), row by row, black at the start. The three EADK screen calls go through a `Rect` decoded from two
registers: `r0 = x | y << 16`, `r1 = width | height << 16`.

| Call | Method | Detail |
|---|---|---|
| 19 `push_rect` | `push_bytes(rect, bytes)` | copies `rect.width` pixels per row from a buffer of little-endian 16-bit pixels; the visible part of each row is copied in one block; whatever goes past the screen is ignored |
| 18 `pull_rect` | `pull_bytes(rect)` | reads a rectangle; whatever is outside the screen is 0 |
| 20 `push_rect_uniform` | `fill(rect, color)` | fills |

The `Vec<u16>` version (`push`, `pull`) is used by tests and hosts. `to_rgba()` produces the screen in 8-bit RGBA (the RGB565 → 8 bits conversion copies the high bits into the low bits), for display and
recording. The page's screen is never copied as JSON: `nwasabi_framebuffer_ptr` gives the 16-bit buffer directly in WebAssembly memory ([Hosts](../hosts/wasm.md)).

## The `Nwasabi Pixels` font

`kernel/font/` draws the text of `drawString` and `_write`. The font is **original** (MIT or Apache-2.0 license, your choice): its cells have the dimensions of the device's, so that application layout is the same, but its
glyphs do not copy Epsilon's.

- fixed cells: **7×14** pixels in the small font, **10×18** in the large one;
- glyphs with **16 gray levels** (`MAX_LEVEL = 15`); `font/data.rs` is a source file produced by `tools/font/generate.py` (no binary in the repository);
- the text is **UTF-8** (as in Epsilon); a character missing from the font, or an invalid sequence, is drawn as `?` (`U+FFFD` if invalid);
- `draw_text(text, x, y, large, foreground, background)` first fills each cell with the background color, then `plot(dx, dy, level)` places each lit pixel of the glyph, **blended** between background and foreground according to
  the level (`blend(bg, fg, level)`: linear interpolation of each RGB565 component). No line wrapping: one cell per character.

The font is only used by the **calls that the kernel handles**. An application that draws its own text (most of them) pushes pixels with `push_rect`.

## In the code

| Where | What |
|---|---|
| [`Display`](code:src/kernel/display.rs#Display), [`push_bytes`](code:src/kernel/display.rs#push_bytes), [`pull_bytes`](code:src/kernel/display.rs#pull_bytes), [`fill`](code:src/kernel/display.rs#fill) | the three transfers |
| [`Rect::from_registers`](code:src/kernel/display.rs#from_registers) | decoding the two registers |
| [`to_rgba`](code:src/kernel/display.rs#to_rgba) | the conversion for display |
| [`draw_text`](code:src/kernel/display.rs#draw_text), [`blend`](code:src/kernel/display.rs#blend) | the text and the blending |
| [`font/mod.rs`](code:src/kernel/font/mod.rs), [`draw_glyph`](code:src/kernel/font/mod.rs#draw_glyph) | the font |
| [`font/data.rs`](code:src/kernel/font/data.rs) | the glyphs (**generated file**, do not edit by hand) |
| [`tools/font/`](code:tools/font/) | the generator and the font's license |

## Why it is done this way

- **RGB565 from end to end**: the application sends 16-bit pixels, the screen keeps them as they are; conversion to RGBA happens only for display. This avoids converting on every `push_rect` and keeps the screen **comparable bit for bit** (test checksums).
- **An original font**: Epsilon's is protected; the cells (7×14 and 10×18) have the same **dimensions** so that application layout is the same.
- **The glyphs come from a script**: the source file is generated (`tools/font/generate.py`), never edited by hand, so the font can be rebuilt without a binary in the repository.

## Making changes

- **Changing a glyph**: modify [`tools/font/`](code:tools/font/) then regenerate `data.rs`.
- **Adding a screen call**: [`handle`](code:src/kernel/svc.rs#handle) then a `Display` method; keep the rules "whatever goes past the screen is ignored" and "whatever is outside the screen reads as 0".
- **Tests**: the application screen references are in `tests/golden/screens.tsv` (corpus); a visual regression makes them fail.
