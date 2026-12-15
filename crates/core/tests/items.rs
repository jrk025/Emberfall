//! Checks `data/items.ron` against the game data: the item pictures file
//! has a frame for every picture the table knows, and every floor
//! animation exists with at least the frames the table plays. Skipped when
//! `assets/DIABDAT.MPQ` isn't there.

use std::path::Path;

use d1_assets::Assets;
use d1_core::item_data::{
    CURSOR_FRAMES_BEFORE_ITEMS, DIABLO_PICTURES, DROP_ANIMATION_WIDTH, item_tables,
};
use d1_formats::{SpriteKind, SpriteSheet};

fn open() -> Option<Assets> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let assets = Assets::open(&dir).ok();
    if assets.is_none() {
        eprintln!("skipping: assets/DIABDAT.MPQ not found");
    }
    assets
}

#[test]
fn item_pictures_exist() {
    let Some(mut assets) = open() else { return };
    let bytes = assets.read("data\\inv\\objcurs.cel").unwrap();
    let sheet = SpriteSheet::parse(&bytes, SpriteKind::Cel).unwrap();
    assert_eq!(sheet.group_count(), 1);
    assert_eq!(
        sheet.frame_count(0),
        CURSOR_FRAMES_BEFORE_ITEMS + DIABLO_PICTURES
    );
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let Ok(mut assets) = Assets::open_hellfire(&dir) else {
        return;
    };
    let bytes = assets.read("data\\inv\\objcurs2.cel").unwrap();
    let sheet = SpriteSheet::parse(&bytes, SpriteKind::Cel).unwrap();
    let more = item_tables().graphics.len() - DIABLO_PICTURES;
    assert_eq!(sheet.frame_count(0), more);
}

#[test]
fn floor_animations_match_the_table() {
    let Some(mut assets) = open() else { return };
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut hellfire = Assets::open_hellfire(&dir).ok();
    for anim in &item_tables().drop_animations {
        let assets = match &mut hellfire {
            Some(hellfire) => hellfire,
            None if anim.hellfire => continue,
            None => &mut assets,
        };
        let file = anim.path();
        let animation = assets
            .animation(&file, Some(DROP_ANIMATION_WIDTH))
            .unwrap_or_else(|e| panic!("{file}: {e}"));
        assert_eq!(animation.groups.len(), 1, "{file}");
        let frames = animation.groups[0].len() as u32;
        assert!(frames >= anim.frames, "{file}: {frames} frames");
    }
}
