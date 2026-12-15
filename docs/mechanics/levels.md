# Levels: CEL tiles, MIN pillars, TIL tiles, SOL flags, DUN maps

A Diablo level is built from four layers of data, each made of pieces of the
layer below:

```
DUN  map:      a grid of TIL numbers                 (e.g. a town sector)
TIL  tile:     2×2 MIN pillars                       (128 px wide diamond)
MIN  pillar:   a column of 32×32 CEL graphics, 2 wide (64 px wide, up to 256 px tall)
CEL  graphic:  one 32×32 image, stored in one of 6 shapes
SOL  flags:    one byte of properties per pillar (solid, blocks light, ...)
```

The game world itself is a 112×112 grid of **pillars** (DevilutionX calls the
grid `dPiece`; the town uses the top-left 96×96). Everything about walls and
floors is decided per pillar.

All numbers are little-endian.

## Isometric layout

Pillar `(x, y)` is drawn with the top-left corner of its bottom 64×32 box at
screen position

```
sx = (x − y) × 32
sy = (x + y) × 16
```

so +x goes down-right and +y goes down-left; each pillar's floor is a 64×32
diamond. A pillar's bottom pair of graphics is its floor (or the foot of a
wall); every further pair sits 32 px higher.

## Level CEL — the graphics

`levels\towndata\town.cel`, `levels\l1data\l1.cel`, … A normal CEL header (a
u32 frame count, then count + 1 u32 offsets; frame *i* is the bytes between
offset *i* and *i* + 1) without groups and without frame headers. Every frame
is a 32×32 picture. **The file doesn't say what shape a frame has**: the MIN
entry that uses it does (below). All shapes store the **bottom row first**.

| Type | Shape | Encoding | Size |
|------|-------|----------|------|
| 0 | square | 32×32 raw pixels | 1024 bytes |
| 1 | square with holes | RLE: a signed byte *n*; *n* > 0 → *n* pixels follow; *n* < 0 → −*n* transparent pixels. Runs never cross rows. | varies |
| 2 | left triangle | 31 rows of raw pixels, see below | 544 bytes |
| 3 | right triangle | 31 rows of raw pixels, see below | 544 bytes |
| 4 | left trapezoid | lower 16 rows of a left triangle, then 16 full rows of 32 pixels | 800 bytes |
| 5 | right trapezoid | lower 16 rows of a right triangle, then 16 full rows | 800 bytes |

**Triangles** are the two halves of a floor diamond. Counting rows from the
bottom (row 1 is the bottom row of the 32×32 cell):

* rows 1–16: width 2, 4, …, 32 pixels;
* rows 17–31: width 30, 28, …, 2 pixels;
* the top row of the cell stays empty (31 rows in all).

A **left** triangle is the *left* half of a diamond, so its pixels are pushed
against the cell's **right** edge (x from 32 − width to 31). A **right**
triangle starts at x = 0. In the data every odd-numbered row (1, 3, 5, … in
each half, counting each half from 1) has 2 padding bytes: *before* the row
for left triangles, *after* it for right triangles. (16 rows: 272 pixels + 16
padding bytes; 15 rows: 240 + 16 → 544 bytes.)

**Trapezoids** are wall feet: the floor-diamond half at the bottom and a full
rectangle above it.

## MIN — pillars

`town.min`, `l1.min`, …: an array of u16 entries, a fixed number per pillar:
**16** for the town (8 rows), **10** for the Cathedral, Catacombs and Caves
(5 rows), **16** for Hell (of which only the bottom 12 are drawn). Entries
are stored **top row first**, left then right in each row.

Each entry: bits 0–11 = **CEL frame number, counting from 1** (0 = nothing
here), bits 12–14 = the frame's **type** (table above).

## TIL — tiles

`town.til`, …: 8 bytes per tile, four u16 **pillar numbers counting from 0**:
top, right, left, bottom of the 2×2 group. Tile *t* placed at map position
(i, j) puts its pillars at grid positions (2i, 2j), (2i+1, 2j), (2i, 2j+1),
(2i+1, 2j+1).

## SOL — pillar properties

`town.sol`, …: one byte per pillar.

| Bit | Meaning |
|-----|---------|
| 0 | solid: can't be walked through (a wall); also changes drawing order (below) |
| 1 | blocks light |
| 2 | blocks missiles |
| 3 | can become transparent (walls fade when the player is behind them) |
| 4 | transparency uses the left mask |
| 5 | transparency uses the right mask |
| 7 | trap |

## DUN — maps

`levels\towndata\sector1s.dun`, quest maps, set pieces: u16 width, u16 height
(in tiles), then width × height u16 **tile numbers counting from 1** (0 = no
tile), row by row. Then up to four optional layers at pillar resolution
(2·width × 2·height u16 each): items, monsters, objects, transparency
regions. Files may end early.

## The town

Tristram is the 96×96 pillar area built from the four sector maps:

| File | Placed at pillar |
|------|------------------|
| `sector1s.dun` | (46, 46) |
| `sector2s.dun` | (46, 0) |
| `sector3s.dun` | (0, 46) |
| `sector4s.dun` | (0, 0) |

Before placing them every pillar is set to pillar 426; inside a sector, tile
number 0 becomes pillar 218 in all four positions. Quests and progress then
patch a few tiles (closed entrances to the Catacombs, Caves and Hell; the
poisoned well), which belongs to later phases.

**Special graphics:** `levels\towndata\towns.cel` (64 px wide sprites)
contains extra pieces for some town pillars (pillar 359 → sprite 1, 357 → 2,
128 → 6, 129 → 7, 127 → 8, 116 → 9, 156 → 10, 157 → 11, 155 → 12, 161 → 13,
159 → 14, 213 → 15, 211 → 16, 216 → 17, 215 → 18). The special of pillar
(x, y) is drawn with its bottom-left corner at the pillar's bottom-left
corner, but only *after* pillar (x + 1, y + 1), so it covers things standing
between them.

## Ways down

Besides the Cathedral's door the town has five more ways down, each shut
until it opens (`crates/core/src/town.rs`):

| To level | Stairs in town | Opens |
|---|---|---|
| 5 (Catacombs) | (49, 21) | once a hero has come up the shortcut on level 5, or in Hellfire for a hero of level 10 |
| 9 (Caves) | (17, 69) | the same on level 9, or at level 15 |
| 13 (Hell) | (41, 80) | the same on level 13, or at level 20 |
| 17 (Nest) | (80, 62) | Hellfire: the rune bomb laid in the farmer's orchard |
| 21 (Crypt) | (36, 24) | Hellfire: the cathedral map laid by the grave |

With others the first three are open from the start. A shut way is drawn
with tiles over it; Hellfire's town (`nlevels\towndata`, its own
`town.cel`, `town.min`, `town.til` and `town.sol`) has the Nest and the
Crypt, whose shut and open looks are pillars changed one by one.

## Drawing order

1. **Floors**: for every visible pillar that is *not* solid, its bottom pair
   of graphics.
2. **Everything else**, row by row from the back (top of the screen) to the
   front: every pillar's remaining graphics (all of them for solid pillars;
   for non-solid ones, the parts sticking up above the floor diamond:
   "foliage" such as grass tips), then whatever stands on that pillar
   (corpses, objects, items, players, monsters, missiles), then the town
   special of the pillar behind it.

Doing floors first means a monster on a floor is never painted over by a
neighbour's floor, while walls and foliage in front still cover it. Pillars
on the same screen row never overlap (they're 64 px apart), so "row by row"
only needs the order of x + y.

## Sources

* DevilutionX 1.5.5: `Source/engine/render/dun_render.hpp` / `.cpp` (tile
  types, triangle and trapezoid geometry and padding), `Source/levels/gendung.cpp`
  (`SetDungeonMicros`: MIN entries per pillar and row order; DUN layers;
  `TileProperties` in `gendung.h`), `Source/levels/town.cpp` (sector placement,
  default pillars 426 and 218, town specials), `Source/engine/render/scrollrt.cpp`
  (pillar drawing, floor pass, drawing order), `Source/diablo.cpp` (which files
  each level type loads).
* Verified on DIABDAT.MPQ by golden tests: every frame's size matches the
  size its type implies, and every type-1 frame decodes to exactly 32 rows.
