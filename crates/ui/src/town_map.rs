//! The Cathedral Map that the Defiler drops: Hellfire's town picture
//! (`items\map\mapztown.cel`), shown above the panel. Right-clicking the map
//! item opens it; any click or key closes it.

use d1_assets::Assets;
use d1_render::{Gpu, Shade, SpriteBatch, SpriteHandle, SpriteRenderer};

/// The picture's file, in `hellfire.mpq`.
const FILE: &str = "items\\map\\mapztown.cel";
/// It is as wide as the classic screen (and 352 high, down to the panel).
const WIDTH: u32 = 640;

/// The picture of the map.
pub struct TownMapArt(SpriteHandle);

impl TownMapArt {
    /// Loads the picture; only Hellfire has it.
    pub fn load(
        assets: &mut Assets,
        sprites: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<TownMapArt, String> {
        let animation = assets
            .animation(FILE, Some(WIDTH))
            .map_err(|e| e.to_string())?;
        let image = animation.groups[0]
            .first()
            .ok_or_else(|| format!("{FILE} has no picture"))?;
        let handle = sprites.add_image(gpu, image).map_err(|e| e.to_string())?;
        Ok(TownMapArt(handle))
    }

    /// Draws the map over the classic view, whose top left corner is
    /// `corner`.
    pub fn draw(&self, batch: &mut SpriteBatch, corner: [f32; 2]) {
        batch.sprite(self.0, corner, Shade::PLAIN);
    }
}
