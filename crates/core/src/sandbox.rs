//! A demo world: monsters wandering around a field, with no real game
//! logic. It exercises the game loop, interpolation, the camera and
//! rendering speed with many moving sprites.

use crate::arena::{Arena, Id};
use crate::direction::Direction;
use crate::math::Vec2;
use crate::rng::Rng;

/// Walking speed in pixels per tick.
const WALK_SPEED: f32 = 2.0;

/// One wandering demo monster.
#[derive(Debug, Clone)]
pub struct Walker {
    /// Position at the end of the previous tick (for interpolation).
    pub previous_position: Vec2,
    /// Position now (end of the latest tick), in world pixels.
    pub position: Vec2,
    /// Which way it walks and faces.
    pub direction: Direction,
    /// Animation frame counter; the renderer takes it modulo the frame count.
    pub frame: u32,
    /// A random number the renderer uses to pick which monster it looks like.
    pub variant: u32,
    /// Ticks until it picks a new direction.
    turn_in: u32,
}

impl Walker {
    /// Where to draw it, `alpha` (0–1) of the way from the previous tick to now.
    pub fn interpolated_position(&self, alpha: f32) -> Vec2 {
        self.previous_position.lerp(self.position, alpha)
    }
}

/// The demo world: a rectangular field full of walkers.
#[derive(Debug, Clone)]
pub struct Sandbox {
    /// All walkers.
    pub walkers: Arena<Walker>,
    /// Size of the field in pixels; walkers stay inside `0..size`.
    pub size: Vec2,
    rng: Rng,
    ticks: u64,
}

impl Sandbox {
    /// An empty field of the given size.
    pub fn new(size: Vec2, seed: u64) -> Sandbox {
        Sandbox {
            walkers: Arena::new(),
            size,
            rng: Rng::new(seed),
            ticks: 0,
        }
    }

    /// Number of ticks simulated so far.
    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    /// Adds `count` walkers at random places.
    pub fn spawn(&mut self, count: usize) {
        for _ in 0..count {
            let position = Vec2::new(
                self.rng.unit_f32() * self.size.x,
                self.rng.unit_f32() * self.size.y,
            );
            let walker = Walker {
                previous_position: position,
                position,
                direction: Direction::ALL[self.rng.below(8) as usize],
                frame: self.rng.below(64),
                variant: self.rng.next_u32(),
                turn_in: 20 + self.rng.below(60),
            };
            self.walkers.insert(walker);
        }
    }

    /// Removes up to `count` walkers.
    pub fn despawn(&mut self, count: usize) {
        let ids: Vec<Id<Walker>> = self.walkers.iter().map(|(id, _)| id).take(count).collect();
        for id in ids {
            self.walkers.remove(id);
        }
    }

    /// Advances the world by one tick.
    pub fn tick(&mut self) {
        self.ticks += 1;
        let size = self.size;
        for walker in self.walkers.values_mut() {
            walker.previous_position = walker.position;
            walker.frame = walker.frame.wrapping_add(1);

            walker.turn_in = walker.turn_in.saturating_sub(1);
            let next = walker.position + walker.direction.screen_vector() * WALK_SPEED;
            let outside = next.x < 0.0 || next.y < 0.0 || next.x > size.x || next.y > size.y;
            if walker.turn_in == 0 || outside {
                walker.direction = Direction::ALL[self.rng.below(8) as usize];
                walker.turn_in = 20 + self.rng.below(60);
            } else {
                walker.position = next;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walkers_move_and_stay_inside() {
        let mut world = Sandbox::new(Vec2::new(500.0, 300.0), 1);
        world.spawn(50);
        assert_eq!(world.walkers.len(), 50);
        let start: Vec<Vec2> = world.walkers.iter().map(|(_, w)| w.position).collect();
        for _ in 0..1000 {
            world.tick();
        }
        assert_eq!(world.ticks(), 1000);
        let mut moved = 0;
        for ((_, w), s) in world.walkers.iter().zip(start) {
            assert!((0.0..=500.0).contains(&w.position.x));
            assert!((0.0..=300.0).contains(&w.position.y));
            if w.position != s {
                moved += 1;
            }
        }
        assert!(moved > 40, "only {moved} walkers moved");
        world.despawn(20);
        assert_eq!(world.walkers.len(), 30);
    }

    #[test]
    fn same_seed_same_world() {
        let run = || {
            let mut world = Sandbox::new(Vec2::new(200.0, 200.0), 99);
            world.spawn(10);
            for _ in 0..100 {
                world.tick();
            }
            world
                .walkers
                .iter()
                .map(|(_, w)| w.position)
                .collect::<Vec<_>>()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn interpolation_is_between_ticks() {
        let mut world = Sandbox::new(Vec2::new(1000.0, 1000.0), 3);
        world.spawn(1);
        world.tick();
        let (_, w) = world.walkers.iter().next().unwrap();
        assert_eq!(w.interpolated_position(0.0), w.previous_position);
        assert_eq!(w.interpolated_position(1.0), w.position);
    }
}
