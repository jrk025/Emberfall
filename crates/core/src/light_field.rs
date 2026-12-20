//! Smooth light, our own addition (see "Smooth light" in
//! `docs/mechanics/lighting.md`). The original [`LightMap`] has one
//! darkness level per pillar and lets light through walls; a [`LightField`]
//! has four points per pillar, colors, and shadows behind walls. It is only
//! for drawing: sight and monster awareness are decided elsewhere.
//!
//! [`LightMap`]: crate::light::LightMap

use std::collections::HashMap;

use crate::level::{GRID_SIZE, GridPos, Level};
use crate::math::Vec2;

/// Points of the field along one side of a pillar.
const PER_PILLAR: usize = 2;
/// Points along one side of the whole field.
pub const SIZE: usize = GRID_SIZE * PER_PILLAR;
/// Wall points take their light from open floor at most this many points
/// away: from the pillar beside them.
const WALL_REACH: i32 = 2;
/// Farther into the rock this part of the light is left with every point,
/// from a little more than all of it.
const LEFT_IN_ROCK: f32 = 0.75;
const ROCK_START: f32 = 1.78;
/// Where light comes from, around the middle of a flame, in pillars.
const FLAME: [(f32, f32); 5] = [
    (0.0, 0.0),
    (0.3, 0.1),
    (-0.1, 0.3),
    (-0.3, -0.1),
    (0.1, -0.3),
];
/// Flickering never makes a light's radius longer than this many times its
/// own.
const MOST_FLICKER: f32 = 1.09;

/// What gives a light: decides its color and whether it flickers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glow {
    /// A hero's own light, or anything else without a color.
    White,
    /// Torches, candles and everything that burns.
    Fire,
    /// Lightning and the town portal.
    Blue,
    /// Holy bolts and bone spirits.
    Pale,
    /// Blood stars and Lazarus's portal.
    Red,
    /// Glowing ground: the lava of the Caves, the Nest and the Crypt.
    Ground,
}

impl Glow {
    /// How much red, green and blue it shows (the strongest is 1).
    fn color(self) -> [f32; 3] {
        match self {
            Glow::White => [1.0, 1.0, 1.0],
            Glow::Fire => [1.0, 0.77, 0.45],
            Glow::Blue => [0.62, 0.78, 1.0],
            Glow::Pale => [0.86, 0.95, 1.0],
            Glow::Red => [1.0, 0.55, 0.50],
            Glow::Ground => [1.0, 0.62, 0.38],
        }
    }
}

/// One light in the dungeon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    /// Where it is, in pillars (with fractions).
    pub at: Vec2,
    /// Its radius in pillars.
    pub radius: u8,
    /// What it comes from.
    pub glow: Glow,
}

impl Light {
    /// Its radius `time` ticks into the game: fire flickers a little and
    /// glowing ground breathes slowly, each one in its own time.
    fn flickering(&self, time: f64) -> f32 {
        let radius = f32::from(self.radius);
        let own = f64::from(self.at.x.round() * 7.3 + self.at.y.round() * 12.7);
        let wave = |speed: f64| (time * speed + own * speed * 9.0).sin() as f32;
        match self.glow {
            Glow::Fire => {
                radius * (1.0 + 0.035 * wave(0.31) + 0.03 * wave(0.83) + 0.02 * wave(1.9))
            }
            Glow::Ground => radius * (1.0 + 0.04 * wave(0.07) + 0.015 * wave(0.19)),
            _ => radius,
        }
    }

    /// Its color while its radius is `radius`: a flame that sinks turns
    /// deeper orange, and whiter as it flares up.
    fn color(&self, radius: f32) -> [f32; 3] {
        let [r, g, b] = self.glow.color();
        if self.glow != Glow::Fire {
            return [r, g, b];
        }
        // From about -0.085 (flaring) to 0.085 (sinking).
        let sink = 1.0 - radius / f32::from(self.radius.max(1));
        [r, g * (1.0 - 1.6 * sink), b * (1.0 - 2.8 * sink)].map(|c| c.clamp(0.0, 1.0))
    }
}

/// How the player wants the light to look (the settings' GRAPHICS tab).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightLook {
    /// How bright lit places are: 1 as made, more is brighter, less darker.
    /// Darkness stays dark.
    pub strength: f32,
    /// How deep the colors are: 0 is white light, 1 as made, 2 twice as deep.
    pub colors: f32,
    /// Fires and lava flicker.
    pub flicker: bool,
}

impl Default for LightLook {
    fn default() -> Self {
        LightLook {
            strength: 1.0,
            colors: 1.0,
            flicker: true,
        }
    }
}

/// Light gathered at one point.
#[derive(Debug, Clone, Copy)]
struct Gathered {
    /// The part of the darkness that is left, from 1 to 0.
    dark: f32,
    /// The lights' colors, each as strong as its light, and their sum.
    color: [f32; 3],
    weight: f32,
}

const NOTHING: Gathered = Gathered {
    dark: 1.0,
    color: [0.0; 3],
    weight: 0.0,
};

/// The light of a whole level. Kept between frames so nothing is allocated
/// anew.
#[derive(Debug, Clone)]
pub struct LightField {
    gathered: Vec<Gathered>,
    /// Brightness, then how much red, green and blue shows, row by row.
    points: Vec<[u8; 4]>,
    /// Which pillars stop light.
    walls: Walls,
    /// Where each light reaches, by its place and radius: kept as long as the
    /// light and the walls stay as they are, for that is most of the work.
    reaches: HashMap<(u32, u32, u8), Reach>,
    /// How the light looks; set it before [`LightField::light_up`].
    pub look: LightLook,
}

impl Default for LightField {
    fn default() -> Self {
        LightField::new()
    }
}

impl LightField {
    /// A dark field.
    pub fn new() -> LightField {
        LightField {
            gathered: vec![NOTHING; SIZE * SIZE],
            points: vec![[0, 255, 255, 255]; SIZE * SIZE],
            walls: Walls::default(),
            reaches: HashMap::new(),
            look: LightLook::default(),
        }
    }

    /// Lights up `level` with `lights`, `time` ticks into the game. Lights
    /// that reach nothing within `reach` pillars of `center` are left out.
    pub fn light_up(
        &mut self,
        level: &Level,
        lights: &[Light],
        time: f64,
        center: Vec2,
        reach: f32,
    ) {
        self.gathered.fill(NOTHING);
        let walls = Walls::of(level);
        if walls != self.walls {
            // Another level, or a door opened.
            self.reaches.clear();
            self.walls = walls;
        }
        for light in lights {
            let radius = if self.look.flicker {
                light.flickering(time)
            } else {
                f32::from(light.radius)
            };
            let far = (light.at.x - center.x)
                .abs()
                .max((light.at.y - center.y).abs());
            if far <= reach + radius + 1.0 {
                self.add(light, radius);
            }
        }
        // What wasn't needed now belongs to something that moved on.
        self.reaches
            .retain(|_, reach| std::mem::take(&mut reach.used));
        let strength = self.look.strength.max(0.01);
        for (point, g) in self.points.iter_mut().zip(&self.gathered) {
            let byte = |part: f32| (part * 255.0).round() as u8;
            // A power keeps the dark at 0 and full light at 1.
            let bright = if strength == 1.0 {
                1.0 - g.dark
            } else {
                (1.0 - g.dark).powf(1.0 / strength)
            };
            let [r, g_, b] = if g.weight > 0.0 {
                g.color.map(|c| byte(c / g.weight))
            } else {
                [255; 3]
            };
            *point = [byte(bright), r, g_, b];
        }
    }

    /// The field for the graphics card: [`SIZE`] × [`SIZE`] points of four
    /// bytes (brightness, red, green, blue).
    pub fn points(&self) -> &[[u8; 4]] {
        &self.points
    }

    /// Brightness (0 to 1) and color at `at`, in pillars, blended between
    /// the four points around it as the graphics card does it.
    pub fn at(&self, at: Vec2) -> (f32, [u8; 3]) {
        let place = |v: f32| (v + 0.5) * PER_PILLAR as f32 - 0.5;
        let (x, y) = (place(at.x), place(at.y));
        let (left, top) = (x.floor(), y.floor());
        let mut sum = [0.0; 4];
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let part = |d: i32, v: f32| if d == 0 { 1.0 - v } else { v };
            let share = part(dx, x - left) * part(dy, y - top);
            let Some(i) = index(left as i32 + dx, top as i32 + dy) else {
                continue;
            };
            for (s, &p) in sum.iter_mut().zip(&self.points[i]) {
                *s += share * f32::from(p);
            }
        }
        let [bright, color @ ..] = sum;
        (bright / 255.0, color.map(|c| c.round() as u8))
    }

    /// True if no light at all falls on the pillar `pos`, its edges
    /// included.
    pub fn is_dark(&self, pos: GridPos) -> bool {
        let first = |v: i32| v * PER_PILLAR as i32 - 1;
        let size = PER_PILLAR as i32 + 2;
        (0..size * size).all(|i| {
            index(first(pos.0) + i % size, first(pos.1) + i / size)
                .is_none_or(|i| self.points[i][0] == 0)
        })
    }

    fn add(&mut self, light: &Light, radius: f32) {
        let key = (light.at.x.to_bits(), light.at.y.to_bits(), light.radius);
        let reach = self
            .reaches
            .entry(key)
            .or_insert_with(|| Reach::new(&self.walls, light));
        reach.used = true;
        let range = radius + 1.0;
        let deep = self.look.colors;
        let color = light
            .color(radius)
            .map(|c| (1.0 - (1.0 - c) * deep).clamp(0.0, 1.0));
        for (i, &arrives) in reach.arrives.iter().enumerate() {
            let i = i as i32;
            let (x, y) = (reach.left + i % reach.side, reach.top + i / reach.side);
            let Some(i) = index(x, y).filter(|_| arrives > 0.0) else {
                continue;
            };
            let (dx, dy) = (place(x) - light.at.x, place(y) - light.at.y);
            let bright = brightness((dx * dx + dy * dy).sqrt() / range) * arrives;
            let g = &mut self.gathered[i];
            g.dark *= 1.0 - bright;
            g.weight += bright;
            for (sum, c) in g.color.iter_mut().zip(color) {
                *sum += c * bright;
            }
        }
    }
}

/// Where a light gets to: a square of points around it.
#[derive(Debug, Clone)]
struct Reach {
    left: i32,
    top: i32,
    side: i32,
    /// How much of the light arrives at each point, whatever its distance.
    arrives: Vec<f32>,
    /// Needed for the picture being made.
    used: bool,
}

impl Reach {
    fn new(walls: &Walls, light: &Light) -> Reach {
        // One point more than the light can reach.
        let range = f32::from(light.radius) * MOST_FLICKER + 1.0;
        let first = |v: f32| ((v - range + 0.5) * PER_PILLAR as f32).floor() as i32 - 1;
        let (left, top) = (first(light.at.x), first(light.at.y));
        let side = (2.0 * range * PER_PILLAR as f32).ceil() as i32 + 3;
        let cell = |x: i32, y: i32| (y * side + x) as usize;
        let inside = |x: i32, y: i32| (0..side).contains(&x) && (0..side).contains(&y);
        let own = square_of(light.at);
        let all = || (0..side * side).map(|i| (i % side, i / side));
        let is_wall: Vec<bool> = all()
            .map(|(x, y)| {
                let pos = square_of(Vec2::new(place(left + x), place(top + y)));
                pos != own && walls.at(pos)
            })
            .collect();

        // Open floor: the light arrives unless a wall lies between. It comes
        // from all of a flame, so shadows get softer with the distance.
        let flame: Vec<Vec2> = FLAME
            .iter()
            .map(|&(x, y)| Vec2::new(light.at.x + x, light.at.y + y))
            .filter(|&at| square_of(at) == own || !walls.at(square_of(at)))
            .collect();
        let direct: Vec<f32> = all()
            .map(|(x, y)| {
                let to = Vec2::new(place(left + x), place(top + y));
                let (dx, dy) = (to.x - light.at.x, to.y - light.at.y);
                let arrives = dx * dx + dy * dy <= range * range && !is_wall[cell(x, y)];
                if !arrives {
                    return 0.0;
                }
                // From how much of the flame the point can be seen.
                let seen = flame.iter().filter(|&&from| walls.open_between(from, to));
                seen.count() as f32 / flame.len() as f32
            })
            .collect();
        // Soft edges: a point is as lit as the open points around it.
        let smoothed: Vec<f32> = all()
            .map(|(x, y)| {
                if is_wall[cell(x, y)] {
                    return 0.0;
                }
                let (mut sum, mut weight) = (0.0, 0.0);
                for (dx, dy) in (-1..=1).flat_map(|y| (-1..=1).map(move |x| (x, y))) {
                    let (nx, ny) = (x + dx, y + dy);
                    if inside(nx, ny) && !is_wall[cell(nx, ny)] {
                        let w = ((2 - i32::abs(dx)) * (2 - i32::abs(dy))) as f32;
                        sum += w * direct[cell(nx, ny)];
                        weight += w;
                    }
                }
                sum / weight
            })
            .collect();
        // Walls, and whatever else stands there, are as lit as the brightest
        // open place beside them.
        let mut arrives = smoothed.clone();
        let solid =
            |x: i32, y: i32| walls.is_solid(square_of(Vec2::new(place(left + x), place(top + y))));
        for (x, y) in all().filter(|&(x, y)| is_wall[cell(x, y)] || solid(x, y)) {
            for ny in (y - WALL_REACH).max(0)..=(y + WALL_REACH).min(side - 1) {
                for nx in (x - WALL_REACH).max(0)..=(x + WALL_REACH).min(side - 1) {
                    let best = &mut arrives[cell(x, y)];
                    *best = best.max(smoothed[cell(nx, ny)]);
                }
            }
        }
        // From there it fades into the rock: once over all points forward
        // and once backward brings it everywhere.
        let beside = arrives.clone();
        let mut deep: Vec<f32> = arrives.iter().map(|a| a * ROCK_START).collect();
        for back in [false, true] {
            for i in 0..side * side {
                let i = if back { side * side - 1 - i } else { i };
                let (x, y) = (i % side, i / side);
                if !is_wall[cell(x, y)] {
                    continue;
                }
                let step = if back { 1 } else { -1 };
                for (nx, ny) in [
                    (x + step, y),
                    (x, y + step),
                    (x + step, y + step),
                    (x - step, y + step),
                ] {
                    if inside(nx, ny) && is_wall[cell(nx, ny)] {
                        let left = deep[cell(nx, ny)] * LEFT_IN_ROCK;
                        let best = &mut deep[cell(x, y)];
                        *best = best.max(left);
                    }
                }
            }
        }
        for (i, arrives) in arrives.iter_mut().enumerate() {
            if is_wall[i] && beside[i] == 0.0 {
                *arrives = deep[i].min(1.0);
            }
        }
        Reach {
            left,
            top,
            side,
            arrives,
            used: true,
        }
    }
}

/// How bright a light is `share` of the way to the end of its reach: full at
/// the light, falling evenly like the original's, with a soft end.
fn brightness(share: f32) -> f32 {
    let left = (1.0 - share).clamp(0.0, 1.0);
    // Below a fifth the straight line bends into a curve that ends flat.
    const BEND: f32 = 0.2;
    if left < BEND {
        left * left * (2.0 * BEND - left) / (BEND * BEND)
    } else {
        left
    }
}

fn index(x: i32, y: i32) -> Option<usize> {
    let inside = 0..SIZE as i32;
    (inside.contains(&x) && inside.contains(&y)).then(|| y as usize * SIZE + x as usize)
}

fn square_of(at: Vec2) -> GridPos {
    (at.x.round() as i32, at.y.round() as i32)
}

/// Where point `v` of the field is, in pillars.
fn place(v: i32) -> f32 {
    (v as f32 + 0.5) / PER_PILLAR as f32 - 0.5
}

/// Which pillars of a level stop light (walls and closed doors), and which
/// are solid: nearly the same ones, but light gets past columns and rocks.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Walls {
    stop_light: Vec<bool>,
    solid: Vec<bool>,
}

impl Walls {
    fn of(level: &Level) -> Walls {
        let size = GRID_SIZE as i32;
        let flags = (0..size * size).map(|i| level.flags((i % size, i / size)));
        let (stop_light, solid) = flags.map(|f| (f.blocks_light(), f.solid())).unzip();
        Walls { stop_light, solid }
    }

    /// The pillar's place in the lists, if it is inside the level.
    fn index((x, y): GridPos) -> Option<usize> {
        let inside = 0..GRID_SIZE as i32;
        (inside.contains(&x) && inside.contains(&y)).then(|| y as usize * GRID_SIZE + x as usize)
    }

    /// True for what stops light, and outside the level.
    fn at(&self, pos: GridPos) -> bool {
        Walls::index(pos).is_none_or(|i| self.stop_light[i])
    }

    fn is_solid(&self, pos: GridPos) -> bool {
        Walls::index(pos).is_none_or(|i| self.solid[i])
    }

    /// True if no wall lies on the straight line between two places. The
    /// squares they are on themselves don't count.
    fn open_between(&self, from: Vec2, to: Vec2) -> bool {
        let (mut at, end) = (square_of(from), square_of(to));
        let step = |d: f32| if d > 0.0 { 1 } else { -1 };
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let (step_x, step_y) = (step(dx), step(dy));
        // How far along the line (0 to 1) the next edge in each direction
        // is.
        let edge = |d: f32, at: i32, step: i32, from: f32| {
            if d == 0.0 {
                f32::INFINITY
            } else {
                (at as f32 + step as f32 * 0.5 - from) / d
            }
        };
        let mut next_x = edge(dx, at.0, step_x, from.x);
        let mut next_y = edge(dy, at.1, step_y, from.y);
        let squares = (end.0 - at.0).abs() + (end.1 - at.1).abs();
        for _ in 0..squares {
            if next_x < next_y {
                at.0 += step_x;
                next_x += 1.0 / dx.abs();
            } else {
                at.1 += step_y;
                next_y += 1.0 / dy.abs();
            }
            if at == end {
                return true;
            }
            if self.at(at) {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use d1_formats::PillarFlags;

    /// Open floor with a wall along x = 20, with a gap at y = 30.
    fn walled() -> Level {
        // Bits: solid and blocks light.
        let mut level = Level::filled(0, vec![PillarFlags(0), PillarFlags(0x03)]);
        for y in (0..GRID_SIZE as i32).filter(|&y| y != 30) {
            level.set_pillar((20, y), 1);
        }
        level
    }

    fn lit(level: &Level, at: (f32, f32), glow: Glow) -> LightField {
        let at = Vec2::new(at.0, at.1);
        let light = Light {
            at,
            radius: 10,
            glow,
        };
        let mut field = LightField::new();
        field.light_up(level, &[light], 0.0, at, 20.0);
        field
    }

    fn bright(field: &LightField, x: f32, y: f32) -> f32 {
        field.at(Vec2::new(x, y)).0
    }

    #[test]
    fn light_fades_evenly_and_ends() {
        let field = lit(&walled(), (40.0, 40.0), Glow::White);
        assert!(bright(&field, 40.0, 40.0) > 0.9);
        let line: Vec<f32> = (0..24)
            .map(|i| bright(&field, 40.0 + i as f32 * 0.5, 40.0))
            .collect();
        assert!(line.windows(2).all(|w| w[1] <= w[0]), "{line:?}");
        assert!(line.windows(2).all(|w| w[0] - w[1] < 0.08), "{line:?}");
        assert_eq!(bright(&field, 53.0, 40.0), 0.0);
        assert!(field.is_dark((53, 40)) && !field.is_dark((45, 40)));
    }

    #[test]
    fn walls_throw_shadows() {
        let field = lit(&walled(), (17.0, 24.0), Glow::White);
        assert!(bright(&field, 14.0, 24.0) > 0.5, "the open side");
        assert!(bright(&field, 20.0, 24.0) > 0.5, "the wall itself");
        assert_eq!(bright(&field, 23.0, 24.0), 0.0, "behind the wall");
        // Light falls through the gap, in its direction only.
        let field = lit(&walled(), (17.0, 30.0), Glow::White);
        assert!(bright(&field, 23.0, 30.0) > 0.3, "through the gap");
        assert_eq!(bright(&field, 22.0, 24.0), 0.0, "beside the gap");
    }

    #[test]
    fn an_opened_door_lets_light_through() {
        let mut level = walled();
        let light = Light {
            at: Vec2::new(17.0, 24.0),
            radius: 10,
            glow: Glow::Fire,
        };
        let mut field = LightField::new();
        field.light_up(&level, &[light], 0.0, light.at, 20.0);
        assert_eq!(bright(&field, 23.0, 24.0), 0.0);
        level.set_pillar((20, 24), 0);
        field.light_up(&level, &[light], 0.0, light.at, 20.0);
        assert!(bright(&field, 23.0, 24.0) > 0.3);
        // Nothing is remembered of lights that are gone.
        field.light_up(&level, &[], 0.0, light.at, 20.0);
        assert!(field.reaches.is_empty() && field.is_dark((17, 24)));
    }

    #[test]
    fn the_look_changes_the_light_but_not_the_darkness() {
        let level = walled();
        let light = Light {
            at: Vec2::new(40.0, 40.0),
            radius: 10,
            glow: Glow::Fire,
        };
        let shine = |look: LightLook, time: f64| {
            let mut field = LightField::new();
            field.look = look;
            field.light_up(&level, &[light], time, light.at, 20.0);
            (field.at(Vec2::new(44.0, 40.0)), field.is_dark((53, 40)))
        };
        let made = LightLook::default();
        let strong = |strength| LightLook { strength, ..made };
        let deep = |colors| LightLook { colors, ..made };
        let ((normal, colors), _) = shine(made, 0.0);
        let ((bright, _), dark) = shine(strong(2.0), 0.0);
        let ((dim, _), _) = shine(strong(0.5), 0.0);
        assert!(dim < normal && normal < bright, "{dim} {normal} {bright}");
        assert!(dark, "darkness stays dark");
        assert_eq!(shine(deep(0.0), 0.0).0.1, [255; 3], "white light");
        assert!(
            shine(deep(2.0), 0.0).0.1[2] < colors[2],
            "less blue in fire"
        );
        // Without flickering the light stays the same.
        let still = LightLook {
            flicker: false,
            ..made
        };
        assert_ne!(shine(made, 0.0), shine(made, 5.0));
        assert_eq!(shine(still, 0.0), shine(still, 5.0));
    }

    #[test]
    fn light_fades_into_thick_rock() {
        let mut level = walled();
        for x in 20..30 {
            for y in 0..GRID_SIZE as i32 {
                level.set_pillar((x, y), 1);
            }
        }
        let field = lit(&level, (19.0, 24.0), Glow::White);
        let line: Vec<f32> = (20..27).map(|x| bright(&field, x as f32, 24.0)).collect();
        assert!(line.windows(2).all(|w| w[1] < w[0]), "{line:?}");
        assert!(line[0] > 0.8 && line[5] < 0.1, "{line:?}");
    }

    #[test]
    fn lights_have_colors_and_add_up() {
        let level = walled();
        let field = lit(&level, (40.0, 40.0), Glow::Fire);
        let (_, [r, g, b]) = field.at(Vec2::new(42.0, 40.0));
        assert!(r == 255 && g < r && b < g, "warm: {r} {g} {b}");
        let light = |x| Light {
            at: Vec2::new(x, 40.0),
            radius: 8,
            glow: Glow::White,
        };
        let mut one = LightField::new();
        let mut two = LightField::new();
        let center = Vec2::new(40.0, 40.0);
        one.light_up(&level, &[light(36.0)], 0.0, center, 20.0);
        two.light_up(&level, &[light(36.0), light(44.0)], 0.0, center, 20.0);
        assert!(bright(&two, 40.0, 40.0) > bright(&one, 40.0, 40.0));
        // A light far from the view isn't worked out.
        two.light_up(&level, &[light(90.0)], 0.0, center, 20.0);
        assert!(two.is_dark((90, 40)));
    }

    #[test]
    fn only_fire_and_glowing_ground_flicker_and_only_a_little() {
        let light = |glow| Light {
            at: Vec2::new(5.0, 9.0),
            radius: 8,
            glow,
        };
        let range = |glow| {
            let all = (0..400).map(|t| light(glow).flickering(f64::from(t) * 0.5));
            all.fold((f32::MAX, f32::MIN), |(low, high), r| {
                (low.min(r), high.max(r))
            })
        };
        assert_eq!(range(Glow::White), (8.0, 8.0));
        assert_eq!(range(Glow::Blue), (8.0, 8.0));
        let (low, high) = range(Glow::Fire);
        assert!(low > 7.2 && low < 7.8 && high < 8.0 * MOST_FLICKER && high > 8.2);
        let (low, high) = range(Glow::Ground);
        assert!(low > 7.5 && high < 8.0 * MOST_FLICKER && high - low > 0.3);
    }

    #[test]
    fn sinking_fire_turns_deeper_orange() {
        let fire = Light {
            at: Vec2::new(5.0, 9.0),
            radius: 8,
            glow: Glow::Fire,
        };
        let [_, low_g, low_b] = fire.color(7.4);
        let [_, mid_g, mid_b] = fire.color(8.0);
        let [_, high_g, high_b] = fire.color(8.6);
        assert!(low_g < mid_g && mid_g < high_g && low_b < mid_b && mid_b < high_b);
        assert_eq!([1.0, mid_g, mid_b], Glow::Fire.color());
        let blue = Light {
            glow: Glow::Blue,
            ..fire
        };
        assert_eq!(
            blue.color(7.0),
            Glow::Blue.color(),
            "only fire changes color"
        );
    }
}
