//! The files we had for heroes before we kept them as the original does:
//! `hero-<name>.ron` and `friend-<name>.ron`. Their heroes get new files.

use std::time::SystemTime;

use d1_core::original::hand_over;
use d1_core::save::{SavedFriend, SavedGame};
use d1_formats::{OriginalSave, fingerprint};
use serde::Deserialize;

use super::heroes::write_save;
use crate::files::{OLD_WITH_OTHERS, RECORD, SaveFolder};

/// Where the old files go once their heroes have new ones.
const OLD_FILES: &str = "old-emberfall-saves";

/// Which of the old files and which saved game of the original were the same
/// hero: a line of the old record.
#[derive(Debug, Clone, Deserialize)]
struct Brought {
    /// The original's saved game.
    save: String,
    /// The hero's fingerprint in it.
    original: u64,
    /// Our file for them.
    file: String,
    /// That file's fingerprint.
    ours: u64,
    /// If it was us who made the saved game: the fingerprint of the file.
    #[serde(default)]
    written: Option<u64>,
}

/// Where the hero of an old file goes.
#[derive(Debug, PartialEq, Eq)]
enum Place {
    /// They are in a saved game that has everything we know.
    ThereAlready,
    /// Into this saved game, which we made for them.
    Over(String),
    /// Into one of their own.
    New,
}

/// Where the hero in the old `file`, which holds `text`, belongs.
fn place_of(folder: &SaveFolder, record: &[Brought], file: &str, text: &str) -> Place {
    for brought in record.iter().filter(|b| b.file == file) {
        let Ok(Some(bytes)) = folder.read_bytes(&brought.save) else {
            continue; // deleted there since
        };
        let Some(written) = brought.written else {
            // A copy of the original's hero who was never played here.
            if fingerprint(text.as_bytes()) == brought.ours {
                return Place::ThereAlready;
            }
            continue;
        };
        // Played there since, but they have come back already.
        let met =
            |save: OriginalSave| save.ours.is_none() && save.hero.fingerprint == brought.original;
        if written == fingerprint(&bytes) || OriginalSave::read(&bytes).is_ok_and(met) {
            return Place::Over(brought.save.clone());
        }
    }
    Place::New
}

/// Gives every hero in a file of our old kind a saved game like the original's.
/// The old files are kept in a folder of their own.
pub(super) fn take_over_old_heroes(folder: &SaveFolder) {
    let files = folder.old_heroes();
    if files.is_empty() {
        return;
    }
    let record = folder.read(RECORD).ok().flatten().unwrap_or_default();
    let record: Vec<Brought> = ron::from_str(&record).unwrap_or_default();
    for file in files {
        if let Err(e) = take_over(folder, &record, &file) {
            log::warn!("{file} stays as it is: {e}");
        }
    }
    if folder.old_heroes().is_empty()
        && folder.path(RECORD).exists()
        && let Err(e) = folder.put_into(OLD_FILES, RECORD)
    {
        log::warn!("{RECORD}: {e}");
    }
}

fn take_over(folder: &SaveFolder, record: &[Brought], file: &str) -> Result<(), String> {
    let text = folder.read(file).map_err(|e| e.to_string())?;
    let text = text.unwrap_or_default();
    let with_others = file.starts_with(OLD_WITH_OTHERS);
    let (hero, held) = match with_others {
        true => SavedFriend::from_text(&text).map(|friend| (friend.hero, friend.held))?,
        false => SavedGame::from_text(&text).map(|game| (game.hero, game.held))?,
    };
    let played = folder.path(file).metadata().and_then(|m| m.modified());
    let save = match place_of(folder, record, file, &text) {
        Place::ThereAlready => None,
        Place::Over(save) => Some(save),
        Place::New => Some(folder.free_save(with_others, hero.hellfire)?),
    };
    if let Some(save) = &save {
        let original = hand_over(&hero, held.as_ref());
        write_save(folder, save, with_others, original, &text)?;
        // The list has the last played hero first.
        let _ = folder.set_written(save, played.unwrap_or(SystemTime::UNIX_EPOCH));
    }
    let put = folder.put_into(OLD_FILES, file);
    put.map_err(|e| format!("it can't be put into {OLD_FILES}: {e}"))?;
    let save = save.as_deref().unwrap_or("the original's own file");
    log::info!("{} of {file} is now in {save}", hero.name);
    Ok(())
}

#[cfg(test)]
mod tests {
    use d1_core::character::{Character, Class};
    use d1_core::save::VERSION;

    use super::*;
    use crate::app::heroes::read_save;
    use crate::app::heroes::tests::original;
    use crate::files::tests::test_folder;

    fn friend(name: &str, exp: u32) -> String {
        let mut hero = Character::starting(Class::Rogue);
        (hero.name, hero.exp) = (name.to_string(), exp);
        let friend = SavedFriend {
            version: VERSION,
            hero,
            held: None,
            spell: None,
            hotkeys: Default::default(),
        };
        friend.to_text().unwrap()
    }

    #[test]
    fn old_heroes_get_new_files() {
        let folder = test_folder("old-heroes");
        folder.write("friend-ada.ron", friend("Ada", 70)).unwrap();
        folder.write("friend-odd.ron", "(version: 1").unwrap();
        take_over_old_heroes(&folder);
        take_over_old_heroes(&folder);
        assert_eq!(folder.saves(false), ["multi_0.sv"]);
        let ada = read_save(&folder, "multi_0.sv").unwrap();
        assert_eq!((ada.hero.name.as_str(), ada.hero.experience), ("Ada", 70));
        assert!(ada.with_others && ada.as_we_left_it());
        let old = folder.path(OLD_FILES).join("friend-ada.ron");
        assert!(std::fs::read_to_string(old).unwrap() == friend("Ada", 70));
        // What can't be read stays.
        assert_eq!(folder.old_heroes(), ["friend-odd.ron"]);
        std::fs::remove_dir_all(folder.folder()).unwrap();
    }

    #[test]
    fn who_has_a_saved_game_keeps_it() {
        let folder = test_folder("old-places");
        let theirs = original("Adam", 9000).to_save(false, None);
        folder.write("single_0.sv", &theirs).unwrap();
        let hero = read_save(&folder, "single_0.sv").unwrap().hero;
        let record = |ours: &str, written: Option<u64>| Brought {
            save: "single_0.sv".to_string(),
            original: hero.fingerprint,
            file: "hero-adam.ron".to_string(),
            ours: fingerprint(ours.as_bytes()),
            written,
        };
        let place = |record| place_of(&folder, &[record], "hero-adam.ron", "now");
        let over = || Place::Over("single_0.sv".to_string());
        assert_eq!(place(record("now", None)), Place::ThereAlready);
        assert_eq!(place(record("before", None)), Place::New);
        assert_eq!(place(record("now", Some(fingerprint(&theirs)))), over());
        assert_eq!(place(record("before", Some(1))), over(), "they came back");
        let gone = Brought {
            save: "single_7.sv".to_string(),
            ..record("now", Some(1))
        };
        assert_eq!(place(gone), Place::New);
        std::fs::remove_dir_all(folder.folder()).unwrap();
    }
}
