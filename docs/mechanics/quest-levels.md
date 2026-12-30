# Quest levels, Diablo and the ending

Four quests take place on levels of their own, made from fixed maps (DUN
files) instead of a generator. Level 15's gate leads to level 16, where
Diablo waits. Written from Jarulf's Guide and checked against DevilutionX
1.5.5; positions are in squares of the 112 × 112 grid (a map file's square
(0, 0) is grid square (16, 16)), map rectangles in tiles of the 40 × 40
tile grid.

## Getting in and out

| Quest | Entrance | Quest level | Theme | Arrive at | Way back |
|---|---|---|---|---|---|
| King Leoric's curse | stairs in level 3's set piece | Skeleton King's Lair | Cathedral | (83, 44) | stairs at (82, 42) |
| Poisoned Water Supply | a hole in level 2 | Poisoned Water Supply | Caves | (31, 83) | stairs at (30, 83) |
| The Chamber of Bone | stairs in level 6's set piece (sealed until its book is read) | Chamber of Bone | Catacombs | (70, 40) | stairs at (70, 39) |
| Archbishop Lazarus | a red portal on level 15's pentagram | Lazarus' Lair | Cathedral | (35, 36) | a red portal at (35, 32), once Lazarus is dead |

* An entrance works when the hero stops on its square and its quest is in
  the game. Lazarus' portal is only there once Cain has the Staff of
  Lazarus.
* Coming back, the hero arrives next to the entrance: one square
  south-east of it for King Leoric's and the Chamber of Bone's stairs, one
  south-west for the Poisoned Water's hole, one south of Lazarus' portal.
* A quest level stays as it was left, like the other levels. Town portals
  work from quest levels too.
* Each quest level is built from two map files: how it looks at first, and
  how it looks once its walls have opened (the "opened" map). Opening a
  part of it copies that part of the opened map over the level.
* Only the map files' monsters and objects are there (no random monsters,
  objects or items), plus the quest's own unique monsters. Doors, lights
  and the theme's usual decorations come from the map's tiles, as on
  generated levels.
* The quest levels use one fixed palette each: the Cathedral and Lazarus'
  palette 2, the Catacombs' palette 2, and the Poisoned Water Supply its
  own foul-water palette.
* Which room each wall belongs to (for see-through walls) is meant to
  come with the map, but the map files' own room layers are empty (or one
  room for the whole map), so we find the rooms from the floor tiles, as
  on generated levels.

## Opening parts of a map

Some objects open a rectangle of the map when used:

* a **lever** opens its rectangle when pulled;
* the **skull levers** of one group open theirs once every skull lever of
  the group is pulled;
* the **crucified skeletons** of one group open theirs once every one of
  them is broken.

## Skeleton King's Lair

Entering it starts King Leoric's quest if it hadn't started (step 1). The
Skeleton King stands at (35, 47), with his skeletons from the map.

* The lever at (64, 34) opens a small secret room (tiles 20, 7 to 23, 10).
* The lever at (64, 59) opens the gate (tiles 20, 14 to 21, 16).
* The four crucified skeletons at (27, 37), (46, 35), (49, 53) and
  (27, 53) open the large secret room (tiles 8, 1 to 15, 11) once all
  four are broken.

## Chamber of Bone

* The skull lever at (37, 30) opens tiles 17, 0 to 21, 5; the one at
  (37, 46) opens tiles 13, 0 to 16, 5.
* Reading the ancient tome at (23, 37) teaches the hero one more level of
  Guardian (up to 15) and finishes the quest; a Guardian appears at the
  book's square moved by (−2, −4), and a short message says what the
  tome taught (our words). With several players one reads it and everybody in
  the game learns, wherever they are (in the original only the reader does).

## Poisoned Water Supply

Entering it starts the quest. Once every monster there is dead, the quest
is done (and in the log, even if Pepin never told of it) and the water
turns clean: the level switches to the clean-water palette, then and
whenever the hero comes back.

## Lazarus' Lair

Lazarus stands at (32, 46), Red Vex at (40, 45) and Black Jade at
(38, 49), with the map's hell spawn and advocates. How they talk and when
they attack is in `quests.md` ("Talking quest monsters").

* The magic circles glow while the hero stands on one.
* When part of a level's walls opens, doors in that part that were there
  before stay open or shut as they were (the middle room's door lies in
  the part the first book opens).
* Two books stand at (26, 45) and (45, 46), each with a small magic circle
  in front of it (at (26, 46) and (45, 47)). Read while standing on that
  circle, a book opens a side room (tiles 1, 1 to 9, 10 and 11, 1 to
  20, 10, where more of Lazarus' followers wait) and carries the hero
  into it ((27, 29) and (43, 29)). A book can be read once.
* The big circle at (35, 36) counts the books read. Once both are read and
  the hero steps onto it, it opens the way to Lazarus (tiles 7, 11 to 13,
  18; the quest's step becomes 4) and carries the hero onto Lazarus'
  stage at (35, 46), where he speaks. (In our game the way also opens if
  the hero gets onto that square without the circle.)
* Both books and the big circle make the sound of a teleport as they carry
  the hero.
* When Lazarus has finished speaking, the walls around his stage open
  (tiles 1, 18 to 20, 24) and he and his followers attack.
* When Lazarus dies, a red portal opens at (35, 32): it leads back to
  level 15.

## Lazarus' red portal on level 15

Once Cain has taken the Staff of Lazarus, a red portal stands on level
15's pentagram whenever the hero is on that level (the quest's step goes
from 2, "staff given", to 3, "portal open", the first time). Stepping
into it leads to Lazarus' Lair. Red portals give light like a town
portal but use their own red picture, and they stay open.

## Level 15's gate

Level 15's way down is a pentagram. It stays sealed (no stairs) until
Lazarus is dead; then it is open whenever the hero comes to level 15 (a
level 15 seen before opens its 5 × 5 tiles of pentagram when the hero
comes back).

## Level 16

Level 16 has a large room in each quarter; Diablo's four chambers are map
pieces stamped into them, at fixed offsets from the top-left room's corner
(`hold`): the first at hold + (4, 4), the second at (27 − hold x,
1 + hold y), the third at (1 + hold x, 27 − hold y), the fourth at
(28 − hold x, 28 − hold y). The second to fourth start sealed (their "a"
maps) and have opened versions (their "b" maps).

* The level is built with the four corner rooms (14 × 14 tiles) kept
  free of dividing walls and the chambers in their opened look; then the
  second to fourth chambers get their sealed look on top.
* The chambers' monsters come from their maps; Diablo stands in the
  fourth, at its square (8, 8). Besides them, only advocates and blood
  knights roam the level, and the only objects are the chambers' skull
  levers (no chests, barrels or decorations).
* The skull lever in the first chamber opens the second chamber (11 × 12
  tiles from its corner); the one in the second opens the third (11 × 11);
  the two in the third, once both are pulled, open the fourth (9 × 9).
* Coming to level 16 for the first time plays a sound of its own.

## Diablo

Diablo fights like the fire-casting demons: he circles the hero and
casts his apocalypse when he can see the hero, or walks up and strikes.
His apocalypse puts a blast of fire on the hero's square if nothing is in
the way, for 40 points of damage (a hit roll and a block chance apply,
like other monster spells); the blast hits at most once. His life is a
quarter of the table's 3333 in a single-player game (the table holds the
expansion's value, which the original halves, and single player halves
every monster's life).

When Diablo dies:

* his death cry plays and Diablo's quest is done;
* every other monster on the level falls dead at once (no experience, no
  loot), and missiles still in flight toward the hero vanish;
* the hero can no longer act and the view slides toward Diablo, one
  square per tick;
* seven seconds later the game ends: the ending's movies play (see
  `cutscenes.md`), then the main menu opens.
