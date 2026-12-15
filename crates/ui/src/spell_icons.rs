//! The spell icons: the large ones (control panel, spell list) and the
//! small ones (spell book), in a color that tells where the spell comes
//! from. See `docs/mechanics/ui.md`.

use d1_assets::Assets;
use d1_core::character::Character;
use d1_core::spell::{CastError, Source, Spell};
use d1_render::{Gpu, Shade, SpriteBatch, SpriteHandle, SpriteRenderer};

use crate::load_pictures;

/// The color of a spell's icon: where the spell would come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconColor {
    /// The class skill: the picture's own gold.
    Skill,
    /// A learned spell: blue.
    Spell,
    /// A scroll: beige.
    Scroll,
    /// The staff's charges: orange.
    Staff,
    /// Can't be cast right now: grey.
    Unusable,
}

impl IconColor {
    /// All colors, in the order of their discriminants.
    const ALL: [IconColor; 5] = [
        IconColor::Skill,
        IconColor::Spell,
        IconColor::Scroll,
        IconColor::Staff,
        IconColor::Unusable,
    ];

    /// The color for `spell` from `source`: grey if it can't be cast now.
    pub fn of(hero: &Character, (spell, source): (Spell, Source), in_town: bool) -> IconColor {
        match hero.can_cast(spell, source, in_town) {
            Ok(()) => IconColor::of_source(source),
            Err(_) => IconColor::Unusable,
        }
    }

    /// Like [`IconColor::of`], but a spell that only lacks mana keeps its
    /// color (as in the original's spell list).
    pub fn in_list(hero: &Character, choice: (Spell, Source), in_town: bool) -> IconColor {
        match hero.can_cast(choice.0, choice.1, in_town) {
            Ok(()) | Err(CastError::NoMana) => IconColor::of_source(choice.1),
            Err(_) => IconColor::Unusable,
        }
    }

    fn of_source(source: Source) -> IconColor {
        match source {
            Source::Known => IconColor::Spell,
            Source::Skill => IconColor::Skill,
            Source::Staff => IconColor::Staff,
            Source::Scroll(_) => IconColor::Scroll,
        }
    }

    /// First palette index of the 16 shades that replace the icon's gold
    /// and brown ones.
    fn ramp(self) -> Option<u8> {
        match self {
            IconColor::Skill => None,
            IconColor::Spell => Some(176),
            IconColor::Scroll => Some(160),
            IconColor::Staff => Some(208),
            IconColor::Unusable => Some(240),
        }
    }

    /// The palette index for `index` of the original picture.
    fn apply(self, index: u8) -> u8 {
        if index == 255 {
            return 0;
        }
        let Some(ramp) = self.ramp() else {
            return index;
        };
        match index {
            // The three brightest golds are in an 8-shade ramp of their own.
            144..=146 => ramp + 1 + (index - 144) * 2,
            // Beige, gold and orange.
            160..=175 | 192..=223 => match index % 16 {
                15 if self == IconColor::Unusable => 0,
                shade => ramp + shade,
            },
            _ => index,
        }
    }
}

/// The icon picture of each spell, in the order of [`Spell::ALL`].
const SPELL_ICONS: [usize; Spell::ALL.len()] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 27, 12, 11, 17, 15, 13, 17, 18, 10, 19, 14, 20, 22, 23, 24, 21, 25,
    28, 36, 37, 38, 41, 40, 39, 9, 35, 29, //
    50, 50, 49, 45, 46, 42, 44, 47, 48, 43, 34, 34, 34, 34, 34,
];
/// How many icons Hellfire has put before the frames.
const HELLFIRE_ICONS: usize = 9;
/// The icon without a symbol: no spell chosen.
const NO_SPELL_ICON: usize = 26;

/// The picture with just a yellow frame (in both sizes).
const FRAME: usize = 42;

/// The large yellow frame with a word for where a spell comes from.
fn labeled_frame(source: Source) -> usize {
    match source {
        Source::Scroll(_) => 43,
        Source::Staff => 44,
        Source::Skill => 45,
        Source::Known => 46,
    }
}

/// Every spell icon, on the GPU, in each [`IconColor`].
pub struct SpellIcons {
    hellfire: bool,
    large: Vec<Vec<SpriteHandle>>,
    small: Vec<Vec<SpriteHandle>>,
}

impl SpellIcons {
    /// Loads the icons from the game data.
    pub fn load(
        assets: &mut Assets,
        sprites: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<SpellIcons, String> {
        let hellfire = assets.have_hellfire();
        let large = if hellfire {
            "data\\spelicon.cel"
        } else {
            "ctrlpan\\spelicon.cel"
        };
        let mut in_all_colors = |file: &str| {
            IconColor::ALL
                .into_iter()
                .map(|color| load_pictures(assets, sprites, gpu, file, &|i| color.apply(i)))
                .collect::<Result<Vec<_>, String>>()
        };
        Ok(SpellIcons {
            hellfire,
            large: in_all_colors(large)?,
            small: in_all_colors("data\\spelli2.cel")?,
        })
    }

    /// How far back the frames are.
    fn moved(&self) -> usize {
        if self.hellfire { HELLFIRE_ICONS } else { 0 }
    }

    /// Draws the 56×56 icon of `spell` (or the empty one).
    pub fn draw_large(
        &self,
        batch: &mut SpriteBatch,
        spell: Option<(Spell, IconColor)>,
        at: [f32; 2],
    ) {
        let (icon, color) = match spell {
            Some((spell, color)) => (SPELL_ICONS[spell.index()], color),
            None => (NO_SPELL_ICON, IconColor::Unusable),
        };
        batch.sprite(self.large[color as usize][icon], at, Shade::PLAIN);
    }

    /// Draws the frame around the large icon the mouse points at.
    pub fn draw_label(
        &self,
        batch: &mut SpriteBatch,
        source: Source,
        color: IconColor,
        at: [f32; 2],
    ) {
        let icons = &self.large[color as usize];
        let frame = icons[labeled_frame(source) + self.moved()];
        batch.sprite(frame, at, Shade::PLAIN);
    }

    /// Draws the 37×38 icon of `spell`, with a yellow frame if it's the
    /// current one.
    pub fn draw_small(
        &self,
        batch: &mut SpriteBatch,
        (spell, color): (Spell, IconColor),
        current: bool,
        at: [f32; 2],
    ) {
        let icon = self.small[color as usize][SPELL_ICONS[spell.index()]];
        batch.sprite(icon, at, Shade::PLAIN);
        if current {
            let frame = self.small[IconColor::Skill as usize][FRAME + self.moved()];
            batch.sprite(frame, at, Shade::PLAIN);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_are_recolored_by_source() {
        assert_eq!(IconColor::Skill.apply(195), 195);
        assert_eq!(IconColor::Spell.apply(195), 179);
        assert_eq!(IconColor::Scroll.apply(210), 162);
        assert_eq!(IconColor::Staff.apply(144), 209);
        assert_eq!(IconColor::Unusable.apply(207), 0, "not pure white");
        assert_eq!(IconColor::Spell.apply(255), 0);
        for (i, color) in IconColor::ALL.into_iter().enumerate() {
            assert_eq!(color as usize, i);
        }
        assert_eq!(SPELL_ICONS[Spell::BoneSpirit.index()], 29);
        assert_eq!(SPELL_ICONS[Spell::ItemRepair.index()], 25);
        assert_eq!(SPELL_ICONS[Spell::HealOther.index()], 9);
    }
}
