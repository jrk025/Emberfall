//! Opening an archive, finding files by name and reading their contents
//! (see `docs/mechanics/mpq.md`, sections 6 and 7).

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use crate::crypto::{HashKind, decrypt_bytes, file_key, hash_name};
use crate::error::{MpqError, Result};
use crate::explode::explode;
use crate::tables::{
    BlockEntry, BlockFlags, HEADER_SIZE, HashEntry, Header, SLOT_DELETED, SLOT_EMPTY, read_u32,
};

/// Headers may only start at multiples of this many bytes.
const HEADER_ALIGNMENT: u64 = 512;

/// Where a file lives in the archive, as found by [`Archive::find`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileInfo {
    /// Index of the file's hash table slot.
    pub hash_index: usize,
    /// Index of the file's block table entry.
    pub block_index: usize,
    /// The block table entry: position, sizes and flags.
    pub block: BlockEntry,
}

/// An open MPQ archive.
///
/// `R` is where the archive's bytes come from: normally a file (see
/// [`Archive::open`]), but any `Read + Seek` works, for example an in-memory
/// `Cursor<Vec<u8>>` in tests.
pub struct Archive<R> {
    reader: R,
    /// Position of the header in the underlying data; all offsets are relative to it.
    start: u64,
    header: Header,
    hash_table: Vec<HashEntry>,
    block_table: Vec<BlockEntry>,
}

impl Archive<BufReader<File>> {
    /// Opens the MPQ archive at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let file = File::open(path)?;
        Archive::from_reader(BufReader::new(file))
    }
}

impl<R: Read + Seek> Archive<R> {
    /// Reads the header and both tables from `reader`.
    pub fn from_reader(mut reader: R) -> Result<Self> {
        let (start, header) = find_header(&mut reader)?;

        let hash_bytes = read_table(
            &mut reader,
            start + header.hash_table_offset as u64,
            header.hash_table_entries,
            "(hash table)",
        )?;
        let hash_table = hash_bytes
            .as_chunks::<16>()
            .0
            .iter()
            .map(HashEntry::parse)
            .collect();

        let block_bytes = read_table(
            &mut reader,
            start + header.block_table_offset as u64,
            header.block_table_entries,
            "(block table)",
        )?;
        let block_table = block_bytes
            .as_chunks::<16>()
            .0
            .iter()
            .map(BlockEntry::parse)
            .collect();

        Ok(Archive {
            reader,
            start,
            header,
            hash_table,
            block_table,
        })
    }

    /// The archive header.
    pub fn header(&self) -> &Header {
        &self.header
    }

    /// All hash table slots, including empty ones.
    pub fn hash_table(&self) -> &[HashEntry] {
        &self.hash_table
    }

    /// All block table entries.
    pub fn block_table(&self) -> &[BlockEntry] {
        &self.block_table
    }

    /// Number of files stored in the archive (used hash table slots).
    ///
    /// Diablo's archive has no list of names, so this is the only way to know
    /// how many files there are.
    pub fn file_count(&self) -> usize {
        self.hash_table
            .iter()
            .filter(|e| e.block_index != SLOT_EMPTY && e.block_index != SLOT_DELETED)
            .count()
    }

    /// Looks up a file by name. Returns `None` if it isn't in the archive.
    pub fn find(&self, name: &str) -> Option<FileInfo> {
        let size = self.hash_table.len();
        let check_a = hash_name(name, HashKind::CheckA);
        let check_b = hash_name(name, HashKind::CheckB);
        let first = hash_name(name, HashKind::TablePosition) as usize & (size - 1);

        // Walk the table from `first`, wrapping around, until a never-used slot.
        for step in 0..size {
            let hash_index = (first + step) & (size - 1);
            let entry = &self.hash_table[hash_index];
            if entry.block_index == SLOT_EMPTY {
                return None;
            }
            if entry.block_index != SLOT_DELETED
                && entry.check_a == check_a
                && entry.check_b == check_b
            {
                let block_index = entry.block_index as usize;
                let block = *self.block_table.get(block_index)?;
                return Some(FileInfo {
                    hash_index,
                    block_index,
                    block,
                });
            }
        }
        None
    }

    /// Returns true if the archive contains a file with this name.
    pub fn contains(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    /// Reads, decrypts and decompresses a whole file.
    pub fn read_file(&mut self, name: &str) -> Result<Vec<u8>> {
        let info = self
            .find(name)
            .ok_or_else(|| MpqError::FileNotFound(name.to_string()))?;
        let block = info.block;
        let flags = block.flags;

        if !flags.has(BlockFlags::EXISTS) {
            return Err(MpqError::FileNotFound(name.to_string()));
        }
        if flags.has(BlockFlags::SINGLE_UNIT) {
            return Err(MpqError::Unsupported(format!(
                "{name}: single-unit files (not used by Diablo 1)"
            )));
        }
        if block.file_size == 0 {
            return Ok(Vec::new());
        }

        let key = flags.has(BlockFlags::ENCRYPTED).then(|| {
            let fix = flags
                .has(BlockFlags::FIX_KEY)
                .then_some((block.position, block.file_size));
            file_key(name, fix)
        });

        // Read all stored bytes of the file at once.
        let mut stored = vec![0u8; block.stored_size as usize];
        self.reader
            .seek(SeekFrom::Start(self.start + block.position as u64))?;
        self.reader.read_exact(&mut stored)?;

        let sector_size = self.header.sector_size as usize;
        let file_size = block.file_size as usize;
        let sector_count = file_size.div_ceil(sector_size);
        let offsets = sector_offsets(&stored, sector_count, sector_size, flags, key, name)?;

        let mut output = Vec::with_capacity(file_size);
        for sector in 0..sector_count {
            let expected = sector_size.min(file_size - sector * sector_size);
            let mut data = stored[offsets[sector]..offsets[sector + 1]].to_vec();
            if let Some(key) = key {
                decrypt_bytes(&mut data, key.wrapping_add(sector as u32));
            }
            // A sector is only stored compressed if that made it smaller.
            if flags.is_compressed() && data.len() < expected {
                data = decompress_sector(&data, expected, flags, name)?;
            }
            // The end of Hellfire's gendata\logo.smk is padded.
            data.truncate(expected);
            if data.len() != expected {
                return Err(MpqError::Corrupt(format!(
                    "{name}: sector {sector} is {} bytes, expected {expected}",
                    data.len()
                )));
            }
            output.extend_from_slice(&data);
        }
        Ok(output)
    }
}

/// Finds the MPQ header: at the start of the data or at any multiple of 512.
fn find_header<R: Read + Seek>(reader: &mut R) -> Result<(u64, Header)> {
    let length = reader.seek(SeekFrom::End(0))?;
    let mut position = 0;
    while position + HEADER_SIZE as u64 <= length {
        reader.seek(SeekFrom::Start(position))?;
        let mut bytes = [0u8; HEADER_SIZE];
        reader.read_exact(&mut bytes)?;
        match Header::parse(&bytes) {
            Ok(header) => return Ok((position, header)),
            Err(MpqError::NotAnArchive) => position += HEADER_ALIGNMENT,
            Err(other) => return Err(other),
        }
    }
    Err(MpqError::NotAnArchive)
}

/// Reads and decrypts one of the two tables (16 bytes per entry).
fn read_table<R: Read + Seek>(
    reader: &mut R,
    position: u64,
    entries: u32,
    key_name: &str,
) -> Result<Vec<u8>> {
    let mut bytes = vec![0u8; entries as usize * 16];
    reader.seek(SeekFrom::Start(position))?;
    reader.read_exact(&mut bytes)?;
    decrypt_bytes(&mut bytes, hash_name(key_name, HashKind::FileKey));
    Ok(bytes)
}

/// Works out where each sector starts and ends inside the stored bytes.
/// Returns `sector_count + 1` offsets.
fn sector_offsets(
    stored: &[u8],
    sector_count: usize,
    sector_size: usize,
    flags: BlockFlags,
    key: Option<u32>,
    name: &str,
) -> Result<Vec<usize>> {
    if !flags.is_compressed() {
        // Plain sectors one after another; the last one may be short.
        let mut offsets: Vec<usize> = (0..sector_count).map(|i| i * sector_size).collect();
        offsets.push(stored.len());
        return Ok(offsets);
    }

    // Compressed files start with a table of sector offsets.
    let table_len = (sector_count + 1) * 4;
    if stored.len() < table_len {
        return Err(MpqError::Corrupt(format!(
            "{name}: too small for its sector offset table"
        )));
    }
    let mut table = stored[..table_len].to_vec();
    if let Some(key) = key {
        decrypt_bytes(&mut table, key.wrapping_sub(1));
    }
    let offsets: Vec<usize> = (0..=sector_count)
        .map(|i| read_u32(&table, i * 4) as usize)
        .collect();

    let in_order = offsets.windows(2).all(|pair| pair[0] <= pair[1]);
    if !in_order || offsets[0] < table_len || offsets[sector_count] > stored.len() {
        return Err(MpqError::Corrupt(format!(
            "{name}: invalid sector offset table (wrong name or encryption key?)"
        )));
    }
    Ok(offsets)
}

/// Decompresses one sector into exactly `expected` bytes.
fn decompress_sector(
    data: &[u8],
    expected: usize,
    flags: BlockFlags,
    name: &str,
) -> Result<Vec<u8>> {
    if flags.has(BlockFlags::IMPLODE) {
        return explode(data, expected);
    }
    // "Compress" flag: the first byte says which method was used.
    match data.first() {
        Some(0x08) => explode(&data[1..], expected),
        // bzip2, in DevilutionX's own archive.
        Some(0x10) => {
            let out = crate::bunzip::bunzip(&data[1..])?;
            if out.len() != expected {
                return Err(MpqError::Corrupt(format!(
                    "{name}: a sector unpacks to {} bytes, not {expected}",
                    out.len()
                )));
            }
            Ok(out)
        }
        Some(method) => Err(MpqError::Unsupported(format!(
            "{name}: compression method 0x{method:02X} (only PKWARE DCL and bzip2 are implemented)"
        ))),
        None => Err(MpqError::Corrupt(format!(
            "{name}: empty compressed sector"
        ))),
    }
}
