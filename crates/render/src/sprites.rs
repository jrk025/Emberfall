//! Batched drawing of sprites, solid rectangles and text.
//!
//! * Every image is copied once into a big **atlas** texture (without its
//!   transparent border) and is then used through a [`SpriteHandle`].
//! * Each frame, the game fills a [`SpriteBatch`]: a list of rectangles in
//!   painting order.
//! * [`SpriteRenderer::draw`] draws the whole list in one draw call. The
//!   palette lookup happens in the shader (`sprites.wgsl`).
//! * Each sprite has a [`Shade`]: a recolor table, a light level and an
//!   optional half see-through look.
//! * A sprite can also be lit per pixel from the **light field** (see
//!   [`Lit`] and [`SpriteRenderer::set_light_field`]).

use std::collections::HashMap;
use std::fmt;
use std::ops::Range;

use d1_formats::{IndexedImage, Palette, Translation};

use crate::atlas::{AtlasRect, ShelfPacker};
use crate::gpu::Gpu;
use crate::stain::{SHAPES_IN_A_ROW, STAIN_SHAPES, STAIN_SIZE, Stain};

/// Width of the atlas texture in texels, and its least height (8192 is the
/// largest size every GPU wgpu supports by default; see D23).
pub const ATLAS_SIZE: u32 = 8192;
/// The atlas's height where the GPU allows it: twice the room, for
/// Hellfire's levels with many monster types (see D23).
pub const TALL_ATLAS: u32 = 16384;
/// Size of the atlas area reserved for one full-screen picture (a loading
/// screen or a movie frame), so it always fits however full the atlas is.
pub const SCREEN_SLOT: (u32, u32) = (640, 480);
/// Number of light tables (darkness levels 0–15).
pub const LIGHT_LEVELS: u32 = 16;
/// Number of recolor tables, including 0 = no recolor (monster types and
/// unique monsters each need one).
pub const RECOLORS: u32 = 64;
/// Points along one side of the light field: two for each of the level
/// grid's pillars.
pub const FIELD_SIZE: u32 = 224;
/// Rows of the remap texture: the light tables, then the recolors.
const REMAP_ROWS: u32 = LIGHT_LEVELS + RECOLORS;
/// How many [`SpriteRenderer::draw`] calls one frame may contain.
const MAX_PASSES_PER_FRAME: u64 = 16;
/// Distance between per-pass uniform blocks (the GPU's required alignment).
const UNIFORM_STRIDE: u64 = 256;

/// Where an image lives in the atlas, and how it was trimmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpriteHandle {
    /// The stored (trimmed) part: atlas x, y, width, height.
    atlas: [u16; 4],
    /// Position of the stored part inside the full image.
    offset: [u16; 2],
    /// Size of the full, untrimmed image.
    size: [u16; 2],
}

impl SpriteHandle {
    /// Rows above the first visible pixel.
    pub fn empty_rows(&self) -> u32 {
        u32::from(self.offset[1])
    }

    /// Width and height of the full image (including transparent borders).
    pub fn size(&self) -> (u32, u32) {
        (u32::from(self.size[0]), u32::from(self.size[1]))
    }

    /// True if the image has no visible pixels at all.
    pub fn is_empty(&self) -> bool {
        self.atlas[2] == 0 || self.atlas[3] == 0
    }
}

/// One rectangle to draw; must match `struct Instance` in `sprites.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Instance {
    /// x, y, width, height in world pixels.
    dest: [f32; 4],
    /// Atlas x, y, width, height in texels.
    src: [u16; 4],
    /// RGBA color for solid rectangles and masks.
    color: [u8; 4],
    /// Drawing mode (see the `MODE_` constants) and the packed [`Shade`].
    params: [u32; 2],
    /// Bit 0: a piece of the level, which fits against its neighbors (see
    /// [`SpriteBatch::set_pieces`]).
    flags: u32,
}

/// Where a sprite's light comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lit {
    /// All of it has the darkness of its [`Shade`].
    #[default]
    Evenly,
    /// It lies on the floor: every pixel has the light of its own place in
    /// the light field.
    Floor,
    /// The top of solid rock: a floor `height` pixels up, and what is below
    /// it on the pillar whose x + y is `row`.
    RockTop {
        #[allow(missing_docs)]
        row: u8,
        #[allow(missing_docs)]
        height: u16,
    },
    /// It is part of a wall that runs along x on this y of the level grid:
    /// every column of pixels has the light at the wall's foot below it.
    WallAlongX(u8),
    /// The same for a wall that runs along y on this x.
    WallAlongY(u8),
    /// It stands alone or is the corner of two walls on this pillar: its left
    /// half is like a wall along x, its right half like one along y.
    Corner(u8, u8),
    /// It stands on the floor with its feet at this height, in quarters of a
    /// world pixel: every column of pixels has the light of the floor there.
    Standing {
        #[allow(missing_docs)]
        feet: u16,
        /// It is never dark, whatever the light (the hero).
        full: bool,
    },
}

/// How a sprite's colors are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shade {
    /// Recolor table (0 = none, else 1..[`RECOLORS`]).
    pub recolor: u8,
    /// Darkness level (0 = full color .. 15 = black).
    pub light: u8,
    /// Sixteenths of a level it is darker than `light` (0–15).
    pub light_part: u8,
    /// Drawn half see-through.
    pub see_through: bool,
    /// How much red, green and blue shows (255: all of it): colored light.
    pub tint: [u8; 3],
    /// Where the light comes from; `light` only counts for [`Lit::Evenly`].
    pub lit: Lit,
}

impl Default for Shade {
    fn default() -> Self {
        Shade::PLAIN
    }
}

impl Shade {
    /// Original colors, full light.
    pub const PLAIN: Shade = Shade {
        recolor: 0,
        light: 0,
        light_part: 0,
        see_through: false,
        tint: [255; 3],
        lit: Lit::Evenly,
    };

    /// Original colors at darkness level `light`.
    pub fn lit(light: u8) -> Shade {
        Shade {
            light,
            ..Shade::PLAIN
        }
    }

    /// Original colors in light of `brightness` (0 to 1) and color `tint`.
    pub fn in_light(brightness: f32, tint: [u8; 3]) -> Shade {
        let darkest = (LIGHT_LEVELS - 1) as f32;
        let steps = ((1.0 - brightness.clamp(0.0, 1.0)) * darkest * 16.0).round() as u8;
        Shade {
            light: steps / 16,
            light_part: steps % 16,
            tint,
            ..Shade::PLAIN
        }
    }

    /// Original colors, lit from the light field.
    pub fn from_field(lit: Lit) -> Shade {
        Shade {
            lit,
            ..Shade::PLAIN
        }
    }

    /// The same with recolor table `recolor`.
    pub fn recolored(self, recolor: u8) -> Shade {
        Shade { recolor, ..self }
    }

    /// The same, drawn half see-through.
    pub fn see_through(self) -> Shade {
        Shade {
            see_through: true,
            ..self
        }
    }

    /// Packed for the shader: bits 0–7 recolor, 8–15 light, 16 see-through,
    /// then 17–20 the part of a light level, or for walls 17–23 and 24–30
    /// the pillar, or 17–30 the feet of what stands (then bit 8: never dark).
    fn packed(self) -> u32 {
        let place = match self.lit {
            Lit::Evenly => u32::from(self.light_part & 15),
            Lit::Floor => 0,
            Lit::Standing { feet, .. } => u32::from(feet & 0x3fff),
            Lit::RockTop { row, height } => u32::from(row) | u32::from((height / 4).min(127)) << 8,
            Lit::WallAlongX(y) => u32::from(y & 127) << 7,
            Lit::WallAlongY(x) => u32::from(x & 127),
            Lit::Corner(x, y) => u32::from(x & 127) | u32::from(y & 127) << 7,
        };
        let light = match self.lit {
            Lit::Standing { full, .. } => u8::from(full),
            _ => self.light.min(LIGHT_LEVELS as u8 - 1),
        };
        u32::from(self.recolor)
            | u32::from(light) << 8
            | u32::from(self.see_through) << 16
            | place << 17
    }

    /// The drawing mode for a sprite with this shade.
    fn mode(self) -> u32 {
        match self.lit {
            Lit::Evenly => MODE_SPRITE,
            Lit::Floor => MODE_FLOOR,
            Lit::RockTop { .. } => MODE_ROCK_TOP,
            Lit::WallAlongX(_) => MODE_WALL_X,
            Lit::WallAlongY(_) => MODE_WALL_Y,
            Lit::Corner(..) => MODE_CORNER,
            Lit::Standing { .. } => MODE_STANDING,
        }
    }
}

const MODE_SPRITE: u32 = 0;
const MODE_SOLID: u32 = 1;
const MODE_MASK: u32 = 2;
const MODE_LINE: u32 = 3;
const MODE_GLIDE: u32 = 4;
const MODE_FLOOR: u32 = 5;
const MODE_WALL_X: u32 = 6;
const MODE_WALL_Y: u32 = 7;
const MODE_CORNER: u32 = 8;
const MODE_ROCK_TOP: u32 = 9;
const MODE_STANDING: u32 = 10;
const MODE_PUFF: u32 = 11;
const MODE_SMOKE: u32 = 12;
/// The mode's bits; above them is the [`Stain`] on the sprite, if it is one.
const MODE_BITS: u32 = 4;
/// Line widths are stored in sixteenths of a unit.
const LINE_WIDTH_STEPS: f32 = 16.0;

/// A list of things to draw, in painting order (later entries are drawn on
/// top of earlier ones). Building a batch needs no GPU, so it's testable.
#[derive(Debug, Clone, Default)]
pub struct SpriteBatch {
    instances: Vec<Instance>,
    /// What is added now are pieces of the level.
    pieces: bool,
}

impl SpriteBatch {
    /// An empty batch.
    pub fn new() -> SpriteBatch {
        SpriteBatch::default()
    }

    /// Removes everything (keeps the memory for reuse next frame).
    pub fn clear(&mut self) {
        self.instances.clear();
        self.pieces = false;
    }

    /// Number of rectangles in the batch.
    pub fn len(&self) -> usize {
        self.instances.len()
    }

    /// Returns true if nothing has been added.
    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    /// The raw instance list (what gets uploaded to the GPU).
    pub fn instances(&self) -> &[Instance] {
        &self.instances
    }

    /// Draws a sprite with the top-left corner of its *full* (untrimmed)
    /// image at `pos`, colored as `shade` says.
    pub fn sprite(&mut self, sprite: SpriteHandle, pos: [f32; 2], shade: Shade) {
        self.fading(sprite, pos, 1.0, shade);
    }

    /// Draws a sprite like [`SpriteBatch::sprite`], fading: `strength` goes
    /// from 0 (not there) to 1 (solid).
    pub fn fading(&mut self, sprite: SpriteHandle, pos: [f32; 2], strength: f32, shade: Shade) {
        let alpha = (strength.clamp(0.0, 1.0) * 255.0).round() as u8;
        let [r, g, b] = shade.tint;
        let color = [r, g, b, alpha];
        self.textured(sprite, pos, 1.0, color, shade.mode(), shade.packed());
    }

    /// Draws `stain` over the pixels of a sprite that was drawn at `pos` with
    /// `shade`. Nothing happens where it doesn't reach.
    pub fn stain(&mut self, sprite: SpriteHandle, pos: [f32; 2], shade: Shade, stain: &Stain) {
        let from = self.instances.len();
        self.sprite(sprite, pos, shade);
        let Some(instance) = self.instances.get_mut(from) else {
            return;
        };
        match stain.packed(instance.dest) {
            Some((color, bits)) => {
                instance.color = color;
                instance.params[0] |= bits << MODE_BITS;
            }
            None => self.instances.truncate(from),
        }
    }

    /// Draws only the pixels in `columns` and `rows` of a sprite, where
    /// they'd be if the whole image had its top-left corner at `pos`.
    pub fn sprite_part(
        &mut self,
        sprite: SpriteHandle,
        pos: [f32; 2],
        columns: Range<u32>,
        rows: Range<u32>,
        shade: Shade,
    ) {
        let mut part = sprite;
        for (axis, wanted) in [columns, rows].into_iter().enumerate() {
            let start = u32::from(sprite.offset[axis]);
            let end = start + u32::from(sprite.atlas[axis + 2]);
            let (first, last) = (wanted.start.max(start), wanted.end.min(end));
            if first >= last {
                return;
            }
            part.atlas[axis] += (first - start) as u16;
            part.atlas[axis + 2] = (last - first) as u16;
            part.offset[axis] = first as u16;
        }
        self.sprite(part, pos, shade);
    }

    /// Draws a slowly scrolling sprite (scrolling text) without snapping to
    /// whole pixels, so it moves smoothly. Only the rows between `rows`
    /// (top, bottom) are shown.
    pub fn gliding(&mut self, sprite: SpriteHandle, pos: [f32; 2], rows: (f32, f32), shade: Shade) {
        if sprite.is_empty() {
            return;
        }
        let [x, y, w, h] = sprite.atlas;
        let left = pos[0] + f32::from(sprite.offset[0]);
        let top = pos[1] + f32::from(sprite.offset[1]);
        // The part that shows, in the sprite's own rows.
        let from = (rows.0 - top).max(0.0);
        let to = (rows.1 - top).min(f32::from(h));
        if from >= to {
            return;
        }
        let (first, last) = (from.floor(), to.ceil());
        // How much of the first and of the last row is hidden.
        let hidden = |part: f32| (part * 255.0).round() as u8;
        self.instances.push(Instance {
            dest: [left, top + first, f32::from(w), last - first],
            src: [x, y + first as u16, w, (last - first) as u16],
            color: [hidden(from - first), hidden(last - to), 0, 255],
            params: [MODE_GLIDE, shade.packed()],
            flags: self.flags(),
        });
    }

    /// From now on, what is added are pieces of the level (floors, walls),
    /// or not. Smooth pictures cut the edges of pieces sharply, for they
    /// fit against each other and a soft edge would leave a seam.
    pub fn set_pieces(&mut self, pieces: bool) {
        self.pieces = pieces;
    }

    fn flags(&self) -> u32 {
        u32::from(self.pieces)
    }

    /// Moves everything added since the batch had `from` rectangles by `by`
    /// (a panel sliding in).
    pub fn move_since(&mut self, from: usize, by: [f32; 2]) {
        for instance in &mut self.instances[from..] {
            instance.dest[0] += by[0];
            instance.dest[1] += by[1];
        }
    }

    /// Makes everything added since the batch had `from` rectangles fade:
    /// `strength` goes from 0 (not there) to 1 (as it was).
    pub fn fade_since(&mut self, from: usize, strength: f32) {
        let strength = strength.clamp(0.0, 1.0);
        for instance in &mut self.instances[from..] {
            let alpha = f32::from(instance.color[3]) * strength;
            instance.color[3] = alpha.round() as u8;
        }
    }

    /// Draws a filled rectangle.
    pub fn rect(&mut self, pos: [f32; 2], size: [f32; 2], color: [u8; 4]) {
        self.instances.push(Instance {
            dest: [pos[0], pos[1], size[0], size[1]],
            src: [0; 4],
            color,
            params: [MODE_SOLID, 0],
            flags: self.flags(),
        });
    }

    /// Draws a round spot, `size` wide, that gets weaker toward its edge.
    pub fn puff(&mut self, pos: [f32; 2], size: f32, color: [u8; 4]) {
        self.instances.push(Instance {
            dest: [pos[0], pos[1], size, size],
            // So that the shader counts from 0 to 1 across it.
            src: [0, 0, 1, 1],
            color,
            params: [MODE_PUFF, 0],
            flags: self.flags(),
        });
    }

    /// Draws a torn wisp of smoke, `size` pixels wide and high. `own` tells
    /// its shape.
    pub fn smoke(&mut self, pos: [f32; 2], size: [u16; 2], own: u8, color: [u8; 4]) {
        self.instances.push(Instance {
            dest: [pos[0], pos[1], f32::from(size[0]), f32::from(size[1])],
            src: [0, 0, size[0], size[1]],
            color,
            params: [MODE_SMOKE, u32::from(own)],
            flags: self.flags(),
        });
    }

    /// Draws a straight line from `from` to `to`, `width` units thick (for
    /// the automap). It costs one instance: the shader cuts it out of a
    /// rectangle.
    pub fn line(&mut self, from: [f32; 2], to: [f32; 2], width: f32, color: [u8; 4]) {
        let half = width / 2.0;
        let left = from[0].min(to[0]) - half;
        let top = from[1].min(to[1]) - half;
        let size = [
            (from[0] - to[0]).abs() + width,
            (from[1] - to[1]).abs() + width,
        ];
        // Does the line run from the top-left corner to the bottom-right
        // one, or from the bottom-left to the top-right?
        let rising = (to[0] - from[0]) * (to[1] - from[1]) < 0.0;
        let width_steps = (width * LINE_WIDTH_STEPS).round().clamp(1.0, 65535.0) as u32;
        self.instances.push(Instance {
            dest: [left, top, size[0], size[1]],
            src: [0; 4],
            color,
            params: [MODE_LINE, u32::from(rising) | width_steps << 1],
            flags: self.flags(),
        });
    }

    /// Draws the opaque pixels of `sprite` in one `color`, enlarged by
    /// `scale` (used for text).
    pub fn mask(&mut self, sprite: SpriteHandle, pos: [f32; 2], scale: f32, color: [u8; 4]) {
        self.textured(sprite, pos, scale, color, MODE_MASK, 0);
    }

    fn textured(
        &mut self,
        sprite: SpriteHandle,
        pos: [f32; 2],
        scale: f32,
        color: [u8; 4],
        mode: u32,
        shade: u32,
    ) {
        if sprite.is_empty() {
            return;
        }
        let [_, _, w, h] = sprite.atlas;
        self.instances.push(Instance {
            dest: [
                pos[0] + f32::from(sprite.offset[0]) * scale,
                pos[1] + f32::from(sprite.offset[1]) * scale,
                f32::from(w) * scale,
                f32::from(h) * scale,
            ],
            src: sprite.atlas,
            color,
            params: [mode, shade],
            flags: self.flags(),
        });
    }
}

/// The atlas has no room left for another image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasFull;

impl fmt::Display for AtlasFull {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the sprite atlas is full")
    }
}

impl std::error::Error for AtlasFull {}

/// How full the atlas was at some moment: see [`SpriteRenderer::atlas_mark`].
#[derive(Debug, Clone)]
pub struct AtlasMark(ShelfPacker);

/// A texture to draw into: the window, or an offscreen image.
#[derive(Debug, Clone, Copy)]
pub struct RenderTarget<'a> {
    /// The texture view to draw into.
    pub view: &'a wgpu::TextureView,
    /// Its pixel format.
    pub format: wgpu::TextureFormat,
    /// Its size in pixels.
    pub size: (u32, u32),
}

/// Which part of the world a batch is drawn from, and how big.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// World position that appears at the target's top-left corner.
    pub offset: [f32; 2],
    /// Target pixels per world pixel (the zoom).
    pub scale: f32,
    /// The recolor table every sprite goes through last (0: none).
    pub recolor: u8,
    /// The daylight color, from 0 to 1 (1 = the images' own colors); the
    /// light field adds to it. `None` indoors, where all light comes from
    /// the field.
    pub sky: Option<[f32; 3]>,
    /// Under the sky, the pillars (left, top, right, bottom, edges
    /// included) whose walls the lamps light all the way up; elsewhere their
    /// light stays low, under the roofs. All zero: nowhere.
    pub tall: [f32; 4],
    /// The pictures' steps are smoothed into clean slopes (see "Smooth
    /// pictures" in `docs/mechanics/lighting.md`); otherwise every texel is a
    /// sharp block.
    pub smooth: bool,
}

impl View {
    /// No scrolling, no zoom: world pixels are target pixels.
    pub const IDENTITY: View = View {
        offset: [0.0, 0.0],
        scale: 1.0,
        recolor: 0,
        sky: None,
        tall: [0.0; 4],
        smooth: false,
    };
}

/// Uniform data for one draw pass; must match `struct Globals` in the shader.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Globals {
    target_size: [f32; 2],
    view_offset: [f32; 2],
    view_scale: f32,
    recolor: u32,
    /// 1 for smooth pictures.
    smooth: u32,
    _pad: f32,
    /// The sky's light, then 1 if there is a sky.
    sky: [f32; 4],
    /// See [`View::tall`].
    tall: [f32; 4],
}

/// Owns the atlas, the palettes and the pipelines, and draws [`SpriteBatch`]es.
pub struct SpriteRenderer {
    shader: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    /// One pipeline per target format (the window and offscreen images may differ).
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    globals: wgpu::Buffer,
    globals_bind_group: wgpu::BindGroup,
    textures_bind_group: wgpu::BindGroup,
    atlas: wgpu::Texture,
    packer: ShelfPacker,
    /// The place of the whole-screen picture (see [`SCREEN_SLOT`]).
    screen_slot: AtlasRect,
    palette: wgpu::Texture,
    /// Index → index tables: rows 0–15 light levels, then the recolors.
    remap: wgpu::Texture,
    /// The light field: brightness and color.
    field: wgpu::Texture,
    /// How thick stains are, shape beside shape.
    stains: wgpu::Texture,
    instances: wgpu::Buffer,
    /// Capacity of `instances`, in instances.
    instance_capacity: u64,
    /// Instances already used this frame.
    instance_cursor: u64,
    /// Draw passes already recorded this frame.
    pass_cursor: u64,
}

impl SpriteRenderer {
    /// Creates the atlas, palette texture and GPU buffers.
    pub fn new(gpu: &Gpu) -> SpriteRenderer {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sprite shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("sprites.wgsl").into()),
        });

        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sprite globals"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<Globals>() as u64),
                },
                count: None,
            }],
        });
        let textures_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sprite textures"),
            entries: &[
                texture_entry(0, wgpu::TextureSampleType::Uint),
                texture_entry(1, wgpu::TextureSampleType::Float { filterable: false }),
                texture_entry(2, wgpu::TextureSampleType::Uint),
                texture_entry(3, wgpu::TextureSampleType::Float { filterable: false }),
                texture_entry(4, wgpu::TextureSampleType::Float { filterable: false }),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sprite layout"),
            bind_group_layouts: &[Some(&globals_layout), Some(&textures_layout)],
            immediate_size: 0,
        });

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sprite globals"),
            size: UNIFORM_STRIDE * MAX_PASSES_PER_FRAME,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sprite globals"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &globals,
                    offset: 0,
                    size: wgpu::BufferSize::new(std::mem::size_of::<Globals>() as u64),
                }),
            }],
        });

        let atlas_height = gpu.max_texture_side().clamp(ATLAS_SIZE, TALL_ATLAS);
        let atlas = create_texture(
            gpu,
            "sprite atlas",
            ATLAS_SIZE,
            atlas_height,
            wgpu::TextureFormat::Rg8Uint,
        );
        let palette = create_texture(gpu, "palette", 256, 1, color_format(gpu.is_srgb()));
        let remap = create_texture(gpu, "remap", 256, REMAP_ROWS, wgpu::TextureFormat::R8Uint);
        let field = create_texture(
            gpu,
            "light field",
            FIELD_SIZE,
            FIELD_SIZE,
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let stains = create_texture(
            gpu,
            "stain shapes",
            SHAPES_IN_A_ROW * STAIN_SIZE,
            STAIN_SHAPES / SHAPES_IN_A_ROW * STAIN_SIZE,
            wgpu::TextureFormat::R8Unorm,
        );
        let textures_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sprite textures"),
            layout: &textures_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(
                        &atlas.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &palette.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(
                        &remap.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(
                        &field.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(
                        &stains.create_view(&Default::default()),
                    ),
                },
            ],
        });

        let instance_capacity = 4096;
        let mut packer = ShelfPacker::with_size(ATLAS_SIZE, atlas_height);
        let screen_slot = packer
            .allocate(SCREEN_SLOT.0, SCREEN_SLOT.1)
            .expect("an empty atlas has room for the screen");
        let renderer = SpriteRenderer {
            shader,
            pipeline_layout,
            pipelines: HashMap::new(),
            globals,
            globals_bind_group,
            textures_bind_group,
            atlas,
            packer,
            screen_slot,
            palette,
            remap,
            field,
            stains,
            instances: create_instance_buffer(gpu, instance_capacity),
            instance_capacity,
            instance_cursor: 0,
            pass_cursor: 0,
        };
        renderer.set_palette(gpu, &Palette::grayscale());
        // Every table starts as "unchanged".
        let identity: [u8; 256] = std::array::from_fn(|i| i as u8);
        renderer.set_light_tables(gpu, &[identity; LIGHT_LEVELS as usize]);
        for row in 1..RECOLORS {
            renderer.set_recolor(gpu, row, &Translation { map: identity });
        }
        write_region(
            gpu,
            &renderer.remap,
            [0, LIGHT_LEVELS],
            [256, 1],
            1,
            &identity,
        );
        renderer
    }

    /// Sets the palette every sprite is drawn with.
    pub fn set_palette(&self, gpu: &Gpu, palette: &Palette) {
        let rgba: Vec<u8> = palette
            .colors
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect();
        write_region(gpu, &self.palette, [0, 0], [256, 1], 4, &rgba);
    }

    /// Sets the 16 light tables (one per darkness level, 0 = full color).
    pub fn set_light_tables(&self, gpu: &Gpu, tables: &[[u8; 256]; LIGHT_LEVELS as usize]) {
        let data: Vec<u8> = tables.iter().flatten().copied().collect();
        write_region(gpu, &self.remap, [0, 0], [256, LIGHT_LEVELS], 1, &data);
    }

    /// Sets the light field: [`FIELD_SIZE`] × [`FIELD_SIZE`] points, two
    /// along each side of a pillar, of brightness, red, green and blue.
    pub fn set_light_field(&self, gpu: &Gpu, points: &[[u8; 4]]) {
        let data: &[u8] = bytemuck::cast_slice(points);
        write_region(gpu, &self.field, [0, 0], [FIELD_SIZE; 2], 4, data);
    }

    /// Sets shape number `shape` of the stains: how thick it is at its
    /// [`STAIN_SIZE`] × [`STAIN_SIZE`] points.
    pub fn set_stain_shape(&self, gpu: &Gpu, shape: u32, points: &[u8]) {
        assert!(shape < STAIN_SHAPES, "stain shape {shape} out of range");
        let place = [shape % SHAPES_IN_A_ROW, shape / SHAPES_IN_A_ROW];
        let origin = place.map(|p| p * STAIN_SIZE);
        write_region(gpu, &self.stains, origin, [STAIN_SIZE; 2], 1, points);
    }

    /// Sets recolor table `recolor` (1..[`RECOLORS`]; 0 is "no recolor").
    pub fn set_recolor(&self, gpu: &Gpu, recolor: u32, translation: &Translation) {
        assert!(
            (1..RECOLORS).contains(&recolor),
            "recolor {recolor} out of range"
        );
        let row = LIGHT_LEVELS + recolor;
        write_region(gpu, &self.remap, [0, row], [256, 1], 1, &translation.map);
    }

    /// Copies an image into the atlas and returns its handle. Its transparent
    /// border is not stored, but drawing positions stay the same.
    pub fn add_image(
        &mut self,
        gpu: &Gpu,
        image: &IndexedImage,
    ) -> Result<SpriteHandle, AtlasFull> {
        let Some(bounds) = opaque_bounds(image) else {
            return Ok(empty_handle(image));
        };
        let rect = self
            .packer
            .allocate(bounds.width, bounds.height)
            .ok_or(AtlasFull)?;
        Ok(self.write_image(gpu, image, bounds, [rect.x, rect.y]))
    }

    /// Like [`Self::add_image`], for a full-screen picture used only this
    /// frame. It goes into the reserved area, so it always fits. The previous
    /// handle from here must not be drawn any more.
    pub fn screen_image(
        &mut self,
        gpu: &Gpu,
        image: &IndexedImage,
    ) -> Result<SpriteHandle, AtlasFull> {
        let Some(bounds) = opaque_bounds(image) else {
            return Ok(empty_handle(image));
        };
        let slot = self.screen_slot;
        if bounds.width > slot.width || bounds.height > slot.height {
            // Bigger than the screen: where there's room.
            return self.add_image(gpu, image);
        }
        Ok(self.write_image(gpu, image, bounds, [slot.x, slot.y]))
    }

    /// Puts the `bounds` part of `image` into the atlas at `at`.
    fn write_image(
        &mut self,
        gpu: &Gpu,
        image: &IndexedImage,
        bounds: AtlasRect,
        at: [u32; 2],
    ) -> SpriteHandle {
        let rect = AtlasRect {
            x: at[0],
            y: at[1],
            ..bounds
        };
        let size = [image.width as u16, image.height as u16];
        let mut texels = Vec::with_capacity((bounds.width * bounds.height * 2) as usize);
        for y in bounds.y..bounds.y + bounds.height {
            for x in bounds.x..bounds.x + bounds.width {
                texels.extend(match image.get(x, y) {
                    Some(index) => [index, 1],
                    None => [0, 0],
                });
            }
        }
        write_region(
            gpu,
            &self.atlas,
            [rect.x, rect.y],
            [rect.width, rect.height],
            2,
            &texels,
        );
        SpriteHandle {
            atlas: [
                rect.x as u16,
                rect.y as u16,
                rect.width as u16,
                rect.height as u16,
            ],
            offset: [bounds.x as u16, bounds.y as u16],
            size,
        }
    }

    /// Marks how full the atlas is now, so everything added later can be
    /// freed with [`Self::release_atlas_to`] (for example a level's graphics).
    pub fn atlas_mark(&self) -> AtlasMark {
        AtlasMark(self.packer.clone())
    }

    /// Forgets every image added after `mark` was taken, so their space is
    /// reused. Their handles must not be drawn anymore.
    pub fn release_atlas_to(&mut self, mark: &AtlasMark) {
        self.packer = mark.0.clone();
    }

    /// How much of the atlas is used (0.0–1.0).
    pub fn atlas_fill(&self) -> f32 {
        self.packer.fill_ratio()
    }

    /// Call once at the start of every frame, before any [`Self::draw`].
    pub fn begin_frame(&mut self) {
        self.instance_cursor = 0;
        self.pass_cursor = 0;
    }

    /// Records a render pass that draws `batch` into `target`, seen through
    /// `view`. With `clear`, the target is first filled with that color.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: RenderTarget<'_>,
        view: View,
        batch: &SpriteBatch,
        clear: Option<wgpu::Color>,
    ) {
        assert!(
            self.pass_cursor < MAX_PASSES_PER_FRAME,
            "more than {MAX_PASSES_PER_FRAME} sprite passes in one frame (missing begin_frame?)"
        );
        // Each pass gets its own 256-byte uniform slot: all uploads happen
        // before any pass runs, so a shared slot would hold only the last
        // pass's values.
        let globals = Globals {
            target_size: [target.size.0 as f32, target.size.1 as f32],
            view_offset: view.offset,
            view_scale: view.scale,
            recolor: u32::from(view.recolor),
            smooth: u32::from(view.smooth),
            _pad: 0.0,
            sky: view.sky.map_or([0.0; 4], |[r, g, b]| [r, g, b, 1.0]),
            tall: view.tall,
        };
        let uniform_offset = self.pass_cursor * UNIFORM_STRIDE;
        gpu.queue
            .write_buffer(&self.globals, uniform_offset, bytemuck::bytes_of(&globals));
        self.pass_cursor += 1;

        // Same idea for the instances: each pass gets its own range.
        let count = batch.len() as u64;
        if self.instance_cursor + count > self.instance_capacity {
            // Grow. Passes recorded earlier keep using the old buffer.
            self.instance_capacity = (self.instance_capacity * 2).max(count.next_power_of_two());
            self.instances = create_instance_buffer(gpu, self.instance_capacity);
            self.instance_cursor = 0;
        }
        let stride = std::mem::size_of::<Instance>() as u64;
        let first = self.instance_cursor * stride;
        if count > 0 {
            gpu.queue.write_buffer(
                &self.instances,
                first,
                bytemuck::cast_slice(batch.instances()),
            );
        }
        self.instance_cursor += count;

        self.pipelines.entry(target.format).or_insert_with(|| {
            create_pipeline(gpu, &self.shader, &self.pipeline_layout, target.format)
        });
        let pipeline = &self.pipelines[&target.format];

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sprite pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: clear.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if count == 0 {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.globals_bind_group, &[uniform_offset as u32]);
        pass.set_bind_group(1, &self.textures_bind_group, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(first..first + count * stride));
        pass.draw(0..4, 0..count as u32);
    }
}

/// The handle of an image with nothing visible: it draws nothing.
fn empty_handle(image: &IndexedImage) -> SpriteHandle {
    SpriteHandle {
        size: [image.width as u16, image.height as u16],
        ..Default::default()
    }
}

fn opaque_bounds(image: &IndexedImage) -> Option<AtlasRect> {
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..image.height {
        for x in 0..image.width {
            if image.get(x, y).is_some() {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    (min_x != u32::MAX).then(|| AtlasRect {
        x: min_x,
        y: min_y,
        width: max_x - min_x + 1,
        height: max_y - min_y + 1,
    })
}

/// The RGBA format to use for color textures: sRGB if the window is sRGB, so
/// the GPU's automatic conversions cancel out and colors stay exact.
pub(crate) fn color_format(srgb: bool) -> wgpu::TextureFormat {
    if srgb {
        wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    }
}

fn create_pipeline(
    gpu: &Gpu,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    gpu.device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sprite pipeline"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4,
                        1 => Uint16x4,
                        2 => Unorm8x4,
                        3 => Uint32x2,
                        4 => Uint32,
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    // Alpha blending, for see-through overlay panels.
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
}

fn create_instance_buffer(gpu: &Gpu, capacity: u64) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sprite instances"),
        size: capacity * std::mem::size_of::<Instance>() as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn create_texture(
    gpu: &Gpu,
    label: &str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// A texture binding readable by the fragment shader with `textureLoad`.
fn texture_entry(binding: u32, sample_type: wgpu::TextureSampleType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

/// Copies `data` into the `size` region of `texture` starting at `origin`.
fn write_region(
    gpu: &Gpu,
    texture: &wgpu::Texture,
    origin: [u32; 2],
    size: [u32; 2],
    bytes_per_texel: u32,
    data: &[u8],
) {
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: origin[0],
                y: origin[1],
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size[0] * bytes_per_texel),
            rows_per_image: Some(size[1]),
        },
        wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: u32, height: u32, opaque: &[(u32, u32)]) -> IndexedImage {
        let mut pixels = vec![None; (width * height) as usize];
        for &(x, y) in opaque {
            pixels[(y * width + x) as usize] = Some(7);
        }
        IndexedImage {
            width,
            height,
            pixels,
        }
    }

    #[test]
    fn bounds_trim_transparent_borders() {
        let img = image(10, 8, &[(3, 2), (6, 5)]);
        let b = opaque_bounds(&img).unwrap();
        assert_eq!((b.x, b.y, b.width, b.height), (3, 2, 4, 4));
        assert_eq!(opaque_bounds(&image(4, 4, &[])), None);
    }

    #[test]
    fn parts_of_a_sprite_stay_where_they_are() {
        // Stored rows 2..6 of an 8-row image.
        let handle = SpriteHandle {
            atlas: [100, 200, 4, 4],
            offset: [3, 2],
            size: [10, 8],
        };
        let mut batch = SpriteBatch::new();
        let mut part = |columns, rows| {
            batch.sprite_part(handle, [50.0, 60.0], columns, rows, Shade::PLAIN);
        };
        part(0..10, 0..4);
        part(4..6, 5..8);
        part(0..10, 0..2); // transparent: skipped
        let i = batch.instances();
        assert_eq!(i.len(), 2);
        assert_eq!(
            (i[0].dest, i[0].src),
            ([53.0, 62.0, 4.0, 2.0], [100, 200, 4, 2])
        );
        assert_eq!(
            (i[1].dest, i[1].src),
            ([54.0, 65.0, 2.0, 1.0], [101, 203, 2, 1])
        );
    }

    #[test]
    fn gliding_sprites_are_cut_at_the_rows() {
        let handle = SpriteHandle {
            atlas: [100, 200, 4, 4],
            offset: [3, 2],
            size: [10, 8],
        };
        let mut batch = SpriteBatch::new();
        // Its stored rows lie at 60.4 + 2 .. 60.4 + 6.
        let mut glide = |rows| batch.gliding(handle, [50.0, 60.4], rows, Shade::PLAIN);
        glide((0.0, 100.0));
        glide((63.9, 65.4));
        glide((66.5, 100.0)); // above the rows: skipped
        let i = batch.instances();
        assert_eq!(i.len(), 2);
        assert_eq!((i[0].src, i[0].color), (handle.atlas, [0, 0, 0, 255]));
        assert_eq!(i[1].src, [100, 201, 4, 2]);
        assert!((i[1].dest[1] - 63.4).abs() < 0.001);
        assert!((127..=128).contains(&i[1].color[0]), "half a row hidden");
    }

    /// Draws a white 1×3 sprite at height `y`, `scale` times as big, into an
    /// image in memory. Returns the brightness of its 16 rows.
    fn glided(gpu: &Gpu, y: f32, scale: f32, rows: (f32, f32)) -> Vec<u8> {
        let mut sprites = SpriteRenderer::new(gpu);
        let picture = IndexedImage {
            width: 1,
            height: 3,
            pixels: vec![Some(255); 3],
        };
        let sprite = sprites.add_image(gpu, &picture).unwrap();
        let mut batch = SpriteBatch::new();
        batch.gliding(sprite, [0.0, y], rows, Shade::PLAIN);
        let view = View {
            scale,
            ..View::IDENTITY
        };
        let bytes = drawn(gpu, &mut sprites, &batch, view);
        bytes.chunks(256).map(|row| row[0]).collect()
    }

    /// Draws `batch` into a black image in memory, 64×16 pixels, and gives
    /// its bytes, row by row (RGBA).
    fn drawn(gpu: &Gpu, sprites: &mut SpriteRenderer, batch: &SpriteBatch, view: View) -> Vec<u8> {
        // Rows of a copied texture must be 256 bytes long: 64 pixels.
        let size = wgpu::Extent3d {
            width: 64,
            height: 16,
            depth_or_array_layers: 1,
        };
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let image = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 256 * 16,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let target = RenderTarget {
            view: &image.create_view(&Default::default()),
            format,
            size: (64, 16),
        };
        let black = Some(wgpu::Color::BLACK);
        sprites.draw(gpu, &mut encoder, target, view, batch, black);
        encoder.copy_texture_to_buffer(
            image.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(256),
                    rows_per_image: None,
                },
            },
            size,
        );
        gpu.queue.submit([encoder.finish()]);
        buffer.map_async(wgpu::MapMode::Read, .., |result| result.unwrap());
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        let bytes = buffer.get_mapped_range(..).unwrap();
        bytes.to_vec()
    }

    #[test]
    fn the_shader_is_valid() {
        use wgpu::naga::valid::{Capabilities, Validator};
        let source = include_str!("sprites.wgsl");
        let module = wgpu::naga::front::wgsl::parse_str(source)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
        let mut validator = Validator::new(Default::default(), Capabilities::all());
        if let Err(e) = validator.validate(&module) {
            panic!("{}", e.emit_to_string(source));
        }
    }

    #[test]
    fn smooth_pictures_turn_steps_into_slopes() {
        let Ok(gpu) = Gpu::without_window() else {
            return; // no graphics card here
        };
        let mut sprites = SpriteRenderer::new(&gpu);
        // A step:  . . . .
        //          . X . .
        //          . X X .
        //          . . . .
        let x = Some(255);
        let picture = IndexedImage {
            width: 4,
            height: 4,
            #[rustfmt::skip]
            pixels: vec![
                None, None, None, None,
                None, x, None, None,
                None, x, x, None,
                None, None, None, None,
            ],
        };
        let sprite = sprites.add_image(&gpu, &picture).unwrap();
        // Four pixels to a texel; the step's empty texel is pixels 8–11
        // across, 4–7 down.
        let mut bright = |smooth: bool, pieces: bool| {
            let mut batch = SpriteBatch::new();
            batch.set_pieces(pieces);
            batch.sprite(sprite, [0.0, 0.0], Shade::PLAIN);
            let view = View {
                scale: 4.0,
                smooth,
                ..View::IDENTITY
            };
            let bytes = drawn(&gpu, &mut sprites, &batch, view);
            move |x: usize, y: usize| bytes[y * 256 + x * 4]
        };
        let sharp = bright(false, false);
        assert_eq!((sharp(8, 7), sharp(5, 5), sharp(11, 4)), (0, 255, 0));
        let smooth = bright(true, false);
        assert_eq!(smooth(8, 7), 255, "the step's corner is filled");
        assert_eq!((smooth(11, 4), smooth(5, 5)), (0, 255), "the rest stays");
        assert!((60..200).contains(&smooth(8, 6)), "soft on the line");
        let piece = bright(true, true);
        assert_eq!(
            (piece(8, 7), piece(8, 6), piece(9, 5)),
            (255, 255, 0),
            "sharp"
        );
    }

    #[test]
    fn gliding_sprites_move_evenly() {
        let Ok(gpu) = Gpu::without_window() else {
            return; // no graphics card here
        };
        let all = (0.0, 100.0);
        // On whole pixels it looks like any other sprite.
        let still = glided(&gpu, 2.0, 1.0, all);
        assert_eq!(still[..6], [0, 0, 255, 255, 255, 0]);
        // Wherever it is, it's as bright, and its middle moves as it does.
        for step in 0..20 {
            let y = 1.0 + step as f32 * 0.07;
            let rows = glided(&gpu, y, 2.25, all);
            let total: f32 = rows.iter().map(|&b| f32::from(b) / 255.0).sum();
            let middle = rows.iter().enumerate();
            let middle: f32 = middle
                .map(|(i, &b)| (i as f32 + 0.5) * f32::from(b) / 255.0)
                .sum::<f32>()
                / total;
            assert!((total - 3.0 * 2.25).abs() < 0.03, "{y}: {rows:?}");
            assert!((middle - (y + 1.5) * 2.25).abs() < 0.03, "{y}: {rows:?}");
        }
        // Nothing shows outside the rows, not even half a pixel too much.
        let cut = glided(&gpu, 1.0, 2.0, (1.5, 3.25));
        assert_eq!((cut[2], cut[7]), (0, 0), "{cut:?}");
        assert!(cut[3] >= 254 && cut[5] >= 254, "{cut:?}");
        assert!((126..=129).contains(&cut[6]), "{cut:?}");
    }

    #[test]
    fn trimmed_sprites_are_drawn_where_the_full_image_would_be() {
        let handle = SpriteHandle {
            atlas: [100, 200, 4, 4],
            offset: [3, 2],
            size: [10, 8],
        };
        let mut batch = SpriteBatch::new();
        batch.rect([0.0, 0.0], [1.0, 1.0], [1, 2, 3, 200]);
        batch.rect([5.0, 5.0], [1.0, 1.0], [1, 2, 3, 200]);
        batch.move_since(1, [10.0, -1.0]);
        batch.fade_since(1, 0.5);
        let i = batch.instances();
        assert_eq!((i[0].dest[0], i[0].color[3]), (0.0, 200));
        assert_eq!(
            (i[1].dest[..2].to_vec(), i[1].color[3]),
            (vec![15.0, 4.0], 100)
        );
        let mut batch = SpriteBatch::new();
        batch.sprite(handle, [50.0, 60.0], Shade::lit(3).recolored(2));
        batch.mask(handle, [0.0, 0.0], 2.0, [255, 0, 0, 255]);
        batch.rect([1.0, 2.0], [3.0, 4.0], [9, 9, 9, 9]);
        batch.sprite(SpriteHandle::default(), [0.0, 0.0], Shade::PLAIN); // empty: skipped
        let i = batch.instances();
        assert_eq!(i.len(), 3);
        assert_eq!(i[0].dest, [53.0, 62.0, 4.0, 4.0]);
        assert_eq!(i[0].params, [MODE_SPRITE, 2 | 3 << 8]);
        assert_eq!(i[1].dest, [6.0, 4.0, 8.0, 8.0], "offset and size scale too");
        assert_eq!(i[2].params[0], MODE_SOLID);
        let mut batch = SpriteBatch::new();
        for strength in [0.0, 0.5, 7.0] {
            batch.fading(handle, [0.0, 0.0], strength, Shade::PLAIN);
        }
        let alphas: Vec<u8> = batch.instances().iter().map(|i| i.color[3]).collect();
        assert_eq!(alphas, [0, 128, 255]);
        // The struct layout the shader expects: 40 bytes per instance.
        assert_eq!(std::mem::size_of::<Instance>(), 40);
    }

    #[test]
    fn lines_cover_their_ends_and_know_their_slope() {
        let mut batch = SpriteBatch::new();
        batch.line([10.0, 20.0], [42.0, 4.0], 2.0, [1, 2, 3, 4]);
        batch.line([0.0, 0.0], [32.0, 16.0], 1.0, [1, 2, 3, 4]);
        let i = batch.instances();
        assert_eq!(i[0].dest, [9.0, 3.0, 34.0, 18.0]);
        assert_eq!(i[0].params, [MODE_LINE, 1 | 32 << 1], "rising, 2 units");
        assert_eq!(i[1].params, [MODE_LINE, 16 << 1], "falling, 1 unit");
    }

    #[test]
    fn shades_pack_for_the_shader() {
        assert_eq!(Shade::PLAIN.packed(), 0);
        assert_eq!(Shade::lit(15).packed(), 15 << 8);
        assert_eq!(Shade::lit(40).packed(), 15 << 8, "clamped to black");
        assert_eq!(
            Shade::lit(2).see_through().recolored(5).packed(),
            5 | 2 << 8 | 1 << 16
        );
        let wall = Shade::from_field(Lit::Corner(3, 111)).see_through();
        assert_eq!(wall.packed(), 1 << 16 | 3 << 17 | 111 << 24);
        // Between the levels.
        assert_eq!(Shade::in_light(1.0, [255; 3]), Shade::PLAIN);
        assert_eq!(Shade::in_light(0.0, [255; 3]), Shade::lit(15));
        let half = Shade::in_light(0.5, [255, 200, 100]);
        assert_eq!((half.light, half.light_part), (7, 8));
        assert_eq!(half.packed(), 7 << 8 | 8 << 17);
    }
}
