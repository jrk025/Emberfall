//! The quest log (Q), on the left edge of the screen. See "Quest log" in
//! `docs/mechanics/ui.md`.

use d1_assets::Assets;
use d1_core::quest::{QuestId, Quests, Status};
use d1_render::{Gpu, Shade, SpriteBatch, SpriteHandle, SpriteRenderer};

use crate::font::{Font, TextColor};
use crate::text_box::BoxArt;
use crate::{Rect, load_pictures};

/// The whole panel, and the part of it that holds the names.
const PANEL: Rect = Rect(0.0, 0.0, 320.0, 352.0);
const INSIDE: Rect = Rect(32.0, 26.0, 280.0, 300.0);
/// The middle of the names.
const CENTER: f32 = 160.5;
/// A name's height, and the most space from one to the next.
const LINE: f32 = 12.0;
const MOST_SPACING: f32 = 24.0;

/// The open quest log's lines: quests under way first, then done ones.
pub struct QuestLog {
    /// Quest, done, top of its line on the panel.
    lines: Vec<(QuestId, bool, f32)>,
}

impl QuestLog {
    /// Spreads the quests the hero knows of over the panel.
    pub fn new(quests: &Quests) -> QuestLog {
        let log = quests.log();
        let done = |status: Status| status == Status::Done;
        let under_way = log.iter().filter(|(_, s)| !done(*s)).count();
        // A wider space between the quests under way and the done ones.
        let two_groups = under_way > 0 && under_way < log.len();
        let count = log.len().max(1) as f32;
        let free = INSIDE.3 - if two_groups { LINE / 2.0 } else { 0.0 };
        let spacing = (free / count).floor().min(MOST_SPACING);
        let gap = if two_groups {
            (free - spacing * count).clamp(4.0, LINE)
        } else {
            0.0
        };
        let first = ((INSIDE.3 - spacing * count - gap) / 2.0).floor();
        let line = |(i, (id, status)): (usize, (QuestId, Status))| {
            let gap = if done(status) { gap } else { 0.0 };
            (
                id,
                done(status),
                INSIDE.1 + first + gap + spacing * i as f32,
            )
        };
        QuestLog {
            lines: log.into_iter().enumerate().map(line).collect(),
        }
    }

    /// True if `point` is on the panel.
    pub fn contains(point: (f32, f32)) -> bool {
        PANEL.contains(point)
    }

    /// How many quests are under way: the first lines, which can be chosen.
    pub fn under_way(&self) -> usize {
        self.lines.iter().filter(|line| !line.1).count()
    }

    /// The line of a quest under way at `point`.
    pub fn line_at(&self, point: (f32, f32)) -> Option<usize> {
        let on_line = |line: &(QuestId, bool, f32)| {
            !line.1 && Rect(INSIDE.0, line.2, INSIDE.2, LINE).contains(point)
        };
        self.lines.iter().position(on_line)
    }

    /// The quest on line `line`.
    pub fn quest(&self, line: usize) -> Option<QuestId> {
        self.lines.get(line).map(|line| line.0)
    }

    /// Draws the log; the line `chosen` is between two pentagrams (`ticks`
    /// is the game's clock).
    pub fn draw(
        &self,
        batch: &mut SpriteBatch,
        font: &Font,
        (panel, art): (&QuestLogArt, &BoxArt),
        chosen: usize,
        ticks: u64,
    ) {
        batch.sprite(panel.0, [PANEL.0, PANEL.1], Shade::PLAIN);
        for (i, &(id, done, y)) in self.lines.iter().enumerate() {
            let name = id.data().name.to_uppercase();
            let color = if done {
                TextColor::Gold
            } else {
                TextColor::White
            };
            let width = font.width(&name);
            let left = (CENTER - width / 2.0).floor();
            font.draw(batch, &name, [left, y + 2.0], color);
            if i == chosen && !done {
                art.draw_marker(batch, [left - 20.0, y + 2.0], ticks);
                art.draw_marker(batch, [left + width + 7.0, y + 2.0], ticks);
            }
        }
    }
}

/// The panel's picture, on the GPU.
pub struct QuestLogArt(SpriteHandle);

impl QuestLogArt {
    /// Loads the picture from the game data.
    pub fn load(
        assets: &mut Assets,
        sprites: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<QuestLogArt, String> {
        let pictures = load_pictures(assets, sprites, gpu, "data\\quest.cel", &|i| i)?;
        Ok(QuestLogArt(pictures[0]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_spread_around_the_middle() {
        let mut quests = Quests::every();
        assert_eq!(QuestLog::new(&quests).lines, []);
        quests.start(QuestId::Butcher);
        let log = QuestLog::new(&quests);
        assert_eq!(log.lines, [(QuestId::Butcher, false, 26.0 + 138.0)]);
        assert_eq!(log.line_at((160.0, 170.0)), Some(0));
        assert_eq!(log.line_at((160.0, 180.0)), None);
        assert_eq!(log.quest(0), Some(QuestId::Butcher));
    }

    #[test]
    fn all_quests_fit() {
        let mut quests = Quests::every().of_hellfire(true);
        QuestId::ALL.into_iter().for_each(|id| quests.start(id));
        let log = QuestLog::new(&quests);
        let in_game = QuestId::ALL.iter().filter(|&&id| quests.in_game(id));
        assert_eq!(log.under_way(), in_game.count());
        let bottom = log.lines.last().unwrap().2 + LINE;
        assert!(bottom <= INSIDE.1 + INSIDE.3, "{bottom}");
    }
}
