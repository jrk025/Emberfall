//! Times the game logic without a window: the staged battle of
//! `emberfall --battle` on one dungeon level.
//!
//! `cargo run --release -p d1-core --example battle -- [LEVEL] [TICKS]`

use std::path::Path;
use std::time::{Duration, Instant};

use d1_assets::Assets;
use d1_core::spawn::MAX_MONSTERS;
use d1_core::spell::{Source, Spell};
use d1_core::world::{Area, Arrival, World};

fn main() {
    let mut numbers = std::env::args().skip(1).filter_map(|a| a.parse().ok());
    let level = numbers.next().unwrap_or(13) as u8;
    let ticks = numbers.next().unwrap_or(400);

    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut assets = Assets::open(&dir).expect("assets/DIABDAT.MPQ");
    let began = Instant::now();
    let area = Area::Dungeon(level);
    let mut world = World::load(&mut assets, area, Arrival::Start, 0xD1AB).expect("the level");
    println!("level {level} made in {:.1?}", began.elapsed());

    world.clear_monsters();
    world.player.stats.spell_levels[Spell::Nova.index()] = 10;
    let mut times = Vec::new();
    for tick in 0..ticks {
        world.surround_hero(MAX_MONSTERS);
        let hero = &mut world.player.stats;
        (hero.max_life, hero.max_mana) = (640_000, 640_000);
        (hero.life, hero.mana) = (640_000, 640_000);
        let at = world.player.square();
        if tick % 20 == 0 {
            let _ = world.cast(Spell::Nova, Source::Known, (at.0 + 3, at.1));
        }
        let began = Instant::now();
        world.tick();
        times.push(began.elapsed());
        world.take_sounds();
    }
    times.sort_unstable();
    let total: Duration = times.iter().sum();
    println!(
        "{ticks} ticks: average {:.1?}, median {:.1?}, worst {:.1?}; {} monsters, {} missiles",
        total / ticks as u32,
        times[times.len() / 2],
        times[times.len() - 1],
        world.monsters.len(),
        world.missiles.len(),
    );
}
