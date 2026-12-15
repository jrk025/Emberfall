//! The text box that is open: what is said scrolls through it while the
//! voice plays (see `docs/mechanics/dialogue.md`).

use std::time::Instant;

use d1_render::SpriteBatch;
use d1_ui::font::Metrics;
use d1_ui::{BoxArt, Fade, Fonts, ScrollingText, view_corner};

/// How long the box takes to appear or to go, in seconds.
const OPENING: f32 = 0.18;

/// A text box on screen.
#[derive(Debug, Clone)]
pub struct SpeechBox {
    text: ScrollingText,
    began: Instant,
    /// Length of the voice (0: none).
    voice: f32,
    /// How much of the box can be seen.
    opened: Fade,
}

impl SpeechBox {
    /// A box for `text`, spoken by a voice of `seconds` (0: not spoken).
    pub fn new(text: &str, seconds: f32, metrics: &Metrics) -> SpeechBox {
        SpeechBox {
            text: ScrollingText::new(text, seconds, metrics),
            began: Instant::now(),
            voice: seconds,
            opened: Fade::default(),
        }
    }

    fn seconds(&self) -> f32 {
        self.began.elapsed().as_secs_f32()
    }

    /// True once the voice has ended.
    pub fn voice_is_over(&self) -> bool {
        self.seconds() >= self.voice
    }

    /// True once the text has scrolled by.
    pub fn is_over(&self) -> bool {
        self.voice_is_over() && self.text.is_over(self.seconds())
    }

    /// Lets `seconds` go by: the box fades in, or away once it's not `open`
    /// any more.
    pub fn animate(&mut self, seconds: f32, open: bool) {
        self.opened.step(open, OPENING, seconds);
    }

    /// True if nothing of the box can be seen.
    pub fn is_gone(&self) -> bool {
        self.opened.shown() == 0.0
    }

    /// Draws the box.
    pub fn draw(&self, batch: &mut SpriteBatch, fonts: &Fonts, art: &BoxArt, ui_size: (f32, f32)) {
        let began = batch.len();
        let view = view_corner(ui_size);
        self.text.draw(batch, fonts, art, view, self.seconds());
        batch.fade_since(began, self.opened.shown());
    }
}
