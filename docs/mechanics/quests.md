# Quests

Diablo has sixteen quests. A single player game uses eleven of them: some
are left out at random when the game starts. This page covers which quests
a game has, the special map pieces quests build into their levels, the
monsters and objects they bring, and what using those objects does.
Sources: Jarulf's Guide (chapter on quests), checked against DevilutionX
1.5.5 (`quests.cpp`, `objects.cpp`, `monster.cpp` and the level
generators). What is said about them is in `dialogue.md`.

## Which quests a game has

| Quest | Level | Group |
|---|---|---|
| The Butcher | 2 | A |
| Poisoned Water Supply | 2 | pair |
| The Curse of King Leoric | 3 | pair |
| Ogden's Sign | 4 | A |
| Gharbad the Weak | 4 | A |
| The Magic Rock | 5 | B |
| Valor | 5 | B |
| The Chamber of Bone | 6 | always |
| Halls of the Blind | 7 | B |
| Zhar the Mad | 8 | C |
| Black Mushroom | 9 | C |
| Anvil of Fury | 10 | C |
| Warlord of Blood | 13 | D |
| Lachdanan | 14 | D |
| Archbishop Lazarus | 15 | always |
| Diablo | 15 | always |

When a game starts, one of King Leoric and the Poisoned Water Supply is
left out, and one quest of each group A–D. The same game seed always gives
the same quests.

Each quest has a status: not in this game, not started, under way, or
done. Hearing about a quest puts it in the quest log.

## Set pieces

Many quests build a fixed piece of map (a set piece, from a DUN file) into
their level while the level is made; the level's random layout is built
around it. Most set pieces exist in two versions: closed off at the start,
and opened by a quest event. The level keeps both: the tiles it starts
with, and the tiles as the events leave them. An event copies a rectangle
of the second over the first.

* **Cathedral.** The Butcher's room (level 2), King Leoric's tomb entrance
  (level 3) and Ogden's sign (level 4: the creatures' hideout with a closed
  gate) go into one of the chambers of the level's layout. The Poisoned
  Water Supply's entrance is a small piece placed like stairs.
* **Catacombs.** The first room of the layout gets the set piece's size:
  Valor (level 5), the Chamber of Bone (level 6, a sealed entrance) and the
  Halls of the Blind (level 7, sealed halls).
* **Caves.** The Anvil of Fury (level 10) goes on an island of floor in
  the lava, with a bridge to it.
* **Hell.** The Warlord's fortress (level 13, closed off) is the first
  room of the layout. On level 15 a pentagram is the way to Diablo: it
  starts closed and opens once Lazarus is dead.

Quest entrances (to the quest levels, see `quest-levels.md`) are never
stairs: they lead to a level of their own.

## Quest monsters

The quests' monster types are reserved first when a level picks its
monster types, so they always fit. Then:

* the Butcher stands in his room (4, 4 squares from the set piece's
  corner);
* the set pieces' DUN files place monsters of their own: an overlord and
  dark ones in Ogden's sign's hideout, horned demons in Valor's vault,
  illusion weavers in the Halls of the Blind, night clan archers and
  obsidian lords around the Anvil, and steel lords in the Warlord's
  fortress;
* the quest's unique monster comes, if the quest is in the game: Snotspill
  inside the hideout (8, 12), Gharbad the Weak, Zhar the Mad in a library
  set aside for him (two squares in front of its book), the Warlord of
  Blood in his fortress (6, 7) and Lachdanan. The Warlord's and Lachdanan's
  types also join the level's random groups.

A unique monster that doesn't belong to a quest still needs its type to
be among the level's types.

## Quest objects

| Object | Where | Using it |
|---|---|---|
| Slain hero | level 9, anywhere | leaves an item for the hero's class: magic armor (Warrior, a breast plate), a magic bow (Rogue, a long battle bow) or a book of Lightning (Sorcerer); the hero says "Rest in peace, my friend" |
| Story book with six candles | levels 4, 8 and 12 | shows a page of one of three tales (which tale is fixed per game) |
| Tortured souls and bodies | the Butcher's room | nothing (decoration around the marked floor) |
| Four candles | around the Poisoned Water Supply's entrance | nothing |
| Large chest | Ogden's sign hideout (10, 3) | holds the tavern sign, but only opens once Snotspill has sent the hero for it ("I can't open this yet") |
| Stand | level 5 (Magic Rock) | holds the magic rock (clicking it gives the rock) |
| Mythical book | level 6 | starts the Chamber of Bone and opens its sealed entrance |
| Book of the Blind | level 7 | starts the Halls of the Blind, opens the halls and leaves the Optic Amulet in them (5, 5) |
| Book of Blood | level 5, in the set piece (9, 24) | starts Valor and shows where the first blood stone lies (9, 17) |
| Pedestal of Blood | level 5, in the set piece (9, 16) | each blood stone set on it opens part of the set piece and the next stone appears; the third opens the vault with Arkaine's Valor (9, 3) |
| Mushroom patch | level 9 | gives the black mushroom once Adria asked for it ("I can't use this yet") |
| Steel tome | level 13 | starts the Warlord of Blood and opens the fortress |
| Vile stand with candles and bodies | level 15 | holds the Staff of Lazarus |
| Library | level 8 (Zhar) | an ordinary library (bookcases, a book stand, two candles), placed first |

Squares in brackets are counted from the set piece's top-left square
(the "Where" column) or are where the item lands. Books can be read again
and again; what they open and give happens only the first time. The other
quest objects work once.

The pedestal's three steps open these parts of the Valor set piece (in
tiles from its corner, both ends included): (0, 3)–(2, 7), then (6, 3)–(w,
7), then the whole piece.

When a quest event opens part of the map, any doors in the opened part
become doors, and the automap shows the new walls.

## Quest items

Some quest items lie on their level from the start (only the first time
the level is made):

* the fungal tome, on the Black Mushroom's level (9), while the quest
  hasn't started: somewhere random with a free 5 × 5 area,
* the golden elixir, on the level below Lachdanan (15), once he asked for
  it: the same way, also when the heroes had been there before he asked (it
  is seen to whenever somebody comes to the level),
* the Anvil of Fury, on its island (11, 11 from the set piece's corner).

Picking up a quest item can move its quest on:

| Item | What happens |
|---|---|
| Optic Amulet | the Halls of the Blind are done |
| Arkaine's Valor | Valor is done; the hero hopes Arkaine's spirit will guard him |
| Black mushroom | (once the patch gave it) the Black Mushroom moves on; the hero marvels at its size |
| Magic rock, Anvil of Fury | the quest starts if it hadn't; once it's in the log, the hero says it is for Griswold |
| Golden elixir | the hero says it is for Lachdanan |

While Adria waits for a demon's brain, the next ordinary monster to die
drops the brain instead of its usual drop.

## Quest monsters dying

When the Skeleton King, the Butcher, Gharbad the Weak, Zhar the Mad, the
Warlord of Blood or Lazarus dies (by any hand), their quest is done and the
hero has something to say about it. Lazarus' death also starts Diablo's
quest. Gharbad, while his quest is in the game, leaves a good mace (one
square south-east of him) instead of his usual drop.

## Talking quest monsters

Eight unique monsters speak to the hero before they fight: Gharbad the
Weak, Zhar the Mad, Snotspill, Lachdanan, the Warlord of Blood, Lazarus and
his two helpers, Red Vex and Black Jade. Each starts with a line to say.
While a monster still has something to say:

* it stands where it is and turns to face the hero when it sees them;
* a click on it walks the hero up to it to talk (even with a bow, and with
  Shift held); the hero's blows don't touch it. Spells still do.

Talking first handles what the hero brings or the talk sets off, then the
monster says its line. A line that is still being spoken isn't started
again. Then it waits: what happens next depends on whether its words have
ended (the voice finished or the player closed the text) and whether the
hero can see it. "Goes out of sight" means the hero walked away while the
monster was waiting after its line.

**Gharbad the Weak** begs for his life and promises to make something.
The first talk starts his quest. Each time the hero goes out of sight after
a talk, his next line comes: he says it's ready (and hands over an item a
unique monster would drop, one square south-east of him), then that a
better one is nearly done, then that it's done. Once that last line has
been spoken while the hero sees him, he attacks.

**Zhar the Mad** first gives the hero a spell book (one square south-east
of him) and starts his quest. Once the hero goes out of sight, he is angry
the next time, and attacks once that has been said.

**Snotspill**'s hideout is closed on all sides in the map, with the stairs
down inside. Whenever the hero comes to the level its corner by Snotspill
is open (from two tiles before the set piece's far corner to one tile past
it), so that the hero can walk in to him; once the sign has gone to him or
to Ogden, the whole set piece is. He first opens the front part of his hideout (from the set
piece's corner to the middle, plus two tiles across and minus two down) and
asks for Ogden's sign; the quest is under way. Once the hero goes out of
sight, he asks again. Bringing him the sign (after he asked) takes it and
finishes the quest; once he has said his thanks while the hero sees him,
the whole set piece opens (one tile past each edge) and he and his band
attack. If Ogden got the sign instead, Snotspill attacks when the hero
comes back.

**Lachdanan** asks the hero for the golden elixir: the first talk starts
the quest and puts it in the log. Going out of sight changes his plea a
little. Bringing him the elixir takes it; he leaves the Veil of Steel one
square south of him and, once he has finished speaking while the hero sees
him, the quest is done and he dies at peace (counted as the hero's kill).
He never fights.

**The Warlord of Blood** speaks as soon as the hero sees him, and attacks
once he has said his piece.

**Lazarus** speaks when the hero steps onto square (35, 46) of his level
while seeing him; once that has been said, the way to him opens (tiles 1,
18 to 20, 24) and he attacks. **Red Vex and Black Jade** wait (and can be
talked to, repeating his line) until he has spoken, then attack.

The quest steps these set are listed in `crates/core/src/quest.rs`.

## Talking

What the townspeople say about the quests, and which of their talks start
or finish quests and give rewards, is in `dialogue.md`.

## Where our version differs

* The magic rock is held by its stand (clicking the stand or the rock on it
  gives it). In the original the rock is an item lying on the stand. Its file
  has 20 pictures: 10 of the rock on the ground, 10 of it on the stand; both
  repeat, as it glows. (Until 0.2.1 the stand looked empty and the mouse
  didn't find it.)
