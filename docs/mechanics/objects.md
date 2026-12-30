# Objects

Objects are the things in a dungeon that aren't monsters, items or walls:
chests, barrels, sarcophagi, shrines, fountains, bookcases, levers,
torches, candles, banners, bodies and so on. Sources: Jarulf's Guide
(chapter on objects and shrines), checked against DevilutionX 1.5.5
(`objdat.cpp`, `objects.cpp`).

## What an object is

Each object type has:

* a picture file `objects\<name>.cel` (one group of frames) and a frame
  width;
* a first frame (several types share a file and differ only in it: the
  left / middle / right banner are frames 2 / 1 / 3 of `banner.cel`);
* whether it **animates** all the time (torches, candles, fountains, the
  skull fire), and how many ticks each frame shows;
* whether it is **solid** (blocks walking) and whether **missiles pass**
  through it;
* whether it can be **broken** (barrels, crucified skeletons) or
  **operated** by clicking it (chests, sarcophagi, shrines, levers, books,
  bookcases, fountains, armor stands, weapon racks, bodies).

Sarcophagi also take the square behind them (y − 1); the big fountains
take a 2 × 2 block (the squares at −x, −y and −x−y too).

## Where objects go

Placement squares must be floor that nothing else uses (no monster,
player, object, stairs or quest area), and in the Cathedral not one of its
decorated floor pillars 126–142. Positions are picked at random inside
16–95 on both axes.

On every dungeon level (not 16, which has its own set):

* **Cathedral:** 10–14 sarcophagi (each needs a free 3 × 4 block), the
  Cathedral's wall braziers (on pillar 269).
* **Catacombs:** wall torches: on pillars 0 and 4 one in three gets a
  torch, on 36 and 40 one in ten gets one on the square in front.
* **Barrels (every theme):** 3–7 groups. A group starts on a free
  square; its first barrel is explosive with chance 1/4. Then, while a
  "1 in p" roll comes up, with p = (barrels in the group so far) ÷ 2,
  the next barrel goes one step in a random direction (3 tries), and is
  explosive with chance 1/5. (A "1 in 0" or "1 in 1" roll always comes
  up, so a group has at least 3 barrels when there's room, and after
  that each next one gets less likely.)
* **Chests:** 5–9 small, 3–5 medium, 1–4 large, each on a free 3 × 3
  block.
* **Trapped chests:** in the Catacombs, Caves and Hell, 1 in 10 chests
  is trapped (Catacombs: an arrow or a fire arrow; Caves and Hell: an
  arrow, a fire arrow or a Nova, at the hero who opens it).
* **Wall traps:** outside Hell, each object that can carry a trap
  (doors, chests, sarcophagi, levers) gets one with chance 10% on level
  1, 15% on 2–4, 20% on 5–6, 25% from 7. The trap goes in the first wall
  straight towards −x or −y (a coin flip) if that wall is at least 2
  squares away and its pillar is marked as a trap wall. When the object
  is used, the trap shoots at the object's square, or at the hero if he
  stands next to it: an arrow, a Firebolt or a lightning, picked with
  rnd(level ÷ 3 + 1) (so deeper levels get the stronger ones).

The original also builds **theme rooms** in some rooms of each level: a
shrine, a fountain (blood, purifying, murky, tears), a library (bookcase
and candles), an armor stand, a weapon rack, a goat shrine, a cauldron,
skeleton rooms with banners, Hell's decapitated bodies and burning crosses.
Our generators don't keep room lists the same way, so we place 2–4 of
these *theme spots* per level on free 5 × 5 blocks (our own placement;
the objects and what they do are the original's).

## What operating them does

Items from objects ("a random item" below): with chance 74 in 100 gold
(as much as a monster on this level drops), otherwise any droppable base
whose level is at most 2 × the dungeon level, made at item level 2 × the
dungeon level with a 1% unique chance. "Something useful": a healing or
a mana potion (a coin flip), turned into a Town Portal scroll with
chance 1/3 from level 2 on. Everything lands on the object's square or
the nearest free one.

| Object | Effect |
|---|---|
| Small / medium / large chest | Opens (frame + 2). Holds 0–1 / 0–2 / 0–3 things; all of them are "something useful" if the chest rolled 0 on a d8, else "a random item". A trapped chest also fires its trap at the hero. Half of all chests face the other way (frame + 3). |
| Barrel | Breaks (animation) when hit in melee; missiles fly past barrels. Roll d10: 0–1 → "something useful" (1 in 3) or "a random item"; 8–9 → a skeleton of this level's kinds climbs out. |
| Explosive barrel | Breaks with a fire burst: everyone on the 3 × 3 squares around takes damage (hero 8–16 less his fire resistance, monsters 1–4; nobody earns experience for monsters it kills), and explosive barrels there go off too. |
| Sarcophagus | Opens (animation). Roll d10: 0–2 → "a random item"; 8–9 → a skeleton steps out. |
| Decapitated body, slain hero | "A random item". (The slain hero on level 9 gives class gear: Warrior a magic breast plate, Rogue a magic long battle bow, Sorcerer a Lightning book.) |
| Bookcase | Its books disappear (frame − 2) and a random spell book drops. |
| Armor stand | Empties; armor drops: light (levels 1–5), medium (6–9), heavy (10+); good items on 1–5 and 13+. |
| Weapon rack | Empties; a sword, axe, bow or mace drops (good outside the Cathedral). |
| Blood fountain | Each click heals 1 life (if not full). |
| Purifying spring | Each click restores 1 mana. |
| Murky pool | Infravision for a while. |
| Fountain of tears | One random stat +1, another −1. Once. |
| Goat shrine, cauldron | A random shrine effect (never Thaumaturgic). |
| Lever, quest book | Changes part of the map (quests; see `quests.md` and `quest-levels.md`). |
| Skull lever | Opens part of the map once every skull lever of its group is pulled (the Chamber of Bone, Diablo's chambers: `quest-levels.md`). |
| Crucified skeleton | Breaks, in melee or when a missile hits it (it stops missiles). In the Skeleton King's Lair, breaking all four opens a secret room. |

## Doors

A door is closed when the level starts. Clicking a closed door opens it
(its pillar becomes the open-door pillar, which isn't solid, and the
arch sprite is drawn over whoever stands in it). Clicking an open door
shuts it again, unless something is in the doorway (a monster, the hero,
an item or a body): then it stays open and shows as "Blocked Door".
A closed door counts as seen when the floor beside it is seen, so it can
be used from straight in front of it too.
Most monsters can't open doors. The ones that can (goat men, the
Skeleton King, the Invisible Lord) open closed doors next to them while
they're hunting the hero; the original does it when their way to him is
blocked or after a few steps, we do it whenever they're awake (our own
simplification of the AI). A door can carry a wall trap that fires the
first time it's opened.

## Shrines

A shrine gets one of the 26 Diablo shrine types (Enchanted only up to
level 8; Tainted is multiplayer-only and never appears alone). Using it
shows its message and does:

The messages are our own words (the original's text is in the program,
not the data files).

| Shrine | Effect |
|---|---|
| Mysterious | All four stats −1, then one random stat +6. |
| Hidden | Every worn item with durability: max and current +10; then one random worn item −20 (at least 1). |
| Gloomy | Weapons in inventory and worn: max damage −1 (not below min); armor pieces: armor +2. |
| Weird | Weapons: max damage +1. |
| Magical (two kinds) | Mana Shield. |
| Stone | Staves recharged fully. |
| Religious | All items fully repaired. |
| Enchanted | With 2+ spells known: one known spell −1 level, every other +1. |
| Thaumaturgic | Every opened chest on the level closes and can be opened again (new contents). |
| Fascinating / Sacred / Ornate | Learn Firebolt / Charged Bolt / Holy Bolt, +2 levels (max 15); lose 10% of base max mana. |
| Cryptic | A Nova bursts from the hero; mana full. |
| Eldritch | Healing and mana potions carried become rejuvenation potions (full ones full rejuvenation). |
| Eerie / Abandoned / Creepy / Quiet | Magic / Dexterity / Strength / Vitality +2. |
| Divine | Two full rejuvenation potions drop (below level 4: full healing + full mana); life and mana full. |
| Holy | Phasing (a random jump). |
| Spiritual | Every empty inventory cell gets a pile of 5·T + rnd(10·T) gold (T = 1–4 for the dungeon theme). |
| Spooky | Nothing alone (multiplayer: heals the others). |
| Secluded | The whole automap is revealed. |
| Glimmering | Every unidentified magic item carried is identified. |

## Traps and Trap Disarm

A Rogue sees traps: with the mouse over an object that has one, its name is
red and begins with "Trapped".

A trapped chest fires its missile when opened. The Rogue's skill Trap
Disarm, cast on a trapped object, succeeds when rnd(100) ≤ 2 × Dexterity −
5 × dungeon level; then the trap is gone. Either way the Rogue then opens
the object. In the original the skill turns the cursor into a disarm
cursor for a second click; in ours the skill is cast (right-click) at the
object itself and the Rogue walks up to it.

A trap's arrow hits the hero with chance 100 − armor ÷ 2 − 2 per square
flown (at least the level's minimum); its Firebolt, lightning and Nova
use the usual 40% spell chance. The arrow takes the dungeon level to twice the
level in points of life (until 0.2.1 it was 64 times that by mistake).
