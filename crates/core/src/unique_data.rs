//! Diablo's unique monsters: the table in `data/uniques.ron` (see
//! `docs/mechanics/uniques.md`). A unique is a monster of an ordinary
//! type with its own name, colors, life, behavior, damage and
//! resistances, often with a pack of its own type around it.

use std::sync::OnceLock;

use serde::Deserialize;

use crate::monster_data::{Ai, Resists, kind_index, monster_kinds};

/// Our data file, built into the program.
const UNIQUES_RON: &str = include_str!("../../../data/uniques.ron");

/// The group placed with a unique.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Pack {
    /// None.
    None,
    /// Monsters of its type placed next to it that then go their own way.
    Independent,
    /// Monsters of its type that stay within a few squares of it.
    Leashed,
}

/// One unique monster.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct UniqueKind {
    /// Our id ("bonehead_keenaxe").
    pub id: String,
    /// Its name, shown over it.
    pub name: String,
    /// The id of its monster type in `data/monsters.ron`.
    pub kind: String,
    /// Its color look: `monsters\monsters\<recolor>.trn`.
    pub recolor: String,
    /// The dungeon level it lives on; 0 for those a quest places.
    pub level: u8,
    /// Life in points (halved in single player, at least 1).
    pub life: i32,
    /// Its behavior.
    pub ai: Ai,
    /// 0–3: higher acts more eagerly.
    pub intelligence: i32,
    /// Lowest and highest damage of its attacks, in points.
    pub damage: (i32, i32),
    /// Its resistances (they replace its type's).
    #[serde(default)]
    pub resists: Resists,
    /// The group that comes with it.
    pub pack: Pack,
    /// Its chance to hit, replacing its type's.
    #[serde(default)]
    pub to_hit: Option<i32>,
    /// Its armor, replacing its type's.
    #[serde(default)]
    pub armor: Option<i32>,
    /// The line it says to the hero before it fights (quests): an id in
    /// `data/speech.ron`.
    #[serde(default)]
    pub talk: Option<String>,
    /// Only appears with its quest.
    #[serde(default)]
    pub quest: bool,
}

impl UniqueKind {
    /// The index of its monster type.
    pub fn kind_index(&self) -> usize {
        kind_index(&self.kind).expect("unique kinds are checked by tests")
    }

    /// Its monster level: twice its dungeon level, or (quest monsters) its
    /// type's level + 5.
    pub fn monster_level(&self) -> i32 {
        if self.level != 0 {
            2 * i32::from(self.level)
        } else {
            monster_kinds()[self.kind_index()].level + 5
        }
    }

    /// The TRN file of its color look.
    pub fn recolor_file(&self) -> String {
        format!("monsters\\monsters\\{}.trn", self.recolor)
    }
}

/// All unique monsters, in the original order.
pub fn uniques() -> &'static [UniqueKind] {
    static UNIQUES: OnceLock<Vec<UniqueKind>> = OnceLock::new();
    UNIQUES
        .get_or_init(|| ron::from_str(UNIQUES_RON).expect("data/uniques.ron is checked by tests"))
}

/// The index of the unique with this `id`.
pub fn unique_index(id: &str) -> Option<usize> {
    uniques().iter().position(|u| u.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_reads_and_every_kind_exists() {
        let all = uniques();
        assert_eq!(all.len(), 98, "95 of Diablo, 3 of Hellfire");
        for u in all {
            assert!(
                kind_index(&u.kind).is_some(),
                "{}: no type {}",
                u.id,
                u.kind
            );
        }
        let mut ids: Vec<&str> = all.iter().map(|u| u.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), all.len(), "ids are unique");
    }

    #[test]
    fn spot_checks() {
        let bonehead = &uniques()[unique_index("bonehead_keenaxe").unwrap()];
        assert_eq!(bonehead.name, "Bonehead Keenaxe");
        assert_eq!(bonehead.level, 2);
        assert_eq!(bonehead.monster_level(), 4);
        assert_eq!(bonehead.life, 91);
        assert_eq!(bonehead.pack, Pack::Leashed);
        assert_eq!(bonehead.to_hit, Some(100));
        assert_eq!(bonehead.recolor_file(), "monsters\\monsters\\bhka.trn");
        let butcher = &uniques()[unique_index("the_butcher").unwrap()];
        assert!(butcher.quest);
        assert_eq!(butcher.level, 0);
        let gharbad = &uniques()[unique_index("gharbad_the_weak").unwrap()];
        assert!(gharbad.talk.as_deref() == Some("garbud1") && gharbad.quest);
        let boneripper = &uniques()[unique_index("boneripper").unwrap()];
        assert_eq!(boneripper.ai, Ai::Bat, "uniques can act unlike their type");
    }
}
