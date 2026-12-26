//! What the info box says about the current spell. The spell book and the
//! spell list themselves are in `d1-ui`.

use d1_core::character::{Character, POINT};
use d1_core::spell::{Source, Spell};

/// What the info box says about the current spell. `key`: what the key of the
/// spell list is called.
pub fn description(hero: &Character, current: Option<(Spell, Source)>, key: &str) -> Vec<String> {
    let mut lines = vec!["CHOOSE A SPELL".to_string(), format!("KEY: {key}")];
    let Some((spell, source)) = current else {
        return lines;
    };
    let name = spell.name().to_uppercase();
    match source {
        Source::Known => {
            lines.push(format!("SPELL: {name}"));
            let mana = hero.mana_cost(spell) / POINT;
            lines.push(format!("LEVEL {}  MANA {mana}", hero.spell_level(spell)));
        }
        Source::Skill => lines.push(format!("SKILL: {name}")),
        Source::Staff => {
            lines.push(format!("STAFF: {name}"));
            let charges = hero.staff().map_or(0, |s| s.charges);
            lines.push(format!("CHARGES: {charges}"));
        }
        Source::Scroll(_) => lines.push(format!("SCROLL: {name}")),
    }
    lines
}
