//! Describing monsters in words: the info box while the mouse points at one
//! (see "Pointing at a monster" in `docs/mechanics/monsters.md`).

use d1_core::character::Kills;
use d1_core::monster::Monster;
use d1_core::monster_data::{MonsterClass, Resistance, Resists};

use crate::font::TextColor;

/// Kills of a type after which its resistances are known.
const KNOWS_RESISTANCES: u32 = 15;
/// Kills of a type after which its life is known.
const KNOWS_LIFE: u32 = 30;

/// How well it takes magic, fire and lightning (nothing is said of acid).
fn elements(resists: Resists) -> [(&'static str, Resistance); 3] {
    [
        ("Magic", resists.magic),
        ("Fire", resists.fire),
        ("Lightning", resists.lightning),
    ]
}

/// The kind of creature, which some weapons care about.
fn class_name(class: MonsterClass) -> &'static str {
    match class {
        MonsterClass::Undead => "Undead",
        MonsterClass::Demon => "Demon",
        MonsterClass::Animal => "Animal",
    }
}

/// Is there anything it takes as `wanted` says?
fn any(resists: Resists, wanted: Resistance) -> bool {
    elements(resists).iter().any(|(_, r)| *r == wanted)
}

/// The info box lines for `monster`: its name, its kind of creature, and
/// what the hero knows of
/// its kind from the `kills` so far. For a unique monster it only says
/// whether it has any resistances or immunities.
pub fn description(monster: &Monster, kills: &Kills) -> Vec<(String, TextColor)> {
    let resists = monster.resists();
    let class = class_name(monster.data().class);
    let white = |text: String| (text, TextColor::White);
    if monster.unique.is_some() {
        let some = |wanted, yes: &str, no: &str| {
            let text = if any(resists, wanted) { yes } else { no };
            white(text.to_string())
        };
        return vec![
            (monster.name().to_string(), TextColor::Gold),
            white(class.to_string()),
            some(
                Resistance::Resist,
                "Some Magic Resistances",
                "No Resistances",
            ),
            some(Resistance::Immune, "Some Magic Immunities", "No Immunities"),
        ];
    }
    let kind = monster.data();
    let killed = kills.of(&kind.id);
    let mut lines = vec![
        white(monster.name().to_string()),
        // Shares a line with the kills: the box holds only five lines.
        white(format!("{class}, total kills: {killed}")),
    ];
    if killed >= KNOWS_LIFE {
        let (least, most) = monster
            .difficulty()
            .life_range(kind.life_range(monster.of_hellfire));
        lines.push(white(format!("Hit Points: {least}-{most}")));
    }
    if killed >= KNOWS_RESISTANCES {
        let listed = |title: &str, wanted: Resistance| {
            let names: Vec<&str> = elements(resists)
                .into_iter()
                .filter(|(_, r)| *r == wanted)
                .map(|(name, _)| name)
                .collect();
            (!names.is_empty()).then(|| white(format!("{title}: {}", names.join(" "))))
        };
        let known = [
            listed("Resists", Resistance::Resist),
            listed("Immune", Resistance::Immune),
        ];
        if known.iter().all(Option::is_none) {
            lines.push(white("No magic resistance".to_string()));
        }
        lines.extend(known.into_iter().flatten());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use d1_core::difficulty::Difficulty;
    use d1_core::monster_data::monster_kinds;
    use d1_core::rng::Rng;
    use d1_core::unique_data::{unique_index, uniques};

    fn monster(id: &str) -> Monster {
        let kind = monster_kinds().iter().position(|k| k.id == id).unwrap();
        Monster::spawn(kind, (20, 20), &mut Rng::new(1))
    }

    fn texts(monster: &Monster, kills: &Kills) -> Vec<String> {
        let lines = description(monster, kills);
        lines.into_iter().map(|(text, _)| text).collect()
    }

    #[test]
    fn harder_games_have_other_numbers() {
        let mut zombie = monster("zombie");
        zombie.harden(Difficulty::Hell);
        let mut kills = Kills::default();
        (0..30).for_each(|_| kills.add("zombie"));
        assert!(texts(&zombie, &kills).contains(&"Hit Points: 208-212".to_string()));
    }

    fn unique(id: &str) -> Monster {
        let index = unique_index(id).unwrap();
        let mut m = monster(&uniques()[index].kind);
        m.make_unique(index);
        m
    }

    #[test]
    fn the_butcher_has_some_resistances_and_no_immunities() {
        let butcher = unique("the_butcher");
        assert_eq!(
            texts(&butcher, &Kills::default()),
            [
                "The Butcher",
                "Demon",
                "Some Magic Resistances",
                "No Immunities"
            ]
        );
        let lines = description(&butcher, &Kills::default());
        assert_eq!(lines[0].1, TextColor::Gold);
    }

    #[test]
    fn killing_many_tells_more() {
        let zombie = monster("zombie");
        let mut kills = Kills::default();
        assert_eq!(texts(&zombie, &kills), ["Zombie", "Undead, total kills: 0"]);
        for _ in 0..14 {
            kills.add("zombie");
        }
        assert_eq!(texts(&zombie, &kills).len(), 2);
        kills.add("zombie");
        assert_eq!(
            texts(&zombie, &kills),
            ["Zombie", "Undead, total kills: 15", "Immune: Magic"]
        );
        for _ in 0..15 {
            kills.add("zombie");
        }
        // The table's 4-7, halved.
        assert_eq!(
            texts(&zombie, &kills),
            [
                "Zombie",
                "Undead, total kills: 30",
                "Hit Points: 2-3",
                "Immune: Magic"
            ]
        );
        // Nothing is known yet about the other kinds.
        assert_eq!(texts(&monster("fallen_one_spear"), &kills).len(), 2);
    }
}
