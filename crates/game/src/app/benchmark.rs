//! Measuring how fast the game runs (`--benchmark`), and the staged battle
//! that gives it the most to do (`--battle`).

use std::time::{Duration, Instant};

use d1_core::character::POINT;
use d1_core::spawn::MAX_MONSTERS;
use d1_core::spell::Spell;

use super::App;
use crate::stats::{self, FrameTime, Summary};

/// How long the benchmark waits before measuring (shader compilation,
/// window animations, uploads...).
const WARMUP: Duration = Duration::from_secs(2);
/// What the hero of the battle casts, one after another: the spells with the
/// most pieces and lights.
const SPELLS: [Spell; 8] = [
    Spell::FireWall,
    Spell::Nova,
    Spell::ChainLightning,
    Spell::Guardian,
    Spell::ChargedBolt,
    Spell::FlameWave,
    Spell::Fireball,
    Spell::Lightning,
];
/// The level those spells are cast at.
const SPELL_LEVEL: i32 = 10;
/// The hero casts another spell so many ticks after the last.
const SPELL_TICKS: u64 = 10;
/// The hero's life and mana in the battle (filled up every tick).
const ENDLESS: i32 = 10_000 * POINT;

/// Benchmark bookkeeping.
pub(super) struct Benchmark {
    duration: Duration,
    started: Option<Instant>,
    frames: Vec<FrameTime>,
}

impl Benchmark {
    /// A benchmark that measures for `duration`.
    pub(super) fn new(duration: Duration) -> Benchmark {
        Benchmark {
            duration,
            started: None,
            frames: Vec::new(),
        }
    }
}

impl App {
    /// Makes the hero of the battle ready for it.
    pub(super) fn prepare_battle(&mut self) {
        let hero = &mut self.world.player.stats;
        hero.max_life = ENDLESS;
        hero.max_mana = ENDLESS;
        for spell in SPELLS {
            hero.spell_levels[spell.index()] = SPELL_LEVEL;
        }
        self.fight();
    }

    /// One tick of the battle: the dead are replaced, the hero is healed and
    /// casts the next spell.
    pub(super) fn fight(&mut self) {
        self.world.surround_hero(MAX_MONSTERS);
        let hero = &mut self.world.player.stats;
        hero.life = hero.max_life;
        let turn = (self.world.ticks() / SPELL_TICKS) as usize;
        self.auto_cast(SPELLS[turn % SPELLS.len()]);
    }

    /// Records the frame that has just ended. True when the benchmark is
    /// done and the report written.
    pub(super) fn benchmark_over(&mut self, now: Instant, finished: FrameTime) -> bool {
        let Some(bench) = &mut self.benchmark else {
            return false;
        };
        let running = now - *bench.started.get_or_insert(now);
        if running < WARMUP {
            return false;
        }
        bench.frames.push(finished);
        if running < WARMUP + bench.duration {
            return false;
        }
        let result = stats::summarize(&bench.frames);
        let (screen, adapter) = self
            .graphics
            .as_ref()
            .map(|g| (g.gpu.size(), g.gpu.adapter_name.clone()))
            .unwrap_or_default();
        let s = &self.settings;
        let mut report = format!(
            "Benchmark: {}x{} {:?} {:?}, VSync {}, {} monsters in {} ({} sprites, {} missiles last frame)\nGPU: {adapter}\n",
            screen.0,
            screen.1,
            s.window_mode,
            s.display_mode,
            if s.vsync { "on" } else { "off" },
            self.sandbox.walkers.len() + self.world.monsters.len(),
            self.world.area.name(),
            self.world_batch.len(),
            self.world.missiles.len(),
        );
        match result {
            Some(result) => report.push_str(&describe(&result)),
            None => report.push_str("no frames measured"),
        }
        self.report = Some(report);
        true
    }
}

/// The benchmark's numbers in words.
fn describe(s: &Summary) -> String {
    let ms = |t: Duration| t.as_secs_f64() * 1000.0;
    let verdict = if s.one_percent_low_fps >= 60.0 {
        "PASS (1% low >= 60 FPS)"
    } else {
        "FAIL (1% low < 60 FPS)"
    };
    format!(
        "{} frames: average {:.0} FPS, 1% low {:.0} FPS, worst frame {:.2} ms\n\
         One game tick: average {:.2} ms, worst {:.2} ms\n\
         Drawing lists: average {:.2} ms, worst {:.2} ms\n\
         GPU and waiting: average {:.2} ms, worst {:.2} ms\n\
         Frames over 16.7 ms: {}, of these because of our own work: {}\n\
         Result: {verdict}",
        s.frames,
        s.average_fps,
        s.one_percent_low_fps,
        ms(s.worst),
        ms(s.tick.average),
        ms(s.tick.worst),
        ms(s.lists.average),
        ms(s.lists.worst),
        ms(s.gpu.average),
        ms(s.gpu.worst),
        s.slow,
        s.slow_by_us,
    )
}
