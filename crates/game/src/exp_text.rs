//! The experience from a kill, floating up from the dead monster. Not in
//! the original. Purely visual: it watches the hero's experience, and the
//! game logic never reads it.

use d1_core::character::Character;
use d1_core::math::Vec2;
use d1_core::monster::{Mode, Monster, MonsterId};
use d1_core::world::World;
use d1_render::SpriteBatch;
use d1_ui::{Font, TextColor};

use crate::world_view::{AreaSprites, is_seen};

/// Seconds a text can be seen, and those at its end in which it fades.
const LASTS: f32 = 1.5;
const FADES: f32 = 0.6;
/// Seconds it is white before it turns gold.
const WHITE: f32 = 0.12;
/// How far it rises, in UI units.
const RISES: f32 = 34.0;
/// How far the text begins above a head: higher than the monster's life bar.
const ABOVE: f32 = 22.0;
/// How far the hero's head is above their feet, in world pixels.
const HERO_HEIGHT: f32 = 80.0;

/// Where a text comes from.
#[derive(Debug, Clone, Copy)]
enum Source {
    /// The monster as it died.
    Monster(Monster),
    /// The hero's feet: the monster died where nobody saw it.
    Hero(Vec2),
}

/// One text on its way up.
#[derive(Debug)]
struct Text {
    gained: u32,
    from: Source,
    /// Seconds since it appeared.
    age: f32,
}

/// All texts that can be seen now.
#[derive(Debug, Default)]
pub struct ExpTexts {
    texts: Vec<Text>,
    /// The hero's experience when last looked at.
    before: Option<u32>,
    /// Dying monsters that have had their text.
    told: Vec<MonsterId>,
    animated: bool,
}

impl ExpTexts {
    /// Forgets everything (the hero went somewhere else, or is another one).
    pub fn clear(&mut self) {
        *self = ExpTexts::default();
    }

    /// Lets `seconds` go by and looks for new kills.
    pub fn step(&mut self, seconds: f32, animated: bool, world: &World) {
        self.animated = animated;
        for text in &mut self.texts {
            text.age += seconds;
        }
        self.texts.retain(|text| text.age < LASTS);
        self.told.retain(|id| world.monsters.get(*id).is_some());

        let hero = &world.player.stats;
        let before = self.before.replace(hero.exp).unwrap_or(hero.exp);
        let gained = hero.exp.saturating_sub(before);
        if gained == 0 {
            return;
        }
        let mine = 1 << world.hero_id();
        let dead: Vec<(MonsterId, Monster)> = world
            .monsters
            .iter()
            .filter(|(id, m)| {
                m.mode == Mode::Dying && m.hit_by & mine != 0 && !self.told.contains(id)
            })
            .map(|(id, m)| (id, *m))
            .collect();
        self.told.extend(dead.iter().map(|(id, _)| *id));

        let worth: Vec<u32> = dead.iter().map(|(_, m)| worth(hero, m)).collect();
        let mut unseen = gained;
        for ((_, m), share) in dead.iter().zip(split(gained, &worth)) {
            if share > 0 && is_seen(world, m) {
                unseen -= share;
                self.texts.push(Text {
                    gained: share,
                    from: Source::Monster(*m),
                    age: 0.0,
                });
            }
        }
        if unseen > 0 {
            self.texts.push(Text {
                gained: unseen,
                from: Source::Hero(world.player.interpolated_position(1.0)),
                age: 0.0,
            });
        }
    }

    /// Draws the texts. `place` knows where on the UI a point of the world is.
    pub fn draw(
        &self,
        batch: &mut SpriteBatch,
        font: &Font,
        area: &AreaSprites,
        place: impl Fn(Vec2) -> (f32, f32),
    ) {
        for text in &self.texts {
            let (feet, height) = match text.from {
                Source::Monster(m) => (m.interpolated_position(1.0), area.height_of(&m)),
                Source::Hero(feet) => (feet, HERO_HEIGHT),
            };
            let (x, y) = place(Vec2::new(feet.x, feet.y - height));
            let (risen, strength) = if self.animated {
                (RISES * risen(text.age), strength(text.age))
            } else {
                (0.0, 1.0)
            };
            let color = if self.animated && text.age < WHITE {
                TextColor::White
            } else {
                TextColor::Gold
            };
            let began = batch.len();
            let at = [x.round(), (y - ABOVE - risen).round()];
            font.draw_outlined(batch, &format!("+{} XP", text.gained), at, color);
            batch.fade_since(began, strength);
        }
    }
}

/// What `monster` is worth to `hero`, who may have shared it with others.
fn worth(hero: &Character, monster: &Monster) -> u32 {
    let sharing = monster.hit_by.count_ones().max(1) as i32;
    hero.exp_for_kill(monster.level(), monster.exp() / sharing)
}

/// Splits what was `gained` at once among monsters that are `worth` so much.
/// The last one gets the rest, so that it always adds up.
fn split(gained: u32, worth: &[u32]) -> Vec<u32> {
    let mut left = gained;
    let last = worth.len().saturating_sub(1);
    let share = |(i, &worth): (usize, &u32)| {
        let share = if i == last { left } else { worth.min(left) };
        left -= share;
        share
    };
    worth.iter().enumerate().map(share).collect()
}

/// How much of its way a text has risen at `age`: fast at first.
fn risen(age: f32) -> f32 {
    let left = 1.0 - (age / LASTS).clamp(0.0, 1.0);
    1.0 - left * left * left
}

/// How strongly a text shows at `age`, from 0 to 1.
fn strength(age: f32) -> f32 {
    ((LASTS - age) / FADES).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_gained_at_once_adds_up() {
        assert_eq!(split(54, &[54]), [54]);
        assert_eq!(split(100, &[40, 60]), [40, 60]);
        assert_eq!(split(90, &[40, 60]), [40, 50], "the most one can have");
        assert_eq!(split(30, &[40, 60]), [30, 0]);
        assert!(split(30, &[]).is_empty());
    }

    #[test]
    fn a_text_rises_and_fades() {
        assert_eq!((risen(0.0), strength(0.0)), (0.0, 1.0));
        assert!(risen(0.3) > 0.4, "fast at first");
        assert_eq!(strength(LASTS - FADES), 1.0);
        assert_eq!((risen(LASTS), strength(LASTS)), (1.0, 0.0));
    }
}
