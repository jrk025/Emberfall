# Dialogue

How the townspeople talk, what they say about the quests, and what the hero
says. Checked against DevilutionX 1.5.5 (`towners.cpp`, `textdat.cpp`,
`effects.cpp`, `quests.cpp`).

## The spoken lines

Every line in the game is a recording in `DIABDAT.MPQ` (`sfx\towners\…`,
`sfx\narrator\…`, `sfx\monsters\…`, and the hero's own lines in
`sfx\warrior\…`, `sfx\rogue\…` and `sfx\sorceror\…`). `data/speech.ron`
lists them all. The written words are in `Diablo.exe`, not in the archive
(see "The original's texts" below). If that file isn't there, the game shows
the **short summaries of our own** in `data/speech.ron` instead.

Most lines are shown in a text box while they play. A few are only heard:
the townspeople's greetings, the cows, and the shouts of quest monsters.

The hero's lines come in three recordings, one per class, with the same
number: line 82 is `warrior\warior82.wav`, `rogue\rogue82.wav` and
`sorceror\mage82.wav`. The quest books (the Book of the Blind, the Book of
Blood, the mythical book and the steel tome) are read out by the hero; the
story books on levels 4, 8 and 12 by a narrator.

## Walking up to a townsperson

When the hero reaches someone, a quest event comes first if one is due (the
rules below); the line is shown and played and nothing else happens. If no
event is due, the townsperson's greeting plays and their menu opens.

"Visited" below means the hero has been on that level and left it again.

| Who | Event (checked in this order) |
|---|---|
| Ogden | Before the hero has ever left town: his welcome home. King Leoric (if in the game), once level 2 or 4 is visited: the first time he tells of the cursed king (the quest starts); once the king is dead, he thanks the hero once. Ogden's sign (if in the game, not done), once level 3 or 4 is visited: the first time he tells of the stolen sign (the quest starts); when the hero brings the tavern sign, he takes it, the quest is done and the Harlequin Crest lands in front of him. |
| Griswold | The magic rock (if in the game, not done), once level 4 or 5 is visited: the first time he tells of it; when the hero brings the rock, he takes it and gives the Empyrean Band. The Anvil of Fury (if in the game, not done), once level 9 or 10 is visited: the first time he tells of it; when the hero brings the anvil, he gives Griswold's Edge. |
| Adria | The Black Mushroom: when the hero brings the fungal tome, she takes it (the quest starts). While she waits for the mushroom: if the hero brings it, she takes it and sends the hero to Pepin for a demon's brain; otherwise she asks for it, but only once. Afterwards: if the hero carries the brain, she says to take it to Pepin; if the hero carries the spectral elixir (pack or belt), the quest is done and the hero keeps the elixir. |
| Pepin | The Poisoned Water Supply (if in the game): once level 1 or 5 is visited (or once the hero found the cave first) he tells of the foul water (the quest starts); once it's done he gives the Ring of Truth, once. The Black Mushroom: when the hero brings the brain after Adria asked for it, he takes it and the spectral elixir lands in front of him. |
| Cain | When the hero brings the Staff of Lazarus, he takes it and tells who he and Lazarus really are (the Lazarus quest starts). Once Lazarus is dead, he tells of Diablo once (Diablo's quest shows in the log). |
| Wounded man | The first time he tells of the Butcher (the quest starts). After that the hero promises to avenge him. He is not in town if the Butcher isn't in this game or is dead (see `towners.md`). |
| Gillian, Farnham, Wirt | No events: greeting and menu. |
| Cows | They moo. The 4th click in a row gets the other moo; from the 8th on, every 4th click the hero says something about cows (three remarks in turn). Talking to anyone else starts the count over. |

Rewards land on the square in front of the townsperson (or the nearest free
one).

## The menus

Each townsperson's menu starts with "Talk to …", which lists:

* one line per quest that is under way and in the quest log and that the
  person knows something about (the quest's name; choosing it plays what
  they know), and
* "Gossip": one of their own lines, picked at random.

Choosing a line closes the menu and shows the line. What each person knows
about each quest is a fixed table (in `crates/core/src/talk.rs`); nobody
talks about Gharbad or Zhar, only Cain talks about Diablo, Ogden says
nothing about his own sign, and the Black Mushroom changes as it goes: Adria
asks after the mushroom only until she has it, and Pepin talks about the
brain only between Adria getting the mushroom and him getting the brain.

| Who | Gossip lines |
|---|---|
| Griswold | 11 |
| Pepin | 9 |
| Ogden | 8 |
| Cain | 9 |
| Farnham | 11 |
| Adria | 11 |
| Gillian | 8 |
| Wirt | 10 |

Pepin heals the hero fully, for free, whenever his menu opens.

## The hero's remarks

The hero says something (heard, and in our version also written in the
bottom left corner like chat, "Burek says: ...") when:

* a quest object can't be used yet ("I can't open this yet", "I can't use
  this yet") or a slain hero's body is searched,
* a quest monster dies: the Skeleton King, the Butcher, Gharbad, Zhar, the
  Warlord of Blood and Lazarus each have their own remark,
* a quest item is picked up: the magic rock and the Anvil of Fury (once
  Griswold asked for them), the golden elixir, the black mushroom and
  Arkaine's Valor,
* the hero clicks the cows too often,
* a spell can't be cast: not in town, too little mana, not learned well
  enough, or none chosen (the scroll is used up, the staff empty),
* there is no room for an item on the ground.

In our version the last two don't begin again while they are still being
said, however often one clicks.

## Coming to a level

On first coming to level 1, 5, 9 and 13 (the first level of each part of
the dungeon), the hero remarks on the place two seconds in: the holy place
is fouled, the smell of death, the heat, and getting close. Level 16 plays
a sound of its own instead. In Hellfire the Defiler speaks from afar on
first coming to level 17 (which starts his quest) and again on level 19, the
Hork Demon's level: each is a line with its text box, like a quest monster's.
On level 21 the hero remarks on the place of power. A level counts as seen
once the hero has left it.

The Skeleton King calls out (a voice, half a second in, without a text
box) to the hero who first comes into his tomb while his quest is not done
yet. It too is heard only until the hero has left the tomb once. The
original leaves it out of its demo version; ours plays it in Diablo and
Hellfire alike.

## Quest monsters speaking

What the talking quest monsters say, and what their talks set off, is in
`quests.md` ("Talking quest monsters"). Their lines show in the same text
box as the townspeople's. They act once the voice has ended, even if the
text is still scrolling.

## The quest log

The quest log (Q) lists the quests the hero has heard of, those under way
first. Clicking one under way repeats, with voice and text, the line that gave
the hero the quest (`line` in `data/quests.ron`). Only the Black Mushroom's
changes: to what Adria has asked for last.

## The original's texts

The words are in the player's own `Diablo.exe`, next to `DIABDAT.MPQ` in the
game's folder, and the credits in `diabloui.dll`. Like the graphics they are
read while the game runs (`crates/formats/src/program.rs`); nothing of them is
in this project. In a Hellfire game the words come first from
`hellfire.exe`, beside Hellfire's archives: it has the same tables, with
Hellfire's lines too (the Crypt's books, the spells read aloud, the people of
the town), and `Diablo.exe` fills in what it lacks. Without it Hellfire's
lines show our own summaries, which don't match the voice word for word.
Both are Windows "PE" files: a header lists sections, each
with its place in the file and its address in memory, so every address written
in the file can be followed to the bytes it means.

* **Sounds**: a table with one 9-byte record per sound: flags (1 byte), the
  address of the file's name, and an empty field. The table is found through
  the name of Cain's first line, `storyt01.wav`: where the address of that
  name is written, there is its record.
* **Texts**: a table with one 16-byte record per line: the address of the
  text, whether it scrolls, how fast, and the number of its sound. It starts
  with the record whose sound is `storyt01.wav` and ends with the first
  record that makes no sense.
* So every voice file has its text, whatever the version or language of the
  program. `|` ends a text, a line break is a line break (the poems in the
  books have them), and spaces in a row count as one.
* **Credits**: a resource of `diabloui.dll` (kind `TEXT_FILES`, name
  `IDR_CREDITS`): plain lines; a line that starts with a tab is a name, the
  others are headings.
