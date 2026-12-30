//! Hero files. They use the original's save format (see
//! `docs/mechanics/original-saves.md`), so a hero works here, in the
//! original and in DevilutionX. Our extra data is stored in the same file
//! (`docs/save-format.md`).

use d1_core::item::Item;
use d1_core::original::{bring_over, come_back, difficulty_of, go_on_with, hand_over};
use d1_core::save::{SavedFriend, SavedGame, VERSION};
use d1_core::shop::Shops;
use d1_formats::{OriginalHero, OriginalSave};
use d1_ui::menu::Screen;

use super::App;
use crate::files::SaveFolder;

/// What there is of a hero in their file.
pub(super) enum Kept {
    /// They play alone, in this game.
    Game(Box<SavedGame>),
    /// They play with others.
    Friend(Box<SavedFriend>),
    /// They have never been played here.
    Original(Box<OriginalHero>),
}

impl Kept {
    /// What is in the file with `bytes`.
    fn read(bytes: &[u8]) -> Result<Kept, String> {
        let save = OriginalSave::read(bytes).map_err(|e| e.to_string())?;
        let as_left = save.as_we_left_it();
        let Some(ours) = save.ours else {
            return Ok(Kept::Original(Box::new(save.hero)));
        };
        // Whoever has played elsewhere since goes on here with what they got.
        let catch_up = |hero: &mut _, held: &mut Option<Item>| {
            if !as_left {
                let (back, lost) = come_back(hero, held.as_ref(), &save.hero);
                say_what_is_lost(&back.name, lost);
                (*hero, *held) = (back, None);
            }
        };
        if save.with_others {
            let mut friend = SavedFriend::from_text(&ours.text)?;
            catch_up(&mut friend.hero, &mut friend.held);
            return Ok(Kept::Friend(Box::new(friend)));
        }
        let mut game = SavedGame::from_text(&ours.text)?;
        catch_up(&mut game.hero, &mut game.held);
        Ok(Kept::Game(Box::new(game)))
    }

    /// Only the hero, for a new game.
    pub(super) fn alone(self) -> SavedFriend {
        match self {
            Kept::Game(game) => SavedFriend {
                version: VERSION,
                hero: game.hero,
                held: game.held,
                spell: game.spell,
                hotkeys: game.hotkeys,
            },
            Kept::Friend(friend) => *friend,
            Kept::Original(hero) => {
                let (character, lost) = bring_over(&hero);
                say_what_is_lost(&hero.name, lost);
                SavedFriend {
                    version: VERSION,
                    hero: character,
                    held: None,
                    spell: None,
                    hotkeys: Default::default(),
                }
            }
        }
    }
}

fn say_what_is_lost(name: &str, lost: usize) {
    if lost > 0 {
        log::warn!("{lost} things of {name} couldn't come along");
    }
}

/// Reads the saved game `file`, whoever has made it.
pub(super) fn read_save(folder: &SaveFolder, file: &str) -> Result<OriginalSave, String> {
    let bytes = bytes_of(folder, file)?;
    OriginalSave::read(&bytes).map_err(|e| format!("{}: {e}", folder.path(file).display()))
}

fn bytes_of(folder: &SaveFolder, file: &str) -> Result<Vec<u8>, String> {
    let path = folder.path(file).display().to_string();
    let bytes = folder.read_bytes(file).map_err(|e| format!("{path}: {e}"));
    bytes?.ok_or_else(|| format!("{path} is gone"))
}

/// Writes a hero with our extra data `text` into `file`. Anything another
/// program saved in the file is kept.
pub(super) fn write_save(
    folder: &SaveFolder,
    file: &str,
    with_others: bool,
    (hero, lost): (OriginalHero, usize),
    text: &str,
) -> Result<(), String> {
    let path = folder.path(file).display().to_string();
    let failed = |e: std::io::Error| format!("{path}: {e}");
    let bytes = hero.to_save(with_others, Some(text));
    // What can't be read here can't be read there.
    let written = OriginalSave::read(&bytes).map_err(|e| format!("{path}: {e}"))?;
    if !written.as_we_left_it() {
        return Err(format!("{path}: this hero can't be kept"));
    }
    if let Some(old) = folder.read_bytes(file).map_err(failed)?
        && !OriginalSave::read(&old).is_ok_and(|old| old.as_we_left_it())
    {
        let copy = folder.back_up(file).map_err(failed)?;
        log::info!("{path} was saved by another program; a copy is in {copy}");
    }
    folder.write(file, bytes).map_err(failed)?;
    if lost > 0 {
        let name = &hero.name;
        log::debug!("{lost} things of {name} are only there in our game");
    }
    Ok(())
}

impl App {
    /// Writes the player's hero with all that is ours, `text`, into `file`.
    pub(super) fn write_hero(&self, file: &str, text: &str) -> Result<(), String> {
        let hero = hand_over(&self.world.player.stats, self.held.as_ref());
        write_save(self.folder()?, file, self.party.is_some(), hero, text)
    }

    /// Where the saved games are.
    pub(super) fn folder(&self) -> Result<&SaveFolder, String> {
        let folder = self.options.saves.as_ref();
        folder.ok_or_else(|| "there is no folder for saved games".to_string())
    }

    /// What is in the hero's file `file`.
    pub(super) fn read_hero(&self, file: &str) -> Result<Kept, String> {
        let folder = self.folder()?;
        let bytes = bytes_of(folder, file)?;
        Kept::read(&bytes).map_err(|e| format!("{}: {e}", folder.path(file).display()))
    }

    /// A game of ours for `hero`, who has only played the original: their story
    /// goes on if there is one.
    pub(super) fn begin_with(&self, hero: OriginalHero) -> Result<App, String> {
        let story = hero.game.clone();
        let difficulty = story.as_ref().map(difficulty_of).unwrap_or_default();
        let alone = Kept::Original(Box::new(hero)).alone();
        let mut game = self.new_game_for(alone, difficulty)?;
        if let Some(story) = &story {
            let world = &mut game.world;
            go_on_with(story, &mut world.quests, &mut world.player.stats);
            // What the shops sell depends on how deep the hero has been.
            game.shops = Shops::new();
            game.arrived();
        }
        Ok(game)
    }

    /// The player is back at our window. If the menus are open, they may have
    /// played the original meanwhile.
    pub(super) fn look_for_heroes(&mut self) {
        let menu = self.menu.as_ref();
        let listed = menu.is_some_and(|m| matches!(m.screen(), Screen::Main | Screen::Heroes));
        if listed && !self.in_interlude() {
            self.list_heroes_again();
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::io::Cursor;

    use d1_formats::{OriginalGame, OriginalItem, OriginalThing};
    use d1_mpq::Archive;

    use super::*;
    use crate::app::keeping::tests::{app, clean_up};
    use crate::files::tests::test_folder;

    /// Somebody with a club and 250 gold, and `experience`.
    pub fn original(name: &str, experience: u32) -> OriginalHero {
        let club = OriginalItem {
            seed: 1,
            made: 0,
            number: 3,
            identified: false,
            durability: (11, 20),
            charges: (0, 0),
            gold: 0,
        };
        let gold = OriginalItem {
            number: 0,
            gold: 250,
            ..club
        };
        OriginalHero {
            hellfire: false,
            reflections: 0,
            name: name.to_string(),
            class: 0,
            stats: [30, 10, 20, 25],
            level: 5,
            stat_points: 2,
            experience,
            life: (4480, 4480),
            mana: (640, 640),
            spell_levels: vec![0; 36],
            learned: 0,
            body: vec![None, None, None, None, Some(club), None, None],
            inventory: vec![OriginalThing {
                cell: (0, 3),
                size: (1, 1),
                item: gold,
            }],
            belt: vec![None; 8],
            game: None,
            fingerprint: 0,
        }
    }

    /// What the original does when it saves `hero` in `file`: it leaves what it
    /// doesn't know.
    fn save_there(folder: &SaveFolder, file: &str, hero: &OriginalHero) {
        let part = |bytes: Vec<u8>, name: &str| {
            let mut archive = Archive::from_reader(Cursor::new(bytes)).unwrap();
            archive.read_file(name).unwrap()
        };
        let ours = part(folder.read_bytes(file).unwrap().unwrap(), "emberfall");
        let hero = part(hero.to_save(false, None), "hero");
        let files: [(&str, &[u8]); 2] = [("emberfall", &ours), ("hero", &hero)];
        folder.write(file, d1_mpq::write_archive(&files)).unwrap();
    }

    #[test]
    fn heroes_of_the_original_play_on_in_their_files() {
        let folder = test_folder("originals");
        let Some(mut app) = app(&folder, &[]) else {
            return;
        };
        let theirs = original("Adam", 9000).to_save(false, None);
        folder.write("single_4.sv", &theirs).unwrap();
        let others = original("Eve", 10).to_save(true, None);
        folder.write("multi_0.sv", &others).unwrap();
        let heroes = app.saved_heroes();
        assert_eq!((heroes.len(), heroes[0].name.as_str()), (1, "Adam"));
        let friends = app.saved_friends();
        let names: Vec<&str> = friends.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Eve", "Adam"]);

        // Looking at somebody changes nothing.
        app.load_hero_file("single_4.sv".to_string()).unwrap();
        let hero = &app.world.player.stats;
        assert_eq!((hero.level, hero.exp, hero.stat_points), (5, 9000, 2));
        assert_eq!(hero.inventory.gold(), 250);
        let now = folder.read_bytes("single_4.sv").unwrap().unwrap();
        assert!(now == theirs);

        // Saving does, but what was there is kept.
        app.world.player.stats.exp = 9500;
        app.save_game().unwrap();
        app.save_game().unwrap();
        let copy = folder.read_bytes("single_4.sv.bak").unwrap().unwrap();
        assert!(copy == theirs);
        assert!(!folder.path("single_4.sv.bak2").exists());
        assert_eq!(folder.saves(false).len(), 2);
        let save = read_save(&folder, "single_4.sv").unwrap();
        assert_eq!(save.hero.experience, 9500);

        // They play on there, and go on in their game here with what they got.
        let seed = app.seed;
        save_there(&folder, "single_4.sv", &original("Adam", 9900));
        app.load_hero_file("single_4.sv".to_string()).unwrap();
        assert_eq!((app.world.player.stats.exp, app.seed), (9900, seed));
        app.save_game().unwrap();
        assert!(folder.path("single_4.sv.bak2").exists());

        app.delete_hero("single_4.sv");
        assert!(app.saved_heroes().is_empty());
        clean_up(&folder);
    }

    #[test]
    fn the_story_of_the_original_goes_on() {
        let folder = test_folder("original-story");
        let Some(app) = app(&folder, &[]) else {
            return;
        };
        let mut moe = original("Moe", 30);
        moe.game = Some(OriginalGame {
            difficulty: 2,
            visited: vec![true, true, true],
            quests: vec![Default::default(); 16],
            kills: vec![7],
        });
        let game = app.begin_with(moe).unwrap();
        assert_eq!(game.world.quests.difficulty.name(), "Hell");
        assert!(game.world.quests.visited(2));
        let hero = &game.world.player.stats;
        assert_eq!((hero.deepest_level, hero.kills.of("zombie")), (2, 7));
    }
}
