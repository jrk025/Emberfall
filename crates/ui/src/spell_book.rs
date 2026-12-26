//! The spell book (B), on the right edge of the screen: four pages of
//! seven spells each, with what the hero knows about them. See
//! `docs/mechanics/ui.md`.

use d1_assets::Assets;
use d1_core::character::{Character, POINT};
use d1_core::spell::{ShownEffect, Source, Spell, skill_of};
use d1_render::{Gpu, Shade, SpriteBatch, SpriteHandle, SpriteRenderer};

use crate::font::{Font, TextColor};
use crate::spell_icons::{IconColor, SpellIcons};
use crate::spell_list::{Hotkeys, counted, draw_hotkey, hotkey_of};
use crate::{Rect, load_pictures};

/// Panel size.
const SIZE: (f32, f32) = (320.0, 352.0);
/// Height of a spell's entry.
const ENTRY: f32 = 43.0;
/// The first spell's icon: corner and size.
const ICON: Rect = Rect(11.0, 18.0, 37.0, 38.0);
/// Left and right end of the text, and the tops of an entry's two lines
/// (from the top of its icon).
const TEXT: (f32, f32) = (58.0, 304.0);
const LINES: [f32; 2] = [4.0, 22.0];
/// The row of tabs and one tab's width.
const TABS: Rect = Rect(7.0, 320.0, 305.0, 29.0);
const TAB: f32 = 76.0;
/// The same in Hellfire, which has a page more.
const HELLFIRE_TAB: f32 = 61.0;

/// Spells on a page, and pages.
const ENTRIES: usize = 7;
const PAGES: usize = 5;
/// The spells on each page; `None` is the class skill.
const SPELLS: [[Option<Spell>; ENTRIES]; PAGES] = [
    [
        None,
        Some(Spell::Firebolt),
        Some(Spell::ChargedBolt),
        Some(Spell::HolyBolt),
        Some(Spell::Healing),
        Some(Spell::HealOther),
        Some(Spell::Inferno),
    ],
    [
        Some(Spell::Resurrect),
        Some(Spell::FireWall),
        Some(Spell::Telekinesis),
        Some(Spell::Lightning),
        Some(Spell::TownPortal),
        Some(Spell::Flash),
        Some(Spell::StoneCurse),
    ],
    [
        Some(Spell::Phasing),
        Some(Spell::ManaShield),
        Some(Spell::Elemental),
        Some(Spell::Fireball),
        Some(Spell::FlameWave),
        Some(Spell::ChainLightning),
        Some(Spell::Guardian),
    ],
    [
        Some(Spell::Nova),
        Some(Spell::Golem),
        Some(Spell::Teleport),
        Some(Spell::Apocalypse),
        Some(Spell::BoneSpirit),
        Some(Spell::BloodStar),
        Some(Spell::Etherealize),
    ],
    // Only in Hellfire.
    [
        Some(Spell::LightningWall),
        Some(Spell::Immolation),
        Some(Spell::Warp),
        Some(Spell::Reflect),
        Some(Spell::Berserk),
        Some(Spell::RingOfFire),
        Some(Spell::Search),
    ],
];

/// What a click on the book did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookClick {
    /// Opens this page.
    Page(usize),
    /// Makes this the current spell.
    Choose((Spell, Source)),
}

/// Where the book is on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpellBook {
    corner: [f32; 2],
    hellfire: bool,
}

impl SpellBook {
    /// In the top-right corner of a `ui_size` screen, with Hellfire's fifth
    /// page or without.
    pub fn new(ui_size: (f32, f32), hellfire: bool) -> SpellBook {
        SpellBook {
            corner: [ui_size.0 - SIZE.0, 0.0],
            hellfire,
        }
    }

    /// How many pages it has, and how wide their tabs are.
    fn tabs(&self) -> (usize, f32) {
        if self.hellfire {
            (PAGES, HELLFIRE_TAB)
        } else {
            (PAGES - 1, TAB)
        }
    }

    /// True if `point` is on the book.
    pub fn contains(&self, point: (f32, f32)) -> bool {
        Rect(self.corner[0], self.corner[1], SIZE.0, SIZE.1).contains(point)
    }

    /// Where a pointer is put when the book opens: on the first spell.
    pub fn first_place(&self) -> (f32, f32) {
        let (x, y) = Rect(ICON.0, ICON.1, ICON.2, ICON.3).middle();
        (self.corner[0] + x, self.corner[1] + y)
    }

    /// What a click at `point` does while `page` is open.
    pub fn click(&self, point: (f32, f32), page: usize, hero: &Character) -> Option<BookClick> {
        let (x, y) = (point.0 - self.corner[0], point.1 - self.corner[1]);
        if TABS.contains((x, y)) {
            let (pages, wide) = self.tabs();
            let tab = ((x - TABS.0) / wide) as usize;
            return Some(BookClick::Page(tab.min(pages - 1)));
        }
        let choice = self.spell_at(point, page, hero)?;
        (x < ICON.0 + ICON.2).then_some(BookClick::Choose(choice))
    }

    /// The spell whose icon or texts are at `point` while `page` is open.
    pub fn spell_at(
        &self,
        point: (f32, f32),
        page: usize,
        hero: &Character,
    ) -> Option<(Spell, Source)> {
        let (x, y) = (point.0 - self.corner[0], point.1 - self.corner[1]);
        let entries = Rect(
            ICON.0,
            ICON.1,
            TEXT.1 - ICON.0,
            ENTRY * ENTRIES as f32 - 5.0,
        );
        let entry = ((y - ICON.1) / ENTRY) as usize;
        let on_entry = entries.contains((x, y));
        on_entry.then(|| entry_of(hero, page, entry)).flatten()
    }
}

/// Entry `entry` of page `page`, if the hero has that spell, and where it
/// would be cast from: the class skill, the staff or memory.
fn entry_of(hero: &Character, page: usize, entry: usize) -> Option<(Spell, Source)> {
    let skill = skill_of(hero.class.class);
    let spell = SPELLS[page][entry].unwrap_or(skill);
    if spell == skill {
        return Some((spell, Source::Skill));
    }
    let staff = hero.staff().filter(|s| s.charges > 0);
    if staff.and_then(|s| s.spell) == Some(spell.index()) {
        return Some((spell, Source::Staff));
    }
    hero.knows(spell).then_some((spell, Source::Known))
}

/// The texts of an entry: its two lines, left and right.
fn entry_text(hero: &Character, (spell, source): (Spell, Source)) -> [[String; 2]; 2] {
    let name = spell.name().to_uppercase();
    let none = String::new;
    match source {
        Source::Skill => [[name, none()], ["SKILL".into(), none()]],
        Source::Staff => {
            let charges = hero.staff().map_or(0, |s| s.charges);
            let from = format!("STAFF ({})", counted(charges, "CHARGE"));
            [[name, none()], [from, none()]]
        }
        Source::Known | Source::Scroll(_) => {
            let level = hero.spell_level(spell);
            let mana = format!("MANA: {}", hero.mana_cost(spell) / POINT);
            let effect = match hero.shown_effect(spell) {
                _ if level == 0 => "UNUSABLE".into(),
                Some(ShownEffect::Damage(low, high)) => format!("DAMAGE: {low} - {high}"),
                Some(ShownEffect::Heals(low, high)) => format!("HEALS: {low} - {high}"),
                Some(ShownEffect::ThirdOfLife) => "DMG: 1/3 TARGET HP".into(),
                None => none(),
            };
            [[name, format!("LEVEL {level}")], [mana, effect]]
        }
    }
}

/// The book's original art, on the GPU.
pub struct SpellBookArt {
    panel: SpriteHandle,
    /// The tab of each page, pressed.
    tabs: Vec<SpriteHandle>,
}

impl SpellBookArt {
    /// Loads the art from the game data.
    pub fn load(
        assets: &mut Assets,
        sprites: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<SpellBookArt, String> {
        Ok(SpellBookArt {
            panel: load_pictures(assets, sprites, gpu, "data\\spellbk.cel", &|i| i)?[0],
            tabs: load_pictures(assets, sprites, gpu, "data\\spellbkb.cel", &|i| i)?,
        })
    }

    /// Draws the book open at `page`; `current` is the spell a right click
    /// casts.
    pub fn draw(
        &self,
        batch: &mut SpriteBatch,
        (font, icons): (&Font, &SpellIcons),
        book: &SpellBook,
        page: usize,
        (hero, in_town): (&Character, bool),
        (current, hotkeys, names): (Option<(Spell, Source)>, &Hotkeys, &[String]),
    ) {
        let at = |x: f32, y: f32| [book.corner[0] + x, book.corner[1] + y];
        batch.sprite(self.panel, at(0.0, 0.0), Shade::PLAIN);
        // The last two tabs are a pixel further right.
        let gap = if page >= 2 && !book.hellfire {
            1.0
        } else {
            0.0
        };
        let tab_at = at(TABS.0 + page as f32 * book.tabs().1 + gap, TABS.1);
        batch.sprite(self.tabs[page], tab_at, Shade::PLAIN);
        for entry in 0..ENTRIES {
            let Some(choice) = entry_of(hero, page, entry) else {
                continue;
            };
            let top = ICON.1 + entry as f32 * ENTRY;
            let color = IconColor::of(hero, choice, in_town);
            let is_current =
                current.is_some_and(|(s, from)| s == choice.0 && from.same_kind(choice.1));
            icons.draw_small(batch, (choice.0, color), is_current, at(ICON.0, top));
            if let Some(key) = hotkey_of(hotkeys, choice) {
                draw_hotkey(batch, font, &names[key], at(ICON.0 - 3.0, top - 3.0));
            }
            for ([left, right], line) in entry_text(hero, choice).iter().zip(LINES) {
                let white = TextColor::White;
                font.draw(batch, left, at(TEXT.0, top + line), white);
                font.draw_right(batch, right, at(TEXT.1, top + line), white);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use d1_core::character::Class;

    #[test]
    fn clicks_open_pages_and_choose_known_spells() {
        let hero = Character::starting(Class::Sorcerer);
        let book = SpellBook::new((1280.0, 720.0), false);
        let click = |x: f32, y: f32| book.click((960.0 + x, y), 0, &hero);
        assert_eq!(click(10.0, 330.0), Some(BookClick::Page(0)));
        assert_eq!(click(310.0, 330.0), Some(BookClick::Page(3)));
        let choose = |spell, source| Some(BookClick::Choose((spell, source)));
        assert_eq!(
            click(20.0, 20.0),
            choose(Spell::StaffRecharge, Source::Skill)
        );
        assert_eq!(click(20.0, 70.0), choose(Spell::Firebolt, Source::Known));
        assert_eq!(
            click(20.0, 110.0),
            choose(Spell::ChargedBolt, Source::Staff)
        );
        assert_eq!(click(20.0, 150.0), None, "Holy Bolt isn't known");
        assert_eq!(click(100.0, 70.0), None, "only the icons");
        // Pointing at a spell's text counts as pointing at the spell.
        let spell = book.spell_at((1060.0, 70.0), 0, &hero);
        assert_eq!(spell, Some((Spell::Firebolt, Source::Known)));
        assert_eq!(book.spell_at((1060.0, 150.0), 0, &hero), None);
        assert_eq!(book.spell_at((1060.0, 335.0), 0, &hero), None);
    }

    #[test]
    fn entries_tell_level_mana_and_effect() {
        let mut hero = Character::starting(Class::Sorcerer);
        let text = |hero: &Character, spell| entry_text(hero, (spell, Source::Known));
        // Level 2, magic 35.
        assert_eq!(
            text(&hero, Spell::Firebolt),
            [["FIREBOLT", "LEVEL 2"], ["MANA: 6", "DAMAGE: 7 - 16"]]
        );
        hero.spell_levels.fill(1);
        assert_eq!(text(&hero, Spell::TownPortal)[1][1], "");
        assert_eq!(text(&hero, Spell::BoneSpirit)[1][1], "DMG: 1/3 TARGET HP");
        hero.gear.bonuses.spell_levels = -1;
        assert_eq!(text(&hero, Spell::Nova)[1][1], "UNUSABLE");
    }
}
