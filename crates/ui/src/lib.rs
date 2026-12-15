//! # d1-ui
//!
//! Menus, HUD, inventory and the other panels: UI state and layout. Drawing
//! goes through `d1-render`.

pub mod character_panel;
pub mod control_panel;
pub mod font;
pub mod game_menu;
pub mod item_text;
pub mod menu;
pub mod menu_font;
pub mod monster_text;
pub mod motion;
pub mod quest_log;
pub mod spell_book;
pub mod spell_icons;
pub mod spell_list;
pub mod store;
pub mod text_box;
pub mod town_map;
pub mod wear_icons;

pub use character_panel::{CharacterArt, CharacterPanel};
pub use control_panel::{Button, ControlPanel, PanelArt, PanelSpot, PanelView};
pub use font::{Font, FontSize, Fonts, TextColor};
pub use game_menu::{GameMenu, GameMenuArt};
pub use menu::{Menu, MenuArt, MenuEvent, MenuKey};
pub use motion::{Fade, Glide};
pub use quest_log::{QuestLog, QuestLogArt};
pub use spell_book::{BookClick, SpellBook, SpellBookArt};
pub use spell_icons::{IconColor, SpellIcons};
pub use spell_list::{Hotkeys, SpellList};
pub use store::{Keeper, Store, StoreEvent, StoreKey, Town, TownView};
pub use text_box::{BoxArt, ScrollingText, draw_comparison, view_corner};
pub use town_map::TownMapArt;
pub use wear_icons::WearIcons;

use d1_assets::Assets;
use d1_render::{Gpu, SpriteHandle, SpriteRenderer};

/// Left, top, width, height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rect(f32, f32, f32, f32);

impl Rect {
    fn contains(self, (x, y): (f32, f32)) -> bool {
        (self.0..self.0 + self.2).contains(&x) && (self.1..self.1 + self.3).contains(&y)
    }

    fn middle(self) -> (f32, f32) {
        (self.0 + self.2 / 2.0, self.1 + self.3 / 2.0)
    }
}

/// Puts the pictures of the sprite file `file` on the GPU, with every
/// palette index changed by `recolor`.
fn load_pictures(
    assets: &mut Assets,
    sprites: &mut SpriteRenderer,
    gpu: &Gpu,
    file: &str,
    recolor: &dyn Fn(u8) -> u8,
) -> Result<Vec<SpriteHandle>, String> {
    let animation = assets.animation(file, None).map_err(|e| e.to_string())?;
    let pictures = animation.groups[0].iter().map(|image| {
        let mut image = image.clone();
        for index in image.pixels.iter_mut().flatten() {
            *index = recolor(*index);
        }
        sprites.add_image(gpu, &image).map_err(|e| e.to_string())
    });
    pictures.collect()
}
