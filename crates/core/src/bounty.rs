//! Cain's bounties (our own): slay so many monsters of one type, or bring
//! Cain a magic or unique item of a kind, for gold. What he asks for is
//! rolled again after every kill, and it gets harder with every bounty
//! done, without end. See `docs/mechanics/bounties.md`.

use crate::character::Character;
use crate::item::{Item, Quality};
use crate::item_data::ItemKind;
use crate::monster_data::monster_kinds;
use crate::rng::Rng;
use crate::spawn;

/// The most monsters one bounty asks for.
const MOST: u32 = 60;

/// The kinds of item Cain may ask for, with their names.
const ITEMS: [(ItemKind, &str); 12] = [
    (ItemKind::Ring, "RING"),
    (ItemKind::Amulet, "AMULET"),
    (ItemKind::Helm, "HELM"),
    (ItemKind::Shield, "SHIELD"),
    (ItemKind::Sword, "SWORD"),
    (ItemKind::Axe, "AXE"),
    (ItemKind::Mace, "MACE"),
    (ItemKind::Bow, "BOW"),
    (ItemKind::Staff, "STAFF"),
    (ItemKind::LightArmor, "LIGHT ARMOR"),
    (ItemKind::MediumArmor, "MEDIUM ARMOR"),
    (ItemKind::HeavyArmor, "HEAVY ARMOR"),
];

/// An item Cain wants brought to him.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Wanted {
    /// Its kind.
    pub kind: ItemKind,
    /// Magic or unique.
    pub quality: Quality,
}

/// One bounty: slay `count` monsters of type `kind`, or bring the item in
/// `bring`, for `gold`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Bounty {
    /// The monster type's id (empty for an item).
    pub kind: String,
    /// How many to slay (1 for an item).
    pub count: u32,
    /// The hero's kills of that type when they took it.
    pub from: u32,
    /// The reward.
    pub gold: u32,
    /// The item to bring instead of monsters to slay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bring: Option<Wanted>,
}

impl Bounty {
    /// The bounty Cain offers `hero` next. It changes with every kill the
    /// hero makes, and asks for more with every bounty they have done:
    /// monsters of the deepest level they have seen, or (one in three) an
    /// item, unique ones more often later on.
    pub fn offer(hero: &Character) -> Bounty {
        let done = hero.bounties_done;
        let depth = hero.deepest_level.clamp(1, crate::dungeon::DIABLO_DEPTH);
        let seed = 0x626f_756e_7479
            ^ u64::from(done) << 8
            ^ u64::from(depth)
            ^ u64::from(hero.kills.total()) << 24;
        let mut rng = Rng::new(seed);
        let harder = (10 + done) as f32 / 10.0;
        if done > 0 && rng.below(3) == 0 {
            let (kind, _) = ITEMS[rng.below(ITEMS.len() as u32) as usize];
            let unique_odds = match done {
                0..10 => 0,
                10..25 => 4,
                _ => 2,
            };
            let unique = unique_odds > 0 && rng.below(unique_odds) == 0;
            let quality = if unique {
                Quality::Unique
            } else {
                Quality::Magic
            };
            let gold = (300 + 100 * u32::from(depth)) as f32 * harder;
            let gold = if unique { gold * 4.0 } else { gold };
            return Bounty {
                kind: String::new(),
                count: 1,
                from: 0,
                gold: gold as u32,
                bring: Some(Wanted { kind, quality }),
            };
        }
        let kinds = spawn::level_kinds(depth, &mut rng, &[]);
        let kind = kinds[rng.below(kinds.len() as u32) as usize];
        let kind = monster_kinds()[kind].id.clone();
        // 80% to 120% of 5 + 3 for every bounty done.
        let count = ((5 + 3 * done) * (8 + rng.below(5)) / 10).clamp(3, MOST);
        let gold = (count * (20 + 15 * u32::from(depth))) as f32 * harder;
        Bounty {
            from: hero.kills.of(&kind),
            kind,
            count,
            gold: gold as u32,
            bring: None,
        }
    }

    /// The monster type's name.
    pub fn name(&self) -> &'static str {
        monster_kinds()
            .iter()
            .find(|k| k.id == self.kind)
            .map_or("", |k| k.name.as_str())
    }

    /// What it asks for, to show: the monster type or the item, in capitals.
    pub fn what(&self) -> String {
        match self.bring {
            Some(wanted) => {
                let name = ITEMS
                    .iter()
                    .find(|i| i.0 == wanted.kind)
                    .map_or("ITEM", |i| i.1);
                let quality = if wanted.quality == Quality::Unique {
                    "UNIQUE"
                } else {
                    "MAGIC"
                };
                format!("{quality} {name}")
            }
            None => self.name().to_uppercase(),
        }
    }

    /// How many the hero has slain of those it asks for.
    pub fn slain(&self, hero: &Character) -> u32 {
        hero.kills
            .of(&self.kind)
            .saturating_sub(self.from)
            .min(self.count)
    }

    /// Where in the inventory's grid an item it asks for is, if the hero
    /// carries one there. With several, the cheapest one, so Cain never
    /// takes the best of them.
    pub fn item_in_pack(&self, hero: &Character) -> Option<usize> {
        let wanted = self.bring?;
        let fits = |item: &Item| item.kind() == wanted.kind && item.quality == wanted.quality;
        let grid = hero.inventory.grid();
        (0..grid.len())
            .filter(|&i| fits(&grid[i].item))
            .min_by_key(|&i| grid[i].item.price())
    }

    /// Has the hero slain them all, or do they carry the item?
    pub fn is_done(&self, hero: &Character) -> bool {
        match self.bring {
            Some(_) => self.item_in_pack(hero).is_some(),
            None => self.slain(hero) == self.count,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounties_start_small_and_grow() {
        let mut hero = Character::warrior();
        let first = Bounty::offer(&hero);
        assert_eq!(first.count, 5);
        assert!(!first.name().is_empty());
        hero.deepest_level = 12;
        hero.bounties_done = 20;
        // Whatever the dice say, later ones ask for more and pay more.
        for kills in 0..50 {
            hero.kills.add("zombie");
            let later = Bounty::offer(&hero);
            assert!(later.gold > 5 * first.gold, "{later:?}");
            if later.bring.is_none() {
                assert!(later.count >= 52, "{kills} {later:?}");
            }
        }
    }

    #[test]
    fn offers_change_and_items_are_asked_for() {
        let mut hero = Character::warrior();
        hero.bounties_done = 30;
        let mut seen = Vec::new();
        for _ in 0..60 {
            hero.kills.add("zombie");
            seen.push(Bounty::offer(&hero));
        }
        let items = seen.iter().filter(|b| b.bring.is_some()).count();
        assert!((5..40).contains(&items), "{items}");
        assert!(
            seen.iter()
                .any(|b| b.bring.is_some_and(|w| w.quality == Quality::Unique))
        );
        assert!(seen.windows(2).any(|w| w[0] != w[1]));
        // The first bounty of all is always monsters.
        assert!(Bounty::offer(&Character::warrior()).bring.is_none());
    }

    #[test]
    fn an_item_bounty_is_done_while_the_item_is_in_the_pack() {
        let mut hero = Character::warrior();
        let base = crate::item_data::base("ring");
        let mut ring = Item::plain(base, 0, &mut Rng::new(1));
        let bounty = Bounty {
            kind: String::new(),
            count: 1,
            from: 0,
            gold: 500,
            bring: Some(Wanted {
                kind: ItemKind::Ring,
                quality: Quality::Magic,
            }),
        };
        assert_eq!(bounty.what(), "MAGIC RING");
        hero.inventory.auto_place(ring.clone()).unwrap();
        assert!(!bounty.is_done(&hero), "a plain ring is not enough");
        ring.quality = Quality::Magic;
        hero.inventory.auto_place(ring).unwrap();
        let found = bounty.item_in_pack(&hero).unwrap();
        assert_eq!(hero.inventory.grid()[found].item.quality, Quality::Magic);
        assert!(bounty.is_done(&hero));
    }

    #[test]
    fn cain_takes_the_cheapest_matching_item() {
        let mut hero = Character::warrior();
        let base = crate::item_data::base("ring");
        let mut ring = Item::plain(base, 0, &mut Rng::new(1));
        ring.quality = Quality::Magic;
        ring.identified = true;
        let mut good = ring.clone();
        good.magic_value = 9000;
        ring.magic_value = 300;
        hero.inventory.auto_place(good).unwrap();
        hero.inventory.auto_place(ring).unwrap();
        let bounty = Bounty {
            kind: String::new(),
            count: 1,
            from: 0,
            gold: 500,
            bring: Some(Wanted {
                kind: ItemKind::Ring,
                quality: Quality::Magic,
            }),
        };
        let found = bounty.item_in_pack(&hero).unwrap();
        assert_eq!(hero.inventory.grid()[found].item.price(), 300);
    }

    #[test]
    fn only_kills_after_taking_it_count() {
        let mut hero = Character::warrior();
        let bounty = Bounty::offer(&hero);
        hero.kills.add(&bounty.kind);
        let taken = Bounty::offer(&hero);
        assert_eq!(taken.slain(&hero), 0);
        for _ in 0..taken.count + 3 {
            hero.kills.add(&taken.kind);
        }
        assert_eq!(taken.slain(&hero), taken.count);
        assert!(taken.is_done(&hero));
    }
}
