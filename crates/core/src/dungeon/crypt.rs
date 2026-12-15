//! Crypt levels (21–24, from Hellfire): the Cathedral's rooms with other
//! walls, more and more broken the deeper they lie. See "Crypt" in
//! `docs/mechanics/dungeons.md`.

use super::cathedral::{self, tile};
use super::{Generated, Miniset, QuestPieces, Rooms, TileGrid, swap_some, tile_to_pillar};
use super::{Mask, ThemeFacts, caves};
use crate::rng::Rng;

use tile::{Dirt, Floor, HCorner, VCorner, VWall};

pub(super) const FACTS: ThemeFacts = ThemeFacts {
    fill_tile: Dirt,
    floor_tile: Floor,
    up_trigger: 157,
    down_triggers: &[125],
    town_triggers: &[(183, 21)],
    specials: &[(76, 1), (79, 2)],
    specials_beside: &[],
};

/// The smallest floor area (in tiles) a level may have.
const MIN_FLOOR: usize = 761;

/// Where stairs up fit: a wall with two rows of dirt behind it.
const BY_THE_WALL: &[&[u8]] = &[
    &[22, 22, 22, 22],
    &[22, 22, 22, 22],
    &[2, 2, 2, 2],
    &[13, 13, 13, 13],
    &[13, 13, 13, 13],
];

const STAIRS_UP: Miniset = Miniset {
    search: BY_THE_WALL,
    replace: &[
        &[0, 54, 23, 0],
        &[0, 53, 18, 0],
        &[55, 56, 57, 0],
        &[58, 59, 60, 0],
        &[0, 0, 0, 0],
    ],
};

/// The way up to town, on the first level.
const STAIRS_TOWN: Miniset = Miniset {
    search: BY_THE_WALL,
    replace: &[
        &[0, 62, 23, 0],
        &[0, 61, 18, 0],
        &[63, 64, 65, 0],
        &[66, 67, 68, 0],
        &[0, 0, 0, 0],
    ],
};

/// Stairs down: on open floor.
const STAIRS_DOWN: Miniset = Miniset {
    search: &[
        &[13, 13, 13, 13],
        &[13, 13, 13, 13],
        &[13, 13, 13, 13],
        &[13, 13, 13, 13],
        &[13, 13, 13, 13],
    ],
    replace: &[
        &[0, 0, 52, 0],
        &[0, 48, 51, 0],
        &[0, 47, 50, 0],
        &[45, 46, 49, 0],
        &[0, 0, 0, 0],
    ],
};

/// A wall along y that a row of coffins looks out of.
const LONG_WALL_Y: Miniset = Miniset {
    search: &[&[1], &[1], &[1]],
    replace: &[&[91], &[90], &[89]],
};
/// The same along x.
const LONG_WALL_X: Miniset = Miniset {
    search: &[&[2, 2, 2]],
    replace: &[&[94, 93, 92]],
};

/// Open floor around a tile.
const OPEN_FLOOR: &[&[u8]] = &[&[13, 13, 13], &[13, 13, 13], &[13, 13, 13]];
/// A hole with fire in it.
const FIRE_PIT: Miniset = Miniset {
    search: OPEN_FLOOR,
    replace: &[&[0, 0, 0], &[0, 101, 0], &[0, 0, 0]],
};
/// What stands about on open floor: five kinds of pillars and a star.
const ON_OPEN_FLOOR: [Miniset; 6] = [
    Miniset {
        search: OPEN_FLOOR,
        replace: &[&[0, 0, 0], &[0, 167, 0], &[0, 0, 0]],
    },
    Miniset {
        search: OPEN_FLOOR,
        replace: &[&[0, 0, 0], &[0, 168, 0], &[0, 0, 0]],
    },
    Miniset {
        search: OPEN_FLOOR,
        replace: &[&[0, 0, 0], &[0, 169, 0], &[0, 0, 0]],
    },
    Miniset {
        search: OPEN_FLOOR,
        replace: &[&[0, 0, 0], &[0, 170, 0], &[0, 0, 0]],
    },
    Miniset {
        search: OPEN_FLOOR,
        replace: &[&[0, 0, 0], &[0, 171, 0], &[0, 0, 0]],
    },
    Miniset {
        search: OPEN_FLOOR,
        replace: &[&[0, 0, 0], &[0, 172, 0], &[0, 0, 0]],
    },
];

/// Statues in the walls, and walls with arches: (tile, look, percent).
const STATUES: [(u8, u8, i32); 6] = [
    (1, 199, 10),
    (1, 201, 10),
    (2, 200, 10),
    (2, 202, 10),
    (11, 95, 95),
    (12, 96, 95),
];
/// Other looks of the walls and floors made by the steps before.
const SECOND_LOOKS: [(u8, u8); 26] = [
    (11, 185),
    (12, 187),
    (11, 186),
    (12, 188),
    (89, 173),
    (89, 174),
    (90, 175),
    (90, 176),
    (91, 177),
    (91, 178),
    (92, 179),
    (92, 180),
    (92, 181),
    (92, 182),
    (92, 183),
    (92, 184),
    (98, 189),
    (98, 190),
    (97, 191),
    (15, 192),
    (99, 193),
    (99, 194),
    (100, 195),
    (101, 196),
    (101, 197),
    (101, 198),
];
/// The last of the tiles with a cracked, a broken and a leaking look.
const LAST_WITH_DAMAGE: u8 = 17;
/// How far behind a tile its cracked look is in the tile file.
const CRACKED: u8 = 111;
/// ...its broken look.
const BROKEN: u8 = 128;
/// ...its leaking look.
const LEAKING: u8 = 145;

/// Dirt tiles with a wall edge, and their smooth looks: (tile, look).
const DIRT_EDGES: [(u8, u8); 5] = [(19, 83), (21, 85), (23, 87), (24, 88), (18, 82)];

/// One kind of shadow: the tiles that throw it, and the floor tile's new
/// look left of them, up left and above (0 = none).
type Shadow = (&'static [u8], [u8; 3]);

const SHADOWS: [Shadow; 13] = [
    (&[5, 116, 133], [203, 204, 205]),
    (&[7, 118, 135, 152, 15, 17, 126, 128, 160], [206, 207, 0]),
    (
        &[8, 119, 136, 153, 14, 125, 142, 159, 11, 156, 95, 185, 186],
        [203, 204, 0],
    ),
    (&[9, 120, 154], [206, 207, 205]),
    (&[12, 123, 10, 121, 138, 155], [0, 0, 205]),
    (&[96, 187], [0, 0, 208]),
    (&[122], [211, 212, 0]),
    (&[137], [213, 214, 205]),
    (&[139], [215, 216, 0]),
    (&[140, 157], [0, 0, 217]),
    (&[143, 145], [213, 214, 0]),
    (&[150], [203, 204, 217]),
    (&[162, 192, 167], [209, 210, 0]),
];

pub(super) fn generate(rng: &mut Rng, depth: u8, pieces: &QuestPieces) -> Generated {
    let first = super::leads_to_town(depth);
    loop {
        let (mut work, set_piece) =
            cathedral::lay_out_rooms(rng, MIN_FLOOR, pieces.set_piece.as_ref(), 0);
        let mut rooms = Rooms::find(&work.tiles, Floor);
        let up = if first { STAIRS_TOWN } else { STAIRS_UP };
        let (tiles, protected) = (&mut work.tiles, &mut work.protected);
        let Some(up) = up.place_protected(tiles, protected, rng, -1) else {
            continue;
        };
        let down = if super::is_bottom(depth) {
            None
        } else {
            let down = STAIRS_DOWN.place_protected(tiles, protected, rng, -1);
            if down.is_none() {
                continue;
            }
            down
        };
        rooms.fix(tiles, &cathedral::ROOM_FIXES);
        finish(tiles, protected, rng);
        decorate(tiles, protected, rng, depth);
        let (ux, uy) = tile_to_pillar(up.0, up.1);
        let up = (ux + 3, uy + 5);
        return Generated {
            tiles: work.tiles,
            arrive_from_above: up,
            arrive_from_below: down.map_or(up, |(x, y)| {
                let (x, y) = tile_to_pillar(x, y);
                (x + 3, y + 7)
            }),
            arrive_from_town: first.then_some(up),
            rooms,
            set_piece_at: set_piece.map(|(_, at)| at),
            quest_entrances: Vec::new(),
            gate_at: None,
            chambers: None,
        };
    }
}

/// Smooth dirt, whole corners, statues and long walls, pits of fire and
/// the first shadows: what all four levels have.
fn finish(tiles: &mut TileGrid, protected: &Mask, rng: &mut Rng) {
    for (x, y) in TileGrid::positions() {
        let tile = tiles.get(x, y);
        if let Some(&(_, smooth)) = DIRT_EDGES.iter().find(|(t, _)| *t == tile) {
            tiles.set(x, y, smooth);
        }
        if tile == HCorner
            && !protected.get(x, y)
            && tiles.get(x - 1, y) == Floor
            && tiles.get(x, y - 1) == VWall
        {
            tiles.set(x, y, VCorner);
        }
    }
    swap_some(&STATUES, tiles, protected, rng);
    caves::scatter(&LONG_WALL_Y, 100, tiles, protected, rng);
    caves::scatter(&LONG_WALL_X, 100, tiles, protected, rng);
    caves::scatter(&FIRE_PIT, 60, tiles, protected, rng);
    add_shadows(tiles, protected);
}

/// How much is broken on a level, and what else it shows.
fn decorate(tiles: &mut TileGrid, protected: &Mask, rng: &mut Rng, depth: u8) {
    // Percent of cracked, broken and leaking tiles.
    let damage = |tiles: &mut TileGrid, rng: &mut Rng, percents: [i32; 3]| {
        for (behind, percent) in [CRACKED, BROKEN, LEAKING].into_iter().zip(percents) {
            for tile in 1..=LAST_WITH_DAMAGE {
                swap_some(&[(tile, tile + behind, percent)], tiles, protected, rng);
            }
        }
        add_shadows(tiles, protected);
    };
    // Percent of other floors, of second looks and of things on the floor.
    let looks = |tiles: &mut TileGrid, rng: &mut Rng, [floor, second, open]: [i32; 3]| {
        for look in 97..=100 {
            swap_some(&[(Floor, look, floor)], tiles, protected, rng);
        }
        for (tile, look) in SECOND_LOOKS {
            swap_some(&[(tile, look, second)], tiles, protected, rng);
        }
        for set in &ON_OPEN_FLOOR {
            caves::scatter(set, open, tiles, protected, rng);
        }
        for look in 163..=166 {
            swap_some(&[(Floor, look, open)], tiles, protected, rng);
        }
    };
    match depth {
        0..=21 => {
            damage(tiles, rng, [30, 15, 5]);
            looks(tiles, rng, [10, 5, 20]);
        }
        22 => {
            looks(tiles, rng, [10, 10, 20]);
            damage(tiles, rng, [30, 20, 10]);
        }
        23 => {
            looks(tiles, rng, [10, 15, 30]);
            damage(tiles, rng, [30, 20, 15]);
        }
        _ => {
            looks(tiles, rng, [10, 20, 30]);
            damage(tiles, rng, [30, 20, 20]);
        }
    }
}

/// Darkens plain floor next to pillars, arches and wall ends.
fn add_shadows(tiles: &mut TileGrid, protected: &Mask) {
    for (x, y) in TileGrid::positions().filter(|&(x, y)| x > 0 && y > 0) {
        let tile = tiles.get(x, y);
        let Some((_, looks)) = SHADOWS.iter().find(|(by, _)| by.contains(&tile)) else {
            continue;
        };
        for (at, &look) in [(x - 1, y), (x - 1, y - 1), (x, y - 1)].iter().zip(looks) {
            if look != 0 && tiles.get(at.0, at.1) == Floor && !protected.get(at.0, at.1) {
                tiles.set(at.0, at.1, look);
            }
        }
    }
}
