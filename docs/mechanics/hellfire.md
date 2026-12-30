# Hellfire

The add-on is a game of its own here: whoever plays it has Diablo's levels and
quests with the changes below, and its heroes have saved games of their own.
Sources: the data in Hellfire's archives and, for rules and numbers, a reading
of DevilutionX's source; the code is ours.

## The files

`hellfire.mpq`, `hfmonk.mpq`, `hfmusic.mpq` and `hfvoice.mpq` are opened
together with `DIABDAT.MPQ`; what they have goes before Diablo's. They are
looked for in the folder of `DIABDAT.MPQ`, in a folder `hellfire` inside it and
in one beside it (as in the GOG edition). The program begins with a launcher
(ours; the original has none): "Choose your game", with Diablo and Hellfire,
each "ready to play" or, for Hellfire, "its files were not found" (then it
can't be chosen). The game played last is marked. The launcher is the first
thing in the game's window, silent and before any movie; choosing a game opens
its files there (if it isn't the one opened already), then its logo plays and
its own title and menus follow. The main menu also has the line "Play Hellfire",
and "Play Diablo" while Hellfire is played. `--hellfire` and `--diablo` choose
for one run, without the launcher. Nothing of the add-on is used while Diablo is played.

The menus have Hellfire's title picture (16 pictures as big as the screen),
logo, backgrounds and portraits (the Monk is the fourth, the last is for nobody),
and its own intro.

## The Monk

* Begins with strength, magic, dexterity and vitality of 25, 15, 25 and 20 and
  a short staff; his skill is Search, which for a while marks items up to 8 squares
  away on the map and shows what lies on the
  ground.
* Does most damage with a staff or with nothing in his hands, half with any
  other weapon unless he is clumsy already; he can block without a shield.
* A blow with a staff also reaches the two squares beside the one he aims at,
  where it hits less often (by 2 × (35 − level), from level 21 by 30) and does a
  quarter of the damage.
* Light or no armor makes him better at dodging, more so each level.

## Other changes for heroes

* A Sorcerer has half the mana he would have in Diablo for each point of magic
  from things. Arrows of bows with a fast attack fly faster.

## Items

* 10 oils. A right click chooses one, then a click on a thing of the hero's
  puts it on: it is used up if it can be for such a thing, also if that is as
  good as can be already.

  | Oil | For | What it does |
  |---|---|---|
  | Accuracy | weapons | to hit +1 to 2, below 50 |
  | Mastery | weapons | to hit +3 to 5, below 100 |
  | Sharpness | weapons but bows | most damage +1, while it is less than 30 over the least |
  | Death | weapons but bows | least damage +1, most +2, the same limit |
  | Skill | all | needs 5 to 10 less of each stat |
  | Blacksmith | all that wears | repairs a fifth; if nothing is to repair, lasts 1 longer (up to 100) |
  | Fortitude | all that wears | lasts 10 to 50 longer, below 200 |
  | Permanence | all that wears | never wears out |
  | Hardening | armor | armor +1 to 2, below 60 |
  | Imperviousness | armor | armor +3 to 5, below 120 |

* Runes are laid on the ground like a spell is cast; the first monster that
  steps on one sets it off (fire, lightning, a nova, an immolation or stone).
* New prefixes, suffixes and uniques (`hellfire: true` in `data/items.ron`);
  what their powers do is in `combat.md`. A staff always has a spell, and a
  plain one comes with 18 charges instead of 40.
* Griswold sells staves, up to 24 plain things and 15 magic ones instead of 6;
  those suit the class of the hero more often. He buys oils. Adria has some
  books more, Pepin more to choose from. Things in the shops can cost up to
  200,000 instead of 140,000.

## Spells and shrines

15 spells more, which only exist in Hellfire. Nova and Apocalypse have books
there from dungeon level 14 and 19.

Eight shrines more: Oily (+2 to the stat the class is best at, the Monk +1
strength and +1 dexterity; flames), Glowing (magic +1 for each 1000 points of
experience, at most 5; a twentieth of the experience is lost, or all of it up to
5000), Mendicant's (half of the gold becomes experience), Sparkling (experience, and a
burst of lightning), Town (a town portal), Shimmering (all mana), Solar (2
points of one stat: the original looks at the time of day, we roll) and Murphy's
(one worn thing loses half of what is left of it, or a third of the gold is
gone).

## The town

Hellfire's town has its own pictures and two more ways down (see "Ways down"
in `levels.md`). Lester the farmer stands at (62, 16): he asks for help with
his orchard and gives the rune bomb. Laid (dropped, or a right click on it)
near the orchard (79, 61)–(82, 64), it blows up with four big bursts and
opens the Nest. The cathedral map, found in the dungeon, laid by the grave
(35, 20)–(38, 24) opens the Crypt. Elsewhere a right click only says it is
of no use there. Who comes up from level 17 or 21 opens that way too.

## The Nest and the Crypt

Levels 17–24 (see `dungeons.md`). Both have dim light and glowing lava (see
"Dim light" in `lighting.md`), their own music, sounds and loading pictures.

* **Monsters:** 26 new types (`data/monsters.ron`, from `hellboar` to
  `na_krul`). Liches, arch-liches, psychorbs and necromorbs throw flares
  (orange, yellow, blue, red), bone demons circle and throw bone flares, fire
  bats and torchants fire. The Hork Demon (level 19) circles at a distance
  and spits out hork spawn now and then. Bone demons don't feel holy bolts.
* **Bosses:** the Hork Demon (19), the Defiler (20, a hell bug) and Na-Krul
  (24, with arch-liches). In Hellfire Diablo has his full level and life.
* **Light:** see `lighting.md`.

## Hellfire's quests

Four of Hellfire's quests are in its games (the others it has in its data
were left out by Hellfire itself):

* **Farmer's Orchard:** Lester's; done when the bomb opens the Nest.
* **Grave Matters:** the cathedral map; done when the Crypt opens. The
  townspeople each have a line about the map.
* **The Defiler:** begins with his voice on level 17 (he speaks again on
  19, both with a text box), ends with his death.
  He leaves the Cathedral Map. Right-clicked, it shows its picture of the
  town over the view (any click or key closes it); put on the grave in town,
  it opens the way to the Crypt.
* **Na-Krul:** the journal of the Crypt has five pages on levels 21–23 (one
  book on 21, two on 22 and 23, with candles around them) and three torn
  notes, which make a whole one when all three are carried. On level 24
  Na-Krul is shut in behind a wall. The lever beside it lets him out at full
  strength; his three grimoires read in order (page 6, 7, 8; anything else
  starts again) let him out weakened: half his life, worse armor, no
  resistances.
  Hellfire builds his room in its program; we read it from
  `nlevels\l5data\uberroom.dun` in DevilutionX's own `devilutionx.mpq`
  when that archive is in the game's folder, in or beside the Hellfire
  folder (a link to it is followed to the real folder) or in a `dx` folder
  beside them. Without it level 24 has no such room, and the game says so
  there: "NA-KRUL'S ROOM NEEDS DEVILUTIONX.MPQ".

## Playing together

A hero of Hellfire can only join a game of Hellfire, and one of Diablo only
a game of Diablo: the host turns others away.

## Saved games

They are called `single_N.hsv` and `multi_N.hsv` and are like Diablo's
(`original-saves.md`), with these differences in `hero`:

* byte 1216 is 1 (written by DevilutionX only). If there is a `game`, its first
  four letters tell: `HELF`, or `SHLF` for the demo. A Monk is always Hellfire's;
* at 1218 is the number of reflected hits left (2 bytes), and at 1222 are the
  levels of 10 more spells;
* the numbers of items count all of Hellfire's. In Diablo's files those that
  Diablo hasn't are left out of the count.

A file of Diablo that was renamed to `.hsv` works as well; the hero goes on in
Hellfire then. We don't read Hellfire's `game`: a hero who has only played the
original begins our game in town with everything they carry.
