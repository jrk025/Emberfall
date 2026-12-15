//! # d1-formats
//!
//! Decoders for Diablo's file formats: palettes (PAL), sprites (CEL, CL2),
//! color translations (TRN), menu images (PCX), level tiles (TIL, MIN, SOL),
//! level layouts (DUN), automap tiles (AMP), sounds (WAV), movies (SMK), texts
//! in the original program files, and heroes in its saved games.
//!
//! Decoders only turn bytes into Rust data; they never touch files or the
//! GPU, so they are easy to test. The formats are described in
//! `docs/mechanics/sprites.md`, `cutscenes.md` and `dialogue.md`.

mod amp;
mod dun;
mod error;
mod image;
mod level_cel;
mod level_data;
mod movie;
mod original_save;
mod palette;
mod pcx;
mod program;
mod sprite;
mod wav;

pub use amp::{MapFlags, MapShape, MapTile, parse_amp};
pub use dun::{Dun, DunLayer};
pub use error::{FormatError, Result};
pub use image::IndexedImage;
pub use level_cel::{LevelCel, TILE_SIZE, TileType, decode_tile};
pub use level_data::{CelRef, MegaTiles, PillarFlags, Pillars, parse_sol};
pub use movie::Movie;
pub use original_save::{
    OriginalGame, OriginalHero, OriginalItem, OriginalQuest, OriginalSave, OriginalThing, Ours,
    fingerprint,
};
pub use palette::{Palette, Translation};
pub use pcx::Pcx;
pub use program::{copyright, credits, spoken_texts};
pub use sprite::{SpriteKind, SpriteSheet};
pub use wav::Wav;
