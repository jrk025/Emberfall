//! Frame-time statistics for the debug overlay and the benchmark.

use std::collections::VecDeque;
use std::time::Duration;

/// How many recent frame times are kept (for the graph and statistics).
pub const HISTORY: usize = 300;

/// The time a frame may take at 60 frames per second.
pub const SIXTIETH: Duration = Duration::from_nanos(1_000_000_000 / 60);

/// Where a frame's time went.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Parts {
    /// Input and game ticks.
    pub logic: Duration,
    /// How many game ticks that were.
    pub ticks: u32,
    /// Working out what to draw.
    pub lists: Duration,
    /// Handing it to the GPU, and waiting for the GPU or the display.
    pub gpu: Duration,
}

impl Parts {
    /// The time our own code needed.
    pub fn own_work(&self) -> Duration {
        self.logic + self.lists
    }
}

/// How long one frame took.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameTime {
    /// From its start to the start of the next one.
    pub total: Duration,
    /// The parts measured in between.
    pub parts: Parts,
}

/// Recent frame times.
#[derive(Debug, Clone, Default)]
pub struct FrameStats {
    frames: VecDeque<FrameTime>,
}

impl FrameStats {
    /// Empty statistics.
    pub fn new() -> FrameStats {
        FrameStats::default()
    }

    /// Adds the frame that just finished.
    pub fn record(&mut self, frame: FrameTime) {
        if self.frames.len() == HISTORY {
            self.frames.pop_front();
        }
        self.frames.push_back(frame);
    }

    /// Recent frame times, oldest first.
    pub fn times(&self) -> impl Iterator<Item = Duration> + '_ {
        self.frames.iter().map(|f| f.total)
    }

    /// Average frames per second over (up to) the last second.
    pub fn fps(&self) -> f32 {
        let mut total = Duration::ZERO;
        let mut frames = 0u32;
        for frame in self.frames.iter().rev() {
            if total >= Duration::from_secs(1) {
                break;
            }
            total += frame.total;
            frames += 1;
        }
        if total.is_zero() {
            0.0
        } else {
            frames as f32 / total.as_secs_f32()
        }
    }

    /// The longest recent frame.
    pub fn worst(&self) -> Duration {
        self.times().max().unwrap_or_default()
    }

    /// The most recent frames needed for a game tick, for the drawing lists
    /// and for the GPU (with waiting).
    pub fn worst_parts(&self) -> Parts {
        self.frames.iter().fold(Parts::default(), |worst, frame| {
            let p = frame.parts;
            Parts {
                logic: worst.logic.max(p.logic),
                ticks: worst.ticks.max(p.ticks),
                lists: worst.lists.max(p.lists),
                gpu: worst.gpu.max(p.gpu),
            }
        })
    }
}

/// A time that was measured many times.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Spread {
    /// The average.
    pub average: Duration,
    /// The longest.
    pub worst: Duration,
}

impl Spread {
    /// Of `times`, which add up to `count` things measured.
    fn of(times: impl Iterator<Item = Duration> + Clone, count: u32) -> Spread {
        Spread {
            average: times.clone().sum::<Duration>() / count.max(1),
            worst: times.max().unwrap_or_default(),
        }
    }
}

/// Summary of many frame times (used by the benchmark).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Summary {
    /// Number of frames.
    pub frames: usize,
    /// Average frames per second.
    pub average_fps: f64,
    /// "1% low": the frame rate of the slowest 1% of frames.
    pub one_percent_low_fps: f64,
    /// The longest frame.
    pub worst: Duration,
    /// One game tick.
    pub tick: Spread,
    /// Working out what to draw, per frame.
    pub lists: Spread,
    /// The GPU and waiting, per frame.
    pub gpu: Spread,
    /// Frames that took longer than a sixtieth of a second...
    pub slow: usize,
    /// ...and those of them in which our own work alone took that long. The
    /// others waited for the GPU, the display or the rest of the PC.
    pub slow_by_us: usize,
}

/// Summarizes a list of frames. Returns `None` for an empty list.
pub fn summarize(frames: &[FrameTime]) -> Option<Summary> {
    if frames.is_empty() {
        return None;
    }
    let count = frames.len() as u32;
    let total: Duration = frames.iter().map(|f| f.total).sum();
    let mut sorted: Vec<Duration> = frames.iter().map(|f| f.total).collect();
    sorted.sort_unstable_by(|a, b| b.cmp(a)); // slowest first
    let slowest = &sorted[..sorted.len().div_ceil(100)];
    let slow_average = slowest.iter().sum::<Duration>() / slowest.len() as u32;
    // Frames without a tick have no logic worth counting.
    let ticked = frames.iter().map(|f| f.parts).filter(|p| p.ticks > 0);
    let ticks = ticked.clone().map(|p| p.ticks).sum();
    let slow = frames.iter().filter(|f| f.total > SIXTIETH);
    Some(Summary {
        frames: frames.len(),
        average_fps: frames.len() as f64 / total.as_secs_f64(),
        one_percent_low_fps: 1.0 / slow_average.as_secs_f64(),
        worst: sorted[0],
        tick: Spread::of(ticked.map(|p| p.logic), ticks),
        lists: Spread::of(frames.iter().map(|f| f.parts.lists), count),
        gpu: Spread::of(frames.iter().map(|f| f.parts.gpu), count),
        slow: slow.clone().count(),
        slow_by_us: slow.filter(|f| f.parts.own_work() > SIXTIETH).count(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of `ms` milliseconds.
    fn frame(ms: f64) -> FrameTime {
        FrameTime {
            total: Duration::from_secs_f64(ms / 1000.0),
            parts: Parts::default(),
        }
    }

    #[test]
    fn fps_from_steady_frames() {
        let mut stats = FrameStats::new();
        assert_eq!(stats.fps(), 0.0);
        for _ in 0..200 {
            stats.record(frame(16.667));
        }
        assert!((stats.fps() - 60.0).abs() < 0.5, "{}", stats.fps());
        assert_eq!(stats.times().count(), 200);
        for _ in 0..1000 {
            stats.record(frame(5.0));
        }
        assert_eq!(stats.times().count(), HISTORY, "history is bounded");
        assert!((stats.fps() - 200.0).abs() < 1.0);
    }

    #[test]
    fn summary_finds_the_slow_frames() {
        let mut frames = vec![frame(10.0); 990];
        frames.extend([frame(50.0); 10]);
        let s = summarize(&frames).unwrap();
        assert_eq!(s.frames, 1000);
        assert!((s.one_percent_low_fps - 20.0).abs() < 1e-6);
        assert_eq!(s.worst, Duration::from_millis(50));
        assert!((s.average_fps - 1000.0 / 10.4).abs() < 1e-3);
        assert_eq!((s.slow, s.slow_by_us), (10, 0), "nothing of ours was slow");
        assert_eq!(summarize(&[]), None);
    }

    #[test]
    fn summary_tells_whose_fault_a_slow_frame_is() {
        let ms = Duration::from_millis;
        let mut frames = vec![frame(1.0); 8];
        // Two ticks in 6 ms, one in 18 ms, and a frame that only waited.
        for (total, logic, ticks, gpu) in [(8, 6, 2, 1), (20, 18, 1, 1), (30, 0, 0, 29)] {
            let parts = Parts {
                logic: ms(logic),
                ticks,
                lists: ms(1),
                gpu: ms(gpu),
            };
            frames.push(FrameTime {
                total: ms(total),
                parts,
            });
        }
        let s = summarize(&frames).unwrap();
        assert_eq!((s.slow, s.slow_by_us), (2, 1));
        assert_eq!(s.tick.average, ms(8));
        assert_eq!(s.tick.worst, ms(18));
        assert_eq!(s.lists.worst, ms(1));
        assert_eq!(s.gpu.worst, ms(29));
        let mut stats = FrameStats::new();
        frames.into_iter().for_each(|f| stats.record(f));
        assert_eq!(stats.worst_parts().gpu, ms(29));
        assert_eq!(stats.worst_parts().logic, ms(18));
    }
}
