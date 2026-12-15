//! DUN map files: a grid of tile numbers plus optional layers
//! (see `docs/mechanics/levels.md`).

use crate::error::{FormatError, Result, u16_at};

/// The optional layers after the tile grid, in file order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DunLayer {
    /// Items placed on the map.
    Items = 0,
    /// Monsters placed on the map.
    Monsters = 1,
    /// Objects (chests, levers...) placed on the map.
    Objects = 2,
    /// Transparency region numbers.
    Transparency = 3,
}

/// A parsed DUN file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dun {
    /// Width in tiles.
    pub width: usize,
    /// Height in tiles.
    pub height: usize,
    /// Tile numbers, row by row, counting from 1 (0 = no tile).
    pub tiles: Vec<u16>,
    /// The optional layers present, each `2·width × 2·height` values.
    pub layers: Vec<Vec<u16>>,
}

impl Dun {
    /// Parses a DUN file.
    pub fn parse(bytes: &[u8]) -> Result<Dun> {
        let width = usize::from(u16_at(bytes, 0, "DUN width")?);
        let height = usize::from(u16_at(bytes, 2, "DUN height")?);
        if width == 0 || height == 0 {
            return Err(FormatError::Invalid("DUN map of size 0".into()));
        }
        let read = |start: usize, count: usize| -> Result<Vec<u16>> {
            (0..count)
                .map(|i| u16_at(bytes, start + i * 2, "DUN data"))
                .collect()
        };
        let tiles = read(4, width * height)?;
        let layer_len = 4 * width * height;
        let mut layers = Vec::new();
        let mut pos = 4 + width * height * 2;
        while layers.len() < 4 && pos + layer_len * 2 <= bytes.len() {
            layers.push(read(pos, layer_len)?);
            pos += layer_len * 2;
        }
        Ok(Dun {
            width,
            height,
            tiles,
            layers,
        })
    }

    /// The tile number at (x, y), counting from 1 (0 = none).
    pub fn tile(&self, x: usize, y: usize) -> u16 {
        self.tiles[y * self.width + x]
    }

    /// A layer, if the file has it.
    pub fn layer(&self, layer: DunLayer) -> Option<&[u16]> {
        self.layers.get(layer as usize).map(Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(values: &[u16]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    #[test]
    fn tiles_and_layers() {
        // 2×1 map, then one full layer (4×2 values) and a cut-off second one.
        let mut data = vec![2u16, 1, 7, 0];
        data.extend(1..=8u16);
        data.extend([9u16, 9]);
        let dun = Dun::parse(&words(&data)).unwrap();
        assert_eq!((dun.width, dun.height), (2, 1));
        assert_eq!((dun.tile(0, 0), dun.tile(1, 0)), (7, 0));
        assert_eq!(dun.layer(DunLayer::Items).unwrap().len(), 8);
        assert_eq!(
            dun.layer(DunLayer::Monsters),
            None,
            "incomplete layers are ignored"
        );
        assert!(Dun::parse(&words(&[2, 2, 1])).is_err(), "too short");
    }
}
