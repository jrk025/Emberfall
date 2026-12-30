//! Building Tristram's layout (see "The town" in `docs/mechanics/levels.md`).

use d1_formats::{Dun, MegaTiles, PillarFlags};

use crate::dungeon::{CRYPT_DEPTH, NEST_DEPTH, Stairs};
use crate::level::{GridPos, Level, LevelChange};

mod entrances;

/// The town's sector maps and the pillar position of each one's top-left.
pub const SECTORS: [(&str, GridPos); 4] = [
    ("levels\\towndata\\sector1s.dun", (46, 46)),
    ("levels\\towndata\\sector2s.dun", (46, 0)),
    ("levels\\towndata\\sector3s.dun", (0, 46)),
    ("levels\\towndata\\sector4s.dun", (0, 0)),
];

/// Pillar placed everywhere before the sectors (the area around the town).
const BACKGROUND_PILLAR: u16 = 426;
/// Pillar used for tile number 0 inside a sector.
const EMPTY_TILE_PILLAR: u16 = 218;

/// Town pillars that get an extra sprite from `towns.cel` drawn over them:
/// (pillar number, sprite number counting from 1). Data from Diablo.
const SPECIALS: [(u16, u8); 15] = [
    (359, 1),
    (357, 2),
    (128, 6),
    (129, 7),
    (127, 8),
    (116, 9),
    (156, 10),
    (157, 11),
    (155, 12),
    (161, 13),
    (159, 14),
    (213, 15),
    (211, 16),
    (216, 17),
    (215, 18),
];

/// One of the town's ways down into the dungeon besides the Cathedral's
/// door (see "Ways down" in `docs/mechanics/levels.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Way {
    /// The dungeon level it leads to.
    pub depth: u8,
    /// The square that leads down.
    pub stairs: GridPos,
    /// Where a hero stands who has come up.
    pub arrival: GridPos,
    /// What it is called.
    pub name: &'static str,
}

/// The town's other ways down. The last two are Hellfire's.
pub const WAYS: [Way; 5] = [
    Way {
        depth: 5,
        stairs: (49, 21),
        arrival: (49, 22),
        name: "Catacombs",
    },
    Way {
        depth: 9,
        stairs: (17, 69),
        arrival: (18, 69),
        name: "Caves",
    },
    Way {
        depth: 13,
        stairs: (41, 80),
        arrival: (41, 81),
        name: "Hell",
    },
    Way {
        depth: NEST_DEPTH,
        stairs: (80, 62),
        arrival: (79, 62),
        name: "Nest",
    },
    Way {
        depth: CRYPT_DEPTH,
        stairs: (36, 24),
        arrival: (36, 25),
        name: "Crypt",
    },
];

/// The pillars (first and last of each run) that show the town's way
/// `stairs` down: a click on any of
/// them is meant for it.
pub fn stairs_pillars(stairs: Stairs) -> &'static [(u16, u16)] {
    match stairs {
        Stairs::Down => &[(714, 715), (718, 720), (722, 726)],
        Stairs::Town(5) => &[(1170, 1178), (1180, 1180), (1182, 1182), (1184, 1184)],
        Stairs::Town(9) => &[(1198, 1219)],
        Stairs::Town(13) => &[(1239, 1254)],
        Stairs::Town(NEST_DEPTH) => &[(1306, 1309)],
        Stairs::Town(CRYPT_DEPTH) => &[(1330, 1337)],
        _ => &[],
    }
}

/// The way that leads to dungeon level `depth`, if any does.
pub fn way_to(depth: u8) -> Option<&'static Way> {
    WAYS.iter().find(|way| way.depth == depth)
}

/// The tiles that cover the first three ways while they are closed: the
/// tile and where its top-left pillar goes.
fn covers(depth: u8) -> Vec<(GridPos, usize)> {
    match depth {
        5 => vec![((48, 20), 320)],
        9 => vec![((16, 68), 332), ((16, 70), 331)],
        13 => (36..46).map(|x| ((x, 78), x as usize % 4 + 1)).collect(),
        _ => Vec::new(),
    }
}

/// The town as it is built.
#[derive(Debug, Clone)]
pub struct Town {
    /// Its layout with all other ways down closed.
    pub level: Level,
    /// What changes when one opens: the level it leads to and the pillars.
    pub ways: Vec<(u8, Vec<LevelChange>)>,
}

/// Closes the ways of the town `level` (they are in its maps), for a game
/// with or without Hellfire.
fn close_ways(mut level: Level, til: &MegaTiles, hellfire: bool) -> Town {
    let open = level.clone();
    for way in WAYS {
        for ((x, y), tile) in covers(way.depth) {
            let Some(pillars) = til.tiles.get(tile - 1) else {
                continue;
            };
            for (i, &pillar) in (0..).zip(pillars) {
                let at = (x + i % 2, y + i / 2);
                level.set_pillar(at, pillar);
                level.set_special(at, special_of(pillar));
            }
        }
    }
    let mut ways: Vec<(u8, Vec<LevelChange>)> = WAYS
        .iter()
        .filter(|way| way.depth < NEST_DEPTH)
        .map(|way| {
            let covered: Vec<GridPos> = covers(way.depth)
                .into_iter()
                .flat_map(|((x, y), _)| [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)])
                .collect();
            let mut changes = open.changes_since(&level);
            changes.retain(|(at, ..)| covered.contains(at));
            (way.depth, changes)
        })
        .collect();
    if hellfire {
        for (depth, pillars) in [
            (NEST_DEPTH, entrances::NEST),
            (CRYPT_DEPTH, entrances::CRYPT),
        ] {
            for &(at, closed, _) in pillars {
                level.set_pillar(at, closed);
                level.set_special(at, special_of(closed));
            }
            let opened = pillars
                .iter()
                .map(|&(at, _, open)| (at, open, special_of(open)));
            ways.push((depth, opened.collect()));
        }
    }
    Town { level, ways }
}

/// The sprite drawn over a town pillar (0: none).
fn special_of(pillar: u16) -> u8 {
    let special = SPECIALS.iter().find(|(p, _)| *p == pillar);
    special.map_or(0, |&(_, special)| special)
}

/// Builds the town from its four sector maps (in [`SECTORS`] order), the
/// town TIL tiles and SOL flags.
pub fn build(sectors: &[Dun; 4], til: &MegaTiles, flags: Vec<PillarFlags>) -> Level {
    let mut level = Level::filled(BACKGROUND_PILLAR, flags);
    for (dun, (_, at)) in sectors.iter().zip(SECTORS) {
        level.place_dun(dun, at, til, Some(EMPTY_TILE_PILLAR));
    }
    let size = crate::level::GRID_SIZE as i32;
    for y in 0..size {
        for x in 0..size {
            let special = level.pillar((x, y)).map_or(0, special_of);
            level.set_special((x, y), special);
        }
    }
    level
}

/// Loads the town's files from the game data and builds its layout, for a
/// game with or without Hellfire (which has more tiles).
pub fn load(assets: &mut d1_assets::Assets, hellfire: bool) -> d1_assets::Result<Town> {
    let mut sectors = Vec::with_capacity(4);
    for (name, _) in SECTORS {
        sectors.push(assets.dun(name)?);
    }
    let sectors: [Dun; 4] = sectors.try_into().expect("four sectors");
    let (til, sol) = if hellfire {
        ("nlevels\\towndata\\town.til", "nlevels\\towndata\\town.sol")
    } else {
        ("levels\\towndata\\town.til", "levels\\towndata\\town.sol")
    };
    let til = assets.mega_tiles(til)?;
    let flags = assets.pillar_flags(sol)?;
    Ok(close_ways(build(&sectors, &til, flags), &til, hellfire))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sectors_land_in_their_corners_and_specials_are_marked() {
        // One-tile sectors whose only tile is tile 1 (= pillars 359, 1, 2, 3).
        let til = MegaTiles {
            tiles: vec![[359, 1, 2, 3]],
        };
        let one = Dun {
            width: 1,
            height: 1,
            tiles: vec![1],
            layers: vec![],
        };
        let sectors = [one.clone(), one.clone(), one.clone(), one];
        let town = build(&sectors, &til, vec![]);
        for (_, (x, y)) in SECTORS {
            assert_eq!(town.pillar((x, y)), Some(359));
            assert_eq!(town.special((x, y)), Some(1));
            assert_eq!(town.pillar((x + 1, y + 1)), Some(3));
        }
        assert_eq!(town.pillar((20, 20)), Some(BACKGROUND_PILLAR));
        assert_eq!(town.pillar((111, 111)), Some(BACKGROUND_PILLAR));
    }
}
