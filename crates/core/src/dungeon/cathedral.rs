//! Cathedral levels (1–4): chambers joined by a hallway, rooms budding off
//! them, dividing walls with doors. See "Cathedral" in
//! `docs/mechanics/dungeons.md`.

// Tile names are kept as written in the docs (for example `HWallEnd`), which reads
// better than SHOUTING_CASE for a long list of wall shapes.
#![allow(non_upper_case_globals)]

use super::{
    Generated, Mask, Miniset, QuestPieces, RoomFix, Rooms, SetPiece, TO_ALL, TO_BOTTOM, TO_RIGHT,
    ThemeFacts, TileGrid, apply_rules, tile_to_pillar,
};
use crate::quest::QuestId;
use crate::rng::Rng;

use tile::*;

pub(super) const FACTS: ThemeFacts = ThemeFacts {
    fill_tile: Dirt,
    floor_tile: Floor,
    up_trigger: 128,
    down_triggers: &[114],
    town_triggers: &[],
    specials: &[
        (11, 1),
        (70, 1),
        (210, 1),
        (320, 1),
        (340, 1),
        (417, 1),
        (10, 2),
        (248, 2),
        (324, 2),
        (330, 2),
        (343, 2),
        (420, 2),
        (252, 3),
        (254, 4),
        (258, 5),
        (266, 6),
    ],
    specials_beside: &[],
};

/// Stairs up: on a straight interior wall with floor on both sides.
const STAIRS_UP: Miniset = Miniset {
    search: &[
        &[13, 13, 13, 13],
        &[2, 2, 2, 2],
        &[13, 13, 13, 13],
        &[13, 13, 13, 13],
    ],
    replace: &[
        &[0, 66, 6, 0],
        &[63, 64, 65, 0],
        &[0, 67, 68, 0],
        &[0, 0, 0, 0],
    ],
};

/// Stairs down: on open floor.
const STAIRS_DOWN: Miniset = Miniset {
    search: &[&[13, 13, 13, 13], &[13, 13, 13, 13], &[13, 13, 13, 13]],
    replace: &[&[62, 57, 58, 0], &[61, 59, 60, 0], &[0, 0, 0, 0]],
};

/// The entrance to the Poisoned Water Supply: on open floor.
const WATER_ENTRANCE: Miniset = Miniset {
    search: &[
        &[13, 13, 13, 13, 13, 13],
        &[13, 13, 13, 13, 13, 13],
        &[13, 13, 13, 13, 13, 13],
        &[13, 13, 13, 13, 13, 13],
        &[13, 13, 13, 13, 13, 13],
        &[13, 13, 13, 13, 13, 13],
    ],
    replace: &[
        &[0, 0, 0, 0, 0, 0],
        &[0, 202, 200, 200, 84, 0],
        &[0, 199, 203, 203, 83, 0],
        &[0, 85, 206, 80, 81, 0],
        &[0, 0, 134, 135, 0, 0],
        &[0, 0, 0, 0, 0, 0],
    ],
};

/// A candlestick in a floor corner.
const LAMP: Miniset = Miniset {
    search: &[&[13, 0], &[13, 13]],
    replace: &[&[129, 0], &[130, 128]],
};

/// Minisets are never placed with x or y at most this (see the docs).
const MIN_EDGE: i32 = 12;

/// A rectangle on the tile grid.
#[derive(Debug, Clone, Copy)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

/// Everything the generator tracks while working.
pub(super) struct Work {
    pub(super) tiles: TileGrid,
    /// Doors and stairs: later steps leave these alone.
    pub(super) protected: Mask,
    /// Inside the big chambers: no dividing walls there.
    chamber: Mask,
}

pub(super) fn generate(rng: &mut Rng, depth: u8, pieces: &QuestPieces) -> Generated {
    let min_area = match depth {
        1 => 533,
        2 => 693,
        _ => 761,
    };
    loop {
        let (mut work, set_piece) = lay_out_rooms(rng, min_area, pieces.set_piece.as_ref(), Floor);
        let mut rooms = Rooms::find(&work.tiles, Floor);
        let mut quest_entrances = Vec::new();
        if pieces.water_entrance {
            let Some(at) = WATER_ENTRANCE.place(&mut work.tiles, &work.protected, rng, MIN_EDGE)
            else {
                continue;
            };
            mark(&mut work.protected, at, WATER_ENTRANCE);
            // The entrance's lower half belongs to no room.
            rooms.clear_tiles(at.0, at.1 + 2, 5, 2);
            let (x, y) = tile_to_pillar(at.0, at.1);
            quest_entrances.push((QuestId::PoisonedWater, (x + 5, y + 6)));
        }
        let Some(up) = STAIRS_UP.place(&mut work.tiles, &work.protected, rng, MIN_EDGE) else {
            continue;
        };
        mark(&mut work.protected, up, STAIRS_UP);
        // Ogden's sign's set piece has the stairs down in it.
        let arrive_from_below = match set_piece {
            Some((QuestId::OgdensSign, at)) => {
                let (x, y) = tile_to_pillar(at.0, at.1);
                (x + 3, y + 11)
            }
            _ => {
                let Some(down) = STAIRS_DOWN.place(&mut work.tiles, &work.protected, rng, MIN_EDGE)
                else {
                    continue;
                };
                mark(&mut work.protected, down, STAIRS_DOWN);
                let (x, y) = tile_to_pillar(down.0, down.1);
                (x + 3, y + 3)
            }
        };
        if let Some((QuestId::KingLeoric, at)) = set_piece {
            let (x, y) = tile_to_pillar(at.0, at.1);
            quest_entrances.push((QuestId::KingLeoric, (x + 12, y + 7)));
        }
        rooms.fix(&work.tiles, &ROOM_FIXES);
        finish(&mut work, rng);
        let (ux, uy) = tile_to_pillar(up.0, up.1);
        return Generated {
            tiles: work.tiles,
            arrive_from_above: (ux + 3, uy + 4),
            arrive_from_below,
            arrive_from_town: None,
            rooms,
            set_piece_at: set_piece.map(|(_, at)| at),
            quest_entrances,
            gate_at: None,
            chambers: None,
        };
    }
}

/// The quest whose set piece stands in a level, and where.
type PlacedPiece = (QuestId, (i32, i32));

/// The level's rooms and walls, with at least `min_area` tiles of floor: a
/// quest's set piece `piece` stands in one of the chambers (its empty spots
/// become `floor`, or stay as they are if that is 0). The Crypt starts the
/// same way.
pub(super) fn lay_out_rooms(
    rng: &mut Rng,
    min_area: usize,
    piece: Option<&SetPiece>,
    floor: u8,
) -> (Work, Option<PlacedPiece>) {
    let (mask, layout) = loop {
        let (mask, layout) = lay_out(rng);
        if mask.count() >= min_area {
            break (mask, layout);
        }
    };
    let mut work = Work {
        tiles: walls_from_mask(&mask),
        protected: Mask::default(),
        chamber: Mask::default(),
    };
    add_chambers(&mut work, &layout);
    let set_piece = piece.map(|piece| {
        let at = pick_chamber(&layout, rng);
        piece.stamp(&mut work.tiles, &mut work.protected, at, floor);
        (piece.quest, at)
    });
    apply_rules(&mut work.tiles, FIX_PASS_1);
    apply_rules(&mut work.tiles, FIX_PASS_2);
    apply_rules(&mut work.tiles, FIX_PASS_3);
    add_dividing_walls(&mut work, rng);
    (work, set_piece)
}

/// Dirt walls whose pillars all belong to one room (see "Rooms" in
/// `docs/mechanics/lighting.md`).
pub(super) const ROOM_FIXES: [RoomFix; 5] = [
    RoomFix {
        tiles: &[DirtHwallEnd],
        when: Some(((0, -1), DirtHwall)),
        copies: TO_RIGHT,
    },
    RoomFix {
        tiles: &[DirtVwallEnd],
        when: Some(((1, 0), DirtVwall)),
        copies: TO_BOTTOM,
    },
    RoomFix {
        tiles: &[DirtHwall],
        when: None,
        copies: TO_RIGHT,
    },
    RoomFix {
        tiles: &[DirtVwall],
        when: None,
        copies: TO_BOTTOM,
    },
    RoomFix {
        tiles: &[VDirtCorner],
        when: None,
        copies: TO_ALL,
    },
];

/// Marks a placed miniset's tiles as protected.
fn mark(protected: &mut Mask, (x, y): (i32, i32), set: Miniset) {
    for (dy, row) in set.replace.iter().enumerate() {
        for (dx, &t) in row.iter().enumerate() {
            if t != 0 {
                protected.set(x + dx as i32, y + dy as i32, true);
            }
        }
    }
}

/// Which chambers exist and which way they run.
struct Layout {
    vertical: bool,
    chambers: [bool; 3],
}

/// Picks one of the chambers at random for a set piece; returns the tile
/// its set piece starts on (two tiles in from the chamber's corner).
fn pick_chamber(layout: &Layout, rng: &mut Rng) -> (i32, i32) {
    let have: Vec<usize> = (0..3).filter(|&c| layout.chambers[c]).collect();
    let chamber = have[rng.below(have.len() as u32) as usize];
    let along = [2, 16, 30][chamber];
    if layout.vertical {
        (16, along)
    } else {
        (along, 16)
    }
}

/// Rolls a floor mask: chambers, hallway and budding rooms.
fn lay_out(rng: &mut Rng) -> (Mask, Layout) {
    let mut mask = Mask::default();
    let vertical = rng.below(2) == 0;
    let mut chambers = [rng.below(2) != 0, rng.below(2) != 0, rng.below(2) != 0];
    if !chambers[0] || !chambers[2] {
        chambers[1] = true;
    }
    let swap = |r: Rect| {
        if vertical {
            Rect {
                x: r.y,
                y: r.x,
                w: r.h,
                h: r.w,
            }
        } else {
            r
        }
    };
    let rooms = [1, 15, 29].map(|x| {
        swap(Rect {
            x,
            y: 15,
            w: 10,
            h: 10,
        })
    });
    let mut hall = Rect {
        x: 1,
        y: 17,
        w: 38,
        h: 6,
    };
    if !chambers[0] {
        hall.x += 17;
        hall.w -= 17;
    }
    if !chambers[2] {
        hall.w -= 16;
    }
    let hall = swap(hall);
    for (room, &has) in rooms.iter().zip(&chambers) {
        if has {
            mask.fill(room.x, room.y, room.w, room.h);
        }
    }
    mask.fill(hall.x, hall.y, hall.w, hall.h);
    for (room, &has) in rooms.iter().zip(&chambers) {
        if has {
            bud_rooms(&mut mask, rng, *room, vertical);
        }
    }
    (mask, Layout { vertical, chambers })
}

/// Grows up to two rooms off `parent`, one on each side across `vertical`,
/// then lets each new room grow its own.
fn bud_rooms(mask: &mut Mask, rng: &mut Rng, parent: Rect, vertical: bool) {
    let vertical = vertical != (rng.below(4) == 0);
    let mut first = None;
    let mut size = (0, 0);
    let mut room = parent;
    for _ in 0..20 {
        let w = (rng.below(5) as i32 + 2) & !1;
        let h = (rng.below(5) as i32 + 2) & !1;
        size = (w, h);
        room = if vertical {
            Rect {
                x: parent.x - w,
                y: parent.y + parent.h / 2 - h / 2,
                w,
                h,
            }
        } else {
            Rect {
                x: parent.x + parent.w / 2 - w / 2,
                y: parent.y - h,
                w,
                h,
            }
        };
        // Keep a one-tile gap on the three sides away from the parent.
        let free = if vertical {
            mask.is_clear(room.x - 1, room.y - 1, w + 1, h + 2)
        } else {
            mask.is_clear(room.x - 1, room.y - 1, w + 2, h + 1)
        };
        if free {
            first = Some(room);
            break;
        }
    }
    if let Some(r) = first {
        mask.fill(r.x, r.y, r.w, r.h);
    }
    // The second room mirrors the first on the other side of the parent.
    let (w, h) = size;
    let second = if vertical {
        Rect {
            x: parent.x + parent.w,
            ..room
        }
    } else {
        Rect {
            y: parent.y + parent.h,
            ..room
        }
    };
    let second_free = if vertical {
        mask.is_clear(second.x, second.y - 1, w + 1, h + 2)
    } else {
        mask.is_clear(second.x - 1, second.y, w + 2, h + 1)
    };
    if second_free {
        mask.fill(second.x, second.y, w, h);
    }
    if let Some(r) = first {
        bud_rooms(mask, rng, r, !vertical);
    }
    if second_free {
        bud_rooms(mask, rng, second, !vertical);
    }
}

/// Turns the floor mask into floor, wall and dirt tiles (walls go on the
/// empty tile up or left of floor).
/// The pit's hall (our own): two of the Cathedral's pillared chambers
/// joined by the hallway's arches, with the usual decorations and lamps.
pub(super) fn arena(rng: &mut Rng) -> TileGrid {
    let mut mask = Mask::default();
    mask.fill(15, 15, 10, 10);
    mask.fill(29, 15, 10, 10);
    mask.fill(18, 17, 21, 6);
    let mut work = Work {
        tiles: walls_from_mask(&mask),
        protected: Mask::default(),
        chamber: Mask::default(),
    };
    let layout = Layout {
        vertical: false,
        chambers: [false, true, true],
    };
    add_chambers(&mut work, &layout);
    apply_rules(&mut work.tiles, FIX_PASS_1);
    apply_rules(&mut work.tiles, FIX_PASS_2);
    apply_rules(&mut work.tiles, FIX_PASS_3);
    finish(&mut work, rng);
    work.tiles
}

pub(super) fn walls_from_mask(mask: &Mask) -> TileGrid {
    let mut tiles = TileGrid::filled(Dirt);
    for (x, y) in TileGrid::positions() {
        if x == 39 || y == 39 {
            continue;
        }
        let east = mask.get(x + 1, y);
        let south = mask.get(x, y + 1);
        let south_east = mask.get(x + 1, y + 1);
        let tile = if mask.get(x, y) || (east && south && !south_east) {
            Floor
        } else if east && south && south_east {
            VCorner
        } else if south {
            HWall
        } else if east {
            VWall
        } else if south_east {
            DWall
        } else {
            Dirt
        };
        tiles.set(x, y, tile);
    }
    tiles
}

/// Stamps the chambers (floor, four pillars, arches toward the hallway) and
/// the arcades along the hallway.
fn add_chambers(work: &mut Work, layout: &Layout) {
    let v = layout.vertical;
    let at = |x: i32, y: i32| if v { (y, x) } else { (x, y) };
    let [c1, c2, c3] = layout.chambers;
    if c1 {
        chamber(work, at(0, 14), false, true, v);
    }
    if c2 {
        chamber(work, (14, 14), c1, c3, v);
    }
    if c3 {
        chamber(work, at(28, 14), true, false, v);
    }
    let hall1 = at(12, 18);
    let hall2 = at(26, 18);
    if c2 {
        if c1 {
            arcade(&mut work.tiles, hall1, 2, v);
        }
        if c3 {
            arcade(&mut work.tiles, hall2, 2, v);
        }
    } else {
        arcade(&mut work.tiles, hall1, 16, v);
    }
}

fn chamber(work: &mut Work, (x, y): (i32, i32), to_previous: bool, to_next: bool, v: bool) {
    let t = &mut work.tiles;
    // Along the chamber's wall: `k` steps along it at wall offset `w`.
    let mut wall = |w: i32, k: i32, tile: u8| {
        if v {
            t.set(x + k, y + w, tile)
        } else {
            t.set(x + w, y + k, tile)
        }
    };
    if to_previous {
        let (arch, end) = if v {
            (HArch, VArchEnd)
        } else {
            (VArch, HArchEnd)
        };
        let plain = if v { HWall } else { VWall };
        wall(0, 2, arch);
        wall(0, 3, arch);
        wall(0, 4, Corner);
        wall(0, 7, end);
        wall(0, 8, arch);
        wall(0, 9, plain);
    }
    if to_next {
        let (start, arch, end) = if v {
            (HArchVWall, HArch, HArchEnd)
        } else {
            (HWallVArch, VArch, VArchEnd)
        };
        wall(11, 2, start);
        wall(11, 3, arch);
        wall(11, 4, end);
        wall(11, 7, DArch);
        wall(11, 8, arch);
        let (cx, cy) = if v { (x + 9, y + 11) } else { (x + 11, y + 9) };
        if t.get(cx, cy) != DWall {
            t.set(cx, cy, HDirtCorner);
        }
    }
    for yy in 1..11 {
        for xx in 1..11 {
            work.tiles.set(x + xx, y + yy, Floor);
            work.chamber.set(x + xx, y + yy, true);
        }
    }
    for (px, py) in [(4, 4), (7, 4), (4, 7), (7, 7)] {
        work.tiles.set(x + px, y + py, Pillar);
    }
}

/// Two rows of arches along the hallway between chambers.
fn arcade(tiles: &mut TileGrid, (x, y): (i32, i32), length: i32, v: bool) {
    for k in 0..length {
        if v {
            tiles.set(x, y + k, VArch);
            tiles.set(x + 3, y + k, VArch);
        } else {
            tiles.set(x + k, y, HArch);
            tiles.set(x + k, y + 3, HArch);
        }
    }
}

/// Wall pieces a dividing wall may end at.
const WALL_ENDS: [u8; 13] = [
    Corner,
    DWall,
    DArch,
    VWallEnd,
    HWallEnd,
    VCorner,
    HCorner,
    DirtHwall,
    DirtVwall,
    VDirtCorner,
    HDirtCorner,
    DirtHwallEnd,
    DirtVwallEnd,
];

/// How long a dividing wall from `(x, y)` along `(dx, dy)` would be, if
/// one fits: a run of floor with floor on both sides, ending at a wall.
fn wall_length(work: &Work, (x, y): (i32, i32), (dx, dy): (i32, i32)) -> Option<i32> {
    let t = &work.tiles;
    let mut n = 1;
    while t.get(x + n * dx, y + n * dy) == Floor {
        let (px, py) = (x + n * dx, y + n * dy);
        let side_a = t.get(px - dy, py - dx);
        let side_b = t.get(px + dy, py + dx);
        if side_a != Floor
            || side_b != Floor
            || work.protected.get(px, py)
            || work.chamber.get(px, py)
        {
            break;
        }
        n += 1;
    }
    let end = t.get(x + n * dx, y + n * dy);
    (n > 1 && WALL_ENDS.contains(&end)).then_some(n)
}

/// Builds a dividing wall: `start` at `(x, y)`, then `length − 1` wall
/// tiles with one door, sometimes all arches or a fence.
fn build_wall(
    work: &mut Work,
    rng: &mut Rng,
    (x, y): (i32, i32),
    start: u8,
    length: i32,
    along_x: bool,
) {
    let (mut wall, mut door, mut start) = if along_x {
        (HWall, HDoor, start)
    } else {
        (VWall, VDoor, start)
    };
    match rng.below(4) {
        2 => {
            // Arches.
            let (arch, plain, from_d) = if along_x {
                (HArch, HWall, HArchVWall)
            } else {
                (VArch, VWall, HWallVArch)
            };
            wall = arch;
            door = arch;
            if start == plain {
                start = arch;
            } else if start == DWall {
                start = from_d;
            }
        }
        3 => {
            // Fence.
            let (fence, plain, from_d) = if along_x {
                (HFence, HWall, HFenceVWall)
            } else {
                (VFence, VWall, HWallVFence)
            };
            wall = fence;
            if start == plain {
                start = fence;
            } else if start == DWall {
                start = from_d;
            }
        }
        _ => {}
    }
    if rng.below(6) == 5 {
        door = if along_x { HArch } else { VArch };
    }
    let (dx, dy) = if along_x { (1, 0) } else { (0, 1) };
    work.tiles.set(x, y, start);
    for k in 1..length {
        work.tiles.set(x + k * dx, y + k * dy, wall);
    }
    let k = rng.below(length as u32 - 1) as i32 + 1;
    let (door_x, door_y) = (x + k * dx, y + k * dy);
    work.tiles.set(door_x, door_y, door);
    if door == HDoor || door == VDoor {
        work.protected.set(door_x, door_y, true);
    }
}

/// Splits rooms with walls grown from existing wall corners and ends.
fn add_dividing_walls(work: &mut Work, rng: &mut Rng) {
    for (x, y) in TileGrid::positions() {
        if work.protected.get(x, y) || work.chamber.get(x, y) {
            continue;
        }
        // (tile that may start a wall, along x?, start tile)
        let tries: [(u8, bool, u8); 6] = [
            (Corner, true, HWall),
            (Corner, false, VWall),
            (VWallEnd, true, DWall),
            (HWallEnd, false, DWall),
            (HWall, true, HWall),
            (VWall, false, VWall),
        ];
        for (from, along_x, start) in tries {
            if work.tiles.get(x, y) != from {
                continue;
            }
            let dir = if along_x { (1, 0) } else { (0, 1) };
            if let Some(n) = wall_length(work, (x, y), dir) {
                build_wall(work, rng, (x, y), start, n, along_x);
            }
        }
    }
}

/// Dirt edges, corner fixes, decorations, shadows, lamps and floor variety.
fn finish(work: &mut Work, rng: &mut Rng) {
    let t = &mut work.tiles;
    for y in 0..39 {
        for x in 0..39 {
            let right = t.get(x + 1, y);
            let below = t.get(x, y + 1);
            let tile = t.get(x, y);
            let new = match tile {
                HDirtCorner if right != DirtVwall || below != DirtHwall => DirtCorner2,
                DirtVwall if right != DirtVwall => DirtVWall2,
                DirtVwallEnd if right != DirtVwall => DirtVWallEnd2,
                DirtHwall if below != DirtHwall => DirtHWall2,
                DirtHwallEnd if below != DirtHwall => DirtHWallEnd2,
                _ => tile,
            };
            t.set(x, y, new);
        }
    }
    for y in 1..39 {
        for x in 1..39 {
            let tile = t.get(x, y);
            if tile == HCorner
                && !work.protected.get(x, y)
                && t.get(x - 1, y) == Floor
                && t.get(x, y - 1) == VWall
            {
                t.set(x, y, VCorner);
            }
            if t.get(x, y) == DirtCorner2 && t.get(x + 1, y) == Floor && t.get(x, y + 1) == VWall {
                t.set(x, y, HArchEnd);
            }
            if t.get(x, y) == DirtCorner2 && t.get(x, y + 1) == Floor && t.get(x + 1, y) == HWall {
                t.set(x, y, VArchEnd);
            }
        }
    }
    decorate(work, rng);
    add_shadows(work);
    let lamps = rng.below(5) + 5;
    for _ in 0..lamps {
        LAMP.place(&mut work.tiles, &work.protected, rng, MIN_EDGE);
    }
    for (x, y) in TileGrid::positions() {
        if work.tiles.get(x, y) == Floor && !work.protected.get(x, y) {
            match rng.below(3) {
                1 => work.tiles.set(x, y, Floor22),
                2 => work.tiles.set(x, y, Floor23),
                _ => {}
            }
        }
    }
}

/// Gives one in four tiles a random decorated version of itself.
fn decorate(work: &mut Work, rng: &mut Rng) {
    let t = &mut work.tiles;
    for (x, y) in TileGrid::positions() {
        if rng.below(4) != 0 {
            continue;
        }
        let base = DECORATIONS
            .get(usize::from(t.get(x, y)))
            .copied()
            .unwrap_or(0);
        if base == 0 || work.protected.get(x, y) {
            continue;
        }
        let variants: Vec<u8> = (0..DECORATIONS.len() as u8)
            .filter(|&i| DECORATIONS[usize::from(i)] == base)
            .collect();
        let mut pick = variants[rng.below(16) as usize % variants.len()];
        // Two-tile decorations need a matching neighbour.
        if pick == VWall4 && y > 0 {
            let above = t.get(x, y - 1);
            if DECORATIONS[usize::from(above)] != VWall2 || work.protected.get(x, y - 1) {
                pick = VWall2;
            } else {
                t.set(x, y - 1, VWall5);
            }
        }
        if pick == HWall4 && x + 1 < super::DUN_SIZE {
            let right = t.get(x + 1, y);
            if DECORATIONS[usize::from(right)] != HWall2 || work.protected.get(x + 1, y) {
                pick = HWall2;
            } else {
                t.set(x + 1, y, HWall5);
            }
        }
        t.set(x, y, pick);
    }
}

/// Darkens floor and walls next to pillars and arches with shadow tiles.
fn add_shadows(work: &mut Work) {
    super::apply_shadows(&mut work.tiles, &work.protected, &BASE_TYPES, &SHADOWS);
    let t = &mut work.tiles;
    const FENCES: [u8; 6] = [
        DFence,
        VFenceEnd,
        VFence,
        HWallVFence,
        HArchVFence,
        HArchVDoor,
    ];
    for y in 1..super::DUN_SIZE {
        for x in 1..super::DUN_SIZE {
            if work.protected.get(x - 1, y) || !FENCES.contains(&t.get(x, y)) {
                continue;
            }
            let swap = match t.get(x - 1, y) {
                Floor12 => Floor14,
                HArchShadow => HArchShadow2,
                HWallShadow => HWallShadow2,
                _ => continue,
            };
            t.set(x - 1, y, swap);
        }
    }
}

/// First fix-up scan: wall ends and dirt edges next to floor.
const FIX_PASS_1: &[(u8, (i32, i32), u8, u8)] = &[
    (HWall, (1, 0), Dirt, DirtHwallEnd),
    (Floor, (1, 0), Dirt, DirtHwall),
    (Floor, (1, 0), HWall, HWallEnd),
    (VWallEnd, (1, 0), Dirt, DirtVwallEnd),
    (VWall, (0, 1), Dirt, DirtVwallEnd),
    (Floor, (0, 1), VWall, VWallEnd),
    (Floor, (0, 1), Dirt, DirtVwall),
];

/// Second fix-up scan: corners where walls and dirt edges meet.
const FIX_PASS_2: &[(u8, (i32, i32), u8, u8)] = &[
    (Floor, (1, 0), DirtVwall, HDirtCorner),
    (Floor, (1, 0), Dirt, VDirtCorner),
    (HWallEnd, (1, 0), Dirt, DirtHwallEnd),
    (Floor, (1, 0), DirtVwallEnd, HDirtCorner),
    (DirtVwall, (1, 0), Dirt, VDirtCorner),
    (HWall, (1, 0), DirtVwall, HDirtCorner),
    (DirtVwall, (1, 0), VWall, VWallEnd),
    (HWallEnd, (1, 0), DirtVwall, HDirtCorner),
    (HWall, (1, 0), VWall, VWallEnd),
    (Corner, (1, 0), Dirt, DirtVwallEnd),
    (HDirtCorner, (1, 0), VWall, VWallEnd),
    (HWallEnd, (1, 0), VWall, VWallEnd),
    (HWallEnd, (1, 0), DirtVwallEnd, HDirtCorner),
    (DWall, (1, 0), VCorner, HCorner),
    (HWallEnd, (1, 0), Floor, HCorner),
    (HWall, (1, 0), DirtVwallEnd, HDirtCorner),
    (HWall, (1, 0), Floor, HCorner),
    (DirtHwallEnd, (-1, 0), Dirt, DirtVwall),
    (DirtVwall, (-1, 0), DirtHwallEnd, HDirtCorner),
    (VWallEnd, (-1, 0), Dirt, DirtVwallEnd),
    (VWallEnd, (-1, 0), DirtHwallEnd, HDirtCorner),
    (VWall, (0, 1), HWall, HWallEnd),
    (VWallEnd, (0, 1), DirtHwall, HDirtCorner),
    (DirtHwall, (0, 1), HWall, HWallEnd),
    (VWallEnd, (0, 1), HWall, HWallEnd),
    (HDirtCorner, (0, 1), HWall, HWallEnd),
    (VWallEnd, (0, 1), Dirt, DirtVwallEnd),
    (VWallEnd, (0, 1), Floor, VCorner),
    (VWall, (0, 1), Floor, VCorner),
    (Floor, (0, 1), VCorner, HCorner),
    (VWallEnd, (0, -1), Dirt, HWallEnd),
    (HWallEnd, (0, -1), DirtVwallEnd, HDirtCorner),
    (DirtHwall, (0, -1), DirtVwallEnd, HDirtCorner),
];

/// Third fix-up scan.
const FIX_PASS_3: &[(u8, (i32, i32), u8, u8)] = &[
    (DWall, (0, 1), HWall, HWallEnd),
    (HWall, (1, 0), DirtVwall, HDirtCorner),
    (DirtHwall, (0, 1), Dirt, VDirtCorner),
];

/// Cathedral tile numbers (TIL entries counting from 1). Names say what the
/// tile shows: H = wall along x, V = wall along y, D = the corner post
/// where both meet, "End" = where a wall stops.
#[allow(non_upper_case_globals, dead_code)]
pub(super) mod tile {
    pub const VWall: u8 = 1;
    pub const HWall: u8 = 2;
    pub const Corner: u8 = 3;
    pub const DWall: u8 = 4;
    pub const DArch: u8 = 5;
    pub const VWallEnd: u8 = 6;
    pub const HWallEnd: u8 = 7;
    pub const HArchEnd: u8 = 8;
    pub const VArchEnd: u8 = 9;
    pub const HArchVWall: u8 = 10;
    pub const VArch: u8 = 11;
    pub const HArch: u8 = 12;
    pub const Floor: u8 = 13;
    pub const HWallVArch: u8 = 14;
    pub const Pillar: u8 = 15;
    pub const VCorner: u8 = 16;
    pub const HCorner: u8 = 17;
    pub const DirtHwall: u8 = 18;
    pub const DirtVwall: u8 = 19;
    pub const VDirtCorner: u8 = 20;
    pub const HDirtCorner: u8 = 21;
    pub const Dirt: u8 = 22;
    pub const DirtHwallEnd: u8 = 23;
    pub const DirtVwallEnd: u8 = 24;
    pub const VDoor: u8 = 25;
    pub const HDoor: u8 = 26;
    pub const HFenceVWall: u8 = 27;
    pub const HDoorVDoor: u8 = 28;
    pub const DFence: u8 = 29;
    pub const VDoorEnd: u8 = 30;
    pub const HDoorEnd: u8 = 31;
    pub const VFenceEnd: u8 = 32;
    pub const VArchEnd2: u8 = 33;
    pub const HArchVWall2: u8 = 34;
    pub const VFence: u8 = 35;
    pub const HFence: u8 = 36;
    pub const HWallVFence: u8 = 37;
    pub const HArchVFence: u8 = 38;
    pub const HArchVDoor: u8 = 39;
    pub const HArchVWall3: u8 = 40;
    pub const DWall2: u8 = 41;
    pub const HWallVArch2: u8 = 42;
    pub const DWall3: u8 = 43;
    pub const EntranceStairs: u8 = 64;
    pub const VWall2: u8 = 79;
    pub const HWall2: u8 = 80;
    pub const DWall4: u8 = 82;
    pub const VWallEnd2: u8 = 84;
    pub const VWall4: u8 = 89;
    pub const VWall5: u8 = 90;
    pub const HWall4: u8 = 91;
    pub const HWall5: u8 = 92;
    pub const VWall8: u8 = 100;
    pub const Floor12: u8 = 139;
    pub const Floor13: u8 = 140;
    pub const Floor14: u8 = 141;
    pub const Floor15: u8 = 142;
    pub const Floor16: u8 = 143;
    pub const Floor17: u8 = 144;
    pub const Floor18: u8 = 145;
    pub const VWall17: u8 = 146;
    pub const VArch5: u8 = 147;
    pub const HWallShadow: u8 = 148;
    pub const HArchShadow: u8 = 149;
    pub const Floor19: u8 = 150;
    pub const Floor20: u8 = 151;
    pub const Floor21: u8 = 152;
    pub const HArchShadow2: u8 = 153;
    pub const HWallShadow2: u8 = 154;
    pub const Floor22: u8 = 162;
    pub const Floor23: u8 = 163;
    pub const DirtHWall2: u8 = 199;
    pub const DirtVWall2: u8 = 200;
    pub const DirtCorner2: u8 = 202;
    pub const DirtHWallEnd2: u8 = 204;
    pub const DirtVWallEnd2: u8 = 205;
}

/// Shadow patterns: (trigger, up-left, up, left, new up-left, new up, new left); 0 = any / keep.
#[rustfmt::skip]
const SHADOWS: [[u8; 7]; 37] = [
    [ HWallEnd,   Floor, 0,     Floor, Floor17,     0,       Floor15     ],
    [ VCorner,    Floor, 0,     Floor, Floor17,     0,       Floor15     ],
    [ Pillar,     Floor, 0,     Floor, Floor18,     0,       Floor15     ],
    [ DArch,      Floor, Floor, Floor, Floor21,     Floor13, Floor12     ],
    [ DArch,      Floor, VWall, Floor, Floor16,     VWall17, Floor12     ],
    [ DArch,      Floor, Floor, HWall, Floor16,     Floor13, HWallShadow ],
    [ DArch,      0,     VWall, HWall, 0,           VWall17, HWallShadow ],
    [ DArch,      Floor, VArch, Floor, Floor16,     VArch5,  Floor12     ],
    [ DArch,      Floor, Floor, HArch, Floor16,     Floor13, HArchShadow ],
    [ DArch,      Floor, VArch, HArch, Floor19,     VArch5,  HArchShadow ],
    [ DArch,      Floor, VWall, HArch, Floor16,     VWall17, HArchShadow ],
    [ DArch,      Floor, VArch, HWall, Floor16,     VArch5,  HWallShadow ],
    [ VArchEnd,   Floor, Floor, Floor, Floor17,     Floor13, Floor15     ],
    [ VArchEnd,   Floor, VWall, Floor, Floor17,     VWall17, Floor15     ],
    [ VArchEnd,   Floor, VArch, Floor, Floor20,     VArch5,  Floor15     ],
    [ HArchEnd,   Floor, 0,     Floor, Floor17,     0,       Floor12     ],
    [ HArchEnd,   Floor, 0,     HArch, Floor16,     0,       HArchShadow ],
    [ HArchEnd,   0,     0,     HWall, 0,           0,       HWallShadow ],
    [ VArch,      0,     0,     Floor, 0,           0,       Floor12     ],
    [ VArch,      Floor, 0,     Floor, Floor12,     0,       Floor12     ],
    [ VArch,      HWall, 0,     Floor, HWallShadow, 0,       Floor12     ],
    [ VArch,      HArch, 0,     Floor, HArchShadow, 0,       Floor12     ],
    [ VArch,      Floor, VArch, HArch, Floor12,     0,       HArchShadow ],
    [ HWallVArch, 0,     0,     Floor, 0,           0,       Floor12     ],
    [ HWallVArch, Floor, 0,     Floor, Floor12,     0,       Floor12     ],
    [ HWallVArch, HWall, 0,     Floor, HWallShadow, 0,       Floor12     ],
    [ HWallVArch, HArch, 0,     Floor, HArchShadow, 0,       Floor12     ],
    [ HWallVArch, Floor, VArch, HArch, Floor12,     0,       HArchShadow ],
    [ HArchVWall, 0,     Floor, 0,     0,           Floor13, 0           ],
    [ HArchVWall, Floor, Floor, 0,     Floor13,     Floor13, 0           ],
    [ HArchVWall, 0,     VWall, 0,     0,           VWall17, 0           ],
    [ HArchVWall, Floor, VArch, 0,     Floor13,     VArch5,  0           ],
    [ HArch,      0,     Floor, 0,     0,           Floor13, 0           ],
    [ HArch,      Floor, Floor, 0,     Floor13,     Floor13, 0           ],
    [ HArch,      0,     VWall, 0,     0,           VWall17, 0           ],
    [ HArch,      Floor, VArch, 0,     Floor13,     VArch5,  0           ],
    [ Corner,     Floor, VArch, HArch, Floor19,     0,       0           ],
];

/// Each tile's plain base kind (0 = none), used to find shadow patterns.
#[rustfmt::skip]
const BASE_TYPES: [u8; 207] = [
	0,
	VWall, HWall, Corner, DWall, DArch, VWallEnd, HWallEnd, HArchEnd, VArchEnd,
	HArchVWall, VArch, HArch, Floor, HWallVArch, Pillar, VCorner, HCorner,
	0, 0, 0, 0, 0, 0, 0,
	VWall, HWall, HArchVWall, DWall, DArch, VWallEnd, HWallEnd, HArchEnd,
	VArchEnd, HArchVWall, VArch, HArch, HWallVArch, DArch, HWallVArch,
	HArchVWall, DWall, HWallVArch, DWall, DArch,
	0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
	0, 0, 0, 0, 0, 0, 0, 0, 0,
	VWall, HWall, Corner, DWall, VWall, VWallEnd, HWallEnd, VCorner, HCorner,
	HWall, VWall, VWall, HWall, HWall, VWall, VWall, HWall, HWall, HWall, HWall,
	HWall, VWall, VWall, VArch, VWall, Floor, Floor, Floor, VWall, HWall, VWall,
	HWall, VWall, HWall, VWall, HWall, HWall, HWall, HWall, HArch,
	0, 0,
	VArch, VWall, VArch, VWall, Floor,
	0, 0, 0, 0, 0, 0, 0,
	Floor, Floor, Floor, Floor, Floor, Floor, Floor, Floor, Floor, Floor, Floor,
	Floor, Floor, VWall, VArch, HWall, HArch, Floor, Floor, Floor, HArch, HWall,
	VWall, HWall, HWall, DWall, HWallVArch, DWall, HArchVWall, Floor, Floor,
	DWall, DWall, VWall, VWall, DWall, HWall, HWall, Floor, Floor, Floor, Floor,
	VDoor, HDoor, HDoorVDoor, VDoorEnd, HDoorEnd, DWall2, DWall3, HArchVWall3,
	DWall2, HWallVArch2, DWall3, VDoor, DWall2, DWall3, HDoorVDoor, HDoorVDoor,
	VWall, HWall, VDoor, HDoor, Dirt, Dirt, VDoor, HDoor,
	0, 0, 0, 0, 0, 0, 0, 0
];

/// Each tile's undecorated version (0 = can't be decorated). Tiles sharing
/// a value are decorated variants of each other.
#[rustfmt::skip]
const DECORATIONS: [u8; 207] = [
	0,
	VWall, HWall, Corner, DWall, DArch, VWallEnd, HWallEnd, HArchEnd, VArchEnd,
	HArchVWall, VArch, HArch, Floor, HWallVArch, Pillar, VCorner, HCorner,
	0, 0, 0, 0, 0, 0, 0,
	VDoor, HDoor,
	0,
	HDoorVDoor,
	0,
	VDoorEnd, HDoorEnd,
	0, 0, 0, 0, 0, 0, 0, 0,
	HArchVWall3, DWall2, HWallVArch2, DWall3,
	0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
	0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
	VWall2, HWall2,
	0,
	DWall4,
	0, 0, 0, 0, 0, 0,
	VWall2,
	0,
	HWall2,
	0, 0,
	VWall2, HWall2,
	0,
	HWall, HWall, HWall, VWall, VWall, VArch, VDoor, Floor, Floor, Floor, VWall,
	HWall, VWall, HWall, VWall, HWall, VWall, HWall, HWall, HWall, HWall, HArch,
	0, 0,
	VArch, VWall, VArch, VWall, Floor,
	0, 0, 0, 0, 0, 0, 0,
	Floor, Floor, Floor, Floor, Floor, Floor,
	0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
	0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
	0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
];
