//! The automap: which tiles of the level the player has explored and how
//! each one looks on the map (see "Automap" in
//! `docs/mechanics/lighting.md`).
//!
//! The map uses the 40×40 tile grid. A tile is explored once the player
//! sees one of its pillars; seeing a wall also explores the rock tile
//! behind it, so the outside of walls shows on the map.

use d1_formats::{MapFlags, MapShape, MapTile};

use crate::dungeon::{DUN_SIZE, TileGrid, pillar_to_tile};
use crate::level::GridPos;

/// A dungeon level's automap.
#[derive(Debug, Clone)]
pub struct Automap {
    /// How each tile looks on the map, row by row.
    tiles: Vec<MapTile>,
    /// Which tiles the player has explored, row by row.
    explored: Vec<bool>,
}

fn index(x: i32, y: i32) -> Option<usize> {
    TileGrid::inside(x, y).then(|| (y * DUN_SIZE + x) as usize)
}

/// How tile `(x, y)` of `tiles` looks, where `looks[n − 1]` is how tile
/// number `n` looks. A corner between an arch on its left and one above is
/// drawn as a pillar.
fn look_at(tiles: &TileGrid, looks: &[MapTile], x: i32, y: i32) -> MapTile {
    let look = |x, y| {
        let number = usize::from(tiles.get(x, y));
        number
            .checked_sub(1)
            .and_then(|i| looks.get(i))
            .copied()
            .unwrap_or_default()
    };
    let mut tile = look(x, y);
    if tile.shape == MapShape::Corner
        && look(x - 1, y).flags.has(MapFlags::RIGHT_ARCH)
        && look(x, y - 1).flags.has(MapFlags::LEFT_ARCH)
    {
        tile.shape = MapShape::Pillar;
    }
    tile
}

impl Automap {
    /// The map of a level made of `tiles`, where `looks[n − 1]` is how tile
    /// number `n` looks (an AMP file). Nothing is explored yet.
    pub fn new(tiles: &TileGrid, looks: &[MapTile]) -> Automap {
        Automap {
            tiles: TileGrid::positions()
                .map(|(x, y)| look_at(tiles, looks, x, y))
                .collect(),
            explored: vec![false; map_len()],
        }
    }

    /// Takes the look of tiles `(x1, y1)` to `(x2, y2)` (both included)
    /// from `tiles` again, after a quest event changed them.
    pub fn retile(
        &mut self,
        tiles: &TileGrid,
        looks: &[MapTile],
        (x1, y1): (i32, i32),
        (x2, y2): (i32, i32),
    ) {
        for y in y1..=y2 {
            for x in x1..=x2 {
                if let Some(i) = index(x, y) {
                    self.tiles[i] = look_at(tiles, looks, x, y);
                }
            }
        }
    }

    /// How tile `(x, y)` looks (nothing outside the grid).
    pub fn tile(&self, x: i32, y: i32) -> MapTile {
        index(x, y).map_or_else(MapTile::default, |i| self.tiles[i])
    }

    /// The explored tiles, row by row.
    pub(crate) fn explored(&self) -> &[bool] {
        &self.explored
    }

    /// Takes over what was explored before.
    pub(crate) fn set_explored(&mut self, explored: Vec<bool>) {
        self.explored = explored;
    }

    /// Marks every tile explored.
    pub(crate) fn explore_all(&mut self) {
        self.explored.fill(true);
    }

    /// Whether the player has explored tile `(x, y)`.
    pub fn is_explored(&self, x: i32, y: i32) -> bool {
        index(x, y).is_some_and(|i| self.explored[i])
    }

    /// Marks the tile of pillar `pillar` explored (the player sees it), and
    /// the rock behind it if it's a wall.
    pub fn explore(&mut self, pillar: GridPos) {
        let (x, y) = pillar_to_tile(pillar);
        if !TileGrid::inside(x, y) {
            return;
        }
        self.mark(x, y);
        let tile = self.tile(x, y);
        let dirt = |x, y| self.tile(x, y).flags.has(MapFlags::DIRT);
        let dirt_corner = |x, y| {
            let t = self.tile(x, y);
            t.shape == MapShape::Corner && t.flags.has(MapFlags::DIRT)
        };
        // A wall seen from the rock side explores the rock corner at its
        // end; seen from inside, the rock beyond its edge.
        let inside = !tile.flags.has(MapFlags::DIRT);
        let mut also: Vec<(i32, i32)> = Vec::new();
        let mut add_if = |cond: bool, pos: (i32, i32)| {
            if cond {
                also.push(pos);
            }
        };
        match tile.shape {
            MapShape::LeftWall => {
                add_if(!inside && dirt_corner(x, y + 1), (x, y + 1));
                add_if(inside && dirt(x - 1, y), (x - 1, y));
            }
            MapShape::RightWall => {
                add_if(!inside && dirt_corner(x + 1, y), (x + 1, y));
                add_if(inside && dirt(x, y - 1), (x, y - 1));
            }
            MapShape::BothWalls => {
                add_if(!inside && dirt_corner(x, y + 1), (x, y + 1));
                add_if(!inside && dirt_corner(x + 1, y), (x + 1, y));
                add_if(inside && dirt(x - 1, y), (x - 1, y));
                add_if(inside && dirt(x, y - 1), (x, y - 1));
                add_if(inside && dirt(x - 1, y - 1), (x - 1, y - 1));
            }
            MapShape::LeftFence => {
                add_if(!inside && dirt(x, y - 1), (x, y - 1));
                add_if(!inside && dirt_corner(x, y + 1), (x, y + 1));
                add_if(inside && dirt(x - 1, y), (x - 1, y));
            }
            MapShape::RightFence => {
                add_if(!inside && dirt(x - 1, y), (x - 1, y));
                add_if(!inside && dirt_corner(x + 1, y), (x + 1, y));
                add_if(inside && dirt(x, y - 1), (x, y - 1));
            }
            _ => {}
        }
        for (x, y) in also {
            self.mark(x, y);
        }
    }

    fn mark(&mut self, x: i32, y: i32) {
        if let Some(i) = index(x, y) {
            self.explored[i] = true;
        }
    }
}

fn map_len() -> usize {
    (DUN_SIZE * DUN_SIZE) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dungeon::tile_to_pillar;
    use d1_formats::MapShape::*;

    fn look(shape: MapShape, flags: u8) -> MapTile {
        MapTile {
            shape,
            flags: MapFlags(flags),
        }
    }

    /// Tile numbers 1..: floor, left wall, rock corner, rock, corner,
    /// right wall with an arch, left wall with an arch.
    fn looks() -> Vec<MapTile> {
        vec![
            look(None, 0),
            look(LeftWall, 0),
            look(Corner, MapFlags::DIRT),
            look(None, MapFlags::DIRT),
            look(Corner, 0),
            look(RightWall, MapFlags::RIGHT_ARCH),
            look(LeftWall, MapFlags::LEFT_ARCH),
        ]
    }

    #[test]
    fn seeing_a_pillar_explores_its_tile() {
        let tiles = TileGrid::filled(1);
        let mut map = Automap::new(&tiles, &looks());
        assert!(!map.is_explored(5, 5));
        let (px, py) = tile_to_pillar(5, 5);
        map.explore((px + 1, py + 1));
        assert!(map.is_explored(5, 5));
        assert!(!map.is_explored(6, 5));
        map.explore((0, 0)); // outside the tile grid: ignored
    }

    #[test]
    fn walls_seen_from_inside_explore_the_rock_behind() {
        let mut tiles = TileGrid::filled(1);
        tiles.set(5, 5, 2); // left wall, floor side
        tiles.set(4, 5, 4); // rock beyond its edge
        tiles.set(6, 5, 2);
        tiles.set(5, 6, 1);
        let mut map = Automap::new(&tiles, &looks());
        map.explore(tile_to_pillar(5, 5));
        assert!(map.is_explored(4, 5), "the rock left of the wall");
        map.explore(tile_to_pillar(6, 5));
        assert!(!map.is_explored(7, 5), "floor beyond isn't rock");
    }

    #[test]
    fn corners_between_two_arches_are_pillars() {
        let mut tiles = TileGrid::filled(1);
        tiles.set(5, 5, 5); // corner
        tiles.set(4, 5, 6); // right wall with an arch, on its left
        tiles.set(5, 4, 7); // left wall with an arch, above it
        tiles.set(9, 9, 5); // a corner without arches
        let map = Automap::new(&tiles, &looks());
        assert_eq!(map.tile(5, 5).shape, Pillar);
        assert_eq!(map.tile(9, 9).shape, Corner);
        assert_eq!(map.tile(-1, 0), MapTile::default());
    }
}
