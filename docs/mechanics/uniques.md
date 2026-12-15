# Unique monsters

Sources: Jarulf's Guide (chapter on unique monsters), the DevilutionX
source (read as a reference only), and our data file `data/uniques.ron`.

## What a unique monster is

A unique monster is an ordinary monster type (a Corpse Axe, a Hidden, a
Succubus…) with its own:

- **name** ("Bonehead Keenaxe"), shown over it in gold;
- **colors**: its own color table, `monsters\monsters\<name>.trn`. Its body
  keeps these colors after it dies;
- **life**: from the table, halved in single player (like every monster);
  at least 1 point;
- **behavior** (AI) and **intelligence**: often the same as its type's, but
  not always (Boneripper flies about like a bat);
- **damage**: both its normal and special attacks use the unique's
  damage range;
- **chance to hit** and **armor**: when the table gives one, it replaces the
  type's; otherwise the type's is used;
- **resistances**: the unique's list replaces the type's entirely.

It also carries a small **light** (radius 3) while it lives.

### Level and experience

- Its **monster level** is twice the dungeon level it lives on. A quest
  monster (dungeon level 0 in the table) has its type's level + 5 instead.
- It gives **twice the experience** of its type (then adjusted for the
  hero's level as usual).

## Where uniques appear

There are 95 uniques in Diablo (Hellfire adds more, see `hellfire.md`, which we leave
out). Each lives on one dungeon level. When a level is made:

1. First its unique monsters are placed, in the table's order: every unique
   of this dungeon level whose monster type the level already has.
   Uniques whose quest isn't in this game are skipped (quest monsters are
   placed by their quests: see `quests.md`).
2. Then the ordinary monsters, as described in `monsters.md`. The uniques
   and their packs come on top of the usual count.

### Its square

A random square in the middle 80×80 of the map, like other monsters (not in
sight of the stairs, not taken). The game prefers a square with room around
it: at least 9 free squares in the 6×6 block around it. After 1000 tries
that are too crowded, any free square will do.

Quest monsters have fixed places on their set pieces (see `quests.md`).

## Packs

Many uniques come with a pack of up to 8 monsters of their own type:

- The pack starts on a square next to the unique (in a random direction)
  and spreads out from there one random step at a time, like any group,
  staying in the same room. Ten tries to fit everyone; the last try counts.
- Each pack member has **twice its normal life** and the **unique's
  intelligence**.

There are two kinds of packs:

- **Independent**: once placed, the members are ordinary monsters.
- **Leashed**: they belong to the unique. They are placed within 3 squares
  of their starting square, and they **stay with it**:
  - a member only steps where it stays within 3 squares of the unique;
  - the unique only steps where its whole pack stays within 3 squares of it
    (it waits for its pack);
  - when a wall comes between a member and the unique (no straight line
    without solid squares), that member is **separated**: it acts on its own
    until it sees the unique again within 3 squares;
  - news travels both ways: if the unique knows more recently where the
    hero is, its members learn it (and head for the unique), and the other
    way round;
  - a scavenger that goes off to feed leaves its pack for good;
  - when the unique dies, its pack is free.

## Drops

- If its monster type has a special item of its own (the Butcher's
  Cleaver, the Skeleton King's crown…), it drops that.
- Otherwise a unique **always** drops an item, never gold:
  - the base is any item that can drop, up to the unique's monster level,
    except gold and potions/scrolls/other small things (books always
    qualify);
  - the item is made at its **type's** level (not the doubled level);
  - "good only": it can be magic but never cursed;
  - its chance of being a unique item is much better: a roll of 0–99 must
    be at most 15 (instead of at most 1 for ordinary monsters), and a
    unique item of its base must exist at that level.

## Not covered here

- The talking quest monsters (Gharbad, Zhar, Snotspill, Lachdanan, the
  Warlord, Lazarus and his helpers): see `quests.md`.
- Diablo himself, who is not a unique monster but a monster type of his
  own: see `quest-levels.md`.
- Hellfire's uniques.
