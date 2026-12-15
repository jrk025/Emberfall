//! Game time. The logic advances in fixed steps ("ticks"), independent of
//! the frame rate (see `docs/mechanics/game-speed.md`).

use std::time::Duration;

/// How many logic updates happen per second. Diablo runs its game logic at a
/// fixed 20 ticks per second; all speeds and timings in the game data assume it.
pub const TICKS_PER_SECOND: u32 = 20;

/// Length of one logic tick (50 ms).
pub const TICK_DURATION: Duration = Duration::from_millis(1000 / TICKS_PER_SECOND as u64);

/// Turns real elapsed time into a whole number of logic ticks.
///
/// Each frame, call [`FixedTimestep::advance`] with the time since the last
/// frame and run that many ticks. [`FixedTimestep::alpha`] then gives the
/// progress toward the next tick (0.0–1.0) for interpolation.
#[derive(Debug, Clone)]
pub struct FixedTimestep {
    /// Time collected that hasn't been turned into a tick yet (< one tick).
    accumulated: Duration,
    /// Ticks run since the start.
    total_ticks: u64,
    /// At most this many ticks per `advance` call; the rest is dropped.
    max_ticks_per_advance: u32,
}

impl Default for FixedTimestep {
    fn default() -> Self {
        Self::new()
    }
}

impl FixedTimestep {
    /// A clock at time zero that runs at most 5 ticks per frame (a 250 ms
    /// stall is caught up; anything longer slows the game down instead).
    pub fn new() -> FixedTimestep {
        FixedTimestep {
            accumulated: Duration::ZERO,
            total_ticks: 0,
            max_ticks_per_advance: 5,
        }
    }

    /// Adds `elapsed` real time. Returns how many ticks to run now.
    pub fn advance(&mut self, elapsed: Duration) -> u32 {
        self.accumulated += elapsed;
        let mut ticks = 0;
        while self.accumulated >= TICK_DURATION {
            self.accumulated -= TICK_DURATION;
            ticks += 1;
            if ticks == self.max_ticks_per_advance {
                // Too far behind: forget the rest of the backlog.
                self.accumulated = self.accumulated.min(TICK_DURATION / 2);
                break;
            }
        }
        self.total_ticks += u64::from(ticks);
        ticks
    }

    /// How far we are between the last tick and the next, from 0.0 to 1.0.
    pub fn alpha(&self) -> f32 {
        self.accumulated.as_secs_f32() / TICK_DURATION.as_secs_f32()
    }

    /// Number of ticks run since the start.
    pub fn total_ticks(&self) -> u64 {
        self.total_ticks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twenty_ticks_make_one_second() {
        assert_eq!(TICK_DURATION * TICKS_PER_SECOND, Duration::from_secs(1));
    }

    /// Simulates `seconds` of frames of `frame_time` and counts ticks.
    fn ticks_after(frame_time: Duration, seconds: u64) -> (u64, Duration) {
        let mut clock = FixedTimestep::new();
        let mut elapsed = Duration::ZERO;
        while elapsed + frame_time <= Duration::from_secs(seconds) {
            clock.advance(frame_time);
            elapsed += frame_time;
        }
        (clock.total_ticks(), elapsed)
    }

    #[test]
    fn exactly_twenty_ticks_per_second_at_any_frame_rate() {
        for fps in [20u64, 30, 59, 60, 75, 120, 144, 165, 240, 360, 1000] {
            let frame_time = Duration::from_nanos(1_000_000_000 / fps);
            let (ticks, elapsed) = ticks_after(frame_time, 60);
            // Exactly one tick per 50 ms of time that has really passed.
            let expected = (elapsed.as_nanos() / TICK_DURATION.as_nanos()) as u64;
            assert_eq!(ticks, expected, "at {fps} FPS");
            // ...which is 20 per second (minus at most the last unfinished tick).
            assert!((1199..=1200).contains(&ticks), "at {fps} FPS: {ticks}");
        }
    }

    #[test]
    fn irregular_frame_times_still_give_twenty_ticks_per_second() {
        let mut clock = FixedTimestep::new();
        let mut elapsed = Duration::ZERO;
        let mut seed = 12345u64;
        for _ in 0..20_000 {
            // Frame times between 1 and 40 ms (pseudo-random, but fixed).
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let frame = Duration::from_micros(1_000 + (seed >> 33) % 39_000);
            clock.advance(frame);
            elapsed += frame;
        }
        let expected = (elapsed.as_nanos() / TICK_DURATION.as_nanos()) as u64;
        assert_eq!(clock.total_ticks(), expected);
    }

    #[test]
    fn alpha_tracks_progress_between_ticks() {
        let mut clock = FixedTimestep::new();
        assert_eq!(clock.advance(Duration::from_millis(60)), 1);
        assert!((clock.alpha() - 0.2).abs() < 1e-4);
        assert_eq!(clock.advance(Duration::from_millis(30)), 0);
        assert!((clock.alpha() - 0.8).abs() < 1e-4);
    }

    #[test]
    fn long_stalls_are_not_caught_up() {
        let mut clock = FixedTimestep::new();
        assert_eq!(clock.advance(Duration::from_secs(10)), 5);
        assert!(clock.alpha() <= 0.5);
        assert_eq!(clock.advance(Duration::ZERO), 0);
    }
}
