# The original's saved games

How the original keeps a hero. We keep ours in the same way, so that every hero
can be played here, in the original and in DevilutionX. Code:
`crates/formats/src/original_save.rs` (the file), `crates/core/src/original.rs`
(the hero), `crates/core/src/origin.rs` (the items),
`crates/game/src/app/heroes.rs` (reading and saving).

## The file

`single_0.sv`, `single_1.sv`, … lie in the game's folder, one for each hero
who plays alone. The GOG edition also starts a newer version of the game from
the folder `dx` inside, which has its own. DevilutionX writes the same files:
into the folder it is started in if there is a `diablo.ini` it can write to,
else into `%APPDATA%\diasurgical\devilution`. Like DevilutionX we read the
saved games of one folder only (which one: `docs/save-format.md`).
Every file that ends with `.sv` is read, whatever it is called.
`multi_*.sv` are those of heroes who play with others: they differ only in the
password, and there is never a `game` in them. Hellfire's are called `.hsv`; how
they differ is in `hellfire.md`.

Each is an MPQ archive. The file `hero` in it is always there; `game` and the
levels only while a game is saved. `hero` and `game` are scrambled in blocks of
64 bytes:

* It uses a sum like SHA-1 with two differences: the 80 words are mixed
  without the turn by one bit, and turning a word to the left fills in copies
  of its sign where a real turn would bring the upper bits round.
* The password (repeated to 64 bytes) is summed; the result is mixed into 16
  fixed numbers, and these are summed from a fresh start.
* To read a block, its 16 numbers are mixed (xor) with the five numbers of the
  sum, over and over; the readable block is then added to the sum.
* 8 bytes follow the last block: the first number of the sum at the end, an
  error mark (0), how many bytes of the last block count, and two zeros.

## The hero

1266 bytes without gaps, low byte first:

| What | Size |
|------|------|
| Date, place in the world | 16 |
| Name | 32 |
| Class; strength, magic, dexterity, vitality without items; level; points to give out | 7 × 1 |
| Experience, gold | 2 × 4 |
| Life, full life, mana, full mana, without items, in 64ths | 4 × 4 |
| Spell levels, by spell number (number 0 is unused) | 37 |
| Spells learned, one bit each from spell 1 | 8 |
| Worn: head, left ring, right ring, neck, left hand, right hand, chest | 7 items |
| Carried, in the order they were taken | 40 items |
| Inventory cells, 10 in a row: 0 is empty, else which carried item (from 1) covers it, with a minus in all cells but one | 40 |
| How many are carried | 1 |
| Belt | 8 items |
| Rest, with a mark for Hellfire in the seventh byte | 57 |

## The game

`game` begins with `RETL` (others are Hellfire's or the demo's, which we
leave alone). It holds the hero once more, the quests, and everything on the
level they are on. We read only this, each at its fixed place:

| What | Where | Size |
|------|-------|------|
| Levels the hero has been to, the town first | 679 | 17 × 1 |
| Difficulty: Normal, Nightmare, Hell | 21831 | 4 |
| Quests, in the order of our table | 21859 | 16 × 44 |
| Dead monsters of each kind, high byte first, in our table's order | 22659 | 4 each |

A quest's 44 bytes: its level, its number, where it stands (0 not in this
game, 1 not begun, 2 under way, 3 done), …; from byte 15 how far it has got
and what the hero was told; at 20 whether the quest log has it.

## Items

An item is 19 bytes: the dice's seed (4), where it is from (2), its number in
the table of items (2; 65535 is none), a byte whose lowest bit means identified,
durability and full durability, charges and full charges (1 each), the amount
of gold (2), 4 unused.

What an item is like isn't in there: the original rolls it again. The lower six
bits of "where it is from" are the level; then come: good powers only, from a
unique monster, from a monster, unique, and Griswold, his premium items,
Wirt, Adria, Pepin.

* Gold is just its amount. 0 for "where it is from" is a plain item a hero
  starts with or gets from somebody, with the least armor it can have.
* Quest uniques: the seed is the unique's number.
* From a shop and not unique: the shop's way of making one item, with the
  level and the seed. The shops' fixed potions and scrolls aren't rolled.
* "Unique monster" and "monster" together: a potion or scroll that lay
  around.
* Everything else is made like a drop of that level. If it isn't marked as
  unique, it can't become one, even if the dice say so.

Afterwards durability, charges and "identified" are taken from the file.

The original's dice: the seed times 22695477 plus 1, in 32 bits; the result is
the number without its sign, of which the upper half is used for ranges up
to 32767. Our own functions for items and shops roll in the original's order,
so they make the same item when given these dice. Two numbers the original
rolls without using them are skipped (`Dice::skip`): one when an item becomes
unique, one when a power has both damage and chance to hit. This was checked
against 96 items whose powers are known, of all shops and kinds.

## Becoming one of ours

A hero with a file that only the original has saved is one of ours as soon as
they are chosen, with name, class, level, experience, stats, life, mana, spells
and all things in their places. They stand in town.

If a game is saved there (not only the hero), its story goes on: the
difficulty, the levels the hero has been to, the dead monsters, and the
quests. Which quests the game has and which are done stays. One that is under
way goes on if it can in other levels: the Butcher, King Leoric, the Poisoned
Water, the Magic Rock, the Anvil of Fury and the Chamber of Bone. The others
begin again, because something they need may lie in a level that is no more;
so does Diablo. The dungeon itself stays behind: our levels are other ones, so
they are new and full of monsters.

The list of heroes is what is in the files, as in DevilutionX: whenever it is
shown, the folder is looked through. Choosing a hero changes nothing in their
file; saving does, after a copy was made (`docs/save-format.md`).

## Our heroes there

Whenever a hero is saved, the file `hero` is written as the original does right
after somebody was made, and no `game`. Whoever picks them there begins a new
game in town with everything they have. Diablo itself lists the numbers 0 to 9,
DevilutionX 0 to 98.

**Items.** The original can only keep items that its dice make from a seed. So
ours are all rolled with these dice, each from a new seed of our own, and keep
it and "where it is from" (`Origin`). Which kind of thing a monster drops is
rolled before, as in the original.

* Gold, potions and what a hero begins with need no seed. Gold gets
  different ones, because the original takes two piles with the same for a
  copy.
* When a unique was found already, the item becomes something else. In another
  game it would be that unique, so it is rolled again with a new seed.
* If it becomes another unique than the dice would choose first, we look for
  a level and seed that give this one. There are five for which that never
  happens, since another always comes before them (Gonnagal's Dirk, the
  Mangler, Crackrust, the Deflector, Bramble): there they turn into the other
  one. The original has the same trouble with its own.
* Items from older saves have no seed. 20000 are tried for one that gives the
  same item; if none does, the most similar is taken.
* A quest's unique is always rolled the same, as its number is the seed.

The original has no place for the levels and quests of our game (ours are other
ones), nor for changes shrines made to an item, except its durability. All that
is in our own part of the file.

Checked: our file of a real hero has the same header and tables, byte for byte,
as the original's, and the same hero but for the date and the place; the hero
is stored as it is instead of compressed, as in many files of `DIABDAT.MPQ`.
