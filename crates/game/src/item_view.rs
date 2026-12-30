//! Draws items on the floor (drop animation, then still), in the inventory
//! (`inv.cel` with pictures from `objcurs.cel`), in the belt and on the
//! cursor. Also finds the inventory or belt slot under the mouse.

use d1_assets::Assets;
use d1_core::character::Character;
use d1_core::inventory::{BELT_SIZE, BodySlot, GRID_HEIGHT, GRID_WIDTH};
use d1_core::item::{Item, Quality};
use d1_core::item_data::{
    CURSOR_FRAMES_BEFORE_ITEMS, DROP_ANIMATION_WIDTH, Equip, base, item_tables,
};
use d1_core::level::{GridPos, pillar_center};
use d1_core::object::{QuestThing, What};
use d1_core::stash::{STASH_HEIGHT, STASH_WIDTH, Stash};
use d1_core::world::{Area, World};
use d1_formats::{IndexedImage, Translation};
use d1_render::{Gpu, Shade, SpriteBatch, SpriteHandle, SpriteRenderer};
use d1_ui::{ControlPanel, Fonts, PanelArt, TextColor};

use crate::cursor::Pointer;
use crate::gold_split::GoldSplit;
use crate::level_view::Standing;

/// The inventory panel art (320 × 352) of each class, in the order of
/// `Class`.
const PANEL_FILES: [&str; 4] = [
    "data\\inv\\inv.cel",
    "data\\inv\\inv_rog.cel",
    "data\\inv\\inv_sor.cel",
    "data\\inv\\inv_sor.cel",
];
/// The item pictures (after the mouse cursors).
const PICTURES_FILE: &str = "data\\inv\\objcurs.cel";
/// Those that Hellfire has besides.
const MORE_PICTURES_FILE: &str = "data\\inv\\objcurs2.cel";
/// The "how much gold" box and the spinning mark after the typed number.
const GOLD_BOX_FILE: &str = "ctrlpan\\golddrop.cel";
const MARKER_FILE: &str = "data\\pentspn2.cel";
/// Panel size in UI units.
pub const PANEL_SIZE: (f32, f32) = (320.0, 352.0);
/// One inventory cell's step on the panel.
const CELL: f32 = 29.0;
/// Top-left corner of the inventory grid on the panel.
const GRID_ORIGIN: (f32, f32) = (17.0, 222.0);

/// The file that turns the pictures of items the hero can't use red.
const RED_FILE: &str = "plrgfx\\infra.trn";
/// How many recolor tables the items use: 1 to this. The monsters' come
/// after them.
pub const RECOLOR_TABLES: u32 = 5;
/// The recolor tables of slot backgrounds behind normal, magic and unique
/// items, and of items the hero can't use.
const BEIGE_BACK: u8 = 1;
const BLUE_BACK: u8 = 2;
const GOLD_BACK: u8 = 3;
const RED_ITEM: u8 = 4;
/// The table that shows the whole world in red (set with the area's
/// palette).
pub const RED_WORLD: u8 = 5;

/// Makes the 16 greys of the panel art the 16 colors from index `ramp`, one
/// shade darker.
fn back_colors(ramp: u8) -> Translation {
    let map = std::array::from_fn(|i| match i as u8 {
        grey @ 240.. => ramp + (grey - 240 + 1).min(15),
        other => other,
    });
    Translation { map }
}

/// The background of a slot that holds `item`.
fn slot_back(item: &Item) -> Shade {
    Shade::PLAIN.recolored(match item.quality {
        Quality::Normal => BEIGE_BACK,
        Quality::Magic => BLUE_BACK,
        Quality::Unique => GOLD_BACK,
    })
}

/// The item area of each body slot on the panel art: top-left corner and
/// size. (Clicks count on the frame around it too, see [`body_rect`].)
fn body_area(slot: BodySlot) -> ([f32; 2], [f32; 2]) {
    let cells = |w: f32, h: f32| [w * 28.0, h * 28.0];
    match slot {
        BodySlot::Head => ([133.0, 4.0], cells(2.0, 2.0)),
        BodySlot::LeftRing => ([48.0, 178.0], cells(1.0, 1.0)),
        BodySlot::RightRing => ([249.0, 178.0], cells(1.0, 1.0)),
        BodySlot::Neck => ([205.0, 33.0], cells(1.0, 1.0)),
        BodySlot::LeftHand => ([17.0, 77.0], cells(2.0, 3.0)),
        BodySlot::RightHand => ([248.0, 77.0], cells(2.0, 3.0)),
        BodySlot::Chest => ([133.0, 77.0], cells(2.0, 3.0)),
    }
}

/// Where clicks count for the body slots on the panel art: top-left corner and size.
fn body_rect(slot: BodySlot) -> ([f32; 2], [f32; 2]) {
    match slot {
        BodySlot::Head => ([132.0, 2.0], [58.0, 59.0]),
        BodySlot::LeftRing => ([47.0, 177.0], [28.0, 29.0]),
        BodySlot::RightRing => ([248.0, 177.0], [28.0, 29.0]),
        BodySlot::Neck => ([205.0, 32.0], [28.0, 29.0]),
        BodySlot::LeftHand => ([17.0, 75.0], [58.0, 86.0]),
        BodySlot::RightHand => ([248.0, 75.0], [58.0, 87.0]),
        BodySlot::Chest => ([132.0, 75.0], [58.0, 87.0]),
    }
}

/// Every item graphic, loaded once for the whole game.
pub struct ItemSprites {
    /// The panel of each class.
    panels: [SpriteHandle; 4],
    gold_box: SpriteHandle,
    marker: Vec<SpriteHandle>,
    /// Outline colors: normal, magic, unique (and gold), can't use.
    outlines: [[u8; 4]; 4],
    /// The mouse cursors, for the pointer of a gamepad: there is no mouse
    /// to show them then.
    pointers: Vec<SpriteHandle>,
    /// Item pictures by picture number.
    pictures: Vec<SpriteHandle>,
    /// Floor animations, by index into the item tables' list.
    drops: Vec<Vec<SpriteHandle>>,
}

impl ItemSprites {
    /// Loads the panel, the item pictures and the floor animations into the
    /// atlas.
    pub fn load(
        assets: &mut Assets,
        renderer: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<ItemSprites, String> {
        let mut add = |image: &IndexedImage| {
            renderer
                .add_image(gpu, image)
                .map_err(|e| format!("items: {e}"))
        };
        let mut file = |name: &str| {
            let animation = assets.animation(name, None).map_err(|e| e.to_string())?;
            let frames = animation.groups[0].iter().map(&mut add);
            frames.collect::<Result<Vec<_>, String>>()
        };
        let mut panels = [SpriteHandle::default(); 4];
        for (panel, name) in panels.iter_mut().zip(PANEL_FILES) {
            *panel = file(name)?[0];
        }
        let gold_box = file(GOLD_BOX_FILE)?[0];
        let marker = file(MARKER_FILE)?;
        // These colors are the same in every palette.
        let palette = assets
            .palette("levels\\towndata\\town.pal")
            .map_err(|e| e.to_string())?;
        let outlines = [240, 176, 192, 224].map(|ramp: usize| {
            let [r, g, b] = palette.colors[ramp + 5];
            [r, g, b, 255]
        });
        let red = assets.translation(RED_FILE).map_err(|e| e.to_string())?;
        let cursors = assets
            .animation(PICTURES_FILE, None)
            .map_err(|e| e.to_string())?;
        let (pointers, pictures) = cursors.groups[0].split_at(CURSOR_FRAMES_BEFORE_ITEMS);
        let pointers = pointers.iter().map(&mut add).collect::<Result<_, _>>()?;
        let mut pictures: Vec<_> = pictures.iter().map(&mut add).collect::<Result<_, _>>()?;
        let hellfire = assets.have_hellfire();
        if hellfire {
            let more = assets
                .animation(MORE_PICTURES_FILE, None)
                .map_err(|e| e.to_string())?;
            let more = more.groups[0].iter().map(&mut add);
            pictures.extend(more.collect::<Result<Vec<_>, _>>()?);
        }
        let mut drops = Vec::new();
        for animation in &item_tables().drop_animations {
            if animation.hellfire && !hellfire {
                drops.push(Vec::new());
                continue;
            }
            let frames = assets
                .animation(&animation.path(), Some(DROP_ANIMATION_WIDTH))
                .map_err(|e| e.to_string())?;
            drops.push(
                frames.groups[0]
                    .iter()
                    .map(&mut add)
                    .collect::<Result<_, _>>()?,
            );
        }
        for (table, colors) in [
            (BEIGE_BACK, back_colors(160)),
            (BLUE_BACK, back_colors(176)),
            (GOLD_BACK, back_colors(192)),
            (RED_ITEM, red),
        ] {
            renderer.set_recolor(gpu, u32::from(table), &colors);
        }
        Ok(ItemSprites {
            panels,
            gold_box,
            marker,
            outlines,
            pointers,
            pictures,
            drops,
        })
    }

    fn picture(&self, item: &Item) -> Option<SpriteHandle> {
        self.pictures.get(item.graphic as usize).copied()
    }

    /// Draws the mouse cursor `pointer` pointing at `at`.
    pub fn draw_pointer(&self, batch: &mut SpriteBatch, pointer: Pointer, at: (f32, f32)) {
        let picture = pointer.picture().and_then(|i| self.pointers.get(i));
        if let Some(&sprite) = picture {
            batch.sprite(sprite, [at.0.round(), at.1.round()], Shade::PLAIN);
        }
    }

    /// Draws `item` in the middle of the rectangle `pos`, `size`: red if
    /// the hero can't use it, with an outline if the mouse is on it.
    fn draw(
        &self,
        batch: &mut SpriteBatch,
        item: &Item,
        (usable, outlined): (bool, bool),
        pos: [f32; 2],
        size: [f32; 2],
    ) {
        let Some(sprite) = self.picture(item) else {
            return;
        };
        let (w, h) = sprite.size();
        let x = pos[0] + (size[0] - w as f32) / 2.0;
        let y = pos[1] + (size[1] - h as f32) / 2.0;
        if outlined {
            let color = self.outlines[match item.quality {
                _ if !usable => 3,
                _ if item.is_gold() => 2,
                Quality::Normal => 0,
                Quality::Magic => 1,
                Quality::Unique => 2,
            }];
            for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                batch.mask(sprite, [x + dx, y + dy], 1.0, color);
            }
        }
        batch.sprite(sprite, [x, y], item_shade(usable));
    }
}

/// The colors of an item's picture.
fn item_shade(usable: bool) -> Shade {
    Shade::PLAIN.recolored(if usable { 0 } else { RED_ITEM })
}

/// Adds the floor items in sight or where `lit` says light falls to this frame's list of things
/// on the level (before everyone else, so they lie under them).
pub fn collect_floor(
    visible: &mut Vec<Standing>,
    world: &World,
    sprites: &ItemSprites,
    lit: impl Fn(GridPos) -> bool,
) {
    let tables = item_tables();
    for floor_item in &world.items {
        let at = floor_item.square;
        if world.area != Area::Town && !world.vision.is_visible(at) && !lit(at) {
            continue;
        }
        let Some(frames) = tables
            .drop_animation(floor_item.item.graphic)
            .and_then(|a| sprites.drops.get(a))
        else {
            continue;
        };
        // The animation plays once, one frame per tick, then stays on its
        // last frame.
        // (The magic rock never stops: it glows.)
        let last = frames.len().saturating_sub(1);
        let frame = if floor_item.item.data().id == MAGIC_ROCK {
            world.ticks() as usize % ROCK_FRAMES
        } else {
            (floor_item.ticks as usize).min(last)
        };
        if let Some(&sprite) = frames.get(frame) {
            visible.push(lying(at, sprite));
        }
    }
}

/// `sprite` as an item on the ground at `square`.
fn lying(square: GridPos, sprite: SpriteHandle) -> Standing {
    let feet = pillar_center(square);
    let (w, h) = sprite.size();
    Standing {
        pillar: square,
        pos: [feet.x - w as f32 / 2.0, feet.y + 16.0 - h as f32],
        sprite,
        recolor: 0,
        full_light: false,
    }
}

const MAGIC_ROCK: &str = "magic_rock";
/// The rock's file has this many pictures of it on the ground, then as many
/// of it up on its stand.
const ROCK_FRAMES: usize = 10;

/// Adds the magic rock on its stand, until somebody takes it (after the
/// objects, so it lies on the stand and not behind it).
pub fn collect_rock(
    visible: &mut Vec<Standing>,
    world: &World,
    sprites: &ItemSprites,
    lit: impl Fn(GridPos) -> bool,
) {
    let tables = item_tables();
    for o in &world.objects {
        let at = o.square;
        let holds_it = o.what == What::Quest(QuestThing::Holder(MAGIC_ROCK)) && !o.used;
        if !holds_it || !(world.vision.is_explored(at) || world.sees_object(at) || lit(at)) {
            continue;
        }
        let frame = ROCK_FRAMES + world.ticks() as usize % ROCK_FRAMES;
        let graphic = tables.bases[base(MAGIC_ROCK)].graphic;
        let frames = tables.drop_animation(graphic).map(|a| &sprites.drops[a]);
        if let Some(&sprite) = frames.and_then(|f| f.get(frame)) {
            visible.push(lying(at, sprite));
        }
    }
}

/// A place on the inventory panel or in the belt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// A body slot.
    Body(BodySlot),
    /// An inventory cell.
    Grid((i32, i32)),
    /// A belt slot.
    Belt(usize),
}

/// Where the panel and belt are on a `ui_size` screen.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    /// The panel's top-left corner.
    pub panel: [f32; 2],
    /// The first belt slot's top-left corner.
    pub belt: [f32; 2],
}

impl Layout {
    /// The panel on the right edge, the belt on the control panel `place`
    /// (as in the original).
    pub fn new(ui_size: (f32, f32), place: &ControlPanel) -> Layout {
        Layout {
            panel: [ui_size.0 - PANEL_SIZE.0, 0.0],
            belt: place.belt(),
        }
    }

    /// Where a pointer is put when the panel opens: on the first cell.
    pub fn first_place(&self) -> (f32, f32) {
        (
            self.panel[0] + GRID_ORIGIN.0 + CELL / 2.0,
            self.panel[1] + GRID_ORIGIN.1 + CELL / 2.0,
        )
    }

    /// True if `point` is on the panel.
    pub fn panel_contains(&self, (x, y): (f32, f32)) -> bool {
        let [px, py] = self.panel;
        (px..px + PANEL_SIZE.0).contains(&x) && (py..py + PANEL_SIZE.1).contains(&y)
    }

    /// The panel spot (if `panel_open`) or belt slot under `point`.
    pub fn spot_at(&self, (x, y): (f32, f32), panel_open: bool) -> Option<Spot> {
        let [bx, by] = self.belt;
        if (by..by + CELL).contains(&y) && (bx..bx + BELT_SIZE as f32 * CELL).contains(&x) {
            return Some(Spot::Belt(((x - bx) / CELL) as usize));
        }
        if !panel_open || !self.panel_contains((x, y)) {
            return None;
        }
        let (x, y) = (x - self.panel[0], y - self.panel[1]);
        let gx = ((x - GRID_ORIGIN.0) / CELL).floor() as i32;
        let gy = ((y - GRID_ORIGIN.1) / CELL).floor() as i32;
        if x >= GRID_ORIGIN.0 && y >= GRID_ORIGIN.1 && gx < GRID_WIDTH && gy < GRID_HEIGHT {
            return Some(Spot::Grid((gx, gy)));
        }
        BodySlot::ALL.into_iter().find_map(|slot| {
            let ([sx, sy], [w, h]) = body_rect(slot);
            ((sx..sx + w).contains(&x) && (sy..sy + h).contains(&y)).then_some(Spot::Body(slot))
        })
    }

    /// The inventory cell to drop a held `item` into when the mouse is at
    /// `point`: the item's top-left cell, with the mouse at its center.
    pub fn drop_cell(&self, item: &Item, (x, y): (f32, f32)) -> (i32, i32) {
        let (w, h) = item.size();
        let left = x - self.panel[0] - GRID_ORIGIN.0 - (w - 1) as f32 * CELL / 2.0;
        let top = y - self.panel[1] - GRID_ORIGIN.1 - (h - 1) as f32 * CELL / 2.0;
        ((left / CELL).floor() as i32, (top / CELL).floor() as i32)
    }
}

/// What the panel shows besides the hero's things.
pub struct PanelState<'a> {
    /// The panel is open.
    pub open: bool,
    /// How far from its place the panel still is and how solid it is, as
    /// [`crate::hud_motion::window_motion`] says; `None` while it's away.
    pub shown: Option<([f32; 2], f32)>,
    /// The item on the mouse cursor.
    pub held: Option<&'a Item>,
    /// The mouse position in UI units.
    pub cursor: Option<(f32, f32)>,
    /// The open "how much gold" box.
    pub split: Option<&'a GoldSplit>,
    /// The game's clock (for the box's spinning mark).
    pub ticks: u64,
    /// What the keys of the belt are called.
    pub belt_keys: &'a [String],
}

/// Draws the belt's items, the inventory panel (if open) and the item on
/// the cursor.
pub fn build(
    batch: &mut SpriteBatch,
    fonts: &Fonts,
    (sprites, control_panel): (&ItemSprites, &PanelArt),
    hero: &Character,
    state: &PanelState,
    (layout, place): (&Layout, &ControlPanel),
) {
    // The item the mouse points at gets an outline.
    let hover = state
        .cursor
        .filter(|_| state.held.is_none())
        .and_then(|point| layout.spot_at(point, state.open));
    draw_belt(
        batch,
        fonts,
        (sprites, control_panel),
        hero,
        (hover, state.belt_keys),
        place,
    );
    if let Some((by, strength)) = state.shown {
        let began = batch.len();
        draw_panel(batch, sprites, hero, hover, layout.panel);
        if let Some(split) = state.split {
            let marker = sprites.marker[state.ticks as usize % sprites.marker.len()];
            split.build(batch, fonts, sprites.gold_box, marker, layout.panel);
        }
        batch.move_since(began, by);
        if strength < 1.0 {
            batch.fade_since(began, strength);
        }
    }
    if let (Some((x, y)), Some(item)) = (state.cursor, state.held) {
        let look = (hero.can_use(item), true);
        sprites.draw(batch, item, look, [x.round(), y.round()], [0.0, 0.0]);
    }
}

/// Draws what's in the belt, with the keys that use it.
fn draw_belt(
    batch: &mut SpriteBatch,
    fonts: &Fonts,
    (sprites, control_panel): (&ItemSprites, &PanelArt),
    hero: &Character,
    (hover, keys): (Option<Spot>, &[String]),
    place: &ControlPanel,
) {
    let [left, top] = place.belt();
    for (slot, key) in keys.iter().enumerate() {
        let Some(item) = hero.inventory.belt(slot) else {
            continue;
        };
        control_panel.draw_belt_slot(batch, place, slot, slot_back(item));
        let pos = [left + slot as f32 * CELL, top + 1.0];
        let look = (hero.can_use(item), hover == Some(Spot::Belt(slot)));
        sprites.draw(batch, item, look, pos, [CELL - 1.0; 2]);
        let key_at = [pos[0] + CELL - 2.0, pos[1] + CELL - 14.0];
        fonts.small.draw_right(batch, key, key_at, TextColor::White);
    }
}

/// Draws the open inventory panel with its top-left corner at `panel`.
fn draw_panel(
    batch: &mut SpriteBatch,
    sprites: &ItemSprites,
    hero: &Character,
    hover: Option<Spot>,
    panel: [f32; 2],
) {
    let art = sprites.panels[hero.class.class as usize];
    batch.sprite(art, panel, Shade::PLAIN);
    // Draws the part of the panel at `at` again in an item's color.
    let back = |batch: &mut SpriteBatch, item: &Item, at: [f32; 2], size: [f32; 2]| {
        let [columns, rows] = [0, 1].map(|i| at[i] as u32..(at[i] + size[i]) as u32);
        batch.sprite_part(art, panel, columns, rows, slot_back(item));
    };
    let on_screen = |at: [f32; 2]| [panel[0] + at[0], panel[1] + at[1]];

    for (slot, item) in hero.inventory.worn() {
        let (at, size) = body_area(slot);
        back(batch, item, at, size);
        let look = (hero.can_use(item), hover == Some(Spot::Body(slot)));
        sprites.draw(batch, item, look, on_screen(at), size);
        // A two-handed weapon shows as a ghost in the other hand too.
        if slot == BodySlot::LeftHand
            && item.equip == Some(Equip::TwoHand)
            && let Some(sprite) = sprites.picture(item)
        {
            let (at, size) = body_area(BodySlot::RightHand);
            back(batch, item, at, size);
            let [x, y] = on_screen(at);
            let (w, h) = sprite.size();
            let ghost_at = [
                x + (size[0] - w as f32) / 2.0,
                y + (size[1] - h as f32) / 2.0,
            ];
            batch.sprite(sprite, ghost_at, item_shade(look.0).see_through());
        }
    }

    // All backgrounds first, so no outline is cut off by a neighbor's.
    let cell_at = |(x, y): (i32, i32)| {
        [
            GRID_ORIGIN.0 + x as f32 * CELL,
            GRID_ORIGIN.1 + 1.0 + y as f32 * CELL,
        ]
    };
    for g in hero.inventory.grid() {
        let (w, h) = g.item.size();
        for (dx, dy) in (0..h).flat_map(|dy| (0..w).map(move |dx| (dx, dy))) {
            let at = cell_at((g.cell.0 + dx, g.cell.1 + dy));
            back(batch, &g.item, at, [CELL - 1.0; 2]);
        }
    }
    for g in hero.inventory.grid() {
        let (w, h) = g.item.size();
        let hovered = matches!(hover, Some(Spot::Grid(cell)) if g.covers(cell));
        let look = (hero.can_use(&g.item), hovered);
        let size = [w as f32 * CELL - 1.0, h as f32 * CELL - 1.0];
        sprites.draw(batch, &g.item, look, on_screen(cell_at(g.cell)), size);
    }
}

/// The hero's item at `spot`.
pub fn item_at_spot(hero: &Character, spot: Spot) -> Option<&Item> {
    let inv = &hero.inventory;
    match spot {
        Spot::Body(slot) => inv.body(slot),
        Spot::Grid(cell) => inv.grid_item_at(cell).map(|i| &inv.grid()[i].item),
        Spot::Belt(slot) => inv.belt(slot),
    }
}

/// The stash window is made of original pictures, not changed: a slim top
/// of the quest log's stone frame (title and gold in small letters in its
/// dark edge), then
/// the inventory panel's framed grid, made taller by repeating its rows of
/// cells.
const STASH_TOP_ART: std::ops::Range<u32> = 0..37;
/// The inventory art's frame above its cells, and below them.
const GRID_TOP_ART: std::ops::Range<u32> = 211..223;
const GRID_BOTTOM_ART: std::ops::Range<u32> = 338..352;
/// The first row of cells in the inventory art.
const CELLS_ART: f32 = GRID_ORIGIN.1 + 1.0;
/// The top of the stash's first row of cells in the window.
const STASH_CELLS_Y: f32 = 49.0;
/// The stash's gold, small, at the right of the frame's top: corner and
/// size (it takes clicks).
const STASH_GOLD: ([f32; 2], [f32; 2]) = ([160.0, 20.0], [138.0, 17.0]);
/// Where the small title and gold are written.
const STASH_TEXT_Y: f32 = 25.0;

/// Which row of the inventory art's cells stash row `row` shows: the
/// first three in turn (each has a cell line below it), and the last one,
/// which meets the frame, at the bottom.
fn art_row(row: i32) -> i32 {
    if row == STASH_HEIGHT - 1 {
        GRID_HEIGHT - 1
    } else {
        row % (GRID_HEIGHT - 1)
    }
}

/// The top of stash row `row` in the window.
fn stash_row_top(row: i32) -> f32 {
    STASH_CELLS_Y + row as f32 * CELL
}

/// True if `point` (in the stash window) is on it.
pub fn stash_contains((x, y): (f32, f32)) -> bool {
    (0.0..PANEL_SIZE.0).contains(&x) && (0.0..PANEL_SIZE.1).contains(&y)
}

/// The stash cell under `point` (in the window), if any.
pub fn stash_cell((x, y): (f32, f32)) -> Option<(i32, i32)> {
    let column = ((x - GRID_ORIGIN.0) / CELL).floor();
    let row = ((y - STASH_CELLS_Y) / CELL).floor();
    let inside =
        (0.0..STASH_WIDTH as f32).contains(&column) && (0.0..STASH_HEIGHT as f32).contains(&row);
    inside.then_some((column as i32, row as i32))
}

/// The stash cell to drop a held `item` into when the mouse is at `point`
/// (in the window): its top-left cell, with the mouse at its center, kept
/// inside the stash.
pub fn stash_drop_cell(item: &Item, (x, y): (f32, f32)) -> (i32, i32) {
    let (w, h) = item.size();
    let left = ((x - GRID_ORIGIN.0) / CELL - (w - 1) as f32 / 2.0).floor() as i32;
    let top = ((y - STASH_CELLS_Y) / CELL - (h - 1) as f32 / 2.0).floor() as i32;
    (
        left.clamp(0, (STASH_WIDTH - w).max(0)),
        top.clamp(0, (STASH_HEIGHT - h).max(0)),
    )
}

/// True if `point` (in the window) is on the stash's gold.
pub fn on_stash_gold((x, y): (f32, f32)) -> bool {
    let ([gx, gy], [w, h]) = STASH_GOLD;
    (gx..gx + w).contains(&x) && (gy..gy + h).contains(&y)
}

/// Draws the open stash window with its corner at the origin (the caller
/// moves it): the quest log frame's top with the title and the gold, the
/// grid and the items. `frame` is the quest log's picture; `hover`
/// is the cell the mouse is on.
pub fn draw_stash(
    batch: &mut SpriteBatch,
    fonts: &Fonts,
    (sprites, frame): (&ItemSprites, SpriteHandle),
    (hero, stash): (&Character, &Stash),
    hover: Option<(i32, i32)>,
) {
    let w = PANEL_SIZE.0;
    let columns = 0..w as u32;
    let piece = |batch: &mut SpriteBatch, picture, rows: std::ops::Range<u32>, top: f32| {
        let corner = [0.0, top - rows.start as f32];
        batch.sprite_part(picture, corner, columns.clone(), rows, Shade::PLAIN);
    };
    piece(batch, frame, STASH_TOP_ART, 0.0);
    let art = sprites.panels[hero.class.class as usize];
    piece(batch, art, GRID_TOP_ART, STASH_CELLS_Y - 12.0);
    for row in 0..STASH_HEIGHT {
        let first = (CELLS_ART + art_row(row) as f32 * CELL) as u32;
        // The last row ends where the frame starts.
        let height = if row == STASH_HEIGHT - 1 {
            CELL as u32 - 1
        } else {
            CELL as u32
        };
        piece(batch, art, first..first + height, stash_row_top(row));
    }
    piece(batch, art, GRID_BOTTOM_ART, PANEL_SIZE.1 - 14.0);
    fonts
        .small
        .draw(batch, "STASH", [30.0, STASH_TEXT_Y], TextColor::Gold);

    let on_screen = |(x, y): (i32, i32)| [GRID_ORIGIN.0 + x as f32 * CELL, stash_row_top(y)];
    // The same cell of the panel art, for its colored back.
    let in_art = |(x, y): (i32, i32)| {
        [
            GRID_ORIGIN.0 + x as f32 * CELL,
            CELLS_ART + art_row(y) as f32 * CELL,
        ]
    };
    // All backgrounds first, so no outline is cut off by a neighbor's.
    for g in stash.items() {
        let (iw, ih) = g.item.size();
        for (dx, dy) in (0..ih).flat_map(|dy| (0..iw).map(move |dx| (dx, dy))) {
            let cell = (g.cell.0 + dx, g.cell.1 + dy);
            let ([sx, sy], [ax, ay]) = (on_screen(cell), in_art(cell));
            let columns = ax as u32..(ax + CELL - 1.0) as u32;
            let rows = ay as u32..(ay + CELL - 1.0) as u32;
            batch.sprite_part(art, [sx - ax, sy - ay], columns, rows, slot_back(&g.item));
        }
    }
    for g in stash.items() {
        let (iw, ih) = g.item.size();
        let hovered = hover.is_some_and(|cell| g.covers(cell));
        let look = (hero.can_use(&g.item), hovered);
        let size = [iw as f32 * CELL - 1.0, ih as f32 * CELL - 1.0];
        sprites.draw(batch, &g.item, look, on_screen(g.cell), size);
    }

    // The gold, small, at the right of the title.
    let ([gx, _], [gw, _]) = STASH_GOLD;
    let text = format!("GOLD: {}", stash.gold);
    let at = [gx + gw - 8.0, STASH_TEXT_Y];
    fonts.small.draw_right(batch, &text, at, TextColor::Gold);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stash_grid_takes_clicks_on_its_cells() {
        assert_eq!(stash_cell((GRID_ORIGIN.0, STASH_CELLS_Y)), Some((0, 0)));
        let end = (
            GRID_ORIGIN.0 + 10.0 * CELL - 1.0,
            STASH_CELLS_Y + 10.0 * CELL - 1.0,
        );
        assert_eq!(stash_cell(end), Some((9, 9)));
        assert_eq!(stash_cell((100.0, STASH_CELLS_Y - 1.0)), None);
        assert_eq!(stash_cell((GRID_ORIGIN.0 - 1.0, 100.0)), None);
        // The pieces follow each other down to the window's bottom.
        let height = |rows: &std::ops::Range<u32>| (rows.end - rows.start) as f32;
        assert_eq!(
            height(&STASH_TOP_ART) + height(&GRID_TOP_ART),
            STASH_CELLS_Y
        );
        let cells_end = STASH_CELLS_Y + 10.0 * CELL - 1.0;
        assert_eq!(cells_end + height(&GRID_BOTTOM_ART), PANEL_SIZE.1);
        // Rows shown in turn; the last is the art's last (next to the frame).
        let rows: Vec<i32> = (0..10).map(art_row).collect();
        assert_eq!(rows, [0, 1, 2, 0, 1, 2, 0, 1, 2, 3]);
        // The gold is in the frame's top, above the grid.
        let ([_, gy], [_, gh]) = STASH_GOLD;
        assert!(gy + gh <= STASH_CELLS_Y - 12.0 && STASH_TEXT_Y >= gy);
        assert!(on_stash_gold((250.0, 30.0)) && !on_stash_gold((80.0, 30.0)));
    }

    #[test]
    fn a_dropped_item_stays_in_the_stash() {
        let staff = Item::known(
            d1_core::item_data::base("short_staff"),
            &mut d1_core::rng::Rng::new(1),
        );
        // On the last row the staff (3 high) goes up to fit.
        let y = stash_row_top(9) + 5.0;
        assert_eq!(stash_drop_cell(&staff, (GRID_ORIGIN.0 + 5.0, y)), (0, 7));
        let y = stash_row_top(4) + 5.0;
        assert_eq!(stash_drop_cell(&staff, (GRID_ORIGIN.0 + 5.0, y)), (0, 3));
    }

    #[test]
    fn only_the_greys_of_a_slot_change_color() {
        let blue = back_colors(176).map;
        assert_eq!(blue[200], 200);
        assert_eq!((blue[240], blue[250]), (177, 187));
        assert_eq!((blue[254], blue[255]), (191, 191), "stays in the blues");
    }

    #[test]
    fn items_lie_inside_the_slots_that_take_clicks() {
        for slot in BodySlot::ALL {
            let (click_at, click_size) = body_rect(slot);
            let (at, size) = body_area(slot);
            for i in 0..2 {
                assert!(at[i] >= click_at[i], "{slot:?}");
                // The original's ring slots are one pixel off.
                assert!(
                    at[i] + size[i] <= click_at[i] + click_size[i] + 1.0,
                    "{slot:?}"
                );
            }
        }
    }

    #[test]
    fn clicks_find_the_panel_slots_and_the_belt() {
        // A 1280×720 screen at UI scale 1: the panel is on the right edge.
        let size = (1280.0, 720.0);
        let layout = Layout::new(size, &ControlPanel::new(size));
        let at = |x: f32, y: f32| layout.spot_at((960.0 + x, y), true);
        assert_eq!(at(20.0, 80.0), Some(Spot::Body(BodySlot::LeftHand)));
        assert_eq!(at(150.0, 100.0), Some(Spot::Body(BodySlot::Chest)));
        assert_eq!(at(140.0, 10.0), Some(Spot::Body(BodySlot::Head)));
        assert_eq!(at(18.0, 223.0), Some(Spot::Grid((0, 0))));
        assert_eq!(
            at(17.0 + 29.0 * 9.5, 222.0 + 29.0 * 3.5),
            Some(Spot::Grid((9, 3)))
        );
        assert_eq!(at(5.0, 5.0), None, "the panel's frame");
        // Closed, the panel takes no clicks; the belt always does.
        assert_eq!(layout.spot_at((978.0, 223.0), false), None);
        let [bx, by] = layout.belt;
        assert_eq!(
            layout.spot_at((bx + 29.0 * 7.5, by + 5.0), false),
            Some(Spot::Belt(7))
        );
    }
}
