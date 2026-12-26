//! Screen layout math for the display modes (ENGINE.md section 4b): how big
//! the world is drawn and where it goes on screen. No GPU needed.

/// The resolution of the original game.
pub const CLASSIC_SIZE: (u32, u32) = (640, 480);

/// How the game world is shown on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum DisplayMode {
    /// Fill the whole screen at its native resolution; wider or taller
    /// screens show more of the world.
    #[default]
    Widescreen,
    /// The original 640×480 picture, scaled up with black bars.
    Classic,
}

/// A rectangle on screen, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenRect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

/// The automatic world zoom for widescreen mode: the largest whole number
/// that still shows at least the original 480 rows of the world.
/// 1080p → 2× (960×540 visible), 1440p → 3×, 4K → 4×.
pub fn auto_world_zoom(screen_height: u32) -> u32 {
    (screen_height / CLASSIC_SIZE.1).max(1)
}

/// How much of the world (in world pixels) is visible in widescreen mode.
pub fn widescreen_view_size(screen: (u32, u32), zoom: u32) -> (f32, f32) {
    let zoom = zoom.max(1) as f32;
    (screen.0 as f32 / zoom, screen.1 as f32 / zoom)
}

/// Where the 640×480 picture goes on a `screen`-sized window in classic mode.
pub fn classic_rect(screen: (u32, u32)) -> ScreenRect {
    let (cw, ch) = (CLASSIC_SIZE.0 as f32, CLASSIC_SIZE.1 as f32);
    let (sw, sh) = (screen.0 as f32, screen.1 as f32);
    let scale = (sw / cw).min(sh / ch);
    // Rounded, or a height of 1009.0001 pixels would begin above the window.
    let (width, height) = ((cw * scale).round(), (ch * scale).round());
    ScreenRect {
        x: ((sw - width) / 2.0).floor(),
        y: ((sh - height) / 2.0).floor(),
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_zoom_for_common_resolutions() {
        assert_eq!(auto_world_zoom(480), 1);
        assert_eq!(auto_world_zoom(720), 1);
        assert_eq!(auto_world_zoom(1080), 2);
        assert_eq!(auto_world_zoom(1200), 2);
        assert_eq!(auto_world_zoom(1440), 3);
        assert_eq!(auto_world_zoom(2160), 4);
        assert_eq!(auto_world_zoom(300), 1, "tiny windows still show the world");
        // Full HD shows more world than the original in both directions.
        assert_eq!(widescreen_view_size((1920, 1080), 2), (960.0, 540.0));
        // Ultrawide shows much more to the sides.
        assert_eq!(widescreen_view_size((3440, 1440), 3).1, 480.0);
    }

    #[test]
    fn the_classic_view_fills_the_height() {
        let r = classic_rect((1920, 1080));
        assert_eq!((r.width, r.height), (1440.0, 1080.0));
        assert_eq!((r.x, r.y), (240.0, 0.0));
        // 16:10 and ultrawide keep 4:3 with side bars.
        let r = classic_rect((1920, 1200));
        assert_eq!((r.width, r.height), (1600.0, 1200.0));
        let r = classic_rect((3440, 1440));
        assert_eq!((r.width, r.height, r.x), (1920.0, 1440.0, 760.0));
        // A maximized window: nothing is lost to rounding.
        assert_eq!(classic_rect((1920, 1009)).y, 0.0);
    }
}
