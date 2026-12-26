//! Checks that every letter of the original fonts has a sensible width.
//! Skipped when the archive is missing (for example on CI).

use std::path::Path;

use d1_assets::Assets;
use d1_ui::FontSize;
use d1_ui::font::Metrics;
use d1_ui::menu_font::Widths;

#[test]
fn every_letter_of_the_original_fonts_has_a_sensible_width() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let Ok(mut assets) = Assets::open(&dir) else {
        eprintln!("skipping: assets/DIABDAT.MPQ not found");
        return;
    };
    // The widest letter (W) of each font.
    for (size, widest) in [
        (FontSize::Small, 13.0),
        (FontSize::Medium, 22.0),
        (FontSize::Big, 45.0),
    ] {
        let font = assets.animation(size.file(), None).unwrap();
        let letters = &font.groups[0];
        assert_eq!(letters.len(), size.order().chars().count());
        let metrics = Metrics::measure(size, letters);
        for c in size.order().chars() {
            let width = metrics.width(&c.to_string());
            assert!(
                width >= 1.0 && width <= widest,
                "{size:?} {c}: {width} wide"
            );
        }
        assert!(metrics.width("I") < metrics.width("W") / 2.0);
        // With a spinning pentagram on either side.
        assert!(metrics.width("RESTART IN TOWN") < 640.0 - 4.0 * 48.0);
        assert!(metrics.width("G") < metrics.width("W"));
    }
}

/// The longest texts of the menus' boxes fit into them.
#[test]
fn the_multi_player_menus_fit() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let Ok(mut assets) = Assets::open(&dir) else {
        eprintln!("skipping: assets/DIABDAT.MPQ not found");
        return;
    };
    let mut check = |size: u32, text: &str, room: f32| {
        let table = assets.read(&format!("ui_art\\font{size}.bin")).unwrap();
        let width = Widths::parse(&table).unwrap().width(text);
        println!("{size} {text}: {width} of {room}");
        assert!(width <= room, "{size} {text}: {width} of {room}");
    };
    check(30, "SINGLE PLAYER (CLASSIC)", 510.0 - 2.0 * 42.0);
    for title in ["HOST OR JOIN", "ENTER ADDRESS", "PLEASE WAIT"] {
        check(30, title, 350.0);
    }
    for title in ["NEW MULTI PLAYER HERO", "MULTI PLAYER HEROES"] {
        check(30, title, 590.0);
    }
    check(24, "HOST GAME", 320.0 - 2.0 * 30.0);
    check(24, "255.255.255.255|", 320.0 - 2.0 * 43.0);
    // A line of a message has at most 30 letters.
    check(16, "THE GAME CANNOT BE HOSTED. IS", 320.0);
    check(16, "THE HOST HAS ANOTHER VERSION", 320.0);
}
