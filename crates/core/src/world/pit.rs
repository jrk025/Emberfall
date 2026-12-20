//! The pit in the world (our own): waves of monsters in one closed room,
//! half the usual drops, and a way out after every tenth wave. See
//! `docs/mechanics/pit.md`.

use d1_formats::MapTile;

use super::{Area, World, WorldEvent};
use crate::automap::Automap;
use crate::dungeon::Dungeon;
use crate::dungeon::pit::{arrival, passage, squares};
use crate::level::{GridPos, Level};
use crate::missile::{Kind as MissileKind, Missile, Owner};
use crate::monster::{ALERT_TICKS, Monster, distance};
use crate::path::Terrain;
use crate::quest::Quests;
use crate::rng::Rng;
use crate::spawn;
use crate::time::TICKS_PER_SECOND;
use crate::unique_data::uniques;

/// Heroes below this level can't go into the pit.
pub const PIT_LEVEL: i32 = 10;
/// Every this many waves, once the wave is beaten, the way out opens.
pub const PASSAGE_EVERY: u32 = 10;
/// Every this many waves a unique monster comes with the wave.
const BOSS_EVERY: u32 = 5;
/// The rest before the first wave and between waves.
const REST: u32 = 8 * TICKS_PER_SECOND;
/// The rest while the way out is open.
const PASSAGE_REST: u32 = 30 * TICKS_PER_SECOND;
/// Monsters of a wave: this many, one more each wave, at most `MOST`.
const FIRST_COUNT: u32 = 4;
const MOST: u32 = 20;
/// Monsters come at least this far from the hero.
const SPAWN_AWAY: i32 = 5;

/// How the pit's waves stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pit {
    /// The wave fought now, or the last one beaten (0 before the first).
    pub wave: u32,
    /// Ticks until the next wave comes; 0 while a wave is fought.
    pub rest: u32,
}

impl Pit {
    /// The dungeon level the monsters of `wave` come from: one level
    /// deeper every two waves, down to level 16.
    pub fn depth_of(wave: u32) -> u8 {
        (1 + wave.saturating_sub(1) / 2).min(16) as u8
    }

    /// The dungeon level the current wave counts as.
    pub fn depth(self) -> u8 {
        Pit::depth_of(self.wave)
    }

    /// The way out is open (a tenth wave was just beaten).
    pub fn passage_open(self) -> bool {
        self.rest > 0 && self.wave > 0 && self.wave.is_multiple_of(PASSAGE_EVERY)
    }

    /// Whole seconds until the next wave, while resting.
    pub fn seconds_left(self) -> u32 {
        self.rest.div_ceil(TICKS_PER_SECOND)
    }
}

impl World {
    /// The pit's room built from `dungeon`, with the hero in its middle
    /// and the first wave on its way. `seed` decides the monsters.
    pub fn pit(
        dungeon: Dungeon,
        (level, opened): (Level, Level),
        map_looks: &[MapTile],
        seed: u64,
        quests: &Quests,
    ) -> World {
        let mut world = World::blank(Area::Pit, level, arrival(), quests.clone());
        world.automap = Some(Automap::new(&dungeon.tiles, map_looks));
        world.map_looks = map_looks.to_vec();
        world.opened = Some(opened);
        world.made.tiles = Some(dungeon.tiles.clone());
        world.dungeon = Some(dungeon);
        world.rng = Rng::new(seed ^ 0x7069_7420_7069_7421).of_hellfire(quests.hellfire);
        world.pit = Some(Pit {
            wave: 0,
            rest: REST,
        });
        // The first wave's kinds now, so their pictures load with the room.
        world.kinds = spawn::level_kinds(1, &mut world.rng, &[]);
        world.looked_around()
    }

    /// One tick of the pit: the rest counts down and the next wave comes,
    /// or a wave is beaten and the rest (and every tenth time the way out)
    /// begins.
    pub(super) fn tick_pit(&mut self) -> Option<WorldEvent> {
        let mut pit = self.pit?;
        if self.player.is_down() {
            return None;
        }
        if pit.rest > 0 {
            pit.rest -= 1;
            self.pit = Some(pit);
            return (pit.rest == 0).then(|| self.begin_wave());
        }
        if self.monsters.values().any(|m| m.is_alive()) {
            return None;
        }
        pit.rest = REST;
        if pit.wave.is_multiple_of(PASSAGE_EVERY) {
            pit.rest = PASSAGE_REST;
            let mut way_out = Missile::new(
                MissileKind::RedPortal,
                Owner::Player,
                passage(),
                passage(),
                0,
            );
            way_out.ticks_left = u32::MAX;
            self.missiles.push(way_out);
        }
        self.pit = Some(pit);
        None
    }

    /// The next wave comes: its monsters appear around the room, already
    /// after the hero; every fifth wave a unique monster leads them.
    fn begin_wave(&mut self) -> WorldEvent {
        let Some(pit) = &mut self.pit else {
            return WorldEvent::WaveBegins;
        };
        pit.wave += 1;
        let wave = pit.wave;
        let depth = pit.depth();
        // The way out closes, and the dead of the last wave sink away.
        self.missiles.retain(|m| m.kind != MissileKind::RedPortal);
        self.corpses.clear();
        let mut kinds = spawn::level_kinds(depth, &mut self.rng, &[]);
        let count = (FIRST_COUNT + wave - 1).min(MOST) as usize;
        let spots = self.wave_spots(count + 1);
        let hero = self.player.square();
        let mut spots = spots.into_iter();
        if !kinds.is_empty() {
            for square in spots.by_ref().take(count) {
                let kind = kinds[self.rng.below(kinds.len() as u32) as usize];
                let monster = Monster::spawn(kind, square, &mut self.rng);
                self.add_hunting(monster, hero);
            }
        }
        if wave.is_multiple_of(BOSS_EVERY)
            && let Some(unique) = self.boss_for(depth)
            && let Some(square) = spots.next()
        {
            let kind = uniques()[unique].kind_index();
            let mut boss = Monster::spawn(kind, square, &mut self.rng);
            boss.make_unique(unique);
            self.add_hunting(boss, hero);
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
        self.kinds = kinds;
        WorldEvent::WaveBegins
    }

    /// Puts `monster` in, already hunting the hero on `hero`.
    fn add_hunting(&mut self, mut monster: Monster, hero: GridPos) {
        monster.alert = ALERT_TICKS;
        monster.last_seen = hero;
        self.add(monster);
    }

    /// Up to `count` free squares of the room for monsters, in random
    /// order, none too close to the hero.
    fn wave_spots(&mut self, count: usize) -> Vec<GridPos> {
        let hero = self.player.square();
        let mut free: Vec<GridPos> = squares()
            .filter(|&p| self.map.walkable(p) && distance(p, hero) >= SPAWN_AWAY)
            .collect();
        let mut picked = Vec::new();
        while picked.len() < count && !free.is_empty() {
            let i = self.rng.below(free.len() as u32) as usize;
            picked.push(free.swap_remove(i));
        }
        picked
    }

    /// A unique monster for a wave from dungeon level `depth`: one that
    /// lives near that level, not one of a quest's.
    fn boss_for(&mut self, depth: u8) -> Option<usize> {
        let fits = |gap: u8| -> Vec<usize> {
            uniques()
                .iter()
                .enumerate()
                .filter(|(_, u)| u.level > 0 && !u.quest && u.talk.is_none())
                .filter(|(_, u)| u.level.abs_diff(depth) <= gap)
                .map(|(i, _)| i)
                .collect()
        };
        let near = (1..=16).map(fits).find(|list| !list.is_empty())?;
        Some(near[self.rng.below(near.len() as u32) as usize])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dungeon::pit::HALL;
    use d1_formats::PillarFlags;

    /// The pit on an open floor, with a hero who can't be hurt.
    fn pit() -> World {
        let quests = Quests::new(1);
        let mut world = World::blank(
            Area::Pit,
            Level::filled(13, vec![PillarFlags(0); 600]),
            arrival(),
            quests,
        );
        world.pit = Some(Pit {
            wave: 0,
            rest: REST,
        });
        world.rng = Rng::new(5);
        world
    }

    fn rest(world: &mut World) -> Vec<WorldEvent> {
        (0..PASSAGE_REST + 2)
            .filter_map(|_| world.tick_pit())
            .collect()
    }

    #[test]
    fn waves_come_after_a_rest_and_grow() {
        let mut world = pit();
        assert_eq!(rest(&mut world), [WorldEvent::WaveBegins]);
        let first = world.monsters.len();
        assert_eq!(first, FIRST_COUNT as usize);
        assert!(world.monsters.values().all(|m| m.alert == ALERT_TICKS));
        // They come inside the room, away from the hero.
        let ((left, top), _) = HALL;
        let corner = crate::dungeon::tile_to_pillar(left, top);
        for m in world.monsters.values() {
            assert!(distance(m.square, arrival()) >= SPAWN_AWAY);
            assert!(m.square.0 >= corner.0 && m.square.1 >= corner.1);
        }
        // While one lives the wave goes on.
        assert_eq!(world.tick_pit(), None);
        assert_eq!(world.pit.unwrap().rest, 0);
        // All dead: a rest, then a bigger wave.
        world.monsters = crate::arena::Arena::new();
        world.map.monster_at.fill(None);
        assert_eq!(rest(&mut world), [WorldEvent::WaveBegins]);
        assert_eq!(world.pit.unwrap().wave, 2);
        assert_eq!(world.monsters.len(), first + 1);
    }

    #[test]
    fn the_way_out_opens_after_every_tenth_wave_and_closes_with_the_next() {
        let mut world = pit();
        world.pit = Some(Pit { wave: 9, rest: 0 });
        world.tick_pit();
        assert!(!world.pit.unwrap().passage_open());
        world.pit = Some(Pit { wave: 10, rest: 0 });
        world.tick_pit();
        let pit = world.pit.unwrap();
        assert!(pit.passage_open() && pit.rest == PASSAGE_REST);
        assert!(world.red_portal_at(passage()));
        assert_eq!(
            world.way_out(passage()),
            Some((Area::Town, super::super::Arrival::FromPit))
        );
        // The next wave closes it, and every fifth wave has a boss.
        rest(&mut world);
        assert!(!world.red_portal_at(passage()));
        world.monsters = crate::arena::Arena::new();
        world.map.monster_at.fill(None);
        world.pit = Some(Pit { wave: 14, rest: 1 });
        world.tick_pit();
        assert!(world.monsters.values().any(|m| m.unique.is_some()));
    }

    #[test]
    fn monsters_come_from_deeper_every_two_waves() {
        let depths: Vec<u8> = [1, 2, 3, 4, 10, 31, 99].map(Pit::depth_of).to_vec();
        assert_eq!(depths, [1, 1, 2, 2, 5, 16, 16]);
    }
}
