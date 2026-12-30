//! The menu over the game (Esc), in the big gold font, and the settings: a
//! see-through box with tabs, like the stores (see `docs/mechanics/ui.md`).
//!
//! [`GameMenu`] tracks the open page and the marked line. It keeps no
//! settings: the current ones come in as [`Values`], and changes go out as
//! [`GameMenuEvent`]s.

use d1_assets::Assets;
use d1_render::{Gpu, Shade, SpriteBatch, SpriteHandle, SpriteRenderer};

use crate::motion::Fade;
use crate::text_box::BoxArt;
use crate::{Font, FontSize, Fonts, TextColor, load_pictures};

/// The menu over the game: the height of a line, and where the first one
/// starts (on the original's 640×480 view).
const LINE: f32 = 45.0;
const TEXT_TOP: f32 = 110.0;
/// A line can be clicked from here on.
const CLICK_TOP: f32 = 117.0;
/// The middle of the view.
const CENTER: f32 = 320.0;
/// The pentagrams beside the marked line.
const MARKER_TOP: f32 = 4.0;
const MARKER_LEFT: f32 = 54.0;
const MARKER_RIGHT: f32 = 4.0;
/// The logo's lower edge.
const LOGO_BOTTOM: f32 = 103.0;
/// How much the game behind the menu and the settings is darkened.
const DIM: [u8; 4] = [0, 0, 0, 110];

/// The settings, in the wide text box. The tabs: their top, the room they
/// spread over, and the line under the open one.
const TABS_TOP: f32 = 46.0;
const TABS_LEFT: f32 = 80.0;
const TABS_RIGHT: f32 = 560.0;
const TAB_LINE: f32 = 61.0;
/// The lines across the box, above and below the settings.
const TOP_DIVIDER: f32 = 70.0;
const BOTTOM_DIVIDER: f32 = 244.0;
/// The settings: the first one's top, and the height of each.
const ROWS_TOP: f32 = 80.0;
const ROW: f32 = 20.0;
/// Where a setting's name starts and its value ends. A slider runs from
/// `SLIDER_LEFT` to the value's end.
const NAME_LEFT: f32 = 120.0;
const VALUE_RIGHT: f32 = 520.0;
const SLIDER_LEFT: f32 = 370.0;
/// The line about the marked setting, and the way back.
const ABOUT_TOP: f32 = 256.0;
const BACK_TOP: f32 = 284.0;
const BACK: &str = "BACK";
/// Said under the settings while the tabs are marked.
const TABS_ABOUT: &str = "LEFT AND RIGHT TURN THE PAGES";
/// The slider's colors: the bar, the filled part and the knob.
const TRACK: [u8; 4] = [90, 80, 64, 255];
const FILLED: [u8; 4] = [196, 160, 90, 255];
const KNOB: [u8; 4] = [230, 200, 140, 255];
/// The keys, in the small font: the height of a line, and the columns (the
/// functions, the spells, the belt): where names start and keys end.
const KEY_LINE: f32 = 13.0;
const KEY_COLUMNS: [(f32, f32); 3] = [(98.0, 268.0), (296.0, 404.0), (432.0, 540.0)];
/// The first key and the last line of each column.
const KEY_FIRST: [usize; 3] = [0, 12, 20];
const KEY_LAST: [usize; 3] = [11, 7, 7];
/// The column and line of what sets all keys back.
const RESET_PLACE: (usize, usize) = (1, 9);
/// Two fixed uses of the keyboard, under it.
const KEY_NOTES: [&str; 2] = [
    "ALT: ITEM NAMES   ENTER: CHAT",
    "SHIFT+CLICK: QUICK MOVE, STAND",
];
const KEY_ABOUT: &str = "ENTER OR A CLICK, THEN PRESS THE NEW KEY";
const WAIT_ABOUT: &str = "PRESS THE NEW KEY. ESC LEAVES IT AS IT IS";

/// How long the menu, and a page, takes to fade in or out.
const OPENING: f32 = 0.18;
const CLOSING: f32 = 0.18;
const PAGE_OUT: f32 = 0.08;
const PAGE_IN: f32 = 0.12;

/// A tab of the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Game,
    Display,
    Graphics,
    Sound,
    Extras,
    Keys,
}

impl Tab {
    const ALL: [Tab; 6] = [
        Tab::Game,
        Tab::Display,
        Tab::Graphics,
        Tab::Sound,
        Tab::Extras,
        Tab::Keys,
    ];

    fn name(self) -> &'static str {
        match self {
            Tab::Game => "GAME",
            Tab::Display => "DISPLAY",
            Tab::Graphics => "GRAPHICS",
            Tab::Sound => "SOUND",
            Tab::Extras => "EXTRAS",
            Tab::Keys => "KEYS",
        }
    }

    /// The tabs with something on them: a classic game has fewer.
    fn shown(values: &Values) -> Vec<Tab> {
        let mut tabs = Tab::ALL.to_vec();
        tabs.retain(|&tab| !GameMenu::lines_of(Page::Settings(tab), values).is_empty());
        tabs
    }

    /// The one of `tabs` to the right (or left), going round.
    fn next(self, tabs: &[Tab], right: bool) -> Tab {
        let i = tabs.iter().position(|&t| t == self).unwrap_or(0);
        let by = if right { 1 } else { tabs.len() - 1 };
        tabs[(i + by) % tabs.len()]
    }
}

/// A page of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    /// The menu over the game.
    Menu,
    Settings(Tab),
}

/// What the marked line is on a settings page. Its lines are numbered from
/// the tabs (0) over the settings to the way back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spot {
    Tabs,
    Row(usize),
    Back,
}

impl Spot {
    /// What line `line` is with `rows` settings on the page.
    fn of(line: usize, rows: usize) -> Spot {
        match line {
            0 => Spot::Tabs,
            line if line > rows => Spot::Back,
            line => Spot::Row(line - 1),
        }
    }
}

/// What a line of the menu is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)] // the names say it
pub enum Choice {
    Options,
    NewGame,
    SaveGame,
    LoadGame,
    /// The dead hero begins again in town (with others in the game).
    Restart,
    Quit,
    Music,
    Sound,
    Voices,
    Footsteps,
    Echo,
    Animations,
    MonsterLife,
    /// Life bars over the other heroes, on or off.
    FriendLife,
    ExpText,
    CompareItems,
    MoveWindows,
    TalkMarks,
    SpeedrunClock,
    PlainNames,
    PauseAway,
    UniqueSound,
    AutoGold,
    ExpBar,
    FastTown,
    BeltRefill,
    Discord,
    /// The key on this place of [`Values::keys`].
    Key(usize),
    ResetKeys,
    ShowFps,
    Gamma,
    Light,
    LightStrength,
    Glow,
    LightColors,
    Flicker,
    DarkCorners,
    Sparks,
    Blood,
    Speed,
    Window,
    View,
    Vsync,
    FpsLimit,
    UiSize,
    Zoom,
}

/// Settings of things the original doesn't have: a classic game is without
/// them.
fn is_ours(choice: Choice) -> bool {
    use Choice::*;
    let play = matches!(
        choice,
        Speed
            | MonsterLife
            | FriendLife
            | ExpText
            | CompareItems
            | Animations
            | MoveWindows
            | FastTown
    );
    let extras = matches!(
        choice,
        TalkMarks | SpeedrunClock | PlainNames | AutoGold | BeltRefill | ExpBar | UniqueSound
    );
    let light = matches!(
        choice,
        Light | LightStrength | Glow | LightColors | Flicker | DarkCorners | Sparks | Blood
    );
    play || extras || light || choice == Echo
}

/// How the settings are now.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Values {
    /// In multiplayer (which isn't saved): the hero is dead and can restart
    /// in town.
    pub can_restart: Option<bool>,
    /// A classic game: what is ours can't be turned on.
    pub classic: bool,
    /// The game can be saved now.
    pub can_save: bool,
    /// There is a saved game of this hero.
    pub can_load: bool,
    /// Volumes from 0 to 1; `None` without a sound device.
    pub music: Option<f32>,
    #[allow(missing_docs)]
    pub sound: Option<f32>,
    #[allow(missing_docs)]
    pub voices: Option<f32>,
    /// Footsteps can be heard.
    pub footsteps: bool,
    /// Sounds echo in the dungeon.
    pub echo: bool,
    /// Panels slide and menus fade.
    pub animations: bool,
    /// Bars show how much life the monsters have left.
    pub monster_life: bool,
    /// Bars show the life of the other heroes in multiplayer.
    pub friend_life: bool,
    /// The experience of a kill floats up from the monster.
    pub exp_text: bool,
    /// Items in the inventory are compared with what the hero wears.
    pub compare_items: bool,
    /// The side panels have a handle to drag them around the screen.
    pub move_windows: bool,
    /// Townspeople with news get a gold mark over their head.
    pub talk_marks: bool,
    /// A clock in the corner runs from the start of the game.
    pub speedrun_clock: bool,
    /// The names of plain items on the floor are shown too.
    pub plain_names: bool,
    /// The game pauses while its window isn't in front (playing alone).
    pub pause_away: bool,
    /// A sound rings when a unique item drops.
    pub unique_sound: bool,
    /// Gold beside the hero is picked up while walking.
    pub auto_gold: bool,
    /// The XP bar is shown above the belt.
    pub exp_bar: bool,
    /// Heroes walk faster in town.
    pub fast_town: bool,
    /// A potion drunk from the belt is replaced from the pack.
    pub belt_refill: bool,
    /// Discord shows what the player is doing.
    pub discord: bool,
    /// What the keys do and what they are called: 12 functions, 8 spells,
    /// 8 belt places.
    pub keys: Vec<(String, String)>,
    /// The frames per second are shown.
    pub show_fps: bool,
    /// Brightness from 0 (the original colors) to 1.
    pub gamma: f32,
    /// Light is smooth and walls throw shadows, unlike in the original.
    pub smooth_light: bool,
    /// How that light looks, each from 0 to 1 (0.5 as made): how bright,
    /// how much glow, how deep the colors, how dark the corners.
    pub light_strength: f32,
    #[allow(missing_docs)]
    pub glow: f32,
    #[allow(missing_docs)]
    pub light_colors: f32,
    #[allow(missing_docs)]
    pub dark_corners: f32,
    /// Fires and lava flicker in that light.
    pub flicker: bool,
    /// Sparks and smoke rise from fires, and dust floats in the light.
    pub sparks: bool,
    /// Dying monsters leave blood on floors and walls.
    pub blood: bool,
    /// Game speed from 0 (normal) to 1 (fastest).
    pub speed: f32,
    /// In words: the window mode, the view, the frame limit, the UI size
    /// and the world zoom.
    pub window: String,
    #[allow(missing_docs)]
    pub view: String,
    /// VSync is on.
    pub vsync: bool,
    #[allow(missing_docs)]
    pub fps_limit: String,
    #[allow(missing_docs)]
    pub ui_size: String,
    #[allow(missing_docs)]
    pub zoom: String,
}

/// One line as it is shown.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    choice: Choice,
    /// What it is called.
    text: String,
    /// The setting now, in words, if it has several possibilities.
    value: Option<String>,
    /// Where the slider's knob is, 0 to 1.
    slider: Option<f32>,
    enabled: bool,
    /// A short line about the setting, shown under the settings.
    about: &'static str,
}

/// A key that does something in the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)] // the names say it
pub enum GameMenuKey {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
}

/// What a key or the mouse did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GameMenuEvent {
    /// Nothing to hear or do.
    Nothing,
    /// Another line or page: only the sound.
    Moved,
    /// This line was chosen; with several possibilities the next one.
    Chosen(Choice),
    /// The possibility before the one shown now was chosen.
    ChosenBefore(Choice),
    /// This slider was moved to a place between 0 and 1.
    Slid(Choice, f32),
    /// The menu is closed.
    Closed,
}

/// The open menu.
#[derive(Debug, Clone, PartialEq)]
pub struct GameMenu {
    page: Page,
    line: usize,
    /// The page the menu was opened with: Esc closes it from here.
    first: Page,
    /// The slider held with the mouse.
    dragging: Option<Choice>,
    /// The key (of [`Values::keys`]) the player is choosing now.
    waiting: Option<usize>,
    /// Where the mouse was last: only when it moves does it mark lines.
    mouse: Option<(f32, f32)>,
    /// How much of the menu can be seen, of its page, and of the settings
    /// box (which stays while the tabs change).
    opened: Fade,
    turned: Fade,
    boxed: Fade,
    /// The page before this one and its marked line, until it has faded.
    leaving: Option<(Page, usize)>,
}

impl GameMenu {
    /// The menu of a running game. If the hero is dead (can't save),
    /// "load" is marked.
    pub fn in_game(values: &Values) -> GameMenu {
        let mut menu = GameMenu::open(Page::Menu);
        let first = match (values.can_save, values.can_load) {
            _ if values.can_restart == Some(true) => Choice::Restart,
            (true, _) => Choice::SaveGame,
            (false, true) => Choice::LoadGame,
            (false, false) => Choice::Options,
        };
        let lines = menu.lines(values);
        menu.line = lines.iter().position(|l| l.choice == first).unwrap_or(0);
        menu
    }

    /// Only the settings, for the main menu.
    pub fn options() -> GameMenu {
        GameMenu::open(Page::Settings(Tab::Game))
    }

    fn open(page: Page) -> GameMenu {
        let boxed = match page {
            Page::Menu => Fade::default(),
            Page::Settings(_) => Fade::full(),
        };
        GameMenu {
            page,
            line: 0,
            first: page,
            dragging: None,
            waiting: None,
            mouse: None,
            opened: Fade::default(),
            turned: Fade::full(),
            boxed,
            leaving: None,
        }
    }

    /// Lets `seconds` go by for what moves. A closed menu (not `open`) fades
    /// away.
    pub fn animate(&mut self, seconds: f32, open: bool) {
        let whole = if open { OPENING } else { CLOSING };
        self.opened.step(open, whole, seconds);
        // The box is there while settings are shown and come next.
        let shown = self.leaving.map_or(self.page, |(page, _)| page);
        let boxed = matches!((shown, self.page), (Page::Settings(_), Page::Settings(_)));
        let whole = if boxed { PAGE_IN } else { PAGE_OUT };
        self.boxed.step(boxed, whole, seconds);
        if self.leaving.is_some() {
            self.turned.step(false, PAGE_OUT, seconds);
            if self.turned.shown() == 0.0 {
                self.leaving = None;
            }
        }
        if self.leaving.is_none() {
            self.turned.step(true, PAGE_IN, seconds);
        }
    }

    /// True if nothing of the menu can be seen.
    pub fn is_gone(&self) -> bool {
        self.opened.shown() == 0.0
    }

    fn lines(&self, values: &Values) -> Vec<Line> {
        GameMenu::lines_of(self.page, values)
    }

    /// The lines of the menu over the game, or the settings of a tab.
    fn lines_of(page: Page, values: &Values) -> Vec<Line> {
        let mut lines = GameMenu::all_lines_of(page, values);
        lines.retain(|line| !(values.classic && is_ours(line.choice)));
        lines
    }

    fn all_lines_of(page: Page, values: &Values) -> Vec<Line> {
        use Choice::*;
        let text = |choice, text: &str| Line {
            choice,
            text: text.to_string(),
            value: None,
            slider: None,
            enabled: true,
            about: "",
        };
        let says = |choice, name: &str, value: &str, about| Line {
            value: Some(value.to_string()),
            about,
            ..text(choice, name)
        };
        let switch =
            |choice, name, on, about| says(choice, name, if on { "ON" } else { "OFF" }, about);
        let slider = |choice, name: &str, at: f32, about| Line {
            slider: Some(at.clamp(0.0, 1.0)),
            about,
            ..text(choice, name)
        };
        let volume = |choice, name: &str, at: Option<f32>, about| match at {
            Some(at) => slider(choice, name, at, about),
            None => Line {
                enabled: false,
                ..says(choice, name, "NO SOUND", "")
            },
        };
        let Page::Settings(tab) = page else {
            let maybe = |choice, name: &str, enabled| Line {
                enabled,
                ..text(choice, name)
            };
            if let Some(can_restart) = values.can_restart {
                return vec![
                    maybe(Restart, "RESTART IN TOWN", can_restart),
                    text(Options, "SETTINGS"),
                    text(NewGame, "NEW GAME"),
                    text(Quit, "QUIT GAME"),
                ];
            }
            return vec![
                maybe(SaveGame, "SAVE GAME", values.can_save),
                text(Options, "SETTINGS"),
                text(NewGame, "NEW GAME"),
                maybe(LoadGame, "LOAD GAME", values.can_load),
                text(Quit, "QUIT GAME"),
            ];
        };
        let v = values;
        match tab {
            Tab::Game => vec![
                slider(
                    Speed,
                    "SPEED",
                    v.speed,
                    "LEFT IS THE ORIGINAL SPEED, RIGHT IS 2.5 TIMES AS FAST",
                ),
                switch(
                    MonsterLife,
                    "MONSTER LIFE",
                    v.monster_life,
                    "BARS SHOW HOW MUCH LIFE THE MONSTERS HAVE LEFT",
                ),
                switch(
                    FriendLife,
                    "FRIENDS' LIFE",
                    v.friend_life,
                    "MULTIPLAYER: BARS SHOW HOW MUCH LIFE THE OTHERS HAVE LEFT",
                ),
                switch(
                    ExpText,
                    "XP TEXT",
                    v.exp_text,
                    "THE XP OF A KILL RISES FROM THE MONSTER",
                ),
                switch(
                    CompareItems,
                    "COMPARE ITEMS",
                    v.compare_items,
                    "ITEMS ARE COMPARED WITH WHAT THE HERO WEARS",
                ),
                switch(
                    Animations,
                    "ANIMATIONS",
                    v.animations,
                    "PANELS SLIDE AND MENUS FADE",
                ),
                switch(
                    MoveWindows,
                    "MOVE WINDOWS",
                    v.move_windows,
                    "THE PANELS GET A HANDLE TO DRAG THEM ANYWHERE",
                ),
                switch(
                    FastTown,
                    "FAST TOWN WALK",
                    v.fast_town,
                    "THE HERO WALKS FASTER IN TRISTRAM",
                ),
            ],
            Tab::Display => vec![
                says(
                    Window,
                    "SCREEN",
                    &v.window,
                    "WINDOW OR FULLSCREEN (ALT+ENTER)",
                ),
                says(
                    View,
                    "VIEW",
                    &v.view,
                    "WIDE SHOWS MORE OF THE WORLD, 4:3 IS THE ORIGINAL (V)",
                ),
                says(Zoom, "ZOOM", &v.zoom, "HOW BIG THE WORLD IS DRAWN"),
                says(
                    UiSize,
                    "PANELS",
                    &v.ui_size,
                    "HOW BIG THE PANELS AND THEIR TEXT ARE",
                ),
                slider(Gamma, "GAMMA", v.gamma, "MAKES THE WHOLE GAME BRIGHTER"),
                switch(
                    Vsync,
                    "VSYNC",
                    v.vsync,
                    "WAITS FOR THE SCREEN, SO PICTURES DON'T TEAR",
                ),
                says(
                    FpsLimit,
                    "FPS LIMIT",
                    &v.fps_limit,
                    "THE MOST PICTURES DRAWN IN A SECOND",
                ),
                switch(
                    ShowFps,
                    "SHOW FPS",
                    v.show_fps,
                    "FRAMES PER SECOND IN THE TOP RIGHT CORNER (F)",
                ),
            ],
            Tab::Graphics => {
                let light = if v.smooth_light { "NEW" } else { "ORIGINAL" };
                // These only change our own light.
                let new = |line: Line| Line {
                    enabled: v.smooth_light,
                    ..line
                };
                vec![
                    says(
                        Light,
                        "LIGHT",
                        light,
                        "NEW: SMOOTH LIGHT AND SHADOWS. ORIGINAL: AS IN 1996",
                    ),
                    new(slider(
                        LightStrength,
                        "LIGHT STRENGTH",
                        v.light_strength,
                        "HOW BRIGHT TORCHES, SPELLS AND THE HERO'S LIGHT ARE",
                    )),
                    new(slider(
                        Glow,
                        "GLOW",
                        v.glow,
                        "HOW MUCH FIRE, LAVA AND MAGIC GLOW",
                    )),
                    new(slider(
                        LightColors,
                        "COLORS",
                        v.light_colors,
                        "LEFT: WHITE LIGHT. RIGHT: DEEP ORANGE FIRE AND COLORED MAGIC",
                    )),
                    new(switch(
                        Flicker,
                        "FLICKER",
                        v.flicker,
                        "THE LIGHT OF FIRES AND LAVA FLICKERS",
                    )),
                    new(slider(
                        DarkCorners,
                        "DARK CORNERS",
                        v.dark_corners,
                        "THE CORNERS OF THE SCREEN ARE DARKER",
                    )),
                    switch(
                        Sparks,
                        "SPARKS AND SMOKE",
                        v.sparks,
                        "SPARKS RISE FROM FIRES, DUST FLOATS IN THE LIGHT",
                    ),
                    switch(
                        Blood,
                        "BLOOD",
                        v.blood,
                        "DYING MONSTERS LEAVE BLOOD ON FLOORS AND WALLS",
                    ),
                ]
            }
            Tab::Sound => vec![
                volume(Music, "MUSIC", v.music, "HOW LOUD THE MUSIC IS"),
                volume(Sound, "EFFECTS", v.sound, "HOW LOUD THE SOUND EFFECTS ARE"),
                volume(Voices, "VOICES", v.voices, "HOW LOUD THE VOICES ARE"),
                switch(
                    Footsteps,
                    "FOOTSTEPS",
                    v.footsteps,
                    "THE HERO'S STEPS CAN BE HEARD",
                ),
                switch(Echo, "DUNGEON ECHO", v.echo, "SOUNDS ECHO IN THE DUNGEON"),
                switch(
                    UniqueSound,
                    "UNIQUE DROP SOUND",
                    v.unique_sound,
                    "A SOUND RINGS WHEN A UNIQUE ITEM DROPS",
                ),
            ],
            Tab::Extras => vec![
                switch(
                    TalkMarks,
                    "TALK MARKS",
                    v.talk_marks,
                    "! OVER TOWNSPEOPLE WITH NEWS, ? WHEN A BOUNTY IS DONE",
                ),
                switch(
                    SpeedrunClock,
                    "SPEEDRUN CLOCK",
                    v.speedrun_clock,
                    "A CLOCK OF THE HERO'S TIME PLAYED, IN THE CORNER",
                ),
                switch(
                    PlainNames,
                    "PLAIN ITEM NAMES",
                    v.plain_names,
                    "OFF: PLAIN ITEMS ON THE FLOOR SHOW NO NAME",
                ),
                switch(
                    PauseAway,
                    "PAUSE WHEN AWAY",
                    v.pause_away,
                    "PLAYING ALONE, THE GAME WAITS WHILE IN THE BACKGROUND",
                ),
                switch(
                    AutoGold,
                    "AUTO GOLD",
                    v.auto_gold,
                    "WALK UP TO GOLD TO PICK IT UP, WITHOUT A CLICK",
                ),
                switch(
                    BeltRefill,
                    "BELT REFILL",
                    v.belt_refill,
                    "DRINK FROM THE BELT, AND THE NEXT POTION COMES FROM THE PACK",
                ),
                switch(
                    ExpBar,
                    "XP BAR",
                    v.exp_bar,
                    "A THIN LINE ABOVE THE BELT FILLS UP TO THE NEXT LEVEL",
                ),
                switch(
                    Discord,
                    "DISCORD STATUS",
                    v.discord,
                    "YOUR DISCORD PROFILE SHOWS YOUR LEVEL AND WHERE YOU ARE",
                ),
            ],
            Tab::Keys => {
                let key = |(i, (name, key)): (usize, &(String, String))| {
                    Line {
                        // Without a name it does nothing now.
                        enabled: !name.is_empty(),
                        ..says(Key(i), name, key, KEY_ABOUT)
                    }
                };
                let mut lines: Vec<Line> = v.keys.iter().enumerate().map(key).collect();
                lines.push(Line {
                    about: "EVERY KEY AS IT WAS AT FIRST",
                    ..text(ResetKeys, "RESET ALL KEYS")
                });
                lines
            }
        }
    }

    /// The key (of [`Values::keys`]) that the next key pressed will replace.
    pub fn waits_for_key(&self) -> Option<usize> {
        self.waiting
    }

    /// The new key was pressed, or none is wanted.
    pub fn stop_waiting(&mut self) {
        self.waiting = None;
    }

    /// A key went down.
    pub fn key(&mut self, key: GameMenuKey, values: &Values) -> GameMenuEvent {
        use GameMenuKey::*;
        self.dragging = None;
        let lines = self.lines(values);
        let Page::Settings(tab) = self.page else {
            let count = lines.len();
            return match key {
                Up => self.step(count, count - 1, |i| lines[i].enabled),
                Down => self.step(count, 1, |i| lines[i].enabled),
                Escape => self.back(),
                Enter => self.choose(&lines[self.line], values),
                Left | Right => GameMenuEvent::Nothing,
            };
        };
        let count = lines.len() + 2;
        let enabled = |i| match Spot::of(i, lines.len()) {
            Spot::Row(row) => lines[row].enabled,
            Spot::Tabs | Spot::Back => true,
        };
        match (key, Spot::of(self.line, lines.len())) {
            (Up, _) => self.step(count, count - 1, enabled),
            (Down, _) | (Enter, Spot::Tabs) => self.step(count, 1, enabled),
            (Escape, _) | (Enter, Spot::Back) => self.back(),
            (Enter, Spot::Row(row)) => self.choose(&lines[row], values),
            (Left | Right, Spot::Tabs) => self.turn_to(
                Page::Settings(tab.next(&Tab::shown(values), key == Right)),
                0,
            ),
            (Left | Right, Spot::Row(row)) if tab == Tab::Keys => {
                self.line = (key_beside(row, key == Right) + 1).min(lines.len());
                GameMenuEvent::Moved
            }
            (Left | Right, Spot::Row(row)) => change(&lines[row], key == Left),
            (Left | Right, Spot::Back) => GameMenuEvent::Nothing,
        }
    }

    /// Moves the mark down `by` of `count` lines, and on past lines that
    /// can't be chosen.
    fn step(&mut self, count: usize, by: usize, enabled: impl Fn(usize) -> bool) -> GameMenuEvent {
        for _ in 0..count {
            self.line = (self.line + by) % count;
            if enabled(self.line) {
                break;
            }
        }
        GameMenuEvent::Moved
    }

    fn choose(&mut self, line: &Line, values: &Values) -> GameMenuEvent {
        if !line.enabled {
            return GameMenuEvent::Nothing;
        }
        if let Some(at) = line.slider {
            // From one end to the other, as in the original.
            return GameMenuEvent::Slid(line.choice, if at > 0.0 { 0.0 } else { 1.0 });
        }
        match line.choice {
            Choice::Options => self.turn_to(Page::Settings(Tab::shown(values)[0]), 0),
            Choice::Key(row) => {
                self.waiting = Some(row);
                GameMenuEvent::Moved
            }
            choice => GameMenuEvent::Chosen(choice),
        }
    }

    /// Opens `page` with `line` marked, once the old one has faded.
    fn turn_to(&mut self, page: Page, line: usize) -> GameMenuEvent {
        self.leaving.get_or_insert((self.page, self.line));
        (self.page, self.line) = (page, line);
        GameMenuEvent::Moved
    }

    /// Back to the menu over the game, with "settings" marked; from where
    /// the menu was opened it closes.
    fn back(&mut self) -> GameMenuEvent {
        match (self.page, self.first) {
            (Page::Settings(_), Page::Menu) => self.turn_to(Page::Menu, 1),
            _ => GameMenuEvent::Closed,
        }
    }

    /// The line at `at`, if it can be chosen. `width` measures text.
    fn line_at(
        &self,
        at: (f32, f32),
        (lines, tabs): (&[Line], &[Tab]),
        width: &impl Fn(FontSize, &str) -> f32,
    ) -> Option<usize> {
        if self.page == Page::Menu {
            let row = ((at.1 - CLICK_TOP) / LINE).floor();
            let index = usize::try_from(row as i32).ok()?;
            let line = lines.get(index)?;
            let half = width(FontSize::Big, &line.text) / 2.0;
            return (line.enabled && (at.0 - CENTER).abs() <= half).then_some(index);
        }
        if tab_at(at, tabs, width).is_some() {
            return Some(0);
        }
        let back = width(FontSize::Medium, BACK) / 2.0 + 10.0;
        let on_back = (BACK_TOP - 4.0..BACK_TOP + ROW + 2.0).contains(&at.1);
        if on_back && (at.0 - CENTER).abs() <= back {
            return Some(lines.len() + 1);
        }
        if self.page == Page::Settings(Tab::Keys) {
            let on = |row: &usize| {
                let (left, right, top) = key_place(*row, lines.len());
                (left - 10.0..=right + 6.0).contains(&at.0)
                    && (top - 1.0..top - 1.0 + KEY_LINE).contains(&at.1)
            };
            let on = (0..lines.len()).find(on).filter(|&row| lines[row].enabled);
            return on.map(|row| row + 1);
        }
        if !(NAME_LEFT - 24.0..=VALUE_RIGHT + 24.0).contains(&at.0) {
            return None;
        }
        let row = usize::try_from(((at.1 - ROWS_TOP + 2.0) / ROW).floor() as i32).ok()?;
        lines.get(row).filter(|l| l.enabled).map(|_| row + 1)
    }

    /// The mouse is at `at` (on the 640×480 view), without a button held. It
    /// marks the line it has moved to. `width` measures text in a font.
    pub fn point(
        &mut self,
        at: (f32, f32),
        values: &Values,
        width: impl Fn(FontSize, &str) -> f32,
    ) {
        if self.mouse == Some(at) || self.waiting.is_some() {
            return;
        }
        let moved = self.mouse.replace(at).is_some();
        let lines = self.lines(values);
        if let Some(line) = self
            .line_at(at, (&lines, &Tab::shown(values)), &width)
            .filter(|_| moved)
        {
            self.line = line;
        }
    }

    /// The left button went down at `at` (on the 640×480 view). `width`
    /// measures text in a font.
    pub fn click(
        &mut self,
        at: (f32, f32),
        values: &Values,
        width: impl Fn(FontSize, &str) -> f32,
    ) -> GameMenuEvent {
        if self.waiting.take().is_some() {
            return GameMenuEvent::Moved;
        }
        let lines = self.lines(values);
        let Some(index) = self.line_at(at, (&lines, &Tab::shown(values)), &width) else {
            return GameMenuEvent::Nothing;
        };
        self.line = index;
        let Page::Settings(tab) = self.page else {
            return self.choose(&lines[index], values);
        };
        match Spot::of(index, lines.len()) {
            Spot::Tabs => match tab_at(at, &Tab::shown(values), &width) {
                Some(other) if other != tab => self.turn_to(Page::Settings(other), 0),
                _ => GameMenuEvent::Moved,
            },
            Spot::Back => self.back(),
            Spot::Row(row) if lines[row].slider.is_some() => {
                if (SLIDER_LEFT - 6.0..=VALUE_RIGHT + 6.0).contains(&at.0) {
                    self.dragging = Some(lines[row].choice);
                    return self.drag(at.0, values);
                }
                GameMenuEvent::Moved
            }
            Spot::Row(row) => self.choose(&lines[row], values),
        }
    }

    /// The mouse, with its button still held, is at `x`: a held slider
    /// follows it.
    pub fn drag(&mut self, x: f32, values: &Values) -> GameMenuEvent {
        let Some(choice) = self.dragging else {
            return GameMenuEvent::Nothing;
        };
        let to = on_step(choice, (x - SLIDER_LEFT) / (VALUE_RIGHT - SLIDER_LEFT));
        let lines = self.lines(values);
        let now = lines.iter().find(|l| l.choice == choice);
        if now.and_then(|l| l.slider) == Some(to) {
            GameMenuEvent::Nothing
        } else {
            GameMenuEvent::Slid(choice, to)
        }
    }

    /// The mouse button went up.
    pub fn release(&mut self) {
        self.dragging = None;
    }

    /// Adds the menu to `batch` with the corner of the 640×480 view at
    /// `view`. `turn` picks the pentagrams' picture.
    pub fn draw(
        &self,
        batch: &mut SpriteBatch,
        (fonts, art, boxes): (&Fonts, &GameMenuArt, &BoxArt),
        view: [f32; 2],
        values: &Values,
        turn: usize,
    ) {
        let began = batch.len();
        batch.rect([-4000.0; 2], [9000.0; 2], DIM);
        let (page, marked) = self.leaving.unwrap_or((self.page, self.line));
        let tab = match (self.page, page) {
            (Page::Settings(tab), _) | (_, Page::Settings(tab)) => Some(tab),
            _ => None,
        };
        if let Some(tab) = tab {
            let box_began = batch.len();
            self.draw_box(batch, (fonts, boxes), tab, values, turn);
            batch.fade_since(box_began, self.boxed.shown());
        }

        let page_began = batch.len();
        match page {
            Page::Menu => {
                let logo = art.logo.size();
                let logo_at = [CENTER - (logo.0 / 2) as f32, LOGO_BOTTOM - logo.1 as f32];
                batch.sprite(art.logo, logo_at, Shade::PLAIN);
                for (i, line) in GameMenu::lines_of(page, values).iter().enumerate() {
                    let top = TEXT_TOP + i as f32 * LINE;
                    draw_line(batch, (&fonts.big, art), line, top, (i == marked, turn));
                }
            }
            Page::Settings(Tab::Keys) => {
                let lines = GameMenu::lines_of(page, values);
                let row = marked.checked_sub(1);
                draw_keys(
                    batch,
                    (&fonts.small, boxes),
                    &lines,
                    (row, self.waiting),
                    turn,
                );
            }
            Page::Settings(_) => {
                for (i, line) in GameMenu::lines_of(page, values).iter().enumerate() {
                    let top = ROWS_TOP + i as f32 * ROW;
                    let marked = (i + 1 == marked, turn);
                    draw_row(batch, (&fonts.medium, boxes), line, top, marked);
                }
            }
        }
        batch.fade_since(page_began, self.turned.shown());
        batch.move_since(began, view);
        batch.fade_since(began, self.opened.shown());
    }

    /// Draws what stays while the tabs change: the box, the tabs with `tab`
    /// open, the line about the marked setting and the way back.
    fn draw_box(
        &self,
        batch: &mut SpriteBatch,
        (fonts, boxes): (&Fonts, &BoxArt),
        tab: Tab,
        values: &Values,
        turn: usize,
    ) {
        boxes.draw_box(batch, [0.0; 2], true);
        boxes.draw_divider(batch, [0.0; 2], true, TOP_DIVIDER);
        boxes.draw_divider(batch, [0.0; 2], true, BOTTOM_DIVIDER);
        let font = &fonts.medium;
        let lines = GameMenu::lines_of(Page::Settings(tab), values);
        // Nothing is marked while the box fades away.
        let spot = matches!(self.page, Page::Settings(_)).then(|| Spot::of(self.line, lines.len()));
        let marker = |batch: &mut SpriteBatch, x: f32, top: f32| {
            boxes.draw_marker(batch, [x, top + MARKER_TOP], turn as u64);
        };
        // Small names, so that all the tabs have room between them.
        let small = &fonts.small;
        for (each, left, width) in tab_places(&Tab::shown(values), |text| small.width(text)) {
            let open = each == tab;
            let color = if open {
                TextColor::Gold
            } else {
                TextColor::Grey
            };
            small.draw(batch, each.name(), [left, TABS_TOP], color);
            if open {
                batch.rect([left, TAB_LINE], [width, 1.0], FILLED);
                if spot == Some(Spot::Tabs) {
                    let top = TABS_TOP - MARKER_TOP - 1.0;
                    marker(batch, left - 18.0, top);
                    marker(batch, left + width + 6.0, top);
                }
            }
        }
        let about = match spot {
            Some(Spot::Tabs) => TABS_ABOUT,
            Some(Spot::Row(_)) if self.waiting.is_some() => WAIT_ABOUT,
            Some(Spot::Row(row)) => lines[row].about,
            _ => "",
        };
        fonts
            .small
            .draw_centered(batch, about, [CENTER, ABOUT_TOP], TextColor::Grey);
        let on_back = spot == Some(Spot::Back);
        let color = if on_back {
            TextColor::Gold
        } else {
            TextColor::White
        };
        font.draw_centered(batch, BACK, [CENTER, BACK_TOP], color);
        if on_back {
            let half = (font.width(BACK) / 2.0).round();
            marker(batch, CENTER - half - 22.0, BACK_TOP);
            marker(batch, CENTER + half + 10.0, BACK_TOP);
        }
    }
}

/// Each of `tabs` with its left edge and width, spread with even gaps.
fn tab_places(tabs: &[Tab], width: impl Fn(&str) -> f32) -> Vec<(Tab, f32, f32)> {
    let all: f32 = tabs.iter().map(|tab| width(tab.name())).sum();
    let gap = (TABS_RIGHT - TABS_LEFT - all) / (tabs.len() - 1).max(1) as f32;
    let mut left = TABS_LEFT;
    let mut places = Vec::with_capacity(tabs.len());
    for &tab in tabs {
        let width = width(tab.name());
        places.push((tab, left.round(), width));
        left += width + gap;
    }
    places
}

/// The tab under `at`, if any.
fn tab_at(at: (f32, f32), tabs: &[Tab], width: &impl Fn(FontSize, &str) -> f32) -> Option<Tab> {
    if !(TABS_TOP - 6.0..=TAB_LINE + 4.0).contains(&at.1) {
        return None;
    }
    let places = tab_places(tabs, |text| width(FontSize::Small, text));
    places
        .into_iter()
        .find(|&(_, left, width)| (left - 10.0..=left + width + 10.0).contains(&at.0))
        .map(|(tab, ..)| tab)
}

/// What Left (`back`) or Right does to a setting.
fn change(line: &Line, back: bool) -> GameMenuEvent {
    if !line.enabled {
        return GameMenuEvent::Nothing;
    }
    if let Some(at) = line.slider {
        let one = 1.0 / steps(line.choice);
        let to = on_step(line.choice, at + if back { -one } else { one });
        return if to == at {
            GameMenuEvent::Nothing
        } else {
            GameMenuEvent::Slid(line.choice, to)
        };
    }
    match (line.value.is_some(), back) {
        (false, _) => GameMenuEvent::Nothing,
        (true, true) => GameMenuEvent::ChosenBefore(line.choice),
        (true, false) => GameMenuEvent::Chosen(line.choice),
    }
}

/// The column and line of `row` of the `rows` on the page of keys.
fn key_cell(row: usize, rows: usize) -> (usize, usize) {
    if row + 1 == rows {
        return RESET_PLACE;
    }
    let column = KEY_FIRST
        .iter()
        .rposition(|&first| first <= row)
        .unwrap_or(0);
    (column, row - KEY_FIRST[column])
}

/// Where that row is: its left and right end and its top.
fn key_place(row: usize, rows: usize) -> (f32, f32, f32) {
    let (column, line) = key_cell(row, rows);
    let (left, right) = KEY_COLUMNS[column];
    (left, right, ROWS_TOP + line as f32 * KEY_LINE)
}

/// The key in the column to the right (or left) of `row`.
fn key_beside(row: usize, right: bool) -> usize {
    let (column, line) = key_cell(row, KEY_FIRST[2] + KEY_LAST[2] + 2);
    let column = (column + if right { 1 } else { 2 }) % 3;
    KEY_FIRST[column] + line.min(KEY_LAST[column])
}

/// Draws the keys, with the one on `marked` marked. The one `waiting` for
/// its new key shows dots.
fn draw_keys(
    batch: &mut SpriteBatch,
    (font, boxes): (&Font, &BoxArt),
    lines: &[Line],
    (marked, waiting): (Option<usize>, Option<usize>),
    turn: usize,
) {
    for (row, line) in lines.iter().enumerate() {
        let (left, right, top) = key_place(row, lines.len());
        let color = if marked == Some(row) {
            boxes.draw_marker(batch, [left - 18.0, top - 1.0], turn as u64);
            TextColor::Gold
        } else {
            TextColor::White
        };
        font.draw(batch, &line.text, [left, top], color);
        let key = if waiting == Some(row) {
            Some("...")
        } else {
            line.value.as_deref()
        };
        if let Some(key) = key {
            font.draw_right(batch, key, [right, top], TextColor::Gold);
        }
    }
    for (i, note) in KEY_NOTES.into_iter().enumerate() {
        let top = ROWS_TOP + (RESET_PLACE.1 + 1 + i) as f32 * KEY_LINE;
        font.draw(batch, note, [KEY_COLUMNS[1].0, top], TextColor::Grey);
    }
}

/// Draws a line of the menu over the game, its top at `top`; the marked one
/// has pentagrams beside it.
fn draw_line(
    batch: &mut SpriteBatch,
    (font, art): (&Font, &GameMenuArt),
    line: &Line,
    top: f32,
    (marked, turn): (bool, usize),
) {
    let width = font.width(&line.text);
    let left = (CENTER - width / 2.0).round();
    let color = if line.enabled {
        TextColor::Gold
    } else {
        TextColor::Grey
    };
    font.draw(batch, &line.text, [left, top], color);
    if marked {
        let marker = art.markers[turn % art.markers.len()];
        for x in [left - MARKER_LEFT, left + width + MARKER_RIGHT] {
            batch.sprite(marker, [x, top + MARKER_TOP], Shade::PLAIN);
        }
    }
}

/// Draws a setting, its top at `top`: the name on the left, the value or a
/// slider on the right, and small pentagrams beside the marked one.
fn draw_row(
    batch: &mut SpriteBatch,
    (font, boxes): (&Font, &BoxArt),
    line: &Line,
    top: f32,
    (marked, turn): (bool, usize),
) {
    let name = match (line.enabled, marked) {
        (false, _) => TextColor::Grey,
        (true, true) => TextColor::Gold,
        (true, false) => TextColor::White,
    };
    font.draw(batch, &line.text, [NAME_LEFT, top], name);
    if let Some(at) = line.slider {
        let knob = (SLIDER_LEFT + at * (VALUE_RIGHT - SLIDER_LEFT)).round();
        // One that can't be used now is all dark.
        let (filled, handle) = if line.enabled {
            (FILLED, KNOB)
        } else {
            (TRACK, TRACK)
        };
        let bar = VALUE_RIGHT - SLIDER_LEFT;
        batch.rect([SLIDER_LEFT, top + 8.0], [bar, 2.0], TRACK);
        batch.rect([SLIDER_LEFT, top + 8.0], [knob - SLIDER_LEFT, 2.0], filled);
        batch.rect([knob - 2.0, top + 3.0], [5.0, 12.0], handle);
    } else if let Some(value) = &line.value {
        let color = if line.enabled {
            TextColor::Gold
        } else {
            TextColor::Grey
        };
        font.draw_right(batch, value, [VALUE_RIGHT, top], color);
    }
    if marked {
        for x in [NAME_LEFT - 24.0, VALUE_RIGHT + 8.0] {
            boxes.draw_marker(batch, [x, top + MARKER_TOP], turn as u64);
        }
    }
}

/// How many steps the slider of `choice` has.
fn steps(choice: Choice) -> f32 {
    match choice {
        Choice::Gamma => 14.0,
        _ => 10.0,
    }
}

/// The step of `choice`'s slider nearest to `at`.
fn on_step(choice: Choice, at: f32) -> f32 {
    let steps = steps(choice);
    (at.clamp(0.0, 1.0) * steps).round() / steps
}

/// The menu's original art, on the GPU.
pub struct GameMenuArt {
    logo: SpriteHandle,
    markers: Vec<SpriteHandle>,
}

impl GameMenuArt {
    /// Loads the art from the game data.
    pub fn load(
        assets: &mut Assets,
        sprites: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<GameMenuArt, String> {
        let mut load = |file: &str| load_pictures(assets, sprites, gpu, file, &|i| i);
        Ok(GameMenuArt {
            logo: load("data\\diabsmal.cel")?[0],
            markers: load("data\\pentspin.cel")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values() -> Values {
        Values {
            can_save: true,
            can_load: true,
            music: Some(1.0),
            sound: Some(0.5),
            voices: Some(0.5),
            ..Values::default()
        }
    }

    /// 20 pixels a letter in the big font, 10 in the others.
    fn width(size: FontSize, text: &str) -> f32 {
        let letter = if size == FontSize::Big { 20.0 } else { 10.0 };
        letter * text.len() as f32
    }

    /// The height of the middle of line `i` of the menu over the game.
    fn y(i: usize) -> f32 {
        CLICK_TOP + (i as f32 + 0.5) * LINE
    }

    /// The height of the middle of setting `i`.
    fn row_y(i: usize) -> f32 {
        ROWS_TOP + (i as f32 + 0.5) * ROW
    }

    /// The middle of `tab`.
    fn tab_middle(tab: Tab) -> (f32, f32) {
        let places = tab_places(&Tab::ALL, |text| width(FontSize::Small, text));
        let (_, left, width) = places.into_iter().find(|p| p.0 == tab).unwrap();
        (left + width / 2.0, TABS_TOP + 8.0)
    }

    #[test]
    fn a_classic_game_shows_no_settings_of_ours() {
        let classic = Values {
            classic: true,
            ..values()
        };
        assert_eq!(Tab::shown(&values()), Tab::ALL);
        let tabs = Tab::shown(&classic);
        assert_eq!(tabs, [Tab::Display, Tab::Sound, Tab::Extras, Tab::Keys]);
        for &tab in &tabs {
            let lines = GameMenu::lines_of(Page::Settings(tab), &classic);
            assert!(lines.iter().all(|l| !is_ours(l.choice)));
        }
        // The settings open with the first tab there is, and go round.
        let mut menu = GameMenu::in_game(&classic);
        menu.line = 1;
        menu.key(GameMenuKey::Enter, &classic);
        assert_eq!(menu.page, Page::Settings(Tab::Display));
        menu.key(GameMenuKey::Left, &classic);
        assert_eq!(menu.page, Page::Settings(Tab::Keys));
        menu.key(GameMenuKey::Right, &classic);
        assert_eq!(menu.page, Page::Settings(Tab::Display));
    }

    #[test]
    fn keys_go_to_the_settings_and_through_the_tabs() {
        use GameMenuKey::*;
        let v = values();
        let mut menu = GameMenu::in_game(&v);
        menu.key(Down, &v);
        assert_eq!(menu.key(Enter, &v), GameMenuEvent::Moved);
        // The tabs are marked first: left and right turn the pages.
        assert_eq!((menu.page, menu.line), (Page::Settings(Tab::Game), 0));
        for tab in [
            Tab::Display,
            Tab::Graphics,
            Tab::Sound,
            Tab::Extras,
            Tab::Keys,
            Tab::Game,
        ] {
            assert_eq!(menu.key(Right, &v), GameMenuEvent::Moved);
            assert_eq!(menu.page, Page::Settings(tab));
        }
        menu.key(Left, &v);
        assert_eq!(menu.page, Page::Settings(Tab::Keys));
        menu.key(Escape, &v);
        assert_eq!((menu.page, menu.line), (Page::Menu, 1));
        assert_eq!(menu.key(Escape, &v), GameMenuEvent::Closed);
        // From the main menu there is no game page to go back to.
        let mut menu = GameMenu::options();
        menu.key(Right, &v);
        assert_eq!(menu.key(Escape, &v), GameMenuEvent::Closed);
    }

    #[test]
    fn up_and_down_go_from_the_tabs_over_the_settings_to_back() {
        use GameMenuKey::*;
        let v = values();
        let mut menu = GameMenu::open(Page::Settings(Tab::Sound));
        // The tabs, six settings and the way back.
        for line in 1..=7 {
            menu.key(Down, &v);
            assert_eq!(menu.line, line);
        }
        menu.key(Down, &v);
        assert_eq!(menu.line, 0, "round to the tabs");
        menu.key(Up, &v);
        assert_eq!(menu.key(Enter, &v), GameMenuEvent::Closed, "back");
        let mut menu = GameMenu::open(Page::Settings(Tab::Keys));
        menu.key(Enter, &v);
        assert_eq!(menu.line, 1);
    }

    #[test]
    fn the_mark_starts_on_what_can_be_done() {
        let first = |can_save, can_load| {
            let v = Values {
                can_save,
                can_load,
                ..values()
            };
            let mut menu = GameMenu::in_game(&v);
            menu.key(GameMenuKey::Enter, &v)
        };
        use GameMenuEvent::Chosen;
        assert_eq!(first(true, true), Chosen(Choice::SaveGame));
        assert_eq!(first(false, true), Chosen(Choice::LoadGame));
        assert_eq!(first(false, false), GameMenuEvent::Moved, "options");
        // In multiplayer only a dead hero can restart in town.
        let with_others = |dead| {
            let v = Values {
                can_restart: Some(dead),
                ..Values::default()
            };
            let mut menu = GameMenu::in_game(&v);
            menu.key(GameMenuKey::Enter, &v)
        };
        assert_eq!(with_others(true), Chosen(Choice::Restart));
        assert_eq!(with_others(false), GameMenuEvent::Moved, "options");
        // Coming back from the options, the mark isn't on a dark line.
        let v = Values::default();
        let mut menu = GameMenu::in_game(&v);
        menu.key(GameMenuKey::Enter, &v);
        menu.key(GameMenuKey::Escape, &v);
        assert!(menu.lines(&v)[menu.line].enabled);
    }

    #[test]
    fn sliders_move_by_keys() {
        use GameMenuKey::*;
        let v = values();
        let mut menu = GameMenu::open(Page::Settings(Tab::Sound));
        menu.line = 1;
        assert_eq!(menu.key(Right, &v), GameMenuEvent::Nothing, "full");
        let slid = GameMenuEvent::Slid(Choice::Music, 0.9);
        assert_eq!(menu.key(Left, &v), slid);
        let off = GameMenuEvent::Slid(Choice::Music, 0.0);
        assert_eq!(menu.key(Enter, &v), off);
    }

    #[test]
    fn left_and_right_change_a_setting() {
        use GameMenuKey::*;
        let v = values();
        let mut menu = GameMenu::open(Page::Settings(Tab::Display));
        menu.line = 1;
        let before = GameMenuEvent::ChosenBefore(Choice::Window);
        assert_eq!(menu.key(Left, &v), before);
        let next = GameMenuEvent::Chosen(Choice::Window);
        assert_eq!(menu.key(Right, &v), next);
        assert_eq!(menu.key(Enter, &v), next);
        menu.line = 9;
        assert_eq!(menu.key(Right, &v), GameMenuEvent::Nothing, "back");
    }

    #[test]
    fn the_mouse_marks_a_line_only_when_it_moves() {
        let v = values();
        let mut menu = GameMenu::in_game(&v);
        // It doesn't move when the menu opens.
        menu.point((CENTER, y(2)), &v, width);
        assert_eq!(menu.line, 0);
        menu.point((CENTER + 1.0, y(2)), &v, width);
        assert_eq!(menu.line, 2);
        menu.key(GameMenuKey::Down, &v);
        menu.point((CENTER + 1.0, y(2)), &v, width);
        assert_eq!(menu.line, 3, "the key counts");
        menu.point((5.0, 5.0), &v, width);
        assert_eq!(menu.line, 3);
        // In the settings it marks the tabs, a setting or the way back.
        let mut menu = GameMenu::open(Page::Settings(Tab::Game));
        menu.point((5.0, 5.0), &v, width);
        menu.point((NAME_LEFT, row_y(2)), &v, width);
        assert_eq!(menu.line, 3);
        menu.point((CENTER, BACK_TOP + 8.0), &v, width);
        assert_eq!(menu.line, 9);
        menu.point(tab_middle(Tab::Sound), &v, width);
        assert_eq!((menu.line, menu.page), (0, Page::Settings(Tab::Game)));
    }

    #[test]
    fn the_menu_its_pages_and_the_box_fade() {
        let v = values();
        let mut menu = GameMenu::in_game(&v);
        menu.animate(0.05, true);
        assert!(menu.opened.shown() > 0.0 && menu.opened.shown() < 1.0);
        assert_eq!(menu.turned.shown(), 1.0, "the first page is there");
        menu.animate(1.0, true);
        // The old page goes before the new one comes, and the box with it.
        menu.turn_to(Page::Settings(Tab::Game), 0);
        menu.animate(0.04, true);
        assert_eq!(menu.leaving, Some((Page::Menu, 0)));
        assert_eq!(menu.boxed.shown(), 0.0);
        menu.turn_to(Page::Settings(Tab::Sound), 0);
        assert_eq!(menu.leaving, Some((Page::Menu, 0)), "still the same");
        menu.animate(0.05, true);
        assert!(menu.leaving.is_none() && menu.turned.shown() < 1.0);
        menu.animate(0.2, true);
        assert_eq!(menu.turned.shown(), 1.0);
        assert_eq!(menu.boxed.shown(), 1.0);
        // Another tab: only the settings fade, the box stays.
        menu.turn_to(Page::Settings(Tab::Game), 0);
        menu.animate(0.05, true);
        assert!(menu.turned.shown() < 1.0);
        assert_eq!(menu.boxed.shown(), 1.0);
        menu.animate(0.05, false);
        assert!(!menu.is_gone());
        menu.animate(0.2, false);
        assert!(menu.is_gone());
        // Without animations everything is there at once.
        menu.turn_to(Page::Menu, 0);
        menu.animate(f32::INFINITY, true);
        assert!(menu.leaving.is_none() && menu.turned.shown() == 1.0);
        assert_eq!(menu.opened.shown(), 1.0);
        assert_eq!(menu.boxed.shown(), 0.0);
    }

    #[test]
    fn sliders_follow_the_mouse() {
        let v = values();
        let mut menu = GameMenu::open(Page::Settings(Tab::Sound));
        let middle = (SLIDER_LEFT + VALUE_RIGHT) / 2.0;
        let click = menu.click((middle, row_y(0)), &v, width);
        assert_eq!(click, GameMenuEvent::Slid(Choice::Music, 0.5));
        let far = menu.drag(0.0, &v);
        assert_eq!(far, GameMenuEvent::Slid(Choice::Music, 0.0));
        menu.release();
        assert_eq!(menu.drag(300.0, &v), GameMenuEvent::Nothing);
        // A click on its name only marks it.
        let name = (NAME_LEFT + 10.0, row_y(1));
        assert_eq!(menu.click(name, &v, width), GameMenuEvent::Moved);
        assert_eq!(menu.line, 2);
    }

    #[test]
    fn a_click_chooses_the_line_under_it() {
        let v = values();
        let mut menu = GameMenu::in_game(&v);
        let quit = menu.click((CENTER, y(4)), &v, width);
        assert_eq!(quit, GameMenuEvent::Chosen(Choice::Quit));
        for beside in [(20.0, y(2)), (CENTER, 100.0), (CENTER, y(5))] {
            assert_eq!(menu.click(beside, &v, width), GameMenuEvent::Nothing);
        }
        // In the settings: a tab, a setting, and the way back.
        menu.click((CENTER, y(1)), &v, width);
        menu.click(tab_middle(Tab::Graphics), &v, width);
        assert_eq!(menu.page, Page::Settings(Tab::Graphics));
        let blood = menu.click((CENTER, row_y(7)), &v, width);
        assert_eq!(blood, GameMenuEvent::Chosen(Choice::Blood));
        let below = menu.click((CENTER, row_y(8)), &v, width);
        assert_eq!(below, GameMenuEvent::Nothing);
        menu.click((CENTER, BACK_TOP + 8.0), &v, width);
        assert_eq!((menu.page, menu.line), (Page::Menu, 1));
    }

    #[test]
    fn the_light_settings_need_the_new_light() {
        use GameMenuKey::*;
        let original = values();
        let mut menu = GameMenu::open(Page::Settings(Tab::Graphics));
        menu.key(Down, &original);
        menu.key(Down, &original);
        assert_eq!(menu.line, 7, "past them to sparks and smoke");
        let new = Values {
            smooth_light: true,
            glow: 0.5,
            ..values()
        };
        menu.line = 3;
        assert_eq!(
            menu.key(Right, &new),
            GameMenuEvent::Slid(Choice::Glow, 0.6)
        );
        menu.line = 5;
        assert_eq!(
            menu.key(Enter, &new),
            GameMenuEvent::Chosen(Choice::Flicker)
        );
    }

    #[test]
    fn without_sound_the_volumes_are_skipped() {
        let v = Values::default();
        let mut menu = GameMenu::open(Page::Settings(Tab::Sound));
        menu.key(GameMenuKey::Down, &v);
        assert_eq!(menu.line, 4, "footsteps");
        menu.point((5.0, 5.0), &v, width);
        menu.point((NAME_LEFT, row_y(0)), &v, width);
        assert_eq!(menu.line, 4, "music can't be marked");
    }

    #[test]
    fn a_key_waits_for_its_new_key() {
        use GameMenuKey::*;
        let key = |i| (format!("DOES {i}"), format!("{i}"));
        let v = Values {
            keys: (0..28).map(key).collect(),
            ..values()
        };
        let mut menu = GameMenu::open(Page::Settings(Tab::Keys));
        menu.key(Down, &v);
        menu.key(Right, &v);
        assert_eq!(menu.line, 13, "the first spell");
        menu.key(Left, &v);
        menu.key(Left, &v);
        assert_eq!(menu.line, 21, "round to the belt");
        menu.key(Enter, &v);
        assert_eq!(menu.waits_for_key(), Some(20));
        menu.stop_waiting();
        // Every row is found with the mouse where it is drawn.
        for row in 0..29 {
            let (left, _, top) = key_place(row, 29);
            menu.click((left + 5.0, top + 5.0), &v, width);
            assert_eq!(menu.line, row + 1);
            assert_eq!(menu.waits_for_key(), (row < 28).then_some(row));
            menu.stop_waiting();
        }
    }

    #[test]
    fn everything_fits_where_it_belongs() {
        let v = values();
        let menu = GameMenu::open(Page::Menu).lines(&v).len() as f32;
        assert!(TEXT_TOP + menu * LINE <= 352.0, "above the control panel");
        for tab in Tab::ALL.into_iter().filter(|&tab| tab != Tab::Keys) {
            let rows = GameMenu::open(Page::Settings(tab)).lines(&v).len() as f32;
            assert!(ROWS_TOP + rows * ROW <= BOTTOM_DIVIDER, "{tab:?}");
        }
        // The keys fit, and the way back is inside the box (it ends at 325).
        const { assert!(ROWS_TOP + (KEY_LAST[0] + 1) as f32 * KEY_LINE <= BOTTOM_DIVIDER) };
        const { assert!(BACK_TOP + ROW <= 325.0) };
    }
}
