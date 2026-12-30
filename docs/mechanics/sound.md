# Sound

How Diablo's sound effects and music behave: which sound plays when, how
loud it is and from which side it comes, and which music plays where.
Voices (townspeople, the hero's remarks, quest monsters) are in
`dialogue.md`. Written from the game files' own names and Jarulf's Guide,
checked against DevilutionX 1.5.5 (its effect and music tables and its
positional sound code). The sound files themselves are in DIABDAT.MPQ and
are loaded at runtime.

## The files

All sounds are plain WAV files (PCM, mostly 22050 Hz mono, see `d1-formats`'s
WAV reader):

| Folder | What |
|---|---|
| `sfx\misc\` | The hero's body (footsteps `walk1`, swings `swing`/`swing2`, death `dead`), spells' general sounds, fountains |
| `sfx\items\` | Items and objects: flipping an item onto the ground, putting it in the inventory, gold, potions, chests, doors, barrels, levers, sarcophagi, shrines (`magic`/`magic1`), menus (`titlemov`) |
| `sfx\warrior\`, `sfx\rogue\`, `sfx\sorceror\` | The hero's lines, one set per class (getting hurt, dying, "I can't do that", ...) |
| `monsters\<name>a1.wav` … | Each monster type's sounds (below) |
| `sfx\towners\`, `sfx\monsters\` | Voices: see `dialogue.md` |
| `music\` | One looping track per area (below) |

## Music

Each area has one track that loops for as long as the hero is there:

| Area | Track |
|---|---|
| Town | `music\dtowne.wav` |
| Cathedral (levels 1–4) | `music\dlvla.wav` |
| Catacombs (5–8) | `music\dlvlb.wav` |
| Caves (9–12) | `music\dlvlc.wav` |
| Hell (13–16) | `music\dlvld.wav` |
| Title screen and menus | `music\dintro.wav` |

A quest level plays the track of the dungeon type it is built from (the
Skeleton King's Lair the Cathedral's, the Chamber of Bone the Catacombs',
...). Going from one level to another of the same type keeps the track
playing; a change of type stops it and starts the new one. (The original
cuts straight over; we fade, see below.)

## Loudness and side

A sound that happens somewhere in the world is heard by its distance
from the hero. The original works in hundredths of a decibel:

* **Distance** is an approximate straight-line distance in squares: with
  the larger of the two offsets `max` and the smaller `min`,
  `(max × 1007 + min × 441 − (max × 40 if max < 16 × min) + 512) ÷ 1024`.
  It is within a few percent of the true distance.
* **Loudness:** −64 hundredths of a dB per square (so 6.4 dB quieter ten
  squares away). A sound 100 or more squares away isn't played at all,
  which on a 112-square level means almost never.
* **Side (pan):** the screen's left–right offset of the sound is the
  difference of its two grid offsets, `dx − dy`. Each square of that
  turns the pan by 256 hundredths, up to ±6400 (fully one side, reached at
  25 squares). A sound on the hero's own square, or straight above or
  below him on the screen, plays in the middle.

Sounds that don't happen in the world (menus, the inventory, the hero's
item clicks) play at full loudness in the middle.

On top of this come the player's volume settings: one for music, one for
sound effects (including voices in the original).

## When a sound may play

* **Overlapping:** most effects (everything in `sfx\misc\` and
  `sfx\items\`) can play several times at once, e.g. two chests opening.
  The original keeps a small pool of copies of each sound for this.
* **Not too often:** the same sound isn't started again within 80 ms of
  its last start.
* **Monster sounds** don't start while the same sound of that type is
  still playing (so a pack of zombies doesn't make a wall of noise).
* **The hero's lines** ("I can't do that", ...) don't start while the same
  line is still playing.
* **Variations:** some sounds have numbered variations, one picked at
  random each time: the swing (2), the shrine sound (2), the hero getting
  hurt (2), several of the hero's lines (2–3). A monster sound picks file
  1 or 2 of its kind.

## Which sound plays when

### The hero

| When | Sound |
|---|---|
| Walking, on the first and fifth frame of each step (in town too, also with FAST TOWN WALK; the original leaves them out with its "run in town" option) | Footstep |
| Swinging a weapon (the frame the blow lands) | Swing (one of two) |
| Shooting an arrow | Bow sound |
| Getting hurt by any hit that doesn't kill (also the small ones that don't make him reel) | The class's "argh" line (one of two) |
| Blocking with a shield | A metal clang (the sword sound of the inventory) |
| Dying | The class's death cry |
| Can't cast / not enough mana / can't do that | The class's line for it |
| Coming to a new dungeon type for the first time | The class's remark (see `dialogue.md`) |
| Casting a spell | The spell's casting sound |

### Monsters

Every monster type has up to eight sound files, named after its sprite
folder: `monsters\<name>a1.wav` and `…a2.wav` (attack), `h1`/`h2`
(getting hit), `d1`/`d2` (death) and, for types that have one, `s1`/`s2`
(special: a charge, a scream, a spell, ...). Some types share another
type's sounds (all zombies sound alike, for example). The monster's
square gives loudness and side.

| When | Sound |
|---|---|
| Attacking (melee or shooting) | Attack |
| Getting hit (not killed) | Hit |
| Dying | Death |
| Its special move (charge, spell, summon, ...) | Special |
| The Butcher sees the hero while he isn't alert (so on first meeting, and again after he lost track of the hero) | His words, `sfx\monsters\butcher.wav`, at full loudness wherever he is |

### Spells and missiles

Casting has two parts. As the hero starts the casting animation, the
spell's casting sound plays (one of four, shared by all spells). Then
what the spell makes has its own sound: most missiles have one when they
appear (a Firebolt whooshing off, a lightning crackle, a fire wall's
flame) and some another when they hit something (a Firebolt's or
Fireball's impact, a Holy Bolt's, a Bone Spirit's). A bolt that just
runs out of range makes no impact sound. Spells without such missiles
(Nova, Flame Wave, Mana Shield, Teleport, Stone Curse, Town Portal, ...)
play their sound when they go off.

### Items

| When | Sound |
|---|---|
| An item lands on the ground (dropped by a monster, a chest, the hero) | Its flip sound: one per item look (a ring, armor, a sword, a potion, gold, ...) |
| Putting an item down in the inventory or belt, or picking it up there, or picking it up from the ground | Its inventory sound (again per item look) |
| Picking up gold | The gold sound |
| Drinking a potion, reading a scroll | The potion / scroll sound |

### Objects

| When | Sound |
|---|---|
| Opening a chest | Chest |
| Opening / closing a door | Door open / close |
| Breaking a barrel / an explosive barrel | Barrel / barrel fire |
| Opening a sarcophagus | Sarcophagus |
| Using a shrine | Shrine (one of two) |
| Using a goat shrine / cauldron | Their own sounds |
| Using the pedestal of blood | A splash |
| Pulling a lever or skull lever, breaking a crucified skeleton | Lever |
| Reading a book, bookcase or tome | Scroll |
| Drinking from a fountain | Fountain |
| A trap firing | Trap (at the trap) |

A used chest or sarcophagus makes no more sound; fountains sound on
every drink that does something.

## Where our version differs

* Music fades out and in over about a second when the area changes
  (the original stops one track and starts the next).
* Positional sounds follow the original's loudness and pan rules, but on
  our own three mixer tracks (music, effects, voices) with separate
  volumes.
* Footsteps play like the original's; the options can turn them off.
* **Echo** (the original has none). In the dungeon effects and voices echo,
  each part in its own way: long and clear in the Cathedral, short and dull
  in the Catacombs, long but dark in the Caves, longest in Hell. The
  walls answer after 0.17 seconds, and once more softer; without that short
  sounds (a step, a blow, a door) weren't heard to echo. Voices get a bit more
  than half of it, so they stay easy to understand. Nothing echoes in
  town or in the menus, and neither does who isn't there: the people of the
  town when the quest log repeats their words, the voices of books and
  movies, and the music. Turned off under SOUND, DUNGEON ECHO.
* A monster's attack sound plays when its blow lands, its arrow leaves
  or its spell goes off; its special sound with its special attack and
  the Fallen Ones' shout. The original times a few types a little
  differently (snakes hiss as they start, magma demons and storm riders
  on a later frame) and uses the special sound for some spells.
* Hellfire's sounds and music are left out.
