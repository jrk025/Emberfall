//! What the game keeps between runs: the heroes' games and the settings.

use d1_audio::Channel;
use d1_core::character::POINT;
use d1_core::difficulty::Difficulty;
use d1_core::original::{class_of, find_origins};
use d1_core::save::{
    SavedFriend, SavedGame, VERSION, hardest_beaten, is_classic, is_hardcore, saved_difficulty,
};
use d1_core::shop::Shops;
use d1_core::world::{Area, SavedArea, World};

use d1_formats::OriginalHero;
use d1_ui::menu::{HeroLooks, SavedHero};

use super::App;
use super::heroes::{Kept, read_save};
use super::old_files::take_over_old_heroes;
use crate::files::is_for_others;
use crate::settings::{Settings, Volumes, WindowMode};

/// Tells the console why a game can't be saved. Returns what the player is
/// told.
pub(super) fn cannot_save(why: &str) -> &'static str {
    log::error!("the game can't be saved: {why}");
    "THE GAME CANNOT BE SAVED"
}

/// Which list of the menu a hero is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeroKind {
    Alone,
    Classic,
    WithOthers,
}

/// What the menu shows of the hero in `file`, whether they are hardcore,
/// the hardest difficulty they have beaten, and the difficulty of their game.
type ListedHero = (OriginalHero, bool, Option<Difficulty>, Option<Difficulty>);
fn menu_hero(file: String, hero: Result<ListedHero, String>) -> SavedHero {
    let looks = |(hero, hardcore, beaten, difficulty): &ListedHero| -> Result<HeroLooks, String> {
        let class = class_of(hero).ok_or_else(|| format!("a hero of class {}", hero.class))?;
        Ok(HeroLooks {
            class,
            level: i32::from(hero.level),
            stats: hero.stats.map(i32::from),
            hardcore: *hardcore,
            beaten: *beaten,
            difficulty: *difficulty,
        })
    };
    match hero.and_then(|hero| Ok((looks(&hero)?, hero.0.name))) {
        Ok((looks, name)) => SavedHero {
            file,
            looks: Some(looks),
            name,
        },
        Err(e) => {
            log::warn!("{file}: {e}");
            SavedHero {
                name: file.clone(),
                file,
                looks: None,
            }
        }
    }
}

impl App {
    /// The game as it goes into a save.
    pub(super) fn saved_game(&self) -> SavedGame {
        let hero = &self.world.player;
        let mut areas: Vec<SavedArea> = self.visited.values().map(World::save).collect();
        // The map of visited areas has no order of its own.
        areas.sort_by_key(|a| format!("{:?}", a.area));
        areas.insert(0, self.world.save());
        SavedGame {
            version: VERSION,
            classic: self.classic.is_some(),
            seed: self.seed,
            hero: hero.stats.clone(),
            held: self.held.clone(),
            area: self.world.area,
            square: hero.square(),
            facing: hero.facing(),
            spell: self.spell,
            hotkeys: self.hotkeys,
            quests: self.world.quests.clone(),
            shops: self.shops.clone(),
            shop_rng: self.shop_rng.clone(),
            portal_from: self.portal_from,
            areas,
        }
    }

    /// A hero who plays with others: only they are kept, not the game.
    fn saved_friend(&self) -> SavedFriend {
        let mut hero = self.world.player.stats.clone();
        // The dead begin their next game barely alive.
        hero.life = hero.life.max(POINT.min(hero.max_life));
        SavedFriend {
            version: VERSION,
            hero,
            held: self.held.clone(),
            spell: self.spell,
            hotkeys: self.hotkeys,
        }
    }

    /// Saves the hero who plays with others, without a word unless it fails
    /// for the first time.
    pub(super) fn keep_friend(&mut self) {
        if self.party.is_none() || self.menu.is_some() || self.options.saves.is_none() {
            return;
        }
        self.friend_kept = std::time::Instant::now();
        if let Err(e) = self.save_game()
            && !std::mem::replace(&mut self.save_failed, true)
        {
            self.notice = Some((self.world.ticks(), cannot_save(&e)));
        }
    }

    /// Saves the game in the hero's file, over the last save. (With others
    /// only the hero is saved.)
    pub(super) fn save_game(&mut self) -> Result<(), String> {
        find_origins(&mut self.world.player.stats);
        let with_others = self.party.is_some();
        let text = if with_others {
            self.saved_friend().to_text()?
        } else if self.not_saved_here() {
            return Err(
                "not saved here (in the pit, or a hardcore hero away from town)".to_string(),
            );
        } else if self.world.can_be_saved() {
            self.saved_game().to_text()?
        } else {
            return Err("not while the hero is dying or the end plays out".to_string());
        };
        let folder = self.folder()?;
        let file = match &self.save_file {
            Some(file) => file.clone(),
            None => folder.free_save(with_others, self.hellfire())?,
        };
        self.write_hero(&file, &text)?;
        if !with_others {
            log::info!("Saved {}", folder.path(&file).display());
            // The stash is kept with the hero, so the two always agree.
            self.save_stash()?;
        }
        self.save_file = Some(file);
        self.save_failed = false;
        Ok(())
    }

    /// Diablo is dead: the hero has beaten this difficulty, and the next one
    /// opens. Alone, they are saved at the start of a new game on it (the
    /// original also begins again after the end), and after the ending they
    /// are asked whether to go on to the next difficulty.
    pub(super) fn win(&mut self) {
        let difficulty = self.world.quests.difficulty;
        let hero = &mut self.world.player.stats;
        hero.beaten = hero.beaten.max(Some(difficulty));
        if self.party.is_some() {
            return;
        }
        let saved = self
            .new_game_for(self.saved_friend(), difficulty)
            .and_then(|mut next| {
                next.world.quests.rules = self.world.quests.rules;
                next.classic = self.classic;
                next.save_file = self.save_file.clone();
                next.save_game()?;
                Ok(next.save_file)
            });
        match saved {
            Ok(file) => {
                self.save_file = file.clone();
                if let Err(e) = self.save_stash() {
                    log::error!("the stash can't be saved: {e}");
                }
                // The original has only the normal difficulty alone.
                let next = difficulty.next().filter(|_| self.classic.is_none());
                self.go_on = file.zip(next);
            }
            Err(e) => {
                cannot_save(&e);
            }
        }
    }

    /// True where the game isn't saved: in the pit, and for a hardcore
    /// hero anywhere but town.
    pub(super) fn not_saved_here(&self) -> bool {
        let hardcore_away = self.world.player.stats.hardcore && self.world.area != Area::Town;
        hardcore_away || self.world.area == Area::Pit
    }

    /// When a hardcore hero dies: deletes their save file.
    pub(super) fn bury_hardcore_hero(&mut self) {
        if !self.world.player.stats.hardcore || self.party.is_some() {
            return;
        }
        if let Some(file) = self.save_file.take() {
            self.delete_hero(&file);
        }
        self.notice = Some((self.world.ticks(), "THE HERO IS GONE FOR GOOD"));
    }

    /// Goes back to the hero's last save. If it can't be read, the game goes
    /// on as it is.
    pub(super) fn load_game(&mut self) -> Result<(), String> {
        match self.save_file.clone() {
            Some(file) => self.load_hero_file(file),
            None => Err("this hero has no saved game".to_string()),
        }
    }

    /// The heroes of this `kind`, the last played first.
    fn heroes_in_files(&self, kind: HeroKind) -> Vec<SavedHero> {
        let Ok(folder) = self.folder() else {
            return Vec::new();
        };
        let read = |file: String| {
            let save = read_save(folder, &file);
            // Nobody knows who is in a damaged file: it is listed where its
            // name belongs.
            let with_others = match &save {
                Ok(save) => save.with_others,
                Err(_) => is_for_others(&file),
            };
            let ours = save.as_ref().ok().and_then(|save| save.ours.as_ref());
            let theirs = match ours {
                _ if with_others => HeroKind::WithOthers,
                Some(ours) if is_classic(&ours.text) => HeroKind::Classic,
                _ => HeroKind::Alone,
            };
            let hero = save.map(|save| {
                let ours = save.ours.as_ref();
                let hardcore = ours.is_some_and(|ours| is_hardcore(&ours.text));
                let beaten = ours.and_then(|ours| hardest_beaten(&ours.text));
                // A game only the original saved is a Normal one.
                let difficulty =
                    ours.map_or(Difficulty::Normal, |ours| saved_difficulty(&ours.text));
                // A classic game is always a Normal one: nothing to tell.
                let difficulty = (kind != HeroKind::Classic).then_some(difficulty);
                (save.hero, hardcore, beaten, difficulty)
            });
            (theirs == kind).then(|| menu_hero(file, hero))
        };
        let saves = folder.saves(self.hellfire());
        saves.into_iter().filter_map(read).collect()
    }

    /// The saved heroes for the main menu's list.
    pub(super) fn saved_heroes(&self) -> Vec<SavedHero> {
        self.heroes_in_files(HeroKind::Alone)
    }

    /// The heroes of classic games: they only play those.
    pub(super) fn classic_heroes(&self) -> Vec<SavedHero> {
        self.heroes_in_files(HeroKind::Classic)
    }

    /// The heroes for playing with others: those who have done so, and then
    /// those who have only played alone (hardcore heroes only play alone).
    pub(super) fn saved_friends(&self) -> Vec<SavedHero> {
        let mut friends = self.heroes_in_files(HeroKind::WithOthers);
        let who = |hero: &SavedHero| (hero.name.clone(), hero.looks.as_ref().map(|l| l.class));
        let known: Vec<_> = friends.iter().map(who).collect();
        let hardcore = |hero: &SavedHero| hero.looks.as_ref().is_some_and(|l| l.hardcore);
        let alone = self
            .saved_heroes()
            .into_iter()
            .filter(|hero| !hardcore(hero));
        friends.extend(alone.filter(|hero| !known.contains(&who(hero))));
        friends
    }

    /// A new game from the beginning with the hero saved in `file`, with all
    /// they have. The old game stays saved until this one is.
    pub(super) fn start_over(
        &mut self,
        file: String,
        difficulty: Difficulty,
    ) -> Result<(), String> {
        let mut next = self.new_game_with(&file, difficulty)?;
        next.world.quests.rules = self.next_rules;
        next.save_file = Some(file);
        self.play_game(next)
    }

    /// A new game, not kept anywhere yet, with the hero saved in `file`.
    pub(super) fn new_game_with(&self, file: &str, difficulty: Difficulty) -> Result<App, String> {
        self.new_game_for(self.read_hero(file)?.alone(), difficulty)
    }

    /// A new game to play with others, with the hero in `file`. (They get a
    /// file of their own for that: the game they play alone stays as it is.)
    pub(super) fn new_game_with_friends(
        &self,
        file: &str,
        difficulty: Difficulty,
    ) -> Result<App, String> {
        let hero = self.read_hero(file)?;
        let with_others = read_save(self.folder()?, file)?.with_others;
        let mut next = self.new_game_for(hero.alone(), difficulty)?;
        next.save_file = with_others.then(|| file.to_string());
        Ok(next)
    }

    pub(super) fn new_game_for(
        &self,
        game: SavedFriend,
        difficulty: Difficulty,
    ) -> Result<App, String> {
        let mut next = self.new_game(game.hero.class.class, difficulty)?;
        next.world.player.stats = game.hero;
        next.world.player.stats.hellfire = self.hellfire();
        next.world.player.stats.begin_again();
        find_origins(&mut next.world.player.stats);
        next.held = game.held;
        next.spell = game.spell;
        next.hotkeys = game.hotkeys;
        // The shops were stocked for a beginner.
        next.shops = Shops::new();
        next.arrived();
        Ok(next)
    }

    /// Deletes a hero, as the player has asked for and confirmed.
    pub(super) fn delete_hero(&mut self, file: &str) {
        if let Some(folder) = &self.options.saves {
            match folder.delete(file) {
                Ok(()) => log::info!("Deleted {}", folder.path(file).display()),
                Err(e) => log::error!("{}: {e}", folder.path(file).display()),
            }
        }
        self.list_heroes_again();
    }

    /// Sees to it that the heroes we kept in another way before are listed too.
    pub(super) fn take_over_old_heroes(&self) {
        if let Some(folder) = &self.options.saves {
            take_over_old_heroes(folder);
        }
    }

    /// Tells the menus who is there now.
    pub(super) fn list_heroes_again(&mut self) {
        self.take_over_old_heroes();
        let (heroes, friends) = (self.saved_heroes(), self.saved_friends());
        let classics = self.classic_heroes();
        if let Some(menu) = &mut self.menu {
            menu.set_classics(classics);
            menu.set_heroes(heroes, friends);
        }
    }

    /// Plays the game saved in `file`.
    pub(super) fn load_hero_file(&mut self, file: String) -> Result<(), String> {
        let game = match self.read_hero(&file)? {
            Kept::Game(game) => *game,
            Kept::Original(hero) => {
                let mut next = self.begin_with(*hero)?;
                log::info!("{} of {file} begins here", next.world.player.stats.name);
                next.save_file = Some(file);
                return self.play_game(next);
            }
            Kept::Friend(_) => return self.start_over(file, Difficulty::Normal),
        };
        let path = file.clone();
        let mut next = self.new_game(game.hero.class.class, game.quests.difficulty)?;
        next.visited.clear();
        let mut here = None;
        for area in game.areas {
            let at = area.area;
            let world = World::restore(&mut next.assets, area, game.seed, &game.quests)
                .map_err(|e| format!("{path}: {e}"))?;
            if at == game.area {
                here = Some(world);
            } else {
                next.visited.insert(at, world);
            }
        }
        let name = game.area.name();
        next.world =
            here.ok_or_else(|| format!("{path}: {name}, where the hero is, is missing"))?;
        next.world.put_hero(game.hero, game.square, game.facing);
        next.options.seed = game.seed;
        next.seed = game.seed;
        next.held = game.held;
        next.spell = game.spell;
        next.hotkeys = game.hotkeys;
        next.shops = game.shops;
        next.shop_rng = game.shop_rng;
        next.portal_from = game.portal_from;
        next.save_file = Some(file);
        let start = next.world.player.interpolated_position(1.0);
        next.camera = super::Camera::new(start);
        next.sandbox_origin = start - next.sandbox.size * 0.5;
        log::info!("Loaded {path}: {name}");
        self.play_game(next)
    }

    /// Saves the game when the player leaves, if the hero is alive and the
    /// game is kept (one started from the command line only after a manual
    /// save). Returns false if saving failed, so the player can be told; a
    /// second try lets them leave anyway.
    pub(super) fn save_on_leaving(&mut self) -> bool {
        let kept = self.menu.is_none() && self.save_file.is_some();
        // Hardcore in the dungeon, or in the pit: no saving, the last town
        // save stays.
        if !kept || !(self.party.is_some() || self.world.can_be_saved()) || self.not_saved_here() {
            return true;
        }
        let Err(e) = self.save_game() else {
            return true;
        };
        let said = cannot_save(&e);
        if self.save_failed {
            return true;
        }
        self.save_failed = true;
        self.hide_game_menu();
        self.paused = false;
        self.notice = Some((self.world.ticks(), said));
        false
    }

    /// Sets the sound as loud as the settings file says.
    pub(super) fn set_volumes(&mut self) {
        let Volumes {
            music,
            effects,
            voices,
        } = self.options.kept.volumes;
        if let Some(audio) = &mut self.audio {
            audio.set_volume(Channel::Music, music);
            audio.set_volume(Channel::Effects, effects);
            audio.set_volume(Channel::Voices, voices);
        }
    }

    /// Writes the settings file if something in it has changed.
    pub(super) fn save_settings(&mut self) {
        let Some(folder) = &self.options.saves else {
            return;
        };
        let kept = &self.options.kept;
        let (mut display, mut play) = (self.settings.clone(), self.play.clone());
        if let Some(classic) = self.classic {
            classic.end(&mut display, &mut play);
        }
        let now = Settings {
            display: display.to_keep(&self.options.settings, &kept.display),
            play,
            address: self.address.clone(),
            hellfire: self.options.keep_game.unwrap_or(kept.hellfire),
            no_update_check: kept.no_update_check,
            developer: kept.developer,
            // Without sound there is nothing to ask.
            volumes: self.audio.as_ref().map_or(kept.volumes, |audio| Volumes {
                music: audio.volume(Channel::Music),
                effects: audio.volume(Channel::Effects),
                voices: audio.volume(Channel::Voices),
            }),
        };
        if now != *kept {
            if let Err(e) = now.save(folder) {
                log::warn!("the settings can't be saved: {e}");
            }
            self.options.kept = now;
            self.options.settings = display;
        }
    }

    /// Remembers the size the player gave the window.
    pub(super) fn window_resized(&mut self, size: (u32, u32)) {
        let Some(window) = self.graphics.as_ref().and_then(|g| g.window.as_ref()) else {
            return;
        };
        let minimized = size.0 == 0 || size.1 == 0;
        if self.settings.window_mode == WindowMode::Windowed
            && window.fullscreen().is_none()
            && !minimized
            && !window.is_maximized()
        {
            self.settings.windowed_size = size;
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::Path;

    use d1_core::character::Class;
    use d1_core::dungeon::Stairs;
    use d1_core::item::Item;
    use d1_core::spell::{Source, Spell};
    use d1_core::world::{Area, Arrival};

    use super::*;
    use crate::files::SaveFolder;
    use crate::files::tests::test_folder;

    /// The game without window and sound, with its saves in `folder`.
    /// `None` without the game's data (for example on CI).
    pub fn app(folder: &SaveFolder, more: &[&str]) -> Option<App> {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        d1_assets::find_diabdat(&assets)?;
        let paths = [assets, folder.path("")].map(|p| p.display().to_string());
        let args = ["--mute", "--assets", &paths[0], "--saves", &paths[1]];
        let args = args.iter().chain(more).map(|a| a.to_string());
        match crate::parse_args(args, &Settings::default()) {
            Ok(crate::Command::Run(options)) => Some(App::new(*options).unwrap()),
            other => panic!("{other:?}"),
        }
    }

    /// Removes the test's folder (if anything was written there).
    pub fn clean_up(folder: &SaveFolder) {
        let dir = folder.path("");
        if dir.exists() {
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn the_launcher_opens_first_and_then_the_chosen_game() {
        use d1_ui::menu::Screen;
        let folder = test_folder("launcher");
        let Some(mut app) = app(&folder, &[]) else {
            return;
        };
        let screen = |app: &App| app.menu.as_ref().map(|m| m.screen());
        assert_eq!(screen(&app), Some(Screen::Launcher));
        assert!(app.is_launcher());
        let dir = app.options.assets_dir.clone().unwrap();
        if d1_assets::find_hellfire(&dir).is_some() {
            let hellfire = app.hellfire();
            app.open_other_game().unwrap();
            assert_ne!(app.hellfire(), hellfire);
            assert_eq!(screen(&app), Some(Screen::Title), "its own title");
        }
        // Chosen on the command line (as the launcher starts it): no launcher.
        drop(app);
        let Some(chosen) = self::app(&folder, &["--diablo"]) else {
            return;
        };
        assert_eq!(screen(&chosen), Some(Screen::Title));
        clean_up(&folder);
    }

    #[test]
    fn every_hellfire_level_fits_in_the_atlas() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let Ok(gpu) = d1_render::Gpu::without_window() else {
            return; // no graphics card here
        };
        if d1_assets::find_hellfire(&assets).is_none() {
            return;
        }
        let folder = test_folder("atlas");
        let mut app = app(&folder, &["--hellfire", "--level", "20", "--seed", "1"]).unwrap();
        let mut g = app.load_graphics(None, gpu).unwrap();
        let quests = app.world.quests.clone();
        for depth in 1..=24 {
            let area = d1_core::world::Area::Dungeon(depth);
            let arrival = d1_core::world::Arrival::Start;
            let world = World::load_with(&mut app.assets, area, arrival, 1, &quests).unwrap();
            let loaded = g.load_area(&mut app.assets, &world, 1.0);
            assert_eq!(loaded, Ok(()), "level {depth}");
        }
        clean_up(&folder);
    }

    #[test]
    fn hellfire_has_heroes_and_files_of_its_own() {
        let folder = test_folder("hellfire");
        let Some(mut app) = app(&folder, &[]) else {
            return;
        };
        app.start_game(Class::Warrior, "Ada".to_string(), Difficulty::Normal, false)
            .unwrap();
        let dir = app.options.assets_dir.clone().unwrap();
        if d1_assets::find_hellfire(&dir).is_none() {
            return clean_up(&folder);
        }
        app.leave_game(app.menus(d1_ui::menu::Menu::new));
        app.open_other_game().unwrap();
        assert!(app.hellfire() && app.menu.is_some());
        assert!(app.saved_heroes().is_empty());
        assert!(Settings::load(&folder).hellfire, "also the next time");
        app.start_game(Class::Monk, "Ben".to_string(), Difficulty::Normal, false)
            .unwrap();
        assert_eq!(app.save_file.as_deref(), Some("single_0.hsv"));
        assert!(folder.path("single_0.sv").exists());
        let staff = app.world.player.stats.inventory.clone();
        assert!(staff.body(d1_core::inventory::BodySlot::LeftHand).is_some());
        app.load_game().unwrap();
        assert!(app.hellfire() && app.world.quests.hellfire);
        assert!(app.world.player.stats.hellfire);
        assert_eq!(app.world.player.stats.inventory, staff);
        let heroes = app.saved_heroes();
        let looks = heroes[0].looks.as_ref().unwrap();
        assert_eq!((heroes.len(), looks.class), (1, Class::Monk));
        // And back.
        app.open_other_game().unwrap();
        assert!(!app.hellfire() && !Settings::load(&folder).hellfire);
        assert_eq!(app.saved_heroes()[0].name, "Ada");
        clean_up(&folder);
    }

    #[test]
    fn a_hero_comes_back_as_saved() {
        let folder = test_folder("app");
        let Some(mut app) = app(&folder, &[]) else {
            return;
        };
        app.start_game(
            Class::Sorcerer,
            "Ada".to_string(),
            Difficulty::Normal,
            false,
        )
        .unwrap();
        assert_eq!(app.save_file.as_deref(), Some("single_0.sv"));
        assert!(folder.path("single_0.sv").exists(), "saved at the start");

        // Down two levels, with something to remember everywhere.
        for depth in [1, 2] {
            let area = Area::Dungeon(depth);
            app.change_area(area, Arrival::Stairs(Stairs::Down))
                .unwrap();
            app.world.open_all_doors();
        }
        app.world.player.stats.inventory.add_gold(1234);
        app.hotkeys[2] = Some((Spell::Firebolt, Source::Known));
        app.held = Some(Item::gold(50));

        app.save_game().unwrap();
        let saved = app.saved_game().to_text().unwrap();
        assert_eq!(app.visited.len(), 2);

        // Whatever happens next is undone by loading.
        app.change_area(Area::Town, Arrival::Start).unwrap();
        app.held = None;
        app.hotkeys = Default::default();
        app.dead = true;
        app.load_game().unwrap();
        assert!(app.saved_game().to_text().unwrap() == saved, "differs");
        assert_eq!(app.world.area, Area::Dungeon(2));
        assert!(!app.dead);

        // Another hero of the same name doesn't touch this one's game.
        app.start_game(Class::Rogue, "Ada".to_string(), Difficulty::Normal, false)
            .unwrap();
        assert_eq!(app.save_file.as_deref(), Some("single_1.sv"));
        let first = read_save(&folder, "single_0.sv").unwrap().ours.unwrap();
        assert!(first.text == saved, "the first hero's game was changed");
        clean_up(&folder);
    }

    #[test]
    fn beating_diablo_opens_the_next_difficulty() {
        let folder = test_folder("app-victory");
        let Some(mut app) = app(&folder, &[]) else {
            return;
        };
        app.start_game(Class::Warrior, "Vic".to_string(), Difficulty::Normal, false)
            .unwrap();
        app.change_area(Area::Dungeon(16), Arrival::Stairs(Stairs::Down))
            .unwrap();
        app.world.player.stats.inventory.add_gold(777);
        let gold = app.world.player.stats.inventory.gold();
        app.win();
        // Saved at the start of a new game, with the win and all they have.
        let vic = app
            .saved_heroes()
            .into_iter()
            .find(|h| h.name == "Vic")
            .unwrap();
        let looks = vic.looks.unwrap();
        assert_eq!(looks.beaten, Some(Difficulty::Normal));
        // The list says which difficulty the saved game is on.
        assert_eq!(looks.difficulty, Some(Difficulty::Normal));
        assert_eq!(
            app.go_on,
            Some(("single_0.sv".to_string(), Difficulty::Nightmare))
        );
        app.start_over("single_0.sv".to_string(), Difficulty::Nightmare)
            .unwrap();
        let hero = &app.world.player.stats;
        assert_eq!(
            (hero.beaten, hero.inventory.gold()),
            (Some(Difficulty::Normal), gold)
        );
        assert_eq!(app.world.quests.difficulty, Difficulty::Nightmare);
        app.save_game().unwrap();
        let vic = app
            .saved_heroes()
            .into_iter()
            .find(|h| h.name == "Vic")
            .unwrap();
        assert_eq!(vic.looks.unwrap().difficulty, Some(Difficulty::Nightmare));
        clean_up(&folder);
    }

    #[test]
    fn the_menu_lists_heroes_and_starts_them_over() {
        let folder = test_folder("app-heroes");
        let Some(mut app) = app(&folder, &[]) else {
            return;
        };
        assert!(app.saved_heroes().is_empty());
        app.start_game(Class::Rogue, "Ida".to_string(), Difficulty::Normal, false)
            .unwrap();
        let seed = app.seed;
        let hero = &mut app.world.player.stats;
        hero.inventory.add_gold(500);
        hero.kills.add("zombie");
        hero.level = 12;
        let gold = hero.inventory.gold();
        app.change_area(Area::Dungeon(1), Arrival::Stairs(Stairs::Down))
            .unwrap();
        app.save_game().unwrap();
        folder.write("single_7.sv", "no archive").unwrap();

        let heroes = app.saved_heroes();
        assert_eq!(heroes.len(), 2);
        let ida = heroes.iter().find(|h| h.name == "Ida").unwrap();
        let looks = ida.looks.as_ref().unwrap();
        assert_eq!((looks.class, looks.level), (Class::Rogue, 12));
        let broken = heroes.iter().find(|h| h.name == "single_7.sv").unwrap();
        assert!(broken.looks.is_none());

        app.start_over("single_0.sv".to_string(), Difficulty::Nightmare)
            .unwrap();
        assert_ne!(app.seed, seed, "another dungeon");
        assert_eq!(app.world.area, Area::Town);
        assert!(app.visited.is_empty());
        let hero = &app.world.player.stats;
        assert_eq!((hero.level, hero.inventory.gold()), (12, gold));
        assert_eq!((hero.deepest_level, hero.kills.of("zombie")), (0, 0));
        // A game stays as hard as it began, wherever the hero goes.
        assert_eq!(app.world.quests.difficulty, Difficulty::Nightmare);
        app.change_area(Area::Dungeon(1), Arrival::Stairs(Stairs::Down))
            .unwrap();
        let first = app.world.monsters.values().next().unwrap();
        assert_eq!(first.difficulty(), Difficulty::Nightmare);
        assert!(first.level() > 15);
        // Until it is saved, the old game is still there.
        app.load_game().unwrap();
        assert_eq!(app.seed, seed);
        assert_eq!(app.world.quests.difficulty, Difficulty::Normal);
        app.start_over("single_0.sv".to_string(), Difficulty::Hell)
            .unwrap();
        app.world.player.stats.kills.add("zombie");
        app.save_game().unwrap();
        app.load_game().unwrap();
        assert_eq!(app.world.quests.difficulty, Difficulty::Hell);
        assert_eq!(app.world.player.stats.kills.of("zombie"), 1);

        app.delete_hero("single_0.sv");
        assert!(!folder.path("single_0.sv").exists());
        assert_eq!(app.saved_heroes().len(), 1);
        clean_up(&folder);
    }

    #[test]
    fn a_hardcore_hero_is_saved_only_in_town_and_dies_for_good() {
        let folder = test_folder("app-hardcore");
        let Some(mut app) = app(&folder, &[]) else {
            return;
        };
        app.start_game(Class::Warrior, "Hal".to_string(), Difficulty::Normal, true)
            .unwrap();
        assert!(folder.path("single_0.sv").exists(), "saved in town");
        assert!(app.saved_heroes()[0].looks.as_ref().unwrap().hardcore);
        assert!(app.saved_friends().is_empty(), "they only play alone");
        let gold = app.world.player.stats.inventory.gold();

        app.change_area(Area::Dungeon(1), Arrival::Stairs(Stairs::Down))
            .unwrap();
        app.world.player.stats.inventory.add_gold(500);
        assert!(!app.menu_values().can_save);
        assert!(app.save_game().is_err());
        assert!(app.save_on_leaving(), "leaves, without saving");
        app.load_game().unwrap();
        assert_eq!(app.world.area, Area::Town, "back to the save in town");
        assert_eq!(app.world.player.stats.inventory.gold(), gold);
        assert!(app.world.player.stats.hardcore);
        assert!(app.menu_values().can_save);

        app.react(d1_core::world::WorldEvent::PlayerDied);
        assert!(!folder.path("single_0.sv").exists());
        assert!(app.save_file.is_none() && !app.menu_values().can_load);
        assert!(app.saved_heroes().is_empty());
        clean_up(&folder);
    }

    #[test]
    fn a_classic_game_has_nothing_of_ours_and_leaves_no_trace() {
        let folder = test_folder("app-classic");
        let Some(mut app) = app(&folder, &[]) else {
            return;
        };
        let ours = |app: &App| {
            let who = |t: &d1_core::towners::Towner| t.data.name.starts_with("Grave");
            let keeper = app.world.towners.iter().any(who);
            let chest = (app.world.objects.iter()).any(|o| o.what == d1_core::object::What::Stash);
            assert_eq!(keeper, chest);
            chest
        };
        let before = (app.settings.clone(), app.play.clone());
        app.set_classic(true);
        app.start_game(Class::Warrior, "Al".to_string(), Difficulty::Normal, false)
            .unwrap();
        assert!(!ours(&app) && !app.play.auto_gold && !app.settings.smooth_light);
        // Down, back up and loaded again: still nothing.
        app.change_area(Area::Dungeon(1), Arrival::Stairs(Stairs::Down))
            .unwrap();
        app.save_game().unwrap();
        app.load_game().unwrap();
        app.change_area(Area::Town, Arrival::Stairs(Stairs::Up))
            .unwrap();
        assert!(!ours(&app) && app.classic.is_some());
        // The settings file never hears of it.
        app.save_settings();
        assert_eq!(crate::settings::Settings::load(&folder).play, before.1);
        app.save_game().unwrap();
        app.leave_game(app.menus(d1_ui::menu::Menu::new));
        assert_eq!((app.settings.clone(), app.play.clone()), before);
        // They are only in the list of classic games, without a difficulty.
        assert!(app.saved_heroes().is_empty() && app.saved_friends().is_empty());
        let classics = app.classic_heroes();
        assert_eq!(classics.len(), 1);
        assert_eq!(classics[0].looks.as_ref().unwrap().difficulty, None);
        app.start_game(Class::Rogue, "Bo".to_string(), Difficulty::Normal, false)
            .unwrap();
        assert!(ours(&app));
        let names = |heroes: Vec<SavedHero>| heroes.into_iter().map(|h| h.name).collect::<Vec<_>>();
        assert_eq!(names(app.saved_heroes()), ["Bo"]);
        assert_eq!(names(app.classic_heroes()), ["Al"]);
        clean_up(&folder);
    }

    #[test]
    fn a_damaged_save_leaves_the_game_alone() {
        let folder = test_folder("app-damaged");
        let Some(mut app) = app(&folder, &[]) else {
            return;
        };
        app.start_game(Class::Warrior, "Bo".to_string(), Difficulty::Normal, false)
            .unwrap();
        folder.write("single_0.sv", "no archive").unwrap();
        assert!(app.load_game().is_err());
        assert_eq!(app.world.player.stats.name, "Bo");
        clean_up(&folder);
    }

    #[test]
    fn leaving_saves_only_games_that_are_kept() {
        let folder = test_folder("app-leaving");
        let Some(mut app) = app(&folder, &["--level", "1"]) else {
            return;
        };
        assert!(app.save_on_leaving());
        assert!(!folder.path("").exists(), "a game for trying things out");
        app.save_game().unwrap();
        assert_eq!(app.save_file.as_deref(), Some("single_0.sv"));
        app.world.player.stats.inventory.add_gold(77);
        assert!(app.save_on_leaving());
        let ours = read_save(&folder, "single_0.sv").unwrap().ours.unwrap();
        assert!(
            ours.text == app.saved_game().to_text().unwrap(),
            "not the latest"
        );

        // Something is in the way: the player is told once.
        std::fs::create_dir(folder.path("single_0.sv.new")).unwrap();
        assert!(!app.save_on_leaving());
        assert!(app.notice.is_some());
        assert!(app.save_on_leaving(), "then they may go");
        clean_up(&folder);
    }
}
