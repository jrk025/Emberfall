//! Shrines: the 26 kinds (34 in Hellfire), which can appear on a level, and
//! what using one does. Effects on the hero are applied here; effects on
//! the level (a Nova, revealing the map…) are returned as a
//! [`ShrineEffect`]. See "Shrines" in `docs/mechanics/objects.md`. The
//! messages are our own words.

use crate::character::{Character, Class, MAX_SPELL_LEVEL, POINT, Stat};
use crate::item::{Item, rnd};
use crate::item_data::{self, ItemKind, Misc};
use crate::object::ShrineKind;
use crate::rng::{Dice, Rng};
use crate::spell::Spell;

/// One kind of shrine.
struct ShrineData {
    name: &'static str,
    /// Deepest level it appears on.
    deepest: u8,
    /// Shows up in single player.
    single_player: bool,
    /// What it did, in our words.
    message: &'static str,
}

const fn shrine(name: &'static str, message: &'static str) -> ShrineData {
    ShrineData {
        name,
        deepest: 24,
        single_player: true,
        message,
    }
}

/// Diablo's shrines in the original's order (their numbers are saved in
/// objects).
const SHRINES: [ShrineData; 34] = [
    shrine(
        "Mysterious",
        "Your stats shift: all drop by one, one rises by six.",
    ),
    shrine(
        "Hidden",
        "Your worn gear grows tougher, but one piece weakens.",
    ),
    shrine("Gloomy", "Your armor hardens, your weapons dull."),
    shrine("Weird", "Your weapons grow sharper."),
    shrine("Magical", "A mana shield surrounds you."),
    shrine("Stone", "Your staves are recharged."),
    shrine("Religious", "Your items are repaired."),
    ShrineData {
        name: "Enchanted",
        deepest: 8,
        single_player: true,
        message: "Your spells grow stronger, but one weakens.",
    },
    shrine("Thaumaturgic", "The chests on this level close again."),
    shrine(
        "Fascinating",
        "You learn more of Firebolt, at a cost in mana.",
    ),
    shrine(
        "Cryptic",
        "Fire bursts around you and your mana is restored.",
    ),
    shrine("Magical", "A mana shield surrounds you."),
    shrine("Eldritch", "Your potions turn to rejuvenation."),
    shrine("Eerie", "Your magic grows."),
    shrine("Divine", "You are restored, and potions appear."),
    shrine("Holy", "You are thrown elsewhere."),
    shrine(
        "Sacred",
        "You learn more of Charged Bolt, at a cost in mana.",
    ),
    shrine("Spiritual", "Gold fills your pack."),
    ShrineData {
        name: "Spooky",
        deepest: 16,
        single_player: false,
        message: "Nothing happens.",
    },
    shrine("Abandoned", "Your dexterity grows."),
    shrine("Creepy", "Your strength grows."),
    shrine("Quiet", "Your vitality grows."),
    shrine("Secluded", "The whole level is revealed on your map."),
    shrine("Ornate", "You learn more of Holy Bolt, at a cost in mana."),
    shrine("Glimmering", "Your magic items are identified."),
    ShrineData {
        name: "Tainted",
        deepest: 16,
        single_player: false,
        message: "Nothing happens.",
    },
    // From here on only in Hellfire.
    shrine("Oily", "You grow at what you do best, but flames rise."),
    shrine(
        "Glowing",
        "Your magic grows, but you forget some of the past.",
    ),
    shrine("Mendicant's", "Half of your gold becomes experience."),
    shrine(
        "Sparkling",
        "You learn much, but the air bursts with light.",
    ),
    shrine("Town", "A way home opens."),
    shrine("Shimmering", "Your mana is restored."),
    shrine("Solar", "The sun lends you some of its strength."),
    shrine("Murphy's", "What could go wrong did."),
];

/// How many of them Diablo has.
const IN_DIABLO: i32 = 26;

/// The Thaumaturgic shrine (never picked for goat shrines and cauldrons).
pub const THAUMATURGIC: ShrineKind = 8;

/// The shrine's name ("Mysterious" …).
pub fn name(kind: ShrineKind) -> &'static str {
    SHRINES.get(usize::from(kind)).map_or("Strange", |s| s.name)
}

/// What the shrine did, in our own words.
pub fn message(kind: ShrineKind) -> &'static str {
    SHRINES.get(usize::from(kind)).map_or("", |s| s.message)
}

/// A shrine kind that can appear on dungeon level `depth` in single
/// player, picked the original's way.
pub fn random_shrine(depth: u8, rng: &mut Rng) -> ShrineKind {
    loop {
        let count = if rng.hellfire() {
            SHRINES.len() as i32
        } else {
            IN_DIABLO
        };
        let kind = rnd(rng, count) as ShrineKind;
        let data = &SHRINES[usize::from(kind)];
        if depth <= data.deepest && data.single_player {
            return kind;
        }
    }
}

/// The shrine a goat shrine or cauldron gives: as [`random_shrine`], but
/// never Thaumaturgic.
pub fn random_effect(depth: u8, rng: &mut Rng) -> ShrineKind {
    loop {
        let kind = random_shrine(depth, rng);
        if kind != THAUMATURGIC {
            return kind;
        }
    }
}

/// What a shrine does beyond the hero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShrineEffect {
    /// Mana Shield goes up (spell level given).
    ManaShield(i32),
    /// A Nova bursts from the hero (spell level given).
    Nova(i32),
    /// The hero is thrown somewhere else nearby (Phasing).
    Phasing,
    /// The whole automap is explored.
    RevealMap,
    /// Every opened chest on the level closes again with new contents.
    CloseChests,
    /// Flames grow from the shrine, doing so many points of damage.
    Flames(i32),
    /// Light bursts from the shrine, doing so much damage in 64ths.
    Flash(i32),
    /// A town portal opens.
    Portal,
    /// These two potions drop next to the shrine.
    Potions([&'static str; 2]),
}

/// Applies shrine `kind` to `hero` on a level of `theme_number` (1
/// Cathedral … 4 Hell) and dungeon level `depth`. Returns what the world
/// still has to do.
pub fn apply(
    kind: ShrineKind,
    hero: &mut Character,
    depth: u8,
    theme_number: i32,
    rng: &mut Rng,
) -> Option<ShrineEffect> {
    let spell_level = 2 * theme_number;
    match kind {
        0 => {
            for stat in Stat::ALL {
                hero.change_base_stat(stat, -1);
            }
            hero.change_base_stat(Stat::ALL[rnd(rng, 4) as usize], 6);
        }
        1 => hidden(hero, rng),
        2 => {
            for item in hero.inventory.all_items_mut() {
                match item.kind() {
                    ItemKind::Sword
                    | ItemKind::Axe
                    | ItemKind::Bow
                    | ItemKind::Mace
                    | ItemKind::Staff => {
                        item.damage.1 = (item.damage.1 - 1).max(item.damage.0);
                    }
                    ItemKind::Shield
                    | ItemKind::Helm
                    | ItemKind::LightArmor
                    | ItemKind::MediumArmor
                    | ItemKind::HeavyArmor => item.armor += 2,
                    _ => {}
                }
            }
        }
        3 => {
            for item in hero.inventory.all_items_mut() {
                if matches!(
                    item.kind(),
                    ItemKind::Sword
                        | ItemKind::Axe
                        | ItemKind::Bow
                        | ItemKind::Mace
                        | ItemKind::Staff
                ) {
                    item.damage.1 += 1;
                }
            }
        }
        4 | 11 => return Some(ShrineEffect::ManaShield(spell_level)),
        5 => {
            for item in hero.inventory.all_items_mut() {
                if item.kind() == ItemKind::Staff {
                    item.charges = item.max_charges;
                }
            }
        }
        6 => {
            for item in hero.inventory.all_items_mut() {
                item.durability = item.max_durability;
            }
        }
        7 => enchanted(hero, rng),
        8 => return Some(ShrineEffect::CloseChests),
        9 => cost_of_wisdom(hero, Spell::Firebolt),
        10 => {
            hero.mana = hero.max_mana;
            return Some(ShrineEffect::Nova(spell_level));
        }
        12 => {
            for item in hero.inventory.all_items_mut() {
                let into = match item.data().misc {
                    Some(Misc::Healing | Misc::Mana) => "potion_of_rejuvenation",
                    Some(Misc::FullHealing | Misc::FullMana) => "potion_of_full_rejuvenation",
                    _ => continue,
                };
                *item = Item::known(item_data::base(into), rng);
            }
        }
        13 => hero.change_base_stat(Stat::Magic, 2),
        14 => {
            hero.life = hero.max_life;
            hero.mana = hero.max_mana;
            let potions = if depth < 4 {
                ["potion_of_full_mana", "potion_of_full_healing"]
            } else {
                ["potion_of_full_rejuvenation", "potion_of_full_rejuvenation"]
            };
            return Some(ShrineEffect::Potions(potions));
        }
        15 => return Some(ShrineEffect::Phasing),
        16 => cost_of_wisdom(hero, Spell::ChargedBolt),
        17 => {
            // Every empty inventory cell gets a pile of gold.
            for y in 0..crate::inventory::GRID_HEIGHT {
                for x in 0..crate::inventory::GRID_WIDTH {
                    if hero.inventory.grid_item_at((x, y)).is_none() {
                        let amount = 5 * theme_number + rnd(rng, 10 * theme_number);
                        // The cell is free, so the pile always fits.
                        let _ = hero
                            .inventory
                            .put_in_grid(Item::gold(amount.max(1)), (x, y));
                    }
                }
            }
        }
        19 => hero.change_base_stat(Stat::Dexterity, 2),
        20 => hero.change_base_stat(Stat::Strength, 2),
        21 => hero.change_base_stat(Stat::Vitality, 2),
        22 => return Some(ShrineEffect::RevealMap),
        23 => cost_of_wisdom(hero, Spell::HolyBolt),
        24 => {
            for item in hero.inventory.all_items_mut() {
                if item.quality != crate::item::Quality::Normal {
                    item.identified = true;
                }
            }
        }
        26 => {
            let more: &[(Stat, i32)] = match hero.class.class {
                Class::Warrior => &[(Stat::Strength, 2)],
                Class::Rogue => &[(Stat::Dexterity, 2)],
                Class::Sorcerer => &[(Stat::Magic, 2)],
                Class::Monk => &[(Stat::Strength, 1), (Stat::Dexterity, 1)],
            };
            for &(stat, amount) in more {
                hero.change_base_stat(stat, amount);
            }
            hero.update_gear();
            return Some(ShrineEffect::Flames(2 * i32::from(depth) + 2));
        }
        27 => {
            hero.change_base_stat(Stat::Magic, (hero.exp / 1000).min(5) as i32);
            hero.exp = match hero.exp {
                0..=5000 => 0,
                exp => exp - exp / 20,
            };
        }
        28 => {
            let gold = hero.inventory.gold() / 2;
            hero.inventory.take_gold(gold);
            hero.gain_exp(hero.level, gold);
        }
        29 => {
            hero.gain_exp(hero.level, 1000 * i32::from(depth));
            return Some(ShrineEffect::Flash(3 * i32::from(depth) + 2));
        }
        30 => return Some(ShrineEffect::Portal),
        31 => hero.mana = hero.max_mana,
        // (The original goes by the time of day.)
        32 => hero.change_base_stat(Stat::ALL[rnd(rng, 4) as usize], 2),
        33 => murphys(hero, rng),
        _ => {} // Spooky and Tainted: multiplayer only
    }
    hero.update_gear();
    None
}

/// Hidden: every worn item with durability gets +10 (current and
/// maximum), then one random worn piece loses 20 of both (at least 1
/// left).
fn hidden(hero: &mut Character, rng: &mut Rng) {
    use crate::inventory::BodySlot;
    let wears = |item: &Item| {
        item.max_durability != crate::item::INDESTRUCTIBLE && item.max_durability != 0
    };
    let mut any = false;
    for slot in BodySlot::ALL {
        if let Some(item) = hero.inventory.body_mut(slot)
            && wears(item)
        {
            item.max_durability += 10;
            item.durability = (item.durability + 10).min(item.max_durability);
            any = true;
        }
    }
    if !any {
        return;
    }
    loop {
        let slot = BodySlot::ALL[rnd(rng, 7) as usize];
        if let Some(item) = hero.inventory.body_mut(slot)
            && wears(item)
        {
            item.durability = (item.durability - 20).max(1);
            item.max_durability = (item.max_durability - 20).max(1);
            return;
        }
    }
}

/// Murphy's: one of the worn things that wear loses half of what is left of
/// it, or else a third of the gold is gone.
fn murphys(hero: &mut Character, rng: &mut Rng) {
    for slot in crate::inventory::BodySlot::ALL {
        if let Some(item) = hero.inventory.body_mut(slot)
            && rnd(rng, 3) == 0
            && item.durability > 0
            && item.durability != crate::item::INDESTRUCTIBLE
        {
            item.durability = (item.durability / 2).max(1);
            return;
        }
    }
    hero.inventory.take_gold(hero.inventory.gold() / 3);
}

/// Enchanted: with two or more spells known, one known spell drops a
/// level and every other known one rises a level (up to 15).
fn enchanted(hero: &mut Character, rng: &mut Rng) {
    let known: Vec<usize> = (0..hero.spell_levels.len())
        .filter(|&i| hero.spell_levels[i] > 0)
        .collect();
    if known.len() < 2 {
        return;
    }
    let lower = known[rnd(rng, known.len() as i32) as usize];
    for &i in &known {
        if i != lower && hero.spell_levels[i] < MAX_SPELL_LEVEL {
            hero.spell_levels[i] += 1;
        }
    }
    hero.spell_levels[lower] = (hero.spell_levels[lower] - 1).max(0);
}

/// Fascinating, Sacred and Ornate: the spell is learned and gains two
/// levels (up to 15), and a tenth of the base maximum mana is lost.
fn cost_of_wisdom(hero: &mut Character, spell: Spell) {
    let level = &mut hero.spell_levels[spell.index()];
    *level = (*level + 2).min(MAX_SPELL_LEVEL);
    let base_max = hero.max_mana - hero.gear.mana;
    let loss = (base_max / 10).max(0);
    hero.max_mana -= loss;
    hero.mana -= loss;
    if hero.max_mana < POINT {
        hero.max_mana = hero.max_mana.max(0);
    }
    hero.mana = hero.mana.clamp(0, hero.max_mana.max(0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_player_never_gets_the_multiplayer_shrines() {
        let mut rng = Rng::new(1);
        let mut seen = [false; SHRINES.len()];
        for _ in 0..5000 {
            seen[usize::from(random_shrine(12, &mut rng))] = true;
        }
        assert!(!seen[18] && !seen[25], "no Spooky or Tainted");
        assert!(!seen[7], "no Enchanted below level 8");
        assert_eq!(seen.iter().filter(|&&s| s).count(), 23);
        for _ in 0..500 {
            assert_ne!(random_effect(3, &mut rng), THAUMATURGIC);
        }
    }

    #[test]
    fn stat_shrines_change_base_stats_within_limits() {
        let mut rng = Rng::new(2);
        let mut hero = Character::warrior();
        let life = hero.max_life;
        apply(21, &mut hero, 2, 1, &mut rng);
        assert_eq!(hero.base_stat(Stat::Vitality), 27);
        assert_eq!(
            hero.max_life,
            life + 4 * POINT,
            "two points of vitality, two life each"
        );
        apply(20, &mut hero, 2, 1, &mut rng);
        assert_eq!(hero.base_stat(Stat::Strength), 32);
        let before: i32 = Stat::ALL.iter().map(|&s| hero.base_stat(s)).sum();
        apply(0, &mut hero, 2, 1, &mut rng);
        let after: i32 = Stat::ALL.iter().map(|&s| hero.base_stat(s)).sum();
        assert_eq!(after, before - 4 + 6, "Mysterious: -1 each, +6 to one");
    }

    #[test]
    fn religious_repairs_and_eldritch_turns_potions() {
        let mut rng = Rng::new(3);
        let mut hero = Character::warrior();
        if let Some(sword) = hero
            .inventory
            .body_mut(crate::inventory::BodySlot::LeftHand)
        {
            sword.durability = 1;
        }
        apply(6, &mut hero, 2, 1, &mut rng);
        let sword = hero
            .inventory
            .body(crate::inventory::BodySlot::LeftHand)
            .unwrap();
        assert_eq!(sword.durability, sword.max_durability);
        apply(12, &mut hero, 2, 1, &mut rng);
        assert_eq!(
            hero.inventory.belt(0).unwrap().data().misc,
            Some(Misc::Rejuvenation)
        );
    }

    #[test]
    fn spiritual_fills_every_empty_cell_with_gold() {
        let mut rng = Rng::new(4);
        let mut hero = Character::warrior();
        let gold = hero.inventory.gold();
        apply(17, &mut hero, 2, 1, &mut rng);
        for y in 0..crate::inventory::GRID_HEIGHT {
            for x in 0..crate::inventory::GRID_WIDTH {
                assert!(hero.inventory.grid_item_at((x, y)).is_some());
            }
        }
        assert!(hero.inventory.gold() > gold);
    }

    #[test]
    fn cost_of_wisdom_teaches_and_costs_mana() {
        let mut rng = Rng::new(5);
        let mut hero = Character::warrior();
        let mana = hero.max_mana;
        apply(9, &mut hero, 2, 1, &mut rng);
        assert_eq!(hero.spell_level(Spell::Firebolt), 2);
        assert_eq!(hero.max_mana, mana - mana / 10);
    }
}
