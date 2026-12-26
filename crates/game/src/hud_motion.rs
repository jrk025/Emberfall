//! HUD animations: orbs fill and empty smoothly, the life number turns red
//! when the hero is hurt, panels slide in and buttons light up under the
//! mouse. Purely visual: the game logic never reads it.

use d1_core::character::Character;
use d1_ui::control_panel::orb_fill;
use d1_ui::{Fade, Glide, PanelSpot};

/// How fast the orbs follow the hero.
const ORB_PACE: f32 = 9.0;
/// How long panels slide, in seconds, and small things fade.
const SLIDING: f32 = 0.16;
const FADING: f32 = 0.1;
/// How long the alarm lasts after a hit.
const FLARE: f32 = 0.45;
/// With less than this share of life the orb beats.
const LOW_LIFE: f32 = 0.25;
/// How wide the panels beside the view are.
const PANEL_WIDTH: f32 = 320.0;

/// What is to be seen now.
#[derive(Debug, Clone, Copy, Default)]
pub struct Wanted {
    /// The character panel.
    pub character: bool,
    /// The quest log.
    pub quests: bool,
    /// The inventory.
    pub inventory: bool,
    /// The spell book.
    pub book: bool,
    /// The stash in town.
    pub stash: bool,
    /// The spell list.
    pub spells: bool,
    /// The names of the items on the ground.
    pub names: bool,
    /// The chat's box.
    pub chat: bool,
    /// The word "pause".
    pub pause: bool,
    /// What the mouse points at on the control panel.
    pub pointed: Option<PanelSpot>,
}

/// Where everything is on its way there.
#[derive(Debug, Default)]
pub struct HudMotion {
    life_fill: Glide,
    mana_fill: Glide,
    /// The hero's life when last looked at.
    life: Option<i32>,
    /// Seconds the alarm of a hit still lasts.
    flare: f32,
    /// How strong the beat of low life is now.
    beat: f32,
    /// Seconds gone by, for everything that repeats.
    clock: f32,
    /// How much of each can be seen.
    pub character: Fade,
    /// The quest log.
    pub quests: Fade,
    /// The inventory.
    pub inventory: Fade,
    /// The spell book.
    pub book: Fade,
    /// The stash in town.
    pub stash: Fade,
    /// The spell list.
    pub spells: Fade,
    /// The names of the items on the ground.
    pub names: Fade,
    /// The chat's box.
    pub chat: Fade,
    /// The console.
    pub console: Fade,
    /// Seconds gone by for the mark in the console's line.
    console_clock: f32,
    /// The word "pause".
    pub pause: Fade,
    lit: Vec<(PanelSpot, Fade)>,
}

impl HudMotion {
    /// Lets `seconds` go by (endless: without animations).
    pub fn step(&mut self, seconds: f32, hero: &Character, wanted: &Wanted) {
        let animated = seconds.is_finite();
        let fill = |now, max| orb_fill(now, max) as f32;
        let (life, mana) = (
            fill(hero.life, hero.max_life),
            fill(hero.mana, hero.max_mana),
        );
        self.life_fill.toward(life, ORB_PACE, seconds);
        self.mana_fill.toward(mana, ORB_PACE, seconds);

        self.flare = (self.flare - seconds).max(0.0);
        if self.life.is_some_and(|before| hero.life < before) && animated {
            self.flare = FLARE;
        }
        self.life = Some(hero.life);
        self.beat = 0.0;
        if animated {
            self.clock = (self.clock + seconds) % 600.0;
            let low = (hero.life as f32) < LOW_LIFE * hero.max_life as f32;
            if low && hero.life > 0 {
                self.beat = 0.25 + 0.25 * (self.clock * 5.0).sin();
            }
        }

        for (fade, on, whole) in [
            (&mut self.character, wanted.character, SLIDING),
            (&mut self.quests, wanted.quests, SLIDING),
            (&mut self.inventory, wanted.inventory, SLIDING),
            (&mut self.book, wanted.book, SLIDING),
            (&mut self.stash, wanted.stash, SLIDING),
            (&mut self.spells, wanted.spells, SLIDING),
            (&mut self.names, wanted.names, FADING),
            (&mut self.chat, wanted.chat, FADING),
            (&mut self.pause, wanted.pause, FADING),
        ] {
            fade.step(on, whole, seconds);
        }
        if let Some(spot) = wanted.pointed
            && !self.lit.iter().any(|(s, _)| *s == spot)
        {
            self.lit.push((spot, Fade::default()));
        }
        for (spot, fade) in &mut self.lit {
            fade.step(wanted.pointed == Some(*spot), FADING, seconds);
        }
        self.lit.retain(|(_, fade)| fade.shown() > 0.0);
    }

    /// Lets `seconds` go by for the console. It isn't part of the game, so it
    /// also slides in a classic game, which has no animations.
    pub fn step_console(&mut self, open: bool, seconds: f32) {
        self.console.step(open, SLIDING, seconds);
        if seconds.is_finite() {
            self.console_clock = (self.console_clock + seconds) % 600.0;
        }
    }

    /// Like [`HudMotion::blink`], for the console.
    pub fn console_blink(&self) -> bool {
        self.console_clock % 1.0 < 0.5
    }

    /// How full the orbs of life and mana look.
    pub fn orbs(&self) -> [u32; 2] {
        [self.life_fill, self.mana_fill].map(|g| g.at().round() as u32)
    }

    /// How alarming the hero's life is, from 0 to 1.
    pub fn alarm(&self) -> f32 {
        (self.flare / FLARE).max(self.beat)
    }

    /// The parts of the control panel that are lit, and how much.
    pub fn lit(&self) -> Vec<(PanelSpot, f32)> {
        let lit = self.lit.iter();
        lit.map(|(spot, fade)| (*spot, fade.shown())).collect()
    }

    /// True in the half of every second in which something blinking shows.
    pub fn blink(&self) -> bool {
        self.clock % 1.0 < 0.5
    }
}

/// How far a panel on the left still is from its place, when `fade` of it is
/// there. (One on the right is as far on the other side.)
pub fn left_of_place(fade: &Fade) -> f32 {
    -(PANEL_WIDTH * (1.0 - fade.shown())).round()
}

/// How far a window that can be moved rises into place.
const RISE: f32 = 16.0;

/// How a window that is `fade` open is drawn: how far from its place and
/// how solid. It slides in from its `side` of the screen (-1 left, 1
/// right), or, if it can be moved (`rise`) and so may be anywhere, it
/// rises a little and fades in. `None` while it is away.
pub fn window_motion(fade: &Fade, side: f32, rise: bool) -> Option<([f32; 2], f32)> {
    let shown = fade.shown();
    if shown <= 0.0 {
        return None;
    }
    Some(if rise {
        ([0.0, (RISE * (1.0 - shown)).round()], shown)
    } else {
        ([-side * left_of_place(fade), 0.0], 1.0)
    })
}

/// `units` of the UI as a whole number of pixels, where `scale` pixels
/// make a unit. Every sprite snaps to a pixel on its own, so what slides
/// must move by whole pixels, or its parts shake against each other.
pub fn whole_pixels(units: f32, scale: f32) -> f32 {
    (units * scale).round() / scale
}

#[cfg(test)]
mod tests {
    use super::*;
    use d1_core::character::Class;
    use d1_ui::Button;

    #[test]
    fn the_orb_empties_slowly_and_flares() {
        let mut hero = Character::starting(Class::Warrior);
        let mut motion = HudMotion::default();
        motion.step(0.01, &hero, &Wanted::default());
        assert_eq!(motion.orbs()[0], 80, "full from the beginning");
        assert_eq!(motion.alarm(), 0.0);
        hero.life /= 2;
        motion.step(0.01, &hero, &Wanted::default());
        assert!((60..80).contains(&motion.orbs()[0]));
        assert_eq!(motion.alarm(), 1.0);
        for _ in 0..200 {
            motion.step(0.01, &hero, &Wanted::default());
        }
        assert_eq!((motion.orbs()[0], motion.alarm()), (40, 0.0));
        // Nothing flares for those who want no animations.
        hero.life = 64;
        motion.step(f32::INFINITY, &hero, &Wanted::default());
        assert_eq!(motion.alarm(), 0.0);
        assert!(motion.orbs()[0] < 5);
    }

    #[test]
    fn panels_slide_and_buttons_light_up() {
        let hero = Character::starting(Class::Warrior);
        let mut motion = HudMotion::default();
        let map = PanelSpot::Button(Button::Map);
        let wanted = Wanted {
            character: true,
            pointed: Some(map),
            ..Wanted::default()
        };
        motion.step(0.05, &hero, &wanted);
        let left = left_of_place(&motion.character);
        assert!(left < 0.0 && left > -PANEL_WIDTH, "{left}");
        assert!(motion.lit()[0].1 < 1.0);
        let ([x, _], solid) = window_motion(&motion.character, -1.0, false).unwrap();
        assert_eq!((x, solid), (left, 1.0), "slides in from the left, solid");
        let ([x, y], solid) = window_motion(&motion.character, -1.0, true).unwrap();
        assert!(x == 0.0 && y > 0.0 && solid < 1.0, "rises and fades in");
        motion.step(1.0, &hero, &wanted);
        assert_eq!(left_of_place(&motion.character), 0.0);
        let open = window_motion(&motion.character, 1.0, true);
        assert_eq!(open, Some(([0.0, 0.0], 1.0)));
        assert_eq!(motion.lit(), [(map, 1.0)]);
        motion.step(f32::INFINITY, &hero, &Wanted::default());
        assert!(motion.lit().is_empty());
        assert_eq!(motion.character.shown(), 0.0);
        assert_eq!(window_motion(&motion.character, -1.0, true), None);
    }

    #[test]
    fn the_console_slides_without_animations_too() {
        let hero = Character::starting(Class::Warrior);
        let mut motion = HudMotion::default();
        motion.step(f32::INFINITY, &hero, &Wanted::default());
        motion.step_console(true, 0.05);
        assert!((0.01..0.99).contains(&motion.console.shown()));
        motion.step_console(true, 0.5);
        assert_eq!(motion.console.shown(), 1.0);
        assert!(!motion.console_blink(), "the mark blinks");
        motion.step_console(false, f32::INFINITY);
        assert_eq!(motion.console.shown(), 0.0);
    }

    #[test]
    fn slides_move_by_whole_pixels() {
        for units in [0.4, 1.0, 7.3, 143.0] {
            let pixels = whole_pixels(units, 1.5) * 1.5;
            assert!((pixels - pixels.round()).abs() < 1e-4, "{units}");
        }
        assert_eq!(whole_pixels(7.0, 2.0), 7.0);
    }
}
