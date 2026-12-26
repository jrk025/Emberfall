# Images: PAL, TRN, CEL, CL2 and PCX

Diablo draws everything with **256-color palettes**. Image files don't store
colors, only *palette indices* (0–255). The palette in use decides what
color each index becomes. That's why the same sprite can look different in
town and in the dungeon, and why lighting can be done by swapping indices.

## PAL — palette

768 bytes: 256 colors × (red, green, blue), one byte each, 0–255.
Each dungeon theme has its own palette (`levels\l1data\l1_1.pal` ...), the
town has `levels\towndata\town.pal`, menus use palettes in `ui_art\`.
Each dungeon level picks one of **four** palettes of its theme at random
(`lN_1.pal` … `lN_4.pal`); the theme's plain `lN.pal` is not used for
drawing. Quest levels use fixed ones (e.g. `l1_2.pal`).

## TRN — color translation

256 bytes: entry *i* is the index that index *i* is replaced with. Used to
recolor monsters (e.g. `monsters\zombie\bluered.trn` turns zombies into
Ghouls) and for effects such as the red "hit" flash.

Some monster types are *always* drawn through a TRN, because their base
sprite isn't in its final colors: the Skeleton uses `skelaxe\white.trn`
(without it, skeletons look pink), the Fallen One `falspear\fallent.trn`.
Other variants of the same sprite use other TRNs (Corpse Axe:
`skelaxe\skelt.trn`, Stone Clan: `goatmace\beige.trn`). So every monster
type's data needs: sprite base name + optional TRN.

In the table of a monster *type*, 255 means black (0), not the palette's white.
22 of the 65 tables use it, for example for the dark parts of a skeleton's
shield. In the tables of unique monsters 255 stays as it is.

A TRN applied to an image gives the same colors as drawing the original
image through a *translated palette*, entry *i* = palette[map[i]]. Our
renderer uses that: a recolored monster is a different palette row, not a
second copy of its frames.

## CEL and CL2 — sprites

Both are lists of frames of run-length-encoded index images with
transparency. All numbers are little-endian.

### File layout

```
u32   frame count N
u32   offset of frame 0
...
u32   offset of frame N-1
u32   offset of the end of the last frame (= file size)
...   frame data
```

Offsets are from the start of the file. Frame *i* occupies
`offset[i] .. offset[i+1]`.

**Groups.** Animations with 8 directions store 8 such lists back to back,
preceded by a table of group offsets (`u32` per group). To tell the two
apart: read the first `u32` as N; if the `u32` at position `4 + 4·N` (the
"end" offset) equals the file size, the file is a single list. Otherwise the
first `u32` is the offset of the first group, so the number of groups is
`first / 4`. Offsets inside a group are relative to the group's start.
Careful: in Diablo's files the groups' frame lists are usually all packed
together right after the group table, and all frame data comes after them —
so a group's frames do *not* end where the next group begins.

**Frames of different widths.** Some files (e.g. `data\inv\objcurs.cel`,
the item cursors) contain frames of different widths, so the width must be
worked out per frame where possible.

**Width is not stored.** The game knows each sprite's width from its own
tables. The height follows from width and pixel count. We infer the width
(see below) and the viewer can override it.

### Frame header

A frame may start with a 10-byte header: `u16` = 10 (the header size),
then four `u16` offsets (from the frame start) of where rows 32, 64, 96 and
128 begin — 0 if the frame isn't that tall. CL2 frames always have it; CEL
frames have it if their first `u16` is 10.

This header lets us **infer the width**: decode pixels up to the offset of
row 32; that many pixels is exactly 32 rows, so `width = pixels / 32`.

### Pixel data

Rows are stored **bottom row first**, each left to right. Decode into one
long run of pixels, then cut it into rows of `width` and flip vertically.

**CEL** control byte `c`:

| `c` | meaning |
|-----|---------|
| `0x01–0x7F` | `c` literal pixels follow (their palette indices) |
| `0x80–0xFF` | `256 − c` transparent pixels |

In CEL, runs never continue past the end of a row. So for CEL frames
*without* a header the width can be inferred as the smallest width that
divides the pixel count and puts every row end on a run boundary.

**CL2** control byte `c` (runs *may* continue into the next row):

| `c` | meaning |
|-----|---------|
| `0x00–0x7F` | `c` transparent pixels |
| `0x80–0xBE` | one color byte follows, repeated `0xBF − c` times (1–63) |
| `0xBF–0xFF` | `256 − c` literal pixels follow (1–65) |

Level tiles (`levels\*\*.cel`, used with `.min`/`.til`) use a different,
tile-specific encoding; that is described separately in Phase 5.

## PCX — menu and loading-screen images

ZSoft PCX, 8 bits per pixel, 1 plane:

* 128-byte header: byte 0 = `0x0A`, byte 2 = 1 (RLE), byte 3 = 8 (bits per
  pixel); `u16` xmin, ymin, xmax, ymax at offsets 4, 6, 8, 10; byte 65 =
  planes (1); `u16` bytes per line at 66. Size = `(xmax−xmin+1) ×
  (ymax−ymin+1)`; rows may be padded to "bytes per line".
* RLE data, rows top to bottom: a byte `≥ 0xC0` means "repeat the next byte
  `b & 0x3F` times", any other byte is one pixel.
* The 256-color palette is the last 769 bytes: `0x0C` then 768 RGB bytes.

## Sources

* Community documentation of the CEL/CL2 formats (e.g. the notes that
  accompany the Diablo graphics tools in the modding community) and the
  public ZSoft PCX specification.
* Checked against DevilutionX 1.5.5: `Source/utils/cel_to_clx.cpp` (group
  detection, optional CEL frame header), `Source/utils/cl2_to_clx.cpp` and
  `Source/utils/clx_decode.hpp` (CL2 control-byte ranges), `Source/utils/pcx.hpp`.
* Verified on DIABDAT.MPQ: inferred widths equal the widths in Diablo's
  monster and missile tables (golden tests in `crates/formats/tests`).
* Palette choice and monster TRNs: DevilutionX 1.5.5 `Source/engine/palette.cpp`
  (`LoadRndLvlPal`) and the monster table in `Source/monstdat.cpp` (sprite
  base name and TRN per monster type); confirmed visually in our engine.
