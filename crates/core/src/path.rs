//! Finding a way across the level grid (our own A* search).
//!
//! Rules from Diablo (see `docs/mechanics/player-movement.md`): a step goes
//! to one of the 8 neighbors, which must be walkable, and a diagonal step
//! must not squeeze between walls.
//!
//! In the search, straight steps cost 2 and diagonal steps 3 (in the game
//! all steps take the same time); this gives straighter paths. If the goal
//! can't be reached, the path goes to the closest reachable square.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::direction::Direction;
use crate::level::{GRID_SIZE, GridPos};

/// What the path finder needs to know about the level.
pub trait Terrain {
    /// Can a character stand on this square?
    fn walkable(&self, pos: GridPos) -> bool;
    /// Is this square a wall (for the corner rule)?
    fn wall(&self, pos: GridPos) -> bool;
    /// Is this square only taken by another hero, who will move on?
    fn friend_on(&self, _pos: GridPos) -> bool {
        false
    }
}

/// Search cost of a step changing one grid coordinate.
const STRAIGHT: u32 = 2;
/// Search cost of a step changing both grid coordinates.
const DIAGONAL: u32 = 3;

/// The square one step from `pos` in direction `dir`.
pub fn step(pos: GridPos, dir: Direction) -> GridPos {
    let (dx, dy) = dir.grid_step();
    (pos.0 + dx, pos.1 + dy)
}

/// Can a character on `from` take one step in direction `dir`?
pub fn can_step(terrain: &impl Terrain, from: GridPos, dir: Direction) -> bool {
    let to = step(from, dir);
    if !terrain.walkable(to) {
        return false;
    }
    if dir.is_grid_diagonal() {
        // The two squares beside the step must not be walls.
        let (dx, dy) = dir.grid_step();
        if terrain.wall((from.0 + dx, from.1)) || terrain.wall((from.0, from.1 + dy)) {
            return false;
        }
    }
    true
}

/// Estimated cost from `a` to `b` (never more than the real cost).
fn estimate(a: GridPos, b: GridPos) -> u32 {
    let dx = a.0.abs_diff(b.0);
    let dy = a.1.abs_diff(b.1);
    let (low, high) = (dx.min(dy), dx.max(dy));
    DIAGONAL * low + STRAIGHT * (high - low)
}

fn index(pos: GridPos) -> Option<usize> {
    let size = GRID_SIZE as i32;
    ((0..size).contains(&pos.0) && (0..size).contains(&pos.1))
        .then(|| pos.1 as usize * GRID_SIZE + pos.0 as usize)
}

/// The steps from `start` to `goal`, or to the reachable square nearest the
/// goal if it can't be reached. Empty if already there (or nowhere better).
pub fn find_path(terrain: &impl Terrain, start: GridPos, goal: GridPos) -> Vec<Direction> {
    search(terrain, start, goal, u32::MAX)
}

/// Like [`find_path`], but gives up on squares further than `max_steps`
/// steps away (monsters only look a short way ahead). Cheap even when the
/// goal can't be reached.
pub fn find_short_path(
    terrain: &impl Terrain,
    start: GridPos,
    goal: GridPos,
    max_steps: u32,
) -> Vec<Direction> {
    search(terrain, start, goal, max_steps * DIAGONAL)
}

/// The A* search behind both: squares costing more than `max_cost` to reach
/// aren't explored.
fn search(terrain: &impl Terrain, start: GridPos, goal: GridPos, max_cost: u32) -> Vec<Direction> {
    let Some(start_index) = index(start) else {
        return Vec::new();
    };
    let cells = GRID_SIZE * GRID_SIZE;
    let mut cost = vec![u32::MAX; cells];
    // The direction of the step that reached each square.
    let mut came_by: Vec<Option<Direction>> = vec![None; cells];
    // Min-heap of (estimated total, tie-breaker, square).
    let mut open = BinaryHeap::new();

    cost[start_index] = 0;
    open.push(Reverse((estimate(start, goal), 0u32, start)));
    // The best square so far: closest to the goal, then cheapest to reach.
    let mut best = (estimate(start, goal), 0, start);

    while let Some(Reverse((_, _, pos))) = open.pop() {
        let here = cost[index(pos).expect("only grid squares are queued")];
        let left = estimate(pos, goal);
        if (left, here) < (best.0, best.1) {
            best = (left, here, pos);
        }
        if pos == goal {
            break;
        }
        for dir in Direction::ALL {
            if !can_step(terrain, pos, dir) {
                continue;
            }
            let next = step(pos, dir);
            let Some(i) = index(next) else { continue };
            let step_cost = if dir.is_grid_diagonal() {
                DIAGONAL
            } else {
                STRAIGHT
            };
            let new_cost = here + step_cost;
            if new_cost < cost[i] && new_cost <= max_cost {
                cost[i] = new_cost;
                came_by[i] = Some(dir);
                // Prefer the square closer to the goal among equal totals.
                open.push(Reverse((
                    new_cost + estimate(next, goal),
                    estimate(next, goal),
                    next,
                )));
            }
        }
    }

    // Walk back from the best square to the start.
    let mut steps = Vec::new();
    let mut pos = best.2;
    while pos != start {
        let dir = came_by[index(pos).expect("on the grid")].expect("reached squares have a step");
        steps.push(dir);
        let (dx, dy) = dir.grid_step();
        pos = (pos.0 - dx, pos.1 - dy);
    }
    steps.reverse();
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test map: '#' wall, 'o' blocked but not a wall (for example a person).
    struct Map(Vec<&'static str>);

    impl Map {
        fn at(&self, pos: GridPos) -> char {
            if pos.0 < 0 || pos.1 < 0 {
                return '#';
            }
            self.0
                .get(pos.1 as usize)
                .and_then(|row| row.chars().nth(pos.0 as usize))
                .unwrap_or('#')
        }
    }

    impl Terrain for Map {
        fn walkable(&self, pos: GridPos) -> bool {
            self.at(pos) == '.'
        }
        fn wall(&self, pos: GridPos) -> bool {
            self.at(pos) == '#'
        }
    }

    fn walk(start: GridPos, steps: &[Direction]) -> GridPos {
        steps.iter().fold(start, |p, &d| step(p, d))
    }

    #[test]
    fn straight_lines_take_the_fewest_steps() {
        let map = Map(vec!["........"; 8]);
        let path = find_path(&map, (0, 0), (5, 5));
        assert_eq!(path, vec![Direction::South; 5]);
        let path = find_path(&map, (0, 0), (6, 2));
        assert_eq!(path.len(), 6);
        assert_eq!(walk((0, 0), &path), (6, 2));
        assert!(find_path(&map, (3, 3), (3, 3)).is_empty());
    }

    #[test]
    fn goes_around_walls_and_never_cuts_corners() {
        let map = Map(vec![
            "....", //
            ".#..", //
            "..#.", //
            "....",
        ]);
        // (1,2) -> (2,1) would squeeze between the walls at (1,1) and (2,2).
        assert!(!can_step(&map, (1, 2), Direction::East));
        let path = find_path(&map, (1, 2), (2, 1));
        assert!(path.len() > 1);
        assert_eq!(walk((1, 2), &path), (2, 1));
        // People block squares but not corners.
        let map = Map(vec!["...", ".o.", "..."]);
        assert!(
            !can_step(&map, (0, 0), Direction::South),
            "can't walk onto them"
        );
        assert!(
            can_step(&map, (0, 1), Direction::East),
            "but can pass beside them"
        );
    }

    #[test]
    fn unreachable_goals_lead_as_close_as_possible() {
        let map = Map(vec![
            ".....", //
            ".###.", //
            ".#o#.", //
            ".###.", //
            ".....",
        ]);
        let path = find_path(&map, (0, 0), (2, 2));
        let end = walk((0, 0), &path);
        assert!(map.walkable(end));
        // The nearest reachable squares are the middles of the ring's sides.
        assert_eq!(estimate(end, (2, 2)), 4);
        // Clicking next to a person: we end up beside them.
        let map = Map(vec![".....", ".....", "..o..", ".....", "....."]);
        let end = walk((0, 0), &find_path(&map, (0, 0), (2, 2)));
        assert_eq!((end.0 - 2).abs().max((end.1 - 2).abs()), 1);
    }

    #[test]
    fn short_searches_stop_after_a_few_steps() {
        // The way round the wall is 9 steps long.
        let map = Map(vec![
            "........", //
            "######..", //
            "........",
        ]);
        let long = find_short_path(&map, (0, 0), (0, 2), 25);
        assert_eq!(walk((0, 0), &long), (0, 2));
        let short = find_short_path(&map, (0, 0), (0, 2), 3);
        assert!(short.len() <= 3, "never further than allowed");
        assert_ne!(walk((0, 0), &short), (0, 2));
    }
}
