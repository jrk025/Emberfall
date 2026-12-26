//! Palettes (PAL) and color translation tables (TRN).

use crate::error::{FormatError, Result};
use crate::image::IndexedImage;

/// A 256-color palette: index → (red, green, blue).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    /// The 256 colors.
    pub colors: [[u8; 3]; 256],
}

impl Palette {
    /// Size of a PAL file in bytes.
    pub const FILE_SIZE: usize = 768;

    /// Parses a PAL file (768 bytes of RGB triples).
    pub fn parse(bytes: &[u8]) -> Result<Palette> {
        if bytes.len() < Self::FILE_SIZE {
            return Err(FormatError::TooShort { what: "palette" });
        }
        let mut colors = [[0u8; 3]; 256];
        for (color, rgb) in colors.iter_mut().zip(bytes.as_chunks::<3>().0) {
            *color = *rgb;
        }
        Ok(Palette { colors })
    }

    /// A gray ramp (index i → gray level i), handy when no palette is known.
    pub fn grayscale() -> Palette {
        let mut colors = [[0u8; 3]; 256];
        for (i, color) in colors.iter_mut().enumerate() {
            *color = [i as u8; 3];
        }
        Palette { colors }
    }

    /// The same colors, brighter: 0 changes nothing, 1 is the brightest.
    /// Black and white stay as they are.
    pub fn brightened(&self, by: f32) -> Palette {
        let power = 1.0 - 0.7 * by.clamp(0.0, 1.0);
        let brighter = |c: u8| ((f32::from(c) / 255.0).powf(power) * 255.0).round() as u8;
        Palette {
            colors: self.colors.map(|color| color.map(brighter)),
        }
    }

    /// For drawing the world in red: each color becomes the one of the 16
    /// reds (from index 224, bright to dark) with about the same brightness.
    /// Near-black becomes black (index 0).
    pub fn reds(&self) -> Translation {
        Translation {
            map: self.colors.map(|[r, g, b]| {
                let light = (u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b)) / 10;
                match light {
                    0..8 => 0,
                    _ => 224 + (15 - light * 15 / 255) as u8,
                }
            }),
        }
    }

    /// A palette that draws an image the way [`Translation::apply`] would
    /// recolor it: entry `i` becomes this palette's entry `map[i]`. A renderer
    /// can then recolor a sprite without keeping a second copy of it.
    pub fn translated(&self, translation: &Translation) -> Palette {
        Palette {
            colors: translation.map.map(|i| self.colors[i as usize]),
        }
    }
}

/// A color translation table: index `i` is drawn as index `map[i]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translation {
    /// The replacement index for each index.
    pub map: [u8; 256],
}

impl Translation {
    /// Parses a TRN file (256 bytes).
    pub fn parse(bytes: &[u8]) -> Result<Translation> {
        let map: [u8; 256] = bytes
            .get(..256)
            .and_then(|b| b.try_into().ok())
            .ok_or(FormatError::TooShort { what: "TRN table" })?;
        Ok(Translation { map })
    }

    /// The table of a kind of monster: there 255 means black (0), not the white
    /// of the palette.
    pub fn for_monster_kind(mut self) -> Translation {
        for to in self.map.iter_mut().filter(|to| **to == 255) {
            *to = 0;
        }
        self
    }

    /// Returns a copy of `image` with every index translated.
    pub fn apply(&self, image: &IndexedImage) -> IndexedImage {
        IndexedImage {
            pixels: image
                .pixels
                .iter()
                .map(|p| p.map(|i| self.map[i as usize]))
                .collect(),
            ..image.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_palette_colors_in_order() {
        let bytes: Vec<u8> = (0..768).map(|i| (i % 256) as u8).collect();
        let palette = Palette::parse(&bytes).unwrap();
        assert_eq!(palette.colors[0], [0, 1, 2]);
        assert_eq!(palette.colors[1], [3, 4, 5]);
        assert!(Palette::parse(&bytes[..767]).is_err());
    }

    #[test]
    fn white_in_the_table_of_a_monster_kind_means_black() {
        let mut map = [7u8; 256];
        map[239] = 255; // A skeleton's shield.
        let map = Translation { map }.for_monster_kind().map;
        assert_eq!((map[239], map[238]), (0, 7));
    }

    #[test]
    fn translation_keeps_transparency() {
        let mut map = [0u8; 256];
        map[5] = 9;
        let trn = Translation { map };
        let image = IndexedImage {
            width: 2,
            height: 1,
            pixels: vec![Some(5), None],
        };
        assert_eq!(trn.apply(&image).pixels, vec![Some(9), None]);
    }

    #[test]
    fn translated_palette_matches_translated_image() {
        let palette = Palette::grayscale();
        let mut map = [0u8; 256];
        for (i, m) in map.iter_mut().enumerate() {
            *m = (255 - i) as u8; // invert
        }
        let trn = Translation { map };
        let image = IndexedImage {
            width: 3,
            height: 1,
            pixels: vec![Some(0), Some(100), Some(255)],
        };
        // Drawing the original with the translated palette gives the same
        // colors as drawing the translated image with the original palette.
        let via_palette = palette.translated(&trn);
        let via_image = trn.apply(&image);
        for (orig, moved) in image.pixels.iter().zip(&via_image.pixels) {
            assert_eq!(
                via_palette.colors[orig.unwrap() as usize],
                palette.colors[moved.unwrap() as usize]
            );
        }
    }

    #[test]
    fn brighter_colors_keep_black_and_white() {
        let gray = Palette::grayscale();
        assert_eq!(gray.brightened(0.0), gray);
        let bright = gray.brightened(1.0).colors;
        assert_eq!((bright[0], bright[255]), ([0; 3], [255; 3]));
        assert!(bright[64][0] > 150);
    }

    #[test]
    fn reds_go_from_dark_to_bright() {
        let map = Palette::grayscale().reds().map;
        assert_eq!((map[0], map[8], map[255]), (0, 239, 224));
        assert!(map[8..].windows(2).all(|w| w[0] >= w[1]));
    }
}
