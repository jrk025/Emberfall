//! The hero's things: the 10 × 4 inventory grid, the 8 belt slots and the 7
//! body slots, and the original's rules for putting items in them (see
//! "Carrying" in `docs/mechanics/items.md`).

// Placing an item returns it on failure (`Err(item)`). Items are big, but
// boxing them would make every caller unbox, and the copy is cheap.
#![allow(clippy::result_large_err)]

use crate::item::{Item, MAX_GOLD};
use crate::item_data::{Equip, ItemClass, ItemKind};

/// What a decaying weapon loses of its damage with each hit, in percent.
const DECAY: i32 = 5;

/// Inventory width in cells.
pub const GRID_WIDTH: i32 = 10;
/// Inventory height in cells.
pub const GRID_HEIGHT: i32 = 4;
/// Belt slots.
pub const BELT_SIZE: usize = 8;

/// Where on the body an item is worn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum BodySlot {
    /// Helm.
    Head,
    /// Ring on the left hand.
    LeftRing,
    /// Ring on the right hand.
    RightRing,
    /// Amulet.
    Neck,
    /// Left hand (the Warrior's sword).
    LeftHand,
    /// Right hand (the Warrior's shield).
    RightHand,
    /// Body armor.
    Chest,
}

impl BodySlot {
    /// All seven, in the order the original tries them when equipping
    /// automatically.
    pub const ALL: [BodySlot; 7] = [
        BodySlot::Head,
        BodySlot::LeftRing,
        BodySlot::RightRing,
        BodySlot::Neck,
        BodySlot::LeftHand,
        BodySlot::RightHand,
        BodySlot::Chest,
    ];

    fn index(self) -> usize {
        self as usize
    }

    /// True for the two hands.
    pub fn is_hand(self) -> bool {
        matches!(self, BodySlot::LeftHand | BodySlot::RightHand)
    }

    /// The other hand.
    fn other_hand(self) -> BodySlot {
        if self == BodySlot::LeftHand {
            BodySlot::RightHand
        } else {
            BodySlot::LeftHand
        }
    }

    /// Can an item worn `equip` go here at all?
    pub fn takes(self, equip: Equip) -> bool {
        match self {
            BodySlot::Head => equip == Equip::Head,
            BodySlot::LeftRing | BodySlot::RightRing => equip == Equip::Finger,
            BodySlot::Neck => equip == Equip::Neck,
            BodySlot::Chest => equip == Equip::Chest,
            BodySlot::LeftHand | BodySlot::RightHand => {
                matches!(equip, Equip::OneHand | Equip::TwoHand)
            }
        }
    }
}

/// An item in the grid and the cell of its top left corner.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GridItem {
    /// The item.
    pub item: Item,
    /// Its top left cell (column, row).
    pub cell: (i32, i32),
}

impl GridItem {
    /// True if the item covers `cell`.
    pub fn covers(&self, (x, y): (i32, i32)) -> bool {
        let (w, h) = self.item.size();
        x >= self.cell.0 && x < self.cell.0 + w && y >= self.cell.1 && y < self.cell.1 + h
    }
}

/// The hero's inventory, belt and worn items.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Inventory {
    body: [Option<Item>; 7],
    grid: Vec<GridItem>,
    belt: [Option<Item>; BELT_SIZE],
}

impl Inventory {
    /// Nothing at all.
    pub fn new() -> Inventory {
        Inventory::default()
    }

    /// What's worn in `slot`.
    pub fn body(&self, slot: BodySlot) -> Option<&Item> {
        self.body[slot.index()].as_ref()
    }

    /// What's worn in `slot`, to change it (durability).
    pub fn body_mut(&mut self, slot: BodySlot) -> Option<&mut Item> {
        self.body[slot.index()].as_mut()
    }

    /// Takes what's worn in `slot` off (it's gone from the body).
    pub fn take_from_body(&mut self, slot: BodySlot) -> Option<Item> {
        self.body[slot.index()].take()
    }

    /// Everything worn, with its slot.
    pub fn worn(&self) -> impl Iterator<Item = (BodySlot, &Item)> {
        BodySlot::ALL
            .into_iter()
            .filter_map(|s| self.body(s).map(|item| (s, item)))
    }

    /// The items in the grid.
    pub fn grid(&self) -> &[GridItem] {
        &self.grid
    }

    /// The grid item covering `cell`, by index into [`Inventory::grid`].
    pub fn grid_item_at(&self, cell: (i32, i32)) -> Option<usize> {
        self.grid.iter().position(|g| g.covers(cell))
    }

    /// Grid item `index`, to change it (repair, identify).
    pub fn grid_mut(&mut self, index: usize) -> Option<&mut Item> {
        self.grid.get_mut(index).map(|g| &mut g.item)
    }

    /// Takes grid item `index` out.
    pub fn take_from_grid(&mut self, index: usize) -> Item {
        self.grid.remove(index).item
    }

    /// Belt slot `slot` (0–7).
    pub fn belt(&self, slot: usize) -> Option<&Item> {
        self.belt.get(slot)?.as_ref()
    }

    /// Belt slot `slot`, to change what's in it.
    pub fn belt_mut(&mut self, slot: usize) -> Option<&mut Item> {
        self.belt.get_mut(slot)?.as_mut()
    }

    /// Takes what's in belt slot `slot` out.
    pub fn take_from_belt(&mut self, slot: usize) -> Option<Item> {
        self.belt.get_mut(slot)?.take()
    }

    /// Fills the empty belt slot `slot` with an item of kind `base` from the
    /// grid, if there is one.
    pub fn refill_belt(&mut self, slot: usize, base: usize) {
        if let Some(place @ None) = self.belt.get_mut(slot)
            && let Some(i) = self.grid.iter().position(|g| g.item.base == base)
        {
            *place = Some(self.grid.remove(i).item);
        }
    }

    /// Every item carried: worn, in the grid and in the belt.
    pub fn all_items(&self) -> impl Iterator<Item = &Item> {
        let grid = self.grid.iter().map(|g| &g.item);
        let belt = self.belt.iter().flatten();
        self.body.iter().flatten().chain(grid).chain(belt)
    }

    /// The same, to change them.
    pub fn all_items_mut(&mut self) -> impl Iterator<Item = &mut Item> {
        self.body
            .iter_mut()
            .flatten()
            .chain(self.grid.iter_mut().map(|g| &mut g.item))
            .chain(self.belt.iter_mut().flatten())
    }

    /// All the gold in the grid.
    pub fn gold(&self) -> i32 {
        self.grid
            .iter()
            .filter(|g| g.item.is_gold())
            .map(|g| g.item.value)
            .sum()
    }

    /// True if an item of `size` (width, height) fits with its top left
    /// corner on `at`: inside the grid, on empty cells.
    pub fn fits(&self, size: (i32, i32), at: (i32, i32)) -> bool {
        let (w, h) = size;
        if at.0 < 0 || at.1 < 0 || at.0 + w > GRID_WIDTH || at.1 + h > GRID_HEIGHT {
            return false;
        }
        (at.1..at.1 + h).all(|y| (at.0..at.0 + w).all(|x| self.grid_item_at((x, y)).is_none()))
    }

    /// Puts `item` in the grid at `at` (which must fit).
    fn place(&mut self, item: Item, at: (i32, i32)) {
        debug_assert!(self.fits(item.size(), at));
        self.grid.push(GridItem { item, cell: at });
    }

    /// The places, in order, where the original tries to put an item of
    /// `size` by itself.
    fn auto_spots(size: (i32, i32)) -> Vec<(i32, i32)> {
        let cell = |i: i32| (i % GRID_WIDTH, i / GRID_WIDTH);
        let mut spots = Vec::new();
        match size {
            (_, 1) => {
                // The bottom row left to right, then the columns from the
                // right, each from the bottom up.
                spots.extend((30..=39).map(cell));
                for x in (0..GRID_WIDTH).rev() {
                    for y in (0..=2).rev() {
                        spots.push((x, y));
                    }
                }
            }
            (w, 2) => {
                // Columns from the right in steps of the width, each top
                // down; two-wide items then try the odd columns too.
                let mut x = GRID_WIDTH - w;
                while x >= 0 {
                    spots.extend((0..3).map(|y| (x, y)));
                    x -= w;
                }
                if w == 2 {
                    for x in (0..=7).rev().step_by(2) {
                        spots.extend((0..3).map(|y| (x, y)));
                    }
                }
            }
            (1, 3) => spots.extend((0..20).map(cell)),
            _ => spots.extend((0..9).chain(10..19).map(cell)),
        }
        spots
    }

    /// Puts `item` somewhere in the grid the way the original does, or
    /// gives it back if there's no room.
    pub fn auto_place(&mut self, item: Item) -> Result<(), Item> {
        let size = item.size();
        match Self::auto_spots(size)
            .into_iter()
            .find(|&at| self.fits(size, at))
        {
            Some(at) => {
                self.place(item, at);
                Ok(())
            }
            None => Err(item),
        }
    }

    /// True if `item` would fit somewhere by [`Inventory::auto_place`].
    pub fn has_room_for(&self, item: &Item) -> bool {
        let size = item.size();
        Self::auto_spots(size)
            .into_iter()
            .any(|at| self.fits(size, at))
    }

    /// Adds `amount` gold: existing piles are topped up to 5000 first, then
    /// new piles go in the bottom row (right to left), then the columns
    /// from the right, bottom up. Returns what didn't fit.
    pub fn add_gold(&mut self, mut amount: i32) -> i32 {
        for g in &mut self.grid {
            if amount == 0 {
                break;
            }
            if g.item.is_gold() && g.item.value < MAX_GOLD {
                let added = amount.min(MAX_GOLD - g.item.value);
                g.item.set_gold(g.item.value + added);
                amount -= added;
            }
        }
        let mut spots: Vec<(i32, i32)> = (30..=39).rev().map(|i| (i % 10, i / 10)).collect();
        for x in (0..GRID_WIDTH).rev() {
            for y in (0..=2).rev() {
                spots.push((x, y));
            }
        }
        for at in spots {
            if amount == 0 {
                break;
            }
            if self.fits((1, 1), at) {
                let pile = amount.min(MAX_GOLD);
                self.place(Item::gold(pile), at);
                amount -= pile;
            }
        }
        amount
    }

    /// Takes `amount` gold out of the piles (the last piles first). False,
    /// and nothing taken, if there isn't that much.
    pub fn take_gold(&mut self, mut amount: i32) -> bool {
        if self.gold() < amount {
            return false;
        }
        let mut i = self.grid.len();
        while amount > 0 && i > 0 {
            i -= 1;
            let pile = &mut self.grid[i].item;
            if !pile.is_gold() {
                continue;
            }
            let taken = amount.min(pile.value);
            amount -= taken;
            if taken == pile.value {
                self.grid.remove(i);
            } else {
                pile.set_gold(pile.value - taken);
            }
        }
        true
    }

    /// Takes `amount` gold off the pile on `cell` (all of it if the pile
    /// has no more). `None` if there's no gold there or nothing to take.
    pub fn split_gold(&mut self, cell: (i32, i32), amount: i32) -> Option<Item> {
        let index = self.grid_item_at(cell)?;
        let pile = &mut self.grid[index].item;
        if !pile.is_gold() || amount <= 0 {
            return None;
        }
        if amount >= pile.value {
            return Some(self.take_from_grid(index));
        }
        pile.set_gold(pile.value - amount);
        Some(Item::gold(amount))
    }

    /// Can `item` go in the belt (1 × 1, usable, not gold)? The hero must
    /// also be able to use it; the caller checks that.
    pub fn fits_belt(item: &Item) -> bool {
        item.size() == (1, 1) && item.data().usable && !item.is_gold()
    }

    /// Puts `item` in the first free belt slot, or gives it back.
    pub fn auto_belt(&mut self, item: Item) -> Result<(), Item> {
        if !Self::fits_belt(&item) {
            return Err(item);
        }
        match self.belt.iter_mut().find(|s| s.is_none()) {
            Some(slot) => {
                *slot = Some(item);
                Ok(())
            }
            None => Err(item),
        }
    }

    /// Could `item` be worn in `slot` right now, without taking anything
    /// off? (The hero must also be able to use it; the caller checks that.)
    pub fn can_wear_in(&self, item: &Item, slot: BodySlot) -> bool {
        let Some(equip) = item.equip else {
            return false;
        };
        if !slot.takes(equip) || self.body(slot).is_some() {
            return false;
        }
        if !slot.is_hand() {
            return true;
        }
        // Hands: free if the other is empty too; otherwise only a
        // one-handed item of the other class (weapon with shield) goes with
        // the other hand's one-handed item.
        match self.body(slot.other_hand()) {
            None => true,
            Some(other) => {
                equip == Equip::OneHand
                    && other.equip == Some(Equip::OneHand)
                    && item.data().class != other.data().class
            }
        }
    }

    /// What would have to come off for `item`, and so what to compare it with:
    /// each entry is one way to wear it, with the items it takes the place
    /// of. Only a third ring gives a choice. Empty if it can't be worn or there
    /// is a free place for it.
    pub fn instead_of(&self, item: &Item) -> Vec<Vec<&Item>> {
        let Some(equip) = item.equip else {
            return Vec::new();
        };
        let worn: Vec<&Item> = BodySlot::ALL
            .into_iter()
            .filter(|slot| slot.takes(equip))
            .filter_map(|slot| self.body(slot))
            .collect();
        match equip {
            Equip::Finger if worn.len() == 2 => worn.into_iter().map(|w| vec![w]).collect(),
            Equip::Finger => Vec::new(),
            Equip::OneHand => {
                // A weapon doesn't take the shield's place.
                let off = |w: &&Item| {
                    w.equip == Some(Equip::TwoHand) || w.data().class == item.data().class
                };
                let off: Vec<&Item> = worn.into_iter().filter(off).collect();
                Some(off)
                    .filter(|off| !off.is_empty())
                    .into_iter()
                    .collect()
            }
            _ => Some(worn).filter(|w| !w.is_empty()).into_iter().collect(),
        }
    }

    /// Wears `item` in the first slot it fits without taking anything off,
    /// or gives it back.
    pub fn auto_equip(&mut self, item: Item) -> Result<BodySlot, Item> {
        match BodySlot::ALL
            .into_iter()
            .find(|&s| self.can_wear_in(&item, s))
        {
            Some(slot) => {
                self.body[slot.index()] = Some(item);
                Ok(slot)
            }
            None => Err(item),
        }
    }

    /// Puts something away that was picked up: into an empty belt slot (if
    /// `for_belt`: the hero can use it) or else into the grid.
    pub fn stow(&mut self, item: Item, for_belt: bool) -> Result<(), Item> {
        let item = match for_belt {
            true => match self.auto_belt(item) {
                Ok(()) => return Ok(()),
                Err(item) => item,
            },
            false => item,
        };
        self.auto_place(item)
    }

    /// Puts a hand-held item into the grid with its top left corner on
    /// `at`. A gold pile dropped on a gold pile adds to it. If it covers
    /// exactly one other item, that one comes back to the hand. `Ok` holds
    /// what's now in the hand; `Err` gives the item back when it can't go
    /// there.
    pub fn put_in_grid(&mut self, item: Item, at: (i32, i32)) -> Result<Option<Item>, Item> {
        let size = item.size();
        if at.0 < 0 || at.1 < 0 || at.0 + size.0 > GRID_WIDTH || at.1 + size.1 > GRID_HEIGHT {
            return Err(item);
        }
        let mut covered: Vec<usize> = Vec::new();
        for y in at.1..at.1 + size.1 {
            for x in at.0..at.0 + size.0 {
                if let Some(i) = self.grid_item_at((x, y))
                    && !covered.contains(&i)
                {
                    covered.push(i);
                }
            }
        }
        match covered[..] {
            [] => {
                self.place(item, at);
                Ok(None)
            }
            [i] if item.is_gold() && self.grid[i].item.is_gold() => {
                let pile = &mut self.grid[i].item;
                let added = item.value.min(MAX_GOLD - pile.value);
                pile.set_gold(pile.value + added);
                let left = item.value - added;
                Ok((left > 0).then(|| Item::gold(left)))
            }
            [i] => {
                let taken = self.grid.remove(i).item;
                self.place(item, at);
                Ok(Some(taken))
            }
            _ => Err(item),
        }
    }

    /// Puts a hand-held item into belt slot `slot`, swapping with what's
    /// there. `Err` gives it back if it can't go in the belt.
    pub fn put_in_belt(&mut self, item: Item, slot: usize) -> Result<Option<Item>, Item> {
        if slot >= BELT_SIZE || !Self::fits_belt(&item) {
            return Err(item);
        }
        Ok(self.belt[slot].replace(item))
    }

    /// Wears a hand-held item in `slot`, the way the original does when
    /// it's dropped there. What comes off goes to the hand (`Ok`); `Err`
    /// gives the item back when it doesn't go there. The hero must be able
    /// to use it; the caller checks that.
    pub fn wear(&mut self, item: Item, slot: BodySlot) -> Result<Option<Item>, Item> {
        let Some(equip) = item.equip else {
            return Err(item);
        };
        if !slot.takes(equip) {
            return Err(item);
        }
        if !slot.is_hand() {
            return Ok(self.body[slot.index()].replace(item));
        }
        if equip == Equip::TwoHand {
            return self.wear_two_handed(item);
        }
        let other = slot.other_hand();
        let other_item = self.body(other);
        let same_class_in_other = other_item.is_some_and(|o| o.data().class == item.data().class);
        let two_hander_in_other = other_item.is_some_and(|o| o.equip == Some(Equip::TwoHand));
        let hand = if same_class_in_other { other } else { slot };
        let off = if two_hander_in_other {
            self.take_from_body(other)
        } else {
            self.take_from_body(hand)
        };
        self.body[hand.index()] = Some(item);
        Ok(off)
    }

    /// A two-handed item goes in the left hand. With both hands full, the
    /// shield (or the right hand's item) goes to the grid first, and the
    /// other comes back to the hand.
    fn wear_two_handed(&mut self, item: Item) -> Result<Option<Item>, Item> {
        let (left, right) = (BodySlot::LeftHand, BodySlot::RightHand);
        if self.body(left).is_some() && self.body(right).is_some() {
            let shield_right = self
                .body(right)
                .is_some_and(|i| i.kind() == ItemKind::Shield);
            let away = if shield_right { right } else { left };
            let off = self.take_from_body(away).expect("both hands are full");
            if let Err(off) = self.auto_place(off) {
                self.body[away.index()] = Some(off);
                return Err(item);
            }
        }
        let off = if self.body(right).is_none() {
            self.take_from_body(left)
        } else {
            self.take_from_body(right)
        };
        self.body[left.index()] = Some(item);
        Ok(off)
    }

    /// The weapon that wears when hitting: a weapon in either hand, else a
    /// shield held alone.
    pub fn striking_item(&self) -> Option<BodySlot> {
        let (left, right) = (BodySlot::LeftHand, BodySlot::RightHand);
        let weapon = |s: BodySlot| {
            self.body(s)
                .is_some_and(|i| i.data().class == ItemClass::Weapon)
        };
        if weapon(left) {
            return Some(left);
        }
        if weapon(right) {
            return Some(right);
        }
        let shield = |s: BodySlot| self.body(s).is_some_and(|i| i.kind() == ItemKind::Shield);
        if self.body(left).is_none() && shield(right) {
            return Some(right);
        }
        if self.body(right).is_none() && shield(left) {
            return Some(left);
        }
        None
    }

    /// A hit takes 5% of damage from the weapons in hand that decay. Returns
    /// true if one has crumbled away.
    pub fn decay(&mut self) -> bool {
        let mut gone = false;
        for hand in [BodySlot::LeftHand, BodySlot::RightHand] {
            let Some(item) = self.body_mut(hand) else {
                continue;
            };
            if !item.bonuses.hellfire.decay {
                continue;
            }
            item.bonuses.damage_percent -= DECAY;
            if item.bonuses.damage_percent <= -100 {
                self.body[hand.index()] = None;
                gone = true;
            }
        }
        gone
    }

    /// Takes a point of durability off the item in `slot`. Returns true if
    /// it broke (and is gone).
    pub fn wear_down(&mut self, slot: BodySlot) -> bool {
        let Some(item) = self.body_mut(slot) else {
            return false;
        };
        if !item.wears() {
            return false;
        }
        item.durability -= 1;
        if item.durability <= 0 {
            self.body[slot.index()] = None;
            return true;
        }
        false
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
    fn small_items_fill_the_bottom_row_first() {
        let mut inv = Inventory::new();
        for _ in 0..10 {
            inv.auto_place(item("potion_of_healing")).unwrap();
        }
        let cells: Vec<_> = inv.grid().iter().map(|g| g.cell).collect();
        assert_eq!(cells[0], (0, 3));
        assert_eq!(cells[9], (9, 3));
        inv.auto_place(item("potion_of_healing")).unwrap();
        assert_eq!(
            inv.grid()[10].cell,
            (9, 2),
            "then the right column, bottom up"
        );
    }

    #[test]
    fn big_items_go_top_left_and_fill_up() {
        let mut inv = Inventory::new();
        inv.auto_place(item("full_plate_mail")).unwrap();
        assert_eq!(inv.grid()[0].cell, (0, 0));
        inv.auto_place(item("short_sword")).unwrap();
        assert_eq!(inv.grid()[1].cell, (2, 0), "a sword next to it");
        let mut count = 2;
        while inv.auto_place(item("full_plate_mail")).is_ok() {
            count += 1;
        }
        // Columns 3–9 are left beside the sword: three more 2-wide armors.
        assert_eq!(count, 5);
    }

    #[test]
    fn an_item_is_compared_with_what_comes_off_for_it() {
        let mut inv = Inventory::new();
        let names = |inv: &Inventory, id: &str| -> Vec<Vec<String>> {
            let ways = inv.instead_of(&item(id));
            let name = |i: &&Item| i.name.clone();
            ways.iter().map(|w| w.iter().map(name).collect()).collect()
        };
        assert!(names(&inv, "short_sword").is_empty(), "nothing worn");
        inv.auto_equip(item("short_sword")).unwrap();
        inv.auto_equip(item("buckler")).unwrap();
        inv.auto_equip(item("ring")).unwrap();
        let (sword, shield) = (item("short_sword").name, item("buckler").name);
        assert_eq!(names(&inv, "short_sword"), [[sword.clone()]]);
        assert_eq!(names(&inv, "buckler"), [[shield.clone()]]);
        assert_eq!(names(&inv, "short_bow"), [[sword, shield]], "both hands");
        assert!(names(&inv, "ring").is_empty(), "a finger is free");
        inv.auto_equip(item("ring")).unwrap();
        assert_eq!(names(&inv, "ring").len(), 2, "one or the other");
        assert!(names(&inv, "potion_of_healing").is_empty());
    }

    #[test]
    fn gold_tops_up_piles_then_starts_new_ones() {
        let mut inv = Inventory::new();
        assert_eq!(inv.add_gold(4000), 0);
        assert_eq!(inv.grid()[0].cell, (9, 3), "bottom right first");
        assert_eq!(inv.add_gold(3000), 0);
        assert_eq!(inv.grid().len(), 2);
        assert_eq!(inv.grid()[0].item.value, MAX_GOLD);
        assert_eq!(inv.grid()[1].item.value, 2000);
        assert_eq!(inv.gold(), 7000);
        assert!(inv.take_gold(2500));
        assert_eq!(inv.gold(), 4500);
        assert!(!inv.take_gold(5000));
        assert_eq!(inv.gold(), 4500);
    }

    #[test]
    fn splitting_a_pile_keeps_the_rest() {
        let mut inv = Inventory::new();
        inv.add_gold(150);
        let cell = inv.grid()[0].cell;
        assert!(inv.split_gold(cell, 0).is_none());
        assert_eq!(inv.split_gold(cell, 40).map(|g| g.value), Some(40));
        assert_eq!(inv.gold(), 110);
        assert_eq!(inv.split_gold(cell, 999).map(|g| g.value), Some(110));
        assert!(inv.grid().is_empty());
        assert!(inv.split_gold(cell, 1).is_none(), "nothing there any more");
    }

    #[test]
    fn a_full_inventory_leaves_gold_behind() {
        let mut inv = Inventory::new();
        assert_eq!(inv.add_gold(40 * MAX_GOLD + 123), 123);
        assert!(inv.auto_place(item("potion_of_healing")).is_err());
    }

    #[test]
    fn dropping_on_one_item_swaps_but_not_on_two() {
        let mut inv = Inventory::new();
        inv.put_in_grid(item("short_sword"), (0, 0)).unwrap();
        inv.put_in_grid(item("short_sword"), (1, 0)).unwrap();
        // A 2 × 3 armor over both swords can't go.
        assert!(inv.put_in_grid(item("full_plate_mail"), (0, 0)).is_err());
        // Over just one, it swaps.
        let back = inv.put_in_grid(item("full_plate_mail"), (1, 0)).unwrap();
        assert_eq!(back.unwrap().data().id, "short_sword");
        // Gold on gold adds up.
        inv.add_gold(4000);
        let pile = inv.grid().iter().find(|g| g.item.is_gold()).unwrap().cell;
        let left = inv.put_in_grid(Item::gold(1500), pile).unwrap();
        assert_eq!(left.unwrap().value, 500);
    }

    #[test]
    fn hands_take_a_weapon_and_a_shield() {
        let mut inv = Inventory::new();
        let sword = item("short_sword");
        assert_eq!(inv.auto_equip(sword).unwrap(), BodySlot::LeftHand);
        assert_eq!(
            inv.auto_equip(item("buckler")).unwrap(),
            BodySlot::RightHand
        );
        assert!(inv.auto_equip(item("short_sword")).is_err(), "hands full");
        // A second sword dropped on the shield's hand replaces the sword.
        let off = inv
            .wear(item("club"), BodySlot::RightHand)
            .unwrap()
            .unwrap();
        assert_eq!(off.data().id, "short_sword");
        assert_eq!(inv.body(BodySlot::LeftHand).unwrap().data().id, "club");
        // A two-handed weapon sends the shield to the grid and gives back
        // the club.
        let off = inv
            .wear(item("great_axe"), BodySlot::LeftHand)
            .unwrap()
            .unwrap();
        assert_eq!(off.data().id, "club");
        assert_eq!(inv.grid()[0].item.data().id, "buckler");
        assert!(inv.body(BodySlot::RightHand).is_none());
        // A shield then takes the two-hander's place.
        let off = inv
            .wear(item("buckler"), BodySlot::RightHand)
            .unwrap()
            .unwrap();
        assert_eq!(off.data().id, "great_axe");
    }

    #[test]
    fn belt_takes_small_usable_items_only() {
        let mut inv = Inventory::new();
        assert!(inv.auto_belt(item("potion_of_healing")).is_ok());
        assert!(inv.auto_belt(item("short_sword")).is_err());
        assert!(inv.auto_belt(Item::gold(10)).is_err());
        assert_eq!(inv.belt(0).unwrap().data().id, "potion_of_healing");
    }

    #[test]
    fn items_wear_down_and_break() {
        let mut inv = Inventory::new();
        let mut sword = item("short_sword");
        sword.durability = 2;
        inv.auto_equip(sword).unwrap();
        assert_eq!(inv.striking_item(), Some(BodySlot::LeftHand));
        assert!(!inv.wear_down(BodySlot::LeftHand));
        assert!(inv.wear_down(BodySlot::LeftHand));
        assert!(inv.body(BodySlot::LeftHand).is_none());
    }
}
