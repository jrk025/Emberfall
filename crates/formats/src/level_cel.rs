//! Level graphics: the 32×32 pieces that floors and walls are built from
//! (see `docs/mechanics/levels.md`).

use crate::error::{FormatError, Result, u32_at};
use crate::image::IndexedImage;

/// Width and height of every level graphic.
pub const TILE_SIZE: u32 = 32;

/// The shape and encoding of a level graphic. The CEL file doesn't store it;
/// the MIN entry that uses the graphic does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TileType {
    /// Full square, raw pixels.
    Square,
    /// Square with transparent parts, run-length encoded.
    TransparentSquare,
    /// Left half of a floor diamond (pixels against the right edge).
    LeftTriangle,
    /// Right half of a floor diamond (pixels against the left edge).
    RightTriangle,
    /// Lower left triangle half plus a full upper rectangle.
    LeftTrapezoid,
    /// Lower right triangle half plus a full upper rectangle.
    RightTrapezoid,
}

impl TileType {
    /// The type for the 3-bit number stored in MIN entries.
    pub fn from_bits(bits: u16) -> Option<TileType> {
        Some(match bits {
            0 => TileType::Square,
            1 => TileType::TransparentSquare,
            2 => TileType::LeftTriangle,
            3 => TileType::RightTriangle,
            4 => TileType::LeftTrapezoid,
            5 => TileType::RightTrapezoid,
            _ => return None,
        })
    }

    /// The exact data size of this type, if it's fixed (all but the RLE type).
    pub fn fixed_size(self) -> Option<usize> {
        match self {
            TileType::Square => Some(1024),
            TileType::TransparentSquare => None,
            TileType::LeftTriangle | TileType::RightTriangle => Some(544),
            TileType::LeftTrapezoid | TileType::RightTrapezoid => Some(800),
        }
    }
}

/// A level CEL file: a list of 32×32 graphics.
#[derive(Debug, Clone)]
pub struct LevelCel {
    data: Vec<u8>,
    /// Start of each frame, plus the end of the last one.
    offsets: Vec<usize>,
}

impl LevelCel {
    /// Parses the frame table of a level CEL file.
    pub fn parse(bytes: &[u8]) -> Result<LevelCel> {
        let count = u32_at(bytes, 0, "level CEL header")? as usize;
        if count == 0 || 4 + (count + 1) * 4 > bytes.len() {
            return Err(FormatError::Invalid(format!(
                "level CEL frame count {count} doesn't fit a {}-byte file",
                bytes.len()
            )));
        }
        let mut offsets = Vec::with_capacity(count + 1);
        for i in 0..=count {
            let offset = u32_at(bytes, 4 + i * 4, "level CEL offsets")? as usize;
            if offset > bytes.len() || offsets.last().is_some_and(|&prev| offset < prev) {
                return Err(FormatError::Invalid(format!(
                    "bad offset {offset} for frame {i}"
                )));
            }
            offsets.push(offset);
        }
        Ok(LevelCel {
            data: bytes.to_vec(),
            offsets,
        })
    }

    /// Number of graphics in the file.
    pub fn frame_count(&self) -> usize {
        self.offsets.len() - 1
    }

    /// The raw bytes of graphic `frame` (counting from 1, like MIN entries).
    pub fn frame_data(&self, frame: usize) -> Option<&[u8]> {
        let index = frame.checked_sub(1)?;
        let start = *self.offsets.get(index)?;
        let end = *self.offsets.get(index + 1)?;
        Some(&self.data[start..end])
    }

    /// Decodes graphic `frame` (counting from 1) as a 32×32 image of `kind`.
    pub fn decode(&self, frame: usize, kind: TileType) -> Result<IndexedImage> {
        let data = self
            .frame_data(frame)
            .ok_or_else(|| FormatError::Invalid(format!("no level graphic {frame}")))?;
        decode_tile(data, kind)
    }
}

/// A 32×32 image being filled from the bottom row up.
struct TileCanvas {
    pixels: Vec<Option<u8>>,
}

impl TileCanvas {
    fn new() -> TileCanvas {
        TileCanvas {
            pixels: vec![None; (TILE_SIZE * TILE_SIZE) as usize],
        }
    }

    /// Copies `row` into row `from_bottom` (0 = bottom row) starting at `x`.
    fn put_row(&mut self, from_bottom: u32, x: u32, row: &[u8]) {
        let y = TILE_SIZE - 1 - from_bottom;
        let start = (y * TILE_SIZE + x) as usize;
        for (i, &value) in row.iter().enumerate() {
            self.pixels[start + i] = Some(value);
        }
    }

    fn finish(self) -> IndexedImage {
        IndexedImage {
            width: TILE_SIZE,
            height: TILE_SIZE,
            pixels: self.pixels,
        }
    }
}

/// Reads `count` bytes from `data` at `*pos` and advances `*pos`.
fn take<'a>(data: &'a [u8], pos: &mut usize, count: usize) -> Result<&'a [u8]> {
    let bytes = data.get(*pos..*pos + count).ok_or(FormatError::TooShort {
        what: "level graphic",
    })?;
    *pos += count;
    Ok(bytes)
}

/// Draws the lower 16 rows of a triangle (widths 2, 4, ..., 32).
/// `left`: pixels against the right edge, padding before odd rows;
/// otherwise against the left edge, padding after odd rows.
fn lower_triangle(canvas: &mut TileCanvas, data: &[u8], pos: &mut usize, left: bool) -> Result<()> {
    for i in 1..=16u32 {
        let width = 2 * i;
        let padded = i % 2 == 1;
        if left && padded {
            *pos += 2;
        }
        let row = take(data, pos, width as usize)?;
        let x = if left { TILE_SIZE - width } else { 0 };
        canvas.put_row(i - 1, x, row);
        if !left && padded {
            *pos += 2;
        }
    }
    Ok(())
}

/// Decodes one level graphic of the given type into a 32×32 image.
pub fn decode_tile(data: &[u8], kind: TileType) -> Result<IndexedImage> {
    let mut canvas = TileCanvas::new();
    let mut pos = 0;
    match kind {
        TileType::Square => {
            for row in 0..TILE_SIZE {
                let pixels = take(data, &mut pos, TILE_SIZE as usize)?;
                canvas.put_row(row, 0, pixels);
            }
        }
        TileType::TransparentSquare => {
            for row in 0..TILE_SIZE {
                let mut x = 0;
                while x < TILE_SIZE {
                    let n = take(data, &mut pos, 1)?[0] as i8;
                    if n > 0 {
                        let run = n as u32;
                        if x + run > TILE_SIZE {
                            return Err(FormatError::Invalid("RLE run crosses a row".into()));
                        }
                        let pixels = take(data, &mut pos, run as usize)?;
                        canvas.put_row(row, x, pixels);
                        x += run;
                    } else if n < 0 {
                        x += u32::from(n.unsigned_abs());
                    } else {
                        return Err(FormatError::Invalid("zero-length RLE run".into()));
                    }
                }
                if x != TILE_SIZE {
                    return Err(FormatError::Invalid("RLE run crosses a row".into()));
                }
            }
        }
        TileType::LeftTriangle | TileType::RightTriangle => {
            let left = kind == TileType::LeftTriangle;
            lower_triangle(&mut canvas, data, &mut pos, left)?;
            // Upper 15 rows: widths 30, 28, ..., 2.
            for i in 1..=15u32 {
                let width = TILE_SIZE - 2 * i;
                let padded = i % 2 == 1;
                if left && padded {
                    pos += 2;
                }
                let row = take(data, &mut pos, width as usize)?;
                let x = if left { TILE_SIZE - width } else { 0 };
                canvas.put_row(15 + i, x, row);
                if !left && padded {
                    pos += 2;
                }
            }
        }
        TileType::LeftTrapezoid | TileType::RightTrapezoid => {
            lower_triangle(&mut canvas, data, &mut pos, kind == TileType::LeftTrapezoid)?;
            for row in 16..TILE_SIZE {
                let pixels = take(data, &mut pos, TILE_SIZE as usize)?;
                canvas.put_row(row, 0, pixels);
            }
        }
    }
    Ok(canvas.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Encodes a triangle the way the files do, with pixel value = row number.
    fn encode_triangle(left: bool) -> Vec<u8> {
        let mut out = Vec::new();
        let widths: Vec<u32> = (1..=16)
            .map(|i| 2 * i)
            .chain((1..=15).map(|i| 32 - 2 * i))
            .collect();
        for (row, &width) in widths.iter().enumerate() {
            let i = if row < 16 { row + 1 } else { row - 15 };
            let padded = i % 2 == 1;
            if left && padded {
                out.extend([0xEE, 0xEE]);
            }
            out.extend(std::iter::repeat_n(row as u8, width as usize));
            if !left && padded {
                out.extend([0xEE, 0xEE]);
            }
        }
        out
    }

    #[test]
    fn triangles_have_the_documented_size_and_shape() {
        for left in [true, false] {
            let data = encode_triangle(left);
            assert_eq!(data.len(), 544);
            let kind = if left {
                TileType::LeftTriangle
            } else {
                TileType::RightTriangle
            };
            let img = decode_tile(&data, kind).unwrap();
            // Bottom row (y = 31): 2 pixels; widest row (y = 16): 32 pixels;
            // top row of the triangle (y = 1): 2 pixels; y = 0 empty.
            let count = |y: u32| (0..32).filter(|&x| img.get(x, y).is_some()).count();
            assert_eq!((count(31), count(16), count(1), count(0)), (2, 32, 2, 0));
            assert_eq!(
                img.get(0, 31).is_some(),
                !left,
                "left triangle hugs the right edge"
            );
            assert_eq!(img.get(31, 31).is_some(), left);
            // Padding bytes never show up as pixels.
            assert!(img.pixels.iter().all(|&p| p != Some(0xEE)));
            assert_eq!(img.get(if left { 31 } else { 0 }, 1), Some(30));
        }
    }

    #[test]
    fn trapezoid_is_triangle_bottom_and_square_top() {
        let mut data: Vec<u8> = encode_triangle(true)[..288].to_vec();
        data.extend(std::iter::repeat_n(7u8, 512));
        assert_eq!(data.len(), 800);
        let img = decode_tile(&data, TileType::LeftTrapezoid).unwrap();
        assert!((0..32).all(|x| img.get(x, 0) == Some(7)), "top row is full");
        assert_eq!(img.get(0, 31), None);
        assert_eq!(img.get(31, 31), Some(0));
    }

    #[test]
    fn rle_square() {
        // Every row: 4 transparent, 28 pixels.
        let mut data = Vec::new();
        for _ in 0..32 {
            data.push((-4i8) as u8);
            data.push(28);
            data.extend([3u8; 28]);
        }
        let img = decode_tile(&data, TileType::TransparentSquare).unwrap();
        assert_eq!(img.get(3, 10), None);
        assert_eq!(img.get(4, 10), Some(3));
        // A run that crosses a row is an error.
        let bad = [40u8; 41];
        assert!(decode_tile(&bad, TileType::TransparentSquare).is_err());
        assert!(
            decode_tile(&[0u8; 10], TileType::Square).is_err(),
            "too short"
        );
    }
}
