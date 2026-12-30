//! Monster life bars: a big one at the top for the monster being fought or
//! pointed at, and small ones over hurt monsters in sight. Not in the
//! original. The other heroes of a multiplayer game have small ones, too.
//! Purely visual: the game logic never reads it.

use d1_core::math::Vec2;
use d1_core::monster::{Monster, MonsterId};
use d1_core::world::World;
use d1_render::SpriteBatch;
use d1_ui::{Fade, Font, Glide, TextColor};

use crate::world_view::{AreaSprites, is_seen};

/// How fast a bar follows the monster's life, and how fast the pale part
/// that shows what was just lost follows the bar.
const PACE: f32 = 22.0;
const LOST_PACE: f32 = 6.0;
/// Seconds before the pale part begins to shrink.
const LOST_WAITS: f32 = 0.35;
/// Seconds a bar takes to appear or go.
const FADING: f32 = 0.18;
/// Seconds the big bar stays for a monster nobody hits or points at any
/// more, and for a dead one.
const LINGER: f32 = 2.5;
const LINGER_DEAD: f32 = 0.7;
/// Seconds after a hit in which a bar is lighter.
const FLASH: f32 = 0.2;
/// Below this percentage of life the big bar beats.
const LOW: f32 = 25.0;

/// The inside of the big bar, and how far it is from the top of the screen.
const BIG: (f32, f32) = (190.0, 14.0);
const BIG_TOP: f32 = 12.0;
/// How far the big bar's frame and its ornaments reach beyond it.
const ENDS: f32 = 8.0;
/// The inside of a small bar, and how far it is above the monster's head.
const SMALL: (f32, f32) = (28.0, 2.0);
const ABOVE: f32 = 6.0;

const BLACK: [u8; 4] = [0, 0, 0, 255];
const EMPTY: [u8; 4] = [20, 7, 7, 255];
const LOST: [f32; 3] = [206.0, 116.0, 42.0];
const LIFE: [f32; 3] = [150.0, 12.0, 10.0];
/// The frame: stone, and gold for unique monsters.
const STONE: [u8; 4] = [104, 96, 86, 255];
const GOLD: [u8; 4] = [176, 140, 66, 255];

/// What is known of one monster's life, in percent.
#[derive(Debug, Default)]
struct Bar {
    life: Glide,
    /// Where the pale part ends.
    lost: Glide,
    /// Seconds until that shrinks.
    waits: f32,
    /// The monster's life when last looked at.
    before: Option<i32>,
    /// Seconds since it was hurt, if it was while it could be seen.
    hurt: Option<f32>,
    /// How much of the small bar can be seen.
    small: Fade,
}

impl Bar {
    /// `seconds` go by for a monster that now has `life` of `max`; returns
    /// true if it has just been hurt.
    fn step(&mut self, (life, max): (i32, i32), seconds: f32, animated: bool) -> bool {
        let moving = if animated { seconds } else { f32::INFINITY };
        let hurt = self.before.is_some_and(|before| life < before);
        if hurt {
            self.hurt = Some(0.0);
            self.waits = LOST_WAITS;
        } else {
            self.hurt = self.hurt.map(|ago| ago + seconds);
            self.waits -= seconds;
        }
        let share = 100.0 * life.max(0) as f32 / max.max(1) as f32;
        let share = share.min(100.0);
        self.life.toward(share, PACE, moving);
        if self.before.is_none() || self.waits <= 0.0 || !animated {
            self.lost.toward(share, LOST_PACE, moving);
        }
        self.before = Some(life);
        hurt
    }

    /// Where the life and the pale part end, from 0 to 1.
    fn ends(&self) -> (f32, f32) {
        let life = self.life.at() / 100.0;
        (life, life.max(self.lost.at() / 100.0))
    }

    /// How much is left of something that begins with a hit and lasts
    /// `whole` seconds, from 1 down to 0.
    fn after_hit(&self, whole: f32) -> f32 {
        self.hurt.map_or(0.0, |ago| (1.0 - ago / whole).max(0.0))
    }
}

/// The monster the big bar belongs to.
#[derive(Debug)]
struct Focus {
    id: MonsterId,
    name: &'static str,
    unique: bool,
    /// Seconds the bar still stays.
    stays: f32,
}

/// Draws the life of another hero, `percent` of it, in a small bar around
/// `x` whose inside begins at `top`.
pub fn draw_friend(batch: &mut SpriteBatch, (x, top): (f32, f32), percent: u8) {
    let (width, height) = SMALL;
    let left = x - width / 2.0;
    let life = (width * f32::from(percent.min(100)) / 100.0).ceil();
    batch.rect([left - 1.0, top - 1.0], [width + 2.0, height + 2.0], BLACK);
    batch.rect([left, top], [width, height], EMPTY);
    batch.rect([left, top], [life, height], shade(LIFE, 1.15));
    batch.rect([left, top], [life, 1.0], shade(LIFE, 1.6));
}

/// The life bars of all monsters.
#[derive(Debug, Default)]
pub struct LifeBars {
    bars: Vec<(MonsterId, Bar)>,
    focus: Option<Focus>,
    /// How much of the big bar can be seen.
    big: Fade,
    /// Seconds gone by, for everything that repeats; stands still without
    /// animations.
    clock: f32,
    animated: bool,
}

impl LifeBars {
    /// Forgets all monsters (the hero went somewhere else).
    pub fn clear(&mut self) {
        *self = LifeBars::default();
    }

    /// Lets `seconds` go by. The player points at the monster `pointed`.
    pub fn step(
        &mut self,
        seconds: f32,
        animated: bool,
        world: &World,
        pointed: Option<MonsterId>,
    ) {
        self.animated = animated;
        if animated {
            self.clock = (self.clock + seconds) % 600.0;
        }
        for (id, m) in world.monsters.iter() {
            if is_seen(world, m) && !self.bars.iter().any(|(other, _)| *other == id) {
                self.bars.push((id, Bar::default()));
            }
        }

        let fading = if animated { seconds } else { f32::INFINITY };
        let mut target = None;
        for (id, bar) in &mut self.bars {
            let monster = world.monsters.get(*id);
            let alive = monster.is_some_and(Monster::is_alive);
            let max = monster.map_or(1, |m| m.max_life);
            let life = monster.filter(|_| alive).map_or(0, |m| m.life);
            let hurt = bar.step((life, max), seconds, animated);
            let seen = monster.is_some_and(|m| is_seen(world, m));
            bar.small.step(alive && seen && life < max, FADING, fading);
            if hurt && seen {
                target = Some(*id);
            }
        }
        // What the player points at comes before what was hit last.
        let is_alive = |id: &MonsterId| world.monsters.get(*id).is_some_and(Monster::is_alive);
        if let Some(id) = pointed.filter(is_alive).or(target)
            && let Some(m) = world.monsters.get(id)
        {
            self.focus = Some(Focus {
                id,
                name: m.name(),
                unique: m.unique.is_some(),
                stays: LINGER,
            });
        }
        if let Some(focus) = &mut self.focus {
            focus.stays -= seconds;
            if !is_alive(&focus.id) {
                focus.stays = focus.stays.min(LINGER_DEAD);
            }
            self.big.step(focus.stays > 0.0, FADING, fading);
        }
        if self.big.shown() == 0.0 && self.focus.as_ref().is_some_and(|f| f.stays <= 0.0) {
            self.focus = None;
        }

        let focus = self.focus.as_ref().map(|f| f.id);
        self.bars.retain(|(id, bar)| {
            let seen = world.monsters.get(*id).is_some_and(|m| is_seen(world, m));
            seen || bar.small.shown() > 0.0 || focus == Some(*id)
        });
    }

    /// Draws the small bars over the hurt monsters. `place` knows where on
    /// the UI a point of the world is.
    pub fn draw_small(
        &self,
        batch: &mut SpriteBatch,
        (world, alpha): (&World, f32),
        area: &AreaSprites,
        place: impl Fn(Vec2) -> (f32, f32),
    ) {
        for (id, bar) in &self.bars {
            let Some(m) = world.monsters.get(*id) else {
                continue;
            };
            if bar.small.shown() == 0.0 {
                continue;
            }
            let began = batch.len();
            let feet = m.interpolated_position(alpha);
            let (x, y) = place(Vec2::new(feet.x, feet.y - area.height_of(m)));
            let (width, height) = SMALL;
            let (left, top) = ((x - width / 2.0).round(), (y - ABOVE).round());
            let edge = if m.unique.is_some() { GOLD } else { BLACK };
            batch.rect([left - 1.0, top - 1.0], [width + 2.0, height + 2.0], edge);
            batch.rect([left, top], [width, height], EMPTY);
            let (life, lost) = bar.ends();
            batch.rect([left, top], [width * lost, height], shade(LOST, 1.0));
            batch.rect([left, top], [width * life, height], shade(LIFE, 1.15));
            batch.rect([left, top], [width * life, 1.0], shade(LIFE, 1.6));
            let flash = self.flash(bar);
            batch.rect([left, top], [width * life, height], [255, 255, 255, flash]);
            batch.fade_since(began, bar.small.shown());
        }
    }

    /// Draws the big bar centered in a view `view` wide. If open panels leave
    /// only `left` to `right` free, it moves just enough to fit, or hides if
    /// there is no room.
    pub fn draw_big(
        &self,
        batch: &mut SpriteBatch,
        font: &Font,
        view: f32,
        (left, right): (f32, f32),
    ) {
        let Some(focus) = &self.focus else {
            return;
        };
        let Some((_, bar)) = self.bars.iter().find(|(id, _)| *id == focus.id) else {
            return;
        };
        let (width, height) = BIG;
        let Some(x) = big_left(view, (left, right)) else {
            return;
        };
        let began = batch.len();
        let y = BIG_TOP;
        draw_frame(batch, [x, y], if focus.unique { GOLD } else { STONE });
        batch.rect([x, y], [width, height], EMPTY);

        let (life, lost) = bar.ends();
        let (life, lost) = (width * life, width * lost);
        // One plain color with a soft highlight on top and a little shadow
        // at the bottom (per-row shades looked striped when scaled up).
        let beat = if bar.life.at() < LOW && self.animated {
            0.15 * (self.clock * 5.0).sin()
        } else {
            0.0
        };
        batch.rect([x, y], [lost, height], shade(LOST, 0.75));
        batch.rect([x, y], [life, height], shade(LIFE, 1.1 + beat));
        batch.rect([x, y + 1.0], [life, height * 0.35], [255, 190, 170, 34]);
        batch.rect([x, y + height - 3.0], [life, 3.0], [0, 0, 0, 60]);
        if self.animated {
            self.draw_liquid(batch, [x, y], life);
        }
        if life > 1.0 && life < width {
            batch.rect([x + life - 1.0, y], [1.0, height], [255, 150, 110, 255]);
        }
        let flash = self.flash(bar);
        batch.rect([x, y], [life, height], [255, 255, 255, flash]);

        let color = if focus.unique {
            TextColor::Gold
        } else {
            TextColor::White
        };
        let middle = [x + width / 2.0, y + 2.0];
        font.draw_outlined(batch, focus.name, middle, color);
        batch.fade_since(began, self.big.shown());
    }

    /// Light that wanders through the first `life` units of the big bar at
    /// `at`, and a gleam that runs along it now and then.
    fn draw_liquid(&self, batch: &mut SpriteBatch, at: [f32; 2], life: f32) {
        const STEP: f32 = 2.0;
        let height = BIG.1;
        for column in 0..(life / STEP) as u32 {
            let x = column as f32 * STEP;
            let wave = (x * 0.06 + self.clock * 1.7).sin() * (x * 0.035 - self.clock * 1.1).sin();
            if wave > 0.0 {
                let color = [255, 110, 60, (45.0 * wave) as u8];
                batch.rect([at[0] + x, at[1] + 2.0], [STEP, height - 4.0], color);
            }
        }
        const GLEAM: f32 = 18.0;
        let from = (self.clock % 5.0) * 170.0 - GLEAM;
        let (start, end) = (from.max(0.0), (from + GLEAM).min(life));
        if end > start {
            batch.rect(
                [at[0] + start, at[1]],
                [end - start, height],
                [255, 220, 200, 26],
            );
        }
    }

    /// How white a bar is just after a hit.
    fn flash(&self, bar: &Bar) -> u8 {
        if self.animated {
            (90.0 * bar.after_hit(FLASH)) as u8
        } else {
            0
        }
    }
}

/// `color`, `light` times as bright.
fn shade(color: [f32; 3], light: f32) -> [u8; 4] {
    let [r, g, b] = color.map(|c| (c * light).clamp(0.0, 255.0) as u8);
    [r, g, b, 255]
}

/// The thin frame around the big bar whose inside is at `at`, with a small
/// point at both ends.
fn draw_frame(batch: &mut SpriteBatch, at: [f32; 2], color: [u8; 4]) {
    let (width, height) = BIG;
    for (by, color) in [(3.0, BLACK), (2.0, color), (1.0, BLACK)] {
        let size = [width + 2.0 * by, height + 2.0 * by];
        batch.rect([at[0] - by, at[1] - by], size, color);
    }
    let middle = at[1] + height / 2.0;
    for (x, out) in [(at[0] - 2.0, -1.0), (at[0] + width + 2.0, 1.0)] {
        for row in -3..=3 {
            let long = (4 - i32::abs(row)) as f32;
            let left = if out < 0.0 { x - long } else { x };
            batch.rect([left, middle + row as f32 - 0.5], [long, 1.0], color);
        }
    }
}

/// Where the big bar begins in a view that is `view` wide and free from
/// `left` to `right`, if there is room for it.
fn big_left(view: f32, (left, right): (f32, f32)) -> Option<f32> {
    let (first, last) = (left + ENDS, right - ENDS - BIG.0);
    (first <= last).then(|| ((view - BIG.0) / 2.0).clamp(first, last).round())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_do_not_push_the_big_bar_away() {
        // A 16:9 screen; a panel is 320 wide.
        let alone = big_left(853.0, (0.0, 853.0));
        assert_eq!(alone, Some(332.0));
        assert_eq!(big_left(853.0, (320.0, 853.0)), alone);
        assert_eq!(big_left(853.0, (0.0, 533.0)), alone);
        assert_eq!(big_left(853.0, (320.0, 533.0)), alone);
        // On a 4:3 screen it has to, and between two panels it goes.
        assert_eq!(big_left(640.0, (320.0, 640.0)), Some(328.0));
        assert_eq!(big_left(640.0, (320.0, 320.0)), None);
    }

    #[test]
    fn what_was_lost_shows_for_a_moment() {
        let mut bar = Bar::default();
        assert!(!bar.step((100, 100), 0.01, true), "new, not hurt");
        assert_eq!(bar.ends(), (1.0, 1.0));
        assert!(bar.step((40, 100), 0.01, true));
        for _ in 0..30 {
            assert!(!bar.step((40, 100), 0.01, true));
        }
        let (life, lost) = bar.ends();
        assert!(life < 0.45 && lost == 1.0, "{life} {lost}");
        for _ in 0..200 {
            bar.step((40, 100), 0.01, true);
        }
        assert_eq!(bar.ends(), (0.4, 0.4));
    }

    #[test]
    fn without_animations_it_jumps() {
        let mut bar = Bar::default();
        bar.step((100, 100), 0.01, false);
        assert!(bar.step((25, 100), 0.01, false));
        assert_eq!(bar.ends(), (0.25, 0.25));
        bar.step((-64, 100), 0.01, false);
        assert_eq!(bar.ends(), (0.0, 0.0), "dead, not less than nothing");
    }

    #[test]
    fn a_monster_first_seen_hurt_does_not_flash() {
        let mut bar = Bar::default();
        bar.step((30, 100), 0.01, true);
        assert_eq!(bar.after_hit(FLASH), 0.0);
        assert_eq!(bar.ends(), (0.3, 0.3));
    }
}
