//! Golden tests for the level formats (CEL tiles, MIN, TIL, SOL, DUN) on the
//! real `DIABDAT.MPQ`. Skipped when it's missing (for example on CI).
//!
//! The checks only pass if we read the formats right: every graphic a MIN
//! entry points at must exist, have one shape only, have the size that
//! shape needs, and decode completely.

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use d1_formats::{Dun, LevelCel, MegaTiles, Pillars, TileType, parse_sol};
use d1_mpq::Archive;

fn open_diabdat() -> Option<Archive<BufReader<File>>> {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let path = std::fs::read_dir(assets)
        .ok()?
        .flatten()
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

/// (folder, file stem, MIN entries per pillar) for the town and 4 dungeons.
const LEVEL_SETS: [(&str, &str, usize); 5] = [
    ("levels\\towndata", "town", 16),
    ("levels\\l1data", "l1", 10),
    ("levels\\l2data", "l2", 10),
    ("levels\\l3data", "l3", 10),
    ("levels\\l4data", "l4", 16),
];

#[test]
fn every_pillar_graphic_exists_and_decodes() {
    let Some(mut archive) = open_diabdat() else {
        return;
    };
    for (folder, stem, per_pillar) in LEVEL_SETS {
        let mut read = |ext: &str| {
            archive
                .read_file(&format!("{folder}\\{stem}.{ext}"))
                .unwrap()
        };
        let cel = LevelCel::parse(&read("cel")).unwrap();
        let pillars = Pillars::parse(&read("min"), per_pillar).unwrap();
        let til = MegaTiles::parse(&read("til")).unwrap();
        let sol = parse_sol(&read("sol"));

        assert_eq!(sol.len(), pillars.len(), "{stem}: one SOL byte per pillar");
        for tile in &til.tiles {
            for &pillar in tile {
                assert!(
                    (pillar as usize) < pillars.len(),
                    "{stem}: TIL points past the MIN"
                );
            }
        }

        let mut kinds: HashMap<usize, TileType> = HashMap::new();
        for entry in pillars.entries() {
            let Some(frame) = entry.frame() else { continue };
            let kind = entry
                .tile_type()
                .unwrap_or_else(|| panic!("{stem}: bad type in {entry:?}"));
            assert!(
                frame <= cel.frame_count(),
                "{stem}: frame {frame} out of range"
            );
            if let Some(&earlier) = kinds.get(&frame) {
                assert_eq!(earlier, kind, "{stem}: frame {frame} used with two shapes");
            }
            kinds.insert(frame, kind);
        }
        for (&frame, &kind) in &kinds {
            let data = cel.frame_data(frame).unwrap();
            if let Some(size) = kind.fixed_size() {
                assert_eq!(data.len(), size, "{stem}: frame {frame} ({kind:?})");
            }
            cel.decode(frame, kind)
                .unwrap_or_else(|e| panic!("{stem}: frame {frame} ({kind:?}): {e}"));
        }
        eprintln!(
            "{stem}: {} graphics ({} used), {} pillars, {} tiles",
            cel.frame_count(),
            kinds.len(),
            pillars.len(),
            til.tiles.len()
        );
        assert!(kinds.len() > 100);
    }
}

#[test]
fn town_sectors_fit_the_town() {
    let Some(mut archive) = open_diabdat() else {
        return;
    };
    let til = MegaTiles::parse(&archive.read_file("levels\\towndata\\town.til").unwrap()).unwrap();
    // Each sector, placed at its pillar position, must stay inside 96×96.
    for (name, at) in [
        ("sector1s", (46, 46)),
        ("sector2s", (46, 0)),
        ("sector3s", (0, 46)),
        ("sector4s", (0, 0)),
    ] {
        let dun = Dun::parse(
            &archive
                .read_file(&format!("levels\\towndata\\{name}.dun"))
                .unwrap(),
        )
        .unwrap();
        assert!(
            at.0 + dun.width * 2 <= 96 && at.1 + dun.height * 2 <= 96,
            "{name} too big"
        );
        assert!(dun.tiles.iter().all(|&t| usize::from(t) <= til.tiles.len()));
        eprintln!(
            "{name}: {}x{} tiles, {} layers",
            dun.width,
            dun.height,
            dun.layers.len()
        );
    }
}
