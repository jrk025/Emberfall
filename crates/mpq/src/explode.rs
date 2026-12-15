//! Decompression of PKWARE DCL "imploded" data ("explode").
//! The format is described in `docs/mechanics/pkware-dcl.md`.

use crate::error::{MpqError, Result};

/// Base value of each length symbol.
const LENGTH_BASE: [u16; 16] = [2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 16, 24, 40, 72, 136, 264];
/// Number of extra bits read after each length symbol.
const LENGTH_EXTRA_BITS: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
/// Code length in bits of each length symbol.
const LENGTH_CODE_BITS: [u8; 16] = [3, 2, 3, 3, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 7, 7];
/// Code of each length symbol, in stream (LSB-first) order.
const LENGTH_CODES: [u8; 16] = [
    0x05, 0x03, 0x01, 0x06, 0x0A, 0x02, 0x0C, 0x14, 0x04, 0x18, 0x08, 0x30, 0x10, 0x20, 0x40, 0x00,
];

/// Code length in bits of each distance symbol.
const DISTANCE_CODE_BITS: [u8; 64] = [
    2, 4, 4, 5, 5, 5, 5, 6, 6, 6, 6, 6, 6, 6, 6, 6, //
    6, 6, 6, 6, 6, 6, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, //
    7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, //
    8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8,
];
/// Code of each distance symbol, in stream (LSB-first) order.
const DISTANCE_CODES: [u8; 64] = [
    0x03, 0x0D, 0x05, 0x19, 0x09, 0x11, 0x01, 0x3E, 0x1E, 0x2E, 0x0E, 0x36, 0x16, 0x26, 0x06, 0x3A,
    0x1A, 0x2A, 0x0A, 0x32, 0x12, 0x22, 0x42, 0x02, 0x7C, 0x3C, 0x5C, 0x1C, 0x6C, 0x2C, 0x4C, 0x0C,
    0x74, 0x34, 0x54, 0x14, 0x64, 0x24, 0x44, 0x04, 0x78, 0x38, 0x58, 0x18, 0x68, 0x28, 0x48, 0x08,
    0xF0, 0x70, 0xB0, 0x30, 0xD0, 0x50, 0x90, 0x10, 0xE0, 0x60, 0xA0, 0x20, 0xC0, 0x40, 0x80, 0x00,
];

/// The length value that marks the end of the stream.
const END_OF_STREAM: usize = 519;

/// Builds a 256-entry lookup table: for any 8 upcoming stream bits, which
/// symbol's code do they start with? Every byte value `v` whose low
/// `bits[s]` bits equal `codes[s]` maps to symbol `s`.
const fn build_lookup<const N: usize>(bits: &[u8; N], codes: &[u8; N]) -> [u8; 256] {
    let mut table = [0u8; 256];
    let mut symbol = 0;
    while symbol < N {
        let step = 1usize << bits[symbol];
        let mut value = codes[symbol] as usize;
        while value < 256 {
            table[value] = symbol as u8;
            value += step;
        }
        symbol += 1;
    }
    table
}

const LENGTH_LOOKUP: [u8; 256] = build_lookup(&LENGTH_CODE_BITS, &LENGTH_CODES);
const DISTANCE_LOOKUP: [u8; 256] = build_lookup(&DISTANCE_CODE_BITS, &DISTANCE_CODES);

/// Reads a byte slice as a stream of bits, least significant bit first.
struct BitReader<'a> {
    data: &'a [u8],
    next_byte: usize,
    /// Bits loaded but not consumed yet; the next bit is bit 0.
    buffer: u32,
    /// How many bits of `buffer` are valid.
    available: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        BitReader {
            data,
            next_byte: 0,
            buffer: 0,
            available: 0,
        }
    }

    /// Loads more bytes into the buffer while there's room.
    fn refill(&mut self) {
        while self.available <= 24 && self.next_byte < self.data.len() {
            self.buffer |= (self.data[self.next_byte] as u32) << self.available;
            self.next_byte += 1;
            self.available += 8;
        }
    }

    /// Looks at the next `count` bits (at most 16) without consuming them.
    /// Missing bits past the end of the data read as 0.
    fn peek(&mut self, count: u32) -> u32 {
        self.refill();
        self.buffer & ((1 << count) - 1)
    }

    /// Consumes `count` bits.
    fn skip(&mut self, count: u32) -> Result<()> {
        self.refill();
        if count > self.available {
            return Err(MpqError::Corrupt("imploded data ends too early".into()));
        }
        self.buffer >>= count;
        self.available -= count;
        Ok(())
    }

    /// Reads and consumes `count` bits (at most 16).
    fn read(&mut self, count: u32) -> Result<u32> {
        let value = self.peek(count);
        self.skip(count)?;
        Ok(value)
    }
}

/// Decompresses PKWARE DCL imploded data.
///
/// Stops at the end-of-stream marker, or once `max_output` bytes have been
/// produced (whichever comes first).
pub fn explode(input: &[u8], max_output: usize) -> Result<Vec<u8>> {
    if input.len() < 2 {
        return Err(MpqError::Corrupt("imploded data has no header".into()));
    }
    let literal_mode = input[0];
    let dictionary_bits = input[1] as u32;
    if literal_mode != 0 {
        return Err(MpqError::Unsupported(
            "PKWARE DCL ASCII mode (only binary mode is implemented)".into(),
        ));
    }
    if !(4..=6).contains(&dictionary_bits) {
        return Err(MpqError::Corrupt(format!(
            "invalid PKWARE DCL dictionary size {dictionary_bits}"
        )));
    }

    let mut bits = BitReader::new(&input[2..]);
    let mut output = Vec::with_capacity(max_output);

    while output.len() < max_output {
        if bits.read(1)? == 0 {
            // A literal byte.
            output.push(bits.read(8)? as u8);
            continue;
        }

        // A copy instruction: first the length...
        let symbol = LENGTH_LOOKUP[bits.peek(8) as usize] as usize;
        bits.skip(LENGTH_CODE_BITS[symbol] as u32)?;
        let extra = bits.read(LENGTH_EXTRA_BITS[symbol] as u32)?;
        let length = LENGTH_BASE[symbol] as usize + extra as usize;
        if length == END_OF_STREAM {
            break;
        }

        // ...then the distance.
        let symbol = DISTANCE_LOOKUP[bits.peek(8) as usize] as u32;
        bits.skip(DISTANCE_CODE_BITS[symbol as usize] as u32)?;
        let low_bits = if length == 2 { 2 } else { dictionary_bits };
        let distance = ((symbol << low_bits) | bits.read(low_bits)?) as usize + 1;
        if distance > output.len() {
            return Err(MpqError::Corrupt(format!(
                "imploded data refers {distance} bytes back, but only {} exist",
                output.len()
            )));
        }

        // Byte by byte, because the source may overlap what we're writing.
        let length = length.min(max_output - output.len());
        let start = output.len() - distance;
        for i in 0..length {
            let byte = output[start + i];
            output.push(byte);
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes bits LSB-first, to build small test streams by hand.
    struct BitWriter {
        bytes: Vec<u8>,
        used: u32,
    }

    impl BitWriter {
        fn new(header: [u8; 2]) -> Self {
            BitWriter {
                bytes: header.to_vec(),
                used: 8,
            }
        }

        fn write(&mut self, value: u32, count: u32) {
            for i in 0..count {
                if self.used == 8 {
                    self.bytes.push(0);
                    self.used = 0;
                }
                let bit = ((value >> i) & 1) as u8;
                *self.bytes.last_mut().unwrap() |= bit << self.used;
                self.used += 1;
            }
        }

        fn literal(&mut self, byte: u8) {
            self.write(0, 1);
            self.write(byte as u32, 8);
        }

        fn length_symbol(&mut self, symbol: usize, extra: u32) {
            self.write(1, 1);
            self.write(LENGTH_CODES[symbol] as u32, LENGTH_CODE_BITS[symbol] as u32);
            self.write(extra, LENGTH_EXTRA_BITS[symbol] as u32);
        }

        fn end(&mut self) {
            self.length_symbol(15, 255);
        }
    }

    #[test]
    fn lookup_tables_have_no_overlapping_codes() {
        // If two codes overlapped, building the table would overwrite one
        // symbol with another; check every symbol is still reachable.
        for symbol in 0..16u8 {
            assert!(LENGTH_LOOKUP.contains(&symbol), "length symbol {symbol}");
        }
        for symbol in 0..64u8 {
            assert!(
                DISTANCE_LOOKUP.contains(&symbol),
                "distance symbol {symbol}"
            );
        }
    }

    #[test]
    fn decodes_literals() {
        let mut w = BitWriter::new([0, 4]);
        for &b in b"Diablo" {
            w.literal(b);
        }
        w.end();
        assert_eq!(explode(&w.bytes, 100).unwrap(), b"Diablo");
    }

    #[test]
    fn decodes_an_overlapping_copy() {
        // "ab" then "copy 6 bytes from 2 back" → "abababab".
        let mut w = BitWriter::new([0, 4]);
        w.literal(b'a');
        w.literal(b'b');
        w.length_symbol(4, 0); // length 6
        // distance 2 → value 1 = symbol 0, low bits 1 (4 low bits since length > 2)
        w.write(DISTANCE_CODES[0] as u32, DISTANCE_CODE_BITS[0] as u32);
        w.write(1, 4);
        w.end();
        assert_eq!(explode(&w.bytes, 100).unwrap(), b"abababab");
    }

    #[test]
    fn stops_at_max_output() {
        let mut w = BitWriter::new([0, 4]);
        for &b in b"abcdef" {
            w.literal(b);
        }
        w.end();
        assert_eq!(explode(&w.bytes, 3).unwrap(), b"abc");
    }

    #[test]
    fn rejects_bad_input() {
        assert!(explode(&[0], 10).is_err());
        assert!(matches!(
            explode(&[1, 4, 0], 10),
            Err(MpqError::Unsupported(_))
        ));
        assert!(matches!(explode(&[0, 9, 0], 10), Err(MpqError::Corrupt(_))));
        // A copy before any output exists can't be valid.
        let mut w = BitWriter::new([0, 4]);
        w.length_symbol(1, 0);
        w.write(DISTANCE_CODES[0] as u32, DISTANCE_CODE_BITS[0] as u32);
        w.write(0, 4);
        assert!(explode(&w.bytes, 10).is_err());
    }
}
