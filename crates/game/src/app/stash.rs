//! The stash in town (our own, like DevilutionX's): items and gold that all
//! heroes of a kind share. It is read from its file when first opened and
//! written only when the hero's game is saved, so the two always agree (a
//! hero who isn't saved can't keep what they put in, or took out, either).

use d1_core::level::GridPos;
use d1_core::monster::distance;
use d1_core::object::What;
use d1_core::stash::Stash;
use d1_core::world::Area;

use super::App;
use super::windows::Pane;
use crate::item_view;

/// How far from the stash the hero may stand with it open.
const REACH: i32 = 2;

/// The stash file of heroes who are `hardcore` or not, of Diablo or
/// `hellfire`: each kind has its own, so nothing moves between them.
fn stash_file(hardcore: bool, hellfire: bool) -> &'static str {
    match (hardcore, hellfire) {
        (false, false) => "stash.ron",
        (false, true) => "stash-hellfire.ron",
        (true, false) => "stash-hardcore.ron",
        (true, true) => "stash-hardcore-hellfire.ron",
    }
}

impl App {
    fn stash_file(&self) -> &'static str {
        stash_file(self.world.player.stats.hardcore, self.hellfire())
    }

    /// Reads the stash from its file, the first time. A file that can't be
    /// read is left alone: the stash doesn't open, so it is never written
    /// over.
    fn load_stash(&mut self) -> Result<(), String> {
        if self.stash.is_some() {
            return Ok(());
        }
        let folder = self.folder()?;
        let file = self.stash_file();
        let text = folder.read(file).map_err(|e| e.to_string())?;
        let stash = match text {
            Some(text) => Stash::from_text(&text)
                .map_err(|e| format!("{}: {e}", folder.path(file).display()))?,
            None => Stash::default(),
        };
        self.stash = Some(stash);
        Ok(())
    }

    /// Writes the stash, if it was opened in this game.
    pub(super) fn save_stash(&self) -> Result<(), String> {
        let Some(stash) = &self.stash else {
            return Ok(());
        };
        let folder = self.folder()?;
        let file = self.stash_file();
        folder
            .write(file, stash.to_text()?)
            .map_err(|e| e.to_string())
    }

    /// The hero reached the stash: it opens with the inventory beside it
    /// (only alone: with others the game isn't all on this computer).
    pub(super) fn open_stash(&mut self) {
        if self.party.is_some() {
            self.notice = Some((self.world.ticks(), "THE STASH IS ONLY FOR PLAYING ALONE"));
            return;
        }
        if let Err(e) = self.load_stash() {
            log::warn!("The stash can't be opened: {e}");
            self.notice = Some((self.world.ticks(), "THE STASH CAN'T BE READ"));
            return;
        }
        self.stash_open = true;
        self.inventory_open = true;
        self.spell_book_open = false;
        // Both are on the left.
        self.panel_open = false;
        self.quest_log_open = false;
    }

    /// Where the stash stands, if this is the town.
    fn stash_square(&self) -> Option<GridPos> {
        let o = self.world.objects.iter().find(|o| o.what == What::Stash)?;
        (self.world.area == Area::Town).then_some(o.square)
    }

    /// Closes the stash when the hero walked away from it or closed the
    /// inventory, and shows the chest open while the stash is.
    pub(super) fn check_stash(&mut self) {
        let near = self
            .stash_square()
            .is_some_and(|at| distance(at, self.world.player.square()) <= REACH);
        if !near || !self.inventory_open {
            self.stash_open = false;
        }
        let open = self.stash_open;
        if let Some(chest) = self
            .world
            .objects
            .iter_mut()
            .find(|o| o.what == What::Stash)
        {
            // The chest's picture two frames on is it open.
            chest.frame = chest.data().frame + if open { 2 } else { 0 };
        }
    }

    /// A left click on the open stash at `point` (on the screen): takes up
    /// or puts down an item, or gold on the gold band.
    pub(super) fn click_stash(&mut self, point: (f32, f32)) {
        let point = self.in_window(Pane::Stash, point);
        let Some(stash) = self.stash.as_mut() else {
            return;
        };
        let before = self.held.clone();
        self.held = match self.held.take() {
            Some(item) if item_view::on_stash_gold(point) && item.is_gold() => {
                stash.put(item, (0, 0)).unwrap_or_else(Some)
            }
            None if item_view::on_stash_gold(point) => stash.take_gold(),
            Some(item) => match item_view::stash_cell(point) {
                Some(_) => {
                    let at = item_view::stash_drop_cell(&item, point);
                    stash.put(item, at).unwrap_or_else(Some)
                }
                None => Some(item),
            },
            None => item_view::stash_cell(point)
                .and_then(|cell| stash.item_at(cell))
                .map(|index| stash.take(index)),
        };
        // Picked up: its sound; put down: the sound of the one put down.
        let moved = match (&before, &self.held) {
            (_, Some(now)) if before.as_ref() != Some(now) => Some(now.clone()),
            (Some(item), None) => Some(item.clone()),
            _ => None,
        };
        if let Some(item) = moved {
            self.inventory_sound(&item);
        }
    }

    /// The stash cell under `point` (on the screen) while it is open.
    pub(super) fn stash_hover(&self, point: Option<(f32, f32)>) -> Option<(i32, i32)> {
        let point = point.filter(|_| self.stash_open && self.held.is_none())?;
        item_view::stash_cell(self.in_window(Pane::Stash, point))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_hero_has_its_own_stash() {
        let files = [
            stash_file(false, false),
            stash_file(false, true),
            stash_file(true, false),
            stash_file(true, true),
        ];
        let mut unique = files.to_vec();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), 4);
        // None looks like a saved game.
        for file in files {
            assert!(!file.ends_with(".sv") && !file.ends_with(".hsv"), "{file}");
        }
    }
}
