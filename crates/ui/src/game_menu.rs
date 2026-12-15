//! The menu over the game (Esc) and the settings, in the big gold font (see
//! `docs/mechanics/ui.md`).
//!
//! [`GameMenu`] tracks the open page and the marked line. It keeps no
//! settings: the current ones come in as [`Values`], and changes go out as
//! [`GameMenuEvent`]s.

use d1_assets::Assets;
use d1_render::{Gpu, Shade, SpriteBatch, SpriteHandle, SpriteRenderer};

use crate::motion::Fade;
use crate::{Font, Fonts, Rect, TextColor, load_pictures};

/// The height of a line, and where the first one starts (on the original's
/// 640×480 view).
const LINE: f32 = 45.0;
const TEXT_TOP: f32 = 110.0;
/// A line can be clicked from here on.
const CLICK_TOP: f32 = 117.0;
/// The middle of the view.
const CENTER: f32 = 320.0;
/// A line with a slider is this wide, its name included.
const SLIDER_LINE: f32 = 490.0;
/// The slider's bar: its left edge and how far it lies below the line's
/// top.
const BAR: [f32; 2] = [261.0, 9.0];
/// The part of the bar that fills up: left, below the line's top, width,
/// height.
const FILL: Rect = Rect(263.0, 10.0, 283.0, 29.0);
const FILL_COLOR: [u8; 4] = [104, 82, 44, 255];
/// The knob's middle moves between these distances from the fill's left
/// edge.
const KNOB: (f32, f32) = (13.0, 269.0);
const KNOB_WIDTH: f32 = 27.0;
const KNOB_TOP: f32 = 11.0;
/// The pentagrams beside the marked line.
const MARKER_TOP: f32 = 4.0;
const MARKER_LEFT: f32 = 54.0;
const MARKER_RIGHT: f32 = 4.0;
/// The logo's lower edge.
const LOGO_BOTTOM: f32 = 103.0;
/// How much the game behind the menu is darkened.
const DIM: [u8; 4] = [0, 0, 0, 110];
/// The list of keys, in the small font: its top, the height of a line, and
/// where the keys and what they do begin.
const KEYS_TOP: f32 = 116.0;
const KEY_LINE: f32 = 14.5;
const KEY_LEFT: f32 = 110.0;
const KEY_TEXT: f32 = 236.0;

/// How long the menu, and a page, takes to fade in or out.
const OPENING: f32 = 0.18;
const CLOSING: f32 = 0.18;
const PAGE_OUT: f32 = 0.08;
const PAGE_IN: f32 = 0.12;

/// The keys, as the settings list them.
const KEYS: [(&str, &str); 12] = [
    ("F1 - F8", "PICK A SPELL. POINT AT ONE TO SET IT"),
    ("ALT", "HOLD: NAMES OF ITEMS ON THE GROUND"),
    ("ENTER", "CHAT"),
    ("1 - 8", "DRINK FROM THE BELT"),
    ("I C B Q", "INVENTORY, CHARACTER, SPELLS, QUESTS"),
    ("S", "CHOOSE A SPELL"),
    ("TAB", "MAP"),
    ("SHIFT+CLICK", "ATTACK WITHOUT WALKING"),
    ("P", "PAUSE"),
    ("V", "WIDESCREEN OR 4:3"),
    ("F", "FRAMES PER SECOND"),
    ("ALT+ENTER", "WINDOW OR FULLSCREEN"),
];

/// A page of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    /// The menu over the game.
    Menu,
    Settings,
    Game,
    Sound,
    Display,
    Picture,
    MoreDisplay,
    MoreGame,
    MoreSound,
    Controls,
}

impl Page {
    /// The page Esc goes back to, and its line that leads here.
    fn previous(self) -> (Page, usize) {
        match self {
            Page::Menu | Page::Settings => (Page::Menu, 1),
            Page::Game => (Page::Settings, 0),
            Page::Sound => (Page::Settings, 1),
            Page::Display => (Page::Settings, 2),
            Page::Controls => (Page::Settings, 3),
            Page::Picture => (Page::Display, 2),
            Page::MoreDisplay => (Page::Display, 3),
            Page::MoreGame => (Page::Game, 3),
            Page::MoreSound => (Page::Sound, 3),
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
    GamePage,
    SoundPage,
    DisplayPage,
    Picture,
    MoreDisplay,
    MoreGame,
    MoreSound,
    ControlsPage,
    Previous,
    Music,
    Sound,
    Voices,
    Footsteps,
    Echo,
    LoadingScreens,
    Animations,
    MonsterLife,
    ExpText,
    CompareItems,
    ShowFps,
    Gamma,
    Light,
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

/// How the settings are now.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Values {
    /// In multiplayer (which isn't saved): the hero is dead and can restart
    /// in town.
    pub can_restart: Option<bool>,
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
    /// Loading screens are shown.
    pub loading_screens: bool,
    /// Panels slide and menus fade.
    pub animations: bool,
    /// Bars show how much life the monsters have left.
    pub monster_life: bool,
    /// The experience of a kill floats up from the monster.
    pub exp_text: bool,
    /// Items in the inventory are compared with what the hero wears.
    pub compare_items: bool,
    /// The frames per second are shown.
    pub show_fps: bool,
    /// Brightness from 0 (the original colors) to 1.
    pub gamma: f32,
    /// Light is smooth and walls throw shadows, unlike in the original.
    pub smooth_light: bool,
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
    text: String,
    /// Where the slider's knob is, 0 to 1.
    slider: Option<f32>,
    /// It is one of several possibilities, or on or off.
    several: bool,
    enabled: bool,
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
    /// Where the mouse was last: only when it moves does it mark lines.
    mouse: Option<(f32, f32)>,
    /// How much of the menu can be seen, and of its page.
    opened: Fade,
    turned: Fade,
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
        GameMenu::open(Page::Settings)
    }

    fn open(page: Page) -> GameMenu {
        GameMenu {
            page,
            line: 0,
            first: page,
            dragging: None,
            mouse: None,
            opened: Fade::default(),
            turned: Fade::full(),
            leaving: None,
        }
    }

    /// Lets `seconds` go by for what moves. A closed menu (not `open`) fades
    /// away.
    pub fn animate(&mut self, seconds: f32, open: bool) {
        let whole = if open { OPENING } else { CLOSING };
        self.opened.step(open, whole, seconds);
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

    fn lines_of(page: Page, values: &Values) -> Vec<Line> {
        use Choice::*;
        let text = |choice, text: &str| Line {
            choice,
            text: text.to_string(),
            slider: None,
            several: false,
            enabled: true,
        };
        let says = |choice, name: &str, value: &str| Line {
            several: true,
            ..text(choice, &format!("{name}: {value}"))
        };
        let switch = |choice, name, on| says(choice, name, if on { "ON" } else { "OFF" });
        let slider = |choice, name: &str, at: f32| Line {
            slider: Some(at.clamp(0.0, 1.0)),
            ..text(choice, name)
        };
        let volume = |choice, name: &str, at: Option<f32>| match at {
            Some(at) => slider(choice, name, at),
            None => Line {
                enabled: false,
                ..text(choice, &format!("NO {name}"))
            },
        };
        let previous = text(Previous, "PREVIOUS MENU");
        match page {
            Page::Menu => {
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
                vec![
                    maybe(SaveGame, "SAVE GAME", values.can_save),
                    text(Options, "SETTINGS"),
                    text(NewGame, "NEW GAME"),
                    maybe(LoadGame, "LOAD GAME", values.can_load),
                    text(Quit, "QUIT GAME"),
                ]
            }
            Page::Settings => vec![
                text(GamePage, "GAME"),
                text(SoundPage, "SOUND"),
                text(DisplayPage, "DISPLAY"),
                text(ControlsPage, "CONTROLS"),
                previous,
            ],
            Page::Game => vec![
                slider(Speed, "SPEED", values.speed),
                switch(MonsterLife, "MONSTER LIFE", values.monster_life),
                switch(Animations, "ANIMATIONS", values.animations),
                text(MoreGame, "MORE"),
                previous,
            ],
            Page::MoreGame => vec![
                switch(ExpText, "XP TEXT", values.exp_text),
                switch(CompareItems, "COMPARE ITEMS", values.compare_items),
                switch(LoadingScreens, "LOADING SCREENS", values.loading_screens),
                switch(ShowFps, "SHOW FPS", values.show_fps),
                previous,
            ],
            Page::Sound => vec![
                volume(Music, "MUSIC", values.music),
                volume(Sound, "EFFECTS", values.sound),
                volume(Voices, "VOICES", values.voices),
                text(MoreSound, "MORE"),
                previous,
            ],
            Page::MoreSound => vec![
                switch(Footsteps, "FOOTSTEPS", values.footsteps),
                switch(Echo, "DUNGEON ECHO", values.echo),
                previous,
            ],
            Page::Controls => vec![previous],
            Page::Display => vec![
                says(Window, "SCREEN", &values.window),
                says(View, "VIEW", &values.view),
                text(Picture, "LIGHT"),
                text(MoreDisplay, "MORE"),
                previous,
            ],
            Page::Picture => {
                let light = if values.smooth_light {
                    "NEW"
                } else {
                    "ORIGINAL"
                };
                vec![
                    slider(Gamma, "GAMMA", values.gamma),
                    says(Light, "LIGHT", light),
                    switch(Sparks, "SPARKS AND SMOKE", values.sparks),
                    switch(Blood, "BLOOD", values.blood),
                    previous,
                ]
            }
            Page::MoreDisplay => vec![
                switch(Vsync, "VSYNC", values.vsync),
                says(FpsLimit, "FPS LIMIT", &values.fps_limit),
                says(UiSize, "PANELS", &values.ui_size),
                says(Zoom, "ZOOM", &values.zoom),
                previous,
            ],
        }
    }

    /// A key went down.
    pub fn key(&mut self, key: GameMenuKey, values: &Values) -> GameMenuEvent {
        self.dragging = None;
        let lines = self.lines(values);
        match key {
            GameMenuKey::Up => self.step(&lines, lines.len() - 1),
            GameMenuKey::Down => self.step(&lines, 1),
            GameMenuKey::Escape => self.back(),
            GameMenuKey::Enter => self.choose(&lines[self.line]),
            GameMenuKey::Left | GameMenuKey::Right => {
                let line = &lines[self.line];
                let Some(at) = line.slider else {
                    return match (line.several, key) {
                        (false, _) => GameMenuEvent::Nothing,
                        (true, GameMenuKey::Left) => GameMenuEvent::ChosenBefore(line.choice),
                        (true, _) => GameMenuEvent::Chosen(line.choice),
                    };
                };
                let one = 1.0 / steps(line.choice);
                let by = if key == GameMenuKey::Left { -one } else { one };
                let to = on_step(line.choice, at + by);
                if to == at {
                    GameMenuEvent::Nothing
                } else {
                    GameMenuEvent::Slid(line.choice, to)
                }
            }
        }
    }

    /// Moves the mark down `by` lines, and on past lines that can't be
    /// chosen.
    fn step(&mut self, lines: &[Line], by: usize) -> GameMenuEvent {
        for _ in 0..lines.len() {
            self.line = (self.line + by) % lines.len();
            if lines[self.line].enabled {
                break;
            }
        }
        GameMenuEvent::Moved
    }

    fn choose(&mut self, line: &Line) -> GameMenuEvent {
        if !line.enabled {
            return GameMenuEvent::Nothing;
        }
        if let Some(at) = line.slider {
            // From one end to the other, as in the original.
            return GameMenuEvent::Slid(line.choice, if at > 0.0 { 0.0 } else { 1.0 });
        }
        match line.choice {
            Choice::Options => self.turn_to(Page::Settings, 0),
            Choice::GamePage => self.turn_to(Page::Game, 0),
            Choice::SoundPage => self.turn_to(Page::Sound, 0),
            Choice::DisplayPage => self.turn_to(Page::Display, 0),
            Choice::Picture => self.turn_to(Page::Picture, 0),
            Choice::MoreDisplay => self.turn_to(Page::MoreDisplay, 0),
            Choice::MoreGame => self.turn_to(Page::MoreGame, 0),
            Choice::MoreSound => self.turn_to(Page::MoreSound, 0),
            Choice::ControlsPage => self.turn_to(Page::Controls, 0),
            Choice::Previous => self.back(),
            choice => GameMenuEvent::Chosen(choice),
        }
    }

    /// Opens `page` with `line` marked, once the old one has faded.
    fn turn_to(&mut self, page: Page, line: usize) -> GameMenuEvent {
        self.leaving.get_or_insert((self.page, self.line));
        (self.page, self.line) = (page, line);
        GameMenuEvent::Moved
    }

    fn back(&mut self) -> GameMenuEvent {
        if self.page == self.first {
            GameMenuEvent::Closed
        } else {
            let (page, line) = self.page.previous();
            self.turn_to(page, line)
        }
    }

    /// The line at `at`, if it can be chosen.
    fn line_at(
        &self,
        at: (f32, f32),
        lines: &[Line],
        width: impl Fn(&str) -> f32,
    ) -> Option<usize> {
        let row = ((at.1 - CLICK_TOP) / LINE).floor() as i32;
        let index = usize::try_from(row - first_row(self.page) as i32).ok()?;
        let line = lines.get(index)?;
        let half = line_width(line, width) / 2.0;
        (line.enabled && (at.0 - CENTER).abs() <= half).then_some(index)
    }

    /// The mouse is at `at` (on the 640×480 view), without a button held. It
    /// marks the line it has moved to.
    pub fn point(&mut self, at: (f32, f32), values: &Values, width: impl Fn(&str) -> f32) {
        if self.mouse == Some(at) {
            return;
        }
        let moved = self.mouse.replace(at).is_some();
        let lines = self.lines(values);
        if let Some(line) = self.line_at(at, &lines, width).filter(|_| moved) {
            self.line = line;
        }
    }

    /// The left button went down at `at` (on the 640×480 view). `width`
    /// measures text in the menu's font.
    pub fn click(
        &mut self,
        at: (f32, f32),
        values: &Values,
        width: impl Fn(&str) -> f32,
    ) -> GameMenuEvent {
        let lines = self.lines(values);
        let Some(index) = self.line_at(at, &lines, width) else {
            return GameMenuEvent::Nothing;
        };
        self.line = index;
        let line = &lines[index];
        if line.slider.is_none() {
            return self.choose(line);
        }
        if (FILL.0..FILL.0 + FILL.2).contains(&at.0) {
            self.dragging = Some(line.choice);
            return self.drag(at.0, values);
        }
        GameMenuEvent::Moved
    }

    /// The mouse, with its button still held, is at `x`: a held slider
    /// follows it.
    pub fn drag(&mut self, x: f32, values: &Values) -> GameMenuEvent {
        let Some(choice) = self.dragging else {
            return GameMenuEvent::Nothing;
        };
        let to = on_step(choice, (x - FILL.0 - KNOB.0) / (KNOB.1 - KNOB.0));
        let now = self.lines(values)[self.line].slider;
        if now == Some(to) {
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
        (fonts, art): (&Fonts, &GameMenuArt),
        view: [f32; 2],
        values: &Values,
        turn: usize,
    ) {
        let began = batch.len();
        batch.rect([-4000.0; 2], [9000.0; 2], DIM);
        let logo = art.logo.size();
        let logo_at = [CENTER - (logo.0 / 2) as f32, LOGO_BOTTOM - logo.1 as f32];
        batch.sprite(art.logo, logo_at, Shade::PLAIN);

        let page_began = batch.len();
        let (page, marked) = self.leaving.unwrap_or((self.page, self.line));
        if page == Page::Controls {
            draw_keys(batch, &fonts.small);
        }
        for (i, line) in GameMenu::lines_of(page, values).iter().enumerate() {
            let top = TEXT_TOP + (first_row(page) + i) as f32 * LINE;
            draw_line(batch, (&fonts.big, art), line, top, (i == marked, turn));
        }
        batch.fade_since(page_began, self.turned.shown());
        batch.move_since(began, view);
        batch.fade_since(began, self.opened.shown());
    }
}

/// The row of the first line of `page`: the list of keys comes before.
fn first_row(page: Page) -> usize {
    if page == Page::Controls { 4 } else { 0 }
}

fn draw_keys(batch: &mut SpriteBatch, font: &Font) {
    for (i, (key, does)) in KEYS.into_iter().enumerate() {
        let top = (KEYS_TOP + i as f32 * KEY_LINE).round();
        font.draw(batch, key, [KEY_LEFT, top], TextColor::Gold);
        font.draw(batch, does, [KEY_TEXT, top], TextColor::White);
    }
}

/// Draws a line whose top is at `top`; the marked one has pentagrams beside
/// it.
fn draw_line(
    batch: &mut SpriteBatch,
    (font, art): (&Font, &GameMenuArt),
    line: &Line,
    top: f32,
    (marked, turn): (bool, usize),
) {
    let width = line_width(line, |text| font.width(text));
    let left = (CENTER - width / 2.0).round();
    if let Some(at) = line.slider {
        let knob = (KNOB.0 + at * (KNOB.1 - KNOB.0)).round();
        batch.sprite(art.bar, [BAR[0], top + BAR[1]], Shade::PLAIN);
        batch.rect([FILL.0, top + FILL.1], [knob, FILL.3], FILL_COLOR);
        let knob_left = FILL.0 + knob - (KNOB_WIDTH / 2.0).floor();
        batch.sprite(art.knob, [knob_left, top + KNOB_TOP], Shade::PLAIN);
    }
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

fn line_width(line: &Line, width: impl Fn(&str) -> f32) -> f32 {
    match line.slider {
        Some(_) => SLIDER_LINE,
        None => width(&line.text),
    }
}

/// The menu's original art, on the GPU.
pub struct GameMenuArt {
    logo: SpriteHandle,
    markers: Vec<SpriteHandle>,
    bar: SpriteHandle,
    knob: SpriteHandle,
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
            bar: load("data\\optbar.cel")?[0],
            knob: load("data\\option.cel")?[0],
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

    /// 20 pixels a letter.
    fn width(text: &str) -> f32 {
        20.0 * text.len() as f32
    }

    /// The height of the middle of line `i`.
    fn y(i: usize) -> f32 {
        CLICK_TOP + (i as f32 + 0.5) * LINE
    }

    #[test]
    fn keys_walk_through_the_pages_and_back() {
        use GameMenuKey::*;
        let v = values();
        let mut menu = GameMenu::in_game(&v);
        menu.key(Down, &v);
        assert_eq!(menu.key(Enter, &v), GameMenuEvent::Moved);
        assert_eq!(menu.page, Page::Settings);
        let pages = [Page::Game, Page::Sound, Page::Display, Page::Controls];
        for (i, page) in pages.into_iter().enumerate() {
            assert_eq!(menu.line, i);
            menu.key(Enter, &v);
            assert_eq!(menu.page, page);
            // The last line leads back, to the line that led here.
            menu.line = menu.lines(&v).len() - 1;
            assert_eq!(menu.key(Enter, &v), GameMenuEvent::Moved);
            assert_eq!((menu.page, menu.line), (Page::Settings, i));
            menu.key(Down, &v);
        }
        menu.key(Escape, &v);
        assert_eq!((menu.page, menu.line), (Page::Menu, 1));
        assert_eq!(menu.key(Escape, &v), GameMenuEvent::Closed);
        // From the main menu there is no game page to go back to.
        let mut menu = GameMenu::options();
        assert_eq!(menu.key(Escape, &v), GameMenuEvent::Closed);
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
        let mut menu = GameMenu::open(Page::Sound);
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
        let mut menu = GameMenu::open(Page::Display);
        let before = GameMenuEvent::ChosenBefore(Choice::Window);
        assert_eq!(menu.key(Left, &v), before);
        let next = GameMenuEvent::Chosen(Choice::Window);
        assert_eq!(menu.key(Right, &v), next);
        assert_eq!(menu.key(Enter, &v), next);
        menu.line = 3;
        assert_eq!(menu.key(Right, &v), GameMenuEvent::Nothing, "a page");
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
    }

    #[test]
    fn the_menu_and_its_pages_fade() {
        let v = values();
        let mut menu = GameMenu::in_game(&v);
        menu.animate(0.05, true);
        assert!(menu.opened.shown() > 0.0 && menu.opened.shown() < 1.0);
        assert_eq!(menu.turned.shown(), 1.0, "the first page is there");
        menu.animate(1.0, true);
        // The old page goes before the new one comes.
        menu.turn_to(Page::Settings, 0);
        menu.animate(0.04, true);
        assert_eq!(menu.leaving, Some((Page::Menu, 0)));
        menu.turn_to(Page::Sound, 0);
        assert_eq!(menu.leaving, Some((Page::Menu, 0)), "still the same");
        menu.animate(0.05, true);
        assert!(menu.leaving.is_none() && menu.turned.shown() < 1.0);
        menu.animate(0.2, true);
        assert_eq!(menu.turned.shown(), 1.0);
        menu.animate(0.05, false);
        assert!(!menu.is_gone());
        menu.animate(0.2, false);
        assert!(menu.is_gone());
        // Without animations everything is there at once.
        menu.turn_to(Page::Menu, 0);
        menu.animate(f32::INFINITY, true);
        assert!(menu.leaving.is_none() && menu.turned.shown() == 1.0);
        assert_eq!(menu.opened.shown(), 1.0);
    }

    #[test]
    fn the_list_of_keys_is_above_the_way_back() {
        let v = values();
        let mut menu = GameMenu::open(Page::Settings);
        menu.turn_to(Page::Controls, 0);
        assert!(KEYS_TOP + KEYS.len() as f32 * KEY_LINE < CLICK_TOP + 4.0 * LINE);
        let click = menu.click((CENTER, y(0)), &v, width);
        assert_eq!(click, GameMenuEvent::Nothing);
        menu.click((CENTER, y(4)), &v, width);
        assert_eq!(menu.page, Page::Settings);
    }

    #[test]
    fn sliders_follow_the_mouse() {
        let v = values();
        let mut menu = GameMenu::open(Page::Sound);
        let middle = FILL.0 + (KNOB.0 + KNOB.1) / 2.0;
        let click = menu.click((middle, y(0)), &v, width);
        assert_eq!(click, GameMenuEvent::Slid(Choice::Music, 0.5));
        let far = menu.drag(0.0, &v);
        assert_eq!(far, GameMenuEvent::Slid(Choice::Music, 0.0));
        menu.release();
        assert_eq!(menu.drag(300.0, &v), GameMenuEvent::Nothing);
        // A click on its name only marks it.
        assert_eq!(menu.click((100.0, y(1)), &v, width), GameMenuEvent::Moved);
        assert_eq!(menu.line, 1);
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
    }

    #[test]
    fn without_sound_the_volumes_are_skipped() {
        let v = Values::default();
        let mut menu = GameMenu::open(Page::Sound);
        assert_eq!(menu.key(GameMenuKey::Enter, &v), GameMenuEvent::Nothing);
        menu.key(GameMenuKey::Down, &v);
        assert_eq!(menu.line, 3);
    }

    #[test]
    fn every_page_fits_above_the_control_panel() {
        let v = values();
        for page in [
            Page::Menu,
            Page::Settings,
            Page::Game,
            Page::Sound,
            Page::Display,
            Page::Picture,
            Page::MoreDisplay,
            Page::MoreGame,
            Page::MoreSound,
        ] {
            let lines = GameMenu::open(page).lines(&v).len() as f32;
            assert!(TEXT_TOP + lines * LINE <= 352.0, "{page:?}");
        }
    }
}
