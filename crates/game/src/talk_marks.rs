//! The "!" and "?" over townspeople (TALK MARKS): the game's own medium
//! letters, in a brighter gold than text and with a soft glow, so that they
//! stand out in the dark town.

use d1_assets::Assets;
use d1_formats::IndexedImage;
use d1_render::{Gpu, SpriteBatch, SpriteHandle, SpriteRenderer};
use d1_ui::FontSize;

/// What a townsperson has for the hero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// "!": they have news.
    News,
    /// "?": a bounty can be handed in.
    Done,
}

/// The room between a mark and the head, and how far it floats up and down
/// (UI units).
const GAP: f32 = 6.0;
const FLOATS: f32 = 1.5;
/// The glow's width beyond the letter, and its color.
const GLOW: f32 = 7.0;
const GLOW_COLOR: [u8; 4] = [255, 165, 50, 30];
const EDGE_COLOR: [u8; 4] = [12, 6, 0, 255];
/// The letter is painted in four layers, one over the other: how much of its
/// shades each covers (0: only the brightest, 1: all), and its color.
const GOLD: [(f32, [u8; 4]); 4] = [
    (1.0, [110, 62, 14, 255]),
    (0.8, [206, 134, 38, 255]),
    (0.5, [252, 200, 84, 255]),
    (0.25, [255, 246, 196, 255]),
];

/// A letter's layers, and its middle and bottom inside its picture.
struct Letter {
    layers: [SpriteHandle; 4],
    middle: f32,
    bottom: f32,
    height: f32,
}

/// Both marks, ready to draw.
pub struct TalkMarks {
    news: Letter,
    done: Letter,
}

impl TalkMarks {
    /// Reads the two letters from the game's medium font.
    pub fn load(
        assets: &mut Assets,
        sprites: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<TalkMarks, String> {
        let font = FontSize::Medium;
        let pictures = assets
            .animation(font.file(), None)
            .map_err(|e| e.to_string())?;
        let mut letter = |c: char| {
            let picture = font.order().find(c).and_then(|i| pictures.groups[0].get(i));
            let picture = picture.ok_or(format!("no '{c}' in the medium font"))?;
            let inked = |x, y| picture.get(x, y).is_some();
            let (width, height) = (picture.width, picture.height);
            let right = (0..width).rfind(|&x| (0..height).any(|y| inked(x, y)));
            let mut rows = (0..height).filter(|&y| (0..width).any(|x| inked(x, y)));
            let top = rows.next().unwrap_or(0);
            let bottom = rows.next_back().unwrap_or(top) + 1;
            let mut handles = Vec::new();
            for layer in layers(picture) {
                handles.push(sprites.add_image(gpu, &layer).map_err(|e| e.to_string())?);
            }
            Ok::<_, String>(Letter {
                layers: [handles[0], handles[1], handles[2], handles[3]],
                middle: right.unwrap_or(0).div_ceil(2) as f32,
                bottom: bottom as f32,
                height: (bottom - top) as f32,
            })
        };
        Ok(TalkMarks {
            news: letter('!')?,
            done: letter('?')?,
        })
    }

    /// Draws `mark` over the head at `head` (UI units, each `scale` screen
    /// pixels). It floats slowly with `seconds`.
    pub fn draw(
        &self,
        batch: &mut SpriteBatch,
        mark: Mark,
        head: (f32, f32),
        (seconds, scale): (f32, f32),
    ) {
        let letter = match mark {
            Mark::News => &self.news,
            Mark::Done => &self.done,
        };
        // On whole screen pixels, so the layers always meet the same way.
        let whole = |units: f32| (units * scale).round() / scale;
        let x = whole(head.0);
        let y = whole(head.1 - GAP + FLOATS * (seconds * 2.5).sin());
        // Two round spots, one over the other, for a tall glow.
        let size = letter.height * 0.7 + 2.0 * GLOW;
        for middle in [0.3, 0.7] {
            let at = [x - size / 2.0, y - letter.height * middle - size / 2.0];
            batch.puff(at, size, GLOW_COLOR);
        }
        let [left, top] = [x - letter.middle, y - letter.bottom];
        for (right, down) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
            let at = [left + right as f32, top + down as f32];
            batch.mask(letter.layers[0], at, 1.0, EDGE_COLOR);
        }
        for (layer, (_, color)) in letter.layers.iter().zip(GOLD) {
            batch.mask(*layer, [left, top], 1.0, color);
        }
    }
}

/// The layers of [`GOLD`]: the pixels of `picture` that are bright enough for
/// each (a higher index is darker).
fn layers(picture: &IndexedImage) -> [IndexedImage; 4] {
    let shades = || picture.pixels.iter().flatten().copied();
    let bright = shades().min().unwrap_or(0);
    let range = f32::from(shades().max().unwrap_or(0) - bright).max(1.0);
    GOLD.map(|(covers, _)| {
        let mut layer = picture.clone();
        for pixel in &mut layer.pixels {
            *pixel = pixel.filter(|&i| (f32::from(i - bright) / range).powf(1.4) <= covers);
        }
        layer
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brighter_layers_lie_on_the_whole_letter() {
        let picture = IndexedImage {
            width: 5,
            height: 1,
            pixels: vec![None, Some(192), Some(199), Some(203), Some(207)],
        };
        let count = |l: &IndexedImage| l.pixels.iter().flatten().count();
        let layers = layers(&picture);
        assert_eq!(layers[0], picture, "the lowest has no holes");
        assert_eq!(layers.each_ref().map(count), [4, 3, 2, 1]);
    }
}
