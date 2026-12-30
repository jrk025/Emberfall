# Spells and missiles

How heroes and monsters cast spells, and how the things they throw
("missiles": bolts, walls, explosions) move and hurt. Sources: Jarulf's
Guide ch. 5 and 8, checked against DevilutionX 1.5.5 (`spells.cpp`,
`missiles.cpp`, `misdat.cpp`, `monster.cpp`). The spell table itself (mana,
book and staff levels, prices, charges) is in `data/spells.ron`, described
in `items.md`.

## Where a spell comes from

A hero can cast a spell four ways:

* **Known spell** (learned from books): costs mana. Its *spell level* is the
  level learned (each book read adds one, up to 15) plus items' "+ to all
  spell levels", never below 0.
* **Scroll**: free, the scroll is used up. Cast at the same spell level as a
  known spell (0 if not learned).
* **Staff charges**: free, one charge is used. Same spell level.
* **Class skill**: free (repair, disarm, recharge; see `classes.md`).

A spell with spell level 0 cast from mana is not possible. Town allows only
the spells marked `in_town` (healing, identify, ...).

## Mana cost

With `L` = spell level and `adj` = (L − 1) × the table's mana-per-level
(not below 0 levels):

* Firebolt: `adj` is halved.
* Healing: 5 + 2 × character level − adj.
* Everything else: the table's mana − adj.

Not below 0; the Rogue pays a quarter less; never below the table's minimum
mana. Everything is counted in 64ths.

## Casting

Casting plays the class's casting animation (`classes.md`); the spell goes
off on the cast frame, toward the square that was clicked. Each spell makes
one or more missiles. If a spell can't find a place to go (no free square
for a teleport, ...) it *fizzles* and costs nothing.

**Spell effect scaling:** many numbers grow by an eighth per spell level:
`scale(x, L)` = repeat L times: x += x ÷ 8.

## Moving missiles

A flying missile has a speed in pixels per tick measured along the screen
(with the vertical axis counted double, so every direction is equally
fast): one square diagonally is 45.25 pixels, so speed 16 is a little over a
third of a square per tick. A missile is on the square its center is over.
On entering each new square it checks for a monster (or the player, for
monsters' missiles) and for walls; a missile that is "blockable" stops on
hits and on walls.

Hit chance of a hero's spell against a monster: magic to-hit (see
`classes.md`) − 2 × monster level − squares the missile has flown, kept in
5–95. A hit does the spell's damage; a monster resistant to the element
takes a quarter; an immune one is not hit at all. Holy Bolt only hurts the
undead (and Diablo). A monster hit this way reels back like from a melee
hit.

Monsters' spells against the hero: 40 + 2 × monster level − 2 × hero level
− 2 × squares flown, at least 10 (20/25/30 on levels 14/15/16). The hero
can block like against arrows (not area spells like walls); resistances
take their percentage off the damage. Monster spell damage is the
monster's damage range unless said otherwise.

## The hero's spells

`clvl` is the character level, `L` the spell level, `rnd(n)` a number
0..n−1. Speeds are pixels per tick.

| Spell | What it does |
|---|---|
| Firebolt | Bolt, speed 16 + min(2L, 47), damage rnd(10) + magic ÷ 8 + L + 1 (fire), small explosion where it stops. |
| Charged Bolt | L ÷ 2 + 3 sparks plus one, each wandering in a zig-zag at speed 8 (a fixed turn pattern), damage 1 + rnd(magic ÷ 4) (lightning). |
| Holy Bolt | Bolt, speed 16 + min(2L, 47), damage rnd(10) + clvl + 9 (holy; undead only). |
| Healing | Heals rnd(10) + 1 + clvl + rnd(4)×clvl + L + rnd(6)×L points; Warrior double, Rogue ×1.5. |
| Lightning | A bolt head at speed 32 leaves a lightning on every square it passes; each lasts L ÷ 2 + 6 ticks and hits whatever stands in it every tick for 2 + rnd(2) + rnd(clvl) (lightning). |
| Flash | Burst around the caster for 19 ticks: each tick hits the 9 squares around them for d ÷ 64 points, d = scale(clvl + 1 + the sum of clvl + 1 rolls of rnd(20), L) × 1.5 (magic). The caster can't be hurt meanwhile. |
| Fire Wall | Finds a free square near the target, then for 6 ticks grows one flame a tick in both directions across the casting direction (up to 11 squares; stops at walls). Each flame lasts 16 × 10 × (L + 1) ticks (160 at level 0) and burns whoever stands in it, the caster too, for (2 + rnd(10) + rnd(10) + clvl) ÷ 8 points a tick (fire). |
| Fireball | Bolt, speed 16 + min(2L, 34), damage scale(2 × (clvl + rnd(10) + rnd(10)) + 4, L) (fire). Explodes where it stops, hitting the 9 squares around. |
| Flame Wave | A row of flames (one in front of the caster plus up to L ÷ 2 + 2 on each side, stopping at walls) walking forward at speed 16 for 255 ticks, through monsters, each hitting for rnd(10) + clvl + 1 (fire). |
| Inferno | Flames spit forward along the first 3 squares (appearing 0, 5 and 10 ticks after casting), each burning 20 ticks for (8i + 16) × 1.5 ÷ 64 points per tick, i = rnd(clvl) + rnd(2) (fire). |
| Chain Lightning | A Lightning toward the target plus one toward every monster within L + 3 squares. |
| Nova | 36 lightning balls in a ring flying out 4+ squares at speed 16, through monsters; damage scale((rnd(6)×5 + clvl + 5) ÷ 2, L). |
| Elemental | Fire spirit, speed 16, to the clicked square, then seeks the nearest monster within 19 squares; explodes like a Fireball for scale(2 × (clvl + 2rnd(10)) + 4, L) ÷ 2. |
| Bone Spirit | Spirit like the Elemental; when it hits, the monster loses a third of its current life (magic). Costs the caster 6 life. |
| Blood Star | Bolt, speed 16, damage 3L + magic ÷ 2 − magic ÷ 8 (magic). Costs the caster 5 life. |
| Guardian | A three-headed hydra on a free square near the target for min(L + clvl ÷ 2, 30) × 16 ticks (at least 30); every 16 ticks it spits a Firebolt at the closest monster in sight within 6 squares. |
| Golem | A golem monster that fights for the hero (one at a time). |
| Stone Curse | The monster nearest the target (within 5 squares) turns to stone for min(L + 6, 15) × 16 ticks: it can't act and every hit lands. Not Diablo. |
| Mana Shield | Damage is taken from mana instead of life while mana lasts. |
| Phasing | Jump to a random free square 4–6 squares away. |
| Teleport | Jump to the free square nearest the target (within 5). |
| Town Portal | A portal near the hero that leads to town and back; one per hero. |
| Heal Other, Resurrect | For friends: see `multiplayer.md`. |
| Identify | Turns the cursor into identify: click an item to identify it. |
| Infravision | See monsters through darkness for scale(1584, L) ticks. |
| Telekinesis | Pick up an item, or open a door or chest, from afar. |

## Monsters' spells

| Monster | Spell |
|---|---|
| Succubi | Blood Star (speed 16). |
| Magma demons | Magma ball (speed 16, explodes). |
| Storm demons (lightning) | Thin lightning: like Lightning, each square lasts 10 ticks, double damage. |
| Acid beasts | Acid ball (speed 16), leaving an acid puddle that burns for 40 × (i + 1) + rnd(15) ticks, one point of life each time it hits. |
| Counselors and their kin | By intelligence 0–3: Firebolt, Charged Bolt, Lightning, Fireball (speed 26 for monsters' bolts). Next to the hero: Flash around themselves. |
| Incinerators (Hell bats) | Firebolt. |

Behaviors:

* **Ranged** (succubi, incinerators): like the goat archers — when alert,
  face the hero; right after casting wait 0–19 ticks; closer than 4 squares
  step away with 10(i + 7)%; then cast if the line is clear.
* **Ranged with avoidance** (magma demons, storm demons, acid beasts): while
  2+ squares away and in the same room, circle around the hero and cast
  now and then (chance (i + 1)/20 per check, acid beasts half as often);
  otherwise cast with (i + 2)/20 (3+ away) or (i + 1)/20, or walk, or melee
  when next to the hero. After acting they wait 5–14 ticks.
* **Counselor**: 2+ squares away: cast with 5(i + 10)% if the line is clear,
  else 30% fade out and move around the hero, then fade in; next to the hero:
  below half life fade out and retreat, otherwise Flash.
