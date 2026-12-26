# Player movement and animation

## Grid and directions

The player always stands on one square (pillar) of the 112×112 level grid
and moves one square at a time, in one of 8 directions. Sprite groups in
player and monster CL2 files come in this order (group 0 first), with the
grid step each direction takes:

| Group | Direction | Grid step (x, y) | On screen |
|-------|-----------|------------------|-----------|
| 0 | South | (+1, +1) | straight down |
| 1 | South-west | (0, +1) | down-left |
| 2 | West | (−1, +1) | straight left |
| 3 | North-west | (−1, 0) | up-left |
| 4 | North | (−1, −1) | straight up |
| 5 | North-east | (0, −1) | up-right |
| 6 | East | (+1, −1) | straight right |
| 7 | South-east | (+1, 0) | down-right |

A step into a square that isn't walkable is not allowed. A step in a
*diagonal grid* direction (South, West, North, East: both x and y change)
is also blocked if either of the two squares it squeezes between is a wall,
so nobody walks through the corner where two walls meet.

## Timing

Logic runs at 20 ticks per second.

* **Walking:** one square takes **8 ticks** (0.4 s), whatever the
  direction. The walk animation has 8 frames shown one per tick, so one
  walk cycle = one square. During the walk the sprite slides 1/8 of the way
  per tick from the old square to the new one. Because a West/East step
  covers 64 screen pixels and the others 32–36, sideways walking *looks*
  faster; that's how Diablo is.
* **In town (ours):** with FAST TOWN WALK (off at first) one square takes 5
  ticks there (Hellfire's jog takes 4). All 8 frames are shown, spread over
  the ticks, and the legs move until the feet stop. The footsteps are heard
  (Hellfire's jog is silent). With friends, the host's setting counts for everybody.
* **Standing:** the stand animation loops, each frame shown for 4 ticks.
  In town the Warrior's stand animation has 20 frames; in the dungeon 10.
* Town and dungeon use different stand/walk animations (relaxed in town,
  weapon raised in the dungeon). Town: 20 stand / 8 walk frames for all
  three classes.

## Sprite files

`plrgfx\<class>\<c><a><w>\<c><a><w><anim>.cl2`

* class folder `warrior` / `rogue` / `sorceror`; `<c>` = `w` / `r` / `s`
* `<a>` armor: `l` light, `m` medium, `h` heavy
* `<w>` weapon: `n` none, `u` shield only, `s` sword, `d` sword + shield,
  `b` bow, `a` axe, `m` mace, `h` mace + shield, `t` staff
* `<anim>`: `st` stand (town), `wl` walk (town), `as` stand (dungeon),
  `aw` walk (dungeon), `at` attack, `ht` hit, `dt` death, `bl` block,
  `fm` / `lm` / `qm` fire / lightning / other spell

A new Warrior has a short sword, a buckler and light armor: `wld`.
Stand and walk frames are 96 pixels wide for all three classes.

## Where the sprite is drawn

A character's sprite is centered horizontally on its square's floor diamond,
and its bottom edge lines up with the diamond's bottom corner (16 pixels
below the diamond's center).

While walking, the sprite is drawn in the drawing turn of the square that is
further *in front* of the two squares involved: for a step from (x1, y1) to
(x2, y2) that's square (max(x1, x2), max(y1, y2)). That way walls between the
two squares never cut through the walking character.

## Sources

* DevilutionX 1.5.5 `Source/player.cpp` (direction table, walk handling,
  frames and ticks per frame per animation), `Source/playerdat.cpp`
  (frame counts and widths per class), `Source/engine/path.cpp` (diagonal
  corner rule).
