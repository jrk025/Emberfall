//! Hell levels (13–16): one quarter of the map is laid out as rooms
//! growing out of each other in mirrored pairs, joined to the middle, then
//! mirrored into all four quarters, so every Hell level is symmetric. See
//! "Hell" in `docs/mechanics/dungeons.md`.

use super::hell_data::{BASE_KIND, FIX_PASSES, FixRule, GATE, STAIRS_DOWN, STAIRS_UP};
use super::{
    DUN_SIZE, DiabloChambers, Generated, Mask, Miniset, QuestPieces, RoomFix, Rooms, TO_ALL,
    TO_BOTTOM, TO_RIGHT, ThemeFacts, TileGrid, pillar_to_tile, roll, tile_to_pillar,
};
use crate::quest::QuestId;
use crate::rng::Rng;

pub(super) const FACTS: ThemeFacts = ThemeFacts {
    fill_tile: SOLID,
    floor_tile: FLOOR,
    up_trigger: 82,
    // Stairs down, and the open pentagram on level 15.
    down_triggers: &[119, 369],
    town_triggers: &[(421, 13)],
    specials: &[],
    specials_beside: &[],
};

/// Open floor.
const FLOOR: u8 = 6;
/// Nothing: outside the level.
const SOLID: u8 = 30;
/// Size of one quarter of the map (the part that is laid out).
const HALF: i32 = DUN_SIZE / 2;
/// The quarter must have at least this many floor squares.
const MIN_QUARTER_AREA: usize = 173;

/// The way up to town on level 13.
const TO_TOWN: Miniset = Miniset {
    search: &[
        &[6, 6, 6, 6],
        &[6, 6, 6, 6],
        &[6, 6, 6, 6],
        &[6, 6, 6, 6],
        &[6, 6, 6, 6],
    ],
    replace: &[
        &[0, 0, 0, 0],
        &[134, 136, 133, 0],
        &[135, 132, 131, 130],
        &[0, 0, 129, 0],
        &[0, 0, 0, 0],
    ],
};

pub(super) fn generate(rng: &mut Rng, depth: u8, pieces: &QuestPieces) -> Generated {
    // The Warlord of Blood's room is the first room, 11×11.
    let piece = pieces.set_piece.as_ref();
    loop {
        let (quarter, first) = loop {
            let (quarter, first) = lay_out_quarter(rng, depth, piece.is_some());
            if quarter.count() >= MIN_QUARTER_AREA {
                break (quarter, first);
            }
        };
        let Some(mut floor) = join_to_middle(quarter, rng) else {
            continue;
        };
        mirror(&mut floor);
        let mut tiles = tiles_from_floor(&floor);
        for pass in FIX_PASSES {
            apply_fixes(&mut tiles, pass);
        }
        let mut protected = Mask::default();
        let mut keep_out = Mask::default();
        if piece.is_some() {
            protected.fill(first.x + 1, first.y + 1, first.w, first.h);
            keep_out.fill(first.x + 1, first.y + 1, first.w + 1, first.h + 1);
        }
        // Level 16: the four corner rooms (the first room and its
        // mirrors) are kept for Diablo's chambers.
        let chambers = pieces.diablo.as_ref().map(|diablo| {
            let (x, y) = (first.x, first.y);
            for (cx, cy) in [(x, y), (DUN_SIZE - 14 - x, y), (x, DUN_SIZE - 14 - y)] {
                protected.fill(cx, cy, 14, 14);
            }
            protected.fill(DUN_SIZE - 14 - x, DUN_SIZE - 14 - y, 14, 14);
            (diablo, DiabloChambers::places((x, y)))
        });
        add_dividing_walls(&mut tiles, &protected, rng);
        let mut rooms = Rooms::find(&tiles, FLOOR);
        rooms.fix(&tiles, &ROOM_FIXES);
        let set_piece_at = piece.map(|piece| {
            let at = (first.x + 1, first.y + 1);
            piece.stamp(&mut tiles, &mut protected, at, FLOOR);
            at
        });
        if let Some((diablo, places)) = chambers {
            for (chamber, &at) in diablo.opened.iter().zip(&places) {
                chamber.stamp(&mut tiles, &mut protected, at, FLOOR);
            }
        }

        let mut stairs_mask = protected.clone();
        stairs_mask.add(&keep_out);
        let Some(up) = STAIRS_UP.place_protected(&mut tiles, &mut stairs_mask, rng, -1) else {
            continue;
        };
        STAIRS_UP.protect(&mut protected, up);
        let (ux, uy) = tile_to_pillar(up.0, up.1);
        let arrive_from_above = (ux + 6, uy + 6);
        let mut arrive_from_town = None;
        if pieces.shortcut {
            let Some(at) = TO_TOWN.place_protected(&mut tiles, &mut stairs_mask, rng, -1) else {
                continue;
            };
            TO_TOWN.protect(&mut protected, at);
            let (x, y) = tile_to_pillar(at.0, at.1);
            arrive_from_town = Some((x + 6, y + 6));
        }
        let mut gate_at = None;
        let mut quest_entrances = Vec::new();
        let arrive_from_below = match (depth, set_piece_at) {
            (16, _) => arrive_from_above,
            // The Warlord's room has the stairs down in it.
            (_, Some(at)) => {
                let (x, y) = tile_to_pillar(at.0, at.1);
                (x + 7, y + 7)
            }
            (15, _) => {
                let Some(gate) = GATE.place_protected(&mut tiles, &mut stairs_mask, rng, -1) else {
                    continue;
                };
                GATE.protect(&mut protected, gate);
                gate_at = Some(gate);
                // Lazarus's red portal opens on the pentagram's top point.
                let (x, y) = tile_to_pillar(gate.0 + 1, gate.1 + 1);
                quest_entrances.push((QuestId::Lazarus, (x, y)));
                let (gx, gy) = tile_to_pillar(gate.0, gate.1);
                (gx + 6, gy + 5)
            }
            _ => {
                let Some(down) = STAIRS_DOWN.place_protected(&mut tiles, &mut stairs_mask, rng, -1)
                else {
                    continue;
                };
                STAIRS_DOWN.protect(&mut protected, down);
                let (dx, dy) = tile_to_pillar(down.0, down.1);
                (dx + 7, dy + 5)
            }
        };

        // Some floor variants have a solid object on them; keep them off
        // the squares where the player arrives.
        for arrival in [arrive_from_above, arrive_from_below]
            .into_iter()
            .chain(arrive_from_town)
        {
            let (x, y) = pillar_to_tile(arrival);
            protected.set(x, y, true);
        }
        fix_wall_joints(&mut tiles);
        add_shadows(&mut tiles);
        fix_outer_corners(&mut tiles);
        protected.add(&keep_out);
        vary_tiles(&mut tiles, &protected, rng);
        return Generated {
            tiles,
            arrive_from_above,
            arrive_from_below,
            arrive_from_town,
            rooms,
            set_piece_at,
            quest_entrances,
            gate_at,
            chambers: chambers.map(|(_, places)| places),
        };
    }
}

/// Walls whose pillars all belong to one room, and the openings of the
/// dividing walls (see "Rooms" in `docs/mechanics/lighting.md`).
const ROOM_FIXES: [RoomFix; 7] = [
    RoomFix {
        tiles: &[25, 28, 23],
        when: Some(((0, -1), 18)),
        copies: TO_RIGHT,
    },
    RoomFix {
        tiles: &[27, 26, 22],
        when: Some(((1, 0), 19)),
        copies: TO_BOTTOM,
    },
    RoomFix {
        tiles: &[18],
        when: None,
        copies: TO_RIGHT,
    },
    RoomFix {
        tiles: &[19],
        when: None,
        copies: TO_BOTTOM,
    },
    RoomFix {
        tiles: &[24],
        when: None,
        copies: TO_ALL,
    },
    RoomFix {
        tiles: &[57],
        when: None,
        copies: &[((-1, 0), (0, 1)), ((0, 0), (0, 1))],
    },
    RoomFix {
        tiles: &[53],
        when: None,
        copies: &[((0, -1), (1, 0)), ((0, 0), (1, 0))],
    },
];

/// A rectangle of floor squares.
#[derive(Debug, Clone, Copy, Default)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

/// Marks the part of `r` inside the top-left quarter as floor.
fn mark(floor: &mut Mask, r: Rect) {
    for y in r.y..(r.y + r.h).min(HALF) {
        for x in r.x..(r.x + r.w).min(HALF) {
            floor.set(x, y, true);
        }
    }
}

/// Whether `r` lies inside the top-left quarter (not on its top row or
/// left column) and none of it is floor yet.
fn fits(floor: &Mask, r: Rect) -> bool {
    r.x > 0
        && r.y > 0
        && r.x + r.w <= HALF
        && r.y + r.h <= HALF
        && (r.y..r.y + r.h).all(|y| (r.x..r.x + r.w).all(|x| !floor.get(x, y)))
}

/// The top-left quarter's rooms: a first room somewhere near the middle of
/// the quarter (14×14 on level 16, 11×11 for a quest's set piece, else 2–6
/// squares each way), then rooms growing off it. The quarter's top row and
/// left column stay empty. Returns the floor and the first room.
fn lay_out_quarter(rng: &mut Rng, depth: u8, set_piece: bool) -> (Mask, Rect) {
    let mut floor = Mask::default();
    let (w, h) = if depth == 16 {
        (14, 14)
    } else if set_piece {
        (11, 11)
    } else {
        (roll(rng, 5) + 2, roll(rng, 5) + 2)
    };
    let place = |rng: &mut Rng, size: i32| {
        let (low, high) = ((HALF - size) / 2, HALF - 1 - size);
        roll(rng, high - low + 1) + low
    };
    let x = place(rng, w);
    let y = place(rng, h);
    let first = Rect { x, y, w, h };
    mark(&mut floor, first);
    let vertical = roll(rng, 2) != 0;
    grow_rooms(&mut floor, rng, first, vertical);
    for i in 0..HALF {
        floor.set(i, 0, false);
        floor.set(0, i, false);
    }
    (floor, first)
}

/// Grows a pair of rooms off `parent`, one on each side, centred on it:
/// left and right of it (`side_by_side`) or above and below. Three times in
/// four the direction flips first. Each new room grows its own pair.
fn grow_rooms(floor: &mut Mask, rng: &mut Rng, parent: Rect, side_by_side: bool) {
    let flip = roll(rng, 4) != 0;
    let side_by_side = side_by_side != flip;
    let mut first = Rect::default();
    let mut first_fits = false;
    for _ in 0..20 {
        let w = (roll(rng, 5) + 2) & !1;
        let h = (roll(rng, 5) + 2) & !1;
        first = if side_by_side {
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
        // A one-square margin around the room, except where it touches
        // its parent. (For the room on the left, Diablo checks this box
        // with its width and height swapped; that's part of how Hell
        // looks, so it's kept: rooms on the left end up wider than tall.)
        let margin = if side_by_side {
            Rect {
                x: first.x - 1,
                y: first.y - 1,
                w: h + 2,
                h: w + 1,
            }
        } else {
            Rect {
                x: first.x - 1,
                y: first.y - 1,
                w: w + 2,
                h: h + 1,
            }
        };
        first_fits = fits(floor, margin);
        if first_fits {
            break;
        }
    }
    if first_fits {
        mark(floor, first);
    }
    // The second room mirrors the first on the parent's other side.
    let mut second = first;
    let margin = if side_by_side {
        second.x = parent.x + parent.w;
        Rect {
            x: second.x,
            y: second.y - 1,
            w: second.w + 1,
            h: second.h + 2,
        }
    } else {
        second.y = parent.y + parent.h;
        Rect {
            x: second.x - 1,
            y: second.y,
            w: second.w + 2,
            h: second.h + 1,
        }
    };
    let second_fits = fits(floor, margin);
    if second_fits {
        mark(floor, second);
    }
    if first_fits {
        grow_rooms(floor, rng, first, side_by_side);
    }
    if second_fits {
        grow_rooms(floor, rng, second, side_by_side);
    }
}

/// Makes sure the quarter connects to its mirror images: a corridor two
/// squares wide from the quarter's right edge to the rooms, and one from
/// its bottom edge. Each starts at a random row (column) and moves on to
/// the next one where the corridor would meet a room's straight edge.
/// `None` if there is no such row or column.
fn join_to_middle(mut floor: Mask, rng: &mut Rng) -> Option<Mask> {
    let inside = |v: i32| v < HALF;
    // Rows whose rightmost floor square continues straight down.
    let rows: Vec<bool> = (0..HALF)
        .map(|y| {
            (0..HALF).rev().find(|&x| floor.get(x, y)).is_some_and(|x| {
                inside(y + 1) && floor.get(x, y + 1) && !(inside(x + 1) && floor.get(x + 1, y + 1))
            })
        })
        .collect();
    let ry = pick_line(rng, &rows)?;
    for x in (0..HALF).rev() {
        if floor.get(x, ry) {
            break;
        }
        floor.set(x, ry, true);
        floor.set(x, ry + 1, true);
    }
    // Columns whose lowest floor square continues straight right.
    let columns: Vec<bool> = (0..HALF)
        .map(|x| {
            (0..HALF).rev().find(|&y| floor.get(x, y)).is_some_and(|y| {
                inside(x + 1) && floor.get(x + 1, y) && !(inside(y + 1) && floor.get(x + 1, y + 1))
            })
        })
        .collect();
    let rx = pick_line(rng, &columns)?;
    for y in (0..HALF).rev() {
        if floor.get(rx, y) {
            break;
        }
        floor.set(rx, y, true);
        floor.set(rx + 1, y, true);
    }
    Some(floor)
}

/// From a random line (1–19), the first usable one, wrapping around.
fn pick_line(rng: &mut Rng, ok: &[bool]) -> Option<i32> {
    if !ok[1..].iter().any(|&o| o) {
        return None;
    }
    let mut line = roll(rng, HALF - 1) + 1;
    while !ok[line as usize] {
        line += 1;
        if line == HALF {
            line = 1;
        }
    }
    Some(line)
}

/// Copies the top-left quarter into the other three, mirrored.
fn mirror(floor: &mut Mask) {
    let last = DUN_SIZE - 1;
    for y in 0..HALF {
        for x in 0..HALF {
            if floor.get(x, y) {
                floor.set(x, last - y, true);
                floor.set(last - x, y, true);
                floor.set(last - x, last - y, true);
            }
        }
    }
}

/// Tile for each floor pattern of a square and its neighbours to the
/// right, below and diagonally below-right (bits 1, 2, 4, 8 = here, right,
/// below, below-right). Floor squares are floor; empty ones become the
/// wall facing the floor next to them, or nothing.
const SHAPES: [u8; 16] = [30, 6, 1, 6, 2, 6, 6, 6, 9, 6, 1, 6, 2, 6, 3, 6];

fn tiles_from_floor(floor: &Mask) -> TileGrid {
    let mut tiles = TileGrid::filled(SOLID);
    for y in 0..DUN_SIZE - 1 {
        for x in 0..DUN_SIZE - 1 {
            let bit = |dx: i32, dy: i32| usize::from(floor.get(x + dx, y + dy));
            let shape = bit(1, 1) << 3 | bit(0, 1) << 2 | bit(1, 0) << 1 | bit(0, 0);
            tiles.set(x, y, SHAPES[shape]);
        }
    }
    tiles
}

/// One pass of fix-up rules over the whole grid.
fn apply_fixes(tiles: &mut TileGrid, rules: &[FixRule]) {
    for (x, y) in TileGrid::positions() {
        for rule in rules {
            let holds = rule
                .when
                .iter()
                .all(|&((dx, dy), tile)| tiles.get(x + dx, y + dy) == tile);
            if holds {
                tiles.set(x + rule.target.0, y + rule.target.1, rule.new);
            }
        }
    }
}

/// Wall pieces a dividing wall along x can start or end on.
const ALONG_X_ENDS: [u8; 7] = [10, 12, 13, 15, 16, 21, 22];
/// Wall pieces a dividing wall along y can start or end on.
const ALONG_Y_ENDS: [u8; 8] = [8, 9, 11, 14, 15, 16, 21, 23];

/// Splits big rooms with walls: from a wall piece, a straight run of
/// floor (with floor on both sides) more than 3 squares long that ends on
/// another wall gets a wall with an opening in it.
fn add_dividing_walls(tiles: &mut TileGrid, protected: &Mask, rng: &mut Rng) {
    for (x, y) in TileGrid::positions() {
        if protected.get(x, y) {
            continue;
        }
        if ALONG_X_ENDS.contains(&tiles.get(x, y))
            && let Some(length) = wall_length(tiles, protected, (x, y), (1, 0), &ALONG_X_ENDS)
        {
            wall_along_x(tiles, rng, (x, y), length);
        }
        if ALONG_Y_ENDS.contains(&tiles.get(x, y))
            && let Some(length) = wall_length(tiles, protected, (x, y), (0, 1), &ALONG_Y_ENDS)
        {
            wall_along_y(tiles, rng, (x, y), length);
        }
    }
}

/// How far a dividing wall from `(x, y)` going `step` would reach: the
/// floor run must have floor on both sides, stop short of `protected`
/// squares, end on one of `ends`, and the wall be more than 3 squares long.
fn wall_length(
    tiles: &TileGrid,
    protected: &Mask,
    (x, y): (i32, i32),
    step: (i32, i32),
    ends: &[u8],
) -> Option<i32> {
    let mut n = 1;
    loop {
        let (px, py) = (x + step.0 * n, y + step.1 * n);
        // The two squares beside the run.
        let (sx, sy) = (step.1, step.0);
        if protected.get(px, py)
            || tiles.get(px, py) != FLOOR
            || tiles.get(px - sx, py - sy) != FLOOR
            || tiles.get(px + sx, py + sy) != FLOOR
        {
            break;
        }
        n += 1;
    }
    let end = tiles.get(x + step.0 * n, y + step.1 * n);
    (n > 3 && ends.contains(&end)).then_some(n)
}

/// Builds a dividing wall along x from `(x, y)`, `length` squares long,
/// with an opening at a random spot.
fn wall_along_x(tiles: &mut TileGrid, rng: &mut Rng, (x, y): (i32, i32), length: i32) {
    let start = match tiles.get(x, y) {
        13 => 17,
        16 => 11,
        12 => 14,
        t => t,
    };
    tiles.set(x, y, start);
    for i in 1..length {
        tiles.set(x + i, y, 2);
    }
    let end = match tiles.get(x + length, y) {
        15 => 14,
        10 => 17,
        21 => 23,
        22 => 29,
        t => t,
    };
    tiles.set(x + length, y, end);
    let at = x + roll(rng, length - 3) + 1;
    tiles.set(at, y, 57);
    tiles.set(at + 2, y, 56);
    tiles.set(at + 1, y, 60);
    if tiles.get(at, y - 1) == FLOOR {
        tiles.set(at, y - 1, 58);
    }
    if tiles.get(at + 1, y - 1) == FLOOR {
        tiles.set(at + 1, y - 1, 59);
    }
}

/// Builds a dividing wall along y from `(x, y)`, `length` squares long,
/// with an opening at a random spot.
fn wall_along_y(tiles: &mut TileGrid, rng: &mut Rng, (x, y): (i32, i32), length: i32) {
    let start = match tiles.get(x, y) {
        14 => 17,
        8 => 9,
        15 => 10,
        t => t,
    };
    tiles.set(x, y, start);
    for i in 1..length {
        tiles.set(x, y + i, 1);
    }
    let end = match tiles.get(x, y + length) {
        11 => 17,
        9 => 10,
        16 => 13,
        21 => 22,
        23 => 29,
        t => t,
    };
    tiles.set(x, y + length, end);
    let at = y + roll(rng, length - 3) + 1;
    tiles.set(x, at, 53);
    tiles.set(x, at + 2, 52);
    tiles.set(x, at + 1, FLOOR);
    if tiles.get(x - 1, at) == FLOOR {
        tiles.set(x - 1, at, 54);
    }
    if tiles.get(x - 1, at - 1) == FLOOR {
        tiles.set(x - 1, at - 1, 55);
    }
}

/// A corner piece where a wall along x meets a wall along y becomes the
/// joint piece.
fn fix_wall_joints(tiles: &mut TileGrid) {
    for y in 0..DUN_SIZE - 1 {
        for x in 0..DUN_SIZE - 1 {
            let t = tiles.get(x, y);
            if (t == 24 || t == 122) && tiles.get(x + 1, y) == 2 && tiles.get(x, y + 1) == 5 {
                tiles.set(x, y, 17);
            }
        }
    }
}

/// Floor left of (and up-left of) some wall pieces gets a shadow.
fn add_shadows(tiles: &mut TileGrid) {
    for y in 1..DUN_SIZE {
        for x in 1..DUN_SIZE {
            if ![3, 4, 8, 15].contains(&tiles.get(x, y)) {
                continue;
            }
            if tiles.get(x - 1, y) == FLOOR {
                tiles.set(x - 1, y, 47);
            }
            if tiles.get(x - 1, y - 1) == FLOOR {
                tiles.set(x - 1, y - 1, 48);
            }
        }
    }
}

/// Outer wall pieces (18–30) with a wall or floor right of or below them
/// use their corner variants (98 further on).
fn fix_outer_corners(tiles: &mut TileGrid) {
    for y in 1..DUN_SIZE - 1 {
        for x in 1..DUN_SIZE - 1 {
            let t = tiles.get(x, y);
            if (18..=30).contains(&t) && (tiles.get(x + 1, y) < 18 || tiles.get(x, y + 1) < 18) {
                tiles.set(x, y, t + 98);
            }
        }
    }
}

/// One in three tiles becomes a random variant of the same kind; then one
/// in ten floor tiles gets one of three extra floor looks.
fn vary_tiles(tiles: &mut TileGrid, protected: &Mask, rng: &mut Rng) {
    let kind = |t: u8| BASE_KIND.get(usize::from(t)).copied().unwrap_or(0);
    for (x, y) in TileGrid::positions() {
        if roll(rng, 3) != 0 {
            continue;
        }
        let k = kind(tiles.get(x, y));
        if k == 0 || protected.get(x, y) {
            continue;
        }
        let variants: Vec<u8> = (0..BASE_KIND.len())
            .filter(|&i| BASE_KIND[i] == k)
            .map(|i| i as u8)
            .collect();
        tiles.set(x, y, variants[roll(rng, 16) as usize % variants.len()]);
    }
    for (x, y) in TileGrid::positions() {
        if roll(rng, 10) == 0 && kind(tiles.get(x, y)) == FLOOR && !protected.get(x, y) {
            tiles.set(x, y, roll(rng, 3) as u8 + 95);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_mirror_images() {
        let mut rng = Rng::new(13);
        let (quarter, _) = lay_out_quarter(&mut rng, 13, false);
        let mut floor = join_to_middle(quarter, &mut rng).unwrap_or_default();
        mirror(&mut floor);
        let last = DUN_SIZE - 1;
        for (x, y) in TileGrid::positions() {
            let here = floor.get(x, y);
            assert_eq!(here, floor.get(last - x, y), "({x}, {y}) left-right");
            assert_eq!(here, floor.get(x, last - y), "({x}, {y}) top-bottom");
        }
    }

    #[test]
    fn floor_squares_become_floor_and_their_edges_walls() {
        let mut floor = Mask::default();
        floor.fill(10, 10, 4, 4);
        let tiles = tiles_from_floor(&floor);
        assert_eq!(tiles.get(11, 11), FLOOR);
        assert_eq!(tiles.get(2, 2), SOLID);
        assert_eq!(tiles.get(11, 9), 2, "empty square above floor");
        assert_eq!(tiles.get(9, 11), 1, "empty square left of floor");
    }

    #[test]
    fn level_16_has_a_big_first_room() {
        let (floor, _) = lay_out_quarter(&mut Rng::new(16), 16, false);
        assert!(floor.count() >= 13 * 13);
    }
}
