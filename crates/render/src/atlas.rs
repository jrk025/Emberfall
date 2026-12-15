//! Packs many small images into one big texture (an *atlas*), so a whole
//! frame of sprites can be drawn with one texture. This only decides where
//! each image goes.
//!
//! It uses "shelf" packing: images go left to right on rows (shelves). An
//! image goes on the lowest shelf that is tall enough and has room; the last
//! shelf may still grow taller. If none fits, a new shelf starts below.

/// A rectangle inside the atlas, in texels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasRect {
    /// Left edge.
    pub x: u32,
    /// Top edge.
    pub y: u32,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
}

/// Decides where images go inside a fixed-size atlas.
#[derive(Debug, Clone)]
pub struct ShelfPacker {
    width: u32,
    height: u32,
    /// Empty texels between neighbours, so nearest-neighbor lookups at an
    /// image's edge can never read its neighbour.
    padding: u32,
    /// The rows so far, top to bottom.
    shelves: Vec<Shelf>,
}

/// A row of images.
#[derive(Debug, Clone, Copy)]
struct Shelf {
    /// Its top edge.
    y: u32,
    /// Its height (padding included).
    height: u32,
    /// How much of its width is used.
    used: u32,
}

impl ShelfPacker {
    /// An empty `size` × `size` atlas.
    pub fn new(size: u32) -> ShelfPacker {
        ShelfPacker::with_size(size, size)
    }

    /// An empty `width` × `height` atlas.
    pub fn with_size(width: u32, height: u32) -> ShelfPacker {
        ShelfPacker {
            width,
            height,
            padding: 1,
            shelves: Vec::new(),
        }
    }

    /// Where the free space below the shelves begins.
    fn bottom(&self) -> u32 {
        self.shelves.last().map_or(0, |s| s.y + s.height)
    }

    /// Finds room for a `width` × `height` image. Returns `None` when the
    /// atlas is full.
    pub fn allocate(&mut self, width: u32, height: u32) -> Option<AtlasRect> {
        let padded_w = width + self.padding;
        let padded_h = height + self.padding;
        if padded_w > self.width || padded_h > self.height {
            return None;
        }
        let last = self.shelves.len().checked_sub(1);
        let wide_enough = |s: &Shelf| s.used + padded_w <= self.width;
        // The snuggest shelf already high enough.
        let snug = self
            .shelves
            .iter()
            .enumerate()
            .filter(|(_, s)| s.height >= padded_h && wide_enough(s))
            .min_by_key(|(_, s)| s.height)
            .map(|(i, _)| i);
        // Else the last shelf, made taller, if that wastes less than a new
        // shelf would leave unused beside it.
        let grown = last.filter(|&i| {
            let shelf = self.shelves[i];
            wide_enough(&shelf) && shelf.y + padded_h <= self.height && shelf.used * 2 < self.width
        });
        let index = match snug.or(grown) {
            Some(i) => i,
            None => {
                let y = self.bottom();
                if y + padded_h > self.height {
                    return None;
                }
                self.shelves.push(Shelf {
                    y,
                    height: padded_h,
                    used: 0,
                });
                self.shelves.len() - 1
            }
        };
        let shelf = &mut self.shelves[index];
        shelf.height = shelf.height.max(padded_h);
        let rect = AtlasRect {
            x: shelf.used,
            y: shelf.y,
            width,
            height,
        };
        shelf.used += padded_w;
        Some(rect)
    }

    /// Fraction of the atlas height already used (0.0–1.0).
    pub fn fill_ratio(&self) -> f32 {
        self.bottom() as f32 / self.height as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlaps(a: AtlasRect, b: AtlasRect) -> bool {
        a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
    }

    #[test]
    fn rectangles_never_overlap_and_stay_inside() {
        let mut packer = ShelfPacker::new(256);
        let mut placed = Vec::new();
        let mut seed = 1u32;
        while let Some(rect) = {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            packer.allocate(5 + (seed >> 16) % 40, 5 + (seed >> 8) % 30)
        } {
            assert!(rect.x + rect.width <= 256 && rect.y + rect.height <= 256);
            for &other in &placed {
                assert!(!overlaps(rect, other), "{rect:?} overlaps {other:?}");
            }
            placed.push(rect);
        }
        assert!(placed.len() > 20, "only {} fit", placed.len());
    }

    #[test]
    fn a_saved_packer_gives_the_space_back() {
        let mut packer = ShelfPacker::new(64);
        packer.allocate(10, 10).unwrap();
        let saved = packer.clone();
        let first = packer.allocate(20, 20).unwrap();
        packer.allocate(30, 30).unwrap();
        packer = saved;
        assert_eq!(packer.allocate(20, 20), Some(first));
    }

    #[test]
    fn small_images_fill_the_room_beside_a_tall_one() {
        let mut packer = ShelfPacker::new(256);
        let tall = packer.allocate(100, 200).unwrap();
        // One as wide as the atlas starts a row below.
        let wide = packer.allocate(250, 20).unwrap();
        assert_eq!(wide.y, 201);
        // Small ones go beside the tall one, not below the wide one.
        let small = packer.allocate(20, 20).unwrap();
        assert_eq!((small.x, small.y), (tall.width + 1, 0));
        assert!(packer.fill_ratio() < 0.9);
    }

    #[test]
    fn a_tall_atlas_has_room_below() {
        let mut packer = ShelfPacker::with_size(64, 128);
        assert_eq!(packer.allocate(64, 1), None, "too wide");
        assert!(packer.allocate(63, 100).is_some());
        assert_eq!(packer.allocate(1, 1).map(|r| r.y), Some(101));
        assert!(packer.fill_ratio() < 0.81);
    }

    #[test]
    fn too_big_and_full() {
        let mut packer = ShelfPacker::new(64);
        assert_eq!(packer.allocate(64, 10), None, "no room for padding");
        assert!(packer.allocate(63, 31).is_some());
        assert!(packer.allocate(63, 31).is_some());
        assert_eq!(packer.allocate(1, 1), None, "atlas is full");
    }
}
