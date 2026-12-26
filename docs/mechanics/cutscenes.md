# Loading screens and movies

What the original shows instead of the game for a while: a picture while an
area loads, and movies at the start, before Lazarus and after the victory.
Sources: the files themselves (looked into with `mpq-tool`), checked against
DevilutionX 1.5.5.

## Loading screens

The pictures are `gendata\cut*.cel`, each 640×480 with colors of its own in
the `.pal` beside it. A bar on each fills up while the area loads. It is up to
534 pixels wide and 22 high.

How we draw them: every picture on the screen comes out of one big texture
(the atlas). The old area's graphics are still in it while the loading
picture shows, and with Hellfire's many more monsters, spells and objects a
480-pixel-high picture often found no room, so only the bar showed on black.
So a 640×480 place in the atlas is kept free from the start for the one
whole-screen picture of the moment: the loading picture, or a movie's frame
(`SpriteRenderer::screen_image`).

Ours always shows the picture of the part of the dungeon (or the town) that
is being loaded, as the owner wished; the original differs in three places,
noted below.

| Picture | Shown | Bar's corner | Color |
|---------|-------|--------------|-------|
| `cutstart` | a game begins or is loaded in town (the original: wherever the hero is) | (53, 421) | 43 |
| `cuttt` | to town (the original also from town down to level 1) | (53, 421) | 43 |
| `cutl1d` | to levels 1–4 | (53, 37) | 138 |
| `cut2` | to levels 5–8 | (53, 37) | 254 |
| `cut3` | to levels 9–12 | (53, 421) | 43 |
| `cut4` | to levels 13–15, and back up to them | (53, 421) | 43 |
| `cutgate` | down to level 16 | (53, 421) | 43 |
| `nlevels\cutl6` | to levels 17–20, the Nest (Hellfire) | (53, 421) | 43 |
| `nlevels\cutl5` | to levels 21–24, the Crypt (Hellfire) | (53, 421) | 43 |
| `cutportr` | to Lazarus' level and back | (53, 421) | 43 |

Through a town portal the original shows `cutportl`, a portal; ours shows the
picture of where the portal leads. A game that begins or is loaded in the
dungeon shows that level's picture.

The other quest levels use the same picture on the way in and back: `cut2` for
the Chamber of Bone, `cutl1d` for the Skeleton King's Lair and the Poisoned
Water Supply. The picture fades in, and fades out when the bar is full.

`crates/core/src/loading.rs` picks the picture; `app/interlude.rs` in the game
shows it.

### Where our version differs

* Our levels are ready in a few hundredths of a second, so there is nothing to
  wait for. The picture is shown for about a second anyway because it is part
  of the game. It can't be skipped or turned off.
* The game stands still meanwhile, so nothing attacks a hero who can't see.
* The new area fades in afterwards. Its first picture takes longer to draw, so
  that one is black, and slow frames count as short ones while it fades in.
* The `--benchmark` and `--descend` options show none, as they measure or
  race through the game itself.

## Movies

All are in `gendata\`, 320×156 pixels, shown twice as big (640×312) in the
middle of the view.

| File | Length | Shown |
|------|--------|-------|
| `logo.smk` | 16 s | when the program starts |
| `diablo1.smk` | 107 s | after the logo the first time the program runs, and from the main menu ("replay intro") |
| `fprst3.smk` | 16 s | when Lazarus has seen the hero, before he speaks |
| `diabvic1.smk` | 75 s | after Diablo's death, for a Sorcerer |
| `diabvic2.smk` | 75 s | the same for a Warrior |
| `diabvic3.smk` | 75 s | the same for a Rogue |
| `diabend.smk` | 55 s | after that one |
| `loopdend.smk` | 5 s | after that one, again and again with the Catacombs' music, until the player presses a key; then the main menu |
| `doom.smk` | 13 s | never: it belongs to a quest that was left out |

Any key or click ends a movie.

`d1_formats::Movie` unpacks them; `app/cinema.rs` in the game plays them.

### Where our version differs

* A movie that interrupts the game can't be ended in its first second: the
  player may still be hitting keys in a fight.
* `--no-movies` leaves them out (for tests).
* If a movie is missing or broken, the game goes on without it.

## Credits

The main menu's "show credits" scrolls the text of `diabloui.dll` (see
`dialogue.md`) over `ui_art\credits.pcx`, in the silver 16 pixel font of the
menus. It can be seen in the 251 rows from 114 on. Lines are 22 pixels apart
and start 31 pixels from the left edge, 40 more for a tab. The text moves 25
pixels a second, and the menu comes back when it is through or a key is
pressed. The original doesn't show the credits after the ending. Without
`diabloui.dll` our menu says which file is missing.

## The Smacker format

`.smk` files are movies of the RAD Smacker format, version 2 ("SMK2"): up to
256 colors a frame, with sound. Numbers are little-endian. What is packed is
read bit by bit, the lowest bit of every byte first.

### Header

| Offset | Size | What |
|--------|------|------|
| 0 | 4 | `SMK2` |
| 4 | 4 | width |
| 8 | 4 | height |
| 12 | 4 | number of frames |
| 16 | 4 | time per frame, signed: above 0 in ms, below 0 in hundredths of a ms, 0 means 100 ms |
| 20 | 4 | flags (0 in all of Diablo's) |
| 24 | 28 | for 7 sound tracks: the most bytes one frame unpacks to |
| 52 | 4 | size of the packed trees |
| 56 | 16 | sizes of the four trees once unpacked (we don't need them) |
| 72 | 28 | for 7 sound tracks: samples per second, and flags in the highest byte: 0x80 packed, 0x40 there is sound, 0x20 16-bit, 0x10 stereo |
| 100 | 4 | unused |
| 104 | 4 each | size of every frame; the two lowest bits are flags and don't count |
| then | 1 each | what every frame holds: bit 0 new colors, bits 1 to 7 sound for track 0 to 6 |
| then | | the trees, then the frames |

### Trees

Values are packed with Huffman trees: frequent values get short codes. A tree
is written from its root down: a 0 bit is a leaf, followed by its value; a 1
bit is a branch, followed by all of its left side and then all of its right
side. A code is the way from the root to a leaf, 0 for left and 1 for right.

* A **byte tree** starts with a bit that says whether there is one; its leaves
  are 8 bits; one unused bit follows it. Without a tree every value is 0.
* A **word tree** (for pictures) holds 16-bit values. It starts with the same
  bit, then two byte trees that pack its leaves (low byte, high byte), then
  three 16-bit markers, then the tree, then one unused bit. A leaf with the
  value of marker 1, 2 or 3 stands for the latest, second latest or third
  latest value read from this tree. Every value read that isn't the latest
  itself becomes the latest; all three are 0 when a frame begins.

The file has four word trees, in this order: patterns, color pairs, pixels,
block types.

### Frames

A frame holds, in this order: new colors, sound for each track, the picture.

**Colors.** The first byte times four is the size of this part. Then follow
pieces until all 256 colors are there:

* `1nnnnnnn`: the next n+1 colors stay as they were;
* `01nnnnnn` and a byte s: the next n+1 colors are the *old* ones from s on;
* `00rrrrrr` and two more bytes: a new color, red, green and blue from 0 to
  63. 63 becomes 255: v × 4 + v ÷ 16.

**Sound.** A 32-bit size (which counts itself), a 32-bit size once unpacked,
then bits: whether there is sound, whether it is stereo, whether it is 16-bit.
Then the byte trees: low byte and high byte of the left channel, then of the
right one (only one tree a channel for 8-bit sound). Then the first sample of
each channel, the right one first, high byte first. All further samples, left
and right in turn, are differences to the one before of the same channel, which
wrap around.

**Picture.** The picture changes in blocks of 4×4 pixels, row by row from the
top left. The block type tree gives a number: bits 0 and 1 are what to do, bits
2 to 7 for how many blocks: 0–58 mean 1–59, then 128, 256, 512, 1024, 2048.

| Kind | What to do with each block |
|------|----------------------------|
| 0 | two colors: a color pair and a pattern; a pattern bit of 1 takes the pair's high byte, 0 the low byte, from the top left on, row by row |
| 1 | all 16 pixels: two pixel values per row, first for the right half, then the left; the low byte is the left pixel |
| 2 | stays as it was |
| 3 | one color: the block type's high byte |
