//! Catacombs levels (5–8): rooms made by splitting the map again and
//! again, joined by winding halls with doors, the empty space left over
//! filled with more rooms. See "Catacombs" in `docs/mechanics/dungeons.md`.
//!
//! The level is first drawn as a *floor plan* (empty, floor, wall, door per
//! tile), which a pattern table then turns into tile numbers.

use super::catacombs_data::{
    ARCH_SHADOWS, BIG_DECORATIONS, CRUSHED_COLUMN, DECORATION_BASE, DOOR_SHIFTS, GORE, PATTERNS,
    SHADOW_BASE, STAIRS_DOWN, STAIRS_UP,
};
use super::{
    DUN_SIZE, Generated, Mask, Miniset, QuestPieces, RoomFix, Rooms, TO_ALL, TO_BOTTOM, TO_RIGHT,
    ThemeFacts, TileGrid, apply_rules, apply_shadows, roll, tile_to_pillar,
};
use crate::quest::QuestId;
use crate::rng::Rng;

pub(super) const FACTS: ThemeFacts = ThemeFacts {
    fill_tile: DIRT,
    floor_tile: FLOOR,
    up_trigger: 266,
    down_triggers: &[270],
    town_triggers: &[(558, 5)],
    specials: &[(540, 5), (177, 5), (550, 5), (541, 6), (552, 6)],
    specials_beside: &[
        (131, (0, 1), 2),
        (131, (0, 2), 1),
        (134, (1, 0), 3),
        (134, (2, 0), 4),
        (138, (1, 0), 3),
        (138, (2, 0), 4),
    ],
};

// A few tile numbers the code itself needs (the rest live in the data).
/// Wall running along y.
const VWALL: u8 = 1;
/// Wall running along x.
const HWALL: u8 = 2;
/// Plain floor.
const FLOOR: u8 = 3;
/// Door in a wall running along y.
const VDOOR: u8 = 4;
/// Door in a wall running along x.
const HDOOR: u8 = 5;
/// Solid rock: everything that isn't part of the level.
const DIRT: u8 = 12;

/// Rooms are never made smaller than this (in tiles, walls included).
const ROOM_MIN: i32 = 4;
/// …or bigger than this.
const ROOM_MAX: i32 = 10;
/// Most rooms a level gets from splitting.
const MAX_ROOMS: usize = 80;
/// A plan with more empty tiles than this is thrown away.
const MAX_EMPTY: usize = 700;

/// What a tile of the floor plan is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cell {
    /// Nothing (becomes solid rock).
    Empty,
    /// Room floor.
    Floor,
    /// Wall.
    Wall,
    /// Doorway in a wall.
    Door,
    /// Hall floor (becomes floor with walls around it).
    Hall,
    /// A room's corner wall; halls turn away from these.
    Corner(Corner),
}

/// Which corner of a room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// The four straight directions on the tile grid (up = −y).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dir {
    Up,
    Right,
    Down,
    Left,
}

impl Dir {
    fn step(self) -> (i32, i32) {
        match self {
            Dir::Up => (0, -1),
            Dir::Right => (1, 0),
            Dir::Down => (0, 1),
            Dir::Left => (-1, 0),
        }
    }

    fn horizontal(self) -> bool {
        matches!(self, Dir::Left | Dir::Right)
    }
}

/// The floor plan: one [`Cell`] per tile. Outside reads as empty.
#[derive(Clone)]
struct Plan {
    cells: Vec<Cell>,
}

impl Plan {
    fn new() -> Plan {
        Plan {
            cells: vec![Cell::Empty; (DUN_SIZE * DUN_SIZE) as usize],
        }
    }

    fn inside(x: i32, y: i32) -> bool {
        (0..DUN_SIZE).contains(&x) && (0..DUN_SIZE).contains(&y)
    }

    fn get(&self, (x, y): (i32, i32)) -> Cell {
        if Self::inside(x, y) {
            self.cells[(y * DUN_SIZE + x) as usize]
        } else {
            Cell::Empty
        }
    }

    fn set(&mut self, (x, y): (i32, i32), cell: Cell) {
        if Self::inside(x, y) {
            self.cells[(y * DUN_SIZE + x) as usize] = cell;
        }
    }

    fn empty_count(&self) -> usize {
        self.cells.iter().filter(|&&c| c == Cell::Empty).count()
    }
}

/// The way up to town on level 5.
const TO_TOWN: Miniset = Miniset {
    search: &[&[3, 3, 3, 3], &[3, 3, 3, 3], &[3, 3, 3, 3], &[3, 3, 3, 3]],
    replace: &[
        &[0, 0, 0, 0],
        &[0, 158, 160, 0],
        &[0, 159, 0, 0],
        &[0, 0, 0, 0],
    ],
};

/// A room: its wall rectangle, corners included.
#[derive(Debug, Clone, Copy)]
struct Room {
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
}

/// A hall to dig: from a spot on a new room's wall to a spot on its parent
/// room's wall, setting off in `dir`.
#[derive(Debug, Clone, Copy)]
struct Hall {
    from: (i32, i32),
    to: (i32, i32),
    dir: Dir,
}

/// True `percent`% of the time.
fn chance(rng: &mut Rng, percent: i32) -> bool {
    roll(rng, 100) < percent
}

pub(super) fn generate(rng: &mut Rng, _depth: u8, pieces: &QuestPieces) -> Generated {
    // A quest's set piece gets the first room, made a fixed size for it.
    let piece_room = pieces.set_piece.as_ref().map(|p| match p.quest {
        QuestId::Valor => (14, 20),
        QuestId::ChamberOfBone => (10, 10),
        _ => (15, 15),
    });
    loop {
        let Some((plan, first_room)) = lay_out(rng, piece_room) else {
            continue;
        };
        let mut tiles = tiles_from_plan(&plan);
        apply_rules(&mut tiles, TILE_FIXES);
        let mut protected = Mask::default();
        // Stairs and decorations stay out of the set piece's room.
        let mut keep_out = Mask::default();
        let mut set_piece_at = None;
        let mut quest_entrances = Vec::new();
        if let (Some(piece), Some((w, h))) = (&pieces.set_piece, piece_room) {
            let at = (first_room.x1 + 2, first_room.y1 + 2);
            piece.stamp(&mut tiles, &mut protected, at, FLOOR);
            // Like the original, the room's top wall gets no extra doors.
            for x in first_room.x1..first_room.x2 {
                protected.set(x, first_room.y1, true);
            }
            keep_out.fill(at.0, at.1, w - 1, h - 1);
            set_piece_at = Some(at);
            if piece.quest == QuestId::ChamberOfBone {
                let (x, y) = tile_to_pillar(at.0, at.1);
                quest_entrances.push((QuestId::ChamberOfBone, (x + 6, y + 7)));
            }
        }
        let mut rooms = Rooms::find(&tiles, FLOOR);
        rooms.fix(&tiles, &ROOM_FIXES);
        let mut stairs_mask = protected.clone();
        stairs_mask.add(&keep_out);
        let Some(up) = STAIRS_UP.place_protected(&mut tiles, &mut stairs_mask, rng, -1) else {
            continue;
        };
        let Some(down) = STAIRS_DOWN.place_protected(&mut tiles, &mut stairs_mask, rng, -1) else {
            continue;
        };
        STAIRS_UP.protect(&mut protected, up);
        STAIRS_DOWN.protect(&mut protected, down);
        let mut to_town = None;
        if pieces.shortcut {
            to_town = TO_TOWN.place_protected(&mut tiles, &mut stairs_mask, rng, -1);
            match to_town {
                Some(at) => TO_TOWN.protect(&mut protected, at),
                None => continue,
            }
        }
        make_sure_rooms_have_doors(&mut tiles, &protected);
        fix_doors(&mut tiles);
        fix_dirt_edges(&mut tiles);
        let mut decor_mask = protected;
        decor_mask.add(&keep_out);
        decorate(&mut tiles, &decor_mask, rng);
        let (ux, uy) = tile_to_pillar(up.0, up.1);
        let (dx, dy) = tile_to_pillar(down.0, down.1);
        return Generated {
            tiles,
            arrive_from_above: (ux + 5, uy + 4),
            arrive_from_below: (dx + 4, dy + 6),
            arrive_from_town: to_town.map(|(x, y)| {
                let (x, y) = tile_to_pillar(x, y);
                (x + 5, y + 4)
            }),
            rooms,
            set_piece_at,
            quest_entrances,
            gate_at: None,
            chambers: None,
        };
    }
}

/// Walls whose pillars all belong to one room (see "Rooms" in
/// `docs/mechanics/lighting.md`).
const ROOM_FIXES: [RoomFix; 5] = [
    RoomFix {
        tiles: &[14],
        when: Some(((0, -1), 10)),
        copies: TO_RIGHT,
    },
    RoomFix {
        tiles: &[15],
        when: Some(((1, 0), 11)),
        copies: TO_BOTTOM,
    },
    RoomFix {
        tiles: &[10],
        when: None,
        copies: TO_RIGHT,
    },
    RoomFix {
        tiles: &[11],
        when: None,
        copies: TO_BOTTOM,
    },
    RoomFix {
        tiles: &[16],
        when: None,
        copies: TO_ALL,
    },
];

/// Draws the floor plan: split the map into rooms, dig the halls between
/// them, then fill big empty areas with more rooms. The first room is
/// `first_size` (width, height) if given. Returns the plan and its first
/// room, or `None` if too much is still empty afterwards.
fn lay_out(rng: &mut Rng, first_size: Option<(i32, i32)>) -> Option<(Plan, Room)> {
    let mut plan = Plan::new();
    let mut rooms = Vec::new();
    let mut halls = Vec::new();
    split(
        &mut plan,
        &mut rooms,
        &mut halls,
        rng,
        (2, 2),
        (DUN_SIZE - 1, DUN_SIZE - 1),
        None,
        first_size,
    );
    let first_room = rooms[0];
    for hall in halls {
        dig_hall(&mut plan, rng, hall);
    }
    // Corners are plain walls from now on; hall floor gets walls around it.
    for y in 0..DUN_SIZE {
        for x in 0..DUN_SIZE {
            match plan.get((x, y)) {
                Cell::Corner(_) => plan.set((x, y), Cell::Wall),
                Cell::Hall => {
                    plan.set((x, y), Cell::Floor);
                    for (dx, dy) in NEIGHBOURS {
                        if plan.get((x + dx, y + dy)) == Cell::Empty {
                            plan.set((x + dx, y + dy), Cell::Wall);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    fill_voids(&mut plan, rng);
    (plan.empty_count() <= MAX_EMPTY).then_some((plan, first_room))
}

/// The eight squares around a tile.
const NEIGHBOURS: [(i32, i32); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// Puts a random room (`forced` size if given) into the area from `top_left` to
/// `bottom_right`, connects it to its parent room (if any; `toward` says
/// which way the parent is), then does the same in the four areas around
/// the new room.
#[allow(clippy::too_many_arguments)]
fn split(
    plan: &mut Plan,
    rooms: &mut Vec<Room>,
    halls: &mut Vec<Hall>,
    rng: &mut Rng,
    (x1, y1): (i32, i32),
    (x2, y2): (i32, i32),
    parent: Option<(usize, Dir)>,
    forced: Option<(i32, i32)>,
) {
    if rooms.len() >= MAX_ROOMS || x1 + 2 > x2 || y1 + 2 > y2 {
        return;
    }
    let (area_w, area_h) = (x2 - x1, y2 - y1);
    let size = |rng: &mut Rng, area: i32| {
        if area > ROOM_MIN {
            roll(rng, area.min(ROOM_MAX) - ROOM_MIN) + ROOM_MIN
        } else {
            area
        }
    };
    let (w, h) = (size(rng, area_w), size(rng, area_h));
    let (w, h) = forced.unwrap_or((w, h));
    let mut room = Room {
        x1: x1 + roll(rng, area_w),
        y1: y1 + roll(rng, area_h),
        x2: 0,
        y2: 0,
    };
    room.x2 = room.x1 + w;
    room.y2 = room.y1 + h;
    if room.x2 > x2 {
        room.x2 = x2;
        room.x1 = x2 - w;
    }
    if room.y2 > y2 {
        room.y2 = y2;
        room.y1 = y2 - h;
    }
    let limit = |v: i32| v.clamp(1, DUN_SIZE - 2);
    room = Room {
        x1: limit(room.x1),
        y1: limit(room.y1),
        x2: limit(room.x2),
        y2: limit(room.y2),
    };
    draw_room(plan, room);
    rooms.push(room);
    let id = rooms.len() - 1;

    if let Some((parent, toward)) = parent {
        let p = rooms[parent];
        // A random spot on the wall facing the parent (not a corner), and
        // one on the parent's facing wall.
        let along_x = |rng: &mut Rng, r: Room, w: i32| roll(rng, w - 2) + r.x1 + 1;
        let along_y = |rng: &mut Rng, r: Room, h: i32| roll(rng, h - 2) + r.y1 + 1;
        let (from, to) = match toward {
            Dir::Up => {
                let from = (along_x(rng, room, w), room.y1);
                (from, (along_x(rng, p, p.x2 - p.x1), p.y2))
            }
            Dir::Down => {
                let from = (along_x(rng, room, w), room.y2);
                (from, (along_x(rng, p, p.x2 - p.x1), p.y1))
            }
            Dir::Right => {
                let from = (room.x2, along_y(rng, room, h));
                (from, (p.x1, along_y(rng, p, p.y2 - p.y1)))
            }
            Dir::Left => {
                let from = (room.x1, along_y(rng, room, h));
                (from, (p.x2, along_y(rng, p, p.y2 - p.y1)))
            }
        };
        halls.push(Hall {
            from,
            to,
            dir: toward,
        });
    }

    // The four areas around the room, two tiles away from it, each
    // reaching to a different corner of the area (a pinwheel).
    let g = 2;
    let Room {
        x1: rx1,
        y1: ry1,
        x2: rx2,
        y2: ry2,
    } = room;
    let areas = if h > w {
        [
            ((x1 + g, y1 + g), (rx1 - g, ry2 - g), Dir::Right),
            ((rx2 + g, ry1 + g), (x2 - g, y2 - g), Dir::Left),
            ((x1 + g, ry2 + g), (rx2 - g, y2 - g), Dir::Up),
            ((rx1 + g, y1 + g), (x2 - g, ry1 - g), Dir::Down),
        ]
    } else {
        [
            ((x1 + g, y1 + g), (rx2 - g, ry1 - g), Dir::Down),
            ((rx1 + g, ry2 + g), (x2 - g, y2 - g), Dir::Up),
            ((x1 + g, ry1 + g), (rx1 - g, y2 - g), Dir::Right),
            ((rx2 + g, y1 + g), (x2 - g, ry2 - g), Dir::Left),
        ]
    };
    for (from, to, toward) in areas {
        split(plan, rooms, halls, rng, from, to, Some((id, toward)), None);
    }
}

/// Walls around the edge (corners marked as such), floor inside.
fn draw_room(plan: &mut Plan, r: Room) {
    for y in r.y1..=r.y2 {
        for x in r.x1..=r.x2 {
            let edge = x == r.x1 || x == r.x2 || y == r.y1 || y == r.y2;
            plan.set((x, y), if edge { Cell::Wall } else { Cell::Floor });
        }
    }
    plan.set((r.x1, r.y1), Cell::Corner(Corner::TopLeft));
    plan.set((r.x2, r.y1), Cell::Corner(Corner::TopRight));
    plan.set((r.x1, r.y2), Cell::Corner(Corner::BottomLeft));
    plan.set((r.x2, r.y2), Cell::Corner(Corner::BottomRight));
}

/// Makes `pos` a door, unless it's a corner or a door is right next to it.
fn make_door(plan: &mut Plan, (x, y): (i32, i32)) {
    let door_beside = [(-1, 0), (1, 0), (0, -1), (0, 1)]
        .iter()
        .any(|&(dx, dy)| plan.get((x + dx, y + dy)) == Cell::Door);
    if door_beside || matches!(plan.get((x, y)), Cell::Corner(_)) {
        return;
    }
    plan.set((x, y), Cell::Door);
}

/// Digs a hall that wanders from `hall.from` toward `hall.to`, turning
/// toward the goal more often the further away it is, sometimes one tile
/// wider on either side, and making doors where it goes through walls.
fn dig_hall(plan: &mut Plan, rng: &mut Rng, hall: Hall) {
    let widen_before = chance(rng, 50);
    let widen_after = chance(rng, 50);
    make_door(plan, hall.from);
    make_door(plan, hall.to);
    let mut dir = hall.dir;
    let step = dir.step();
    // Stop one tile short of the parent's wall (the door goes there).
    let end = (hall.to.0 - step.0, hall.to.1 - step.1);
    plan.set(end, Cell::Hall);
    let mut pos = hall.from;
    let mut in_room = false;
    // Halls always arrive; the limit only guards against looping forever.
    for _ in 0..4000 {
        // Don't walk off the map or out through a room's corner.
        if pos.0 >= DUN_SIZE - 2 && dir == Dir::Right {
            dir = Dir::Left;
        }
        if pos.1 >= DUN_SIZE - 2 && dir == Dir::Down {
            dir = Dir::Up;
        }
        if pos.0 <= 1 && dir == Dir::Left {
            dir = Dir::Right;
        }
        if pos.1 <= 1 && dir == Dir::Up {
            dir = Dir::Down;
        }
        dir = match (plan.get(pos), dir) {
            (Cell::Corner(Corner::TopLeft), Dir::Up | Dir::Left) => Dir::Right,
            (Cell::Corner(Corner::TopRight), Dir::Up | Dir::Right) => Dir::Down,
            (Cell::Corner(Corner::BottomLeft), Dir::Left | Dir::Down) => Dir::Up,
            (Cell::Corner(Corner::BottomRight), Dir::Right | Dir::Down) => Dir::Left,
            (_, d) => d,
        };
        let (sx, sy) = dir.step();
        let previous = pos;
        pos = (pos.0 + sx, pos.1 + sy);
        if plan.get(pos) == Cell::Empty {
            if in_room {
                // Just left a room: the wall we came through gets a door.
                make_door(plan, previous);
                in_room = false;
            } else {
                let sides = if dir.horizontal() {
                    [(0, -1), (0, 1)]
                } else {
                    [(-1, 0), (1, 0)]
                };
                for (wide, (ox, oy)) in [widen_before, widen_after].into_iter().zip(sides) {
                    let side = (pos.0 + ox, pos.1 + oy);
                    if wide && plan.get(side) == Cell::Empty {
                        plan.set(side, Cell::Hall);
                    }
                }
            }
            plan.set(pos, Cell::Hall);
        } else {
            if !in_room && plan.get(pos) == Cell::Wall {
                make_door(plan, pos);
            }
            if plan.get(pos) != Cell::Hall {
                in_room = true;
            }
        }
        dir = steer(rng, plan, dir, pos, end, hall.from);
        if pos == end {
            break;
        }
    }
}

/// Picks the hall's next direction: the further the goal is along an axis,
/// the likelier it turns that way; it also avoids running alongside the
/// goal or into rooms sideways.
fn steer(
    rng: &mut Rng,
    plan: &Plan,
    mut dir: Dir,
    pos: (i32, i32),
    end: (i32, i32),
    start: (i32, i32),
) -> Dir {
    let (dx, dy) = ((end.0 - pos.0).abs(), (end.1 - pos.1).abs());
    let toward_x = if end.0 <= pos.0 {
        Dir::Left
    } else {
        Dir::Right
    };
    let toward_y = if end.1 <= pos.1 { Dir::Up } else { Dir::Down };
    if dx > dy {
        if chance(rng, (2 * dx).min(30)) {
            dir = toward_x;
        }
    } else if chance(rng, (5 * dy).min(80)) {
        dir = toward_y;
    }
    if dy < 10 && pos.0 == end.0 && dir.horizontal() {
        dir = toward_y;
    }
    if dx < 10 && pos.1 == end.1 && !dir.horizontal() {
        dir = toward_x;
    }
    if dy == 1 && dx > 1 && !dir.horizontal() {
        dir = toward_x;
    }
    if dx == 1 && dy > 1 && dir.horizontal() {
        dir = toward_y;
    }
    let in_something = plan.get(pos) != Cell::Empty;
    if dx == 0 && in_something && dir.horizontal() {
        dir = if end.0 <= start.0 { Dir::Up } else { Dir::Down };
    }
    if dy == 0 && in_something && !dir.horizontal() {
        dir = if end.1 <= start.1 {
            Dir::Left
        } else {
            Dir::Right
        };
    }
    dir
}

/// Grows extra rooms into big empty areas next to existing rooms, until
/// few enough tiles are empty (or after 100 tries).
fn fill_voids(plan: &mut Plan, rng: &mut Rng) {
    let mut tries = 0;
    // Random spots are picked until 100 of them land on a wall (the outer
    // limit only guards against a plan without walls).
    for _ in 0..100_000 {
        if tries >= 100 || plan.empty_count() <= MAX_EMPTY {
            return;
        }
        let (x, y) = (roll(rng, DUN_SIZE - 2) + 1, roll(rng, DUN_SIZE - 2) + 1);
        if plan.get((x, y)) != Cell::Wall {
            continue;
        }
        tries += 1;
        // A straight piece of outer wall: floor on one side (three tiles),
        // nothing on the other (three tiles). Grow into the empty side.
        let is = |dx: i32, dy: i32, c: Cell| plan.get((x + dx, y + dy)) == c;
        let (e, f) = (Cell::Empty, Cell::Floor);
        let into = if is(-1, 0, e) && is(1, 0, f) {
            (is(1, -1, f) && is(1, 1, f) && is(-1, -1, e) && is(-1, 1, e)).then_some(Dir::Left)
        } else if is(1, 0, e) && is(-1, 0, f) {
            (is(-1, -1, f) && is(-1, 1, f) && is(1, -1, e) && is(1, 1, e)).then_some(Dir::Right)
        } else if is(0, -1, e) && is(0, 1, f) {
            (is(-1, 1, f) && is(1, 1, f) && is(-1, -1, e) && is(1, -1, e)).then_some(Dir::Up)
        } else if is(0, 1, e) && is(0, -1, f) {
            (is(-1, -1, f) && is(1, -1, f) && is(-1, 1, e) && is(1, 1, e)).then_some(Dir::Down)
        } else {
            None
        };
        if let Some(into) = into {
            grow_room(plan, (x, y), into);
        }
    }
}

/// Grows a room from the wall tile `wall` into the empty space on its
/// `into` side: first as wide as the empty space allows along the wall (up
/// to 14 tiles), then as deep as it allows (up to 12), two tiles short of
/// whatever is in the way. Rooms smaller than 6×6 aren't made.
fn grow_room(plan: &mut Plan, wall: (i32, i32), into: Dir) {
    // Work in (u, v) coordinates: u points into the void, v along the wall.
    let (du, dv) = if into.horizontal() {
        (into.step(), (0, 1))
    } else {
        (into.step(), (1, 0))
    };
    let at = |u: i32, v: i32| (wall.0 + du.0 * u + dv.0 * v, wall.1 + du.1 * u + dv.1 * v);
    let along_v = |p: (i32, i32)| p.0 * dv.0 + p.1 * dv.1;
    let along_u = |p: (i32, i32)| p.0 * du.0.abs() + p.1 * du.1.abs();
    let size = DUN_SIZE - 1;

    // Along the wall, on the first empty row.
    let (mut v1, mut v2) = (-1, 1);
    let (mut grow1, mut grow2) = (true, true);
    while grow1 || grow2 {
        if along_v(at(1, v1)) == 0 {
            grow1 = false;
        }
        if along_v(at(1, v2)) == size {
            grow2 = false;
        }
        if v2 - v1 >= 14 {
            grow1 = false;
            grow2 = false;
        }
        if grow1 {
            v1 -= 1;
        }
        if grow2 {
            v2 += 1;
        }
        if plan.get(at(1, v1)) != Cell::Empty {
            grow1 = false;
        }
        if plan.get(at(1, v2)) != Cell::Empty {
            grow2 = false;
        }
    }
    v1 += 2;
    v2 -= 2;
    if v2 - v1 <= 5 {
        return;
    }
    // Away from the wall, while the whole row is empty.
    let mut depth = 1;
    loop {
        let edge = along_u(at(depth, v1));
        if edge == 0 || edge == size || depth >= 12 {
            break;
        }
        if (v1..=v2).any(|v| plan.get(at(depth, v)) != Cell::Empty) {
            break;
        }
        depth += 1;
    }
    depth -= 2;
    if depth <= 5 {
        return;
    }
    let (a, b) = (at(0, v1), at(depth, v2));
    let room = Room {
        x1: a.0.min(b.0),
        y1: a.1.min(b.1),
        x2: a.0.max(b.0),
        y2: a.1.max(b.1),
    };
    for y in room.y1..=room.y2 {
        for x in room.x1..=room.x2 {
            let edge = x == room.x1 || x == room.x2 || y == room.y1 || y == room.y2;
            plan.set((x, y), if edge { Cell::Wall } else { Cell::Floor });
        }
    }
    knock_through(plan, room);
}

/// Opens the new room's walls where there is floor on both sides, and
/// turns doors just outside them into floor.
fn knock_through(plan: &mut Plan, r: Room) {
    for x in r.x1 + 1..r.x2 {
        for (y, outside) in [(r.y1, r.y1 - 1), (r.y2, r.y2 + 1)] {
            if plan.get((x, y - 1)) == Cell::Floor && plan.get((x, y + 1)) == Cell::Floor {
                plan.set((x, y), Cell::Floor);
            }
            if plan.get((x, outside)) == Cell::Door {
                plan.set((x, outside), Cell::Floor);
            }
        }
    }
    for y in r.y1 + 1..r.y2 {
        for (x, outside) in [(r.x1, r.x1 - 1), (r.x2, r.x2 + 1)] {
            if plan.get((x - 1, y)) == Cell::Floor && plan.get((x + 1, y)) == Cell::Floor {
                plan.set((x, y), Cell::Floor);
            }
            if plan.get((outside, y)) == Cell::Door {
                plan.set((outside, y), Cell::Floor);
            }
        }
    }
}

/// Whether plan cell `cell` fits pattern code `code` (see [`PATTERNS`]).
fn fits(code: u8, cell: Cell) -> bool {
    use Cell::*;
    match code {
        0 => true,
        1 => cell == Wall,
        2 => cell == Floor,
        3 => cell == Door,
        4 => cell == Empty,
        5 => matches!(cell, Door | Floor),
        6 => matches!(cell, Door | Wall),
        7 => matches!(cell, Empty | Floor),
        8 => cell != Empty,
        _ => false,
    }
}

/// Turns the floor plan into tiles: each tile is the result of the last
/// pattern its 3×3 neighbourhood matches.
fn tiles_from_plan(plan: &Plan) -> TileGrid {
    let mut tiles = TileGrid::filled(DIRT);
    for (x, y) in TileGrid::positions() {
        let matches = |cells: &[u8; 9]| {
            cells.iter().enumerate().all(|(i, &code)| {
                let (nx, ny) = (x + i as i32 % 3 - 1, y + i as i32 / 3 - 1);
                !Plan::inside(nx, ny) || fits(code, plan.get((nx, ny)))
            })
        };
        if let Some(&(_, tile)) = PATTERNS.iter().rev().find(|(cells, _)| matches(cells)) {
            tiles.set(x, y, tile);
        }
    }
    tiles
}

/// Small corrections where the patterns left mismatched wall pieces.
const TILE_FIXES: &[(u8, (i32, i32), u8, u8)] = &[
    (1, (0, 1), 3, 1),
    (3, (0, 1), 1, 3),
    (3, (1, 0), 7, 3),
    (2, (1, 0), 3, 2),
    (11, (1, 0), 14, 16),
];

/// Every straight wall between two floor areas gets at least one door,
/// so no room is shut off; doors not facing floor become plain wall.
fn make_sure_rooms_have_doors(tiles: &mut TileGrid, protected: &Mask) {
    for (x, y) in TileGrid::positions() {
        if tiles.get(x, y) == VDOOR && tiles.get(x - 1, y) != FLOOR {
            tiles.set(x, y, VWALL);
        }
        if tiles.get(x, y) == HDOOR && tiles.get(x, y - 1) != FLOOR {
            tiles.set(x, y, HWALL);
        }
    }
    // Runs of wall along x with floor above and below, then along y with
    // floor left and right.
    for (along_x, wall, door) in [(true, HWALL, HDOOR), (false, VWALL, VDOOR)] {
        let at = |a: i32, b: i32| if along_x { (a, b) } else { (b, a) };
        for b in 1..DUN_SIZE - 1 {
            let mut a = 1;
            while a < DUN_SIZE - 1 {
                let is_divider = |a: i32| {
                    let (x, y) = at(a, b);
                    let t = tiles.get(x, y);
                    let (s1, s2) = if along_x {
                        (tiles.get(x, y - 1), tiles.get(x, y + 1))
                    } else {
                        (tiles.get(x - 1, y), tiles.get(x + 1, y))
                    };
                    (t == wall || t == door) && s1 == FLOOR && s2 == FLOOR
                };
                let (sx, sy) = at(a, b);
                if protected.get(sx, sy) || !is_divider(a) {
                    a += 1;
                    continue;
                }
                let mut has_door = false;
                while is_divider(a) {
                    let (x, y) = at(a, b);
                    has_door |= tiles.get(x, y) == door;
                    a += 1;
                }
                let (lx, ly) = at(a - 1, b);
                if !has_door && !protected.get(lx, ly) {
                    tiles.set(lx, ly, door);
                }
                a += 1;
            }
        }
    }
}

/// Doors right at a wall corner use the matching corner-door tiles.
fn fix_doors(tiles: &mut TileGrid) {
    for y in 1..DUN_SIZE {
        for x in 1..DUN_SIZE {
            if tiles.get(x, y) == VDOOR && tiles.get(x, y - 1) == FLOOR {
                tiles.set(x, y, 7);
            }
            if tiles.get(x, y) == HDOOR && tiles.get(x - 1, y) == FLOOR {
                tiles.set(x, y, 9);
            }
        }
    }
}

/// Rock edges that don't continue get their end pieces: (tile, neighbour
/// offset, neighbour that continues the edge, end piece).
const DIRT_ENDS: [(u8, (i32, i32), u8, u8); 6] = [
    (13, (1, 0), 11, 146),
    (11, (1, 0), 11, 144),
    (15, (1, 0), 11, 148),
    (10, (0, 1), 10, 143),
    (13, (0, 1), 10, 146),
    (14, (0, 1), 15, 147),
];

fn fix_dirt_edges(tiles: &mut TileGrid) {
    for (x, y) in TileGrid::positions() {
        for (tile, (dx, dy), continues, end) in DIRT_ENDS {
            if tiles.get(x, y) == tile && tiles.get(x + dx, y + dy) != continues {
                tiles.set(x, y, end);
            }
        }
    }
}

/// Moved doors, arch shadows, rubble, puddles, cracks and gore, then
/// random decorated variants and shadows.
fn decorate(tiles: &mut TileGrid, protected: &Mask, rng: &mut Rng) {
    for set in &DOOR_SHIFTS {
        scatter(set, 100, tiles, protected, rng);
    }
    for set in &ARCH_SHADOWS {
        scatter(set, 100, tiles, protected, rng);
    }
    scatter(&CRUSHED_COLUMN, 99, tiles, protected, rng);
    for (set, percent) in &SMALL_DECORATIONS {
        scatter(set, *percent, tiles, protected, rng);
    }
    for set in &GORE {
        scatter(set, 1, tiles, protected, rng);
    }
    for (set, percent) in BIG_DECORATIONS
        .iter()
        .zip([3, 3, 3, 3, 3, 20, 20, 3, 20, 20])
    {
        scatter(set, percent, tiles, protected, rng);
    }
    vary_tiles(tiles, protected, rng);
    apply_shadows(tiles, protected, &SHADOW_BASE, &SHADOWS);
}

/// Single-tile variants: cracked and broken walls, and a bit of rubble
/// (`search` → `replace`, chance in percent).
const SMALL_DECORATIONS: [(Miniset, i32); 7] = [
    (
        Miniset {
            search: &[&[VWALL]],
            replace: &[&[80]],
        },
        10,
    ),
    (
        Miniset {
            search: &[&[VWALL]],
            replace: &[&[81]],
        },
        10,
    ),
    (
        Miniset {
            search: &[&[VWALL]],
            replace: &[&[82]],
        },
        10,
    ),
    (
        Miniset {
            search: &[&[HWALL]],
            replace: &[&[84]],
        },
        10,
    ),
    (
        Miniset {
            search: &[&[HWALL]],
            replace: &[&[85]],
        },
        10,
    ),
    (
        Miniset {
            search: &[&[HWALL]],
            replace: &[&[86]],
        },
        10,
    ),
    (
        Miniset {
            search: &[&[8]],
            replace: &[&[87]],
        },
        50,
    ),
];

/// Goes over every position where `set` matches and stamps it there with
/// `percent`% chance, unless the same piece is already close by.
fn scatter(set: &Miniset, percent: i32, tiles: &mut TileGrid, protected: &Mask, rng: &mut Rng) {
    let (w, h) = (set.search[0].len() as i32, set.search.len() as i32);
    let first = set.replace[0][0];
    for y in 0..DUN_SIZE - h {
        for x in 0..DUN_SIZE - w {
            if !set.matches(tiles, protected, x, y) {
                continue;
            }
            let nearby = first != 0
                && ((y - h).max(0)..(y + 2 * h).min(DUN_SIZE)).any(|yy| {
                    ((x - w).max(0)..(x + 2 * w).min(DUN_SIZE)).any(|xx| tiles.get(xx, yy) == first)
                });
            if nearby || !chance(rng, percent) {
                continue;
            }
            set.stamp(tiles, x, y);
        }
    }
}

/// Gives one in four tiles a random variant of the same kind (cracks,
/// stains, …), unless that variant is already within two tiles.
fn vary_tiles(tiles: &mut TileGrid, protected: &Mask, rng: &mut Rng) {
    for (x, y) in TileGrid::positions() {
        if roll(rng, 4) != 0 || protected.get(x, y) {
            continue;
        }
        let kind = DECORATION_BASE
            .get(usize::from(tiles.get(x, y)))
            .copied()
            .unwrap_or(0);
        if kind == 0 {
            continue;
        }
        let variants: Vec<u8> = (0..DECORATION_BASE.len())
            .filter(|&i| DECORATION_BASE[i] == kind)
            .map(|i| i as u8)
            .collect();
        let pick = variants[roll(rng, 16) as usize % variants.len()];
        let close = (y - 2..y + 2).any(|yy| (x - 2..x + 2).any(|xx| tiles.get(xx, yy) == pick));
        if !close {
            tiles.set(x, y, pick);
        }
    }
}

/// Shadow rules (see [`apply_shadows`]): floor at the foot of a pillar
/// gets a shadow.
const SHADOWS: [[u8; 7]; 2] = [[6, 3, 0, 3, 48, 0, 50], [9, 3, 0, 3, 48, 0, 50]];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_have_rooms_halls_and_doors_and_few_empty_tiles() {
        let mut rng = Rng::new(5);
        let (plan, _) = (0..50)
            .find_map(|_| lay_out(&mut rng, None))
            .expect("a plan");
        let count = |c: Cell| plan.cells.iter().filter(|&&x| x == c).count();
        assert!(plan.empty_count() <= MAX_EMPTY);
        assert!(count(Cell::Floor) > 300, "floor {}", count(Cell::Floor));
        assert!(count(Cell::Door) > 3, "doors {}", count(Cell::Door));
        assert_eq!(count(Cell::Hall), 0, "halls became floor");
        assert!(!plan.cells.iter().any(|c| matches!(c, Cell::Corner(_))));
    }

    #[test]
    fn patterns_turn_empty_into_rock_and_floor_into_floor() {
        let mut plan = Plan::new();
        for y in 10..20 {
            for x in 10..20 {
                let edge = x == 10 || x == 19 || y == 10 || y == 19;
                plan.set((x, y), if edge { Cell::Wall } else { Cell::Floor });
            }
        }
        let tiles = tiles_from_plan(&plan);
        assert_eq!(tiles.get(2, 2), DIRT);
        assert_eq!(tiles.get(15, 15), FLOOR);
        assert_eq!(tiles.get(15, 10), HWALL, "top wall runs along x");
        assert_eq!(tiles.get(10, 15), VWALL, "left wall runs along y");
    }
}
