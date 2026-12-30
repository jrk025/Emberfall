//! The settings: display (ENGINE.md section 4b) and game. They come from
//! the settings file, the command line (for one run), the options menu and
//! some keys.

use d1_core::light_field::LightLook;
use d1_render::layout::{CLASSIC_SIZE, DisplayMode, ScreenRect, auto_world_zoom, classic_rect};
use d1_ui::control_panel::PANEL_SIZE;
use serde::{Deserialize, Serialize};

use crate::files::SaveFolder;
use crate::keys::KeyChoice;

/// The settings file's name.
pub const FILE: &str = "settings.ron";

/// The first lines of the settings file.
const HEADER: &str = "\
// The settings of d1. Change them in the game's options, or here while the
// game isn't running. What is left out has its usual value.
";

/// Everything the settings file holds.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[allow(missing_docs)]
    pub display: DisplaySettings,
    #[allow(missing_docs)]
    pub play: PlaySettings,
    #[allow(missing_docs)]
    pub volumes: Volumes,
    /// The address of the last multi player game joined.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub address: String,
    /// Hellfire was played last, not Diablo.
    pub hellfire: bool,
    /// Don't ask GitHub at start whether a newer Emberfall is out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_update_check: bool,
    /// Discord says "Developer build". Only in the file, not in the options.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub developer: bool,
}

/// How loud each kind of sound is, from 0 to [`d1_audio::MAX_VOLUME`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(missing_docs)] // the names say it
pub struct Volumes {
    pub music: u8,
    pub effects: u8,
    pub voices: u8,
}

impl Default for Volumes {
    fn default() -> Self {
        let full = d1_audio::MAX_VOLUME;
        Volumes {
            music: full,
            effects: full,
            voices: full,
        }
    }
}

impl Settings {
    /// Reads the settings file in `folder`. A missing or broken file gives
    /// the defaults; a broken one is moved aside, not overwritten.
    pub fn load(folder: &SaveFolder) -> Settings {
        let text = match folder.read(FILE) {
            Ok(Some(text)) => text,
            Ok(None) => return Settings::default(),
            Err(e) => {
                log::warn!("{}: {e}", folder.path(FILE).display());
                return Settings::default();
            }
        };
        match ron::from_str::<Settings>(&text) {
            Ok(settings) => settings.sensible(),
            Err(e) => {
                log::warn!("{}: {e}", folder.path(FILE).display());
                if let Ok(aside) = folder.set_aside(FILE) {
                    log::warn!(
                        "the usual settings are used; yours are now in {}",
                        aside.display()
                    );
                }
                Settings::default()
            }
        }
    }

    /// Writes the settings file in `folder`.
    pub fn save(&self, folder: &SaveFolder) -> Result<(), String> {
        let style = ron::ser::PrettyConfig::new()
            .new_line("\n")
            .compact_arrays(true);
        let text = ron::ser::to_string_pretty(self, style).map_err(|e| e.to_string())?;
        folder
            .write(FILE, format!("{HEADER}{text}\n"))
            .map_err(|e| format!("{}: {e}", folder.path(FILE).display()))
    }

    /// The settings with numbers the game can't work with made possible:
    /// anyone may write anything into the file.
    fn sensible(mut self) -> Settings {
        let share = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        let size = |(w, h): (u32, u32)| (w.clamp(320, 16384), h.clamp(240, 16384));
        let d = &mut self.display;
        d.gamma = share(d.gamma);
        d.windowed_size = size(d.windowed_size);
        d.fullscreen_size = size(d.fullscreen_size);
        d.world_zoom = d.world_zoom.map(|z| z.clamp(1, 8));
        d.ui_scale = d
            .ui_scale
            .filter(|s| s.is_finite())
            .map(|s| s.clamp(0.5, 8.0));
        d.fps_cap = d.fps_cap.map(|cap| cap.max(20));
        if d.fullscreen_kind == WindowMode::Windowed {
            d.fullscreen_kind = WindowMode::Borderless;
        }
        self.play.speed = share(self.play.speed);
        let full = d1_audio::MAX_VOLUME;
        for volume in [
            &mut self.volumes.music,
            &mut self.volumes.effects,
            &mut self.volumes.voices,
        ] {
            *volume = (*volume).min(full);
        }
        self
    }
}

/// How the game window is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowMode {
    /// A normal window with a title bar.
    Windowed,
    /// A borderless window covering the whole screen at the desktop
    /// resolution. Switching in and out is instant.
    Borderless,
    /// Real ("exclusive") fullscreen: the monitor switches to
    /// [`DisplaySettings::fullscreen_size`]. Can be slightly faster.
    Exclusive,
}

/// All display-related settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplaySettings {
    /// Current window mode.
    pub window_mode: WindowMode,
    /// Which fullscreen mode Alt+Enter switches to.
    pub fullscreen_kind: WindowMode,
    /// Resolution for exclusive fullscreen.
    pub fullscreen_size: (u32, u32),
    /// Window size in windowed mode.
    pub windowed_size: (u32, u32),
    /// Widescreen or classic 4:3.
    pub display_mode: DisplayMode,
    /// World zoom in widescreen mode; `None` = automatic.
    pub world_zoom: Option<u32>,
    /// Size of UI and overlay text; `None` = automatic.
    pub ui_scale: Option<f32>,
    /// Wait for the display refresh when presenting.
    pub vsync: bool,
    /// Maximum frames per second; `None` = unlimited.
    pub fps_cap: Option<u32>,
    /// Brightness from 0 (the original colors) to 1.
    pub gamma: f32,
    /// The engine's own light with colors, shadows and glow; otherwise the
    /// original's.
    pub smooth_light: bool,
    /// In widescreen, the pictures' steps are smoothed into clean slopes,
    /// instead of every pixel of the original being a sharp block.
    pub smooth_pictures: bool,
    /// Our own light, each from 0 to 1 with 0.5 as made: how bright lit
    /// places are, how much things glow, how deep the colors are, and how
    /// dark the screen's corners are.
    pub light_strength: f32,
    #[allow(missing_docs)]
    pub glow: f32,
    #[allow(missing_docs)]
    pub light_colors: f32,
    #[allow(missing_docs)]
    pub dark_corners: f32,
    /// Fires and lava flicker in our own light.
    pub flicker: bool,
    /// Sparks and smoke rise from fires, and dust floats in the light.
    pub sparks: bool,
    /// Dying monsters leave blood on floors and walls.
    pub blood: bool,
    /// Show the frames per second in the corner.
    pub show_fps: bool,
    /// Show the debug overlay (frame-time graph and more), with `--overlay`.
    /// Not kept in the settings file.
    #[serde(skip)]
    pub show_overlay: bool,
}

/// Where the game's UI is drawn in the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiFrame {
    /// The UI's top-left corner, in window pixels.
    offset: (f32, f32),
    /// Window pixels per UI unit.
    scale: f32,
    /// The UI's size in UI units.
    pub size: (f32, f32),
}

impl UiFrame {
    /// Window pixels per UI unit.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// A window position in UI units.
    pub fn point(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (
            (x - self.offset.0) / self.scale,
            (y - self.offset.1) / self.scale,
        )
    }

    /// The window position of a point of the UI.
    pub fn window_position(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (
            x * self.scale + self.offset.0,
            y * self.scale + self.offset.1,
        )
    }
}

impl Default for DisplaySettings {
    fn default() -> Self {
        DisplaySettings {
            window_mode: WindowMode::Windowed,
            fullscreen_kind: WindowMode::Borderless,
            fullscreen_size: (1920, 1080),
            windowed_size: (1280, 720),
            display_mode: DisplayMode::Widescreen,
            world_zoom: None,
            ui_scale: None,
            vsync: true,
            fps_cap: None,
            gamma: 0.0,
            smooth_light: true,
            smooth_pictures: false,
            light_strength: 0.5,
            glow: 0.5,
            light_colors: 0.5,
            dark_corners: 0.5,
            flicker: true,
            sparks: true,
            blood: true,
            show_fps: false,
            show_overlay: false,
        }
    }
}

/// The FPS caps the menu goes through.
const FPS_CAPS: [Option<u32>; 5] = [None, Some(60), Some(120), Some(144), Some(240)];
/// The UI scales the menu goes through.
const UI_SCALES: [Option<f32>; 5] = [None, Some(1.0), Some(1.5), Some(2.0), Some(3.0)];
/// The world zooms the menu goes through.
const WORLD_ZOOMS: [Option<u32>; 5] = [None, Some(1), Some(2), Some(3), Some(4)];

/// The window modes as the menu goes through them.
const WINDOW_MODES: [WindowMode; 3] = [
    WindowMode::Windowed,
    WindowMode::Borderless,
    WindowMode::Exclusive,
];
/// The views as the menu goes through them: widescreen comes with the
/// pictures' pixels as sharp blocks or smoothed into slopes, classic 4:3 in
/// sharp blocks or scaled smoothly.
const VIEWS: [(DisplayMode, bool); 3] = [
    (DisplayMode::Widescreen, false),
    (DisplayMode::Widescreen, true),
    (DisplayMode::Classic, false),
];

/// The entry after `current` in `options`, or the one before it, if not
/// `forward` (wrapping around).
fn step_in<T: PartialEq + Copy>(options: &[T], current: T, forward: bool) -> T {
    let i = options.iter().position(|&o| o == current).unwrap_or(0);
    let by = if forward { 1 } else { options.len() - 1 };
    options[(i + by) % options.len()]
}

impl DisplaySettings {
    /// What to write to the settings file (which held `kept`): only what
    /// changed since the start (`started`). So `--classic` lasts one run
    /// unless the player changes the view.
    pub fn to_keep(&self, started: &DisplaySettings, kept: &DisplaySettings) -> DisplaySettings {
        macro_rules! changed {
            ($($field:ident),*) => {
                DisplaySettings {
                    $($field: if self.$field == started.$field {
                        kept.$field
                    } else {
                        self.$field
                    }),*
                }
            };
        }
        changed!(
            window_mode,
            fullscreen_kind,
            fullscreen_size,
            windowed_size,
            display_mode,
            world_zoom,
            ui_scale,
            vsync,
            fps_cap,
            gamma,
            smooth_light,
            smooth_pictures,
            light_strength,
            glow,
            light_colors,
            dark_corners,
            flicker,
            sparks,
            blood,
            show_fps,
            show_overlay
        )
    }

    /// How our own light should look, from the settings' sliders.
    pub fn light_look(&self) -> LightLook {
        LightLook {
            // From half (dimmer) to twice (brighter).
            strength: 2f32.powf(2.0 * self.light_strength - 1.0),
            colors: 2.0 * self.light_colors,
            flicker: self.flicker,
        }
    }

    /// True in either fullscreen mode.
    pub fn is_fullscreen(&self) -> bool {
        self.window_mode != WindowMode::Windowed
    }

    /// Alt+Enter: windowed ↔ the chosen fullscreen mode.
    pub fn toggle_fullscreen(&mut self) {
        self.window_mode = if self.is_fullscreen() {
            WindowMode::Windowed
        } else {
            self.fullscreen_kind
        };
    }

    /// Window → borderless → exclusive fullscreen → window, or back.
    pub fn step_window_mode(&mut self, forward: bool) {
        self.window_mode = step_in(&WINDOW_MODES, self.window_mode, forward);
        if self.is_fullscreen() {
            self.fullscreen_kind = self.window_mode;
        }
    }

    /// The window mode for the options menu.
    pub fn window_name(&self) -> &'static str {
        match self.window_mode {
            WindowMode::Windowed => "WINDOW",
            WindowMode::Borderless => "BORDERLESS",
            WindowMode::Exclusive => "EXCLUSIVE",
        }
    }

    /// Widescreen → widescreen with smooth pictures → classic 4:3, or back.
    pub fn step_view(&mut self, forward: bool) {
        let now = (self.display_mode, self.smooths_pictures());
        (self.display_mode, self.smooth_pictures) = step_in(&VIEWS, now, forward);
    }

    /// The pictures are smoothed now (see `smooth_pictures`): only in
    /// widescreen, where a pixel of them is several on the screen.
    pub fn smooths_pictures(&self) -> bool {
        self.smooth_pictures && self.display_mode == DisplayMode::Widescreen
    }

    /// The view for the options menu.
    pub fn view_name(&self) -> &'static str {
        match self.display_mode {
            DisplayMode::Widescreen if self.smooth_pictures => "WIDE SMOOTH",
            DisplayMode::Widescreen => "WIDE",
            DisplayMode::Classic => "4:3",
        }
    }

    /// Widescreen ↔ classic 4:3.
    pub fn toggle_display_mode(&mut self) {
        self.display_mode = match self.display_mode {
            DisplayMode::Widescreen => DisplayMode::Classic,
            DisplayMode::Classic => DisplayMode::Widescreen,
        };
    }

    /// FPS cap: off → 60 → 120 → 144 → 240 → off, or back.
    pub fn step_fps_cap(&mut self, forward: bool) {
        self.fps_cap = step_in(&FPS_CAPS, self.fps_cap, forward);
    }

    /// UI scale: auto → 1 → 1.5 → 2 → 3 → auto, or back.
    pub fn step_ui_scale(&mut self, forward: bool) {
        self.ui_scale = step_in(&UI_SCALES, self.ui_scale, forward);
    }

    /// World zoom: auto → 1 → 2 → 3 → 4 → auto, or back.
    pub fn step_world_zoom(&mut self, forward: bool) {
        self.world_zoom = step_in(&WORLD_ZOOMS, self.world_zoom, forward);
    }

    /// The world zoom to use on a screen `screen_height` pixels tall.
    pub fn effective_world_zoom(&self, screen_height: u32) -> u32 {
        self.world_zoom
            .unwrap_or_else(|| auto_world_zoom(screen_height))
            .max(1)
    }

    /// The UI scale to use on a `screen`-sized window
    /// (automatic: 1× up to 959 rows, 2× at 1080p, 3× at 1440p...).
    pub fn effective_ui_scale(&self, screen: (u32, u32)) -> f32 {
        let wanted = self
            .ui_scale
            .unwrap_or_else(|| auto_world_zoom(screen.1) as f32);
        // The original screens (640×480) must fit.
        let (fit_x, fit_y) = (
            screen.0 as f32 / CLASSIC_SIZE.0 as f32,
            screen.1 as f32 / CLASSIC_SIZE.1 as f32,
        );
        wanted.min(fit_x).min(fit_y)
    }

    /// Where the game's UI is on a `screen`-sized window. Widescreen uses
    /// the whole window at the UI scale; in classic mode the UI is part of
    /// the 640×480 picture.
    pub fn ui_frame(&self, screen: (u32, u32)) -> UiFrame {
        match self.display_mode {
            DisplayMode::Widescreen => {
                let scale = self.effective_ui_scale(screen);
                UiFrame {
                    offset: (0.0, 0.0),
                    scale,
                    size: (screen.0 as f32 / scale, screen.1 as f32 / scale),
                }
            }
            DisplayMode::Classic => self.menu_frame(screen),
        }
    }

    /// The height of the part of the view the hero is centered in. In the
    /// classic view that is the part above the control panel, as in the
    /// original.
    pub fn open_height(&self, height: f32) -> f32 {
        match self.display_mode {
            DisplayMode::Widescreen => height,
            DisplayMode::Classic => height - PANEL_SIZE.1,
        }
    }

    /// Where the menus are on a `screen`-sized window.
    pub fn menu_frame(&self, screen: (u32, u32)) -> UiFrame {
        classic_frame(classic_rect(screen))
    }
}

/// Settings of how the game itself plays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaySettings {
    /// Game speed from 0 (Diablo's normal 20 ticks per second) to 1 (50).
    pub speed: f32,
    /// The hero's footsteps can be heard.
    pub footsteps: bool,
    /// Sounds echo in the dungeon.
    pub echo: bool,
    /// Panels slide, menus fade in and the orbs fill up little by little.
    pub animations: bool,
    /// Bars show how much life the monsters have left.
    pub monster_life: bool,
    /// Bars show how much life the other heroes have left.
    pub friend_life: bool,
    /// The experience of a kill floats up from the monster.
    pub exp_text: bool,
    /// Items in the inventory and the shops are compared with what is worn.
    pub compare_items: bool,
    /// The side panels have a handle to drag them around the screen.
    pub move_windows: bool,
    /// Townspeople with news get a gold mark over their head.
    pub talk_marks: bool,
    /// A clock of the hero's time played shows in a corner.
    pub speedrun_clock: bool,
    /// Plain items on the floor show their names too (off: only magic,
    /// unique, gold and potions).
    pub plain_names: bool,
    /// Playing alone, the game waits while its window isn't in front.
    pub pause_away: bool,
    /// A sound rings when a unique item drops.
    pub unique_sound: bool,
    /// Gold next to the hero is picked up while walking.
    pub auto_gold: bool,
    /// The XP bar is shown above the belt.
    pub exp_bar: bool,
    /// Heroes walk faster in town.
    pub fast_town: bool,
    /// A potion drunk from the belt is replaced from the pack.
    pub belt_refill: bool,
    /// Discord shows what the player is doing.
    pub discord: bool,
    /// The keys the player changed; the others are the usual ones.
    pub keys: Vec<KeyChoice>,
    /// Where the character panel, quest log, inventory, spell book and
    /// stash were moved to, from their original places (UI units), in that
    /// order. A list, so older files with fewer still read.
    pub window_moves: Vec<Option<[f32; 2]>>,
    /// The intro has been shown: it is only played by itself once.
    pub intro_seen: bool,
}

impl Default for PlaySettings {
    fn default() -> Self {
        PlaySettings {
            speed: 0.0,
            footsteps: true,
            echo: true,
            animations: true,
            monster_life: true,
            friend_life: true,
            exp_text: true,
            compare_items: true,
            move_windows: false,
            talk_marks: true,
            speedrun_clock: false,
            plain_names: true,
            pause_away: true,
            unique_sound: true,
            auto_gold: true,
            exp_bar: true,
            fast_town: false,
            belt_refill: true,
            discord: true,
            keys: Vec::new(),
            window_moves: Vec::new(),
            intro_seen: false,
        }
    }
}

impl PlaySettings {
    /// How many times faster than normal the game runs.
    pub fn rate(&self) -> f32 {
        1.0 + 1.5 * self.speed
    }
}

/// A classic game is played: the settings as they were before it. Only what
/// is ours is in here; the window and the view stay as the player likes.
#[derive(Debug, Clone, Copy)]
pub struct ClassicGame {
    smooth_light: bool,
    sparks: bool,
    blood: bool,
    speed: f32,
    echo: bool,
    animations: bool,
    monster_life: bool,
    exp_text: bool,
    compare_items: bool,
    move_windows: bool,
    talk_marks: bool,
    speedrun_clock: bool,
    plain_names: bool,
    unique_sound: bool,
    auto_gold: bool,
    exp_bar: bool,
    fast_town: bool,
    belt_refill: bool,
}

impl ClassicGame {
    /// Turns everything that is ours off.
    pub fn begin(display: &mut DisplaySettings, play: &mut PlaySettings) -> ClassicGame {
        let mut game = ClassicGame {
            smooth_light: false,
            sparks: false,
            blood: false,
            speed: 0.0,
            echo: false,
            animations: false,
            monster_life: false,
            exp_text: false,
            compare_items: false,
            move_windows: false,
            talk_marks: false,
            speedrun_clock: false,
            plain_names: true,
            unique_sound: false,
            auto_gold: false,
            exp_bar: false,
            fast_town: false,
            belt_refill: false,
        };
        game.swap(display, play);
        game
    }

    /// Puts the settings back as they were.
    pub fn end(mut self, display: &mut DisplaySettings, play: &mut PlaySettings) {
        self.swap(display, play);
    }

    fn swap(&mut self, display: &mut DisplaySettings, play: &mut PlaySettings) {
        macro_rules! swap {
            ($from:ident: $($field:ident),*) => {
                $(std::mem::swap(&mut self.$field, &mut $from.$field);)*
            };
        }
        swap!(display: smooth_light, sparks, blood);
        swap!(play: speed, echo, animations, monster_life, exp_text, compare_items);
        swap!(play: move_windows, talk_marks, speedrun_clock, plain_names, unique_sound);
        swap!(play: auto_gold, exp_bar, fast_town, belt_refill);
    }
}

/// The UI units of a 640×480 picture drawn at `r`.
fn classic_frame(r: ScreenRect) -> UiFrame {
    UiFrame {
        offset: (r.x, r.y),
        scale: r.width / CLASSIC_SIZE.0 as f32,
        size: (CLASSIC_SIZE.0 as f32, CLASSIC_SIZE.1 as f32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::test_folder;

    #[test]
    fn settings_are_read_back_as_written() {
        let folder = test_folder("settings");
        assert_eq!(Settings::load(&folder), Settings::default(), "no file yet");
        let mut s = Settings::default();
        s.display.window_mode = WindowMode::Exclusive;
        s.display.fullscreen_kind = WindowMode::Exclusive;
        s.display.ui_scale = Some(1.5);
        s.display.fps_cap = Some(144);
        s.display.gamma = 0.3;
        s.display.step_view(true);
        s.play.speed = 0.25;
        s.play.footsteps = false;
        s.volumes.music = 4;
        s.save(&folder).unwrap();
        assert_eq!(Settings::load(&folder), s);
        // Files from before a setting existed, and odd numbers.
        let odd = "(volumes: (music: 200), display: (gamma: -3.0, windowed_size: (0, 9)))";
        folder.write(FILE, odd).unwrap();
        let s = Settings::load(&folder);
        assert_eq!(s.volumes, Volumes::default());
        assert_eq!(s.display.gamma, 0.0);
        assert_eq!(s.display.windowed_size, (320, 240));
        assert!(s.display.vsync && s.play.footsteps);
        std::fs::remove_dir_all(folder.path("")).unwrap();
    }

    #[test]
    fn a_classic_game_gives_the_settings_back() {
        let (mut display, mut play) = (DisplaySettings::default(), PlaySettings::default());
        (play.speed, play.fast_town, display.blood) = (0.5, true, false);
        let (view, before) = (display.view_name(), (display.clone(), play.clone()));
        let game = ClassicGame::begin(&mut display, &mut play);
        assert!(!play.auto_gold && !play.animations && play.speed == 0.0);
        assert!(!display.smooth_light);
        assert_eq!(display.view_name(), view, "the player's own");
        // What isn't ours can be changed meanwhile, and stays so.
        display.toggle_display_mode();
        game.end(&mut display, &mut play);
        assert_eq!(display.display_mode, DisplayMode::Classic);
        display.toggle_display_mode();
        assert_eq!((display, play), before);
    }

    #[test]
    fn a_damaged_settings_file_is_kept_aside() {
        let folder = test_folder("damaged");
        folder.write(FILE, "(display: oops").unwrap();
        assert_eq!(Settings::load(&folder), Settings::default());
        assert_eq!(folder.read(FILE).unwrap(), None);
        let aside = folder.read(&format!("{FILE}.damaged")).unwrap();
        assert_eq!(aside.as_deref(), Some("(display: oops"));
        std::fs::remove_dir_all(folder.path("")).unwrap();
    }

    #[test]
    fn the_command_line_counts_for_one_run() {
        let kept = DisplaySettings::default();
        let mut started = kept.clone();
        started.display_mode = DisplayMode::Classic;
        let mut now = started.clone();
        now.vsync = false;
        let keep = now.to_keep(&started, &kept);
        assert_eq!(keep.display_mode, DisplayMode::Widescreen);
        assert!(!keep.vsync, "changed in the game");
        // Changed away from the command line's: that is kept.
        let kept = started.clone();
        let mut started = kept.clone();
        started.display_mode = DisplayMode::Widescreen;
        let mut now = started.clone();
        now.step_view(true);
        assert!(now.to_keep(&started, &kept).smooth_pictures);
    }

    #[test]
    fn the_hero_is_above_the_classic_control_panel() {
        let mut s = DisplaySettings::default();
        assert_eq!(s.open_height(720.0), 720.0);
        s.toggle_display_mode();
        assert_eq!(s.open_height(480.0), 352.0);
    }

    #[test]
    fn the_options_go_through_every_mode() {
        let mut s = DisplaySettings::default();
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen.push((s.window_name(), s.view_name(), s.smooths_pictures()));
            s.step_window_mode(true);
            s.step_view(true);
        }
        let all = [
            ("WINDOW", "WIDE", false),
            ("BORDERLESS", "WIDE SMOOTH", true),
            ("EXCLUSIVE", "4:3", false),
            ("WINDOW", "WIDE", false),
        ];
        assert_eq!(seen, all);
        assert_eq!(s.view_name(), "WIDE SMOOTH");
        // Back the other way, and 4:3 by the key keeps the choice for later.
        s.step_view(false);
        s.step_view(false);
        assert_eq!(s.view_name(), "4:3");
        let mut s = DisplaySettings::default();
        s.step_view(true);
        s.toggle_display_mode();
        assert!(!s.smooths_pictures());
        s.toggle_display_mode();
        assert_eq!(s.view_name(), "WIDE SMOOTH");
    }

    #[test]
    fn menus_fill_the_height_of_the_window() {
        let s = DisplaySettings::default();
        let frame = s.menu_frame((1280, 720));
        assert_eq!(frame.point((160.0, 0.0)), (0.0, 0.0));
        assert_eq!(frame.point((1120.0, 720.0)), (640.0, 480.0));
    }

    #[test]
    fn alt_enter_toggles_between_windowed_and_chosen_fullscreen() {
        let mut s = DisplaySettings::default();
        assert_eq!(s.window_mode, WindowMode::Windowed);
        s.toggle_fullscreen();
        assert_eq!(s.window_mode, WindowMode::Borderless);
        s.step_window_mode(true);
        assert_eq!(s.window_mode, WindowMode::Exclusive);
        s.toggle_fullscreen();
        assert_eq!(s.window_mode, WindowMode::Windowed);
        s.toggle_fullscreen();
        assert_eq!(s.window_mode, WindowMode::Exclusive, "remembered");
    }

    #[test]
    fn a_file_from_when_it_rained_is_still_read() {
        let old = "(gamma: 0.5, time_of_day: Night, rain: Always, vsync: false)";
        let kept: DisplaySettings = ron::from_str(old).unwrap();
        assert_eq!((kept.gamma, kept.vsync), (0.5, false));
    }

    #[test]
    fn cycles_wrap_around() {
        let mut s = DisplaySettings::default();
        let caps: Vec<_> = (0..5)
            .map(|_| {
                s.step_fps_cap(true);
                s.fps_cap
            })
            .collect();
        assert_eq!(caps, [Some(60), Some(120), Some(144), Some(240), None]);
        s.step_ui_scale(true);
        assert_eq!(s.ui_scale, Some(1.0));
        s.toggle_display_mode();
        assert_eq!(s.display_mode, DisplayMode::Classic);
        s.step_view(true);
        assert_eq!(s.display_mode, DisplayMode::Widescreen);
        s.step_view(false);
        assert_eq!(s.display_mode, DisplayMode::Classic);
    }

    #[test]
    fn automatic_scales_follow_the_screen_height() {
        let mut s = DisplaySettings::default();
        assert_eq!(s.effective_world_zoom(1080), 2);
        assert_eq!(s.effective_ui_scale((2560, 1440)), 3.0);
        s.world_zoom = Some(1);
        assert_eq!(s.effective_world_zoom(2160), 1);
    }

    #[test]
    fn the_ui_always_fits_the_window() {
        let mut s = DisplaySettings {
            ui_scale: Some(3.0),
            ..DisplaySettings::default()
        };
        assert_eq!(s.effective_ui_scale((1920, 1080)), 2.25);
        assert_eq!(s.ui_frame((1280, 720)).size, (1280.0 / 1.5, 480.0));
        s.ui_scale = Some(2.0);
        let wide = s.ui_frame((1920, 1080));
        assert_eq!(wide.size, (960.0, 540.0));
        assert_eq!(wide.point((100.0, 50.0)), (50.0, 25.0));
        // Classic: the 640×480 picture, whatever the UI scale.
        s.display_mode = DisplayMode::Classic;
        let classic = s.ui_frame((1920, 1080));
        assert_eq!(classic.size, (640.0, 480.0));
        assert_eq!(classic.point((960.0, 540.0)), (320.0, 240.0));
    }
}
