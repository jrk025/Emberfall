//! Dungeon levels 1–16, and Hellfire's 17–24: each level's theme, the
//! 40×40 tile grid the generators use, and turning a finished grid into a
//! [`Level`]. See `docs/mechanics/dungeons.md`.

pub mod catacombs;
mod catacombs_data;
pub mod cathedral;
pub mod caves;
mod caves_data;
mod crypt;
pub mod doors;
pub mod fixed;
pub mod hell;
mod hell_data;
mod nest;
mod nest_data;
pub mod pit;

use d1_formats::{Dun, MegaTiles, PillarFlags};

use crate::level::{GRID_SIZE, GridPos, Level};
use crate::quest::{QuestId, Quests, Status};
use crate::rng::Rng;

/// Width and height of the tile grid a dungeon is designed on.
pub const DUN_SIZE: i32 = 40;

/// Pillar position of tile (0, 0)'s top-left pillar.
const DUN_ORIGIN: i32 = 16;

/// The deepest dungeon level of Diablo: his own.
pub const DIABLO_DEPTH: u8 = 16;
/// The deepest dungeon level, with Hellfire.
pub const MAX_DEPTH: u8 = 24;
/// The Nest's first level, below the farmer's field.
pub const NEST_DEPTH: u8 = 17;
/// The Crypt's first level, below the graveyard.
pub const CRYPT_DEPTH: u8 = 21;

/// Whether nothing lies below dungeon level `depth`: Diablo's level, the
/// Nest's last and the Crypt's last.
pub fn is_bottom(depth: u8) -> bool {
    matches!(depth, DIABLO_DEPTH | 20 | MAX_DEPTH)
}

/// Whether the stairs up of dungeon level `depth` lead to town.
pub fn leads_to_town(depth: u8) -> bool {
    matches!(depth, 1 | NEST_DEPTH | CRYPT_DEPTH)
}

/// The deepest dungeon level of a game with or without Hellfire.
pub fn deepest(hellfire: bool) -> u8 {
    if hellfire { MAX_DEPTH } else { DIABLO_DEPTH }
}

/// The looks a dungeon level can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Theme {
    /// Levels 1–4.
    Cathedral,
    /// Levels 5–8.
    Catacombs,
    /// Levels 9–12.
    Caves,
    /// Levels 13–16.
    Hell,
    /// Levels 17–20, from Hellfire.
    Nest,
    /// Levels 21–24, from Hellfire.
    Crypt,
}

/// The game files a theme's levels are drawn with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeFiles {
    /// Level graphics.
    pub cel: &'static str,
    /// Pillars.
    pub min: &'static str,
    /// Graphics per pillar in the MIN file.
    pub per_pillar: usize,
    /// Tiles (2×2 pillars).
    pub til: &'static str,
    /// Pillar flags.
    pub sol: &'static str,
    /// How each tile looks on the automap.
    pub amp: &'static str,
    /// Extra sprites drawn over some pillars (arch tops), if the theme has them.
    pub specials: Option<&'static str>,
    /// Palette file names; a level picks one at random.
    pub palettes: [&'static str; 4],
}

impl Theme {
    /// The theme of dungeon level `depth` (1–24).
    pub fn of_depth(depth: u8) -> Theme {
        match depth {
            0..=4 => Theme::Cathedral,
            5..=8 => Theme::Catacombs,
            9..=12 => Theme::Caves,
            13..=16 => Theme::Hell,
            17..=20 => Theme::Nest,
            _ => Theme::Crypt,
        }
    }

    /// The files this theme is drawn with.
    pub fn files(self) -> ThemeFiles {
        match self {
            Theme::Cathedral => ThemeFiles {
                cel: "levels\\l1data\\l1.cel",
                min: "levels\\l1data\\l1.min",
                per_pillar: 10,
                til: "levels\\l1data\\l1.til",
                sol: "levels\\l1data\\l1.sol",
                amp: "levels\\l1data\\l1.amp",
                specials: Some("levels\\l1data\\l1s.cel"),
                palettes: [
                    "levels\\l1data\\l1_1.pal",
                    "levels\\l1data\\l1_2.pal",
                    "levels\\l1data\\l1_3.pal",
                    "levels\\l1data\\l1_4.pal",
                ],
            },
            Theme::Catacombs => ThemeFiles {
                cel: "levels\\l2data\\l2.cel",
                min: "levels\\l2data\\l2.min",
                per_pillar: 10,
                til: "levels\\l2data\\l2.til",
                sol: "levels\\l2data\\l2.sol",
                amp: "levels\\l2data\\l2.amp",
                specials: Some("levels\\l2data\\l2s.cel"),
                palettes: [
                    "levels\\l2data\\l2_1.pal",
                    "levels\\l2data\\l2_2.pal",
                    "levels\\l2data\\l2_3.pal",
                    "levels\\l2data\\l2_4.pal",
                ],
            },
            Theme::Caves => ThemeFiles {
                cel: "levels\\l3data\\l3.cel",
                min: "levels\\l3data\\l3.min",
                per_pillar: 10,
                til: "levels\\l3data\\l3.til",
                sol: "levels\\l3data\\l3.sol",
                amp: "levels\\l3data\\l3.amp",
                specials: None,
                palettes: [
                    "levels\\l3data\\l3_1.pal",
                    "levels\\l3data\\l3_2.pal",
                    "levels\\l3data\\l3_3.pal",
                    "levels\\l3data\\l3_4.pal",
                ],
            },
            Theme::Hell => ThemeFiles {
                cel: "levels\\l4data\\l4.cel",
                min: "levels\\l4data\\l4.min",
                per_pillar: 16,
                til: "levels\\l4data\\l4.til",
                sol: "levels\\l4data\\l4.sol",
                amp: "levels\\l4data\\l4.amp",
                specials: None,
                palettes: [
                    "levels\\l4data\\l4_1.pal",
                    "levels\\l4data\\l4_2.pal",
                    "levels\\l4data\\l4_3.pal",
                    "levels\\l4data\\l4_4.pal",
                ],
            },
            Theme::Nest => ThemeFiles {
                cel: "nlevels\\l6data\\l6.cel",
                min: "nlevels\\l6data\\l6.min",
                per_pillar: 10,
                til: "nlevels\\l6data\\l6.til",
                sol: "nlevels\\l6data\\l6.sol",
                amp: "nlevels\\l6data\\l6.amp",
                specials: None,
                palettes: [
                    "nlevels\\l6data\\l6base2.pal",
                    "nlevels\\l6data\\l6base3.pal",
                    "nlevels\\l6data\\l6base4.pal",
                    "nlevels\\l6data\\l6base5.pal",
                ],
            },
            Theme::Crypt => ThemeFiles {
                cel: "nlevels\\l5data\\l5.cel",
                min: "nlevels\\l5data\\l5.min",
                per_pillar: 10,
                til: "nlevels\\l5data\\l5.til",
                sol: "nlevels\\l5data\\l5.sol",
                amp: "nlevels\\l5data\\l5.amp",
                specials: Some("nlevels\\l5data\\l5s.cel"),
                palettes: ["nlevels\\l5data\\l5base.pal"; 4],
            },
        }
    }

    /// The pillars (first and last of each run) that show `stairs` in this
    /// theme: a click on any of them
    /// is meant for the stairs (see "Stairs triggers" in
    /// `docs/mechanics/dungeons.md`).
    pub fn stairs_pillars(self, stairs: Stairs) -> &'static [(u16, u16)] {
        match (self, stairs) {
            (Theme::Cathedral, Stairs::Up) => &[(126, 126), (128, 132), (134, 134), (136, 139)],
            (Theme::Cathedral, Stairs::Down) => &[(105, 109), (111, 111), (113, 114), (117, 117)],
            (Theme::Cathedral, Stairs::Town(_)) => &[],
            (Theme::Catacombs, Stairs::Up) => &[(265, 266)],
            (Theme::Catacombs, Stairs::Down) => &[(268, 271)],
            (Theme::Catacombs, Stairs::Town(_)) => &[(557, 558)],
            (Theme::Caves, Stairs::Up) => &[(169, 182)],
            (Theme::Caves, Stairs::Down) => &[(161, 168)],
            (Theme::Caves, Stairs::Town(_)) => &[(181, 181), (547, 559)],
            (Theme::Hell, Stairs::Up) => &[(81, 82), (89, 89)],
            (Theme::Hell, Stairs::Down) => &[(119, 119), (129, 132), (352, 383)],
            (Theme::Hell, Stairs::Town(_)) => &[(420, 421), (428, 428)],
            (Theme::Nest, Stairs::Up) => &[(64, 77)],
            (Theme::Nest, Stairs::Down) => &[(56, 63)],
            (Theme::Nest, Stairs::Town(_)) => &[(78, 91)],
            (Theme::Crypt, Stairs::Up) => &[(148, 154), (156, 158)],
            (Theme::Crypt, Stairs::Down) => &[
                (124, 125),
                (128, 128),
                (130, 131),
                (134, 135),
                (139, 139),
                (141, 141),
            ],
            (Theme::Crypt, Stairs::Town(_)) => &[(171, 178), (183, 183)],
        }
    }

    /// Facts about the theme's stairs and fill tile.
    fn facts(self) -> ThemeFacts {
        match self {
            Theme::Cathedral => cathedral::FACTS,
            Theme::Catacombs => catacombs::FACTS,
            Theme::Caves => caves::FACTS,
            Theme::Hell => hell::FACTS,
            Theme::Nest => nest::FACTS,
            Theme::Crypt => crypt::FACTS,
        }
    }
}

/// Per-theme numbers the shared code needs.
#[derive(Debug, Clone, Copy)]
struct ThemeFacts {
    /// Tile that fills everything outside the 40×40 area.
    fill_tile: u8,
    /// The plain floor tile (fixed maps' empty spots become floor).
    floor_tile: u8,
    /// Pillar the player steps on to go up a level.
    up_trigger: u16,
    /// Pillars the player steps on to go down a level.
    down_triggers: &'static [u16],
    /// Pillars the player steps on to go straight up to town, each with the
    /// level it is on.
    town_triggers: &'static [(u16, u8)],
    /// Pillar → special sprite number (counting from 1).
    specials: &'static [(u16, u8)],
    /// Specials drawn on a pillar's neighbour: (pillar, offset to the
    /// neighbour, special sprite number). Parts of wide arches.
    specials_beside: &'static [(u16, GridPos, u8)],
}

/// A 40×40 grid of tile numbers (TIL entries counting from 1), indexed
/// `(x, y)`. Reading outside the grid gives `outside`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileGrid {
    tiles: Vec<u8>,
    outside: u8,
}

impl TileGrid {
    /// A grid full of `tile`; `tile` is also what reads outside return.
    pub fn filled(tile: u8) -> TileGrid {
        TileGrid {
            tiles: vec![tile; (DUN_SIZE * DUN_SIZE) as usize],
            outside: tile,
        }
    }

    fn index(x: i32, y: i32) -> Option<usize> {
        ((0..DUN_SIZE).contains(&x) && (0..DUN_SIZE).contains(&y))
            .then(|| (y * DUN_SIZE + x) as usize)
    }

    /// The tile at `(x, y)`.
    pub fn get(&self, x: i32, y: i32) -> u8 {
        Self::index(x, y).map_or(self.outside, |i| self.tiles[i])
    }

    /// Sets the tile at `(x, y)` (ignored outside the grid).
    pub fn set(&mut self, x: i32, y: i32, tile: u8) {
        if let Some(i) = Self::index(x, y) {
            self.tiles[i] = tile;
        }
    }

    /// The tiles that aren't as they were `before`.
    pub fn changes_since(&self, before: &TileGrid) -> Vec<((i32, i32), u8)> {
        if self == before {
            return Vec::new();
        }
        TileGrid::positions()
            .filter(|&(x, y)| self.get(x, y) != before.get(x, y))
            .map(|(x, y)| ((x, y), self.get(x, y)))
            .collect()
    }

    /// Whether `(x, y)` is inside the grid.
    pub fn inside(x: i32, y: i32) -> bool {
        Self::index(x, y).is_some()
    }

    /// Every position, row by row.
    pub fn positions() -> impl Iterator<Item = (i32, i32)> {
        (0..DUN_SIZE).flat_map(|y| (0..DUN_SIZE).map(move |x| (x, y)))
    }
}

/// A 40×40 yes/no grid (floor masks, "don't touch" marks, …). Reading
/// outside the grid gives `false`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mask {
    cells: Vec<bool>,
}

impl Default for Mask {
    fn default() -> Self {
        Mask {
            cells: vec![false; (DUN_SIZE * DUN_SIZE) as usize],
        }
    }
}

impl Mask {
    /// Whether `(x, y)` is set.
    pub fn get(&self, x: i32, y: i32) -> bool {
        TileGrid::index(x, y).is_some_and(|i| self.cells[i])
    }

    /// Sets or clears `(x, y)` (ignored outside the grid).
    pub fn set(&mut self, x: i32, y: i32, value: bool) {
        if let Some(i) = TileGrid::index(x, y) {
            self.cells[i] = value;
        }
    }

    /// Sets every cell of the rectangle at `(x, y)` with size `(w, h)`.
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.set(xx, yy, true);
            }
        }
    }

    /// Sets every cell that is set in `other` too.
    pub fn add(&mut self, other: &Mask) {
        for (cell, &set) in self.cells.iter_mut().zip(&other.cells) {
            *cell |= set;
        }
    }

    /// Whether the whole rectangle is inside the grid and clear.
    pub fn is_clear(&self, x: i32, y: i32, w: i32, h: i32) -> bool {
        x >= 0
            && y >= 0
            && x + w <= DUN_SIZE
            && y + h <= DUN_SIZE
            && (y..y + h).all(|yy| (x..x + w).all(|xx| !self.get(xx, yy)))
    }

    /// How many cells are set.
    pub fn count(&self) -> usize {
        self.cells.iter().filter(|&&c| c).count()
    }
}

/// A small fixed pattern stamped into the tile grid (stairs, lamps, …):
/// where `search` matches (0 = any tile), the non-zero `replace` tiles are
/// written. Both are rows of tiles, top to bottom.
#[derive(Debug, Clone, Copy)]
pub struct Miniset {
    /// Tiles that must be there (0 = don't care).
    pub search: &'static [&'static [u8]],
    /// Tiles written over the match (0 = leave alone).
    pub replace: &'static [&'static [u8]],
}

impl Miniset {
    fn size(&self) -> (i32, i32) {
        (self.search[0].len() as i32, self.search.len() as i32)
    }

    /// Whether the pattern matches with its top-left at `(x, y)`, avoiding
    /// `protected` tiles.
    pub fn matches(&self, grid: &TileGrid, protected: &Mask, x: i32, y: i32) -> bool {
        self.search.iter().enumerate().all(|(dy, row)| {
            row.iter().enumerate().all(|(dx, &want)| {
                let (tx, ty) = (x + dx as i32, y + dy as i32);
                (want == 0 || grid.get(tx, ty) == want) && !protected.get(tx, ty)
            })
        })
    }

    /// Writes the replacement with its top-left at `(x, y)`.
    pub fn stamp(&self, grid: &mut TileGrid, x: i32, y: i32) {
        for (dy, row) in self.replace.iter().enumerate() {
            for (dx, &tile) in row.iter().enumerate() {
                if tile != 0 {
                    grid.set(x + dx as i32, y + dy as i32, tile);
                }
            }
        }
    }

    /// Stamps the pattern at the first matching position, searching from a
    /// random start through every position (wrapping around). Positions
    /// with `x` or `y` at most `min_edge` are skipped. Returns the top-left.
    pub fn place(
        &self,
        grid: &mut TileGrid,
        protected: &Mask,
        rng: &mut Rng,
        min_edge: i32,
    ) -> Option<(i32, i32)> {
        let (w, h) = self.size();
        let (cols, rows) = (DUN_SIZE - w, DUN_SIZE - h);
        let start = (rng.below(cols as u32) as i32, rng.below(rows as u32) as i32);
        let first = start.1 * cols + start.0;
        let spot = (0..cols * rows)
            .map(|n| {
                let k = (first + n) % (cols * rows);
                (k % cols, k / cols)
            })
            .find(|&(x, y)| x > min_edge && y > min_edge && self.matches(grid, protected, x, y))?;
        self.stamp(grid, spot.0, spot.1);
        Some(spot)
    }

    /// Marks the tiles the pattern writes, placed at `(x, y)`, as protected.
    pub fn protect(&self, protected: &mut Mask, (x, y): (i32, i32)) {
        for (dy, row) in self.replace.iter().enumerate() {
            for (dx, &tile) in row.iter().enumerate() {
                if tile != 0 {
                    protected.set(x + dx as i32, y + dy as i32, true);
                }
            }
        }
    }

    /// Like [`Miniset::place`], and marks the tiles it wrote as protected
    /// so later steps leave them alone.
    pub fn place_protected(
        &self,
        grid: &mut TileGrid,
        protected: &mut Mask,
        rng: &mut Rng,
        min_edge: i32,
    ) -> Option<(i32, i32)> {
        let (x, y) = self.place(grid, protected, rng, min_edge)?;
        for (dy, row) in self.replace.iter().enumerate() {
            for (dx, &tile) in row.iter().enumerate() {
                if tile != 0 {
                    protected.set(x + dx as i32, y + dy as i32, true);
                }
            }
        }
        Some((x, y))
    }
}

/// A fixed piece of map from a DUN file that a quest needs on its level
/// (the Butcher's room, the entrance to King Leoric's tomb…).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetPiece {
    /// The quest it belongs to.
    pub quest: QuestId,
    /// Width in tiles.
    pub width: i32,
    /// Height in tiles.
    pub height: i32,
    /// Tile numbers, row by row (0: whatever the generator put there).
    tiles: Vec<u8>,
}

impl SetPiece {
    /// The tile layer of `dun` as quest `quest`'s set piece.
    pub fn new(quest: QuestId, dun: &Dun) -> SetPiece {
        SetPiece {
            quest,
            width: dun.width as i32,
            height: dun.height as i32,
            tiles: dun.tiles.iter().map(|&t| t as u8).collect(),
        }
    }

    /// The tile at `(x, y)` of the piece (0: none).
    pub fn tile(&self, x: i32, y: i32) -> u8 {
        if (0..self.width).contains(&x) && (0..self.height).contains(&y) {
            self.tiles[(y * self.width + x) as usize]
        } else {
            0
        }
    }

    /// Writes the piece into `grid` with its top-left at `(x, y)`: its
    /// tiles are marked in `protected` (later steps leave them alone);
    /// its empty spots become `floor` (unless that is 0).
    pub fn stamp(&self, grid: &mut TileGrid, protected: &mut Mask, (x, y): (i32, i32), floor: u8) {
        for dy in 0..self.height {
            for dx in 0..self.width {
                match self.tile(dx, dy) {
                    0 if floor != 0 => grid.set(x + dx, y + dy, floor),
                    0 => {}
                    tile => {
                        grid.set(x + dx, y + dy, tile);
                        protected.set(x + dx, y + dy, true);
                    }
                }
            }
        }
    }

    /// Writes the piece's tiles into `grid`, its empty spots as `floor`
    /// (unless that is 0), without protecting anything.
    pub fn overlay(&self, grid: &mut TileGrid, at: (i32, i32), floor: u8) {
        self.stamp(grid, &mut Mask::default(), at, floor);
    }
}

/// Diablo's four chambers on level 16 (see "Level 16" in
/// `docs/mechanics/quest-levels.md`): map pieces stamped into the level's
/// four corner rooms.
#[derive(Debug, Clone)]
pub struct DiabloChambers {
    /// The chambers as they look opened (the first one is never sealed).
    pub opened: [SetPiece; 4],
    /// The second to fourth chambers as they look at first, sealed.
    pub sealed: [SetPiece; 3],
    /// Each chamber's monsters: type and square, counted from the
    /// chamber's top-left square.
    pub monsters: [Vec<(usize, GridPos)>; 4],
    /// The first three chambers' objects (their skull levers), counted
    /// the same way.
    pub objects: [Vec<(usize, GridPos)>; 3],
}

/// A map object that opens part of the map: its square, its group, and
/// the tiles it opens (top-left and bottom-right, both included).
pub type MapSwitch = (GridPos, u8, ((i32, i32), (i32, i32)));

/// How many tiles from its top-left tile the lever of chamber 1, 2 or 3
/// opens of the next chamber (the rectangle includes both ends).
pub const CHAMBER_OPENS: [(i32, i32); 3] = [(11, 12), (11, 11), (9, 9)];

impl DiabloChambers {
    /// Reads the chambers' map files.
    pub fn load(assets: &mut d1_assets::Assets) -> d1_assets::Result<DiabloChambers> {
        let mut dun = |name: &str| assets.dun(&format!("levels\\l4data\\{name}.dun"));
        let files = [
            dun("diab1")?,
            dun("diab2a")?,
            dun("diab3a")?,
            dun("diab4a")?,
        ];
        let opened = [dun("diab2b")?, dun("diab3b")?, dun("diab4b")?];
        let piece = |d: &Dun| SetPiece::new(QuestId::Diablo, d);
        let monsters = |d: &Dun| -> Vec<(usize, GridPos)> {
            layer_entries(d, d1_formats::DunLayer::Monsters)
                .into_iter()
                .filter_map(|(n, at)| Some((crate::monster_data::dun_monster(n)?, at)))
                .collect()
        };
        let tables = crate::object_data::object_tables();
        let objects = |d: &Dun| -> Vec<(usize, GridPos)> {
            layer_entries(d, d1_formats::DunLayer::Objects)
                .into_iter()
                .filter_map(|(n, at)| Some((tables.from_dun(n)?.0, at)))
                .collect()
        };
        Ok(DiabloChambers {
            opened: [
                piece(&files[0]),
                piece(&opened[0]),
                piece(&opened[1]),
                piece(&opened[2]),
            ],
            sealed: [piece(&files[1]), piece(&files[2]), piece(&files[3])],
            monsters: [
                monsters(&files[0]),
                monsters(&files[1]),
                monsters(&files[2]),
                monsters(&files[3]),
            ],
            objects: [objects(&files[0]), objects(&files[1]), objects(&files[2])],
        })
    }

    /// Where the chambers go (their top-left tiles) when the level's first
    /// room (the top-left quarter's 14 × 14 room) starts at `hold`.
    pub fn places((x, y): (i32, i32)) -> [(i32, i32); 4] {
        [
            (x + 4, y + 4),
            (27 - x, 1 + y),
            (1 + x, 27 - y),
            (28 - x, 28 - y),
        ]
    }
}

/// What the quests of a level ask of its generator (see `quests.md`).
#[derive(Debug, Clone, Default)]
pub struct QuestPieces {
    /// The set piece the level is built around, if any.
    pub set_piece: Option<SetPiece>,
    /// Stamped over the set piece once the level is done, with the floor
    /// for its empty spots (0: none): the closed starting look, when the
    /// piece the level was built from is the opened one (for example the Chamber
    /// of Bone's sealed entrance).
    pub start_overlay: Option<(SetPiece, u8)>,
    /// Stamped over the set piece in the level's "changed" tiles: its look
    /// after the quest event, when that differs from the piece itself (for example
    /// Ogden's sign: the opened gate).
    pub changed_overlay: Option<SetPiece>,
    /// The Poisoned Water Supply's entrance (Cathedral level 2).
    pub water_entrance: bool,
    /// Level 15's gate to Diablo starts closed (until Lazarus is dead).
    pub gate_closed: bool,
    /// Monsters the set piece's map file places: type and square, counted
    /// from the set piece's top-left square.
    pub monsters: Vec<(usize, GridPos)>,
    /// Objects the set piece's map file places: kind and square, counted
    /// from the set piece's top-left square.
    pub objects: Vec<(usize, GridPos)>,
    /// The level has a way straight up to town besides its stairs (levels 5,
    /// 9 and 13).
    pub shortcut: bool,
    /// Diablo's chambers (level 16).
    pub diablo: Option<DiabloChambers>,
}

/// The non-zero entries of a DUN layer (see [`d1_formats::DunLayer`]):
/// value and square, counted from the map's top-left square.
fn layer_entries(dun: &Dun, layer: d1_formats::DunLayer) -> Vec<(u16, GridPos)> {
    let width = 2 * dun.width;
    dun.layers.get(layer as usize).map_or(Vec::new(), |values| {
        values
            .iter()
            .enumerate()
            .filter(|&(_, &v)| v != 0)
            .map(|(i, &v)| (v, ((i % width) as i32, (i / width) as i32)))
            .collect()
    })
}

impl QuestPieces {
    /// What dungeon level `depth` needs for the quests this game has,
    /// read from the game files.
    pub fn load(
        assets: &mut d1_assets::Assets,
        depth: u8,
        quests: &Quests,
    ) -> d1_assets::Result<QuestPieces> {
        let mut pieces = QuestPieces::default();
        let piece = |assets: &mut d1_assets::Assets, quest: QuestId, file: &str| {
            assets.dun(file).map(|dun| SetPiece::new(quest, &dun))
        };
        let on = |quest: QuestId| quests.on_level(quest, depth);
        // One set piece per level, in the original's order of preference.
        let choices: &[(QuestId, &str)] = match Theme::of_depth(depth) {
            Theme::Cathedral => &[
                (QuestId::Butcher, "levels\\l1data\\rnd6.dun"),
                (QuestId::KingLeoric, "levels\\l1data\\skngdo.dun"),
                (QuestId::OgdensSign, "levels\\l1data\\banner2.dun"),
            ],
            Theme::Catacombs => &[
                (QuestId::HallsOfTheBlind, "levels\\l2data\\blind1.dun"),
                (QuestId::Valor, "levels\\l2data\\blood1.dun"),
                (QuestId::ChamberOfBone, "levels\\l2data\\bonestr2.dun"),
            ],
            Theme::Caves => &[(QuestId::AnvilOfFury, "levels\\l3data\\anvil.dun")],
            Theme::Hell => &[(QuestId::WarlordOfBlood, "levels\\l4data\\warlord.dun")],
            Theme::Nest | Theme::Crypt => &[],
        };
        if let Some(&(quest, file)) = choices.iter().find(|&&(q, _)| on(q)) {
            pieces.set_piece = Some(piece(assets, quest, file)?);
            // The monsters (and objects) its map file places.
            let map_file = match quest {
                QuestId::OgdensSign => Some("levels\\l1data\\banner1.dun"),
                QuestId::Valor => Some("levels\\l2data\\blood2.dun"),
                QuestId::HallsOfTheBlind => Some("levels\\l2data\\blind2.dun"),
                QuestId::AnvilOfFury | QuestId::WarlordOfBlood => Some(file),
                _ => None,
            };
            if let Some(map_file) = map_file {
                let dun = assets.dun(map_file)?;
                pieces.monsters = layer_entries(&dun, d1_formats::DunLayer::Monsters)
                    .into_iter()
                    .filter_map(|(n, at)| Some((crate::monster_data::dun_monster(n)?, at)))
                    .collect();
                if matches!(quest, QuestId::HallsOfTheBlind | QuestId::WarlordOfBlood) {
                    let tables = crate::object_data::object_tables();
                    pieces.objects = layer_entries(&dun, d1_formats::DunLayer::Objects)
                        .into_iter()
                        .filter_map(|(n, at)| Some((tables.from_dun(n)?.0, at)))
                        .collect();
                }
            }
            match quest {
                QuestId::OgdensSign => {
                    let open = piece(assets, quest, "levels\\l1data\\banner1.dun")?;
                    pieces.changed_overlay = Some(open);
                }
                // Two of its doors start walled up.
                QuestId::HallsOfTheBlind => {
                    let mut tiles = vec![0; 11 * 9];
                    tiles[11] = 154;
                    tiles[8 * 11 + 10] = 154;
                    let closed = SetPiece {
                        quest,
                        width: 11,
                        height: 9,
                        tiles,
                    };
                    pieces.start_overlay = Some((closed, 0));
                }
                QuestId::Valor => {
                    let sealed = piece(assets, quest, "levels\\l2data\\blood2.dun")?;
                    pieces.start_overlay = Some((sealed, 0));
                }
                QuestId::ChamberOfBone => {
                    let sealed = piece(assets, quest, "levels\\l2data\\bonestr1.dun")?;
                    pieces.start_overlay = Some((sealed, 3));
                }
                QuestId::WarlordOfBlood => {
                    let sealed = piece(assets, quest, "levels\\l4data\\warlord2.dun")?;
                    pieces.start_overlay = Some((sealed, 6));
                }
                _ => {}
            }
        }
        if depth == MAX_DEPTH {
            // Hellfire built this room in its program; only DevilutionX's
            // own archive has it as a file. Without it Na-Krul has no room.
            let file = "nlevels\\l5data\\uberroom.dun";
            pieces.set_piece = piece(assets, QuestId::NaKrul, file).ok();
        }
        pieces.shortcut = quests.shortcuts && matches!(depth, 5 | 9 | 13);
        pieces.water_entrance = on(QuestId::PoisonedWater);
        if depth == DIABLO_DEPTH {
            pieces.diablo = Some(DiabloChambers::load(assets)?);
        }
        pieces.gate_closed = depth == 15
            && !matches!(
                quests.status(QuestId::Diablo),
                Status::Active | Status::Done
            );
        Ok(pieces)
    }
}

/// A random number in `0..n`, or 0 when `n` isn't positive (the
/// generators' sizes can shrink to nothing).
fn roll(rng: &mut Rng, n: i32) -> i32 {
    if n > 0 { rng.below(n as u32) as i32 } else { 0 }
}

/// Gives tiles another look, one kind after the other: each tile of the
/// first number becomes the second with that chance (percent).
fn swap_some(looks: &[(u8, u8, i32)], tiles: &mut TileGrid, protected: &Mask, rng: &mut Rng) {
    for &(from, to, percent) in looks {
        for (x, y) in TileGrid::positions() {
            if tiles.get(x, y) == from && !protected.get(x, y) && roll(rng, 100) < percent {
                tiles.set(x, y, to);
            }
        }
    }
}

/// The pillar position of tile `(x, y)`'s top-left pillar.
pub fn tile_to_pillar(x: i32, y: i32) -> GridPos {
    (DUN_ORIGIN + 2 * x, DUN_ORIGIN + 2 * y)
}

/// The tile that pillar position `(x, y)` is part of.
pub fn pillar_to_tile((x, y): GridPos) -> (i32, i32) {
    (
        (x - DUN_ORIGIN).div_euclid(2),
        (y - DUN_ORIGIN).div_euclid(2),
    )
}

/// Room numbers for every pillar (0 = no room): the walls of a room the
/// player sees into are drawn see-through. See "Rooms" in
/// `docs/mechanics/lighting.md`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rooms {
    ids: Vec<u8>,
}

impl Rooms {
    /// No rooms at all (the Caves and the Nest).
    pub fn none() -> Rooms {
        Rooms {
            ids: vec![0; GRID_SIZE * GRID_SIZE],
        }
    }

    fn index((x, y): GridPos) -> Option<usize> {
        let size = GRID_SIZE as i32;
        ((0..size).contains(&x) && (0..size).contains(&y))
            .then(|| y as usize * GRID_SIZE + x as usize)
    }

    /// The room number at pillar `pos` (0 = none).
    pub fn get(&self, pos: GridPos) -> u8 {
        Self::index(pos).map_or(0, |i| self.ids[i])
    }

    fn set(&mut self, pos: GridPos, id: u8) {
        if let Some(i) = Self::index(pos) {
            self.ids[i] = id;
        }
    }

    /// Takes the pillars of the `w` × `h` tiles at tile `(x, y)` out of
    /// any room (all but the outermost row and column of pillars on the
    /// top and left, like the original).
    fn clear_tiles(&mut self, x: i32, y: i32, w: i32, h: i32) {
        let (px, py) = tile_to_pillar(x, y);
        for yy in py + 1..=py + 2 * h {
            for xx in px + 1..=px + 2 * w {
                self.set((xx, yy), 0);
            }
        }
    }

    /// Numbers the rooms of `tiles`: scanning tiles row by row, every
    /// `floor` tile not numbered yet starts a new room made of all the
    /// floor tiles connected to it (diagonal neighbours count). The room's
    /// floor pillars and every pillar touching them get its number; a wall
    /// pillar between two rooms keeps the later one.
    fn find(tiles: &TileGrid, floor: u8) -> Rooms {
        let mut rooms = Rooms::none();
        let is_floor = |p: GridPos| {
            let (x, y) = pillar_to_tile(p);
            TileGrid::inside(x, y) && tiles.get(x, y) == floor
        };
        let mut next: u8 = 0;
        let mut queue = Vec::new();
        for (x, y) in TileGrid::positions() {
            if tiles.get(x, y) != floor || rooms.get(tile_to_pillar(x, y)) != 0 {
                continue;
            }
            next = next.saturating_add(1);
            // Every floor tile of the room...
            let mut room = Vec::new();
            let mut seen = Mask::default();
            seen.set(x, y, true);
            queue.push((x, y));
            while let Some((tx, ty)) = queue.pop() {
                room.push((tx, ty));
                for (dx, dy) in NEIGHBOURS {
                    let (nx, ny) = (tx + dx, ty + dy);
                    if TileGrid::inside(nx, ny) && tiles.get(nx, ny) == floor && !seen.get(nx, ny) {
                        seen.set(nx, ny, true);
                        queue.push((nx, ny));
                    }
                }
            }
            // ...gets the number on its pillars and the pillars around them.
            for (tx, ty) in room {
                let (px, py) = tile_to_pillar(tx, ty);
                for (qx, qy) in [(px, py), (px + 1, py), (px, py + 1), (px + 1, py + 1)] {
                    rooms.set((qx, qy), next);
                    for (dx, dy) in NEIGHBOURS {
                        let around = (qx + dx, qy + dy);
                        if !is_floor(around) {
                            rooms.set(around, next);
                        }
                    }
                }
            }
        }
        rooms
    }

    /// Gives some wall tiles' pillars one room number (see [`RoomFix`]),
    /// scanning tiles row by row.
    fn fix(&mut self, tiles: &TileGrid, fixes: &[RoomFix]) {
        for (x, y) in TileGrid::positions() {
            let tile = tiles.get(x, y);
            for fix in fixes.iter().filter(|f| f.tiles.contains(&tile)) {
                if let Some(((dx, dy), next_to)) = fix.when
                    && tiles.get(x + dx, y + dy) != next_to
                {
                    continue;
                }
                let (px, py) = tile_to_pillar(x, y);
                for &((tx, ty), (fx, fy)) in fix.copies {
                    let id = self.get((px + fx, py + fy));
                    self.set((px + tx, py + ty), id);
                }
            }
        }
    }
}

/// The eight neighbours of a square.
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

/// A rule giving a wall tile's pillars one room number: for any of
/// `tiles` (if `when` holds: the tile at that offset is the given one),
/// each `(to, from)` pair of pillar offsets from the tile's top-left
/// pillar copies the number at `from` to `to`.
struct RoomFix {
    tiles: &'static [u8],
    when: Option<((i32, i32), u8)>,
    copies: &'static [PillarCopy],
}

/// A copy of a room number between two pillars: (to, from), as offsets
/// from a tile's top-left pillar.
type PillarCopy = ((i32, i32), (i32, i32));

/// Top-left pillar's room to the right column.
const TO_RIGHT: &[PillarCopy] = &[((1, 0), (0, 0)), ((1, 1), (0, 0))];
/// Top-left pillar's room to the bottom row.
const TO_BOTTOM: &[PillarCopy] = &[((0, 1), (0, 0)), ((1, 1), (0, 0))];
/// Top-left pillar's room to the other three.
const TO_ALL: &[PillarCopy] = &[((1, 0), (0, 0)), ((0, 1), (0, 0)), ((1, 1), (0, 0))];

/// A generated dungeon level, before it's turned into pillars.
#[derive(Debug, Clone)]
pub struct Dungeon {
    /// Level number, 1–24.
    pub depth: u8,
    /// The theme (follows from the depth).
    pub theme: Theme,
    /// The finished tile grid.
    pub tiles: TileGrid,
    /// Where the player appears when coming down the stairs from above.
    pub arrive_from_above: GridPos,
    /// Where the player appears when coming up the stairs from below
    /// (`None` where nothing lies below).
    pub arrive_from_below: Option<GridPos>,
    /// Where the player appears when coming down one of the town's other
    /// ways, if one leads here.
    pub arrive_from_town: Option<GridPos>,
    /// Which of the theme's four palettes the level uses (0–3).
    pub palette: usize,
    /// Room numbers for see-through walls.
    pub rooms: Rooms,
    /// The quest set piece and where it went (its top-left tile).
    pub set_piece: Option<(QuestId, (i32, i32))>,
    /// The set piece's size in tiles (0 × 0 without one).
    pub set_piece_size: (i32, i32),
    /// Squares that lead to a quest level when the hero stops on them.
    pub quest_entrances: Vec<(QuestId, GridPos)>,
    /// The tiles as quest events leave them (Ogden's gate opened…): an
    /// event copies its part of these over [`Dungeon::tiles`].
    pub changed_tiles: TileGrid,
    /// Monsters the set piece's map file places (type, square).
    pub map_monsters: Vec<(usize, GridPos)>,
    /// Objects the set piece's map file places (kind, square).
    pub map_objects: Vec<(usize, GridPos)>,
    /// Where level 15's gate to Diablo went (its top-left tile).
    pub gate: Option<(i32, i32)>,
    /// Where Diablo's four chambers went (level 16; their top-left tiles).
    pub chambers: Option<[(i32, i32); 4]>,
    /// Map objects that open part of the map (Diablo's skull levers).
    pub switches: Vec<MapSwitch>,
}

impl Dungeon {
    /// The square `offset` squares from the set piece's top-left square,
    /// if the level has a set piece.
    pub fn set_piece_square(&self, (dx, dy): GridPos) -> Option<GridPos> {
        let (_, (x, y)) = self.set_piece?;
        let (px, py) = tile_to_pillar(x, y);
        Some((px + dx, py + dy))
    }

    /// Whether `square` is kept free of random monsters and objects: level
    /// 15's pentagram and the squares around it.
    pub fn reserved(&self, (x, y): GridPos) -> bool {
        self.gate.is_some_and(|(gx, gy)| {
            let (px, py) = tile_to_pillar(gx, gy);
            (px..px + 10).contains(&x) && (py..py + 10).contains(&y)
        })
    }
}

/// Generates dungeon level `depth` (1–24) from `seed`, with no quests. The
/// same seed and depth always give the same level.
pub fn generate(depth: u8, seed: u64) -> Dungeon {
    generate_with(depth, seed, &QuestPieces::default())
}

/// Generates dungeon level `depth` (1–24) from `seed`, built around the
/// quest `pieces` the level needs.
pub fn generate_with(depth: u8, seed: u64, pieces: &QuestPieces) -> Dungeon {
    let depth = depth.clamp(1, MAX_DEPTH);
    let mut rng = Rng::new(seed ^ (u64::from(depth) << 56));
    let theme = Theme::of_depth(depth);
    let palette = rng.below(4) as usize;
    let generated = match theme {
        Theme::Cathedral => cathedral::generate(&mut rng, depth, pieces),
        Theme::Catacombs => catacombs::generate(&mut rng, depth, pieces),
        Theme::Caves => caves::generate(&mut rng, depth, pieces),
        Theme::Hell => hell::generate(&mut rng, depth, pieces),
        Theme::Nest => nest::generate(&mut rng, depth),
        Theme::Crypt => crypt::generate(&mut rng, depth, pieces),
    };
    let mut tiles = generated.tiles;
    let mut changed_tiles = tiles.clone();
    let set_piece = generated
        .set_piece_at
        .zip(pieces.set_piece.as_ref())
        .map(|(at, piece)| (piece.quest, at));
    if let Some((_, at)) = set_piece {
        if let Some((overlay, floor)) = &pieces.start_overlay {
            overlay.overlay(&mut tiles, at, *floor);
        }
        if let Some(overlay) = &pieces.changed_overlay {
            overlay.overlay(&mut changed_tiles, at, 0);
        }
    }
    // The gate to Diablo stays a closed pentagram until Lazarus is dead.
    if let Some((x, y)) = generated.gate_at.filter(|_| pieces.gate_closed) {
        hell_data::CLOSED_GATE.stamp(&mut tiles, x, y);
    }
    // Diablo's chambers: the level was built with them opened; the second
    // to fourth start sealed.
    let chambers = generated.chambers.zip(pieces.diablo.as_ref());
    let mut chamber_monsters = Vec::new();
    let mut chamber_objects = Vec::new();
    let mut switches = Vec::new();
    if let Some((places, diablo)) = chambers {
        let floor = theme.facts().floor_tile;
        for (sealed, &at) in diablo.sealed.iter().zip(&places[1..]) {
            sealed.overlay(&mut tiles, at, floor);
        }
        let on_grid = |at: (i32, i32), list: &[(usize, GridPos)]| -> Vec<(usize, GridPos)> {
            let (px, py) = tile_to_pillar(at.0, at.1);
            list.iter()
                .map(|&(k, (dx, dy))| (k, (px + dx, py + dy)))
                .collect()
        };
        for (list, &at) in diablo.monsters.iter().zip(&places) {
            chamber_monsters.extend(on_grid(at, list));
        }
        for (i, list) in diablo.objects.iter().enumerate() {
            let (x, y) = places[i + 1];
            let (w, h) = CHAMBER_OPENS[i];
            for (kind, square) in on_grid(places[i], list) {
                chamber_objects.push((kind, square));
                switches.push((square, i as u8 + 1, ((x, y), (x + w, y + h))));
            }
        }
    }
    let from_piece = |list: &[(usize, GridPos)]| -> Vec<(usize, GridPos)> {
        let Some((_, (x, y))) = set_piece else {
            return Vec::new();
        };
        let (px, py) = tile_to_pillar(x, y);
        list.iter()
            .map(|&(k, (dx, dy))| (k, (px + dx, py + dy)))
            .collect()
    };
    Dungeon {
        depth,
        theme,
        tiles,
        arrive_from_above: generated.arrive_from_above,
        arrive_from_below: (!is_bottom(depth)).then_some(generated.arrive_from_below),
        arrive_from_town: generated.arrive_from_town,
        palette,
        rooms: generated.rooms,
        set_piece,
        set_piece_size: pieces
            .set_piece
            .as_ref()
            .filter(|_| set_piece.is_some())
            .map_or((0, 0), |p| (p.width, p.height)),
        quest_entrances: generated.quest_entrances,
        changed_tiles,
        map_monsters: [from_piece(&pieces.monsters), chamber_monsters].concat(),
        map_objects: [from_piece(&pieces.objects), chamber_objects].concat(),
        gate: generated.gate_at,
        chambers: generated.chambers,
        switches,
    }
}

/// Generates dungeon level `depth` from `seed` for a game with `quests`,
/// and builds it with the theme's tile and pillar data from the game files:
/// the level as it starts, and as quest events leave it (see
/// [`Dungeon::changed_tiles`]).
pub fn load(
    assets: &mut d1_assets::Assets,
    depth: u8,
    seed: u64,
    quests: &Quests,
) -> d1_assets::Result<(Dungeon, Level, Level)> {
    let pieces = QuestPieces::load(assets, depth, quests)?;
    let dungeon = generate_with(depth, seed, &pieces);
    let files = dungeon.theme.files();
    let til = assets.mega_tiles(files.til)?;
    let flags = assets.pillar_flags(files.sol)?;
    let opened = dungeon.build_tiles(&dungeon.changed_tiles, &til, flags.clone());
    let level = dungeon.build_level(&til, flags);
    Ok((dungeon, level, opened))
}

/// What a theme's generator hands back.
#[derive(Debug, Clone)]
struct Generated {
    tiles: TileGrid,
    arrive_from_above: GridPos,
    arrive_from_below: GridPos,
    arrive_from_town: Option<GridPos>,
    rooms: Rooms,
    /// Where the quest set piece went (its top-left tile).
    set_piece_at: Option<(i32, i32)>,
    /// Squares leading to quest levels.
    quest_entrances: Vec<(QuestId, GridPos)>,
    /// Where the gate to level 16 went (level 15; its top-left tile).
    gate_at: Option<(i32, i32)>,
    /// Where Diablo's chambers went (level 16; their top-left tiles).
    chambers: Option<[(i32, i32); 4]>,
}

/// Which way a set of stairs leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Stairs {
    /// To the level above (or town from level 1).
    Up,
    /// To the level below.
    Down,
    /// One of the town's other ways: in town down to dungeon level `n`, on
    /// that level up to town.
    Town(u8),
}

impl Dungeon {
    /// Turns the tile grid into a pillar level using the theme's TIL tiles
    /// and SOL flags. Doors are left as generated: door objects close
    /// them (see [`doors`]).
    pub fn build_level(&self, til: &MegaTiles, flags: Vec<PillarFlags>) -> Level {
        self.build_tiles(&self.tiles, til, flags)
    }

    /// Like [`Dungeon::build_level`], from `tiles` instead of the level's
    /// own (the changed tiles).
    pub fn build_tiles(&self, tiles: &TileGrid, til: &MegaTiles, flags: Vec<PillarFlags>) -> Level {
        let facts = self.theme.facts();
        let quad = |tile: u8| -> [u16; 4] {
            usize::from(tile)
                .checked_sub(1)
                .and_then(|i| til.tiles.get(i))
                .copied()
                .unwrap_or([0; 4])
        };
        let fill = quad(facts.fill_tile);
        let mut level = Level::filled(0, flags);
        let size = GRID_SIZE as i32;
        for y in (0..size).step_by(2) {
            for x in (0..size).step_by(2) {
                put_quad(&mut level, (x, y), fill);
            }
        }
        for (x, y) in TileGrid::positions() {
            put_quad(&mut level, tile_to_pillar(x, y), quad(tiles.get(x, y)));
        }
        for y in 0..size {
            for x in 0..size {
                let pillar = level.pillar((x, y));
                if let Some(&(_, s)) = facts.specials.iter().find(|(p, _)| Some(*p) == pillar) {
                    level.set_special((x, y), s);
                }
            }
        }
        for y in 0..size {
            for x in 0..size {
                let pillar = level.pillar((x, y));
                for &(p, (dx, dy), s) in facts.specials_beside {
                    if Some(p) == pillar {
                        level.set_special((x + dx, y + dy), s);
                    }
                }
            }
        }
        for y in 0..size {
            for x in 0..size {
                level.set_room((x, y), self.rooms.get((x, y)));
            }
        }
        level
    }

    /// The stairs squares of a built `level`: where stepping leads up or
    /// down.
    pub fn triggers(&self, level: &Level) -> Vec<(GridPos, Stairs)> {
        let facts = self.theme.facts();
        let size = GRID_SIZE as i32;
        let mut found = Vec::new();
        for y in 0..size {
            for x in 0..size {
                // Quest entrances can look like stairs (the Chamber of
                // Bone's), but lead elsewhere.
                if self.quest_entrances.iter().any(|&(_, at)| at == (x, y)) {
                    continue;
                }
                match level.pillar((x, y)) {
                    Some(p) if p == facts.up_trigger => found.push(((x, y), Stairs::Up)),
                    Some(p) if facts.down_triggers.contains(&p) && !is_bottom(self.depth) => {
                        found.push(((x, y), Stairs::Down))
                    }
                    Some(p) if facts.town_triggers.contains(&(p, self.depth)) => {
                        found.push(((x, y), Stairs::Town(self.depth)))
                    }
                    _ => {}
                }
            }
        }
        found
    }
}

fn put_quad(level: &mut Level, (x, y): GridPos, quad: [u16; 4]) {
    level.set_pillar((x, y), quad[0]);
    level.set_pillar((x + 1, y), quad[1]);
    level.set_pillar((x, y + 1), quad[2]);
    level.set_pillar((x + 1, y + 1), quad[3]);
}

/// Applies "neighbour rewrite" rules over the whole grid: scanning rows top
/// to bottom and each row left to right, for every tile and every rule in
/// order, if the tile is `rule.0` and its neighbour at offset `rule.1` is
/// `rule.2`, the neighbour becomes `rule.3`. Neighbours outside the grid
/// are skipped.
fn apply_rules(grid: &mut TileGrid, rules: &[(u8, (i32, i32), u8, u8)]) {
    for (x, y) in TileGrid::positions() {
        for &(tile, (dx, dy), neighbour, becomes) in rules {
            let (nx, ny) = (x + dx, y + dy);
            if TileGrid::index(nx, ny).is_none() {
                continue;
            }
            if grid.get(x, y) == tile && grid.get(nx, ny) == neighbour {
                grid.set(nx, ny, becomes);
            }
        }
    }
}

/// Adds shadow tiles. Each rule is `[trigger, up-left, up, left, new
/// up-left, new up, new left]`, compared by base kind (`base[tile]`): where
/// a tile's kind is `trigger` and its up-left, up and left neighbours'
/// kinds match (0 = any), those neighbours become the new tiles (0 = keep).
/// Protected tiles are left alone.
fn apply_shadows(grid: &mut TileGrid, protected: &Mask, base: &[u8], rules: &[[u8; 7]]) {
    let kind = |t: u8| base.get(usize::from(t)).copied().unwrap_or(0);
    for y in 1..DUN_SIZE {
        for x in 1..DUN_SIZE {
            let here = kind(grid.get(x, y));
            let up_left = kind(grid.get(x - 1, y - 1));
            let up = kind(grid.get(x, y - 1));
            let left = kind(grid.get(x - 1, y));
            let fits = |want: u8, have: u8| want == 0 || want == have;
            for r in rules {
                if r[0] != here || !fits(r[1], up_left) || !fits(r[2], up) || !fits(r[3], left) {
                    continue;
                }
                for (new, (sx, sy)) in [
                    (r[4], (x - 1, y - 1)),
                    (r[5], (x, y - 1)),
                    (r[6], (x - 1, y)),
                ] {
                    if new != 0 && !protected.get(sx, sy) {
                        grid.set(sx, sy, new);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floor_areas_become_numbered_rooms() {
        const F: u8 = 13;
        let mut tiles = TileGrid::filled(22);
        // Room A: tiles (2..4, 2..4); room B diagonally touching A at
        // (4, 4); room C apart, behind a wall tile at x = 10.
        for (x, y) in [(2, 2), (3, 2), (2, 3), (3, 3), (4, 4), (11, 2), (12, 2)] {
            tiles.set(x, y, F);
        }
        tiles.set(10, 2, 1);
        let rooms = Rooms::find(&tiles, F);
        let at = |x, y| rooms.get(tile_to_pillar(x, y));
        assert_eq!(at(2, 2), 1);
        assert_eq!(at(4, 4), 1, "diagonal neighbours join the room");
        assert_eq!(
            rooms.get((16 + 2 * 3 + 1, 16 + 2 * 3 + 1)),
            1,
            "all 4 pillars"
        );
        assert_eq!(at(11, 2), 2);
        // The pillars around a room get its number; a pillar touching two
        // rooms keeps the later one.
        assert_eq!(rooms.get((16 + 2 * 2 - 1, 16 + 2 * 2)), 1, "wall left of A");
        assert_eq!(
            rooms.get((16 + 2 * 11 - 1, 16 + 2 * 2)),
            2,
            "wall left of C"
        );
        assert_eq!(rooms.get((16 + 2 * 10, 16 + 2 * 2)), 0, "not touching");
        assert_eq!(at(20, 20), 0);
    }

    #[test]
    fn room_fixes_copy_the_top_left_pillar() {
        let mut tiles = TileGrid::filled(22);
        tiles.set(5, 5, 18);
        tiles.set(6, 5, 23);
        let mut rooms = Rooms::none();
        let (x, y) = tile_to_pillar(5, 5);
        rooms.set((x, y), 3);
        rooms.set((x + 2, y), 4);
        let fixes = [
            RoomFix {
                tiles: &[18],
                when: None,
                copies: TO_RIGHT,
            },
            RoomFix {
                tiles: &[23],
                when: Some(((0, -1), 18)),
                copies: TO_ALL,
            },
        ];
        rooms.fix(&tiles, &fixes);
        assert_eq!(rooms.get((x + 1, y)), 3);
        assert_eq!(rooms.get((x + 1, y + 1)), 3);
        assert_eq!(rooms.get((x, y + 1)), 0, "only the right column");
        assert_eq!(rooms.get((x + 3, y + 1)), 0, "condition not met");
    }

    #[test]
    fn depths_map_to_themes() {
        assert_eq!(Theme::of_depth(1), Theme::Cathedral);
        assert_eq!(Theme::of_depth(4), Theme::Cathedral);
        assert_eq!(Theme::of_depth(5), Theme::Catacombs);
        assert_eq!(Theme::of_depth(9), Theme::Caves);
        assert_eq!(Theme::of_depth(12), Theme::Caves);
        assert_eq!(Theme::of_depth(13), Theme::Hell);
        assert_eq!(Theme::of_depth(16), Theme::Hell);
    }

    #[test]
    fn minisets_match_and_stamp() {
        const SET: Miniset = Miniset {
            search: &[&[1, 1], &[1, 0]],
            replace: &[&[7, 0], &[0, 8]],
        };
        let mut grid = TileGrid::filled(2);
        let protected = Mask::default();
        assert!(
            SET.place(&mut grid, &protected, &mut Rng::new(1), 0)
                .is_none()
        );
        for (x, y) in [(20, 20), (21, 20), (20, 21)] {
            grid.set(x, y, 1);
        }
        assert!(SET.matches(&grid, &protected, 20, 20));
        assert_eq!(
            SET.place(&mut grid, &protected, &mut Rng::new(1), 0),
            Some((20, 20))
        );
        assert_eq!(grid.get(20, 20), 7);
        assert_eq!(grid.get(21, 20), 1, "0 in replace leaves the tile");
        assert_eq!(grid.get(21, 21), 8, "0 in search matches anything");
        // Protected tiles block a match; the edge limit too.
        let mut grid2 = TileGrid::filled(1);
        let mut protected = Mask::default();
        protected.set(5, 5, true);
        assert!(!SET.matches(&grid2, &protected, 4, 4));
        let spot = SET
            .place(&mut grid2, &protected, &mut Rng::new(3), 12)
            .unwrap();
        assert!(spot.0 > 12 && spot.1 > 12);
    }

    #[test]
    fn rules_rewrite_neighbours_in_scan_order() {
        let mut grid = TileGrid::filled(0);
        grid.set(0, 0, 1);
        grid.set(1, 0, 2);
        grid.set(2, 0, 2);
        // 1 → right 2 becomes 1; scanning on, the new 1 converts the next.
        apply_rules(&mut grid, &[(1, (1, 0), 2, 1)]);
        assert_eq!((grid.get(1, 0), grid.get(2, 0)), (1, 1));
    }

    #[test]
    fn tiles_map_to_pillars() {
        assert_eq!(tile_to_pillar(0, 0), (16, 16));
        assert_eq!(tile_to_pillar(39, 39), (94, 94));
        assert_eq!(pillar_to_tile((17, 16)), (0, 0));
        assert_eq!(pillar_to_tile((95, 94)), (39, 39));
    }
}
