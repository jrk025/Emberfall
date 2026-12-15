//! The blood stain shapes that [`crate::blood`] puts on floors and walls.
//! They are built from random round blobs when the game starts (no original
//! art). Each gives the blood's thickness at every point.

use std::f32::consts::{PI, TAU};
use std::ops::Range;

use d1_core::math::Vec2;
use d1_core::rng::Rng;
use d1_render::{Gpu, STAIN_SHAPES, STAIN_SIZE, SpriteRenderer};

/// Thrown over the floor toward +x.
pub const SPLASHES: Range<u8> = 0..34;
/// Drops that came in low, flying toward +x.
pub const STREAKS: Range<u8> = 34..54;
/// Run out of a body: grows from its middle.
pub const POOLS: Range<u8> = 54..66;
/// Single drops and small groups of them.
pub const DROPS: Range<u8> = 66..78;
/// Thrown at a wall, and running down it: the splash is there with
/// [`BEFORE_RUNNING`], the runs come after it.
pub const WALL_SPLASHES: Range<u8> = 78..112;
/// Splinters of bone.
pub const SPLINTERS: Range<u8> = 112..120;
/// Soles of left and right boots, toes toward +x.
pub const LEFT_FEET: Range<u8> = 120..124;
pub const RIGHT_FEET: Range<u8> = 124..128;

/// How much of a wall splash is there before it runs down.
pub const BEFORE_RUNNING: f32 = 0.45;

/// Makes all shapes, as `seed` wants them, and gives them to the renderer.
pub fn load(renderer: &SpriteRenderer, gpu: &Gpu, seed: u64) {
    for shape in 0..STAIN_SHAPES {
        renderer.set_stain_shape(gpu, shape, &points(shape as u8, seed));
    }
}

/// The points of shape number `shape`.
fn points(shape: u8, seed: u64) -> Vec<u8> {
    let mut paper = Paper::new(seed.wrapping_mul(1000).wrapping_add(u64::from(shape)));
    if SPLASHES.contains(&shape) {
        paper.splash();
    } else if STREAKS.contains(&shape) {
        paper.streak();
    } else if POOLS.contains(&shape) {
        paper.pool();
    } else if DROPS.contains(&shape) {
        paper.drops();
    } else if WALL_SPLASHES.contains(&shape) {
        paper.wall_splash();
    } else if SPLINTERS.contains(&shape) {
        paper.splinters();
    } else {
        paper.sole(if LEFT_FEET.contains(&shape) {
            1.0
        } else {
            -1.0
        });
    }
    paper.finish()
}

/// A shape while it is made. Its places go from −1 to 1.
struct Paper {
    thick: Vec<f32>,
    rng: Rng,
    /// Random values that make edges uneven.
    uneven: Vec<f32>,
}

/// How far it is from `from` to the edge of a shape, in the way of `angle`.
fn far_from(from: Vec2, angle: f32) -> f32 {
    let along = from.x * angle.cos() + from.y * angle.sin();
    let inside = 1.0 - from.x * from.x - from.y * from.y;
    0.95 * ((along * along + inside).sqrt() - along)
}

const SIDE: usize = STAIN_SIZE as usize;
/// The random values lie on a grid with so many on a side.
const UNEVEN: usize = 24;

impl Paper {
    fn new(seed: u64) -> Paper {
        let mut rng = Rng::new(seed);
        Paper {
            thick: vec![0.0; SIDE * SIDE],
            uneven: (0..UNEVEN * UNEVEN)
                .map(|_| rng.unit_f32() * 2.0 - 1.0)
                .collect(),
            rng,
        }
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.rng.unit_f32()
    }

    fn at(x: usize, y: usize) -> Vec2 {
        let place = |i: usize| (i as f32 + 0.5) / SIDE as f32 * 2.0 - 1.0;
        Vec2::new(place(x), place(y))
    }

    /// How uneven edges are at `at`: −1 to 1, changing softly.
    fn unevenness(&self, at: Vec2) -> f32 {
        let place = |v: f32| (v * 0.5 + 0.5).clamp(0.0, 1.0) * (UNEVEN - 2) as f32;
        let (x, y) = (place(at.x), place(at.y));
        let value =
            |dx: usize, dy: usize| self.uneven[(y as usize + dy) * UNEVEN + x as usize + dx];
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let (tx, ty) = (x.fract(), y.fract());
        mix(
            mix(value(0, 0), value(1, 0), tx),
            mix(value(0, 1), value(1, 1), tx),
            ty,
        )
    }

    /// Blood as thick as `most` in the middle, from `from` to `to`, with a
    /// radius that goes from `wide.0` to `wide.1`.
    fn run(&mut self, (from, to): (Vec2, Vec2), wide: (f32, f32), most: (f32, f32)) {
        let reach = wide.0.max(wide.1) * 1.4;
        let index = |v: f32| ((v * 0.5 + 0.5) * SIDE as f32).clamp(0.0, SIDE as f32) as usize;
        let way = to - from;
        let length = (way.x * way.x + way.y * way.y).max(1e-6);
        for y in index(from.y.min(to.y) - reach)..index(from.y.max(to.y) + reach) {
            for x in index(from.x.min(to.x) - reach)..index(from.x.max(to.x) + reach) {
                let at = Self::at(x, y);
                let off = at - from;
                let along = ((off.x * way.x + off.y * way.y) / length).clamp(0.0, 1.0);
                let beside = off - way * along;
                let radius = wide.0 + (wide.1 - wide.0) * along;
                let away = (beside.x * beside.x + beside.y * beside.y).sqrt() / radius;
                let away = away * (1.0 + 0.28 * self.unevenness(at));
                // Flat on top and round at the edge, like a drop on stone.
                let round = (1.0 - away * away).max(0.0).sqrt();
                let thick = round * (most.0 + (most.1 - most.0) * along);
                let here = &mut self.thick[y * SIDE + x];
                *here = here.max(thick);
            }
        }
    }

    fn blob(&mut self, at: Vec2, radius: f32, thick: f32) {
        self.run((at, at), (radius, radius), (thick, thick));
    }

    /// Thrown toward +x: thick where it fell first, then rays and drops.
    /// No two are alike: a thin spurt, a wide burst, or anything between.
    fn splash(&mut self) {
        let heart = Vec2::new(-0.42, 0.0);
        let wide = self.between(0.35, 1.7);
        let body = self.between(0.45, 1.15);
        // Where most of it goes, a little off the way of the blow.
        let lean = self.between(-0.3, 0.3);
        for _ in 0..4 + self.rng.below(8) {
            let at = Vec2::new(self.between(-0.2, 0.32), self.between(-0.2, 0.2));
            let radius = self.between(0.07, 0.19) * body;
            let thick = self.between(0.7, 1.0);
            self.blob(heart + at * body, radius, thick);
        }
        for _ in 0..7 + self.rng.below(16) {
            let turn = self.between(-1.0, 1.0);
            let angle = lean + turn * turn.abs() * wide;
            // Seldom far, and never out of the picture.
            let far = self.between(0.3, 1.36) * self.between(0.55, 1.0);
            self.ray(heart, angle, far.min(far_from(heart, angle)));
        }
        for _ in 0..self.rng.below(9) {
            // A little flies back.
            let angle = PI + self.between(-1.5, 1.5);
            let far = self.between(0.15, 0.42);
            self.ray(heart, angle, far);
        }
        let count = 8 + self.rng.below(34);
        self.sprinkle(count, Vec2::new(0.15, lean * 0.5), 0.8);
    }

    /// Blood that flew `far` from `heart`: thinner and thinner, then drops.
    fn ray(&mut self, heart: Vec2, angle: f32, far: f32) {
        let way = Vec2::new(angle.cos(), angle.sin());
        let torn = self.between(0.35, 0.75);
        let wide = self.between(0.035, 0.075);
        let start = heart + way * 0.08;
        self.run(
            (start, heart + way * (far * torn)),
            (wide, wide * 0.3),
            (0.8, 0.45),
        );
        let mut at = torn + self.between(0.05, 0.15);
        while at < 1.0 {
            // Drops that came in low are long.
            let size = self.between(0.014, 0.036);
            let long = size * self.between(0.8, 3.0);
            let from = heart + way * (far * at);
            self.run((from, from + way * long), (size, size * 0.7), (0.7, 0.5));
            at += self.between(0.08, 0.26);
        }
    }

    /// A drop that hit the floor low: its body, the tail it tore and what
    /// jumped on from it.
    fn streak(&mut self) {
        let start = self.between(-0.7, -0.35);
        let wide = self.between(0.13, 0.28);
        let end = self.between(-0.05, 0.55);
        let aside = self.between(-0.08, 0.08);
        let tail = wide * self.between(0.2, 0.6);
        self.run(
            (Vec2::new(start, 0.0), Vec2::new(end, aside)),
            (wide, tail),
            (0.95, 0.6),
        );
        for _ in 0..self.rng.below(5) {
            let angle = self.between(-0.7, 0.7);
            let far = self.between(0.4, 1.2);
            let way = Vec2::new(angle.cos(), angle.sin());
            let from = Vec2::new(start, 0.0);
            let far = far.min(far_from(from, angle));
            let size = self.between(0.04, 0.1);
            self.run(
                (from + way * (far * 0.8), from + way * far),
                (size, size * 0.6),
                (0.7, 0.5),
            );
        }
    }

    /// The sole of a boot; `inside` is 1 if its inner side is toward +y. Some
    /// of the blood stays away, where the sole has its gaps.
    fn sole(&mut self, inside: f32) {
        let thick = self.between(0.8, 1.0);
        let ball = Vec2::new(0.3, 0.06 * inside);
        let toe = Vec2::new(0.62, 0.12 * inside);
        self.run((ball, toe), (0.32, 0.23), (thick, thick));
        self.run((Vec2::new(-0.1, 0.0), ball), (0.17, 0.3), (0.5, thick));
        let heel = Vec2::new(-0.58, 0.02 * inside);
        self.run(
            (heel, heel + Vec2::new(0.16, 0.0)),
            (0.24, 0.23),
            (thick, thick),
        );
        for (value, i) in self.thick.iter_mut().zip(0..) {
            let gap = (i % SIDE) % 18 < 5;
            if gap {
                *value *= 0.6;
            }
        }
        for _ in 0..7 {
            let at = Vec2::new(self.between(-0.8, 0.8), self.between(-0.25, 0.25));
            let size = self.between(0.05, 0.13);
            self.lift(at, size);
        }
    }

    /// Takes blood away around `at`.
    fn lift(&mut self, at: Vec2, size: f32) {
        for (i, value) in self.thick.iter_mut().enumerate() {
            let away = (Self::at(i % SIDE, i / SIDE) - at).length() / size;
            *value *= away.clamp(0.25, 1.0);
        }
    }

    /// `count` tiny drops within `wide` of `middle`.
    fn sprinkle(&mut self, count: u32, middle: Vec2, wide: f32) {
        for _ in 0..count {
            let angle = self.between(0.0, TAU);
            let far = wide * self.rng.unit_f32().sqrt();
            let at = middle + Vec2::new(angle.cos(), angle.sin()) * far;
            let size = self.between(0.008, 0.022);
            let thick = self.between(0.35, 0.65);
            self.blob(at, size, thick);
        }
    }

    /// Thickest in the middle, so that it grows when more and more shows.
    fn pool(&mut self) {
        let uneven = self.between(0.5, 1.5);
        let waves: Vec<(f32, f32, f32)> = (1..7)
            .map(|n| {
                let strong = self.between(0.0, 0.22) * uneven / (n as f32).sqrt();
                (n as f32, self.between(0.0, TAU), strong)
            })
            .collect();
        for y in 0..SIDE {
            for x in 0..SIDE {
                let at = Self::at(x, y);
                let angle = at.y.atan2(at.x);
                let edge: f32 = waves.iter().map(|w| w.2 * (angle * w.0 + w.1).sin()).sum();
                let edge = 0.6 * (1.0 + edge).clamp(0.35, 1.45) + 0.07 * self.unevenness(at);
                let away = (at.x * at.x + at.y * at.y).sqrt() / edge;
                self.thick[y * SIDE + x] = (1.0 - away * away).max(0.0);
            }
        }
        for _ in 0..5 {
            let angle = self.between(0.0, TAU);
            let at = Vec2::new(angle.cos(), angle.sin()) * self.between(0.72, 0.92);
            let size = self.between(0.02, 0.05);
            self.blob(at, size, 0.3);
        }
    }

    fn drops(&mut self) {
        if self.rng.below(3) == 0 {
            // One that burst.
            let size = self.between(0.25, 0.48);
            self.blob(Vec2::new(0.0, 0.0), size, 0.9);
            for _ in 0..3 + self.rng.below(8) {
                let angle = self.between(0.0, TAU);
                let way = Vec2::new(angle.cos(), angle.sin());
                let far = self.between(0.45, 0.88);
                let wide = self.between(0.06, 0.14);
                self.run((way * 0.2, way * far), (wide, wide * 0.4), (0.6, 0.4));
            }
            return;
        }
        for _ in 0..3 + self.rng.below(8) {
            let angle = self.between(0.0, TAU);
            let at = Vec2::new(angle.cos(), angle.sin()) * self.between(0.0, 0.75);
            let size = self.between(0.07, 0.24);
            self.blob(at, size, 0.8);
        }
    }

    fn wall_splash(&mut self) {
        // What is there before it runs down is thicker than the runs.
        let heart = Vec2::new(self.between(-0.12, 0.12), self.between(-0.42, -0.3));
        let first = 1.0 - BEFORE_RUNNING + 0.05;
        // Wide or tall, a full burst or only a spray.
        let shape = Vec2::new(self.between(0.6, 1.25), self.between(0.6, 1.1));
        let body = self.between(0.5, 1.1);
        // The blow often came from one side.
        let lean = self.between(0.0, TAU);
        let one_sided = self.between(0.0, 0.6);
        let place = |way: Vec2| Vec2::new(way.x * shape.x, way.y * shape.y);
        let mut sources = Vec::new();
        for _ in 0..4 + self.rng.below(7) {
            let at = Vec2::new(self.between(-0.2, 0.2), self.between(-0.17, 0.17));
            let at = heart + place(at);
            let radius = self.between(0.05, 0.14) * body;
            self.blob(at, radius, 1.0);
            sources.push((at, radius));
        }
        for _ in 0..12 + self.rng.below(26) {
            let angle = self.between(0.0, TAU);
            let weak = 1.0 - one_sided * (0.5 - 0.5 * (angle - lean).cos());
            let far = self.between(0.2, 0.62) * weak;
            let way = place(Vec2::new(angle.cos(), angle.sin()));
            let wide = self.between(0.016, 0.05);
            self.run(
                (heart + way * 0.1, heart + way * (far * 0.7)),
                (wide, wide * 0.4),
                (1.0, first + 0.1),
            );
            let size = self.between(0.012, 0.032);
            self.blob(heart + way * far, size, first + 0.15);
        }
        for _ in 0..10 + self.rng.below(26) {
            let angle = self.between(0.0, TAU);
            let far = self.between(0.25, 0.62);
            let at = heart + place(Vec2::new(angle.cos(), angle.sin())) * far;
            let size = self.between(0.009, 0.02);
            self.blob(at, size, first + 0.1);
        }
        for (i, (at, radius)) in sources.into_iter().enumerate() {
            let mut x = at.x + self.between(-0.6, 0.6) * radius;
            let mut y = at.y + radius * 0.5;
            let floor = (1.0 - x * x).max(0.0).sqrt() - 0.06;
            // A few run far, most only a little.
            let far = self.rng.unit_f32();
            let least = if i == 0 { 0.5 } else { 0.1 };
            let end = (y + least + 1.15 * far * far).min(floor);
            let wide = self.between(0.014, 0.03);
            let long = end - y;
            let mut thick = first;
            while y < end {
                // It looks for its way between the stones.
                let next = (y + 0.08).min(end);
                let aside = x + self.between(-0.014, 0.014);
                let thinner = first - 0.42 * (1.0 - (end - next) / long);
                self.run(
                    (Vec2::new(x, y), Vec2::new(aside, next)),
                    (wide, wide),
                    (thick, thinner),
                );
                (x, y, thick) = (aside, next, thinner);
            }
            self.blob(Vec2::new(x, y), wide * 1.5, thick);
        }
    }

    fn splinters(&mut self) {
        for _ in 0..9 + self.rng.below(12) {
            let angle = self.between(0.0, TAU);
            let far = 0.85 * self.rng.unit_f32().sqrt();
            let at = Vec2::new(angle.cos(), angle.sin()) * far;
            let turn = self.between(0.0, TAU);
            let long = self.between(0.03, 0.13);
            let way = Vec2::new(turn.cos(), turn.sin()) * long;
            let wide = self.between(0.018, 0.034);
            self.run((at - way, at + way), (wide, wide * 0.6), (1.0, 0.7));
        }
        self.sprinkle(24, Vec2::new(0.0, 0.0), 0.9);
    }

    fn finish(self) -> Vec<u8> {
        let byte = |t: &f32| (t.clamp(0.0, 1.0) * 255.0).round() as u8;
        self.thick.iter().map(byte).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many points of `shape` are thicker than `than`.
    fn covered(shape: u8, than: f32) -> usize {
        let limit = (than * 255.0) as u8;
        points(shape, 5).iter().filter(|&&t| t > limit).count()
    }

    #[test]
    fn every_shape_is_there_and_leaves_stone_free() {
        for shape in 0..STAIN_SHAPES as u8 {
            let part = covered(shape, 0.05) as f32 / (SIDE * SIDE) as f32;
            assert!((0.02..0.6).contains(&part), "{shape}: {part}");
        }
    }

    #[test]
    fn no_two_are_alike() {
        for shapes in [
            SPLASHES,
            STREAKS,
            POOLS,
            DROPS,
            WALL_SPLASHES,
            SPLINTERS,
            LEFT_FEET,
        ] {
            let all: std::collections::HashSet<_> =
                shapes.clone().map(|shape| points(shape, 5)).collect();
            assert_eq!(all.len(), shapes.len());
            assert!(!all.contains(&points(shapes.start, 6)), "another game");
        }
    }

    #[test]
    fn pools_grow_and_wall_splashes_run_down() {
        for pool in POOLS {
            assert!(covered(pool, 0.7) * 2 < covered(pool, 0.05));
        }
        let mut running = 0;
        for splash in WALL_SPLASHES {
            let points = points(splash, 5);
            let lowest = |than: f32| {
                let last = points.iter().rposition(|&t| f32::from(t) > than * 255.0);
                last.unwrap() / SIDE
            };
            let before = lowest(1.0 - BEFORE_RUNNING);
            assert!(before > SIDE / 4, "the splash itself is there at once");
            running += usize::from(lowest(0.05) > before + SIDE / 8);
        }
        assert!(
            running * 4 > WALL_SPLASHES.len() * 3,
            "most run far: {running}"
        );
    }
}
