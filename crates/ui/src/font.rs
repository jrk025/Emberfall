//! The original game fonts: letter pictures, text width and drawing (see
//! `docs/mechanics/ui.md`).
//!
//! The font files have no letter order and no widths, so the order is
//! listed here ([`FontSize::order`]) and widths are measured from the
//! pictures ([`Metrics::measure`]). Text colors swap the letters' 16-shade
//! palette ramp for another one ([`TextColor`]).

use d1_assets::Assets;
use d1_formats::IndexedImage;
use d1_render::{Gpu, Shade, SpriteBatch, SpriteHandle, SpriteRenderer};

/// The three fonts of the game screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontSize {
    /// Panels, names, item descriptions, store lists.
    Small,
    /// What is said, books.
    Medium,
    /// The in-game menu and big messages.
    Big,
}

impl FontSize {
    /// The font's file.
    pub fn file(self) -> &'static str {
        match self {
            FontSize::Small => "ctrlpan\\smaltext.cel",
            FontSize::Medium => "data\\medtexts.cel",
            FontSize::Big => "data\\bigtgold.cel",
        }
    }

    /// The characters in the order of the file's pictures (`{` and `}`
    /// stand for opening and closing double quotes).
    pub fn order(self) -> &'static str {
        match self {
            FontSize::Small => {
                "ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890-=+()[]{}`':;,./?!&%#$*<>@\\^_|~"
            }
            FontSize::Medium | FontSize::Big => {
                "ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890!#%&*()-+='{};:,.?/"
            }
        }
    }

    /// Distance from one line to the next.
    pub const fn line_height(self) -> f32 {
        match self {
            FontSize::Small => 12.0,
            FontSize::Medium => 22.0,
            FontSize::Big => 45.0,
        }
    }

    /// Empty columns between two letters.
    fn gap(self) -> u32 {
        match self {
            FontSize::Small => 1,
            FontSize::Medium => 2,
            FontSize::Big => 3,
        }
    }

    /// Width of a space.
    fn space(self) -> u32 {
        match self {
            FontSize::Small => 4,
            FontSize::Medium => 8,
            FontSize::Big => 16,
        }
    }

    /// First palette index of the ramp the letters are drawn with.
    fn ramp(self) -> u8 {
        match self {
            FontSize::Small => TextColor::White.ramp(),
            FontSize::Medium | FontSize::Big => TextColor::Gold.ramp(),
        }
    }
}

/// The colors text comes in. Each is a ramp of 16 shades, bright to dark,
/// in the part of the palette that is the same in every area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextColor {
    /// Normal text.
    White,
    /// Titles, unique items.
    Gold,
    /// Magic items.
    Blue,
    /// Warnings.
    Red,
    /// Dimmed text: white, some shades darker.
    Grey,
}

impl TextColor {
    /// All colors, in the order of their discriminants.
    pub const ALL: [TextColor; 5] = [
        TextColor::White,
        TextColor::Gold,
        TextColor::Blue,
        TextColor::Red,
        TextColor::Grey,
    ];
    /// How many shades darker than white grey is.
    const DIMMED: u8 = 4;

    fn ramp(self) -> u8 {
        match self {
            TextColor::White | TextColor::Grey => 240,
            TextColor::Gold => 192,
            TextColor::Blue => 176,
            TextColor::Red => 224,
        }
    }

    /// The palette index for `index` of a font drawn with the ramp at
    /// `from`. Colors outside that ramp (a few shadow pixels) stay.
    fn apply(self, index: u8, from: u8) -> u8 {
        let Some(shade) = index.checked_sub(from).filter(|&s| s < 16) else {
            return index;
        };
        let darker = if self == TextColor::Grey {
            Self::DIMMED
        } else {
            0
        };
        // The very last white shade (255) is pure white in Diablo's
        // palettes, so darkening stops one before it.
        let shade = if darker > 0 {
            (shade + darker).min(14)
        } else {
            shade
        };
        self.ramp() + shade
    }
}

/// One character's place in the font.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Letter {
    picture: usize,
    width: u32,
}

/// Which picture each character uses and how wide text is. Needs no GPU.
#[derive(Debug, Clone)]
pub struct Metrics {
    /// Indexed by ASCII code.
    letters: Vec<Option<Letter>>,
    gap: u32,
    space: u32,
}

impl Metrics {
    /// Measures the pictures of font `size`.
    pub fn measure(size: FontSize, pictures: &[IndexedImage]) -> Metrics {
        let mut letters = vec![None; 128];
        for (picture, (c, image)) in size.order().chars().zip(pictures).enumerate() {
            letters[c as usize] = Some(Letter {
                picture,
                width: ink_width(image),
            });
        }
        Metrics {
            letters,
            gap: size.gap(),
            space: size.space(),
        }
    }

    /// The letter for `c`: lower case looks like upper case, characters
    /// the font lacks like a question mark.
    fn letter(&self, c: char) -> Option<Letter> {
        let c = match c.to_ascii_uppercase() {
            '"' | '\u{201d}' => '}',
            '\u{201c}' => '{',
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{2013}' | '\u{2014}' => '-',
            c => c,
        };
        let find = |c: char| self.letters.get(c as usize).copied().flatten();
        find(c).or_else(|| find('?'))
    }

    /// The pictures `text` is made of, each with its distance from the
    /// text's left edge; and the text's width.
    fn place(&self, text: &str) -> (Vec<(usize, u32)>, u32) {
        let mut placed = Vec::with_capacity(text.len());
        let (mut x, mut end) = (0, 0);
        for c in text.chars() {
            if c == ' ' {
                x += self.space;
                end = x;
            } else if let Some(letter) = self.letter(c) {
                placed.push((letter.picture, x));
                end = x + letter.width;
                x = end + self.gap;
            }
        }
        (placed, end)
    }

    /// The width of `text` on one line.
    pub fn width(&self, text: &str) -> f32 {
        self.place(text).1 as f32
    }

    /// Splits `text` into lines no wider than `width`, at spaces and where
    /// it has line breaks of its own.
    pub fn wrap(&self, text: &str, width: f32) -> Vec<String> {
        let lines = text.trim_end().lines();
        lines.flat_map(|line| self.wrap_line(line, width)).collect()
    }

    /// Splits one line of a text, which may be empty.
    fn wrap_line(&self, text: &str, width: f32) -> Vec<String> {
        let mut lines = Vec::new();
        let mut line = String::new();
        for word in text.split_whitespace() {
            let longer = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if line.is_empty() || self.width(&longer) <= width {
                line = longer;
            } else {
                lines.push(std::mem::replace(&mut line, word.to_string()));
            }
        }
        lines.push(line);
        lines
    }
}

/// Columns from the left edge to the last one with ink. The two darkest
/// shades are shadow and don't count (some big letters have stray shadow
/// pixels far to the right).
fn ink_width(image: &IndexedImage) -> u32 {
    let is_ink = |x, y| image.get(x, y).is_some_and(|index| index % 16 < 14);
    (0..image.width)
        .rev()
        .find(|&x| (0..image.height).any(|y| is_ink(x, y)))
        .map_or(0, |x| x + 1)
}

/// A font on the GPU, ready to draw.
pub struct Font {
    size: FontSize,
    metrics: Metrics,
    /// The letters' pictures for each [`TextColor`].
    pictures: Vec<Vec<SpriteHandle>>,
}

impl Font {
    /// Loads font `size` from the game data.
    pub fn load(
        size: FontSize,
        assets: &mut Assets,
        sprites: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<Font, String> {
        let animation = assets
            .animation(size.file(), None)
            .map_err(|e| e.to_string())?;
        let letters = &animation.groups[0];
        let mut pictures = Vec::new();
        for color in TextColor::ALL {
            let mut handles = Vec::with_capacity(letters.len());
            for letter in letters {
                let mut image = letter.clone();
                for index in image.pixels.iter_mut().flatten() {
                    *index = color.apply(*index, size.ramp());
                }
                let handle = sprites.add_image(gpu, &image).map_err(|e| e.to_string())?;
                handles.push(handle);
            }
            pictures.push(handles);
        }
        Ok(Font {
            size,
            metrics: Metrics::measure(size, letters),
            pictures,
        })
    }

    /// Letter widths and line breaking.
    pub fn metrics(&self) -> &Metrics {
        &self.metrics
    }

    /// Distance from one line to the next.
    pub fn line_height(&self) -> f32 {
        self.size.line_height()
    }

    /// The width of `text` on one line.
    pub fn width(&self, text: &str) -> f32 {
        self.metrics.width(text)
    }

    /// Adds `text` to `batch` with its top-left corner at `pos`.
    pub fn draw(&self, batch: &mut SpriteBatch, text: &str, pos: [f32; 2], color: TextColor) {
        let pictures = &self.pictures[color as usize];
        for (picture, x) in self.metrics.place(text).0 {
            batch.sprite(pictures[picture], [pos[0] + x as f32, pos[1]], Shade::PLAIN);
        }
    }

    /// Adds `text` centered on `pos[0]`, with a black outline: for text on a
    /// picture.
    pub fn draw_outlined(
        &self,
        batch: &mut SpriteBatch,
        text: &str,
        pos: [f32; 2],
        color: TextColor,
    ) {
        let left = pos[0] - (self.width(text) / 2.0).floor();
        let pictures = &self.pictures[color as usize];
        let placed = self.metrics.place(text).0;
        for (right, down) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
            for &(picture, x) in &placed {
                let at = [left + (x as i32 + right) as f32, pos[1] + down as f32];
                batch.sprite(pictures[picture], at, Shade::lit(15));
            }
        }
        self.draw(batch, text, [left, pos[1]], color);
    }

    /// Adds `text` that scrolls up or down: like [`Font::draw`], but moving
    /// smoothly, and only the part between the heights `rows` (top, bottom).
    pub fn draw_gliding(
        &self,
        batch: &mut SpriteBatch,
        text: &str,
        pos: [f32; 2],
        color: TextColor,
        rows: (f32, f32),
    ) {
        let pictures = &self.pictures[color as usize];
        for (picture, x) in self.metrics.place(text).0 {
            let at = [pos[0] + x as f32, pos[1]];
            batch.gliding(pictures[picture], at, rows, Shade::PLAIN);
        }
    }

    /// Adds `text` centered on `pos[0]`.
    pub fn draw_centered(
        &self,
        batch: &mut SpriteBatch,
        text: &str,
        pos: [f32; 2],
        color: TextColor,
    ) {
        let left = (pos[0] - self.width(text) / 2.0).round();
        self.draw(batch, text, [left, pos[1]], color);
    }

    /// Adds `text` centered on `pos[0]`, fading: `strength` goes from 0 (not
    /// there) to 1 (solid).
    pub fn draw_fading(
        &self,
        batch: &mut SpriteBatch,
        text: &str,
        pos: [f32; 2],
        color: TextColor,
        strength: f32,
    ) {
        let left = (pos[0] - self.width(text) / 2.0).round();
        let pictures = &self.pictures[color as usize];
        for (picture, x) in self.metrics.place(text).0 {
            let at = [left + x as f32, pos[1]];
            batch.fading(pictures[picture], at, strength, Shade::PLAIN);
        }
    }

    /// Adds `text` ending at `pos[0]`.
    pub fn draw_right(&self, batch: &mut SpriteBatch, text: &str, pos: [f32; 2], color: TextColor) {
        self.draw(batch, text, [pos[0] - self.width(text), pos[1]], color);
    }
}

/// All fonts of the game screen.
pub struct Fonts {
    /// See [`FontSize::Small`].
    pub small: Font,
    /// See [`FontSize::Medium`].
    pub medium: Font,
    /// See [`FontSize::Big`].
    pub big: Font,
}

impl Fonts {
    /// Loads the three fonts.
    pub fn load(
        assets: &mut Assets,
        sprites: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<Fonts, String> {
        let mut load = |size| Font::load(size, assets, sprites, gpu);
        Ok(Fonts {
            small: load(FontSize::Small)?,
            medium: load(FontSize::Medium)?,
            big: load(FontSize::Big)?,
        })
    }

    /// The font of `size`.
    pub fn of(&self, size: FontSize) -> &Font {
        match size {
            FontSize::Small => &self.small,
            FontSize::Medium => &self.medium,
            FontSize::Big => &self.big,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test font: every letter 5 columns wide in a 13-wide cell, `I` only
    /// 2, and a shadow pixel at the right edge.
    fn metrics() -> Metrics {
        let picture = |ink: u32| {
            let mut pixels = vec![None; 13];
            pixels[..ink as usize].fill(Some(243));
            pixels[12] = Some(254);
            IndexedImage {
                width: 13,
                height: 1,
                pixels,
            }
        };
        let pictures: Vec<_> = FontSize::Small
            .order()
            .chars()
            .map(|c| picture(if c == 'I' { 2 } else { 5 }))
            .collect();
        Metrics::measure(FontSize::Small, &pictures)
    }

    #[test]
    fn the_orders_name_every_picture_once() {
        for (size, count) in [
            (FontSize::Small, 67),
            (FontSize::Medium, 55),
            (FontSize::Big, 55),
        ] {
            let mut letters: Vec<char> = size.order().chars().collect();
            assert_eq!(letters.len(), count);
            letters.sort_unstable();
            letters.dedup();
            assert_eq!(letters.len(), count, "{size:?} repeats a letter");
        }
    }

    #[test]
    fn letters_are_set_side_by_side_with_a_gap() {
        let m = metrics();
        assert_eq!(m.width(""), 0.0);
        assert_eq!(m.width("A"), 5.0, "the speck of shadow doesn't count");
        assert_eq!(m.width("AI"), 8.0);
        assert_eq!(m.place("AIA").0, [(0, 0), (8, 6), (0, 9)]);
        assert_eq!(m.width("A A"), 15.0);
    }

    #[test]
    fn other_characters_use_a_lookalike_or_a_question_mark() {
        let m = metrics();
        assert_eq!(m.letter('a'), m.letter('A'));
        assert_eq!(m.letter('\u{2019}'), m.letter('\''));
        assert_eq!(m.letter('"'), m.letter('}'));
        assert_eq!(m.letter('\u{e9}'), m.letter('?'));
    }

    #[test]
    fn long_text_wraps_at_spaces() {
        let m = metrics();
        // "AAA AAA" is 17 + 1 + 4 + 17 = 39 wide.
        assert_eq!(m.wrap("AAA AAA AAA", 39.0), ["AAA AAA", "AAA"]);
        assert_eq!(m.wrap("AAA AAA AAA", 38.0), ["AAA", "AAA", "AAA"]);
        assert!(m.wrap("", 100.0).is_empty());
        // Its own line breaks and empty lines stay.
        assert_eq!(m.wrap("A\n\nA AA\n", 100.0), ["A", "", "A AA"]);
        // A word too long for a line gets a line of its own.
        assert_eq!(m.wrap("A AAAAAAAA A", 20.0), ["A", "AAAAAAAA", "A"]);
    }

    #[test]
    fn colors_keep_the_shade() {
        assert_eq!(TextColor::Gold.apply(243, 240), 195);
        assert_eq!(TextColor::Red.apply(195, 192), 227);
        assert_eq!(TextColor::White.apply(243, 240), 243);
        assert_eq!(TextColor::Grey.apply(243, 240), 247);
        assert_eq!(TextColor::Grey.apply(253, 240), 254);
        assert_eq!(TextColor::Gold.apply(161, 240), 161, "not a letter shade");
        for (i, color) in TextColor::ALL.into_iter().enumerate() {
            assert_eq!(color as usize, i);
        }
    }
}
