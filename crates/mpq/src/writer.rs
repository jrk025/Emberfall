//! Writes small archives the way Diablo writes its saved games: everything
//! has a fixed place, and the game refuses archives that are laid out in
//! another way (see "Writing" in `docs/mechanics/mpq.md`).

use crate::crypto::{HashKind, encrypt_bytes, hash_name};
use crate::tables::{BlockFlags, HEADER_SIZE, MAGIC, SLOT_EMPTY};

/// Entries in both tables.
const ENTRIES: usize = 2048;
const ENTRY_SIZE: usize = 16;
/// Where the tables are. Between them and the header are 72 empty bytes.
const BLOCK_TABLE: usize = 104;
const HASH_TABLE: usize = BLOCK_TABLE + ENTRIES * ENTRY_SIZE;
/// Where the first file begins.
const FILES: usize = HASH_TABLE + ENTRIES * ENTRY_SIZE;
/// Sectors are 512 bytes, doubled this many times.
const SECTOR_SHIFT: u16 = 3;
const SECTOR: usize = 512 << SECTOR_SHIFT;

/// Builds an archive with `files` (name and content), laid out like Diablo's
/// saved games. The files are marked as compressed but stored as they are,
/// which the format allows.
///
/// # Panics
///
/// With more files than the tables have room for.
pub fn write_archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    assert!(files.len() < ENTRIES, "too many files for one archive");
    let mut archive = vec![0; FILES];
    let mut hash_table = vec![0xFF; ENTRIES * ENTRY_SIZE];
    let mut block_table = vec![0; ENTRIES * ENTRY_SIZE];
    for (number, (name, content)) in files.iter().enumerate() {
        let position = archive.len();
        let sectors = content.len().div_ceil(SECTOR);
        let offsets = 4 * (sectors + 1);
        for sector in 0..=sectors {
            let end = offsets + (sector * SECTOR).min(content.len());
            archive.extend((end as u32).to_le_bytes());
        }
        archive.extend_from_slice(content);

        let block = [
            position as u32,
            (offsets + content.len()) as u32,
            content.len() as u32,
            BlockFlags::EXISTS | BlockFlags::IMPLODE,
        ];
        put(&mut block_table, number * ENTRY_SIZE, &block);

        let is_free = |slot: &usize| {
            let block = slot * ENTRY_SIZE + 12;
            hash_table[block..block + 4] == SLOT_EMPTY.to_le_bytes()
        };
        let first = hash_name(name, HashKind::TablePosition) as usize;
        let slot = (first..first + ENTRIES).map(|slot| slot % ENTRIES);
        let slot = slot.into_iter().find(is_free).expect("there is room");
        let entry = [
            hash_name(name, HashKind::CheckA),
            hash_name(name, HashKind::CheckB),
            0, // any language, any platform
            number as u32,
        ];
        put(&mut hash_table, slot * ENTRY_SIZE, &entry);
    }

    let header = [
        u32::from_le_bytes(MAGIC),
        HEADER_SIZE as u32,
        archive.len() as u32,
        u32::from(SECTOR_SHIFT) << 16, // after the version, which is 0
        HASH_TABLE as u32,
        BLOCK_TABLE as u32,
        ENTRIES as u32,
        ENTRIES as u32,
    ];
    put(&mut archive, 0, &header);
    for (table, at, name) in [
        (&mut block_table, BLOCK_TABLE, "(block table)"),
        (&mut hash_table, HASH_TABLE, "(hash table)"),
    ] {
        encrypt_bytes(table, hash_name(name, HashKind::FileKey));
        archive[at..at + table.len()].copy_from_slice(table);
    }
    archive
}

/// Writes `numbers` into `bytes` from `at` on, low byte first.
fn put(bytes: &mut [u8], at: usize, numbers: &[u32]) {
    let places = bytes[at..].as_chunks_mut::<4>().0;
    for (place, number) in places.iter_mut().zip(numbers) {
        *place = number.to_le_bytes();
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::Archive;

    #[test]
    fn what_is_written_can_be_read() {
        let long: Vec<u8> = (0..10_000u32).map(|i| ((i * i) >> 3) as u8).collect();
        let files: [(&str, &[u8]); 3] = [("hero", b"somebody"), ("game", &long), ("empty", b"")];
        let bytes = write_archive(&files);
        assert_eq!(bytes.len(), 65_640 + (8 + 8) + (16 + 10_000) + 4);
        let mut archive = Archive::from_reader(Cursor::new(bytes)).unwrap();
        assert_eq!(archive.file_count(), 3);
        for (name, content) in files {
            assert_eq!(archive.read_file(name).unwrap(), content, "{name}");
        }
        assert!(!archive.contains("levels"));
        let header = archive.header();
        assert_eq!(
            (header.block_table_offset, header.hash_table_offset),
            (104, 32_872)
        );
    }
}
