//! Golden test: play a little in every area of the real game data, save,
//! read the save back, and check that nothing is lost: the save taken again
//! is the same text, and the game goes on the same way. Skipped when the
//! archive is missing (for example on CI).

use std::path::Path;

use d1_assets::Assets;
use d1_core::character::{Character, Class};
use d1_core::dungeon;
use d1_core::item::Item;
use d1_core::quest::{QuestId, Quests, Status};
use d1_core::quest_level::QuestLevel;
use d1_core::rng::Rng;
use d1_core::save::{Hotkeys, SavedFriend, SavedGame, VERSION};
use d1_core::shop::Shops;
use d1_core::spell::{Source, Spell};
use d1_core::world::{Area, Arrival, World};

const SEED: u64 = 0xD1AB;

/// Checksums of levels 1 to 16 of that seed.
const LEVELS: [u32; 16] = [
    0x2867_00d4,
    0xf099_f21d,
    0x69e9_261b,
    0xccc9_446d,
    0xaa0d_e855,
    0x693b_d160,
    0x5903_c2e5,
    0x155b_acaf,
    0xda78_4a75,
    0xeaeb_f1ae,
    0xb906_5c9b,
    0x2fa3_d0d6,
    0xed5c_f17c,
    0x3dec_fe76,
    0x41f0_e962,
    0x0380_4df8,
];

fn open() -> Option<Assets> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let assets = Assets::open(&dir).ok();
    if assets.is_none() {
        eprintln!("skipping: assets/DIABDAT.MPQ not found");
    }
    assets
}

/// A hero who can take and deal a few blows.
fn hero(class: Class) -> Character {
    let mut hero = Character::starting(class);
    hero.name = "Test \"Hero\"".to_string();
    hero.max_life = 1_000 * 64;
    hero.life = hero.max_life;
    hero.max_mana = 1_000 * 64;
    hero.mana = hero.max_mana;
    hero.spell_levels[Spell::Fireball.index()] = 3;
    hero.spell_levels[Spell::FireWall.index()] = 2;
    hero.found_uniques = 1 << 3 | 1 << 70;
    hero
}

/// Something on F2 and F8.
fn hotkeys() -> Hotkeys {
    let mut keys = Hotkeys::default();
    keys[1] = Some((Spell::Identify, Source::Staff));
    keys[7] = Some((Spell::Firebolt, Source::Known));
    keys
}

#[test]
fn old_saves_keep_the_hotkeys_f5_to_f8() {
    let mut friend = SavedFriend {
        version: VERSION,
        hero: Character::starting(Class::Sorcerer),
        held: None,
        spell: None,
        hotkeys: hotkeys(),
    };
    let text = friend.to_text().unwrap();
    assert_eq!(SavedFriend::from_text(&text).unwrap().hotkeys, hotkeys());
    let all = text.lines().find(|l| l.contains("hotkeys:")).unwrap();
    // As it was written when there were four.
    let key = "(Firebolt, Known)";
    assert!(all.contains(key), "{all}");
    let old = format!("    hotkeys: ({key}, None, None, {key}),");
    friend = SavedFriend::from_text(&text.replace(all, &old)).unwrap();
    let firebolt = Some((Spell::Firebolt, Source::Known));
    let mut expected = Hotkeys::default();
    (expected[4], expected[7]) = (firebolt, firebolt);
    assert_eq!(friend.hotkeys, expected);
}

#[test]
fn a_hardcore_hero_stays_hardcore() {
    let mut friend = SavedFriend {
        version: VERSION,
        hero: Character::starting(Class::Rogue),
        held: None,
        spell: None,
        hotkeys: hotkeys(),
    };
    let text = friend.to_text().unwrap();
    assert!(!text.contains("hardcore"), "left out when it is not");
    assert!(!d1_core::save::is_hardcore(&text));
    friend.hero.hardcore = true;
    let text = friend.to_text().unwrap();
    assert!(d1_core::save::is_hardcore(&text));
    assert!(SavedFriend::from_text(&text).unwrap().hero.hardcore);
    assert!(!d1_core::save::is_hardcore("no save"));
}

/// The game of `world`, with a bit of everything.
fn game_of(world: &World) -> SavedGame {
    let mut dice = Rng::new(9);
    let mut shops = Shops::new();
    shops.restock(&world.player.stats, &mut dice);
    SavedGame {
        classic: false,
        version: VERSION,
        seed: SEED,
        hero: world.player.stats.clone(),
        held: Some(Item::quest_item("magic_rock", &mut dice)),
        area: world.area,
        square: world.player.square(),
        facing: world.player.facing(),
        spell: Some((Spell::Fireball, Source::Known)),
        hotkeys: hotkeys(),
        quests: world.quests.clone(),
        shops,
        shop_rng: dice,
        portal_from: Some(Area::Dungeon(3)),
        areas: vec![world.save()],
    }
}

/// Plays in `world` for a while: doors, spells at whoever is there, a walk,
/// things that open walls.
fn play(world: &mut World) {
    world.open_all_doors();
    let home = world.player.square();
    for turn in 0..12 {
        let near = world
            .monsters
            .values()
            .map(|m| m.square)
            .min_by_key(|&(x, y)| (x - home.0).abs().max((y - home.1).abs()));
        let spell = [Spell::FireWall, Spell::Fireball][turn % 2];
        let target = near.unwrap_or((home.0 + 3, home.1));
        world.player.stats.life = world.player.stats.max_life;
        if world.area != Area::Town {
            let _ = world.cast(spell, Source::Known, target);
        }
        for _ in 0..20 {
            world.tick();
        }
        world.walk_to((home.0 + turn as i32 % 5, home.1 + 2));
        for _ in 0..7 {
            world.tick();
        }
    }
    let switch = world.objects.iter().position(|o| o.switch.is_some());
    if let Some(i) = switch {
        let at = world.objects[i].square;
        let hero = world.player.stats.clone();
        let facing = world.player.facing();
        world.put_hero(hero, (at.0 + 1, at.1), facing);
        world.operate(i);
        for _ in 0..40 {
            world.tick();
        }
    }
    world.player.stats.life = world.player.stats.max_life;
}

fn check(assets: &mut Assets, area: Area, class: Class) -> SavedGame {
    check_with(assets, area, class, &Quests::every(), |_| {})
}

/// The same in a game with `quests`, after `change` was done to the area.
fn check_with(
    assets: &mut Assets,
    area: Area,
    class: Class,
    quests: &Quests,
    change: impl Fn(&mut World),
) -> SavedGame {
    let name = area.name();
    let quests = quests.clone();
    let mut world = World::load_with(assets, area, Arrival::Start, SEED, &quests).unwrap();
    let (square, facing) = (world.player.square(), world.player.facing());
    world.put_hero(hero(class), square, facing);
    change(&mut world);
    play(&mut world);
    assert!(world.can_be_saved(), "{name}");

    let game = game_of(&world);
    let text = game.to_text().unwrap();
    let read = SavedGame::from_text(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(read.hero, game.hero, "{name}");
    assert_eq!(read.quests, game.quests, "{name}");
    assert_eq!(read.to_text().unwrap(), text, "{name}: text and back");

    let saved = read.areas[0].clone();
    let mut again = World::restore(assets, saved, read.seed, &read.quests).unwrap();
    // Both heroes start from standing still.
    again.put_hero(read.hero.clone(), read.square, read.facing);
    world.put_hero(game.hero.clone(), game.square, game.facing);
    assert_eq!(again.player.square(), world.player.square(), "{name}");
    assert_eq!(again.stairs, world.stairs, "{name}");
    let same = |a: &World, b: &World, when: &str| {
        let (a, b) = (game_of(a).to_text(), game_of(b).to_text());
        let (a, b) = (a.unwrap(), b.unwrap());
        let differs = a.lines().zip(b.lines()).find(|(a, b)| a != b);
        assert!(a == b, "{name}, {when}: {differs:?}");
    };
    same(&world, &again, "right after");
    for _ in 0..200 {
        world.tick();
        again.tick();
    }
    same(&world, &again, "playing on");
    read
}

#[test]
fn every_area_survives_saving() {
    let Some(mut assets) = open() else { return };
    let areas = std::iter::once(Area::Town)
        .chain((1..=16).map(Area::Dungeon))
        .chain(QuestLevel::ALL.map(Area::Quest));
    let mut all = None;
    let (mut opened, mut busy) = (false, false);
    for (i, area) in areas.enumerate() {
        let mut game = check(&mut assets, area, Class::ALL[i % 3]);
        let text = game.to_text().unwrap();
        opened |= !text.contains("tiles: []");
        busy |= !text.contains("missiles: []");
        let all = all.get_or_insert_with(|| game.clone());
        if all.areas[0].area != area {
            all.areas.append(&mut game.areas);
        }
    }
    assert!(opened, "no walls were opened: the test checks too little");
    assert!(busy, "nothing was flying or burning anywhere");
    // A game that has been everywhere stays a reasonable size.
    let text = all.unwrap().to_text().unwrap();
    println!("a save of every area: {} KB", text.len() / 1024);
    assert!(text.len() < 4 << 20, "{} bytes", text.len());
    assert_eq!(SavedGame::from_text(&text).unwrap().areas.len(), 21);
}

/// Hellfire's levels, and its town with the ways open, come back as they
/// were; so does a weakened Na-Krul.
#[test]
fn hellfires_areas_survive_saving() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Ok(mut assets) = Assets::open_hellfire(&dir.join("assets")) else {
        eprintln!("skipping: Hellfire's archives not found");
        return;
    };
    let extra = dir.join("reference/devilutionx/devilutionx.mpq");
    if d1_assets::find_devilutionx(&dir.join("assets")).is_none() && extra.is_file() {
        assets.add_last(&extra).unwrap();
    }
    let mut quests = Quests::every().of_hellfire(true);
    quests.open_way(17);
    quests.open_way(21);
    let weaken = |world: &mut World| {
        for m in world.monsters.values_mut() {
            if m.data().id == "na_krul" {
                m.weaken();
            }
        }
    };
    for (i, depth) in [0, 17, 18, 19, 20, 21, 22, 23, 24].into_iter().enumerate() {
        let area = if depth == 0 {
            Area::Town
        } else {
            Area::Dungeon(depth)
        };
        let game = check_with(&mut assets, area, Class::ALL[i % 3], &quests, weaken);
        assert!(game.quests.way_is_open(21));
        if depth == 24 {
            let text = game.to_text().unwrap();
            assert!(text.contains("weakened: true"), "Na-Krul stays weakened");
        }
    }
}

/// A level changed by a quest after it was made comes back changed.
#[test]
fn the_poisoned_water_stays_clean() {
    let Some(mut assets) = open() else { return };
    let mut quests = Quests::every();
    quests.start(QuestId::PoisonedWater);
    quests.finish(QuestId::PoisonedWater);
    let area = Area::Quest(QuestLevel::PoisonedWater);
    let world = World::load_with(&mut assets, area, Arrival::Entrance, SEED, &quests).unwrap();
    let text = game_of(&world).to_text().unwrap();
    let read = SavedGame::from_text(&text).unwrap();
    let saved = read.areas[0].clone();
    let again = World::restore(&mut assets, saved, SEED, &read.quests).unwrap();
    assert_eq!(again.quests, quests);
    assert_eq!(again.monsters.len(), world.monsters.len());
}

/// Level 15's gate is shut or open depending on the quest state at the
/// first visit. A loaded level must keep that look, not be rebuilt with the
/// current state.
#[test]
fn the_gate_to_diablo_stays_as_it_was() {
    let Some(mut assets) = open() else { return };
    let mut quests = Quests::every();
    quests.get_mut(QuestId::Diablo).status = Status::NotStarted;
    let area = Area::Dungeon(15);
    let world = World::load_with(&mut assets, area, Arrival::Start, SEED, &quests).unwrap();
    quests.start(QuestId::Diablo);
    let fresh = World::load_with(&mut assets, area, Arrival::Start, SEED, &quests).unwrap();
    let tiles = |w: &World| w.dungeon.as_ref().unwrap().tiles.clone();
    assert!(
        tiles(&world) != tiles(&fresh),
        "the gate makes no difference"
    );

    compare(&mut assets, &world, &quests);
    // Coming back once Lazarus is dead opens it, with the stairs down.
    let mut world = world;
    let shut = world.stairs.len();
    world.quests = quests.clone();
    world.arrived();
    assert!(world.stairs.len() > shut, "the gate didn't open");
    compare(&mut assets, &world, &quests);
}

/// Games saved by early versions have Snotspill's hideout closed on all
/// sides: it opens when such a game is loaded.
#[test]
fn an_old_save_gets_the_way_in_to_snotspill() {
    let Some(mut assets) = open() else { return };
    let quests = Quests::every();
    let area = Area::Dungeon(4);
    let world = World::load_with(&mut assets, area, Arrival::Start, SEED, &quests).unwrap();
    // The same save without what has changed on the level: as it was made.
    let mut text = ron::to_string(&world.save()).unwrap();
    for field in ["tiles:[", "pillars:["] {
        let start = text.find(field).unwrap() + field.len();
        let end = start + text[start..].find(']').unwrap();
        assert!(end > start, "the corner is no change to the level");
        text.replace_range(start..end, "");
    }
    let old = ron::from_str(&text).unwrap();
    let again = World::restore(&mut assets, old, SEED, &quests).unwrap();
    let tiles = |w: &World| w.dungeon.as_ref().unwrap().tiles.clone();
    assert!(tiles(&again) == tiles(&world));
    for p in (0..112).flat_map(|y| (0..112).map(move |x| (x, y))) {
        assert_eq!(again.map.level.pillar(p), world.map.level.pillar(p));
    }
}

/// Restores `world` from its save and checks that the level is the same.
fn compare(assets: &mut Assets, world: &World, quests: &Quests) {
    let tiles = |w: &World| w.dungeon.as_ref().unwrap().tiles.clone();
    let again = World::restore(assets, world.save(), SEED, quests).unwrap();
    assert!(tiles(&again) == tiles(world), "the tiles differ");
    assert_eq!(again.stairs, world.stairs);
    for p in (0..112).flat_map(|y| (0..112).map(move |x| (x, y))) {
        let (a, b) = (&again.map.level, &world.map.level);
        assert_eq!(a.pillar(p), b.pillar(p), "{p:?}");
        assert_eq!(a.special(p), b.special(p), "{p:?}");
    }
    // Saving it once more tells the same.
    let text = |w: &World| ron::to_string(&w.save()).unwrap();
    assert_eq!(text(&again), text(world));
}

/// Saves count on a seed always making the same levels. If this fails
/// because a generator was changed on purpose, old saves need care: see
/// "Changes to the level generators" in `docs/save-format.md`.
#[test]
fn the_same_seed_still_makes_the_same_levels() {
    let Some(mut assets) = open() else { return };
    // Games saved before the shortcuts up to town keep their levels.
    let mut quests = Quests::every();
    quests.shortcuts = false;
    let made: Vec<u32> = (1..=16)
        .map(|depth| {
            // As it is made, before anything opens on the hero's arrival.
            let (dungeon, _, _) = dungeon::load(&mut assets, depth, SEED, &quests).unwrap();
            let tiles = &dungeon.tiles;
            // A checksum (FNV-1a) of the level's 40 × 40 tiles.
            (0..40)
                .flat_map(|y| (0..40).map(move |x| (x, y)))
                .fold(0x811c_9dc5, |sum: u32, (x, y)| {
                    (sum ^ u32::from(tiles.get(x, y))).wrapping_mul(0x0100_0193)
                })
        })
        .collect();
    assert_eq!(made, LEVELS);
}

#[test]
fn the_hero_stats_and_game_rules_survive_saving() {
    let Some(mut assets) = open() else { return };
    let mut quests = Quests::every();
    quests.rules = d1_core::rules::Rules {
        more_gold: true,
        tough_monsters: true,
        no_potions: true,
    };
    let game = check_with(&mut assets, Area::Town, Class::Rogue, &quests, |world| {
        let hero = &mut world.player.stats;
        hero.record = d1_core::character::Record {
            played_ticks: 123_456,
            slain: 789,
            bosses_slain: 12,
            deaths: 3,
            gold_found: 45_678,
            deepest: 11,
            boxes_opened: 7,
            rests: 5,
        };
        hero.bounties_done = 9;
        hero.rested_ticks = 4321;
        hero.rest_again_at = 200_000;
        hero.boxes_this_visit = 2;
    });
    let read = SavedGame::from_text(&game.to_text().unwrap()).unwrap();
    let hero = &read.hero;
    // Time goes on while the game is played before saving.
    assert!(hero.record.played_ticks >= 123_456);
    let r = &hero.record;
    let counts = (r.slain, r.bosses_slain, r.deaths, r.gold_found, r.deepest);
    assert_eq!(counts, (789, 12, 3, 45_678, 11));
    assert_eq!((r.boxes_opened, r.rests, hero.bounties_done), (7, 5, 9));
    assert_eq!((hero.rest_again_at, hero.boxes_this_visit), (200_000, 2));
    assert!(hero.rested_ticks > 0);
    assert_eq!(read.quests.rules, quests.rules);
}
