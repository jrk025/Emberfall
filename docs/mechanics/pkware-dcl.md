# PKWARE Data Compression Library ("implode"/"explode")

Every compressed sector in Diablo's MPQ is packed with PKWARE's DCL
"implode" method. Decompressing it is called "explode". It's an LZ77-style
format: the output is a mix of literal bytes and "copy N bytes from D bytes
back" instructions, with the numbers coded using small fixed bit codes.

## Stream layout

* Byte 0: literal mode. `0` = *binary* (literals stored as plain 8-bit
  values), `1` = *ASCII* (literals coded with a fixed table tuned for text).
* Byte 1: dictionary size as bits: `4`, `5` or `6` (1 KiB, 2 KiB, 4 KiB
  window).
* Then a bit stream, read **least significant bit first** from each byte.

## Decoding loop

Repeat:

1. Read 1 bit.
2. If it is **0**: a literal byte follows (binary mode: the next 8 bits).
   Output it.
3. If it is **1**: a copy instruction follows.
   1. Decode a *length symbol* (0–15) with the length code, then read
      `extra[symbol]` more bits: `length = base[symbol] + extra`.
   2. If `length == 519` the stream is finished.
   3. Decode a *distance symbol* (0–63) with the distance code. The number
      of low distance bits is 2 if `length == 2`, otherwise the
      dictionary-size bits from the header. Read those bits:
      `distance = (symbol << low_bits) + low_value + 1`.
   4. Copy `length` bytes, one at a time, from `distance` bytes back in the
      output. (Copies may overlap themselves: distance 1, length 5 repeats the
      last byte five times.)

Length table:

| symbol | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| base  | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 12 | 16 | 24 | 40 | 72 | 136 | 264 |
| extra | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 |
| code bits | 3 | 2 | 3 | 3 | 4 | 4 | 4 | 5 | 5 | 5 | 5 | 6 | 6 | 6 | 7 | 7 |
| code (hex) | 05 | 03 | 01 | 06 | 0A | 02 | 0C | 14 | 04 | 18 | 08 | 30 | 10 | 20 | 40 | 00 |

The largest possible length is `264 + 255 = 519`, which is used as the
end-of-stream marker.

## The codes

Each symbol has a fixed code of a few bits. The `code` value is written in
**stream order**: its lowest bit is the first bit read from the stream. So a
symbol matches when the next `code bits` bits of the stream, taken
LSB-first, equal `code`. No code is a prefix of another, so exactly one
symbol matches. Length codes are at most 7 bits and distance codes at most
8 bits, so a decoder can peek at the next 8 bits and look the symbol up in a
256-entry table.

Distance code, 64 symbols. Code lengths:

```
symbol  0      : 2 bits
symbols 1–2    : 4 bits
symbols 3–6    : 5 bits
symbols 7–21   : 6 bits
symbols 22–47  : 7 bits
symbols 48–63  : 8 bits
```

Codes (hex, stream order), symbols 0–63:

```
03 0D 05 19 09 11 01 3E 1E 2E 0E 36 16 26 06 3A
1A 2A 0A 32 12 22 42 02 7C 3C 5C 1C 6C 2C 4C 0C
74 34 54 14 64 24 44 04 78 38 58 18 68 28 48 08
F0 70 B0 30 D0 50 90 10 E0 60 A0 20 C0 40 80 00
```

ASCII mode (byte 0 = 1) codes literals with a separate 256-symbol table. We
don't implement it unless some Diablo file turns out to need it.

## Sources

* Mark Adler's `blast.c` (zlib `contrib/blast`), a public, documented
  description of the PKWARE DCL format (overall structure).
* Code tables taken from DevilutionX 1.5.5 `3rdParty/PKWare/explode.cpp`
  (`LenBits`, `LenCode`, `LenBase` (+2), `ExLenBits`, `DistBits`, `DistCode`).
* Verified in practice: every known file in DIABDAT.MPQ decompresses to
  exactly the size its block table entry says (golden tests in
  `crates/mpq/tests`).
