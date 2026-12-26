//! Golden tests against the real `DIABDAT.MPQ`.
//!
//! The archive is never committed, so these tests are skipped (with a
//! message) when `assets/DIABDAT.MPQ` is missing, for example on CI. The expected
//! CRC-32 values come from another tool (gzip), not from our own code.

use std::path::{Path, PathBuf};

use d1_mpq::Archive;
use d1_mpq::tables::BlockFlags;

/// Finds `assets/DIABDAT.MPQ` (any capitalization) from the workspace root.
fn diabdat_path() -> Option<PathBuf> {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    std::fs::read_dir(assets)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case("DIABDAT.MPQ"))
        })
}

/// Opens the archive, or returns `None` (and says so) if it isn't there.
fn open_diabdat() -> Option<Archive<std::io::BufReader<std::fs::File>>> {
    match diabdat_path() {
        Some(path) => Some(Archive::open(path).expect("DIABDAT.MPQ should open")),
        None => {
            eprintln!("skipping: assets/DIABDAT.MPQ not found");
            None
        }
    }
}

/// Standard CRC-32 (the one used by zip and gzip).
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[test]
fn header_matches_diablo_1() {
    let Some(archive) = open_diabdat() else {
        return;
    };
    let header = archive.header();
    assert_eq!(header.format_version, 0);
    assert_eq!(header.sector_size, 4096);
    assert_eq!(header.hash_table_entries, 4096);
    assert_eq!(header.block_table_entries, 2911);
    assert_eq!(archive.file_count(), 2910);
}

#[test]
fn golden_files_have_known_contents() {
    let Some(mut archive) = open_diabdat() else {
        return;
    };
    // One file of each storage kind Diablo uses.
    let golden = [
        // imploded + encrypted (small, one sector)
        ("levels\\towndata\\town.pal", 768, 0x0CBE_0B67),
        // imploded + encrypted (many sectors)
        ("levels\\towndata\\town.cel", 2_176_004, 0xA211_D01B),
        // encrypted, not compressed
        ("sfx\\misc\\acids1.wav", 10_476, 0x5DBA_B08D),
        // stored as-is
        ("gendata\\logo.smk", 1_465_576, 0xDCDD_3FBA),
    ];
    for (name, size, crc) in golden {
        let data = archive.read_file(name).unwrap();
        assert_eq!(data.len(), size, "{name}: size");
        assert_eq!(crc32(&data), crc, "{name}: CRC-32");
    }
}

#[test]
fn every_listed_file_reads_completely() {
    let Some(mut archive) = open_diabdat() else {
        return;
    };
    let listfile = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/listfiles/diabdat.txt");
    let names = std::fs::read_to_string(listfile).unwrap();
    let names: Vec<&str> = names
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    assert!(names.len() >= 2543, "listfile shrank to {}", names.len());

    for name in names {
        let info = archive
            .find(name)
            .unwrap_or_else(|| panic!("{name} is in the listfile but not in the archive"));
        let data = archive
            .read_file(name)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(data.len(), info.block.file_size as usize, "{name}");
        if name.ends_with(".wav") {
            assert_eq!(&data[0..4], b"RIFF", "{name}: not a RIFF file");
        }
    }
}

#[test]
fn storage_methods_are_the_ones_we_support() {
    let Some(archive) = open_diabdat() else {
        return;
    };
    for block in archive.block_table() {
        if block.flags.has(BlockFlags::EXISTS) {
            assert!(!block.flags.has(BlockFlags::SINGLE_UNIT));
            assert!(!block.flags.has(BlockFlags::COMPRESS));
        }
    }
}

#[test]
fn missing_files_are_reported() {
    let Some(mut archive) = open_diabdat() else {
        return;
    };
    assert!(!archive.contains("this\\file\\does\\not\\exist.cel"));
    assert!(matches!(
        archive.read_file("nope.wav"),
        Err(d1_mpq::MpqError::FileNotFound(_))
    ));
}

#[test]
fn a_padded_last_sector_is_cut_to_the_files_size() {
    let hellfire = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/hellfire/hellfire.mpq");
    if !hellfire.exists() {
        eprintln!("skipped: no hellfire.mpq");
        return;
    }
    let mut archive = Archive::open(hellfire).unwrap();
    let size = archive.find("gendata\\logo.smk").unwrap().block.file_size;
    let logo = archive.read_file("gendata\\logo.smk").unwrap();
    assert_eq!(logo.len(), size as usize);
}
