//! 8-bit PCX images, used for menus and loading screens
//! (see `docs/mechanics/sprites.md`).

use crate::error::{FormatError, Result, u16_at};
use crate::image::IndexedImage;
use crate::palette::Palette;

/// Size of the PCX header in bytes.
const HEADER_SIZE: usize = 128;

/// A decoded PCX file: the image and the palette stored at its end (if any).
#[derive(Debug, Clone)]
pub struct Pcx {
    /// The image; every pixel is opaque.
    pub image: IndexedImage,
    /// The palette stored in the file, if it has one.
    pub palette: Option<Palette>,
}

impl Pcx {
    /// Decodes an 8-bit, single-plane, RLE-compressed PCX file.
    pub fn parse(bytes: &[u8]) -> Result<Pcx> {
        let header = bytes
            .get(..HEADER_SIZE)
            .ok_or(FormatError::TooShort { what: "PCX header" })?;
        if header[0] != 0x0A || header[2] != 1 || header[3] != 8 || header[65] != 1 {
            return Err(FormatError::Invalid(
                "only 8-bit, 1-plane, RLE PCX files are supported".into(),
            ));
        }
        let x_min = u16_at(header, 4, "PCX header")?;
        let y_min = u16_at(header, 6, "PCX header")?;
        let x_max = u16_at(header, 8, "PCX header")?;
        let y_max = u16_at(header, 10, "PCX header")?;
        let bytes_per_line = u16_at(header, 66, "PCX header")? as usize;
        if x_max < x_min || y_max < y_min {
            return Err(FormatError::Invalid("PCX size is negative".into()));
        }
        let width = (x_max - x_min) as usize + 1;
        let height = (y_max - y_min) as usize + 1;
        if bytes_per_line < width {
            return Err(FormatError::Invalid("PCX line shorter than width".into()));
        }

        // The palette (if any) is the last 769 bytes: 0x0C + 768 RGB bytes.
        let palette = bytes
            .len()
            .checked_sub(769)
            .filter(|&at| at >= HEADER_SIZE && bytes[at] == 0x0C)
            .map(|at| Palette::parse(&bytes[at + 1..]))
            .transpose()?;

        // Decode the RLE stream into rows of `bytes_per_line` bytes.
        let mut data = bytes[HEADER_SIZE..].iter();
        let mut pixels = Vec::with_capacity(width * height);
        for _ in 0..height {
            let mut line = Vec::with_capacity(bytes_per_line);
            while line.len() < bytes_per_line {
                let &byte = data
                    .next()
                    .ok_or(FormatError::TooShort { what: "PCX data" })?;
                if byte >= 0xC0 {
                    let &value = data
                        .next()
                        .ok_or(FormatError::TooShort { what: "PCX data" })?;
                    line.resize(line.len() + (byte & 0x3F) as usize, value);
                } else {
                    line.push(byte);
                }
            }
            // A run may spill past the line end; the extra bytes are padding.
            pixels.extend(line[..width].iter().map(|&i| Some(i)));
        }

        Ok(Pcx {
            image: IndexedImage {
                width: width as u32,
                height: height as u32,
                pixels,
            },
            palette,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_tiny_pcx() {
        // 3x2 image, 4 bytes per line (1 padding byte).
        let mut file = vec![0u8; HEADER_SIZE];
        file[0] = 0x0A;
        file[2] = 1;
        file[3] = 8;
        file[8] = 2; // x_max
        file[10] = 1; // y_max
        file[65] = 1;
        file[66] = 4; // bytes per line
        // Row 0: three 7s (RLE) + padding; row 1: 1, 2, 3 + padding.
        file.extend_from_slice(&[0xC3, 7, 0, 1, 2, 3, 0]);
        file.push(0x0C);
        file.extend((0..768).map(|i| (i % 256) as u8));

        let pcx = Pcx::parse(&file).unwrap();
        assert_eq!((pcx.image.width, pcx.image.height), (3, 2));
        let expected: Vec<Option<u8>> = [7, 7, 7, 1, 2, 3].into_iter().map(Some).collect();
        assert_eq!(pcx.image.pixels, expected);
        assert_eq!(pcx.palette.unwrap().colors[1], [3, 4, 5]);
    }

    #[test]
    fn rejects_other_pcx_kinds() {
        let mut file = vec![0u8; HEADER_SIZE];
        file[0] = 0x0A;
        file[3] = 24;
        assert!(Pcx::parse(&file).is_err());
        assert!(Pcx::parse(&[0x0A]).is_err());
    }
}
