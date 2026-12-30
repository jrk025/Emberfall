# Dungeon levels

How Diablo builds its 16 dungeon levels, in our own words. Sources:
DevilutionX `Source/levels/drlg_l1.cpp` … `drlg_l4.cpp`, `gendung.cpp`,
`trigs.cpp` (read for the rules and data values; our code is our own).

## Which level uses which theme

| Levels | Theme | Files (`levels\lNdata\`) |
|--------|-------|--------------------------|
| 1–4 | Cathedral (`l1`) | `l1.cel`, `l1.min` (10 rows per pillar), `l1.til`, `l1.sol`, `l1s.cel` |
| 5–8 | Catacombs (`l2`) | `l2.cel`, `l2.min` (10 rows), `l2.til`, `l2.sol`, `l2s.cel` |
| 9–12 | Caves (`l3`) | `l3.cel`, `l3.min` (10 rows), `l3.til`, `l3.sol` |
| 13–16 | Hell (`l4`) | `l4.cel`, `l4.min` (16 rows), `l4.til`, `l4.sol` |
| 17–20 | Nest (Hellfire, `nlevels\l6data\l6`) | like the Caves' |
| 21–24 | Crypt (Hellfire, `nlevels\l5data\l5`) | like the Cathedral's, with `l5s.cel` |

Each level picks one of four palettes at random: `lN_1.pal` … `lN_4.pal`.

## The two grids

A level is designed on a **40×40 tile grid** ("dungeon" grid). Each tile is a
TIL entry (numbered from 1) that becomes 2×2 pillars, so the tile grid covers
pillars 16…95 of the 112×112 pillar grid: tile (i, j) → pillars
(16 + 2i, 16 + 2j) … (17 + 2i, 17 + 2j). Everything outside is filled with
the theme's "nothing here" tile (Cathedral: 22, the dirt block).

Tile numbers have a meaning per theme (floor, wall facing this way, wall
end, door, …). Generators first decide *where floor is* and then turn that
into tile numbers with fixed rules, then add decorations and stairs.

## Walls are drawn on the far side of empty squares

Diablo only draws walls on the north-west and north-east sides of a room
(the sides "behind" what you look at). So a wall tile sits on the empty
square *above* (north-east, −y) or *left of* (north-west, −x) a floor
square. The squares below and right of a room stay plain dirt.

## Cathedral (levels 1–4)

### Layout (floor mask)

1. Pick horizontal or vertical (coin flip). Up to three 10×10 **chambers**
   sit in a row (at tile x = 1, 15, 29, y = 15; swapped for vertical), joined
   by a 6-wide **hallway**. Each outer chamber is dropped with a 50% chance;
   the middle one is always there if an outer one is missing.
2. From every chamber, **rooms bud off** on both sides across the layout
   direction: a room is 2, 4 or 6 tiles on each side (even numbers), centred
   on its parent, and must have a one-tile gap to everything else. Each new
   room buds again, alternating direction (with a 1-in-4 chance of flipping),
   until there's no space.
3. If the floor area is too small, start again: at least 533 tiles on level
   1, 693 on level 2 and 761 deeper down.

### From mask to tiles

For each tile (i, j), look at it and its neighbours to the east (i+1, j),
south (i, j+1) and south-east (i+1, j+1):

- floor → **Floor (13)**;
- empty, with floor east and south but not south-east → Floor (a lone
  diagonal corner gets filled in);
- empty, with floor east, south and south-east → **inner corner (16)**;
- empty, floor south → **wall running along x (2)**;
- empty, floor east → **wall running along y (1)**;
- empty, floor only south-east → **outer corner post (4)**;
- otherwise → **dirt (22)**.

Then the chambers are stamped in: floor with four pillar tiles (15) at
(4, 4), (7, 4), (4, 7), (7, 7) inside the chamber, and arches (11/12 and
their ends) in the chamber walls where the hallway enters.

### Fix-up rules

Three scans over the grid (rows top to bottom, each row left to right)
replace tiles next to each other so wall ends, corners and the dirt edges
use the right graphics. Each rule reads "if this tile is A and its
neighbour in direction D is B, that neighbour becomes C". The full lists
are in `crates/core/src/dungeon/cathedral.rs` (`FIX_PASS_1` … `3`).

### Interior walls and doors

Every wall start (corner 3, wall ends 6/7, walls 1/2) that faces a straight
run of floor with floor on both sides can grow a **dividing wall** through
the room, if the run ends at another wall. The run is turned into wall
tiles; one random tile in it becomes a **door** (25/26), or an **arch**
(1 in 6). One in four walls is built entirely of arches, one in four as a
**fence**. Chambers never get dividing walls.

### Stairs

Stairs are small fixed patterns ("minisets"): a search pattern that must
match the grid, and the tiles that replace it. The search starts at a
random tile and walks forward through every position; positions with
x ≤ 12 or y ≤ 12 are skipped (an old Diablo quirk, kept so the stairs are
not glued to the map edge).

- **Up** (4 wide × 4 high): a straight interior x-wall (2) four tiles long,
  with floor (13) above and two rows below. Replaced by tiles 66, 6 / 63,
  64, 65 / 67, 68. The player arriving from above stands at
  tile + (3, 4) → pillar (2x + 16 + 3, 2y + 16 + 4).
- **Down** (4 × 3): floor only. Replaced by 62, 57, 58 / 61, 59, 60. The
  player arriving from below stands at pillar (2x + 19, 2y + 19).

If either set of stairs can't be placed, the whole level is generated
again.

### Finishing touches

- Dirt edge tiles that don't continue get their "end" variants (199, 200,
  202, 204, 205); a few corner tiles become arch ends.
- **Decorations:** each tile has a 1-in-4 chance of becoming a random
  decorated version of itself (cracks, banners, …) from a fixed table.
- **Floor variety:** every plain floor becomes 13, 162 or 163 at random.
- **Specials:** pillars 11, 70, 210, 320, 340, 417 get special sprite 1 of
  `l1s.cel`, pillars 10, 248, 324, 330, 343, 420 sprite 2, 252 → 3,
  254 → 4, 258 → 5, 266 → 6 (the arch tops drawn over the player).

## Catacombs (levels 5–8)

The Catacombs are built in two steps: first a **floor plan** where every
tile is one of *empty*, *floor*, *wall* or *door*, then a pattern table
turns the plan into tile numbers. Rock (tile 12) fills everything else.

### Rooms by splitting

Start with the area from (2, 2) to (39, 39):

1. If the area is narrower or shorter than 2 tiles (or 80 rooms exist),
   stop.
2. Pick a room size: along each axis, if the area is more than 4 tiles,
   4 + random(min(area, 10) − 4), otherwise the whole area.
3. Put the room at a random offset inside the area (pushed back if it
   sticks out), clamped to 1–38. Its edge is wall, its corners are marked
   as corners, its inside is floor.
4. If this room was made for a parent room, remember a **hall** from a
   random non-corner spot on the wall facing the parent to a random spot
   on the parent's facing wall.
5. Split the rest of the area into four parts around the room, keeping 2
   tiles away from it, like a pinwheel: for a tall room, the part left of
   it reaches to its bottom, the part right of it from its top, the part
   below it from the area's left, the part above it to the area's right
   (a wide room turns the pinwheel the other way). Repeat from step 1 for
   each part, with this room as their parent.

### Halls

Halls are dug in the order they were made. Each starts on the child
room's wall heading toward the parent and ends one tile before the
parent's wall; both end points become doors (not on a corner, not next to
another door). Before digging, two coin flips decide whether the hall is
one tile wider on its left/upper side and on its right/lower side.

Each step:

- turn back at the map edge (x or y ≤ 1 or ≥ 38), and turn away from a
  room corner instead of passing through it (top-left corner: go right;
  top-right: down; bottom-left: up; bottom-right: left);
- step. On empty ground, lay hall floor (and the widening beside it); if
  we just came out of a room, the wall we left through becomes a door.
  Hitting a plain wall from outside makes a door; anything that isn't hall
  floor means we're inside a room now;
- steer toward the end: if it's further away along x, with chance
  min(2·dx, 30)% turn toward it along x, otherwise with chance
  min(5·dy, 80)% turn toward it along y. A few extra rules stop the hall
  from running sideways when it's lined up with the end, or one tile off.

Afterwards corners become plain wall, hall floor becomes floor, and every
empty tile touching hall floor becomes wall.

### Filling empty space

While more than 700 tiles are empty (at most 100 tries), pick a random
wall tile. If it's a straight piece of outer wall (three floor tiles on
one side, three empty on the other), grow a room from it into the
emptiness: first along the wall as far as the empty ground goes (up to 14
tiles), then away from the wall (up to 12), each time stopping two tiles
short of whatever is in the way. Rooms that end up 5 tiles or smaller
either way are dropped. The new room's walls are knocked through where
there's floor on both sides. If more than 700 tiles are still empty, the
whole level is thrown away and made again.

### Plan to tiles

Each tile looks at its 3×3 neighbourhood in the plan and becomes the tile
of the last pattern in a fixed table of 71 that matches (outside the map
matches anything). A few neighbour fix-ups then tidy mismatched wall ends.

### Stairs and doors

Stairs are 4×4 pieces stamped on open floor at a random spot (up first,
then down); if either doesn't fit, the whole level is made again. The
player arrives at the up stairs' pillar + (5, 4), or the down stairs'
pillar + (4, 6).

Then: doors that don't face floor become wall; every straight wall
between two floor areas without a door gets one at its end; doors next to
a wall corner use corner-door tiles; and rock edges that stop get end
pieces.

### Finishing touches

Doors right next to pillars are moved one tile; 80 arch pieces are
stamped wherever they fit; cracked walls, rubble, gore, collapsed walls,
platforms and oil spills are scattered with small chances (never close
to the same piece); one in four tiles turns into a random variant of the
same kind (if that variant isn't within two tiles); floor at the foot of
a pillar gets a shadow.

Arch tops are special sprites from `l2s.cel`: pillars 540, 177 and 550
get sprite 5, pillars 541 and 552 sprite 6; pillar 131 puts sprite 2 one
pillar below it and sprite 1 two below; pillars 134 and 138 put sprite 3
one pillar to the right and sprite 4 two to the right.

## Caves (levels 9–12)

The Caves start as a yes/no **floor grid** grown out of a small room, then
each tile is picked from the pattern of floor around its corner.

### Growing the floor

1. A 3×3 block at random somewhere in (10–29, 10–29).
2. From each of its four sides a new block sprouts: 3 or 4 tiles each way,
   lined up with the side it grows from (shifted along when it's smaller,
   back when it's bigger). A block is only placed if it lies inside
   x 2–33, y 2–37 and nothing is there yet; its inside is always floor,
   each tile of its edge only half the time. Three times in four a placed
   block sprouts blocks off its own three other sides, and so on.
3. Clean-up: wherever two floor tiles touch only diagonally, one of the
   two other tiles of that 2×2 square is filled (picked by a coin flip);
   single gaps with floor all around are filled; along straight edges
   longer than 3 tiles, half the time the row of rock beside the edge is
   re-rolled tile by tile (rough cave walls); the diagonal fix again; the
   last row and column are rock.
4. The level is thrown away unless it has at least 600 floor tiles, all
   connected.

### Floor to tiles

Each tile looks at the four floor squares around its bottom-right corner
(bottom-right = 1, bottom-left = 2, top-right = 4, top-left = 8) and becomes
`[8, 11, 3, 10, 1, 9, 12, 12, 6, 13, 4, 13, 2, 14, 5, 7][sum]`: 8 is rock,
7 open floor, the rest wall shapes. The two diagonal shapes (6 and 9) each
have two looks, picked at random.

### Stairs

Up stairs go where a wall runs along x with rock above and floor below;
down stairs where a wall runs along y with rock on the left and floor on
the right. The player arrives at the up stairs' pillar + (1, 3), or the
down stairs' pillar + (3, 1).

### Lava pools

From every rock tile, a search spreads through rock and along the cave
walls around it (each wall shape says which way the wall continues). If
it stays small (more than 4 and at most 40 tiles) and never reaches the
map edge or the big outer rock, it's an island standing in the cave; a
quarter of the time it becomes a lava pool (each rock/wall shape has a
matching lava edge piece). A level without any pool is made again. Rock
left touching lava becomes lava too.

### Rivers

Up to four lava rivers (200 tries). A river starts on a pool's edge and
flows away from the pool across open floor: each step tries a random
direction first and then the others in turn, never back into the pool;
after its first bend it may also never turn back the other way, so it
can't loop. Bends get corner pieces. It must end against a cave wall with
rock behind it, be at least 7 tiles long, and get a **bridge**: a
straight piece with floor on both sides across it and no other river tile
next to it there. Otherwise the river isn't made.

### Fences and finishing touches

- Small leftover bits of wall are turned into floor or lava (fixed
  patterns with set chances); some outer corners are opened up.
- Half of the long straight walls get a railing along the top.
- From every floor tile, a fence is tried along x or y (coin flip): it
  runs both ways through floor (and into walls) as long as it isn't right
  next to another fence. It's only built if both ends stop on something
  other than floor, and it leaves one random gap. Gaps with fence on both
  sides become **gates** (doors), if a gate can hang on one of the sides.
- Stalagmites, cracked walls (never next to another crack) and rubble are
  scattered with small chances.

The Caves have no special sprites.

## Hell (levels 13–16)

Hell levels are **symmetric**: only the top-left quarter (20×20 squares)
is laid out, then mirrored into the other three quarters.

### Rooms in the quarter

1. A first room near the middle of the quarter: 2–6 squares each way
   (14×14 on level 16), placed at random between halfway and the far edge.
2. Off a room, a pair of rooms grows, centred on it: one on each side
   (left and right, or above and below). Three times in four the
   direction flips from the parent's. The first room of the pair gets 20
   tries at an even size (2, 4 or 6 each way) that fits with a one-square
   margin, except where it touches its parent; the second room mirrors it
   on the parent's other side (same size) if that fits too. Each placed
   room grows its own pair.
   (For a room on the left, Diablo checks the margin box with its width
   and height swapped; that shapes how Hell looks, so we keep it.)
3. The quarter's top row and left column are cleared. A quarter with
   fewer than 173 floor squares is made again.

### Joining the quarters

Before mirroring, a corridor 2 squares wide is cut from the quarter's
right edge (the middle of the map) to the nearest room, in a row where
the rightmost room square continues straight down (starting from a
random row and moving on to the next until one works); then the same
from the bottom edge, in a column where the lowest room square continues
straight right. Mirrored, these join all four quarters.

### Floor to tiles

A floor square is floor (tile 6). An empty square looks at its right,
lower and lower-right neighbours and becomes the matching wall piece, or
nothing (tile 30). Then 158 neighbour rules in six passes fix up how the
wall pieces join.

### Dividing walls

From a wall piece, a straight run of floor (with floor on both sides)
more than 3 squares long that ends on another wall piece gets a wall,
along x or along y, with a 1-square opening at a random spot.

### Stairs and the gate

Up stairs (4×5) and down stairs (5×5) go on open floor; the player
arrives at the up stairs' pillar + (6, 6) or the down stairs' pillar
+ (7, 5). Level 15 has no stairs down: a **pentagram** leads to level 16
instead (pillar 369 is the gate, the player arrives at its pillar
+ (6, 5)). In Diablo the gate only opens later in the story.

### Finishing touches

Corner joints are tidied, floor left of some walls gets shadows, outer
wall pieces next to floor or walls use their corner variants, one in
three tiles becomes a random variant of the same kind, and one in ten
floor tiles gets one of three extra looks (95–97; each has one solid
pillar, so we keep them off the arrival squares).

**Our engine for now:** the level 15 gate is always open (it comes with
the quests), and level 16 doesn't yet have Diablo's chambers (four DUN
pieces placed in the 14×14 rooms).

## Nest (levels 17–20, Hellfire)

The Caves' way of growing floor, with other tiles on top:

1. The floor grows as in the Caves (no lava, no rivers, no fences) until it
   is big enough and all one piece.
2. Stairs up (on level 17: the way up to town), and stairs down except on
   the last level.
3. Four kinds of slime pools are scattered over it; a level with fewer than
   three kinds is made again.
4. Islands, other looks of the rock, growths on the walls and other looks of
   the floor, each with its own chance.
5. Like the Caves, it has no rooms: walls never turn see-through.

## Crypt (levels 21–24, Hellfire)

The Cathedral's rooms (with a set piece on level 24: Na-Krul's room, see
`hellfire.md`), with its own walls:

1. Rooms and walls as in the Cathedral, the stairs up (on level 21: the way
   up to town) and down (none on 24).
2. Smoother dirt edges, whole corners, statues and arches in the walls, long
   walls with coffins, pits of fire, and shadows next to pillars and wall
   ends.
3. The deeper, the more is broken: tiles get a cracked, a broken or a
   leaking look (30 %, 15 % and 5 % on level 21, up to 30 %, 20 % and 20 % on
   24), and more other floors, second looks of walls and things standing on
   open floor (pillars, a star).

## Stairs triggers

A level change happens when the player steps on a trigger pillar (pillar
numbers count from 0):

| Theme | Up | Down |
|-------|----|------|
| Cathedral | 128 | 114 |
| Catacombs | 266 | 270 |
| Caves | 170 | 167 |
| Hell | 82 | 119 (level 15: 369, the pentagram) |
| Nest | 65 | 62 (to town on 17: 79) |
| Crypt | 157 | 125 (to town on 21: 183) |

A click doesn't have to hit that pillar. The staircase's whole picture counts
(its pillars are listed in `Theme::stairs_pillars` and `town::stairs_pillars`),
in the Caves and the Nest also the two squares before the stairs down. The
squares that town portals, red portals and quest entrances stick up over count
for those: up and left of them by (1,0), (0,1), (1,1), (2,1), (1,2) and (2,2).

In town, square **(25, 29)** leads down into the Cathedral; arriving back
in town from level 1 puts the player on (25, 31). Levels 5, 9 and 13 also
get a second staircase straight to town (pillars 558, 548 and 421) in games
begun since the shortcuts came (`shortcuts` in the save): older games keep
their levels as they were. Its town end is shut until it is opened: see
"Ways down" in `levels.md`.

## Doors

A door is a pillar that shows a closed door, and closed door pillars are
**solid**. Diablo turns each one into a door object when the level loads;
clicking it swaps the pillar for an open-door pillar (not solid) and back.
A *left* door sits in a wall running along y, a *right* door in a wall
running along x.

| Theme | Closed left → open | Closed right → open | Special sprite (left/right) |
|-------|--------------------|---------------------|-----------------------------|
| Cathedral | 43, 50 → 392; 213 → 407 (blood) | 45, 55 → 394 | 7 / 8 |
| Catacombs | 12, 540 → 12 | 16, 541 → 16 | 5 / 6 |
| Caves | 530 → 537 | 533 → 540 | – |
| Hell | no doors | | |

Cathedral doors also change their frame: opening a left door swaps the
pillar at −y, a right door the pillar at −x, using a fixed table
(42 → 391, 44 → 393, 49 → 410 (left) / 411 (right), 53 → 396, 54 → 397,
60 → 398, 66 → 399, 67 → 400, 68 → 402, 69 → 403, 71 → 405, 211 → 406,
353 → 408, 354 → 409, 410/411 → 395). The special sprite is the top of
the door frame, drawn again over a player standing in the doorway.

Catacombs levels are generated with the *open* door pillars; Diablo closes
them when it creates the door objects.

**Our engine for now:** door objects come in Phase 12, so every door is
opened when a level is built. Without that, many levels can't be crossed
(rooms often connect only through doors).
