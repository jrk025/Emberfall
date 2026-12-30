# The user interface: screens, panels and fonts

What the original game's screens look like and where things sit on them,
so our own UI code (`d1-ui`) can draw the original art in the right
places. Measured from the art in `DIABDAT.MPQ` and checked against
DevilutionX 1.5.5. All positions are in original pixels (the game ran at
640×480); our UI scale multiplies them.

## The art

| File | Size | What it is |
|---|---|---|
| `ctrlpan\panel8.cel` | 640×144 | The control panel at the bottom. Its top 16 rows are the domes of the two orbs that stick up above the panel; the panel itself is 640×128. |
| `ctrlpan\p8bulbs.cel` | 2 × 88×88 | The orbs drawn *empty*: frame 0 life, frame 1 mana. |
| `ctrlpan\panel8bu.cel` | 9 × 71×19 | The panel buttons, pressed: character, quests, map, menu, inventory, spells; then three unused voice-chat ones. (The unpressed ones are part of the panel picture.) |
| `ctrlpan\p8but2.cel` | 6 × 33×32 | The two round multiplayer buttons (talk, friendly). Not used: single player only. |
| `ctrlpan\spelicon.cel` | 51 × 56×56 | Big spell icons for the current-spell button. Frame 26 is the empty one; from frame 42 on come the colored frames, labels and F5–F8 marks of the spell list. |
| `data\spelli2.cel` | 43 × 37×38 | Small spell icons for the spell book and the spell list. |
| `ctrlpan\smaltext.cel` | 67 × 13×11 | The small game font. |
| `ctrlpan\golddrop.cel` | 261×136 | The "how much gold to drop" box. |
| `ctrlpan\talkpanl.cel`, `talkbutt.cel` | | Multiplayer chat. Not used. |
| `data\char.cel` | 320×352 | Character panel. |
| `data\charbut.cel` | 9 × 95×22 | Character panel buttons: frame 0 an unused "quest log" button, then "+" up/down for strength, magic, dexterity, vitality. The first "+" pair is also the level-up button. |
| `data\inv\inv.cel`, `inv_rog.cel`, `inv_sor.cel` | 320×352 | Inventory panel, one picture per class (warrior, rogue, sorcerer). |
| `data\spellbk.cel` | 320×352 | Spell book panel. |
| `data\spellbkb.cel` | 5 × 76×29 | Spell book tabs, pressed; frame *n* is tab *n*. Diablo has four tabs (the fifth frame is unused). |
| `data\quest.cel` | 320×352 | Quest log panel. |
| `data\textbox.cel` | 591×303 | The wide text box: talk, books, quest text. |
| `data\textbox2.cel` | 271×303 | The narrow text box on the right: the store menus. |
| `data\textslid.cel` | 14 × 12×12 | Scroll bar pieces of the store lists. |
| `data\medtexts.cel` | 55 × 22×22 | The medium gold font (store headings, talk). |
| `data\bigtgold.cel` | 55 × 46×45 | The big gold font (in-game menu, "level up"). |
| `data\pentspin.cel` | 8 × 48×48 | Spinning pentagram that marks the chosen in-game menu line. |
| `data\pentspn2.cel` | 8 × 12×12 | Small spinning pentagram (store menus). |
| `data\optbar.cel`, `option.cel` | 287×32, 27×28 | Option slider bar and its knob. |
| `ui_art\title.pcx` | 640×480 | Title screen (first thing shown). |
| `ui_art\mainmenu.pcx` | 640×480 | Main menu background (`swmmenu.pcx` is the shareware one). |
| `ui_art\selhero.pcx` | 640×480 | Background of hero select and creation. |
| `ui_art\logo.pcx`, `smlogo.pcx` | 15 frames of 550×216 / 390×154 | Animated fire logo, big (title) and small (menus), frames stacked top to bottom. |
| `ui_art\heros.pcx` | 4 frames of 180×76 | Hero portraits: warrior, rogue, sorcerer, then the empty "new hero" picture. |
| `ui_art\focus.pcx`, `focus16.pcx`, `focus42.pcx` | 8 frames of 30, 20, 42 px squares | Spinning pentagrams beside the chosen menu line, one per font size. |
| `ui_art\font16/24/30/42*.pcx` + `.bin` | | Menu fonts, see below. |
| `ui_art\but_sml.pcx`, `lpopup.pcx`, `sb_*.pcx`, `cursor.pcx`, `black.pcx` | | Small buttons, popup frame, scroll bar, menu mouse cursor, black background. |

PCX pictures carry their own palette; the CEL panels use the palette of
the level being played (in town, `town.pal`).

## Fonts

**Game fonts** (`smaltext`, `medtexts`, `bigtgold`) hold one picture per
character, all the same size. Lower case is drawn as upper case. The
order of the pictures:

- small font (67): `A`–`Z`, `1`–`9`, `0`, then `- = + ( ) [ ] “ ” ‘ ’ : ; , . / ? ! & % # $ * < > @ \ ^ _ | ~`
- medium and big fonts (55): `A`–`Z`, `1`–`9`, `0`, then `! # % & * ( ) - + = ’ “ ” ; : , . ? /`

A letter's drawn width is its pictured part, not the whole cell, so text
is set letter by letter with a small gap: our own way of spacing is to
measure each letter's lit columns once at load. A space is a fixed gap.
The big font's `G`, `O`, `S` and `;` have specks of the darkest
shades far to the right, so only brighter pixels count as lit.

The small font is drawn in the palette's white ramp (240–255, bright to
dark), the other two in its gold ramp (192–207). Colored text uses the
same shades of another ramp: blue 176–191 (magic items), red 224–239
(warnings), gold 192–207 (unique items). These ramps are the same in
every area's palette. Dimmed grey text (white, 4 shades darker) is ours.

Small text lines are 11 pixels high and set 12 apart; medium 22, big 45.

**Menu fonts** (`ui_art\fontNN*.pcx` with `fontNN.bin`) hold all 256
characters stacked top to bottom in one tall picture, each cell as tall
as the font (16, 26, 31, 42 pixels). The `.bin` file is two header bytes
(the second is the line height) and then one width per character code. The letter `g` picture is gold, `s` silver; `font42y` is yellow.

## The control panel

640×128, centered at the bottom of the screen (its orb domes stick 16
pixels above it). Spots, from the panel's top-left corner:

| Spot | Where | Size |
|---|---|---|
| Character button | 9, 9 | 71×19 |
| Quests button | 9, 35 | 71×19 |
| Map button | 9, 75 | 71×19 |
| Menu button | 9, 101 | 71×19 |
| Inventory button | 560, 9 | 71×19 |
| Spell book button | 560, 35 | 71×19 |
| Life orb | 96, 0 (dome at 109, −13) | 88×88 |
| Mana orb | 464, 0 (dome at 475, −13) | 88×88 |
| Belt slots 1–8 | 205 + 29·*n*, 5 | 29×29 each |
| Info box (names, item text) | 177, 46 | 288×64 |
| Current spell icon | 565, 64 | 56×56 |
| "Level up" button | 40, −39 (above the panel) | 41×22 |

The panel art shows full orbs; an orb is emptied by drawing the empty
orb picture over its top part. With *fill* from 0 to 80, the first
85 − *fill* rows of the empty orb's picture are drawn (so even a full orb
has the empty one's glass top). How full it is: `80 × now / max` steps
of the 80-pixel-high liquid, of which the top 11 rise into the dome
above the panel. The buttons show their pressed picture while the mouse button is held on
them, and the info box names the button and its key while hovered.

A button acts when the mouse is let go on it. Clicking the spell icon
opens the spell list; with Shift held it clears the current spell. The
icon's color tells where the spell comes from: gold for the class skill,
blue for a learned spell, beige for a scroll, orange for staff charges,
grey when it can't be cast now (no mana, or not in town).

The info box centers its lines (at most five, further apart the fewer
there are): the thing under the mouse, such as a button and its key, an
item with its numbers, or the name of a townsperson, monster (gold when
unique), object or floor item.

**Wear warnings.** Helm, body armor and what is in either hand get a
32×32 icon (`items\duricons.cel`: shield, sword, armor, helm, mace, axe,
bow, staff in red, then the same in gold) above the right end of the panel
when they are about to break: gold from 5 durability left, red from 2. The
first ends 16 from the panel's right end and 17 above it; the others follow
to the left, 40 apart, in the order helm, armor, left hand, right hand,
without gaps. If the inventory or spell book covers that place, the icons
move left beside it; with panels open at both sides and no room between
them, they don't show.

Keys of the buttons: C character, Q quests, Tab map, Esc menu, I
inventory, B spell book.

## Side panels

All four are 320×352. In the original they cover the left or right half
of the 640-wide view: character and quests open on the left, inventory
and spell book on the right; one panel of each side at a time.

**Character** — boxes with the hero's name and class at the top (9,14
and 161,14), level (57,52), experience (211,52), next level (211,80),
gold (211,127). The stat column: strength, magic, dexterity, vitality
at y 135, 163, 191, 219, each with a base value box at x 88 and a now
value box at x 135; points to spend at 88,248. The "+" buttons (41×22)
have their corners at 137 and y 136, 164, 193, 221, over the now boxes.
They show only while points are left and the base value is below the
class's highest, and act when the mouse is let go on them.
Right column at x 253: armor class 163, to hit 191, damage 219,
resist magic 256, fire 284, lightning 313. Life and mana (now, max) at
y 284 and 312. The boxes and labels are part of the picture; boxes are 24
high and the text starts 9 below their top. Values are white, gold when at
their highest, blue when raised by items, red when lowered; life and mana
"now" are also red when not full. To hit is the bow's chance with a bow in
hand; damage includes the items' bonuses and the hero's own (half of it
with a bow, except for the Rogue).

**Inventory** — the class picture, then these slots from the panel's
corner: helmet 132,2 (58×59); amulet 205,32 (28×29); left and right
hand 17,75 and 248,75 (58×86); body 132,75 (58×87); rings 47,177 and
248,177 (28×29); the 10×4 backpack from 17,222 in 29-pixel squares.

An item colors the empty slot behind it: the slot picture's greys (240
and up) become the same shade, one step darker, of beige (normal), blue
(magic) or gold (unique). This covers each 28×28 cell (they start one
pixel below the click squares), or the whole body slot, and the belt too.
The item under the mouse gets a one-pixel outline: white, blue for magic,
gold for unique items and gold, red if the hero can't use it. Items the
hero can't use are drawn red (`plrgfx\infra.trn`). A two-handed weapon
also shows half transparent in the right hand.

A right click on a gold pile opens `golddrop.cel` at 30,43 of the panel:
the question in gold from y 75 (lines 17 apart), the typed number at
67,128 with the spinning 12-pixel pentagram after it. A digit that would
make more than the pile has is left out. Enter takes that much gold in
hand, Esc or taking another item closes the box.

**Spell book** — four tabs along the bottom at 7,320 (each 76 wide);
each page lists up to seven spells from y 18, 43 pixels apart, the
small icon at x 11 and the name, level and mana cost beside it. The
first line of the first page is the class skill. Page order:

1. class skill, firebolt, charged bolt, holy bolt, healing, heal other, inferno
2. resurrect, fire wall, telekinesis, lightning, town portal, flash, stone curse
3. phasing, mana shield, elemental, fireball, flame wave, chain lightning, guardian
4. nova, golem, teleport, apocalypse, bone spirit, blood star, etherealize

Only spells the hero has show: the class skill, the charged staff's spell
(which hides a learned one) and learned spells. The first line has the
name and the level (right), the second the mana cost and what it does
(right): "damage" or "heals" with the lowest and highest amount, or that
the skill is free, or the staff's charges. The icons have the colors of
the control panel's spell icon; the current spell has a yellow frame.
Clicking an icon makes it the current spell.

**Spell list** (S, or a click on the spell icon) — the large icons of all
the hero can cast, in rows of 11 from right to left: the rightmost is 572
from the control panel's left edge, the lowest row 72 above its top, and
each further row 56 higher. Order: skill, learned spells, scrolls, staff,
with an empty place between these. The icon under the mouse gets a frame
with a word (frames 43–46 of `spelicon.cel`: scroll, staff, skill, spell),
and the info box tells its level, scrolls or charges. A click picks the
spell and closes the list. F5 to F8 with the list open give that key the
spell under the mouse (the same key again clears it); otherwise they pick
their spell if the hero still has it. Frames 47–50 mark the icons with
their key.

**Quest log** — the quests the hero knows of, by dungeon level (Diablo
last), one name per line, centered at x 160.5 inside 32,26 (280×300). The
lines are 12 high and spread out evenly, at most 24 apart, around the
middle. Quests under way come first in white, done ones after a small gap
in gold. While Cain's bounty is under way, the quests leave the bottom
three lines free: "CAIN'S BOUNTY" in gold, then the monster and how many
are slain ("FALLEN ONE: 4 OF 13", or "DONE, SEE CAIN") in white, both
centered. One under way is marked by two small spinning pentagrams (20 left
and 7 right of the name); the arrow keys move the mark, and Enter or a
click closes the log and scrolls a text about that quest.

## Text boxes and stores

All places here are in the original's 640×480 view.

**Text box** — the frame `textbox.cel` (591×303) at 24,25, with the world
half dark behind its inside at 27,28 (585×297). The text is in the medium
font, 543 wide from x 48, its lines 38 apart. It starts below the rows 49
to 309 and scrolls up through them: so fast that five lines more than it
has would pass while the voice speaks. The box closes when the last line
has left at the top, or on a click, Enter, Space or Esc.

**Stores** — first screens and talk topics use the narrow frame
`textbox2.cel` (271×303) at 344,25 (inside 347,28, 265×297), lists the wide
one. Text stands in rows 12 high from y 32; row 22, the way back, is 6
lower. Lines across the box are the frame's own top edge again, in the
middle of a row. Centered text is centered in 32 to 607, or 352 to 607 in
the narrow box. The marked line has a pentagram 20 left and 5 right.

* First screens: the title in rows 1 to 3, a line in row 5, then what can
  be done, "talk to" in blue.
* Talk: gossip in blue, then a line per quest, two rows apart around row
  15 (one row apart with more than six).
* Lists: title and the hero's gold in row 1, a line in row 3, four items
  from row 5, each four rows: name and price, then (20 further in) powers
  and charges, then numbers and needs. Items the hero can't use are red.
  A line in row 21, the way back in row 22.
* The scroll bar is at x 601: arrows in rows 4 and 20, the knob between
  them where the marked item is in the whole list. The list moves by one
  item when the mark goes past its end, by four with Page Up and Down.
* Choosing an item asks first: the item in row 8, the question in row 15,
  yes and no in rows 18 and 20. Without enough gold or room a message in
  row 14 comes instead. Cain then shows the item he identified.
* Wirt takes 50 gold before he shows his one item.

Opening a store closes all panels. After a townsperson has spoken, their
menu is back. Moving the mark and choosing have the menu sounds
(`titlemov.wav`, `titlslct.wav`).

**Unique items** — while the mouse is on an identified unique item in the
inventory, the narrow box opens left of the panel with its name and all
its powers (at 24,25 of the 320 pixels beside the panel).

## Mouse cursors

The first 11 pictures of `data\inv\objcurs.cel` are cursors; the item
pictures follow. 1 is the hand, 2 identify, 3 repair, 4 recharge, 5 disarm,
6 oil (Hellfire), 7 telekinesis, 8 resurrect, 9 teleport, 10 heal other, 11
an hourglass. The hand is 33×29, the others 32×32 (the hourglass 23×35).
Their top-left corner is the spot that points. A spell that waits for an
item shows its cursor until an item is clicked or it is called off. While
an item is in hand, its picture is the cursor: centered on the mouse, with
the outline a pointed-at item has. The menus have their own hand,
`ui_art\cursor.pcx` (index 0 is empty).

## Menus

**In-game menu** (Esc): the small logo (`diabsmal.cel`) centered above big
gold font lines from y 117 of the view, 45 apart, centered, the chosen one
between two spinning pentagrams. Original lines: save game, options, new
game, load game, quit. Options are sliders (music, sound, gamma, speed)
490 wide: the name at the left, the bar (`optbar.cel`) at x 261, the knob
(`option.cel`) slid along it. Left and right move a slider one step, Enter
moves it to an end, and the mouse drags it. Lines that can't be chosen are
dark and skipped; the mark goes around the ends. The game stands still
while the menu is open. Moving and choosing play `titlemov.wav`.

**Pause** (P): "pause" is shown big in the middle. In the dungeon the whole
view turns red, as it does when the hero lies dead.

**Death**: the view turns red and the menu is there to load a game or start
a new one. **Victory**: movies play, then the main menu opens (see
`cutscenes.md`).

**Fonts**: one tall picture per size (16, 24, 30, 42) and color (`g` gold,
`s` silver) with 256 cells in character order; palette index 32 is empty.
`fontN.bin` holds the width of a space, the line height (= the cell
height), then 256 letter widths: how far each letter moves the next. A
width of 0 counts as a space.

**Colors**: every background picture brings its own palette, and
everything drawn over it uses that one. In the logos and pentagrams index
250 is empty. The 15 logo pictures and 8 pentagram pictures change every
60 ms. A new background fades in from black in about half a second.

**Title**: `title.pcx` with the big fire logo (`logo.pcx`) from y 182 and a
silver line at y 410 (the copyright, read from `diabloui.dll`; no line
without that file). After 7 seconds, or with any key or click, the main
menu opens.

**Main menu**: `mainmenu.pcx` with the small logo (`smlogo.pcx`) at the
top, the lines in the 42-pixel gold font centered in a column from 64,192
(510 wide, 43 apart): single player, multi player, replay intro, show
credits, exit. The chosen line has the 42-pixel pentagrams at both ends of
the column. The arrows go around the ends; a click chooses at once. Esc
marks "exit" first, and leaves when it is marked already.

**Heroes**: "single player" opens the list of saved heroes, or the new hero
screens if there are none. Same picture as below; left the marked hero's
portrait, level and stats (nobody's picture for "new hero", the last line).
Right, under the heading, six lines 26 apart from 265,256 (320 wide, gold,
24). With more there is a bar at 585,244 (25×178) with an arrow at each end
(`sb_bg.pcx`, `sb_arrow.pcx`, `sb_thumb.pcx`). Buttons at y 429: OK (239),
delete (364, silver when it can't be used) and cancel (489). Choosing a hero
asks whether to load the saved game or start a new one with them. A new game
asks for the difficulty: three lines where the classes are, Normal marked
(`difficulty.md`). Hosting a game asks the same. Deleting
asks first, on a black screen, with yes and no from 230,390, 35 apart.

**New hero**: `selhero.pcx` with the small logo. The title is centered at
y 161 (silver, 30). Left: the portrait at 30,211 (`heros.pcx`, 180×76: warrior,
rogue, sorcerer, nobody), below it the level at y 323 and the four starting
stats from y 358, 21 apart (silver, 16; names end at x 149, numbers are
centered at 179). Right: a heading centered at y 211, then the three
classes (gold, 24) 33 apart from 264,284 (320 wide), the marked one between
30-pixel pentagrams. The first click on a class shows it, another takes it.
OK (279,429) and cancel (429,429) are at the bottom. Then the name: up to 15
letters in the box at 265,317 (320×33), 43 from its left edge, with a
blinking cursor. Esc goes back one step.

**Multi player**: the same screens with other titles. After the hero, "host
game" or "join game" stand where the classes do; joining asks for the address
in the name's box, then waits. Our layout: the original goes on to the kind of
connection and a list of games.

In the menus the title music plays, with the menu sounds for moving
(`titlemov.wav`) and choosing (`titlslct.wav`).

## Where our version differs

- **The launcher** comes before the title: "CHOOSE YOUR GAME" on the main
  menu's picture, with DIABLO, HELLFIRE and EXIT in the big gold letters of
  the main menu and pentagrams beside the marked one. Below each game a small
  line says "READY TO PLAY", or for Hellfire "ITS FILES WERE NOT FOUND", in
  silver, and the keys pass over it. It is the first thing in the window, before
  any movie or music; the chosen game then begins with its logo and title.
  See `hellfire.md`.
- **Monsters wait while someone speaks**: in a game alone, while a text box
  is open (a quest monster's words, the Defiler's, a book), the monsters
  stand frozen; once it is closed or has scrolled by they go on. In the
  original they don't wait. Missiles already flying go on.
- The talk and friendly-fire buttons are left out or greyed.
- In a multi player game the names of the others stand over their heads, with a
  small bar of their life below (FRIENDS' LIFE under GAME; not in the original).
- Chat: Enter opens a box above the control panel's left end, with the last
  200 lines (arrows, Page Up and Down or the mouse wheel scroll) and a line to
  type in. Enter sends, Esc closes. While it is closed, new lines show there
  for 10 seconds and fade. Who comes and goes is told there, too. Playing
  alone, only the player sees what they say.
- What the hero and the townspeople say in passing is written there as well,
  with the name before it: "Burek says: ...". Long stories keep their own box
  where they scroll, but can be read again in the open chat.
- **Comparing items** (the original can't). Pointing at an item in the
  inventory opens a box with what the hero wears in its place and
  what would change: blue is better, red is worse. A third ring is compared
  with each of the two worn; a two-handed weapon with what is in both hands
  together. Where a place is still free there is nothing to compare. Damage is compared by its middle. In shops the
  changes stand in the info box. Items that aren't identified tell nothing of
  their magic. Turned off under GAME, COMPARE ITEMS.
- **Extras** (our own, the EXTRAS tab of the settings):
  - TALK MARKS (on): in town a gold "!" floats over a townsperson who has
    news (what they would say next starts or moves a quest), and a gold "?"
    over Cain when his bounty is done, in the game's medium letters, in a
    brighter gold with a dark edge and a soft glow, floating slowly just over
    their head.
    Worked out on coming to town and after each talk.
  - SPEEDRUN CLOCK (off): the hero's time played in the top-right corner
    ("1:02:03.4": hours, minutes, seconds, tenths), under the FPS when that shows.
  - PLAIN ITEM NAMES (on): off, Alt shows no names for plain items on the
    floor; magic and better, gold, potions and scrolls still show.
  - PAUSE WHEN AWAY (on): playing alone, the game stops while its window
    isn't in front.
  - Under SOUND, UNIQUE DROP SOUND (on): a unique item landing on the floor
    rings the game's Infravision sound.
- F1 to F8 are for spells (the original has F5 to F8). The key is given the
  spell under the mouse in the spell list, in the spell book (icon or text) or
  on the control panel; the same key again clears it. With no spell under the
  mouse it picks its own. The icons show their keys, in the book too. All
  other functions have left the F keys: see "Settings" below.
- While Alt is held, the names of all items the hero can see on the ground
  show over them, in the colors of the info box. Names that would cover each
  other move up. A click on a name picks the item up. Other keys work
  meanwhile, except those Windows uses with Alt.
- Small animations, which can be turned off: side panels slide in from their
  edge and out again (0.16 s), the orbs follow the hero's life and mana, and
  buttons light up under the mouse. Menus, shops, text boxes, the chat and
  the pause fade in and out (0.1 to 0.18 s); while somebody talks, the shop
  behind fades away and comes back after. In the menu the old page fades
  before the new one appears. The mark itself jumps from line to line, as in
  the original. The mouse marks lines, too, when it moves. Nothing waits for an
  animation: clicks count at once, and what was closed is only drawn a moment
  longer.
- Widescreen (D33): the control panel stays centered at the bottom; the
  left panels open at the screen's left edge and the right panels at
  its right edge, so they cover less of the world. Classic 4:3 keeps the
  original places.
- The menus keep their 640×480 layout, centered, with black bars.
  They are enlarged like the classic view, but smoothly up to the window's
  height where whole-number scaling would leave over a quarter of it empty.
- The main menu has the settings, too, and our game's name and version in the
  lower left corner. In the
  list of heroes the last one played comes first. When deleting, "no" is
  marked first (the original marks "yes"). A save that can't be read stays
  in the list, without a portrait, and can only be deleted.
- A hero needs a name of at least one letter.
- Menu and panel text the original keeps inside `Diablo.exe` (button
  names, store lines, menu lines) is written in our own words.
- The **menu over the game** (Esc) looks like the original's, with the big
  gold letters and pentagrams. What lies behind it, and behind the settings,
  is a little darker.
- The **settings** are our own: the wide see-through box of the stores, so the
  game shows through, with six tabs at the top, in the small font. GAME: speed (20 to 50 steps
  a second), monster life, XP text, comparing items, animations, moving the
  windows, fast walking in town. DISPLAY: window or fullscreen, widescreen or 4:3, zoom,
  panel size, gamma, VSync, frame limit, frames per second. GRAPHICS: light
  (new or original), light strength, glow, colors, flicker, dark corners (these
  five only with the new light; see `lighting.md`), sparks and smoke, blood.
  SOUND: music, effects, voices (slim sliders),
  footsteps, echo. EXTRAS has AUTO GOLD too: after each step the hero picks up
  the gold on the squares around them (not for guests in multiplayer). Gold
  put down stays until the hero takes a step. BELT REFILL (on at first): when a
  potion is drunk from the belt, the next one of the same kind moves there from
  the pack. XP BAR (on at first) is a thin
  gold line on the panel's top edge between the orbs, in ten parts: how far
  the hero is from this level to the next. Pointing at it shows the numbers;
  above it stands the level ("LEVEL 23").
  DISCORD STATUS (on at first) shows the hero's level, class, difficulty and
  place on the player's Discord profile, never the hero's name. KEYS: the keys of 12
  functions, the 8 spells and the 8 belt places, in three columns. Enter or a
  click on one, then the new key; Esc leaves it. If another function had that
  key, the two swap. Esc, Enter, the arrows, Alt, Shift and Ctrl can't be
  chosen. A letter is called what this keyboard types with it (Y and Z on a
  Hungarian one), and the spell icons and the belt show the new names. Each setting has its name on the
  left and its value or slider on the right; a short line under them says
  what the marked one does. The tabs are marked first: left and right turn
  the pages, down goes into the settings. On a setting, left and right go
  through its possibilities, Enter or a click takes the next one. Changing
  tabs only fades the settings; the box stays. The main menu opens the same
  box, over black. All of it is kept in the settings file.
- What slides (the panels at the sides) moves by whole pixels of where the
  UI is drawn. Every sprite snaps to a pixel on its own, so at a panel size
  like 1.5 a move of whole UI units made the parts shake against each other.
- **Moving the windows** (our own, off by default; GAME, MOVE WINDOWS). The
  character panel, quest log, inventory and spell book start a little in
  from their edge, each with a slim handle above it that shows its name.
  Dragging the handle moves the window; it stays on the screen and above
  the control panel, and its place is kept in the settings. A window that
  can be moved doesn't slide in from its side: it rises 16 units into place
  and fades in. There is no room for it in the 4:3 view, where the windows
  stay where they were. The windows' own code still works in their original
  places: a point is moved back by the window's offset before they see it.
- Tried and taken out again at the owner's wish: an intro in which the
  control panel rose into place when a game started, and a modern HUD (a
  slim bar of the original panel's pieces).
- The frames per second are a small number in the top right corner, brought up
  to date twice a second.
- When the hero dies the in-game menu opens by itself with "load game"
  marked. Leaving a game alive (new game, quit, closing the window) saves
  it, and a new hero is saved at once; see `docs/save-format.md`.
- **Life of the monsters** (the original shows none). A hurt monster in sight
  has a small bar over its head, 28×2. The one the mouse points at, or else the
  one that was hurt last, has a big one at the top of the view, 190×14, with its
  name in it and a thin frame, golden for unique monsters. It stays 2.5 seconds
  after the last hit, 0.7 after death. A hit makes the bar lighter for a moment;
  what was lost stays orange for 0.35 seconds and then shrinks. Faint light
  moves through the big bar, and below a quarter it beats softly. Two others
  were tried: one with a heavy frame, sparks and shaking was too much for the
  owner, flat lines too little. The big bar stays in the middle of the screen when
  panels open; only on narrow screens it makes way, and goes when there is no
  room. No numbers are told.
  Without animations the bars only jump. Both can be turned off under GAME,
  MONSTER LIFE.
- **Experience of a kill** (the original doesn't show it): "+54 XP" rises 34
  from over the dead monster's head, fast at first, and fades; 1.5 seconds in
  all, white for a moment and then gold. It is what the hero really got: their
  share with others, and nothing when the kill brought nothing. If the monster
  died out of sight it rises from the hero. Without animations it stands still.
  Turned off under GAME, XP TEXT.
- The red view is worked out from the palette by brightness; the original
  has a table for it.
- The orbs always show their numbers, like 90/90, with a black outline. Life
  turns red for a moment after a hit and blinks red below a quarter. Hovering
  an orb shows its numbers in the info box, too.
- The mouse cursors are handed to Windows to draw, enlarged like the rest of
  the UI, so they never lag behind the mouse. Only an item in hand is drawn
  by the game.
- Disarm, telekinesis, resurrect and heal other are cast at what the mouse
  points at right away, so they need no cursor of their own.
- The original moves the mouse to the current spell when the spell list
  opens; we leave the mouse alone.
- The spell book shows the Elemental's real damage (the original shows
  twice as much).
- Spoken text scrolls as fast as its voice speaks, like the original's, but
  never faster than 60 pixels a second. It glides: drawn between screen
  pixels too, where the original moves it a whole pixel at a time.
