//! A decoded palette-index image.

/// An image of palette indices. `None` is a transparent pixel.
///
/// Rows are stored top to bottom, each left to right, so the pixel at
/// `(x, y)` is `pixels[y * width + x]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height` pixels, top row first.
    pub pixels: Vec<Option<u8>>,
}

impl IndexedImage {
    /// The pixel at `(x, y)`, or `None` if it's transparent or outside the image.
    pub fn get(&self, x: u32, y: u32) -> Option<u8> {
        if x >= self.width || y >= self.height {
            return None;
        }
        self.pixels[(y * self.width + x) as usize]
    }
}
