# Townspeople

Tristram has nine people and three cows. They never move: each stands on a
fixed square, facing a fixed way, and loops an idle animation. Their square
can't be walked onto. Our data file is `data/towners.ron`.

| Who | Square | Sprite (CEL) | Width | Frames | Ticks per frame |
|-----|--------|--------------|-------|--------|-----------------|
| Griswold the Blacksmith | 62, 63 | `towners\smith\smithn.cel` | 96 | 16 | 3 |
| Pepin the Healer | 55, 79 | `towners\healer\healer.cel` | 96 | 20 | 6 |
| Wounded Townsman | 24, 32 | `towners\butch\deadguy.cel` | 96 | 8 | 6 |
| Ogden the Tavern owner | 55, 62 | `towners\twnf\twnfn.cel` | 96 | 16 | 3 |
| Cain the Elder | 62, 71 | `towners\strytell\strytell.cel` | 96 | 25 | 3 |
| Farnham the Drunk | 71, 84 | `towners\drunk\twndrunk.cel` | 96 | 18 | 3 |
| Adria the Witch | 80, 20 | `towners\townwmn1\witch.cel` | 96 | 19 | 6 |
| Gillian the Barmaid | 43, 66 | `towners\townwmn1\wmnn.cel` | 96 | 18 | 6 |
| Wirt the Peg-legged boy | 11, 53 | `towners\townboy\pegkid1.cel` | 96 | 20 | 6 |
| Cow (facing south-west) | 58, 16 | `towners\animals\cow.cel` | 128 | 12 | 3 |
| Cow (facing north-west) | 56, 14 | same | 128 | 12 | 3 |
| Cow (facing north) | 59, 20 | same | 128 | 12 | 3 |

* The people's files have one direction. `cow.cel` has 8 groups, one per
  direction (same order as player sprites); each cow uses the group it faces
  and starts at a random frame.
* Several people don't play their frames in plain order but follow a fixed
  **frame sequence** (e.g. Griswold hammers back and forth, then turns).
  The sequences are data, listed in `data/towners.ron`. One sequence entry is
  shown per `ticks per frame` ticks; at the end it starts over.
* Griswold's square is marked solid in the original level data (he stands
  behind the counter of his forge); the squares in front of him are open.
* Cows are big: besides their own square, the squares to their north-west,
  north and north-east can't be walked onto either.
* The **wounded townsman** lies by the cathedral only while the Butcher's
  quest is in this game (two games out of three) and not done: this is
  decided whenever the hero comes to town. Telling of the Butcher are his
  last words: he doesn't move while they are heard, and after them he is
  called "Slain Townsman" and lies still (the sprite's first frame).
* (Hellfire adds a farmer, a cow farmer and a girl; they're not part of the
  original game and are left out.)

## Talking

Clicking a person makes the player walk next to them; once on a
neighbouring square, the player faces them and the conversation starts.
In the original that opens their shop or quest dialogue with a voice line
(Phase 10 / 12); for now we show a placeholder line.

A click counts as being on a person if the square under the cursor is
theirs, or the square under the cursor is directly behind theirs (one step
north-west, north or north-east of them), because their sprites stick up
above their own square.

## Sources

* DevilutionX 1.5.5 `Source/towners.cpp` (positions, facings, sprite files,
  widths, frame counts, frame delays and frame sequences, cow footprint).
