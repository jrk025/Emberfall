//! Hellfire's levels, objects and ways in, built from its own archives.
//! Skipped when they aren't in `assets` (or `assets/hellfire`).

use std::path::Path;

use d1_assets::Assets;
use d1_core::character::Class;
use d1_core::dungeon::Stairs;
use d1_core::item::Item;
use d1_core::level::GridPos;
use d1_core::object::{QuestThing, What};
use d1_core::object_data::object_tables;
use d1_core::path::{Terrain, find_path};
use d1_core::player::Player;
use d1_core::quest::{QuestId, Quests, Status, na_krul};
use d1_core::rng::Rng;
use d1_core::town::WAYS;
use d1_core::world::{Area, Arrival, World, WorldEvent};

/// Hellfire's archives, with DevilutionX's own from `reference` when it
/// isn't beside them (it has the room of Na-Krul).
fn open() -> Option<Assets> {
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

fn quests() -> Quests {
    Quests::every().of_hellfire(true)
}

fn load(assets: &mut Assets, area: Area, seed: u64, quests: &Quests) -> World {
    World::load_with(assets, area, Arrival::Start, seed, quests).unwrap()
}

#[test]
fn new_objects_have_the_pictures_the_table_promises() {
    let Some(mut assets) = open() else { return };
    for o in &object_tables().objects {
        let pictures = assets
            .animation(&o.path(), Some(o.width))
            .unwrap_or_else(|e| panic!("{}: {e}", o.id));
        let there = pictures.groups[0].len() as u32;
        let last = o.frame.max(o.frames);
        assert!(there >= last, "{}: {there} of {last} frames", o.id);
    }
}

#[test]
fn the_town_has_five_more_ways_down_that_open() {
    let Some(mut assets) = open() else { return };
    let closed = load(&mut assets, Area::Town, 1, &quests());
    for way in WAYS {
        assert!(
            closed.stairs_at(way.stairs).is_none(),
            "{} is closed",
            way.name
        );
        let mut open = quests();
        open.open_way(way.depth);
        let world = load(&mut assets, Area::Town, 1, &open);
        let stairs = Some(Stairs::Town(way.depth));
        assert_eq!(world.stairs_at(way.stairs), stairs, "{}", way.name);
        let start = world.player.square();
        for at in [way.arrival, way.stairs] {
            let walked = find_path(&world.map, start, at)
                .into_iter()
                .fold(start, d1_core::path::step);
            assert_eq!(walked, at, "the way to the {}", way.name);
        }
    }
}

#[test]
fn the_levels_have_their_monsters_objects_and_bosses() {
    let Some(mut assets) = open() else { return };
    for depth in 17..=24 {
        for seed in 0..6 {
            let world = load(&mut assets, Area::Dungeon(depth), seed, &quests());
            let what = format!("level {depth} seed {seed}");
            assert!(world.monsters.len() >= 20, "{what}: monsters");
            let boss = match depth {
                19 => Some("hork_demon"),
                20 => Some("the_defiler"),
                24 => Some("na_krul"),
                _ => None,
            };
            if let Some(boss) = boss {
                let found = world
                    .monsters
                    .values()
                    .filter(|m| m.unique_data().is_some_and(|u| u.id == boss));
                assert_eq!(found.count(), 1, "{what}: {boss}");
            }
            let ids = |id: &str| world.objects.iter().filter(|o| o.data().id == id).count();
            if depth <= 20 {
                assert!(ids("pod") + ids("explosive_pod") > 0, "{what}: pods");
            } else {
                assert!(ids("urn") + ids("explosive_urn") > 0, "{what}: urns");
            }
            let pages = [0, 1, 2, 2, 3][usize::from(depth.saturating_sub(20))];
            assert_eq!(ids("crypt_book"), pages, "{what}: books");
            let notes = world.items.iter().filter(|i| i.item.name.contains("Note"));
            let expected = usize::from((21..=23).contains(&depth));
            assert_eq!(notes.count(), expected, "{what}: notes");
            for o in &world.objects {
                let solid = world.map.level.flags(o.square).solid();
                let door = matches!(o.what, What::Door(_));
                let on_wall = o.data().id.contains("trap");
                assert!(solid == door || on_wall, "{what}: {}", o.data().id);
            }
        }
    }
}

/// The square where the hero can stand by Na-Krul's books, and his own.
fn na_krul(world: &World) -> GridPos {
    let boss = world.monsters.values().find(|m| m.data().id == "na_krul");
    boss.expect("he is there").square
}

#[test]
fn na_krul_is_shut_in_until_his_books_or_the_lever_free_him() {
    let Some(mut assets) = open() else { return };
    for seed in 0..10 {
        for by_books in [true, false] {
            let mut world = load(&mut assets, Area::Dungeon(24), seed, &quests());
            let at = na_krul(&world);
            let start = world.player.square();
            let beside = |world: &World| {
                let ground = OpenDoors(world);
                let end = find_path(&ground, start, at)
                    .into_iter()
                    .fold(start, d1_core::path::step);
                d1_core::monster::distance(end, at) <= 1
            };
            assert!(!beside(&world), "seed {seed}: shut in");
            let thing = |wanted: QuestThing| {
                move |world: &World| {
                    let found = world.objects.iter();
                    let mut found = found.map(|o| o.what == What::Quest(wanted));
                    found.position(|here| here).expect("it is there")
                }
            };
            let strong = world.monsters.values().find(|m| m.data().id == "na_krul");
            let life = strong.unwrap().life;
            if by_books {
                // Out of order nothing happens.
                for page in [7, 6, 8, 6, 7] {
                    let index = thing(QuestThing::CryptBook { page })(&world);
                    operate(&mut world, index);
                    assert_ne!(world.quests.status(QuestId::NaKrul), Status::Done);
                }
                let index = thing(QuestThing::CryptBook { page: 8 })(&world);
                operate(&mut world, index);
                assert_eq!(world.quests.get(QuestId::NaKrul).step, na_krul::WEAKENED);
            } else {
                let index = thing(QuestThing::NaKrulLever)(&world);
                operate(&mut world, index);
            }
            assert_eq!(world.quests.status(QuestId::NaKrul), Status::Done);
            let boss = world.monsters.values().find(|m| m.data().id == "na_krul");
            let now = boss.unwrap().life;
            assert_eq!(now, if by_books { life / 2 } else { life });
            assert!(beside(&world), "seed {seed}: the way is open");
        }
    }
}

/// The ground of a level as if every door stood open.
struct OpenDoors<'a>(&'a World);

impl Terrain for OpenDoors<'_> {
    fn walkable(&self, at: GridPos) -> bool {
        let level = &self.0.map.level;
        let mut doors = self.0.objects.iter();
        !level.flags(at).solid() || doors.any(|o| o.square == at && matches!(o.what, What::Door(_)))
    }

    fn wall(&self, at: GridPos) -> bool {
        !self.walkable(at)
    }
}

/// Puts the hero next to object `index` and has them use it.
fn operate(world: &mut World, index: usize) {
    let (x, y) = world.objects[index].square;
    let next = (-1..=1)
        .flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)))
        .find(|&p| world.map.walkable(p) && world.map.monster_on(p).is_none())
        .expect("room next to it");
    world.player = Player::new(next);
    world.player.stats.life = 1 << 20;
    world.operate(index);
    // Monsters nearby may hit the hero first: wait until it is done.
    for _ in 0..600 {
        let read = matches!(world.tick(), Some(WorldEvent::Read(_)));
        let lever = world.objects[index].what == What::Quest(QuestThing::NaKrulLever);
        if read || lever && world.objects[index].used {
            return;
        }
    }
    panic!("object {index} was not used");
}

#[test]
fn the_bomb_and_the_map_open_the_nest_and_the_crypt() {
    let Some(mut assets) = open() else { return };
    let mut dice = Rng::new(5);
    for (id, by, depth, quest) in [
        ("rune_bomb", (79, 62), 17, QuestId::FarmersOrchard),
        ("cathedral_map", (36, 25), 21, QuestId::GraveMatters),
    ] {
        let mut world = load(&mut assets, Area::Town, 1, &quests());
        assert!(world.map.walkable(by), "{id}: the hero can stand there");
        let item = Item::quest_item(id, &mut dice);
        assert!(!world.opens_way(&item), "{id}: not by the fountain");
        world.drop_item(item.clone(), by).unwrap();
        assert!(world.items.is_empty(), "{id} is used up");
        assert_eq!(world.quests.status(quest), Status::Done);
        assert!(world.quests.way_is_open(depth));
        let open = world.stairs.iter().any(|s| s.1 == Stairs::Town(depth));
        assert!(open, "{id} opens the way to level {depth}");
    }
}

#[test]
fn the_nest_and_the_crypt_glow_and_their_lights_are_dim() {
    use d1_core::light::{BLACK, LightMap};
    let Some(mut assets) = open() else { return };
    for depth in [17, 21] {
        let world = load(&mut assets, Area::Dungeon(depth), 3, &quests());
        let mut map = LightMap::new(BLACK);
        world.light(&mut map, 1.0);
        let hero = world.player.square();
        assert!(map.get(hero) > 0, "level {depth}: the hero's light is dim");
        let size = d1_core::level::GRID_SIZE as i32;
        let far_lit = (0..size)
            .flat_map(|y| (0..size).map(move |x| (x, y)))
            .filter(|&at| d1_core::monster::distance(at, hero) > 20 && map.get(at) < BLACK)
            .count();
        assert!(
            far_lit > 50,
            "level {depth}: only {far_lit} glowing pillars far off"
        );
    }
}

#[test]
fn a_boss_can_be_left_alone_to_try_out() {
    let Some(mut assets) = open() else { return };
    let mut world = load(&mut assets, Area::Dungeon(24), 1, &quests());
    world.keep_only_bosses();
    let left: Vec<&str> = world
        .monsters
        .values()
        .map(|m| m.data().id.as_str())
        .collect();
    assert_eq!(left, ["na_krul"]);
    let size = d1_core::level::GRID_SIZE as i32;
    let taken = (0..size)
        .flat_map(|y| (0..size).map(move |x| (x, y)))
        .filter(|&p| world.map.monster_on(p).is_some())
        .count();
    assert_eq!(taken, 1, "only his square is taken");
}

/// The books of the Crypt show the words their voices say: Hellfire's
/// program has them, if it is beside Hellfire's archives.
#[test]
fn the_crypts_books_show_what_is_said() {
    let Some(mut assets) = open() else { return };
    if assets.spoken_text("sfx\\hellfire\\naratr6.wav").is_none() {
        eprintln!("skipping: hellfire.exe not found");
        return;
    }
    let books = ["book4", "book5", "book6", "book7", "book8", "book9"];
    let spells = ["booka", "bookb", "bookc"];
    for id in books.iter().chain(&spells) {
        let line = d1_core::speech::speech(id);
        for class in [Class::Warrior, Class::Rogue, Class::Sorcerer, Class::Monk] {
            let text = assets.spoken_text(&line.voice.path(class));
            let text = text.unwrap_or_else(|| panic!("{id} has no words for {class:?}"));
            assert!(text.len() > 10, "{id}: {text}");
        }
    }
    // Diablo's own lines are still found.
    assert!(assets.spoken_text("sfx\\towners\\storyt01.wav").is_some());
}

/// On first coming to levels 17 and 19 the Defiler speaks, with its text
/// box, as the original does.
#[test]
fn the_defiler_speaks_on_levels_17_and_19() {
    let Some(mut assets) = open() else { return };
    for (depth, line) in [(17, "defiler1"), (19, "defiler3")] {
        let mut world = load(&mut assets, Area::Dungeon(depth), 1, &quests());
        world.clear_monsters();
        world.arrived();
        let said = (0..120).find_map(|_| match world.tick() {
            Some(WorldEvent::MonsterSays(said)) => Some(said),
            _ => None,
        });
        assert_eq!(said, Some(line), "level {depth}");
    }
}

/// The Cathedral Map's picture, shown when the map is right-clicked, fills
/// the classic view above the panel.
#[test]
fn the_cathedral_maps_picture_can_be_read() {
    let Some(mut assets) = open() else { return };
    let picture = assets
        .animation("items\\map\\mapztown.cel", Some(640))
        .unwrap();
    let image = &picture.groups[0][0];
    assert_eq!((image.width, image.height), (640, 352));
}
