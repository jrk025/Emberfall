//! Our own random number generator, PCG32: small, fast and deterministic.
//! The same seed always gives the same numbers, so tests and replays are
//! reproducible.

use crate::save::is_default;

/// What items are rolled with: our own [`Rng`], or the original's dice, which
/// make its items again (see [`crate::original`]).
pub trait Dice {
    /// A random number in `0..n`, or 0 when `n` is 0 or less (as the
    /// original does).
    fn roll(&mut self, n: i32) -> i32;

    /// A number the original rolls here and doesn't use. Ours don't.
    fn skip(&mut self) {}

    /// They belong to a game of Hellfire, where there is more to roll.
    fn hellfire(&self) -> bool;
}

impl Dice for Rng {
    fn roll(&mut self, n: i32) -> i32 {
        if n <= 0 {
            0
        } else {
            self.below(n as u32) as i32
        }
    }

    fn hellfire(&self) -> bool {
        self.hellfire
    }
}

/// A PCG32 random number generator.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Rng {
    state: u64,
    /// They are dice of Hellfire (see [`Dice::hellfire`]).
    #[serde(default, skip_serializing_if = "is_default")]
    hellfire: bool,
}

impl Rng {
    const MULTIPLIER: u64 = 6_364_136_223_846_793_005;
    const INCREMENT: u64 = 1_442_695_040_888_963_407;

    /// A generator seeded with `seed`.
    pub fn new(seed: u64) -> Rng {
        let mut rng = Rng {
            state: 0,
            hellfire: false,
        };
        rng.next_u32();
        rng.state = rng.state.wrapping_add(seed);
        rng.next_u32();
        rng
    }

    /// The same dice for a game of Hellfire, or for one of Diablo.
    pub fn of_hellfire(self, hellfire: bool) -> Rng {
        Rng { hellfire, ..self }
    }

    /// Other dice of the same game, seeded with `seed`.
    pub fn others(&self, seed: u64) -> Rng {
        Rng::new(seed).of_hellfire(self.hellfire)
    }

    /// Other dice of the same game, seeded by a roll of these.
    pub fn split(&mut self) -> Rng {
        let seed = u64::from(self.next_u32());
        self.others(seed)
    }

    /// The next random 32-bit number.
    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.state = old
            .wrapping_mul(Self::MULTIPLIER)
            .wrapping_add(Self::INCREMENT);
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        let rotation = (old >> 59) as u32;
        xorshifted.rotate_right(rotation)
    }

    /// A random number in `0..n` (`n` must be > 0).
    pub fn below(&mut self, n: u32) -> u32 {
        assert!(n > 0, "Rng::below(0)");
        // Multiply-shift: maps a 32-bit number onto 0..n with negligible bias.
        ((u64::from(self.next_u32()) * u64::from(n)) >> 32) as u32
    }

    /// A random `f32` in `0.0..1.0`.
    pub fn unit_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / (1u32 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_numbers() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        let mut c = Rng::new(43);
        let xs: Vec<u32> = (0..10).map(|_| a.next_u32()).collect();
        let ys: Vec<u32> = (0..10).map(|_| b.next_u32()).collect();
        let zs: Vec<u32> = (0..10).map(|_| c.next_u32()).collect();
        assert_eq!(xs, ys);
        assert_ne!(xs, zs);
    }

    #[test]
    fn below_stays_in_range_and_covers_it() {
        let mut rng = Rng::new(7);
        let mut seen = [false; 8];
        for _ in 0..1000 {
            let n = rng.below(8);
            assert!(n < 8);
            seen[n as usize] = true;
        }
        assert!(seen.iter().all(|&s| s));
        let f = rng.unit_f32();
        assert!((0.0..1.0).contains(&f));
    }
}
