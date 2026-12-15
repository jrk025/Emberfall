# The three classes

Diablo has three heroes: the Warrior, the Rogue and the Sorcerer. They share
all rules; only the numbers below differ. Life and mana are counted in 64ths
of a point (so the Rogue's 5.5 is exact). Sources: Jarulf's Guide ch. 2–3,
checked against DevilutionX 1.5.5 (`playerdat.cpp`, `player.h`,
`items.cpp`).

## Stats

| | Warrior | Rogue | Sorcerer |
|---|---|---|---|
| Starting Str / Mag / Dex / Vit | 30 / 10 / 20 / 25 | 20 / 15 / 30 / 20 | 15 / 35 / 15 / 20 |
| Highest Str / Mag / Dex / Vit | 250 / 50 / 60 / 100 | 55 / 70 / 250 / 80 | 45 / 250 / 85 / 80 |
| Block bonus | 30 | 20 | 10 |

## Life and mana

Life = start + per level × level + per vitality × vitality (vitality from
stat points). Items' vitality and +life come on top, with their own rate.
Mana works the same way with magic.

| | Warrior | Rogue | Sorcerer |
|---|---|---|---|
| Life: start, per level, per vitality, per item vitality | 18, 2, 2, 2 | 23, 2, 1, 1.5 | 9, 1, 1, 1 |
| Mana: start, per level, per magic, per item magic | −1, 1, 1, 1 | 5.5, 2, 1, 1.5 | −2, 2, 2, 2 |

So a new Warrior has 70 life and 10 mana, a Rogue 45 and 22.5, a Sorcerer
30 and 70.

## Fighting

* Melee chance to hit: 50 + level + dexterity ÷ 2 + items' to-hit; the
  Warrior adds 20.
* Ranged (bows): 50 + level + dexterity + items' to-hit; the Rogue adds 20,
  the Warrior 10.
* Magic: 50 + magic; the Sorcerer adds 20.
* Character damage (added to every melee hit, half of it to arrows; the
  Rogue gets all of it on arrows): Warrior and Sorcerer level × strength ÷
  100, Rogue level × (strength + dexterity) ÷ 200.
* Potions: the Warrior's healing potions heal double, the Sorcerer's mana
  potions restore double; the Rogue gets half again on both.
* Healing spell: the Warrior heals double, the Rogue half again.
* The Rogue's (non-Sorcerer non-Warrior) spells cost a quarter less mana.

## Animations

Frames per animation, and the frame on which the blow lands / the spell
goes off (the original's player animation table). Every frame lasts one
tick, except walking, which follows the walk rules in
`player-movement.md`.

| | Warrior | Rogue | Sorcerer |
|---|---|---|---|
| Bare hands / with shield | 16 (9) | 18 (10) | 20 (12) / 16 (9) |
| Sword, mace (with or without shield) | 16 (9) | 18 (10) | 16 (12) |
| Axe | 20 (10) | 22 (13) | 24 (16) |
| Bow | 16 (11) | 12 (7) | 20 (16) |
| Staff | 16 (11) | 16 (11) | 16 (12) |
| Casting a spell | 20 (14) | 16 (12) | 12 (8) |
| Getting hit | 6 | 7 | 8 |
| Blocking | 2 | 4 | 6 |

The sprite folders are `plrgfx\warrior`, `plrgfx\rogue` and
`plrgfx\sorceror` (sic), with the same look letters as the Warrior. The
Rogue's and Sorcerer's bow pictures and the Sorcerer's casting pictures
are 128 pixels wide, the others' 96.
Casting has three animations by school: `lm` (lightning), `fm` (fire) and
`qm` (magic).

## Starting things

* Warrior: Short Sword, Buckler, Club, two Potions of Healing, 100 gold.
* Rogue: Short Bow, two Potions of Healing, 100 gold.
* Sorcerer: Short Staff of Charged Bolt (40 charges), two Potions of Mana,
  100 gold, and the Firebolt spell at level 2.

Each class also has a skill that costs nothing: the Warrior repairs items
(each repair takes some maximum durability away), the Rogue disarms traps
and the Sorcerer recharges staves (also losing some maximum charges).

**Repairing (Warrior skill, level L = the character level):** nothing happens if the
item is whole. Otherwise repeat: add L + 0..L−1 points to a repair pool and
take max(max durability ÷ (L + 9), 1) off the maximum durability (if that
reaches 0 the item is destroyed), until pool + durability reaches the new
maximum. Then durability = min(durability + pool, maximum).

**Recharging (Sorcerer skill):** only staves with a spell, and only when not
full. r = 1 + 0..(level ÷ staff level of the spell − 1). Repeat: take one
off the maximum charges (at 0 the staff stays empty) and add r charges,
until charges reach the maximum; then cap charges at the maximum.
