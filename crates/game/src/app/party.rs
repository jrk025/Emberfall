//! The part of [`App`] for playing with others (see
//! `docs/mechanics/multiplayer.md`): hosting and joining a game, and what
//! differs while it runs. The network itself is in the crate `d1-net`.
//!
//! Every player action goes through [`App::order`]: the host (or a single
//! player) runs it in its own world; a guest sends it to the host.

use std::time::{Duration, Instant};

use d1_assets::Assets;
use d1_core::difficulty::Difficulty;
use d1_core::item::Quality;
use d1_core::level::GridPos;
use d1_core::loading::LoadingPicture;
use d1_core::math::Vec2;
use d1_core::shop::Shops;
use d1_core::spell::{CastError, Source, Spell};
use d1_core::talk::Townsperson;
use d1_core::world::{Area, MAX_HEROES, Order, Realm, World, WorldEvent};
use d1_net::{Beacon, Belongings, Finder, GameInfo, Guest, Happening, Host, Joining, News};
use d1_net::{PORT, Place, Start, own_address};
use d1_render::SpriteBatch;
use d1_ui::menu::{FoundGame, HeroChoice, SavedHero, Screen};
use d1_ui::{Font, Menu, TextColor};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::KeyCode;

use super::interlude::Job;
use super::{App, Camera};

/// Where the address for others to join is shown.
const ADDRESS: [f32; 2] = [12.0, 30.0];
/// The name is so far above the feet, in world pixels, and then so much
/// higher on the UI, for the letters.
const OVER_HEAD: f32 = 80.0;
const NAME_HEIGHT: f32 = 12.0;
/// How far below their name the bar of their life begins.
const LIFE_BELOW: f32 = 2.0;

/// How the player plays with others.
pub(super) enum Party {
    /// The game runs here.
    Host {
        host: Host,
        /// Where the others can join.
        address: String,
        /// Answers players on the home network who look for games.
        beacon: Option<Beacon>,
    },
    /// The game runs on the host's computer.
    Guest(Box<Guest>),
}

/// On the way into another's game.
pub(super) struct Entering {
    /// The game to be: the hero is there already.
    next: Box<App>,
    joining: Joining,
    /// The host's answer.
    answer: Option<(Guest, Start)>,
}

impl App {
    /// The menus `make` makes, with the saved heroes and the last address.
    pub(super) fn menus(&self, make: fn(Vec<SavedHero>) -> Menu) -> Menu {
        self.take_over_old_heroes();
        let mut menu = make(self.saved_heroes());
        menu.set_friends(self.saved_friends());
        menu.set_address(self.address.clone());
        let dir = self.options.assets_dir.as_deref();
        let there = dir.is_some_and(|dir| d1_assets::find_hellfire(dir).is_some());
        menu.set_games(self.hellfire(), self.hellfire() || there);
        menu.set_update(self.update.clone());
        menu.set_classics(self.classic_heroes());
        menu.set_classic(self.classic.is_some());
        menu
    }

    /// Asks GitHub in the background whether a newer Emberfall is out,
    /// unless the settings say not to.
    pub fn check_for_updates(&mut self) {
        if self.options.kept.no_update_check {
            log::info!("The update check is turned off");
            return;
        }
        self.update_news = Some(crate::update::start());
    }

    /// Takes GitHub's answer once it has come, and shows it in the menu.
    pub(super) fn look_for_update(&mut self) {
        let Some(news) = &self.update_news else {
            return;
        };
        match news.try_recv() {
            Ok(version) => {
                self.update = Some(version);
                self.update_news = None;
                if let Some(menu) = &mut self.menu {
                    menu.set_update(self.update.clone());
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.update_news = None,
        }
    }

    /// How much faster than normal the game runs: not at all with others.
    pub(super) fn rate(&self) -> f32 {
        match self.party {
            Some(_) => 1.0,
            None => self.play.rate() * self.dev.rate,
        }
    }

    // Hosting and joining.

    /// A new game with the hero the player has chosen. Only the hero is kept.
    fn game_with(&self, hero: HeroChoice, difficulty: Difficulty) -> Result<App, String> {
        match hero {
            HeroChoice::Saved(file) => self.new_game_with_friends(&file, difficulty),
            HeroChoice::New(class, name) => {
                let mut next = self.new_game(class, difficulty)?;
                next.world.player.stats.name = name;
                Ok(next)
            }
        }
    }

    /// Tells the player in the menus why something didn't work.
    fn explain(&mut self, why: &str) {
        match &mut self.menu {
            Some(menu) => menu.tell(why),
            None => log::warn!("{}", why.to_lowercase()),
        }
    }

    /// Starts a game others can join. Returns whether it worked.
    pub(super) fn host_game(&mut self, hero: HeroChoice, difficulty: Difficulty) -> bool {
        self.host_at(PORT, hero, difficulty)
    }

    fn host_at(&mut self, port: u16, hero: HeroChoice, difficulty: Difficulty) -> bool {
        let mut next = match self.game_with(hero, difficulty) {
            Ok(next) => next,
            Err(e) => {
                log::error!("{e}");
                self.explain("THIS HERO CANNOT BE READ");
                return false;
            }
        };
        let host = match Host::open(port) {
            Ok(host) => host,
            Err(e) => {
                log::error!("port {port}: {e}");
                self.explain("THE GAME CANNOT BE HOSTED. IS ANOTHER ONE RUNNING HERE?");
                return false;
            }
        };
        let address = own_address().map_or("THIS COMPUTER".to_string(), |a| a.to_string());
        log::info!("Hosting a game at {address}, port {}", host.port());
        // Only a game on the normal port can be found (tests use other ports).
        let beacon = if port == PORT {
            Beacon::open(PORT)
        } else {
            None
        };
        next.party = Some(Party::Host {
            host,
            address,
            beacon,
        });
        next.world.play_with_several();
        self.enter(next)
    }

    /// While the game list is open: looks for games on the home network and
    /// updates the list.
    pub(super) fn look_for_games(&mut self) {
        let listing = self.menu.as_ref().map(Menu::screen) == Some(Screen::Games);
        if !listing {
            self.finder = None;
            return;
        }
        if self.finder.is_none() {
            self.finder = Finder::start(PORT);
        }
        let (Some(finder), Some(menu)) = (&mut self.finder, &mut self.menu) else {
            return;
        };
        if finder.look() {
            let hellfire = self.assets.have_hellfire();
            let games = finder.games().into_iter().map(|game| FoundGame {
                address: game.address.to_string(),
                about: about(&game.info, hellfire),
                hero: game.info.hero,
            });
            menu.set_found(games.collect());
        }
    }

    /// Sets out to the game at `address`.
    pub(super) fn start_joining(&mut self, hero: HeroChoice, address: String) {
        // How hard it is, the host says.
        let next = match self.game_with(hero, Difficulty::Normal) {
            Ok(next) => next,
            Err(e) => {
                log::error!("{e}");
                self.explain("THIS HERO CANNOT BE READ");
                return;
            }
        };
        let belongings = Belongings {
            hero: next.world.player.stats.clone(),
            held: next.held.clone(),
        };
        if let Some(menu) = &mut self.menu {
            menu.wait("LOOKING FOR THE GAME");
        }
        self.joining = Some(Entering {
            next: Box::new(next),
            joining: Joining::start(&address, belongings),
            answer: None,
        });
        self.address = address;
    }

    /// Looks whether the host has answered, and goes in then.
    pub(super) fn look_for_answer(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(entering) = self.take_answer() {
            let job = Job::Enter(Box::new(entering));
            self.load_behind(LoadingPicture::Game, job, event_loop);
        }
    }

    /// The way in once the host has said yes. If they said no the player is
    /// told.
    fn take_answer(&mut self) -> Option<Entering> {
        let answer = self.joining.as_mut()?.joining.answer()?;
        let mut entering = self.joining.take()?;
        match answer {
            Ok(answer) => {
                entering.answer = Some(answer);
                Some(entering)
            }
            Err(why) => {
                self.explain(why);
                None
            }
        }
    }

    /// Goes into the host's game. Returns whether it worked.
    pub(super) fn enter_game(&mut self, entering: Entering) -> bool {
        let mut next = *entering.next;
        let Some((guest, start)) = entering.answer else {
            return false;
        };
        next.seed = start.seed();
        next.options.seed = start.seed();
        next.world = match start.world(&mut next.assets) {
            Ok(world) => world,
            Err(e) => {
                log::error!("the host's game: {e}");
                self.explain("THE GAME OF THE HOST CANNOT BE READ");
                return false;
            }
        };
        let start = next.world.player.interpolated_position(1.0);
        next.camera = Camera::new(start);
        next.sandbox_origin = start - next.sandbox.size * 0.5;
        next.party = Some(Party::Guest(Box::new(guest)));
        self.enter(next)
    }

    fn enter(&mut self, mut next: App) -> bool {
        next.arrived(); // the shops have more for friends
        if let Err(e) = self.play_game(next) {
            log::error!("{e}");
            self.leave_game(self.menus(Menu::new));
            self.explain("THE GAME CANNOT BE SHOWN");
            return false;
        }
        self.keep_friend();
        true
    }

    // While playing.

    /// The hero does what the player wants.
    pub(super) fn order(&mut self, order: Order) {
        match &mut self.party {
            Some(Party::Guest(guest)) => guest.order(&self.world, &self.held, order),
            _ => self.world.obey(order),
        }
    }

    /// The hero picks up item `index` of those on the floor.
    pub(super) fn pick_up(&mut self, index: usize) {
        if let Some(item) = self.world.items.get(index) {
            self.order(Order::PickUp(item.square));
        }
    }

    /// The hero casts `spell`, if they can.
    pub(super) fn cast(
        &mut self,
        spell: Spell,
        source: Source,
        target: GridPos,
    ) -> Result<(), CastError> {
        let Some(Party::Guest(guest)) = &mut self.party else {
            return self.world.cast(spell, source, target);
        };
        let hero = &self.world.player;
        if hero.is_down() {
            return Err(CastError::NotReady);
        }
        let in_town = self.world.area == Area::Town;
        hero.stats.can_cast(spell, source, in_town)?;
        if spell.for_friends() && self.world.friend_for(spell, target).is_none() {
            return Err(CastError::NoFriend);
        }
        guest.order(&self.world, &self.held, Order::Cast(spell, source, target));
        Ok(())
    }

    /// The item in the hand is put on the ground in front of the hero (or on
    /// the nearest free square).
    pub(super) fn drop_held(&mut self) {
        if let Some(Party::Guest(guest)) = &mut self.party {
            guest.drop_held(&self.world, &self.held);
            return;
        }
        let Some(item) = self.held.take() else { return };
        let player = &self.world.player;
        let at = d1_core::path::step(player.square(), player.facing());
        let unique = item.quality == Quality::Unique;
        match self.world.drop_item(item, at) {
            // The hero knows this one: it doesn't ring.
            Ok(_) if unique => self.uniques_lying = self.uniques_lying.saturating_add(1),
            Ok(_) => {}
            Err(item) => self.held = Some(item),
        }
    }

    /// Lets a tick go by in the world. Returns what happened to the hero.
    pub(super) fn advance_world(&mut self) -> Vec<WorldEvent> {
        self.world.fast_town = self.play.fast_town;
        match &mut self.party {
            None => {
                // Alone, the monsters wait while someone speaks.
                self.world.monsters_wait = self.speech.is_some() || self.dev.frozen;
                self.world.tick().into_iter().collect()
            }
            Some(Party::Host { host, beacon, .. }) => {
                // Answer players who look for games.
                if let Some(beacon) = beacon {
                    let guests = host.guests();
                    let hero = &self.world.player.stats;
                    let info = GameInfo {
                        hero: hero.name.clone(),
                        class: hero.class.class,
                        level: hero.level,
                        difficulty: self.world.quests.difficulty,
                        players: guests + 1,
                        hellfire: self.world.quests.hellfire,
                    };
                    beacon.answer(&info, host.port());
                }
                let mut realm = Realm {
                    here: &mut self.world,
                    elsewhere: &mut self.visited,
                    seed: self.seed,
                };
                let ticked = host.tick(&mut realm, &mut self.assets);
                ticked.news.into_iter().for_each(|news| self.tell(news));
                ticked.events
            }
            Some(Party::Guest(guest)) => {
                let Some(happenings) = guest.tick(&mut self.world, &mut self.held) else {
                    log::info!("The host is gone");
                    self.keep_friend();
                    self.leave_game(self.menus(Menu::new));
                    self.explain("THE HOST HAS LEFT THE GAME");
                    return Vec::new();
                };
                if let Some(place) = guest.take_place() {
                    self.pending_place = Some(place);
                    if guest.seed() != self.seed {
                        self.cut_movies();
                    }
                }
                let mut events = Vec::new();
                for happening in happenings {
                    match happening {
                        Happening::Event(event) => events.push(event),
                        Happening::News(news) => self.tell(news),
                        Happening::Talk(index, talk) => {
                            let towner = self.world.towners.get(index);
                            let who = towner.and_then(|t| Townsperson::of(&t.data.name));
                            if let Some(who) = who {
                                self.answer(who, talk);
                            }
                        }
                    }
                }
                events
            }
        }
    }

    /// Shows who came or went, or what somebody has said.
    fn tell(&mut self, news: News) {
        let (who, text) = match news {
            News::Joined(name) => (None, format!("{name} has joined the game")),
            News::Left(name) => (None, format!("{name} has left the game")),
            News::Said(name, text) => (Some(name), text),
        };
        self.chat.add(who, text);
    }

    /// A key went down while the player types in the chat.
    pub(super) fn chat_key(&mut self, key: KeyCode, text: Option<&str>) {
        if let Some(line) = self.chat.key(key, text) {
            self.say(&line);
        }
    }

    /// Says `text` to everybody in the game, if only to the player.
    fn say(&mut self, text: &str) {
        let name = self.hero_name();
        match &mut self.party {
            Some(Party::Host { host, .. }) => host.say(&name, text),
            Some(Party::Guest(guest)) => guest.say(text),
            None => self.chat.add(Some(name), text.to_string()),
        }
    }

    /// Others don't wait while this player sees a loading screen or a movie:
    /// the world goes on behind it, without a sound.
    pub(super) fn play_on_meanwhile(&mut self, elapsed: Duration) {
        if self.party.is_none() {
            return;
        }
        for _ in 0..self.clock.advance(elapsed) {
            for event in self.advance_world() {
                self.react(event);
            }
            self.world.take_sounds();
        }
    }

    // Moving between areas.

    /// All areas of the game, if it is this player's own, with what is needed
    /// to make more.
    pub(super) fn realm(&mut self) -> Option<(Realm<'_>, &mut Assets)> {
        let Some(Party::Host { .. }) = self.party else {
            return None;
        };
        let realm = Realm {
            here: &mut self.world,
            elsewhere: &mut self.visited,
            seed: self.seed,
        };
        Some((realm, &mut self.assets))
    }

    /// Goes where the hero has gone in the host's game.
    pub(super) fn follow_to(&mut self, place: Place) -> Result<(), String> {
        let began = Instant::now();
        self.notice = None;
        self.close_speech();
        let hero = self.world.player.stats.clone();
        let Some(Party::Guest(guest)) = &mut self.party else {
            return Ok(()); // the host has gone meanwhile
        };
        self.world = guest.enter(place, hero, &mut self.assets)?;
        if guest.seed() != self.seed {
            // The host has gone on in a harder game.
            self.seed = guest.seed();
            self.options.seed = self.seed;
            self.shops = Shops::new();
            self.game_menu = None;
            self.menu = None;
        }
        self.show_area(began)
    }

    /// The ending is over: the host is asked whether everybody goes on in a
    /// harder game, and the others wait for that.
    pub(super) fn after_the_ending(&mut self) {
        let next = self.world.quests.difficulty.next();
        if let (Some(party), Some(next)) = (&self.party, next)
            && self.pending_place.is_none()
        {
            let hosts = matches!(party, Party::Host { .. });
            self.keep_friend();
            self.close_speech();
            self.game_menu = None;
            let mut menu = self.menus(Menu::new);
            menu.offer_friends(next, hosts);
            self.menu = Some(menu);
        }
        self.start_music();
    }

    /// Diablo is dead: everybody goes on in town, in a new and harder game.
    pub(super) fn host_harder(&mut self) -> Result<(), String> {
        let Some(difficulty) = self.world.quests.difficulty.next() else {
            return Ok(());
        };
        let mut next = self.new_game_for(self.saved_friend(), difficulty)?;
        next.save_file = self.save_file.clone();
        next.world.play_with_several();
        let Some((realm, _)) = self.realm() else {
            return Ok(());
        };
        let heroes = realm.heroes().map(|(id, hero)| (id, hero.stats.clone()));
        let heroes = heroes.collect();
        let mut realm = Realm {
            here: &mut next.world,
            elsewhere: &mut next.visited,
            seed: next.seed,
        };
        if let Some(Party::Host { host, .. }) = &mut self.party {
            host.go_on(heroes, &mut realm, &mut next.assets)
                .map_err(|e| e.to_string())?;
        }
        next.party = self.party.take();
        next.chat = std::mem::take(&mut self.chat);
        self.enter(next);
        Ok(())
    }

    /// The dead hero begins again in town.
    pub(super) fn revive(&mut self, event_loop: &ActiveEventLoop) {
        match &mut self.party {
            Some(Party::Host { .. }) => {
                self.load_behind(LoadingPicture::Town, Job::Revive, event_loop);
            }
            Some(Party::Guest(guest)) => guest.revive(),
            None => {}
        }
    }

    pub(super) fn revive_host(&mut self) -> Result<(), String> {
        let began = Instant::now();
        let Some((mut realm, assets)) = self.realm() else {
            return Ok(());
        };
        let id = realm.here.hero_id();
        let revived = realm.revive(assets, id).map_err(|e| e.to_string())?;
        if revived {
            self.show_area(began)
        } else {
            Ok(())
        }
    }
}

/// Writes the names of the other heroes in `world` over their heads. `place`
/// knows where on the UI a point of the world is.
pub(super) fn draw_names(
    batch: &mut SpriteBatch,
    font: &Font,
    (world, alpha): (&World, f32),
    show_life: bool,
    place: impl Fn(Vec2) -> (f32, f32),
) {
    for (id, hero) in world.heroes() {
        let seen = world.area == Area::Town || world.vision.is_visible(hero.square());
        if id == world.hero_id() || !seen {
            continue;
        }
        let name = match hero.stats.name.as_str() {
            "" => hero.stats.class.name,
            name => name,
        };
        let feet = hero.interpolated_position(alpha);
        let (x, y) = place(Vec2::new(feet.x, feet.y - OVER_HEAD));
        let at = [x.round(), (y - NAME_HEIGHT).round()];
        font.draw_centered(batch, name, at, TextColor::Gold);
        if show_life && !hero.is_down() {
            let below = (x.round(), y.round() + LIFE_BELOW);
            crate::life_bars::draw_friend(batch, below, hero.life_left());
        }
    }
}

/// The details line of a found game. `hellfire`: the player's own game is
/// Hellfire.
fn about(info: &GameInfo, hellfire: bool) -> String {
    if info.hellfire != hellfire {
        let game = if info.hellfire { "HELLFIRE" } else { "DIABLO" };
        return format!("A GAME OF {game}");
    }
    let class = info.class.data().name.to_uppercase();
    let difficulty = info.difficulty.name().to_uppercase();
    let (level, players) = (info.level, info.players);
    format!("LEVEL {level} {class}, {difficulty}, {players} OF {MAX_HEROES}")
}

/// Writes where others can join, as long as the host is alone.
pub(super) fn draw_address(batch: &mut SpriteBatch, font: &Font, party: Option<&Party>) {
    if let Some(Party::Host { host, address, .. }) = party
        && host.guests() == 0
    {
        let line = format!("Waiting for players. Address: {address}");
        font.draw(batch, &line, ADDRESS, TextColor::White);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::Path;

    use d1_core::character::Class;
    use d1_core::dungeon::Stairs;
    use d1_core::world::Arrival;
    use d1_ui::menu::{MenuEvent, MenuKey, Screen};
    use d1_ui::store::{Keeper, Store};

    use super::*;
    use crate::settings::Settings;

    /// The game in its main menu, without window and sound. `None` without
    /// the game's data.
    pub fn app() -> Option<App> {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        d1_assets::find_diabdat(&assets)?;
        let assets = assets.display().to_string();
        let args = ["--mute", "--assets", &assets].map(String::from);
        let settings = Settings::default();
        let Ok(crate::Command::Run(options)) = crate::parse_args(args, &settings) else {
            panic!("these are right");
        };
        let mut app = App::new(*options).unwrap();
        app.options.saves = None;
        app.menu = Some(app.menus(Menu::new));
        Some(app)
    }

    fn new_hero(class: Class, name: &str) -> HeroChoice {
        HeroChoice::New(class, name.to_string())
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let began = Instant::now();
        while !done() {
            assert!(began.elapsed() < Duration::from_secs(20), "never: {what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn heroes_who_play_with_others_are_kept() {
        let folder = crate::files::tests::test_folder("app-friends");
        let Some(mut app) = app() else { return };
        app.options.saves = Some(folder.clone());
        // Somebody who plays alone takes their things along.
        app.start_game(Class::Rogue, "Ada".to_string(), Difficulty::Normal, false)
            .unwrap();
        app.world.player.stats.inventory.add_gold(900);
        app.save_game().unwrap();
        let alone = folder.read_bytes("single_0.sv").unwrap().unwrap();
        app.leave_game(app.menus(Menu::new));
        assert_eq!(app.saved_friends()[0].file, "single_0.sv");
        assert!(app.host_at(
            0,
            HeroChoice::Saved("single_0.sv".into()),
            Difficulty::Normal
        ));
        assert_eq!(app.world.player.stats.inventory.gold(), 1000);
        assert_eq!(app.save_file.as_deref(), Some("multi_0.sv"));
        let friends = app.saved_friends();
        assert_eq!(friends.len(), 1);
        assert_eq!(friends[0].file, "multi_0.sv");
        let healer = &app.shops.healer;
        assert!(healer.iter().any(|i| i.name == "Scroll of Resurrect"));

        // What happens then stays theirs, even when they leave dead. The
        // game played alone is as it was.
        app.world.player.stats.inventory.add_gold(23);
        app.world.player.stats.life = 0;
        app.world.player.die();
        app.dead = true;
        assert!(app.save_on_leaving());
        app.leave_game(app.menus(Menu::new));
        assert!(folder.read_bytes("single_0.sv").unwrap().unwrap() == alone);
        assert!(app.host_at(
            0,
            HeroChoice::Saved("multi_0.sv".into()),
            Difficulty::Normal
        ));
        let hero = &app.world.player.stats;
        assert_eq!(hero.inventory.gold(), 1023);
        assert_eq!(hero.life, d1_core::character::POINT);
        assert_eq!(app.world.area, Area::Town);
        assert!(!app.world.player.is_down());

        // A new hero of that name is another one.
        app.leave_game(app.menus(Menu::new));
        assert!(app.host_at(0, new_hero(Class::Warrior, "Ada"), Difficulty::Normal));
        assert_eq!(app.save_file.as_deref(), Some("multi_1.sv"));
        assert_eq!(
            (app.saved_friends().len(), app.saved_heroes().len()),
            (2, 1)
        );
        app.party = None;
        std::fs::remove_dir_all(folder.path("")).unwrap();
    }

    #[test]
    fn what_is_closed_fades_away() {
        let Some(mut app) = app() else { return };
        app.start_game(Class::Rogue, "Ada".to_string(), Difficulty::Normal, false)
            .unwrap();
        let moment = Duration::from_millis(50);
        app.shop = Some(Store::new(Keeper::Smith, app.town_view()));
        app.open_game_menu();
        for _ in 0..10 {
            app.animate(moment);
        }
        app.close_shop();
        app.close_game_menu();
        app.animate(moment);
        assert!(app.shop.is_none() && app.game_menu.is_none());
        assert!(app.leaving.shop.is_some() && app.leaving.menu.is_some());
        for _ in 0..10 {
            app.animate(moment);
        }
        assert!(app.leaving.shop.is_none() && app.leaving.menu.is_none());
        // Without animations they are gone at once.
        app.play.animations = false;
        app.open_game_menu();
        app.animate(moment);
        app.close_game_menu();
        app.animate(moment);
        assert!(app.leaving.menu.is_none());
    }

    #[test]
    fn alone_the_player_sees_what_they_say() {
        let Some(mut app) = app() else { return };
        app.start_game(Class::Rogue, "Ada".to_string(), Difficulty::Normal, false)
            .unwrap();
        app.chat.open();
        app.chat_key(KeyCode::KeyH, Some("hi"));
        app.chat_key(KeyCode::Enter, None);
        assert!(app.chat.has(Some("Ada"), "hi") && !app.chat.is_open());
        // The next game begins without it.
        app.leave_game(app.menus(Menu::new));
        assert!(!app.chat.has(Some("Ada"), "hi"));
    }

    #[test]
    fn a_hosted_game_is_found_at_home() {
        let Some(mut host) = app() else { return };
        assert!(host.host_at(0, new_hero(Class::Warrior, "Aidan"), Difficulty::Nightmare));
        // Use a free port, not 6113, so the test works next to a running game.
        let free = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let Some(Party::Host {
            host: door, beacon, ..
        }) = &mut host.party
        else {
            panic!("hosting");
        };
        *beacon = Beacon::open(port);
        let tcp = door.port();
        let mut finder = Finder::start(port).unwrap();
        until("the game is found", || {
            host.tick();
            finder.look();
            !finder.games().is_empty()
        });
        let game = &finder.games()[0];
        assert_eq!(
            (game.address.port(), game.info.hero.as_str()),
            (tcp, "Aidan")
        );
        let seen = about(&game.info, false);
        assert_eq!(seen, "LEVEL 1 WARRIOR, NIGHTMARE, 1 OF 4");
        assert_eq!(about(&game.info, true), "A GAME OF DIABLO");
    }

    #[test]
    fn two_games_play_together() {
        let (Some(mut host), Some(mut guest)) = (app(), app()) else {
            return;
        };
        assert!(host.host_at(0, new_hero(Class::Warrior, "Aidan"), Difficulty::Normal));
        let Some(Party::Host { host: door, .. }) = &host.party else {
            panic!("hosting");
        };
        let address = format!("127.0.0.1:{}", door.port());
        guest.start_joining(new_hero(Class::Rogue, "Moreina"), address.clone());
        let mut entering = None;
        until("the host answers", || {
            host.tick();
            entering = guest.take_answer();
            entering.is_some()
        });
        assert!(guest.enter_game(entering.unwrap()));
        assert!(guest.menu.is_none() && guest.address == address);
        until("both see both", || {
            host.tick();
            guest.tick();
            host.world.heroes().count() == 2 && guest.world.heroes().count() == 2
        });
        assert!(host.chat.has(None, "Moreina has joined the game"));

        // The guest walks, with the host's menu open: the game goes on.
        host.open_game_menu();
        assert!(!host.stands_still() && host.menu_in_front());
        assert!(!host.menu_values().can_save, "that comes later");
        let from = guest.world.player.square();
        guest.order(Order::Steer(1.0, 0.0));
        until("the guest has moved", || {
            host.tick();
            guest.tick();
            let there = host.world.hero(1).unwrap().square();
            there != from && guest.world.player.square() == there
        });

        // The guest goes down, then the host comes after them.
        let both = |host: &mut App, guest: &mut App| {
            host.tick();
            guest.tick();
            if let Some(place) = guest.pending_place.take() {
                guest.follow_to(place).unwrap();
            }
        };
        let below = Area::Dungeon(1);
        let stairs = d1_core::world::TOWN_STAIRS_DOWN;
        host.world.as_hero(1, |world| {
            world.player.jump_to((stairs.0 + 1, stairs.1 + 1));
        });
        guest.order(Order::WalkTo(stairs));
        until("the guest is in the dungeon", || {
            both(&mut host, &mut guest);
            guest.world.area == below
        });
        assert_eq!(host.world.heroes().count(), 1);
        assert_eq!(guest.world.player.stats.deepest_level, 1);
        host.change_area(below, Arrival::Stairs(Stairs::Down))
            .unwrap();
        until("they meet again", || {
            both(&mut host, &mut guest);
            guest.world.heroes().count() == 2 && host.world.heroes().count() == 2
        });
        assert!(guest.world.monsters.len() == host.world.monsters.len());
        assert!(!guest.world.monsters.is_empty());

        // They talk to each other.
        guest.chat.open();
        for letter in ["h", "é"] {
            guest.chat_key(KeyCode::KeyH, Some(letter));
        }
        guest.chat_key(KeyCode::Enter, None);
        assert!(!guest.chat.is_open());
        let heard = |app: &App| app.chat.has(Some("Moreina"), "he");
        until("it is heard", || {
            both(&mut host, &mut guest);
            heard(&host) && heard(&guest)
        });

        // The guest falls and begins again in town.
        host.world.as_hero(1, |world| {
            world.player.stats.life = 0;
            world.player.die();
        });
        until("the guest is asked", || {
            both(&mut host, &mut guest);
            guest.dead
        });
        assert_eq!(guest.menu_values().can_restart, Some(true));
        assert_eq!(host.menu_values().can_restart, Some(false));
        let Some(Party::Guest(line)) = &mut guest.party else {
            panic!("still a guest");
        };
        line.revive();
        until("the guest is in town", || {
            both(&mut host, &mut guest);
            guest.world.area == Area::Town
        });
        assert!(!guest.dead);
        // Then the host does.
        host.world.player.die();
        until("the host is asked", || {
            both(&mut host, &mut guest);
            host.dead
        });
        host.revive_host().unwrap();
        assert!(!host.dead && host.world.area == Area::Town);
        assert_eq!(host.world.heroes().count(), 2);

        // Diablo falls: both have won, and go on together in a harder game.
        for app in [&mut host, &mut guest] {
            app.win();
            app.after_the_ending();
        }
        // The host is asked, the guest waits (and doesn't leave by Enter).
        let press = |app: &mut App, key| app.menu.as_mut().unwrap().key(key);
        assert_eq!(press(&mut guest, MenuKey::Enter), MenuEvent::Nothing);
        assert_eq!(press(&mut guest, MenuKey::Escape), MenuEvent::LeaveFriends);
        assert_eq!(press(&mut host, MenuKey::Enter), MenuEvent::AllGoOn);
        for app in [&mut host, &mut guest] {
            app.play_on_meanwhile(Duration::from_millis(100));
            assert!(app.party.is_some() && app.menu.is_some());
        }
        let old = host.seed;
        host.host_harder().unwrap();
        assert!(host.seed != old && host.menu.is_none());
        until("the guest is in the harder game", || {
            both(&mut host, &mut guest);
            guest.seed == host.seed && guest.world.heroes().count() == 2
        });
        assert!(guest.menu.is_none());
        for app in [&host, &guest] {
            assert_eq!(app.world.area, Area::Town);
            assert_eq!(app.world.quests.difficulty, Difficulty::Nightmare);
            assert_eq!(app.world.player.stats.beaten, Some(Difficulty::Normal));
        }

        // The host goes, the guest is told.
        host.leave_game(host.menus(Menu::new));
        until("the guest is back in the menu", || {
            guest.tick();
            guest.menu.is_some()
        });
        let menu = guest.menu.as_mut().unwrap();
        assert_eq!(menu.screen(), Screen::Message);
        menu.key(MenuKey::Enter);
        assert_eq!(menu.screen(), Screen::Main);
    }
}
