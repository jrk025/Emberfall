//! Decompression of bzip2 data, which DevilutionX's own archive uses (the
//! original archives never do). The format is described in
//! `docs/mechanics/bzip2.md`.

use crate::error::{MpqError, Result};

/// Marks the start of a block (the digits of π).
const BLOCK_MAGIC: u64 = 0x3141_5926_5359;
/// Marks the end of the stream (the digits of √π).
const END_MAGIC: u64 = 0x1772_4538_5090;
/// Symbols coded with one table before the next table is chosen.
const GROUP_SIZE: usize = 50;
/// The longest Huffman code.
const MAX_CODE_LENGTH: u32 = 20;

/// Reads bits from the most significant one down.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn bit(&mut self) -> Result<u32> {
        let byte = self.data.get(self.at / 8).ok_or_else(too_short)?;
        let bit = (byte >> (7 - self.at % 8)) & 1;
        self.at += 1;
        Ok(u32::from(bit))
    }

    fn bits(&mut self, count: u32) -> Result<u64> {
        let mut value = 0;
        for _ in 0..count {
            value = value << 1 | u64::from(self.bit()?);
        }
        Ok(value)
    }
}

fn too_short() -> MpqError {
    MpqError::Corrupt("bzip2 data ends too early".into())
}

fn corrupt(what: &str) -> MpqError {
    MpqError::Corrupt(format!("bzip2: {what}"))
}

/// A Huffman table for decoding: the codes of each length are consecutive
/// numbers, given out to the symbols in order.
struct Table {
    /// Symbols sorted by code length.
    symbols: Vec<u16>,
    /// For each length: the first code, and where its symbols start.
    first: Vec<(u32, usize)>,
    /// How many codes each length has.
    count: Vec<usize>,
}

impl Table {
    fn new(lengths: &[u32]) -> Table {
        let mut symbols = Vec::with_capacity(lengths.len());
        let mut first = vec![(0, 0); MAX_CODE_LENGTH as usize + 1];
        let mut count = vec![0; MAX_CODE_LENGTH as usize + 1];
        let mut code = 0;
        for length in 1..=MAX_CODE_LENGTH {
            first[length as usize] = (code, symbols.len());
            for (symbol, &l) in lengths.iter().enumerate() {
                if l == length {
                    symbols.push(symbol as u16);
                    code += 1;
                }
            }
            count[length as usize] = symbols.len() - first[length as usize].1;
            code <<= 1;
        }
        Table {
            symbols,
            first,
            count,
        }
    }

    fn decode(&self, bits: &mut Bits) -> Result<u16> {
        let mut code = 0;
        for length in 1..=MAX_CODE_LENGTH as usize {
            code = code << 1 | bits.bit()?;
            let (start, at) = self.first[length];
            if code >= start && ((code - start) as usize) < self.count[length] {
                return Ok(self.symbols[at + (code - start) as usize]);
            }
        }
        Err(corrupt("bad Huffman code"))
    }
}

/// Decompresses a whole bzip2 stream.
pub fn bunzip(data: &[u8]) -> Result<Vec<u8>> {
    if data.len() < 4 || &data[..3] != b"BZh" || !(b'1'..=b'9').contains(&data[3]) {
        return Err(corrupt("no bzip2 header"));
    }
    let most = usize::from(data[3] - b'0') * 100_000;
    let mut bits = Bits { data, at: 32 };
    let mut out = Vec::new();
    loop {
        match bits.bits(48)? {
            BLOCK_MAGIC => {
                bits.bits(32)?; // the block's checksum
                if bits.bit()? == 1 {
                    return Err(corrupt("randomised blocks are not supported"));
                }
                let start = bits.bits(24)? as usize;
                let block = read_block(&mut bits, most)?;
                undo_runs(&unsort(&block, start)?, &mut out);
            }
            END_MAGIC => return Ok(out),
            _ => return Err(corrupt("bad block magic")),
        }
    }
}

/// Reads one block's Huffman-coded symbols and undoes the move-to-front
/// and zero-run coding: the sorted (last-column) bytes.
fn read_block(bits: &mut Bits, most: usize) -> Result<Vec<u8>> {
    // Which of the 256 byte values the block uses, 16 at a time.
    let mut used = Vec::new();
    let ranges = bits.bits(16)?;
    for range in 0..16 {
        if ranges >> (15 - range) & 1 == 1 {
            let present = bits.bits(16)?;
            for i in 0..16 {
                if present >> (15 - i) & 1 == 1 {
                    used.push((range * 16 + i) as u8);
                }
            }
        }
    }
    if used.is_empty() {
        return Err(corrupt("a block uses no bytes"));
    }
    let symbol_count = used.len() + 2;
    let table_count = bits.bits(3)? as usize;
    if !(2..=6).contains(&table_count) {
        return Err(corrupt("bad number of tables"));
    }
    let selector_count = bits.bits(15)? as usize;
    // Which table each group uses, move-to-front coded.
    let mut order: Vec<u8> = (0..table_count as u8).collect();
    let mut selectors = Vec::with_capacity(selector_count);
    for _ in 0..selector_count {
        let mut index = 0;
        while bits.bit()? == 1 {
            index += 1;
            if index >= table_count {
                return Err(corrupt("bad selector"));
            }
        }
        let table = order.remove(index);
        order.insert(0, table);
        selectors.push(table);
    }
    // The code lengths, each told as a change from the one before.
    let mut tables = Vec::with_capacity(table_count);
    for _ in 0..table_count {
        let mut length = bits.bits(5)? as i32;
        let mut lengths = Vec::with_capacity(symbol_count);
        for _ in 0..symbol_count {
            while bits.bit()? == 1 {
                length += if bits.bit()? == 0 { 1 } else { -1 };
            }
            if !(1..=MAX_CODE_LENGTH as i32).contains(&length) {
                return Err(corrupt("bad code length"));
            }
            lengths.push(length as u32);
        }
        tables.push(Table::new(&lengths));
    }
    // The symbols: 0 and 1 spell out runs of the front byte as a binary
    // number, the others give a byte's place in the front list, and the last
    // one ends the block.
    let end = (symbol_count - 1) as u16;
    let mut front = used.clone();
    let mut block = Vec::new();
    let (mut run, mut run_bit) = (0usize, 0u32);
    let mut decoded = 0;
    loop {
        let group = *selectors
            .get(decoded / GROUP_SIZE)
            .ok_or_else(|| corrupt("out of selectors"))?;
        let symbol = tables[usize::from(group)].decode(bits)?;
        decoded += 1;
        if symbol <= 1 {
            run += (usize::from(symbol) + 1) << run_bit;
            run_bit += 1;
            if run > most {
                return Err(corrupt("block too long"));
            }
            continue;
        }
        if run > 0 {
            block.extend(std::iter::repeat_n(front[0], run));
            run = 0;
            run_bit = 0;
        }
        if symbol == end {
            break;
        }
        let byte = front.remove(usize::from(symbol - 1));
        front.insert(0, byte);
        block.push(byte);
        if block.len() > most {
            return Err(corrupt("block too long"));
        }
    }
    Ok(block)
}

/// Undoes the Burrows–Wheeler sort: `last` is the last column of the
/// sorted rotations, `start` the row of the original text.
fn unsort(last: &[u8], start: usize) -> Result<Vec<u8>> {
    if start >= last.len().max(1) {
        return Err(corrupt("bad start of block"));
    }
    let mut counts = [0usize; 256];
    for &b in last {
        counts[usize::from(b)] += 1;
    }
    let mut first = [0usize; 256];
    let mut sum = 0;
    for (byte, &count) in counts.iter().enumerate() {
        first[byte] = sum;
        sum += count;
    }
    // next[row in the sorted first column] = the row that follows it.
    let mut next = vec![0usize; last.len()];
    for (row, &b) in last.iter().enumerate() {
        let slot = &mut first[usize::from(b)];
        next[*slot] = row;
        *slot += 1;
    }
    let mut text = Vec::with_capacity(last.len());
    let mut row = next[start];
    for _ in 0..last.len() {
        text.push(last[row]);
        row = next[row];
    }
    Ok(text)
}

/// Undoes the first step of the compressor: after four equal bytes, the
/// next byte says how many more follow.
fn undo_runs(text: &[u8], out: &mut Vec<u8>) {
    let mut same = 0;
    let mut previous = None;
    let mut bytes = text.iter();
    while let Some(&b) = bytes.next() {
        out.push(b);
        same = if previous == Some(b) { same + 1 } else { 1 };
        previous = Some(b);
        if same == 4 {
            if let Some(&more) = bytes.next() {
                out.extend(std::iter::repeat_n(b, usize::from(more)));
            }
            same = 0;
            previous = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `"hello hello hello\\n"`, packed by bzip2 -9.
    const HELLO: [u8; 47] = [
        0x42, 0x5a, 0x68, 0x39, 0x31, 0x41, 0x59, 0x26, 0x53, 0x59, 0xe5, 0xb5, 0xf3, 0x09, 0x00,
        0x00, 0x04, 0x51, 0x00, 0x00, 0x10, 0x40, 0x00, 0x02, 0x44, 0xa0, 0x00, 0x21, 0xb5, 0x18,
        0x0c, 0x02, 0x90, 0x69, 0xc2, 0xa3, 0x0b, 0xb9, 0x22, 0x9c, 0x28, 0x48, 0x72, 0xda, 0xf9,
        0x84, 0x80,
    ];

    /// `40 × "a", 3 × "banana", "zzzzz"`, packed by bzip2 -9.
    const RUNS: [u8; 51] = [
        0x42, 0x5a, 0x68, 0x39, 0x31, 0x41, 0x59, 0x26, 0x53, 0x59, 0xd4, 0xa3, 0xd8, 0xe8, 0x00,
        0x00, 0x02, 0xd1, 0x80, 0x20, 0x00, 0x04, 0x00, 0x30, 0x01, 0x00, 0x10, 0x20, 0x00, 0x21,
        0x22, 0x1e, 0xa0, 0xc0, 0x1d, 0x0c, 0x41, 0x94, 0x78, 0x06, 0x5f, 0x17, 0x72, 0x45, 0x38,
        0x50, 0x90, 0xd4, 0xa3, 0xd8, 0xe8,
    ];

    #[test]
    fn a_short_text_comes_back() {
        assert!(bunzip(b"BZh9").is_err());
        assert!(bunzip(b"nope").is_err());
        assert_eq!(bunzip(&HELLO).unwrap(), b"hello hello hello\n");
        let runs = [&[b'a'; 40][..], b"bananabananabanana", b"zzzzz"].concat();
        assert_eq!(bunzip(&RUNS).unwrap(), runs);
    }
}
