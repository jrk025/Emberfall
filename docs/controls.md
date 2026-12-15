# Controls

## Keyboard and mouse

| Key (game) | Action |
|-----|--------|
| Left click / hold | Walk there |
| Left click / hold on a monster | Walk up and attack it |
| Shift + left click | Attack in place, toward the cursor |
| Left click on a townsperson | Walk up and talk |
| Left click on an item on the ground | Walk there and pick it up |
| Left click on an object | Walk up and use it (open a chest or door, break a barrel, use a shrine, pull a lever, read a book) |
| Left click on Griswold, Adria, Pepin, Cain or Wirt | Open their shop (Pepin heals you first) |
| C | Character panel: stats, "+" to spend stat points |
| Q | Quest log: click a quest (or arrows and Enter) to read about it |
| M / N | Music / sound volume: one step down each press, from off back to full |
| I | Inventory: click an item to pick it up, click again to put it down, wear it or swap; click the ground to drop it |
| Right click on a potion | Drink it (inventory or belt) |
| Right click (in the world) | Cast the chosen spell toward the mouse (at the monster under it) |
| B | Spell book: click a spell's icon to cast it with right click |
| S | Spell list: everything you can cast now (spells, skill, scrolls, staff) |
| F1–F8 | Pick a spell. To set one, point at a spell (in the spell list, the spell book or on the panel) and press the key |
| Alt (hold) | The names of the items on the ground; click a name to pick the item up |
| Enter | Chat: type, Enter sends, Esc closes, arrows or the wheel scroll |
| Right click on a book / scroll | Read the book (learn the spell or raise its level) / cast the scroll |
| 1–8 | Drink what's in that belt slot |
| Right click on gold | Take part of the pile: type how much, then Enter |
| Buttons on the control panel | Open the character panel, quest log, map, menu, inventory or spell book |
| Click the spell icon | Choose a spell (Shift + click: no spell) |
| Arrows, Page Up / Down, Enter, Esc | In a shop: move, choose, go back |
| Esc | Close the shop, dialogue or panel (otherwise: open the menu with the options, new game and quit) |
| P | Pause |
| Arrows, Enter, Esc, mouse | In the menu: move, change a setting, choose, go back |
| Tab | Automap on/off (dungeon only, like Diablo) |
| Home | Free camera on/off |
| Arrows | Move the free camera |
| Alt+Enter | Windowed ↔ fullscreen |
| V | Widescreen ↔ classic 4:3 |
| F | Frames per second on/off |
| + / - | Zoom the automap while it's shown; otherwise 100 more / fewer demo monsters |
| Page Down / Page Up | Jump one level down / up (debug) |

## Gamepad

Plug in a gamepad and use it at any time; moving the mouse goes back to the
mouse. The buttons are named as on an Xbox pad (PlayStation: A is ✕, B ○,
X □, Y △). What A would act on is named in the box on the control panel.

| Button | In the world | Panels open |
|-----|--------|--------|
| Left stick | Walk | Move the pointer (the right stick too) |
| A | Attack, talk, open, pick up, take the stairs; hold it to keep fighting | Left click |
| X | Cast the chosen spell at the nearest monster, or ahead | Right click: drink, read, split gold |
| B | | Close |
| Y | Spell list | Close it |
| D-pad | Pick spell hotkey 1–4 (up, right, down, left) | Move the pointer one cell; in the spell list, give the spell pointed at that hotkey |
| LB / RB | Drink a healing / mana potion from the belt | The same |
| LT / RT | Character panel / inventory | The same |
| Left / right stick pressed in | Quest log / spell book | The same |
| View (Select) / Menu (Start) | Automap / game menu | The same |

In menus, shops and the quest log the D-pad or the left stick moves, A
chooses and B goes back; LB and RB turn pages in shops. A new hero's name: up
and down change the last letter, right adds one, left removes it. Splitting
gold: up and down change the amount by 10, right and left by 1, RB and LB by
500.

## Developer tools

Look inside the game archive with `mpq-tool`:

```sh
cargo run --release -p d1-mpq-tool -- info assets/DIABDAT.MPQ
cargo run --release -p d1-mpq-tool -- list assets/DIABDAT.MPQ
cargo run --release -p d1-mpq-tool -- extract assets/DIABDAT.MPQ "levels\towndata\town.pal"
cargo run --release -p d1-mpq-tool -- extract-all assets/DIABDAT.MPQ extracted/
```

Extracted files are original game assets: keep them to yourself.

Browse sprites and images with the asset viewer:

```sh
cargo run --release -p d1-asset-viewer
cargo run --release -p d1-asset-viewer -- --start "monsters\zombie\zombiew.cl2"
```

| Key | Action |
|-----|--------|
| Up / Down, PageUp / PageDown, Home / End | Previous / next file |
| Left / Right | Previous / next frame |
| Space | Play / pause the animation |
| Tab / Shift+Tab | Next / previous direction (group) |
| P / Shift+P | Next / previous palette |
| O | PCX images: use the file's own palette on/off |
| T / Shift+T | Next / previous color translation (TRN), e.g. monster variants |
| + / - | Zoom |
| , / . | Slower / faster animation |
| [ / ] , W | Adjust the width by hand / back to the inferred width |
| Esc | Quit |
