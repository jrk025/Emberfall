//! The running game: window, main loop, and drawing.
//!
//! Each frame:
//! 1. Measure the real time since the last frame.
//! 2. Handle key presses (settings, quit...).
//! 3. Let the [`FixedTimestep`] clock decide how many 50 ms logic ticks are
//!    due, and run exactly that many (camera + world).
//! 4. Draw, interpolating `alpha` of the way between the last two ticks, so
//!    motion is smooth at any frame rate while the game runs at 20 ticks per
//!    second.
//! 5. Optionally sleep to respect the FPS cap.

mod benchmark;
mod cinema;
mod console;
mod heroes;
mod interlude;
mod keeping;
mod old_files;
mod pad;
mod party;
mod pause;
mod pit;
mod stash;
mod watch;
mod windows;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use d1_assets::{AssetError, Assets};
use d1_audio::{Audio, Channel, MAX_VOLUME};
use d1_core::character::{Character, Class, POINT, Stat};
use d1_core::difficulty::Difficulty;
use d1_core::dungeon::Stairs;
use d1_core::item::{Item, Quality};
use d1_core::item_data::Oil;
use d1_core::level::{
    GridPos, PILLAR_HEIGHT, PILLAR_WIDTH, grid_position, pillar_at, pillar_center,
};
use d1_core::light::{self, LightMap};
use d1_core::light_field::LightField;
use d1_core::loading::LoadingPicture;
use d1_core::math::Vec2;
use d1_core::monster::MonsterId;
use d1_core::player::Player;
use d1_core::quest::Quests;
use d1_core::rng::Rng;
use d1_core::rules::Rules;
use d1_core::sandbox::Sandbox;
use d1_core::shop::{Place, Shops};
use d1_core::sound::{self, Music};
use d1_core::speech::{self, HeroLine};
use d1_core::spell::{self as spells, CastError, Source, Spell};
use d1_core::talk::{Talk, Townsperson};
use d1_core::time::FixedTimestep;
use d1_core::world::{Area, Arrival, CATHEDRAL_WALLS, Order, Target, World, WorldEvent};
use d1_formats::Wav;
use d1_render::layout::{self, CLASSIC_SIZE, DisplayMode, ScreenRect};
use d1_render::{
    AtlasMark, Blitter, DebugFont, Glow, Gpu, Look, OffscreenTarget, PlainFont, RECOLORS,
    SpriteBatch, SpriteHandle, SpriteRenderer, View, wgpu,
};
use d1_ui::{
    BookClick, BoxArt, Button, CharacterArt, CharacterPanel, ControlPanel, Font, Fonts, GameMenu,
    GameMenuArt, Hotkeys, IconColor, Keeper, Menu, MenuArt, MenuEvent, MenuKey, PanelArt,
    PanelSpot, PanelView, QuestLog, QuestLogArt, SpellBook, SpellBookArt, SpellList, Store,
    StoreEvent, StoreKey, TextColor, Town, TownView, WearIcons, item_text, monster_text,
    spell_list, view_corner,
};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::monitor::VideoModeHandle;
use winit::window::{Fullscreen, Window, WindowAttributes, WindowId};

use self::benchmark::Benchmark;
use self::cinema::Cinema;
use self::interlude::{Job, Loading};
use self::keeping::cannot_save;
use self::pad::PadPlay;
use self::party::Party;
use crate::afterglow;
use crate::automap_view;
use crate::blood::Blood;
use crate::blood_shapes;
use crate::camera::Camera;
use crate::chat::Chat;
use crate::console_box::ConsoleBox;
use crate::cursor::{Choosing, Cursors, Pointer};
use crate::discord::{Discord, Status};
use crate::echo;
use crate::exp_text::ExpTexts;
use crate::files::SaveFolder;
use crate::gamepad::{Gamepad, Script};
use crate::gold_split::{GoldSplit, KeyResult};
use crate::hud;
use crate::hud_motion::{HudMotion, Wanted, whole_pixels, window_motion};
use crate::input::{Action, Input, is_system_key};
use crate::item_names::{self, ItemName};
use crate::item_view::{self, ItemSprites, PanelState, Spot};
use crate::keys;
use crate::level_view::{self, Standing};
use crate::life_bars::LifeBars;
use crate::missile_view::MissileSprites;
use crate::overlay::{self, OverlayInfo};
use crate::settings::{ClassicGame, DisplaySettings, PlaySettings, Settings, UiFrame, WindowMode};
use crate::sparks::Sparks;
use crate::speech_view::SpeechBox;
use crate::spell_view;
use crate::stats::{FrameStats, FrameTime, Parts};
use crate::talk_marks::{Mark, TalkMarks};
use crate::world_view::{self, AreaSprites, HeroLook, PlayerSprites, Recolors};
use windows::{Pane, draw_handle};

/// Start-up options (from the command line).
#[derive(Debug, Clone)]
pub struct Options {
    /// Display settings to start with.
    pub settings: DisplaySettings,
    /// What the settings file holds.
    pub kept: Settings,
    /// Where the settings and saved games are; `None`: nothing is saved.
    pub saves: Option<SaveFolder>,
    /// Open the menus instead of starting a game at once.
    pub menu: bool,
    /// Play the original's movies.
    pub movies: bool,
    /// Folder containing `DIABDAT.MPQ` (default: `assets`).
    pub assets_dir: Option<PathBuf>,
    /// Number of demo monsters to start with.
    pub walkers: usize,
    /// Where the game starts: the town (default) or a dungeon level.
    pub area: Area,
    /// Square to start the player on (default: the area's arrival square).
    pub start: Option<GridPos>,
    /// The game's seed: every dungeon level is generated from it.
    pub seed: u64,
    /// Run the benchmark for this long, print the results and quit.
    pub benchmark: Option<Duration>,
    /// Debug: a level full of monsters fights a hero who never dies and
    /// never stops casting (the busiest the screen can get).
    pub battle: bool,
    /// Debug autopilot: on every level, walk to the down stairs.
    pub descend: bool,
    /// No monsters anywhere (to look around the levels).
    pub peaceful: bool,
    /// Debug: no monsters but the bosses (unique monsters), to try them out.
    pub only_bosses: bool,
    /// Debug: the hero wears some of the best unique items.
    pub gear: bool,
    /// Debug: the hero starts next to Diablo, or else the first boss.
    pub by_boss: bool,
    /// No sound.
    pub mute: bool,
    /// The window opens outside the screen and never takes the keyboard.
    pub out_of_sight: bool,
    /// Which class the hero is.
    pub class: Class,
    /// How hard the game is.
    pub difficulty: Difficulty,
    /// Hellfire is played, not Diablo.
    pub hellfire: bool,
    /// The menus begin with the launcher, where the game is chosen (unless
    /// the command line chose it).
    pub launcher: bool,
    /// Which of them the player has chosen in the menu, to be played the next
    /// time as well.
    pub keep_game: Option<bool>,
    /// Debug: the level the hero starts at.
    pub hero_level: i32,
    /// Debug: nothing takes life from the hero, in new and saved games.
    pub immortal: bool,
    /// Debug: this much more gold in the pack when a game starts.
    pub gold: i32,
    /// Debug: learn this spell and keep casting it at monsters.
    pub autocast: Option<Spell>,
    /// Debug: act as if the mouse were over this square (for checking
    /// hover names on screenshots).
    pub hover: Option<GridPos>,
    /// Debug: print every sound as it is played (or held back), since
    /// sound can't be checked on screenshots.
    pub sound_log: bool,
    /// Debug: remember the mouse position when it leaves the window, so a
    /// test script can send mouse messages without moving the real mouse.
    pub keep_mouse: bool,
    /// Debug: don't draw where the gamepad points (for recordings).
    pub no_pointer: bool,
    /// Debug: what to do with a gamepad, for trying it out without one.
    pub pad: Option<Script>,
}

/// Walk animations of the demo monsters, with the color translation (TRN)
/// Diablo applies to that monster type, if any.
const MONSTERS: [(&str, Option<&str>); 6] = [
    ("monsters\\zombie\\zombiew.cl2", None), // Zombie
    (
        "monsters\\skelaxe\\sklaxw.cl2",
        Some("monsters\\skelaxe\\white.trn"),
    ), // Skeleton
    (
        "monsters\\falspear\\phallw.cl2",
        Some("monsters\\falspear\\fallent.trn"),
    ), // Fallen One
    ("monsters\\fat\\fatw.cl2", None),       // Overlord
    ("monsters\\scav\\scavw.cl2", None),     // Scavenger
    ("monsters\\goatmace\\goatw.cl2", None), // Flesh Clan
];
/// Size of the area the demo monsters roam, centered on the start square.
const WORLD_SIZE: Vec2 = Vec2::new(1600.0, 1000.0);
/// Size of the demo area in benchmark mode: small enough that every
/// monster is on screen at 1080p.
const BENCHMARK_WORLD_SIZE: Vec2 = Vec2::new(880.0, 460.0);
const BLACK: wgpu::Color = wgpu::Color::BLACK;
/// The window's title while the menus are open.
const MENU_TITLE: &str = "Emberfall";
/// Shown instead of the credits if the original's file isn't there.
const NO_CREDITS: [&str; 4] = [
    "The credits of Diablo are in the file diabloui.dll.",
    "Copy it from the original game's folder to where",
    "DIABDAT.MPQ is, and they will be shown here.",
    "",
];
/// How long "no automap in town" is shown, in ticks.
const NOTICE_TICKS: u64 = 40;
/// Said when Cain's bounty is done; it stays up longer (6 seconds).
const BOUNTY_DONE: &str = "BOUNTY DONE: SEE CAIN";
const BOUNTY_DONE_TICKS: u64 = 120;
/// A night at Ogden's (seconds): the HUD fades away, the screen goes dark,
/// stays so and lights up again, then the HUD comes back and the hero is told.
const REST_HUD: f32 = 0.6;
const REST_DARKEN: f32 = 1.5;
const REST_DARK: f32 = 1.0;
const REST_LIGHTEN: f32 = 1.5;
const RESTED: &str = "YOU FEEL WELL RESTED: MORE EXPERIENCE FOR A WHILE";

/// The whole night at Ogden's.
const REST_NIGHT: f32 = REST_HUD + REST_DARKEN + REST_DARK + REST_LIGHTEN + REST_HUD;

/// How much of the HUD shows `seconds` into a night at Ogden's (0 to 1).
fn rest_hud(seconds: f32) -> f32 {
    let back = REST_NIGHT - REST_HUD;
    if seconds < REST_HUD {
        1.0 - seconds / REST_HUD
    } else if seconds < back {
        0.0
    } else {
        ((seconds - back) / REST_HUD).min(1.0)
    }
}

/// How dark the screen is `seconds` into a night at Ogden's (0 to 1).
fn rest_shade(seconds: f32) -> f32 {
    let seconds = seconds - REST_HUD;
    if seconds <= 0.0 {
        0.0
    } else if seconds < REST_DARKEN {
        seconds / REST_DARKEN
    } else if seconds < REST_DARKEN + REST_DARK {
        1.0
    } else {
        (1.0 - (seconds - REST_DARKEN - REST_DARK) / REST_LIGHTEN).max(0.0)
    }
}
/// How often the hero is saved who plays with others.
const KEEP_EVERY: Duration = Duration::from_secs(60);
/// The sky's light over the town: a little less and cooler than the original's
/// pictures show, so that the lamps can be seen.
const EVENING: [f32; 3] = [0.84, 0.86, 0.88];
/// Where the automap says which level this is, in UI units. How hard the game
/// is comes below.
const MAP_LABEL: [f32; 2] = [8.0, 8.0];

/// How often the number of frames per second is brought up to date.
const FPS_EVERY: Duration = Duration::from_millis(500);
/// A held arrow of a shop's scroll bar moves once in so many ticks.
const ARROW_REPEAT: u64 = 4;

/// One monster's walk animation in the atlas.
struct WalkSprites {
    /// `directions[d][f]`: frame `f` facing direction `d`.
    directions: Vec<Vec<SpriteHandle>>,
    /// Full frame size.
    size: (u32, u32),
    /// Recolor table to draw with (0 = original colors).
    recolor: u8,
}

/// Everything that exists only while there's a window.
struct Graphics {
    /// `None` only in tests that measure the graphics without a window.
    window: Option<Arc<Window>>,
    gpu: Gpu,
    sprites: SpriteRenderer,
    blitter: Blitter,
    classic: OffscreenTarget,
    glow: Glow,
    /// Our own tiny font, for the debug overlay.
    debug_font: DebugFont,
    plain_font: PlainFont,
    /// The original fonts, for everything else.
    fonts: Fonts,
    /// The marks over townspeople.
    talk_marks: TalkMarks,
    /// The control panel's pictures.
    panel: PanelArt,
    /// The warnings about items that are about to break.
    wear_icons: WearIcons,
    character: CharacterArt,
    spell_book: SpellBookArt,
    quest_log: QuestLogArt,
    /// The Cathedral Map's picture (Hellfire only).
    town_map: Option<d1_ui::TownMapArt>,
    boxes: BoxArt,
    /// The mouse cursors.
    cursors: Cursors,
    /// The pictures of the menu over the game.
    game_menu: GameMenuArt,
    /// The pictures and fonts of the menus before a game.
    menu: MenuArt,
    /// The atlas fill level before the hero's graphics: going back to it
    /// releases them when a game with another hero starts.
    hero_mark: AtlasMark,
    /// The hero's look at the start, loaded for the whole game.
    player: (HeroLook, PlayerSprites),
    /// Other looks, loaded when their gear changes or others come along
    /// (released with the area's graphics).
    other_looks: HashMap<HeroLook, PlayerSprites>,
    /// Item pictures, floor animations and the inventory panel.
    items: ItemSprites,
    /// Missile pictures (arrows, spells, explosions, portals).
    missiles: MissileSprites,
    monsters: Vec<WalkSprites>,
    /// Recolored demo walkers: (recolor table, TRN file). The area's
    /// monsters get the tables after these.
    demo_recolors: Recolors,
    /// The atlas fill level before the current area's graphics: going back
    /// to it releases them when the player changes area.
    area_mark: AtlasMark,
    /// The current area's level graphics and townspeople.
    area: AreaSprites,
}

impl Graphics {
    /// Loads `world`'s palette again (it changed).
    fn reload_palette(
        &mut self,
        assets: &mut Assets,
        world: &World,
        gamma: f32,
    ) -> Result<(), String> {
        let recolors = all_recolors(&self.demo_recolors, &self.area);
        set_palettes(assets, (&self.sprites, &self.gpu), world, gamma, &recolors)
    }

    /// Replaces the hero's graphics with those of `world`'s hero, and the
    /// area's with `world`'s.
    fn load_game(&mut self, assets: &mut Assets, world: &World, gamma: f32) -> Result<(), String> {
        self.sprites.release_atlas_to(&self.hero_mark);
        self.player = load_hero(assets, &mut self.sprites, &self.gpu, &world.player.stats)?;
        self.area_mark = self.sprites.atlas_mark();
        self.load_area(assets, world, gamma)
    }

    /// Replaces the area graphics with `world`'s and switches to its palette.
    fn load_area(&mut self, assets: &mut Assets, world: &World, gamma: f32) -> Result<(), String> {
        self.sprites.release_atlas_to(&self.area_mark);
        self.other_looks.clear();
        let first_recolor = item_view::RECOLOR_TABLES + self.demo_recolors.len() as u32 + 1;
        self.area = AreaSprites::load(assets, world, &mut self.sprites, &self.gpu, first_recolor)?;
        let recolors = all_recolors(&self.demo_recolors, &self.area);
        set_palettes(assets, (&self.sprites, &self.gpu), world, gamma, &recolors)?;
        if let Some(window) = &self.window {
            window.set_title(&window_title(world));
        }
        Ok(())
    }

    /// Shows `view` of `batch` on the original's 640×480 view, in the middle
    /// of the window with black around it: the menus and loading screens.
    fn draw_boxed(&mut self, batch: &SpriteBatch, view: View) {
        self.sprites.begin_frame();
        let Some(mut frame) = self.gpu.begin_frame() else {
            return;
        };
        self.sprites.draw(
            &self.gpu,
            &mut frame.encoder,
            self.classic.target(),
            view,
            batch,
            Some(BLACK),
        );
        let screen = self.gpu.size();
        let dest = layout::classic_rect(screen);
        let (target, encoder) = frame.target_and_encoder(&self.gpu);
        self.blitter
            .draw(&self.gpu, encoder, target, &self.classic, dest);
        self.gpu.end_frame(frame);
    }
}

/// A window that nobody sees and that doesn't get in the way.
fn out_of_sight(attributes: WindowAttributes) -> WindowAttributes {
    let far = PhysicalPosition::new(-20000, 0);
    let attributes = attributes.with_position(far).with_active(false);
    #[cfg(windows)]
    let attributes = {
        use winit::platform::windows::WindowAttributesExtWindows;
        attributes.with_skip_taskbar(true)
    };
    attributes
}

/// The last touches on the world seen through `view`. The settings' sliders
/// go from none to twice as much (0.5 is as made).
fn look_of(view: &View, settings: &DisplaySettings) -> Look {
    Look {
        // Seen in red everything would shine.
        strength: if view.recolor == 0 {
            0.84 * settings.glow
        } else {
            0.0
        },
        corners: 0.36 * settings.dark_corners,
        _pad: [0.0; 2],
    }
}

/// The pictures of `hero` in what they wear now.
fn load_hero(
    assets: &mut Assets,
    sprites: &mut SpriteRenderer,
    gpu: &Gpu,
    hero: &Character,
) -> Result<(HeroLook, PlayerSprites), String> {
    let look = world_view::look_of(hero);
    let pictures = PlayerSprites::load(assets, sprites, gpu, &hero.class, look.1)?;
    Ok((look, pictures))
}

/// The demo walkers' recolor tables followed by the area's.
fn all_recolors(demo: &[(u32, String)], area: &AreaSprites) -> Recolors {
    demo.iter().chain(&area.recolors).cloned().collect()
}

/// Sets the area's palette and light tables, and the recolor tables.
fn set_palettes(
    assets: &mut Assets,
    (sprites, gpu): (&SpriteRenderer, &Gpu),
    world: &World,
    gamma: f32,
    recolors: &[(u32, String)],
) -> Result<(), String> {
    let palette = assets
        .palette(world_view::palette_name(world))
        .map_err(|e| e.to_string())?;
    sprites.set_palette(gpu, &palette.brightened(gamma));
    sprites.set_recolor(gpu, u32::from(item_view::RED_WORLD), &palette.reds());
    let theme = world.dungeon.as_ref().map(|d| d.theme);
    sprites.set_light_tables(gpu, &light::light_tables(theme));
    for (row, trn) in recolors {
        let mut translation = assets.translation(trn).map_err(|e| e.to_string())?;
        // The tables of unique monsters are used as they are.
        if !trn.starts_with("monsters\\monsters\\") {
            translation = translation.for_monster_kind();
        }
        let row = *row;
        sprites.set_recolor(gpu, row, &translation);
    }
    Ok(())
}

/// Which picture of the big pentagrams is up: they turn 20 times a second.
fn menu_turn(since: Instant) -> usize {
    (since.elapsed().as_millis() / 50) as usize
}

fn window_title(world: &World) -> String {
    format!("Emberfall — {}", world.area.name())
}

/// Boxes and menus that were closed. They are only seen for a moment longer.
#[derive(Default)]
struct Leaving {
    menu: Option<GameMenu>,
    shop: Option<Store>,
    speech: Option<SpeechBox>,
}

/// The application state.
pub struct App {
    /// How the program was started.
    options: Options,
    /// The open menu; `None` during a game.
    menu: Option<Menu>,
    /// The version of a newer release, once GitHub has said there is one,
    /// and where that answer comes from while it is awaited.
    update: Option<String>,
    update_news: Option<std::sync::mpsc::Receiver<String>>,
    /// Tells Discord what the player is doing.
    discord: Discord,
    /// Looks for games on the home network while the game list is open.
    finder: Option<d1_net::Finder>,
    /// The menu over the game, or the options over the main menu.
    game_menu: Option<GameMenu>,
    /// The loading screen, if one is up.
    loading: Option<Loading>,
    /// The movies, if one is playing.
    cinema: Option<Cinema>,
    /// Seconds since the last loading screen, while the game fades in.
    appearing: Option<f32>,
    /// The game is paused (P).
    paused: bool,
    play: PlaySettings,
    settings: DisplaySettings,
    assets: Assets,
    graphics: Option<Graphics>,
    /// The area the player is in, with everyone in it.
    world: World,
    /// The others, when the player doesn't play alone.
    party: Option<Party>,
    /// The way into another's game, while there is no answer yet.
    joining: Option<party::Entering>,
    /// What was said, and what the player is typing.
    chat: Chat,
    /// The console, what its commands have changed, and what tells it of the
    /// game.
    console: ConsoleBox,
    dev: console::Dev,
    watch: watch::Watch,
    /// Set while a classic game is played: one without what is ours.
    classic: Option<ClassicGame>,
    /// What moves on the panels.
    motion: HudMotion,
    /// The life bars of the monsters.
    life_bars: LifeBars,
    /// The experience of the last kills, floating up.
    exp_texts: ExpTexts,
    /// Sparks, smoke and dust in the air.
    sparks: Sparks,
    /// Blood of dying monsters.
    blood: Blood,
    /// What was closed and still fades away.
    leaving: Leaving,
    /// The frames per second as they are shown, and since when.
    fps_shown: (u32, Instant),
    /// When the hero who plays with others was last saved.
    friend_kept: Instant,
    /// Townspeople (by index) with news, for their "!" mark; worked out
    /// on coming to town and after each talk.
    talk_news: Vec<usize>,
    /// The marks above need working out again (a new game, a new area or a talk).
    news_stale: bool,
    /// How many unique items lay on the floor after the last tick.
    uniques_lying: usize,
    /// The address of the last game joined.
    address: String,
    /// The file this hero's game is saved in, once it has been.
    save_file: Option<String>,
    /// Saving on the way out has failed and the player knows: the next time
    /// they may leave anyway.
    save_failed: bool,
    /// The game's seed (see [`Options::seed`]).
    seed: u64,
    /// An area change waiting to happen at the end of this frame's ticks:
    /// where to, and how the hero arrives there.
    pending_area: Option<(Area, Arrival)>,
    /// Where the hero has gone in another's game, once this frame's ticks are
    /// done.
    pending_place: Option<d1_net::Place>,
    /// See [`Options::descend`].
    descend: bool,
    /// The camera follows the player unless this is on (Home).
    free_camera: bool,
    /// The grid square under the mouse this frame.
    cursor_square: Option<GridPos>,
    /// The townsperson under the mouse.
    hover: Option<usize>,
    /// The monster under the mouse.
    hover_monster: Option<MonsterId>,
    /// The character panel is open (C).
    panel_open: bool,
    /// The stash in town is open (beside the inventory).
    stash_open: bool,
    /// A trip into the pit, while the hero is down there.
    pit: Option<pit::PitRun>,
    /// Where the hero was when gold was last looked for.
    gold_square: GridPos,
    /// The stash, once read from its file in this game.
    stash: Option<d1_core::stash::Stash>,
    /// The inventory panel is open (I).
    inventory_open: bool,
    /// The open "how much gold" box on the inventory panel.
    gold_split: Option<GoldSplit>,
    /// The item on the mouse cursor (picked up from the inventory).
    held: Option<Item>,
    /// The last click was used by a menu or to drop an item: holding the
    /// button down mustn't walk until it's let go.
    wait_release: bool,
    /// The window being moved by its handle, and where on it the mouse
    /// took it (from its top-left corner).
    dragging: Option<(Pane, (f32, f32))>,
    /// The floor item under the mouse, by index into the world's items.
    hover_item: Option<usize>,
    /// The dungeon object under the mouse (by index into the world's list).
    hover_object: Option<usize>,
    /// The square under the mouse, if it leads out of the area.
    hover_way: Option<GridPos>,
    /// The shop being visited, if any.
    shop: Option<Store>,
    /// What the town's shops have for sale.
    shops: Shops,
    /// The dice for restocking the shops.
    shop_rng: Rng,
    /// The player has died: the death message is up until a click.
    dead: bool,
    /// The control panel button held down with the mouse.
    pressed: Option<Button>,
    /// The character panel's "+" button held down with the mouse.
    pressed_stat: Option<Stat>,
    /// What clicked buttons asked for, done with the keys' actions.
    button_actions: Vec<Action>,
    /// See [`Options::peaceful`].
    peaceful: bool,
    /// See [`Options::only_bosses`].
    only_bosses: bool,
    /// The areas visited before, as they were left.
    visited: HashMap<Area, World>,
    /// What is being said or read: a text box while the voice plays.
    speech: Option<SpeechBox>,
    /// The quest log is open (Q).
    quest_log_open: bool,
    /// The quest log's place shows the hero stats instead.
    hero_stats: bool,
    /// The twists picked in the menu for the game about to begin.
    next_rules: Rules,
    /// After the ending: the hero's file and the difficulty they may go on to.
    go_on: Option<(String, Difficulty)>,
    /// The Cathedral Map is shown (any click or key closes it).
    town_map_shown: bool,
    /// The marked line of the quest log.
    quest_line: usize,
    /// Cain's bounty was done when last looked at (so it is told once).
    bounty_told: bool,
    /// The night at Ogden's going by: since when, and whether waking up
    /// was told.
    resting: Option<(Instant, bool)>,
    /// The sound output (`None`: silent).
    audio: Option<Audio>,
    /// See [`Options::keep_mouse`].
    keep_mouse: bool,
    /// See [`Options::no_pointer`].
    no_pointer: bool,
    /// See [`Options::sound_log`].
    sound_log: bool,
    /// Sound files that couldn't be read (not tried again).
    missing_sounds: HashSet<String>,
    /// The automap is shown (Tab).
    automap_open: bool,
    /// Automap zoom in percent.
    automap_zoom: u32,
    /// A short message and when it appeared (world tick): "no automap in
    /// town", "your item broke".
    notice: Option<(u64, &'static str)>,
    /// What the hero last said couldn't be done, and when they are through.
    refusal: Option<(HeroLine, Instant)>,
    /// The spell a right click casts, and where it comes from.
    spell: Option<(Spell, Source)>,
    /// The spell menu is open (B).
    spell_list_open: bool,
    /// The spell book is open, at this page.
    spell_book_open: bool,
    spell_page: usize,
    /// What F1 to F8 pick.
    hotkeys: Hotkeys,
    /// A spell waiting for the player to click an item in the inventory
    /// (Identify, repair, recharge), or an oil.
    choosing: Option<Choosing>,
    /// The dungeon level a town portal was opened on (the way back).
    portal_from: Option<Area>,
    /// See [`Options::autocast`].
    autocast: Option<Spell>,
    /// See [`Options::hover`].
    debug_hover: Option<GridPos>,
    /// Demo monsters, roaming a rectangle around where the player arrived.
    sandbox: Sandbox,
    /// Where the demo rectangle's top-left corner is in the area.
    sandbox_origin: Vec2,
    clock: FixedTimestep,
    camera: Camera,
    input: Input,
    modifiers: ModifiersState,
    gamepad: Gamepad,
    pad_play: PadPlay,
    /// The window has the keyboard (and gamepad) now.
    focused: bool,
    stats: FrameStats,
    /// Where the current frame's time goes.
    parts: Parts,
    /// When the program started, for pictures that move in the menus.
    opened: Instant,
    last_frame: Option<Instant>,
    next_deadline: Option<Instant>,
    world_batch: SpriteBatch,
    overlay_batch: SpriteBatch,
    /// The debug overlay's drawing list (always over the whole window).
    debug_batch: SpriteBatch,
    console_batch: SpriteBatch,
    /// Visible monsters of this frame (reused to avoid allocating).
    visible: Vec<Standing>,
    /// This frame's darkness level of every pillar (reused).
    light_map: LightMap,
    light_field: LightField,
    /// Spell light that fades where its missile went (smooth light only).
    afterglow: afterglow::Afterglow,
    benchmark: Option<Benchmark>,
    /// Set when the game had to stop because of an error.
    pub error: Option<String>,
    /// The benchmark result, if one was run.
    pub report: Option<String>,
}

impl App {
    /// Opens the game data and creates the demo world. The window is created
    /// later, when the event loop starts ([`ApplicationHandler::resumed`]).
    pub fn new(options: Options) -> Result<App, AssetError> {
        let mute = options.mute;
        let menu = options.menu;
        let gamepad = Gamepad::new(options.pad.clone());
        let mut app = App::with_game(options)?;
        app.gamepad = gamepad;
        if !menu {
            app.tell_if_na_kruls_room_is_missing();
            // Debug (--gold): games from the menus get it as they begin.
            app.world.player.stats.inventory.add_gold(app.options.gold);
        }
        if menu {
            let first = match app.options.launcher {
                true => Menu::with_launcher,
                false => Menu::with_title,
            };
            app.menu = Some(app.menus(first));
        }
        if !mute {
            app.audio = Audio::new();
            app.set_volumes();
        }
        Ok(app)
    }

    /// Opens the game data and starts a game the way `options` say, still
    /// without a window, menus and sound.
    fn with_game(options: Options) -> Result<App, AssetError> {
        let dir = options.assets_dir.as_deref();
        let dir = dir.unwrap_or(Path::new("assets"));
        let mut assets = match options.hellfire {
            true => Assets::open_hellfire(dir),
            false => Assets::open(dir),
        };
        if options.kept.hellfire && matches!(assets, Err(AssetError::HellfireMissing(_))) {
            // It was there the last time.
            log::warn!("Hellfire's files are gone: this is Diablo");
            assets = Assets::open(dir);
        }
        let mut assets = assets?;
        let hellfire = assets.have_hellfire();
        let (mut area, seed) = (options.area, options.seed);
        let deepest = d1_core::dungeon::deepest(hellfire);
        if let Area::Dungeon(depth) = area
            && depth > deepest
        {
            log::warn!("level {depth} is Hellfire's: starting on level {deepest}");
            area = Area::Dungeon(deepest);
        }
        let quests = Quests::new(seed)
            .on(options.difficulty)
            .of_hellfire(hellfire);
        let mut world = World::load_with(&mut assets, area, Arrival::Start, seed, &quests)?;
        if let Some(square) = options.start {
            world.player = Player::new(square);
        }
        world.player.stats = Character::starting_in(options.class, hellfire);
        if options.hero_level > 1 {
            world.player.stats.rise_to(options.hero_level);
        }
        if let Some(spell) = options.autocast {
            let hero = &mut world.player.stats;
            let level = &mut hero.spell_levels[spell.index()];
            *level = (*level).max(1);
        }
        if options.peaceful || options.battle {
            world.clear_monsters();
        } else if options.only_bosses {
            world.keep_only_bosses();
        }
        if options.gear {
            wear_best(&mut world.player.stats, &mut Rng::new(seed));
        }
        if options.by_boss {
            world.start_beside_boss();
        }
        let size = if options.benchmark.is_some() {
            BENCHMARK_WORLD_SIZE
        } else {
            WORLD_SIZE
        };
        let mut sandbox = Sandbox::new(size, 0x5EED);
        sandbox.spawn(options.walkers);
        let start = world.player.interpolated_position(1.0);
        // The benchmark looks around with the free camera, unless there is
        // a battle to watch.
        let free_camera = options.benchmark.is_some() && !options.battle;
        let mut app = App {
            menu: None,
            update: None,
            update_news: None,
            discord: Discord::start(options.kept.developer),
            finder: None,
            game_menu: None,
            loading: None,
            cinema: None,
            appearing: None,
            paused: false,
            play: options.kept.play.clone(),
            settings: options.settings.clone(),
            benchmark: options.benchmark.map(Benchmark::new),
            parts: Parts::default(),
            assets,
            graphics: None,
            world,
            party: None,
            joining: None,
            chat: Chat::default(),
            console: ConsoleBox::default(),
            watch: watch::Watch::default(),
            dev: console::Dev::default(),
            classic: None,
            motion: HudMotion::default(),
            life_bars: LifeBars::default(),
            exp_texts: ExpTexts::default(),
            sparks: Sparks::default(),
            blood: Blood::new(crate::random_seed()),
            leaving: Leaving::default(),
            fps_shown: (0, Instant::now()),
            friend_kept: Instant::now(),
            talk_news: Vec::new(),
            news_stale: true,
            uniques_lying: usize::MAX, // none rings before the first tick
            address: options.kept.address.clone(),
            save_file: None,
            save_failed: false,
            seed: options.seed,
            pending_area: None,
            pending_place: None,
            descend: options.descend,
            free_camera,
            cursor_square: None,
            hover: None,
            hover_monster: None,
            panel_open: false,
            stash_open: false,
            pit: None,
            gold_square: (0, 0),
            stash: None,
            inventory_open: false,
            gold_split: None,
            held: None,
            wait_release: false,
            dragging: None,
            hover_item: None,
            hover_object: None,
            hover_way: None,
            shop: None,
            shops: Shops::new(),
            shop_rng: Rng::new(options.seed ^ 0x5809).of_hellfire(hellfire),
            dead: false,
            pressed: None,
            pressed_stat: None,
            button_actions: Vec::new(),
            peaceful: options.peaceful,
            only_bosses: options.only_bosses,
            visited: HashMap::new(),
            speech: None,
            quest_log_open: false,
            hero_stats: false,
            next_rules: Rules::default(),
            go_on: None,
            town_map_shown: false,
            quest_line: 0,
            bounty_told: false,
            resting: None,
            audio: None,
            keep_mouse: options.keep_mouse,
            no_pointer: options.no_pointer,
            sound_log: options.sound_log,
            missing_sounds: HashSet::new(),
            automap_open: false,
            automap_zoom: automap_view::MIN_ZOOM,
            spell: None,
            spell_list_open: false,
            spell_book_open: false,
            spell_page: 0,
            hotkeys: Hotkeys::default(),
            choosing: None,
            portal_from: None,
            autocast: options.autocast,
            debug_hover: options.hover,
            notice: None,
            refusal: None,
            sandbox,
            sandbox_origin: start - size * 0.5,
            clock: FixedTimestep::new(),
            camera: Camera::new(start),
            input: Input::with_keys(&options.kept.play.keys),
            modifiers: ModifiersState::empty(),
            gamepad: Gamepad::default(),
            pad_play: PadPlay::default(),
            focused: true,
            stats: FrameStats::new(),
            opened: Instant::now(),
            last_frame: None,
            next_deadline: None,
            world_batch: SpriteBatch::new(),
            overlay_batch: SpriteBatch::new(),
            debug_batch: SpriteBatch::new(),
            console_batch: SpriteBatch::new(),
            visible: Vec::new(),
            light_map: LightMap::new(0),
            light_field: LightField::new(),
            afterglow: afterglow::Afterglow::default(),
            error: None,
            report: None,
            options,
        };
        app.spell = app
            .world
            .player
            .stats
            .spell_choices()
            .into_iter()
            .find(|c| c.1 == Source::Known);
        if let Some(spell) = app.autocast {
            app.spell = Some((spell, Source::Known));
        }
        app.arrived();
        app.autopilot();
        if app.options.battle {
            app.prepare_battle();
        }
        Ok(app)
    }

    /// Plays Hellfire instead of Diablo, or the other way around: the menus
    /// open again, with the other game's files behind them.
    fn change_game(&mut self, event_loop: &ActiveEventLoop) {
        if let Err(e) = self.open_other_game() {
            log::error!("{e}");
            if let Some(menu) = &mut self.menu {
                menu.tell("THE OTHER GAME CANNOT BE OPENED");
            }
            return;
        }
        // Everything on the screen comes from the other files now.
        if let Some(Graphics { window, gpu, .. }) = self.graphics.take() {
            match self.load_graphics(window, gpu) {
                Ok(graphics) => self.graphics = Some(graphics),
                Err(e) => {
                    self.error = Some(e);
                    event_loop.exit();
                }
            }
        }
    }

    /// The part of it without the graphics.
    fn open_other_game(&mut self) -> Result<(), String> {
        let options = Options {
            hellfire: !self.hellfire(),
            keep_game: Some(!self.hellfire()),
            ..self.options.clone()
        };
        let from_launcher = self.is_launcher();
        let mut next = App::with_game(options).map_err(|e| e.to_string())?;
        let graphics = self.graphics.take();
        self.hand_on(&mut next);
        next.graphics = graphics;
        // From the launcher the chosen game begins with its title (after
        // its logo, which starts the music).
        let menu = next.menus(if from_launcher {
            Menu::with_title
        } else {
            Menu::new
        });
        next.menu = Some(menu);
        *self = next;
        self.save_settings();
        if !from_launcher {
            self.start_music();
        }
        Ok(())
    }

    /// Whether the launcher is open: the game isn't chosen yet.
    pub(super) fn is_launcher(&self) -> bool {
        self.menu.as_ref().map(Menu::screen) == Some(d1_ui::menu::Screen::Launcher)
    }

    /// Creates the window, the GPU connection and uploads the sprites.
    fn create_graphics(&mut self, event_loop: &ActiveEventLoop) -> Result<Graphics, String> {
        let (w, h) = self.settings.windowed_size;
        let attributes = Window::default_attributes()
            .with_title(match self.menu {
                Some(_) => MENU_TITLE.to_string(),
                None => window_title(&self.world),
            })
            .with_inner_size(PhysicalSize::new(w, h))
            .with_window_icon(crate::system::window_icon())
            // Shown once it is black: an empty window would flash white.
            .with_visible(false);
        let attributes = if self.options.out_of_sight {
            out_of_sight(attributes)
        } else {
            attributes
        };
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .map_err(|e| format!("cannot create window: {e}"))?,
        );
        apply_window_mode(&window, &self.settings);
        let size = window.inner_size();
        let mut gpu =
            Gpu::new(window.clone(), size.width, size.height).map_err(|e| e.to_string())?;
        gpu.set_vsync(self.settings.vsync);
        gpu.show_black();
        window.set_visible(true);
        gpu.show_black();
        log::info!("Graphics: {}, {size:?}", gpu.adapter_name);

        self.load_graphics(Some(window), gpu)
    }

    /// Uploads all the pictures of the game.
    fn load_graphics(&mut self, window: Option<Arc<Window>>, gpu: Gpu) -> Result<Graphics, String> {
        let mut sprites = SpriteRenderer::new(&gpu);
        blood_shapes::load(&sprites, &gpu, crate::random_seed());
        // Things needed everywhere first: fonts, panels, items and the demo
        // monsters. Then the hero, replaced when another game starts, and
        // the current area's graphics, replaced when the hero changes area.
        let debug_font = DebugFont::new(&mut sprites, &gpu).map_err(|e| e.to_string())?;
        let plain_font = PlainFont::new(&mut sprites, &gpu).map_err(|e| e.to_string())?;
        let fonts = Fonts::load(&mut self.assets, &mut sprites, &gpu)?;
        let talk_marks = TalkMarks::load(&mut self.assets, &mut sprites, &gpu)?;
        let panel = PanelArt::load(&mut self.assets, &mut sprites, &gpu)?;
        let wear_icons = WearIcons::load(&mut self.assets, &mut sprites, &gpu)?;
        let character = CharacterArt::load(&mut self.assets, &mut sprites, &gpu)?;
        let spell_book = SpellBookArt::load(&mut self.assets, &mut sprites, &gpu)?;
        let quest_log = QuestLogArt::load(&mut self.assets, &mut sprites, &gpu)?;
        let town_map = if self.hellfire() {
            d1_ui::TownMapArt::load(&mut self.assets, &mut sprites, &gpu)
                .map_err(|e| log::warn!("no picture of the Cathedral Map: {e}"))
                .ok()
        } else {
            None
        };
        let boxes = BoxArt::load(&mut self.assets, &mut sprites, &gpu)?;
        let cursors = Cursors::load(&mut self.assets)?;
        let game_menu = GameMenuArt::load(&mut self.assets, &mut sprites, &gpu)?;
        let menu = MenuArt::load(&mut self.assets, &mut sprites, &gpu)?;
        let items = ItemSprites::load(&mut self.assets, &mut sprites, &gpu)?;
        let missiles = MissileSprites::load(&mut self.assets, &mut sprites, &gpu)?;

        let mut monsters = Vec::new();
        let mut recolors = Vec::new();
        let mut next_row = item_view::RECOLOR_TABLES + 1;
        'load: for (name, trn) in MONSTERS {
            // A recolored monster gets its own recolor table (its TRN). The
            // sprite itself is stored once.
            let recolor = match trn {
                Some(trn) if next_row < RECOLORS => {
                    recolors.push((next_row, trn.to_string()));
                    next_row += 1;
                    next_row as u8 - 1
                }
                _ => 0,
            };
            let animation = match self.assets.animation(name, None) {
                Ok(animation) => animation,
                Err(e) => {
                    log::warn!("skipping {name}: {e}");
                    continue;
                }
            };
            let mut directions = Vec::new();
            for group in &animation.groups {
                let mut frames = Vec::new();
                for image in group {
                    match sprites.add_image(&gpu, image) {
                        Ok(handle) => frames.push(handle),
                        Err(e) => {
                            log::warn!("{e}; not loading {name} and later monsters");
                            break 'load;
                        }
                    }
                }
                directions.push(frames);
            }
            let first = &animation.groups[0][0];
            monsters.push(WalkSprites {
                directions,
                size: (first.width, first.height),
                recolor,
            });
        }

        let hero_mark = sprites.atlas_mark();
        let hero = &self.world.player.stats;
        let player = load_hero(&mut self.assets, &mut sprites, &gpu, hero)?;
        let area_mark = sprites.atlas_mark();
        let area = AreaSprites::load(&mut self.assets, &self.world, &mut sprites, &gpu, next_row)?;
        let all = all_recolors(&recolors, &area);
        set_palettes(
            &mut self.assets,
            (&sprites, &gpu),
            &self.world,
            self.settings.gamma,
            &all,
        )?;
        Ok(Graphics {
            classic: OffscreenTarget::new(&gpu, CLASSIC_SIZE),
            glow: Glow::new(&gpu),
            blitter: Blitter::new(&gpu),
            window,
            gpu,
            sprites,
            debug_font,
            plain_font,
            fonts,
            talk_marks,
            panel,
            wear_icons,
            character,
            spell_book,
            quest_log,
            town_map,
            boxes,
            cursors,
            game_menu,
            menu,
            hero_mark,
            player,
            other_looks: HashMap::new(),
            items,
            missiles,
            monsters,
            demo_recolors: recolors,
            area_mark,
            area,
        })
    }

    /// One frame: input, logic ticks, drawing, frame pacing.
    fn frame(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let elapsed = self.last_frame.map_or(Duration::ZERO, |last| now - last);
        self.last_frame = Some(now);
        let parts = std::mem::take(&mut self.parts);
        if !elapsed.is_zero() {
            let finished = FrameTime {
                total: elapsed,
                parts,
            };
            self.stats.record(finished);
            if self.benchmark_over(now, finished) {
                event_loop.exit();
                return;
            }
        }

        self.use_gamepad(elapsed, event_loop);
        self.handle_actions(event_loop);
        self.move_pointer(elapsed);
        self.show_pointer(event_loop);
        self.tell_discord();
        self.animate(elapsed);
        self.appear(elapsed);
        if self.in_interlude() {
            self.interlude_frame(elapsed, event_loop);
            self.limit_fps();
            return;
        }
        if self.menu.is_some() {
            self.menu_frame(elapsed, event_loop);
            self.limit_fps();
            return;
        }
        if self.stands_still() {
            self.use_game_menu_mouse(false, event_loop);
            self.render();
            self.limit_fps();
            return;
        }
        // Playing alone, the game waits while its window isn't in front.
        if !self.focused && self.play.pause_away && self.party.is_none() {
            self.render();
            self.limit_fps();
            return;
        }
        if self.menu_in_front() {
            // Others play on meanwhile.
            self.use_game_menu_mouse(false, event_loop);
            if self.menu.is_some() {
                return; // that was the end of this game
            }
        }
        self.update_cursor();
        self.console_log();

        // The first frames of an area are slow: nothing should jump ahead.
        let passed = match self.appearing {
            Some(_) => elapsed.min(Duration::from_millis(50)),
            None => elapsed,
        };
        let game_time = passed.mul_f32(self.rate());
        for _ in 0..self.clock.advance(game_time) {
            if self.stands_still() || self.in_interlude() || self.menu.is_some() {
                break;
            }
            if self.pending_area.is_some() || self.pending_place.is_some() {
                break; // the rest of this frame's ticks happen in the new area
            }
            self.tick();
        }
        if let Some((area, arrival)) = self.pending_area.take() {
            // (In another's game the host says where the hero goes.)
            if !matches!(self.party, Some(Party::Guest(_))) {
                let picture = LoadingPicture::between(self.world.area, area, arrival);
                self.load_behind(picture, Job::Travel(area, arrival), event_loop);
            }
        }
        if let Some(place) = self.pending_place.take() {
            let picture = LoadingPicture::between(self.world.area, place.area(), place.arrival());
            self.load_behind(picture, Job::Follow(Box::new(place)), event_loop);
        }
        self.parts.logic = now.elapsed();

        self.render();
        self.limit_fps();
    }

    /// One tick of the game.
    fn tick(&mut self) {
        // A quest monster waits for its words to end; the text box
        // closes once its text has scrolled by.
        if let Some(speech) = &self.speech {
            let (said, over) = (speech.voice_is_over(), speech.is_over());
            if said {
                self.words_are_over();
            }
            if over {
                self.leaving.speech = self.speech.take();
            }
        }
        self.parts.ticks += 1;
        if self.friend_kept.elapsed() > KEEP_EVERY {
            self.keep_friend();
        }
        self.refresh_spell();
        // (Nothing can be done while the night goes by.)
        if !self.menu_in_front() && self.resting.is_none() {
            self.handle_mouse();
        }
        self.pad_tick();
        if self.options.battle {
            self.fight();
        } else if let Some(spell) = self.autocast {
            self.auto_cast(spell);
        }
        let direction = if self.benchmark.is_some() {
            // Slowly circle, so the benchmark also covers scrolling.
            let angle = self.sandbox.ticks() as f32 * 0.05;
            (angle.cos() * 0.1, angle.sin() * 0.1)
        } else {
            self.input.camera_direction()
        };
        self.camera.tick(direction);
        self.world.player.stats.immortal = self.options.immortal;
        for event in self.advance_world() {
            self.console_event(&event);
            self.react(event);
        }
        self.console_news();
        self.check_stash();
        self.check_gold();
        self.check_pit();
        self.check_bounty();
        self.check_rest();
        self.check_uniques();
        if std::mem::take(&mut self.news_stale) {
            self.refresh_talk_news();
        }
        self.play_sounds();
        self.sandbox.tick();
    }

    fn toggle_free_camera(&mut self) {
        self.free_camera = !self.free_camera;
        // Start the free camera where the view is now.
        self.camera = Camera::new(self.world.player.interpolated_position(1.0));
    }

    /// Rings when a unique item has dropped.
    fn check_uniques(&mut self) {
        let lying = (self.world.items.iter())
            .filter(|f| f.item.quality == Quality::Unique)
            .count();
        if lying > self.uniques_lying && self.play.unique_sound {
            self.menu_sound("infravis");
        }
        self.uniques_lying = lying;
    }

    /// The talk marks to draw: which townsperson (by index), and "!" for
    /// news or "?" for a bounty to hand in at Cain.
    fn talk_marks(&self) -> Vec<(usize, Mark)> {
        let ready = self.world.bounty_ready();
        (self.world.towners.iter().enumerate())
            .filter_map(|(i, t)| {
                let news = self.talk_news.contains(&i);
                let cain = ready && Townsperson::of(&t.data.name) == Some(Townsperson::Cain);
                let mark = if news {
                    Mark::News
                } else if cain {
                    Mark::Done
                } else {
                    return None;
                };
                Some((i, mark))
            })
            .collect()
    }

    /// Works out again which townspeople have news (see [`World::has_news`]).
    fn refresh_talk_news(&mut self) {
        self.talk_news = if self.world.area == Area::Town {
            (0..self.world.towners.len())
                .filter(|&i| self.world.has_news(i))
                .collect()
        } else {
            Vec::new()
        };
    }

    /// The night at Ogden's: once the HUD comes back the hero is told they
    /// are rested; then it is over.
    fn check_rest(&mut self) {
        let Some((since, told)) = self.resting else {
            return;
        };
        let seconds = since.elapsed().as_secs_f32();
        if seconds >= REST_NIGHT - REST_HUD && !told {
            self.notice = Some((self.world.ticks(), RESTED));
            self.menu_sound("gshrine");
            self.resting = Some((since, true));
        }
        if seconds >= REST_NIGHT {
            self.resting = None;
        }
    }

    /// Tells the player once when Cain's bounty is done.
    fn check_bounty(&mut self) {
        let hero = &self.world.player.stats;
        let done = hero.bounty.as_ref().is_some_and(|b| b.is_done(hero));
        if done && !self.bounty_told && self.classic.is_none() {
            self.notice = Some((self.world.ticks(), BOUNTY_DONE));
            // The shrine sound from the game.
            self.menu_sound("gshrine");
        }
        self.bounty_told = done;
    }

    /// Does what `event` asks for.
    fn react(&mut self, event: WorldEvent) {
        match event {
            WorldEvent::Talk(index) => self.talk(index),
            WorldEvent::OpenStash => self.open_stash(),
            WorldEvent::Travel(area, arrival) => {
                self.pending_area = Some((area, arrival));
            }
            // The level-up button appears on the control panel.
            WorldEvent::LevelUp => {}
            WorldEvent::PlayerDied => {
                self.dead = true;
                if self.party.is_some() {
                    self.drop_held();
                }
                self.close_panels();
                // In the pit the hero wakes in town instead.
                if self.falls_in_pit() {
                    return;
                }
                self.bury_hardcore_hero();
                self.open_game_menu();
            }
            WorldEvent::WaveBegins => self.load_monsters(),
            WorldEvent::Revived => {
                self.dead = false;
                self.close_game_menu();
            }
            WorldEvent::Victory => {
                self.win();
                self.play_ending();
            }
            WorldEvent::PickedUp => {}
            WorldEvent::NoRoom => {
                self.hero_refuses(HeroLine::CantCarryMore);
            }
            WorldEvent::ItemBroke => {
                self.notice = Some((self.world.ticks(), "AN ITEM HAS BROKEN"));
            }
            WorldEvent::Portal => self.take_portal(),
            WorldEvent::Shrine(kind) => {
                self.notice = Some((self.world.ticks(), d1_core::shrine::message(kind)));
            }
            WorldEvent::Read(reading) => match reading.speech() {
                Some(line) => self.show_speech(&line.id),
                None => self.notice = Some((self.world.ticks(), reading.title())),
            },
            WorldEvent::HeroSays(line) => {
                self.hero_says(line);
            }
            WorldEvent::MonsterSays(line) => self.monster_says(line),
            WorldEvent::Sound(file) => {
                let _ = self.play_voice(file);
            }
            WorldEvent::Message(text) => {
                self.notice = Some((self.world.ticks(), text));
            }
            WorldEvent::PaletteChanged => {
                self.reload_palette();
            }
            WorldEvent::ChooseItem(spell) => {
                self.choosing = Some(Choosing::Spell(spell));
                self.inventory_open = true;
                self.spell_book_open = false;
                self.notice = Some((self.world.ticks(), "CLICK AN ITEM IN THE INVENTORY"));
            }
        }
    }

    /// Lets `elapsed` go by for what moves on panels and menus, also while
    /// the game stands still.
    fn animate(&mut self, elapsed: Duration) {
        // After a long frame (a level was loaded) nothing should have
        // happened unseen.
        let seconds = if self.play.animations {
            elapsed.as_secs_f32().min(0.05)
        } else {
            f32::INFINITY
        };
        if let Some(menu) = &mut self.game_menu {
            menu.animate(seconds, true);
        }
        let leaving = &mut self.leaving;
        if let Some(menu) = &mut leaving.menu {
            menu.animate(seconds, false);
        }
        leaving.menu.take_if(|menu| menu.is_gone());
        if self.menu.is_some() {
            return;
        }
        // A shop waits out of sight while somebody talks.
        let talking = self.speech.is_some();
        if let Some(shop) = &mut self.shop {
            shop.animate(seconds, !talking);
        }
        if let Some(shop) = &mut leaving.shop {
            shop.animate(seconds, false);
        }
        leaving.shop.take_if(|shop| shop.is_gone());
        if let Some(speech) = &mut self.speech {
            speech.animate(seconds, true);
        }
        if let Some(speech) = &mut leaving.speech {
            speech.animate(seconds, false);
        }
        leaving.speech.take_if(|speech| speech.is_gone());
        let usable = !self.menu_in_front() && self.held.is_none() && self.shop.is_none();
        let wanted = Wanted {
            character: self.panel_open,
            stash: self.stash_open,
            quests: self.quest_log_open,
            inventory: self.inventory_open,
            book: self.spell_book_open,
            spells: self.spell_list_open,
            names: self.names_wanted(),
            chat: self.chat.is_open(),
            pause: self.paused,
            pointed: self
                .ui_cursor()
                .filter(|_| usable)
                .and_then(|p| self.panel_spot(p)),
        };
        self.motion.step(seconds, &self.world.player.stats, &wanted);
        let passed = elapsed.as_secs_f32().min(0.05);
        let animated = self.play.animations;
        let slides = animated || self.classic.is_some();
        let for_console = if slides { passed } else { f32::INFINITY };
        self.motion
            .step_console(self.console.is_open(), for_console);
        if !self.play.exp_text {
            self.exp_texts.clear();
        } else if self.game_menu.is_none() && !self.paused {
            self.exp_texts.step(passed, animated, &self.world);
        }
        if !self.stands_still() {
            self.sparks.wait(passed);
            self.blood.wait(passed);
        }
        if self.play.monster_life {
            let pointed = self.hover_monster;
            self.life_bars.step(passed, animated, &self.world, pointed);
        } else {
            self.life_bars.clear();
        }
    }

    /// True while the player holds Alt to see the names of the items on the
    /// ground, and nothing else is in front of them.
    fn names_wanted(&self) -> bool {
        (self.modifiers.alt_key() || self.world.searching > 0)
            && self.focused
            && !self.dead
            && !self.menu_in_front()
            && self.shop.is_none()
            && self.speech.is_none()
            && !self.spell_list_open
    }

    /// The names of the items on the ground and where they are on the UI.
    fn item_names(&self) -> Vec<ItemName> {
        let Some(g) = &self.graphics else {
            return Vec::new();
        };
        let screen = g.gpu.size();
        let (view, _) = self.world_view(screen, self.clock.alpha());
        let frame = self.settings.ui_frame(screen);
        let classic = self.settings.display_mode == DisplayMode::Classic;
        let place = |p| on_ui(p, &view, &frame, classic);
        item_names::collect(
            &self.world,
            &g.fonts.small,
            place,
            frame.size,
            self.play.plain_names,
        )
    }

    /// Gives the mouse the look that fits what it would do now.
    fn show_pointer(&mut self, event_loop: &ActiveEventLoop) {
        // With a gamepad the mouse isn't used (see `render`), and there is
        // nothing to click on a loading screen or a movie.
        let hidden = self.pad_play.in_use || self.in_interlude();
        let Some(g) = &mut self.graphics else { return };
        let screen = g.gpu.size();
        let (pointer, frame) = if self.menu.is_some() {
            (Some(Pointer::Menu), self.settings.menu_frame(screen))
        } else {
            // An item in hand takes the place of the cursor.
            let empty = self.held.is_none();
            let pointer = empty.then(|| Pointer::in_game(self.choosing));
            (pointer, self.settings.ui_frame(screen))
        };
        let pointer = pointer.filter(|_| !hidden);
        if let Some(window) = &g.window {
            g.cursors.show(window, event_loop, pointer, frame.scale());
        }
    }

    /// Discord shows what the player is doing, unless turned off.
    fn tell_discord(&mut self) {
        let hero = &self.world.player.stats;
        let status = if self.menu.is_some() {
            Status::Menu
        } else {
            Status::Playing {
                level: hero.level,
                class: hero.class.class,
                difficulty: self.world.quests.difficulty,
                area: self.world.area,
                wave: self.world.pit.map_or(0, |pit| pit.wave),
            }
        };
        let shown = self.play.discord && self.benchmark.is_none();
        self.discord.show(shown.then_some(status));
    }

    /// One frame of the menus: time, clicks and drawing.
    fn menu_frame(&mut self, elapsed: Duration, event_loop: &ActiveEventLoop) {
        // After Diablo the friends' game goes on behind the question.
        self.play_on_meanwhile(elapsed);
        if let Some(place) = self.pending_place.take() {
            let picture = LoadingPicture::between(self.world.area, place.area(), place.arrival());
            self.load_behind(picture, Job::Follow(Box::new(place)), event_loop);
            return;
        }
        self.look_for_answer(event_loop);
        self.look_for_update();
        self.look_for_games();
        if self.game_menu.is_some() {
            self.use_game_menu_mouse(true, event_loop);
            if let Some(menu) = &mut self.menu {
                menu.advance(elapsed.as_secs_f32());
            }
            self.render_menu();
            return;
        }
        let clicked = self.input.take_click();
        self.input.take_right_click();
        let point = self.graphics.as_ref().and_then(|g| {
            let frame = self.settings.menu_frame(g.gpu.size());
            self.input.cursor().map(|p| frame.point(p))
        });
        if let Some(menu) = &mut self.menu {
            menu.advance(elapsed.as_secs_f32());
            if let Some(point) = point {
                menu.hover(point);
            }
            if clicked && let Some(point) = point {
                let event = menu.click(point);
                self.handle_menu_event(event, event_loop);
            }
        }
        self.render_menu();
    }

    /// Gives the menus a key that went down, with the `text` it types.
    fn use_menu_key(
        &mut self,
        key: KeyCode,
        text: Option<&str>,
        repeat: bool,
        event_loop: &ActiveEventLoop,
    ) {
        let key = match key {
            KeyCode::ArrowUp => MenuKey::Up,
            KeyCode::ArrowDown => MenuKey::Down,
            KeyCode::Backspace => MenuKey::Backspace,
            KeyCode::Delete => MenuKey::Delete,
            // Held down, these would run through several screens.
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape if repeat => return,
            KeyCode::Enter | KeyCode::NumpadEnter => MenuKey::Enter,
            KeyCode::Escape => MenuKey::Escape,
            _ => match text.and_then(|t| t.chars().next()) {
                Some(c) if !c.is_control() => MenuKey::Type(c),
                _ => return,
            },
        };
        if let Some(menu) = &mut self.menu {
            let event = menu.key(key);
            self.handle_menu_event(event, event_loop);
        }
    }

    fn handle_menu_event(&mut self, event: MenuEvent, event_loop: &ActiveEventLoop) {
        use MenuEvent::{Host, Join, Load, Start, StartOver};
        if matches!(
            event,
            Load(_) | StartOver(..) | Start(..) | Host(..) | Join(..)
        ) {
            self.set_classic(self.menu.as_ref().is_some_and(Menu::classic));
        }
        match event {
            MenuEvent::Nothing => {}
            MenuEvent::Moved => self.menu_sound("menu_move"),
            MenuEvent::Chosen => self.menu_sound("menu_select"),
            MenuEvent::Options => {
                self.menu_sound("menu_select");
                self.game_menu = Some(GameMenu::options());
            }
            MenuEvent::Intro => {
                self.menu_sound("menu_select");
                self.play_intro();
            }
            MenuEvent::Credits => {
                self.menu_sound("menu_select");
                let lines = self.assets.credits().unwrap_or_else(|e| {
                    log::warn!("no credits: {e}");
                    NO_CREDITS.map(String::from).to_vec()
                });
                if let Some(menu) = &mut self.menu {
                    menu.show_credits(lines);
                }
            }
            MenuEvent::OtherGame => {
                self.menu_sound("menu_select");
                self.change_game(event_loop);
            }
            MenuEvent::Exit => event_loop.exit(),
            MenuEvent::Launch(hellfire) => {
                // The game chosen opens in this window: the other one's
                // files are opened, then its logo plays and its title shows.
                if hellfire != self.hellfire() {
                    self.change_game(event_loop);
                } else if let Some(menu) = &mut self.menu {
                    menu.show_title();
                }
                if self.menu.as_ref().map(Menu::screen) == Some(d1_ui::menu::Screen::Title) {
                    self.play_opening();
                }
            }
            MenuEvent::Load(file) => {
                self.menu_sound("menu_select");
                let job = Job::Saved(file);
                let picture = self.starting_picture(&job);
                self.load_behind(picture, job, event_loop);
            }
            MenuEvent::StartOver(file, difficulty) => {
                self.menu_sound("menu_select");
                self.next_rules = self.menu.as_ref().map(Menu::rules).unwrap_or_default();
                let job = Job::StartOver(file, difficulty);
                let picture = self.starting_picture(&job);
                self.load_behind(picture, job, event_loop);
            }
            MenuEvent::Delete(file) => {
                self.menu_sound("menu_select");
                self.delete_hero(&file);
            }
            MenuEvent::Host(hero, difficulty) => {
                self.menu_sound("menu_select");
                let job = Job::Host(hero, difficulty);
                let picture = self.starting_picture(&job);
                self.load_behind(picture, job, event_loop);
            }
            MenuEvent::Join(hero, address) => {
                self.menu_sound("menu_select");
                self.start_joining(hero, address);
            }
            MenuEvent::AllGoOn => {
                self.menu_sound("menu_select");
                self.load_behind(LoadingPicture::Game, Job::Harder, event_loop);
            }
            MenuEvent::LeaveFriends => {
                self.menu_sound("menu_select");
                self.leave_game(self.menus(Menu::new));
            }
            MenuEvent::GiveUp => {
                self.menu_sound("menu_select");
                self.joining = None;
            }
            MenuEvent::Start(class, name, difficulty, hardcore) => {
                self.menu_sound("menu_select");
                self.next_rules = self.menu.as_ref().map(Menu::rules).unwrap_or_default();
                let job = Job::NewHero(class, name, difficulty, hardcore);
                let picture = self.starting_picture(&job);
                self.load_behind(picture, job, event_loop);
            }
        }
    }

    /// Goes into a saved hero's game with `start`. One that can't be read
    /// is marked so in the list. Returns whether it worked.
    fn play_saved(
        &mut self,
        file: String,
        start: impl FnOnce(&mut App, String) -> Result<(), String>,
    ) -> bool {
        let Err(e) = start(self, file.clone()) else {
            return true;
        };
        log::error!("{e}");
        if let Some(menu) = &mut self.menu {
            menu.cannot_read(&file);
        }
        self.set_classic(false);
        false
    }

    /// Begins or ends playing the classic game, as the menu says.
    fn set_classic(&mut self, on: bool) {
        let (display, play) = (&mut self.settings, &mut self.play);
        match self.classic.take() {
            Some(classic) if !on => classic.end(display, play),
            None if on => self.classic = Some(ClassicGame::begin(display, play)),
            unchanged => self.classic = unchanged,
        }
    }

    /// Starts a new game with a new hero, in town, and saves it right away,
    /// so that there is always something to go back to.
    fn start_game(
        &mut self,
        class: Class,
        name: String,
        difficulty: Difficulty,
        hardcore: bool,
    ) -> Result<(), String> {
        let mut next = self.new_game(class, difficulty)?;
        next.world.quests.rules = self.next_rules;
        next.world.player.stats.name = name;
        next.world.player.stats.hardcore = hardcore;
        self.play_game(next)?;
        if let Err(e) = self.save_game() {
            self.notice = Some((self.world.ticks(), cannot_save(&e)));
        }
        Ok(())
    }

    /// A game at its very beginning, with the program's options that aren't
    /// about the game.
    fn new_game(&self, class: Class, difficulty: Difficulty) -> Result<App, String> {
        let options = Options {
            menu: false,
            class,
            difficulty,
            hero_level: 1,
            seed: crate::random_seed(),
            area: Area::Town,
            start: None,
            walkers: 0,
            descend: false,
            peaceful: false,
            autocast: None,
            hover: None,
            benchmark: None,
            battle: false,
            ..self.options.clone()
        };
        App::with_game(options).map_err(|e| e.to_string())
    }

    /// Gives `next`, which takes this one's place, the sound, the settings and
    /// what the player is using.
    fn hand_on(&mut self, next: &mut App) {
        next.settings = self.settings.clone();
        next.play = self.play.clone();
        next.address = self.address.clone();
        std::mem::swap(&mut next.discord, &mut self.discord);
        next.audio = self.audio.take();
        next.input = std::mem::take(&mut self.input);
        next.modifiers = self.modifiers;
        next.gamepad = std::mem::take(&mut self.gamepad);
        next.pad_play = std::mem::take(&mut self.pad_play);
        next.focused = self.focused;
        std::mem::swap(&mut next.console, &mut self.console);
        next.dev = self.dev;
        next.classic = self.classic;
        next.keep_mouse = self.keep_mouse;
        next.no_pointer = self.no_pointer;
        next.wait_release = true; // the click on the menu doesn't walk
    }

    /// Goes on with the game `next` instead of this one. The window, the
    /// sound and the settings stay.
    fn play_game(&mut self, mut next: App) -> Result<(), String> {
        next.graphics = self.graphics.take();
        self.hand_on(&mut next);
        *self = next;
        if self.classic.is_some() {
            self.world.make_classic();
        }
        // Debug (--gold): as much as fits in the pack.
        self.world
            .player
            .stats
            .inventory
            .add_gold(self.options.gold);
        if let Some(g) = &mut self.graphics {
            g.load_game(&mut self.assets, &self.world, self.settings.gamma)?;
        }
        self.start_music();
        Ok(())
    }

    /// Leaves the game for `menu`. Saving it is done by then.
    fn leave_game(&mut self, menu: Menu) {
        self.keep_friend();
        self.close_speech();
        self.game_menu = None;
        self.leaving = Leaving::default();
        self.paused = false;
        self.party = None;
        self.chat = Chat::default();
        // The menu says again whether the next game is a classic one.
        self.set_classic(false);
        self.menu = Some(menu);
        if let Some(window) = self.graphics.as_ref().and_then(|g| g.window.as_ref()) {
            window.set_title(MENU_TITLE);
        }
        self.start_music();
    }

    /// Moves the player to `area`, arriving the way `arrival` says, and
    /// swaps in its graphics.
    fn change_area(&mut self, area: Area, arrival: Arrival) -> Result<(), String> {
        let began = Instant::now();
        // The hero comes along.
        self.notice = None;
        if matches!(self.party, Some(Party::Host { .. })) {
            self.close_speech();
            let Some((mut realm, assets)) = self.realm() else {
                return Ok(());
            };
            let id = realm.here.hero_id();
            realm
                .travel(assets, id, area, arrival)
                .map_err(|e| e.to_string())?;
            return self.show_area(began);
        }
        let hero = self.world.player.stats.clone();
        // The quests travel with the hero; the town or dungeon level left
        // counts as visited.
        let mut quests = self.world.quests.clone();
        if !matches!(self.world.area, Area::Quest(_) | Area::Pit) {
            quests.leave(self.world.depth());
        }
        // The pit has its own difficulty; the game's comes back after.
        if let Some(difficulty) = self.difficulty_in(area) {
            quests.difficulty = difficulty;
        }
        // Each trip into the pit brings other monsters.
        let seed = match area {
            Area::Pit => self.seed ^ self.world.ticks().wrapping_mul(0x9e37_79b9_7f4a_7c15),
            _ => self.seed,
        };
        // Levels stay as they were left (like the original in single
        // player): a level seen before is taken back out of `visited`.
        let next = match self.visited.remove(&area) {
            Some(mut world) => {
                world.return_to(arrival);
                world.quests = quests;
                world.arrived();
                world
            }
            None => World::load_with(&mut self.assets, area, arrival, seed, &quests)
                .map_err(|e| e.to_string())?,
        };
        let mut left = std::mem::replace(&mut self.world, next);
        // Whatever was being said there is cut short.
        left.speech_over();
        self.close_speech();
        // The pit is made anew for each trip.
        if left.area == Area::Pit {
            self.left_pit();
        } else {
            self.visited.insert(left.area, left);
        }
        self.world.player.stats = hero;
        if let Arrival::Portal(own) = arrival {
            self.world.arrive_by_portal();
            if self.world.area != Area::Town {
                // Back down: both ends of the portal close.
                self.world.close_portal(own);
                if let Some(town) = self.visited.get_mut(&Area::Town) {
                    town.close_portal(own);
                }
                self.portal_from = None;
            }
        }
        self.show_area(began)
    }

    /// Hellfire builds Na-Krul's room in code; we load it from
    /// `devilutionx.mpq` (see `docs/mechanics/hellfire.md`). Warns if that
    /// file is missing, because then the room, lever and books are missing.
    fn tell_if_na_kruls_room_is_missing(&mut self) {
        let bottom = self.world.area == Area::Dungeon(d1_core::dungeon::MAX_DEPTH);
        let room = self
            .world
            .dungeon
            .as_ref()
            .is_some_and(|d| d.set_piece.is_some());
        if bottom && !room {
            log::warn!("devilutionx.mpq was not found: level 24 has no room for Na-Krul");
            self.notice = Some((self.world.ticks(), "NA-KRUL'S ROOM NEEDS DEVILUTIONX.MPQ"));
        }
    }

    /// The hero has just come to another area (on the way since `began`):
    /// shows it.
    fn show_area(&mut self, began: Instant) -> Result<(), String> {
        self.dead = self.world.player.is_down();
        if self.classic.is_some() {
            self.world.make_classic();
        }
        self.arrived();
        if self.peaceful {
            self.world.clear_monsters();
        } else if self.only_bosses {
            self.world.keep_only_bosses();
        }
        self.tell_if_na_kruls_room_is_missing();
        self.hover_monster = None;
        self.life_bars.clear();
        self.exp_texts.clear();
        self.sparks.clear();
        self.close_speech();
        self.hover = None;
        let start = self.world.player.interpolated_position(1.0);
        self.camera = Camera::new(start);
        self.sandbox_origin = start - self.sandbox.size * 0.5;
        if let Some(g) = &mut self.graphics {
            g.load_area(&mut self.assets, &self.world, self.settings.gamma)?;
        }
        log::info!(
            "Entering {} at {:?} (ready in {} ms)",
            self.world.area.name(),
            self.world.player.square(),
            began.elapsed().as_millis()
        );
        self.start_music();
        self.autopilot();
        self.keep_friend();
        Ok(())
    }

    /// Just arrived in the current area: entering a dungeon level marks it
    /// visited (the shops' item level follows the deepest one), entering
    /// town restocks the shops.
    fn arrived(&mut self) {
        let hero = &mut self.world.player.stats;
        match self.world.area {
            Area::Dungeon(depth) => hero.deepest_level = hero.deepest_level.max(depth),
            Area::Town => {
                self.shops.restock(hero, &mut self.shop_rng);
                if self.party.is_some() {
                    self.shops.stock_for_friends(&mut self.shop_rng);
                }
            }
            Area::Quest(_) | Area::Pit => {}
        }
        self.uniques_lying = (self.world.items.iter())
            .filter(|f| f.item.quality == Quality::Unique)
            .count();
        self.news_stale = true;
        self.close_shop();
    }

    /// The player reached townsperson `index`: a quest event if one is
    /// due, otherwise their greeting and their menu (Pepin heals first,
    /// for free).
    fn talk(&mut self, index: usize) {
        let Some(who) = self
            .world
            .towners
            .get(index)
            .and_then(|t| Townsperson::of(&t.data.name))
        else {
            return;
        };
        // The grave keeper has no voice: his menu opens at once.
        if who == Townsperson::GraveKeeper {
            self.shop = Some(Store::new(Keeper::Grave, self.town_view()));
            self.close_panels();
            return;
        }
        let talk = self.world.talk_with(index);
        self.answer(who, talk);
        self.news_stale = true;
    }

    /// Shows what townsperson `who` has told the hero.
    fn answer(&mut self, who: Townsperson, talk: Talk) {
        match talk {
            Talk::Says(id) => self.show_speech(id),
            Talk::Menu(greeting) => {
                self.greet(greeting);
                let Some(keeper) = Keeper::of(who) else {
                    return;
                };
                if keeper == Keeper::Healer {
                    let hero = &mut self.world.player.stats;
                    hero.life = hero.max_life;
                }
                self.shop = Some(Store::new(keeper, self.town_view()));
                self.close_panels();
            }
            Talk::Hero(line) => {
                self.hero_says(line);
            }
            Talk::Moo(sound, line) => match line {
                Some(line) => {
                    self.hero_says(line);
                }
                None => {
                    let _ = self.play_voice(&speech::speech(sound).voice.path(self.class()));
                }
            },
            Talk::Nothing => {}
        }
    }

    /// True if it is Hellfire that is played, not Diablo.
    fn hellfire(&self) -> bool {
        self.assets.have_hellfire()
    }

    /// The hero's class (whose voice speaks the hero's lines).
    fn class(&self) -> Class {
        self.world.player.stats.class.class
    }

    /// Plays the voice file `path` (stopping any voice before it). Returns
    /// how long it lasts in seconds (0 if it can't be read).
    fn play_voice(&mut self, path: &str) -> f32 {
        let wav = match self.assets.read(path).map(|bytes| Wav::parse(&bytes)) {
            Ok(Ok(wav)) => wav,
            Ok(Err(e)) => {
                log::warn!("{path}: {e}");
                return 0.0;
            }
            Err(e) => {
                log::warn!("{path}: {e}");
                return 0.0;
            }
        };
        if let Some(audio) = &mut self.audio {
            audio.play_voice(&wav, echo::is_there(path));
        }
        wav.seconds()
    }

    /// Makes sure sound `file` is decoded and kept for playing. False if
    /// there's no sound output or the file can't be read.
    fn load_sound(&mut self, file: &str) -> bool {
        let Some(audio) = &mut self.audio else {
            return false;
        };
        if audio.has(file) {
            return true;
        }
        if self.missing_sounds.contains(file) {
            return false;
        }
        match self.assets.read(file).map(|bytes| Wav::parse(&bytes)) {
            Ok(Ok(wav)) => {
                audio.load(file, &wav);
                true
            }
            Ok(Err(e)) => {
                log::warn!("{file}: {e}");
                self.missing_sounds.insert(file.to_string());
                false
            }
            Err(e) => {
                log::warn!("{file}: {e}");
                self.missing_sounds.insert(file.to_string());
                false
            }
        }
    }

    /// Plays effect `file`, heard at `at` (`None`: in the middle at full
    /// loudness). `once`: not while it's still playing.
    fn play_sound(&mut self, file: &str, at: Option<GridPos>, once: bool) {
        let hero = self.world.player.square();
        let heard = match at {
            Some(at) => sound::loudness(hero, at),
            None => Some(sound::Loudness {
                decibels: 0.0,
                pan: 0.0,
            }),
        };
        let played = match heard {
            Some(l) if self.load_sound(file) => self
                .audio
                .as_mut()
                .is_some_and(|a| a.play_effect(file, l.decibels, l.pan, once)),
            _ => false,
        };
        if self.sound_log {
            let place = at.map_or("here".to_string(), |(x, y)| format!("{x},{y}"));
            let how = match heard {
                Some(l) => format!("{:+.1} dB, pan {:+.2}", l.decibels, l.pan),
                None => "too far".to_string(),
            };
            let what = if played { "played" } else { "held" };
            log::info!("sound {file} at {place}: {how}, {what}");
        }
    }

    /// Plays what the world heard this tick.
    fn play_sounds(&mut self) {
        if let Some(audio) = &mut self.audio {
            let wanted = self.play.echo;
            audio.set_echo(echo::of_place(&self.world).filter(|_| wanted));
        }
        let steps = sound::sound_tables().effect("walk");
        for heard in self.world.take_sounds() {
            let step = steps.is_some_and(|e| e.files.contains(&heard.file));
            if step && !self.play.footsteps {
                continue;
            }
            self.play_sound(&heard.file, heard.at, heard.once);
        }
    }

    /// Starts the area's or the menus' music (fading out what played before; nothing
    /// changes if it's the same track).
    fn start_music(&mut self) {
        self.play_music(match self.menu {
            Some(_) => Music::Title,
            None => self.world.music(),
        });
    }

    fn play_music(&mut self, music: Music) {
        let file = sound::sound_tables().music_file(music).to_string();
        let loaded = self.load_sound(&file);
        if let Some(audio) = &mut self.audio
            && loaded
        {
            audio.play_music(&file);
        }
        if self.sound_log {
            log::info!("music {file}");
        }
    }

    /// The sound of `item` being moved in or used from the inventory.
    fn inventory_sound(&mut self, item: &Item) {
        if let Some(sounds) = sound::item_sounds(item) {
            let id = sounds.inventory.clone();
            if let Some(effect) = sound::sound_tables().effect(&id)
                && let Some(file) = effect.files.first()
            {
                let file = file.clone();
                self.play_sound(&file, None, false);
            }
        }
    }

    /// Scrolls the words of line `id` through a text box, in step with its
    /// voice.
    fn show_speech(&mut self, id: &str) {
        let line = speech::speech(id);
        let voice = line.voice.path(self.class());
        let seconds = self.play_voice(&voice);
        // The original's words, or our own if its program isn't there.
        let speaker = match line.speaker.as_str() {
            "Hero" => self.hero_name(),
            name => name.to_string(),
        };
        let text = self.assets.spoken_text(&voice).unwrap_or(&line.text);
        self.chat.keep(&speaker, text);
        if let Some(g) = &self.graphics {
            let metrics = g.fonts.medium.metrics();
            self.speech = Some(SpeechBox::new(text, seconds, metrics));
        }
    }

    /// Closes the open shop, if there is one.
    fn close_shop(&mut self) {
        if let Some(shop) = self.shop.take() {
            self.leaving.shop = Some(shop);
        }
    }

    /// Closes the side panels and the spell list.
    fn close_panels(&mut self) {
        self.inventory_open = false;
        self.stash_open = false;
        self.panel_open = false;
        self.quest_log_open = false;
        self.spell_book_open = false;
        self.spell_list_open = false;
    }

    /// The hero says `line`: heard, and shown in the corner for a while.
    /// Returns how many seconds it takes.
    fn hero_says(&mut self, line: HeroLine) -> f32 {
        let seconds = self.play_voice(&line.voice(self.class()));
        self.chat.speak(&self.hero_name(), line.text());
        seconds
    }

    /// The hero says why something can't be done. Clicking again and again
    /// doesn't make them begin again before they are through.
    fn hero_refuses(&mut self, line: HeroLine) {
        let now = Instant::now();
        if self.refusal.is_some_and(|(l, end)| l == line && now < end) {
            return;
        }
        let seconds = self.hero_says(line);
        self.refusal = Some((line, now + Duration::from_secs_f32(seconds.max(1.0))));
    }

    /// The hero's name; a hero without one is called like their class.
    fn hero_name(&self) -> String {
        let hero = &self.world.player.stats;
        match hero.name.as_str() {
            "" => hero.class.name.to_string(),
            name => name.to_string(),
        }
    }

    /// Somebody in town greets the hero with line `id`, while their menu
    /// opens.
    fn greet(&mut self, id: &str) {
        let line = speech::speech(id);
        let voice = line.voice.path(self.class());
        let _ = self.play_voice(&voice);
        match self.assets.spoken_text(&voice) {
            Some(text) => self.chat.speak(&line.speaker, text),
            // Our summaries tell about it: "Gillian greets you."
            None => self.chat.add(None, line.text.clone()),
        }
    }

    /// Closes the text box and stops its voice (a quest monster that
    /// waited for its words to end may act).
    fn close_speech(&mut self) {
        if let Some(speech) = self.speech.take() {
            self.leaving.speech = Some(speech);
            if let Some(audio) = &mut self.audio {
                audio.stop_voice();
            }
        }
        self.words_are_over();
    }

    /// What was being said is over (a quest monster may wait for that).
    fn words_are_over(&mut self) {
        self.world.speech_over();
        if let Some(Party::Guest(guest)) = &mut self.party {
            guest.speech_over();
        }
    }

    /// The player stepped into a town portal: from a dungeon level to town,
    /// or from town back down to the level it was opened on.
    fn take_portal(&mut self) {
        let own = Arrival::Portal(self.world.hero_id());
        match self.world.area {
            Area::Town => {
                if let Some(area) = self.portal_from {
                    self.pending_area = Some((area, own));
                }
            }
            area => {
                self.portal_from = Some(area);
                self.pending_area = Some((Area::Town, own));
            }
        }
    }

    /// Casts the current spell toward `square` (a right click in the
    /// world). Says why when it can't.
    fn cast_at(&mut self, square: GridPos) {
        // Aim at the monster under the mouse rather than the square.
        let target = self
            .hover_monster
            .and_then(|id| self.world.monsters.get(id))
            .map_or(square, |m| m.square);
        self.cast_spell(target);
    }

    /// Casts the current spell at `target`, or says why not.
    fn cast_spell(&mut self, target: GridPos) {
        let Some((spell, source)) = self.spell else {
            let how = if self.pad_play.in_use {
                "PRESS Y TO CHOOSE A SPELL"
            } else {
                "CHOOSE A SPELL FIRST"
            };
            self.notice = Some((self.world.ticks(), how));
            self.hero_refuses(HeroLine::NoSpellReady);
            return;
        };
        let line = match self.cast(spell, source, target) {
            Ok(()) => return,
            Err(CastError::NoMana) => HeroLine::NotEnoughMana,
            Err(CastError::NotInTown) => HeroLine::CantCastHere,
            Err(CastError::NoFriend) => {
                self.notice = Some((self.world.ticks(), "THERE IS NOBODY TO HELP THERE"));
                return;
            }
            Err(CastError::NotYet) => HeroLine::CantCastYet,
            Err(CastError::NotReady) if self.world.player.is_down() => return,
            Err(CastError::NotReady) if source == Source::Known => HeroLine::CantCastYet,
            Err(CastError::NotReady) => {
                // A used-up scroll or empty staff: forget it.
                if matches!(source, Source::Scroll(_)) {
                    self.spell = None;
                }
                HeroLine::NoSpellReady
            }
        };
        self.hero_refuses(line);
    }

    /// An item was clicked while a spell waits for one (Identify, repair,
    /// recharge): applies it. Returns true if the click was used.
    fn apply_to_item(&mut self, spot: Spot) -> bool {
        let Some(choosing) = self.choosing.take() else {
            return false;
        };
        let now = self.world.ticks();
        let hero = &mut self.world.player.stats;
        let level = hero.level;
        let item = match spot {
            Spot::Body(slot) => hero.inventory.body_mut(slot),
            Spot::Grid(cell) => match hero.inventory.grid_item_at(cell) {
                Some(index) => hero.inventory.grid_mut(index),
                None => None,
            },
            Spot::Belt(slot) => hero.inventory.belt_mut(slot),
        };
        let Some(item) = item else {
            return true;
        };
        let rng = &mut self.shop_rng;
        let spell = match choosing {
            Choosing::Spell(spell) => spell,
            Choosing::Oil(oil, from) => {
                if item.put_on(oil, rng) {
                    self.use_up_oil(oil, from);
                } else {
                    self.notice = Some((now, "THAT DOES NOTHING FOR IT"));
                }
                return true;
            }
        };
        let destroyed = match spell {
            Spell::Identify => {
                item.identified = true;
                false
            }
            Spell::ItemRepair => !spells::repair_skill(item, level, rng),
            Spell::StaffRecharge => {
                spells::recharge_skill(item, level, rng);
                false
            }
            _ => false,
        };
        if destroyed {
            match spot {
                Spot::Body(slot) => {
                    hero.inventory.take_from_body(slot);
                }
                Spot::Grid(cell) => {
                    if let Some(index) = hero.inventory.grid_item_at(cell) {
                        hero.inventory.take_from_grid(index);
                    }
                }
                Spot::Belt(slot) => {
                    hero.inventory.take_from_belt(slot);
                }
            }
            self.notice = Some((now, "THE ITEM CRUMBLES AWAY"));
        }
        hero.update_gear();
        true
    }

    /// The `oil` that lay at `from` has been put on something.
    fn use_up_oil(&mut self, oil: Oil, from: Place) {
        let things = &mut self.world.player.stats.inventory;
        match from {
            Place::Grid(i)
                if things
                    .grid()
                    .get(i)
                    .is_some_and(|g| g.item.oil == Some(oil)) =>
            {
                things.take_from_grid(i);
            }
            Place::Belt(i) if things.belt(i).is_some_and(|item| item.oil == Some(oil)) => {
                things.take_from_belt(i);
            }
            _ => {}
        }
        self.world.player.stats.update_gear();
    }

    /// A right click on an inventory book, scroll or oil: a book is read (the
    /// spell is learned or gets better); a scroll becomes the right-click
    /// spell, cast at once if it needs no target. Returns true if it was
    /// one.
    fn read_item(&mut self, place: Place) -> bool {
        let bag = &self.world.player.stats.inventory;
        let item = match place {
            Place::Grid(i) => bag.grid().get(i).map(|g| g.item.clone()),
            Place::Belt(i) => bag.belt(i).cloned(),
            Place::Body(_) => None,
        };
        let Some(item) = item else {
            return false;
        };
        if let Some(oil) = item.oil {
            self.inventory_sound(&item);
            self.choosing = Some(Choosing::Oil(oil, place));
            self.inventory_open = true;
            self.notice = Some((self.world.ticks(), "CLICK AN ITEM IN THE INVENTORY"));
            return true;
        }
        if item.data().misc == Some(d1_core::item_data::Misc::Note) {
            self.inventory_sound(&item);
            if let Some(line) = d1_core::world::Reading::CryptNote.speech() {
                self.show_speech(&line.id);
            }
            return true;
        }
        if self.put_to_use(place, &item) {
            return true;
        }
        let Some(spell) = item.spell.and_then(Spell::from_index) else {
            return false;
        };
        let hero = &mut self.world.player.stats;
        match item.data().misc {
            Some(d1_core::item_data::Misc::Book) => {
                if !hero.can_use(&item) {
                    self.hero_says(HeroLine::CantUseYet);
                } else if hero.read_book(&item) {
                    if let Place::Grid(i) = place {
                        hero.inventory.take_from_grid(i);
                    }
                    self.inventory_sound(&item);
                    if self.spell.is_none() {
                        self.spell = Some((spell, Source::Known));
                    }
                }
                true
            }
            Some(d1_core::item_data::Misc::Scroll) => {
                self.inventory_sound(&item);
                self.spell = Some((spell, Source::Scroll(place)));
                let at = self.world.player.square();
                self.cast_at(at);
                true
            }
            Some(d1_core::item_data::Misc::TargetedScroll | d1_core::item_data::Misc::Rune) => {
                self.spell = Some((spell, Source::Scroll(place)));
                self.notice = Some((self.world.ticks(), "RIGHT CLICK TO CAST"));
                true
            }
            _ => false,
        }
    }

    /// A right click on the rune bomb or the cathedral map: the hero lays it
    /// down if they stand where it opens something. Returns true if it was
    /// one of the two.
    fn put_to_use(&mut self, place: Place, item: &Item) -> bool {
        if !matches!(item.data().id.as_str(), "rune_bomb" | "cathedral_map") {
            return false;
        }
        if !self.world.opens_way(item) {
            let has_picture = self.graphics.as_ref().is_some_and(|g| g.town_map.is_some());
            if item.data().id == "cathedral_map" && has_picture {
                // Not at the grave: it is looked at.
                self.town_map_shown = true;
            } else {
                self.notice = Some((self.world.ticks(), "IT IS OF NO USE HERE"));
            }
            return true;
        }
        if self.held.is_none()
            && let Place::Grid(index) = place
        {
            self.held = Some(self.world.player.stats.inventory.take_from_grid(index));
            self.drop_held();
        }
        true
    }

    /// With `--autocast`: when free, casts `spell` at the nearest monster
    /// in sight (mana is topped up: this is for looking at spells).
    fn auto_cast(&mut self, spell: Spell) {
        if !self.world.player.is_free() || self.dead || !self.world.hero_can_act() {
            return;
        }
        let at = self.world.player.square();
        let target = self
            .world
            .monsters
            .iter()
            .map(|(_, m)| m)
            .filter(|m| m.is_alive() && !m.hidden && self.world.vision.is_visible(m.square))
            .min_by_key(|m| d1_core::monster::distance(m.square, at))
            .map(|m| m.square);
        // Nobody in sight: straight ahead, to see the spell anyway.
        let facing = self.world.player.facing();
        let ahead = (0..6).fold(at, |p, _| d1_core::path::step(p, facing));
        let hero = &mut self.world.player.stats;
        hero.mana = hero.max_mana;
        let _ = self
            .world
            .cast(spell, Source::Known, target.unwrap_or(ahead));
    }

    /// With `--descend`: heads for the down stairs.
    fn autopilot(&mut self) {
        if !self.descend {
            return;
        }
        if let Some(&(square, _)) = self.world.stairs.iter().find(|s| s.1 == Stairs::Down) {
            self.world.walk_to(square);
        }
    }

    /// Applies the actions of keys pressed since the last frame.
    fn handle_actions(&mut self, event_loop: &ActiveEventLoop) {
        let buttons = std::mem::take(&mut self.button_actions);
        for action in self.input.take_pressed().into_iter().chain(buttons) {
            let s = &mut self.settings;
            match action {
                // Esc closes what is open first, then leaves the game.
                Action::Quit if self.speech.is_some() => self.close_speech(),
                Action::Quit if self.stash_open => self.stash_open = false,
                Action::Quit if self.quest_log_open => self.quest_log_open = false,
                Action::ToggleHeroStats if self.classic.is_some() => {}
                Action::ToggleHeroStats => {
                    let showing = self.quest_log_open && self.hero_stats;
                    self.quest_log_open = !showing;
                    self.hero_stats = !showing;
                    self.panel_open = false;
                    self.stash_open = false;
                }
                Action::ToggleQuestLog => {
                    // From the stats page Q goes to the quests.
                    self.quest_log_open = !self.quest_log_open || self.hero_stats;
                    self.hero_stats = false;
                    self.quest_line = 0;
                    // All three are on the left.
                    self.panel_open = false;
                    self.stash_open = false;
                }
                Action::Quit if self.spell_list_open => self.spell_list_open = false,
                Action::Quit if self.choosing.is_some() => self.choosing = None,
                Action::ToggleSpellList => {
                    self.spell_list_open = !self.spell_list_open;
                }
                Action::SpellHotkey(key) => self.use_spell_hotkey(usize::from(key)),
                Action::ToggleSpellBook => {
                    self.spell_book_open = !self.spell_book_open;
                    self.inventory_open = false; // both are on the right
                }
                Action::Quit if self.inventory_open => self.inventory_open = false,
                Action::Quit if self.spell_book_open => self.spell_book_open = false,
                Action::ToggleInventory => {
                    self.inventory_open = !self.inventory_open;
                    self.spell_book_open = false;
                }
                Action::UseBelt(slot) => self.drink_from_belt(usize::from(slot)),
                Action::CycleMusicVolume => self.cycle_volume(&[Channel::Music]),
                Action::CycleSoundVolume => {
                    self.cycle_volume(&[Channel::Effects, Channel::Voices]);
                }
                Action::Quit if self.panel_open => self.panel_open = false,
                Action::ToggleCharacter => {
                    self.panel_open = !self.panel_open;
                    self.quest_log_open = false;
                    self.stash_open = false;
                }
                Action::Quit if self.benchmark.is_some() => event_loop.exit(),
                Action::Quit => self.open_game_menu(),
                Action::Pause => self.toggle_pause(),
                Action::ToggleFreeCamera => self.toggle_free_camera(),
                Action::ToggleFullscreen => s.toggle_fullscreen(),
                Action::ToggleDisplayMode => s.toggle_display_mode(),
                Action::ToggleFps => s.show_fps = !s.show_fps,
                Action::ToggleAutomap if self.world.automap.is_none() => {
                    self.notice = Some((self.world.ticks(), "NO AUTOMAP AVAILABLE IN TOWN"));
                }
                Action::ToggleAutomap => self.automap_open = !self.automap_open,
                Action::SpawnMore if self.automap_open => {
                    self.automap_zoom =
                        (self.automap_zoom + automap_view::ZOOM_STEP).min(automap_view::MAX_ZOOM);
                }
                Action::SpawnFewer if self.automap_open => {
                    self.automap_zoom = self
                        .automap_zoom
                        .saturating_sub(automap_view::ZOOM_STEP)
                        .max(automap_view::MIN_ZOOM);
                }
                Action::SpawnMore => self.sandbox.spawn(100),
                Action::SpawnFewer => self.sandbox.despawn(100),
                Action::LevelDown | Action::LevelUp => {
                    let stairs = if action == Action::LevelDown {
                        Stairs::Down
                    } else {
                        Stairs::Up
                    };
                    if let Some(area) = self.world.area.through(stairs) {
                        let arrival = self.world.area.arrival_through(stairs);
                        self.pending_area = Some((area, arrival));
                    }
                }
                Action::CameraUp
                | Action::CameraDown
                | Action::CameraLeft
                | Action::CameraRight => {}
            }
            if action == Action::ToggleFullscreen
                && let Some(window) = self.graphics.as_ref().and_then(|g| g.window.as_ref())
            {
                apply_window_mode(window, &self.settings);
            }
        }
        if let Some(g) = &mut self.graphics {
            g.gpu.set_vsync(self.settings.vsync);
        }
    }

    /// The visible part of the world for a `screen`-sized window: the view
    /// (offset + zoom) and its size in world pixels.
    fn world_view(&self, screen: (u32, u32), alpha: f32) -> (View, (f32, f32)) {
        let camera = if let Some(ending) = self.world.ending {
            // After Diablo's death the view slides over to him.
            pillar_center(ending.view)
        } else if self.free_camera {
            self.camera.interpolated(alpha)
        } else {
            self.world.player.interpolated_position(alpha)
        };
        let world_zoom = self.settings.effective_world_zoom(screen.1);
        let view_size = match self.settings.display_mode {
            DisplayMode::Widescreen => layout::widescreen_view_size(screen, world_zoom),
            DisplayMode::Classic => (CLASSIC_SIZE.0 as f32, CLASSIC_SIZE.1 as f32),
        };
        let center_y = self.settings.open_height(view_size.1) / 2.0;
        let view = View {
            offset: [camera.x - view_size.0 / 2.0, camera.y - center_y],
            scale: match self.settings.display_mode {
                DisplayMode::Widescreen => world_zoom as f32,
                DisplayMode::Classic => 1.0,
            },
            recolor: if self.shown_red() {
                item_view::RED_WORLD
            } else {
                0
            },
            sky: None,
            tall: [0.0; 4],
            smooth: false,
        };
        (view, view_size)
    }

    /// Works out which square and townsperson are under the mouse.
    fn update_cursor(&mut self) {
        let Some(g) = &self.graphics else { return };
        let screen = g.gpu.size();
        let (view, _) = self.world_view(screen, self.clock.alpha());
        let point = self.input.cursor().and_then(|(x, y)| {
            let p = match self.settings.display_mode {
                DisplayMode::Widescreen => [x / view.scale, y / view.scale],
                DisplayMode::Classic => {
                    // Undo the scaling of the 640×480 picture.
                    let r = layout::classic_rect(screen);
                    let s = r.width / CLASSIC_SIZE.0 as f32;
                    let p = [(x - r.x) / s, (y - r.y) / s];
                    let inside = (0.0..CLASSIC_SIZE.0 as f32).contains(&p[0])
                        && (0.0..CLASSIC_SIZE.1 as f32).contains(&p[1]);
                    if !inside {
                        return None;
                    }
                    p
                }
            };
            Some(Vec2::new(view.offset[0] + p[0], view.offset[1] + p[1]))
        });
        let point = self.debug_hover.map(pillar_center).or(point);
        self.cursor_square = point.map(pillar_at);
        self.hover = self.cursor_square.and_then(|s| self.world.towner_at(s));
        self.hover_monster = match self.hover {
            Some(_) => None,
            None => self
                .cursor_square
                .and_then(|s| self.world.monster_at_click(s)),
        };
        // Objects come before items, as in the original.
        self.hover_object = match (self.hover, self.hover_monster, point) {
            (None, None, Some(point)) => {
                let square = pillar_at(point);
                let within = grid_position(point);
                let right_half = within.x - square.0 as f32 > within.y - square.1 as f32;
                self.world.object_at_click(square, right_half)
            }
            _ => None,
        };
        self.hover_item = match (self.hover, self.hover_monster, self.hover_object) {
            (None, None, None) => self.cursor_square.and_then(|s| self.world.item_at_click(s)),
            _ => None,
        };
        let over_ui =
            self.debug_hover.is_none() && self.ui_cursor().is_some_and(|p| self.over_ui(p));
        self.hover_way = match (self.hover, self.hover_monster, self.hover_item) {
            (None, None, None) => self.cursor_square.and_then(|s| self.world.way_at_click(s)),
            _ => None,
        };
        if over_ui || self.shop.is_some() || self.spell_list_open {
            self.hover = None;
            self.hover_monster = None;
            self.hover_item = None;
            self.hover_object = None;
            self.hover_way = None;
        }
        if self.names_wanted()
            && !over_ui
            && let Some(point) = self.ui_cursor()
            && let Some(name) = self.item_names().iter().rfind(|n| n.contains(point))
        {
            self.hover = None;
            self.hover_monster = None;
            self.hover_object = None;
            self.hover_way = None;
            self.hover_item = Some(name.index);
        }
        // A gamepad points at what its button is meant for.
        match self.pad_target() {
            Some(Target::Monster(id)) => self.hover_monster = Some(id),
            Some(Target::Person(index)) => self.hover = Some(index),
            Some(Target::Object(index)) => self.hover_object = Some(index),
            Some(Target::Item(index)) => self.hover_item = Some(index),
            Some(Target::Way(square)) => self.hover_way = Some(square),
            None => {}
        }
    }

    /// Where the UI is in the window.
    fn ui_frame(&self) -> Option<UiFrame> {
        let g = self.graphics.as_ref()?;
        Some(self.settings.ui_frame(g.gpu.size()))
    }

    /// The mouse position in UI units, if it's over the window.
    fn ui_cursor(&self) -> Option<(f32, f32)> {
        let frame = self.ui_frame()?;
        self.input.cursor().map(|p| frame.point(p))
    }

    /// True while the control panel shows the level-up button.
    fn level_up_shown(&self) -> bool {
        self.world.player.stats.points_to_spend() > 0
            && !self.panel_open
            && !self.quest_log_open
            && !self.spell_list_open
            && self.shop.is_none()
    }

    /// Where the control panel is.
    fn control_panel(&self) -> Option<ControlPanel> {
        Some(ControlPanel::new(self.ui_frame()?.size))
    }

    /// The part of the control panel under `point` (UI units).
    fn panel_spot(&self, point: (f32, f32)) -> Option<PanelSpot> {
        let panel = self.control_panel()?;
        panel
            .spot_at(point, self.level_up_shown())
            .or_else(|| (self.play.exp_bar && panel.on_exp_bar(point)).then_some(PanelSpot::Exp))
    }

    /// Clicks on the control panel's buttons and spell icon. A button acts
    /// when the mouse is released on it. Returns true if the panel uses the
    /// mouse.
    fn use_panel(&mut self, point: Option<(f32, f32)>, clicked: bool, held: bool) -> bool {
        let spot = point.and_then(|p| self.panel_spot(p));
        if clicked && self.held.is_none() {
            match spot {
                Some(PanelSpot::Button(button)) => self.pressed = Some(button),
                Some(PanelSpot::Spell) => {
                    self.wait_release = true;
                    if self.modifiers.shift_key() {
                        self.spell = None; // as in the original
                    } else {
                        self.button_actions.push(Action::ToggleSpellList);
                    }
                    return true;
                }
                _ => {}
            }
        }
        let Some(button) = self.pressed else {
            return false;
        };
        self.wait_release = true;
        if !held {
            self.pressed = None;
            if spot == Some(PanelSpot::Button(button)) {
                self.press_button(button);
            }
        }
        true
    }

    /// Clicks on the character panel's "+" buttons: the stat goes up when
    /// the mouse is released on the button. Returns true if one uses the
    /// mouse.
    fn use_plus_buttons(&mut self, point: Option<(f32, f32)>, clicked: bool, held: bool) -> bool {
        let point = point.map(|p| self.in_window(Pane::Character, p));
        let hero = &mut self.world.player.stats;
        let stat = point
            .filter(|_| self.panel_open)
            .and_then(|p| CharacterPanel::plus_at(p, hero));
        if clicked && self.held.is_none() {
            self.pressed_stat = stat;
        }
        let Some(pressed) = self.pressed_stat else {
            return false;
        };
        self.wait_release = true;
        if !held {
            self.pressed_stat = None;
            if stat == Some(pressed) {
                hero.raise(pressed);
            }
        }
        true
    }

    /// The spell of the open spell list under the mouse.
    fn listed_spell(&self) -> Option<(Spell, Source)> {
        if !self.spell_list_open {
            return None;
        }
        let place = self.control_panel()?;
        SpellList::new(&self.world.player.stats, &place).choice_at(self.ui_cursor()?)
    }

    /// The spell the mouse points at: in the spell list, in the spell book or
    /// on the control panel.
    fn pointed_spell(&self) -> Option<(Spell, Source)> {
        if self.spell_list_open {
            return self.listed_spell();
        }
        let point = self.ui_cursor().filter(|_| self.held.is_none())?;
        if self.spell_book_open {
            let book = SpellBook::new(self.ui_frame()?.size, self.hellfire());
            let point = self.in_window(Pane::Book, point);
            if book.contains(point) {
                return book.spell_at(point, self.spell_page, &self.world.player.stats);
            }
        }
        let on_icon = self.panel_spot(point) == Some(PanelSpot::Spell);
        self.spell.filter(|_| on_icon)
    }

    /// F1 to F8: the key is given the spell under the mouse, or if there is
    /// none it picks its spell.
    fn use_spell_hotkey(&mut self, key: usize) {
        if let Some(choice) = self.pointed_spell() {
            spell_list::assign_hotkey(&mut self.hotkeys, key, choice);
            self.menu_sound("menu_move");
            return;
        }
        let hero = &self.world.player.stats;
        if let Some(choice) = self.hotkeys[key].and_then(|c| hero.current_choice(c)) {
            self.spell = Some(choice);
        }
    }

    /// Keeps the current spell up to date with what the hero carries: the
    /// next scroll of the same kind follows a used one, and a spell whose
    /// last scroll or staff charge is gone is dropped.
    fn refresh_spell(&mut self) {
        let hero = &self.world.player.stats;
        if let Some(choice) = self.spell
            && choice.1 != Source::Known
        {
            self.spell = hero.current_choice(choice);
        }
    }

    fn press_button(&mut self, button: Button) {
        let action = match button {
            Button::Character | Button::LevelUp => Action::ToggleCharacter,
            Button::Quests => Action::ToggleQuestLog,
            Button::Map => Action::ToggleAutomap,
            Button::Inventory => Action::ToggleInventory,
            Button::Spells => Action::ToggleSpellBook,
            Button::Menu => {
                self.open_game_menu();
                return;
            }
        };
        self.button_actions.push(action);
    }

    /// What the info box says: about what the mouse points at on the
    /// panels, or else in the world.
    fn info_lines(&self) -> Vec<(String, TextColor)> {
        let hero = &self.world.player.stats;
        if let Some(shop) = self.shop.as_ref().filter(|_| self.play.compare_items)
            && let Some(item) = shop.marked_goods(self.town_view())
        {
            let ways = hero.inventory.instead_of(item);
            return ways
                .first()
                .map_or(Vec::new(), |old| item_text::short_changes(item, old));
        }
        let white = |lines: Vec<String>| {
            let line = |text| (text, TextColor::White);
            lines.into_iter().map(line).collect()
        };
        let one = |text: String, color| vec![(text, color)];
        let names = keys::names(&self.play.keys);
        let spell_keys = &names[keys::SPELLS..keys::BELT];
        if self.spell_list_open {
            let choice = self.listed_spell();
            return white(choice.map_or(Vec::new(), |c| {
                spell_list::description(hero, c, (&self.hotkeys, spell_keys))
            }));
        }
        if self.spell_book_open
            && let Some(choice) = self.pointed_spell()
        {
            return white(spell_list::description(
                hero,
                choice,
                (&self.hotkeys, spell_keys),
            ));
        }
        if let Some(point) = self.ui_cursor().filter(|_| self.held.is_none()) {
            let points = |name: &str, now: i32, max: i32| {
                let (now, max) = (now.max(0) / POINT, max / POINT);
                one(format!("{name}: {now} OF {max}"), TextColor::White)
            };
            match self.panel_spot(point) {
                Some(PanelSpot::Button(button)) => {
                    let key = match button {
                        Button::Character | Button::LevelUp => Action::ToggleCharacter,
                        Button::Quests => Action::ToggleQuestLog,
                        Button::Map => Action::ToggleAutomap,
                        Button::Inventory => Action::ToggleInventory,
                        Button::Spells => Action::ToggleSpellBook,
                        Button::Menu => return white(vec!["GAME MENU".into(), "KEY: ESC".into()]),
                    };
                    let key = keys::name_for(&self.play.keys, key);
                    return white(vec![button.description().into(), format!("KEY: {key}")]);
                }
                Some(PanelSpot::Spell) => {
                    let key = keys::name_for(&self.play.keys, Action::ToggleSpellList);
                    return white(spell_view::description(hero, self.spell, &key));
                }
                Some(PanelSpot::Life) => return points("LIFE", hero.life, hero.max_life),
                Some(PanelSpot::Mana) => return points("MANA", hero.mana, hero.max_mana),
                Some(PanelSpot::Exp) => {
                    let text = match hero.next_level_exp() {
                        Some(next) => format!("XP: {} OF {next}", hero.exp),
                        None => format!("XP: {}, HIGHEST LEVEL", hero.exp),
                    };
                    return one(text, TextColor::White);
                }
                None => {}
            }
            let item = self
                .item_layout()
                .and_then(|l| l.spot_at(point, self.inventory_open))
                .and_then(|spot| item_view::item_at_spot(hero, spot));
            if let Some(item) = item {
                return item_text::description(hero, item);
            }
            if self.stash_open && item_view::on_stash_gold(self.in_window(Pane::Stash, point)) {
                return vec![
                    ("CLICK TO TAKE GOLD OUT".to_string(), TextColor::White),
                    (
                        "GOLD PUT IN THE STASH IS KEPT HERE".to_string(),
                        TextColor::White,
                    ),
                ];
            }
            let stashed = self.stash.as_ref().zip(self.stash_hover(Some(point)));
            if let Some((stash, cell)) = stashed
                && let Some(index) = stash.item_at(cell)
            {
                return item_text::description(hero, &stash.items()[index].item);
            }
        }
        if let Some(towner) = self.hover.and_then(|i| self.world.towners.get(i)) {
            return one(towner.data.name.clone(), TextColor::White);
        }
        let monster = self
            .hover_monster
            .and_then(|id| self.world.monsters.get(id));
        if let Some(m) = monster.filter(|m| m.is_alive()) {
            return monster_text::description(m, &hero.kills);
        }
        let object = self.hover_object.and_then(|i| self.world.objects.get(i));
        if let Some(object) = object.filter(|o| o.is_trapped())
            && hero.class.class == Class::Rogue
            && let Some(name) = object.name()
        {
            return one(format!("Trapped {name}"), TextColor::Red);
        }
        if let Some(name) = object.and_then(|o| o.name()) {
            return one(name, TextColor::White);
        }
        let item = self.hover_item.and_then(|i| self.world.items.get(i));
        if let Some(floor) = item {
            // On the floor only the name shows.
            return vec![item_text::description(hero, &floor.item).swap_remove(0)];
        }
        let way = self.hover_way.and_then(|s| self.world.way_name(s));
        way.map_or(Vec::new(), |name| one(name, TextColor::White))
    }

    /// Turns mouse clicks into commands (once per logic tick). Holding the
    /// button keeps walking toward the mouse, or attacking the monster
    /// under it, like in Diablo. With Shift held the player swings where
    /// they stand.
    fn handle_mouse(&mut self) {
        let clicked = self.input.take_click();
        self.check_gold_split();
        if self.benchmark.is_some() {
            return;
        }
        if clicked && self.speech.is_some() {
            self.close_speech();
            return; // the click just closes the text box
        }
        if self.dead {
            // (One who fell in the pit wakes in town by themselves.)
            if clicked && !self.fallen_in_pit() {
                self.open_game_menu();
            }
            return;
        }
        if !self.world.hero_can_act() {
            return; // Diablo's end is playing out
        }
        let right_clicked = self.input.take_right_click();
        let held = self.input.left_held();
        if !held {
            self.wait_release = false;
        }
        let point = self.ui_cursor();
        // An open shop takes every click.
        if self.shop.is_some() {
            let Some(point) = point else { return };
            self.use_shop(|shop, view, town| {
                shop.point(point, view, town.view());
                StoreEvent::Nothing
            });
            if clicked {
                self.wait_release = true;
                let quick = self.modifiers.shift_key();
                self.use_shop(|shop, view, town| match quick {
                    true => shop.quick_click(point, view, town),
                    false => shop.click(point, view, town),
                });
            } else if held
                && self.world.ticks().is_multiple_of(ARROW_REPEAT)
                && let Some(arrow) = self.shop_arrow()
            {
                self.use_shop(|shop, _, town| shop.key(arrow, town));
            }
            return;
        }
        // So does the spell list: a click picks the spell under the mouse,
        // and closes the list either way.
        if self.spell_list_open {
            if clicked || right_clicked {
                self.wait_release = true;
                if let Some(choice) = self.listed_spell() {
                    self.spell = Some(choice);
                }
                self.spell_list_open = false;
            }
            return;
        }
        if self.drag_window(point, clicked, held)
            || self.use_panel(point, clicked, held)
            || self.use_plus_buttons(point, clicked, held)
        {
            return;
        }
        if self.stash_open
            && let Some(point) = point
            && item_view::stash_contains(self.in_window(Pane::Stash, point))
        {
            if clicked {
                self.wait_release = true;
                self.click_stash(point);
            }
            return;
        }
        if self.quest_log_open
            && let Some(point) = point.map(|p| self.in_window(Pane::Quests, p))
            && QuestLog::contains(point)
        {
            if clicked {
                self.wait_release = true;
                if let Some(line) = self.quest_log().line_at(point).filter(|_| !self.hero_stats) {
                    self.open_quest(line);
                }
            }
            return;
        }
        if self.spell_book_open
            && let Some(point) = point.map(|p| self.in_window(Pane::Book, p))
            && let Some(frame) = self.ui_frame()
            && SpellBook::new(frame.size, self.hellfire()).contains(point)
        {
            if clicked {
                self.wait_release = true;
                let hero = &self.world.player.stats;
                match SpellBook::new(frame.size, self.hellfire()).click(
                    point,
                    self.spell_page,
                    hero,
                ) {
                    Some(BookClick::Page(page)) => self.spell_page = page,
                    Some(BookClick::Choose(spell)) => self.spell = Some(spell),
                    None => {}
                }
            }
            return;
        }
        if let Some(point) = point
            && self.over_ui(point)
        {
            let on_gold_box = self.gold_split.is_some()
                && self
                    .item_layout()
                    .is_some_and(|l| GoldSplit::contains(l.panel, point));
            if right_clicked && !on_gold_box {
                self.use_item_at(point);
            }
            if clicked && on_gold_box {
                self.wait_release = true;
            } else if clicked {
                self.gold_split = None;
                self.wait_release = true;
                let spot = self
                    .item_layout()
                    .and_then(|l| l.spot_at(point, self.inventory_open));
                if !(self.held.is_none() && spot.is_some_and(|s| self.apply_to_item(s))) {
                    self.click_ui(point);
                }
            }
            return; // clicks on the panels don't walk
        }
        if right_clicked
            && self.held.is_none()
            && let Some(square) = self.cursor_square
        {
            self.cast_at(square);
            return;
        }
        if clicked && self.held.is_some() {
            self.wait_release = true;
            self.drop_held();
            return;
        }
        let Some(square) = self.cursor_square else {
            return;
        };
        if !clicked && self.wait_release {
            return;
        }
        if !clicked && !held || self.speech.is_some() {
            return;
        }
        let shift = self.modifiers.shift_key();
        if shift && self.world.area != Area::Town {
            // Monsters stand taller than their square: the blow goes at the
            // one pointed at, not at the floor behind it.
            let monster = (self.hover_monster).and_then(|id| self.world.monsters.get(id));
            let at = monster.map_or(square, |m| m.square);
            self.order(Order::AttackToward(at));
        } else if let Some(id) = self.hover_monster {
            self.order(Order::Attack(id));
        } else if let Some(index) = self.hover {
            if clicked {
                self.order(Order::TalkTo(index));
            }
        } else if let Some(index) = self.hover_object {
            let stash = self.world.objects[index].what == d1_core::object::What::Stash;
            if clicked && stash && self.party.is_some() {
                self.open_stash(); // says it is only for playing alone
            } else if clicked {
                self.order(Order::Operate(index));
            }
        } else if let Some(index) = self.hover_item {
            if clicked {
                self.pick_up(index);
            }
        } else {
            self.order(Order::WalkTo(self.hover_way.unwrap_or(square)));
        }
    }

    /// Where the inventory panel and belt are on screen.
    fn item_layout(&self) -> Option<item_view::Layout> {
        let place = self.control_panel()?;
        let mut layout = item_view::Layout::new(self.ui_frame()?.size, &place);
        let [dx, dy] = self.window_offset(Pane::Inventory);
        layout.panel = [layout.panel[0] + dx, layout.panel[1] + dy];
        Some(layout)
    }

    /// True if `point` (UI units) is on a panel, the belt or a shop.
    fn over_ui(&self, point: (f32, f32)) -> bool {
        let on_log = self.quest_log_open && QuestLog::contains(self.in_window(Pane::Quests, point));
        let on_items = self.item_layout().is_some_and(|l| {
            l.spot_at(point, self.inventory_open).is_some()
                || (self.inventory_open && l.panel_contains(point))
        });
        let on_panel = self.panel_spot(point).is_some()
            || self.control_panel().is_some_and(|p| p.contains(point));
        let on_book = self.spell_book_open
            && self.ui_frame().is_some_and(|f| {
                SpellBook::new(f.size, self.hellfire()).contains(self.in_window(Pane::Book, point))
            });
        let on_chat = self.ui_frame().is_some_and(|f| {
            // (The console has the top half.)
            self.chat.contains(point, f.size)
                || (self.console.is_open() && point.1 < f.size.1 / 2.0)
        });
        let on_character =
            self.panel_open && CharacterPanel::contains(self.in_window(Pane::Character, point));
        let on_stash =
            self.stash_open && item_view::stash_contains(self.in_window(Pane::Stash, point));
        on_panel
            || on_stash
            || on_chat
            || on_book
            || on_log
            || on_items
            || on_character
            || self.handle_at(point).is_some()
    }

    /// A left click on the inventory panel or belt: pick up / put down /
    /// swap the held item.
    fn click_ui(&mut self, point: (f32, f32)) {
        let layout = self.item_layout();
        let Some(layout) = layout else {
            return;
        };
        let Some(spot) = layout.spot_at(point, self.inventory_open) else {
            return;
        };
        if self.stash_open && self.held.is_none() && self.modifiers.shift_key() {
            match spot {
                Spot::Grid(_) | Spot::Belt(_) => return self.send_to_stash(spot),
                Spot::Body(_) => {}
            }
        }
        let hero = &mut self.world.player.stats;
        let put_down = self.held.clone();
        let mut cannot = false;
        self.held = match (self.held.take(), spot) {
            (None, Spot::Body(slot)) => hero.inventory.take_from_body(slot),
            (None, Spot::Grid(cell)) => hero
                .inventory
                .grid_item_at(cell)
                .map(|i| hero.inventory.take_from_grid(i)),
            (None, Spot::Belt(slot)) => hero.inventory.take_from_belt(slot),
            (Some(item), Spot::Body(_)) if !hero.can_use(&item) => {
                cannot = true;
                Some(item)
            }
            (Some(item), Spot::Body(slot)) => hero.inventory.wear(item, slot).unwrap_or_else(Some),
            (Some(item), Spot::Grid(_)) => {
                let cell = layout.drop_cell(&item, point);
                hero.inventory.put_in_grid(item, cell).unwrap_or_else(Some)
            }
            (Some(item), Spot::Belt(slot)) => {
                hero.inventory.put_in_belt(item, slot).unwrap_or_else(Some)
            }
        };
        // Whatever was taken off or put on changes the hero's numbers.
        hero.update_gear();
        if cannot {
            self.hero_says(HeroLine::CantUseYet);
        }
        // Picked up (or swapped for): the new item's sound; put down: the
        // one put down.
        let moved = match (&put_down, &self.held) {
            (_, Some(now)) if put_down.as_ref() != Some(now) => Some(now.clone()),
            (Some(item), None) => Some(item.clone()),
            _ => None,
        };
        if let Some(item) = moved {
            self.inventory_sound(&item);
        }
    }

    /// A right click on an inventory or belt item: drink it.
    fn use_item_at(&mut self, point: (f32, f32)) {
        let Some(layout) = self.item_layout() else {
            return;
        };
        let spot = layout.spot_at(point, self.inventory_open);
        let place = match spot {
            Some(Spot::Belt(slot)) => Some(Place::Belt(slot)),
            Some(Spot::Grid(cell)) => self
                .world
                .player
                .stats
                .inventory
                .grid_item_at(cell)
                .map(Place::Grid),
            _ => None,
        };
        if place.is_some_and(|p| self.read_item(p)) {
            return;
        }
        let hero = &mut self.world.player.stats;
        if let Some(Spot::Grid(cell)) = spot
            && self.held.is_none()
            && let Some(pile) = item_view::item_at_spot(hero, Spot::Grid(cell))
            && pile.is_gold()
        {
            self.gold_split = Some(GoldSplit::new(cell, pile));
            return;
        }
        match spot {
            Some(Spot::Belt(slot)) => self.drink_from_belt(slot),
            Some(Spot::Grid(cell)) => {
                let Some(index) = hero.inventory.grid_item_at(cell) else {
                    return;
                };
                let item = hero.inventory.grid()[index].item.clone();
                if hero.drink(&item, &mut self.shop_rng) {
                    hero.inventory.take_from_grid(index);
                    self.inventory_sound(&item);
                }
            }
            _ => {}
        }
    }

    /// A key of the keyboard went down or up, maybe held long enough to
    /// `repeat`, with or without Alt: whatever is in front gets it.
    fn use_key(
        &mut self,
        key: KeyCode,
        text: Option<&str>,
        (down, repeat): (bool, bool),
        alt: bool,
        event_loop: &ActiveEventLoop,
    ) {
        let for_menus = !(alt && is_system_key(key));
        if for_menus && self.in_interlude() {
            if !down {
                self.input.key(key, alt, down, repeat); // no longer held
            } else if !repeat && !is_modifier(key) {
                self.skip_movie();
            }
            return;
        }
        if for_menus && self.menu_in_front() {
            if down {
                self.use_game_menu_key(key, text, repeat, event_loop);
            }
            return;
        }
        if for_menus && self.menu.is_some() {
            if down {
                self.use_menu_key(key, text, repeat, event_loop);
            }
            return;
        }
        if for_menus && self.chat.is_open() {
            if down {
                self.chat_key(key, text);
            } else {
                self.input.key(key, alt, down, repeat); // no longer held
            }
            return;
        }
        if for_menus && self.console.is_open() {
            if down {
                self.console_key(key, text);
            } else {
                self.input.key(key, alt, down, repeat); // no longer held
            }
            return;
        }
        // Free unless the player gave this key something else to do.
        if down && !alt && !repeat && key == console::KEY && self.input.action_of(key).is_none() {
            self.console.open();
            return;
        }
        if down && for_menus && (self.gold_split_key(key) || self.menu_key(key)) {
            return;
        }
        let enter = matches!(key, KeyCode::Enter | KeyCode::NumpadEnter);
        // (A gamepad's button is an Enter for the quest log.)
        let by_pad = self.pad_play.in_use && self.quest_log_open;
        if down && !alt && !repeat && enter && !by_pad {
            self.chat.open();
            return;
        }
        self.input.key(key, alt, down, repeat);
    }

    /// Closes the "how much gold" box when it no longer makes sense: the
    /// panel closed, the pile is gone, or something else needs the player.
    fn check_gold_split(&mut self) {
        let Some(split) = self.gold_split else { return };
        let hero = &self.world.player.stats;
        let pile = item_view::item_at_spot(hero, Spot::Grid(split.cell));
        let usable = self.inventory_open
            && self.shop.is_none()
            && self.held.is_none()
            && !self.dead
            && pile.is_some_and(Item::is_gold);
        if !usable {
            self.gold_split = None;
        }
    }

    /// Plays a menu sound (`menu_move` or `menu_select`).
    fn menu_sound(&mut self, id: &str) {
        let effect = sound::sound_tables().effect(id);
        if let Some(file) = effect.and_then(|e| e.files.first()) {
            self.play_sound(file, None, false);
        }
    }

    /// Gives a key that went down to the open text box, shop or quest log.
    /// Returns true if it was used there (or must not do anything else).
    fn menu_key(&mut self, key: KeyCode) -> bool {
        let store_key = match key {
            KeyCode::ArrowUp => Some(StoreKey::Up),
            KeyCode::ArrowDown => Some(StoreKey::Down),
            KeyCode::PageUp => Some(StoreKey::PageUp),
            KeyCode::PageDown => Some(StoreKey::PageDown),
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => Some(StoreKey::Enter),
            KeyCode::Escape => Some(StoreKey::Escape),
            _ => None,
        };
        if self.speech.is_some() {
            if matches!(store_key, Some(StoreKey::Enter | StoreKey::Escape)) {
                self.close_speech();
                return true;
            }
            // No panels while someone speaks; the settings keys still work.
            return self.shop.is_some() && !self.is_settings_key(key);
        }
        if self.shop.is_some() {
            if let Some(key) = store_key {
                self.use_shop(|shop, _, town| shop.key(key, town));
            }
            return !self.is_settings_key(key);
        }
        // Left and right switch between the quests and the hero stats (the
        // gamepad's D-pad sends these, its only way to the stats page).
        if self.quest_log_open
            && !self.free_camera
            && self.classic.is_none()
            && matches!(key, KeyCode::ArrowLeft | KeyCode::ArrowRight)
        {
            self.hero_stats = !self.hero_stats;
            self.menu_sound("menu_move");
            return true;
        }
        let lines = self.quest_log().under_way();
        if !self.quest_log_open || self.hero_stats || self.free_camera || lines == 0 {
            return false;
        }
        match store_key {
            Some(StoreKey::Up) => self.quest_line = (self.quest_line + lines - 1) % lines,
            Some(StoreKey::Down) => self.quest_line = (self.quest_line + 1) % lines,
            Some(StoreKey::Enter) => {
                self.open_quest(self.quest_line);
                return true;
            }
            _ => return false,
        }
        self.menu_sound("menu_move");
        true
    }

    /// Keys that work even while a shop is open: those for the picture and
    /// the volumes.
    fn is_settings_key(&self, key: KeyCode) -> bool {
        use Action::*;
        let action = self.input.action_of(key);
        matches!(
            action,
            Some(ToggleFps | ToggleDisplayMode | CycleMusicVolume | CycleSoundVolume)
        )
    }

    /// The quest log, with Cain's bounty under way at the bottom.
    fn quest_log(&self) -> QuestLog {
        quest_log_of(&self.world, self.classic.is_some())
    }

    /// Closes the quest log and repeats what was said about the quest on
    /// `line`.
    fn open_quest(&mut self, line: usize) {
        self.menu_sound("menu_select");
        if let Some(quest) = self.quest_log().quest(line) {
            self.show_speech(self.world.quests.log_line(quest));
        }
        self.quest_log_open = false;
    }

    /// What the townspeople's menus show.
    fn town_view(&self) -> TownView<'_> {
        TownView {
            shops: &self.shops,
            hero: &self.world.player.stats,
            quests: &self.world.quests,
            classic: self.classic.is_some(),
        }
    }

    /// Lets `act` use the open shop (given where the 640×480 view is), and
    /// does what comes of it.
    fn use_shop(&mut self, act: impl FnOnce(&mut Store, [f32; 2], &mut Town) -> StoreEvent) {
        let Some(view) = self.ui_frame().map(|f| view_corner(f.size)) else {
            return;
        };
        let Some(shop) = &mut self.shop else { return };
        let world = &mut self.world;
        let mut town = Town {
            shops: &mut self.shops,
            hero: &mut world.player.stats,
            quests: &world.quests,
            rng: &mut self.shop_rng,
            classic: self.classic.is_some(),
        };
        match act(shop, view, &mut town) {
            StoreEvent::Nothing => {}
            StoreEvent::Moved => self.menu_sound("menu_move"),
            StoreEvent::Chosen => self.menu_sound("menu_select"),
            StoreEvent::Leave => {
                self.close_shop();
                self.menu_sound("menu_select");
            }
            // The menu comes back once they are done talking.
            StoreEvent::Say(id) => self.show_speech(id),
            StoreEvent::EnterPit(difficulty) => {
                self.close_shop();
                self.menu_sound("menu_select");
                self.enter_pit(difficulty);
            }
            StoreEvent::BoxOpened => self.menu_sound("chest"),
            StoreEvent::Paid(gold) => self.inventory_sound(&Item::gold(gold as i32)),
            StoreEvent::Rested => {
                self.close_shop();
                self.resting = Some((Instant::now(), false));
            }
        }
    }

    /// The arrow of the shop's scroll bar that the mouse holds down.
    fn shop_arrow(&self) -> Option<StoreKey> {
        let shop = self.shop.as_ref().filter(|_| self.input.left_held())?;
        let view = view_corner(self.ui_frame()?.size);
        shop.arrow_at(self.ui_cursor()?, view, self.town_view())
    }

    /// The unique item under the mouse on the open inventory or the belt,
    /// when there is room for the box with its powers.
    fn hovered_unique(&self) -> Option<Item> {
        let layout = self.item_layout()?;
        let left = self.panel_open || self.quest_log_open || self.stash_open;
        let room = layout.panel[0] >= 640.0 || !left;
        let point = self.ui_cursor().filter(|_| room && self.held.is_none())?;
        let spot = layout.spot_at(point, self.inventory_open)?;
        let item = item_view::item_at_spot(&self.world.player.stats, spot)?;
        (item.unique.is_some() && item.identified).then(|| item.clone())
    }

    /// The item under the mouse in the open inventory's cells, if the hero
    /// could wear it in place of something else.
    fn hovered_choice(&self) -> Option<Item> {
        let layout = self.item_layout().filter(|_| self.play.compare_items)?;
        let point = self.ui_cursor().filter(|_| self.held.is_none())?;
        let spot = layout.spot_at(point, self.inventory_open)?;
        let hero = &self.world.player.stats;
        let item = item_view::item_at_spot(hero, spot).filter(|_| matches!(spot, Spot::Grid(_)))?;
        let compared = !hero.inventory.instead_of(item).is_empty();
        compared.then(|| item.clone())
    }

    /// Gives a key that went down to the "how much gold" box. Returns true
    /// if the box used it.
    fn gold_split_key(&mut self, key: KeyCode) -> bool {
        self.check_gold_split();
        let Some(split) = &mut self.gold_split else {
            return false;
        };
        let cell = split.cell;
        match split.key(key) {
            KeyResult::Ignored => return false,
            KeyResult::Used => {}
            KeyResult::Done(amount) => {
                self.gold_split = None;
                let inventory = &mut self.world.player.stats.inventory;
                self.held = inventory.split_gold(cell, amount);
                if let Some(gold) = self.held.clone() {
                    self.inventory_sound(&gold);
                }
            }
        }
        true
    }

    /// Turns `channels` down a step, from off back to full, and says so.
    fn cycle_volume(&mut self, channels: &[Channel]) {
        const SAID: [[&str; 6]; 2] = [
            [
                "MUSIC OFF",
                "MUSIC VOLUME 2 OF 10",
                "MUSIC VOLUME 4 OF 10",
                "MUSIC VOLUME 6 OF 10",
                "MUSIC VOLUME 8 OF 10",
                "MUSIC VOLUME 10 OF 10",
            ],
            [
                "SOUND OFF",
                "SOUND VOLUME 2 OF 10",
                "SOUND VOLUME 4 OF 10",
                "SOUND VOLUME 6 OF 10",
                "SOUND VOLUME 8 OF 10",
                "SOUND VOLUME 10 OF 10",
            ],
        ];
        let Some(audio) = &mut self.audio else {
            self.notice = Some((self.world.ticks(), "NO SOUND"));
            return;
        };
        let now = audio.volume(channels[0]);
        let next = if now == 0 {
            MAX_VOLUME
        } else {
            now.saturating_sub(2)
        };
        for &channel in channels {
            audio.set_volume(channel, next);
        }
        let said = SAID[usize::from(channels[0] != Channel::Music)][usize::from(next / 2)];
        log::info!("{}", said.to_lowercase());
        self.notice = Some((self.world.ticks(), said));
    }

    /// Drinks what's in belt slot `slot`, if it's a potion.
    fn drink_from_belt(&mut self, slot: usize) {
        let hero = &mut self.world.player.stats;
        let item = hero.inventory.belt(slot).cloned();
        if hero.drink_from_belt(slot, &mut self.shop_rng)
            && let Some(item) = item
        {
            if self.play.belt_refill {
                self.world
                    .player
                    .stats
                    .inventory
                    .refill_belt(slot, item.base);
            }
            self.inventory_sound(&item);
        }
    }

    /// Builds this frame's sprite lists and draws them.
    fn render(&mut self) {
        let began = Instant::now();
        // Not with every frame, so that it can be read.
        if self.fps_shown.1.elapsed() > FPS_EVERY || self.fps_shown.0 == 0 {
            self.fps_shown = (self.stats.fps().round() as u32, began);
        }
        let Some(g) = self.graphics.as_ref() else {
            return;
        };
        let screen = g.gpu.size();
        let alpha = self.clock.alpha();
        let world_zoom = self.settings.effective_world_zoom(screen.1);
        let ui_scale = self.settings.effective_ui_scale(screen);
        let ui_frame = self.settings.ui_frame(screen);
        // What slides moves by whole pixels of where the UI is drawn: the
        // screen in widescreen, the 640×480 picture in classic mode.
        let ui_pixel = match self.settings.display_mode {
            DisplayMode::Widescreen => ui_scale,
            DisplayMode::Classic => 1.0,
        };
        let slide = |units: f32| whole_pixels(units, ui_pixel);
        let info = self.info_lines();
        let values = self.menu_values();
        let level_up = self.level_up_shown();
        let shop_arrow = self.shop_arrow();
        let unique = self.hovered_unique();
        let choice = self.hovered_choice();
        let dark = self.darkness();
        let marks = self.talk_marks();
        let names = if self.motion.names.shown() > 0.0 {
            self.item_names()
        } else {
            Vec::new()
        };
        let (mut view, view_size) = self.world_view(screen, alpha);
        let hellfire = self.hellfire();
        // Where the windows were moved to (MOVE WINDOWS), and the
        // inventory's place with them.
        let moving = self.windows_move();
        let offsets = Pane::ALL.map(|w| self.window_offset(w));
        let lit = Pane::ALL.map(|w| self.handle_lit(w));
        let items = self.item_layout();
        let stash_hover = self.stash_hover(self.ui_cursor());
        let Some(g) = self.graphics.as_mut() else {
            return;
        };

        collect_monsters(
            &mut self.visible,
            &self.sandbox,
            self.sandbox_origin,
            &g.monsters,
            &self.world,
            [view.offset[0], view.offset[1], view_size.0, view_size.1],
            alpha,
        );
        // The sprites follow the heroes' gear: load a new look once.
        for (_, hero) in self.world.heroes() {
            let look = world_view::look_of(&hero.stats);
            if look == g.player.0 || g.other_looks.contains_key(&look) {
                continue;
            }
            match load_hero(&mut self.assets, &mut g.sprites, &g.gpu, &hero.stats) {
                Ok((look, sprites)) => {
                    g.other_looks.insert(look, sprites);
                }
                Err(e) => log::warn!("{e}"),
            }
        }
        // The light reaches farther than the hero's own sight: what stands in
        // it is drawn too, and doesn't pop up when the hero comes closer. (The
        // light is that of the picture before.)
        let smooth = self.settings.smooth_light;
        let light = &self.light_field;
        let in_light = |square: GridPos| smooth && !light.is_dark(square);
        item_view::collect_floor(&mut self.visible, &self.world, &g.items, in_light);
        world_view::collect(
            &mut self.visible,
            &self.world,
            |hero| {
                let look = world_view::look_of(hero);
                g.other_looks.get(&look).unwrap_or(&g.player.1)
            },
            &g.area,
            &g.missiles,
            in_light,
            alpha,
        );
        item_view::collect_rock(&mut self.visible, &self.world, &g.items, in_light);
        let world_rect = [view.offset[0], view.offset[1], view_size.0, view_size.1];
        let in_town = self.world.area == Area::Town;
        // The time of play in ticks: it stands still while the game does.
        let time = self.world.ticks() as f64 + f64::from(alpha);
        view.sky = (smooth && in_town).then_some(EVENING);
        view.tall = if in_town { CATHEDRAL_WALLS } else { [0.0; 4] };
        view.smooth = self.settings.smooths_pictures();
        let light = if smooth {
            let [x, y, w, h] = world_rect;
            let center = grid_position(Vec2::new(x + w / 2.0, y + h / 2.0));
            // The farthest pillar in view, and the walls that reach into it.
            let reach = (w / PILLAR_WIDTH + h / PILLAR_HEIGHT) / 2.0 + 8.0;
            let mut lights = self.world.lights(alpha);
            let flying = self.world.missile_lights(alpha).collect::<Vec<_>>();
            let area = self.world.area;
            lights.extend(self.afterglow.step(area, &flying, time));
            lights.extend(self.world.flashes());
            lights.extend_from_slice(&g.area.lava_lights);
            let level = &self.world.map.level;
            self.light_field.look = self.settings.light_look();
            self.light_field
                .light_up(level, &lights, time, center, reach);
            g.sprites.set_light_field(&g.gpu, self.light_field.points());
            if in_town {
                level_view::Light::Open(&self.light_field)
            } else {
                level_view::Light::Smooth(&self.light_field)
            }
        } else {
            self.world.light(&mut self.light_map, alpha);
            level_view::Light::Classic(&self.light_map)
        };
        if self.settings.blood {
            self.blood.step(&self.world, &g.area.level);
        } else {
            self.blood.clear();
        }
        self.world_batch.clear();
        level_view::build(
            &mut self.world_batch,
            &self.world.map.level,
            &g.area.level,
            world_rect,
            &level_view::Lighting {
                light,
                vision: &self.world.vision,
            },
            self.settings.blood.then_some(&self.blood),
            &mut self.visible,
        );
        let field = smooth.then_some(&self.light_field);
        self.blood.draw(&mut self.world_batch, field);
        // A world shown in red has none.
        if self.settings.sparks && view.recolor == 0 {
            let area = (&g.area.flames, &g.area.level);
            self.sparks.step(&self.world, area, field, world_rect);
            self.sparks.draw(&mut self.world_batch, field);
        }
        self.overlay_batch.clear();
        self.debug_batch.clear();
        self.console_batch.clear();
        let ui_size = ui_frame.size;
        if self.automap_open {
            let area = ScreenRect {
                x: 0.0,
                y: 0.0,
                width: ui_size.0,
                height: self.settings.open_height(ui_size.1),
            };
            automap_view::build(
                &mut self.overlay_batch,
                &self.world,
                alpha,
                area,
                self.automap_zoom,
            );
            // Where this is, in the corner of the map.
            if let Some(name) = self.world.area.map_label() {
                g.fonts
                    .small
                    .draw(&mut self.overlay_batch, &name, MAP_LABEL, TextColor::Gold);
                let difficulty = self.world.quests.difficulty.name();
                let text = format!("Difficulty: {difficulty}");
                let below = [MAP_LABEL[0], MAP_LABEL[1] + 15.0];
                g.fonts
                    .small
                    .draw(&mut self.overlay_batch, &text, below, TextColor::Gold);
            }
        }
        if self.settings.show_overlay {
            let info = OverlayInfo {
                stats: &self.stats,
                settings: &self.settings,
                screen,
                world_zoom,
                ui_scale,
                ticks: self.world.ticks(),
                entities: self.sandbox.walkers.len()
                    + self.world.towners.len()
                    + self.world.monsters.len()
                    + 1,
                sprites_drawn: self.world_batch.len(),
                atlas_fill: g.sprites.atlas_fill(),
                adapter: &g.gpu.adapter_name,
                location: location(&self.world, self.seed),
            };
            overlay::build(&mut self.debug_batch, &g.debug_font, &info);
        }
        let notice = self
            .notice
            .filter(|&(at, text)| {
                let long = if text == BOUNTY_DONE || text == RESTED {
                    BOUNTY_DONE_TICKS
                } else {
                    NOTICE_TICKS
                };
                (at..at + long).contains(&self.world.ticks())
            })
            .map(|(_, text)| text);
        // Nothing lies behind the menu's lines.
        if self.game_menu.is_none() && !self.paused {
            let classic = self.settings.display_mode == DisplayMode::Classic;
            self.life_bars.draw_small(
                &mut self.overlay_batch,
                (&self.world, alpha),
                &g.area,
                |p| on_ui(p, &view, &ui_frame, classic),
            );
            self.exp_texts
                .draw(&mut self.overlay_batch, &g.fonts.small, &g.area, |p| {
                    on_ui(p, &view, &ui_frame, classic)
                });
            if self.play.talk_marks && self.world.area == Area::Town {
                let ticks = self.world.player.stats.record.played_ticks as f32 + alpha;
                let seconds = ticks / d1_core::time::TICKS_PER_SECOND as f32;
                for (index, mark) in marks {
                    let feet = pillar_center(self.world.towners[index].data.square);
                    let head = Vec2::new(feet.x, feet.y - g.area.towner_height(index));
                    let head = on_ui(head, &view, &ui_frame, classic);
                    g.talk_marks
                        .draw(&mut self.overlay_batch, mark, head, (seconds, ui_pixel));
                }
            }
            // Panels that slide in cover parts of the view.
            let shown = |a: &d1_ui::Fade, b: &d1_ui::Fade| {
                item_view::PANEL_SIZE.0 * a.shown().max(b.shown())
            };
            let free = (
                shown(&self.motion.character, &self.motion.quests)
                    .max(item_view::PANEL_SIZE.0 * self.motion.stash.shown()),
                ui_size.0 - shown(&self.motion.inventory, &self.motion.book),
            );
            self.life_bars
                .draw_big(&mut self.overlay_batch, &g.fonts.small, ui_size.0, free);
            item_names::draw(
                &mut self.overlay_batch,
                &g.fonts.small,
                &names,
                self.hover_item,
                self.motion.names.shown(),
            );
            if self.party.is_some() {
                party::draw_names(
                    &mut self.overlay_batch,
                    &g.fonts.small,
                    (&self.world, alpha),
                    self.play.friend_life,
                    |p| on_ui(p, &view, &ui_frame, classic),
                );
            }
            let font = &g.fonts.small;
            party::draw_address(&mut self.overlay_batch, font, self.party.as_ref());
            if !self.chat.is_open() && !self.console.is_open() && self.motion.chat.shown() == 0.0 {
                self.chat.draw_fresh(&mut self.overlay_batch, font, ui_size);
            }
            world_view::build_ui(
                &mut self.overlay_batch,
                &g.fonts,
                (&self.world, alpha),
                notice,
                ui_size,
            );
        }
        let hero = &self.world.player.stats;
        let in_town = self.world.area == Area::Town;
        let [life, mana] = self.motion.orbs();
        let key_names = keys::names(&self.play.keys);
        let (spell_keys, belt_keys) = key_names[keys::SPELLS..].split_at(keys::BELT - keys::SPELLS);
        let panel_view = PanelView {
            life,
            mana,
            lit: &self.motion.lit(),
            numbers: [(hero.life, hero.max_life), (hero.mana, hero.max_mana)]
                .map(|(now, max)| (now.max(0) / POINT, max / POINT)),
            alarm: self.motion.alarm() > 0.25,
            pressed: self.pressed,
            spell: self.spell.map(|s| (s.0, IconColor::of(hero, s, in_town))),
            hotkey: self
                .spell
                .and_then(|s| spell_list::hotkey_of(&self.hotkeys, s))
                .map(|key| spell_keys[key].as_str()),
            exp: self
                .play
                .exp_bar
                .then(|| (hero.level, hero.level_progress())),
            level_up,
            info: &info,
        };
        let place = ControlPanel::new(ui_size);
        g.panel
            .draw(&mut self.overlay_batch, &g.fonts, &place, &panel_view);
        g.wear_icons.draw(
            &mut self.overlay_batch,
            &hero.inventory,
            ui_size,
            (
                self.panel_open || self.quest_log_open || self.stash_open,
                self.inventory_open || self.spell_book_open,
            ),
        );
        // Panels slide in from their side of the screen and out again. With
        // MOVE WINDOWS they have a handle above them to move them by, and
        // rise and fade in where they are.
        let items = items.unwrap_or_else(|| item_view::Layout::new(ui_size, &place));
        let window = |which: Pane, fade: &d1_ui::Fade| {
            window_motion(fade, which.side(), moving).map(|(by, solid)| {
                let [dx, dy] = offsets[which as usize];
                ([slide(by[0] + dx), slide(by[1] + dy)], solid)
            })
        };
        let hero_stats = self.hero_stats;
        let handle = |batch: &mut SpriteBatch, which: Pane| {
            // The quest log's place may show the hero stats instead.
            let title = match which {
                Pane::Quests if hero_stats => "HERO STATS",
                _ => which.title(),
            };
            if moving {
                draw_handle(
                    batch,
                    &g.fonts,
                    (which, title),
                    ui_size.0,
                    lit[which as usize],
                );
            }
        };
        let settle = |batch: &mut SpriteBatch, began: usize, (by, solid): ([f32; 2], f32)| {
            batch.move_since(began, by);
            if solid < 1.0 {
                batch.fade_since(began, solid);
            }
        };
        if let Some(motion) = window(Pane::Character, &self.motion.character) {
            let began = self.overlay_batch.len();
            g.character.draw(
                &mut self.overlay_batch,
                &g.fonts.small,
                hero,
                self.pressed_stat,
            );
            handle(&mut self.overlay_batch, Pane::Character);
            settle(&mut self.overlay_batch, began, motion);
        }
        let ui_mouse = self.input.cursor().map(|p| ui_frame.point(p));
        if let Some(motion) = window(Pane::Book, &self.motion.book) {
            let began = self.overlay_batch.len();
            g.spell_book.draw(
                &mut self.overlay_batch,
                (&g.fonts.small, &g.panel.icons),
                &SpellBook::new(ui_size, hellfire),
                self.spell_page,
                (hero, in_town),
                (self.spell, &self.hotkeys, spell_keys),
            );
            handle(&mut self.overlay_batch, Pane::Book);
            settle(&mut self.overlay_batch, began, motion);
        }
        // The stash slides in where the character panel does.
        let stash = window(Pane::Stash, &self.motion.stash).zip(self.stash.as_ref());
        if let Some((motion, stash)) = stash {
            let began = self.overlay_batch.len();
            item_view::draw_stash(
                &mut self.overlay_batch,
                &g.fonts,
                (&g.items, g.quest_log.picture()),
                (hero, stash),
                stash_hover,
            );
            handle(&mut self.overlay_batch, Pane::Stash);
            settle(&mut self.overlay_batch, began, motion);
        }
        let ticks = self.world.ticks();
        if let Some(motion) = window(Pane::Quests, &self.motion.quests) {
            let began = self.overlay_batch.len();
            if self.hero_stats {
                let rows = hero_stats_rows(&self.world);
                let font = &g.fonts.small;
                let title = self.world.player.stats.name.to_uppercase();
                d1_ui::quest_log::draw_hero_stats(
                    &mut self.overlay_batch,
                    font,
                    &g.quest_log,
                    &title,
                    &rows,
                );
            } else {
                quest_log_of(&self.world, self.classic.is_some()).draw(
                    &mut self.overlay_batch,
                    &g.fonts.small,
                    (&g.quest_log, &g.boxes),
                    self.quest_line,
                    ticks,
                );
            }
            handle(&mut self.overlay_batch, Pane::Quests);
            settle(&mut self.overlay_batch, began, motion);
        }
        item_view::build(
            &mut self.overlay_batch,
            &g.fonts,
            (&g.items, &g.panel),
            &self.world.player.stats,
            &PanelState {
                open: self.inventory_open,
                // The layout has the panel where it was moved to already.
                shown: window_motion(&self.motion.inventory, 1.0, moving)
                    .map(|(by, solid)| (by.map(slide), solid)),
                held: self.held.as_ref(),
                cursor: ui_mouse,
                split: self.gold_split.as_ref(),
                ticks: self.world.ticks(),
                belt_keys,
            },
            (&items, &place),
        );
        if let Some(motion) = window(Pane::Inventory, &self.motion.inventory) {
            let began = self.overlay_batch.len();
            handle(&mut self.overlay_batch, Pane::Inventory);
            settle(&mut self.overlay_batch, began, motion);
        }
        let listed = self.motion.spells.shown();
        if listed > 0.0 {
            let began = self.overlay_batch.len();
            SpellList::new(hero, &place).draw(
                &mut self.overlay_batch,
                (&g.fonts.small, &g.panel.icons),
                (hero, in_town),
                (&self.hotkeys, spell_keys),
                ui_mouse.filter(|_| self.spell_list_open),
            );
            self.overlay_batch.fade_since(began, listed);
        }
        let chat_shown = self.motion.chat.shown();
        if chat_shown > 0.0 && self.game_menu.is_none() && !self.paused {
            self.chat.draw_box(
                &mut self.overlay_batch,
                &g.fonts.small,
                ui_size,
                (chat_shown, self.motion.blink()),
            );
        }
        // What was closed fades away below what is open now.
        for shop in [&self.leaving.shop, &self.shop].into_iter().flatten() {
            if shop.is_gone() {
                continue;
            }
            let town = TownView {
                shops: &self.shops,
                hero,
                quests: &self.world.quests,
                classic: self.classic.is_some(),
            };
            shop.draw(
                &mut self.overlay_batch,
                (&g.fonts.small, &g.boxes),
                view_corner(ui_size),
                town,
                shop_arrow,
                ticks,
            );
        }
        for speech in [&self.leaving.speech, &self.speech].into_iter().flatten() {
            speech.draw(&mut self.overlay_batch, &g.fonts, &g.boxes, ui_size);
        }
        let free = self.speech.is_none() && self.shop.is_none();
        let panel = items.panel;
        let mut beside = panel[0] - 6.0;
        if let Some(item) = unique.filter(|_| free) {
            g.boxes
                .draw_unique(&mut self.overlay_batch, &g.fonts, &item, panel);
            beside = panel[0] - d1_ui::text_box::UNIQUE_REACH;
        }
        if let Some(item) = choice.filter(|_| free) {
            let covered = if self.panel_open || self.quest_log_open || self.stash_open {
                item_view::PANEL_SIZE.0
            } else {
                0.0
            };
            d1_ui::draw_comparison(
                &mut self.overlay_batch,
                &g.fonts.small,
                hero,
                (&item, &hero.inventory.instead_of(&item)),
                (covered + 4.0, beside),
            );
        }
        // Over the panels: the map was opened from the inventory.
        if self.town_map_shown
            && let Some(map) = &g.town_map
        {
            map.draw(&mut self.overlay_batch, view_corner(ui_size));
        }
        for menu in [&self.leaving.menu, &self.game_menu].into_iter().flatten() {
            let parts = (&g.fonts, &g.game_menu, &g.boxes);
            let turn = menu_turn(self.opened);
            let view = view_corner(ui_size);
            menu.draw(&mut self.overlay_batch, parts, view, &values, turn);
        }
        let paused = self.motion.pause.shown();
        if paused > 0.0 {
            let began = self.overlay_batch.len();
            hud::build_pause(&mut self.overlay_batch, &g.fonts, ui_size);
            self.overlay_batch.fade_since(began, paused);
        }
        if self.settings.show_fps {
            let text = format!("{} FPS", self.fps_shown.0);
            let at = [ui_size.0 - 8.0, 8.0];
            let batch = &mut self.overlay_batch;
            g.fonts.small.draw_right(batch, &text, at, TextColor::Gold);
        }
        if self.play.speedrun_clock && self.menu.is_none() {
            let ticks = self.world.player.stats.record.played_ticks;
            let below_fps = if self.settings.show_fps { 14.0 } else { 0.0 };
            let at = [ui_size.0 - 8.0, 8.0 + below_fps];
            let batch = &mut self.overlay_batch;
            draw_clock(batch, &g.fonts.small, &clock_text(ticks), at);
        }
        // Over all of the game.
        let console = self.motion.console.shown();
        if console > 0.0 && self.game_menu.is_none() && !self.paused {
            self.console.draw(
                &mut self.console_batch,
                &g.plain_font,
                screen,
                (console, self.motion.console_blink()),
            );
        }
        // The system shows the mouse, but not where a gamepad points.
        let drawn = self.held.is_none() && !self.no_pointer;
        if let Some(at) = self.pad_play.pointer.filter(|_| drawn) {
            let hand = Pointer::in_game(self.choosing);
            g.items.draw_pointer(&mut self.overlay_batch, hand, at);
        }
        if let Some((since, _)) = self.resting {
            let hud = rest_hud(since.elapsed().as_secs_f32());
            self.overlay_batch.fade_since(0, hud);
        }
        if dark > 0 {
            let all = [ui_size.0 + 1.0, ui_size.1 + 1.0];
            self.overlay_batch.rect([0.0, 0.0], all, [0, 0, 0, dark]);
        }

        let listed = Instant::now();
        self.parts.lists = listed - began;
        let Graphics {
            gpu,
            sprites,
            blitter,
            classic,
            glow,
            ..
        } = g;
        sprites.begin_frame();
        let Some(mut frame) = gpu.begin_frame() else {
            return;
        };
        // In our own light the world goes through another image, where what
        // shines in it gets its glow.
        let look = smooth.then(|| look_of(&view, &self.settings));
        if look.is_some() {
            let size = match self.settings.display_mode {
                DisplayMode::Widescreen => screen,
                DisplayMode::Classic => CLASSIC_SIZE,
            };
            let scene = glow.scene(gpu, size);
            let batch = &self.world_batch;
            sprites.draw(gpu, &mut frame.encoder, scene, view, batch, Some(BLACK));
        }
        match self.settings.display_mode {
            DisplayMode::Widescreen => {
                let (target, encoder) = frame.target_and_encoder(gpu);
                match look {
                    Some(look) => glow.draw(gpu, encoder, target, look),
                    None => {
                        let batch = &self.world_batch;
                        sprites.draw(gpu, encoder, target, view, batch, Some(BLACK));
                    }
                }
                let ui_view = View {
                    offset: [0.0, 0.0],
                    scale: ui_scale,
                    recolor: 0,
                    sky: None,
                    tall: [0.0; 4],
                    smooth: false,
                };
                let (target, encoder) = frame.target_and_encoder(gpu);
                sprites.draw(gpu, encoder, target, ui_view, &self.overlay_batch, None);
            }
            DisplayMode::Classic => {
                let (target, encoder) = (classic.target(), &mut frame.encoder);
                match look {
                    Some(look) => glow.draw(gpu, encoder, target, look),
                    None => {
                        let batch = &self.world_batch;
                        sprites.draw(gpu, encoder, target, view, batch, Some(BLACK));
                    }
                }
                let ui_view = View::IDENTITY;
                sprites.draw(
                    gpu,
                    &mut frame.encoder,
                    classic.target(),
                    ui_view,
                    &self.overlay_batch,
                    None,
                );
                let dest = layout::classic_rect(screen);
                let (target, encoder) = frame.target_and_encoder(gpu);
                blitter.draw(gpu, encoder, target, classic, dest);
            }
        }
        if !self.debug_batch.is_empty() {
            let ui_view = View {
                offset: [0.0, 0.0],
                scale: ui_scale,
                recolor: 0,
                sky: None,
                tall: [0.0; 4],
                smooth: false,
            };
            let (target, encoder) = frame.target_and_encoder(gpu);
            sprites.draw(gpu, encoder, target, ui_view, &self.debug_batch, None);
        }
        if !self.console_batch.is_empty() {
            let (target, encoder) = frame.target_and_encoder(gpu);
            let batch = &self.console_batch;
            sprites.draw(gpu, encoder, target, View::IDENTITY, batch, None);
        }
        gpu.end_frame(frame);
        self.parts.gpu = listed.elapsed();
    }

    /// Draws the open menu: a 640×480 picture in the middle of the window,
    /// with black around it.
    fn render_menu(&mut self) {
        let values = self.menu_values();
        let (Some(g), Some(menu)) = (&mut self.graphics, &self.menu) else {
            return;
        };
        self.overlay_batch.clear();
        let gamma = self.settings.gamma;
        if let Some(options) = self.game_menu.as_ref().or(self.leaving.menu.as_ref()) {
            // Drawn like over the game, with the game's colors.
            let parts = (&g.fonts, &g.game_menu, &g.boxes);
            let turn = menu_turn(self.opened);
            options.draw(&mut self.overlay_batch, parts, [0.0; 2], &values, turn);
            let shown = g.reload_palette(&mut self.assets, &self.world, gamma);
            if let Err(e) = shown {
                log::warn!("{e}");
            }
        } else {
            g.menu.draw(&mut self.overlay_batch, menu);
            let palette = g.menu.palette(menu.screen()).brightened(gamma);
            g.sprites.set_palette(&g.gpu, &palette);
        }
        g.draw_boxed(&self.overlay_batch, View::IDENTITY);
    }

    /// Sleeps until the next frame is due when an FPS cap is set.
    fn limit_fps(&mut self) {
        let Some(cap) = self.settings.fps_cap else {
            self.next_deadline = None;
            return;
        };
        let period = Duration::from_secs_f64(1.0 / f64::from(cap.max(1)));
        let now = Instant::now();
        let deadline = self.next_deadline.map_or(now + period, |d| d + period);
        if deadline > now {
            // std's sleep uses a high-resolution timer on Windows 10+.
            std::thread::sleep(deadline - now);
            self.next_deadline = Some(deadline);
        } else {
            // We're late: don't try to catch up, just start counting again.
            self.next_deadline = Some(now);
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.graphics.is_some() {
            return;
        }
        match self.create_graphics(event_loop) {
            Ok(graphics) => {
                self.graphics = Some(graphics);
                self.gamepad.open();
                if self.is_launcher() {
                    // Quiet: the movies and the music are the chosen game's.
                } else if self.menu.is_some() {
                    self.play_opening();
                } else {
                    self.start_music();
                }
            }
            Err(e) => {
                self.error = Some(e);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                if self.save_on_leaving() {
                    event_loop.exit();
                }
            }
            WindowEvent::Resized(size) => {
                if let Some(g) = &mut self.graphics {
                    g.gpu.resize(size.width, size.height);
                }
                self.window_resized((size.width, size.height));
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse_moved(Some((position.x as f32, position.y as f32)));
            }
            WindowEvent::CursorLeft { .. } if self.keep_mouse => {}
            WindowEvent::CursorLeft { .. } => self.mouse_moved(None),
            WindowEvent::MouseInput { state, .. }
                if self.town_map_shown && state == ElementState::Pressed =>
            {
                self.town_map_shown = false;
            }
            WindowEvent::KeyboardInput { event, .. }
                if self.town_map_shown && event.state == ElementState::Pressed =>
            {
                self.town_map_shown = false;
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.use_mouse();
                let down = state == ElementState::Pressed;
                match button {
                    MouseButton::Left => self.input.left_button(down),
                    MouseButton::Right => self.input.right_button(down),
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. }
                if self.chat.is_open() || self.console.is_open() =>
            {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y.signum() as f32,
                };
                let steps = steps.round() as i32;
                match self.console.is_open() {
                    true => self.console.scroll(steps),
                    false => self.chat.scroll(steps),
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::Focused(focused) => {
                self.focused = focused;
                if focused {
                    self.look_for_heroes();
                }
                if !focused {
                    self.input.release_all();
                    self.gamepad.pad.release_all();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    let down = event.state == ElementState::Pressed;
                    let alt = self.modifiers.alt_key();
                    let text = event.text.as_deref();
                    self.use_key(code, text, (down, event.repeat), alt, event_loop);
                }
            }
            WindowEvent::RedrawRequested => self.frame(event_loop),
            _ => {}
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.save_settings();
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        // Draw continuously: as soon as one frame is done, ask for the next.
        if let Some(window) = self.graphics.as_ref().and_then(|g| g.window.as_ref()) {
            window.request_redraw();
        }
    }
}

/// Collects the monsters that may be visible, with the pillar each stands
/// on (which decides when it's drawn among the town's walls).
fn collect_monsters(
    visible: &mut Vec<Standing>,
    world: &Sandbox,
    origin: Vec2,
    monsters: &[WalkSprites],
    area: &World,
    view: [f32; 4],
    alpha: f32,
) {
    visible.clear();
    if monsters.is_empty() {
        return;
    }
    let [left, top, width, height] = view;
    let (right, bottom) = (left + width, top + height);
    const MARGIN: f32 = 160.0;
    for (_, walker) in world.walkers.iter() {
        let p = walker.interpolated_position(alpha) + origin;
        if p.x < left - MARGIN
            || p.x > right + MARGIN
            || p.y < top - MARGIN
            || p.y > bottom + MARGIN
        {
            continue;
        }
        // In the dungeon, monsters show only where the player can see.
        let pillar = pillar_at(p);
        if area.area != Area::Town && !area.vision.is_visible(pillar) {
            continue;
        }
        let sprites = &monsters[walker.variant as usize % monsters.len()];
        let frames =
            &sprites.directions[walker.direction.sprite_group() % sprites.directions.len()];
        if frames.is_empty() {
            continue;
        }
        // The position is the monster's feet: the bottom center of the frame
        // (Diablo's frames have a little room below the feet).
        visible.push(Standing {
            pillar,
            pos: [
                p.x - sprites.size.0 as f32 / 2.0,
                p.y - sprites.size.1 as f32 + 16.0,
            ],
            sprite: frames[walker.frame as usize % frames.len()],
            recolor: sprites.recolor,
            full_light: false,
        });
    }
}

/// Puts the window into the mode the settings ask for.
fn apply_window_mode(window: &Window, settings: &DisplaySettings) {
    let fullscreen = match settings.window_mode {
        WindowMode::Windowed => None,
        WindowMode::Borderless => Some(Fullscreen::Borderless(window.current_monitor())),
        WindowMode::Exclusive => match exclusive_video_mode(window, settings.fullscreen_size) {
            Some(mode) => Some(Fullscreen::Exclusive(mode)),
            None => {
                log::warn!(
                    "the monitor has no {}x{} mode; using borderless fullscreen",
                    settings.fullscreen_size.0,
                    settings.fullscreen_size.1
                );
                Some(Fullscreen::Borderless(window.current_monitor()))
            }
        },
    };
    window.set_fullscreen(fullscreen);
    if settings.window_mode == WindowMode::Windowed {
        let (w, h) = settings.windowed_size;
        let _ = window.request_inner_size(PhysicalSize::new(w, h));
    }
}

/// The monitor's video mode with the wanted size and the highest refresh rate.
fn exclusive_video_mode(window: &Window, size: (u32, u32)) -> Option<VideoModeHandle> {
    let monitor = window
        .current_monitor()
        .or_else(|| window.primary_monitor())?;
    monitor
        .video_modes()
        .filter(|mode| mode.size() == PhysicalSize::new(size.0, size.1))
        .max_by_key(|mode| (mode.refresh_rate_millihertz(), mode.bit_depth()))
}

/// The overlay's location line: area, theme, square and seed.
fn location(world: &World, seed: u64) -> String {
    let (x, y) = world.player.square();
    let theme = world
        .dungeon
        .as_ref()
        .map(|d| format!(" ({:?}, palette {})", d.theme, d.palette + 1))
        .unwrap_or_default();
    format!("{}{theme} at {x},{y}  seed {seed:x}", world.area.name())
}

/// The speedrun clock's text for `ticks` of play: hours, minutes, seconds
/// and tenths, "1:02:03.4".
fn clock_text(ticks: u64) -> String {
    let per_second = u64::from(d1_core::time::TICKS_PER_SECOND);
    let seconds = ticks / per_second;
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    let tenths = ticks % per_second * 10 / per_second;
    format!("{h}:{m:02}:{s:02}.{tenths}")
}

/// Draws the clock's `text` ending at `at`. Every digit gets the same room,
/// so the clock doesn't shake as it runs.
fn draw_clock(batch: &mut SpriteBatch, font: &Font, text: &str, at: [f32; 2]) {
    let digit = ('0'..='9').map(|c| font.width(&c.to_string()));
    let digit = digit.fold(0.0, f32::max);
    let mut x = at[0];
    for c in text.chars().rev() {
        let letter = c.to_string();
        let room = if c.is_ascii_digit() {
            digit
        } else {
            font.width(&letter)
        };
        x -= room;
        font.draw(batch, &letter, [x, at[1]], TextColor::Gold);
        x -= 1.0;
    }
}

/// Where the point `p` of the world, seen through `view`, is on the UI at
/// `frame`.
fn on_ui(p: Vec2, view: &View, frame: &UiFrame, classic: bool) -> (f32, f32) {
    let x = (p.x - view.offset[0]) * view.scale;
    let y = (p.y - view.offset[1]) * view.scale;
    if classic { (x, y) } else { frame.point((x, y)) }
}

/// Keys that do nothing by themselves.
fn is_modifier(key: KeyCode) -> bool {
    use KeyCode::*;
    matches!(
        key,
        AltLeft | AltRight | ControlLeft | ControlRight | ShiftLeft | ShiftRight
    )
}

/// Debug (`--gear`): the hero wears some of the best unique items, known.
fn wear_best(hero: &mut Character, rng: &mut Rng) {
    use d1_core::inventory::BodySlot;
    let uniques = &d1_core::item_data::item_tables().uniques;
    let best = [
        ("The Grandfather", BodySlot::LeftHand),
        ("Stormshield", BodySlot::RightHand),
        ("Royal Circlet", BodySlot::Head),
        ("Arkaine's Valor", BodySlot::Chest),
        ("Optic Amulet", BodySlot::Neck),
        ("Ring of Engagement", BodySlot::LeftRing),
        ("Ring of Engagement", BodySlot::RightRing),
    ];
    for (name, slot) in best {
        let Some(unique) = uniques.iter().position(|u| u.name == name) else {
            continue;
        };
        let mut item = Item::unique_item(unique, rng);
        item.identified = true;
        // What was worn there before is let go.
        let _ = hero.inventory.wear(item, slot);
    }
    hero.update_gear();
    hero.heal_fully();
}

/// The rows of the hero stats page (H).
fn hero_stats_rows(world: &World) -> Vec<(&'static str, String)> {
    let hero = &world.player.stats;
    let record = &hero.record;
    let minutes = record.played_ticks / (60 * 20);
    let rules = world.quests.rules;
    let mut picked = Vec::new();
    if rules.more_gold {
        picked.push("GOLD");
    }
    if rules.tough_monsters {
        picked.push("TOUGH");
    }
    if rules.no_potions {
        picked.push("NO POTIONS");
    }
    let rested = hero.rested_ticks.div_ceil(60 * 20);
    vec![
        (
            "TIME PLAYED",
            format!("{}H {:02}M", minutes / 60, minutes % 60),
        ),
        ("MONSTERS SLAIN", record.slain.to_string()),
        ("UNIQUE MONSTERS SLAIN", record.bosses_slain.to_string()),
        ("TIMES FALLEN", record.deaths.to_string()),
        ("GOLD FOUND", record.gold_found.to_string()),
        ("DEEPEST LEVEL", record.deepest.to_string()),
        ("BOUNTIES DONE", hero.bounties_done.to_string()),
        ("LUCKY BOXES OPENED", record.boxes_opened.to_string()),
        ("NIGHTS AT OGDEN'S", record.rests.to_string()),
        (
            "RESTED",
            if rested > 0 {
                format!("{rested} MIN")
            } else {
                "NO".into()
            },
        ),
        ("DIFFICULTY", world.quests.difficulty.name().to_uppercase()),
        (
            "GAME RULES",
            if picked.is_empty() {
                "NONE".into()
            } else {
                picked.join(", ")
            },
        ),
    ]
}

/// The quest log of `world`, with Cain's bounty under way at the bottom
/// (not in a classic game).
fn quest_log_of(world: &World, classic: bool) -> QuestLog {
    let hero = &world.player.stats;
    let bounty = hero.bounty.as_ref().filter(|_| !classic).map(|b| {
        if b.is_done(hero) {
            "DONE, SEE CAIN".to_string()
        } else if b.bring.is_some() {
            format!("BRING: {}", b.what())
        } else {
            format!("{}: {} OF {}", b.what(), b.slain(hero), b.count)
        }
    });
    QuestLog::new(&world.quests, bounty)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speedrun_clock_reads_hours_minutes_and_seconds() {
        assert_eq!(clock_text(0), "0:00:00.0");
        assert_eq!(clock_text(20 * 125 + 7), "0:02:05.3");
        assert_eq!(clock_text(20 * 3723 + 19), "1:02:03.9");
    }

    #[test]
    fn the_test_switches_give_a_strong_hero_next_to_diablo() {
        let args = "--assets ../../assets --hellfire --level 16 --only-bosses --by-boss --gear \
                    --hero-level 50 --no-movies --mute";
        let settings = crate::settings::Settings::default();
        let Ok(crate::Command::Run(options)) =
            crate::parse_args(args.split_whitespace().map(String::from), &settings)
        else {
            panic!("the switches are known");
        };
        let Ok(app) = App::with_game(*options) else {
            return; // no game files here
        };
        let hero = &app.world.player.stats;
        assert_eq!((hero.level, hero.inventory.worn().count()), (50, 7));
    }

    #[test]
    fn the_gold_switch_fills_the_pack_once() {
        let gold_of = |args: &str| {
            let settings = crate::settings::Settings::default();
            let Ok(crate::Command::Run(options)) =
                crate::parse_args(args.split_whitespace().map(String::from), &settings)
            else {
                panic!("the switches are known");
            };
            App::new(*options)
                .ok()
                .map(|app| app.world.player.stats.inventory.gold())
        };
        let plain = "--assets ../../assets --class rogue --no-movies --mute";
        let Some(before) = gold_of(plain) else {
            return; // no game files here
        };
        assert_eq!(
            gold_of(&format!("{plain} --gold 50000")),
            Some(before + 50_000)
        );
    }

    #[test]
    fn the_night_at_ogdens_darkens_and_lights_up_again() {
        // First the HUD goes, and only then the screen darkens.
        assert_eq!((rest_hud(0.0), rest_shade(0.0)), (1.0, 0.0));
        assert!((rest_hud(0.3) - 0.5).abs() < 0.01);
        assert_eq!((rest_hud(0.6), rest_shade(0.6)), (0.0, 0.0));
        assert!((rest_shade(1.35) - 0.5).abs() < 0.01);
        assert_eq!((rest_hud(2.6), rest_shade(2.6)), (0.0, 1.0));
        assert!((rest_shade(3.85) - 0.5).abs() < 0.01);
        // Light again, then the HUD comes back.
        assert_eq!((rest_hud(4.6), rest_shade(4.6)), (0.0, 0.0));
        assert_eq!(
            (rest_hud(REST_NIGHT + 0.1), rest_shade(REST_NIGHT + 0.1)),
            (1.0, 0.0)
        );
    }

    #[test]
    fn the_test_gear_is_worn_and_works() {
        let mut hero = Character::starting_in(Class::Warrior, false);
        hero.rise_to(50);
        wear_best(&mut hero, &mut Rng::new(1));
        let worn: Vec<_> = hero.inventory.worn().collect();
        assert_eq!(worn.len(), 7);
        assert!(
            worn.iter()
                .all(|(_, item)| item.powers_work() && item.identified)
        );
    }
}
