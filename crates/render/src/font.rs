//! A tiny built-in 3×5 pixel font for the debug overlay, so it works without
//! game data. Game text uses Diablo's own fonts (`d1-ui`).

use d1_formats::IndexedImage;

use crate::gpu::Gpu;
use crate::sprites::{AtlasFull, SpriteBatch, SpriteHandle, SpriteRenderer};

/// Width of a glyph in font pixels.
pub const GLYPH_WIDTH: u32 = 3;
/// Height of a glyph in font pixels.
pub const GLYPH_HEIGHT: u32 = 5;
/// Horizontal distance from one character to the next (glyph + 1 gap).
pub const ADVANCE: u32 = GLYPH_WIDTH + 1;
/// Vertical distance from one line to the next.
pub const LINE_HEIGHT: u32 = GLYPH_HEIGHT + 2;

/// The 5 rows of a glyph, top to bottom; bit 2 is the left pixel and bit 0
/// the right one. Lower case uses the upper-case glyphs; unknown characters
/// show as `?`.
pub fn glyph(c: char) -> [u8; 5] {
    match c.to_ascii_uppercase() {
        ' ' => [0b000, 0b000, 0b000, 0b000, 0b000],
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b001, 0b001, 0b001],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        'A' => [0b010, 0b101, 0b111, 0b101, 0b101],
        'B' => [0b110, 0b101, 0b110, 0b101, 0b110],
        'C' => [0b011, 0b100, 0b100, 0b100, 0b011],
        'D' => [0b110, 0b101, 0b101, 0b101, 0b110],
        'E' => [0b111, 0b100, 0b110, 0b100, 0b111],
        'F' => [0b111, 0b100, 0b110, 0b100, 0b100],
        'G' => [0b011, 0b100, 0b101, 0b101, 0b011],
        'H' => [0b101, 0b101, 0b111, 0b101, 0b101],
        'I' => [0b111, 0b010, 0b010, 0b010, 0b111],
        'J' => [0b001, 0b001, 0b001, 0b101, 0b010],
        'K' => [0b101, 0b101, 0b110, 0b101, 0b101],
        'L' => [0b100, 0b100, 0b100, 0b100, 0b111],
        'M' => [0b101, 0b111, 0b111, 0b101, 0b101],
        'N' => [0b110, 0b101, 0b101, 0b101, 0b101],
        'O' => [0b010, 0b101, 0b101, 0b101, 0b010],
        'P' => [0b110, 0b101, 0b110, 0b100, 0b100],
        'Q' => [0b010, 0b101, 0b101, 0b110, 0b011],
        'R' => [0b110, 0b101, 0b110, 0b101, 0b101],
        'S' => [0b011, 0b100, 0b010, 0b001, 0b110],
        'T' => [0b111, 0b010, 0b010, 0b010, 0b010],
        'U' => [0b101, 0b101, 0b101, 0b101, 0b111],
        'V' => [0b101, 0b101, 0b101, 0b101, 0b010],
        'W' => [0b101, 0b101, 0b111, 0b111, 0b101],
        'X' => [0b101, 0b101, 0b010, 0b101, 0b101],
        'Y' => [0b101, 0b101, 0b010, 0b010, 0b010],
        'Z' => [0b111, 0b001, 0b010, 0b100, 0b111],
        ':' => [0b000, 0b010, 0b000, 0b010, 0b000],
        '.' => [0b000, 0b000, 0b000, 0b000, 0b010],
        ',' => [0b000, 0b000, 0b000, 0b010, 0b100],
        '/' => [0b001, 0b001, 0b010, 0b100, 0b100],
        '%' => [0b101, 0b001, 0b010, 0b100, 0b101],
        '(' => [0b001, 0b010, 0b010, 0b010, 0b001],
        ')' => [0b100, 0b010, 0b010, 0b010, 0b100],
        '[' => [0b011, 0b010, 0b010, 0b010, 0b011],
        ']' => [0b110, 0b010, 0b010, 0b010, 0b110],
        '<' => [0b001, 0b010, 0b100, 0b010, 0b001],
        '>' => [0b100, 0b010, 0b001, 0b010, 0b100],
        '-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        '+' => [0b000, 0b010, 0b111, 0b010, 0b000],
        '=' => [0b000, 0b111, 0b000, 0b111, 0b000],
        '_' => [0b000, 0b000, 0b000, 0b000, 0b111],
        '|' => [0b010, 0b010, 0b010, 0b010, 0b010],
        '\'' => [0b010, 0b010, 0b000, 0b000, 0b000],
        ';' => [0b000, 0b010, 0b000, 0b010, 0b100],
        '!' => [0b010, 0b010, 0b010, 0b000, 0b010],
        _ => [0b111, 0b001, 0b011, 0b000, 0b010], // '?'
    }
}

/// The characters the font draws (others become `?`).
pub const CHARSET: &str = " 0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ:.,/%()[]<>-+=_|';!?";

/// Width in font pixels of `text` drawn on one line.
pub fn text_width(text: &str) -> u32 {
    let n = text.chars().count() as u32;
    if n == 0 { 0 } else { n * ADVANCE - 1 }
}

/// The debug font, uploaded to the sprite atlas and ready to draw.
pub struct DebugFont {
    /// Handles for ASCII 0..128 (index = character code).
    glyphs: Vec<SpriteHandle>,
}

impl DebugFont {
    /// Uploads every glyph into the renderer's atlas.
    pub fn new(renderer: &mut SpriteRenderer, gpu: &Gpu) -> Result<DebugFont, AtlasFull> {
        let mut glyphs = Vec::with_capacity(128);
        for code in 0u8..128 {
            let rows = glyph(char::from(code));
            let mut pixels = Vec::with_capacity((GLYPH_WIDTH * GLYPH_HEIGHT) as usize);
            for row in rows {
                for column in (0..GLYPH_WIDTH).rev() {
                    pixels.push((row >> column & 1 == 1).then_some(0));
                }
            }
            let image = IndexedImage {
                width: GLYPH_WIDTH,
                height: GLYPH_HEIGHT,
                pixels,
            };
            glyphs.push(renderer.add_image(gpu, &image)?);
        }
        Ok(DebugFont { glyphs })
    }

    /// Adds `text` to `batch` with its top-left corner at `pos`; each font
    /// pixel becomes a `scale` × `scale` square. Returns the width drawn.
    pub fn draw(
        &self,
        batch: &mut SpriteBatch,
        text: &str,
        pos: [f32; 2],
        scale: f32,
        color: [u8; 4],
    ) -> f32 {
        let mut x = pos[0];
        for c in text.chars() {
            let code = if c.is_ascii() {
                c as usize
            } else {
                usize::from(b'?')
            };
            batch.mask(self.glyphs[code], [x, pos[1]], scale, color);
            x += ADVANCE as f32 * scale;
        }
        text_width(text) as f32 * scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_fits_in_three_bits_and_is_unique() {
        let mut seen = std::collections::HashMap::new();
        for c in CHARSET.chars() {
            let g = glyph(c);
            assert!(g.iter().all(|&row| row < 8), "{c} is wider than 3 pixels");
            if let Some(other) = seen.insert(g, c) {
                panic!("{c} and {other} look the same");
            }
        }
        // Lower case uses the upper-case glyphs; unknown characters look like '?'.
        assert_eq!(glyph('a'), glyph('A'));
        assert_eq!(glyph('\u{e9}'), glyph('?'));
        assert_eq!(text_width("FPS"), 11);
        assert_eq!(text_width(""), 0);
    }
}
