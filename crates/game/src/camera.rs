//! The camera: which world position is shown at the center of the screen.
//!
//! It moves in logic ticks and is interpolated between its last two
//! positions, so scrolling is smooth and matches the monsters.

use d1_core::math::Vec2;

/// Camera speed in world pixels per tick (= 320 pixels per second).
pub const CAMERA_SPEED: f32 = 16.0;

/// A camera with its previous and current tick position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    previous: Vec2,
    position: Vec2,
}

impl Camera {
    /// A camera looking at `position`.
    pub fn new(position: Vec2) -> Camera {
        Camera {
            previous: position,
            position,
        }
    }

    /// Advances one tick, moving by `direction` (each axis -1..1) × speed.
    pub fn tick(&mut self, direction: (f32, f32)) {
        self.previous = self.position;
        self.position += Vec2::new(direction.0, direction.1) * CAMERA_SPEED;
    }

    /// Where to draw from, `alpha` (0–1) of the way through the current tick.
    pub fn interpolated(&self, alpha: f32) -> Vec2 {
        self.previous.lerp(self.position, alpha)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_per_tick_and_interpolates() {
        let mut camera = Camera::new(Vec2::new(100.0, 100.0));
        camera.tick((1.0, -1.0));
        assert_eq!(camera.interpolated(1.0), Vec2::new(116.0, 84.0));
        assert_eq!(camera.interpolated(0.5), Vec2::new(108.0, 92.0));
    }
}
