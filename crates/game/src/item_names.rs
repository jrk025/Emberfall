//! While Alt is held: the names of the items on the ground, over the items.
//! A click on a name picks the item up.

use d1_core::item::Quality;
use d1_core::item_data::ItemKind;
use d1_core::level::pillar_center;
use d1_core::math::Vec2;
use d1_core::world::{Area, World};
use d1_render::SpriteBatch;
use d1_ui::{Font, TextColor, item_text};

/// How far over an item's square its name begins, in world pixels.
const OVER_ITEM: f32 = 22.0;
/// A label is this high, and this much wider than its name.
const HEIGHT: f32 = 15.0;
const ROOM: f32 = 10.0;

const BACK: [u8; 4] = [8, 7, 6, 190];
const BACK_MARKED: [u8; 4] = [70, 54, 28, 235];
const EDGE_MARKED: [u8; 4] = [196, 160, 92, 255];

/// The name of an item on the ground.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemName {
    /// Which of the world's items it is.
    pub index: usize,
    text: String,
    color: TextColor,
    at: [f32; 2],
    width: f32,
}

impl ItemName {
    /// True if `point` (UI units) is on the label.
    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        (self.at[0]..self.at[0] + self.width).contains(&x)
            && (self.at[1]..self.at[1] + HEIGHT).contains(&y)
    }
}

/// The names of all items the hero can see. `place` knows where on the UI,
/// which is `ui_size` big, a point of the world is.
pub fn collect(
    world: &World,
    font: &Font,
    place: impl Fn(Vec2) -> (f32, f32),
    ui_size: (f32, f32),
    plain: bool,
) -> Vec<ItemName> {
    let hero = &world.player.stats;
    let mut names = Vec::new();
    for (index, floor) in world.items.iter().enumerate() {
        if world.area != Area::Town && !world.vision.is_visible(floor.square) {
            continue;
        }
        // Without plain names: only magic and better, gold, potions and scrolls.
        let item = &floor.item;
        if !plain
            && item.quality == Quality::Normal
            && !matches!(item.kind(), ItemKind::Misc | ItemKind::Gold)
        {
            continue;
        }
        let feet = pillar_center(floor.square);
        let (x, y) = place(Vec2::new(feet.x, feet.y - OVER_ITEM));
        if !(0.0..ui_size.0).contains(&x) || !(0.0..ui_size.1).contains(&y) {
            continue;
        }
        let (text, color) = item_text::description(hero, &floor.item).swap_remove(0);
        let width = font.width(&text) + ROOM;
        names.push(ItemName {
            index,
            text,
            color,
            at: [(x - width / 2.0).round(), (y - HEIGHT).round()],
            width,
        });
    }
    spread(&mut names);
    names
}

/// Moves names up until none covers another: those in front keep their
/// places.
fn spread(names: &mut [ItemName]) {
    names.sort_by(|a, b| b.at[1].total_cmp(&a.at[1]).then(a.index.cmp(&b.index)));
    for i in 1..names.len() {
        let (placed, rest) = names.split_at_mut(i);
        let name = &mut rest[0];
        // Each move goes over a label already placed, so it ends.
        while let Some(other) = placed.iter().find(|o| covers(o, name)) {
            name.at[1] = other.at[1] - HEIGHT - 1.0;
        }
    }
}

fn covers(a: &ItemName, b: &ItemName) -> bool {
    a.at[0] < b.at[0] + b.width && b.at[0] < a.at[0] + a.width && (a.at[1] - b.at[1]).abs() < HEIGHT
}

/// Draws the names, of which `shown` is there, from 0 to 1. The one of item
/// `marked` is lit.
pub fn draw(
    batch: &mut SpriteBatch,
    font: &Font,
    names: &[ItemName],
    marked: Option<usize>,
    shown: f32,
) {
    let began = batch.len();
    // The marked one last, over all others.
    let is_marked = |name: &&ItemName| marked == Some(name.index);
    let others = names.iter().filter(|name| !is_marked(name));
    for name in others.chain(names.iter().filter(is_marked)) {
        let [x, y] = name.at;
        if marked == Some(name.index) {
            let size = [name.width + 2.0, HEIGHT + 2.0];
            batch.rect([x - 1.0, y - 1.0], size, EDGE_MARKED);
            batch.rect([x, y], [name.width, HEIGHT], BACK_MARKED);
        } else {
            batch.rect([x, y], [name.width, HEIGHT], BACK);
        }
        let text_at = [x + ROOM / 2.0, y + 2.0];
        font.draw(batch, &name.text, text_at, name.color);
    }
    batch.fade_since(began, shown);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(index: usize, x: f32, y: f32, width: f32) -> ItemName {
        ItemName {
            index,
            text: String::new(),
            color: TextColor::White,
            at: [x, y],
            width,
        }
    }

    #[test]
    fn names_never_cover_each_other() {
        // A heap of things on neighboring squares.
        let mut names: Vec<ItemName> = (0..40)
            .map(|i| {
                let (column, row) = (i % 7, i / 7);
                let width = 60.0 + (i * 37 % 90) as f32;
                name(i, 32.0 * column as f32, 200.0 + 9.0 * row as f32, width)
            })
            .collect();
        spread(&mut names);
        for (i, a) in names.iter().enumerate() {
            for b in &names[..i] {
                assert!(!covers(a, b), "{a:?} {b:?}");
            }
        }
        assert_eq!(names[0].at[1], 245.0, "the first one stays");
    }

    #[test]
    fn a_name_alone_stays_and_can_be_pointed_at() {
        let mut names = [name(0, 10.0, 50.0, 80.0), name(1, 200.0, 50.0, 80.0)];
        spread(&mut names);
        assert_eq!([names[0].at, names[1].at], [[10.0, 50.0], [200.0, 50.0]]);
        assert!(names[0].contains((11.0, 64.0)));
        assert!(!names[0].contains((11.0, 66.0)));
    }
}
