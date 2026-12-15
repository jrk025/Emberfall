//! The debug overlay: FPS, frame times, entity counts and current settings,
//! drawn in the top-left corner with the built-in pixel font.

use std::time::Duration;

use d1_render::SpriteBatch;
use d1_render::font::LINE_HEIGHT;
use d1_render::layout::{ClassicScaling, DisplayMode};

use d1_render::DebugFont;

use crate::settings::{DisplaySettings, WindowMode};
use crate::stats::{FrameStats, HISTORY};

/// Everything the overlay shows.
pub struct OverlayInfo<'a> {
    /// Frame timings.
    pub stats: &'a FrameStats,
    /// Current display settings.
    pub settings: &'a DisplaySettings,
    /// Window size in pixels.
    pub screen: (u32, u32),
    /// The world zoom in use.
    pub world_zoom: u32,
    /// The UI scale in use.
    pub ui_scale: f32,
    /// Logic ticks since the start.
    pub ticks: u64,
    /// Number of entities in the world.
    pub entities: usize,
    /// Number of sprites drawn this frame.
    pub sprites_drawn: usize,
    /// Fraction of the sprite atlas in use.
    pub atlas_fill: f32,
    /// Name of the graphics card.
    pub adapter: &'a str,
    /// Where the player is: area name and square.
    pub location: String,
}

/// Height of the frame-time graph in UI pixels.
const GRAPH_HEIGHT: f32 = 50.0;
/// Frame time shown at the top of the graph, in milliseconds.
const GRAPH_MAX_MS: f32 = 33.3;

const WHITE: [u8; 4] = [235, 235, 235, 255];
const GRAY: [u8; 4] = [150, 150, 150, 255];
const GREEN: [u8; 4] = [90, 200, 90, 255];
const YELLOW: [u8; 4] = [230, 200, 60, 255];
const RED: [u8; 4] = [230, 70, 60, 255];

/// The text lines of the overlay (separate from drawing, so it's testable).
pub fn lines(info: &OverlayInfo<'_>) -> Vec<String> {
    let s = info.settings;
    let frame_ms = if info.stats.fps() > 0.0 {
        1000.0 / info.stats.fps()
    } else {
        0.0
    };
    let mode = match s.display_mode {
        DisplayMode::Widescreen => format!("WIDESCREEN ZOOM {}X", info.world_zoom),
        DisplayMode::Classic => match s.classic_scaling {
            ClassicScaling::Integer => "CLASSIC 4:3 INTEGER".to_string(),
            ClassicScaling::Smooth => "CLASSIC 4:3 SMOOTH".to_string(),
        },
    };
    let window = match s.window_mode {
        WindowMode::Windowed => "WINDOWED",
        WindowMode::Borderless => "BORDERLESS FULLSCREEN",
        WindowMode::Exclusive => "EXCLUSIVE FULLSCREEN",
    };
    let worst = info.stats.worst_parts();
    let ms = |time: Duration| time.as_secs_f32() * 1000.0;
    let cap = s.fps_cap.map_or("OFF".to_string(), |c| c.to_string());
    vec![
        format!(
            "FPS {:.0}  FRAME {frame_ms:.1} MS  WORST {:.1} MS",
            info.stats.fps(),
            ms(info.stats.worst())
        ),
        format!(
            "LONGEST: LOGIC {:.1} MS  LISTS {:.1} MS  GPU AND WAITING {:.1} MS",
            ms(worst.logic),
            ms(worst.lists),
            ms(worst.gpu)
        ),
        format!(
            "TICKS {} (20/S)  ENTITIES {}  SPRITES {}",
            info.ticks, info.entities, info.sprites_drawn
        ),
        info.location.to_uppercase(),
        format!(
            "{}X{} {mode}  UI {}X",
            info.screen.0, info.screen.1, info.ui_scale
        ),
        format!(
            "{window}  VSYNC {}  FPS CAP {cap}",
            if s.vsync { "ON" } else { "OFF" }
        ),
        format!(
            "ATLAS {:.0}%  GPU {}",
            info.atlas_fill * 100.0,
            info.adapter
        ),
    ]
}

/// Key help shown under the graph.
const HELP: [&str; 5] = [
    "CLICK WALK/ATTACK/TALK  SHIFT+CLICK ATTACK IN PLACE  C CHARACTER  TAB MAP",
    "I INVENTORY  B SPELL BOOK  S SPELL LIST  F1-F8 SPELL KEYS  Q QUEST LOG  1-8 BELT",
    "ARROWS CAMERA  HOME FREE CAMERA  +/- DEMO WALKERS  F FPS  ESC MENU  P PAUSE",
    "HOLD ALT ITEM NAMES  ENTER CHAT  ALT+ENTER FULLSCREEN  V WIDE OR 4:3",
    "PAGE DOWN/UP JUMP ONE LEVEL DOWN/UP (DEBUG)",
];

/// Adds the overlay to `batch`, in UI pixels (the caller scales by the UI
/// scale when drawing).
pub fn build(batch: &mut SpriteBatch, font: &DebugFont, info: &OverlayInfo<'_>) {
    let text = lines(info);
    let line_height = LINE_HEIGHT as f32;
    let margin = 4.0;
    // The panel is as wide as the widest line, or the graph plus its labels.
    let widest = text
        .iter()
        .map(String::as_str)
        .chain(HELP)
        .map(|line| d1_render::font::text_width(line) as f32)
        .fold(HISTORY as f32 + 14.0, f32::max);
    let height = (text.len() + HELP.len()) as f32 * line_height + GRAPH_HEIGHT + 3.0 * margin;

    // See-through background panel.
    batch.rect(
        [0.0, 0.0],
        [widest + 2.0 * margin, height + margin],
        [0, 0, 0, 170],
    );

    let mut y = margin;
    for line in &text {
        font.draw(batch, line, [margin, y], 1.0, WHITE);
        y += line_height;
    }

    // Frame-time graph: one bar per frame, newest on the right.
    y += margin;
    let graph_top = y;
    let scale = GRAPH_HEIGHT / GRAPH_MAX_MS;
    batch.rect(
        [margin, graph_top],
        [HISTORY as f32, GRAPH_HEIGHT],
        [40, 40, 40, 200],
    );
    let count = info.stats.times().count();
    for (i, time) in info.stats.times().enumerate() {
        let ms = time.as_secs_f32() * 1000.0;
        let bar = (ms * scale).min(GRAPH_HEIGHT);
        let color = if ms <= 18.0 {
            GREEN
        } else if ms <= 34.0 {
            YELLOW
        } else {
            RED
        };
        let x = margin + (HISTORY - count + i) as f32;
        batch.rect([x, graph_top + GRAPH_HEIGHT - bar], [1.0, bar], color);
    }
    // Guide lines at 60 FPS (16.7 ms) and 120 FPS (8.3 ms).
    for (ms, label) in [(16.7, "60"), (8.3, "120")] {
        let line_y = graph_top + GRAPH_HEIGHT - ms * scale;
        batch.rect([margin, line_y], [HISTORY as f32, 1.0], [255, 255, 255, 90]);
        font.draw(
            batch,
            label,
            [margin + HISTORY as f32 + 2.0, line_y - 2.0],
            1.0,
            GRAY,
        );
    }

    y = graph_top + GRAPH_HEIGHT + margin;
    for line in HELP {
        font.draw(batch, line, [margin, y], 1.0, GRAY);
        y += line_height;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::{FrameTime, Parts};

    #[test]
    fn lines_show_the_important_numbers() {
        let mut stats = FrameStats::new();
        for _ in 0..120 {
            stats.record(FrameTime {
                total: Duration::from_micros(8_333),
                parts: Parts {
                    lists: Duration::from_micros(1_200),
                    ..Parts::default()
                },
            });
        }
        let settings = DisplaySettings::default();
        let info = OverlayInfo {
            stats: &stats,
            settings: &settings,
            screen: (1920, 1080),
            world_zoom: 2,
            ui_scale: 2.0,
            ticks: 1234,
            entities: 200,
            sprites_drawn: 150,
            atlas_fill: 0.25,
            adapter: "TEST GPU",
            location: "Level 2 at 40,50".to_string(),
        };
        let text = lines(&info).join("\n");
        assert!(text.contains("FPS 120"), "{text}");
        assert!(text.contains("LEVEL 2 AT 40,50"), "{text}");
        assert!(text.contains("FRAME 8.3 MS"), "{text}");
        assert!(text.contains("LISTS 1.2 MS"), "{text}");
        assert!(text.contains("ENTITIES 200"));
        assert!(text.contains("1920X1080 WIDESCREEN ZOOM 2X"));
        assert!(text.contains("VSYNC ON"));
        assert!(text.contains("ATLAS 25%"));
    }
}
