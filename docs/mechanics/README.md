# docs/mechanics/

Plain-English descriptions of how Diablo works: file formats, formulas,
algorithms. One file per topic (e.g. `mpq.md`, `cel.md`, `to-hit.md`).

How we use these:

1. Read the public documentation (MPQ docs, CEL/CL2 community docs, Jarulf's
   Guide). Use the DevilutionX source only if those don't answer the question,
   or to double-check.
2. Describe the behavior here in our own words, with the sources listed at the
   bottom of each file.
3. Implement our own code from that description — never by translating C++.

## The files

| File | Topic |
|---|---|
| `mpq.md`, `pkware-dcl.md` | The MPQ archive and its compression |
| `sprites.md` | CEL/CL2 pictures and palettes |
| `levels.md`, `dungeons.md` | Level files and the four dungeon generators |
| `lighting.md` | Light, sight and see-through walls |
| `game-speed.md`, `player-movement.md` | Ticks, walking |
| `classes.md`, `combat.md` | The three classes, hitting and getting hit |
| `monsters.md`, `uniques.md` | Monsters, their AI, unique monsters and packs |
| `difficulty.md` | Normal, Nightmare and Hell: choosing, monsters, rewards |
| `items.md` | Items, drops, shops |
| `original-saves.md` | The original's saved games and how its heroes become ours |
| `spells.md` | Spells and missiles |
| `objects.md` | Chests, barrels, doors, shrines, traps |
| `towners.md`, `dialogue.md` | Tristram's people, talk menus, voices, the quest log |
| `quests.md` | Which quests a game has, set pieces, quest monsters and items |
| `quest-levels.md` | Quest levels, red portals, level 16, Diablo and the ending |
| `hellfire.md` | What the add-on changes, and its files |
| `cutscenes.md` | Loading screens and movies |
| `classic.md` | Our own: the classic game |
| `blood.md` | Our own: blood of dying monsters on floors and walls |
| `sound.md` | Sound effects, music, loudness and side by distance |
| `ui.md` | The UI art, fonts, and where things sit on each panel and menu |
