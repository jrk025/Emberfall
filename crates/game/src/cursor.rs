//! The original mouse cursors: the hand, and the ones for choosing an item
//! (see `docs/mechanics/ui.md`).
//!
//! They are used as the system cursor, so they follow the mouse without lag.
//! An item in hand is drawn by the game instead (see [`crate::item_view`]),
//! and the cursor is hidden.

use std::collections::HashMap;

use d1_assets::Assets;
use d1_core::item_data::Oil;
use d1_core::shop::Place;
use d1_core::spell::Spell;
use d1_formats::{IndexedImage, Palette};
use winit::event_loop::ActiveEventLoop;
use winit::window::{CustomCursor, Window};

/// The cursors, followed by the item pictures.
const GAME_FILE: &str = "data\\inv\\objcurs.cel";
/// The cursors only use colors that are the same in every area.
const GAME_PALETTE: &str = "levels\\towndata\\town.pal";
const MENU_FILE: &str = "ui_art\\cursor.pcx";
/// The color that stands for "nothing here" in the menu cursor.
const MENU_BACKGROUND: u8 = 0;

/// What the mouse looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pointer {
    /// The hand of the game.
    Hand,
    /// Choose an item to identify.
    Identify,
    /// Choose an item to repair.
    Repair,
    /// Choose a staff to recharge.
    Recharge,
    /// Choose an item to put oil on.
    Oil,
    /// The hand of the menus.
    Menu,
}

/// What waits for the player to click one of their things.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choosing {
    /// A spell: Identify, repair or recharge.
    Spell(Spell),
    /// The oil that lies there.
    Oil(Oil, Place),
}

impl Pointer {
    const ALL: [Pointer; 6] = [
        Pointer::Hand,
        Pointer::Identify,
        Pointer::Repair,
        Pointer::Recharge,
        Pointer::Oil,
        Pointer::Menu,
    ];

    /// The pointer of a game in which `choosing` waits for an item.
    pub fn in_game(choosing: Option<Choosing>) -> Pointer {
        match choosing {
            Some(Choosing::Spell(Spell::Identify)) => Pointer::Identify,
            Some(Choosing::Spell(Spell::ItemRepair)) => Pointer::Repair,
            Some(Choosing::Spell(Spell::StaffRecharge)) => Pointer::Recharge,
            Some(Choosing::Oil(..)) => Pointer::Oil,
            _ => Pointer::Hand,
        }
    }

    /// Its picture in [`GAME_FILE`].
    pub fn picture(self) -> Option<usize> {
        match self {
            Pointer::Hand => Some(0),
            Pointer::Identify => Some(1),
            Pointer::Repair => Some(2),
            Pointer::Recharge => Some(3),
            Pointer::Oil => Some(5),
            Pointer::Menu => None,
        }
    }
}

/// A picture in red, green, blue and opacity.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ColorImage {
    width: u32,
    height: u32,
    pixels: Vec<[u8; 4]>,
}

impl ColorImage {
    fn new(image: &IndexedImage, palette: &Palette, see_through: Option<u8>) -> ColorImage {
        let color = |index: &Option<u8>| match *index {
            Some(index) if Some(index) != see_through => {
                let [r, g, b] = palette.colors[usize::from(index)];
                [r, g, b, 255]
            }
            _ => [0; 4],
        };
        ColorImage {
            width: image.width,
            height: image.height,
            pixels: image.pixels.iter().map(color).collect(),
        }
    }

    /// The picture `scale` times as big, in sharp blocks like the rest of
    /// the UI.
    fn scaled(&self, scale: f32) -> ColorImage {
        let size = |length: u32| ((length as f32 * scale).round() as u32).max(1);
        let (width, height) = (size(self.width), size(self.height));
        let from = |at: u32, new: u32, old: u32| ((2 * at + 1) * old / (2 * new)) as usize;
        let mut pixels = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            let row = from(y, height, self.height) * self.width as usize;
            pixels.extend((0..width).map(|x| self.pixels[row + from(x, width, self.width)]));
        }
        ColorImage {
            width,
            height,
            pixels,
        }
    }
}

/// The mouse cursors and which one is shown.
pub struct Cursors {
    /// In the order of [`Pointer::ALL`].
    pictures: Vec<ColorImage>,
    /// The ones handed to the system so far, by scale in percent.
    made: HashMap<(Pointer, u32), CustomCursor>,
    /// What was shown last (`None`: hidden).
    shown: Option<(Pointer, u32)>,
    visible: bool,
}

impl Cursors {
    /// Loads the cursor pictures.
    pub fn load(assets: &mut Assets) -> Result<Cursors, String> {
        Ok(Cursors {
            pictures: load_pictures(assets)?,
            made: HashMap::new(),
            shown: None,
            visible: true,
        })
    }

    /// Makes the mouse look like `pointer`, enlarged by `scale`. `None`
    /// hides it.
    pub fn show(
        &mut self,
        window: &Window,
        event_loop: &ActiveEventLoop,
        pointer: Option<Pointer>,
        scale: f32,
    ) {
        if pointer.is_some() != self.visible {
            self.visible = pointer.is_some();
            window.set_cursor_visible(self.visible);
        }
        let Some(pointer) = pointer else { return };
        let wanted = (pointer, (scale * 100.0).round().max(1.0) as u32);
        if self.shown == Some(wanted) {
            return;
        }
        self.shown = Some(wanted);
        if !self.made.contains_key(&wanted) {
            let picture = self.pictures[pointer as usize].scaled(wanted.1 as f32 / 100.0);
            let (width, height) = (picture.width as u16, picture.height as u16);
            // The tip of the hand, the top-left corner, is what points.
            match CustomCursor::from_rgba(picture.pixels.concat(), width, height, 0, 0) {
                Ok(source) => {
                    let cursor = event_loop.create_custom_cursor(source);
                    self.made.insert(wanted, cursor);
                }
                Err(e) => log::warn!("no {pointer:?} cursor: {e}"),
            }
        }
        if let Some(cursor) = self.made.get(&wanted) {
            window.set_cursor(cursor.clone());
        }
    }
}

fn load_pictures(assets: &mut Assets) -> Result<Vec<ColorImage>, String> {
    let game = assets
        .animation(GAME_FILE, None)
        .map_err(|e| e.to_string())?;
    let game_palette = assets.palette(GAME_PALETTE).map_err(|e| e.to_string())?;
    let menu = assets.pcx(MENU_FILE).map_err(|e| e.to_string())?;
    let menu_palette = menu
        .palette
        .as_ref()
        .ok_or_else(|| format!("{MENU_FILE} has no palette"))?;
    let pictures = Pointer::ALL.map(|pointer| match pointer.picture() {
        Some(picture) => ColorImage::new(&game.groups[0][picture], &game_palette, None),
        None => ColorImage::new(&menu.image, menu_palette, Some(MENU_BACKGROUND)),
    });
    Ok(pictures.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn a_spell_that_waits_for_an_item_changes_the_hand() {
        assert_eq!(Pointer::in_game(None), Pointer::Hand);
        let identify = Pointer::in_game(Some(Choosing::Spell(Spell::Identify)));
        assert_eq!(identify, Pointer::Identify);
        let repair = Pointer::in_game(Some(Choosing::Spell(Spell::ItemRepair)));
        assert_eq!(repair, Pointer::Repair);
        for (i, pointer) in Pointer::ALL.into_iter().enumerate() {
            assert_eq!(pointer as usize, i);
        }
    }

    #[test]
    fn cursors_are_enlarged_in_blocks() {
        let image = ColorImage {
            width: 2,
            height: 1,
            pixels: vec![[1; 4], [2; 4]],
        };
        let twice = image.scaled(2.0);
        assert_eq!((twice.width, twice.height), (4, 2));
        let row = [[1; 4], [1; 4], [2; 4], [2; 4]];
        assert_eq!(twice.pixels, [row, row].concat());
        assert_eq!(image.scaled(1.0), image);
        assert_eq!(image.scaled(1.5).width, 3);
    }

    /// Skipped without the game data.
    #[test]
    fn the_original_cursors_look_the_same_everywhere() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let Ok(mut assets) = Assets::open(&dir) else {
            eprintln!("skipping: assets/DIABDAT.MPQ not found");
            return;
        };
        let pictures = load_pictures(&mut assets).unwrap();
        for picture in &pictures {
            let solid = picture.pixels.iter().filter(|p| p[3] > 0).count();
            assert!(solid > 100 && solid < picture.pixels.len());
        }
        // The game cursors' colors are in the part every palette shares.
        let game = assets.animation(GAME_FILE, None).unwrap();
        for image in &game.groups[0][..4] {
            assert!(image.pixels.iter().flatten().all(|&index| index >= 128));
        }
    }
}
