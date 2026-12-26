# Light, sight, see-through walls and the automap

How Diablo darkens the dungeon around the player, decides what the player
can see, turns walls see-through and draws the map. Sources: Jarulf's
Guide (light radius), DevilutionX `lighting.cpp`, `scrollrt.cpp`,
`automap.cpp` and the level generators (read as a reference, described
here in our own words).

## Darkness levels

Every pillar of a level has a **darkness level** from 0 (full color) to
15 (black). In town everything is 0: the town is never dark. In the
dungeon everything starts at 15 and only lights make it brighter.

Each darkness level has a **light table**: for every palette color, the
color to draw instead. Diablo's palettes are arranged in runs of colors
going from bright to dark ("ramps"):

| Colors | Ramps |
|--------|-------|
| 0–127 | 8 ramps of 16 colors |
| 128–159 | 4 ramps of 8 colors |
| 160–255 | 6 ramps of 16 colors |

At darkness level `d`, a color moves `d × length ÷ 16` steps (rounded down)
further along its own ramp. A color pushed past the end of its ramp
becomes 0 (black), and so does color 255. Color 0 always stays black.
Level 0 draws every color unchanged (Diablo skips the table there), and
level 15 is all black.

**Hell** changes the first 32 colors (the blood on the walls, which also
cycles): at levels 0–14, colors `1 + j` and `31 − j` (for `j` = 0–15)
both become `1 + ((15 − level) × (j + 1)) ÷ 16`, rounded down.

## Lights

A light has a position and a **radius** from 0 to 15. The player carries
a light of radius 10 (items with "+/− light radius" change it later; it
always stays between 2 and 15).

Distance is measured in eighths of a pillar: `d = ⌊8 × √(dx² + dy²)⌋`,
where `dx`, `dy` is the distance in pillars from the light. A light of
radius `r` gives darkness

- `round(15 × d ÷ (8 × (r + 1)))` when `d ≤ 8 × (r + 1)`,
- 15 beyond that,

and reaches at most 15 pillars in each direction (and only `d < 128`).
The light's own pillar is always at level 0. Where several lights
overlap, each pillar keeps the brightest (lowest) level. **Light goes
through walls**: it only depends on distance.

While walking, the original moves the player's light in steps of 1/8 of
a pillar (one step per game tick). *Our engine:* the light follows the
player's drawn position, so it glides smoothly at any frame rate.

## Dim light (Hellfire)

In the Nest (levels 17–20) and the Crypt (21–24) lights work another way:

- **Dim.** The darkness at a distance from a light of radius `r` is
  `f² × 1.25r + (15 − 1.25r)`, never below 0, where `f` is the distance
  over `8 × (r + 1)` (all in eighths of a pillar; beyond that it is black).
  So a light is never quite full, even on its own pillar, unless it is
  strong: a hero's light (10) leaves darkness 3 under the hero and glares a
  little around them; a candle (3) hardly lights anything.
- **Glowing ground.** The lava lights the level where it is, worked out once
  for the whole level: in the Nest every pillar 381–456 with radius 9, in
  the Crypt a list of lava pillars with radius 3 (in
  `crates/core/src/world/lights.rs`).
- **Lava stays bright.** Colors 1–15 of the palette (the lava's) keep their
  color at every darkness level; even at full darkness they are color 1,
  not black.

The smooth light gets the glowing ground as lights of its own (colored like
lava) but keeps its own falloff.

## Drawing with light

- Floors, walls and arch pieces of a pillar use that pillar's light table.
- Things standing on a pillar (monsters, items) use the same table.
  Monsters standing where the player can't see are not drawn (a later
  phase adds infravision, which draws them in red).
- The player's own character is always drawn at full light.
- In town nothing is darkened.

## Smooth light

*Our engine's own look; the settings can bring the original's back.* It only
changes the picture: sight, and what monsters notice, stay as described here.

- Four points on every pillar gather light instead of one, and the graphics
  card blends between them and between the darkness levels: no steps.
- **Walls and closed doors stop light.** A point is lit if the straight line
  to the light crosses no such pillar; then it is mixed with its neighbours,
  which makes the edges of shadows soft.
- Each light is as bright as the original's at every distance (with a soft
  end), but lights add up where they overlap.
- Lights have colors: fire is warm, lightning and town portals blue, holy
  bolts pale, blood stars and the red portal red. Only fire flickers: its
  radius changes by a few percent, each flame in its own time.
- Walls are as lit as the brightest floor within a pillar. They are up to two
  pillars thick: both rows take the light along the row beside the floor.
  Into solid rock the light fades within a few pillars.
- Monsters, items and objects have the light on the line of their feet, each
  column of pixels its own.

Where a light reaches is remembered until it moves or a wall or door
changes, so dozens of torches cost well under a millisecond per frame.

## The look of the smooth light

*Our own, too, and off together with the smooth light.*

- **Softer shadows farther away.** A flame is not a point: the light reaches a
  spot from five places around it, so a shadow is sharp at the wall that
  throws it and soft far behind.
- **Relief.** The pictures are flat, but bright spots in them mostly stick out.
  The side of a stone that looks toward the light is a little brighter, the
  other side a little darker. Bodies are lit as if they were round.
- **Fire warms.** Near a flame things are brighter than in their picture.
  What is painted as burning (flames, lava, windows) is brighter still; pure
  red is blood and stays as it is.
- **Glow.** The world is drawn with more range than a screen has. What shines
  is taken out, made smaller five times, spread while it is made bigger again,
  and added softly where the picture is dark. The brightest parts bend gently
  toward white instead of being cut off, and the corners of the screen are a
  little darker. Panels and texts are drawn after that.
- **Fire lives.** Flames flicker a little, each in its own time, and turn a
  deeper orange as they sink and whiter as they flare. Glowing ground breathes
  slowly.
- **Light fades.** When a bolt or a flame is gone, its light doesn't go out
  at once: it shrinks away where it was for half a second (10 ticks).
- **Lightning flashes.** Every new piece of a bolt lights the room blue for a
  moment (3 ticks), its light shrinking from radius 9 to its own.
- **The Caves' lava glows** with a small light (radius 3) on every pillar of
  it, like the Crypt's; the original lights only the Nest's and the Crypt's.
- **Town** has one calm evening, a little darker than the original's, so that
  lamps and spells can add to it. They don't reach the roofs, only the Cathedral's tall walls, which the
  torches on both sides of its door light all the way up, fading slowly. There was a day
  and night with rain for a while; the owner took it out again.
- **The player's taste** (GRAPHICS tab; each slider's middle is the look
  above). LIGHT STRENGTH raises the brightness of lit places to a power,
  from twice to half as bright, so darkness stays dark and nothing more is
  seen. GLOW adds from no glow to twice as much. COLORS goes from white light
  to colors twice as deep (white plus twice the difference). FLICKER off keeps
  every light at its own radius. DARK CORNERS goes from none to twice as dark.
  With the original's light these can't be changed.

## Smooth pictures

*Our own, off by default (DISPLAY, VIEW: WIDE SMOOTH); only drawn.*

Every pixel of the original's pictures is a sharp block on the screen. With
smooth pictures, the steps in them become clean slopes, as in Scale2x but cut
at any zoom: where two neighbors of a pixel's corner look the same (the same
color, or both empty) and unlike the pixel, the corner beyond the line through
the middles of its two edges takes their color. Lines one pixel thick stay
whole, for their far sides must differ too. The slope's edge is soft, half a
screen pixel on each side, except where a floor or wall piece meets emptiness:
pieces fit against each other, and soft edges there would leave seams. Text,
stains and the panels stay sharp. Only in widescreen, where a pixel of the
picture is two or more on the screen; 4:3 draws the picture at its own size
first, and has its own smooth scaling.

## Sparks, smoke and dust

Ours alone; the original's air is empty.

- Sparks and thin smoke rise from torches, braziers and fire that flies;
  candles only smoke a little. Where a flame's tip is, is found in its own
  pictures: the highest strong yellow and orange.
- They look painted, like the game's own pictures: a spark or a grain of dust is
  one pixel of them, and smoke is torn wisps in a few steps, never round. Blood
  in the air is drawn the same way.
- Embers rise slowly from the lava of the Caves.
- Dust floats where the smooth light is bright, over floor the hero sees and
  no wall hides. With the original's light there is no dust.
- Nothing of it is in town, and nothing is seen where the hero sees nothing.
  It stands still while the game does.
- It is only drawn: the rules of the game never ask about it, and it has
  random numbers of its own, so games stay the same with and without it.
- Turned off under GRAPHICS, SPARKS AND SMOKE.

## Sight

The player sees as far as their light radius. From the player's pillar,
rays go out in a fixed fan: 23 rays per quarter, each a list of up to 15
steps (Diablo's "crawl table", kept as data). The diagonal rays are a
bit shorter so the area is roughly round: ray `j` goes at most
`radius − adjust[j]` steps, with `adjust` =
0, 0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 4, 3, 2, 2, 2, 1, 1, 1, 0, 0, 0, 0.

Along a ray, each pillar is checked in turn:

1. A pillar that **blocks light** (SOL bit 1) is still seen if it is off
   the straight lines through the player (both its x and y differ from
   the player's) and one of the two pillars next to it toward the player
   (one back in x, or one back in y) lets light through. Otherwise the ray
   stops here, unseen. (So a wall straight in line with the player is
   never marked by that ray.)
2. The pillar is marked **visible** and **explored**.
3. A light-blocking pillar ends the ray after being marked.
4. Otherwise the pillar's **room** (see below) is marked as seen into.

The player's own pillar is always visible and explored. Visible marks are
redone whenever the player moves to another pillar. Explored marks stay
for as long as the player stays on the level (they feed the automap).

## Rooms and see-through walls

A wall in front of the player would hide them, so the walls of a room the
player can see into are drawn **see-through**.

### Rooms

Each generator numbers its rooms once the walls are built, before stairs
and decorations go in. It takes the plain floor tile of the theme
(Cathedral 13, Catacombs 3, Hell 6), scanning tiles row by row from the
top: each floor tile not numbered yet starts a new room (numbers count
from 1). A room is every floor tile connected to it, diagonal neighbours
included. All four pillars of its floor tiles get the room's number, and
so does every pillar touching them (the walls around the room). A wall
pillar between two rooms keeps the later room's number.

Then a few wall tiles get the same number on all their pillars, copied
from the tile's top-left pillar (TL), so a wall piece belongs to one
room. Positions are pillars of the tile: TL, TR (right), BL (below), BR.

| Theme | Tile | Condition | Copy |
|-------|------|-----------|------|
| Cathedral | 23 | tile above is 18 | TL → TR, BR |
| Cathedral | 24 | tile to the right is 19 | TL → BL, BR |
| Cathedral | 18 | | TL → TR, BR |
| Cathedral | 19 | | TL → BL, BR |
| Cathedral | 20 | | TL → TR, BL, BR |
| Catacombs | 14 | tile above is 10 | TL → TR, BR |
| Catacombs | 15 | tile to the right is 11 | TL → BL, BR |
| Catacombs | 10 | | TL → TR, BR |
| Catacombs | 11 | | TL → BL, BR |
| Catacombs | 16 | | TL → TR, BL, BR |
| Hell | 25, 28, 23 | tile above is 18 | TL → TR, BR |
| Hell | 27, 26, 22 | tile to the right is 19 | TL → BL, BR |
| Hell | 18 | | TL → TR, BR |
| Hell | 19 | | TL → BL, BR |
| Hell | 24 | | TL → TR, BL, BR |
| Hell | 57 | | BL → TL and the pillar left of TL |
| Hell | 53 | | TR → TL and the pillar above TL |

The Catacombs and Hell do this right after numbering the rooms; the
Cathedral does it after placing the stairs. The Caves and the town have
no rooms: their walls never turn see-through. A Hell level is often one
big room: the openings in its walls along y are plain floor.

### Drawing see-through walls

A pillar is drawn see-through when its SOL **transparent** bit (bit 3) is
set and the player has seen into its room. Then:

- Every 32×32 graphic above the bottom row is drawn half see-through.
- The bottom row keeps the part right above the floor solid:
  - the **left** graphic: if it is a left trapezoid or a square, only its
    upper-left triangle is see-through, and only if the pillar's
    "transparent left" bit (4) is set (otherwise it stays solid); a left
    triangle stays solid; any other shape is see-through;
  - the **right** graphic: the same with the upper-right triangle and the
    "transparent right" bit (5).
- The upper-left triangle is the top 16 rows, row `r` (0 = top)
  see-through for `x < 30 − 2r`; the upper-right triangle is row `r`
  see-through for `x ≥ 2r + 2`. The lower 16 rows stay solid.
- A dungeon arch piece ("special") on a pillar whose room has been seen
  into is drawn see-through too.

Diablo drew see-through parts as a checkerboard (every other pixel).
*Our engine* blends them at 50%, which looks the same from a distance and
smoother at high resolutions.

## Automap

Each dungeon theme has an **AMP file** (`levels\l1data\l1.amp` …
`l4.amp`): two bytes per TIL tile (in tile order, from tile 1), a
**shape** and **flags**. Diablo has no town map: Tab in town only says
"No automap available in town". (DevilutionX added a town map from
`levels\towndata\automap.amp`, and river shapes for the Caves; neither is
in the original game.)

The map draws each tile of the 40×40 grid as a diamond, like the level.
Its two **upper edges** are where walls go: the upper-left edge (toward
x − 1) and the upper-right edge (toward y − 1).

Shapes (numbers 0–12): nothing; a lone pillar (drawn at the tile's top
corner); a wall on the left edge; on the right edge; on both; a fence on
the left or right edge (drawn like a wall); a corner (nothing, unless the
tile to its left has an arch in its right wall and the tile above has an
arch in its left wall: then a pillar); and five cave shapes that use the
lower edges: left wall plus lower-left wall, right wall plus lower-right
wall, lower-left only, lower-right only, both lower.

Flags: a door, arch or grate (half wall) in the left or the right wall;
**dirt** (solid rock outside the rooms); stairs.

**Exploring.** A tile is explored as soon as the player sees one of its
pillars (every pillar the sight crawl reaches, walls included). Seeing a
wall also explores the rock behind it:

- a wall tile that isn't rock itself explores the rock tile beyond its
  wall edge (left wall: the tile toward x − 1; right wall: toward
  y − 1; both walls: those two and the one diagonally between);
- a wall tile that is rock explores the rock corner at the wall's far end
  (left wall: the tile toward y + 1; right wall: toward x + 1);
- fences work the same way, and a rock fence also explores the rock tile
  beside it (left fence: toward y − 1; right fence: toward x − 1).

**Drawing** (the map's look; colors and sizes are ours):

- Walls are dim lines along the tile's edges. A door is a bright
  pillar-sized diamond in the middle of the wall with the rest of the wall
  dim; in the Catacombs the door diamond sits on the tile's top corner
  instead. A grate is half a wall (the half away from the top corner) plus
  a dim pillar diamond at the top corner; an arch is just that pillar.
- Cave lower walls: a dim line, or a door in the middle of it.
- Rock tiles get a few dim dots; stairs four bright lines across the tile.
- The player is an arrow pointing the way they face, at the middle of the
  view; the map moves with them.
- Tab shows and hides the map. While it is shown, + and − zoom it from
  50% (a tile half its size in the game view) to 200%.

*Our engine:* the map is drawn as lines over the game view at any
resolution, scaled with the UI; in classic 4:3 it stays inside the 4:3
picture. Only tiles that fit wholly in the view are drawn.

**Where this is.** While the map is open, the top left corner of the view
says which level it is, in small gold letters: "Level: 2", or a quest
level's name.
