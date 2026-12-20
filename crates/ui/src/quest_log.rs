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

/// The room Cain's bounty takes at the bottom: a heading and one line.
const BOUNTY_ROOM: f32 = 3.0 * LINE;

/// The open quest log's lines: quests under way first, then done ones,
/// and Cain's bounty at the bottom.
pub struct QuestLog {
    /// Quest, done, top of its line on the panel.
    lines: Vec<(QuestId, bool, f32)>,
    /// What the bounty under way says, if there is one.
    bounty: Option<String>,
}

impl QuestLog {
    /// Spreads the quests the hero knows of over the panel, leaving room
    /// at the bottom for `bounty`.
    pub fn new(quests: &Quests, bounty: Option<String>) -> QuestLog {
        let room = INSIDE.3 - if bounty.is_some() { BOUNTY_ROOM } else { 0.0 };
        let log = quests.log();
        let done = |status: Status| status == Status::Done;
        let under_way = log.iter().filter(|(_, s)| !done(*s)).count();
        // A wider space between the quests under way and the done ones.
        let two_groups = under_way > 0 && under_way < log.len();
        let count = log.len().max(1) as f32;
        let free = room - if two_groups { LINE / 2.0 } else { 0.0 };
        let spacing = (free / count).floor().min(MOST_SPACING);
        let gap = if two_groups {
            (free - spacing * count).clamp(4.0, LINE)
        } else {
            0.0
        };
        let first = ((room - spacing * count - gap) / 2.0).floor();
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
            bounty,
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
        if let Some(bounty) = &self.bounty {
            let bottom = INSIDE.1 + INSIDE.3 - LINE;
            let centered = |text: &str| (CENTER - font.width(text) / 2.0).floor();
            let title = "CAIN'S BOUNTY";
            let at = [centered(title), bottom - LINE - 2.0];
            font.draw(batch, title, at, TextColor::Gold);
            font.draw(batch, bounty, [centered(bounty), bottom], TextColor::White);
        }
    }
}

/// Draws the hero stats page in the quest log's place: the panel,
/// `title` on top, and each row's name on the left and value on the right.
pub fn draw_hero_stats(
    batch: &mut SpriteBatch,
    font: &Font,
    panel: &QuestLogArt,
    title: &str,
    rows: &[(&str, String)],
) {
    batch.sprite(panel.0, [PANEL.0, PANEL.1], Shade::PLAIN);
    let left = (CENTER - font.width(title) / 2.0).floor();
    font.draw(batch, title, [left, INSIDE.1 + 4.0], TextColor::Gold);
    let spacing = ((INSIDE.3 - 2.0 * LINE) / rows.len().max(1) as f32).min(MOST_SPACING);
    for (i, (name, value)) in rows.iter().enumerate() {
        let y = (INSIDE.1 + 2.0 * LINE + spacing * i as f32).floor();
        // The same margin on both sides, inside the black of the panel.
        font.draw(batch, name, [CENTER - 128.0, y], TextColor::White);
        let right = [(CENTER + 128.0).floor(), y];
        font.draw_right(batch, value, right, TextColor::Gold);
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

    /// The panel's picture (the stash window uses its top).
    pub fn picture(&self) -> SpriteHandle {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_spread_around_the_middle() {
        let mut quests = Quests::every();
        assert_eq!(QuestLog::new(&quests, None).lines, []);
        quests.start(QuestId::Butcher);
        let log = QuestLog::new(&quests, None);
        assert_eq!(log.lines, [(QuestId::Butcher, false, 26.0 + 138.0)]);
        assert_eq!(log.line_at((160.0, 170.0)), Some(0));
        assert_eq!(log.line_at((160.0, 180.0)), None);
        assert_eq!(log.quest(0), Some(QuestId::Butcher));
    }

    #[test]
    fn all_quests_fit() {
        let mut quests = Quests::every().of_hellfire(true);
        QuestId::ALL.into_iter().for_each(|id| quests.start(id));
        let in_game = QuestId::ALL.iter().filter(|&&id| quests.in_game(id));
        let in_game = in_game.count();
        let log = QuestLog::new(&quests, None);
        assert_eq!(log.under_way(), in_game);
        let bottom = log.lines.last().unwrap().2 + LINE;
        assert!(bottom <= INSIDE.1 + INSIDE.3, "{bottom}");
        // With a bounty the quests still fit above it, a line apart.
        let log = QuestLog::new(&quests, Some("FALLEN ONE: 4 OF 13".into()));
        assert_eq!(log.under_way(), in_game);
        let bottom = log.lines.last().unwrap().2 + LINE;
        assert!(bottom <= INSIDE.1 + INSIDE.3 - BOUNTY_ROOM, "{bottom}");
        assert!(log.lines.windows(2).all(|w| w[1].2 - w[0].2 >= LINE));
    }
}
