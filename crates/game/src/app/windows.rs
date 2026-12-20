//! With MOVE WINDOWS on (GAME tab, off at first) the four windows
//! (character, quest log, inventory, spell book) can be moved: each has a
//! slim handle above it to drag it by.
//! The windows' own code still works in their original places; a point is
//! moved back by the window's offset before they see it.

use d1_render::SpriteBatch;
use d1_ui::{Fonts, TextColor};

use super::App;
use crate::hud_motion::whole_pixels;
use crate::settings::UiFrame;

/// A window that opens at a side of the screen (a pane, not to mix it up
/// with the game's own window).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pane {
    Character,
    Quests,
    Inventory,
    Book,
    Stash,
}

impl Pane {
    pub(super) const ALL: [Pane; 5] = [
        Pane::Character,
        Pane::Quests,
        Pane::Inventory,
        Pane::Book,
        Pane::Stash,
    ];

    /// Its side of the screen: -1 left, 1 right.
    pub(super) fn side(self) -> f32 {
        match self {
            Pane::Character | Pane::Quests | Pane::Stash => -1.0,
            Pane::Inventory | Pane::Book => 1.0,
        }
    }

    pub(super) fn title(self) -> &'static str {
        match self {
            Pane::Character => "CHARACTER",
            Pane::Quests => "QUEST LOG",
            Pane::Inventory => "INVENTORY",
            Pane::Book => "SPELL BOOK",
            Pane::Stash => "STASH",
        }
    }
}

/// All four windows are this big.
const SIZE: (f32, f32) = (320.0, 352.0);
/// The handle's height, above the window.
const HANDLE: f32 = 16.0;
/// Where a window starts when windows can be moved, from its original
/// place: a little in from its edge, with room for its handle.
const START: [f32; 2] = [8.0, HANDLE + 8.0];
/// The handle's colors: its back, its gold edges, and its light while the
/// mouse is on it.
const BACK: [u8; 4] = [10, 8, 6, 215];
const GOLD: [u8; 4] = [150, 120, 62, 255];
const LIT: [u8; 4] = [255, 224, 150, 28];

/// The window's original left edge on a screen `width` wide.
fn home_x(window: Pane, width: f32) -> f32 {
    if window.side() < 0.0 {
        0.0
    } else {
        width - SIZE.0
    }
}

/// How far `window` is from its original place when it was dragged to
/// `moved` (or not yet), kept on a `ui_size` screen and above the HUD,
/// whose top is `hud_top`.
fn offset(window: Pane, moved: Option<[f32; 2]>, ui_size: (f32, f32), hud_top: f32) -> [f32; 2] {
    let home = home_x(window, ui_size.0);
    let [dx, dy] = moved.unwrap_or([-window.side() * START[0], START[1]]);
    let x = (home + dx).clamp(0.0, (ui_size.0 - SIZE.0).max(0.0));
    let y = dy.clamp(HANDLE, (hud_top - SIZE.1).max(HANDLE));
    [(x - home).round(), y.round()]
}

impl App {
    fn window_open(&self, window: Pane) -> bool {
        match window {
            Pane::Character => self.panel_open,
            Pane::Quests => self.quest_log_open,
            Pane::Inventory => self.inventory_open,
            Pane::Book => self.spell_book_open,
            Pane::Stash => self.stash_open,
        }
    }

    /// The UI frame and the control panel's top, if the windows can be
    /// moved: the setting is on and there is room above the panel for a
    /// window and its handle (not in the 4:3 view).
    fn room(&self) -> Option<(UiFrame, f32)> {
        if !self.play.move_windows {
            return None;
        }
        let frame = self.ui_frame()?;
        let top = self.control_panel()?.top();
        (top - SIZE.1 >= HANDLE).then_some((frame, top))
    }

    /// True if the windows can be moved now.
    pub(super) fn windows_move(&self) -> bool {
        self.room().is_some()
    }

    /// How far `window` is from its original place: nowhere unless windows
    /// can be moved. While it is dragged it follows the mouse.
    pub(super) fn window_offset(&self, window: Pane) -> [f32; 2] {
        let Some((frame, top)) = self.room() else {
            return [0.0, 0.0];
        };
        let stored = self
            .play
            .window_moves
            .get(window as usize)
            .copied()
            .flatten();
        let moved = match (self.dragging, self.ui_cursor()) {
            (Some((dragged, grip)), Some(p)) if dragged == window => {
                Some([p.0 - grip.0 - home_x(window, frame.size.0), p.1 - grip.1])
            }
            _ => stored,
        };
        // On whole pixels, so the window's parts don't round apart.
        offset(window, moved, frame.size, top).map(|units| whole_pixels(units, frame.scale()))
    }

    /// `point` as `window`'s own code sees it: as if the window were in its
    /// original place.
    pub(super) fn in_window(&self, window: Pane, point: (f32, f32)) -> (f32, f32) {
        let [dx, dy] = self.window_offset(window);
        (point.0 - dx, point.1 - dy)
    }

    /// The handle of `window` on the screen: corner and size.
    fn handle_rect(&self, window: Pane) -> Option<([f32; 2], [f32; 2])> {
        let frame = self.ui_frame()?;
        let [dx, dy] = self.window_offset(window);
        let corner = [home_x(window, frame.size.0) + dx, dy - HANDLE];
        Some((corner, [SIZE.0, HANDLE]))
    }

    /// The open window whose handle is under `point` (only while windows
    /// can be moved).
    pub(super) fn handle_at(&self, point: (f32, f32)) -> Option<Pane> {
        self.room()?;
        Pane::ALL.into_iter().find(|&window| {
            self.window_open(window)
                && self.handle_rect(window).is_some_and(|([x, y], [w, h])| {
                    (x..x + w).contains(&point.0) && (y..y + h).contains(&point.1)
                })
        })
    }

    /// Moves a window by its handle. A click on a handle takes hold of the
    /// window; letting go puts it down and keeps its place in the settings.
    /// Returns true while the mouse is busy with it.
    pub(super) fn drag_window(
        &mut self,
        point: Option<(f32, f32)>,
        clicked: bool,
        held: bool,
    ) -> bool {
        if let Some((window, _)) = self.dragging {
            if !held {
                let place = self.window_offset(window);
                self.dragging = None;
                let moves = &mut self.play.window_moves;
                if moves.len() <= window as usize {
                    moves.resize(window as usize + 1, None);
                }
                moves[window as usize] = Some(place);
                self.save_settings();
            }
            return true;
        }
        let Some(point) = point.filter(|_| clicked && self.held.is_none()) else {
            return false;
        };
        let Some(window) = self.handle_at(point) else {
            return false;
        };
        let Some(([x, y], _)) = self.handle_rect(window) else {
            return false;
        };
        // Where on the window it was taken, from its top-left corner.
        self.dragging = Some((window, (point.0 - x, point.1 - y - HANDLE)));
        self.wait_release = true;
        true
    }

    /// True if the handle of `window` is lit: the mouse is on it or holds it.
    pub(super) fn handle_lit(&self, window: Pane) -> bool {
        let pointed = self.ui_cursor().and_then(|p| self.handle_at(p)) == Some(window);
        pointed || self.dragging.is_some_and(|(dragged, _)| dragged == window)
    }
}

/// Draws the handle above `window` in its original place on a screen
/// `width` wide (it is moved with the window), with `title` on it, `lit` if
/// the mouse is on it.
pub(super) fn draw_handle(
    batch: &mut SpriteBatch,
    fonts: &Fonts,
    (window, title): (Pane, &str),
    width: f32,
    lit: bool,
) {
    let [x, y] = [home_x(window, width), -HANDLE];
    let [w, h] = [SIZE.0, HANDLE];
    batch.rect([x, y], [w, h], BACK);
    for (pos, size) in [
        ([x, y], [w, 1.0]),
        ([x, y], [1.0, h]),
        ([x + w - 1.0, y], [1.0, h]),
    ] {
        batch.rect(pos, size, GOLD);
    }
    if lit {
        batch.rect([x, y], [w, h], LIT);
    }
    let middle = [x + w / 2.0, y + 2.0];
    fonts
        .small
        .draw_centered(batch, title, middle, TextColor::Gold);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_start_inside_and_stay_on_the_screen() {
        let size = (1280.0, 720.0);
        let hud_top = 620.0;
        // They start a little in from their edge, below their handle.
        assert_eq!(offset(Pane::Character, None, size, hud_top), [8.0, 24.0]);
        assert_eq!(offset(Pane::Book, None, size, hud_top), [-8.0, 24.0]);
        // Dragged too far, they stop at the screen's edges and the HUD.
        let far = Some([5000.0, 5000.0]);
        assert_eq!(offset(Pane::Quests, far, size, hud_top), [960.0, 268.0]);
        let back = Some([-5000.0, -5000.0]);
        assert_eq!(
            offset(Pane::Inventory, back, size, hud_top),
            [-960.0, HANDLE]
        );
        // In between they go where they were put, on whole units.
        let there = Some([100.4, 200.6]);
        assert_eq!(
            offset(Pane::Character, there, size, hud_top),
            [100.0, 201.0]
        );
    }
}
