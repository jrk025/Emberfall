//! Caves levels (9–12): blobs of floor grown out of a small start room,
//! roughened, turned into cave walls, with lava pools, lava rivers with a
//! bridge each, fences across open ground and stalagmites. See "Caves" in
//! `docs/mechanics/dungeons.md`.

use super::caves_data::{DECORATIONS, ISLANDS, STAIRS_DOWN, STAIRS_UP};
use super::{
    DUN_SIZE, Generated, Mask, Miniset, QuestPieces, Rooms, SetPiece, ThemeFacts, TileGrid, roll,
    tile_to_pillar,
};
use crate::rng::Rng;

pub(super) const FACTS: ThemeFacts = ThemeFacts {
    fill_tile: ROCK,
    floor_tile: FLOOR,
    up_trigger: 170,
    down_triggers: &[167],
    town_triggers: &[(548, 9)],
    specials: &[],
    specials_beside: &[],
};

// Tile numbers the code itself needs.
/// Cave wall running along x, floor below it.
const WALL_TOP: u8 = 10;
/// Cave wall running along x, floor above it.
const WALL_BOTTOM: u8 = 2;
/// Cave wall running along y, floor right of it.
const WALL_LEFT: u8 = 9;
/// Cave wall running along y, floor left of it.
const WALL_RIGHT: u8 = 4;
/// Open floor.
pub(super) const FLOOR: u8 = 7;
/// Solid rock.
pub(super) const ROCK: u8 = 8;
/// Lava surrounded by lava.
const LAVA: u8 = 33;

/// The smallest floor area (in tiles) a level may have.
pub(super) const MIN_FLOOR: usize = 600;

/// A hole in the ceiling with a rope: the way up to town on level 9.
const TO_TOWN: Miniset = Miniset {
    search: &[&[8, 8, 0], &[10, 10, 0], &[7, 7, 0]],
    replace: &[&[125, 125, 0], &[125, 125, 0], &[0, 0, 0]],
};

/// True half the time.
fn coin(rng: &mut Rng) -> bool {
    roll(rng, 2) == 0
}

/// Picks one of `choices` at random.
fn pick(rng: &mut Rng, choices: [u8; 2]) -> u8 {
    choices[roll(rng, 2) as usize]
}

pub(super) fn generate(rng: &mut Rng, _depth: u8, pieces: &QuestPieces) -> Generated {
    let anvil = pieces.set_piece.as_ref();
    loop {
        let floor = lay_out(rng, anvil.is_some());
        if floor.count() < MIN_FLOOR || !all_connected(&floor) {
            continue;
        }
        let mut tiles = tiles_from_floor(&floor, rng);
        let mut protected = Mask::default();
        let Some(up) = STAIRS_UP.place_protected(&mut tiles, &mut protected, rng, -1) else {
            continue;
        };
        let Some(down) = STAIRS_DOWN.place_protected(&mut tiles, &mut protected, rng, -1) else {
            continue;
        };
        let mut to_town = None;
        if pieces.shortcut {
            to_town = TO_TOWN.place_protected(&mut tiles, &mut protected, rng, -1);
            if to_town.is_none() {
                continue;
            }
        }
        let mut island = None;
        if let Some(piece) = anvil {
            let Some(at) = place_island(&mut tiles, &mut protected, rng, piece) else {
                continue;
            };
            island = Some(at);
        }
        if !add_lava_pools(&mut tiles, rng) {
            continue;
        }
        fill_pool_gaps(&mut tiles);
        open_corners(&mut tiles);
        for (set, percent) in &ISLANDS {
            scatter(set, *percent, &mut tiles, &protected, rng);
        }
        open_corners(&mut tiles);
        widen_corners(&mut tiles);
        add_rivers(&mut tiles, rng);
        if let Some((x, y)) = island {
            // The way onto the island opens again.
            for dx in 6..=8 {
                tiles.set(x + dx, y + 4, FLOOR);
            }
            if matches!(tiles.get(x + 9, y + 4), 17 | 18) {
                tiles.set(x + 9, y + 4, 45);
            }
        }
        add_fences(&mut tiles, rng);
        for (set, percent) in &DECORATIONS {
            scatter(set, *percent, &mut tiles, &protected, rng);
        }
        for (set, percent) in &SMALL_DECORATIONS {
            scatter(set, *percent, &mut tiles, &protected, rng);
        }
        let (ux, uy) = tile_to_pillar(up.0, up.1);
        let (dx, dy) = tile_to_pillar(down.0, down.1);
        return Generated {
            tiles,
            arrive_from_above: (ux + 1, uy + 3),
            arrive_from_below: (dx + 3, dy + 1),
            arrive_from_town: to_town.map(|(x, y)| {
                let (x, y) = tile_to_pillar(x, y);
                (x + 1, y + 3)
            }),
            // Cave walls never turn see-through.
            rooms: Rooms::none(),
            set_piece_at: island,
            quest_entrances: Vec::new(),
            gate_at: None,
            chambers: None,
        };
    }
}

/// Puts the Anvil of Fury's island `piece` on open floor with a one-tile
/// floor border, searching from a random spot (199 tries). The island and
/// its border are protected, and the way onto it is walled up for now so
/// lava rivers can't flow in. Returns where the piece went.
fn place_island(
    tiles: &mut TileGrid,
    protected: &mut Mask,
    rng: &mut Rng,
    piece: &SetPiece,
) -> Option<(i32, i32)> {
    let (w, h) = (piece.width + 2, piece.height + 2);
    let (mut x, mut y) = (roll(rng, DUN_SIZE - w), roll(rng, DUN_SIZE - h));
    let open = |tiles: &TileGrid, x: i32, y: i32| {
        (y..y + h)
            .all(|yy| (x..x + w).all(|xx| tiles.get(xx, yy) == FLOOR && !protected.get(xx, yy)))
    };
    let mut tries = 0;
    while !open(tiles, x, y) {
        tries += 1;
        if tries > 198 {
            return None;
        }
        x += 1;
        if x == DUN_SIZE - w {
            x = 0;
            y += 1;
            if y == DUN_SIZE - h {
                y = 0;
            }
        }
    }
    piece.stamp(tiles, protected, (x + 1, y + 1), FLOOR);
    protected.fill(x, y, w, h);
    for dx in 7..=9 {
        tiles.set(x + dx, y + 5, WALL_BOTTOM);
    }
    Some((x + 1, y + 1))
}

/// The four sides of a block, and the ways a river can flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Up,
    Down,
    Right,
    Left,
}

impl Side {
    /// The side after this one, in the order up, down, right, left.
    fn next(self) -> Side {
        match self {
            Side::Up => Side::Down,
            Side::Down => Side::Right,
            Side::Right => Side::Left,
            Side::Left => Side::Up,
        }
    }

    fn random(rng: &mut Rng) -> Side {
        [Side::Up, Side::Down, Side::Right, Side::Left][roll(rng, 4) as usize]
    }

    fn step(self) -> (i32, i32) {
        match self {
            Side::Up => (0, -1),
            Side::Down => (0, 1),
            Side::Right => (1, 0),
            Side::Left => (-1, 0),
        }
    }

    fn vertical(self) -> bool {
        matches!(self, Side::Up | Side::Down)
    }
}

/// Grows the floor: a 3×3 start room somewhere near the middle, blocks
/// sprouting off its four sides (and off theirs), a 13×13 open area for
/// the Anvil of Fury's island if `island`, then the outline is smoothed
/// and roughened.
pub(super) fn lay_out(rng: &mut Rng, island: bool) -> Mask {
    let mut floor = Mask::default();
    let (x1, y1) = (roll(rng, 20) + 10, roll(rng, 20) + 10);
    let (x2, y2) = (x1 + 2, y1 + 2);
    fill_block(&mut floor, rng, (x1, y1), (x2, y2));
    grow_block(&mut floor, rng, (x1, y1), 2, Side::Up);
    grow_block(&mut floor, rng, (x2, y1), 2, Side::Right);
    grow_block(&mut floor, rng, (x1, y2), 2, Side::Down);
    grow_block(&mut floor, rng, (x1, y1), 2, Side::Left);
    if island {
        let (x, y) = (roll(rng, 10) + 10, roll(rng, 10) + 10);
        floor.fill(x, y, 13, 13);
    }
    fill_diagonals(&mut floor, rng);
    fill_holes(&mut floor);
    roughen_edges(&mut floor, rng);
    fill_diagonals(&mut floor, rng);
    // The last row and column stay rock.
    for i in 0..DUN_SIZE {
        floor.set(DUN_SIZE - 1, i, false);
        floor.set(i, DUN_SIZE - 1, false);
    }
    floor
}

/// Fills a block (if it's inside the allowed area and nothing is there
/// yet): its inside always, each tile of its edge half the time.
fn fill_block(floor: &mut Mask, rng: &mut Rng, (x1, y1): (i32, i32), (x2, y2): (i32, i32)) -> bool {
    if x1 <= 1 || x2 >= 34 || y1 <= 1 || y2 >= 38 {
        return false;
    }
    if (y1..=y2).any(|y| (x1..=x2).any(|x| floor.get(x, y))) {
        return false;
    }
    for y in y1 + 1..y2 {
        for x in x1 + 1..x2 {
            floor.set(x, y, true);
        }
    }
    for y in y1..=y2 {
        for x in [x1, x2] {
            if !coin(rng) {
                floor.set(x, y, true);
            }
        }
    }
    for x in x1..=x2 {
        for y in [y1, y2] {
            if !coin(rng) {
                floor.set(x, y, true);
            }
        }
    }
    true
}

/// Puts a 3–4 tile block on `side` of the point `(x, y)` (a corner of the
/// block it sprouts from, whose size along that side is `parent`), and if
/// it fits, three in four times sprouts more blocks off it (not back
/// toward the parent).
fn grow_block(floor: &mut Mask, rng: &mut Rng, (x, y): (i32, i32), parent: i32, side: Side) {
    let w = roll(rng, 2) + 3;
    let h = roll(rng, 2) + 3;
    // Line the block up with the parent: shifted further along when it's
    // smaller, back when it's bigger.
    let shift = |rng: &mut Rng, size: i32| match size.cmp(&parent) {
        std::cmp::Ordering::Less => roll(rng, size),
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => -roll(rng, size),
    };
    let (x1, y1) = match side {
        Side::Up => (x + shift(rng, w), y - 1 - h),
        Side::Right => (x + 1, y + shift(rng, h)),
        Side::Down => (x + shift(rng, w), y + 1),
        Side::Left => (x - 1 - w, y + shift(rng, h)),
    };
    let (x2, y2) = (x1 + w, y1 + h);
    if !fill_block(floor, rng, (x1, y1), (x2, y2)) || roll(rng, 4) == 0 {
        return;
    }
    if side != Side::Down {
        grow_block(floor, rng, (x1, y1), h, Side::Up);
    }
    if side != Side::Left {
        grow_block(floor, rng, (x2, y1), w, Side::Right);
    }
    if side != Side::Up {
        grow_block(floor, rng, (x1, y2), h, Side::Down);
    }
    if side != Side::Right {
        grow_block(floor, rng, (x1, y1), w, Side::Left);
    }
}

/// Where two floor tiles touch only at a corner, fills one of the other
/// two tiles of that 2×2 square (cave walls can't pinch to a point).
fn fill_diagonals(floor: &mut Mask, rng: &mut Rng) {
    for y in 0..DUN_SIZE - 1 {
        for x in 0..DUN_SIZE - 1 {
            let (tl, tr) = (floor.get(x, y), floor.get(x + 1, y));
            let (bl, br) = (floor.get(x, y + 1), floor.get(x + 1, y + 1));
            if !tl && tr && bl && !br {
                if coin(rng) {
                    floor.set(x, y, true);
                } else {
                    floor.set(x + 1, y + 1, true);
                }
            }
            if tl && !tr && !bl && br {
                if coin(rng) {
                    floor.set(x + 1, y, true);
                } else {
                    floor.set(x, y + 1, true);
                }
            }
        }
    }
}

/// Fills single empty tiles surrounded by floor on all eight sides.
fn fill_holes(floor: &mut Mask) {
    for y in 1..DUN_SIZE - 1 {
        for x in 1..DUN_SIZE - 1 {
            let around = (-1..=1)
                .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
                .filter(|&d| d != (0, 0))
                .all(|(dx, dy)| floor.get(x + dx, y + dy));
            if !floor.get(x, y) && around {
                floor.set(x, y, true);
            }
        }
    }
}

/// Long straight edges (more than 3 tiles), half the time, get the row of
/// tiles along their rock side randomized, so cave walls aren't ruler
/// straight. Done for edges with rock above, below, left and right.
fn roughen_edges(floor: &mut Mask, rng: &mut Rng) {
    for (along_x, rock_first) in [(true, true), (true, false), (false, true), (false, false)] {
        for a in 0..DUN_SIZE - 1 {
            // `b` runs along the edge; `a` picks the row (or column).
            let here = |b: i32| if along_x { (b, a) } else { (a, b) };
            let next = |b: i32| if along_x { (b, a + 1) } else { (a + 1, b) };
            let mut run = 0;
            let mut start = 0;
            for b in 0..DUN_SIZE - 3 {
                let (h, n) = (here(b), next(b));
                let (h, n) = (floor.get(h.0, h.1), floor.get(n.0, n.1));
                if (rock_first && !h && n) || (!rock_first && h && !n) {
                    if run == 0 {
                        start = b;
                    }
                    run += 1;
                    continue;
                }
                if run > 3 && !coin(rng) {
                    for k in start..b {
                        let (x, y) = if rock_first { here(k) } else { next(k) };
                        floor.set(x, y, roll(rng, 2) == 1);
                    }
                }
                run = 0;
            }
        }
    }
}

/// Whether all floor is one connected area (moving in straight steps).
pub(super) fn all_connected(floor: &Mask) -> bool {
    let Some(start) = TileGrid::positions()
        .filter(|&(x, y)| floor.get(x, y))
        .last()
    else {
        return false;
    };
    let mut seen = Mask::default();
    seen.set(start.0, start.1, true);
    let mut todo = vec![start];
    let mut reached = 1;
    while let Some((x, y)) = todo.pop() {
        for (dx, dy) in [(0, -1), (0, 1), (-1, 0), (1, 0)] {
            let (nx, ny) = (x + dx, y + dy);
            if floor.get(nx, ny) && !seen.get(nx, ny) {
                seen.set(nx, ny, true);
                reached += 1;
                todo.push((nx, ny));
            }
        }
    }
    reached == floor.count()
}

/// Cave tile for each pattern of floor in a 2×2 square, indexed by
/// bottom-right + 2·bottom-left + 4·top-right + 8·top-left.
const CORNERS: [u8; 16] = [8, 11, 3, 10, 1, 9, 12, 12, 6, 13, 4, 13, 2, 14, 5, 7];

/// Turns the floor into cave tiles: each tile is picked by which of the
/// four floor squares around its bottom-right corner are open.
pub(super) fn tiles_from_floor(floor: &Mask, rng: &mut Rng) -> TileGrid {
    let mut tiles = TileGrid::filled(ROCK);
    for y in 0..DUN_SIZE - 1 {
        for x in 0..DUN_SIZE - 1 {
            let bit = |dx: i32, dy: i32| usize::from(floor.get(x + dx, y + dy));
            let mut shape = bit(1, 1) + 2 * bit(0, 1) + 4 * bit(1, 0) + 8 * bit(0, 0);
            // Diagonal pairs have two possible looks.
            if shape == 6 {
                shape = [12, 5][roll(rng, 2) as usize];
            } else if shape == 9 {
                shape = [13, 14][roll(rng, 2) as usize];
            }
            tiles.set(x, y, CORNERS[shape]);
        }
    }
    tiles
}

/// Which neighbours the pool search continues to from each tile kind
/// (bits: 8 up, 4 down, 2 right, 1 left), starting from rock.
const FROM_ROCK: [u8; 15] = [
    0x00, 0x0A, 0x03, 0x05, 0x0C, 0x06, 0x09, 0x00, 0x00, 0x0C, 0x03, 0x06, 0x09, 0x0A, 0x05,
];
/// The same, along a wall; the high bits (0x80 up, 0x40 down, 0x20
/// right, 0x10 left) go back to searching rock.
const ALONG_WALL: [u8; 15] = [
    0x00, 0x0A, 0x43, 0x05, 0x2C, 0x06, 0x09, 0x00, 0x00, 0x1C, 0x83, 0x06, 0x09, 0x0A, 0x05,
];
/// Lava tile replacing each cave tile kind in a pool (0 = keep).
const POOL_TILES: [u8; 15] = [0, 35, 26, 36, 25, 29, 34, 7, 33, 28, 27, 37, 32, 31, 30];

/// The largest rock island (in tiles) that becomes a lava pool.
const MAX_POOL: i32 = 40;

/// Turns small islands of rock standing in the cave into lava pools: from
/// each rock tile, explores the rock and the walls around it; if that
/// stays small (at most 40 tiles, more than 4) and doesn't reach the outer
/// rock, a quarter of the time it becomes lava. False if no pool was made
/// (the level is then made again).
fn add_lava_pools(tiles: &mut TileGrid, rng: &mut Rng) -> bool {
    let mut made = false;
    let mut seen = Mask::default();
    for (x, y) in TileGrid::positions() {
        if tiles.get(x, y) != ROCK {
            continue;
        }
        let mut island = Island {
            tiles,
            seen: &mut seen,
            visited: vec![(x, y)],
        };
        island.seen.set(x, y, true);
        let reached_out = x + 1 >= DUN_SIZE
            || island.explore((x + 1, y), false)
            || x - 1 <= 0
            || island.explore((x - 1, y), false)
            || y + 1 >= DUN_SIZE
            || island.explore((x, y + 1), false)
            || y - 1 <= 0
            || island.explore((x, y - 1), false);
        let visited = island.visited;
        let pour = roll(rng, 100) < 25;
        let size = visited.len() as i32;
        for &(vx, vy) in &visited {
            seen.set(vx, vy, false);
            if size > 4 && pour && !reached_out {
                let lava = POOL_TILES
                    .get(usize::from(tiles.get(vx, vy)))
                    .copied()
                    .unwrap_or(0);
                if lava != 0 {
                    tiles.set(vx, vy, lava);
                }
                made = true;
            }
        }
    }
    made
}

/// The search behind [`add_lava_pools`].
struct Island<'a> {
    tiles: &'a TileGrid,
    seen: &'a mut Mask,
    visited: Vec<(i32, i32)>,
}

impl Island<'_> {
    /// Explores from `(x, y)`, through rock or (`along_wall`) following a
    /// wall. True if the search got out: off the map, onto something that
    /// isn't cave wall or rock, or past [`MAX_POOL`] tiles.
    fn explore(&mut self, (x, y): (i32, i32), along_wall: bool) -> bool {
        if self.visited.len() as i32 > MAX_POOL {
            return true;
        }
        if !(0..DUN_SIZE).contains(&x) || !(0..DUN_SIZE).contains(&y) {
            return true;
        }
        if self.seen.get(x, y) {
            return false;
        }
        let tile = self.tiles.get(x, y);
        if tile > 15 {
            return true;
        }
        self.seen.set(x, y, true);
        self.visited.push((x, y));
        if !along_wall && tile == ROCK {
            return [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .into_iter()
                .any(|(dx, dy)| self.explore((x + dx, y + dy), false));
        }
        let table = if along_wall { &ALONG_WALL } else { &FROM_ROCK };
        let ways = table.get(usize::from(tile)).copied().unwrap_or(0);
        const WAYS: [(u8, (i32, i32), bool); 8] = [
            (0x08, (0, -1), true),
            (0x04, (0, 1), true),
            (0x02, (1, 0), true),
            (0x01, (-1, 0), true),
            (0x80, (0, -1), false),
            (0x40, (0, 1), false),
            (0x20, (1, 0), false),
            (0x10, (-1, 0), false),
        ];
        WAYS.into_iter()
            .any(|(bit, (dx, dy), wall)| ways & bit != 0 && self.explore((x + dx, y + dy), wall))
    }
}

/// Rock left touching lava becomes lava (pools only get their edges
/// right at first).
fn fill_pool_gaps(tiles: &mut TileGrid) {
    for y in 1..DUN_SIZE - 1 {
        for x in 1..DUN_SIZE - 1 {
            if tiles.get(x, y) != ROCK {
                continue;
            }
            let touches_lava = (-1..=1)
                .any(|dy| (-1..=1).any(|dx| (25..=41).contains(&tiles.get(x + dx, y + dy))));
            if touches_lava {
                tiles.set(x, y, LAVA);
            }
        }
    }
}

/// Outer corners with open floor diagonally below them become floor.
fn open_corners(tiles: &mut TileGrid) {
    for (x, y) in TileGrid::positions() {
        if tiles.get(x, y) == 5 && tiles.get(x + 1, y + 1) == FLOOR {
            tiles.set(x, y, FLOOR);
        }
    }
}

/// Corners next to an inner corner get opened up into floor.
fn widen_corners(tiles: &mut TileGrid) {
    for (x, y) in TileGrid::positions() {
        if tiles.get(x, y) != 5 || tiles.get(x + 1, y + 1) != 12 {
            continue;
        }
        if tiles.get(x + 1, y) == FLOOR {
            for (fx, fy) in [(x, y), (x, y + 1), (x + 1, y + 1)] {
                tiles.set(fx, fy, FLOOR);
            }
        } else if tiles.get(x, y + 1) == FLOOR {
            for (fx, fy) in [(x, y), (x + 1, y), (x + 1, y + 1)] {
                tiles.set(fx, fy, FLOOR);
            }
        }
    }
}

/// Goes over every position where `set` matches and stamps it there with
/// `percent`% chance. Cracks are never put right next to other cracks.
pub(super) fn scatter(
    set: &Miniset,
    percent: i32,
    tiles: &mut TileGrid,
    protected: &Mask,
    rng: &mut Rng,
) {
    let (w, h) = (set.search[0].len() as i32, set.search.len() as i32);
    let is_crack = |t: u8| (84..=100).contains(&t);
    for y in 0..DUN_SIZE - h {
        for x in 0..DUN_SIZE - w {
            if !set.matches(tiles, protected, x, y) {
                continue;
            }
            let crowded = is_crack(set.replace[0][0])
                && [(-1, 0), (1, 0), (0, -1), (0, 1)]
                    .iter()
                    .any(|&(dx, dy)| is_crack(tiles.get(x + dx, y + dy)));
            if crowded || roll(rng, 100) >= percent {
                continue;
            }
            set.stamp(tiles, x, y);
        }
    }
}

/// Lava edge tiles a river can start from, with the river piece placed
/// there and the way the river may never flow (back into the pool).
fn river_start(tile: u8) -> Option<(u8, Side)> {
    match tile {
        25 => Some((40, Side::Right)),
        26 => Some((38, Side::Down)),
        27 => Some((41, Side::Up)),
        28 => Some((39, Side::Left)),
        _ => None,
    }
}

/// A river being laid out: tiles and the lava piece for each.
type Course = Vec<(i32, i32, u8)>;

/// Up to four lava rivers, each flowing from a pool's edge across open
/// floor (only ever in two directions, so it never loops) until it runs
/// into a cave wall, with a bridge somewhere along it.
fn add_rivers(tiles: &mut TileGrid, rng: &mut Rng) {
    let mut rivers = 0;
    for _ in 0..200 {
        if rivers >= 4 {
            return;
        }
        let Some(start) = find_pool_edge(tiles, rng) else {
            return;
        };
        let Some(course) = flow(tiles, rng, start) else {
            continue;
        };
        let Some((at, bridge)) = find_bridge(tiles, rng, &course) else {
            continue;
        };
        for (i, &(x, y, piece)) in course.iter().enumerate() {
            tiles.set(x, y, if i == at { bridge } else { piece });
        }
        rivers += 1;
    }
}

/// A pool edge a river can start from: scans from random spots to the end
/// of the map (100 tries).
fn find_pool_edge(tiles: &TileGrid, rng: &mut Rng) -> Option<(i32, i32)> {
    for _ in 0..100 {
        let (mut x, mut y) = (roll(rng, DUN_SIZE), roll(rng, DUN_SIZE));
        while y < DUN_SIZE {
            if river_start(tiles.get(x, y)).is_some() {
                return Some((x, y));
            }
            x += 1;
            if x >= DUN_SIZE {
                x = 0;
                y += 1;
            }
        }
    }
    None
}

/// Lays out a river from `start`: each step tries a random direction
/// (then the others in turn) onto open floor, never back the way it can't
/// go; bends get corner pieces. The river must end against a cave wall
/// with rock behind it and be at least 7 tiles long. The returned course
/// ends with the piece flowing into the wall.
fn flow(tiles: &TileGrid, rng: &mut Rng, (sx, sy): (i32, i32)) -> Option<Course> {
    let (first_piece, never) = river_start(tiles.get(sx, sy))?;
    let mut course: Course = vec![(sx, sy, first_piece)];
    let mut also_never: Option<Side> = None;
    let mut last: Option<Side> = None;
    let (mut x, mut y) = (sx, sy);
    let mut dir = Side::Up;
    let mut tried = 0;
    while tried < 4 && course.len() < 100 {
        dir = if tried == 0 {
            Side::random(rng)
        } else {
            dir.next()
        };
        tried += 1;
        while dir == never || Some(dir) == also_never {
            dir = dir.next();
            tried += 1;
        }
        let (dx, dy) = dir.step();
        let (nx, ny) = (x + dx, y + dy);
        if !(0..=DUN_SIZE).contains(&nx) || !(0..=DUN_SIZE).contains(&ny) {
            continue;
        }
        if tiles.get(nx, ny) != FLOOR {
            continue;
        }
        (x, y) = (nx, ny);
        tried = 0;
        let piece = if dir.vertical() {
            roll(rng, 2) + 17
        } else {
            roll(rng, 2) + 15
        };
        course.push((x, y, piece as u8));
        // Turning: the previous tile becomes a bend, and the river may not
        // turn back the other way.
        let bend = match (dir, last) {
            (Side::Up, Some(Side::Right)) => Some((22, Side::Down)),
            (Side::Left, Some(Side::Down)) => Some((22, Side::Right)),
            (Side::Up, Some(Side::Left)) => Some((21, Side::Down)),
            (Side::Right, Some(Side::Down)) => Some((21, Side::Left)),
            (Side::Down, Some(Side::Right)) => Some((20, Side::Up)),
            (Side::Left, Some(Side::Up)) => Some((20, Side::Right)),
            (Side::Down, Some(Side::Left)) => Some((19, Side::Up)),
            (Side::Right, Some(Side::Up)) => Some((19, Side::Left)),
            _ => None,
        };
        if let Some((piece, forbid)) = bend {
            let n = course.len();
            if n > 2 {
                course[n - 2].2 = piece;
            }
            also_never = Some(forbid);
        }
        last = Some(dir);
    }
    // The last direction tried must run into a wall with rock behind it.
    let (wall, mouth, bends): (u8, u8, [(Side, u8); 2]) = match dir {
        Side::Up => (WALL_TOP, 24, [(Side::Right, 22), (Side::Left, 21)]),
        Side::Down => (WALL_BOTTOM, 42, [(Side::Right, 20), (Side::Left, 19)]),
        Side::Right => (WALL_RIGHT, 43, [(Side::Up, 19), (Side::Down, 21)]),
        Side::Left => (WALL_LEFT, 23, [(Side::Up, 20), (Side::Down, 22)]),
    };
    let (dx, dy) = dir.step();
    let (wx, wy) = (x + dx, y + dy);
    let inside = |v: i32| (0..DUN_SIZE).contains(&v);
    let ends = inside(wx + dx)
        && inside(wy + dy)
        && tiles.get(wx, wy) == wall
        && tiles.get(wx + dx, wy + dy) == ROCK;
    if !ends || course.len() < 7 {
        return None;
    }
    if let Some(&(_, piece)) = bends.iter().find(|(side, _)| Some(*side) == last) {
        let n = course.len();
        course[n - 1].2 = piece;
    }
    course.push((wx, wy, mouth));
    Some(course)
}

/// A straight piece of the river (not the mouth) with floor on both sides
/// across it and no other river tile beside it there: its index and the
/// bridge piece. 30 random tries.
fn find_bridge(tiles: &TileGrid, rng: &mut Rng, course: &Course) -> Option<(usize, u8)> {
    let flowing = &course[..course.len() - 1];
    for _ in 0..30 {
        let at = roll(rng, flowing.len() as i32) as usize;
        let (bx, by, piece) = flowing[at];
        let (bridge, across) = match piece {
            15 | 16 => (44, (0, 1)),
            17 | 18 => (45, (1, 0)),
            _ => continue,
        };
        let sides = [
            (bx - across.0, by - across.1),
            (bx + across.0, by + across.1),
        ];
        let open = sides.iter().all(|&(x, y)| tiles.get(x, y) == FLOOR);
        let crowded = flowing.iter().any(|&(x, y, _)| sides.contains(&(x, y)));
        if open && !crowded {
            return Some((at, bridge));
        }
    }
    None
}

/// Whether `tile` is part of a fence.
fn is_fence(tile: u8) -> bool {
    (130..=152).contains(&tile)
}

/// Fences: some long walls get railings on top; then, from open floor,
/// straight fences are run across from wall to wall (never alongside
/// another fence), leaving one gap; gaps between fence pieces may become
/// gates.
fn add_fences(tiles: &mut TileGrid, rng: &mut Rng) {
    add_railings(tiles, rng);
    for y in 1..DUN_SIZE {
        for x in 1..DUN_SIZE {
            if tiles.get(x, y) != FLOOR {
                continue;
            }
            if coin(rng) {
                build_fence(tiles, rng, (x, y), true);
            } else {
                build_fence(tiles, rng, (x, y), false);
            }
        }
    }
    add_gates(tiles);
}

/// Half of the straight walls get a railing along their top.
fn add_railings(tiles: &mut TileGrid, rng: &mut Rng) {
    for y in 1..DUN_SIZE - 1 {
        for x in 1..DUN_SIZE - 1 {
            if tiles.get(x, y) == WALL_TOP && !coin(rng) {
                let end = run_end(tiles, (x, y), (1, 0), WALL_TOP);
                if end > x {
                    tiles.set(x, y, 127);
                    for xx in x + 1..end {
                        tiles.set(xx, y, pick(rng, [129, 126]));
                    }
                    tiles.set(end, y, 128);
                }
            }
            if tiles.get(x, y) == WALL_LEFT && !coin(rng) {
                let end = run_end(tiles, (x, y), (0, 1), WALL_LEFT);
                if end > y {
                    tiles.set(x, y, 123);
                    for yy in y + 1..end {
                        tiles.set(x, yy, pick(rng, [124, 121]));
                    }
                    tiles.set(x, end, 122);
                }
            }
            if tiles.get(x, y) == 11
                && tiles.get(x + 1, y) == WALL_TOP
                && tiles.get(x, y + 1) == WALL_LEFT
                && !coin(rng)
            {
                tiles.set(x, y, 125);
                let end = run_end(tiles, (x + 1, y), (1, 0), WALL_TOP);
                for xx in x + 1..end {
                    tiles.set(xx, y, pick(rng, [129, 126]));
                }
                tiles.set(end, y, 128);
                let end = run_end(tiles, (x, y + 1), (0, 1), WALL_LEFT);
                for yy in y + 1..end {
                    tiles.set(x, yy, pick(rng, [124, 121]));
                }
                tiles.set(x, end, 122);
            }
        }
    }
}

/// The last x (or y) of the run of `tile` starting at `from` going `step`.
fn run_end(tiles: &TileGrid, (x, y): (i32, i32), step: (i32, i32), tile: u8) -> i32 {
    let (mut cx, mut cy) = (x, y);
    while tiles.get(cx + step.0, cy + step.1) == tile {
        cx += step.0;
        cy += step.1;
    }
    if step.0 != 0 { cx } else { cy }
}

/// Tries to run a fence through the floor tile `at`, along y (`along_y`)
/// or along x, as far as it can go both ways. It's only built if both ends
/// stop on something other than open floor, and leaves one random gap.
fn build_fence(tiles: &mut TileGrid, rng: &mut Rng, (x, y): (i32, i32), along_y: bool) {
    // What a fence may pass through, going toward the start and the end,
    // and how each tile changes when the fence goes through it.
    let (toward_start, toward_end): (&[u8], &[u8]) = if along_y {
        (&[7, 10, 126, 129, 134, 136], &[2, 7, 134, 136])
    } else {
        (&[7, 9, 121, 124, 135, 137], &[4, 7, 135, 137])
    };
    let at = |i: i32| if along_y { (x, i) } else { (i, y) };
    let fits = |i: i32, allowed: &[u8]| {
        let (px, py) = at(i);
        let beside = if along_y {
            [(px - 1, py), (px + 1, py)]
        } else {
            [(px, py - 1), (px, py + 1)]
        };
        beside.iter().all(|&(bx, by)| !is_fence(tiles.get(bx, by)))
            && allowed.contains(&tiles.get(px, py))
    };
    let here = if along_y { y } else { x };
    let mut first = here;
    while first >= 0 && fits(first, toward_start) {
        first -= 1;
    }
    first += 1;
    let mut last = here;
    while last < DUN_SIZE && fits(last, toward_end) {
        last += 1;
    }
    last -= 1;
    let floor_at = |i: i32| {
        let (px, py) = at(i);
        tiles.get(px, py) == FLOOR
    };
    if last - first <= 1 || floor_at(first) || floor_at(last) {
        return;
    }
    let gap = roll(rng, last - first - 1) + first + 1;
    for i in first..=last {
        if i == gap {
            continue;
        }
        let (px, py) = at(i);
        let new = match (along_y, tiles.get(px, py)) {
            (true, 7) => pick(rng, [137, 135]),
            (true, 10) => 131,
            (true, 126 | 129) => 133,
            (true, 2) => 139,
            (true, 134 | 136) => 138,
            (false, 7) => pick(rng, [136, 134]),
            (false, 9) => 130,
            (false, 121 | 124) => 132,
            (false, 4) => 140,
            (false, 135 | 137) => 138,
            (_, other) => other,
        };
        tiles.set(px, py, new);
    }
}

/// Gaps in fences with fence on both sides become gates (146 in a fence
/// along x, 147 along y), unless neither side is a piece a gate can hang
/// on.
fn add_gates(tiles: &mut TileGrid) {
    for (x, y) in TileGrid::positions() {
        if tiles.get(x, y) != FLOOR {
            continue;
        }
        if is_fence(tiles.get(x - 1, y)) && is_fence(tiles.get(x + 1, y)) {
            tiles.set(x, y, 146);
        } else if is_fence(tiles.get(x, y - 1)) && is_fence(tiles.get(x, y + 1)) {
            tiles.set(x, y, 147);
        }
    }
    const HANGS_X: [u8; 7] = [130, 132, 133, 134, 136, 138, 140];
    const HANGS_Y: [u8; 7] = [131, 132, 133, 135, 137, 138, 139];
    for (x, y) in TileGrid::positions() {
        let (sides, hangs) = match tiles.get(x, y) {
            146 => ([(x - 1, y), (x + 1, y)], &HANGS_X),
            147 => ([(x, y - 1), (x, y + 1)], &HANGS_Y),
            _ => continue,
        };
        let [a, b] = sides.map(|(sx, sy)| tiles.get(sx, sy));
        if !is_fence(a) || !is_fence(b) || (!hangs.contains(&a) && !hangs.contains(&b)) {
            tiles.set(x, y, FLOOR);
        }
    }
}

/// Single-tile variants: rubble on the floor and on walls
/// (`search` → `replace`, chance in percent).
const SMALL_DECORATIONS: [(Miniset, i32); 5] = [
    (
        Miniset {
            search: &[&[FLOOR]],
            replace: &[&[106]],
        },
        25,
    ),
    (
        Miniset {
            search: &[&[FLOOR]],
            replace: &[&[107]],
        },
        25,
    ),
    (
        Miniset {
            search: &[&[FLOOR]],
            replace: &[&[108]],
        },
        25,
    ),
    (
        Miniset {
            search: &[&[WALL_LEFT]],
            replace: &[&[109]],
        },
        25,
    ),
    (
        Miniset {
            search: &[&[WALL_TOP]],
            replace: &[&[110]],
        },
        25,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_are_big_connected_caves() {
        let mut rng = Rng::new(9);
        let floor = (0..100)
            .map(|_| lay_out(&mut rng, false))
            .find(|f| f.count() >= MIN_FLOOR && all_connected(f))
            .expect("a usable layout");
        assert!(!floor.get(DUN_SIZE - 1, 20), "last column stays rock");
    }

    #[test]
    fn corners_pick_wall_shapes() {
        let mut floor = Mask::default();
        floor.fill(10, 10, 5, 5);
        let tiles = tiles_from_floor(&floor, &mut Rng::new(1));
        assert_eq!(tiles.get(12, 12), FLOOR);
        assert_eq!(tiles.get(2, 2), ROCK);
        assert_eq!(tiles.get(12, 9), WALL_TOP, "rock above, floor below");
        assert_eq!(tiles.get(12, 14), WALL_BOTTOM);
        assert_eq!(tiles.get(9, 12), WALL_LEFT);
        assert_eq!(tiles.get(14, 12), WALL_RIGHT);
    }

    #[test]
    fn a_rock_island_becomes_a_lava_pool() {
        // A 4×4 rock island in the middle of open floor.
        let mut floor = Mask::default();
        floor.fill(5, 5, 30, 30);
        for y in 15..19 {
            for x in 15..19 {
                floor.set(x, y, false);
            }
        }
        let tiles = tiles_from_floor(&floor, &mut Rng::new(1));
        let made = (0..50).any(|seed| {
            let mut t = tiles.clone();
            add_lava_pools(&mut t, &mut Rng::new(seed)) && t.get(16, 16) == LAVA
        });
        assert!(made, "some seed pours lava into the island");
    }
}
