//! Checks `data/monsters.ron` against the game data: every animation in the
//! table exists, with 8 directions and at least the listed frame count.
//! Only types Diablo uses are checked (levels 1–16, quest bosses, the golem
//! and Diablo); Hellfire's files aren't in DIABDAT.MPQ. Skipped when
//! `assets/DIABDAT.MPQ` isn't there.

use std::path::Path;

use d1_assets::Assets;
use d1_core::monster_data::{MonsterKind, monster_kinds};

/// Types placed by quests and spells rather than by level.
const SPECIAL: [&str; 4] = ["skeleton_king", "the_butcher", "golem", "the_dark_lord"];

fn open() -> Option<Assets> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let assets = Assets::open(&dir).ok();
    if assets.is_none() {
        eprintln!("skipping: assets/DIABDAT.MPQ not found");
    }
    assets
}

#[test]
fn monster_sprites_match_the_table() {
    let Some(mut assets) = open() else { return };
    let used = |kind: &&MonsterKind| {
        (1..=16).any(|depth| kind.appears_on(depth)) || SPECIAL.contains(&kind.id.as_str())
    };
    let checked = check_sprites(&mut assets, monster_kinds().iter().filter(used));
    assert!(checked > 400, "only {checked} animations checked");
}

#[test]
fn hellfires_monster_sprites_match_the_table() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let Ok(mut assets) = Assets::open_hellfire(&dir) else {
        eprintln!("skipping: Hellfire's archives not found");
        return;
    };
    let bosses = ["hork_demon", "hell_bug", "na_krul"];
    let used = |kind: &&MonsterKind| {
        (17..=24).any(|depth| kind.appears_on(depth)) || bosses.contains(&kind.id.as_str())
    };
    let checked = check_sprites(&mut assets, monster_kinds().iter().filter(used));
    assert!(checked > 130, "only {checked} animations checked");
}

/// Checks the pictures of `kinds`. Returns how many animations they have.
fn check_sprites<'a>(assets: &mut Assets, kinds: impl Iterator<Item = &'a MonsterKind>) -> usize {
    let mut checked = 0;
    for kind in kinds {
        for (index, anim) in kind.animations().into_iter().enumerate() {
            let Some(anim) = anim else { continue };
            let file = kind.sprite_file(index);
            let animation = assets
                .animation(&file, Some(kind.width))
                .unwrap_or_else(|e| panic!("{}: {file}: {e}", kind.id));
            // 8 directions; the golem's death has only one (it always
            // falls facing south).
            let groups = animation.groups.len();
            assert!(
                groups == 8 || groups == 1,
                "{}: {file}: {groups} groups",
                kind.id
            );
            for group in &animation.groups {
                assert!(
                    group.len() as u32 >= anim.frames,
                    "{}: {file} has {} frames, the table plays {}",
                    kind.id,
                    group.len(),
                    anim.frames
                );
            }
            checked += 1;
        }
        if let Some(trn) = kind.recolor_file() {
            assets
                .translation(&trn)
                .unwrap_or_else(|e| panic!("{}: {trn}: {e}", kind.id));
        }
    }
    checked
}

#[test]
fn every_level_gets_monsters_out_of_sight_of_the_stairs() {
    use d1_core::world::{Area, Arrival, World};
    let Some(mut assets) = open() else { return };
    for depth in 1..=16 {
        let world = World::load(&mut assets, Area::Dungeon(depth), Arrival::Start, 42).unwrap();
        let count = world.monsters.len();
        assert!(count >= 20, "level {depth}: only {count} monsters");
        // Quest monsters may come from deeper (the Warlord's steel lords).
        let (mut quest_kinds, _) = d1_core::spawn::quest_kinds(depth, &world.quests);
        let dungeon = world.dungeon.as_ref().unwrap();
        quest_kinds.extend(dungeon.map_monsters.iter().map(|&(kind, _)| kind));
        for (_, m) in world.monsters.iter() {
            assert!(
                !world.vision.is_visible(m.square),
                "level {depth}: a {} waits in sight of the start",
                m.data().name
            );
            assert!(
                m.data().appears_on(depth) || quest_kinds.contains(&m.kind),
                "level {depth}: a {}",
                m.data().name
            );
        }
    }
}

#[test]
fn diablo_stays_when_only_the_bosses_are_kept() {
    use d1_core::world::{Area, Arrival, World};
    let Some(mut assets) = open() else { return };
    let mut world = World::load(&mut assets, Area::Dungeon(16), Arrival::Start, 1).unwrap();
    let before: Vec<&str> = world
        .monsters
        .values()
        .map(|m| m.data().id.as_str())
        .collect();
    assert!(
        before.contains(&"the_dark_lord"),
        "level 16 has Diablo: {before:?}"
    );
    world.keep_only_bosses();
    let left: Vec<&str> = world
        .monsters
        .values()
        .map(|m| m.data().id.as_str())
        .collect();
    assert!(left.contains(&"the_dark_lord"), "Diablo stays: {left:?}");
}
