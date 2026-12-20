//! Golden tests: decode real sprites from `DIABDAT.MPQ`.
//!
//! Skipped when `assets/DIABDAT.MPQ` is missing, for example on CI. The expected
//! widths and frame counts come from Diablo's monster and missile tables,
//! not from our own code.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use d1_formats::{Palette, Pcx, SpriteKind, SpriteSheet, Translation};
use d1_mpq::Archive;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn open_diabdat() -> Option<Archive<BufReader<File>>> {
    let path = std::fs::read_dir(root().join("assets"))
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("DIABDAT.MPQ"))
        });
    match path {
        Some(path) => Some(Archive::open(path).unwrap()),
        None => {
            eprintln!("skipping: assets/DIABDAT.MPQ not found");
            None
        }
    }
}

fn sheet(archive: &mut Archive<BufReader<File>>, name: &str) -> SpriteSheet {
    let data = archive.read_file(name).unwrap();
    SpriteSheet::parse(&data, SpriteKind::from_file_name(name)).unwrap()
}

/// Asserts a sprite file has `groups` groups of `frames` frames of width `width`.
fn assert_sprite(
    archive: &mut Archive<BufReader<File>>,
    name: &str,
    groups: usize,
    frames: usize,
    width: u32,
) {
    let sheet = sheet(archive, name);
    assert_eq!(sheet.group_count(), groups, "{name}: groups");
    for g in 0..groups {
        assert_eq!(sheet.frame_count(g), frames, "{name}: frames in group {g}");
        assert_eq!(sheet.infer_group_width(g), Some(width), "{name}: width");
        for f in 0..frames {
            sheet.decode_frame(g, f, width).unwrap();
        }
    }
}

#[test]
fn monster_and_missile_sprites_match_diablos_tables() {
    let Some(mut archive) = open_diabdat() else {
        return;
    };
    // Zombie: width 128; stand/walk/attack/hit/death = 11/24/12/6/16 frames.
    for (anim, frames) in [('n', 11), ('w', 24), ('a', 12), ('h', 6), ('d', 16)] {
        let name = format!("monsters\\zombie\\zombie{anim}.cl2");
        assert_sprite(&mut archive, &name, 8, frames, 128);
    }
    // Fireball: one file per direction (16), 14 frames each, width 96.
    for direction in 1..=16 {
        let name = format!("missiles\\fireba{direction}.cl2");
        assert_sprite(&mut archive, &name, 1, 14, 96);
    }
    // The town's cow: an 8-direction CEL, 12 frames, width 128.
    assert_sprite(&mut archive, "towners\\animals\\cow.cel", 8, 12, 128);
}

#[test]
fn frames_of_different_widths_are_inferred_per_frame() {
    let Some(mut archive) = open_diabdat() else {
        return;
    };
    // Item cursors: 179 frames of different sizes (for example 1x1 to 2x3 inventory cells).
    let sheet = sheet(&mut archive, "data\\inv\\objcurs.cel");
    assert_eq!(sheet.frame_count(0), 179);
    let mut widths: Vec<u32> = (0..179)
        .map(|f| sheet.infer_frame_width(0, f).unwrap())
        .collect();
    widths.sort_unstable();
    widths.dedup();
    assert!(widths.len() > 1, "expected several widths, got {widths:?}");
    // Inventory cells are 28 pixels; item cursors are 1 or 2 cells wide.
    assert!(widths.contains(&28) && widths.contains(&56), "{widths:?}");
}

#[test]
fn menu_image_and_palettes() {
    let Some(mut archive) = open_diabdat() else {
        return;
    };
    let pcx = Pcx::parse(&archive.read_file("ui_art\\title.pcx").unwrap()).unwrap();
    assert_eq!((pcx.image.width, pcx.image.height), (640, 480));
    assert!(pcx.palette.is_some());

    let town = Palette::parse(&archive.read_file("levels\\towndata\\town.pal").unwrap()).unwrap();
    assert_eq!(town.colors[0], [0, 0, 0], "index 0 is black");

    let trn = archive.read_file("monsters\\zombie\\bluered.trn").unwrap();
    assert_eq!(Translation::parse(&trn).unwrap().map.len(), 256);
}

#[test]
fn every_sprite_and_pcx_decodes() {
    let Some(mut archive) = open_diabdat() else {
        return;
    };
    let listfile = std::fs::read_to_string(root().join("data/listfiles/diabdat.txt")).unwrap();
    let mut decoded = 0;
    for name in listfile
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let lower = name.to_ascii_lowercase();
        // Level tiles use a different encoding.
        if lower.starts_with("levels\\") && lower.ends_with(".cel") {
            continue;
        }
        // Known quirk of the original data: an empty 96-byte placeholder for
        // an unused monster's walk animation.
        if lower == "monsters\\darkmage\\dmagew.cl2" {
            continue;
        }
        let data = archive.read_file(name).unwrap();
        if lower.ends_with(".pcx") {
            Pcx::parse(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        } else if lower.ends_with(".cel") || lower.ends_with(".cl2") {
            let sheet = SpriteSheet::parse(&data, SpriteKind::from_file_name(name))
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            for g in 0..sheet.group_count() {
                let group_width = sheet
                    .infer_group_width(g)
                    .unwrap_or_else(|| panic!("{name}: no width for group {g}"));
                for f in 0..sheet.frame_count(g) {
                    let width = sheet.infer_frame_width(g, f).unwrap_or(group_width);
                    sheet
                        .decode_frame(g, f, width)
                        .unwrap_or_else(|e| panic!("{name} group {g} frame {f}: {e}"));
                }
            }
        } else {
            continue;
        }
        decoded += 1;
    }
    assert!(decoded >= 1305, "only {decoded} images decoded");
}
