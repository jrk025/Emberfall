# Blood

Ours alone: in the original a monster's blood is only what is painted in its
death animation. Code: `crates/game/src/blood.rs` (what happens),
`blood_shapes.rs` (the shapes) and `crates/render/src/stain.rs` with
`sprites.wgsl` (how stains are drawn).

## What happens when a monster dies

- Blood spurts **away from the hero who killed it** (of several who hit it,
  from the nearest): one splash falls in a piece, and 2 to 5 jets throw drops,
  each jet its own way, as strong as it happens to be, and at its own moment.
- **Every drop flies by itself**, about 30 for a monster: many small ones and a
  few big ones. It leaves a stain where it lands, longer the faster it came in
  and turned the way it flew. Big drops throw off small ones, and on a wall
  they run down. So no two deaths look alike.
- A red mist hangs in the air for less than half a second.
- A wall up to 3 pillars behind the monster gets a splash if the blow went
  that way; a wall right beside it always does. The blood **runs down** for 6
  seconds. Only walls that show their face to the player can have any.
- A pool **spreads** under the body for 5 seconds.
- Blood shines while it is wet. After 5 seconds it begins to dry, and 45
  seconds later it is dark and dull. It stays as long as the game goes on,
  also while the hero is on another level.

## Not everything bleeds red

| Monsters | What they leave |
|---|---|
| Most | Red blood |
| Zombies, the Unraveler's family | Old, dark blood, hardly wet |
| Acid beasts | Green acid |
| Magma demons, the fire family | Molten rock: glows, and is black and cold after 9 seconds |
| Skeletons, Leoric, whoever dies as a statue (Stone Curse) | Splinters of bone, nothing on walls |
| The golem | Nothing |

## Footprints

Who steps into a pool or the thick part of a splash while it is wet has blood
on their soles. From then on every half pillar one foot, left and right in
turn, leaves a print that points the way they go. Each print is weaker than the
one before, until the soles are clean after about 16 steps. The fresher the
blood, the more steps. Prints fade within 90 seconds. Acid sticks to soles,
too; molten rock and bone don't. All heroes leave prints, monsters don't.

## How stains are drawn

A stain lies on a plane, the floor or a wall's face. For every picture of the
level that it touches, that same picture is drawn again, but the shader shows
only the stain, on exactly the pixels the picture has. So stains end where the
stone ends, are covered by what stands in front, follow the smooth light, the
original's light and see-through walls, and the stones show through where the
blood is thin. Lava swallows what falls on it.

How thick a stain is at each point comes from 128 shapes of 128 × 128 points,
made of round blobs by our own code, at random and new at every start of the
program: 34 splashes and 20 streaks for the floor, 34 for walls, and others for
pools, drops, bone and soles.
A stain grows by showing first only its thickest points and then more and more:
so pools get wider, and the runs on a wall, which get thinner toward their end,
get longer.

## Limits

- It is only for the eye: the rules never ask about it, it has random numbers
  of its own, and it isn't saved or sent to other players.
- Bodies whose death wasn't seen (from a saved game, or of a level another
  hero was on) lie in dry blood.
- A stain belongs to what its pillar looked like: if a door opens or a wall
  falls, its stains are gone.
- A level keeps at most 8000 stains (well over 100 kills); then the oldest go.
- Turned off under DISPLAY, LIGHT, BLOOD. Turned on again, the bodies have dry
  blood.
