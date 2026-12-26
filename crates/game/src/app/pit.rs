//! The pit in the game (our own): going down from the grave keeper's
//! menu, the monsters' pictures for each wave, leaving by the way out, and
//! falling there (see `docs/mechanics/pit.md`).

use d1_core::character::Character;
use d1_core::difficulty::Difficulty;
use d1_core::item::Item;
use d1_core::world::{Area, Arrival};

use super::App;

/// How long a hero who fell lies there before waking in town.
const FALL_TICKS: u64 = 3 * d1_core::time::TICKS_PER_SECOND as u64;

/// A trip into the pit.
pub(super) struct PitRun {
    /// The hero as they went down, and what they held: what they keep if
    /// they fall.
    hero: Character,
    held: Option<Item>,
    /// The game's own difficulty, back once the hero is out.
    game: Difficulty,
    /// The pit's difficulty, chosen at the grave keeper.
    chosen: Difficulty,
    /// When the hero fell, if they did.
    fell: Option<u64>,
}

/// The hero `before` the pit, given back after a fall: everything found
/// there is lost, and a quarter of the experience won there is kept.
pub(super) fn after_a_fall(before: &Character, now: &Character) -> Character {
    let mut hero = before.clone();
    let won = now.exp.saturating_sub(before.exp);
    hero.add_exp(won / 4);
    hero.life = hero.max_life;
    hero.mana = hero.max_mana;
    hero
}

impl App {
    /// The hero chose to go down on `difficulty` at the grave keeper.
    pub(super) fn enter_pit(&mut self, difficulty: Difficulty) {
        if self.party.is_some() {
            self.notice = Some((self.world.ticks(), "THE PIT IS ONLY FOR PLAYING ALONE"));
            return;
        }
        self.pit = Some(PitRun {
            hero: self.world.player.stats.clone(),
            held: self.held.clone(),
            game: self.world.quests.difficulty,
            chosen: difficulty,
            fell: None,
        });
        self.pending_area = Some((Area::Pit, Arrival::Start));
    }

    /// The difficulty the game is played on in `area`: the pit's own down
    /// there, the game's everywhere else.
    pub(super) fn difficulty_in(&self, area: Area) -> Option<Difficulty> {
        let run = self.pit.as_ref()?;
        Some(if area == Area::Pit {
            run.chosen
        } else {
            run.game
        })
    }

    /// A wave came: its monsters' pictures are loaded.
    pub(super) fn load_monsters(&mut self) {
        if let Some(g) = &mut self.graphics
            && let Err(e) = g.load_area(&mut self.assets, &self.world, self.settings.gamma)
        {
            log::warn!("the monsters' pictures: {e}");
        }
    }

    /// The hero died. In the pit a hero who isn't hardcore falls instead:
    /// true then, and the game wakes them in town a little later.
    pub(super) fn falls_in_pit(&mut self) -> bool {
        let hardcore = self.world.player.stats.hardcore;
        let ticks = self.world.ticks();
        match &mut self.pit {
            Some(run) if self.world.area == Area::Pit && !hardcore && self.party.is_none() => {
                run.fell = Some(ticks);
                true
            }
            _ => false,
        }
    }

    /// True while a fallen hero lies in the pit.
    pub(super) fn fallen_in_pit(&self) -> bool {
        self.pit.as_ref().is_some_and(|run| run.fell.is_some())
    }

    /// Every tick: a hero who fell long enough ago wakes in town, with what
    /// they had when they went down and a quarter of what they learned.
    pub(super) fn check_pit(&mut self) {
        let Some(run) = &self.pit else { return };
        let Some(fell) = run.fell else { return };
        if self.world.area != Area::Pit || self.world.ticks() < fell + FALL_TICKS {
            return;
        }
        if self.pending_area.is_some() {
            return;
        }
        self.world.player.stats = after_a_fall(&run.hero, &self.world.player.stats);
        self.held = run.held.clone();
        self.dead = false;
        self.pending_area = Some((Area::Town, Arrival::FromPit));
    }

    /// The hero is out of the pit (by its way out, or after a fall).
    pub(super) fn left_pit(&mut self) {
        let fell = self.pit.take().is_some_and(|run| run.fell.is_some());
        let said = match fell {
            true => "YOU FELL IN THE PIT",
            false => "YOU LEFT THE PIT WITH ALL YOU FOUND",
        };
        self.notice = Some((self.world.ticks(), said));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fall_keeps_a_quarter_of_the_experience_and_nothing_found() {
        let before = Character::warrior();
        let mut now = before.clone();
        now.add_exp(8000);
        now.inventory.add_gold(500);
        now.life = 0;
        let back = after_a_fall(&before, &now);
        assert_eq!(back.exp, 2000);
        assert_eq!(back.inventory.gold(), before.inventory.gold());
        assert!(back.level > before.level, "2000 experience is a level up");
        assert_eq!(back.life, back.max_life);
    }
}
