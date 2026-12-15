//! The 8 directions characters can face. Their order is the order of the
//! groups in Diablo's 8-direction sprite files: South (facing the viewer,
//! toward the bottom of the screen) first, then clockwise.

use crate::math::Vec2;

/// One of the 8 facing directions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize, serde::Serialize)]
pub enum Direction {
    /// Down the screen, facing the viewer.
    South = 0,
    /// Down-left.
    SouthWest = 1,
    /// Left.
    West = 2,
    /// Up-left.
    NorthWest = 3,
    /// Up the screen, back to the viewer.
    North = 4,
    /// Up-right.
    NorthEast = 5,
    /// Right.
    East = 6,
    /// Down-right.
    SouthEast = 7,
}

impl Direction {
    /// All directions, in sprite group order.
    pub const ALL: [Direction; 8] = [
        Direction::South,
        Direction::SouthWest,
        Direction::West,
        Direction::NorthWest,
        Direction::North,
        Direction::NorthEast,
        Direction::East,
        Direction::SouthEast,
    ];

    /// Index of this direction's group in an 8-direction sprite file.
    pub fn sprite_group(self) -> usize {
        self as usize
    }

    /// Unit-length movement for this direction on screen. Diagonals follow
    /// the isometric grid, which is twice as wide as it is tall (2:1).
    pub fn screen_vector(self) -> Vec2 {
        // 2:1 diagonal, normalized: (2, 1) / sqrt(5).
        const DX: f32 = 0.894_427_2;
        const DY: f32 = 0.447_213_6;
        match self {
            Direction::South => Vec2::new(0.0, 1.0),
            Direction::SouthWest => Vec2::new(-DX, DY),
            Direction::West => Vec2::new(-1.0, 0.0),
            Direction::NorthWest => Vec2::new(-DX, -DY),
            Direction::North => Vec2::new(0.0, -1.0),
            Direction::NorthEast => Vec2::new(DX, -DY),
            Direction::East => Vec2::new(1.0, 0.0),
            Direction::SouthEast => Vec2::new(DX, DY),
        }
    }

    /// The step on the level grid for one square in this direction
    /// (see `docs/mechanics/player-movement.md`).
    pub fn grid_step(self) -> (i32, i32) {
        match self {
            Direction::South => (1, 1),
            Direction::SouthWest => (0, 1),
            Direction::West => (-1, 1),
            Direction::NorthWest => (-1, 0),
            Direction::North => (-1, -1),
            Direction::NorthEast => (0, -1),
            Direction::East => (1, -1),
            Direction::SouthEast => (1, 0),
        }
    }

    /// The direction whose grid step is `(dx, dy)`, if any.
    pub fn from_grid_step(dx: i32, dy: i32) -> Option<Direction> {
        Direction::ALL
            .into_iter()
            .find(|d| d.grid_step() == (dx, dy))
    }

    /// The direction from grid square `from` toward `to` (rounded to the
    /// nearest of the 8), or `None` if they're the same square.
    pub fn toward(from: (i32, i32), to: (i32, i32)) -> Option<Direction> {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        if (dx, dy) == (0, 0) {
            return None;
        }
        // Compare angles on the grid; each direction covers 45°.
        let angle = (dy as f32).atan2(dx as f32);
        Direction::ALL.into_iter().min_by(|a, b| {
            let off = |d: &Direction| {
                let (sx, sy) = d.grid_step();
                let diff = (sy as f32).atan2(sx as f32) - angle;
                diff.sin().atan2(diff.cos()).abs()
            };
            off(a).total_cmp(&off(b))
        })
    }

    /// The direction 45° clockwise on screen (`clockwise`) or
    /// counter-clockwise from this one.
    pub fn turned(self, clockwise: bool) -> Direction {
        let by = if clockwise { 1 } else { 7 };
        Direction::ALL[(self as usize + by) % 8]
    }

    /// The direction pointing the other way.
    pub fn opposite(self) -> Direction {
        Direction::ALL[(self as usize + 4) % 8]
    }

    /// How many 45° turns lie between this direction and `other` (0–4).
    pub fn turns_to(self, other: Direction) -> i32 {
        let apart = (self as i32 - other as i32).rem_euclid(8);
        apart.min(8 - apart)
    }

    /// The three directions that best fit a stick pushed `right` and `up`
    /// (on screen), best first. Each direction gets an equal slice of the
    /// circle, which feels right on a stick even though the grid's diagonals
    /// look flatter on screen.
    pub fn around_stick(right: f32, up: f32) -> [Direction; 3] {
        // Clockwise from South, in eighths of a turn.
        let eighths =
            (-right).atan2(-up).rem_euclid(std::f32::consts::TAU) / std::f32::consts::FRAC_PI_4;
        let best = Direction::ALL[eighths.round() as usize % 8];
        let clockwise = eighths > eighths.round();
        [best, best.turned(clockwise), best.turned(!clockwise)]
    }

    /// True for steps that change both grid coordinates (South, West,
    /// North, East): they pass between two other squares.
    pub fn is_grid_diagonal(self) -> bool {
        let (dx, dy) = self.grid_step();
        dx != 0 && dy != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_goes_round_and_opposites_face_away() {
        assert_eq!(Direction::South.turned(true), Direction::SouthWest);
        assert_eq!(Direction::South.turned(false), Direction::SouthEast);
        assert_eq!(Direction::North.opposite(), Direction::South);
        assert_eq!(Direction::East.opposite(), Direction::West);
        for d in Direction::ALL {
            assert_eq!(d.turned(true).turned(false), d);
            let (x, y) = d.grid_step();
            assert_eq!(d.opposite().grid_step(), (-x, -y));
        }
    }

    #[test]
    fn a_stick_means_the_nearest_direction() {
        let best = |right, up| Direction::around_stick(right, up)[0];
        assert_eq!(best(0.0, 1.0), Direction::North);
        assert_eq!(best(1.0, 0.0), Direction::East);
        assert_eq!(best(0.0, -0.4), Direction::South);
        assert_eq!(best(-0.7, -0.7), Direction::SouthWest);
        assert_eq!(best(0.5, 0.5), Direction::NorthEast);
        // A little off: the neighbour on that side comes second.
        let [_, second, third] = Direction::around_stick(0.1, 1.0);
        assert_eq!(
            (second, third),
            (Direction::NorthEast, Direction::NorthWest)
        );
        let [_, second, _] = Direction::around_stick(-0.1, -1.0);
        assert_eq!(second, Direction::SouthWest);
    }

    #[test]
    fn turns_are_counted_the_short_way_round() {
        assert_eq!(Direction::South.turns_to(Direction::South), 0);
        assert_eq!(Direction::South.turns_to(Direction::SouthEast), 1);
        assert_eq!(Direction::SouthEast.turns_to(Direction::SouthWest), 2);
        assert_eq!(Direction::East.turns_to(Direction::West), 4);
    }

    #[test]
    fn group_order_matches_sprite_files() {
        for (i, d) in Direction::ALL.iter().enumerate() {
            assert_eq!(d.sprite_group(), i);
            assert!((d.screen_vector().length() - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn grid_steps_point_the_way_the_sprites_face() {
        use crate::level::pillar_origin;
        for d in Direction::ALL {
            let (dx, dy) = d.grid_step();
            assert_eq!(Direction::from_grid_step(dx, dy), Some(d));
            assert_eq!(Direction::toward((5, 5), (5 + dx, 5 + dy)), Some(d));
            assert_eq!(Direction::toward((5, 5), (5 + 3 * dx, 5 + 3 * dy)), Some(d));
            // The step moves the same way on screen as the sprite faces.
            let moved = pillar_origin((dx, dy)) - pillar_origin((0, 0));
            let v = d.screen_vector();
            assert!(moved.x * v.x + moved.y * v.y > 0.0, "{d:?}");
        }
        assert_eq!(Direction::toward((1, 1), (1, 1)), None);
        assert!(Direction::South.is_grid_diagonal());
        assert!(!Direction::SouthEast.is_grid_diagonal());
    }
}
