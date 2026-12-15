//! Four heroes fight their way through every area together, and one of them
//! sees it on another computer (skipped without the game data).

use std::path::Path;

use d1_core::character::{Character, Class};
use d1_core::direction::Direction;
use d1_core::monster::distance;
use d1_core::quest::Quests;
use d1_core::quest_level::QuestLevel;
use d1_core::spell::{Source, Spell};
use d1_core::world::{Area, Arrival, HeroId, MAX_HEROES, Scene, World};

const QUEST_LEVELS: [QuestLevel; 4] = [
    QuestLevel::SkeletonKing,
    QuestLevel::ChamberOfBone,
    QuestLevel::PoisonedWater,
    QuestLevel::Lazarus,
];
const SPELLS: [Spell; 6] = [
    Spell::Firebolt,
    Spell::FireWall,
    Spell::Lightning,
    Spell::Guardian,
    Spell::ChargedBolt,
    Spell::Phasing,
];

fn strong_hero(class: Class) -> Character {
    let mut hero = Character::new(class.data());
    hero.rise_to(40);
    hero.spell_levels.iter_mut().for_each(|level| *level = 5);
    hero
}

/// The hero goes for the nearest monster: with a blow, or every other time
/// with a spell.
fn fight(world: &mut World, turn: usize) {
    world.player.stats.mana = world.player.stats.max_mana;
    let at = world.player.square();
    let prey = world
        .monsters
        .iter()
        .filter(|(_, m)| m.is_alive())
        .min_by_key(|(_, m)| distance(m.square, at))
        .map(|(id, m)| (id, m.square));
    match prey {
        Some((id, _)) if turn.is_multiple_of(2) => world.attack(id),
        Some((_, square)) => {
            let _ = world.cast(SPELLS[turn % SPELLS.len()], Source::Known, square);
        }
        None => {}
    }
}

/// What hero 1 sees on their own computer in `watched` must be what there is
/// in `world`.
fn assert_same_sight(world: &World, watched: &World, when: &str) {
    for ((a, there), (b, here)) in world.monsters.iter().zip(watched.monsters.iter()) {
        assert_eq!((a, there.kind), (b, here.kind), "{when}");
        let sight = |m: &d1_core::monster::Monster| {
            let at = m.interpolated_position(1.0);
            (m.square, m.facing, m.mode, m.life, m.hidden, at)
        };
        assert_eq!(sight(there), sight(here), "{when}");
        assert_eq!(there.pose(), here.pose(), "{when}");
    }
    assert_eq!(world.monsters.len(), watched.monsters.len(), "{when}");
    let flying = |w: &World| -> Vec<_> {
        let seen = w.missiles.iter().filter(|m| !m.kind.invisible());
        seen.map(|m| (m.kind, m.group, m.age, m.interpolated_position(1.0)))
            .collect()
    };
    assert_eq!(flying(world), flying(watched), "{when}");
    assert_eq!(world.corpses, watched.corpses, "{when}");
    assert_eq!(world.items, watched.items, "{when}");
    assert_eq!(world.objects, watched.objects, "{when}");
    let opened = world.map.level.changes_since(&watched.map.level);
    assert_eq!(opened, [], "{when}");
    assert_eq!(world.stairs, watched.stairs, "{when}");
    for (id, hero) in world.heroes() {
        let here = watched.hero(id).unwrap();
        assert_eq!((hero.square(), hero.pose()), (here.square(), here.pose()));
    }
}

#[test]
fn four_heroes_fight_in_every_area() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let Ok(mut assets) = d1_assets::Assets::open(&dir) else {
        eprintln!("skipping: assets/DIABDAT.MPQ not found");
        return;
    };
    let levels = (1..=16).map(Area::Dungeon);
    let quest_levels = QUEST_LEVELS.map(Area::Quest);
    for area in levels.chain(quest_levels) {
        let quests = Quests::every();
        let mut world = World::load_with(&mut assets, area, Arrival::Start, 5, &quests).unwrap();
        world.player.stats = strong_hero(Class::Warrior);
        let start = world.player.square();
        for id in 1..MAX_HEROES as HeroId {
            let class = Class::ALL[usize::from(id) % Class::ALL.len()];
            assert!(world.join(id, strong_hero(class), start));
        }
        let saved = world.as_hero(1, |w| w.save()).unwrap();
        let mut watched = World::restore(&mut assets, saved, 5, &quests).unwrap();
        watched.only_watch();
        watched.set_hero_id(1);
        let rogue = world.hero(1).unwrap();
        watched.put_hero(rogue.stats.clone(), rogue.square(), Direction::South);
        let mut scene = Scene::of(&world);
        let mut sent = 0;
        for tick in 0..600 {
            if tick % 50 == 0 {
                world.surround_hero(30);
            }
            if tick % 20 == 0 {
                for id in 0..MAX_HEROES as HeroId {
                    world.as_hero(id, |w| fight(w, tick / 20 + usize::from(id)));
                }
            }
            world.tick();
            world.take_sounds();
            world.take_party_events();
            let packed = rmp_serde::to_vec_named(&world.snapshot(&mut scene)).unwrap();
            sent += packed.len();
            let who = |id| world.hero(id).map(|h| h.stats.clone());
            watched.follow(rmp_serde::from_slice(&packed).unwrap(), who);
            assert_same_sight(&world, &watched, &format!("{area:?}, tick {tick}"));
            let standing: Vec<_> = world
                .heroes()
                .filter(|(_, hero)| !hero.is_down())
                .map(|(id, hero)| (id, hero.square()))
                .collect();
            for (i, (a, square)) in standing.iter().enumerate() {
                for (b, other) in &standing[..i] {
                    assert_ne!(square, other, "{area:?}: {a} and {b} in tick {tick}");
                }
            }
        }
        let each_second = sent / 600 * 20 / 1024;
        println!("{area:?}: {each_second} KB a second");
        assert!(each_second < 200, "{area:?}: {each_second} KB a second");
        assert_eq!(world.hero_id(), 0);
        let fought = |hero: &Character| {
            hero.kills != strong_hero(hero.class.class).kills || hero.life < hero.max_life
        };
        let busy = world.heroes().filter(|(_, h)| fought(&h.stats)).count();
        assert!(busy >= 2, "{area:?}: only {busy} fought");
    }
}
