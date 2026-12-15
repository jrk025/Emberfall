//! The chat: messages from players and game characters, and who joined or
//! left. New lines show above the control panel for a while, then fade.
//! Enter opens the full history with a line to type in.

use std::time::{Duration, Instant};

use d1_net::LONGEST_SAYING;
use d1_render::SpriteBatch;
use d1_ui::control_panel::PANEL_SIZE;
use d1_ui::{Font, TextColor};
use winit::keyboard::KeyCode;

/// How long a line shows while the box is closed, and how long it fades.
const LINE_TIME: f32 = 10.0;
const FADING: f32 = 1.5;
/// So many lines are remembered.
const REMEMBERED: usize = 200;
/// The box: its distance from the left edge, its width, and how far above the
/// control panel it ends (the level-up button has its place there).
const LEFT: f32 = 10.0;
const WIDTH: f32 = 380.0;
const ABOVE_PANEL: f32 = 60.0;
/// The panels on the right stay free: they are so wide.
const RIGHT_PANELS: f32 = 320.0;
/// The height of a line, the lines in the box, and those shown while it is
/// closed.
const LINE: f32 = 14.0;
const LINES: usize = 10;
const LINES_CLOSED: usize = 6;
/// Room between the edge and the text, and the height of the typing line.
const MARGIN: f32 = 6.0;
const TYPING: f32 = 20.0;

const BACKGROUND: [u8; 4] = [12, 10, 8, 200];
const INPUT: [u8; 4] = [34, 27, 21, 230];
const EDGE: [u8; 4] = [104, 82, 44, 255];
const KNOB: [u8; 4] = [196, 160, 92, 255];
const SHADOW: [u8; 4] = [0, 0, 0, 110];

/// Something that was said or happened.
#[derive(Debug, Clone)]
struct Line {
    at: Instant,
    /// Who said it; `None` for news.
    who: Option<String>,
    text: String,
    /// It shows for a while when it is new. What was already read in a text box
    /// doesn't: it is only kept.
    shows: bool,
}

/// Everything said, and what the player is typing.
#[derive(Debug, Default)]
pub struct Chat {
    lines: Vec<Line>,
    /// What has been typed while the box is open.
    typing: Option<String>,
    /// How many rows the player has scrolled up.
    scrolled: usize,
}

impl Chat {
    /// Opens the box to type in.
    pub fn open(&mut self) {
        self.typing = Some(String::new());
        self.scrolled = 0;
    }

    /// Closes it; what was typed is gone.
    pub fn close(&mut self) {
        self.typing = None;
    }

    /// True while the player types.
    pub fn is_open(&self) -> bool {
        self.typing.is_some()
    }

    /// `who` said `text`, or without them: it happened.
    pub fn add(&mut self, who: Option<String>, text: String) {
        self.remember(who, text, true);
    }

    /// Somebody of the game, called `name`, says `text`.
    pub fn speak(&mut self, name: &str, text: &str) {
        self.remember(Some(says(name)), one_line(text), true);
    }

    /// The same for what is shown in a text box now: kept to read it again,
    /// unless it is here already.
    pub fn keep(&mut self, name: &str, text: &str) {
        let (who, text) = (Some(says(name)), one_line(text));
        if !self.lines.iter().any(|l| l.who == who && l.text == text) {
            self.remember(who, text, false);
        }
    }

    fn remember(&mut self, who: Option<String>, text: String, shows: bool) {
        if self.lines.len() == REMEMBERED {
            self.lines.remove(0);
        }
        let at = Instant::now();
        self.lines.push(Line {
            at,
            who,
            text,
            shows,
        });
    }

    /// True if one of the lines is `text`, said by `who`.
    #[cfg(test)]
    pub fn has(&self, who: Option<&str>, text: &str) -> bool {
        let mut lines = self.lines.iter();
        lines.any(|l| l.who.as_deref() == who && l.text == text)
    }

    /// A key went down while the box is open; `text` is what it types.
    /// Returns what the player wants to say once they are done.
    pub fn key(&mut self, key: KeyCode, text: Option<&str>) -> Option<String> {
        let line = self.typing.as_mut()?;
        match key {
            KeyCode::Escape => self.close(),
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let line = self.typing.take();
                return line.filter(|line| !line.trim().is_empty());
            }
            KeyCode::Backspace => {
                line.pop();
            }
            KeyCode::PageUp | KeyCode::ArrowUp => self.scroll(1),
            KeyCode::PageDown | KeyCode::ArrowDown => self.scroll(-1),
            _ => {
                let room = LONGEST_SAYING - line.len();
                let typed = text.unwrap_or_default().chars().filter_map(plain);
                line.extend(typed.take(room));
            }
        }
        None
    }

    /// Scrolls up by `steps` (down if negative). Drawing stops it at the first
    /// line.
    pub fn scroll(&mut self, steps: i32) {
        let by = 3 * steps as isize;
        self.scrolled = self.scrolled.saturating_add_signed(by).min(4 * REMEMBERED);
    }

    /// True if `point` is on the open box.
    pub fn contains(&self, (x, y): (f32, f32), ui_size: (f32, f32)) -> bool {
        let ([left, top], [w, h]) = place(ui_size);
        self.is_open() && (left..left + w).contains(&x) && (top..top + h).contains(&y)
    }

    /// Draws the lines that are still fresh, for as long as the box is
    /// closed.
    pub fn draw_fresh(&self, batch: &mut SpriteBatch, font: &Font, ui_size: (f32, f32)) {
        let bottom = ui_size.1 - PANEL_SIZE.1 - ABOVE_PANEL;
        let width = WIDTH.min(ui_size.0 - RIGHT_PANELS - 2.0 * LEFT);
        let mut rows = 0;
        for line in self.lines.iter().rev().filter(|line| line.shows) {
            let strength = strength(line.at.elapsed());
            if strength == 0.0 || rows >= LINES_CLOSED {
                break;
            }
            for (who, text) in wrapped(font, line, width).into_iter().rev() {
                rows += 1;
                let at = [LEFT, bottom - rows as f32 * LINE];
                let began = batch.len();
                let width = font.width(&format!("{who}{text}"));
                batch.rect([at[0] - 4.0, at[1] - 1.0], [width + 8.0, LINE], SHADOW);
                draw_row(batch, font, (&who, &text), line, at);
                batch.fade_since(began, strength);
            }
        }
    }

    /// Draws the open box, of which `shown` is there, from 0 to 1. `blink`
    /// tells whether the mark where the next letter goes shows now.
    pub fn draw_box(
        &mut self,
        batch: &mut SpriteBatch,
        font: &Font,
        ui_size: (f32, f32),
        (shown, blink): (f32, bool),
    ) {
        // Once it's closed, it fades away without a line to type in.
        let typing = self.typing.as_deref().unwrap_or_default();
        let began = batch.len();
        let ([left, top], [w, h]) = place(ui_size);
        batch.rect([left - 1.0, top - 1.0], [w + 2.0, h + 2.0], EDGE);
        batch.rect([left, top], [w, h], BACKGROUND);

        let room = w - 2.0 * MARGIN - 6.0;
        let rows: Vec<_> = self
            .lines
            .iter()
            .flat_map(|line| {
                wrapped(font, line, room)
                    .into_iter()
                    .map(move |r| (line, r))
            })
            .collect();
        let hidden = rows.len().saturating_sub(LINES);
        self.scrolled = self.scrolled.min(hidden);
        let first = hidden - self.scrolled;
        for (i, (line, (who, text))) in rows.iter().skip(first).take(LINES).enumerate() {
            let at = [left + MARGIN, top + MARGIN + i as f32 * LINE];
            draw_row(batch, font, (who, text), line, at);
        }
        if hidden > 0 {
            // Where this is in all that was said.
            let track = LINES as f32 * LINE;
            let knob = (track * LINES as f32 / rows.len() as f32).max(12.0);
            let way = (track - knob) * first as f32 / hidden as f32;
            let at = [left + w - 6.0, top + MARGIN + way.round()];
            batch.rect(at, [3.0, knob.round()], KNOB);
        }

        let line_top = top + h - TYPING;
        batch.rect([left, line_top], [w, TYPING], INPUT);
        let (text_left, text_top) = (left + MARGIN, line_top + 5.0);
        if self.typing.as_ref().is_some_and(String::is_empty) {
            let hint = "ENTER: SEND   ESC: CLOSE   ARROWS: SCROLL";
            font.draw(batch, hint, [text_left + 6.0, text_top], TextColor::Grey);
        }
        // The end of a long line is what counts.
        let cut = typing.char_indices().map(|(i, _)| i);
        let from = cut
            .chain([typing.len()])
            .find(|&i| font.width(&typing[i..]) <= room - 8.0);
        let seen = &typing[from.unwrap_or(typing.len())..];
        font.draw(batch, seen, [text_left, text_top], TextColor::White);
        if blink && self.typing.is_some() {
            let end = text_left + font.width(seen) + 1.0;
            batch.rect([end, text_top - 1.0], [1.0, 12.0], KNOB);
        }
        batch.fade_since(began, shown);
    }
}

/// How a line of somebody in the game begins.
fn says(name: &str) -> String {
    format!("{name} says")
}

/// `text` without the breaks it has in a text box.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The corner and the size of the open box.
fn place(ui_size: (f32, f32)) -> ([f32; 2], [f32; 2]) {
    let height = LINES as f32 * LINE + 2.0 * MARGIN + TYPING;
    let bottom = (ui_size.1 - PANEL_SIZE.1 - ABOVE_PANEL).round();
    let width = WIDTH.min(ui_size.0 - RIGHT_PANELS - 2.0 * LEFT);
    ([LEFT, bottom - height], [width, height])
}

/// How strong a line still is after `age`.
fn strength(age: Duration) -> f32 {
    ((LINE_TIME - age.as_secs_f32()) / FADING).clamp(0.0, 1.0)
}

/// `line` in rows no wider than `width`: each has the name to begin with
/// (mostly none) and the text.
fn wrapped(font: &Font, line: &Line, width: f32) -> Vec<(String, String)> {
    let name = line.who.as_ref().map(|who| format!("{who}: "));
    let name = name.unwrap_or_default();
    let whole = format!("{name}{}", line.text);
    let rows = font.metrics().wrap(&whole, width);
    let cut = |(i, row): (usize, String)| match row.strip_prefix(name.trim_end()) {
        Some(rest) if i == 0 && !name.is_empty() => (name.clone(), rest.trim_start().to_string()),
        _ => (String::new(), row),
    };
    rows.into_iter().enumerate().map(cut).collect()
}

/// Draws a row of `line` at `at`: names in gold, news in blue.
fn draw_row(
    batch: &mut SpriteBatch,
    font: &Font,
    (who, text): (&str, &str),
    line: &Line,
    at: [f32; 2],
) {
    font.draw(batch, who, at, TextColor::Gold);
    let color = match line.who {
        Some(_) => TextColor::White,
        None => TextColor::Blue,
    };
    font.draw(batch, text, [at[0] + font.width(who), at[1]], color);
}

/// `c` as the fonts have it: letters with marks lose them. `None` for what
/// can't be shown.
fn plain(c: char) -> Option<char> {
    let letter = match c.to_lowercase().next()? {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ő' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'ű' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        'ß' => 's',
        _ => return (c.is_ascii_graphic() || c == ' ').then_some(c),
    };
    Some(if c.is_uppercase() {
        letter.to_ascii_uppercase()
    } else {
        letter
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_lose_their_marks() {
        let text: String = "Árvíztűrő!€".chars().filter_map(plain).collect();
        assert_eq!(text, "Arvizturo!");
    }

    #[test]
    fn a_line_is_typed_and_sent() {
        let mut chat = Chat::default();
        assert_eq!(chat.key(KeyCode::KeyA, Some("a")), None);
        assert!(!chat.is_open(), "keys don't open it");
        chat.open();
        for letter in ["h", "é", "x"] {
            assert_eq!(chat.key(KeyCode::KeyH, Some(letter)), None);
        }
        chat.key(KeyCode::Backspace, None);
        assert_eq!(chat.key(KeyCode::Enter, Some("\r")), Some("he".into()));
        assert!(!chat.is_open());
        // Nothing typed says nothing, and Esc forgets it.
        chat.open();
        assert_eq!(chat.key(KeyCode::Enter, None), None);
        assert!(!chat.is_open());
        chat.open();
        chat.key(KeyCode::KeyH, Some("h"));
        assert_eq!(chat.key(KeyCode::Escape, None), None);
        assert!(!chat.is_open());
        // There is an end to it.
        chat.open();
        chat.key(KeyCode::KeyH, Some(&"h".repeat(500)));
        let said = chat.key(KeyCode::Enter, None).unwrap();
        assert_eq!(said.len(), LONGEST_SAYING);
    }

    #[test]
    fn what_people_say_has_their_name_before_it() {
        let mut chat = Chat::default();
        chat.speak("Burek", "Rest in peace,\nmy friend.");
        assert!(chat.has(Some("Burek says"), "Rest in peace, my friend."));
        assert!(chat.lines[0].shows);
        for _ in 0..2 {
            chat.keep("Cain", "A long story.");
        }
        assert_eq!(chat.lines.len(), 2, "kept once");
        assert!(!chat.lines[1].shows, "it has been read in its box");
    }

    #[test]
    fn old_lines_fade_and_are_forgotten() {
        assert_eq!(strength(Duration::from_secs(2)), 1.0);
        let fading = strength(Duration::from_secs(9));
        assert!(fading > 0.0 && fading < 1.0);
        assert_eq!(strength(Duration::from_secs(11)), 0.0);
        let mut chat = Chat::default();
        for i in 0..REMEMBERED + 5 {
            chat.add(None, i.to_string());
        }
        assert_eq!(chat.lines.len(), REMEMBERED);
        assert!(chat.has(None, "5") && !chat.has(None, "4"));
        chat.scroll(2);
        chat.scroll(-9);
        assert_eq!(chat.scrolled, 0);
    }
}
