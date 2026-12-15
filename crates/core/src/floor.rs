//! Items lying on the ground: where a drop lands, and the potions each new
//! level starts with (see "Monster drops" in `docs/mechanics/items.md`).

use crate::item::{Item, rnd};
use crate::item_data::base;
use crate::level::GridPos;
use crate::rng::Rng;

/// One item on the ground.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FloorItem {
    /// The item.
    pub item: Item,
    /// The square it lies on (one item per square).
    pub square: GridPos,
    /// Ticks since it was dropped: the game plays the item's "dropping"
    /// animation once from this, then shows the last frame.
    pub ticks: u32,
}

/// How far (in rings of squares) a drop looks for a free place.
const MAX_RING: i32 = 8;

/// Where an item dropped at `at` lands: `at` itself if `free` (and
/// `at_ok`), else a random free square of the first ring around it that has
/// one. `None` if nothing is free nearby.
pub fn landing_square(
    at: GridPos,
    at_ok: bool,
    free: impl Fn(GridPos) -> bool,
    rng: &mut Rng,
) -> Option<GridPos> {
    if at_ok && free(at) {
        return Some(at);
    }
    for r in 1..=MAX_RING {
        let ring: Vec<GridPos> = (-r..=r)
            .flat_map(|dy| (-r..=r).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| dx.abs().max(dy.abs()) == r)
            .map(|(dx, dy)| (at.0 + dx, at.1 + dy))
            .filter(|&p| free(p))
            .collect();
        if !ring.is_empty() {
            return Some(ring[rng.below(ring.len() as u32) as usize]);
        }
    }
    None
}

/// The potions a new dungeon level starts with: 3 to 5, each a Potion of
/// Healing or of Mana.
pub fn level_potions(rng: &mut Rng) -> Vec<Item> {
    let count = 3 + rnd(rng, 3);
    (0..count)
        .map(|_| {
            let id = if rnd(rng, 2) == 0 {
                "potion_of_healing"
            } else {
                "potion_of_mana"
            };
            Item::known(base(id), rng)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_land_on_the_spot_or_the_nearest_free_ring() {
        let mut rng = Rng::new(3);
        assert_eq!(
            landing_square((10, 10), true, |_| true, &mut rng),
            Some((10, 10))
        );
        // The spot itself is taken: somewhere one square away.
        let p = landing_square((10, 10), true, |p| p != (10, 10), &mut rng).unwrap();
        assert_eq!((p.0 - 10).abs().max((p.1 - 10).abs()), 1);
        // Only one square two away is free.
        let only = (12, 9);
        assert_eq!(
            landing_square((10, 10), true, |p| p == only, &mut rng),
            Some(only)
        );
        assert_eq!(landing_square((10, 10), true, |_| false, &mut rng), None);
    }

    #[test]
    fn each_level_starts_with_three_to_five_potions() {
        for seed in 0..50 {
            let potions = level_potions(&mut Rng::new(seed));
            assert!((3..=5).contains(&potions.len()));
            assert!(
                potions
                    .iter()
                    .all(|p| p.name == "Potion of Healing" || p.name == "Potion of Mana")
            );
        }
    }
}
