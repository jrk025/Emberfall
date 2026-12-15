//! Doors in dungeon levels. A door is a pillar showing a closed door; to
//! open it, Diablo swaps that pillar (and for Cathedral doors, the door
//! frame next to it) for "open" versions. Closed door pillars are solid,
//! open ones aren't. See "Doors" in `docs/mechanics/dungeons.md`.
//!
//! Door objects ([`crate::object`]) open and shut them; the level starts
//! with every door closed.

use super::Theme;
use crate::level::{GridPos, Level};

/// Which wall a door sits in. A *left* door is in a wall running along y
/// (its frame is the pillar at −y); a *right* door is in a wall running
/// along x (its frame is the pillar at −x).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DoorSide {
    /// In a wall running along y.
    Left,
    /// In a wall running along x.
    Right,
}

/// One door found in a level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Door {
    /// The door's pillar position.
    pub pos: GridPos,
    /// Which wall it sits in.
    pub side: DoorSide,
}

/// A theme's door pillars (counting from 0, like [`Level::pillar`]).
struct DoorPillars {
    /// Closed left-door pillars and the pillar each one opens to.
    left: &'static [(u16, u16)],
    /// Closed right-door pillars and the pillar each one opens to.
    right: &'static [(u16, u16)],
    /// Special sprite drawn over an open left / right door (the arch top
    /// that must cover a player standing in the doorway), if any.
    specials: Option<(u8, u8)>,
    /// Door-frame pillars next to an opened door: (frame, open version for
    /// a left door, open version for a right door).
    frames: &'static [(u16, u16, u16)],
}

/// Cathedral: pillar 213 is a closed door with blood on it, which opens to
/// a blood pool (407) instead of a plain open door (392).
const CATHEDRAL: DoorPillars = DoorPillars {
    left: &[(43, 392), (50, 392), (213, 407)],
    right: &[(45, 394), (55, 394)],
    specials: Some((7, 8)),
    frames: &[
        (42, 391, 391),
        (44, 393, 393),
        (49, 410, 411),
        (53, 396, 396),
        (54, 397, 397),
        (60, 398, 398),
        (66, 399, 399),
        (67, 400, 400),
        (68, 402, 402),
        (69, 403, 403),
        (71, 405, 405),
        (211, 406, 406),
        (353, 408, 408),
        (354, 409, 409),
        (410, 395, 395),
        (411, 395, 395),
    ],
};

/// Catacombs: generated levels already use the open-door pillars (12, 16)
/// or a variant (540, 541); Diablo closes them (537, 539) when it places
/// the door objects.
const CATACOMBS: DoorPillars = DoorPillars {
    left: &[(12, 12), (540, 12), (537, 12)],
    right: &[(16, 16), (541, 16), (539, 16)],
    specials: Some((5, 6)),
    frames: &[],
};

const CAVES: DoorPillars = DoorPillars {
    left: &[(530, 537)],
    right: &[(533, 540)],
    specials: None,
    frames: &[],
};

const HELL: DoorPillars = DoorPillars {
    left: &[],
    right: &[],
    specials: None,
    frames: &[],
};

/// The Crypt: its arch tops stand there with the doors shut, too.
const CRYPT: DoorPillars = DoorPillars {
    left: &[(76, 205)],
    right: &[(79, 208)],
    specials: None,
    frames: &[
        (74, 203, 203),
        (78, 207, 207),
        (85, 231, 233),
        (90, 214, 214),
        (92, 217, 217),
        (98, 219, 219),
        (110, 221, 221),
        (112, 223, 223),
        (114, 225, 225),
        (116, 227, 227),
        (118, 229, 229),
        (231, 211, 211),
        (233, 211, 211),
    ],
};

fn pillars(theme: Theme) -> &'static DoorPillars {
    match theme {
        Theme::Cathedral => &CATHEDRAL,
        Theme::Catacombs => &CATACOMBS,
        Theme::Caves => &CAVES,
        Theme::Hell | Theme::Nest => &HELL,
        Theme::Crypt => &CRYPT,
    }
}

/// Every door in `level`, row by row.
pub fn find_doors(theme: Theme, level: &Level) -> Vec<Door> {
    let table = pillars(theme);
    let size = crate::level::GRID_SIZE as i32;
    let mut doors = Vec::new();
    for y in 0..size {
        for x in 0..size {
            let Some(p) = level.pillar((x, y)) else {
                continue;
            };
            if table.left.iter().any(|&(closed, _)| closed == p) {
                doors.push(Door {
                    pos: (x, y),
                    side: DoorSide::Left,
                });
            } else if table.right.iter().any(|&(closed, _)| closed == p) {
                doors.push(Door {
                    pos: (x, y),
                    side: DoorSide::Right,
                });
            }
        }
    }
    doors
}

/// Opens `door`: swaps its pillar (and its frame's) for the open versions
/// and adds the arch-top special sprite. Does nothing if the pillar at the
/// door's position isn't a closed door.
pub fn open_door(theme: Theme, level: &mut Level, door: Door) {
    let table = pillars(theme);
    let (list, frame_pos) = match door.side {
        DoorSide::Left => (table.left, (door.pos.0, door.pos.1 - 1)),
        DoorSide::Right => (table.right, (door.pos.0 - 1, door.pos.1)),
    };
    let Some(closed) = level.pillar(door.pos) else {
        return;
    };
    let Some(&(_, open)) = list.iter().find(|&&(c, _)| c == closed) else {
        return;
    };
    level.set_pillar(door.pos, open);
    let left = door.side == DoorSide::Left;
    if let Some((for_left, for_right)) = table.specials {
        level.set_special(door.pos, if left { for_left } else { for_right });
    }
    if let Some(frame) = level.pillar(frame_pos)
        && let Some(&(_, for_left, for_right)) = table.frames.iter().find(|f| f.0 == frame)
    {
        level.set_pillar(frame_pos, if left { for_left } else { for_right });
    }
}

/// The pillar a door of `theme` on `side` shows when closed, where it's
/// always the same (Catacombs and Caves); `None` where each door keeps its
/// own (the Cathedral).
pub fn closed_pillar(theme: Theme, side: DoorSide) -> Option<u16> {
    match (theme, side) {
        (Theme::Catacombs, DoorSide::Left) => Some(537),
        (Theme::Catacombs, DoorSide::Right) => Some(539),
        (Theme::Caves, DoorSide::Left) => Some(530),
        (Theme::Caves, DoorSide::Right) => Some(533),
        _ => None,
    }
}

/// The door frame next to `door`: at −y for a left door, −x for a right
/// one.
pub fn frame_square(door: Door) -> GridPos {
    match door.side {
        DoorSide::Left => (door.pos.0, door.pos.1 - 1),
        DoorSide::Right => (door.pos.0 - 1, door.pos.1),
    }
}

/// Puts a shut door's frame pillar back to `closed`, what it was before
/// the door opened. A frame shared by two doors (pillar 49 in the
/// Cathedral, 85 in the Crypt) stays in its "other door open" look while
/// that door is still open.
pub fn restore_frame(level: &mut Level, door: Door, closed: u16) {
    let at = frame_square(door);
    let pillar = match (closed, level.pillar(at), door.side) {
        (49, Some(395), DoorSide::Left) => 411,
        (49, Some(395), DoorSide::Right) => 410,
        (85, Some(211), DoorSide::Left) => 233,
        (85, Some(211), DoorSide::Right) => 231,
        _ => closed,
    };
    level.set_pillar(at, pillar);
}

/// Opens every door in `level`.
pub fn open_all_doors(theme: Theme, level: &mut Level) {
    for door in find_doors(theme, level) {
        open_door(theme, level, door);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_a_cathedral_door_swaps_door_and_frame() {
        let mut level = Level::filled(13, Vec::new());
        level.set_pillar((10, 10), 43);
        level.set_pillar((10, 9), 49);
        level.set_pillar((20, 20), 55);
        level.set_pillar((19, 20), 49);
        let doors = find_doors(Theme::Cathedral, &level);
        assert_eq!(
            doors,
            [
                Door {
                    pos: (10, 10),
                    side: DoorSide::Left
                },
                Door {
                    pos: (20, 20),
                    side: DoorSide::Right
                },
            ]
        );
        open_all_doors(Theme::Cathedral, &mut level);
        assert_eq!(level.pillar((10, 10)), Some(392));
        assert_eq!(level.pillar((10, 9)), Some(410));
        assert_eq!(level.special((10, 10)), Some(7));
        assert_eq!(level.pillar((20, 20)), Some(394));
        assert_eq!(level.pillar((19, 20)), Some(411));
        assert_eq!(level.special((20, 20)), Some(8));
        assert!(find_doors(Theme::Cathedral, &level).is_empty(), "all open");
    }

    #[test]
    fn hell_has_no_doors() {
        let level = Level::filled(43, Vec::new());
        assert!(find_doors(Theme::Hell, &level).is_empty());
    }
}
