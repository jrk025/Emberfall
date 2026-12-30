# Items

How items are made, dropped, carried, worn and sold. Sources: Jarulf's Guide
(chapter 3, items) and DevilutionX's item, inventory, player and store code
and data tables (read for the rules and numbers; only Diablo's own items are
used, Hellfire's are in `hellfire.md`). Fights themselves are in
[combat.md](combat.md).

"Roll" means a random whole number from 0 to 99 unless a range is given.
"1 in N" means a random number from 0 to N−1 came out 0.

## The tables

Four tables describe every item. They are kept in `data/items.ron`.

* **Base items** (about 160 in Diablo): name and short name, kind (sword,
  axe, mace, bow, staff, shield, light/medium/heavy armor, helm, ring,
  amulet, or misc such as potions, scrolls and books), where it goes
  (one hand, two hands, chest, head, finger, neck, belt-sized or
  nowhere), picture number, the lowest monster level that can drop it, how
  often it drops (never, normal, twice as often), durability, damage
  range, armor range, needed strength, magic and dexterity, what using it
  does (heal, mana, elixir, scroll or book spell), its spell, whether it can
  be used from the belt, and its value in gold. A few items exist only for
  quests or as unique items' bases; they never drop at random.
* **Prefixes** (the "King's" in "King's Sword", 83 in Diablo) and
  **suffixes** (the "of the Whale", 95 in Diablo): the power and its range
  (for example +1 to +5 strength), the lowest item level it can appear on,
  which item kinds it can go on (weapon, bow, staff, armor, shield,
  jewelry), whether it is a curse ("evil"), a blessing ("good") or neither,
  whether it is allowed on "good only" items, whether it counts twice when
  picking, and how it changes the price (a multiplier and a range of
  gold to add).
* **Unique items** (89 in Diablo): name, base item kind, lowest item
  level, fixed price, and up to six powers.
* **Spells** (in `data/spells.ron`): for books, staves and scrolls, the
  lowest book level and staff level a spell appears on, the magic needed to
  learn it, the price of a book and of one staff charge, and how many
  charges a staff gets. Casting is Phase 11.

## Making an item

An item is made from a base item, a **level** (from the monster or the
dungeon), and two switches: "unique monster drop" and "good only" (shops,
unique monsters).

1. **Base values.** Armor class is rolled inside the base's armor range.
   Damage, durability, requirements and value come straight from the base.
   A book picks its spell here (any spell whose book level is at most half
   the item level, at least level 1), and its price grows by the book's
   cost.
2. **Gold** gets its amount here: 5 × dungeon level + random(10 × dungeon
   level), an eighth more in Hell, never more than 5000.
3. **Magic level.** Only some items get a chance to be magic. The magic
   level is the item level if a roll is 10 or lower, or another roll is at
   most the item level, or the item is "good only", or it is a staff,
   ring or amulet. Otherwise the item stays normal. An item from a unique
   monster always gets magic level = item level + 4.
4. **Unique check.** With magic level set, a roll above the unique chance
   (1 normally, 15 for unique monsters' drops) means no unique. Otherwise
   all unique items with the same base kind and a level at most the magic
   level, not found yet in this game, are candidates, and the item becomes
   the last of them in the table (its fixed name, price and powers). The
   original doesn't pick at random here: the next find of that kind gets
   the next one down the table.
5. **Prefix and suffix.** If not unique, the item gets powers from the
   prefix and suffix tables with levels between half the magic level
   (at most 25) and the magic level:
   * a prefix with chance 1 in 4, a suffix with chance 2 in 3; if neither
     came up, a coin flip gives one of the two;
   * unless the item is "good only", 2 in 3 of the time it becomes "good
     only" anyway (curses excluded);
   * prefixes that count twice are twice as likely;
   * the suffix may not be the opposite of the prefix (no blessed prefix
     with a cursed suffix, or the other way round);
   * each power rolls its value inside its range.
   Staves are special: 3 in 4 get a **spell with charges** instead (a
   random spell whose staff level is at most half the magic level; the
   charge count is rolled inside the spell's range; the price grows by
   charges × charge price ÷ 5), and 1 in 10 of those (always when "good
   only") also get a prefix. Using the charges is Phase 11.
6. **Durability.** A normal or magic item that can wear out starts with
   random(max ÷ 2) + max ÷ 4 + 1 durability (a found item is a bit worn).
   Uniques start at full.

The name of a magic item is "prefix base of suffix" (short base name if the
full one is too long for the panel). A staff with a spell is "base of
spell". A magic item is **unidentified** when found: it shows only its base
name, and its powers do nothing until it is identified. Unique items show
their unique name after identifying.

### Price

Each power gives a price change: an amount scaled inside the power's price
range by where the rolled value fell in its range, and a multiplier. The
magic price is (sum of both multipliers × base price, or base price ÷ that
sum if the sum is negative) + both amounts, at least 1. Unique items have a
fixed price.

### Powers

What prefixes, suffixes and uniques can do in Diablo:

| Power | Effect |
|---|---|
| To hit | + or − chance to hit |
| Damage % | + or − weapon damage (percent of the weapon's own damage) |
| To hit and damage % | both together; the to-hit part rolls from a small table by tier |
| Armor % | + or − armor class of the item (percent; at least ±1) |
| Armor (set) | sets the item's armor class to the rolled value |
| Damage (set) | sets the weapon's damage |
| Durability % | more or less maximum durability; "indestructible" never wears out |
| Strength, Magic, Dexterity, Vitality, All attributes | + or − to those stats |
| Fire, Lightning, Magic, All resistance | + or − resistance (the total is kept between 0 and 75) |
| Life, Mana | + or − life or mana points |
| Damage taken | + or − to every hit the hero takes (at least 1 point is taken) |
| Damage added | + flat damage to each hit |
| Light radius | larger or smaller light around the hero (in steps of 10%) |
| Thorns | an attacker who lands a melee hit takes 1–3 damage |
| Knockback | hit monsters are pushed back a square |
| Demon slayer | triple damage against demons |
| Life / mana steal | 3% or 5% of damage done comes back as life or mana |
| Attack speed | Quick, Fast, Faster, Fastest attack |
| Hit recovery | Fast, Faster, Fastest hit recovery |
| Fast block | the block animation is shorter |
| Fire / lightning damage | melee hits add a small explosion (Phase 11) |
| Fire / lightning arrows | arrows do extra elemental damage (Phase 11) |
| Charges | a staff's spell charges are multiplied (Phase 11) |
| Spell levels | + or − to all spell levels (Phase 11) |
| No strength needed, one-handed, drain life, random life steal | used by a few uniques |

Melee elemental damage, arrows' elemental damage and spell powers wait for
Phase 11; until then those items show their powers but don't use them.

## Monster drops

When a monster dies:

* A monster that never drops (bats, for example) drops nothing.
* A monster with its own unique item (the Skeleton King's crown) drops that
  (on Normal; see `difficulty.md` for harder games, and for their gold).
* Unique monsters (Phase 12) always drop an item, never gold, made "good
  only" with the unique chance of 15.
* Any other monster: if a roll is above 40, nothing. Otherwise, if another
  roll is above 25, gold. Otherwise an item: any droppable base whose lowest
  monster level is at most the monster's level (items that drop twice as
  often count twice), made with item level = the monster's level and the
  unique chance of 1. Diablo himself counts 15 levels lower.

So about 40% of kills drop something, and about a quarter of those drops
are items.

The drop lands on the monster's square if free; otherwise on a random free
square among the 3×3 around it, then in growing rings. A square is free
when it's floor, with no item, monster, player or object. Each new level
also has 3 to 5 potions (each Healing or Mana) lying on random free squares.
Chests, barrels and other objects drop items in Phase 12.

On the floor, an item plays its "dropping" animation once and then lies
still. Moving the mouse over it shows its name in its quality's color:
white for normal, blue for magic, gold for unique. Gold shows "N gold
pieces".

## Carrying

### Inventory

A grid of 10 × 4 cells. Each item has a size of 1 or 2 cells wide and 1 to
3 cells tall, set by its picture (rings and potions are 1 × 1, swords
1 × 3, armor 2 × 3, and so on). An item can be put where it covers empty
cells or exactly one other item, which is then picked up in exchange.

* **Gold** comes in piles of at most 5000. Picked-up gold first tops up
  existing piles, then starts new piles in the bottom row (right to left),
  then the other rows (columns right to left, bottom to top). Its picture
  shows a small (up to 1000), medium or large heap.
* **Automatic placing** (picking up with the inventory closed): equip it if
  the matching body slot is empty and the hero can use it (the original does
  so with weapons only, and so does our classic game; the Monk's hands stay
  empty); else into the
  belt if it fits there; else into the inventory: one-cell-tall items
  bottom row first, then right to left; taller items from the right, top
  to bottom. If nothing fits, the item stays on the floor and the hero says
  he can't carry more.
* With the inventory open, clicking an item on the floor puts it in the
  hand (the mouse cursor) instead, to be placed by hand.

### Belt

8 slots under the life globe, each holding one 1 × 1 usable item (potions,
scrolls). Keys 1–8 use the item in that slot. Right-clicking it does the
same.

### Body

Seven slots: head, neck (amulet), two fingers (rings), chest, and two
hands. A hand holds a one-handed weapon or a shield; a two-handed weapon (or
bow, or staff) fills both hands. Putting a two-handed weapon in moves the
shield (or other hand's item) to the inventory if there's room. The two
hands can't both hold weapons or both hold shields.

An item can be worn only if the hero's strength, magic and dexterity reach
its needs. These are checked with the hero's full stats, item bonuses
included; an item whose needs are not met (shown in red) gives nothing. If
taking an item off drops a stat below another item's need, that item stops
working too.

### Starting items (Warrior)

Short Sword (2–6 damage, needs 18 strength) and Buckler (armor 3) in hand,
a Club in the inventory, two Potions of Healing in the belt, and 100 gold.

## What equipment does

The hero's numbers are worked out again every time something changes:

* **Damage**: the sum of the weapons' damage ranges (bare hands 1–1; 1–3
  with only a shield). Each hit rolls in that range, adds the damage %
  bonuses (of the rolled value), the flat "damage added", and the
  character damage (level × strength ÷ 100 for the Warrior).
* **Armor class** = all worn items' armor (each with its own armor %) +
  dexterity ÷ 5.
* **Chance to hit** = 50 + dexterity ÷ 2 + level + class bonus + all
  to-hit bonuses.
* **Stats**: base stats + all item stat bonuses (never below 0).
* **Life** = base life + item life + vitality bonus × 2 (Warrior);
  **mana** = base mana + item mana + magic bonus × 1 (Warrior). Current
  life and mana move by the same amounts.
* **Resistances** add up, kept between 0 and 75. They protect against spells
  (Phase 11).
* **Light radius** = 10 + item light changes, kept between 2 and 15.
* **Block** needs a shield in hand.
* **Speed**: the fastest attack-speed power counts. Quick takes 1 frame off
  the attack animation, Fast 2, Faster 3, Fastest 4. Fast/Faster/Fastest hit
  recovery take 1, 2 or 3 frames off getting hit. Fast block shortens the
  block animation.
* **Look**: the Warrior's sprites change with his gear: light, medium or
  heavy armor, and what's in his hands (nothing, shield only, sword, sword
  and shield, bow, axe, mace, mace and shield, staff).

## Wear and tear

* A melee hit that lands has a 1 in 30 chance to take a point off the
  weapon (a shield alone in hand counts as the weapon). Shooting a bow,
  1 in 40 per shot (Phase 11).
* After the hero is knocked into his hit animation, 3 in 4 of the time a
  point comes off the helm (1 in 3) or the body armor, whichever is worn.
* A block has a 1 in 10 chance to take a point off the shield.
* At 0 the item breaks and is gone. Indestructible items never wear.

## Potions and elixirs

* **Healing**: maximum life ÷ 8 + random(maximum life ÷ 4); the Warrior
  gets double. **Full healing** fills life.
* **Mana**: maximum mana ÷ 8 + random(maximum mana ÷ 4) (only the Sorcerer
  gets double). **Full mana** fills mana.
* **Rejuvenation** does both partial heals; **full rejuvenation** fills
  both.
* **Elixirs** add 1 to strength, magic, dexterity or vitality for good (up
  to the class's highest).
* After a deadly blow nothing can be drunk any more, and the potion stays.
* Scrolls and books cast or teach spells (Phase 11).

## Town

The shops restock every time the hero enters town. Their item level
is the deepest dungeon level he has visited + 2, at least 6, at most 16.

* **Griswold (smith)** sells 10–19 plain weapons and armor (never magic;
  no staves, rings, amulets or misc), any whose lowest monster level is at
  most the shop level (items that drop twice as often count twice), each at
  most 140,000 gold. He also has 6 **premium** items, always magic ("good
  only"), made at the hero's level −1, −1, 0, 0, +1 and +2 (between 1 and
  30), from bases whose lowest monster level is between a quarter of that
  and that, each at most 140,000. They stay until bought; each new hero
  level drops the first two, moves the next ones up and adds new ones in the
  empty places. Griswold buys weapons and armor, and repairs.
* **Adria (witch)** sells a Potion of Mana, a Potion of Full Mana and a
  Scroll of Town Portal, and more misc items and staves up to 10–17 items
  in all (no healing potions). A staff, and any item on a roll of 5 or
  less, gets "good only" magic powers of up to twice the shop level. Books
  teach spells up to the shop level. She buys misc items and staves. She recharges
  staves: half of (the plain price + the spell's charge price) × the share
  of charges used, at least 1.
  Recharging staves is Phase 11.
* Ours: Pepin's menu has BUY FROM ADRIA, which opens her own list at her
  prices, to save the long walk.
* **Pepin (healer)** heals the hero fully for free when talked to. He sells
  a Potion of Healing and a Potion of Full Healing, and more healing
  scrolls, elixirs and rejuvenation potions up to 10–17 items in all.
* **Cain** identifies an item for 100 gold.
* Ours: with two or more items on the list, IDENTIFY ALL (Cain) and REPAIR
  ALL (Griswold) do them all for the sum of the single prices, or none if
  the hero can't pay for all.
* **Wirt** shows one magic item for 50 gold: a weapon, armor or jewelry
  item made "good only" with powers between the hero's level and twice it,
  priced at 1.5 × its value (value at most 90,000). He gets a new one when
  it's bought or the hero has gained two levels.
* **Selling** gives a quarter of the value (the magic value if
  identified), at least 1. Quest items can't be sold.
* **Repairing** costs half the value × the share of durability lost (for
  identified magic items, 15% of the magic value × that share), at least 1.
  The Warrior's own repair skill, which lowers the maximum, is Phase 11.

## Our implementation

`d1-core::item` keeps the tables (loaded from `data/items.ron` and
`data/spells.ron`), makes items, and keeps the hero's inventory, belt and
body. The rules and chances above are the original ones; the code, the data
layout and the random number generator are ours, so the same seed gives
different items than the original game.

## The stash (our own)

Not in the original; DevilutionX has one, and ours works in its own way.

- A chest called "Stash" stands on the town square, between Ogden's tavern
  and the fountain (square 57, 67; the owner chose the place). Clicking it, the hero walks up,
  it opens with a chest's sound and shows itself open, and the stash opens
  on the left with the inventory on the right. With MOVE WINDOWS the stash
  window has a handle like the other windows.
  Walking away, closing the inventory, opening the character panel or the
  quest log, or Esc closes it.
- It has 10 × 10 cells. The window is made of original pictures, not
  changed: a slim top of the quest log's stone frame, where "STASH" and the
  gold are written small, and the inventory panel's framed grid, made taller
  by repeating its rows of cells. Items are taken and put down with the
  mouse as in the inventory (an item put on one other item swaps with it);
  one dropped at the edge is kept inside.
- Shift + click moves an item at once: from the inventory or belt to the
  first free place in the open stash, and from the stash to the inventory. On
  the gold line it takes one pile. In a shop's list of things to sell, Shift
  + click sells without asking; buying always asks.
- Gold is kept as one sum ("GOLD: n" at the top right). Gold put anywhere
  in the stash adds to it; a click on that line takes out one pile (at most
  5000).
- All heroes share it, but normal and hardcore heroes have separate stashes,
  and so do Diablo and Hellfire (`stash.ron`, `stash-hellfire.ron`,
  `stash-hardcore.ron`, `stash-hardcore-hellfire.ron` in the saves folder).
- Its file is written only when the hero's game is saved. A hero who quits
  without saving (a hardcore hero in the dungeon, say) loses what they put
  in or took out since, so nothing is ever doubled. A file that can't be
  read is never written over: the stash just doesn't open.
- Only when playing alone: with others the game isn't all on one computer.

## Our own unique items (Emberfall)

Eight unique items that the original doesn't have, at the end of the unique
table in `data/items.ron` (marked `ember: true`). They use the original item
pictures unchanged and only the original powers. They are never made in the
usual way: on Torment and Inferno a killed monster sometimes leaves one the
hero hasn't found yet instead of its usual drop — a unique monster 1 time in
8 (1 in 5 on Inferno), the others 1 in 300 (1 in 200). Each is found once per
game, like the other uniques. They can't be kept in the original's save files.

| Name | Base | Powers |
|---|---|---|
| Emberheart | ring | +10 all attributes, +40 life, +20% all resistances |
| Ashen Crown | helm | +25 magic, +60 mana, +1 spell levels, +2 light radius |
| Vigil of Tristram | full plate | +150% armor, +60 life, +30% all resistances, indestructible |
| Gravewarden's Blade | great sword | +40 to hit, +250% damage, +20 strength, +40 life |
| Hearthfire Bow | long bow | +40 to hit, +200% damage, +25 dexterity, +40% fire resistance |
| Staff of the Last Light | war staff | +2 spell levels, +30 magic, +80 mana, +3 light radius |
| Cinderguard | buckler | +200% armor, +60% fire resistance, +15 vitality, indestructible |
| Soulstone Shard | amulet | +15 all attributes, +50 life, +50 mana, +40% magic resistance |

