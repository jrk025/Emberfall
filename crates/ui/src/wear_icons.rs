//! The warnings above the control panel: an icon for each worn item that is
//! about to break (see "Wear warnings" in `docs/mechanics/ui.md`).

use d1_assets::Assets;
use d1_core::inventory::{BodySlot, Inventory};
use d1_core::item::Item;
use d1_core::item_data::ItemKind;
use d1_render::{Gpu, Shade, SpriteBatch, SpriteHandle, SpriteRenderer};

use crate::load_pictures;
use crate::{ControlPanel, control_panel::PANEL_SIZE};

/// Durability up to which an item gets a gold warning.
const WORN: i32 = 5;
/// Durability up to which the warning is red.
const NEARLY_BROKEN: i32 = 2;

/// An icon's side, and the space to the next one.
const ICON: f32 = 32.0;
const STEP: f32 = ICON + 8.0;
/// Space between the first icon and the right end of the panel (or the side
/// panel it has to make room for).
const MARGIN: f32 = 16.0;
/// Space between the icons and the control panel below them.
const ABOVE: f32 = 17.0;
/// Width and height of the panels that open at the sides.
const SIDE_PANEL: (f32, f32) = (320.0, 352.0);
/// Number of red icons; as many gold ones follow them in the file.
const KINDS: usize = 8;

/// The slots that can get a warning, from the right.
const SLOTS: [BodySlot; 4] = [
    BodySlot::Head,
    BodySlot::Chest,
    BodySlot::LeftHand,
    BodySlot::RightHand,
];

/// Which picture of `items\duricons.cel` warns about `item`, if it needs a
/// warning.
fn picture(item: &Item) -> Option<usize> {
    if !item.wears() || item.durability > WORN {
        return None;
    }
    let kind = match item.kind() {
        ItemKind::Sword => 1,
        ItemKind::Helm => 3,
        ItemKind::Mace => 4,
        ItemKind::Axe => 5,
        ItemKind::Bow => 6,
        ItemKind::Staff => 7,
        kind if kind.is_body_armor() => 2,
        _ => 0, // shields
    };
    let red = item.durability <= NEARLY_BROKEN;
    Some(if red { kind } else { kind + KINDS })
}

/// The pictures of the warnings for what is worn, from the right.
fn warnings(inventory: &Inventory) -> Vec<usize> {
    SLOTS
        .into_iter()
        .filter_map(|slot| inventory.body(slot).and_then(picture))
        .collect()
}

/// The first (rightmost) icon's corner on a `ui_size` screen. The icons
/// move left to make room for an open right panel; `None` if open panels
/// on both sides leave no room.
fn place(ui_size: (f32, f32), left_open: bool, right_open: bool) -> Option<[f32; 2]> {
    let [panel_left, panel_top] = ControlPanel::new(ui_size).corner;
    let top = panel_top - ABOVE - ICON;
    let mut right = panel_left + PANEL_SIZE.0 - MARGIN;
    if top < SIDE_PANEL.1 {
        if right_open {
            right = right.min(ui_size.0 - SIDE_PANEL.0 - MARGIN);
        }
        let last = right - ICON - (SLOTS.len() - 1) as f32 * STEP;
        if left_open && last < SIDE_PANEL.0 {
            return None;
        }
    }
    Some([right - ICON, top])
}

/// The warnings' pictures.
pub struct WearIcons(Vec<SpriteHandle>);

impl WearIcons {
    /// Loads the pictures from the game data.
    pub fn load(
        assets: &mut Assets,
        sprites: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<WearIcons, String> {
        let pictures = load_pictures(assets, sprites, gpu, "items\\duricons.cel", &|i| i)?;
        Ok(WearIcons(pictures))
    }

    /// Draws a warning for each item in `worn` that needs one, on a
    /// `ui_size` screen. `open` tells whether a panel is open at the left
    /// and at the right side.
    pub fn draw(
        &self,
        batch: &mut SpriteBatch,
        worn: &Inventory,
        ui_size: (f32, f32),
        open: (bool, bool),
    ) {
        let Some([x, y]) = place(ui_size, open.0, open.1) else {
            return;
        };
        for (i, picture) in warnings(worn).into_iter().enumerate() {
            if let Some(&sprite) = self.0.get(picture) {
                batch.sprite(sprite, [x - i as f32 * STEP, y], Shade::PLAIN);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use d1_core::character::Character;

    #[test]
    fn worn_items_warn_in_gold_then_in_red() {
        let mut hero = Character::warrior();
        let worn = &mut hero.inventory;
        assert!(warnings(worn).is_empty(), "everything is as good as new");
        // The Warrior's short sword and buckler.
        let mut set = |slot, durability| {
            worn.body_mut(slot).unwrap().durability = durability;
            warnings(worn)
        };
        assert!(set(BodySlot::LeftHand, 6).is_empty());
        assert_eq!(set(BodySlot::LeftHand, 5), [9]);
        assert_eq!(set(BodySlot::LeftHand, 3), [9]);
        assert_eq!(set(BodySlot::LeftHand, 2), [1]);
        assert_eq!(set(BodySlot::RightHand, 1), [1, 0]);
        assert_eq!(set(BodySlot::RightHand, 4), [1, 8]);
        let forever = d1_core::item::INDESTRUCTIBLE;
        assert_eq!(set(BodySlot::LeftHand, forever), [8]);
    }

    #[test]
    fn icons_make_room_for_open_panels() {
        let classic = (640.0, 480.0);
        assert_eq!(place(classic, false, false), Some([592.0, 303.0]));
        assert_eq!(place(classic, true, false), Some([592.0, 303.0]));
        assert_eq!(place(classic, false, true), Some([272.0, 303.0]));
        assert_eq!(place(classic, true, true), None);
        // Wide screens have room below the side panels.
        let wide = (1280.0, 720.0);
        let there = place(wide, false, false);
        assert_eq!(there, Some([912.0, 543.0]));
        assert_eq!(place(wide, true, true), there);
    }
}
