//! The stash (our own, like DevilutionX's): a chest in town whose items and
//! gold all heroes share. See "The stash" in `docs/mechanics/items.md`.

use serde::{Deserialize, Serialize};

use crate::inventory::GridItem;
use crate::item::{Item, MAX_GOLD};

/// Columns of the stash.
pub const STASH_WIDTH: i32 = 10;
/// Rows of the stash.
pub const STASH_HEIGHT: i32 = 10;

/// What is in the stash: items on a grid, and gold as one sum.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stash {
    /// The gold kept.
    pub gold: i32,
    items: Vec<GridItem>,
}

impl Stash {
    /// The items and where they lie.
    pub fn items(&self) -> &[GridItem] {
        &self.items
    }

    /// The item covering `cell`, by index into [`Stash::items`].
    pub fn item_at(&self, cell: (i32, i32)) -> Option<usize> {
        self.items.iter().position(|g| g.covers(cell))
    }

    /// Takes item `index` out.
    pub fn take(&mut self, index: usize) -> Item {
        self.items.remove(index).item
    }

    /// Puts `item` in with its top-left cell on `at`, the way the inventory
    /// does: on empty cells, or swapped for the one item it covers, which
    /// comes back (`Ok`). Gold goes to the gold sum. `Err` gives the item
    /// back when it can't go there.
    #[allow(clippy::result_large_err)] // the error is the item, given back
    pub fn put(&mut self, item: Item, at: (i32, i32)) -> Result<Option<Item>, Item> {
        if item.is_gold() {
            self.gold += item.value;
            return Ok(None);
        }
        let (w, h) = item.size();
        if at.0 < 0 || at.1 < 0 || at.0 + w > STASH_WIDTH || at.1 + h > STASH_HEIGHT {
            return Err(item);
        }
        let mut covered: Vec<usize> = Vec::new();
        for y in at.1..at.1 + h {
            for x in at.0..at.0 + w {
                if let Some(i) = self.item_at((x, y))
                    && !covered.contains(&i)
                {
                    covered.push(i);
                }
            }
        }
        let taken = match covered[..] {
            [] => None,
            [i] => Some(self.take(i)),
            _ => return Err(item),
        };
        self.items.push(GridItem { item, cell: at });
        Ok(taken)
    }

    /// Puts `item` on the first free place, row by row, or gives it back if
    /// there is none. Gold goes to the gold sum.
    #[allow(clippy::result_large_err)] // the error is the item, given back
    pub fn auto_place(&mut self, item: Item) -> Result<(), Item> {
        let (w, h) = item.size();
        let free = |&(x, y): &(i32, i32)| {
            (y..y + h).all(|y| (x..x + w).all(|x| self.item_at((x, y)).is_none()))
        };
        let spot = (0..=STASH_HEIGHT - h)
            .flat_map(|y| (0..=STASH_WIDTH - w).map(move |x| (x, y)))
            .find(free);
        match spot {
            Some(at) => self.put(item, at).map(|_| ()),
            None if item.is_gold() => self.put(item, (0, 0)).map(|_| ()),
            None => Err(item),
        }
    }

    /// Takes a pile of gold out (as much as one pile holds), if there is
    /// any.
    pub fn take_gold(&mut self) -> Option<Item> {
        let amount = self.gold.min(MAX_GOLD);
        self.gold -= amount;
        (amount > 0).then(|| Item::gold(amount))
    }

    /// The stash as text, for its file.
    pub fn to_text(&self) -> Result<String, String> {
        let style = ron::ser::PrettyConfig::new().depth_limit(2).new_line("\n");
        ron::ser::to_string_pretty(self, style).map_err(|e| e.to_string())
    }

    /// The stash from its file's text.
    pub fn from_text(text: &str) -> Result<Stash, String> {
        ron::from_str(text).map_err(|e| format!("this isn't a stash: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item_data::base;
    use crate::rng::Rng;

    fn item(id: &str) -> Item {
        Item::known(base(id), &mut Rng::new(1))
    }

    #[test]
    fn items_go_in_swap_and_come_out() {
        let mut stash = Stash::default();
        let sword = item("short_sword");
        assert_eq!(stash.put(sword.clone(), (0, 0)), Ok(None));
        // Off the grid it can't go.
        let ring = item("ring");
        assert_eq!(stash.put(ring.clone(), (10, 0)), Err(ring.clone()));
        assert_eq!(stash.put(ring.clone(), (5, 5)), Ok(None));
        // A staff (3 high) fits on the last rows, not lower.
        let staff = item("short_staff");
        assert_eq!(stash.put(staff.clone(), (8, 8)), Err(staff.clone()));
        assert_eq!(stash.put(staff, (8, 7)), Ok(None));
        // On the sword: swapped for it.
        assert_eq!(stash.put(item("buckler"), (0, 0)), Ok(Some(sword)));
        let index = stash.item_at((5, 5)).unwrap();
        assert_eq!(stash.take(index), ring);
        assert_eq!(stash.items().len(), 2);
    }

    #[test]
    fn items_find_their_own_place_until_it_is_full() {
        let mut stash = Stash::default();
        let shield = item("buckler"); // 2 x 2
        for _ in 0..25 {
            assert_eq!(stash.auto_place(shield.clone()), Ok(()));
        }
        assert_eq!(stash.auto_place(shield.clone()), Err(shield));
        assert_eq!(stash.items().len(), 25);
        // Gold needs no place.
        assert_eq!(stash.auto_place(Item::gold(70)), Ok(()));
        assert_eq!(stash.gold, 70);
    }

    #[test]
    fn gold_is_one_sum_taken_out_in_piles() {
        let mut stash = Stash::default();
        stash.put(Item::gold(4000), (3, 3)).unwrap();
        stash.put(Item::gold(3000), (0, 0)).unwrap();
        assert_eq!(stash.gold, 7000);
        assert!(stash.items().is_empty());
        assert_eq!(stash.take_gold().unwrap().value, MAX_GOLD);
        assert_eq!(stash.take_gold().unwrap().value, 7000 - MAX_GOLD);
        assert_eq!(stash.take_gold(), None);
    }

    #[test]
    fn it_is_kept_as_text() {
        let mut stash = Stash::default();
        stash.put(item("short_sword"), (2, 1)).unwrap();
        stash.gold = 123;
        let text = stash.to_text().unwrap();
        assert_eq!(Stash::from_text(&text), Ok(stash));
    }
}
