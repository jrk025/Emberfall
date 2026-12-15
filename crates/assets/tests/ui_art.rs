//! Checks that the UI art in `DIABDAT.MPQ` has the sizes the UI layout
//! expects (see `docs/mechanics/ui.md`). Skipped when the archive is missing.

use std::path::Path;

use d1_assets::Assets;

fn open() -> Option<Assets> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let assets = Assets::open(&dir).ok();
    if assets.is_none() {
        eprintln!("skipping: assets/DIABDAT.MPQ not found");
    }
    assets
}

/// Sprite files: name, frame count, frame width and height.
const SPRITES: &[(&str, usize, u32, u32)] = &[
    ("ctrlpan\\panel8.cel", 1, 640, 144),
    ("ctrlpan\\p8bulbs.cel", 2, 88, 88),
    ("ctrlpan\\panel8bu.cel", 9, 71, 19),
    ("ctrlpan\\spelicon.cel", 51, 56, 56),
    ("ctrlpan\\smaltext.cel", 67, 13, 11),
    ("ctrlpan\\golddrop.cel", 1, 261, 136),
    ("data\\char.cel", 1, 320, 352),
    ("data\\charbut.cel", 9, 95, 22),
    ("data\\inv\\inv.cel", 1, 320, 352),
    ("data\\inv\\inv_rog.cel", 1, 320, 352),
    ("data\\inv\\inv_sor.cel", 1, 320, 352),
    ("data\\spellbk.cel", 1, 320, 352),
    ("data\\spellbkb.cel", 5, 76, 29),
    ("data\\spelli2.cel", 43, 37, 38),
    ("data\\quest.cel", 1, 320, 352),
    ("data\\textbox.cel", 1, 591, 303),
    ("data\\textbox2.cel", 1, 271, 303),
    ("data\\textslid.cel", 14, 12, 12),
    ("data\\medtexts.cel", 55, 22, 22),
    ("data\\bigtgold.cel", 55, 46, 45),
    ("data\\pentspin.cel", 8, 48, 48),
    ("data\\pentspn2.cel", 8, 12, 12),
    ("data\\optbar.cel", 1, 287, 32),
    ("data\\option.cel", 1, 27, 28),
    ("items\\duricons.cel", 16, 32, 32),
];

/// PCX pictures: name, width and height.
const PICTURES: &[(&str, u32, u32)] = &[
    ("ui_art\\title.pcx", 640, 480),
    ("ui_art\\mainmenu.pcx", 640, 480),
    ("ui_art\\selhero.pcx", 640, 480),
    ("ui_art\\logo.pcx", 550, 216 * 15),
    ("ui_art\\smlogo.pcx", 390, 154 * 15),
    ("ui_art\\heros.pcx", 180, 76 * 4),
    ("ui_art\\focus.pcx", 30, 30 * 8),
    ("ui_art\\focus16.pcx", 20, 20 * 8),
    ("ui_art\\focus42.pcx", 42, 42 * 8),
];

#[test]
fn panels_and_fonts_have_the_documented_sizes() {
    let Some(mut assets) = open() else { return };
    for &(name, frames, width, height) in SPRITES {
        let sprite = assets
            .animation(name, None)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let group = &sprite.groups[0];
        assert_eq!(group.len(), frames, "{name} frames");
        let first = &group[0];
        assert_eq!((first.width, first.height), (width, height), "{name} size");
    }
    for &(name, width, height) in PICTURES {
        let pcx = assets.pcx(name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(
            (pcx.image.width, pcx.image.height),
            (width, height),
            "{name}"
        );
    }
}

/// Each has its colors in a `.pal` beside it.
#[test]
fn loading_pictures_fill_the_view() {
    let Some(mut assets) = open() else { return };
    for name in [
        "cutstart", "cuttt", "cutl1d", "cut2", "cut3", "cut4", "cutgate", "cutportl", "cutportr",
    ] {
        let picture = assets.animation(&format!("gendata\\{name}.cel"), Some(640));
        let picture = picture.unwrap_or_else(|e| panic!("{name}: {e}"));
        let picture = &picture.groups[0][0];
        assert_eq!((picture.width, picture.height), (640, 480), "{name}");
        let colors = assets.palette(&format!("gendata\\{name}.pal"));
        assert!(colors.is_ok(), "{name}");
    }
    let credits = assets.pcx("ui_art\\credits.pcx").unwrap();
    assert_eq!((credits.image.width, credits.image.height), (640, 480));
}

#[test]
fn menu_fonts_hold_256_letters_with_a_width_each() {
    let Some(mut assets) = open() else { return };
    for (size, cell) in [(16, 16), (24, 26), (30, 31), (42, 42)] {
        let table = assets.read(&format!("ui_art\\font{size}.bin")).unwrap();
        assert_eq!(table.len(), 2 + 256, "font{size}.bin");
        assert_eq!(table[1], cell, "font{size} line height");
        let picture = assets.pcx(&format!("ui_art\\font{size}g.pcx")).unwrap();
        assert_eq!(picture.image.height, cell as u32 * 256, "font{size}g.pcx");
    }
}
