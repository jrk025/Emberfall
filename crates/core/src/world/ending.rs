//! Diablo's death and the end of the game (see "Diablo" in
//! `docs/mechanics/quest-levels.md`).

use super::{World, WorldEvent};
use crate::level::GridPos;
use crate::missile::Owner;
use crate::monster::{Mode, MonsterId};
use crate::quest::QuestId;

/// Ticks from Diablo's death to the victory (seven seconds).
pub const ENDING_TICKS: u32 = 140;

/// The sound of Diablo dying.
const DIABLO_DIES: &str = "sfx\\monsters\\diablod.wav";

/// The end playing out after Diablo's death.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Ending {
    /// Ticks since Diablo died.
    pub ticks: u32,
    /// The square the view is centred on: it slides from the hero to
    /// Diablo, one square per tick.
    pub view: GridPos,
    /// Where Diablo fell.
    pub diablo: GridPos,
}

impl World {
    /// Diablo (monster `id`) is dead: his quest is done, every other
    /// monster on the level falls at once (no experience, no loot), and
    /// the hero can no longer act while the view slides over to him.
    pub(super) fn diablo_dies(&mut self, id: MonsterId) {
        let Some(&diablo) = self.monsters.get(id) else {
            return;
        };
        self.quests.finish(QuestId::Diablo);
        let others: Vec<MonsterId> = self
            .monsters
            .iter()
            .filter(|&(other, m)| other != id && m.mode != Mode::Dying)
            .map(|(other, _)| other)
            .collect();
        for other in others {
            let Some(m) = self.monsters.get_mut(other) else {
                continue;
            };
            let before = m.squares();
            if let Mode::Walk { from, .. } = m.mode {
                m.square = from;
            }
            m.life = 0;
            m.hidden = false;
            m.set_mode(Mode::Dying);
            m.snap();
            let at = m.square;
            self.map.move_monster(other, &before, &[at]);
        }
        // Nothing can hurt the hero any more.
        self.missiles
            .retain(|m| !matches!(m.owner, Owner::Monster(_) | Owner::Trap));
        self.heroes_rest();
        self.ending = Some(Ending {
            ticks: 0,
            view: self.player.square(),
            diablo: diablo.square,
        });
        self.tell_everyone(WorldEvent::Sound(DIABLO_DIES));
    }

    /// One tick of the end: the view moves on toward Diablo; once the
    /// time is up the game is won.
    pub(super) fn tick_ending(&mut self) -> Option<WorldEvent> {
        let ending = self.ending.as_mut()?;
        ending.ticks += 1;
        let (vx, vy) = ending.view;
        let (dx, dy) = ending.diablo;
        ending.view = (vx + (dx - vx).signum(), vy + (dy - vy).signum());
        (ending.ticks == ENDING_TICKS).then_some(WorldEvent::Victory)
    }

    /// Whether the hero can act (not after Diablo's death).
    pub fn hero_can_act(&self) -> bool {
        self.ending.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::Level;
    use crate::monster::Monster;
    use crate::monster_data::kind_index;
    use crate::quest::{Quests, Status};
    use crate::rng::Rng;
    use d1_formats::PillarFlags;

    #[test]
    fn diablos_death_ends_the_game() {
        let level = Level::filled(13, vec![PillarFlags(0); 600]);
        let mut world = World::town(level, Vec::new(), (60, 60), 3);
        world.quests = Quests::every();
        let kind = |id: &str| kind_index(id).unwrap();
        let diablo = Monster::spawn(kind(crate::monster::DIABLO), (40, 30), &mut Rng::new(1));
        let id = world.add(diablo);
        let advocate = Monster::spawn(kind("advocate"), (30, 40), &mut Rng::new(2));
        let other = world.add(advocate);
        let exp = world.player.stats.exp;
        world.kill_monster(id, true);
        assert_eq!(world.quests.status(QuestId::Diablo), Status::Done);
        assert_eq!(
            world.monsters.get(other).unwrap().mode,
            Mode::Dying,
            "the others fall"
        );
        assert!(!world.hero_can_act());
        let mut events = Vec::new();
        for _ in 0..ENDING_TICKS {
            events.extend(world.tick());
        }
        assert!(events.contains(&WorldEvent::Sound(DIABLO_DIES)));
        assert_eq!(events.last(), Some(&WorldEvent::Victory));
        assert_eq!(
            world.ending.unwrap().view,
            (40, 30),
            "the view rests on Diablo"
        );
        assert_eq!(world.ending.unwrap().diablo, (40, 30));
        // Diablo falls again and again through the whole ending.
        let fall = world.monsters.get(id).expect("still there");
        assert_eq!(fall.mode, Mode::Dying);
        // Only Diablo gave experience.
        assert!(world.player.stats.exp > exp);
    }

    #[test]
    fn only_bosses_keeps_diablo() {
        let level = Level::filled(16, vec![PillarFlags(0); 600]);
        let mut world = World::town(level, Vec::new(), (60, 60), 3);
        let kind = |id: &str| kind_index(id).unwrap();
        let diablo = world.add(Monster::spawn(
            kind(crate::monster::DIABLO),
            (40, 30),
            &mut Rng::new(1),
        ));
        let advocate = world.add(Monster::spawn(kind("advocate"), (30, 40), &mut Rng::new(2)));
        world.keep_only_bosses();
        assert!(world.monsters.get(diablo).is_some(), "Diablo stays");
        assert!(world.monsters.get(advocate).is_none(), "the others go");
    }

    #[test]
    fn diablos_apocalypse_bursts_on_the_hero() {
        let level = Level::filled(13, vec![PillarFlags(0); 600]);
        let mut world = World::town(level, Vec::new(), (60, 60), 3);
        let diablo = Monster::spawn(
            kind_index(crate::monster::DIABLO).unwrap(),
            (50, 60),
            &mut Rng::new(1),
        );
        let id = world.add(diablo);
        world.monster_casts(id, crate::missile::MonsterSpell::Apocalypse, (60, 60));
        let boom = world.missiles.last().copied().expect("a blast");
        assert_eq!(boom.kind, crate::missile::Kind::Apocalypse);
        assert_eq!(boom.square, (60, 60));
        // It hits at most once, then fades.
        let life = world.player.stats.life;
        for _ in 0..20 {
            world.tick_missiles();
        }
        assert!(
            world
                .missiles
                .iter()
                .all(|m| m.kind != crate::missile::Kind::Apocalypse)
        );
        assert!(life - world.player.stats.life <= 40 * crate::character::POINT);
    }
}
