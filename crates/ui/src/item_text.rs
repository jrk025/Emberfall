//! Describing items in words: the info box, the stores and the box with a
//! unique item's powers. The wording is our own.

use d1_core::character::Character;
use d1_core::item::{Item, Quality};
use d1_core::item_data::{Oil, Power, PowerKind, item_tables};

use crate::font::TextColor;
use crate::spell_list::counted;

/// The color of an item's name.
pub fn quality_color(item: &Item) -> TextColor {
    match item.quality {
        Quality::Normal => TextColor::White,
        Quality::Magic => TextColor::Blue,
        Quality::Unique => TextColor::Gold,
    }
}

/// Damage or armor, and durability, if it has any.
fn numbers(item: &Item) -> Option<String> {
    let mut numbers = Vec::new();
    if item.damage.1 > 0 {
        numbers.push(format!("DAMAGE: {}-{}", item.damage.0, item.damage.1));
    }
    if item.armor > 0 {
        numbers.push(format!("ARMOR: {}", item.armor));
    }
    if item.wears() {
        numbers.push(format!("DUR: {}/{}", item.durability, item.max_durability));
    } else if item.max_durability > 0 {
        numbers.push("INDESTRUCTIBLE".to_string());
    }
    (!numbers.is_empty()).then(|| numbers.join("  "))
}

/// The stats it needs, if any.
fn needs(item: &Item) -> Option<String> {
    let n = item.needs;
    let needs: Vec<String> = [(n.strength, "STR"), (n.magic, "MAG"), (n.dexterity, "DEX")]
        .into_iter()
        .filter(|(value, _)| *value > 0)
        .map(|(value, name)| format!("{value} {name}"))
        .collect();
    (!needs.is_empty()).then(|| format!("REQUIRED: {}", needs.join(" ")))
}

fn charges(item: &Item) -> Option<String> {
    (item.max_charges > 0).then(|| format!("CHARGES: {}/{}", item.charges, item.max_charges))
}

/// What an oil is good for.
fn oil_text(oil: Oil) -> String {
    let text = match oil {
        Oil::Accuracy => "A WEAPON HITS A LITTLE MORE OFTEN",
        Oil::Mastery => "A WEAPON HITS MORE OFTEN",
        Oil::Sharpness => "A WEAPON'S MOST DAMAGE GOES UP",
        Oil::Death => "A WEAPON'S DAMAGE GOES UP (NO BOWS)",
        Oil::Skill => "AN ITEM NEEDS LOWER STATS",
        Oil::Blacksmith => "REPAIRS A PART OF AN ITEM",
        Oil::Fortitude => "AN ITEM LASTS LONGER",
        Oil::Permanence => "AN ITEM NEVER WEARS OUT",
        Oil::Hardening => "ARMOR GETS A LITTLE BETTER",
        Oil::Imperviousness => "ARMOR GETS BETTER",
    };
    text.to_string()
}

/// What the prefix and suffix do, once identified.
fn affix_powers(item: &Item) -> Vec<String> {
    if !item.identified {
        return Vec::new();
    }
    let tables = item_tables();
    let prefix = item.prefix.map(|i| &tables.prefixes[i]);
    let suffix = item.suffix.map(|i| &tables.suffixes[i]);
    let affixes = prefix.into_iter().chain(suffix);
    affixes.filter_map(|a| power_text(item, a.power)).collect()
}

/// The lines describing `item` in the info box: name, numbers, charges,
/// powers and what it needs.
pub fn description(hero: &Character, item: &Item) -> Vec<(String, TextColor)> {
    let mut lines = vec![(item.shown_name().to_uppercase(), quality_color(item))];
    if item.is_gold() {
        lines[0].0 = format!("{} GOLD PIECES", item.value);
        return lines;
    }
    let mut white = |text: String| lines.push((text, TextColor::White));
    item.oil.map(oil_text).into_iter().for_each(&mut white);
    numbers(item).into_iter().for_each(&mut white);
    charges(item).into_iter().for_each(&mut white);
    affix_powers(item).into_iter().for_each(&mut white);
    if item.quality != Quality::Normal && !item.identified {
        lines.push(("NOT IDENTIFIED".to_string(), TextColor::Red));
    }
    if let Some(needs) = needs(item) {
        let color = if hero.can_use(item) {
            TextColor::White
        } else {
            TextColor::Red
        };
        lines.push((needs, color));
    }
    lines
}

/// The one or two lines under an item's name in a store: powers and
/// charges, then numbers and needs.
pub fn store_lines(item: &Item) -> Vec<String> {
    let mut first = affix_powers(item);
    first.extend(charges(item));
    let needs = needs(item).unwrap_or_else(|| "NOTHING REQUIRED".to_string());
    let second = numbers(item).into_iter().chain([needs]);
    let mut lines = Vec::new();
    if !first.is_empty() {
        lines.push(first.join(",  "));
    }
    lines.push(second.collect::<Vec<_>>().join("  "));
    lines
}

/// The powers of an identified unique item, one per line.
pub fn unique_powers(item: &Item) -> Vec<String> {
    let unique = item.unique.filter(|_| item.identified);
    let powers = unique.map(|i| &item_tables().uniques[i].powers);
    powers
        .into_iter()
        .flatten()
        .filter_map(|&power| power_text(item, power))
        .collect()
}

/// What changes if the hero wears `new` instead of all of `old`: better in
/// blue, worse in red. Powers of unidentified items are left out, so they
/// stay hidden.
pub fn changes(new: &Item, old: &[&Item]) -> Vec<(String, TextColor)> {
    let before = old.iter().map(|item| worth(item));
    let before = before.fold([0.0; VALUES.len()], |mut sum, item| {
        sum.iter_mut().zip(item).for_each(|(s, v)| *s += v);
        sum
    });
    let values = VALUES.iter().zip(worth(new)).zip(before);
    values
        .filter_map(|((name, now), before)| {
            let more = ((now - before) * 10.0).round() / 10.0;
            let (name, unit) = name.split_once('%').map_or((*name, ""), |(n, _)| (n, "%"));
            let better = (more > 0.0) != (name == DAMAGE_TAKEN);
            let color = if better {
                TextColor::Blue
            } else {
                TextColor::Red
            };
            (more != 0.0).then(|| (format!("{name}: {more:+}{unit}"), color))
        })
        .collect()
}

/// The same in few lines: what `new` would take the place of, then
/// everything better and everything worse.
pub fn short_changes(new: &Item, old: &[&Item]) -> Vec<(String, TextColor)> {
    let names: Vec<String> = old.iter().map(|i| i.shown_name().to_uppercase()).collect();
    let mut lines = vec![(
        format!("INSTEAD OF {}", names.join(" AND ")),
        TextColor::White,
    )];
    let changes = changes(new, old);
    for wanted in [TextColor::Blue, TextColor::Red] {
        let alike = changes.iter().filter(|(_, color)| *color == wanted);
        let texts: Vec<&str> = alike.map(|(text, _)| text.as_str()).collect();
        if !texts.is_empty() {
            lines.push((texts.join("  "), wanted));
        }
    }
    if changes.is_empty() {
        lines.push((NO_CHANGE.to_string(), TextColor::Grey));
    }
    lines
}

/// Said when two items are equally good.
pub(crate) const NO_CHANGE: &str = "NOTHING CHANGES";
const DAMAGE_TAKEN: &str = "DAMAGE TAKEN";
/// What [`worth`] counts, in its order; % at the end goes behind the number.
const VALUES: [&str; 18] = [
    "DAMAGE",
    "ARMOR",
    "TO HIT%",
    "STRENGTH",
    "MAGIC",
    "DEXTERITY",
    "VITALITY",
    "LIFE",
    "MANA",
    "RESIST FIRE%",
    "RESIST LIGHTNING%",
    "RESIST MAGIC%",
    "FIRE DAMAGE",
    "LIGHTNING DAMAGE",
    "SPELL LEVELS",
    DAMAGE_TAKEN,
    "STEALS LIFE%",
    "LIGHT RADIUS%",
];

/// `item` as numbers; damage is the average hit.
fn worth(item: &Item) -> [f32; VALUES.len()] {
    let b = if item.powers_work() {
        item.bonuses
    } else {
        Default::default()
    };
    let middle = |(low, high): (i32, i32)| (low + high) as f32 / 2.0;
    let more = |value: f32, percent: i32| value * (100 + percent) as f32 / 100.0;
    let whole = |value: i32| value as f32;
    [
        more(middle(item.damage), b.damage_percent) + whole(b.damage_added),
        more(whole(item.armor), b.armor_percent).floor(),
        whole(b.to_hit),
        whole(b.stats[0]),
        whole(b.stats[1]),
        whole(b.stats[2]),
        whole(b.stats[3]),
        whole(b.life),
        whole(b.mana),
        whole(b.resists[0]),
        whole(b.resists[1]),
        whole(b.resists[2]),
        middle(b.fire_damage) + middle(b.fire_arrows),
        middle(b.lightning_damage) + middle(b.lightning_arrows),
        whole(b.spell_levels),
        whole(b.damage_taken),
        whole(b.steal_life),
        whole(10 * b.light),
    ]
}

/// "5" or "2-6".
fn range((low, high): (i32, i32)) -> String {
    if low == high {
        low.to_string()
    } else {
        format!("{low}-{high}")
    }
}

/// What `power` does on `item`, with the numbers the item rolled.
fn power_text(item: &Item, power: Power) -> Option<String> {
    use PowerKind as P;
    let b = &item.bonuses;
    let resist = |name: &str, value: i32| {
        let most = if value >= 75 { " MAX" } else { "" };
        format!("RESIST {name}: {:+}%{most}", value.min(75))
    };
    let stat = |index: usize, name: &str| format!("{:+} {name}", b.stats[index]);
    Some(match power.kind {
        P::ToHit | P::ToHitCurse => format!("TO HIT: {:+}%", b.to_hit),
        P::DamagePercent | P::DamagePercentCurse => format!("DAMAGE: {:+}%", b.damage_percent),
        P::ToHitAndDamagePercent | P::ToHitAndDamagePercentCurse => {
            format!("TO HIT: {:+}%, DAMAGE: {:+}%", b.to_hit, b.damage_percent)
        }
        P::ArmorPercent | P::ArmorPercentCurse => format!("ARMOR: {:+}%", b.armor_percent),
        P::SetArmor | P::ArmorCurse => format!("ARMOR CLASS: {}", item.armor),
        P::FireResist => resist("FIRE", b.resists[0]),
        P::LightningResist => resist("LIGHTNING", b.resists[1]),
        P::MagicResist => resist("MAGIC", b.resists[2]),
        P::AllResists => resist("ALL", b.resists[0]),
        P::SpellLevels => format!("SPELL LEVELS: {:+}", b.spell_levels),
        P::Charges => "MORE CHARGES".into(),
        P::Spell => {
            let spell = item.spell.and_then(d1_core::spell::Spell::from_index)?;
            let name = spell.name().to_uppercase();
            counted(item.max_charges, &format!("{name} CHARGE"))
        }
        P::FireDamage => format!("FIRE DAMAGE: {}", range(b.fire_damage)),
        P::LightningDamage => format!("LIGHTNING DAMAGE: {}", range(b.lightning_damage)),
        P::FireArrows => format!("FIRE ARROWS: {}", range(b.fire_arrows)),
        P::LightningArrows => format!("LIGHTNING ARROWS: {}", range(b.lightning_arrows)),
        P::Strength | P::StrengthCurse => stat(0, "STRENGTH"),
        P::Magic | P::MagicCurse => stat(1, "MAGIC"),
        P::Dexterity | P::DexterityCurse => stat(2, "DEXTERITY"),
        P::Vitality | P::VitalityCurse => stat(3, "VITALITY"),
        P::AllAttributes | P::AllAttributesCurse => stat(0, "TO EVERY STAT"),
        P::DamageTaken | P::DamageTakenCurse => {
            format!("DAMAGE TAKEN: {:+}", b.damage_taken)
        }
        P::Life | P::LifeCurse => format!("LIFE: {:+}", b.life),
        P::Mana | P::ManaCurse => format!("MANA: {:+}", b.mana),
        P::Durability => "LASTS LONGER".into(),
        P::DurabilityCurse => "WEARS OUT SOONER".into(),
        P::Indestructible => "INDESTRUCTIBLE".into(),
        P::LightRadius | P::LightRadiusCurse => format!("LIGHT RADIUS: {:+}%", 10 * b.light),
        P::Graphic => return None,
        P::Thorns => "ATTACKERS TAKE 1-3 DAMAGE".into(),
        P::NoMana => "TAKES ALL YOUR MANA".into(),
        P::HalfTrapDamage => "TRAPS HURT HALF AS MUCH".into(),
        P::Knockback => "KNOCKS ENEMIES BACK".into(),
        P::StealMana => format!("STEALS {}% MANA", b.steal_mana),
        P::StealLife => format!("STEALS {}% LIFE", b.steal_life),
        P::ArmorPiercing => "PIERCES ARMOR".into(),
        P::FastAttack => {
            let speeds = ["QUICK", "FAST", "FASTER", "FASTEST"];
            let speed = speeds[(b.attack_speed - 1).clamp(0, 3) as usize];
            format!("{speed} ATTACK")
        }
        P::FastHitRecovery => {
            let speeds = ["FAST", "FASTER", "FASTEST"];
            let speed = speeds[(b.recovery_speed - 1).clamp(0, 2) as usize];
            format!("{speed} RECOVERY FROM HITS")
        }
        P::FastBlock => "FAST BLOCK".into(),
        P::DamageAdded => format!("{:+} DAMAGE", b.damage_added),
        P::RandomArrowSpeed => "ARROWS FLY AT RANDOM SPEEDS".into(),
        P::SetDamage => "UNUSUAL DAMAGE".into(),
        P::SetDurability => "UNUSUAL DURABILITY".into(),
        P::NoStrengthNeeded => "NEEDS NO STRENGTH".into(),
        P::OneHanded => "NEEDS ONLY ONE HAND".into(),
        P::TripleDamageVsDemons => "TRIPLE DAMAGE TO DEMONS".into(),
        P::ZeroResists => "ALL RESISTANCES ARE 0".into(),
        P::DrainLife => "SLOWLY DRAINS YOUR LIFE".into(),
        P::RandomStealLife => "STEALS SOME LIFE".into(),
        P::FireResistCurse => resist("FIRE", b.resists[0]),
        P::LightningResistCurse => resist("LIGHTNING", b.resists[1]),
        P::MagicResistCurse => resist("MAGIC", b.resists[2]),
        P::RandomDamage => "0 TO 600% DAMAGE".into(),
        P::Crystalline => format!("DAMAGE: {:+}%, BREAKS SOONER", b.damage_percent),
        P::Doubles => format!(
            "TO HIT: {:+}%, DAMAGE: {:+}%, MAY DOUBLE ENEMIES",
            b.to_hit, b.damage_percent
        ),
        P::Devastation => "SOMETIMES TRIPLE DAMAGE".into(),
        P::Decay => format!("DAMAGE: {:+}%, LESS EVERY HIT", b.damage_percent),
        P::Peril => "DOUBLE DAMAGE, ALSO HURTS YOU".into(),
        P::MoreArrows => "THREE ARROWS AT ONCE".into(),
        P::FireballArrows => format!("FIREBALLS: {}", range(b.hellfire.bolt_damage)),
        P::LightningBoltArrows => {
            format!("LIGHTNING BOLTS: {}", range(b.hellfire.bolt_damage))
        }
        P::ChargedBoltHits => {
            format!("CHARGED BOLTS: {}", range(b.hellfire.bolt_damage))
        }
        P::ArmorVsUndead => "+20 ARMOR AGAINST UNDEAD".into(),
        P::ArmorVsDemons => "+40 ARMOR AGAINST DEMONS".into(),
        P::ManaToLife => "50% MANA MOVED TO LIFE".into(),
        P::LifeToMana => "40% LIFE MOVED TO MANA".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use d1_core::item_data::base;
    use d1_core::rng::Rng;

    #[test]
    fn powers_show_once_identified() {
        let tables = item_tables();
        let mut rng = Rng::new(1);
        let mut ring = Item::known(base("ring"), &mut rng);
        let strength = |p: PowerKind| p == PowerKind::Strength;
        let index = tables.suffixes.iter().position(|a| strength(a.power.kind));
        ring.suffix = index;
        ring.quality = Quality::Magic;
        ring.identified = false;
        ring.bonuses.stats[0] = 4;
        assert_eq!(store_lines(&ring), ["NOTHING REQUIRED"]);
        ring.identified = true;
        assert_eq!(store_lines(&ring), ["+4 STRENGTH", "NOTHING REQUIRED"]);
    }

    #[test]
    fn changes_are_blue_for_better_and_red_for_worse() {
        let mut rng = Rng::new(1);
        let mut item = |id: &str| Item::known(base(id), &mut rng);
        let (mut old, mut new) = (item("short_sword"), item("short_sword"));
        old.damage = (2, 6);
        new.damage = (3, 8);
        old.bonuses.to_hit = 10;
        old.bonuses.damage_taken = -2;
        let lines = changes(&new, &[&old]);
        let expected = [
            ("DAMAGE: +1.5", TextColor::Blue),
            ("TO HIT: -10%", TextColor::Red),
            ("DAMAGE TAKEN: +2", TextColor::Red),
        ];
        assert_eq!(lines, expected.map(|(t, c)| (t.to_string(), c)));
        assert_eq!(short_changes(&new, &[&old]).len(), 3);
        assert_eq!(short_changes(&old, &[&old])[1].0, NO_CHANGE);
        // Unidentified powers stay hidden.
        new.quality = Quality::Magic;
        new.identified = false;
        new.bonuses.stats[0] = 9;
        assert!(changes(&new, &[&old]).iter().all(|l| !l.0.contains("STR")));
    }

    #[test]
    fn every_unique_item_has_lines_to_show() {
        let mut rng = Rng::new(1);
        for index in 0..item_tables().uniques.len() {
            let mut item = Item::unique_item(index, &mut rng);
            item.identified = true;
            let lines = unique_powers(&item);
            assert!((1..=6).contains(&lines.len()), "{}", item.magic_name);
        }
    }
}
