//! AMP files: how each dungeon tile looks on the automap.
//!
//! An AMP file holds two bytes per TIL tile, in tile order (tile 1 first):
//! the tile's **shape** on the map and its **flags** (doors, arches, dirt,
//! stairs). See "Automap" in `docs/mechanics/lighting.md`.

/// The general shape of a tile on the automap.
///
/// The map draws a tile as a diamond. "Left edge" is its upper-left edge
/// (toward x − 1), "right edge" its upper-right edge (toward y − 1); the
/// cave shapes use the lower edges instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MapShape {
    /// Nothing drawn (floor).
    #[default]
    None,
    /// A pillar standing alone, drawn at the tile's top corner.
    Pillar,
    /// A wall along the upper-left edge.
    LeftWall,
    /// A wall along the upper-right edge.
    RightWall,
    /// Walls along both upper edges.
    BothWalls,
    /// A fence along the upper-left edge (drawn like a wall).
    LeftFence,
    /// A fence along the upper-right edge (drawn like a wall).
    RightFence,
    /// Where two walls meet: nothing, or a pillar between two arches.
    Corner,
    /// Cave: wall along the upper-left and lower-left edges.
    CaveLeftCross,
    /// Cave: wall along the upper-right and lower-right edges.
    CaveRightCross,
    /// Cave: wall along the lower-left edge.
    CaveLowerLeft,
    /// Cave: wall along the lower-right edge.
    CaveLowerRight,
    /// Cave: walls along both lower edges.
    CaveBothLower,
    /// A shape number this engine doesn't know (drawn as nothing).
    Other(u8),
}

impl MapShape {
    /// The shape for the number stored in the file.
    pub fn from_number(number: u8) -> MapShape {
        match number {
            0 => MapShape::None,
            1 => MapShape::Pillar,
            2 => MapShape::LeftWall,
            3 => MapShape::RightWall,
            4 => MapShape::BothWalls,
            5 => MapShape::LeftFence,
            6 => MapShape::RightFence,
            7 => MapShape::Corner,
            8 => MapShape::CaveLeftCross,
            9 => MapShape::CaveRightCross,
            10 => MapShape::CaveLowerLeft,
            11 => MapShape::CaveLowerRight,
            12 => MapShape::CaveBothLower,
            n => MapShape::Other(n),
        }
    }
}

/// Extra details of a tile on the automap (the second AMP byte).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MapFlags(pub u8);

impl MapFlags {
    /// A door in the left wall.
    pub const LEFT_DOOR: u8 = 0x01;
    /// A door in the right wall.
    pub const RIGHT_DOOR: u8 = 0x02;
    /// An arch (open passage) in the left wall.
    pub const LEFT_ARCH: u8 = 0x04;
    /// An arch in the right wall.
    pub const RIGHT_ARCH: u8 = 0x08;
    /// A grate (half wall) in the left wall.
    pub const LEFT_GRATE: u8 = 0x10;
    /// A grate in the right wall.
    pub const RIGHT_GRATE: u8 = 0x20;
    /// Solid rock outside the rooms.
    pub const DIRT: u8 = 0x40;
    /// Stairs.
    pub const STAIRS: u8 = 0x80;

    /// Has any of the bits in `bits`.
    pub fn has(self, bits: u8) -> bool {
        self.0 & bits != 0
    }

    /// The left wall has an opening (door, arch or grate).
    pub fn left_opening(self) -> bool {
        self.has(Self::LEFT_DOOR | Self::LEFT_ARCH | Self::LEFT_GRATE)
    }

    /// The right wall has an opening (door, arch or grate).
    pub fn right_opening(self) -> bool {
        self.has(Self::RIGHT_DOOR | Self::RIGHT_ARCH | Self::RIGHT_GRATE)
    }
}

/// How one tile looks on the automap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MapTile {
    /// Its shape.
    pub shape: MapShape,
    /// Its details.
    pub flags: MapFlags,
}

/// Parses an AMP file: one [`MapTile`] per TIL tile, tile 1 first. A
/// trailing odd byte is ignored.
pub fn parse_amp(bytes: &[u8]) -> Vec<MapTile> {
    let (pairs, _) = bytes.as_chunks::<2>();
    pairs
        .iter()
        .map(|&[shape, flags]| MapTile {
            shape: MapShape::from_number(shape),
            flags: MapFlags(flags),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_are_shape_then_flags() {
        let tiles = parse_amp(&[2, 0x01, 7, 0x40, 99, 0x80, 5]);
        assert_eq!(tiles.len(), 3);
        assert_eq!(tiles[0].shape, MapShape::LeftWall);
        assert!(tiles[0].flags.left_opening());
        assert!(!tiles[0].flags.right_opening());
        assert_eq!(tiles[1].shape, MapShape::Corner);
        assert!(tiles[1].flags.has(MapFlags::DIRT));
        assert_eq!(tiles[2].shape, MapShape::Other(99));
        assert!(tiles[2].flags.has(MapFlags::STAIRS));
    }
}
