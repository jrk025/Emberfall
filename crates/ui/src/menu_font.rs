//! The menus' own fonts and picture strips (see `docs/mechanics/ui.md`).
//!
//! A menu font is one tall picture with a cell for each of the 256
//! characters, plus a table of letter widths. There is one picture per
//! color.

use d1_assets::Assets;
use d1_formats::IndexedImage;
use d1_render::{Gpu, Shade, SpriteBatch, SpriteHandle, SpriteRenderer};

/// The color that stands for "nothing here" in the font pictures.
const FONT_BACKGROUND: u8 = 32;
/// A letter table starts with the width of a space and the line height.
const TABLE_HEADER: usize = 2;

/// The sizes of the menu fonts, by the number in their file names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuFontSize {
    /// The hero's stats.
    Size16,
    /// Lists.
    Size24,
    /// Titles and buttons.
    Size30,
    /// The main menu.
    Size42,
}

impl MenuFontSize {
    fn number(self) -> u32 {
        match self {
            MenuFontSize::Size16 => 16,
            MenuFontSize::Size24 => 24,
            MenuFontSize::Size30 => 30,
            MenuFontSize::Size42 => 42,
        }
    }
}

/// The two colors used for menu text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuColor {
    /// What can be chosen.
    Gold,
    /// Titles and stats.
    Silver,
}

/// How wide each character is. Needs no GPU.
#[derive(Debug, Clone)]
pub struct Widths {
    space: u8,
    line_height: u8,
    letters: Vec<u8>,
}

impl Widths {
    /// Reads a font's letter table.
    pub fn parse(table: &[u8]) -> Result<Widths, String> {
        match table {
            [space, line_height, letters @ ..] if letters.len() >= 256 => Ok(Widths {
                space: *space,
                line_height: *line_height,
                letters: letters[..256].to_vec(),
            }),
            _ => Err(format!(
                "a menu font's letter table has {} bytes instead of {}",
                table.len(),
                TABLE_HEADER + 256
            )),
        }
    }

    /// The width of `c`. A character without a width counts as a space.
    fn advance(&self, c: char) -> u32 {
        let width = self.letters.get(c as usize).copied().unwrap_or(0);
        u32::from(if width == 0 { self.space } else { width })
    }

    /// The width of `text` on one line.
    pub fn width(&self, text: &str) -> f32 {
        text.chars().map(|c| self.advance(c)).sum::<u32>() as f32
    }

    /// The end of `text` that is at most `room` wide.
    pub fn last_part<'a>(&self, text: &'a str, room: f32) -> &'a str {
        let mut rest = text;
        while self.width(rest) > room {
            let mut chars = rest.chars();
            chars.next();
            rest = chars.as_str();
        }
        rest
    }
}

/// A menu font in one color, on the GPU.
pub struct MenuFont {
    widths: Widths,
    letters: Vec<SpriteHandle>,
}

impl MenuFont {
    /// Loads the font of `size` in `color`.
    pub fn load(
        size: MenuFontSize,
        color: MenuColor,
        assets: &mut Assets,
        sprites: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<MenuFont, String> {
        let number = size.number();
        let table = assets
            .read(&format!("ui_art\\font{number}.bin"))
            .map_err(|e| e.to_string())?;
        let widths = Widths::parse(&table)?;
        let letter = match color {
            MenuColor::Gold => 'g',
            MenuColor::Silver => 's',
        };
        let letters = load_strip(
            assets,
            sprites,
            gpu,
            &format!("ui_art\\font{number}{letter}.pcx"),
            u32::from(widths.line_height),
            Some(FONT_BACKGROUND),
        )?;
        Ok(MenuFont { widths, letters })
    }

    /// Letter widths.
    pub fn widths(&self) -> &Widths {
        &self.widths
    }

    /// Adds `text` to `batch` with its top-left corner at `pos`.
    pub fn draw(&self, batch: &mut SpriteBatch, text: &str, pos: [f32; 2]) {
        let mut x = pos[0];
        for c in text.chars() {
            if let Some(&picture) = self.letters.get(c as usize) {
                batch.sprite(picture, [x, pos[1]], Shade::PLAIN);
            }
            x += self.widths.advance(c) as f32;
        }
    }

    /// Adds only what of `text` lies in the rows between `rows.0` and
    /// `rows.1`.
    pub fn draw_between(
        &self,
        batch: &mut SpriteBatch,
        text: &str,
        pos: [f32; 2],
        rows: (f32, f32),
    ) {
        let shown = (rows.0 - pos[1]).max(0.0) as u32..(rows.1 - pos[1]).max(0.0) as u32;
        let mut x = pos[0];
        for c in text.chars() {
            if let Some(&picture) = self.letters.get(c as usize) {
                let columns = 0..picture.size().0;
                batch.sprite_part(picture, [x, pos[1]], columns, shown.clone(), Shade::PLAIN);
            }
            x += self.widths.advance(c) as f32;
        }
    }

    /// Adds `text` centered on `pos[0]`.
    pub fn draw_centered(&self, batch: &mut SpriteBatch, text: &str, pos: [f32; 2]) {
        let left = (pos[0] - self.widths.width(text) / 2.0).round();
        self.draw(batch, text, [left, pos[1]]);
    }

    /// Adds `text` ending at `pos[0]`.
    pub fn draw_right(&self, batch: &mut SpriteBatch, text: &str, pos: [f32; 2]) {
        self.draw(batch, text, [pos[0] - self.widths.width(text), pos[1]]);
    }
}

/// Cuts `image` into pictures `height` rows tall, from top to bottom, with
/// the color `see_through` left out.
pub(crate) fn cut_strip(
    image: &IndexedImage,
    height: u32,
    see_through: Option<u8>,
) -> Vec<IndexedImage> {
    let cell = (image.width * height.max(1)) as usize;
    let pictures = image.pixels.chunks_exact(cell).map(|pixels| IndexedImage {
        width: image.width,
        height: height.max(1),
        pixels: pixels
            .iter()
            .map(|&index| index.filter(|_| index != see_through))
            .collect(),
    });
    pictures.collect()
}

/// The left `width` columns of `image` (all if it has fewer).
pub(crate) fn left_part(image: &IndexedImage, width: u32) -> IndexedImage {
    let width = width.min(image.width);
    let row = image.width.max(1) as usize;
    IndexedImage {
        width,
        height: image.height,
        pixels: image
            .pixels
            .chunks(row)
            .flat_map(|line| line.iter().take(width as usize).copied())
            .collect(),
    }
}

/// Puts the pictures of the strip in the PCX file `file` on the GPU.
pub(crate) fn load_strip(
    assets: &mut Assets,
    sprites: &mut SpriteRenderer,
    gpu: &Gpu,
    file: &str,
    height: u32,
    see_through: Option<u8>,
) -> Result<Vec<SpriteHandle>, String> {
    let pcx = assets.pcx(file).map_err(|e| e.to_string())?;
    cut_strip(&pcx.image, height, see_through)
        .iter()
        .map(|picture| sprites.add_image(gpu, picture).map_err(|e| e.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widths() -> Widths {
        let mut table = vec![10; TABLE_HEADER + 256];
        table[0] = 4;
        table[1] = 16;
        table[TABLE_HEADER + usize::from(b' ')] = 0;
        table[TABLE_HEADER + usize::from(b'I')] = 3;
        Widths::parse(&table).unwrap()
    }

    #[test]
    fn letters_move_on_by_the_table() {
        let w = widths();
        assert_eq!(w.width(""), 0.0);
        assert_eq!(w.width("AI"), 13.0);
        assert_eq!(w.width("A I"), 17.0, "a space uses the table's first byte");
        assert_eq!(w.width("\u{2014}"), 4.0, "not in the font");
        assert!(Widths::parse(&[1, 2, 3]).is_err());
    }

    #[test]
    fn too_long_a_text_keeps_its_end() {
        let w = widths();
        assert_eq!(w.last_part("ABC", 30.0), "ABC");
        assert_eq!(w.last_part("ABC", 29.0), "BC");
        assert_eq!(w.last_part("ABC", 5.0), "");
    }

    #[test]
    fn a_strip_is_cut_from_top_to_bottom() {
        let image = IndexedImage {
            width: 2,
            height: 4,
            pixels: [1, 2, 9, 4, 5, 9, 7, 8].map(Some).to_vec(),
        };
        let cells = cut_strip(&image, 2, Some(9));
        assert_eq!(cells.len(), 2);
        assert_eq!(cells[0].pixels, [Some(1), Some(2), None, Some(4)]);
        assert_eq!(cells[1].pixels, [Some(5), None, Some(7), Some(8)]);
    }
}
