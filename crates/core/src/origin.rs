//! Where an item comes from: enough for the original to make it again (see
//! "Items" in `docs/mechanics/original-saves.md`).
//!
//! The original saves only an item's seed and source (who sold or dropped
//! it) and rolls the item again on load. So we roll all items with the
//! original's random numbers, each from its own seed.

use crate::item::{Item, Making, Quality};
use crate::item_data::{Affix, Misc, base, item_tables, spells};
use crate::rng::{Dice, Rng};
use crate::save::is_default;
use crate::shop;

/// The original's dice: Diablo's, or Hellfire's.
pub(crate) struct OriginalDice {
    pub seed: u32,
    pub hellfire: bool,
}

impl Dice for OriginalDice {
    fn roll(&mut self, n: i32) -> i32 {
        if n <= 0 {
            return 0;
        }
        self.skip();
        let number = (self.seed as i32).wrapping_abs();
        // The upper half is more random.
        let number = if n <= 0x7FFF { number >> 16 } else { number };
        number.rem_euclid(n)
    }

    fn skip(&mut self) {
        self.seed = self.seed.wrapping_mul(0x015A_4E35).wrapping_add(1);
    }

    fn hellfire(&self) -> bool {
        self.hellfire
    }
}

/// What the bits of [`Origin::made`] mean.
pub(crate) mod made {
    pub const LEVEL: u16 = 0x3F;
    pub const GOOD_ONLY: u16 = 1 << 6;
    pub const BY_UNIQUE_MONSTER: u16 = 1 << 7;
    pub const BY_MONSTER: u16 = 1 << 8;
    /// Both: a potion or scroll that lay in the dungeon.
    pub const USEFUL: u16 = BY_UNIQUE_MONSTER | BY_MONSTER;
    pub const UNIQUE: u16 = 1 << 9;
    pub const SMITH: u16 = 1 << 10;
    pub const PREMIUM: u16 = 1 << 11;
    pub const WIRT: u16 = 1 << 12;
    pub const WITCH: u16 = 1 << 13;
    pub const HEALER: u16 = 1 << 14;
}

/// How many seeds [`Origin::closest`] tries.
const TRIES: u32 = 20_000;

/// Where an item comes from. Plain things (gold, potions, what a hero starts
/// with) have none: there is nothing to roll.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Origin {
    /// The dice's seed.
    pub seed: u32,
    /// The item's level and who sold or dropped it, a bit for each.
    pub made: u16,
    /// It was made in Hellfire.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hellfire: bool,
}

impl Origin {
    /// A new item's origin: `made` at `level`.
    pub(crate) fn draw(made: u16, level: i32, rng: &mut Rng) -> Origin {
        Origin {
            seed: rng.next_u32(),
            made: made | level.clamp(0, i32::from(made::LEVEL)) as u16,
            hellfire: rng.hellfire(),
        }
    }

    /// The origin of unique item `unique`, for those that only a quest or a
    /// boss gives: its seed says which one it is.
    pub(crate) fn of_quest_unique(unique: usize, hellfire: bool) -> Origin {
        Origin {
            seed: unique as u32,
            made: made::UNIQUE | 1,
            hellfire,
        }
    }

    /// What the item is rolled with.
    pub(crate) fn dice(self) -> OriginalDice {
        OriginalDice {
            seed: self.seed,
            hellfire: self.hellfire,
        }
    }

    fn has(self, bit: u16) -> bool {
        self.made & bit != 0
    }

    fn level(self) -> i32 {
        i32::from(self.made & made::LEVEL)
    }

    /// A new item of the shop `made` (one of the shops' bits), whatever its
    /// price.
    pub(crate) fn sold(made: u16, level: i32, rng: &mut Rng) -> Item {
        let origin = Origin::draw(made, level, rng);
        let mut item = origin.shops_item().expect("this is one of the shops");
        item.origin = Some(origin);
        item
    }

    /// The item a shop made from this, if it was one.
    fn shops_item(self) -> Option<Item> {
        let make = match () {
            () if self.has(made::SMITH) => shop::any_smith_item,
            () if self.has(made::PREMIUM) => shop::any_premium_item,
            () if self.has(made::WIRT) => shop::any_wirt_item,
            () if self.has(made::WITCH) => shop::any_witch_item,
            () if self.has(made::HEALER) => shop::any_healer_item,
            () => return None,
        };
        Some(make(self.level(), &mut self.dice()))
    }

    /// Makes the item of base `base` with this origin, as good as new.
    pub(crate) fn make(self, base: usize) -> Item {
        let data = &item_tables().bases[base];
        let level = self.level();
        let dice = &mut self.dice();
        let plain = || Item::plain(base, level, &mut self.dice());
        let mut item = if self.made == 0 {
            // What a hero begins with, or a quest gives.
            return Item::first(base, dice);
        } else if data.misc == Some(Misc::Unique) {
            let mut quest = Item::plain(base, level / 2, dice);
            let unique = item_tables().uniques.get(self.seed as usize);
            if let Some(unique) = unique
                && data.equip.is_some()
                && data.unique_base.as_ref() == Some(&unique.base)
            {
                quest.make_unique(self.seed as usize, dice);
            }
            quest
        } else if self.hellfire && self.has(made::WITCH) && data.misc == Some(Misc::Book) {
            // The books Adria always has aren't picked, others are.
            dice.skip();
            Item::plain(base, level, dice)
        } else if !self.has(made::UNIQUE)
            && let Some(rolled) = self.shops_item()
        {
            // The shops' own potions and scrolls aren't rolled.
            if rolled.base == base { rolled } else { plain() }
        } else if self.made & made::USEFUL == made::USEFUL && !self.has(made::UNIQUE) {
            plain()
        } else {
            let making = Making {
                level,
                unique_chance: match () {
                    () if self.has(made::BY_UNIQUE_MONSTER) => 15,
                    () if self.has(made::BY_MONSTER) => 1,
                    () => 0,
                },
                good_only: self.has(made::GOOD_ONLY),
            };
            // If it didn't become a unique then, all were found already.
            let found = if self.has(made::UNIQUE) { 0 } else { u128::MAX };
            Item::roll(base, making, found, dice)
        };
        item.origin = Some(self);
        item
    }

    /// Finds an origin for `item` (which has none) that makes the original
    /// roll the same item, or a close one: the best of many seeds. `None`
    /// for plain items. In Hellfire the same seed makes a different item.
    pub(crate) fn closest(item: &Item, hellfire: bool) -> Option<Origin> {
        let as_new = |item: &Item| Item {
            identified: false,
            durability: 0,
            max_durability: 0,
            charges: 0,
            max_charges: 0,
            origin: None,
            ..item.clone()
        };
        let wanted = as_new(item);
        let mut dice = OriginalDice { seed: 0, hellfire };
        if item.is_gold() || wanted == as_new(&Item::first(item.base, &mut dice)) {
            return None;
        }
        if let Some(unique) = item.unique
            && item.data().misc == Some(Misc::Unique)
        {
            return Some(Origin::of_quest_unique(unique, hellfire));
        }
        let tables = item_tables();
        let affixes = || {
            let prefix = item.prefix.map(|i| &tables.prefixes[i]);
            prefix
                .into_iter()
                .chain(item.suffix.map(|i| &tables.suffixes[i]))
        };
        // The lowest level it can have been made at. That also keeps out the
        // uniques that would come before the wanted one.
        let spell = item.spell.map(|spell| &spells()[spell]);
        let spell = spell.and_then(|spell| match item.data().misc {
            Some(Misc::Book) => spell.book_level_in(hellfire),
            Some(Misc::Staff) => spell.staff_level,
            _ => None,
        });
        let unique = item.unique.map(|i| tables.uniques[i].level);
        let levels = affixes().map(|affix: &Affix| affix.level);
        let levels = levels.chain(unique).chain(spell.map(|level| 2 * level));
        let level = levels.max().unwrap_or(1).clamp(1, i32::from(made::LEVEL)) as u16;
        let made = match item.quality {
            Quality::Normal => made::BY_MONSTER | level,
            Quality::Magic if affixes().all(|affix| affix.good) => {
                made::BY_MONSTER | made::GOOD_ONLY | level
            }
            Quality::Magic => made::BY_MONSTER | level,
            // Unique monsters have them far more often, and four levels
            // sooner.
            Quality::Unique if level > 4 => {
                made::BY_UNIQUE_MONSTER | made::GOOD_ONLY | made::UNIQUE | (level - 4)
            }
            Quality::Unique => made::BY_MONSTER | made::GOOD_ONLY | made::UNIQUE | level,
        };
        // The best has the most of these in common, then the nearest price.
        let likeness = |other: &Item| {
            let same = [
                other.unique == item.unique,
                other.spell == item.spell,
                other.prefix == item.prefix,
                other.suffix == item.suffix,
                other.quality == item.quality,
            ];
            let same = same.into_iter().filter(|&same| same).count();
            let price = item.magic_value.abs_diff(other.magic_value);
            let armor = item.armor.abs_diff(other.armor);
            (same, std::cmp::Reverse((price, armor)))
        };
        // A unique that another one always comes before is never rolled.
        let hopeless = item.unique.is_some_and(|i| {
            let this = &tables.uniques[i];
            let mut later = tables.uniques[i + 1..].iter();
            later.any(|other| {
                let here = hellfire || !other.hellfire;
                here && other.base == this.base && other.level <= this.level
            })
        });
        let tries = if hopeless { TRIES / 100 } else { TRIES };
        let mut best = None;
        for seed in 0..tries {
            let origin = Origin {
                seed,
                made,
                hellfire,
            };
            let other = origin.make(item.base);
            if as_new(&other) == wanted {
                return Some(origin);
            }
            let likeness = likeness(&other);
            if best.is_none_or(|(most, _)| likeness > most) {
                best = Some((likeness, origin));
            }
        }
        best.map(|(_, origin)| origin)
    }
}

impl Making {
    /// The bits that say so in [`Origin::made`], without the level.
    pub(crate) fn bits(self) -> u16 {
        let by = match self.unique_chance {
            15 => made::BY_UNIQUE_MONSTER,
            0 => 0,
            _ => made::BY_MONSTER,
        };
        by | if self.good_only { made::GOOD_ONLY } else { 0 }
    }
}

/// A book that teaches spell number `spell`, whose books have `level`, as it
/// could lie in the dungeon.
pub(crate) fn book_of(spell: usize, level: i32, rng: &mut Rng) -> Item {
    let making = Making::monster(2 * level);
    loop {
        // About one in forty.
        let book = Item::make(base("book_1"), making, &mut 0, rng);
        if book.spell == Some(spell) {
            return book;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::{droppable, rnd};

    /// The original makes `item` again just as it is (but for the wear).
    fn comes_back(item: &Item) {
        let mut again = match item.origin {
            Some(origin) => origin.make(item.base),
            None => Item::first(
                item.base,
                &mut OriginalDice {
                    seed: 5,
                    hellfire: false,
                },
            ),
        };
        again.identified = item.identified;
        again.durability = item.durability;
        assert_eq!(&again, item);
    }

    #[test]
    fn drops_come_back_as_they_are() {
        let rng = &mut Rng::new(11);
        let mut found = 0;
        let bases = droppable(false, false, |_| true);
        let mut uniques = 0;
        for i in 0..6000 {
            let base = bases[rnd(rng, bases.len() as i32) as usize];
            let making = Making {
                level: 1 + i % 32,
                unique_chance: if i % 3 == 0 { 15 } else { 1 },
                good_only: i % 2 == 0,
            };
            let item = Item::make(base, making, &mut found, rng);
            // Few uniques are beyond the original's dice.
            let kept = item.origin.map(|origin| origin.make(base).unique);
            if item.unique.is_some() && kept != Some(item.unique) {
                continue;
            }
            comes_back(&item);
            uniques += usize::from(item.unique.is_some());
            // In another game, where no unique was found, it stays what it is.
            if let Some(origin) = item.origin
                && item.unique.is_none()
            {
                let there = Item::roll(base, making, 0, &mut origin.dice());
                assert_eq!(there.unique, None);
            }
        }
        assert!(uniques > 30, "only {uniques}");
    }

    #[test]
    fn what_shops_sell_comes_back() {
        for hellfire in [false, true] {
            let rng = &mut Rng::new(12).of_hellfire(hellfire);
            for level in 6..=16 {
                for made in [
                    made::SMITH,
                    made::PREMIUM,
                    made::WIRT,
                    made::WITCH,
                    made::HEALER,
                ] {
                    for _ in 0..20 {
                        comes_back(&Origin::sold(made, level, rng));
                    }
                }
            }
        }
        let rng = &mut Rng::new(12);
        let book = Item::spell_book("lightning", rng);
        assert_eq!(spells()[book.spell.unwrap()].id, "lightning");
        comes_back(&book);
    }

    #[test]
    fn every_unique_comes_back() {
        let rng = &mut Rng::new(13);
        let mut others = Vec::new();
        for (i, unique) in item_tables().uniques.iter().enumerate() {
            // Our own aren't in the original's files at all.
            if unique.hellfire || unique.ember {
                continue;
            }
            let item = Item::unique_item(i, rng);
            let origin = item
                .origin
                .or_else(|| Origin::closest(&item, false))
                .unwrap();
            let again = origin.make(item.base);
            if again.unique != Some(i) {
                others.push(unique.name.as_str());
            }
        }
        // The original can't keep these: another one for the same kind of
        // thing always comes before them.
        println!("{others:?}");
        assert!(others.len() < 12, "{others:?}");
    }

    #[test]
    fn older_items_find_one_like_them() {
        let rng = &mut Rng::new(14);
        let mut same = 0;
        for _ in 0..12 {
            let mut item = Origin::sold(made::PREMIUM, 12, rng);
            item.origin = None;
            let origin = Origin::closest(&item, false).unwrap();
            let again = origin.make(item.base);
            assert_eq!(again.quality, Quality::Magic);
            same += usize::from((again.prefix, again.suffix) == (item.prefix, item.suffix));
        }
        assert!(same >= 10, "only {same} with the same powers");
        assert_eq!(Origin::closest(&Item::gold(70), false), None);
        let club = Item::known(base("club"), rng);
        assert_eq!(Origin::closest(&club, false), None);
    }
}
