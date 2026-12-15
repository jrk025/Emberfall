//! Stains: blood and the like, painted onto the pictures of floors and walls.
//!
//! A stain lies on the floor or on a wall face and may cover several tile
//! pictures. It is drawn once over each picture it touches, so it takes
//! their light and relief. Its outline is one of [`STAIN_SHAPES`] shapes.

/// How many shapes there are.
pub const STAIN_SHAPES: u32 = 128;
/// Size of a shape's square, in points. A shape stays inside the circle
/// that fits in it.
pub const STAIN_SIZE: u32 = 128;
/// Shapes per row in the shape texture.
pub(crate) const SHAPES_IN_A_ROW: u32 = 16;

/// Stain sizes are stored in steps of this many pillars.
const SIZE_STEP: f32 = 0.06;
/// How many world pixels of a wall are as long as a pillar of floor.
const WALL_SCALE: f32 = 36.0;

/// What a stain lies on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StainPlane {
    /// The floor.
    Floor,
    /// The face of a wall that runs along x.
    WallAlongX,
    /// The face of a wall that runs along y.
    WallAlongY,
}

/// What a stain is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StainKind {
    /// Fresh blood, which dries to brown.
    Blood,
    /// The old, dark blood of the dead.
    OldBlood,
    /// Green acid.
    Acid,
    /// Molten rock, which glows until it is cold.
    Molten,
    /// Splinters of bone.
    Bone,
}

/// One stain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stain {
    /// Its middle, in world pixels.
    pub middle: [f32; 2],
    /// What it lies on.
    pub plane: StainPlane,
    /// What it is of.
    pub kind: StainKind,
    /// Its shape (0 to [`STAIN_SHAPES`] − 1).
    pub shape: u8,
    /// How far it is turned, in 32nds of a circle from the x of the level
    /// grid toward its y. On walls an odd number only mirrors it.
    pub turn: u8,
    /// How far it reaches from its middle, in pillars (less than 1.9).
    pub radius: f32,
    /// How much of it is there, from its thickest points (0) to all (1).
    pub amount: f32,
    /// From 0 (wet) to 1 (dry).
    pub dry: f32,
    /// From 0 (not to be seen) to 1.
    pub strength: f32,
}

impl Stain {
    fn steps(&self) -> u32 {
        ((self.radius / SIZE_STEP).round() as u32).clamp(1, 32) - 1
    }

    /// How far it reaches from its middle in world pixels, right and down.
    fn reach(&self) -> [f32; 2] {
        let radius = (self.steps() + 1) as f32 * SIZE_STEP;
        match self.plane {
            StainPlane::Floor => [radius * 45.3, radius * 22.7],
            _ => [radius * WALL_SCALE / 1.25, radius * WALL_SCALE * 1.4],
        }
    }

    /// The color and the upper 28 mode bits (never all 0) for drawing it on
    /// the rectangle `dest` (x, y, width, height), if it touches it. The
    /// shader unpacks them (`Stain` in `sprites.wgsl`).
    pub(crate) fn packed(&self, dest: [f32; 4]) -> Option<([u8; 4], u32)> {
        let away = [0, 1].map(|axis| (self.middle[axis] - dest[axis]).round());
        let reach = self.reach();
        let touches = (0..2)
            .all(|axis| away[axis] > -reach[axis] && away[axis] < dest[axis + 2] + reach[axis]);
        if !touches || away.iter().any(|a| !(-128.0..128.0).contains(a)) {
            return None;
        }
        let byte = |part: f32| (part.clamp(0.0, 1.0) * 255.0).round() as u8;
        let amount = (self.amount.clamp(0.0, 1.0) * 63.0).round() as u32;
        if amount == 0 {
            return None;
        }
        let plane = match self.plane {
            StainPlane::Floor => 0,
            StainPlane::WallAlongX => 1,
            StainPlane::WallAlongY => 2,
        };
        let kind = match self.kind {
            StainKind::Blood => 0,
            StainKind::OldBlood => 1,
            StainKind::Acid => 2,
            StainKind::Molten => 3,
            StainKind::Bone => 4,
        };
        let bits = plane
            | (u32::from(self.shape) & 127) << 2
            | (u32::from(self.turn) & 31) << 9
            | self.steps() << 14
            | kind << 19
            | amount << 22;
        let [x, y] = away.map(|a| (a + 128.0) as u8);
        Some(([x, y, byte(self.dry), byte(self.strength)], bits))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAIN: Stain = Stain {
        middle: [100.0, 50.0],
        plane: StainPlane::Floor,
        kind: StainKind::Acid,
        shape: 105,
        turn: 9,
        radius: 0.6,
        amount: 1.0,
        dry: 0.0,
        strength: 1.0,
    };

    #[test]
    fn a_stain_is_only_drawn_where_it_reaches() {
        assert!(STAIN.packed([90.0, 40.0, 32.0, 32.0]).is_some());
        assert!(STAIN.packed([126.0, 40.0, 32.0, 32.0]).is_some(), "beside");
        assert!(STAIN.packed([130.0, 40.0, 32.0, 32.0]).is_none());
        assert!(STAIN.packed([90.0, 64.0, 32.0, 32.0]).is_none(), "below");
        let nothing = Stain {
            amount: 0.0,
            ..STAIN
        };
        assert!(nothing.packed([90.0, 40.0, 32.0, 32.0]).is_none());
    }

    #[test]
    fn a_stain_packs_into_its_bits() {
        let (color, bits) = STAIN.packed([90.0, 40.0, 32.0, 32.0]).unwrap();
        assert_eq!(color, [138, 138, 0, 255]);
        assert_eq!(bits & 3, 0);
        assert_eq!(bits >> 2 & 127, 105);
        assert_eq!(bits >> 9 & 31, 9);
        assert_eq!(bits >> 14 & 31, 9, "ten steps");
        assert_eq!(bits >> 19 & 7, 2);
        assert_eq!(bits >> 22, 63);
    }
}
