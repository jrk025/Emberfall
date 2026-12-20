//! Drawing a level: turns the pillar grid into sprites, in the right order.
//!
//! The order (see "Drawing order" in `docs/mechanics/levels.md`):
//!
//! 1. **Floors** of all visible walkable pillars.
//! 2. Then **one screen row at a time, back to front** (pillars with the
//!    same x + y): each pillar's walls, then what stands on it, then its
//!    "special" piece (arch tops; in town, the one of the pillar behind).
//!
//! Floors go first so a monster is never hidden by the floor in front of it.
//!
//! With the original light, everything on a pillar uses that pillar's light
//! level; with smooth light, floors and walls are lit per pixel and things
//! use the light at their feet. Walls in front of rooms the player sees
//! into are drawn half see-through (see `docs/mechanics/lighting.md`).

use std::collections::{HashMap, HashSet};

use d1_assets::{AssetError, Assets};
use d1_core::dungeon::Theme;
use d1_core::level::{GridPos, Level, PILLAR_HEIGHT, PILLAR_WIDTH, pillar_origin};
use d1_core::light::{self, LightMap, Vision};
use d1_core::light_field::LightField;
use d1_core::math::Vec2;
use d1_formats::{CelRef, IndexedImage, LevelCel, PillarFlags, Pillars, TILE_SIZE, TileType};
use d1_render::{Gpu, Lit, Shade, SpriteBatch, SpriteHandle, SpriteRenderer, Stain};

use crate::blood::Blood;

/// The files that make up one level type's graphics.
#[derive(Debug, Clone, Copy)]
pub struct LevelFiles {
    /// The 32×32 graphics (CEL).
    pub cel: &'static str,
    /// The pillars (MIN).
    pub min: &'static str,
    /// MIN entries per pillar.
    pub per_pillar: usize,
    /// Extra "special" sprites (64 px wide CEL), if any.
    pub specials: Option<&'static str>,
    /// Town: a pillar's special is drawn in the turn of the pillar in front
    /// of it (so tree tops cover the player walking under them); dungeon:
    /// in its own turn, after whatever stands on it.
    pub specials_from_behind: bool,
}

/// The graphics of Hellfire's town.
pub const HELLFIRE_TOWN_FILES: LevelFiles = LevelFiles {
    cel: "nlevels\\towndata\\town.cel",
    min: "nlevels\\towndata\\town.min",
    ..TOWN_FILES
};

/// The town's graphics.
pub const TOWN_FILES: LevelFiles = LevelFiles {
    cel: "levels\\towndata\\town.cel",
    min: "levels\\towndata\\town.min",
    per_pillar: 16,
    specials: Some("levels\\towndata\\towns.cel"),
    specials_from_behind: true,
};

impl LevelFiles {
    /// The graphics of a dungeon theme.
    pub fn dungeon(theme: Theme) -> LevelFiles {
        let files = theme.files();
        LevelFiles {
            cel: files.cel,
            min: files.min,
            per_pillar: files.per_pillar,
            specials: files.specials,
            specials_from_behind: false,
        }
    }
}

/// What is lower than this many pixels is no wall but rock (the Caves have it
/// 87 pixels high, while the thick walls elsewhere are higher).
const LOW_ROCK: u16 = 96;

/// Which half of a pillar a graphic is drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Side {
    Left,
    Right,
}

/// A level's graphics, uploaded to the sprite atlas.
pub struct LevelSprites {
    pillars: Pillars,
    /// One sprite per CEL frame number (counting from 1).
    cels: HashMap<usize, SpriteHandle>,
    /// Floor graphics of walkable pillars with only the part above the
    /// floor diamond kept ("foliage", for example grass tips): drawn again in
    /// the second pass so they cover things standing behind them.
    foliage: HashMap<(usize, Side), SpriteHandle>,
    /// Bottom graphics of see-through walls that stay partly solid: (the
    /// solid part, the part drawn see-through).
    see_through_parts: HashMap<(usize, Side), (SpriteHandle, SpriteHandle)>,
    /// How many pixels each pillar's graphics reach above its floor box.
    heights: Vec<u16>,
    /// Which pillars have lava for a floor (empty where there is none).
    lava: Vec<bool>,
    /// Special sprites, indexed by number − 1.
    specials: Vec<SpriteHandle>,
    /// Height of the tallest special sprite (for culling).
    special_height: f32,
    /// See [`LevelFiles::specials_from_behind`].
    specials_from_behind: bool,
}

impl LevelSprites {
    /// Decodes every graphic the level's pillars use and adds it to the atlas.
    /// `is_lava` knows the colors of lava, where there is some.
    pub fn load(
        assets: &mut Assets,
        (files, is_lava): (LevelFiles, Option<&dyn Fn(u8) -> bool>),
        level: &Level,
        renderer: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<LevelSprites, String> {
        let text = |e: AssetError| e.to_string();
        let cel = assets.level_cel(files.cel).map_err(text)?;
        let pillars = assets.pillars(files.min, files.per_pillar).map_err(text)?;

        let mut cels = HashMap::new();
        let mut burning = HashSet::new();
        for entry in pillars.entries() {
            let (Some(frame), Some(kind)) = (entry.frame(), entry.tile_type()) else {
                continue;
            };
            if cels.contains_key(&frame) {
                continue;
            }
            let image = decode(&cel, frame, kind)?;
            if is_lava.is_some_and(|is_lava| mostly(&image, is_lava)) {
                burning.insert(frame);
            }
            let handle = renderer
                .add_image(gpu, &image)
                .map_err(|e| format!("{}: {e}", files.cel))?;
            cels.insert(frame, handle);
        }

        let heights = (0..pillars.len())
            .map(|pillar| {
                let rows = (0..pillars.rows()).filter_map(|row| {
                    let sprites = pillars.cell(pillar, row)?;
                    let sprites = sprites.iter().filter_map(|c| cels.get(&c.frame()?));
                    let empty = sprites.filter(|s| !s.is_empty()).map(|s| s.empty_rows());
                    Some((row as u32 * TILE_SIZE).saturating_sub(empty.min()?))
                });
                rows.max().unwrap_or(0) as u16
            })
            .collect();

        let is_lava = |pillar| {
            let floor = pillars.cell(pillar, 0)?;
            let burns = |c: &CelRef| c.frame().is_some_and(|f| burning.contains(&f));
            Some(floor.iter().all(burns))
        };
        let lava = if burning.is_empty() {
            Vec::new()
        } else {
            let all = 0..pillars.len();
            all.map(|p| is_lava(p).unwrap_or(false)).collect()
        };

        // Foliage versions: floor graphics with holes, on walkable pillars.
        let mut foliage = HashMap::new();
        for pillar in 0..pillars.len() {
            if level.pillar_flags(pillar as u16).solid() {
                continue;
            }
            let Some(floor) = pillars.cell(pillar, 0) else {
                continue;
            };
            for (side, entry) in [(Side::Left, floor[0]), (Side::Right, floor[1])] {
                let Some(frame) = transparent_square(entry) else {
                    continue;
                };
                if foliage.contains_key(&(frame, side)) {
                    continue;
                }
                let image = foliage_part(&decode(&cel, frame, TileType::TransparentSquare)?, side);
                let handle = renderer
                    .add_image(gpu, &image)
                    .map_err(|e| format!("{}: {e}", files.cel))?;
                foliage.insert((frame, side), handle);
            }
        }

        // See-through walls: their bottom graphics split into the part
        // that stays solid and the part drawn see-through.
        let mut see_through_parts = HashMap::new();
        for pillar in 0..pillars.len() {
            let flags = level.pillar_flags(pillar as u16);
            if !flags.solid() || !flags.transparent() {
                continue;
            }
            let Some(bottom) = pillars.cell(pillar, 0) else {
                continue;
            };
            for (side, entry) in [(Side::Left, bottom[0]), (Side::Right, bottom[1])] {
                let (Some(frame), Some(kind)) = (entry.frame(), entry.tile_type()) else {
                    continue;
                };
                if wall_part(side, kind, flags) != WallPart::Split
                    || see_through_parts.contains_key(&(frame, side))
                {
                    continue;
                }
                let (solid, clear) = split_for_see_through(&decode(&cel, frame, kind)?, side);
                let mut add = |image: &IndexedImage| {
                    renderer
                        .add_image(gpu, image)
                        .map_err(|e| format!("{}: {e}", files.cel))
                };
                let parts = (add(&solid)?, add(&clear)?);
                see_through_parts.insert((frame, side), parts);
            }
        }

        let mut specials = Vec::new();
        let mut special_height: f32 = 0.0;
        if let Some(name) = files.specials {
            let animation = assets.animation(name, Some(64)).map_err(text)?;
            for image in animation.groups.iter().flatten() {
                special_height = special_height.max(image.height as f32);
                specials.push(
                    renderer
                        .add_image(gpu, image)
                        .map_err(|e| format!("{name}: {e}"))?,
                );
            }
        }

        Ok(LevelSprites {
            pillars,
            cels,
            foliage,
            see_through_parts,
            heights,
            lava,
            specials,
            special_height,
            specials_from_behind: files.specials_from_behind,
        })
    }

    /// True if there is lava on this kind of level.
    pub fn has_lava(&self) -> bool {
        !self.lava.is_empty()
    }

    /// True if `pillar` has lava for a floor.
    pub fn is_lava(&self, pillar: u16) -> bool {
        self.lava.get(usize::from(pillar)).is_some_and(|&l| l)
    }

    /// How far above its floor box a pillar (or special) can reach, in pixels.
    fn max_height(&self) -> f32 {
        (self.pillars.rows() as f32 * TILE_SIZE as f32).max(self.special_height)
    }

    /// Adds one 32×32 graphic, if the entry isn't empty.
    fn push_cel(&self, batch: &mut SpriteBatch, entry: CelRef, pos: Vec2, shade: Shade) {
        if let Some(handle) = entry.frame().and_then(|frame| self.cels.get(&frame)) {
            batch.sprite(*handle, [pos.x, pos.y], shade);
        }
    }

    /// Adds a stain over the graphic at `pos`, where it reaches.
    fn push_stain(
        &self,
        batch: &mut SpriteBatch,
        entry: CelRef,
        pos: Vec2,
        (shade, stain): (Shade, &Stain),
    ) {
        if let Some(handle) = entry.frame().and_then(|frame| self.cels.get(&frame)) {
            batch.stain(*handle, [pos.x, pos.y], shade, stain);
        }
    }

    /// Adds a see-through wall's bottom graphic on `side`.
    fn push_see_through_bottom(
        &self,
        batch: &mut SpriteBatch,
        (side, entry, pos): (Side, CelRef, Vec2),
        flags: PillarFlags,
        shade: Shade,
    ) {
        let (Some(frame), Some(kind)) = (entry.frame(), entry.tile_type()) else {
            return;
        };
        match wall_part(side, kind, flags) {
            WallPart::Solid => self.push_cel(batch, entry, pos, shade),
            WallPart::SeeThrough => self.push_cel(batch, entry, pos, shade.see_through()),
            WallPart::Split => {
                if let Some(&(solid, clear)) = self.see_through_parts.get(&(frame, side)) {
                    batch.sprite(solid, [pos.x, pos.y], shade);
                    batch.sprite(clear, [pos.x, pos.y], shade.see_through());
                }
            }
        }
    }
}

/// How a see-through wall's bottom graphic is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WallPart {
    /// All solid (the floor-diamond halves, and walls not marked
    /// see-through on this side).
    Solid,
    /// All see-through.
    SeeThrough,
    /// Solid near the floor, see-through in the upper triangle.
    Split,
}

/// Diablo's rule for the bottom graphics of a see-through wall.
fn wall_part(side: Side, kind: TileType, flags: PillarFlags) -> WallPart {
    let (triangle, trapezoid, marked) = match side {
        Side::Left => (
            TileType::LeftTriangle,
            TileType::LeftTrapezoid,
            flags.transparent_left(),
        ),
        Side::Right => (
            TileType::RightTriangle,
            TileType::RightTrapezoid,
            flags.transparent_right(),
        ),
    };
    if kind == triangle {
        WallPart::Solid
    } else if kind == trapezoid || kind == TileType::TransparentSquare {
        if marked {
            WallPart::Split
        } else {
            WallPart::Solid
        }
    } else {
        WallPart::SeeThrough
    }
}

/// Where the level's light and the player's sight come from.
pub struct Lighting<'a> {
    /// How light every place is.
    pub light: Light<'a>,
    /// Which rooms the player sees into.
    pub vision: &'a Vision,
}

/// The two looks of light.
#[derive(Clone, Copy)]
pub enum Light<'a> {
    /// The original's: one darkness level for every pillar.
    Classic(&'a LightMap),
    /// Smooth, with colors and shadows. The renderer needs the same field
    /// (see [`SpriteRenderer::set_light_field`]).
    Smooth(&'a LightField),
    /// Outdoors: never dark, and the light field adds to the daylight. The
    /// renderer needs the field, and the daylight in its
    /// [`View`](d1_render::View).
    Open(&'a LightField),
}

impl Light<'_> {
    /// The shade of `pos`'s floor, or `None` if nothing of it can be seen.
    fn floor(self, pos: GridPos) -> Option<Shade> {
        match self {
            Light::Classic(map) => {
                let darkness = map.get(pos);
                (darkness < light::BLACK).then(|| Shade::lit(darkness))
            }
            Light::Smooth(field) => (!field.is_dark(pos)).then(|| Shade::from_field(Lit::Floor)),
            Light::Open(_) => Some(Shade::from_field(Lit::Floor)),
        }
    }

    /// The shade of the walls on `pos`.
    /// The graphics there reach `height` pixels above the floor.
    fn wall(self, level: &Level, pos: GridPos, height: u16) -> Shade {
        match self {
            Light::Classic(map) => Shade::lit(map.get(pos)),
            Light::Smooth(field) | Light::Open(field) => {
                // The brighter side counts: the top of a wall shows both.
                let bright = |(x, y): GridPos| field.at(Vec2::new(x as f32, y as f32)).0;
                // Solid rock: its top lies up there like a floor.
                let rock_top = || {
                    let row = (pos.0 + pos.1).clamp(0, 255) as u8;
                    (pos, Lit::RockTop { row, height })
                };
                let (place, lit) = match wall_sides(level, pos) {
                    [Some(front), Some(back)] if bright(back.0) > bright(front.0) => back,
                    [Some(side), _] | [None, Some(side)] => side,
                    [None, None] => rock_top(),
                };
                // In the Caves there is low rock right behind the edge.
                let (place, lit) = if place != pos && height < LOW_ROCK {
                    rock_top()
                } else {
                    (place, lit)
                };
                if matches!(self, Light::Smooth(_)) && field.is_dark(place) {
                    // Still drawn: it covers what is behind it.
                    Shade::lit(light::BLACK)
                } else {
                    Shade::from_field(lit)
                }
            }
        }
    }

    /// The shade of something standing on the level.
    fn standing(self, s: &Standing) -> Shade {
        let shade = match self {
            Light::Classic(_) if s.full_light => Shade::PLAIN,
            Light::Classic(map) => Shade::lit(map.get(s.pillar)),
            Light::Smooth(_) | Light::Open(_) => {
                // The middle of its lower edge, half a floor box up.
                let feet = s.pos[1] + s.sprite.size().1 as f32 - 16.0;
                Shade::from_field(Lit::Standing {
                    feet: (feet * 4.0).round() as u16,
                    full: s.full_light,
                })
            }
        };
        shade.recolored(s.recolor)
    }
}

/// Where the walls on `pos` take their smooth light from, on the front side
/// and the back side. Walls can be two pillars thick, so both take the light
/// from the row next to open floor; that avoids visible seams.
fn wall_sides(level: &Level, pos: GridPos) -> [Option<(GridPos, Lit)>; 2] {
    let (x, y) = pos;
    let byte = |v: i32| v.clamp(0, 127) as u8;
    let open = |p: GridPos| !level.flags(p).blocks_light();
    if open(pos) {
        // An arch or open door belongs to the walls at both its sides. And
        // part of a wall's picture may be that of the open pillar in front.
        let along_x = !open((x - 1, y)) && !open((x + 1, y));
        let along_y = !open((x, y - 1)) && !open((x, y + 1));
        let behind = (!open((x, y - 1)), !open((x - 1, y)));
        let side = match (along_x, along_y, behind) {
            (true, false, _) => (pos, Lit::WallAlongX(byte(y))),
            (false, true, _) => (pos, Lit::WallAlongY(byte(x))),
            (false, false, (true, false)) => ((x, y - 1), Lit::WallAlongX(byte(y - 1))),
            (false, false, (false, true)) => ((x - 1, y), Lit::WallAlongY(byte(x - 1))),
            _ => (pos, Lit::Corner(byte(x), byte(y))),
        };
        return [Some(side), None];
    }
    [1, -1].map(|toward| {
        [0, toward].into_iter().find_map(|depth| {
            let beside = depth + toward;
            match (open((x, y + beside)), open((x + beside, y))) {
                (true, true) => {
                    let at = (x + depth, y + depth);
                    Some((at, Lit::Corner(byte(at.0), byte(at.1))))
                }
                (true, false) => Some(((x, y + depth), Lit::WallAlongX(byte(y + depth)))),
                (false, true) => Some(((x + depth, y), Lit::WallAlongY(byte(x + depth)))),
                (false, false) => None,
            }
        })
    })
}

/// Something standing on the level, drawn in the same pass as the walls.
#[derive(Debug, Clone, Copy)]
pub struct Standing {
    /// The pillar it stands on (decides its drawing order).
    pub pillar: GridPos,
    /// Top-left corner of its sprite in world pixels.
    pub pos: [f32; 2],
    /// Its sprite.
    pub sprite: SpriteHandle,
    /// Recolor table (0 = none).
    pub recolor: u8,
    /// Always drawn at full light (the player's own character); otherwise
    /// at the darkness of its pillar.
    pub full_light: bool,
}

/// The sort key giving the back-to-front order of pillars.
fn draw_key(pos: GridPos) -> (i32, i32) {
    (pos.0 + pos.1, pos.0)
}

/// The pillars whose graphics may be visible in the world rectangle
/// `left, top, width, height`, in back-to-front order, for pillars up to
/// `reach` pixels tall above their floor box.
pub fn visible_pillars(view: [f32; 4], reach: f32) -> impl Iterator<Item = GridPos> {
    let [left, top, width, height] = view;
    let (right, bottom) = (left + width, top + height);
    let half_h = PILLAR_HEIGHT / 2.0;
    let half_w = PILLAR_WIDTH / 2.0;
    // Screen row d (= x + y) has its floor box at y = d × 16 .. d × 16 + 32
    // and graphics reaching `reach` pixels higher.
    let first_d = ((top - PILLAR_HEIGHT) / half_h).floor() as i32;
    let last_d = ((bottom + reach) / half_h).ceil() as i32;
    // Column k (= x − y) has its box at x = k × 32 .. k × 32 + 64.
    let first_k = ((left - PILLAR_WIDTH) / half_w).floor() as i32;
    let last_k = (right / half_w).ceil() as i32;
    (first_d..=last_d).flat_map(move |d| {
        (first_k..=last_k)
            .filter(move |k| (d + k) % 2 == 0)
            .map(move |k| ((d + k) / 2, (d - k) / 2))
    })
}

/// Fills `batch` with the visible part of `level` and the things standing on
/// it. `standing` is sorted here (it's reused between frames to avoid
/// allocating).
pub fn build(
    batch: &mut SpriteBatch,
    level: &Level,
    sprites: &LevelSprites,
    view: [f32; 4],
    lighting: &Lighting,
    blood: Option<&Blood>,
    standing: &mut [Standing],
) {
    let reach = sprites.max_height();
    let row_height = TILE_SIZE as f32;
    // Floors and walls fit against each other (see `SpriteBatch::set_pieces`);
    // what stands on them doesn't.
    batch.set_pieces(true);

    // Pass 1: floors of walkable pillars (black ones need no drawing: the
    // screen starts black).
    for pos in visible_pillars(view, 0.0) {
        let Some(pillar) = level.pillar(pos) else {
            continue;
        };
        if level.flags(pos).solid() {
            continue;
        }
        let Some(shade) = lighting.light.floor(pos) else {
            continue;
        };
        if let Some([left, right]) = sprites.pillars.cell(usize::from(pillar), 0) {
            let o = pillar_origin(pos);
            sprites.push_cel(batch, left, o, shade);
            let right_pos = o + Vec2::new(row_height, 0.0);
            sprites.push_cel(batch, right, right_pos, shade);
            for stain in blood.into_iter().flat_map(|b| b.stains(pos, pillar, true)) {
                sprites.push_stain(batch, left, o, (shade, stain));
                sprites.push_stain(batch, right, right_pos, (shade, stain));
            }
        }
    }

    // Pass 2: walls and standing things, back to front.
    standing.sort_by_key(|s| draw_key(s.pillar));
    let mut next = 0;
    for pos in visible_pillars(view, reach) {
        // Things on pillars we don't draw (for example outside the grid) that come
        // before this one in drawing order.
        while next < standing.len() && draw_key(standing[next].pillar) < draw_key(pos) {
            push_standing(batch, &standing[next], lighting.light);
            next += 1;
        }
        if let Some(look) = level.pillar(pos) {
            let pillar = usize::from(look);
            let o = pillar_origin(pos);
            let flags = level.flags(pos);
            let solid = flags.solid();
            let height = sprites.heights.get(pillar).copied().unwrap_or(0);
            let shade = lighting.light.wall(level, pos, height);
            let see_through = flags.transparent() && lighting.vision.sees_room(level.room(pos));
            for row in 0..sprites.pillars.rows() {
                let Some([left, right]) = sprites.pillars.cell(pillar, row) else {
                    break;
                };
                let y = o.y - row as f32 * row_height;
                let left_pos = Vec2::new(o.x, y);
                let right_pos = Vec2::new(o.x + row_height, y);
                if row == 0 && solid && see_through {
                    for part in [
                        (Side::Left, left, left_pos),
                        (Side::Right, right, right_pos),
                    ] {
                        sprites.push_see_through_bottom(batch, part, flags, shade);
                    }
                } else if row > 0 || solid {
                    let shade = if see_through {
                        shade.see_through()
                    } else {
                        shade
                    };
                    sprites.push_cel(batch, left, left_pos, shade);
                    sprites.push_cel(batch, right, right_pos, shade);
                } else {
                    // Floor row of a walkable pillar: only its foliage.
                    for (side, entry, at) in [
                        (Side::Left, left, left_pos),
                        (Side::Right, right, right_pos),
                    ] {
                        let handle = transparent_square(entry)
                            .and_then(|frame| sprites.foliage.get(&(frame, side)));
                        if let Some(handle) = handle {
                            batch.sprite(*handle, [at.x, at.y], shade);
                        }
                    }
                }
            }
            let shade = if see_through {
                shade.see_through()
            } else {
                shade
            };
            for stain in blood.into_iter().flat_map(|b| b.stains(pos, look, false)) {
                for row in 0..sprites.pillars.rows() {
                    let Some([left, right]) = sprites.pillars.cell(pillar, row) else {
                        break;
                    };
                    let at = o - Vec2::new(0.0, row as f32 * row_height);
                    sprites.push_stain(batch, left, at, (shade, stain));
                    let at = at + Vec2::new(row_height, 0.0);
                    sprites.push_stain(batch, right, at, (shade, stain));
                }
            }
        }
        while next < standing.len() && draw_key(standing[next].pillar) == draw_key(pos) {
            push_standing(batch, &standing[next], lighting.light);
            next += 1;
        }
        // The special piece: in town the one of the pillar behind (up-screen
        // of) this one, in the dungeon this pillar's own.
        let owner = if sprites.specials_from_behind {
            (pos.0 - 1, pos.1 - 1)
        } else {
            pos
        };
        if let Some(special) = level.special(owner)
            && let Some(handle) = sprites.specials.get(usize::from(special) - 1)
        {
            let o = pillar_origin(owner);
            let h = handle.size().1 as f32;
            let mut shade = lighting.light.wall(level, owner, 0);
            // An arch piece over a room the player sees into is see-through.
            if lighting.vision.sees_room(level.room(owner)) {
                shade = shade.see_through();
            }
            batch.sprite(*handle, [o.x, o.y + PILLAR_HEIGHT - h], shade);
        }
    }
    for s in &standing[next..] {
        push_standing(batch, s, lighting.light);
    }
    batch.set_pieces(false);
}

/// Adds what stands on the level; the level's pieces go on after it.
fn push_standing(batch: &mut SpriteBatch, s: &Standing, light: Light) {
    batch.set_pieces(false);
    batch.sprite(s.sprite, s.pos, light.standing(s));
    batch.set_pieces(true);
}

/// The frame number if `entry` is a square-with-holes graphic.
fn transparent_square(entry: CelRef) -> Option<usize> {
    match entry.tile_type() {
        Some(TileType::TransparentSquare) => entry.frame(),
        _ => None,
    }
}

/// True if `wanted` is true for a good part of the colors in `image`.
fn mostly(image: &IndexedImage, wanted: &dyn Fn(u8) -> bool) -> bool {
    let (mut all, mut found) = (0, 0);
    for &color in image.pixels.iter().flatten() {
        all += 1;
        found += usize::from(wanted(color));
    }
    found * 3 > all
}

fn decode(cel: &LevelCel, frame: usize, kind: TileType) -> Result<IndexedImage, String> {
    cel.decode(frame, kind)
        .map_err(|e| format!("level graphic {frame}: {e}"))
}

/// Splits a see-through wall's bottom graphic into the part that stays
/// solid and the part drawn see-through: the upper triangle of the top 16
/// rows on `side` (row `r` from the top: left `x < 30 − 2r`, right
/// `x ≥ 2r + 2`; Diablo's masks).
fn split_for_see_through(image: &IndexedImage, side: Side) -> (IndexedImage, IndexedImage) {
    let mut solid = image.clone();
    let mut clear = image.clone();
    let size = TILE_SIZE as i32;
    for row in 0..size {
        for x in 0..size {
            let see_through = row < 16
                && match side {
                    Side::Left => x < 30 - 2 * row,
                    Side::Right => x >= 2 * row + 2,
                };
            let i = (row * size + x) as usize;
            if see_through {
                solid.pixels[i] = None;
            } else {
                clear.pixels[i] = None;
            }
        }
    }
    (solid, clear)
}

/// Keeps only the part of a floor graphic that sticks up above the floor
/// diamond's top edge. Counting rows from the bottom (y = 0 is the bottom
/// row), a left-half pixel stays if x < 2y − 32, a right-half one if
/// x ≥ 64 − 2y (Diablo's foliage masks).
fn foliage_part(image: &IndexedImage, side: Side) -> IndexedImage {
    let mut out = image.clone();
    let size = TILE_SIZE as i32;
    for row in 0..size {
        let y = size - 1 - row; // from the bottom
        for x in 0..size {
            let keep = match side {
                Side::Left => x < 2 * y - 32,
                Side::Right => x >= 64 - 2 * y,
            };
            if !keep {
                out.pixels[(row * size + x) as usize] = None;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_pillars_cover_the_view_back_to_front() {
        let center = (75, 68);
        let o = pillar_origin(center);
        let view = [o.x - 300.0, o.y - 200.0, 600.0, 400.0];
        let list: Vec<GridPos> = visible_pillars(view, 256.0).collect();
        assert!(list.contains(&center));
        // Neighbours in every direction too.
        for p in [(74, 68), (76, 68), (75, 67), (75, 69)] {
            assert!(list.contains(&p));
        }
        // Back-to-front: x + y never decreases.
        assert!(list.windows(2).all(|w| w[0].0 + w[0].1 <= w[1].0 + w[1].1));
        // Nothing far away.
        assert!(!list.contains(&(10, 10)));
        // A pillar just below the view is included only for its tall walls.
        let below = (center.0 + 8, center.1 + 8); // 256 px further down
        assert!(list.contains(&below));
        assert!(!visible_pillars(view, 0.0).any(|p| p == below));
    }

    #[test]
    fn foliage_keeps_only_what_is_above_the_floor_edge() {
        let full = IndexedImage {
            width: 32,
            height: 32,
            pixels: vec![Some(1); 32 * 32],
        };
        let left = foliage_part(&full, Side::Left);
        let right = foliage_part(&full, Side::Right);
        // Lower half: nothing.
        assert!((16..32).all(|y| (0..32).all(|x| left.get(x, y).is_none())));
        // Top row (y = 31 from the bottom): left keeps x < 30, right x >= 2.
        assert_eq!(left.get(29, 0), Some(1));
        assert_eq!(left.get(30, 0), None);
        assert_eq!(right.get(1, 0), None);
        assert_eq!(right.get(2, 0), Some(1));
    }

    #[test]
    fn see_through_walls_keep_the_part_near_the_floor() {
        let full = IndexedImage {
            width: 32,
            height: 32,
            pixels: vec![Some(1); 32 * 32],
        };
        let (solid, clear) = split_for_see_through(&full, Side::Left);
        // Lower half: solid.
        assert!((16..32).all(|y| (0..32).all(|x| solid.get(x, y).is_some())));
        assert!((16..32).all(|y| (0..32).all(|x| clear.get(x, y).is_none())));
        // Top row: see-through except the last 2 pixels.
        assert_eq!(clear.get(29, 0), Some(1));
        assert_eq!(solid.get(30, 0), Some(1));
        assert_eq!(clear.get(30, 0), None);
        let (solid, clear) = split_for_see_through(&full, Side::Right);
        assert_eq!(solid.get(1, 0), Some(1));
        assert_eq!(clear.get(2, 0), Some(1));
        assert_eq!(solid.get(31, 15), Some(1), "row 15: all solid");
    }

    #[test]
    fn both_rows_of_a_thick_wall_have_the_same_light() {
        let mut level = Level::filled(0, vec![PillarFlags(0), PillarFlags(0x03)]);
        for i in 20..40 {
            for thick in [0, 1] {
                level.set_pillar((i, 20 + thick), 1); // along x
                level.set_pillar((20 + thick, i), 1); // along y
            }
        }
        for y in [20, 21] {
            assert_eq!(
                wall_sides(&level, (30, y))[0],
                Some(((30, 21), Lit::WallAlongX(21)))
            );
            assert_eq!(
                wall_sides(&level, (y, 30))[0],
                Some(((21, 30), Lit::WallAlongY(21)))
            );
        }
        let back = wall_sides(&level, (30, 21))[1];
        assert_eq!(back, Some(((30, 20), Lit::WallAlongX(20))), "behind it");
        let end = wall_sides(&level, (39, 21))[0];
        assert_eq!(end, Some(((39, 21), Lit::Corner(39, 21))), "its end");
        // A pillar that lets light through stands for itself.
        let alone = wall_sides(&level, (50, 50))[0];
        assert_eq!(alone, Some(((50, 50), Lit::Corner(50, 50))));
    }

    #[test]
    fn see_through_rules_follow_the_tile_shape() {
        let left_marked = PillarFlags(0x08 | 0x10);
        let unmarked = PillarFlags(0x08);
        assert_eq!(
            wall_part(Side::Left, TileType::LeftTriangle, left_marked),
            WallPart::Solid
        );
        assert_eq!(
            wall_part(Side::Left, TileType::LeftTrapezoid, left_marked),
            WallPart::Split
        );
        assert_eq!(
            wall_part(Side::Left, TileType::TransparentSquare, unmarked),
            WallPart::Solid
        );
        assert_eq!(
            wall_part(Side::Left, TileType::Square, unmarked),
            WallPart::SeeThrough
        );
        assert_eq!(
            wall_part(Side::Right, TileType::LeftTrapezoid, left_marked),
            WallPart::SeeThrough
        );
    }
}
