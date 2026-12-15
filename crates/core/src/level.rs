//! A level's layout: which pillar stands at each grid position
//! (see `docs/mechanics/levels.md`).

use d1_formats::{Dun, MegaTiles, PillarFlags};

use crate::math::Vec2;

/// Side length of every level grid, in pillars (Diablo's `MAXDUNX`).
pub const GRID_SIZE: usize = 112;

/// A grid position, in pillars.
pub type GridPos = (i32, i32);

/// A square of a level with another pillar, and another special sprite (0:
/// none), than before.
pub type LevelChange = (GridPos, u16, u8);

/// Width of a pillar's floor diamond in world pixels.
pub const PILLAR_WIDTH: f32 = 64.0;
/// Height of a pillar's floor diamond in world pixels.
pub const PILLAR_HEIGHT: f32 = 32.0;

/// Top-left corner of the 64×32 box around the floor diamond of pillar
/// `pos`, in world pixels. +x goes down-right on screen, +y down-left.
pub fn pillar_origin(pos: GridPos) -> Vec2 {
    Vec2::new(
        (pos.0 - pos.1) as f32 * PILLAR_WIDTH / 2.0,
        (pos.0 + pos.1) as f32 * PILLAR_HEIGHT / 2.0,
    )
}

/// Center of the floor diamond of pillar `pos`: where things standing on
/// it have their feet.
pub fn pillar_center(pos: GridPos) -> Vec2 {
    pillar_origin(pos) + Vec2::new(PILLAR_WIDTH / 2.0, PILLAR_HEIGHT / 2.0)
}

/// The grid position of world point `point`, with fractions: pillar
/// (x, y)'s floor center is exactly (x, y).
pub fn grid_position(point: Vec2) -> Vec2 {
    // Undo pillar_center: u = x − y, v = x + y in grid units.
    let u = (point.x - PILLAR_WIDTH / 2.0) / (PILLAR_WIDTH / 2.0);
    let v = (point.y - PILLAR_HEIGHT / 2.0) / (PILLAR_HEIGHT / 2.0);
    Vec2::new((v + u) / 2.0, (v - u) / 2.0)
}

/// The pillar whose floor diamond contains world point `point`.
pub fn pillar_at(point: Vec2) -> GridPos {
    let grid = grid_position(point);
    (grid.x.round() as i32, grid.y.round() as i32)
}

/// The pillar grid of a level plus what's needed to draw and walk it.
#[derive(Debug, Clone)]
pub struct Level {
    /// Pillar number (counting from 0) at each position, row by row.
    pillars: Vec<u16>,
    /// Properties of each pillar number (from the SOL file).
    flags: Vec<PillarFlags>,
    /// Extra "special" sprite number at each position (0 = none): parts of
    /// arches and door frames drawn again over whatever stands there.
    specials: Vec<u8>,
    /// Room number at each position (0 = none): the walls of a room the
    /// player sees into turn see-through.
    rooms: Vec<u8>,
}

impl Level {
    /// A level where every position holds `pillar`.
    pub fn filled(pillar: u16, flags: Vec<PillarFlags>) -> Level {
        Level {
            pillars: vec![pillar; GRID_SIZE * GRID_SIZE],
            flags,
            specials: vec![0; GRID_SIZE * GRID_SIZE],
            rooms: vec![0; GRID_SIZE * GRID_SIZE],
        }
    }

    fn index(pos: GridPos) -> Option<usize> {
        let (x, y) = pos;
        let size = GRID_SIZE as i32;
        (0..size)
            .contains(&x)
            .then_some(())
            .filter(|_| (0..size).contains(&y))
            .map(|_| y as usize * GRID_SIZE + x as usize)
    }

    /// The pillar at `pos`, or `None` outside the grid.
    pub fn pillar(&self, pos: GridPos) -> Option<u16> {
        Self::index(pos).map(|i| self.pillars[i])
    }

    /// Puts `pillar` at `pos` (ignored outside the grid).
    pub fn set_pillar(&mut self, pos: GridPos, pillar: u16) {
        if let Some(i) = Self::index(pos) {
            self.pillars[i] = pillar;
        }
    }

    /// The properties of the pillar at `pos` (default: none).
    pub fn flags(&self, pos: GridPos) -> PillarFlags {
        self.pillar(pos)
            .and_then(|p| self.flags.get(usize::from(p)).copied())
            .unwrap_or_default()
    }

    /// The properties of pillar number `pillar` (wherever it stands).
    pub fn pillar_flags(&self, pillar: u16) -> PillarFlags {
        self.flags
            .get(usize::from(pillar))
            .copied()
            .unwrap_or_default()
    }

    /// The special sprite at `pos` (counting from 1), if any.
    pub fn special(&self, pos: GridPos) -> Option<u8> {
        Self::index(pos)
            .map(|i| self.specials[i])
            .filter(|&s| s != 0)
    }

    /// Sets the special sprite number at `pos` (0 = none).
    pub fn set_special(&mut self, pos: GridPos, special: u8) {
        if let Some(i) = Self::index(pos) {
            self.specials[i] = special;
        }
    }

    /// Where this level isn't like `before`: which pillar and which special
    /// sprite is there now.
    pub fn changes_since(&self, before: &Level) -> Vec<LevelChange> {
        if self.pillars == before.pillars && self.specials == before.specials {
            return Vec::new();
        }
        let now = self.pillars.iter().zip(&self.specials);
        let then = before.pillars.iter().zip(&before.specials);
        now.zip(then)
            .enumerate()
            .filter(|(_, (now, then))| now != then)
            .map(|(i, ((&pillar, &special), _))| {
                let at = ((i % GRID_SIZE) as i32, (i / GRID_SIZE) as i32);
                (at, pillar, special)
            })
            .collect()
    }

    /// Puts `changes` (see [`Level::changes_since`]) on this level.
    pub fn change(&mut self, changes: &[LevelChange]) {
        for &(at, pillar, special) in changes {
            self.set_pillar(at, pillar);
            self.set_special(at, special);
        }
    }

    /// The room number at `pos` (0 = no room, also outside the grid).
    pub fn room(&self, pos: GridPos) -> u8 {
        Self::index(pos).map_or(0, |i| self.rooms[i])
    }

    /// Sets the room number at `pos` (ignored outside the grid).
    pub fn set_room(&mut self, pos: GridPos, room: u8) {
        if let Some(i) = Self::index(pos) {
            self.rooms[i] = room;
        }
    }

    /// Copies a DUN map's tiles into the grid with its top-left tile at
    /// pillar position `at`. Each tile becomes 2×2 pillars. Tiles numbered 0
    /// become `empty_pillar` (if given) or are left alone.
    pub fn place_dun(
        &mut self,
        dun: &Dun,
        at: GridPos,
        til: &MegaTiles,
        empty_pillar: Option<u16>,
    ) {
        for ty in 0..dun.height {
            for tx in 0..dun.width {
                let quad = match dun.tile(tx, ty) {
                    0 => match empty_pillar {
                        Some(p) => [p; 4],
                        None => continue,
                    },
                    n => match til.tiles.get(usize::from(n) - 1) {
                        Some(&quad) => quad,
                        None => continue,
                    },
                };
                let x = at.0 + 2 * tx as i32;
                let y = at.1 + 2 * ty as i32;
                self.set_pillar((x, y), quad[0]);
                self.set_pillar((x + 1, y), quad[1]);
                self.set_pillar((x, y + 1), quad[2]);
                self.set_pillar((x + 1, y + 1), quad[3]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isometric_positions_round_trip() {
        assert_eq!(pillar_origin((0, 0)), Vec2::new(0.0, 0.0));
        assert_eq!(
            pillar_origin((1, 0)),
            Vec2::new(32.0, 16.0),
            "+x: down-right"
        );
        assert_eq!(
            pillar_origin((0, 1)),
            Vec2::new(-32.0, 16.0),
            "+y: down-left"
        );
        for pos in [(0, 0), (75, 68), (3, 90), (111, 111)] {
            assert_eq!(pillar_at(pillar_center(pos)), pos);
            // Points near the diamond's corners still belong to it.
            let c = pillar_center(pos);
            for d in [
                Vec2::new(-30.0, 0.0),
                Vec2::new(30.0, 0.0),
                Vec2::new(0.0, -14.0),
                Vec2::new(0.0, 14.0),
            ] {
                assert_eq!(pillar_at(c + d), pos);
            }
        }
    }

    #[test]
    fn dun_tiles_become_2x2_pillars() {
        let til = MegaTiles {
            tiles: vec![[10, 11, 12, 13]],
        };
        let dun = Dun {
            width: 2,
            height: 1,
            tiles: vec![1, 0],
            layers: vec![],
        };
        let mut level = Level::filled(99, vec![]);
        level.place_dun(&dun, (4, 6), &til, Some(7));
        assert_eq!(level.pillar((4, 6)), Some(10));
        assert_eq!(level.pillar((5, 6)), Some(11));
        assert_eq!(level.pillar((4, 7)), Some(12));
        assert_eq!(level.pillar((5, 7)), Some(13));
        assert_eq!(level.pillar((6, 6)), Some(7), "tile 0 = the empty pillar");
        assert_eq!(level.pillar((3, 6)), Some(99), "outside the DUN: untouched");
        assert_eq!(level.pillar((-1, 0)), None);
        assert_eq!(level.pillar((112, 0)), None);
    }

    #[test]
    fn flags_and_specials() {
        let mut level = Level::filled(1, vec![PillarFlags(0), PillarFlags(1)]);
        assert!(level.flags((0, 0)).solid());
        level.set_pillar((0, 0), 0);
        assert!(!level.flags((0, 0)).solid());
        assert!(!level.flags((500, 0)).solid(), "outside: no flags");
        assert_eq!(level.special((2, 2)), None);
        level.set_special((2, 2), 5);
        assert_eq!(level.special((2, 2)), Some(5));
        assert_eq!(level.room((3, 3)), 0);
        level.set_room((3, 3), 7);
        assert_eq!(level.room((3, 3)), 7);
        assert_eq!(level.room((-1, 3)), 0, "outside: no room");
    }

    #[test]
    fn grid_positions_have_fractions() {
        let c = pillar_center((10, 20));
        assert_eq!(grid_position(c), Vec2::new(10.0, 20.0));
        // Half way to the next pillar in +x (down-right on screen).
        let half = grid_position(c + Vec2::new(16.0, 8.0));
        assert!((half.x - 10.5).abs() < 1e-4 && (half.y - 20.0).abs() < 1e-4);
    }
}
