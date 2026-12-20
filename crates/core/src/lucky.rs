//! Wirt's lucky box (our own): a sealed item for gold. It may be junk,
//! magic or (rarely) unique; it comes unidentified. See
//! `docs/mechanics/lucky-box.md`.

use crate::character::Character;
use crate::item::{Item, Making, Quality, droppable};
use crate::item_data::{ItemClass, ItemKind};
use crate::rng::Rng;

/// Boxes Wirt sells each time the hero comes up to town.
pub const PER_VISIT: u8 = 3;

/// What's inside, in percent: plain, magic, strong magic, unique.
pub const ODDS: [u32; 4] = [45, 40, 12, 3];

/// What a box costs `hero`: 1000 gold and 300 more for every level of the
/// dungeon they have been down to.
pub fn price(hero: &Character) -> i32 {
    1000 + 300 * i32::from(hero.deepest_level)
}

/// Makes the item in a box for `hero` (it marks a unique as found).
pub fn open(hero: &mut Character, rng: &mut Rng) -> Item {
    let level = 2 * i32::from(hero.deepest_level.max(1));
    let roll = rng.below(100);
    let [plain, magic, strong, _] = ODDS;
    let wanted = if roll < plain {
        Quality::Normal
    } else if roll < plain + magic + strong {
        Quality::Magic
    } else {
        Quality::Unique
    };
    let level = if (plain + magic..plain + magic + strong).contains(&roll) {
        level + 10
    } else {
        level
    };
    let bases = droppable(false, hero.hellfire, |b| {
        let worn = matches!(b.class, ItemClass::Weapon | ItemClass::Armor)
            || matches!(b.kind, ItemKind::Ring | ItemKind::Amulet);
        worn && b.min_level <= level.max(1)
    });
    if wanted == Quality::Normal {
        let base = bases[rng.below(bases.len() as u32) as usize];
        return Item::plain(base, level / 2, rng);
    }
    let making = Making {
        level,
        unique_chance: if wanted == Quality::Unique { 100 } else { 0 },
        good_only: true,
    };
    // Rolled again until it is what the box holds; a unique that won't
    // come falls back to a magic item.
    let mut last = None;
    for _ in 0..400 {
        let base = bases[rng.below(bases.len() as u32) as usize];
        // As if nothing was found yet: asking for a unique already found
        // would make the item maker try forever.
        let item = Item::make(base, making, &mut 0, rng);
        if item.quality == wanted {
            if let Some(unique) = item.unique {
                hero.found_uniques |= 1 << unique;
            }
            return sealed(item);
        }
        if item.quality == Quality::Magic {
            last = Some(item);
        }
    }
    match last {
        Some(item) => sealed(item),
        None => Item::plain(bases[0], level / 2, rng),
    }
}

fn sealed(mut item: Item) -> Item {
    item.identified = false;
    item
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_hold_all_kinds_and_magic_is_sealed() {
        let mut hero = Character::warrior();
        hero.deepest_level = 8;
        assert_eq!(price(&hero), 3400);
        let mut rng = Rng::new(7);
        let mut seen = [0; 3];
        for _ in 0..400 {
            let item = open(&mut hero, &mut rng);
            let kind = item.kind();
            assert!(
                kind != ItemKind::Misc && kind != ItemKind::Gold,
                "{}",
                item.name
            );
            match item.quality {
                Quality::Normal => seen[0] += 1,
                Quality::Magic => seen[1] += 1,
                Quality::Unique => seen[2] += 1,
            }
            if item.quality != Quality::Normal {
                assert!(!item.identified);
            }
        }
        assert!((140..220).contains(&seen[0]), "{seen:?}");
        assert!(seen[1] > 150 && seen[2] > 0, "{seen:?}");
    }
}
