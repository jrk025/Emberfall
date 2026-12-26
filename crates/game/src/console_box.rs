//! The console's box: it comes down over the top half of the window, with
//! what was typed and answered, what happens in the game, and what goes into
//! the log. Its letters are plain ones, drawn in the window's own pixels.

use std::collections::VecDeque;

use d1_render::plain_font::CELL;
use d1_render::{PlainFont, SpriteBatch};
use winit::keyboard::KeyCode;

use crate::system;

/// So many lines are remembered, and so many letters fit in a typed one.
const REMEMBERED: usize = 1000;
const LONGEST: usize = 120;
/// Room between the edge and the text, in pixels.
const MARGIN: f32 = 6.0;
/// Windows higher than this get twice as big letters.
const HIGH: u32 = 1440;

const BACKGROUND: [u8; 4] = [14, 15, 18, 235];
const INPUT: [u8; 4] = [30, 32, 38, 245];
const EDGE: [u8; 4] = [90, 96, 110, 255];
const GREY: [u8; 4] = [130, 134, 142, 255];
const WHITE: [u8; 4] = [235, 235, 235, 255];
/// The game's name, its version and its build number.
pub const TITLE: &str = concat!(
    "Emberfall v",
    env!("CARGO_PKG_VERSION"),
    ", build ",
    env!("EMBERFALL_BUILD")
);
const HINT: &str = "help: all commands   Up: the last one   Page Up: scroll   Esc: close";

/// What a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The player typed it.
    Typed,
    /// The answer to that.
    Answer,
    /// It couldn't be done.
    Refusal,
    /// It happened in the game.
    Event,
    /// From the log.
    Log(log::Level),
}

impl Kind {
    fn color(self) -> [u8; 4] {
        match self {
            Kind::Typed => WHITE,
            Kind::Answer => [140, 200, 255, 255],
            Kind::Event => [150, 210, 150, 255],
            Kind::Log(log::Level::Warn) => [235, 200, 90, 255],
            Kind::Refusal | Kind::Log(log::Level::Error) => [240, 110, 100, 255],
            Kind::Log(_) => GREY,
        }
    }
}

/// The console: its lines and what the player is typing.
#[derive(Debug, Default)]
pub struct ConsoleBox {
    lines: VecDeque<(Kind, String)>,
    /// What has been typed while the box is open.
    typing: Option<String>,
    /// The lines typed so far, and how many back the one shown now is.
    typed: Vec<String>,
    back: usize,
    /// How many rows the player has scrolled up.
    scrolled: usize,
}

impl ConsoleBox {
    /// Opens the box with an empty line to type in.
    pub fn open(&mut self) {
        self.typing = Some(String::new());
        (self.back, self.scrolled) = (0, 0);
    }

    /// Closes it; what was typed is gone.
    pub fn close(&mut self) {
        self.typing = None;
    }

    /// True while the player types.
    pub fn is_open(&self) -> bool {
        self.typing.is_some()
    }

    /// True while nothing stands in the line to type in.
    pub fn is_empty(&self) -> bool {
        self.typing.as_ref().is_none_or(String::is_empty)
    }

    /// Forgets all lines but those typed.
    pub fn clear(&mut self) {
        self.lines.clear();
    }

    /// Adds a line. What happened and what was logged gets the time.
    pub fn add(&mut self, kind: Kind, text: &str) {
        let time = match kind {
            Kind::Event | Kind::Log(_) => {
                let now = system::time();
                format!("{} ", now.rsplit(' ').next().unwrap_or_default())
            }
            Kind::Typed => "> ".into(),
            Kind::Answer | Kind::Refusal => String::new(),
        };
        for line in text.lines() {
            if self.lines.len() == REMEMBERED {
                self.lines.pop_front();
            }
            self.lines.push_back((kind, format!("{time}{line}")));
        }
    }

    /// The lines, oldest first.
    #[cfg(test)]
    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().map(|(_, text)| text.as_str())
    }

    /// A key went down while the box is open; `text` is what it types.
    /// Returns the line once Enter ends it.
    pub fn key(&mut self, key: KeyCode, text: Option<&str>) -> Option<String> {
        let line = self.typing.as_mut()?;
        match key {
            KeyCode::Escape => self.close(),
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let line = std::mem::take(line);
                self.open();
                if line.trim().is_empty() {
                    return None;
                }
                if self.typed.last() != Some(&line) {
                    self.typed.push(line.clone());
                }
                return Some(line);
            }
            KeyCode::Backspace => {
                line.pop();
            }
            KeyCode::ArrowUp => self.recall(self.back + 1),
            KeyCode::ArrowDown => self.recall(self.back.saturating_sub(1)),
            KeyCode::PageUp => self.scroll(3),
            KeyCode::PageDown => self.scroll(-3),
            _ => {
                let room = LONGEST.saturating_sub(line.len());
                let typed = text.unwrap_or_default().chars();
                line.extend(typed.filter(|c| (' '..='~').contains(c)).take(room));
            }
        }
        None
    }

    /// Puts the line typed `back` lines ago in the line to type in; 0 empties
    /// it.
    fn recall(&mut self, back: usize) {
        self.back = back.min(self.typed.len());
        let old = self.typed.iter().rev().nth(self.back.wrapping_sub(1));
        self.typing = Some(old.cloned().unwrap_or_default());
    }

    /// Scrolls up by `steps` (down if negative). Drawing stops it at the first
    /// line.
    pub fn scroll(&mut self, steps: i32) {
        self.scrolled = self.scrolled.saturating_add_signed(3 * steps as isize);
    }

    /// Draws the box in a window of `screen` pixels, of which `shown` has come
    /// down, from 0 to 1. `blink` tells whether the mark where the next letter
    /// goes shows now.
    pub fn draw(
        &mut self,
        batch: &mut SpriteBatch,
        font: &PlainFont,
        screen: (u32, u32),
        (shown, blink): (f32, bool),
    ) {
        let began = batch.len();
        let scale = scale(screen);
        let (letter, line) = (CELL.0 as f32 * scale, CELL.1 as f32 * scale);
        let (width, fit) = (screen.0 as f32, rows_in(screen));
        let list = line + MARGIN;
        let input = list + 2.0 * MARGIN + fit as f32 * line;
        let height = input + line + MARGIN;
        batch.rect([0.0, 0.0], [width, height], BACKGROUND);
        batch.rect([0.0, input], [width, height - input], INPUT);
        batch.rect([0.0, 0.0], [width, list], INPUT);
        font.draw(batch, TITLE, [MARGIN, MARGIN / 2.0], scale, WHITE);
        batch.rect([0.0, height], [width, 2.0], EDGE);

        let columns = (((width - 3.0 * MARGIN) / letter) as usize).max(1);
        let rows: usize = self.lines.iter().map(|(_, t)| cut(t, columns).len()).sum();
        let hidden = rows.saturating_sub(fit);
        self.scrolled = self.scrolled.min(hidden);
        // From the newest line, just above the one to type in, upwards.
        let newest = (self.lines.iter().rev())
            .flat_map(|(kind, text)| cut(text, columns).into_iter().rev().map(|t| (*kind, t)));
        for (i, (kind, text)) in newest.skip(self.scrolled).take(fit).enumerate() {
            let at = [MARGIN, input - MARGIN - (i + 1) as f32 * line];
            font.draw(batch, text, at, scale, kind.color());
        }
        if hidden > 0 {
            // Where this is in all the lines.
            let track = fit as f32 * line;
            let knob = (track * fit as f32 / rows as f32).max(12.0);
            let way = (track - knob) * (hidden - self.scrolled) as f32 / hidden as f32;
            let at = [width - 5.0, list + MARGIN + way.round()];
            batch.rect(at, [3.0, knob.round()], EDGE);
        }

        let top = input + (MARGIN / 2.0).floor();
        font.draw(batch, ">", [MARGIN, top], scale, GREY);
        let left = MARGIN + 2.0 * letter;
        let typing = self.typing.as_deref().unwrap_or_default();
        if typing.is_empty() {
            font.draw(batch, HINT, [left + letter, top], scale, GREY);
        }
        // The end of a long line is what counts. (All letters are ASCII.)
        let seen = &typing[typing.len().saturating_sub(columns.saturating_sub(4))..];
        font.draw(batch, seen, [left, top], scale, WHITE);
        if blink && self.typing.is_some() {
            let end = left + seen.len() as f32 * letter;
            batch.rect([end, top + scale], [2.0 * scale, line - 2.0 * scale], WHITE);
        }
        batch.move_since(began, [0.0, (-(height + 2.0) * (1.0 - shown)).round()]);
    }
}

/// How big a pixel of the letters is.
fn scale(screen: (u32, u32)) -> f32 {
    if screen.1 > HIGH { 2.0 } else { 1.0 }
}

/// How many rows fit between the title and the line to type in, so that the
/// box takes half the window.
fn rows_in(screen: (u32, u32)) -> usize {
    let line = CELL.1 as f32 * scale(screen);
    ((screen.1 as f32 / 2.0 - 4.0 * MARGIN - 2.0 * line) / line).max(1.0) as usize
}

/// `text` in rows of at most `columns` letters.
fn cut(text: &str, columns: usize) -> Vec<&str> {
    let mut rows = Vec::new();
    let mut rest = text;
    while let Some((end, _)) = rest.char_indices().nth(columns) {
        // At a space, if there is one not too far back.
        let end = rest[..end]
            .rfind(' ')
            .filter(|&i| i > end / 2)
            .unwrap_or(end);
        rows.push(&rest[..end]);
        rest = rest[end..].trim_start();
    }
    rows.push(rest);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_lines_come_back() {
        let mut console = ConsoleBox::default();
        assert_eq!(console.key(KeyCode::KeyA, Some("a")), None);
        assert!(!console.is_open(), "keys don't open it");
        console.open();
        for line in ["god", "heal", "heal"] {
            console.key(KeyCode::KeyA, Some(line));
            assert_eq!(console.key(KeyCode::Enter, None).as_deref(), Some(line));
        }
        assert_eq!(console.key(KeyCode::Enter, None), None, "nothing typed");
        assert!(console.is_open());
        let mut after = |key| {
            console.key(key, None);
            console.typing.clone().unwrap()
        };
        assert_eq!(after(KeyCode::ArrowUp), "heal");
        assert_eq!(after(KeyCode::ArrowUp), "god", "the same line is kept once");
        assert_eq!(after(KeyCode::ArrowUp), "god");
        assert_eq!(after(KeyCode::ArrowDown), "heal");
        assert_eq!(after(KeyCode::ArrowDown), "");
    }

    #[test]
    fn long_lines_are_cut_and_old_ones_forgotten() {
        assert_eq!(cut("one two three", 8), ["one two", "three"]);
        assert_eq!(cut("áááááá", 4), ["áááá", "áá"]);
        assert_eq!(cut("", 4), [""]);
        let mut console = ConsoleBox::default();
        for i in 0..REMEMBERED + 5 {
            console.add(Kind::Answer, &i.to_string());
        }
        assert_eq!(console.lines().count(), REMEMBERED);
        assert_eq!(console.lines().next(), Some("5"));
    }

    #[test]
    fn it_takes_half_the_window() {
        for screen in [(1280, 720), (1920, 1080), (3840, 2160)] {
            let line = CELL.1 as f32 * scale(screen);
            let height = rows_in(screen) as f32 * line + 2.0 * line + 4.0 * MARGIN;
            let half = screen.1 as f32 / 2.0;
            assert!(height <= half && height > half - 2.0 * line, "{screen:?}");
        }
    }
}
