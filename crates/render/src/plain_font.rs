//! The plain letters of the console: pictures of the font Hack at 15 pixels
//! (its license is in `plain_font.txt`), all equally wide.

use d1_formats::IndexedImage;

use crate::gpu::Gpu;
use crate::sprites::{AtlasFull, SpriteBatch, SpriteHandle, SpriteRenderer};

/// The size of a letter's cell, in pixels.
pub const CELL: (u32, u32) = (9, 18);
/// The first letter in the file; the others follow in ASCII's order.
const FIRST: u8 = b' ';
const LETTERS: usize = 95;
/// How much of each pixel a letter covers, from 0 to `STEPS`.
static PIXELS: &[u8; LETTERS * CELL_SIZE] = include_bytes!("plain_font.bin");
const STEPS: u8 = 4;
/// The pixels in a cell.
const CELL_SIZE: usize = (CELL.0 * CELL.1) as usize;

/// The plain letters, ready to draw.
pub struct PlainFont {
    /// Each letter as one mask for every strength of its pixels.
    letters: Vec<[SpriteHandle; STEPS as usize]>,
}

impl PlainFont {
    /// Uploads the letters into the renderer's atlas.
    pub fn new(renderer: &mut SpriteRenderer, gpu: &Gpu) -> Result<PlainFont, AtlasFull> {
        let mut letters = Vec::with_capacity(LETTERS);
        for cell in PIXELS.as_chunks::<CELL_SIZE>().0 {
            let mut masks = [SpriteHandle::default(); STEPS as usize];
            for (mask, step) in masks.iter_mut().zip(1..) {
                let pixels: Vec<_> = cell.iter().map(|&p| (p == step).then_some(0)).collect();
                if pixels.iter().any(Option::is_some) {
                    let image = IndexedImage {
                        width: CELL.0,
                        height: CELL.1,
                        pixels,
                    };
                    *mask = renderer.add_image(gpu, &image)?;
                }
            }
            letters.push(masks);
        }
        Ok(PlainFont { letters })
    }

    /// Adds `text` to `batch` with its top-left corner at `pos`; each pixel
    /// of a letter becomes a `scale` × `scale` square.
    pub fn draw(
        &self,
        batch: &mut SpriteBatch,
        text: &str,
        pos: [f32; 2],
        scale: f32,
        color: [u8; 4],
    ) {
        for (i, c) in text.chars().enumerate() {
            let at = [pos[0] + (i as u32 * CELL.0) as f32 * scale, pos[1]];
            for (mask, step) in self.letters[letter(c)].iter().zip(1u16..) {
                let mut color = color;
                color[3] = (u16::from(color[3]) * step / u16::from(STEPS)) as u8;
                batch.mask(*mask, at, scale, color);
            }
        }
    }
}

/// Where `c` is in the file; what isn't there becomes a "?".
fn letter(c: char) -> usize {
    let at = (c as u32).checked_sub(u32::from(FIRST));
    at.map(|i| i as usize)
        .filter(|&i| i < LETTERS)
        .unwrap_or(usize::from(b'?' - FIRST))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_but_the_space_has_a_picture() {
        for (i, cell) in PIXELS.as_chunks::<CELL_SIZE>().0.iter().enumerate() {
            assert!(cell.iter().all(|&p| p <= STEPS));
            assert_eq!(cell.iter().any(|&p| p > 0), i != 0, "letter {i}");
        }
        assert_eq!((letter(' '), letter('~')), (0, LETTERS - 1));
        assert_eq!(letter('é'), letter('?'));
    }
}
