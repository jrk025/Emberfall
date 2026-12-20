//! MIN pillars, TIL tiles and SOL flags (see `docs/mechanics/levels.md`).

use crate::error::{FormatError, Result};
use crate::level_cel::TileType;

/// One MIN entry: which level graphic goes in this spot, and its shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct CelRef(pub u16);

impl CelRef {
    /// The CEL frame number, counting from 1; `None` if the spot is empty.
    pub fn frame(self) -> Option<usize> {
        match self.0 & 0x0FFF {
            0 => None,
            n => Some(usize::from(n)),
        }
    }

    /// The graphic's shape (bits 12–14).
    pub fn tile_type(self) -> Option<TileType> {
        TileType::from_bits((self.0 >> 12) & 0x7)
    }
}

/// All pillars of a level type (a MIN file).
#[derive(Debug, Clone)]
pub struct Pillars {
    /// Entries per pillar (16 or 10).
    per_pillar: usize,
    entries: Vec<CelRef>,
}

impl Pillars {
    /// Parses a MIN file with `per_pillar` entries per pillar (16 for the town
    /// and Hell, 10 for the other dungeons).
    pub fn parse(bytes: &[u8], per_pillar: usize) -> Result<Pillars> {
        if per_pillar == 0
            || !per_pillar.is_multiple_of(2)
            || !bytes.len().is_multiple_of(per_pillar * 2)
        {
            return Err(FormatError::Invalid(format!(
                "a {}-byte MIN file can't have {per_pillar} entries per pillar",
                bytes.len()
            )));
        }
        // as_chunks splits the bytes into fixed-size arrays (here: pairs);
        // the size check above guarantees there's no leftover.
        let (pairs, _) = bytes.as_chunks::<2>();
        let entries = pairs
            .iter()
            .map(|&pair| CelRef(u16::from_le_bytes(pair)))
            .collect();
        Ok(Pillars {
            per_pillar,
            entries,
        })
    }

    /// Number of pillars.
    pub fn len(&self) -> usize {
        self.entries.len() / self.per_pillar
    }

    /// Returns true if there are no pillars.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Number of 32-pixel rows in a pillar.
    pub fn rows(&self) -> usize {
        self.per_pillar / 2
    }

    /// The `[left, right]` graphics of row `row` of pillar `pillar`, counting
    /// rows **from the bottom** (row 0 is the floor). The file stores rows
    /// top first; this hides that.
    pub fn cell(&self, pillar: usize, row: usize) -> Option<[CelRef; 2]> {
        if row >= self.rows() {
            return None;
        }
        let first = pillar * self.per_pillar + (self.rows() - 1 - row) * 2;
        Some([*self.entries.get(first)?, *self.entries.get(first + 1)?])
    }

    /// Every entry of every pillar (for example to find which graphics are used).
    pub fn entries(&self) -> &[CelRef] {
        &self.entries
    }
}

/// The 2×2 pillar groups of a TIL file.
#[derive(Debug, Clone)]
pub struct MegaTiles {
    /// For each tile: pillars at (0,0), (1,0), (0,1), (1,1), counting from 0.
    pub tiles: Vec<[u16; 4]>,
}

impl MegaTiles {
    /// Parses a TIL file.
    pub fn parse(bytes: &[u8]) -> Result<MegaTiles> {
        if !bytes.len().is_multiple_of(8) {
            return Err(FormatError::Invalid(format!(
                "TIL size {} isn't a multiple of 8",
                bytes.len()
            )));
        }
        let (groups, _) = bytes.as_chunks::<8>();
        let tiles = groups
            .iter()
            .map(|t| {
                let at = |i: usize| u16::from_le_bytes([t[i], t[i + 1]]);
                [at(0), at(2), at(4), at(6)]
            })
            .collect();
        Ok(MegaTiles { tiles })
    }
}

/// Properties of a pillar (one SOL byte).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PillarFlags(pub u8);

impl PillarFlags {
    /// Can't be walked through (a wall); drawn whole in the wall pass.
    pub fn solid(self) -> bool {
        self.0 & 0x01 != 0
    }
    /// Stops light.
    pub fn blocks_light(self) -> bool {
        self.0 & 0x02 != 0
    }
    /// Stops missiles.
    pub fn blocks_missiles(self) -> bool {
        self.0 & 0x04 != 0
    }
    /// Can turn see-through when the player is behind it.
    pub fn transparent(self) -> bool {
        self.0 & 0x08 != 0
    }
    /// See-through using the left-half mask.
    pub fn transparent_left(self) -> bool {
        self.0 & 0x10 != 0
    }
    /// See-through using the right-half mask.
    pub fn transparent_right(self) -> bool {
        self.0 & 0x20 != 0
    }
    /// A trap pillar.
    pub fn trap(self) -> bool {
        self.0 & 0x80 != 0
    }
}

/// Parses a SOL file: one flags byte per pillar.
pub fn parse_sol(bytes: &[u8]) -> Vec<PillarFlags> {
    bytes.iter().copied().map(PillarFlags).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cel_ref_bits() {
        let r = CelRef(0x3123);
        assert_eq!(r.frame(), Some(0x123));
        assert_eq!(r.tile_type(), Some(TileType::RightTriangle));
        assert_eq!(CelRef(0x1000).frame(), None);
    }

    #[test]
    fn pillar_rows_count_from_the_bottom() {
        // One pillar of 4 entries (2 rows), stored top row first.
        let bytes: Vec<u8> = [10u16, 11, 20, 21]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let pillars = Pillars::parse(&bytes, 4).unwrap();
        assert_eq!(pillars.len(), 1);
        assert_eq!(pillars.rows(), 2);
        assert_eq!(
            pillars.cell(0, 0),
            Some([CelRef(20), CelRef(21)]),
            "floor row"
        );
        assert_eq!(pillars.cell(0, 1), Some([CelRef(10), CelRef(11)]));
        assert_eq!(pillars.cell(0, 2), None);
        assert!(Pillars::parse(&bytes[..6], 4).is_err());
    }

    #[test]
    fn til_and_sol() {
        let bytes: Vec<u8> = [1u16, 2, 3, 4, 5, 6, 7, 8]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let til = MegaTiles::parse(&bytes).unwrap();
        assert_eq!(til.tiles, vec![[1, 2, 3, 4], [5, 6, 7, 8]]);
        let flags = parse_sol(&[0x01, 0x0A]);
        assert!(flags[0].solid() && !flags[0].blocks_light());
        assert!(flags[1].blocks_light() && flags[1].transparent() && !flags[1].solid());
    }
}
