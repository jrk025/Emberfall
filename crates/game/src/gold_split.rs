//! The "how much gold?" box: a right click on a gold pile opens it, the
//! player types an amount, and Enter takes that much off the pile.

use d1_core::item::Item;
use d1_ui::{Fonts, TextColor};
use winit::keyboard::KeyCode;

use d1_render::{Shade, SpriteBatch, SpriteHandle};

/// The box's top-left corner on the inventory panel, and its size.
const BOX: ([f32; 2], (f32, f32)) = ([30.0, 43.0], (261.0, 136.0));
/// On the panel: middle of the question, its top and its line spacing.
const QUESTION: (f32, f32, f32) = (161.0, 75.0, 17.0);
/// On the panel: where the typed number starts.
const AMOUNT: (f32, f32) = (67.0, 128.0);
/// The widest question line.
const WIDTH: f32 = 200.0;

/// The open box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoldSplit {
    /// An inventory cell of the pile.
    pub cell: (i32, i32),
    /// The gold in the pile.
    have: i32,
    /// The amount typed so far.
    amount: i32,
}

/// What a key did to the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyResult {
    /// The key isn't for the box.
    Ignored,
    /// The box used the key and stays open.
    Used,
    /// Close the box and take this much gold (maybe none).
    Done(i32),
}

impl GoldSplit {
    /// A box for `pile`, which lies on `cell`.
    pub fn new(cell: (i32, i32), pile: &Item) -> GoldSplit {
        GoldSplit {
            cell,
            have: pile.value,
            amount: 0,
        }
    }

    /// A key went down. Digits that would make more than the pile has are
    /// left out.
    pub fn key(&mut self, key: KeyCode) -> KeyResult {
        use KeyCode::*;
        match key {
            Enter | NumpadEnter => return KeyResult::Done(self.amount),
            Escape => return KeyResult::Done(0),
            Backspace => self.amount /= 10,
            _ => {
                let Some(digit) = digit(key) else {
                    return KeyResult::Ignored;
                };
                let longer = self.amount * 10 + digit;
                if longer <= self.have {
                    self.amount = longer;
                }
            }
        }
        KeyResult::Used
    }

    /// Changes the amount by `by`, from nothing to the whole pile (for
    /// players without a keyboard at hand).
    pub fn change(&mut self, by: i32) {
        self.amount = (self.amount + by).clamp(0, self.have);
    }

    /// True if `point` is on the box when the inventory panel's corner is
    /// at `panel`.
    pub fn contains(panel: [f32; 2], (x, y): (f32, f32)) -> bool {
        let ([left, top], (width, height)) = BOX;
        let (x, y) = (x - panel[0] - left, y - panel[1] - top);
        (0.0..width).contains(&x) && (0.0..height).contains(&y)
    }

    /// Draws the box on the inventory panel at `panel`, with its picture
    /// `art` and `marker` after the typed number.
    pub fn build(
        &self,
        batch: &mut SpriteBatch,
        fonts: &Fonts,
        art: SpriteHandle,
        marker: SpriteHandle,
        panel: [f32; 2],
    ) {
        let at = |x: f32, y: f32| [panel[0] + x, panel[1] + y];
        batch.sprite(art, at(BOX.0[0], BOX.0[1]), Shade::PLAIN);
        let font = &fonts.small;
        let question = format!("THIS PILE HOLDS {} GOLD. TAKE HOW MUCH?", self.have);
        let (center, top, step) = QUESTION;
        for (i, line) in font.metrics().wrap(&question, WIDTH).iter().enumerate() {
            let y = top + i as f32 * step;
            font.draw_centered(batch, line, at(center, y), TextColor::Gold);
        }
        let typed = match self.amount {
            0 => String::new(),
            amount => amount.to_string(),
        };
        font.draw(batch, &typed, at(AMOUNT.0, AMOUNT.1), TextColor::White);
        let after = AMOUNT.0 + font.width(&typed) + 2.0;
        batch.sprite(marker, at(after, AMOUNT.1), Shade::PLAIN);
    }
}

/// The digit on `key`, if any.
fn digit(key: KeyCode) -> Option<i32> {
    use KeyCode::*;
    let digits = [
        [Digit0, Numpad0],
        [Digit1, Numpad1],
        [Digit2, Numpad2],
        [Digit3, Numpad3],
        [Digit4, Numpad4],
        [Digit5, Numpad5],
        [Digit6, Numpad6],
        [Digit7, Numpad7],
        [Digit8, Numpad8],
        [Digit9, Numpad9],
    ];
    let found = digits.iter().position(|keys| keys.contains(&key));
    found.map(|d| d as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyCode::*;

    #[test]
    fn typing_never_goes_above_the_pile() {
        let mut split = GoldSplit::new((0, 3), &Item::gold(150));
        assert_eq!(split.key(Digit1), KeyResult::Used);
        split.key(Numpad6); // 16
        split.key(Digit0); // 160 would be too much
        assert_eq!(split.key(Enter), KeyResult::Done(16));
        split.key(Backspace);
        split.key(Digit5);
        assert_eq!(split.key(NumpadEnter), KeyResult::Done(15));
    }

    #[test]
    fn the_amount_stays_between_nothing_and_the_pile() {
        let mut split = GoldSplit::new((0, 3), &Item::gold(150));
        split.change(-1);
        assert_eq!(split.key(Enter), KeyResult::Done(0));
        split.change(10);
        split.change(-1);
        assert_eq!(split.key(Enter), KeyResult::Done(9));
        split.change(500);
        assert_eq!(split.key(Enter), KeyResult::Done(150));
    }

    #[test]
    fn escape_takes_nothing_and_other_keys_pass_through() {
        let mut split = GoldSplit::new((0, 3), &Item::gold(150));
        split.key(Digit9);
        assert_eq!(split.key(KeyI), KeyResult::Ignored);
        assert_eq!(split.key(Escape), KeyResult::Done(0));
    }
}
