# Difficulty

A game is Normal, Nightmare, Hell, or one of our own two harder ones:
Torment and Inferno. That is chosen when the game begins and
never changes: the saved game remembers it, and loading goes on with it.

## Choosing

Our own rule, the same alone and with others (the host's hero counts): a
hero may play Normal, and each harder difficulty once they have beaten Diablo
on the one before it. A new hero has only Normal. Shut ones are silver in the
list; marking one or pointing the mouse at it says why ("BEAT DIABLO ON
NORMAL FIRST"), and it can't be chosen.

When Diablo dies in a game played alone, the hero is saved at once, with
everything they have, at the start of a new game in Tristram on the same
difficulty, marked as having beaten it. After the ending movies, a framed
window on a dark screen asks whether to go on to the next difficulty: GO ON
starts it at once; NOT NOW goes to the main menu, and the next difficulty
stays open for that hero. After Inferno there is nothing to go on to.

A game saved before there was a choice is a Normal one. So is the first game of
a hero brought over from the original.

## Monsters

They are the same kinds in the same places, only stronger:

| | Nightmare | Hell | Torment (ours) | Inferno (ours) |
|---|---|---|---|---|
| Life | 3 × + 100 points | 4 × + 200 points | 5 × + 300 points | 6 × + 400 points |
| Damage (least and most) | 2 × (damage + 2) | 4 × damage + 6 | 6 × damage + 10 | 8 × damage + 14 |
| Chance to hit | + 85 | + 120 | + 150 | + 180 |
| Armor | + 50 | + 80 | + 110 | + 140 |
| Level | + 15 | + 30 | + 45 | + 60 |
| Experience | 2 × (exp + 1000) | 4 × (exp + 1000) | 6 × (exp + 1000) | 8 × (exp + 1000) |
| Resistances | as on Normal | the kind's own ones for Hell | as on Hell | as on Hell |

Torment and Inferno are not in the original: they go on in the same steps as
Nightmare and Hell. Saves of the original only ever hold the first three.

* The level counts wherever a monster's level does: hitting, blocking, how hard
  it must be hit to flinch, regeneration, experience and what it can drop.
* A unique monster's own values (life, damage, chance to hit, armor) grow the
  same way. Its resistances stay its own, on Hell too. Its double experience
  is counted last.
* Life is halved for a hero alone first, then raised; a unique's pack has twice
  the life after that. So in a game for several heroes a monster has twice its
  table part, but the extra points only once.
* The life range the info box tells after 30 kills is the raised one.
* The golem is a hero's, not a monster: it stays as it is.

## Things

* Gold: the amount is made as if the dungeon were 16 (Nightmare), 32 (Hell),
  48 (Torment) or 64 (Inferno) levels deeper, up to the usual 5000 a pile.
* Monsters' random items: which kinds can drop follows the raised level, what
  they are made with (powers) the kind's plain level.
* The fixed unique items (from quests and from monsters with one of their own,
  such as the Butcher's) exist only on Normal. Otherwise a random item of the
  same sort (a helm, a ring, an axe…) takes their place: always a good one,
  made at twice the quest's or dungeon's level, with the better chance of a
  unique that unique monsters' drops have.
* Two quests end when their item is picked up (the Optic Amulet and Arkaine's
  Valor). Our game ends them when the other item appears, because nobody could
  tell it from any other; the original leaves them open.

## On the automap

The name stands below the level's.

## In our code

`difficulty.rs` has all the numbers. `Quests::difficulty` says how hard the
game is, because the quests already go wherever an area is made, saved or sent
to a guest. `World::add` makes every monster as strong as it should be
(`Monster::harden`), and `World::fitting_reward` swaps the unique items.
For a quick look: `--difficulty hell`.

Sources: DevilutionX (`monster.cpp`, `monster.h`, `items.cpp`, `selhero.cpp`,
`selgame.cpp`), read to describe the behavior.
