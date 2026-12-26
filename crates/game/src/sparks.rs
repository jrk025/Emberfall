//! Sparks and smoke above fires, embers over lava and dust in the light of
//! the dungeon (see "Sparks, smoke and dust" in `docs/mechanics/lighting.md`).
//! Not in the original. Purely visual: the game logic never reads it.

use std::collections::HashMap;

use d1_assets::Assets;
use d1_core::level::{GridPos, grid_position, pillar_at, pillar_center};
use d1_core::light_field::LightField;
use d1_core::math::Vec2;
use d1_core::missile::{Blast, Kind};
use d1_core::rng::Rng;
use d1_core::world::World;
use d1_formats::{IndexedImage, Palette};
use d1_render::SpriteBatch;

use crate::level_view::{LevelSprites, visible_pillars};

/// There are never more at once.
const MOST: usize = 700;
/// So many of each come up in a second: from one flame, from one candle, from
/// one pillar of lava.
const SPARKS_OF_A_FLAME: f32 = 5.0;
const SMOKE_OF_A_FLAME: f32 = 3.0;
const SMOKE_OF_A_CANDLE: f32 = 1.1;
const EMBERS_OF_LAVA: f32 = 0.30;
/// Grains of dust that begin to float in a second, in 100 × 100 pixels.
const DUST: f32 = 0.8;
/// Dust shows where it is at least so bright, from 0 to 1.
const DUST_NEEDS: f32 = 0.3;
/// Walls hide what is so many pillars behind them.
const HIDDEN_BY: i32 = 3;
/// A missile flies so high above the floor, in pixels.
const MISSILE_HEIGHT: f32 = 32.0;
/// A picture with fewer burning pixels is that of a candle.
const A_FLAME: usize = 14;

const SPARK: [u8; 3] = [255, 158, 62];
const SMOKE: [u8; 3] = [150, 136, 124];
const MOTE: [u8; 3] = [236, 218, 186];

/// What floats in the air.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort {
    Spark,
    /// Smoke of a fire, or the thin one of a candle.
    Smoke {
        thin: bool,
    },
    Dust,
}

/// One of them.
#[derive(Debug, Clone, Copy)]
struct Bit {
    sort: Sort,
    /// Where it is, in world pixels, and the ground below it.
    at: Vec2,
    ground: Vec2,
    /// Pixels per second.
    speed: Vec2,
    /// Seconds since it began, and how many it has.
    age: f32,
    lasts: f32,
    /// Its own: how it sways.
    phase: f32,
}

/// Where a picture burns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flame {
    /// The middle of the top of the flame, from the picture's corner.
    top: Vec2,
    /// Half its width.
    half: f32,
    candle: bool,
}

/// The flames of the objects on a level, by the name of their file.
pub type Flames = HashMap<String, (Flame, (u32, u32))>;

/// Finds the flames in the pictures of all objects of `world` that give
/// light.
pub fn find_flames(assets: &mut Assets, world: &World, palette: &Palette) -> Flames {
    let mut flames = Flames::new();
    for data in world.objects.iter().map(|o| o.data()) {
        if data.light == 0 || flames.contains_key(&data.file) {
            continue;
        }
        let picture = assets.animation(&data.path(), Some(data.width));
        let first = picture
            .ok()
            .and_then(|a| a.groups.first()?.first().cloned());
        if let Some(image) = first
            && let Some(flame) = flame_in(&image, palette)
        {
            flames.insert(data.file.clone(), (flame, (image.width, image.height)));
        }
    }
    flames
}

/// True for the strong yellows and oranges that fire and lava are painted in
/// (the shader asks the same, see `glow` in `sprites.wgsl`).
pub fn burns([r, g, b]: [u8; 3]) -> bool {
    let [r, g, b] = [r, g, b].map(f32::from);
    r > 102.0 && (r - b) / r > 0.66 && g / r > 0.31
}

fn flame_in(image: &IndexedImage, palette: &Palette) -> Option<Flame> {
    let mut burning = Vec::new();
    let mut tip = None;
    for y in 0..image.height {
        for x in 0..image.width {
            let Some(index) = image.get(x, y) else {
                continue;
            };
            tip = tip.or(Some((x, y)));
            if burns(palette.colors[usize::from(index)]) {
                burning.push((x, y));
            }
        }
    }
    if burning.len() < A_FLAME {
        let (x, y) = tip?;
        return Some(Flame {
            top: Vec2::new(x as f32, y as f32),
            half: 0.5,
            candle: true,
        });
    }
    // The topmost pixels may be loose tongues; most of it is below them.
    let top = burning[burning.len() / 8].1;
    let count = burning.len() as f32;
    let middle = burning.iter().map(|p| p.0 as f32).sum::<f32>() / count;
    let away = burning.iter().map(|p| (p.0 as f32 - middle).abs());
    Some(Flame {
        top: Vec2::new(middle, top as f32),
        half: away.sum::<f32>() / count,
        candle: false,
    })
}

/// Everything that floats in the air now.
#[derive(Debug)]
pub struct Sparks {
    bits: Vec<Bit>,
    rng: Rng,
    /// Seconds that have gone by since the last step.
    waiting: f32,
}

impl Default for Sparks {
    fn default() -> Self {
        Sparks {
            bits: Vec::new(),
            rng: Rng::new(0x5_0a12),
            waiting: 0.0,
        }
    }
}

impl Sparks {
    /// Forgets everything (the hero went somewhere else).
    pub fn clear(&mut self) {
        self.bits.clear();
        self.waiting = 0.0;
    }

    /// `seconds` of the game go by; the next [`Sparks::step`] uses them.
    pub fn wait(&mut self, seconds: f32) {
        self.waiting += seconds;
    }

    /// Moves everything on and lets new ones begin in `view` (left, top,
    /// width, height). Dust needs the smooth light.
    pub fn step(
        &mut self,
        world: &World,
        (flames, level): (&Flames, &LevelSprites),
        light: Option<&LightField>,
        view: [f32; 4],
    ) {
        let seconds = std::mem::take(&mut self.waiting).min(0.1);
        if seconds <= 0.0 {
            return;
        }
        self.bits.retain_mut(|bit| bit.go_on(seconds));
        if world.dungeon.is_none() {
            return;
        }
        let seen = |square: GridPos| world.vision.is_visible(square);
        for object in world.objects.iter().filter(|o| seen(o.square)) {
            let Some((flame, (width, height))) = flames.get(&object.data().file) else {
                continue;
            };
            let feet = pillar_center(object.square);
            let corner = Vec2::new(feet.x - *width as f32 / 2.0, feet.y + 16.0 - *height as f32);
            let top = corner + flame.top;
            if !inside(view, top, 40.0) {
                continue;
            }
            let (smoke, sparks) = if flame.candle {
                (SMOKE_OF_A_CANDLE, 0.0)
            } else {
                (SMOKE_OF_A_FLAME, SPARKS_OF_A_FLAME)
            };
            let thin = flame.candle;
            for _ in 0..self.how_many(smoke * seconds) {
                self.begin(Sort::Smoke { thin }, (top, feet), flame.half);
            }
            for _ in 0..self.how_many(sparks * seconds) {
                let from = Vec2::new(top.x, top.y - 4.0);
                self.begin(Sort::Spark, (from, feet), flame.half);
            }
        }
        for missile in world.missiles.iter().filter(|m| seen(m.square)) {
            let Some((rate, wide)) = missile_sparks(missile.kind) else {
                continue;
            };
            let feet = missile.interpolated_position(1.0);
            let from = Vec2::new(feet.x, feet.y - MISSILE_HEIGHT);
            for _ in 0..self.how_many(rate * seconds) {
                self.begin(Sort::Spark, (from, feet), wide);
            }
        }
        if level.has_lava() {
            for pos in visible_pillars(view, 0.0).filter(|&pos| seen(pos)) {
                let lava = world
                    .map
                    .level
                    .pillar(pos)
                    .is_some_and(|p| level.is_lava(p));
                if lava && self.how_many(EMBERS_OF_LAVA * seconds) > 0 {
                    let from = pillar_center(pos);
                    self.begin(Sort::Spark, (from, from), 16.0);
                }
            }
        }
        if let Some(light) = light {
            let size = view[2] * view[3] / 10_000.0;
            for _ in 0..self.how_many(DUST * size * seconds) {
                let mut part = |length: f32| self.rng.unit_f32() * length;
                let at = Vec2::new(view[0] + part(view[2]), view[1] + part(view[3]));
                let ground = Vec2::new(at.x, at.y + 10.0 + part(40.0));
                // Only over floor that no wall or rock in front hides, or it
                // would look like stars on the black.
                let open = [at, ground].into_iter().all(|place| {
                    let (x, y) = pillar_at(place);
                    seen((x, y))
                        && (0..=HIDDEN_BY).all(|d| !world.map.level.flags((x + d, y + d)).solid())
                });
                if open && bright(light, ground) > DUST_NEEDS {
                    self.begin(Sort::Dust, (at, ground), 0.0);
                }
            }
        }
    }

    /// How many of something begin that comes `expected` times on average.
    fn how_many(&mut self, expected: f32) -> u32 {
        let more = self.rng.unit_f32() < expected.fract();
        expected as u32 + u32::from(more)
    }

    /// A new one begins within `half` pixels of `from`, above `ground`.
    fn begin(&mut self, sort: Sort, (from, ground): (Vec2, Vec2), half: f32) {
        if self.bits.len() >= MOST {
            return;
        }
        let mut within = |low: f32, high: f32| low + (high - low) * self.rng.unit_f32();
        let (speed, lasts) = match sort {
            Sort::Spark => (
                Vec2::new(within(-9.0, 9.0), within(-58.0, -26.0)),
                within(0.8, 2.1),
            ),
            Sort::Smoke { thin: false } => (Vec2::new(within(-3.0, 3.0), -20.0), within(1.8, 3.2)),
            Sort::Smoke { thin: true } => (Vec2::new(0.0, -10.0), within(1.0, 1.8)),
            Sort::Dust => (
                Vec2::new(within(-4.0, 4.0), within(-2.5, 3.5)),
                within(3.5, 7.0),
            ),
        };
        self.bits.push(Bit {
            sort,
            at: Vec2::new(from.x + within(-half, half), from.y),
            ground,
            speed,
            age: 0.0,
            lasts,
            phase: within(0.0, std::f32::consts::TAU),
        });
    }

    /// Draws them all over the world.
    pub fn draw(&self, batch: &mut SpriteBatch, light: Option<&LightField>) {
        // Smoke lies behind the sparks that fly in it.
        let smoke = |bit: &&Bit| matches!(bit.sort, Sort::Smoke { .. });
        let (behind, front): (Vec<&Bit>, Vec<&Bit>) = self.bits.iter().partition(smoke);
        for bit in behind.into_iter().chain(front) {
            let (size, [r, g, b], mut strength) = bit.look();
            if let (Some(light), true) = (light, bit.sort != Sort::Spark) {
                let there = bright(light, bit.ground);
                strength *= match bit.sort {
                    Sort::Dust => ((there - DUST_NEEDS) / (1.0 - DUST_NEEDS)).max(0.0),
                    _ => there,
                };
            }
            let alpha = (strength * 255.0).round() as u8;
            if alpha > 0 {
                let sway = bit.sway();
                // In whole pixels of the game's own pictures.
                let corner = |high: f32| {
                    let left = bit.at.x + sway - size / 2.0;
                    [left.round(), (bit.at.y - high / 2.0).round()]
                };
                let color = [r, g, b, alpha];
                if smoke(&bit) {
                    let high = size * 1.6;
                    let own = (bit.phase * 40.0) as u8;
                    batch.smoke(corner(high), [size as u16, high as u16], own, color);
                } else {
                    batch.rect(corner(size), [size; 2], color);
                }
            }
        }
    }
}

impl Bit {
    /// Lets `seconds` go by. False once it is gone.
    fn go_on(&mut self, seconds: f32) -> bool {
        self.age += seconds;
        self.at += self.speed * seconds;
        if self.sort == Sort::Spark {
            // The air slows it down.
            self.speed = self.speed * (1.0 - 0.5 * seconds);
        }
        self.age < self.lasts
    }

    /// How far the air carries it aside now.
    fn sway(&self) -> f32 {
        let (far, fast) = match self.sort {
            Sort::Spark => (2.5, 4.0),
            Sort::Smoke { thin: false } => (3.0, 1.6),
            Sort::Smoke { thin: true } => (1.0, 2.4),
            Sort::Dust => (3.0, 0.7),
        };
        far * ((self.age * fast + self.phase).sin() - self.phase.sin())
    }

    /// Its size in pixels, its color, and how strong it is from 0 to 1.
    fn look(&self) -> (f32, [u8; 3], f32) {
        let part = self.age / self.lasts;
        // Comes softly and goes softly.
        let there = (part / 0.2).min(1.0) * ((1.0 - part) / 0.6).min(1.0);
        match self.sort {
            Sort::Spark => {
                let [r, g, b] = SPARK;
                // It cools down to red.
                let cold = |c: u8, left: f32| (f32::from(c) * (1.0 - part * (1.0 - left))) as u8;
                let color = [cold(r, 0.9), cold(g, 0.35), cold(b, 0.2)];
                (1.0, color, ((1.0 - part) / 0.5).min(1.0))
            }
            Sort::Smoke { thin: false } => (9.0 + 11.0 * part, SMOKE, 0.3 * there),
            Sort::Smoke { thin: true } => (4.0 + 4.0 * part, SMOKE, 0.25 * there),
            Sort::Dust => (1.0, MOTE, 0.35 * there),
        }
    }
}

/// How many sparks a second a missile gives, and how far around it.
fn missile_sparks(kind: Kind) -> Option<(f32, f32)> {
    match kind {
        Kind::Firebolt | Kind::FireArrow => Some((12.0, 3.0)),
        Kind::Fireball | Kind::MagmaBall | Kind::Elemental => Some((22.0, 6.0)),
        Kind::Blast(Blast::Small) => Some((30.0, 12.0)),
        Kind::Blast(Blast::Big) => Some((55.0, 24.0)),
        Kind::FireWall | Kind::FlameWave | Kind::Inferno { delay: 0 } => Some((4.0, 12.0)),
        _ => None,
    }
}

/// How bright the ground is at `place`, in world pixels.
fn bright(light: &LightField, place: Vec2) -> f32 {
    light.at(grid_position(place)).0
}

/// True if `at` is in `view` or less than `beyond` pixels away from it.
fn inside([left, top, width, height]: [f32; 4], at: Vec2, beyond: f32) -> bool {
    (left - beyond..left + width + beyond).contains(&at.x)
        && (top - beyond..top + height + beyond).contains(&at.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fire_is_yellow_and_orange_but_blood_is_not() {
        assert!(burns([255, 200, 40]));
        assert!(burns([240, 110, 20]));
        assert!(!burns([200, 10, 10]), "blood");
        assert!(!burns([180, 160, 130]), "stone");
        assert!(!burns([60, 40, 5]), "too dark");
    }

    #[test]
    fn a_flame_is_found_in_its_picture() {
        let mut palette = Palette::grayscale();
        palette.colors[1] = [255, 180, 30];
        let mut image = IndexedImage {
            width: 20,
            height: 30,
            pixels: vec![None; 600],
        };
        // A pole with a fire on it.
        for y in 10..30 {
            image.pixels[y * 20 + 9] = Some(90);
        }
        let pole = flame_in(&image, &palette).unwrap();
        assert!(pole.candle, "nothing burns: its tip counts");
        assert_eq!(pole.top, Vec2::new(9.0, 10.0));
        for y in 4..10 {
            for x in 6..13 {
                image.pixels[y * 20 + x] = Some(1);
            }
        }
        let fire = flame_in(&image, &palette).unwrap();
        assert!(!fire.candle);
        assert_eq!(fire.top, Vec2::new(9.0, 4.0));
        assert!((1.0..3.0).contains(&fire.half));
    }

    #[test]
    fn sparks_rise_and_go_out() {
        let mut sparks = Sparks::default();
        let from = Vec2::new(100.0, 100.0);
        for _ in 0..2 * MOST {
            sparks.begin(Sort::Spark, (from, from), 2.0);
        }
        assert_eq!(sparks.bits.len(), MOST, "there is an end to it");
        sparks.bits.retain_mut(|bit| bit.go_on(0.4));
        assert!(sparks.bits.iter().all(|bit| bit.at.y < 95.0));
        let mut batch = SpriteBatch::new();
        sparks.draw(&mut batch, None);
        assert_eq!(batch.len(), MOST);
        for _ in 0..10 {
            sparks.bits.retain_mut(|bit| bit.go_on(0.2));
        }
        assert!(sparks.bits.is_empty());
    }
}
