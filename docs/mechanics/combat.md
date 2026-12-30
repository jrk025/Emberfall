# Combat, experience and character stats

The fight rules: chances to hit, damage, blocking, hit recovery, death,
experience and levels. Sources: Jarulf's Guide (chapters 2 and 6) and
DevilutionX's player and monster code (read for the formulas). Monster data
and behavior are in [monsters.md](monsters.md).

"Roll" means a random whole number from 0 to 99. A chance of 40 means the
attack hits when the roll is below 40. Life is kept in 64ths of a point;
damage is rolled in 64ths too, so a 2–5 damage attack can do 3.4 points.

## Character stats (Warrior)

| | Strength | Magic | Dexterity | Vitality |
|---|---|---|---|---|
| Start | 30 | 10 | 20 | 25 |
| Highest | 250 | 50 | 60 | 100 |

* **Life** = 18 + 2 × level + 2 × vitality (start: 70).
* **Mana** = −1 + level + magic (start: 10).
* **Armor class** = armor of the worn items + dexterity ÷ 5.
* **Chance to hit** (melee) = 50 + dexterity ÷ 2 + level + 20 (Warrior
  bonus) + item bonuses.
* **Damage** = weapon damage + character damage, where character damage =
  level × strength ÷ 100 (Warrior; other classes differ). Without a weapon:
  1–1, or 1–3 with a shield.
* **Block chance** = dexterity + 30 (Warrior bonus) + 2 × level. Only with a
  shield, and only while standing or attacking.
* The Warrior starts with a Short Sword (2–6 damage) and a Buckler (armor 3),
  so at level 1: armor 7, to-hit 81 + 0, damage 2–6.

Until items exist (Phase 10), these two starting items are built in.

## The player attacks

* Clicking a monster walks up to it and attacks; Shift+click attacks in
  place toward the mouse. The Warrior's sword-and-shield attack has 16
  frames, one tick each; the hit lands on frame 9. After that the
  next swing may begin at once, so somebody who keeps hitting does it every 9
  ticks; else the animation plays out (0.8 seconds). It is the same for bows
  (Rogue: every 7 ticks) and, after the frame a spell goes off on, for spells.
  Walking and everything else waits for the end.
* Shift+click with a monster under the mouse goes at the monster's own square
  (it stands taller than that), else at the floor pointed at.
* Chance to hit = the character's chance to hit − the monster's armor,
  limited to 5–95.
* Damage = random between the weapon's lowest and highest + character
  damage. A Warrior, and nobody else, has a chance equal to their level (in %)
  of doing **double damage** (critical hit).
* Weapon class against monster class: a sword does half damage to undead
  and 1.5× to animals; a club/mace does 1.5× to undead and half to animals.
* The hit lands on whatever monster stands on the square in front at that
  frame. If it moved away, the swing misses.

## Monsters attack

### Melee

At the attack animation's hit frame, if the player is still next to the
monster:

* Chance to hit = monster to-hit + 2 × (monster level − player level) + 30 −
  player armor, at least 15 (level 14: 20, level 15: 25, level 16: 30).
* If it hits, the player may **block** (shield; standing or attacking):
  block chance = player block chance − 2 × monster level, limited to 0–100.
  A block plays the block animation (2 frames, 3 ticks each) and takes no
  damage.
* Otherwise damage = random between the monster's lowest and highest (in
  64ths), at least 1 point.
* Black Death (yellow zombies) also take 1 point of maximum life with each
  hit. Monsters with `Knockback` push the player one square back.

### Arrows

Archers shoot an arrow that flies in a straight line toward where the
player is going, about 0.7 squares per tick (half a diagonal step) in any
direction, for at most 256 ticks. A monster's arrow flies through other
monsters. Each time it enters the player's square (or the square the
player is stepping into) it rolls to hit once: a hit (or a block) stops
it, a miss flies on. A wall stops it. The longer it has flown, the less
likely it hits (see "ticks flown" below).

* Chance to hit = monster to-hit + 2 × (monster level − player level) + 30 −
  2 × ticks flown − player armor, at least 10 (level 14: 20, 15: 25, 16: 30).
* Block chance = dexterity + 30 − 2 × (monster level − player level)
  (no level bonus here), limited to 0–100, same conditions as above.
* Damage as for melee.

## Powers in a fight

What the hero's things add to blows and shots (code: `world/blows.rs`). Those
marked H are Hellfire's.

* **Fire or lightning in a weapon**: a small blast where the blow goes; it takes
  hold if one of up to 9 rolls is below the chance to hit with a spell. A quarter
  for monsters that resist, nothing for immune ones.
* **Fire or lightning arrows** burst where they stop, with one roll.
* **Stealing life or mana**: so many percent of the damage done; some weapons
  steal anything up to an eighth of it instead.
* **Knockback**: the monster goes back one square if it is free. Arrows do
  it, too.
* **Fast attacks** leave out frames of the swing, **fast recovery** those of being
  hurt, **fast block** those of blocking.
* **Thorns**: who hits the hero takes 1 to 3 points. **Half trap damage** does what
  it says. Some things take 4/64 life each tick or all the mana.
* **Arrows at random speeds** fly with 16 to 47 instead of 32.
* H **Piercing**: a quarter, half or three quarters of the monster's armor don't
  count (Diablo: a fixed number).
* H **Jester's**: damage from 0 to 600 %. **Devastation**: now and then triple.
  **Peril**: double, and the hero is hurt as well. **Decay**: more damage, but 5 %
  less with every blow until the weapon is gone.
* H **Doppelganger's**: one blow in ten makes a second monster of the same kind
  (not of unique ones).
* H **Bows**: fireballs, lightning or three arrows instead of one. (The original
  sends the three one after another, ours fly at once side by side.) **Charged
  bolts**: three with each blow that lands.
* H **More armor** against the undead (+20) or demons (+40); half of the mana
  becomes life, or 40 % of the life mana.

A weapon wears one time in 30 blows that land or 40 shots.

## Hit recovery

* **Player**: a hit of at least the player's level in points interrupts what
  the player was doing with the hit animation (6 frames, 1 tick each). A
  step under way is abandoned: the player goes back to the square they came
  from.
* **Monster**: a hit of at least monster level + 3 points (see monsters.md).

## Death

* A monster at 0 life dies (see monsters.md); the player gets experience.
* The player at 0 life plays the death animation (20 frames, 2 ticks each).
  In single player the menu then offers to load the saved game or start a
  new one; ours does the same (see `docs/save-format.md`).

## Experience and levels

* Experience for a kill = monster exp × (1 + (monster level − player level)
  ÷ 10), rounded down, never below 0. A level 1 Warrior killing a zombie
  (level 1, 54 exp) gets 54; a level 5 Warrior gets 54 × 0.6 = 32.
* Experience needed for each level (level 1 starts at 0):

  | Level | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 |
  |---|---|---|---|---|---|---|---|---|---|
  | Exp | 2000 | 4620 | 8040 | 12489 | 18258 | 25712 | 35309 | 47622 | 63364 |

  …up to level 50 at 1,310,707,109 (all 50 values are in `d1-core`).
* Each new level: +5 stat points (fewer if the stats are close to their
  highest values), +2 maximum life, +1 maximum mana, and life and mana are
  refilled.
* A stat point adds 1 to a stat. Vitality also adds 2 life, magic 1 mana,
  dexterity improves to-hit, armor and block, strength the damage.
