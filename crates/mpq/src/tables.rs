//! The archive header and the hash/block table entries
//! (see `docs/mechanics/mpq.md`, sections 1 and 5).

use crate::error::{MpqError, Result};

/// The four bytes every MPQ header starts with: `MPQ\x1A`.
pub const MAGIC: [u8; 4] = *b"MPQ\x1A";

/// Size of the (version 0) header in bytes.
pub const HEADER_SIZE: usize = 32;

/// Reads a little-endian `u32` at `offset`.
pub(crate) fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

/// Reads a little-endian `u16` at `offset`.
fn read_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

/// The archive header: where the tables are and how big sectors are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// Total archive size in bytes, as stored in the header.
    pub archive_size: u32,
    /// MPQ format version (Diablo 1: 0).
    pub format_version: u16,
    /// Size of one file sector in bytes (Diablo 1: 4096).
    pub sector_size: u32,
    /// Position of the hash table, relative to the archive start.
    pub hash_table_offset: u32,
    /// Position of the block table, relative to the archive start.
    pub block_table_offset: u32,
    /// Number of hash table entries (a power of two).
    pub hash_table_entries: u32,
    /// Number of block table entries.
    pub block_table_entries: u32,
}

impl Header {
    /// Parses a header from its 32 bytes.
    pub fn parse(bytes: &[u8; HEADER_SIZE]) -> Result<Header> {
        if bytes[0..4] != MAGIC {
            return Err(MpqError::NotAnArchive);
        }
        let format_version = read_u16(bytes, 12);
        if format_version != 0 {
            return Err(MpqError::Unsupported(format!(
                "format version {format_version} (only version 0 is supported)"
            )));
        }
        let sector_shift = read_u16(bytes, 14);
        if sector_shift > 16 {
            return Err(MpqError::Corrupt(format!(
                "sector size shift {sector_shift} is too large"
            )));
        }
        let header = Header {
            archive_size: read_u32(bytes, 8),
            format_version,
            sector_size: 512 << sector_shift,
            hash_table_offset: read_u32(bytes, 16),
            block_table_offset: read_u32(bytes, 20),
            hash_table_entries: read_u32(bytes, 24),
            block_table_entries: read_u32(bytes, 28),
        };
        if !header.hash_table_entries.is_power_of_two() {
            return Err(MpqError::Corrupt(format!(
                "hash table size {} is not a power of two",
                header.hash_table_entries
            )));
        }
        Ok(header)
    }
}

/// Block index value of a hash table slot that was never used.
pub const SLOT_EMPTY: u32 = 0xFFFF_FFFF;
/// Block index value of a hash table slot whose file was deleted.
pub const SLOT_DELETED: u32 = 0xFFFF_FFFE;

/// One entry of the hash table: identifies a file name and points to its block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HashEntry {
    /// `hash_name(name, CheckA)` of the file's name.
    pub check_a: u32,
    /// `hash_name(name, CheckB)` of the file's name.
    pub check_b: u32,
    /// Language of the file (0 = neutral).
    pub locale: u16,
    /// Platform (always 0).
    pub platform: u16,
    /// Index into the block table, or [`SLOT_EMPTY`] / [`SLOT_DELETED`].
    pub block_index: u32,
}

impl HashEntry {
    /// Parses one 16-byte entry (already decrypted).
    pub fn parse(bytes: &[u8; 16]) -> HashEntry {
        HashEntry {
            check_a: read_u32(bytes, 0),
            check_b: read_u32(bytes, 4),
            locale: read_u16(bytes, 8),
            platform: read_u16(bytes, 10),
            block_index: read_u32(bytes, 12),
        }
    }
}

/// Flag bits of a block table entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockFlags(pub u32);

impl BlockFlags {
    /// Sectors are compressed with PKWARE DCL implode.
    pub const IMPLODE: u32 = 0x0000_0100;
    /// Sectors start with a byte telling which compression(s) were used.
    pub const COMPRESS: u32 = 0x0000_0200;
    /// The file is encrypted.
    pub const ENCRYPTED: u32 = 0x0001_0000;
    /// The encryption key is adjusted by the file's position and size.
    pub const FIX_KEY: u32 = 0x0002_0000;
    /// The file is stored as a single unit instead of sectors.
    pub const SINGLE_UNIT: u32 = 0x0100_0000;
    /// Sector checksums are stored after the file data.
    pub const SECTOR_CRC: u32 = 0x0400_0000;
    /// The block contains a file.
    pub const EXISTS: u32 = 0x8000_0000;

    /// Returns true if all bits of `flag` are set.
    pub fn has(self, flag: u32) -> bool {
        self.0 & flag == flag
    }

    /// Returns true if the file's sectors may be compressed in any way.
    pub fn is_compressed(self) -> bool {
        self.0 & (Self::IMPLODE | Self::COMPRESS) != 0
    }
}

/// One entry of the block table: where a file's data is and how it's stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockEntry {
    /// Position of the file data, relative to the archive start.
    pub position: u32,
    /// Size of the stored (compressed) data in bytes.
    pub stored_size: u32,
    /// Size of the file after decompression in bytes.
    pub file_size: u32,
    /// How the file is stored.
    pub flags: BlockFlags,
}

impl BlockEntry {
    /// Parses one 16-byte entry (already decrypted).
    pub fn parse(bytes: &[u8; 16]) -> BlockEntry {
        BlockEntry {
            position: read_u32(bytes, 0),
            stored_size: read_u32(bytes, 4),
            file_size: read_u32(bytes, 8),
            flags: BlockFlags(read_u32(bytes, 12)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_header() -> [u8; HEADER_SIZE] {
        let mut h = [0u8; HEADER_SIZE];
        h[0..4].copy_from_slice(&MAGIC);
        h[4..8].copy_from_slice(&32u32.to_le_bytes());
        h[8..12].copy_from_slice(&1000u32.to_le_bytes());
        h[14..16].copy_from_slice(&3u16.to_le_bytes());
        h[16..20].copy_from_slice(&100u32.to_le_bytes());
        h[20..24].copy_from_slice(&200u32.to_le_bytes());
        h[24..28].copy_from_slice(&16u32.to_le_bytes());
        h[28..32].copy_from_slice(&5u32.to_le_bytes());
        h
    }

    #[test]
    fn parses_a_version_0_header() {
        let header = Header::parse(&sample_header()).unwrap();
        assert_eq!(header.sector_size, 4096);
        assert_eq!(header.hash_table_offset, 100);
        assert_eq!(header.block_table_offset, 200);
        assert_eq!(header.hash_table_entries, 16);
        assert_eq!(header.block_table_entries, 5);
    }

    #[test]
    fn rejects_wrong_magic_and_bad_table_size() {
        let mut bad = sample_header();
        bad[0] = b'X';
        assert!(matches!(Header::parse(&bad), Err(MpqError::NotAnArchive)));

        let mut bad = sample_header();
        bad[24..28].copy_from_slice(&15u32.to_le_bytes());
        assert!(matches!(Header::parse(&bad), Err(MpqError::Corrupt(_))));
    }
}
