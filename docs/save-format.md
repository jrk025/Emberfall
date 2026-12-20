# Saved games

Our saved games are the original's (`docs/mechanics/original-saves.md`), one
file for each hero: the same file is played here, in Diablo and in
DevilutionX (design decision D41 in ENGINE.md). The original's part is only the
hero. Our dungeon is another one, so the game itself goes along as a file of our
own in the same archive, which this page describes. Code:
`crates/game/src/app/heroes.rs` (the files), `crates/core/src/save.rs` (the
whole game) and `crates/core/src/world/saved.rs` (one area).

## The files

The saves are where the original has them. The first of these folders that fits
is used:

1. the folder `Emberfall.exe` is in, if `DIABDAT.MPQ` or any saved game of the
   original is there as well;
2. the folder with `DIABDAT.MPQ`, if there are saved games or a `diablo.ini`
   that can be written to in it (by the latter DevilutionX knows that it is
   portable and keeps its saved games there);
3. the folder GOG installed the original in;
4. DevilutionX's usual folder, `%APPDATA%\diasurgical\devilution` (elsewhere
   `~/.local/share/diasurgical/devilution`), if there are saved games in it.

If there is none, or nothing can be written there, they are in `Saved Games\d1` in the Windows
user's folder (elsewhere `~/.local/share/d1`). `--saves DIR` sets any other
folder. The first time the original's folder is used, everything from
`Saved Games\d1` is copied into it; the files there stay as they are.

`DIABDAT.MPQ` is looked for in the program's folder and the current one, an
`assets` folder in them, the folder above the program's, the one GOG installed
the original in and DevilutionX's; then as `Diablo`, `Games\Diablo` and
`GOG Games\Diablo` on every hard disk and in the folders for programs.

A hero who plays alone is in `single_N.sv`, one who plays with others in
`multi_N.sv`; a new one gets the first number from 0 that is free (up to 98,
which is the last that DevilutionX lists). In Hellfire they end with `.hsv`, and
only those are listed while it is played. Every file that ends with `.sv` is
listed, whatever it is called. `emberfall.log` and its like are the log
(`docs/log.md`).

A `.sv` is an MPQ archive with these files:

* `hero`: the hero as the original keeps them;
* `emberfall`: the hero's fingerprint as `hero` was then (8 bytes), then our
  game as text (below). The original and DevilutionX leave files alone that
  they don't know.

When a hero is loaded:

* there is no `emberfall`: only the original has saved them so far. They begin
  here in town, with their quests if there is a `game`;
* the fingerprint fits and there is no `game`: nobody has played them since, and
  our game goes on exactly as it was;
* otherwise they have played elsewhere: our game goes on with the hero as they
  are now in `hero`.

Saving writes the whole file again, without the original's `game` and levels,
which wouldn't fit the hero any more. If another program has saved in it, it is
copied first: `single_0.sv.bak`, then `.bak2` and so on, never over a copy that
is there. A new save takes the old one's place only once it is written
completely. Deleting a hero deletes the file.

Until 2026-12-14 heroes were in text files, `hero-<name>.ron` and
`friend-<name>.ron`. They get their `.sv` as soon as the list of heroes is shown
(the one we had made for them in the original, if they have one). The text files
are kept in the folder `old-emberfall-saves`.

A new hero is saved as soon as they are made, then by "save game" and
whenever the player leaves the game while they are alive. A hardcore hero
(`hardcore: true` in `hero`) is saved only in town: "save game" is off in
the dungeon, and leaving from there keeps the last save in town. When they
die, their file is deleted. They don't play with others. A game started
with options on the command line (`--level` and so on) is for trying things
out: it is saved only after "save game" was used in it. A new
game with a saved hero keeps the hero, their things and spells; dungeon,
quests and shops start over. The old game is only overwritten when the new one
is first saved (so also when leaving it). If saving fails on the
way out, the player is told, and can leave without saving the second time.

## Our text

It is RON, the notation of our data files.

| Field | What it is |
|-------|------------|
| `version` | The format's version, now 1. |
| `seed` | The game's seed. It decides every level's layout, so the same levels can be made again. |
| `hero` | Name, class, level, stats, life and mana (in 64ths of a point), everything worn and carried, learned spells, unique items found, and `kills`: how many monsters of each type have died (missing in older saves: none yet). `hardcore: true` for a hardcore hero (missing: not one). |
| `held` | The item in the hand, if any. |
| `area`, `square`, `facing` | Where the hero stands. |
| `spell`, `hotkeys` | What a right click casts, and F1 to F8. (Old saves have only four keys: F5 to F8.) |
| `quests` | Each quest's status and step, in the order of `data/quests.ron`, and how hard the game is (`difficulty`: missing means Normal). In Hellfire also `of_hellfire` (its quests), `hellfire: true`, `ways` (which ways down in town are open, bit `n` for level `n`) and `shortcuts` (the levels have stairs to town; missing in older games, whose levels stay as they were). |
| `shops`, `shop_rng` | What the town's shops have for sale, and their dice. |
| `portal_from` | Where the town portal leads back to. |
| `areas` | Every area visited so far. |

An area has its monsters, bodies, missiles, items and objects, its dice, and:

* `tiles` and `pillars`: only the places of the level that are no longer as
  the seed makes them (opened doors, walls opened by a quest);
* `made_with_diablo`: how the last quest stood on the first visit, because
  level 15 is made with its gate shut or open after it;
* monsters keep `weakened` (Na-Krul let out by his books) and `of_hellfire`;
* `explored` and `map`: drawings of what the hero has seen and of the
  automap, one text per row with `#` for seen. Empty ends are left out.

## Rules

* **Names, not numbers.** Monsters, items, spells and so on are written with
  their name from our data files, so a save stays good when a table grows or
  changes its order. If a table has a name twice, the second is `name #2`.
* **Usual values are left out** where they are common (no prefix, not hidden,
  0 charges).
* **What can be worked out isn't saved:** which squares are taken, what the
  worn items add up to, what is in sight.
* **The hero stands still after loading.** A walk, a swing or a spell under way
  is forgotten; monsters and missiles go on where they were.
* A game can't be saved while the hero is dying or Diablo's end plays out.
* **Changes to the format:** a new field gets a default value, and old saves
  still load. When that isn't enough, `version` goes up and old saves are
  converted. A save from a newer version is refused with a message, and so is
  a damaged file.
* **Changes to the level generators:** the same seed must keep making the same
  level, or old saves have monsters in walls. When a generator has to change,
  `version` goes up.

A save with every area in the game visited and hardly a monster killed has
about a megabyte; a normal one is much smaller.

## Heroes who play with others

Those games aren't kept, so their text is only the version and `hero`, `held`,
`spell` and `hotkeys` as above. Whoever has only played alone can be chosen for
a game with others as well: then they get a `multi_N.sv` of their own, and the
game they play alone stays as it is.
