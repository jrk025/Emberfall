//! Golden test: generate dungeon levels, build them with the real tile data
//! from `DIABDAT.MPQ`, and check they're playable: both stairs exist, the
//! player arrives on open floor and can walk from one set of stairs to the
//! other. Skipped when the archive is missing (for example on CI).

use std::collections::HashSet;
use std::path::Path;

use d1_assets::Assets;
use d1_core::direction::Direction;
use d1_core::dungeon::{self, DUN_SIZE, QuestPieces, Stairs, Theme};
use d1_core::level::{GRID_SIZE, GridPos, Level};
use d1_core::object::{QuestThing, What};
use d1_core::path::{Terrain, find_path, step};
use d1_core::quest::{QuestId, Quests, Status, sign};
use d1_core::quest_level::{LAZARUS_STAGE, QuestLevel};
use d1_core::world::{Area, Arrival, World, WorldEvent};

/// Seeds tried per level.
const SEEDS: u64 = 40;

struct Ground<'a>(&'a Level);

impl Terrain for Ground<'_> {
    fn walkable(&self, pos: GridPos) -> bool {
        self.0.pillar(pos).is_some() && !self.0.flags(pos).solid()
    }
    fn wall(&self, pos: GridPos) -> bool {
        self.0.flags(pos).solid()
    }
}

/// Walks the path from `from` and returns where it ends.
fn walk(level: &Level, from: GridPos, to: GridPos) -> GridPos {
    find_path(&Ground(level), from, to)
        .into_iter()
        .fold(from, step)
}

fn check_theme(assets: &mut Assets, theme: Theme, depths: std::ops::RangeInclusive<u8>) {
    check_theme_with(assets, theme, depths, None);
}

/// Checks the levels of `theme` at `depths`, built for a game with
/// `quests` (none: no quest set pieces).
fn check_theme_with(
    assets: &mut Assets,
    theme: Theme,
    depths: std::ops::RangeInclusive<u8>,
    quests: Option<&Quests>,
) {
    let files = theme.files();
    let til = assets.mega_tiles(files.til).unwrap();
    let flags = assets.pillar_flags(files.sol).unwrap();
    let special_count = files.specials.map_or(0, |name| {
        assets.animation(name, None).unwrap().frame_count()
    });
    for depth in depths {
        let pieces = match quests {
            Some(quests) => QuestPieces::load(assets, depth, quests).unwrap(),
            None => QuestPieces::default(),
        };
        for seed in 0..SEEDS {
            let dungeon = dungeon::generate_with(depth, seed, &pieces);
            let what = format!("level {depth} seed {seed}");
            // The set piece is in the level as it is in its file (the
            // dirt-edge fix-ups may touch a few of its tiles, as in the
            // original).
            if let Some(piece) = &pieces.set_piece {
                let (quest, (x, y)) = dungeon.set_piece.expect("the set piece went in");
                assert_eq!(quest, piece.quest);
                if pieces.start_overlay.is_none() {
                    let (mut kept, mut all) = (0, 0);
                    for dy in 0..piece.height {
                        for dx in 0..piece.width {
                            let t = piece.tile(dx, dy);
                            if t != 0 {
                                all += 1;
                                kept += usize::from(dungeon.tiles.get(x + dx, y + dy) == t);
                            }
                        }
                    }
                    assert!(
                        kept * 10 >= all * 9,
                        "{what}: only {kept} of {all} tiles kept"
                    );
                }
            }
            assert_eq!(dungeon.theme, theme);
            for y in 0..DUN_SIZE {
                for x in 0..DUN_SIZE {
                    let tile = usize::from(dungeon.tiles.get(x, y));
                    assert!(
                        (1..=til.tiles.len()).contains(&tile),
                        "{what}: tile {tile} at ({x}, {y})"
                    );
                }
            }
            // At the start, the stairs can be reached (but Ogden's sign and
            // the Warlord keep the stairs down shut until their quests open
            // them).
            if dungeon.tiles != dungeon.changed_tiles {
                let mut level = dungeon.build_level(&til, flags.clone());
                dungeon::doors::open_all_doors(theme, &mut level);
                let triggers = dungeon.triggers(&level);
                let sealed = matches!(
                    dungeon.set_piece,
                    Some((QuestId::OgdensSign | QuestId::WarlordOfBlood, _))
                );
                for &(at, stairs) in &triggers {
                    if stairs == Stairs::Down && sealed {
                        continue;
                    }
                    let from = dungeon.arrive_from_above;
                    assert_eq!(
                        walk(&level, from, at),
                        at,
                        "{what}: {stairs:?} at the start"
                    );
                }
            }
            // The rest is checked on the level as its quest events leave
            // it (sealed quest rooms opened).
            let mut dungeon = dungeon;
            dungeon.tiles = dungeon.changed_tiles.clone();
            let mut level = dungeon.build_level(&til, flags.clone());
            // Doors start closed; the hero can open every one of them.
            dungeon::doors::open_all_doors(theme, &mut level);
            let size = GRID_SIZE as i32;
            for (x, y) in (0..size).flat_map(|y| (0..size).map(move |x| (x, y))) {
                if let Some(s) = level.special((x, y)) {
                    assert!(
                        usize::from(s) <= special_count,
                        "{what}: special {s} at ({x}, {y})"
                    );
                }
            }
            // Some see-through wall pillars belong to a room (the Caves and
            // the Nest have none; Hell is often one big room, since its
            // dividing walls have openings).
            let rooms: std::collections::HashSet<u8> = (0..size)
                .flat_map(|y| (0..size).map(move |x| (x, y)))
                .map(|p| level.room(p))
                .filter(|&r| r != 0)
                .collect();
            let see_through = (0..size)
                .flat_map(|y| (0..size).map(move |x| (x, y)))
                .filter(|&p| level.room(p) != 0 && level.flags(p).transparent())
                .count();
            if matches!(theme, Theme::Caves | Theme::Nest) {
                assert!(rooms.is_empty(), "{what}: caves have no rooms");
            } else {
                assert!(!rooms.is_empty(), "{what}: no rooms");
                assert!(see_through > 0, "{what}: no see-through walls");
            }

            let triggers = dungeon.triggers(&level);
            let ups: Vec<GridPos> = triggers
                .iter()
                // The Nest's and the Crypt's first levels go up to town;
                // the stairs to town on 5, 9 and 13 are a shortcut beside
                // the stairs up.
                .filter(|t| {
                    t.1 == Stairs::Up || dungeon::leads_to_town(depth) && t.1 != Stairs::Down
                })
                .map(|t| t.0)
                .collect();
            let downs: Vec<GridPos> = triggers
                .iter()
                .filter(|t| t.1 == Stairs::Down)
                .map(|t| t.0)
                .collect();
            assert_eq!(ups.len(), 1, "{what}: up stairs {ups:?}");
            assert_eq!(
                downs.len(),
                usize::from(!dungeon::is_bottom(depth)),
                "{what}: down stairs {downs:?}"
            );

            let ground = Ground(&level);
            let from_above = dungeon.arrive_from_above;
            assert!(
                ground.walkable(from_above),
                "{what}: arrive from above at {from_above:?}"
            );
            assert_eq!(
                walk(&level, from_above, ups[0]),
                ups[0],
                "{what}: can't reach the up stairs"
            );
            // Quest entrances can be reached.
            for &(quest, at) in &dungeon.quest_entrances {
                assert_eq!(
                    walk(&level, from_above, at),
                    at,
                    "{what}: {quest:?} entrance"
                );
            }
            if let (Some(from_below), Some(&down)) = (dungeon.arrive_from_below, downs.first()) {
                assert!(
                    ground.walkable(from_below),
                    "{what}: arrive from below at {from_below:?}"
                );
                assert_eq!(
                    walk(&level, from_above, down),
                    down,
                    "{what}: can't reach the down stairs"
                );
                assert_eq!(
                    walk(&level, from_below, ups[0]),
                    ups[0],
                    "{what}: up from below"
                );
            }
        }
    }
}

fn open() -> Option<Assets> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let assets = Assets::open(&dir).ok();
    if assets.is_none() {
        eprintln!("skipping: assets/DIABDAT.MPQ not found");
    }
    assets
}

#[test]
fn cathedral_levels_are_playable() {
    let Some(mut assets) = open() else { return };
    check_theme(&mut assets, Theme::Cathedral, 1..=4);
}

#[test]
fn catacombs_levels_are_playable() {
    let Some(mut assets) = open() else { return };
    check_theme(&mut assets, Theme::Catacombs, 5..=8);
}

#[test]
fn caves_levels_are_playable() {
    let Some(mut assets) = open() else { return };
    check_theme(&mut assets, Theme::Caves, 9..=12);
}

#[test]
fn hell_levels_are_playable() {
    let Some(mut assets) = open() else { return };
    check_theme(&mut assets, Theme::Hell, 13..=16);
}

/// Hellfire's archives, with DevilutionX's own from `reference` when it
/// isn't beside them (it has the room of Na-Krul).
fn open_hellfire() -> Option<Assets> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Ok(mut assets) = Assets::open_hellfire(&dir.join("assets")) else {
        eprintln!("skipping: Hellfire's archives not found");
        return None;
    };
    let extra = dir.join("reference/devilutionx/devilutionx.mpq");
    if d1_assets::find_devilutionx(&dir.join("assets")).is_none() && extra.is_file() {
        assets.add_last(&extra).ok()?;
    }
    Some(assets)
}

#[test]
fn nest_levels_are_playable() {
    let Some(mut assets) = open_hellfire() else {
        return;
    };
    check_theme(&mut assets, Theme::Nest, 17..=20);
}

#[test]
fn crypt_levels_are_playable() {
    let Some(mut assets) = open_hellfire() else {
        return;
    };
    check_theme(&mut assets, Theme::Crypt, 21..=23);
    let quests = Quests::every().of_hellfire(true);
    check_theme_with(&mut assets, Theme::Crypt, 24..=24, Some(&quests));
}

/// Walks to `square` and returns what happens when the player stops (the
/// hero's remarks on the way aside).
fn walk_and_see(world: &mut World, square: GridPos) -> Option<WorldEvent> {
    world.walk_to(square);
    (0..20 * 120).find_map(|_| {
        world
            .tick()
            .filter(|e| !matches!(e, WorldEvent::HeroSays(_) | WorldEvent::Sound(_)))
    })
}

/// Takes the stairs leading `which` way in `world` and loads where they go.
fn take_stairs(assets: &mut Assets, world: &mut World, which: Stairs, seed: u64) -> World {
    let &(square, _) = world
        .stairs
        .iter()
        .find(|s| s.1 == which)
        .unwrap_or_else(|| panic!("{}: no {which:?} stairs", world.area.name()));
    let to = world.area.through(which).unwrap();
    assert_eq!(
        walk_and_see(world, square),
        Some(WorldEvent::Travel(to, Arrival::Stairs(which))),
        "{}: walking onto the {which:?} stairs at {square:?}",
        world.area.name()
    );
    let mut next = World::load(assets, to, Arrival::Stairs(which), seed).unwrap();
    // This test is about the way through, not the fights on it.
    next.clear_monsters();
    next.open_all_doors();
    next
}

#[test]
fn the_stash_stands_on_the_town_square() {
    let Some(mut assets) = open() else { return };
    let mut world = World::load(&mut assets, Area::Town, Arrival::Start, 7).unwrap();
    let stash = world
        .objects
        .iter()
        .find(|o| o.what == What::Stash)
        .unwrap();
    let square = stash.square;
    println!("the stash is on {square:?}");
    // On the town square by the fountain, where the owner wanted it.
    let near = (57, 67);
    let far = (square.0 - near.0).abs().max((square.1 - near.1).abs());
    assert!(far <= 1, "{square:?} is not at {near:?}");
    // The hero can walk up to it.
    let index = world
        .objects
        .iter()
        .position(|o| o.what == What::Stash)
        .unwrap();
    world.operate(index);
    let opened = (0..300).any(|_| world.tick() == Some(WorldEvent::OpenStash));
    assert!(opened);
}

#[test]
fn walk_from_town_down_the_cathedral_and_back_up() {
    let Some(mut assets) = open() else { return };
    let seed = 0xD1AB;
    let mut world = World::load(&mut assets, Area::Town, Arrival::Start, seed).unwrap();
    for depth in 1..=4 {
        world = take_stairs(&mut assets, &mut world, Stairs::Down, seed);
        assert_eq!(world.area, Area::Dungeon(depth));
    }
    for depth in (1..=3).rev() {
        world = take_stairs(&mut assets, &mut world, Stairs::Up, seed);
        assert_eq!(world.area, Area::Dungeon(depth));
        // Back on the level we came from, next to its down stairs.
        let down = world.stairs.iter().find(|s| s.1 == Stairs::Down).unwrap().0;
        let p = world.player.square();
        assert!(
            (p.0 - down.0).abs() <= 3 && (p.1 - down.1).abs() <= 3,
            "{p:?} vs {down:?}"
        );
    }
    world = take_stairs(&mut assets, &mut world, Stairs::Up, seed);
    assert_eq!(world.area, Area::Town);
    assert_eq!(world.player.square(), d1_core::world::TOWN_FROM_BELOW);
}

/// A click on any part of a staircase's picture is meant for the staircase.
#[test]
fn stairs_can_be_clicked_all_over_their_picture() {
    let Some(mut assets) = open() else { return };
    let mut areas: Vec<Area> = vec![Area::Town];
    areas.extend((1..=15).map(Area::Dungeon));
    for area in areas {
        for seed in [1, 2, 3] {
            let world = World::load(&mut assets, area, Arrival::Start, seed).unwrap();
            for &(at, stairs) in &world.stairs {
                let squares = (-8..=8).flat_map(|dy| (-8..=8).map(move |dx| (dx, dy)));
                let meant: Vec<(i32, i32)> = squares
                    .filter(|&(dx, dy)| world.way_at_click((at.0 + dx, at.1 + dy)) == Some(at))
                    .collect();
                assert!(meant.contains(&(0, 0)));
                println!("{area:?} {stairs:?}: {meant:?}");
                assert!(meant.len() >= 2, "{area:?} {stairs:?}: only {meant:?}");
            }
        }
    }
}

/// Each theme's AMP file covers its TIL tiles, uses only shapes we know, and
/// the map around the player is explored on arrival (walls included).
#[test]
fn automaps_cover_the_tiles_and_fill_as_the_player_looks() {
    use d1_formats::{MapFlags, MapShape};
    let Some(mut assets) = open() else { return };
    for (theme, depth) in [
        (Theme::Cathedral, 1),
        (Theme::Catacombs, 5),
        (Theme::Caves, 9),
        (Theme::Hell, 13),
    ] {
        let files = theme.files();
        let looks = assets.map_tiles(files.amp).unwrap();
        let til = assets.mega_tiles(files.til).unwrap();
        assert!(
            looks.len() >= til.tiles.len(),
            "{theme:?}: {} looks",
            looks.len()
        );
        let others: Vec<_> = looks
            .iter()
            .filter(|t| matches!(t.shape, MapShape::Other(_)))
            .collect();
        assert!(others.is_empty(), "{theme:?}: unknown shapes {others:?}");

        let world = World::load(&mut assets, Area::Dungeon(depth), Arrival::Start, 7).unwrap();
        let map = world.automap.as_ref().expect("dungeon levels have a map");
        let explored: Vec<(i32, i32)> = dungeon::TileGrid::positions()
            .filter(|&(x, y)| map.is_explored(x, y))
            .collect();
        assert!(
            explored.len() > 10,
            "{theme:?}: explored {}",
            explored.len()
        );
        let walls = explored
            .iter()
            .filter(|&&(x, y)| map.tile(x, y).shape != MapShape::None)
            .count();
        assert!(walls > 0, "{theme:?}: no walls on the map");
        let stairs = looks
            .iter()
            .filter(|t| t.flags.has(MapFlags::STAIRS))
            .count();
        assert!(stairs > 0, "{theme:?}: no stairs tiles");
    }
    let town = World::load(&mut assets, Area::Town, Arrival::Start, 7).unwrap();
    assert!(town.automap.is_none(), "no town map");
}

#[test]
fn every_level_starts_with_a_few_potions_on_open_floor() {
    let Some(mut assets) = open() else { return };
    for depth in [1, 5, 9, 13, 16] {
        let world = World::load(&mut assets, Area::Dungeon(depth), Arrival::Start, 0xD1AB).unwrap();
        // Quest items may lie there too (the fungal tome on level 9).
        let potions: Vec<_> = world
            .items
            .iter()
            .filter(|i| i.item.name.starts_with("Potion of"))
            .collect();
        let count = potions.len();
        assert!((3..=5).contains(&count), "level {depth}: {count} potions");
        for floor_item in potions {
            let p = floor_item.square;
            assert!(
                !world.map.level.flags(p).solid(),
                "level {depth}: potion in a wall at {p:?}"
            );
            assert!(
                world.stairs_at(p).is_none(),
                "level {depth}: potion on the stairs"
            );
        }
    }
}

#[test]
fn every_level_gets_its_objects() {
    use d1_core::object::What;
    let Some(mut assets) = open() else { return };
    // (Level 16 has only its chambers' levers: see the level 16 test.)
    for depth in 1..=15 {
        let world = World::load(&mut assets, Area::Dungeon(depth), Arrival::Start, 0x0B1E).unwrap();
        let count = |ids: &[&str]| {
            world
                .objects
                .iter()
                .filter(|o| ids.contains(&o.data().id.as_str()))
                .count()
        };
        let chests = count(&["small_chest", "chest", "large_chest"]);
        assert!(chests >= 9, "level {depth}: {chests} chests");
        assert!(
            count(&["barrel", "explosive_barrel"]) >= 3,
            "level {depth}: barrels"
        );
        for o in &world.objects {
            // Braziers, torches, wall traps and the hooked souls of Hell
            // are in wall pillars, as in the original.
            let on_wall = ["brazier", "torch", "tortured_soul", "wall_trap"]
                .iter()
                .any(|w| o.data().id.starts_with(w));
            if on_wall {
                continue;
            }
            if matches!(o.what, What::Door(_)) {
                // Closed at the start: the doorway can't be walked.
                assert!(
                    world.map.level.flags(o.square).solid(),
                    "level {depth}: open door at {:?}",
                    o.square
                );
            } else {
                assert!(
                    !world.map.level.flags(o.square).solid(),
                    "level {depth}: {} in a wall at {:?}",
                    o.data().id,
                    o.square
                );
                assert!(world.stairs_at(o.square).is_none());
            }
        }
        let doors = world
            .objects
            .iter()
            .filter(|o| matches!(o.what, What::Door(_)))
            .count();
        if depth <= 12 {
            assert!(doors > 0, "level {depth}: no doors");
        } else {
            assert_eq!(doors, 0, "level {depth}: Hell has no doors");
        }
    }
}

#[test]
fn levels_get_their_unique_monsters_and_packs() {
    use d1_core::monster::distance;
    use d1_core::quest::QuestId;
    use d1_core::spawn::{level_uniques, unique_quest};
    use d1_core::unique_data::Pack;
    let Some(mut assets) = open() else { return };
    let mut total = 0;
    for depth in 1..=16 {
        for seed in [1u64, 2, 3] {
            let world =
                World::load(&mut assets, Area::Dungeon(depth), Arrival::Start, seed).unwrap();
            let mut expected = level_uniques(depth, world.level_kinds(), &world.quests);
            if world.quests.on_level(QuestId::Butcher, depth) {
                expected.push(0); // the Butcher (any number: only counted)
            }
            let placed: Vec<_> = world
                .monsters
                .iter()
                .filter(|(_, m)| m.unique.is_some())
                .collect();
            assert_eq!(placed.len(), expected.len(), "level {depth}, seed {seed}");
            for &(id, m) in &placed {
                let u = m.unique_data().unwrap();
                // Quest uniques come with their quest; the others with
                // their level and their type.
                match unique_quest(&u.id) {
                    Some(quest) => assert!(world.quests.on_level(quest, depth), "{}", u.name),
                    None => {
                        assert_eq!(u.level, depth);
                        assert!(!u.quest);
                    }
                }
                assert_eq!(m.kind, u.kind_index());
                let pack: Vec<_> = world
                    .monsters
                    .values()
                    .filter(|o| o.leader == Some(id))
                    .collect();
                if u.pack == Pack::Leashed {
                    for o in &pack {
                        assert_eq!(o.kind, m.kind);
                        assert_eq!(o.intelligence, m.intelligence);
                        assert!(distance(o.square, m.square) <= 4, "{}", u.name);
                    }
                } else {
                    assert!(pack.is_empty());
                }
            }
            total += placed.len();
        }
    }
    assert!(total >= 30, "only {total} unique monsters on 48 levels");
}

#[test]
fn cathedral_levels_fit_their_quests() {
    let Some(mut assets) = open() else { return };
    let quests = Quests::every();
    check_theme_with(&mut assets, Theme::Cathedral, 2..=4, Some(&quests));
    // Level 2 has the Butcher's room and the way to the poisoned water;
    // level 3 the way into King Leoric's tomb; level 4 Ogden's sign.
    for (depth, quest) in [
        (2, QuestId::Butcher),
        (3, QuestId::KingLeoric),
        (4, QuestId::OgdensSign),
    ] {
        let pieces = QuestPieces::load(&mut assets, depth, &quests).unwrap();
        let level = dungeon::generate_with(depth, 7, &pieces);
        assert_eq!(level.set_piece.map(|(q, _)| q), Some(quest));
    }
    let pieces = QuestPieces::load(&mut assets, 2, &quests).unwrap();
    let level = dungeon::generate_with(2, 7, &pieces);
    assert_eq!(
        level
            .quest_entrances
            .iter()
            .map(|e| e.0)
            .collect::<Vec<_>>(),
        [QuestId::PoisonedWater]
    );
    let pieces = QuestPieces::load(&mut assets, 3, &quests).unwrap();
    let level = dungeon::generate_with(3, 7, &pieces);
    assert_eq!(level.quest_entrances[0].0, QuestId::KingLeoric);
}

#[test]
fn catacombs_levels_fit_their_quests() {
    let Some(mut assets) = open() else { return };
    let quests = Quests::every();
    check_theme_with(&mut assets, Theme::Catacombs, 5..=7, Some(&quests));
    for (depth, quest) in [
        (5, QuestId::Valor),
        (6, QuestId::ChamberOfBone),
        (7, QuestId::HallsOfTheBlind),
    ] {
        let pieces = QuestPieces::load(&mut assets, depth, &quests).unwrap();
        let level = dungeon::generate_with(depth, 7, &pieces);
        assert_eq!(level.set_piece.map(|(q, _)| q), Some(quest));
        // The quest's map change opens something up.
        assert_ne!(level.tiles, level.changed_tiles, "level {depth}");
    }
    let pieces = QuestPieces::load(&mut assets, 6, &quests).unwrap();
    let level = dungeon::generate_with(6, 7, &pieces);
    assert_eq!(level.quest_entrances[0].0, QuestId::ChamberOfBone);
}

#[test]
fn caves_and_hell_levels_fit_their_quests() {
    let Some(mut assets) = open() else { return };
    let quests = Quests::every();
    check_theme_with(&mut assets, Theme::Caves, 10..=10, Some(&quests));
    check_theme_with(&mut assets, Theme::Hell, 13..=15, Some(&quests));
    for (depth, quest) in [(10, QuestId::AnvilOfFury), (13, QuestId::WarlordOfBlood)] {
        let pieces = QuestPieces::load(&mut assets, depth, &quests).unwrap();
        let level = dungeon::generate_with(depth, 7, &pieces);
        assert_eq!(level.set_piece.map(|(q, _)| q), Some(quest));
    }
    // Level 15's gate starts closed, with Lazarus's portal on it.
    let pieces = QuestPieces::load(&mut assets, 15, &quests).unwrap();
    assert!(pieces.gate_closed);
    let level = dungeon::generate_with(15, 7, &pieces);
    assert_ne!(level.tiles, level.changed_tiles);
    assert_eq!(level.quest_entrances[0].0, QuestId::Lazarus);
}

#[test]
fn quest_levels_get_their_monsters_and_objects() {
    let Some(mut assets) = open() else { return };
    let quests = Quests::every();
    // Level, quest monsters, quest objects.
    let cases: &[(u8, &[&str], &[&str])] = &[
        (2, &["the_butcher"], &["tortured_soul_1", "story_candle"]),
        (
            4,
            &["snotspill", "gharbad_the_weak"],
            &["sign_chest", "story_book"],
        ),
        (
            5,
            &[],
            &["rock_stand", "book_of_blood", "pedestal_of_blood"],
        ),
        (6, &[], &["mythical_book"]),
        (7, &[], &["book_of_the_blind"]),
        (8, &["zhar_the_mad"], &["library_book", "story_book"]),
        (9, &[], &["slain_hero", "mushroom_patch"]),
        (12, &[], &["story_book"]),
        (13, &["warlord_of_blood"], &["steel_tome"]),
        (14, &["lachdanan"], &[]),
        (15, &[], &["vile_stand"]),
    ];
    for &(depth, monsters, objects) in cases {
        for seed in [1u64, 2, 3] {
            let world = World::load_with(
                &mut assets,
                Area::Dungeon(depth),
                Arrival::Start,
                seed,
                &quests,
            )
            .unwrap();
            let uniques: Vec<&str> = world
                .monsters
                .values()
                .filter_map(|m| m.unique_data())
                .map(|u| u.id.as_str())
                .collect();
            for id in monsters {
                assert!(uniques.contains(id), "level {depth}, seed {seed}: no {id}");
            }
            let placed: Vec<&str> = world.objects.iter().map(|o| o.data().id.as_str()).collect();
            for id in objects {
                assert!(placed.contains(id), "level {depth}, seed {seed}: no {id}");
            }
        }
    }
    // Quest items lying on their levels from the start.
    for (depth, item) in [(9, "fungal_tome"), (10, "anvil_of_fury")] {
        for seed in [1u64, 2, 3] {
            let world = World::load_with(
                &mut assets,
                Area::Dungeon(depth),
                Arrival::Start,
                seed,
                &quests,
            )
            .unwrap();
            let items: Vec<&str> = world
                .items
                .iter()
                .map(|i| i.item.data().id.as_str())
                .collect();
            assert!(
                items.contains(&item),
                "level {depth}, seed {seed}: no {item}"
            );
        }
    }
}

/// The non-zero entries of one of `dun`'s layers.
fn layer_count(dun: &d1_formats::Dun, layer: d1_formats::DunLayer) -> usize {
    dun.layers
        .get(layer as usize)
        .map_or(0, |l| l.iter().filter(|&&v| v != 0).count())
}

#[test]
fn quest_levels_load_with_their_monsters_and_objects() {
    let Some(mut assets) = open() else { return };
    let quests = Quests::every();
    for q in QuestLevel::ALL {
        let world =
            World::load_with(&mut assets, Area::Quest(q), Arrival::Entrance, 7, &quests).unwrap();
        let name = q.name();
        assert_eq!(world.area.name(), name);
        assert_eq!(world.player.square(), q.arrival(), "{name}");
        assert!(world.map.walkable(q.arrival()), "{name}: arrival");
        let dungeon = world.dungeon.as_ref().unwrap();
        assert_eq!(dungeon.theme, q.theme());
        // Every monster and object of the map file is there.
        let dun = assets.dun(q.map_files().0).unwrap();
        let monsters = layer_count(&dun, d1_formats::DunLayer::Monsters);
        assert_eq!(world.monsters.len(), monsters + q.uniques().len(), "{name}");
        assert_eq!(
            dungeon.map_objects.len(),
            layer_count(&dun, d1_formats::DunLayer::Objects)
        );
        for &(id, square) in q.uniques() {
            let m = world.monsters.values().find(|m| m.square == square);
            let unique = m.and_then(|m| m.unique_data()).map(|u| u.id.as_str());
            assert_eq!(unique, Some(id), "{name}");
        }
        // The levers and such are where the quest says.
        for &(square, _, _) in q.switches() {
            let o = world.objects.iter().find(|o| o.square == square);
            assert!(o.is_some_and(|o| o.switch.is_some()), "{name}: {square:?}");
        }
        if q != QuestLevel::PoisonedWater {
            assert_ne!(
                dungeon.tiles, dungeon.changed_tiles,
                "{name}: nothing opens"
            );
        }
    }
    let lair = World::load_with(
        &mut assets,
        Area::Quest(QuestLevel::Lazarus),
        Arrival::Entrance,
        7,
        &quests,
    )
    .unwrap();
    let books = lair
        .objects
        .iter()
        .filter(|o| o.data().id == "book_of_vileness")
        .count();
    assert_eq!(books, 2);
    let bone = World::load_with(
        &mut assets,
        Area::Quest(QuestLevel::ChamberOfBone),
        Arrival::Entrance,
        7,
        &quests,
    )
    .unwrap();
    assert!(bone.objects.iter().any(|o| o.data().id == "ancient_tome"));
}

#[test]
fn quest_levels_are_reached_through_their_entrances_and_left_again() {
    let Some(mut assets) = open() else { return };
    let quests = Quests::every();
    for q in [
        QuestLevel::SkeletonKing,
        QuestLevel::ChamberOfBone,
        QuestLevel::PoisonedWater,
    ] {
        let name = q.name();
        let depth = q.depth();
        let mut world = World::load_with(
            &mut assets,
            Area::Dungeon(depth),
            Arrival::Start,
            7,
            &quests,
        )
        .unwrap();
        let entrance = world
            .dungeon
            .as_ref()
            .unwrap()
            .quest_entrances
            .iter()
            .find(|e| e.0 == q.quest())
            .unwrap_or_else(|| panic!("level {depth}: no way to {name}"))
            .1;
        assert_eq!(
            world.way_out(entrance),
            Some((Area::Quest(q), Arrival::Entrance))
        );
        // The Chamber of Bone's stairs are sealed until its book is read.
        if q != QuestLevel::ChamberOfBone {
            world.clear_monsters();
            world.open_all_doors();
            assert_eq!(
                walk_and_see(&mut world, entrance),
                Some(WorldEvent::Travel(Area::Quest(q), Arrival::Entrance)),
                "level {depth}: walking into {name}"
            );
        }
        let mut inside = World::load_with(
            &mut assets,
            Area::Quest(q),
            Arrival::Entrance,
            7,
            &world.quests,
        )
        .unwrap();
        inside.clear_monsters();
        inside.open_all_doors();
        if q == QuestLevel::PoisonedWater {
            // With no monster left, the water clears at once.
            assert_eq!(inside.tick(), Some(WorldEvent::PaletteChanged));
        }
        assert_eq!(
            walk_and_see(&mut inside, q.exit()),
            Some(WorldEvent::Travel(
                Area::Dungeon(depth),
                Arrival::BackFrom(q)
            )),
            "{name}: the way back"
        );
        world.return_to(Arrival::BackFrom(q));
        let back = world.player.square();
        assert!(world.map.walkable(back), "{name}: {back:?}");
        assert!(
            (back.0 - entrance.0).abs() <= 2 && (back.1 - entrance.1).abs() <= 2,
            "{name}: back at {back:?}, entrance {entrance:?}"
        );
    }
}

/// Every square the hero can get to from where he stands: doors can be
/// opened, barrels and chests broken or walked around, monsters move.
fn within_reach(world: &World) -> HashSet<GridPos> {
    let start = world.player.square();
    let mut reached = HashSet::from([start]);
    let mut next = vec![start];
    while let Some(at) = next.pop() {
        for dir in Direction::ALL {
            let to = step(at, dir);
            let floor = !world.map.level.flags(to).solid() && world.map.level.pillar(to).is_some();
            let door = world
                .objects
                .iter()
                .any(|o| o.square == to && o.as_door().is_some());
            if (floor || door) && reached.insert(to) {
                next.push(to);
            }
        }
    }
    reached
}

fn the_unique(world: &World, name: &str) -> Option<GridPos> {
    let found = world.monsters.iter().find(|(_, m)| m.name() == name);
    found.map(|(_, m)| m.square)
}

#[test]
fn snotspill_can_be_reached_and_his_hideout_opens() {
    let Some(mut assets) = open() else { return };
    for seed in 0..SEEDS {
        let what = format!("seed {seed}");
        let quests = Quests::every();
        let level_4 = Area::Dungeon(4);
        let mut world =
            World::load_with(&mut assets, level_4, Arrival::Start, seed, &quests).unwrap();
        let snotspill = the_unique(&world, "Snotspill").expect("his quest is in the game");
        let &(down, _) = world.stairs.iter().find(|s| s.1 == Stairs::Down).unwrap();
        let chest = QuestThing::Holder("tavern_sign");
        let chest = world.objects.iter().find(|o| o.what == What::Quest(chest));
        let chest = chest.expect("the chest with the sign").square;
        let reached = within_reach(&world);
        assert!(reached.contains(&snotspill), "{what}: {snotspill:?}");
        assert!(!reached.contains(&down), "{what}: he bars the way down");
        // Once he has asked for the sign, the chest has it.
        let id = world.map.monster_on(snotspill).unwrap();
        let beside = Direction::ALL.map(|dir| step(snotspill, dir));
        let beside = beside.into_iter().find(|&p| world.map.walkable(p)).unwrap();
        world.player.jump_to(beside);
        world.attack(id);
        for _ in 0..5 {
            world.tick();
        }
        assert_eq!(
            world.quests.get(QuestId::OgdensSign).step,
            sign::SNOTSPILL_ASKED
        );
        let reached = within_reach(&world);
        assert!(reached.contains(&chest), "{what}: the chest {chest:?}");
        assert!(!reached.contains(&down), "{what}: still no way down");
        // Ogden gets the sign: coming back, the hero can go on down.
        world.quests.get_mut(QuestId::OgdensSign).step = sign::HANDED_OVER;
        world.return_to(Arrival::Start);
        world.arrived();
        let reached = within_reach(&world);
        assert!(reached.contains(&down), "{what}: the way down {down:?}");
    }
}

#[test]
fn a_book_in_lazarus_lair_leaves_the_doors_as_they_were() {
    let Some(mut assets) = open() else { return };
    let lair = Area::Quest(QuestLevel::Lazarus);
    let mut world = World::load(&mut assets, lair, Arrival::Start, 1).unwrap();
    // The way out of the middle room, beside the first book's side room.
    let door = world.object_on((35, 26)).expect("the middle room's door");
    world.player.jump_to((35, 27));
    world.operate(door);
    for _ in 0..5 {
        world.tick();
    }
    assert!(world.map.walkable((35, 26)), "opened");
    let pillars = |w: &World| [(34, 26), (35, 26)].map(|p| w.map.level.pillar(p));
    let open = pillars(&world);
    world.player.jump_to((26, 46));
    let book = world.object_on((26, 45)).unwrap();
    world.operate(book);
    for _ in 0..5 {
        world.tick();
    }
    assert!(world.objects[book].used, "read");
    assert_eq!(world.objects[door].name().as_deref(), Some("Open Door"));
    assert!(world.map.walkable((35, 26)), "still open");
    assert_eq!(pillars(&world), open);
}

/// Uses every lever, quest book and crucified skeleton within reach, and
/// those that this brings within reach, until nothing new is.
fn use_all_switches(world: &mut World) {
    world.player.stats.immortal = true;
    loop {
        let reached = within_reach(world);
        let beside = |world: &World, at: GridPos| {
            let around = Direction::ALL.map(|dir| step(at, dir));
            around
                .into_iter()
                .find(|&p| reached.contains(&p) && world.map.walkable(p))
        };
        let unused = world.objects.iter().enumerate().find_map(|(i, o)| {
            let book = matches!(o.what, What::Quest(QuestThing::Book { .. }));
            let useful = !o.used && (o.switch.is_some() || book);
            Some((i, beside(world, o.square).filter(|_| useful)?))
        });
        let Some((switch, spot)) = unused else {
            return;
        };
        world.player.jump_to(spot);
        world.operate(switch);
        for _ in 0..400 {
            if world.objects[switch].used {
                break;
            }
            world.tick();
            if world.player.is_free() {
                world.operate(switch);
            }
        }
        let o = &world.objects[switch];
        assert!(o.used, "{} on {:?}", o.data().id, o.square);
    }
}

#[test]
fn bosses_shut_in_can_be_reached_with_the_levers_and_books() {
    let Some(mut assets) = open() else { return };
    let leoric = Area::Quest(QuestLevel::SkeletonKing);
    for (boss, area) in [
        ("Skeleton King", leoric),
        ("Warlord of Blood", Area::Dungeon(13)),
        ("The Dark Lord", Area::Dungeon(16)),
    ] {
        for seed in 0..10 {
            let quests = Quests::every();
            let mut world =
                World::load_with(&mut assets, area, Arrival::Start, seed, &quests).unwrap();
            let at = the_unique(&world, boss).expect(boss);
            assert!(!within_reach(&world).contains(&at), "{boss}, seed {seed}");
            use_all_switches(&mut world);
            let at = the_unique(&world, boss).expect(boss);
            assert!(within_reach(&world).contains(&at), "{boss}, seed {seed}");
        }
    }
}

#[test]
fn lazarus_sees_whoever_stands_on_his_stage_and_attacks() {
    let Some(mut assets) = open() else { return };
    let lair = Area::Quest(QuestLevel::Lazarus);
    let mut world = World::load(&mut assets, lair, Arrival::Start, 1).unwrap();
    let lazarus = the_unique(&world, "Arch-Bishop Lazarus").unwrap();
    assert!(!within_reach(&world).contains(&lazarus), "behind walls");
    world.player.jump_to(LAZARUS_STAGE);
    let said = (0..10).find_map(|_| world.tick());
    assert_eq!(said, Some(WorldEvent::MonsterSays("vile13")));
    assert!(world.vision.is_visible(lazarus));
    world.speech_over();
    world.tick();
    let free = within_reach(&world);
    for name in ["Arch-Bishop Lazarus", "Red Vex", "Black Jade"] {
        let (_, m) = world
            .monsters
            .iter()
            .find(|(_, m)| m.name() == name)
            .unwrap();
        assert!(
            m.talk.is_none() && free.contains(&m.square),
            "{name} fights"
        );
    }
}

#[test]
fn level_15s_gate_opens_once_lazarus_is_dead() {
    let Some(mut assets) = open() else { return };
    let mut quests = Quests::every();
    let mut world =
        World::load_with(&mut assets, Area::Dungeon(15), Arrival::Start, 5, &quests).unwrap();
    let down = |w: &World| w.stairs.iter().any(|&(_, s)| s == Stairs::Down);
    assert!(!down(&world), "sealed while Lazarus lives");
    // Lazarus dies elsewhere; coming back, the pentagram leads down.
    quests.get_mut(QuestId::Diablo).status = Status::Active;
    world.quests = quests.clone();
    world.arrived();
    assert!(down(&world));
    // A level 15 made after that starts open.
    let fresh =
        World::load_with(&mut assets, Area::Dungeon(15), Arrival::Start, 5, &quests).unwrap();
    assert!(down(&fresh));
}

#[test]
fn level_16_has_diablos_chambers_and_their_levers_open_them() {
    let Some(mut assets) = open() else { return };
    let mut quests = Quests::every();
    quests.get_mut(QuestId::Diablo).status = Status::Active;
    for seed in [1, 2, 3] {
        let mut world = World::load_with(
            &mut assets,
            Area::Dungeon(16),
            Arrival::Stairs(Stairs::Down),
            seed,
            &quests,
        )
        .unwrap();
        let dungeon = world.dungeon.clone().unwrap();
        let chambers = dungeon.chambers.expect("chambers");
        assert!(world.stairs.iter().all(|&(_, s)| s == Stairs::Up));
        // Diablo waits in the fourth chamber.
        let diablo = world
            .monsters
            .values()
            .find(|m| d1_core::monster_data::monster_kinds()[m.kind].id == "the_dark_lord")
            .expect("Diablo");
        let (cx, cy) = chambers[3];
        let (px, py) = d1_core::dungeon::tile_to_pillar(cx, cy);
        assert_eq!(diablo.square, (px + 8, py + 8), "seed {seed}");
        // Only the advocates and blood knights roam besides the chambers'.
        for m in world.monsters.values() {
            let id = d1_core::monster_data::monster_kinds()[m.kind].id.as_str();
            assert!(
                ["advocate", "blood_knight", "black_knight", "the_dark_lord"].contains(&id),
                "{id}"
            );
        }
        // Four skull levers and nothing else.
        assert_eq!(world.objects.len(), 4, "seed {seed}");
        assert!(world.objects.iter().all(|o| o.switch.is_some()));
        // Each chamber starts sealed and opens once its levers are pulled.
        for group in 1..=3u8 {
            let next = chambers[usize::from(group)];
            let (w, h) = d1_core::dungeon::CHAMBER_OPENS[usize::from(group) - 1];
            let rect = move || {
                (next.1..=next.1 + h).flat_map(move |y| (next.0..=next.0 + w).map(move |x| (x, y)))
            };
            let tiles = &world.dungeon.as_ref().unwrap().tiles;
            assert!(
                rect().any(|(x, y)| tiles.get(x, y) != dungeon.changed_tiles.get(x, y)),
                "chamber {} starts sealed",
                group + 1
            );
            let levers: Vec<usize> = (0..world.objects.len())
                .filter(|&i| world.objects[i].switch.is_some_and(|s| s.group == group))
                .collect();
            for i in levers {
                pull(&mut world, i);
            }
            let tiles = &world.dungeon.as_ref().unwrap().tiles;
            assert!(rect().all(|(x, y)| tiles.get(x, y) == dungeon.changed_tiles.get(x, y)));
        }
    }
}

/// Puts the hero next to object `index` and uses it.
fn pull(world: &mut World, index: usize) {
    let (x, y) = world.objects[index].square;
    let next = [
        (0, 1),
        (1, 0),
        (1, 1),
        (-1, 1),
        (1, -1),
        (-1, 0),
        (0, -1),
        (-1, -1),
    ]
    .into_iter()
    .map(|(dx, dy)| (x + dx, y + dy))
    .find(|&p| world.map.walkable(p) && world.map.monster_on(p).is_none())
    .expect("room next to the lever");
    world.clear_monsters();
    world.player = d1_core::player::Player::new(next);
    world.operate(index);
    for _ in 0..100 {
        world.tick();
        if world.objects[index].used {
            return;
        }
    }
    panic!("lever {index} not pulled");
}

/// True if walking from `from` gets next to `to` (or onto it).
fn reaches(terrain: &impl Terrain, from: GridPos, to: GridPos) -> bool {
    let end = find_path(terrain, from, to).into_iter().fold(from, step);
    (end.0 - to.0).abs().max((end.1 - to.1).abs()) <= 1
}

#[test]
fn the_grave_keeper_waits_in_the_graveyard_of_both_towns() {
    use d1_core::world::{FROM_THE_PIT, GRAVE_KEEPER};
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    for hellfire in [false, true] {
        let assets = if hellfire {
            Assets::open_hellfire(&dir)
        } else {
            Assets::open(&dir)
        };
        let Ok(mut assets) = assets else { return };
        let world = World::load(&mut assets, Area::Town, Arrival::Start, 7).unwrap();
        let keeper = world
            .towners
            .iter()
            .position(|t| t.data.name == "Grave Keeper");
        let keeper = keeper.expect("in town");
        assert_eq!(world.towners[keeper].data.square, GRAVE_KEEPER);
        assert!(!world.map.level.flags(GRAVE_KEEPER).solid());
        // The hero comes back before him, and can walk up to him from there.
        assert!(
            world.map.walkable(FROM_THE_PIT),
            "{FROM_THE_PIT:?} hellfire {hellfire}"
        );
        let beside = step(GRAVE_KEEPER, Direction::South);
        assert!(reaches(&world.map, FROM_THE_PIT, beside));
        // His picture is the zombie's standing one: 8 ways, 11 frames.
        let zombie = assets.animation(&world.towners[keeper].data.sprite, Some(128));
        let zombie = zombie.unwrap();
        assert_eq!(zombie.groups.len(), 8);
        assert!(zombie.groups.iter().all(|g| g.len() == 11));
    }
}

#[test]
fn the_pit_is_a_closed_room_where_waves_come() {
    use d1_core::world::Pit;
    let Some(mut assets) = open() else { return };
    let mut world = World::load(&mut assets, Area::Pit, Arrival::Start, 3).unwrap();
    let start = world.player.square();
    assert!(world.map.walkable(start));
    // The way out opens on open floor the hero can walk to.
    let way_out = d1_core::dungeon::pit::passage();
    assert!(world.map.walkable(way_out));
    assert!(reaches(&world.map, start, way_out));
    assert!(world.stairs.is_empty() && world.towners.is_empty());
    // The first wave comes after the rest, around the hero.
    let came = (0..400).any(|_| world.tick() == Some(WorldEvent::WaveBegins));
    assert!(came);
    assert_eq!(world.pit.map(|p| p.wave), Some(1));
    assert!(!world.monsters.is_empty());
    // Every monster can reach the hero: the room is one open hall.
    for (_, m) in world.monsters.iter() {
        assert!(reaches(&world.map, m.square, start), "{:?}", m.square);
    }
    // No square of the room leads out.
    for y in 0..GRID_SIZE as i32 {
        for x in 0..GRID_SIZE as i32 {
            assert_eq!(world.way_out((x, y)), None);
        }
    }
    assert_eq!(Pit::depth_of(1), 1);
}

#[test]
fn the_test_start_puts_the_hero_next_to_diablo() {
    for hellfire in [false, true] {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let assets = if hellfire {
            Assets::open_hellfire(&dir)
        } else {
            Assets::open(&dir)
        };
        let Ok(mut assets) = assets else { return };
        let quests = Quests::new(9).of_hellfire(hellfire);
        let deepest = Area::Dungeon(dungeon::DIABLO_DEPTH);
        let mut world = World::load_with(&mut assets, deepest, Arrival::Start, 9, &quests).unwrap();
        world.keep_only_bosses();
        world.start_beside_boss();
        let diablo = world
            .monsters
            .iter()
            .find(|(_, m)| m.data().id == d1_core::monster::DIABLO)
            .map(|(_, m)| m.square)
            .expect("Diablo is there");
        let hero = world.player.square();
        assert!((hero.0 - diablo.0).abs().max((hero.1 - diablo.1).abs()) <= 4);
        assert!(reaches(&world.map, hero, diablo), "hellfire {hellfire}");
    }
}

#[test]
fn the_hardest_games_play_on_the_deepest_levels() {
    let Some(mut assets) = open() else { return };
    let mut quests = Quests::every();
    for difficulty in [
        d1_core::difficulty::Difficulty::Torment,
        d1_core::difficulty::Difficulty::Inferno,
    ] {
        quests.difficulty = difficulty;
        for depth in [4, 12, 16] {
            let area = Area::Dungeon(depth);
            let mut world =
                World::load_with(&mut assets, area, Arrival::Start, 7, &quests).unwrap();
            world.player.stats.immortal = true;
            assert!(world.monsters.iter().count() > 0, "{depth}");
            for (_, m) in world.monsters.iter() {
                assert!(m.life > 0 && m.max_life >= m.life, "{depth}");
                assert!(m.exp() > 0, "{depth}");
            }
            for _ in 0..600 {
                world.tick();
            }
        }
    }
}

#[test]
fn levels_5_9_and_13_have_a_way_to_town_and_the_mushroom_can_be_reached() {
    let Some(mut assets) = open() else { return };
    for depth in [5, 9, 13] {
        for seed in 0..SEEDS {
            let area = Area::Dungeon(depth);
            let down = Arrival::Stairs(Stairs::Town(depth));
            let world = World::load_with(&mut assets, area, down, seed, &Quests::every()).unwrap();
            let level = &world.map.level;
            let doors: HashSet<GridPos> = (world.objects.iter())
                .filter(|o| matches!(o.what, What::Door(_)))
                .map(|o| o.square)
                .collect();
            // Every square the hero can walk to, through the doors too.
            let mut seen = HashSet::from([world.player.square()]);
            let mut next = vec![world.player.square()];
            while let Some((x, y)) = next.pop() {
                for at in [(x + 1, y), (x, y + 1), (x - 1, y), (x, y - 1)] {
                    let open = Ground(level).walkable(at) || doors.contains(&at);
                    if open && seen.insert(at) {
                        next.push(at);
                    }
                }
            }
            let near = |(x, y): GridPos| {
                (-1..=1).any(|dx| (-1..=1).any(|dy| seen.contains(&(x + dx, y + dy))))
            };
            let up = (world.stairs.iter()).find(|s| s.1 == Stairs::Town(depth));
            let (up, _) = up.unwrap_or_else(|| panic!("no way to town: {depth}, {seed}"));
            assert!(seen.contains(up), "the way to town: {depth}, {seed}");
            if depth == 9 {
                let tome = d1_core::item_data::base("fungal_tome");
                let tome = world.items.iter().find(|i| i.item.base == tome);
                assert!(near(tome.expect("the tome").square), "the tome: {seed}");
                let patch = What::Quest(QuestThing::Holder("black_mushroom"));
                let patch = world.objects.iter().find(|o| o.what == patch);
                assert!(near(patch.expect("the patch").square), "the patch: {seed}");
            }
        }
    }
}
