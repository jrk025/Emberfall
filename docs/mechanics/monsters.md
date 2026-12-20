# Monsters

How Diablo's monsters are described, which ones appear on a level, how many,
and how they behave. Sources: DevilutionX's monster table and monster code
(read for the rules, not translated), Jarulf's Guide chapter 3. The fight
rules themselves (to-hit, damage, XP) are in [combat.md](combat.md).

## The monster table

Diablo has 110 monster types, Hellfire 26 more (see `hellfire.md`). Each
type has the values below. Our copy is `data/monsters.ron`.

| Field | Meaning |
|---|---|
| name | What the player sees ("Fallen One"). Some names are used twice: the spear and sword Fallen, the axe and bow skeletons, the mace and bow goat men. Our `id` tells them apart. |
| sprites | Folder and file prefix under `monsters\`. The animations are `<prefix>n.cl2` (stand), `w` (walk), `a` (attack), `h` (got hit), `d` (death) and `s` (special). |
| sounds | Same idea for the sound files (Phase 13). |
| recolor | A TRN file under `monsters\`: a 256-byte color table that turns, for example, the grey skeleton white. Many types are recolors of another type's sprites. |
| width | Frame width in pixels (needed to decode the CL2 files). |
| budget | How much memory the type's graphics take, in the original's units. A level only gets as many types as fit in a budget of 4000. |
| stand … special | Each animation's number of frames and how many ticks each frame is shown. |
| dungeon levels | The levels (1–16) the type can appear on. |
| level | The monster's level, used in the hit formulas and for XP. |
| life | Lowest and highest hit points. |
| ai | Which behavior it uses (below). |
| intelligence | 0–3; makes most behaviors attack and move more eagerly. |
| abilities | `Hidden` (starts invisible), `Search` (finds paths around obstacles), `OpenDoors`, `Knockback` (pushes the player back one square on a hit). |
| attack hit | Chance to hit, the attack animation's frame on which the hit lands, and the damage range. |
| special hit | The same for the special attack, for types that have one. |
| armor | Armor class: lowers the player's chance to hit it. |
| class | Undead, Demon or Animal: some weapons do more or less damage against each. |
| resists | Magic, fire, lightning (and acid): resistant or immune (Phase 11). `hell_resists` are used on Hell difficulty (`difficulty.md`). |
| click area | Which squares around the monster the mouse can point at to select it: 1 = its own square, 2 = the square diagonally behind it, 4 = two squares up (tall monsters). Most types have 3. |
| drops | Normal, nothing, or a fixed unique item (Phase 10). |
| exp | Experience for killing it, before the level adjustment. |
| availability | `Always`; `Retail` (not in the shareware version); `Never` (unused leftovers in the data, never placed). |

## Which types a level gets

1. All types whose dungeon levels include this level and that aren't
   `Never` are candidates.
2. Types are drawn at random, one at a time, and added while their graphics
   still fit in the budget of 4000 (a type that no longer fits is dropped
   from the candidates). At most 24 types. In practice a level gets three to
   six types.
3. Quest monsters (the Butcher, the Skeleton King...) and unique monsters
   with their followers come on top of this. They are Phase 12.

## How many, and where

* Count the open squares of the level (not solid, inside the 80×80 middle of
  the 112×112 grid). One monster per 30 open squares (multiplayer adds half
  again; we are single player).
* Monsters come in groups of one type. A group's type is chosen at random
  from the level's types. On level 1 every group is a single monster. Other
  levels: half the groups are single; the rest have 2–3 monsters (level 2) or
  3–5 (deeper).
* A group starts on a random free square, then each member is put on a
  random step (one square in a random direction) from the previous one,
  staying in the same room as the first. A square is free if it's open, no
  one stands on it, and it can't be seen from the stairs: before placing
  monsters the game looks from each stairs square with a sight radius of 15,
  and nothing is placed where that look reaches. So nothing waits right at
  the stairs when the player arrives.
* Each monster gets a random life between the type's lowest and highest,
  **halved** in single player (at least 1), a random direction, and a
  random point in its stand animation.

Diablo keeps life in 64ths of a point. Monsters regenerate every tick while
hurt: monster level ÷ 2 sixty-fourths (level 1: one sixty-fourth). A level
10 monster gets back 5/64 of a point per tick, about 1.5 points a second.

## Knowing where the player is

Every tick a monster checks whether its square is in the player's sight
(the same sight the player uses to see it). If so, it is fully alert: it
knows where the player is going. Out of sight it stays alert for 255 more
ticks (about 13 seconds), heading for the last place it saw the player.
Monsters that were never alerted don't move at all (except zombies, below).

Distance in all of this is "walking distance": the larger of the x and y
differences (diagonal steps count as one). "Next to" means distance 1.

## Moving

* A monster walks one square at a time. A step takes the walk animation's
  length (frames × ticks per frame): a zombie needs 24 ticks per square, a
  Fallen One 11, most others 8. While walking, it blocks both squares.
* "Walk toward": step straight at the target; if that square is blocked,
  try 45° to the left or right (random order), then 90°.
* "Walk around": when the line to the player is blocked (by a wall or other
  monsters) for 5 ticks, monsters with the `Search` ability look for a path
  (up to 25 steps) and take its first step.
* "Circling": some types sometimes don't walk straight at a player who is in
  the same room, but swing around in a curve (90° turn, then 45°, then
  straight), for up to twice the distance, which makes groups surround the
  player.
* After every finished action (step, attack...) the monster decides again
  right away, so steps follow each other without a pause.

## Behaviors

Each tick, a standing monster's behavior chooses what to do. "Roll" means a
random number 0–99; *i* is its intelligence.

* **Zombie** — only acts while its square is in sight. Each tick it acts
  with chance 2i+10%: next to the player it attacks; further than 2i+4
  squares it shambles in its facing direction (or a random one, 2i+20%);
  otherwise it walks toward the player. Slow and aimless.
* **Skeleton** (axe and sword skeletons, captains) — if not next to the
  player: walk toward them, or (35 − 4i% of the time) wait 15 − 2i + 0–9
  ticks. Next to the player: attack with chance 2i+20% (always right after a
  wait), else wait 2(5−i) + 0–9 ticks.
* **Skeleton archer** — closer than 4 squares: step away (after standing
  more than 20 ticks with 2i+13%, or right after a step with 2i+63%).
  Otherwise shoot an arrow with chance 2i+3% per tick if the line is clear.
* **Fallen** — like a skeleton, plus: at the end of a stand animation,
  one in four times it shouts (special animation): it heals a little (2i+2
  sixty-fourths of a point) and every Fallen within 2i+4 squares becomes
  aggressive for 30i+105 ticks
  (walks at the player and attacks when next to them). When a monster dies,
  every Fallen within 4 squares runs away from that spot for 8 − level
  squares (at least 2).
* **Scavenger** — below half life it stops fighting and looks for a corpse
  within 4 squares in sight, walks there and eats (special animation, +1
  point per bite) until back at three quarters of its life (at most 10
  tries). Otherwise it fights like a skeleton.
* **Overlord** (the fat ones) — walks toward the player (after standing more
  than 20 ticks with 4i+20%, or right after a step with 4i+70%); next to
  them attacks with 4i+15%, or uses the special attack with 5% more.
* **Bat** — walks toward the player (i+13% / i+63%). Next to them it
  attacks with 4i+8% and then flies away: one step back, one step to a
  side. (Glooms also charge; Familiars add a lightning bolt — Phase 11.)
* **Goat man** and **gargoyle** (and several Hell types) — circle around a
  player in the same room (one in four times when 4+ squares away), walk at
  them (2i+28% after a pause, 2i+78% right after a step), attack when next
  to them with 2i+23% (a hurt goat man uses its special attack half the
  time).
* **Goat archer** (and succubi) — when alert, face the player; right after
  shooting wait 0–19 ticks; closer than 4 squares step away with 10(i+7)%;
  then shoot if the line is clear.
* **Gargoyle** — starts as a stone statue (special animation, frozen) and
  wakes when the player comes within i+2 squares. Below half life it flies
  away, and once i+2 squares away turns back to stone to heal.
* **Horned demon** (rhino types) — charges from 5+ squares away (Phase 11:
  the charge is a missile in the original); otherwise circles and walks like
  the goat men, attacks next to the player with 2i+28%.
* **Hidden** (Hidden, Stalker, Unseen, Illusion Weaver) — invisible until
  the player is within 5 − i squares, then fades in (special animation);
  fades out again (special animation backwards) when the player is 6 − i or
  more squares away. After being hit it runs away (the Unseen sideways)
  until 8 steps away or 8 − i squares from the player. It attacks when next
  to the player with 4i+10%, and only acts in the light.
* Spell casters (magma demons, storm demons, acid beasts, counselors,
  succubi, Diablo) shoot spells in the original, and vipers, drakes and
  horned demons charge. Those missiles and charges come with the spells in
  Phase 11; until then these monsters move and melee like goat men (horned
  demons like themselves, minus the charge).
* Quest and unique monsters (Skeleton King, Butcher, Gharbad, Snotspill,
  Lazarus, Lachdanan...) come in Phase 12.

## Being hit and dying

* A hit that does at least monster level + 3 points knocks the monster into
  its hit animation (interrupting a step or attack: it goes back to the
  square it came from) and turns it toward the attacker. Smaller hits only
  take life. The Hidden types are always knocked back.
* At 0 life it plays its death animation. The last frame stays on the floor
  as a corpse (scavengers eat these). The killer gets experience.

## Pointing at a monster

The info box tells the monster's name and, the more of its type have died
in this game (whoever killed them), the more about it:

| Dead of its type | Lines |
|---|---|
| any | "Undead, total kills: n": its kind of creature (Undead, Demon or Animal, which some weapons care about) and the kills, on one line since the box holds five (our own addition, like DevilutionX's) |
| 30 or more | "Hit Points: least-most" (the type's, halved in single player) |
| 15 or more | "Resists: ..." and "Immune: ..." with those of Magic, Fire and Lightning that apply, or "No magic resistance" (acid isn't mentioned) |

A unique monster's name is gold. Instead of the lines above it has two that
only say whether there is anything (after a line with its kind of creature): "Some Magic Resistances" or "No
Resistances", and "Some Magic Immunities" or "No Immunities". The counts are
part of the saved game and start over with a new one.

## Our implementation

`d1-core::monster` keeps monsters in an arena (D8). Spawning, sight and the
behaviors above follow the original rules and chances; the code, the path
search (our A*, D18) and the random number generator are ours, so the exact
same seed gives different monsters than the original game.
