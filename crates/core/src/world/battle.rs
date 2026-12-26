//! A staged battle: more fighting at once than a real game ever has, for
//! the benchmark (`--battle`). Not part of the game itself.

use std::collections::VecDeque;

use super::World;
use crate::direction::Direction;
use crate::level::GridPos;
use crate::monster::Monster;
use crate::path::{Terrain, step};

impl World {
    /// Keeps `count` living monsters of this level's types around the hero:
    /// as many as are missing appear, already awake, on the free squares
    /// nearest to the hero. Does nothing where there are no monster types
    /// (in town).
    pub fn surround_hero(&mut self, count: usize) {
        let living = self.monsters.values().filter(|m| m.is_alive()).count();
        let missing = count.saturating_sub(living);
        if missing == 0 || self.kinds.is_empty() {
            return;
        }
        let hero = self.player.square();
        for square in self.squares_around(hero, missing) {
            let kind = self.kinds[self.rng.below(self.kinds.len() as u32) as usize];
            self.add_awake(kind, square);
        }
    }

    /// Debug: puts up to `count` monsters of `kind` on the free squares
    /// nearest to the hero. Returns how many came.
    pub fn call_monsters(&mut self, kind: usize, count: usize) -> usize {
        if !self.kinds.contains(&kind) {
            self.kinds.push(kind);
        }
        let squares = self.squares_around(self.player.square(), count);
        for &square in &squares {
            self.add_awake(kind, square);
        }
        squares.len()
    }

    /// Debug: every monster dies by the hero's hand. Returns how many.
    pub fn kill_monsters(&mut self) -> usize {
        let living = self.monsters.iter().filter(|(_, m)| m.is_alive());
        let living: Vec<_> = living.map(|(id, _)| id).collect();
        for &id in &living {
            self.level_up |= self.kill_monster(id, true);
        }
        living.len()
    }

    /// A monster of `kind` on `square` that has seen the hero.
    fn add_awake(&mut self, kind: usize, square: GridPos) {
        let hero = self.player.square();
        {
            let mut monster = Monster::spawn(kind, square, &mut self.rng);
            monster.alert = u8::MAX;
            monster.last_seen = hero;
            monster.enemy = hero;
            self.add(monster);
        }
    }

    /// Up to `count` free squares, nearest first, that can be walked to from
    /// `center` (if nobody stood in the way), so none is in a closed room.
    fn squares_around(&self, center: GridPos, count: usize) -> Vec<GridPos> {
        let mut seen = vec![false; super::GRID_SIZE * super::GRID_SIZE];
        let mut waiting = VecDeque::from([center]);
        let mut found = Vec::new();
        while let Some(at) = waiting.pop_front() {
            if at != center && self.map.walkable(at) {
                found.push(at);
                if found.len() == count {
                    break;
                }
            }
            for dir in Direction::ALL {
                let next = step(at, dir);
                let Some(index) = super::WalkMap::index(next) else {
                    continue;
                };
                if !seen[index] && !self.map.wall(next) {
                    seen[index] = true;
                    waiting.push_back(next);
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::Level;
    use crate::monster::distance;
    use crate::monster_data::kind_index;
    use crate::towners::TownerData;
    use d1_formats::PillarFlags;

    fn field() -> World {
        let level = Level::filled(0, vec![PillarFlags(0)]);
        let mut world = World::town(level, Vec::<TownerData>::new(), (30, 30), 7);
        world.area = super::super::Area::Dungeon(3);
        world
    }

    #[test]
    fn monsters_close_in_and_the_dead_are_replaced() {
        let mut world = field();
        world.surround_hero(50);
        assert!(world.monsters.is_empty(), "no types, no monsters");

        world.kinds = vec![kind_index("zombie").unwrap()];
        world.surround_hero(50);
        assert_eq!(world.monsters.len(), 50);
        let hero = world.player.square();
        for m in world.monsters.values() {
            assert_ne!(m.square, hero);
            // 50 squares fit in the rings up to 4 squares away.
            assert!(distance(m.square, hero) <= 4, "{:?}", m.square);
            assert_eq!(world.map.monster_on(m.square).is_some(), m.is_alive());
        }

        let (gone, square) = {
            let (id, m) = world.monsters.iter().next().unwrap();
            (id, m.square)
        };
        world.map.move_monster(gone, &[square], &[]);
        world.monsters.remove(gone);
        world.surround_hero(50);
        assert_eq!(world.monsters.len(), 50);
    }
}
