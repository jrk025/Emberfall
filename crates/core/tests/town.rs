//! Golden test: build the real town from `DIABDAT.MPQ` and check facts known
//! from the original game. Skipped when the archive is missing (for example on CI).

use std::path::Path;

use d1_assets::Assets;
use d1_core::town;

#[test]
fn real_town_start_and_spawn_squares_are_walkable() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let Ok(mut assets) = Assets::open(&dir) else {
        eprintln!("skipping: assets/DIABDAT.MPQ not found");
        return;
    };
    let level = town::load(&mut assets, false).unwrap().level;

    // Where a new game starts, and the multiplayer spawn squares around it
    // (DevilutionX town.cpp / multi.cpp): all must be walkable ground.
    let spawns = [
        (75, 68),
        (77, 70),
        (75, 70),
        (77, 68),
        (76, 69),
        (75, 69),
        (76, 68),
        (77, 69),
        (76, 70),
    ];
    for pos in spawns {
        assert!(!level.flags(pos).solid(), "{pos:?} is solid");
    }

    // The town has walls (houses), and some of the special overlay pillars.
    let all: Vec<(i32, i32)> = (0..96).flat_map(|y| (0..96).map(move |x| (x, y))).collect();
    let solid = all.iter().filter(|&&p| level.flags(p).solid()).count();
    let specials = all.iter().filter(|&&p| level.special(p).is_some()).count();
    eprintln!("town: {solid} solid pillars, {specials} specials");
    assert!(solid > 500 && solid < 96 * 96 / 2);
    assert!(specials > 0);
}

#[test]
fn real_townspeople_match_their_sprites_and_can_be_reached() {
    use d1_core::towners::town_people;
    use d1_core::world::{World, WorldEvent};

    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let Ok(mut assets) = Assets::open(&dir) else {
        eprintln!("skipping: assets/DIABDAT.MPQ not found");
        return;
    };
    let level = town::load(&mut assets, false).unwrap().level;
    let people = town_people(false);

    for p in &people {
        // The data file's frame counts match the real sprites.
        let anim = assets.animation(&p.sprite, Some(p.width)).unwrap();
        let groups = if p.directional { 8 } else { 1 };
        assert_eq!(anim.groups.len(), groups, "{}", p.name);
        for g in &anim.groups {
            assert_eq!(g.len() as u32, p.frames, "{}", p.name);
        }
        // They have open ground next to them. (Not necessarily under them:
        // Griswold stands on a square the original data marks as solid,
        // behind the counter of his forge.)
        let (x, y) = p.square;
        let open = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)))
            .any(|s| s != p.square && !level.flags(s).solid());
        assert!(open, "{} is walled in", p.name);
    }

    // From the start square the player can walk up to every one of them.
    for (i, p) in people.iter().enumerate() {
        let mut world = World::town(level.clone(), people.clone(), (75, 68), 1);
        world.talk_to(i);
        let talked = (0..20 * 60 * 2).find_map(|_| world.tick());
        assert_eq!(
            talked,
            Some(WorldEvent::Talk(i)),
            "couldn't reach {}",
            p.name
        );
    }
}
