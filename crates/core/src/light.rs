//! Light and sight: darkness levels, light tables, the light map and what
//! the player can see. See `docs/mechanics/lighting.md`.
//!
//! - A [`LightMap`] holds a darkness level (0 = full color, 15 = black) for
//!   every pillar; lights make the pillars around them brighter.
//! - [`light_tables`] says which color to draw instead of each palette color
//!   at each darkness level.
//! - [`Vision`] is what the player can see from where they stand, what they
//!   have explored, and which rooms they see into.

use crate::dungeon::Theme;
use crate::level::{GRID_SIZE, GridPos, Level};
use crate::math::Vec2;

/// Number of darkness levels.
pub const LEVELS: usize = 16;
/// The darkest level: everything black.
pub const BLACK: u8 = 15;
/// The player's light and sight radius (without items).
pub const PLAYER_RADIUS: u8 = 10;
/// The largest light radius.
pub const MAX_RADIUS: u8 = 15;
/// How far a light reaches, in pillars in each direction.
const REACH: i32 = 15;

/// For each palette color, the color drawn instead at one darkness level.
pub type LightTable = [u8; 256];

/// Lengths of the palette's color ramps (bright to dark), in palette order.
const RAMPS: [usize; 18] = [
    16, 16, 16, 16, 16, 16, 16, 16, 8, 8, 8, 8, 16, 16, 16, 16, 16, 16,
];

/// The 16 light tables of a dungeon `theme` (none: the town). Each color
/// moves `level × length ÷ 16` steps along its own ramp; colors pushed past
/// the end (and color 255) turn black. Level 0 leaves every color
/// unchanged, level 15 is all black. Hell has its own tables for its blood
/// colors (1–31); in the Nest and the Crypt, colors 1–15 (their lava) glow
/// in any dark.
pub fn light_tables(theme: Option<Theme>) -> [LightTable; LEVELS] {
    let mut tables = [[0; 256]; LEVELS];
    for (level, table) in tables.iter_mut().enumerate() {
        let mut start = 0;
        for length in RAMPS {
            let shift = level * length / 16;
            let ramp = start..start + length;
            for (color, out) in table[ramp.clone()].iter_mut().enumerate() {
                let color = start + color;
                let darker = color + shift;
                if color != 0 && ramp.contains(&darker) && darker != 255 {
                    *out = darker as u8;
                }
            }
            start += length;
        }
    }
    if theme == Some(Theme::Hell) {
        for (level, table) in tables.iter_mut().enumerate().take(LEVELS - 1) {
            for j in 0..16 {
                let color = 1 + ((15 - level) * (j + 1) / 16) as u8;
                table[j + 1] = color;
                table[31 - j] = color;
            }
        }
    }
    tables[0] = std::array::from_fn(|i| i as u8);
    tables[LEVELS - 1] = [0; 256];
    if is_dim(theme) {
        for table in &mut tables[..LEVELS - 1] {
            for (color, out) in table.iter_mut().enumerate().take(16) {
                *out = color as u8;
            }
        }
        // Even all black, the lava is not quite gone.
        tables[LEVELS - 1][1..16].fill(1);
    }
    tables
}

/// The Nest and the Crypt have dim lights that glare near their middle.
pub fn is_dim(theme: Option<Theme>) -> bool {
    matches!(theme, Some(Theme::Nest | Theme::Crypt))
}

/// Darkness at `distance` (in eighths of a pillar) from a light of
/// `radius`: low near the light, then rising faster and faster up to 15 at
/// `8 × (radius + 1)`. Strong lights are fully bright (0) near their center.
pub fn dim_darkness(radius: u8, distance: u32) -> u8 {
    let edge = 8 * (u32::from(radius) + 1);
    if distance > edge {
        return BLACK;
    }
    let factor = distance as f32 / edge as f32;
    let strength = f32::from(radius) * 1.25;
    let dark = (factor * factor * strength + (15.0 - strength)).max(0.0);
    (dark + 0.5) as u8
}

/// Darkness at `distance` (in eighths of a pillar) from a light of
/// `radius`: rising evenly from 0 at the light to 15 at `8 × (radius + 1)`.
pub fn darkness(radius: u8, distance: u32) -> u8 {
    let edge = 8 * (u32::from(radius) + 1);
    if distance > edge {
        return BLACK;
    }
    (15.0 * distance as f32 / edge as f32 + 0.5) as u8
}

fn index((x, y): GridPos) -> Option<usize> {
    let size = GRID_SIZE as i32;
    ((0..size).contains(&x) && (0..size).contains(&y)).then(|| y as usize * GRID_SIZE + x as usize)
}

/// The darkness level of every pillar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LightMap {
    levels: Vec<u8>,
    /// The level outside the grid.
    base: u8,
    /// Lights are dim (see [`dim_darkness`]).
    dim: bool,
}

impl LightMap {
    /// A map at one level everywhere (0 in town, [`BLACK`] in the dungeon).
    pub fn new(base: u8) -> LightMap {
        LightMap {
            levels: vec![base; GRID_SIZE * GRID_SIZE],
            base,
            dim: false,
        }
    }

    /// Sets every pillar back to `base`.
    pub fn reset(&mut self, base: u8) {
        self.levels.fill(base);
        self.base = base;
    }

    /// Takes over every pillar's level from `other` (lights that stay put,
    /// worked out once).
    pub fn copy_from(&mut self, other: &LightMap) {
        self.levels.copy_from_slice(&other.levels);
        self.base = other.base;
    }

    /// Makes lights added from now on dim, or not.
    pub fn set_dim(&mut self, dim: bool) {
        self.dim = dim;
    }

    /// The darkness level at `pos`.
    pub fn get(&self, pos: GridPos) -> u8 {
        index(pos).map_or(self.base, |i| self.levels[i])
    }

    /// Lights up the pillars around a light at grid position `center`
    /// (fractions allowed: a light carried by a walking player moves
    /// smoothly). Each pillar keeps the brighter of its old level and this
    /// light's. Light goes through walls.
    pub fn add_light(&mut self, center: Vec2, radius: u8) {
        let radius = radius.min(MAX_RADIUS);
        let own = (center.x.round() as i32, center.y.round() as i32);
        for y in own.1 - REACH..=own.1 + REACH {
            for x in own.0 - REACH..=own.0 + REACH {
                let Some(i) = index((x, y)) else {
                    continue;
                };
                let level = if (x, y) == own {
                    if self.dim { dim_darkness(radius, 0) } else { 0 }
                } else {
                    let (dx, dy) = (x as f32 - center.x, y as f32 - center.y);
                    let distance = (8.0 * (dx * dx + dy * dy).sqrt()) as u32;
                    if distance >= 128 {
                        continue;
                    }
                    if self.dim {
                        dim_darkness(radius, distance)
                    } else {
                        darkness(radius, distance)
                    }
                };
                self.levels[i] = self.levels[i].min(level);
            }
        }
    }
}

/// The rays of sight for one quarter, as steps away from the viewer (both
/// coordinates positive; the other quarters flip the signs). Data from
/// Diablo ("vision crawl table").
#[rustfmt::skip]
const RAYS: [&[(i8, i8)]; 23] = [
    &[(1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 0), (12, 0), (13, 0), (14, 0), (15, 0)],
    &[(1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 1), (9, 1), (10, 1), (11, 1), (12, 1), (13, 1), (14, 1), (15, 1)],
    &[(1, 0), (2, 0), (3, 0), (4, 1), (5, 1), (6, 1), (7, 1), (8, 1), (9, 1), (10, 1), (11, 1), (12, 2), (13, 2), (14, 2), (15, 2)],
    &[(1, 0), (2, 0), (3, 1), (4, 1), (5, 1), (6, 1), (7, 1), (8, 2), (9, 2), (10, 2), (11, 2), (12, 2), (13, 3), (14, 3), (15, 3)],
    &[(1, 0), (2, 1), (3, 1), (4, 1), (5, 1), (6, 2), (7, 2), (8, 2), (9, 3), (10, 3), (11, 3), (12, 3), (13, 4), (14, 4)],
    &[(1, 0), (2, 1), (3, 1), (4, 1), (5, 2), (6, 2), (7, 3), (8, 3), (9, 3), (10, 4), (11, 4), (12, 4), (13, 5), (14, 5)],
    &[(1, 0), (2, 1), (3, 1), (4, 2), (5, 2), (6, 3), (7, 3), (8, 3), (9, 4), (10, 4), (11, 5), (12, 5), (13, 6), (14, 6)],
    &[(1, 1), (2, 1), (3, 2), (4, 2), (5, 3), (6, 3), (7, 4), (8, 4), (9, 5), (10, 5), (11, 6), (12, 6), (13, 7)],
    &[(1, 1), (2, 1), (3, 2), (4, 2), (5, 3), (6, 4), (7, 4), (8, 5), (9, 6), (10, 6), (11, 7), (12, 7), (12, 8), (13, 8)],
    &[(1, 1), (2, 2), (3, 2), (4, 3), (5, 4), (6, 5), (7, 5), (8, 6), (9, 7), (10, 7), (10, 8), (11, 8), (12, 9)],
    &[(1, 1), (2, 2), (3, 3), (4, 4), (5, 5), (6, 5), (7, 6), (8, 7), (9, 8), (10, 9), (11, 9), (11, 10)],
    &[(1, 1), (2, 2), (3, 3), (4, 4), (5, 5), (6, 6), (7, 7), (8, 8), (9, 9), (10, 10), (11, 11)],
    &[(1, 1), (2, 2), (3, 3), (4, 4), (5, 5), (5, 6), (6, 7), (7, 8), (8, 9), (9, 10), (9, 11), (10, 11)],
    &[(1, 1), (2, 2), (2, 3), (3, 4), (4, 5), (5, 6), (5, 7), (6, 8), (7, 9), (7, 10), (8, 10), (8, 11), (9, 12)],
    &[(1, 1), (1, 2), (2, 3), (2, 4), (3, 5), (4, 6), (4, 7), (5, 8), (6, 9), (6, 10), (7, 11), (7, 12), (8, 12), (8, 13)],
    &[(1, 1), (1, 2), (2, 3), (2, 4), (3, 5), (3, 6), (4, 7), (4, 8), (5, 9), (5, 10), (6, 11), (6, 12), (7, 13)],
    &[(0, 1), (1, 2), (1, 3), (2, 4), (2, 5), (3, 6), (3, 7), (3, 8), (4, 9), (4, 10), (5, 11), (5, 12), (6, 13), (6, 14)],
    &[(0, 1), (1, 2), (1, 3), (1, 4), (2, 5), (2, 6), (3, 7), (3, 8), (3, 9), (4, 10), (4, 11), (4, 12), (5, 13), (5, 14)],
    &[(0, 1), (1, 2), (1, 3), (1, 4), (1, 5), (2, 6), (2, 7), (2, 8), (3, 9), (3, 10), (3, 11), (3, 12), (4, 13), (4, 14)],
    &[(0, 1), (0, 2), (1, 3), (1, 4), (1, 5), (1, 6), (1, 7), (2, 8), (2, 9), (2, 10), (2, 11), (2, 12), (3, 13), (3, 14), (3, 15)],
    &[(0, 1), (0, 2), (0, 3), (1, 4), (1, 5), (1, 6), (1, 7), (1, 8), (1, 9), (1, 10), (1, 11), (2, 12), (2, 13), (2, 14), (2, 15)],
    &[(0, 1), (0, 2), (0, 3), (0, 4), (0, 5), (0, 6), (0, 7), (1, 8), (1, 9), (1, 10), (1, 11), (1, 12), (1, 13), (1, 14), (1, 15)],
    &[(0, 1), (0, 2), (0, 3), (0, 4), (0, 5), (0, 6), (0, 7), (0, 8), (0, 9), (0, 10), (0, 11), (0, 12), (0, 13), (0, 14), (0, 15)],
];

/// How many steps shorter than the radius each ray is (the diagonal rays
/// are shorter, so the area seen is roughly round).
const RAY_SHORTENING: [u8; 23] = [
    0, 0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 4, 3, 2, 2, 2, 1, 1, 1, 0, 0, 0, 0,
];

/// What the player sees: pillars visible right now, pillars explored since
/// arriving on the level, and rooms seen into (whose walls turn
/// see-through).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vision {
    visible: Vec<bool>,
    explored: Vec<bool>,
    rooms_seen: [bool; 256],
}

impl Default for Vision {
    fn default() -> Self {
        Vision::new()
    }
}

impl Vision {
    /// Nothing seen or explored yet.
    pub fn new() -> Vision {
        Vision {
            visible: vec![false; GRID_SIZE * GRID_SIZE],
            explored: vec![false; GRID_SIZE * GRID_SIZE],
            rooms_seen: [false; 256],
        }
    }

    /// Looks around from `from` as far as `radius` pillars: forgets what was
    /// visible before, marks what is visible now (and explored), and which
    /// rooms are seen into.
    pub fn look(&mut self, level: &Level, from: GridPos, radius: u8) {
        self.visible.fill(false);
        self.rooms_seen = [false; 256];
        self.mark(from);
        let lets_light = |p: GridPos| index(p).is_some() && !level.flags(p).blocks_light();
        for (fx, fy) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
            for (ray, shortening) in RAYS.iter().zip(RAY_SHORTENING) {
                let steps = usize::from(radius.saturating_sub(shortening));
                for &(dx, dy) in ray.iter().take(steps) {
                    let (dx, dy) = (i32::from(dx), i32::from(dy));
                    let p = (from.0 + dx * fx, from.1 + dy * fy);
                    if index(p).is_none() {
                        break;
                    }
                    let blocks = level.flags(p).blocks_light();
                    // A wall off the straight lines through the viewer is
                    // still seen if light gets past one of its sides.
                    let seen = !blocks
                        || (dx > 0
                            && dy > 0
                            && (lets_light((p.0 - fx, p.1)) || lets_light((p.0, p.1 - fy))));
                    if !seen {
                        break;
                    }
                    self.mark(p);
                    if blocks {
                        break;
                    }
                    self.rooms_seen[usize::from(level.room(p))] = true;
                }
            }
        }
        // Room 0 is "no room": never see-through.
        self.rooms_seen[0] = false;
    }

    fn mark(&mut self, pos: GridPos) {
        if let Some(i) = index(pos) {
            self.visible[i] = true;
            self.explored[i] = true;
        }
    }

    /// Whether the player can see `pos` right now.
    pub fn is_visible(&self, pos: GridPos) -> bool {
        index(pos).is_some_and(|i| self.visible[i])
    }

    /// Whether the player has seen `pos` since arriving on the level.
    pub fn is_explored(&self, pos: GridPos) -> bool {
        index(pos).is_some_and(|i| self.explored[i])
    }

    /// The explored pillars, row by row.
    pub(crate) fn explored(&self) -> &[bool] {
        &self.explored
    }

    /// Takes over what was explored before.
    pub(crate) fn set_explored(&mut self, explored: Vec<bool>) {
        self.explored = explored;
    }

    /// Whether the player sees into room `room` (0 = no room: never).
    pub fn sees_room(&self, room: u8) -> bool {
        self.rooms_seen[usize::from(room)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use d1_formats::PillarFlags;

    #[test]
    fn light_tables_darken_along_each_ramp() {
        let tables = light_tables(None);
        // Level 0: unchanged; level 15: black.
        assert!((0..256).all(|c| tables[0][c] == c as u8));
        assert!(tables[15].iter().all(|&c| c == 0));
        // A 16-color ramp (16–31) moves one step per level...
        assert_eq!(tables[1][16], 17);
        assert_eq!(tables[5][20], 25);
        // ...and turns black past its end.
        assert_eq!(tables[5][28], 0);
        // An 8-color ramp (128–135) moves half a step per level.
        assert_eq!(tables[2][128], 129);
        assert_eq!(tables[3][128], 129);
        assert_eq!(tables[8][131], 135);
        assert_eq!(tables[8][132], 0);
        // Color 0 stays black, 255 turns black.
        assert_eq!(tables[3][0], 0);
        assert_eq!(tables[1][255], 0);
    }

    #[test]
    fn hell_has_its_own_blood_colors() {
        let normal = light_tables(Some(Theme::Caves));
        let hell = light_tables(Some(Theme::Hell));
        assert_eq!(hell[1][1], 1);
        assert_eq!(hell[1][16], 1 + 14 * 16 / 16);
        assert_eq!(hell[1][31], hell[1][1], "mirrored around the middle");
        assert_eq!(hell[14][16], 2);
        // Other colors as usual.
        assert_eq!(hell[4][100], normal[4][100]);
        assert_eq!(hell[0], normal[0]);
    }

    #[test]
    fn the_nest_and_the_crypt_keep_their_lava_bright() {
        let normal = light_tables(None);
        let crypt = light_tables(Some(Theme::Crypt));
        assert_eq!(crypt[12][5], 5);
        assert_eq!(crypt[15][5], 1);
        assert_eq!(crypt[15][0], 0);
        assert_eq!(crypt[12][20], normal[12][20]);
    }

    #[test]
    fn dim_lights_never_reach_full_light_unless_strong() {
        // A hero's light (10): it glares near its middle.
        assert_eq!(dim_darkness(10, 0), 3);
        assert_eq!(dim_darkness(10, 88), 15);
        assert_eq!(dim_darkness(10, 89), BLACK);
        // A candle's (3) leaves it dark.
        assert_eq!(dim_darkness(3, 0), 11);
        let mut map = LightMap::new(BLACK);
        map.set_dim(true);
        map.add_light(Vec2::new(50.0, 50.0), 3);
        assert_eq!(map.get((50, 50)), 11);
        assert!(map.get((51, 50)) >= 11);
    }

    #[test]
    fn darkness_rises_evenly_to_the_radius() {
        assert_eq!(darkness(10, 0), 0);
        assert_eq!(darkness(10, 44), 8); // halfway: 7.5 rounds up
        assert_eq!(darkness(10, 88), 15);
        assert_eq!(darkness(10, 89), BLACK);
        assert_eq!(darkness(0, 4), 8);
    }

    #[test]
    fn a_light_brightens_its_surroundings() {
        let mut map = LightMap::new(BLACK);
        map.add_light(Vec2::new(50.0, 50.0), 10);
        assert_eq!(map.get((50, 50)), 0);
        assert_eq!(map.get((51, 50)), darkness(10, 8));
        assert_eq!(map.get((55, 50)), darkness(10, 40));
        assert_eq!(map.get((62, 50)), BLACK, "beyond the radius");
        assert_eq!(map.get((-5, 0)), BLACK, "outside the grid");
        // A second light keeps the brighter level.
        map.add_light(Vec2::new(55.0, 50.0), 2);
        assert_eq!(map.get((55, 50)), 0);
        assert_eq!(map.get((51, 50)), darkness(10, 8));
        // Moving half a pillar shifts the light smoothly.
        let mut still = LightMap::new(BLACK);
        still.add_light(Vec2::new(50.0, 50.0), 10);
        let mut moved = LightMap::new(BLACK);
        moved.add_light(Vec2::new(50.5, 50.0), 10);
        assert_eq!(still.get((55, 50)), darkness(10, 40));
        assert_eq!(moved.get((55, 50)), darkness(10, 36));
        assert!(moved.get((55, 50)) < still.get((55, 50)));
        // Town: no darkness at all.
        assert_eq!(LightMap::new(0).get((3, 3)), 0);
    }

    /// A level of open floor (pillar 0) with walls (pillar 1, blocks light).
    fn open_level() -> Level {
        Level::filled(0, vec![PillarFlags(0), PillarFlags(0x03)])
    }

    #[test]
    fn sight_reaches_the_radius_in_open_space() {
        let level = open_level();
        let mut vision = Vision::new();
        vision.look(&level, (50, 50), 10);
        assert!(vision.is_visible((50, 50)));
        assert!(vision.is_visible((60, 50)), "10 straight ahead");
        assert!(!vision.is_visible((61, 50)));
        assert!(vision.is_visible((40, 50)) && vision.is_visible((50, 40)));
        assert!(vision.is_visible((56, 56)), "diagonal rays are shorter");
        assert!(!vision.is_visible((57, 57)));
        // Looking from elsewhere: the old squares are no longer visible but
        // stay explored.
        vision.look(&level, (20, 20), 10);
        assert!(!vision.is_visible((60, 50)));
        assert!(vision.is_explored((60, 50)));
        assert!(!vision.is_explored((90, 90)));
    }

    #[test]
    fn walls_stop_sight_but_are_seen_themselves() {
        let mut level = open_level();
        for y in 0..GRID_SIZE as i32 {
            level.set_pillar((55, y), 1);
        }
        let mut vision = Vision::new();
        vision.look(&level, (50, 50), 10);
        assert!(vision.is_visible((55, 51)), "the wall itself");
        // A wall straight in line with the viewer only stops the ray.
        assert!(!vision.is_visible((55, 50)));
        assert!(!vision.is_visible((56, 50)), "behind the wall");
        assert!(!vision.is_visible((58, 52)));
    }

    #[test]
    fn seeing_floor_marks_its_room() {
        let mut level = open_level();
        level.set_room((53, 50), 4);
        level.set_room((80, 80), 9);
        let mut vision = Vision::new();
        vision.look(&level, (50, 50), 10);
        assert!(vision.sees_room(4));
        assert!(!vision.sees_room(9), "too far away");
        assert!(!vision.sees_room(0), "no room is never seen into");
    }
}
