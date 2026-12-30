//! Draws the automap (Tab): the explored part of the level as lines over
//! the game view, centered on the player (see "Automap" in
//! `docs/mechanics/lighting.md`).
//!
//! Positions are in tile coordinates: tile (x, y) covers x..x+1 and y..y+1,
//! drawn as a diamond like the level.

use d1_core::automap::Automap;
use d1_core::dungeon::{DUN_SIZE, Theme, tile_to_pillar};
use d1_core::level::{grid_position, pillar_center};
use d1_core::math::Vec2;
use d1_core::monster::distance;
use d1_core::player::Player;
use d1_core::world::World;
use d1_formats::{MapFlags, MapShape, MapTile};
use d1_render::SpriteBatch;
use d1_render::layout::ScreenRect;

/// Map zoom in percent: at 100% a tile is 64×32 UI units (half its size in
/// the game view). Diablo's range and starting zoom.
pub const MIN_ZOOM: u32 = 50;
/// Largest map zoom.
pub const MAX_ZOOM: u32 = 200;
/// Zoom change per key press.
pub const ZOOM_STEP: u32 = 25;

const DIM: [u8; 4] = [168, 128, 56, 255];
const BRIGHT: [u8; 4] = [252, 224, 96, 255];
const PLAYER: [u8; 4] = [240, 136, 48, 255];
const FRIEND: [u8; 4] = [120, 160, 240, 255];
const ITEM: [u8; 4] = [120, 200, 255, 255];
/// How many squares away Search finds items.
const SEARCH_REACH: i32 = 8;
/// Line width in UI units.
const LINE: f32 = 1.0;

/// Places tile coordinates on the screen, with the player at `center`.
struct Projection {
    center: Vec2,
    /// The player's position in tile coordinates.
    player: Vec2,
    /// Half a tile's width and height on the map, in UI units.
    half: Vec2,
}

impl Projection {
    fn at(&self, (u, v): (f32, f32)) -> [f32; 2] {
        let (du, dv) = (u - self.player.x, v - self.player.y);
        [
            self.center.x + (du - dv) * self.half.x,
            self.center.y + (du + dv) * self.half.y,
        ]
    }
}

/// One wall edge of a tile, from `a` to `b` in tile coordinates.
struct Edge {
    a: (f32, f32),
    b: (f32, f32),
    /// Which end (0 = `a`, 1 = `b`) is the tile's top corner.
    corner_end: f32,
}

impl Edge {
    fn point(&self, t: f32) -> (f32, f32) {
        (
            self.a.0 + (self.b.0 - self.a.0) * t,
            self.a.1 + (self.b.1 - self.a.1) * t,
        )
    }
}

/// What's in a wall: a door, an arch, a grate (half wall).
#[derive(Clone, Copy)]
struct Opening {
    door: bool,
    arch: bool,
    grate: bool,
}

impl Opening {
    fn left(flags: MapFlags) -> Opening {
        Opening {
            door: flags.has(MapFlags::LEFT_DOOR),
            arch: flags.has(MapFlags::LEFT_ARCH),
            grate: flags.has(MapFlags::LEFT_GRATE),
        }
    }

    fn right(flags: MapFlags) -> Opening {
        Opening {
            door: flags.has(MapFlags::RIGHT_DOOR),
            arch: flags.has(MapFlags::RIGHT_ARCH),
            grate: flags.has(MapFlags::RIGHT_GRATE),
        }
    }
}

/// Adds map lines to a batch.
struct Painter<'a> {
    batch: &'a mut SpriteBatch,
    projection: &'a Projection,
    /// Catacombs doors are drawn at the tile's corner, not mid-wall.
    catacombs: bool,
}

impl Painter<'_> {
    fn line(&mut self, a: (f32, f32), b: (f32, f32), color: [u8; 4]) {
        let (a, b) = (self.projection.at(a), self.projection.at(b));
        self.batch.line(a, b, LINE, color);
    }

    /// The part of `edge` between fractions `from` and `to`.
    fn part(&mut self, edge: &Edge, from: f32, to: f32, color: [u8; 4]) {
        self.line(edge.point(from), edge.point(to), color);
    }

    /// A pillar-sized diamond (a quarter of a tile) centered on `c`.
    fn diamond(&mut self, c: (f32, f32), color: [u8; 4]) {
        let q = 0.25;
        let top = (c.0 - q, c.1 - q);
        let right = (c.0 + q, c.1 - q);
        let bottom = (c.0 + q, c.1 + q);
        let left = (c.0 - q, c.1 + q);
        self.line(left, top, color);
        self.line(top, right, color);
        self.line(right, bottom, color);
        self.line(bottom, left, color);
    }

    fn dot(&mut self, p: (f32, f32), color: [u8; 4]) {
        let [x, y] = self.projection.at(p);
        self.batch.rect([x - 0.5, y - 0.5], [1.0, 1.0], color);
    }

    /// A wall along `edge` with `opening` in it; `top_pillar` is the
    /// center of the tile's top pillar (where arches and grates end).
    fn wall(&mut self, edge: &Edge, opening: Opening, top_pillar: (f32, f32)) {
        if !(opening.door || opening.arch || opening.grate) {
            self.part(edge, 0.0, 1.0, DIM);
            return;
        }
        if opening.door {
            self.door(edge);
        }
        if opening.grate {
            // Half a wall, on the side away from the top corner.
            let (from, to) = if edge.corner_end == 1.0 {
                (0.0, 0.5)
            } else {
                (0.5, 1.0)
            };
            self.part(edge, from, to, DIM);
        }
        if opening.grate || opening.arch {
            self.diamond(top_pillar, DIM);
        }
    }

    /// A door: a bright diamond in the wall, the rest of the wall dim.
    fn door(&mut self, edge: &Edge) {
        if self.catacombs {
            let corner = edge.corner_end;
            let (from, to) = if corner == 1.0 {
                (0.0, 0.75)
            } else {
                (0.25, 1.0)
            };
            self.part(edge, from, to, DIM);
            self.diamond(edge.point(corner), BRIGHT);
        } else {
            self.part(edge, 0.0, 0.25, DIM);
            self.part(edge, 0.75, 1.0, DIM);
            self.diamond(edge.point(0.5), BRIGHT);
        }
    }

    /// A wall along a lower edge (caves), with an optional door mid-wall.
    fn lower_wall(&mut self, edge: &Edge, door: bool) {
        if door {
            self.part(edge, 0.0, 0.25, DIM);
            self.part(edge, 0.75, 1.0, DIM);
            self.diamond(edge.point(0.5), BRIGHT);
        } else {
            self.part(edge, 0.0, 1.0, DIM);
        }
    }

    /// Draws tile `(tx, ty)`, which looks like `tile`.
    fn tile(&mut self, tile: MapTile, tx: i32, ty: i32) {
        let (x, y) = (tx as f32, ty as f32);
        let flags = tile.flags;
        let top_pillar = (x + 0.25, y + 0.25);
        if flags.has(MapFlags::DIRT) {
            // Rock: a few dots.
            for (du, dv) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                self.dot((x + du, y + dv), DIM);
            }
        }
        if flags.has(MapFlags::STAIRS) {
            // Steps: four lines across the tile.
            for step in 1..=4 {
                let v = y + step as f32 / 4.0;
                self.line((x, v), (x + 1.0, v), BRIGHT);
            }
        }
        let left = Edge {
            a: (x, y + 1.0),
            b: (x, y),
            corner_end: 1.0,
        };
        let right = Edge {
            a: (x, y),
            b: (x + 1.0, y),
            corner_end: 0.0,
        };
        let lower_left = Edge {
            a: (x, y + 1.0),
            b: (x + 1.0, y + 1.0),
            corner_end: 0.0,
        };
        let lower_right = Edge {
            a: (x + 1.0, y + 1.0),
            b: (x + 1.0, y),
            corner_end: 0.0,
        };
        let left_wall = |p: &mut Self| p.wall(&left, Opening::left(flags), top_pillar);
        let right_wall = |p: &mut Self| p.wall(&right, Opening::right(flags), top_pillar);
        match tile.shape {
            MapShape::Pillar => self.diamond(top_pillar, DIM),
            MapShape::LeftWall | MapShape::LeftFence => left_wall(self),
            MapShape::RightWall | MapShape::RightFence => right_wall(self),
            MapShape::BothWalls => {
                left_wall(self);
                right_wall(self);
            }
            MapShape::CaveLeftCross => {
                left_wall(self);
                self.lower_wall(&lower_left, flags.has(MapFlags::LEFT_DOOR));
            }
            MapShape::CaveRightCross => {
                right_wall(self);
                self.lower_wall(&lower_right, flags.has(MapFlags::RIGHT_DOOR));
            }
            MapShape::CaveLowerLeft => self.lower_wall(&lower_left, flags.has(MapFlags::LEFT_DOOR)),
            MapShape::CaveLowerRight => {
                self.lower_wall(&lower_right, flags.has(MapFlags::RIGHT_DOOR))
            }
            MapShape::CaveBothLower => {
                self.lower_wall(&lower_left, flags.has(MapFlags::LEFT_DOOR));
                self.lower_wall(&lower_right, flags.has(MapFlags::RIGHT_DOOR));
            }
            MapShape::None | MapShape::Corner | MapShape::Other(_) => {}
        }
    }
}

/// Where `place` in the world is, in tile coordinates.
fn tile_place(place: Vec2) -> (f32, f32) {
    let grid = grid_position(place);
    // Pillar p's center is a quarter tile into its tile.
    let origin = tile_to_pillar(0, 0).0 as f32;
    ((grid.x - origin + 0.5) / 2.0, (grid.y - origin + 0.5) / 2.0)
}

/// Adds the automap to `batch`: the explored tiles of `world`'s level that
/// fit inside `area` (UI units), centered on the player, at `zoom` percent.
pub fn build(batch: &mut SpriteBatch, world: &World, alpha: f32, area: ScreenRect, zoom: u32) {
    let (Some(automap), Some(dungeon)) = (&world.automap, &world.dungeon) else {
        return;
    };
    let scale = zoom as f32 / 100.0;
    let own_place = tile_place(world.player.interpolated_position(alpha));
    let projection = Projection {
        center: Vec2::new(area.x + area.width / 2.0, area.y + area.height / 2.0),
        player: Vec2::new(own_place.0, own_place.1),
        half: Vec2::new(32.0 * scale, 16.0 * scale),
    };
    draw_tiles(batch, automap, &projection, dungeon.theme, area);
    if world.searching > 0 {
        mark_items(batch, world, &projection, area);
    }
    // Friends, as long as the map has room for them.
    for (_, hero) in world.heroes().skip(1) {
        let at = projection.at(tile_place(hero.interpolated_position(alpha)));
        let arrow = projection.half.x / 2.0;
        let inside = at[0] - arrow >= area.x
            && at[0] + arrow <= area.x + area.width
            && at[1] - arrow >= area.y
            && at[1] + arrow <= area.y + area.height;
        if inside {
            draw_hero(batch, hero, (at, FRIEND), &projection);
        }
    }
    let middle = [projection.center.x, projection.center.y];
    draw_hero(batch, &world.player, (middle, PLAYER), &projection);
}

/// Search: a small diamond where each item near the hero lies.
fn mark_items(batch: &mut SpriteBatch, world: &World, projection: &Projection, area: ScreenRect) {
    let here = world.player.square();
    let mut painter = Painter {
        batch,
        projection,
        catacombs: false,
    };
    for floor in &world.items {
        let place = tile_place(pillar_center(floor.square));
        let [x, y] = projection.at(place);
        let (wide, high) = (projection.half.x / 2.0, projection.half.y / 2.0);
        let inside = x - wide >= area.x
            && x + wide <= area.x + area.width
            && y - high >= area.y
            && y + high <= area.y + area.height;
        if inside && distance(here, floor.square) <= SEARCH_REACH {
            painter.diamond(place, ITEM);
        }
    }
}

/// Draws every explored tile that fits wholly inside `area`.
fn draw_tiles(
    batch: &mut SpriteBatch,
    automap: &Automap,
    projection: &Projection,
    theme: Theme,
    area: ScreenRect,
) {
    let mut painter = Painter {
        batch,
        projection,
        catacombs: theme == Theme::Catacombs,
    };
    let half = projection.half;
    for ty in 0..DUN_SIZE {
        for tx in 0..DUN_SIZE {
            if !automap.is_explored(tx, ty) {
                continue;
            }
            let [cx, cy] = projection.at((tx as f32 + 0.5, ty as f32 + 0.5));
            let inside = cx - half.x >= area.x
                && cx + half.x <= area.x + area.width
                && cy - half.y >= area.y
                && cy + half.y <= area.y + area.height;
            if inside {
                painter.tile(automap.tile(tx, ty), tx, ty);
            }
        }
    }
}

/// A hero, in the middle of the map or at `c`: an arrow pointing the way they
/// face.
fn draw_hero(
    batch: &mut SpriteBatch,
    hero: &Player,
    (c, color): ([f32; 2], [u8; 4]),
    projection: &Projection,
) {
    let dir = hero.facing().screen_vector();
    let length = (dir.x * dir.x + dir.y * dir.y).sqrt().max(0.001);
    let dir = Vec2::new(dir.x / length, dir.y / length);
    let size = projection.half.x * 0.75;
    let c = Vec2::new(c[0], c[1]);
    let tail = [c.x - dir.x * size / 2.0, c.y - dir.y * size / 2.0];
    let tip = [c.x + dir.x * size / 2.0, c.y + dir.y * size / 2.0];
    batch.line(tail, tip, LINE, color);
    // Arrowhead: two short lines back from the tip, 40° either side.
    let (sin, cos) = 40f32.to_radians().sin_cos();
    let head = size * 0.4;
    for side in [-1.0, 1.0] {
        let back = Vec2::new(
            -(dir.x * cos - dir.y * sin * side),
            -(dir.x * sin * side + dir.y * cos),
        );
        batch.line(
            tip,
            [tip[0] + back.x * head, tip[1] + back.y * head],
            LINE,
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_player_is_in_the_middle_of_the_map() {
        let p = Projection {
            center: Vec2::new(100.0, 50.0),
            player: Vec2::new(3.0, 4.0),
            half: Vec2::new(32.0, 16.0),
        };
        assert_eq!(p.at((3.0, 4.0)), [100.0, 50.0]);
        assert_eq!(p.at((4.0, 4.0)), [132.0, 66.0], "+x: down-right");
        assert_eq!(p.at((3.0, 3.0)), [132.0, 34.0], "−y: up-right");
    }

    #[test]
    fn walls_and_doors_become_lines() {
        let p = Projection {
            center: Vec2::new(0.0, 0.0),
            player: Vec2::new(0.0, 0.0),
            half: Vec2::new(32.0, 16.0),
        };
        let mut batch = SpriteBatch::new();
        let mut painter = Painter {
            batch: &mut batch,
            projection: &p,
            catacombs: false,
        };
        let wall = MapTile {
            shape: MapShape::LeftWall,
            flags: MapFlags(0),
        };
        painter.tile(wall, 0, 0);
        assert_eq!(batch.len(), 1, "a plain wall is one line");
        let mut batch = SpriteBatch::new();
        let mut painter = Painter {
            batch: &mut batch,
            projection: &p,
            catacombs: false,
        };
        let door = MapTile {
            shape: MapShape::BothWalls,
            flags: MapFlags(MapFlags::LEFT_DOOR),
        };
        painter.tile(door, 0, 0);
        // Left: 2 wall pieces + a 4-line diamond; right: 1 line.
        assert_eq!(batch.len(), 7);
    }
}
