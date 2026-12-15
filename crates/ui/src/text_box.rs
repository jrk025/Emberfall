//! The framed, half see-through boxes: the wide one with scrolling speech,
//! and the art the stores share with it. See "Text boxes and stores" in
//! `docs/mechanics/ui.md`.

use d1_assets::Assets;
use d1_core::character::Character;
use d1_core::item::Item;
use d1_render::{Gpu, Shade, SpriteBatch, SpriteHandle, SpriteRenderer};

use crate::font::{Font, Fonts, Metrics, TextColor};
use crate::item_text::{self, quality_color, unique_powers};
use crate::load_pictures;

/// Half of the world shows through the boxes.
const SHADOW: [u8; 4] = [0, 0, 0, 128];
/// Corners of the frame's picture and of its inside in the 640×480 view.
const WIDE: ([f32; 2], [f32; 2]) = ([24.0, 25.0], [27.0, 28.0]);
const NARROW: ([f32; 2], [f32; 2]) = ([344.0, 25.0], [347.0, 28.0]);
/// Sizes of the insides.
const WIDE_INSIDE: [f32; 2] = [585.0, 297.0];
const NARROW_INSIDE: [f32; 2] = [265.0, 297.0];

/// How far the unique item box sticks out left of the inventory panel,
/// with a small gap.
pub const UNIQUE_REACH: f32 = 640.0 - NARROW.0[0] + 4.0;

/// The small box that compares items: its width, the room around its text and
/// between its parts, and how far apart its lines are.
const COMPARE_WIDTH: f32 = 200.0;
const COMPARE_MARGIN: f32 = 8.0;
const COMPARE_GAP: f32 = 6.0;
const COMPARE_LINE: f32 = 13.0;
const COMPARE_TOP: f32 = 25.0;
const COMPARE_BACK: [u8; 4] = [8, 7, 6, 215];
const COMPARE_EDGE: [u8; 4] = [104, 82, 44, 255];

/// The text scrolls through these rows of the view.
const TEXT_TOP: f32 = 49.0;
const TEXT_HEIGHT: f32 = 260.0;
/// Where its lines start, how wide they get and how far apart they are.
const TEXT_LEFT: f32 = 48.0;
const TEXT_WIDTH: f32 = 543.0;
const TEXT_LINE: f32 = 38.0;
/// Speeds in pixels per second: without a voice, and the fastest.
const SILENT_SPEED: f32 = 20.0;
const TOP_SPEED: f32 = 60.0;

/// The corner of the original's 640×480 view on a `ui_size` screen: the
/// boxes keep their places in it, centered above the control panel.
pub fn view_corner(ui_size: (f32, f32)) -> [f32; 2] {
    [
        ((ui_size.0 - 640.0) / 2.0).round().max(0.0),
        ((ui_size.1 - 480.0) / 2.0).round().max(0.0),
    ]
}

/// The boxes' art, on the GPU.
pub struct BoxArt {
    wide: SpriteHandle,
    narrow: SpriteHandle,
    /// Parts of the stores' scroll bar.
    pub(crate) bar: Vec<SpriteHandle>,
    /// The small spinning pentagram beside a chosen line.
    markers: Vec<SpriteHandle>,
}

impl BoxArt {
    /// Loads the art from the game data.
    pub fn load(
        assets: &mut Assets,
        sprites: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<BoxArt, String> {
        let mut load = |file: &str| load_pictures(assets, sprites, gpu, file, &|i| i);
        Ok(BoxArt {
            wide: load("data\\textbox.cel")?[0],
            narrow: load("data\\textbox2.cel")?[0],
            bar: load("data\\textslid.cel")?,
            markers: load("data\\pentspn2.cel")?,
        })
    }

    /// Draws the wide box, or the narrow one on the view's right half.
    pub(crate) fn draw_box(&self, batch: &mut SpriteBatch, view: [f32; 2], wide: bool) {
        let (picture, (frame, inside), size) = if wide {
            (self.wide, WIDE, WIDE_INSIDE)
        } else {
            (self.narrow, NARROW, NARROW_INSIDE)
        };
        let at = |p: [f32; 2]| [view[0] + p[0], view[1] + p[1]];
        batch.rect(at(inside), size, SHADOW);
        batch.sprite(picture, at(frame), Shade::PLAIN);
    }

    /// Draws a line across the box at `y` of the view: the frame's top
    /// edge again.
    pub(crate) fn draw_divider(&self, batch: &mut SpriteBatch, view: [f32; 2], wide: bool, y: f32) {
        let (picture, left, columns) = if wide {
            (self.wide, WIDE.0[0], 2..589)
        } else {
            (self.narrow, NARROW.0[0], 2..269)
        };
        let at = [view[0] + left, view[1] + y];
        batch.sprite_part(picture, at, columns, 0..3, Shade::PLAIN);
    }

    /// Draws a spinning pentagram (`ticks` is the game's clock).
    pub(crate) fn draw_marker(&self, batch: &mut SpriteBatch, at: [f32; 2], ticks: u64) {
        let marker = self.markers[ticks as usize % self.markers.len()];
        batch.sprite(marker, at, Shade::PLAIN);
    }

    /// Draws the box with a unique item's powers, left of the inventory
    /// panel whose corner is at `panel`. Other items have none.
    pub fn draw_unique(
        &self,
        batch: &mut SpriteBatch,
        fonts: &Fonts,
        item: &Item,
        panel: [f32; 2],
    ) {
        let powers = unique_powers(item);
        if powers.is_empty() {
            return;
        }
        // Placed left of the panel the same way a store box sits on the
        // view's right half.
        let view = [panel[0] - 640.0, panel[1]];
        self.draw_box(batch, view, false);
        self.draw_divider(batch, view, false, 98.0);
        let center = view[0] + 480.5;
        let mut line = |text: &str, y: f32, color| {
            let at = [center, view[1] + y + 2.0];
            fonts.small.draw_centered(batch, text, at, color);
        };
        line(&item.magic_name.to_uppercase(), 56.0, quality_color(item));
        let first = 56.0 + 12.0 * (12.0 - powers.len() as f32);
        for (i, power) in powers.iter().enumerate() {
            line(power, first + 24.0 * i as f32, TextColor::White);
        }
    }
}

/// Draws a small box comparing `new` with what the hero wears there now.
/// `ways` are the ways to wear it, each with the items that come off. The
/// box ends at `right` and is skipped if it would start before `left`.
pub fn draw_comparison(
    batch: &mut SpriteBatch,
    font: &Font,
    hero: &Character,
    (new, ways): (&Item, &[Vec<&Item>]),
    (left, right): (f32, f32),
) {
    let x = (right - COMPARE_WIDTH).round();
    if ways.is_empty() || x < left {
        return;
    }
    let room = COMPARE_WIDTH - 2.0 * COMPARE_MARGIN;
    let mut rows: Vec<(f32, String, TextColor)> = Vec::new();
    let mut y = COMPARE_MARGIN;
    let mut dividers = Vec::new();
    let mut add = |y: &mut f32, (text, color): (String, TextColor)| {
        for part in font.metrics().wrap(&text, room) {
            rows.push((*y, part, color));
            *y += COMPARE_LINE;
        }
    };
    for (i, old) in ways.iter().enumerate() {
        if i > 0 {
            dividers.push(y + COMPARE_GAP / 2.0);
            y += COMPARE_GAP + 2.0;
        }
        add(&mut y, ("YOU WEAR NOW".to_string(), TextColor::Grey));
        for item in old {
            for line in item_text::description(hero, item) {
                add(&mut y, line);
            }
            for power in unique_powers(item) {
                add(&mut y, (power, TextColor::White));
            }
        }
        y += COMPARE_GAP;
        add(&mut y, ("WITH THE NEW ONE".to_string(), TextColor::Grey));
        let changes = item_text::changes(new, old);
        if changes.is_empty() {
            let same = item_text::NO_CHANGE.to_string();
            add(&mut y, (same, TextColor::White));
        }
        for line in changes {
            add(&mut y, line);
        }
    }
    let size = [COMPARE_WIDTH, y + COMPARE_MARGIN];
    let edge = [size[0] + 2.0, size[1] + 2.0];
    batch.rect([x - 1.0, COMPARE_TOP - 1.0], edge, COMPARE_EDGE);
    batch.rect([x, COMPARE_TOP], size, COMPARE_BACK);
    for at in dividers {
        let at = [x + COMPARE_MARGIN, COMPARE_TOP + at];
        batch.rect(at, [room, 1.0], COMPARE_EDGE);
    }
    for (y, text, color) in rows {
        let at = [x + COMPARE_WIDTH / 2.0, COMPARE_TOP + y];
        font.draw_centered(batch, &text, at, color);
    }
}

/// A text that scrolls upward through the wide box, as fast as its voice
/// speaks.
#[derive(Debug, Clone, PartialEq)]
pub struct ScrollingText {
    lines: Vec<String>,
    /// Pixels per second.
    speed: f32,
}

impl ScrollingText {
    /// `text` in the medium font (measured by `metrics`), spoken in
    /// `seconds` (0: not spoken).
    pub fn new(text: &str, seconds: f32, metrics: &Metrics) -> ScrollingText {
        let lines = metrics.wrap(text, TEXT_WIDTH);
        let speed = if seconds > 0.0 {
            // The last two lines are still there when the voice ends.
            (TEXT_LINE * (lines.len() as f32 + 5.0) / seconds).min(TOP_SPEED)
        } else {
            SILENT_SPEED
        };
        ScrollingText { lines, speed }
    }

    /// Where the first line's top is inside the box after `seconds`.
    fn first_line(&self, seconds: f32) -> f32 {
        TEXT_HEIGHT - seconds * self.speed
    }

    /// True once everything has scrolled out of the box.
    pub fn is_over(&self, seconds: f32) -> bool {
        self.first_line(seconds) + TEXT_LINE * self.lines.len() as f32 <= 0.0
    }

    /// Draws the box and the text `seconds` after it began.
    pub fn draw(
        &self,
        batch: &mut SpriteBatch,
        fonts: &Fonts,
        art: &BoxArt,
        view: [f32; 2],
        seconds: f32,
    ) {
        art.draw_box(batch, view, true);
        let top = view[1] + TEXT_TOP;
        for (i, line) in self.lines.iter().enumerate() {
            let y = top + self.first_line(seconds) + TEXT_LINE * i as f32;
            let at = [view[0] + TEXT_LEFT, y];
            let rows = (top, top + TEXT_HEIGHT);
            fonts
                .medium
                .draw_gliding(batch, line, at, TextColor::Gold, rows);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_scrolls_with_the_voice_and_ends() {
        let text = ScrollingText {
            lines: vec!["A".into(), "B".into(), "C".into()],
            speed: TEXT_LINE * 8.0 / 20.0, // a voice of 20 seconds
        };
        assert_eq!(text.first_line(0.0), 260.0, "starts below the box");
        // When the voice ends, two lines are left.
        let end = text.first_line(20.0);
        assert!((end + 6.0 + TEXT_LINE).abs() < 0.01, "{end}");
        // It moves in every frame, however little.
        assert!(text.first_line(1.001) < text.first_line(1.0));
        assert!(!text.is_over(20.0));
        assert!(text.is_over(25.0));
    }

    #[test]
    fn the_view_is_centered_above_the_panel() {
        assert_eq!(view_corner((640.0, 480.0)), [0.0, 0.0]);
        assert_eq!(view_corner((1280.0, 720.0)), [320.0, 120.0]);
    }
}
