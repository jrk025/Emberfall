//! The menus before a game: the title screen, the main menu, the list of
//! saved heroes and the new hero screens (see `docs/mechanics/ui.md`).
//!
//! [`Menu`] tracks the open screen and handles keys and clicks; [`MenuArt`]
//! holds the original pictures and draws it. Everything is laid out on a
//! 640×480 view.

use std::sync::Arc;

use d1_assets::Assets;
use d1_core::character::Class;
use d1_core::difficulty::Difficulty;
use d1_formats::Palette;
use d1_render::{Gpu, Shade, SpriteBatch, SpriteHandle, SpriteRenderer};

use crate::Rect;
use crate::menu_font::{MenuColor, MenuFont, MenuFontSize, cut_strip, left_part, load_strip};

/// The size of the menu pictures.
const VIEW: (f32, f32) = (640.0, 480.0);
/// How long the title stays up by itself, in seconds.
const TITLE_SECONDS: f32 = 7.0;
/// How long a new screen takes to fade in, in seconds.
const FADE_SECONDS: f32 = 0.53;
/// How long each picture of the fire and the pentagrams is shown.
const PICTURE_SECONDS: f32 = 0.06;
/// The text cursor is on for this long, then off as long.
const BLINK_SECONDS: f32 = 0.5;
/// The longest hero name.
pub const MAX_NAME: usize = 15;
/// What can be chosen for a name without a keyboard, in this order.
const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-' ";
/// The color that stands for "nothing here" in the logos and pentagrams.
const ART_BACKGROUND: u8 = 250;

/// The lines of the main menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MainLine {
    SinglePlayer,
    MultiPlayer,
    /// Diablo instead of Hellfire, or the other way around.
    OtherGame,
    Options,
    Intro,
    Credits,
    Exit,
}

impl MainLine {
    const ALL: [MainLine; 7] = [
        MainLine::SinglePlayer,
        MainLine::MultiPlayer,
        MainLine::OtherGame,
        MainLine::Options,
        MainLine::Intro,
        MainLine::Credits,
        MainLine::Exit,
    ];

    fn text(self, hellfire: bool) -> &'static str {
        match self {
            MainLine::SinglePlayer => "SINGLE PLAYER",
            MainLine::MultiPlayer => "MULTI PLAYER",
            MainLine::OtherGame if hellfire => "PLAY DIABLO",
            MainLine::OtherGame => "PLAY HELLFIRE",
            MainLine::Options => "OPTIONS",
            MainLine::Intro => "REPLAY INTRO",
            MainLine::Credits => "SHOW CREDITS",
            MainLine::Exit if hellfire => "EXIT HELLFIRE",
            MainLine::Exit => "EXIT DIABLO",
        }
    }
}
/// The main menu's first line; the others follow one height apart.
const MAIN_LINE: Rect = Rect(64.0, 192.0, 510.0, 43.0);
/// Line height when there is one line more than in the original.
const MORE_LINES_HEIGHT: f32 = 37.0;
/// Hellfire's title screen: number of frames stacked in its picture.
const HELLFIRE_TITLE: &str = "ui_art\\hf_logo1.pcx";
const HELLFIRE_PICTURES: u32 = 16;
/// The credits scroll through these rows, so many pixels a second.
const CREDITS_ROWS: (f32, f32) = (114.0, 365.0);
const CREDITS_SPEED: f32 = 25.0;
const CREDITS_LINE: f32 = 22.0;
/// Their left edge, and how much further right a name begins.
const CREDITS_LEFT: f32 = 31.0;
const CREDITS_TAB: f32 = 40.0;
/// The list of heroes: its first line and how many there is room for.
const HERO_LINE: Rect = Rect(265.0, 256.0, 320.0, 26.0);
const HERO_LINES: usize = 6;
/// The bar beside a longer list, with an arrow at each end.
const SCROLL_BAR: Rect = Rect(585.0, 244.0, 25.0, 178.0);
const SCROLL_ARROW: f32 = 22.0;
/// The height of the piece drawn twice behind the bar.
const SCROLL_BACK: u32 = 67;
/// What to do with a saved game.
const SAVED_LINES: [&str; 2] = ["LOAD GAME", "NEW GAME"];
/// How hard a new game is, in the order of [`Difficulty::ALL`].
const DIFFICULTY_LINES: [&str; 3] = ["NORMAL", "NIGHTMARE", "HELL"];
/// How to play with others.
const TOGETHER_LINES: [&str; 2] = ["HOST GAME", "JOIN GAME"];
/// The longest address, and what it may be made of; without a keyboard it
/// is chosen in this order.
const MAX_ADDRESS: usize = 40;
const ADDRESS_LETTERS: &[u8] = b"0123456789.:-abcdefghijklmnopqrstuvwxyz";
/// Where a message begins in the right box, and how many letters of it fit
/// on a line.
const MESSAGE_TOP: f32 = 300.0;
const MESSAGE_LETTERS: usize = 30;
/// The answers when a hero is to be deleted.
const ANSWER_LINE: Rect = Rect(230.0, 390.0, 180.0, 35.0);
const ANSWERS: [&str; 2] = ["YES", "NO"];
/// The first class; the others follow one height apart.
const CLASS_LINE: Rect = Rect(264.0, 284.0, 320.0, 33.0);
/// The box a name is typed in.
const NAME_BOX: Rect = Rect(265.0, 317.0, 320.0, 33.0);
/// Room left for the pentagrams beside the name.
const NAME_INSET: f32 = 43.0;
const OK: Rect = Rect(279.0, 429.0, 140.0, 35.0);
const CANCEL: Rect = Rect(429.0, 429.0, 144.0, 35.0);
/// The buttons below the list of heroes, which has three.
const LIST_OK: Rect = Rect(239.0, 429.0, 120.0, 35.0);
const LIST_DELETE: Rect = Rect(364.0, 429.0, 120.0, 35.0);
const LIST_CANCEL: Rect = Rect(489.0, 429.0, 144.0, 35.0);
/// The middle of the right box, with its title.
const RIGHT_TITLE: [f32; 2] = [424.5, 211.0];

/// What this game is called and its version, in the main menu's lower left
/// corner.
const NAME_AND_VERSION: &str = concat!("Emberfall v", env!("CARGO_PKG_VERSION"));
const VERSION_AT: [f32; 2] = [10.0, 456.0];
/// Where a newer release is told of: just above the version.
const UPDATE_AT: [f32; 2] = [10.0, 440.0];

/// The launcher's lines: the two games and leaving.
const LAUNCHER_LINES: [&str; 3] = ["DIABLO", "HELLFIRE", "EXIT"];
/// Its first line; the others follow one height apart.
const LAUNCHER_LINE: Rect = Rect(64.0, 212.0, 510.0, 62.0);

/// Which screen is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// The launcher: which of the two games to play.
    Launcher,
    /// The big burning logo.
    Title,
    /// The main menu.
    Main,
    /// Who made the original.
    Credits,
    /// The saved heroes, and "new hero".
    Heroes,
    /// A saved hero: go on, or begin a new game?
    Saved,
    /// Really delete this hero?
    Delete,
    /// New hero: which class?
    Class,
    /// New hero: what name?
    Name,
    /// A new game: how hard?
    Difficulty,
    /// Multi player: host a game or join one?
    Together,
    /// The address of the game to join.
    Address,
    /// Something to wait for, or to know.
    Message,
}

/// A key that does something in the menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)] // the names say it
pub enum MenuKey {
    Up,
    Down,
    Enter,
    Escape,
    Backspace,
    Delete,
    /// A typed character.
    Type(char),
    /// Without a keyboard: the last letter of the name becomes the next one
    /// of the alphabet, or the one before.
    NextLetter,
    PreviousLetter,
    /// Without a keyboard: one letter more.
    AddLetter,
}

/// The hero a player goes into a multi player game with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeroChoice {
    /// The one in this save file.
    Saved(String),
    /// A new one with this name.
    New(Class, String),
}

/// A hero with a saved game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedHero {
    /// The save's file, which tells heroes of the same name apart.
    pub file: String,
    #[allow(missing_docs)]
    pub name: String,
    /// `None` if the save can't be read.
    pub looks: Option<HeroLooks>,
}

/// What the menu shows of a hero.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(missing_docs)] // the names say it
pub struct HeroLooks {
    pub class: Class,
    pub level: i32,
    /// Strength, magic, dexterity and vitality.
    pub stats: [i32; 4],
}

/// What a key or click did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuEvent {
    /// Nothing to hear or do.
    Nothing,
    /// Another line was marked.
    Moved,
    /// Something was chosen: another screen is open.
    Chosen,
    /// Start a game with this new hero.
    Start(Class, String, Difficulty),
    /// Go on with the game in this file.
    Load(String),
    /// Begin a new game with the hero in this file.
    StartOver(String, Difficulty),
    /// Delete this file; [`Menu::set_heroes`] then tells who is left.
    Delete(String),
    /// Host a game for others.
    Host(HeroChoice, Difficulty),
    /// Join the game at this address. [`Menu::wait`] and [`Menu::tell`] say
    /// how it goes.
    Join(HeroChoice, String),
    /// The player doesn't want to wait any longer.
    GiveUp,
    /// Open the options over the menu.
    Options,
    /// Play the intro.
    Intro,
    /// The credits are wanted: [`Menu::show_credits`] shows them.
    Credits,
    /// Play Hellfire instead of Diablo, or Diablo instead of Hellfire.
    OtherGame,
    /// The launcher chose a game: Hellfire (`true`) or Diablo. The program
    /// opens it, beginning with its title ([`Menu::show_title`]).
    Launch(bool),
    /// Leave the program.
    Exit,
}

/// The menus' state.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    screen: Screen,
    /// Hellfire is played, not Diablo.
    hellfire: bool,
    /// The other of the two can be played as well.
    other_game: bool,
    /// The marked line of the main menu.
    line: usize,
    /// The heroes who play alone, and those for playing with others.
    alone: Vec<SavedHero>,
    friends: Vec<SavedHero>,
    /// The marked hero; after the last one comes "new hero".
    hero: usize,
    /// The first hero in view.
    top: usize,
    /// The marked line of [`SAVED_LINES`] or [`ANSWERS`].
    answer: usize,
    /// The marked class.
    class: usize,
    /// The marked difficulty.
    difficulty: usize,
    name: String,
    /// The player wants to play with others.
    together: bool,
    /// The address of the game to join.
    address: String,
    /// What [`Screen::Message`] says, whether it is something to wait for,
    /// and where it goes from there.
    message: String,
    waiting: bool,
    after: Screen,
    /// The lines of the credits; a tab moves one to the right.
    credits: Vec<String>,
    /// Seconds since the menus were opened, for the moving pictures.
    clock: f32,
    /// When the picture behind the screen last changed.
    changed: f32,
    /// The version of a newer release, if there is one.
    update: Option<String>,
}

impl Menu {
    /// The menus, starting with the title screen.
    pub fn with_title(heroes: Vec<SavedHero>) -> Menu {
        Menu {
            screen: Screen::Title,
            hellfire: false,
            other_game: false,
            line: 0,
            alone: heroes,
            friends: Vec::new(),
            hero: 0,
            top: 0,
            answer: 0,
            class: 0,
            difficulty: 0,
            name: String::new(),
            together: false,
            address: String::new(),
            message: String::new(),
            waiting: false,
            after: Screen::Main,
            credits: Vec::new(),
            clock: 0.0,
            changed: 0.0,
            update: None,
        }
    }

    /// The menus, starting with the launcher, which shows which of the two
    /// games are there; [`Menu::set_games`] tells it.
    pub fn with_launcher(heroes: Vec<SavedHero>) -> Menu {
        Menu {
            screen: Screen::Launcher,
            ..Menu::with_title(heroes)
        }
    }

    /// The menus, starting with the main menu (after a game).
    pub fn new(heroes: Vec<SavedHero>) -> Menu {
        Menu {
            screen: Screen::Main,
            ..Menu::with_title(heroes)
        }
    }

    /// The menus, starting where a hero is chosen or made.
    pub fn new_game(heroes: Vec<SavedHero>) -> Menu {
        let mut menu = Menu::new(heroes);
        menu.screen = menu.single_player();
        menu
    }

    /// Opens the title (the launcher chose the game played now).
    pub fn show_title(&mut self) {
        self.line = 0;
        self.open(Screen::Title);
    }

    /// Says which game is played, and whether there is the other one as well.
    pub fn set_games(&mut self, hellfire: bool, other_game: bool) {
        (self.hellfire, self.other_game) = (hellfire, other_game);
        if self.screen == Screen::Launcher {
            self.line = usize::from(hellfire);
        }
    }

    /// Can Hellfire be played: it is played now, or its files are there?
    fn has_hellfire(&self) -> bool {
        self.hellfire || self.other_game
    }

    /// The launcher's line `line` can be chosen.
    fn launcher_line_open(&self, line: usize) -> bool {
        line != 1 || self.has_hellfire()
    }

    /// The main menu's lines.
    fn main_lines(&self) -> Vec<MainLine> {
        let mut lines = MainLine::ALL.to_vec();
        lines.retain(|&line| line != MainLine::OtherGame || self.other_game);
        lines
    }

    /// Where the first of them is.
    fn main_line(&self) -> Rect {
        let Rect(left, top, width, height) = MAIN_LINE;
        match self.other_game {
            true => Rect(left, top, width, MORE_LINES_HEIGHT),
            false => Rect(left, top, width, height),
        }
    }

    /// The classes there are.
    fn classes(&self) -> &'static [Class] {
        Class::playable(self.hellfire)
    }

    /// The heroes for multiplayer. Heroes that are also in the single player
    /// list can only be deleted there.
    pub fn set_friends(&mut self, friends: Vec<SavedHero>) {
        self.friends = friends;
    }

    /// The heroes to choose from now.
    fn heroes(&self) -> &[SavedHero] {
        if self.together {
            &self.friends
        } else {
            &self.alone
        }
    }

    /// The address to begin with when the player wants to join a game: the
    /// last one.
    pub fn set_address(&mut self, address: String) {
        self.address = address;
    }

    /// Says in the corner that release `version` is out.
    pub fn set_update(&mut self, version: Option<String>) {
        self.update = version;
    }

    /// Shows `message` while waiting, until the player gives up
    /// ([`MenuEvent::GiveUp`]).
    pub fn wait(&mut self, message: &str) {
        self.show_message(message, true);
    }

    /// Says `message` until the player has read it.
    pub fn tell(&mut self, message: &str) {
        self.show_message(message, false);
    }

    fn show_message(&mut self, message: &str, waiting: bool) {
        if self.screen != Screen::Message {
            self.after = self.screen;
        }
        self.message = message.to_string();
        self.waiting = waiting;
        self.open(Screen::Message);
    }

    /// What is being typed, and how long it can get.
    fn typed(&mut self) -> Option<(&mut String, usize)> {
        match self.screen {
            Screen::Name => Some((&mut self.name, MAX_NAME)),
            Screen::Address => Some((&mut self.address, MAX_ADDRESS)),
            _ => None,
        }
    }

    /// True while the player types something.
    pub fn is_typing(&self) -> bool {
        matches!(self.screen, Screen::Name | Screen::Address)
    }

    /// The hero for a new game: the marked one, or the new one.
    fn choice(&self) -> HeroChoice {
        match self.heroes().get(self.hero) {
            Some(hero) => HeroChoice::Saved(hero.file.clone()),
            None => HeroChoice::New(self.class(), self.name.trim().to_string()),
        }
    }

    /// The first screen of "single player": without heroes, making one.
    fn single_player(&self) -> Screen {
        if self.heroes().is_empty() {
            Screen::Class
        } else {
            Screen::Heroes
        }
    }

    /// The saved heroes have changed: those who play alone, and those for
    /// playing with others.
    pub fn set_heroes(&mut self, alone: Vec<SavedHero>, friends: Vec<SavedHero>) {
        self.alone = alone;
        self.friends = friends;
        self.mark_hero(self.hero.min(self.heroes().len().saturating_sub(1)));
        if self.screen == Screen::Heroes && self.heroes().is_empty() {
            self.open(Screen::Main);
        }
    }

    /// The save in `file` turned out to be damaged.
    pub fn cannot_read(&mut self, file: &str) {
        for hero in self.heroes_mut().filter(|h| h.file == file) {
            hero.looks = None;
        }
        self.open(Screen::Heroes);
    }

    fn heroes_mut(&mut self) -> impl Iterator<Item = &mut SavedHero> {
        self.alone.iter_mut().chain(&mut self.friends)
    }

    /// Scrolls `lines` by.
    pub fn show_credits(&mut self, lines: Vec<String>) {
        self.credits = lines;
        self.open(Screen::Credits);
    }

    /// How far the credits have moved up by now, in pixels.
    fn credits_moved(&self) -> f32 {
        ((self.clock - self.changed) * CREDITS_SPEED).floor()
    }

    /// Marks line `hero` of the list and brings it into view.
    fn mark_hero(&mut self, hero: usize) {
        self.hero = hero;
        let last_top = self.hero_lines().saturating_sub(HERO_LINES);
        let lowest = (hero + 1).saturating_sub(HERO_LINES);
        self.top = self.top.clamp(lowest, hero).min(last_top);
    }

    /// The lines of the list, "new hero" included.
    fn hero_lines(&self) -> usize {
        self.heroes().len() + 1
    }

    /// Whether the marked hero can be deleted from this list.
    fn can_delete(&self) -> bool {
        let plays_alone =
            |hero: &SavedHero| self.together && self.alone.iter().any(|h| h.file == hero.file);
        let hero = self.heroes().get(self.hero);
        hero.is_some_and(|hero| !plays_alone(hero))
    }

    /// Asks whether to delete the marked hero.
    fn ask_to_delete(&mut self) -> MenuEvent {
        if !self.can_delete() {
            return MenuEvent::Nothing;
        }
        self.answer = 1; // "no"
        self.open(Screen::Delete);
        MenuEvent::Chosen
    }

    /// The open screen.
    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// Lets `seconds` go by.
    pub fn advance(&mut self, seconds: f32) {
        self.clock += seconds;
        if self.screen == Screen::Title && self.clock - self.changed >= TITLE_SECONDS {
            self.open(Screen::Main);
        }
        let credits = self.credits.len() as f32 * CREDITS_LINE + CREDITS_ROWS.1 - CREDITS_ROWS.0;
        if self.screen == Screen::Credits && self.credits_moved() >= credits {
            self.open(Screen::Main);
        }
    }

    fn open(&mut self, screen: Screen) {
        let of_heroes = |s| {
            matches!(
                s,
                Screen::Heroes
                    | Screen::Saved
                    | Screen::Class
                    | Screen::Name
                    | Screen::Difficulty
                    | Screen::Together
                    | Screen::Address
                    | Screen::Message
            )
        };
        if !(of_heroes(self.screen) && of_heroes(screen)) {
            self.changed = self.clock;
        }
        self.screen = screen;
    }

    /// The marked class.
    fn class(&self) -> Class {
        self.classes()[self.class]
    }

    /// A key went down.
    pub fn key(&mut self, key: MenuKey) -> MenuEvent {
        match (self.screen, key) {
            (Screen::Launcher, MenuKey::Up | MenuKey::Down) => {
                let by = if key == MenuKey::Up { -1 } else { 1 };
                let event = step(&mut self.line, LAUNCHER_LINES.len(), by);
                if !self.launcher_line_open(self.line) {
                    step(&mut self.line, LAUNCHER_LINES.len(), by);
                }
                event
            }
            (Screen::Title | Screen::Credits, _) => {
                self.open(Screen::Main);
                MenuEvent::Nothing
            }
            (Screen::Main, MenuKey::Up) => {
                let lines = self.main_lines().len();
                step(&mut self.line, lines, -1)
            }
            (Screen::Main, MenuKey::Down) => {
                let lines = self.main_lines().len();
                step(&mut self.line, lines, 1)
            }
            (Screen::Heroes, MenuKey::Up | MenuKey::Down) => {
                let by = if key == MenuKey::Up { -1 } else { 1 };
                let mut hero = self.hero;
                let event = step(&mut hero, self.hero_lines(), by);
                self.mark_hero(hero);
                event
            }
            (Screen::Heroes, MenuKey::Delete) => self.ask_to_delete(),
            (Screen::Saved | Screen::Delete | Screen::Together, MenuKey::Up) => {
                step(&mut self.answer, 2, -1)
            }
            (Screen::Saved | Screen::Delete | Screen::Together, MenuKey::Down) => {
                step(&mut self.answer, 2, 1)
            }
            (Screen::Class, MenuKey::Up) => {
                let classes = self.classes().len();
                step(&mut self.class, classes, -1)
            }
            (Screen::Class, MenuKey::Down) => {
                let classes = self.classes().len();
                step(&mut self.class, classes, 1)
            }
            (Screen::Difficulty, MenuKey::Up) => {
                step(&mut self.difficulty, Difficulty::ALL.len(), -1)
            }
            (Screen::Difficulty, MenuKey::Down) => {
                step(&mut self.difficulty, Difficulty::ALL.len(), 1)
            }
            (_, MenuKey::Enter) => self.choose(),
            (Screen::Main | Screen::Heroes | Screen::Class, MenuKey::Type(' ')) => self.choose(),
            (_, MenuKey::Escape) => self.back(),
            (Screen::Name | Screen::Address, MenuKey::Backspace) => {
                if let Some((text, _)) = self.typed() {
                    text.pop();
                }
                MenuEvent::Nothing
            }
            (Screen::Address, MenuKey::Type(c)) => {
                let c = c.to_ascii_lowercase();
                let known = u8::try_from(c).is_ok_and(|c| ADDRESS_LETTERS.contains(&c));
                if known && self.address.len() < MAX_ADDRESS {
                    self.address.push(c);
                }
                MenuEvent::Nothing
            }
            (Screen::Address, MenuKey::AddLetter) => self.key(MenuKey::Type('0')),
            (Screen::Name, MenuKey::Type(c)) => {
                let fits = self.name.len() < MAX_NAME;
                // The fonts have the plain characters only.
                if fits && (c.is_ascii_graphic() || (c == ' ' && !self.name.is_empty())) {
                    self.name.push(c);
                }
                MenuEvent::Nothing
            }
            (Screen::Name | Screen::Address, MenuKey::NextLetter) => self.turn_letter(1),
            (Screen::Name | Screen::Address, MenuKey::PreviousLetter) => self.turn_letter(-1),
            (Screen::Name, MenuKey::AddLetter) => {
                let first = self.name.is_empty();
                self.key(MenuKey::Type(if first { 'A' } else { 'a' }))
            }
            _ => MenuEvent::Nothing,
        }
    }

    /// Replaces the last letter of what is typed by the one `by` places
    /// further on in its list. An empty text gets its first letter.
    fn turn_letter(&mut self, by: isize) -> MenuEvent {
        let letters = match self.screen {
            Screen::Address => ADDRESS_LETTERS,
            _ => LETTERS,
        };
        let Some((text, _)) = self.typed() else {
            return MenuEvent::Nothing;
        };
        let Some(last) = text.pop() else {
            return self.key(MenuKey::AddLetter);
        };
        let now = letters.iter().position(|&l| char::from(l) == last);
        let mut next = now.unwrap_or(0);
        step(&mut next, letters.len(), by);
        // A name can't begin with a space.
        if text.is_empty() && letters[next] == b' ' {
            step(&mut next, letters.len(), by);
        }
        text.push(char::from(letters[next]));
        MenuEvent::Nothing
    }

    /// Writes the class as the hero's name, if there is none yet (for
    /// players without a keyboard at hand).
    pub fn suggest_name(&mut self) {
        if self.screen == Screen::Name && self.name.is_empty() {
            self.name = self.class().data().name.to_string();
        }
    }

    /// The left button went down at `at` (on the 640×480 picture).
    pub fn click(&mut self, at: (f32, f32)) -> MenuEvent {
        match self.screen {
            Screen::Title | Screen::Credits => self.key(MenuKey::Enter),
            Screen::Launcher => match line_at(LAUNCHER_LINE, LAUNCHER_LINES.len(), at) {
                Some(line) if self.launcher_line_open(line) => {
                    self.line = line;
                    self.choose()
                }
                _ => MenuEvent::Nothing,
            },
            Screen::Main => match line_at(self.main_line(), self.main_lines().len(), at) {
                Some(line) => {
                    self.line = line;
                    self.choose()
                }
                None => MenuEvent::Nothing,
            },
            Screen::Heroes if LIST_OK.contains(at) => self.choose(),
            Screen::Heroes if LIST_DELETE.contains(at) => self.ask_to_delete(),
            Screen::Heroes if LIST_CANCEL.contains(at) => self.back(),
            Screen::Heroes => self.click_list(at),
            Screen::Delete => match line_at(ANSWER_LINE, ANSWERS.len(), at) {
                Some(answer) => {
                    self.answer = answer;
                    self.choose()
                }
                None => MenuEvent::Nothing,
            },
            _ if OK.contains(at) => self.choose(),
            _ if CANCEL.contains(at) => self.back(),
            Screen::Saved | Screen::Together => match line_at(CLASS_LINE, SAVED_LINES.len(), at) {
                Some(line) if line == self.answer => self.choose(),
                Some(line) => {
                    self.answer = line;
                    MenuEvent::Moved
                }
                None => MenuEvent::Nothing,
            },
            // The first click shows a class, another one takes it.
            Screen::Class => match line_at(CLASS_LINE, self.classes().len(), at) {
                Some(class) if class == self.class => self.choose(),
                Some(class) => {
                    self.class = class;
                    MenuEvent::Moved
                }
                None => MenuEvent::Nothing,
            },
            Screen::Difficulty => match line_at(CLASS_LINE, Difficulty::ALL.len(), at) {
                Some(line) if line == self.difficulty => self.choose(),
                Some(line) => {
                    self.difficulty = line;
                    MenuEvent::Moved
                }
                None => MenuEvent::Nothing,
            },
            Screen::Name | Screen::Address | Screen::Message => MenuEvent::Nothing,
        }
    }

    /// A click on the list of heroes or its bar.
    fn click_list(&mut self, at: (f32, f32)) -> MenuEvent {
        let shown = self.hero_lines().min(HERO_LINES);
        if let Some(line) = line_at(HERO_LINE, shown, at) {
            // The first click shows a hero, another one takes them.
            let hero = self.top + line;
            if hero == self.hero {
                return self.choose();
            }
            self.mark_hero(hero);
            return MenuEvent::Moved;
        }
        if self.hero_lines() > HERO_LINES && SCROLL_BAR.contains(at) {
            let below = at.1 - SCROLL_BAR.1;
            if below < SCROLL_ARROW {
                return self.key(MenuKey::Up);
            }
            if below >= SCROLL_BAR.3 - SCROLL_ARROW {
                return self.key(MenuKey::Down);
            }
        }
        MenuEvent::Nothing
    }

    /// Takes what is marked.
    fn choose(&mut self) -> MenuEvent {
        match self.screen {
            Screen::Launcher => {
                return match self.line {
                    2 => MenuEvent::Exit,
                    line if !self.launcher_line_open(line) => MenuEvent::Nothing,
                    line => MenuEvent::Launch(line == 1),
                };
            }
            Screen::Title | Screen::Credits => self.open(Screen::Main),
            Screen::Main if self.line < 2 => {
                self.together = self.line == 1;
                self.class = 0;
                self.mark_hero(0);
                self.open(self.single_player());
            }
            Screen::Heroes => match self.heroes().get(self.hero) {
                Some(hero) if hero.looks.is_none() => return MenuEvent::Nothing,
                Some(_) => {
                    self.answer = 0;
                    let next = if self.together {
                        Screen::Together
                    } else {
                        Screen::Saved
                    };
                    self.open(next);
                }
                None => {
                    self.class = 0;
                    self.open(Screen::Class);
                }
            },
            Screen::Saved | Screen::Delete => {
                let Some(hero) = self.heroes().get(self.hero) else {
                    return MenuEvent::Nothing;
                };
                let file = hero.file.clone();
                let first = self.answer == 0;
                if self.screen == Screen::Saved {
                    if first {
                        return MenuEvent::Load(file);
                    }
                    self.ask_how_hard();
                    return MenuEvent::Chosen;
                }
                self.open(Screen::Heroes);
                if first {
                    return MenuEvent::Delete(file);
                }
            }
            Screen::Main => {
                return match self.main_lines()[self.line] {
                    MainLine::OtherGame => MenuEvent::OtherGame,
                    MainLine::Options => MenuEvent::Options,
                    MainLine::Intro => MenuEvent::Intro,
                    MainLine::Credits => MenuEvent::Credits,
                    _ => MenuEvent::Exit,
                };
            }
            Screen::Class => {
                self.name.clear();
                self.open(Screen::Name);
            }
            Screen::Name => {
                let name = self.name.trim();
                if name.is_empty() {
                    return MenuEvent::Nothing;
                }
                if self.together {
                    self.answer = 0;
                    self.open(Screen::Together);
                } else {
                    self.ask_how_hard();
                }
            }
            Screen::Difficulty => return self.begin(),
            Screen::Together if self.answer == 0 => self.ask_how_hard(),
            Screen::Together => self.open(Screen::Address),
            Screen::Address if self.address.is_empty() => return MenuEvent::Nothing,
            Screen::Address => return MenuEvent::Join(self.choice(), self.address.clone()),
            Screen::Message if self.waiting => return MenuEvent::Nothing,
            Screen::Message => return self.back(),
        }
        MenuEvent::Chosen
    }

    /// A new game is about to begin: how hard will it be?
    fn ask_how_hard(&mut self) {
        self.difficulty = 0;
        self.open(Screen::Difficulty);
    }

    /// Starts a new game at the marked difficulty. Any difficulty is
    /// allowed at any hero level.
    fn begin(&mut self) -> MenuEvent {
        let difficulty = Difficulty::ALL[self.difficulty];
        match self.choice() {
            hero if self.together => MenuEvent::Host(hero, difficulty),
            HeroChoice::Saved(file) => MenuEvent::StartOver(file, difficulty),
            HeroChoice::New(class, name) => MenuEvent::Start(class, name, difficulty),
        }
    }

    /// Goes back a screen. The main menu marks "exit" first.
    fn back(&mut self) -> MenuEvent {
        match self.screen {
            Screen::Launcher => return MenuEvent::Exit,
            Screen::Title | Screen::Credits | Screen::Heroes => self.open(Screen::Main),
            Screen::Saved | Screen::Delete => self.open(Screen::Heroes),
            Screen::Class if self.heroes().is_empty() => self.open(Screen::Main),
            Screen::Class => self.open(Screen::Heroes),
            Screen::Main => {
                let last = self.main_lines().len() - 1;
                if self.line == last {
                    return MenuEvent::Exit;
                }
                self.line = last;
                return MenuEvent::Moved;
            }
            Screen::Name => self.open(Screen::Class),
            Screen::Difficulty if self.together => self.open(Screen::Together),
            Screen::Difficulty if self.hero < self.heroes().len() => self.open(Screen::Saved),
            Screen::Difficulty => self.open(Screen::Name),
            Screen::Together if self.hero < self.heroes().len() => self.open(Screen::Heroes),
            Screen::Together => self.open(Screen::Name),
            Screen::Address => self.open(Screen::Together),
            Screen::Message => {
                self.open(self.after);
                if self.waiting {
                    return MenuEvent::GiveUp;
                }
            }
        }
        MenuEvent::Chosen
    }
}

/// Moves the mark `by` lines, around the ends.
fn step(line: &mut usize, lines: usize, by: isize) -> MenuEvent {
    *line = line.wrapping_add_signed(by).wrapping_add(lines) % lines;
    MenuEvent::Moved
}

/// `text` in lines of at most `letters` letters, unless a word is longer.
fn wrapped(text: &str, letters: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.len() + 1 + word.len() <= letters => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

/// Line `index` of a list whose first line is `first`.
fn line_rect(first: Rect, index: usize) -> Rect {
    Rect(first.0, first.1 + index as f32 * first.3, first.2, first.3)
}

fn line_at(first: Rect, lines: usize, at: (f32, f32)) -> Option<usize> {
    (0..lines).find(|&i| line_rect(first, i).contains(at))
}

/// A whole-screen picture with the colors it needs.
struct Background {
    picture: SpriteHandle,
    palette: Arc<Palette>,
}

/// The menus' original art, on the GPU.
pub struct MenuArt {
    title: Background,
    main: Background,
    credits: Background,
    hero: Background,
    logo: Vec<SpriteHandle>,
    small_logo: Vec<SpriteHandle>,
    portraits: Vec<SpriteHandle>,
    /// The long list's bar: what is behind it, the arrows (up pressed, up,
    /// down pressed, down) and the knob.
    scroll: [Vec<SpriteHandle>; 3],
    /// Spinning pentagrams, 30 and 42 pixels big.
    markers: [Vec<SpriteHandle>; 2],
    /// Size 16, silver.
    stats: MenuFont,
    /// Size 24, gold and silver.
    list: MenuFont,
    notice: MenuFont,
    /// The title screen's line (empty if the original's file isn't there).
    copyright: String,
    /// Size 30, silver and gold.
    heading: MenuFont,
    button: MenuFont,
    /// Size 42, gold.
    main_line: MenuFont,
}

impl MenuArt {
    /// Loads the menus' pictures and fonts.
    pub fn load(
        assets: &mut Assets,
        sprites: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<MenuArt, String> {
        let copyright = assets.copyright().unwrap_or_else(|e| {
            log::warn!("no line on the title screen: {e}");
            String::new()
        });
        let hellfire = assets.have_hellfire();
        // Hellfire's title is a moving picture as big as the screen.
        let mut moving_title = None;
        if hellfire {
            let pcx = assets.pcx(HELLFIRE_TITLE).map_err(|e| e.to_string())?;
            let height = pcx.image.height / HELLFIRE_PICTURES;
            let pictures = load_strip(assets, sprites, gpu, HELLFIRE_TITLE, height, None)?;
            let palette = pcx
                .palette
                .clone()
                .ok_or("Hellfire's title has no palette")?;
            let first = Background {
                picture: pictures[0],
                palette: Arc::new(palette),
            };
            moving_title = Some((first, pictures));
        }
        let mut background = |name: &str| -> Result<Background, String> {
            let file = format!("ui_art\\{name}.pcx");
            let pcx = assets.pcx(&file).map_err(|e| e.to_string())?;
            let palette = pcx.palette.clone();
            Ok(Background {
                picture: sprites
                    .add_image(gpu, &pcx.image)
                    .map_err(|e| e.to_string())?,
                palette: Arc::new(palette.ok_or_else(|| format!("{file} has no palette"))?),
            })
        };
        let (title, title_pictures) = match moving_title {
            Some((first, pictures)) => (first, pictures),
            None => (background("title")?, Vec::new()),
        };
        let main = background("mainmenu")?;
        let credits = background("credits")?;
        let hero = background("selhero")?;
        let mut strip = |name: &str, height, see_through| {
            let file = format!("ui_art\\{name}.pcx");
            load_strip(assets, sprites, gpu, &file, height, see_through)
        };
        let (logo, small_logo) = match hellfire {
            true => (title_pictures, strip("hf_logo2", 154, Some(0))?),
            false => (
                strip("logo", 216, Some(ART_BACKGROUND))?,
                strip("smlogo", 154, Some(ART_BACKGROUND))?,
            ),
        };
        let portraits = strip("heros", 76, None)?;
        let markers = [
            strip("focus", 30, Some(ART_BACKGROUND))?,
            strip("focus42", 42, Some(ART_BACKGROUND))?,
        ];
        // The scroll bar's pictures have some empty columns at the right.
        let mut bar = |name: &str, height| -> Result<Vec<SpriteHandle>, String> {
            let pcx = assets.pcx(&format!("ui_art\\{name}.pcx"));
            let image = left_part(&pcx.map_err(|e| e.to_string())?.image, SCROLL_BAR.2 as u32);
            cut_strip(&image, height, None)
                .iter()
                .map(|picture| sprites.add_image(gpu, picture).map_err(|e| e.to_string()))
                .collect()
        };
        let scroll = [
            bar("sb_bg", SCROLL_BACK)?,
            bar("sb_arrow", SCROLL_ARROW as u32)?,
            bar("sb_thumb", 19)?,
        ];
        let mut font = |size, color| MenuFont::load(size, color, assets, sprites, gpu);
        Ok(MenuArt {
            title,
            main,
            credits,
            hero,
            logo,
            small_logo,
            portraits,
            scroll,
            markers,
            stats: font(MenuFontSize::Size16, MenuColor::Silver)?,
            list: font(MenuFontSize::Size24, MenuColor::Gold)?,
            notice: font(MenuFontSize::Size24, MenuColor::Silver)?,
            copyright,
            heading: font(MenuFontSize::Size30, MenuColor::Silver)?,
            button: font(MenuFontSize::Size30, MenuColor::Gold)?,
            main_line: font(MenuFontSize::Size42, MenuColor::Gold)?,
        })
    }

    fn background(&self, screen: Screen) -> &Background {
        match screen {
            Screen::Title => &self.title,
            Screen::Main | Screen::Launcher => &self.main,
            Screen::Credits => &self.credits,
            _ => &self.hero,
        }
    }

    /// The colors `screen` is drawn with: each picture brings its own.
    pub fn palette(&self, screen: Screen) -> &Palette {
        &self.background(screen).palette
    }

    /// Adds `menu` to `batch`, on a 640×480 view.
    pub fn draw(&self, batch: &mut SpriteBatch, menu: &Menu) {
        let center = VIEW.0 / 2.0;
        let picture = self.background(menu.screen).picture;
        if menu.screen == Screen::Delete {
            batch.rect([0.0, 0.0], VIEW.into(), [0, 0, 0, 255]);
        } else {
            batch.sprite(picture, [0.0, 0.0], Shade::PLAIN);
        }
        let turn = (menu.clock / PICTURE_SECONDS) as usize;
        let mut animated = |pictures: &[SpriteHandle], top| {
            if let Some(&picture) = pictures.get(turn % pictures.len().max(1)) {
                let left = ((VIEW.0 - picture.size().0 as f32) / 2.0).floor();
                batch.sprite(picture, [left, top], Shade::PLAIN);
            }
        };
        match menu.screen {
            Screen::Title if menu.hellfire => animated(&self.logo, 0.0),
            Screen::Title => animated(&self.logo, 182.0),
            Screen::Credits => {}
            _ => animated(&self.small_logo, 0.0),
        }
        match menu.screen {
            // Hellfire's picture says it itself.
            Screen::Launcher => self.draw_launcher(batch, menu, turn),
            Screen::Title if menu.hellfire => {}
            Screen::Title => {
                let place = [center, 410.0];
                self.notice.draw_centered(batch, &self.copyright, place);
            }
            Screen::Main => {
                for (i, main) in menu.main_lines().into_iter().enumerate() {
                    let text = main.text(menu.hellfire);
                    let line = line_rect(menu.main_line(), i);
                    if i == menu.line {
                        self.draw_markers(batch, line, turn);
                    }
                    let middle = [line.0 + line.2 / 2.0, line.1];
                    self.main_line.draw_centered(batch, text, middle);
                }
                self.draw_version(batch, menu);
            }
            Screen::Credits => self.draw_credits(batch, menu),
            Screen::Heroes | Screen::Saved => self.draw_saved_heroes(batch, menu, turn),
            Screen::Delete => self.draw_question(batch, menu, turn),
            Screen::Class | Screen::Name => self.draw_new_hero(batch, menu, turn),
            Screen::Difficulty | Screen::Together | Screen::Address | Screen::Message => {
                self.draw_together(batch, menu, turn);
            }
        }
        let light = (menu.clock - menu.changed) / FADE_SECONDS;
        if light < 1.0 {
            let dark = ((1.0 - light) * 255.0) as u8;
            batch.rect([0.0, 0.0], VIEW.into(), [0, 0, 0, dark]);
        }
    }

    /// The launcher: a heading and the two games (Hellfire in silver if its
    /// files are missing), each with what was found of it.
    fn draw_launcher(&self, batch: &mut SpriteBatch, menu: &Menu, turn: usize) {
        let center = VIEW.0 / 2.0;
        self.heading
            .draw_centered(batch, "CHOOSE YOUR GAME", [center, 170.0]);
        let found = ["READY TO PLAY", "READY TO PLAY"];
        for (i, text) in LAUNCHER_LINES.into_iter().enumerate() {
            let line = line_rect(LAUNCHER_LINE, i);
            let open = menu.launcher_line_open(i);
            if i == menu.line && open {
                self.draw_markers(batch, Rect(line.0, line.1, line.2, 43.0), turn);
            }
            let middle = [center, line.1];
            if open {
                self.main_line.draw_centered(batch, text, middle);
            } else {
                self.heading
                    .draw_centered(batch, text, [center, line.1 + 6.0]);
            }
            let note = match i {
                2 => continue,
                _ if open => found[i],
                _ => "ITS FILES WERE NOT FOUND",
            };
            self.stats
                .draw_centered(batch, note, [center, line.1 + 42.0]);
        }
        self.draw_version(batch, menu);
    }

    /// Our name and version in the lower left corner, and above them a
    /// newer release if there is one.
    fn draw_version(&self, batch: &mut SpriteBatch, menu: &Menu) {
        self.stats.draw(batch, NAME_AND_VERSION, VERSION_AT);
        if let Some(version) = &menu.update {
            let text = format!("Update available: {version} on github.com/jrk025/Emberfall");
            self.stats.draw(batch, &text, UPDATE_AT);
        }
    }

    /// The lines of the credits that are in view now.
    fn draw_credits(&self, batch: &mut SpriteBatch, menu: &Menu) {
        let first = CREDITS_ROWS.1 - menu.credits_moved();
        for (i, line) in menu.credits.iter().enumerate() {
            let top = first + i as f32 * CREDITS_LINE;
            if top <= CREDITS_ROWS.0 - CREDITS_LINE || top >= CREDITS_ROWS.1 {
                continue;
            }
            let text = line.trim_start_matches('\t');
            let left = CREDITS_LEFT + (line.len() - text.len()) as f32 * CREDITS_TAB;
            self.stats
                .draw_between(batch, text, [left, top], CREDITS_ROWS);
        }
    }

    /// Pentagrams at both ends of `line`.
    fn draw_markers(&self, batch: &mut SpriteBatch, line: Rect, turn: usize) {
        let pictures = &self.markers[usize::from(line.3 >= MORE_LINES_HEIGHT)];
        let Some(&picture) = pictures.get(turn % pictures.len().max(1)) else {
            return;
        };
        let (w, h) = picture.size();
        let top = line.1 + ((line.3 - h as f32) / 2.0).floor();
        for left in [line.0, line.0 + line.2 - w as f32] {
            batch.sprite(picture, [left, top], Shade::PLAIN);
        }
    }

    /// The left box: what a hero looks like, or nobody.
    fn draw_looks(&self, batch: &mut SpriteBatch, looks: Option<&HeroLooks>) {
        // The last picture is the empty one.
        let class = looks.map(|looks| looks.class as usize);
        let portrait = class.unwrap_or(self.portraits.len().saturating_sub(1));
        if let Some(&portrait) = self.portraits.get(portrait) {
            batch.sprite(portrait, [30.0, 211.0], Shade::PLAIN);
        }
        let Some(looks) = looks else { return };
        let [strength, magic, dexterity, vitality] = looks.stats;
        for (top, name, value) in [
            (323.0, "LEVEL:", looks.level),
            (358.0, "STRENGTH:", strength),
            (379.0, "MAGIC:", magic),
            (400.0, "DEXTERITY:", dexterity),
            (421.0, "VITALITY:", vitality),
        ] {
            self.stats.draw_right(batch, name, [149.0, top]);
            self.stats
                .draw_centered(batch, &value.to_string(), [179.0, top]);
        }
    }

    /// Gold buttons, and silver ones that do nothing now.
    fn draw_buttons(&self, batch: &mut SpriteBatch, buttons: &[(Rect, &str, bool)]) {
        for &(button, text, enabled) in buttons {
            let middle = [button.0 + button.2 / 2.0, button.1];
            let font = if enabled { &self.button } else { &self.heading };
            font.draw_centered(batch, text, middle);
        }
    }

    /// The list of saved heroes, or what to do with one's saved game.
    fn draw_saved_heroes(&self, batch: &mut SpriteBatch, menu: &Menu, turn: usize) {
        let title = if menu.together {
            "MULTI PLAYER HEROES"
        } else {
            "SINGLE PLAYER HEROES"
        };
        self.heading.draw_centered(batch, title, [319.0, 161.0]);
        let marked = menu.heroes().get(menu.hero);
        self.draw_looks(batch, marked.and_then(|h| h.looks.as_ref()));
        if marked.is_some_and(|h| h.looks.is_none()) {
            for (top, text) in [(323.0, "THIS SAVED GAME"), (344.0, "CANNOT BE READ")] {
                self.stats.draw_centered(batch, text, [120.0, top]);
            }
        }
        if menu.screen == Screen::Saved {
            self.heading.draw_centered(batch, "SAVED GAME", RIGHT_TITLE);
            self.draw_choice(batch, SAVED_LINES, menu.answer, turn);
            self.draw_buttons(batch, &[(OK, "OK", true), (CANCEL, "CANCEL", true)]);
            return;
        }

        self.heading
            .draw_centered(batch, "CHOOSE HERO", RIGHT_TITLE);
        let names = menu.heroes().iter().map(|h| h.name.as_str());
        let lines = names.chain(["NEW HERO"]).enumerate();
        for (i, name) in lines.skip(menu.top).take(HERO_LINES) {
            let line = line_rect(HERO_LINE, i - menu.top);
            if i == menu.hero {
                self.draw_markers(batch, line, turn);
            }
            let middle = [line.0 + line.2 / 2.0, line.1];
            self.list.draw_centered(batch, name, middle);
        }
        if menu.hero_lines() > HERO_LINES {
            self.draw_scroll_bar(batch, menu.hero as f32 / menu.heroes().len() as f32);
        }
        let buttons = [
            (LIST_OK, "OK", marked.is_none_or(|h| h.looks.is_some())),
            (LIST_DELETE, "DELETE", menu.can_delete()),
            (LIST_CANCEL, "CANCEL", true),
        ];
        self.draw_buttons(batch, &buttons);
    }

    /// A few lines in the right box, one of them `marked`.
    fn draw_choice<const N: usize>(
        &self,
        batch: &mut SpriteBatch,
        lines: [&str; N],
        marked: usize,
        turn: usize,
    ) {
        for (i, text) in lines.into_iter().enumerate() {
            let line = line_rect(CLASS_LINE, i);
            if i == marked {
                self.draw_markers(batch, line, turn);
            }
            let middle = [line.0 + line.2 / 2.0, line.1 + 3.0];
            self.list.draw_centered(batch, text, middle);
        }
    }

    /// The box with what is being typed, and the cursor behind it.
    fn draw_typed(&self, batch: &mut SpriteBatch, text: &str, clock: f32, turn: usize) {
        self.draw_markers(batch, NAME_BOX, turn);
        let cursor = "|";
        let widths = self.list.widths();
        let room = NAME_BOX.2 - 2.0 * NAME_INSET - widths.width(cursor);
        let text = widths.last_part(text, room);
        let at = [NAME_BOX.0 + NAME_INSET, NAME_BOX.1 + 3.0];
        self.list.draw(batch, text, at);
        if clock % (2.0 * BLINK_SECONDS) < BLINK_SECONDS {
            let after = [at[0] + widths.width(text), at[1]];
            self.list.draw(batch, cursor, after);
        }
    }

    /// How hard the game will be. Multi player: host or join, the address,
    /// and how it goes.
    fn draw_together(&self, batch: &mut SpriteBatch, menu: &Menu, turn: usize) {
        let alone = menu.screen == Screen::Difficulty && !menu.together;
        let title = if alone { "NEW GAME" } else { "MULTI PLAYER" };
        self.heading.draw_centered(batch, title, [319.0, 161.0]);
        let new = HeroLooks {
            class: menu.class(),
            level: 1,
            stats: menu.class().data().base,
        };
        let looks = match menu.heroes().get(menu.hero) {
            Some(hero) => hero.looks.as_ref(),
            None => Some(&new),
        };
        self.draw_looks(batch, looks.filter(|_| alone || menu.together));
        let title = match menu.screen {
            Screen::Together => {
                self.draw_choice(batch, TOGETHER_LINES, menu.answer, turn);
                "HOST OR JOIN"
            }
            Screen::Difficulty => {
                self.draw_choice(batch, DIFFICULTY_LINES, menu.difficulty, turn);
                "DIFFICULTY"
            }
            Screen::Address => {
                self.draw_typed(batch, &menu.address, menu.clock, turn);
                "ENTER ADDRESS"
            }
            _ => {
                let lines = wrapped(&menu.message, MESSAGE_LETTERS);
                for (i, line) in lines.iter().enumerate() {
                    let at = [RIGHT_TITLE[0], MESSAGE_TOP + i as f32 * 21.0];
                    self.stats.draw_centered(batch, line, at);
                }
                if menu.waiting {
                    "PLEASE WAIT"
                } else {
                    "MESSAGE"
                }
            }
        };
        self.heading.draw_centered(batch, title, RIGHT_TITLE);
        let wait = menu.screen == Screen::Message && menu.waiting;
        let buttons = [(OK, "OK", !wait), (CANCEL, "CANCEL", true)];
        self.draw_buttons(batch, &buttons);
    }

    /// The bar beside the list, its knob at `place` (0 to 1).
    fn draw_scroll_bar(&self, batch: &mut SpriteBatch, place: f32) {
        let Rect(left, top, width, height) = SCROLL_BAR;
        let [behind, arrows, knob] = &self.scroll;
        let mut draw = |picture: Option<&SpriteHandle>, at: [f32; 2]| {
            if let Some(&picture) = picture {
                batch.sprite(picture, at, Shade::PLAIN);
            }
        };
        for piece in 0..2 {
            let below = SCROLL_ARROW + (piece * SCROLL_BACK) as f32;
            draw(behind.first(), [left, top + below]);
        }
        draw(arrows.get(1), [left, top]);
        draw(arrows.get(3), [left, top + height - SCROLL_ARROW]);
        if let Some(picture) = knob.first() {
            let (w, h) = picture.size();
            let way = height - 2.0 * SCROLL_ARROW - h as f32;
            let at = [
                left + ((width - w as f32) / 2.0).floor(),
                top + SCROLL_ARROW + (place * way).floor(),
            ];
            draw(Some(picture), at);
        }
    }

    /// "Really delete?"
    fn draw_question(&self, batch: &mut SpriteBatch, menu: &Menu, turn: usize) {
        self.heading
            .draw_centered(batch, "DELETE HERO", [319.0, 161.0]);
        let hero = menu.heroes().get(menu.hero);
        let name = hero.map_or("", |h| h.name.as_str());
        let after = "THE SAVED GAME WILL BE GONE FOR GOOD.";
        let middle = VIEW.0 / 2.0;
        for (top, text) in [
            (236.0, "DO YOU WANT TO DELETE THIS HERO?"),
            (275.0, name),
            (314.0, after),
        ] {
            self.notice.draw_centered(batch, text, [middle, top]);
        }
        for (i, text) in ANSWERS.into_iter().enumerate() {
            let line = line_rect(ANSWER_LINE, i);
            if i == menu.answer {
                self.draw_markers(batch, line, turn);
            }
            self.button
                .draw_centered(batch, text, [line.0 + line.2 / 2.0, line.1]);
        }
    }

    fn draw_new_hero(&self, batch: &mut SpriteBatch, menu: &Menu, turn: usize) {
        let title = if menu.together {
            "NEW MULTI PLAYER HERO"
        } else {
            "NEW SINGLE PLAYER HERO"
        };
        self.heading.draw_centered(batch, title, [319.0, 161.0]);
        let class = menu.class();
        let looks = HeroLooks {
            class,
            level: 1,
            stats: class.data().base,
        };
        self.draw_looks(batch, Some(&looks));
        let title = if menu.screen == Screen::Class {
            for (i, class) in menu.classes().iter().enumerate() {
                let line = line_rect(CLASS_LINE, i);
                if i == menu.class {
                    self.draw_markers(batch, line, turn);
                }
                let middle = [line.0 + line.2 / 2.0, line.1 + 3.0];
                self.list
                    .draw_centered(batch, &class.data().name.to_uppercase(), middle);
            }
            "CHOOSE CLASS"
        } else {
            self.draw_typed(batch, &menu.name, menu.clock, turn);
            "ENTER NAME"
        };
        self.heading.draw_centered(batch, title, RIGHT_TITLE);
        self.draw_buttons(batch, &[(OK, "OK", true), (CANCEL, "CANCEL", true)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_in(menu: &mut Menu, text: &str) {
        for c in text.chars() {
            assert_eq!(menu.key(MenuKey::Type(c)), MenuEvent::Nothing);
        }
    }

    #[test]
    fn the_title_ends_by_itself_or_with_any_key() {
        let mut menu = Menu::with_title(Vec::new());
        menu.advance(6.9);
        assert_eq!(menu.screen(), Screen::Title);
        menu.advance(0.2);
        assert_eq!(menu.screen(), Screen::Main);
        let mut menu = Menu::with_title(Vec::new());
        menu.key(MenuKey::Type('x'));
        assert_eq!(menu.screen(), Screen::Main);
        let mut menu = Menu::with_title(Vec::new());
        menu.click((1.0, 1.0));
        assert_eq!(menu.screen(), Screen::Main);
    }

    #[test]
    fn a_hero_is_made_with_the_keyboard() {
        let mut menu = Menu::new(Vec::new());
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Chosen);
        assert_eq!(menu.key(MenuKey::Down), MenuEvent::Moved);
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Chosen);
        assert_eq!(menu.screen(), Screen::Name);
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Nothing, "no name yet");
        type_in(&mut menu, " Moira\u{e9}x ");
        menu.key(MenuKey::Backspace);
        menu.key(MenuKey::Backspace);
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Chosen);
        assert_eq!(menu.screen(), Screen::Difficulty);
        menu.key(MenuKey::Down);
        let start = MenuEvent::Start(Class::Rogue, "Moira".into(), Difficulty::Nightmare);
        assert_eq!(menu.key(MenuKey::Enter), start);
    }

    #[test]
    fn a_hero_is_named_without_a_keyboard() {
        use MenuKey::*;
        let mut menu = Menu::new(Vec::new());
        menu.suggest_name(); // not asked for yet
        menu.key(Enter);
        menu.key(Enter);
        // Ab, then back to one letter, Z to a and back, and a digit more.
        for key in [NextLetter, AddLetter, NextLetter] {
            menu.key(key);
        }
        assert_eq!(menu.name, "Ab");
        for key in [Backspace, PreviousLetter, PreviousLetter] {
            menu.key(key);
        }
        assert_eq!(menu.name, "-", "no name begins with a space");
        menu.key(Backspace);
        menu.suggest_name();
        let start = MenuEvent::Start(Class::Warrior, "Warrior".into(), Difficulty::Normal);
        menu.key(Enter);
        assert_eq!(menu.key(Enter), start);
    }

    #[test]
    fn a_hero_is_made_with_the_mouse() {
        let mut menu = Menu::new(Vec::new());
        assert_eq!(menu.click((20.0, 200.0)), MenuEvent::Nothing);
        assert_eq!(menu.click((320.0, 200.0)), MenuEvent::Chosen);
        let sorcerer = (420.0, CLASS_LINE.1 + 2.5 * CLASS_LINE.3);
        assert_eq!(menu.click(sorcerer), MenuEvent::Moved);
        assert_eq!(menu.click(sorcerer), MenuEvent::Chosen);
        type_in(&mut menu, "Jo");
        assert_eq!(menu.click((350.0, 440.0)), MenuEvent::Chosen);
        let hell = (420.0, CLASS_LINE.1 + 2.5 * CLASS_LINE.3);
        assert_eq!(menu.click(hell), MenuEvent::Moved);
        let start = MenuEvent::Start(Class::Sorcerer, "Jo".into(), Difficulty::Hell);
        assert_eq!(menu.click(hell), start);
    }

    #[test]
    fn names_have_at_most_15_letters() {
        let mut menu = Menu::new(Vec::new());
        menu.key(MenuKey::Enter);
        menu.key(MenuKey::Enter);
        type_in(&mut menu, "ABCDEFGHIJKLMNOPQRS");
        let start = MenuEvent::Start(Class::Warrior, "ABCDEFGHIJKLMNO".into(), Difficulty::Normal);
        menu.key(MenuKey::Enter);
        assert_eq!(menu.key(MenuKey::Enter), start);
    }

    #[test]
    fn escape_goes_back_and_out() {
        let mut menu = Menu::new(Vec::new());
        menu.key(MenuKey::Enter);
        menu.key(MenuKey::Enter);
        type_in(&mut menu, "Old");
        menu.key(MenuKey::Escape);
        assert_eq!(menu.screen(), Screen::Class);
        menu.key(MenuKey::Enter);
        assert!(menu.name.is_empty(), "a new name starts empty");
        menu.click((500.0, 440.0));
        menu.click((500.0, 440.0));
        assert_eq!(menu.screen(), Screen::Main);
        assert_eq!(menu.key(MenuKey::Escape), MenuEvent::Moved, "marks exit");
        assert_eq!(menu.key(MenuKey::Escape), MenuEvent::Exit);
    }

    #[test]
    fn options_open_over_the_menu() {
        let mut menu = Menu::new(Vec::new());
        menu.key(MenuKey::Down);
        menu.key(MenuKey::Down);
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Options);
        assert_eq!(menu.screen(), Screen::Main);
        assert_eq!(Menu::new_game(Vec::new()).screen(), Screen::Class);
    }

    #[test]
    fn the_credits_scroll_by_once() {
        let mut menu = Menu::new(Vec::new());
        for _ in 0..4 {
            menu.key(MenuKey::Down);
        }
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Credits);
        let lines = ["Programming", "\tSomebody"].map(String::from).to_vec();
        menu.show_credits(lines.clone());
        // 251 rows and two lines, at 25 pixels a second: 11.8 seconds.
        menu.advance(11.7);
        assert_eq!(menu.screen(), Screen::Credits);
        menu.advance(0.2);
        assert_eq!(menu.screen(), Screen::Main);
        menu.show_credits(lines);
        assert_eq!(menu.key(MenuKey::Escape), MenuEvent::Nothing);
        assert_eq!(menu.screen(), Screen::Main);
        menu.key(MenuKey::Up);
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Intro);
    }

    #[test]
    fn the_mark_goes_around_the_ends() {
        let mut menu = Menu::new(Vec::new());
        menu.key(MenuKey::Up);
        assert_eq!(menu.line, menu.main_lines().len() - 1);
        menu.key(MenuKey::Down);
        assert_eq!(menu.line, 0);
    }

    #[test]
    fn the_launcher_starts_the_game_that_is_chosen() {
        let line = |i: usize| {
            let rect = line_rect(LAUNCHER_LINE, i);
            (300.0, rect.1 + 10.0)
        };
        // Only Diablo: Hellfire can't be chosen, the keys pass over it.
        let mut menu = Menu::with_launcher(Vec::new());
        menu.set_games(false, false);
        assert_eq!(menu.screen(), Screen::Launcher);
        assert_eq!(menu.click(line(1)), MenuEvent::Nothing);
        menu.key(MenuKey::Down);
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Exit);
        assert_eq!(menu.click(line(0)), MenuEvent::Launch(false));
        // Both: the one played last is marked; either can be chosen.
        let mut menu = Menu::with_launcher(Vec::new());
        menu.set_games(false, true);
        assert_eq!(menu.key(MenuKey::Down), MenuEvent::Moved);
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Launch(true));
        let mut menu = Menu::with_launcher(Vec::new());
        menu.set_games(true, true);
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Launch(true));
        assert_eq!(menu.click(line(0)), MenuEvent::Launch(false));
        let mut menu = Menu::with_launcher(Vec::new());
        assert_eq!(menu.key(MenuKey::Escape), MenuEvent::Exit);
        assert!(line_rect(LAUNCHER_LINE, 2).1 + 43.0 < VERSION_AT[1]);
        menu.show_title();
        assert_eq!(menu.screen(), Screen::Title);
    }

    #[test]
    fn hellfire_has_one_line_and_one_class_more() {
        let mut menu = Menu::new(Vec::new());
        menu.set_games(false, true);
        // The third line, and the last one still fits on the picture.
        let third = (300.0, MAIN_LINE.1 + 2.5 * MORE_LINES_HEIGHT);
        assert_eq!(menu.click(third), MenuEvent::OtherGame);
        let last = line_rect(menu.main_line(), menu.main_lines().len() - 1);
        assert!(last.1 + last.3 < VERSION_AT[1]);
        menu.set_games(true, true);
        menu.line = 0;
        menu.key(MenuKey::Enter);
        menu.key(MenuKey::Up);
        assert_eq!(menu.class(), Class::Monk);
        menu.set_games(true, false);
        menu.key(MenuKey::Escape);
        menu.line = 2;
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Options);
    }

    #[test]
    fn only_a_new_picture_fades_in() {
        let mut menu = Menu::new(Vec::new());
        menu.advance(3.0);
        menu.key(MenuKey::Enter);
        assert_eq!(menu.changed, 3.0);
        menu.advance(1.0);
        menu.key(MenuKey::Enter);
        assert_eq!(menu.changed, 3.0);
    }

    /// `n` heroes: the first is called "0", in the file "f0", and so on.
    fn heroes(n: usize) -> Vec<SavedHero> {
        let hero = |i: usize| SavedHero {
            file: format!("f{i}"),
            name: i.to_string(),
            looks: Some(HeroLooks {
                class: Class::Rogue,
                level: 5,
                stats: [20; 4],
            }),
        };
        (0..n).map(hero).collect()
    }

    #[test]
    fn three_times_enter_goes_on_with_the_last_hero() {
        let mut menu = Menu::new(heroes(2));
        menu.key(MenuKey::Enter);
        assert_eq!(menu.screen(), Screen::Heroes);
        menu.key(MenuKey::Enter);
        assert_eq!(menu.screen(), Screen::Saved);
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Load("f0".into()));
        // Or the other one from the beginning, with the mouse.
        let mut menu = Menu::new_game(heroes(2));
        let second = (420.0, HERO_LINE.1 + 1.5 * HERO_LINE.3);
        assert_eq!(menu.click(second), MenuEvent::Moved);
        assert_eq!(menu.click(second), MenuEvent::Chosen);
        let new_game = (420.0, CLASS_LINE.1 + 1.5 * CLASS_LINE.3);
        assert_eq!(menu.click(new_game), MenuEvent::Moved);
        assert_eq!(menu.click((350.0, 440.0)), MenuEvent::Chosen);
        assert_eq!(menu.screen(), Screen::Difficulty);
        menu.key(MenuKey::Escape);
        assert_eq!(menu.screen(), Screen::Saved);
        menu.key(MenuKey::Enter);
        // Alone, a hero of level 5 may play on Hell.
        menu.key(MenuKey::Up);
        let start = MenuEvent::StartOver("f1".into(), Difficulty::Hell);
        assert_eq!(menu.click((350.0, 440.0)), start);
    }

    #[test]
    fn a_new_hero_is_the_last_line() {
        let mut menu = Menu::new_game(heroes(2));
        menu.key(MenuKey::Up);
        assert_eq!(menu.key(MenuKey::Delete), MenuEvent::Nothing, "nobody");
        menu.key(MenuKey::Enter);
        assert_eq!(menu.screen(), Screen::Class);
        menu.key(MenuKey::Escape);
        assert_eq!(menu.screen(), Screen::Heroes);
        menu.key(MenuKey::Escape);
        assert_eq!(menu.screen(), Screen::Main);
    }

    #[test]
    fn deleting_asks_first_and_marks_no() {
        let mut menu = Menu::new_game(heroes(1));
        menu.key(MenuKey::Delete);
        assert_eq!(menu.screen(), Screen::Delete);
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Chosen, "no");
        assert_eq!(menu.screen(), Screen::Heroes);
        menu.click((420.0, 440.0));
        assert_eq!(menu.screen(), Screen::Delete);
        assert_eq!(menu.key(MenuKey::Escape), MenuEvent::Chosen);
        menu.key(MenuKey::Delete);
        menu.key(MenuKey::Up);
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Delete("f0".into()));
        menu.set_heroes(Vec::new(), Vec::new());
        assert_eq!(menu.screen(), Screen::Main, "nobody left");
    }

    #[test]
    fn a_saved_hero_hosts_a_game() {
        // The second one plays alone as well: there they can be deleted, not
        // here.
        let mut menu = Menu::new(heroes(2).split_off(1));
        menu.set_friends(heroes(2));
        menu.key(MenuKey::Down);
        menu.key(MenuKey::Enter);
        assert_eq!(menu.screen(), Screen::Heroes);
        assert!(menu.can_delete());
        menu.key(MenuKey::Down);
        assert_eq!(menu.key(MenuKey::Delete), MenuEvent::Nothing);
        menu.key(MenuKey::Enter);
        assert_eq!(menu.screen(), Screen::Together);
        let hero = HeroChoice::Saved("f1".into());
        menu.key(MenuKey::Enter);
        // Level 5 is enough for Hell, too.
        menu.key(MenuKey::Up);
        let host = MenuEvent::Host(hero, Difficulty::Hell);
        assert_eq!(menu.key(MenuKey::Enter), host);
        menu.key(MenuKey::Escape);
        menu.key(MenuKey::Escape);
        assert_eq!(menu.screen(), Screen::Heroes);
        // Back to playing alone.
        menu.key(MenuKey::Escape);
        menu.key(MenuKey::Up);
        menu.key(MenuKey::Enter);
        menu.key(MenuKey::Enter);
        assert_eq!(menu.screen(), Screen::Saved);
    }

    #[test]
    fn a_new_hero_joins_a_game() {
        let mut menu = Menu::new(Vec::new());
        menu.key(MenuKey::Down);
        for _ in 0..2 {
            menu.key(MenuKey::Enter);
        }
        type_in(&mut menu, "Jo");
        menu.key(MenuKey::Enter);
        menu.key(MenuKey::Down);
        menu.key(MenuKey::Enter);
        assert_eq!(menu.screen(), Screen::Address);
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Nothing, "no address");
        menu.set_address("10.0".into());
        type_in(&mut menu, " .0.7/\u{e9}P");
        menu.key(MenuKey::Backspace);
        let hero = HeroChoice::New(Class::Warrior, "Jo".into());
        let join = MenuEvent::Join(hero, "10.0.0.7".into());
        assert_eq!(menu.key(MenuKey::Enter), join);
        // The player waits, gives up, tries again, and is told why not.
        menu.wait("CONNECTING");
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Nothing);
        assert_eq!(menu.key(MenuKey::Escape), MenuEvent::GiveUp);
        assert_eq!(menu.screen(), Screen::Address);
        menu.wait("CONNECTING");
        menu.tell("NOBODY HOSTS A GAME THERE");
        assert_eq!(menu.screen(), Screen::Message);
        assert_eq!(menu.click((350.0, 440.0)), MenuEvent::Chosen);
        assert_eq!(menu.key(MenuKey::Enter), join);
        for screen in [Screen::Together, Screen::Name, Screen::Class, Screen::Main] {
            menu.key(MenuKey::Escape);
            assert_eq!(menu.screen(), screen);
        }
    }

    #[test]
    fn messages_are_cut_into_lines() {
        assert_eq!(
            wrapped("NOBODY HOSTS A GAME", 12),
            ["NOBODY HOSTS", "A GAME"]
        );
        assert!(wrapped("", 12).is_empty());
    }

    #[test]
    fn long_lists_scroll() {
        let mut menu = Menu::new_game(heroes(9));
        for _ in 0..6 {
            menu.key(MenuKey::Down);
        }
        assert_eq!((menu.hero, menu.top), (6, 1));
        menu.key(MenuKey::Down);
        menu.key(MenuKey::Down);
        assert_eq!(menu.click((590.0, 415.0)), MenuEvent::Moved, "arrow");
        assert_eq!((menu.hero, menu.top), (9, 4));
        // A click counts from the first hero in view.
        menu.click((420.0, HERO_LINE.1 + 2.0));
        assert_eq!((menu.hero, menu.top), (4, 4));
        menu.key(MenuKey::Up);
        assert_eq!((menu.hero, menu.top), (3, 3));
        menu.set_heroes(heroes(2), Vec::new());
        assert_eq!((menu.hero, menu.top), (1, 0));
    }

    #[test]
    fn damaged_saves_can_only_be_deleted() {
        let mut menu = Menu::new_game(heroes(1));
        menu.key(MenuKey::Enter);
        menu.cannot_read("f0");
        assert_eq!(menu.screen(), Screen::Heroes);
        assert_eq!(menu.key(MenuKey::Enter), MenuEvent::Nothing);
        menu.key(MenuKey::Delete);
        assert_eq!(menu.screen(), Screen::Delete);
    }
}
