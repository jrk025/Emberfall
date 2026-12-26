//! The spell list (S, or a click on the spell icon): everything the hero
//! can cast as rows of large icons just above the control panel. See
//! `docs/mechanics/ui.md`.

use d1_core::character::{Character, POINT};
use d1_core::spell::{Source, Spell};
use d1_render::SpriteBatch;

use crate::Rect;
use crate::control_panel::ControlPanel;
use crate::spell_icons::{IconColor, SpellIcons};
use crate::{Font, TextColor};

/// Icon size.
const ICON: f32 = 56.0;
/// Icons in a row.
const COLUMNS: usize = 11;
/// Left edge of the leftmost icon and top of the lowest row, from the
/// control panel's corner.
const LEFT: f32 = 12.0;
const LOWEST_ROW: f32 = -72.0;

pub use d1_core::save::Hotkeys;

/// The hotkey (0 = F1) that picks `choice`.
pub fn hotkey_of(hotkeys: &Hotkeys, choice: (Spell, Source)) -> Option<usize> {
    let same = |key: &Option<(Spell, Source)>| {
        key.is_some_and(|(spell, source)| spell == choice.0 && source.same_kind(choice.1))
    };
    hotkeys.iter().position(same)
}

/// Binds hotkey `key` to `choice` and removes it from other keys. If `key`
/// already had it, the key is cleared instead.
pub fn assign_hotkey(hotkeys: &mut Hotkeys, key: usize, choice: (Spell, Source)) {
    let before = hotkey_of(hotkeys, choice);
    if let Some(before) = before {
        hotkeys[before] = None;
    }
    if before != Some(key) {
        hotkeys[key] = Some(choice);
    }
}

/// Writes the name of a hotkey in the corner of an icon at `at`.
pub(crate) fn draw_hotkey(batch: &mut SpriteBatch, font: &Font, text: &str, at: [f32; 2]) {
    let at = [at[0] + 3.0, at[1] + 3.0];
    batch.rect(at, [font.width(text) + 4.0, 13.0], [0, 0, 0, 170]);
    font.draw(batch, text, [at[0] + 2.0, at[1] + 1.0], TextColor::Gold);
}

/// The open list.
pub struct SpellList {
    /// The spells and the top-left corners of their icons.
    spots: Vec<((Spell, Source), [f32; 2])>,
}

impl SpellList {
    /// Lays out what `hero` can cast above the control panel `place`: right
    /// to left, then upward, with a gap between skill, spells, scrolls and
    /// staff.
    pub fn new(hero: &Character, place: &ControlPanel) -> SpellList {
        let mut spots = Vec::new();
        let mut cell = 0;
        let mut before: Option<Source> = None;
        for choice in hero.spell_choices() {
            let new_kind = before.is_some_and(|b| !b.same_kind(choice.1));
            if new_kind && cell % COLUMNS != 0 {
                cell += 1;
            }
            before = Some(choice.1);
            let (column, row) = (COLUMNS - 1 - cell % COLUMNS, cell / COLUMNS);
            let x = place.corner[0] + LEFT + column as f32 * ICON;
            let y = place.corner[1] + LOWEST_ROW - row as f32 * ICON;
            spots.push((choice, [x, y]));
            cell += 1;
        }
        SpellList { spots }
    }

    /// The spell under `point`.
    pub fn choice_at(&self, point: (f32, f32)) -> Option<(Spell, Source)> {
        self.spots
            .iter()
            .find(|(_, [x, y])| Rect(*x, *y, ICON, ICON).contains(point))
            .map(|&(choice, _)| choice)
    }

    /// Where a pointer is put when the list opens: on `chosen`, or else the
    /// first spell.
    pub fn first_place(&self, chosen: Option<(Spell, Source)>) -> Option<(f32, f32)> {
        let spot = self.spots.iter().find(|(c, _)| Some(*c) == chosen);
        let &(_, [x, y]) = spot.or(self.spots.first())?;
        Some(Rect(x, y, ICON, ICON).middle())
    }

    /// Draws the list; the spell under `mouse` is framed and labeled.
    pub fn draw(
        &self,
        batch: &mut SpriteBatch,
        (font, icons): (&Font, &SpellIcons),
        (hero, in_town): (&Character, bool),
        (hotkeys, names): (&Hotkeys, &[String]),
        mouse: Option<(f32, f32)>,
    ) {
        let pointed = mouse.and_then(|point| self.choice_at(point));
        for &(choice, at) in &self.spots {
            let color = IconColor::in_list(hero, choice, in_town);
            icons.draw_large(batch, Some((choice.0, color)), at);
            if let Some(key) = hotkey_of(hotkeys, choice) {
                draw_hotkey(batch, font, &names[key], at);
            }
            if pointed == Some(choice) {
                icons.draw_label(batch, choice.1, color, at);
            }
        }
    }
}

/// What the info box says about a spell of the list. `names`: what the keys
/// of the hotkeys are called.
pub fn description(
    hero: &Character,
    (spell, source): (Spell, Source),
    (hotkeys, names): (&Hotkeys, &[String]),
) -> Vec<String> {
    let name = spell.name().to_uppercase();
    let mut lines = match source {
        Source::Skill => vec![format!("{name} SKILL")],
        Source::Known => {
            let mut lines = vec![format!("{name} SPELL")];
            if spell == Spell::HolyBolt {
                lines.push("HURTS ONLY THE UNDEAD".into());
            }
            let mana = hero.mana_cost(spell) / POINT;
            lines.push(match hero.spell_level(spell) {
                0 => "LEVEL 0 - UNUSABLE".into(),
                level => format!("LEVEL {level}  MANA {mana}"),
            });
            lines
        }
        Source::Scroll(_) => {
            let count = hero.scroll_count(spell);
            let count = counted(count as i32, "SCROLL");
            vec![format!("SCROLL OF {name}"), count]
        }
        Source::Staff => {
            let charges = hero.staff().map_or(0, |s| s.charges);
            vec![format!("STAFF OF {name}"), counted(charges, "CHARGE")]
        }
    };
    if let Some(key) = hotkey_of(hotkeys, (spell, source)) {
        lines.push(format!("HOTKEY: {}", names[key]));
    } else {
        lines.push(format!("{} TO {}: MAKE A HOTKEY", names[0], names[7]));
    }
    lines
}

/// "1 CHARGE", "2 CHARGES".
pub(crate) fn counted(count: i32, thing: &str) -> String {
    let s = if count == 1 { "" } else { "S" };
    format!("{count} {thing}{s}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use d1_core::character::Class;

    #[test]
    fn the_list_goes_left_with_gaps_between_kinds() {
        // A new Sorcerer: the skill, Firebolt and the staff's spell.
        let hero = Character::starting(Class::Sorcerer);
        let place = ControlPanel::new((640.0, 480.0));
        let list = SpellList::new(&hero, &place);
        let at: Vec<[f32; 2]> = list.spots.iter().map(|s| s.1).collect();
        let x = |column: f32| 12.0 + 56.0 * column;
        assert_eq!(at, [[x(10.0), 280.0], [x(8.0), 280.0], [x(6.0), 280.0]]);
        let firebolt = Some((Spell::Firebolt, Source::Known));
        assert_eq!(list.choice_at((x(8.0) + 5.0, 300.0)), firebolt);
        assert_eq!(list.choice_at((x(9.0) + 5.0, 300.0)), None, "the gap");
    }

    #[test]
    fn many_spells_fill_rows_upward() {
        let mut hero = Character::starting(Class::Warrior);
        hero.spell_levels.fill(1);
        let list = SpellList::new(&hero, &ControlPanel::new((640.0, 480.0)));
        assert_eq!(list.spots[9].1, [12.0, 280.0], "the row's last icon");
        assert_eq!(list.spots[10].1, [572.0, 224.0], "the next row's first");
    }

    #[test]
    fn a_spell_has_one_hotkey_at_most() {
        let mut hotkeys = Hotkeys::default();
        let firebolt = (Spell::Firebolt, Source::Known);
        assign_hotkey(&mut hotkeys, 0, firebolt);
        assign_hotkey(&mut hotkeys, 2, firebolt);
        assert_eq!(hotkeys[..3], [None, None, Some(firebolt)]);
        // From a staff it's another choice.
        assert_eq!(hotkey_of(&hotkeys, (Spell::Firebolt, Source::Staff)), None);
        assign_hotkey(&mut hotkeys, 2, firebolt);
        assert_eq!(hotkeys, Hotkeys::default(), "the same key again clears it");
    }
}
