//! # d1-render
//!
//! Draws the game world and the UI with wgpu (see D6 and D12 in ENGINE.md).
//! Images stay as 8-bit palette indices; a shader turns them into colors.
//! Window handling lives in the game, not here.
//!
//! Main pieces:
//! * [`Gpu`]: the device and the window surface.
//! * [`SpriteRenderer`] + [`SpriteBatch`]: batched sprites, rectangles, text.
//! * [`OffscreenTarget`] + [`Blitter`]: the 640×480 picture of classic mode.
//! * [`Glow`]: the glow around bright things.
//! * [`layout`]: where things go on screen in each display mode.

mod atlas;
mod blit;
pub mod font;
mod glow;
mod gpu;
mod indexed;
pub mod layout;
pub mod plain_font;
mod sprites;
mod stain;

pub use atlas::{AtlasRect, ShelfPacker};
pub use blit::{Blitter, OffscreenTarget};
pub use font::DebugFont;
pub use glow::{Glow, Look};
pub use gpu::{Frame, Gpu, GpuError};
pub use indexed::{GpuImage, IndexedImageRenderer};
pub use plain_font::PlainFont;
pub use sprites::{
    ATLAS_SIZE, AtlasFull, AtlasMark, FIELD_SIZE, Instance, LIGHT_LEVELS, Lit, RECOLORS,
    RenderTarget, Shade, SpriteBatch, SpriteHandle, SpriteRenderer, View,
};
pub use stain::{STAIN_SHAPES, STAIN_SIZE, Stain, StainKind, StainPlane};
pub use wgpu;
