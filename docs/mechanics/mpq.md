# MPQ archives (as used by Diablo 1)

`DIABDAT.MPQ` is one big container file holding every graphic, sound and level
file of the game. This describes only the parts of the format Diablo 1 uses
(format version 0). Later Blizzard games added more (v2–v4 headers, HET/BET
tables, more compression types) which we don't need.

All numbers are **little-endian**. Offsets in the header and tables are
relative to the **start of the archive** (the position of the header), which
is normally 0 but may be any multiple of 512 if something is prepended.

## 1. Header (32 bytes)

| Offset | Size | Meaning |
|-------:|-----:|---------|
| 0  | 4 | Magic `MPQ\x1A` (bytes `4D 50 51 1A`) |
| 4  | 4 | Header size — 32 |
| 8  | 4 | Archive size in bytes |
| 12 | 2 | Format version — 0 |
| 14 | 2 | Sector size shift: sector size = `512 << shift` (Diablo: 3 → 4096 bytes) |
| 16 | 4 | Offset of the hash table |
| 20 | 4 | Offset of the block table |
| 24 | 4 | Number of hash table entries (always a power of two) |
| 28 | 4 | Number of block table entries |

## 2. The encryption table

Encryption and name hashing both use a table of 1280 (`0x500`) 32-bit numbers
that is *computed*, not stored. Start with `seed = 0x0010_0001`. For each
`i` in `0..256`, fill the five entries `i, i+256, i+512, i+768, i+1024` in
that order; each entry is made from two steps of the generator
`seed = (seed * 125 + 3) mod 0x2A_AAAB`:

```
high = low 16 bits of seed (after one step)  → shifted up 16 bits
low  = low 16 bits of seed (after the next step)
entry = high | low
```

The table is split into five 256-entry rows: rows 0–3 are used for the four
kinds of name hash, row 4 for decryption.

## 3. Hashing a file name

Files are not stored with their names. Instead three hashes of the name are
stored. File names use backslashes (`levels\towndata\town.cel`); hashing is
case-insensitive (each character is converted to upper case first). We also
treat `/` as `\`.

Hash of kind `k` (0 = table position, 1 = check A, 2 = check B, 3 = encryption key):

```
s1 = 0x7FED7FED
s2 = 0xEEEEEEEE
for each byte c of the upper-cased name:
    s1 = table[k*256 + c] XOR (s1 + s2)
    s2 = c + s1 + s2 + (s2 << 5) + 3          (all wrapping 32-bit math)
result = s1
```

## 4. Decryption

Encrypted data is processed as 32-bit little-endian words. Any 1–3 leftover
bytes at the end are not encrypted.

```
s = 0xEEEEEEEE
for each word w:
    s   = s + table[4*256 + (key & 0xFF)]
    out = w XOR (key + s)
    key = ((NOT key) << 21) + 0x11111111) OR (key >> 11)
    s   = out + s + (s << 5) + 3
    w   = out
```

## 5. Hash table and block table

Both tables are encrypted. Keys: hash table = name hash kind 3 of
`"(hash table)"`, block table = kind 3 of `"(block table)"`.

**Hash table entry (16 bytes):** check A (u32), check B (u32), locale (u16),
platform (u16), block index (u32). Block index `0xFFFFFFFF` = slot never used,
`0xFFFFFFFE` = slot used once but the file was deleted.

**Block table entry (16 bytes):** file position (u32, relative to archive
start), stored (compressed) size (u32), real file size (u32), flags (u32).

Flags we care about:

| Flag | Meaning |
|------|---------|
| `0x0000_0100` | Imploded: every sector is PKWARE DCL compressed (Diablo uses this) |
| `0x0000_0200` | Compressed: each sector starts with a byte saying which method(s) |
| `0x0001_0000` | Encrypted |
| `0x0002_0000` | "Fix key": the encryption key depends on file position and size |
| `0x0100_0000` | Single unit: the file is one block, not split into sectors |
| `0x0400_0000` | Sector checksums follow the data |
| `0x8000_0000` | The block holds a file |

## 6. Finding a file

1. `start = hash0(name) mod table_size` (table size is a power of two, so
   `& (size - 1)`).
2. Walk the hash table from `start`, wrapping around at the end. Stop with
   "not found" at a never-used slot or after visiting every slot.
3. A slot matches when its check A and check B equal `hash1(name)` and
   `hash2(name)` and its block index is valid. Its block index points into the
   block table.

## 7. Reading a file

* The file is cut into sectors of `sector size` bytes (the last one may be
  shorter). Number of sectors = `ceil(file_size / sector_size)`.
* **Encryption key:** `hash3` of the file name *without* its folder (the part
  after the last `\`). With the "fix key" flag:
  `key = (key + file_position) XOR file_size`.
* **Compressed files** (implode or compress flag) start with a *sector offset
  table*: `sectors + 1` u32 values, each the offset of a sector's start from
  the file's position (the last value is the end of the last sector). If the
  file is encrypted, this table is encrypted with `key - 1`.
* Sector `i` is encrypted with `key + i`.
* A sector is only compressed if that actually saved space: if its stored size
  equals its real size it is stored as-is.
* With the implode flag a compressed sector is pure PKWARE DCL data (see
  `pkware-dcl.md`). With the compress flag its first byte is a bit mask of
  methods: `0x08` PKWARE DCL, `0x02` zlib, `0x10` bzip2 (others exist for later
  games).
* **Uncompressed files** have no offset table: the sectors are simply stored
  one after the other.

## 8. No list of names

Diablo's archive does not contain a `(listfile)`, so it is impossible to ask
the archive "which files do you have?" — you can only ask "do you have *this*
name?". To list or extract everything, we keep our own list of known names in
`data/listfiles/diabdat.txt` and check each one against the hash table.

## 9. Writing

Only for saved games (`writer.rs`). Diablo refuses its own saves if they are
laid out in another way than it does: the header, 72 empty bytes, the block
table at 104 and the hash table at 32872, both with 2048 entries and
encrypted, and the files from 65640 on. Their size must be in the header.
Files have the implode flag and a sector offset table. We store the sectors as
they are, which every reader must be able to handle (see 7).

## Sources

* Public MPQ format documentation (StormLib documentation by Ladislav Zezula,
  "MPQ Format" articles on community wikis).
* Checked against: DevilutionX 1.5.5 `Source/mpq/mpq_common.hpp` (header layout
  and the Diablo-specific values: version 0, 32-byte header, sector shift 3).
