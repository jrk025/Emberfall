# bzip2

The original archives pack their files with PKWARE DCL only (see
`pkware-dcl.md`). DevilutionX's own archive, `devilutionx.mpq`, packs them
with bzip2: a sector whose first byte is `0x10` holds a bzip2 stream. We
need it for one file that Hellfire builds into its program instead:
`nlevels\l5data\uberroom.dun`, the room of Na-Krul on dungeon level 24.
Without that archive the level is built without the room.

Our reader is in `crates/mpq/src/bunzip.rs`. It follows the published
format:

1. The stream starts with `BZh` and a digit: blocks are at most that many
   hundred thousand bytes.
2. Each block starts with the 48-bit number `0x314159265359`, its checksum
   (we don't check it), a bit for the old "randomised" blocks (we refuse
   those) and 24 bits: where the original text starts among the sorted
   rotations.
3. A map of which byte values the block uses: 16 bits say which groups of
   16 values have any, then 16 bits for each such group.
4. 2–6 Huffman tables, and for every 50 symbols which table codes them
   (a list of table numbers, each told as its place in a move-to-front
   list, in unary). Each table's code lengths start from a 5-bit number;
   every next length is told as a string of "one more" / "one less" steps.
   Codes of equal length are consecutive numbers, in symbol order.
5. The symbols: 0 and 1 count a run of the byte at the front of a
   move-to-front list (as a number in base 2 whose digits are 1 and 2,
   lowest first); every other symbol `n` takes the byte at place `n - 1`
   of that list and moves it to the front; the last symbol ends the block.
6. That gives the last column of the sorted rotations of the text. Sorting
   it once more (counting how often each byte is there) tells, for each
   row, which row comes next; following them from the start row gives the
   text back.
7. Last, runs: after four equal bytes comes a byte that says how many more
   of them follow.

The stream ends with the 48-bit number `0x177245385090` and a checksum of
all blocks.
