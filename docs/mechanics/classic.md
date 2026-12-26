# Classic game

Our own: SINGLE PLAYER (CLASSIC) in the main menu plays Diablo without what
is ours.

- Its heroes are in a list of their own. They can't play our game or with
  others, and other heroes can't play this one. Their saves have the
  mark `classic` in our part of the file (`SavedGame::classic`); the
  original's part is as always.
- A new hero begins after the name: always normal difficulty, no hardcore, no
  rules (the original has only that when playing alone). The list tells no
  difficulty, and none higher is offered after Diablo.
- Not in town: the stash and the grave keeper with the pit.
- Not in the menus: bounties, the lucky box, the night at Ogden's, buying from
  Adria at Pepin's, "repair all" and "identify all".
- No hero stats page.
- The light is the original's, and everything else of ours is off: sparks,
  blood, animations, life bars, XP text and bar, talk marks, clock, item
  comparison, movable windows, echo, unique drop sound, auto gold, belt
  refill, fast town walk and more game speed. The settings don't show them, nor
  tabs that would be empty.
- The window and the view (wide or 4:3), sound and keys stay as the player
  likes, and can be changed.

Everything is as before when the player leaves for the main menu
(`ClassicGame` in the game's settings, `World::make_classic`). The settings
file keeps the player's own settings meanwhile.
