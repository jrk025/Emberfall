//! The save folder, with the heroes' saved games and our settings. It is the
//! original game's folder (we share its saves), or the user's folder if the
//! game folder can't be written to.

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The folder our files are in. It is made when the first file is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveFolder(PathBuf);

impl SaveFolder {
    /// The folder `dir`.
    pub fn new(dir: PathBuf) -> SaveFolder {
        SaveFolder(dir)
    }

    /// The usual folder of this computer's user, if they have a home.
    pub fn usual() -> Option<SaveFolder> {
        usual_folder(cfg!(windows), |name| std::env::var_os(name)).map(SaveFolder)
    }

    /// The original game's folder `original`, or the `usual` one if
    /// `original` can't be written to. The first time, the usual folder's
    /// files are copied over (and kept). If the usual one is used, the
    /// original's saved games are copied into it.
    pub fn in_original(original: &Path, usual: Option<SaveFolder>) -> Option<SaveFolder> {
        let folder = SaveFolder(original.to_path_buf());
        let was_here = folder.path(crate::settings::FILE).exists()
            || folder.path(RECORD).exists()
            || !folder.old_heroes().is_empty();
        let ready = folder.try_out().and_then(|()| match &usual {
            Some(usual) if !was_here => folder.copy_from(usual),
            _ => Ok(()),
        });
        let Err(e) = ready else {
            return Some(folder);
        };
        log::warn!("{}: {e}; saving elsewhere", original.display());
        for save in usual.iter().flat_map(|_| folder.all_saves()) {
            let there = usual.as_ref()?.path(&save);
            if !there.exists()
                && let Err(e) = fs::create_dir_all(&usual.as_ref()?.0)
                    .and_then(|()| fs::copy(folder.path(&save), &there))
            {
                log::warn!("{save}: {e}");
            }
        }
        usual
    }

    /// Fails if nothing can be written here.
    fn try_out(&self) -> io::Result<()> {
        let name = "emberfall-test.tmp";
        fs::write(self.path(name), "")?;
        self.delete(name)
    }

    /// Copies everything from the folder `other`, or nothing. Saved games get
    /// another name if theirs is taken.
    fn copy_from(&self, other: &SaveFolder) -> io::Result<()> {
        let mut names = other.all_saves();
        names.extend(other.old_heroes());
        let more = [crate::settings::FILE, RECORD].map(str::to_string);
        names.extend(more.into_iter().filter(|name| other.path(name).exists()));
        let mut copied = Vec::new();
        for name in names {
            let when = other.path(&name).metadata().and_then(|m| m.modified());
            let with_others = is_for_others(&name);
            let new = match self.path(&name).exists() {
                true => self
                    .free_save(with_others, is_hellfires(&name))
                    .map_err(io::Error::other)?,
                false => name.clone(),
            };
            copied.push(new.clone());
            let done = fs::copy(other.path(&name), self.path(&new))
                .and_then(|_| self.set_written(&new, when?));
            if done.is_err() {
                for name in &copied {
                    let _ = self.delete(name);
                }
                return done;
            }
        }
        // This file tells that all is here already.
        if !copied.is_empty() && !self.path(crate::settings::FILE).exists() {
            self.write(crate::settings::FILE, "()\n")?;
        }
        Ok(())
    }

    /// Makes the file `name` look as if it was written at `when`.
    pub fn set_written(&self, name: &str, when: SystemTime) -> io::Result<()> {
        let file = fs::File::options().write(true).open(self.path(name))?;
        file.set_modified(when)
    }

    /// Where it is.
    pub fn folder(&self) -> &Path {
        &self.0
    }

    /// The full path of the file `name`.
    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// The text of the file `name`, or `None` if there is no such file.
    pub fn read(&self, name: &str) -> io::Result<Option<String>> {
        match fs::read_to_string(self.path(name)) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Writes `text` as the file `name`, safely: it writes a temporary file
    /// first and then renames it, so a crash or full disk never leaves a
    /// half-written file.
    pub fn write(&self, name: &str, text: impl AsRef<[u8]>) -> io::Result<()> {
        fs::create_dir_all(&self.0)?;
        let new = self.path(&format!("{name}.new"));
        let written =
            write_through(&new, text.as_ref()).and_then(|()| fs::rename(&new, self.path(name)));
        if written.is_err() {
            let _ = fs::remove_file(&new);
        }
        written
    }

    /// What is in the file `name`, or `None` if there is no such file.
    pub fn read_bytes(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.path(name)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// A name for the saved game of a new hero of Diablo or Hellfire, the first that isn't taken.
    /// Fails if there are as many as DevilutionX can list.
    pub fn free_save(&self, with_others: bool, hellfire: bool) -> Result<String, String> {
        let kind = if with_others { WITH_OTHERS } else { ALONE };
        let end = if hellfire { OF_HELLFIRE } else { OF_DIABLO };
        let mut names = (0..99).map(|number| format!("{kind}{number}{end}"));
        let free = names.find(|name| !self.path(name).exists());
        free.ok_or_else(|| "there are 99 heroes already".to_string())
    }

    /// Keeps a copy of the file `name` next to it, under a name that isn't
    /// taken. Returns that name.
    pub fn back_up(&self, name: &str) -> io::Result<String> {
        let names = (1..).map(|n| match n {
            1 => format!("{name}.bak"),
            n => format!("{name}.bak{n}"),
        });
        let mut free = names.filter(|name| !self.path(name).exists());
        let copy = free.next().unwrap_or_default();
        fs::copy(self.path(name), self.path(&copy))?;
        Ok(copy)
    }

    /// Moves the file `name` into the folder `inner` in this one.
    pub fn put_into(&self, inner: &str, name: &str) -> io::Result<()> {
        let inner = SaveFolder(self.path(inner));
        fs::create_dir_all(&inner.0)?;
        let names = (1..).map(|n| match n {
            1 => name.to_string(),
            n => format!("{n}-{name}"),
        });
        let mut free = names.filter(|name| !inner.path(name).exists());
        let free = free.next().unwrap_or_default();
        fs::rename(self.path(name), inner.path(&free))
    }

    /// The saved games of Diablo or of Hellfire, the last written first.
    pub fn saves(&self, hellfire: bool) -> Vec<String> {
        let end = if hellfire { OF_HELLFIRE } else { OF_DIABLO };
        self.files(|name| name.to_lowercase().ends_with(end))
    }

    /// The saved games of both.
    fn all_saves(&self) -> Vec<String> {
        let mut saves = self.saves(false);
        saves.extend(self.saves(true));
        saves
    }

    /// The heroes in the files we had before, the last written first.
    pub fn old_heroes(&self) -> Vec<String> {
        self.files(|name| {
            let hero = name.starts_with(OLD_ALONE) || name.starts_with(OLD_WITH_OTHERS);
            hero && name.ends_with(".ron")
        })
    }

    fn files(&self, fits: impl Fn(&str) -> bool) -> Vec<String> {
        let Ok(entries) = fs::read_dir(&self.0) else {
            return Vec::new(); // no hero has been saved yet
        };
        let mut files: Vec<(SystemTime, String)> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let about = fs::metadata(entry.path()).ok()?;
                let written = about.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                (about.is_file() && fits(&name)).then_some((written, name))
            })
            .collect();
        files.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        files.into_iter().map(|(_, name)| name).collect()
    }

    /// Deletes the file `name` for good.
    pub fn delete(&self, name: &str) -> io::Result<()> {
        fs::remove_file(self.path(name))
    }

    /// Renames the file `name`, which can't be used, so that a new one
    /// doesn't overwrite it. Returns where it is now.
    pub fn set_aside(&self, name: &str) -> io::Result<PathBuf> {
        let aside = self.path(&format!("{name}.damaged"));
        fs::rename(self.path(name), &aside)?;
        Ok(aside)
    }
}

/// How the original's names for the saved games of heroes playing alone begin,
/// and of those playing with others.
const ALONE: &str = "single_";
const WITH_OTHERS: &str = "multi_";

/// How they end, for each of the two games.
const OF_DIABLO: &str = ".sv";
const OF_HELLFIRE: &str = ".hsv";

/// True if the saved game `file` is Hellfire's.
pub fn is_hellfires(file: &str) -> bool {
    file.to_lowercase().ends_with(OF_HELLFIRE)
}

/// True if the saved game `file` is called like one of those who play with
/// others.
pub fn is_for_others(file: &str) -> bool {
    file.to_lowercase().starts_with(WITH_OTHERS)
}

/// The same for the files we had before we kept heroes as the original does.
const OLD_ALONE: &str = "hero-";
pub const OLD_WITH_OTHERS: &str = "friend-";

/// The file that said, at that time, which of those heroes have a saved game of
/// the original as well.
pub const RECORD: &str = "originals.ron";

/// DevilutionX keeps its saved games in the folder it is started in if this
/// file is there and can be written to.
const PORTABLE: &str = "diablo.ini";

/// The folder with the saved games of the original or DevilutionX, which we
/// share. In order: our `program`'s folder if the game or a save is there;
/// the game `data` folder if the game is played there; the GOG folder
/// (`gog`); DevilutionX's default folder (`devilutionx`) if it has saves.
pub fn original_folder(
    program: Option<PathBuf>,
    data: Option<PathBuf>,
    gog: Option<PathBuf>,
    devilutionx: Option<PathBuf>,
) -> Option<PathBuf> {
    let played = |dir: &PathBuf| !SaveFolder(dir.clone()).all_saves().is_empty();
    let portable = |dir: &PathBuf| {
        let file = fs::File::options().write(true).open(dir.join(PORTABLE));
        file.is_ok()
    };
    program
        .filter(|dir| d1_assets::find_diabdat(dir).is_some() || played(dir))
        .or(data.filter(|dir| played(dir) || portable(dir)))
        .or(gog.filter(|dir| dir.is_dir()))
        .or(devilutionx.filter(played))
}

/// Where DevilutionX keeps its saved games if it isn't a portable one.
pub fn devilutionx_folder() -> Option<PathBuf> {
    devilutionx_in(cfg!(windows), |name| std::env::var_os(name))
}

fn devilutionx_in(windows: bool, variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let folder = if windows {
        variable("APPDATA").filter(|v| !v.is_empty())?.into()
    } else {
        data_home(variable)?
    };
    Some(folder.join("diasurgical").join("devilution"))
}

/// Where programs keep the user's data on systems other than Windows.
fn data_home(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let folder = |name: &str| variable(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    folder("XDG_DATA_HOME").or_else(|| Some(folder("HOME")?.join(".local/share")))
}

/// Writes a file and waits until it is really on the disk.
fn write_through(path: &Path, text: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(text)?;
    file.sync_all()
}

/// Where saves go: `Saved Games\d1` in the user's folder on Windows, else
/// `~/.local/share/d1` (or where `XDG_DATA_HOME` says).
fn usual_folder(windows: bool, variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if windows {
        let user = PathBuf::from(variable("USERPROFILE").filter(|v| !v.is_empty())?);
        return Some(user.join("Saved Games").join("d1"));
    }
    Some(data_home(variable)?.join("d1"))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A new empty folder for a test; `name` tells the tests apart.
    pub fn test_folder(name: &str) -> SaveFolder {
        let dir = std::env::temp_dir().join(format!("d1-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        SaveFolder::new(dir)
    }

    #[test]
    fn files_are_replaced_whole() {
        let folder = test_folder("files");
        assert_eq!(folder.read("a.ron").unwrap(), None);
        folder.write("a.ron", "a long first text").unwrap();
        folder.write("a.ron", "second").unwrap();
        assert_eq!(folder.read("a.ron").unwrap().as_deref(), Some("second"));
        let aside = folder.set_aside("a.ron").unwrap();
        assert_eq!(fs::read_to_string(aside).unwrap(), "second");
        assert_eq!(folder.read("a.ron").unwrap(), None);
        // Nothing else is left lying about.
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
        fs::remove_dir_all(&folder.0).unwrap();
    }

    #[test]
    fn heroes_get_files_of_their_own() {
        let folder = test_folder("heroes");
        assert_eq!(folder.free_save(false, false).unwrap(), "single_0.sv");
        folder.write("single_0.sv", "a").unwrap();
        folder.write("single_2.sv", "b").unwrap();
        assert_eq!(folder.free_save(false, false).unwrap(), "single_1.sv");
        assert_eq!(folder.free_save(true, false).unwrap(), "multi_0.sv");
        assert_eq!(folder.free_save(false, true).unwrap(), "single_0.hsv");
        // The list has the saved games only, whatever they are called, the last
        // played first.
        let old = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(99_999);
        folder.set_written("single_0.sv", old).unwrap();
        for name in ["settings.ron", "single_0.hsv", "hero-old.ron"] {
            folder.write(name, "").unwrap();
        }
        assert_eq!(folder.saves(false), ["single_2.sv", "single_0.sv"]);
        assert_eq!(folder.old_heroes(), ["hero-old.ron"]);
        assert_eq!(folder.saves(true), ["single_0.hsv"]);
        folder.write("old one.SV", "").unwrap();
        assert_eq!(folder.saves(false).len(), 3);
        // Nothing is ever copied over a copy.
        assert_eq!(folder.back_up("single_0.sv").unwrap(), "single_0.sv.bak");
        assert_eq!(folder.back_up("single_2.sv").unwrap(), "single_2.sv.bak");
        assert_eq!(folder.back_up("single_0.sv").unwrap(), "single_0.sv.bak2");
        assert_eq!(folder.saves(false).len(), 3);
        fs::remove_dir_all(&folder.0).unwrap();
    }

    #[test]
    fn our_files_go_to_the_original_once() {
        let (usual, original) = (test_folder("usual"), test_folder("original"));
        usual.write("hero-ida.ron", "Ida").unwrap();
        usual.write("single_0.sv", "ours").unwrap();
        usual.write("notes.txt", "").unwrap();
        let there = || SaveFolder::in_original(&original.0, Some(usual.clone()));
        // Without such a folder all stays where it was.
        assert_eq!(there(), Some(usual.clone()));
        fs::create_dir_all(original.0.join("dx")).unwrap();
        fs::write(original.path("single_0.sv"), "theirs").unwrap();
        assert_eq!(there(), Some(original.clone()));
        assert_eq!(original.old_heroes(), ["hero-ida.ron"]);
        let read = |name: &str| original.read(name).unwrap().unwrap();
        assert_eq!(read("single_0.sv"), "theirs");
        assert_eq!(read("single_1.sv"), "ours");
        assert!(!original.path("notes.txt").exists());
        assert!(usual.path("hero-ida.ron").exists(), "kept as well");
        // Who is deleted there doesn't come back.
        original.delete("hero-ida.ron").unwrap();
        original.delete("single_1.sv").unwrap();
        assert_eq!(there(), Some(original.clone()));
        assert!(original.old_heroes().is_empty());
        assert_eq!(original.saves(false), ["single_0.sv"]);

        // The folder that is played in.
        let (a, b) = (test_folder("unplayed").0, original.0.clone());
        fs::create_dir_all(&a).unwrap();
        let find = |data: &PathBuf, gog: Option<&PathBuf>, devilutionx: Option<&PathBuf>| {
            original_folder(None, Some(data.clone()), gog.cloned(), devilutionx.cloned())
        };
        assert_eq!(find(&b, None, None), Some(b.clone()));
        assert_eq!(find(&a, Some(&b), None), Some(b.clone()));
        assert_eq!(find(&a, None, Some(&b)), Some(b.clone()));
        assert_eq!(find(&a, None, Some(&a)), None);
        // The folder our program is in comes first, if anything is there.
        let beside =
            |program: &PathBuf| original_folder(Some(program.clone()), Some(a.clone()), None, None);
        assert_eq!(beside(&b), Some(b.clone()));
        assert_eq!(beside(&a), None);
        // A portable DevilutionX nobody has played yet.
        fs::write(a.join("diablo.ini"), "").unwrap();
        assert_eq!(find(&a, Some(&b), Some(&b.join("dx"))), Some(a.clone()));

        for folder in [usual.0, original.0, a] {
            fs::remove_dir_all(&folder).unwrap();
        }
    }

    #[test]
    fn a_failed_write_leaves_the_old_file_alone() {
        let folder = test_folder("failed");
        folder.write("a.ron", "old").unwrap();
        // Something in the way of the new file.
        fs::create_dir(folder.path("a.ron.new")).unwrap();
        assert!(folder.write("a.ron", "new").is_err());
        assert_eq!(folder.read("a.ron").unwrap().as_deref(), Some("old"));
        fs::remove_dir_all(&folder.0).unwrap();
    }

    #[test]
    fn the_usual_folder_is_the_users() {
        let home = |name: &str| match name {
            "USERPROFILE" | "HOME" => Some(OsString::from("me")),
            _ => None,
        };
        let me = Path::new("me");
        assert_eq!(
            usual_folder(true, home),
            Some(me.join("Saved Games").join("d1"))
        );
        assert_eq!(usual_folder(false, home), Some(me.join(".local/share/d1")));
        let theirs = Path::new("diasurgical").join("devilution");
        let roaming = |name: &str| (name == "APPDATA").then(|| OsString::from("me"));
        assert_eq!(devilutionx_in(true, roaming), Some(me.join(&theirs)));
        assert_eq!(devilutionx_in(true, home), None);
        let shared = me.join(".local/share").join(&theirs);
        assert_eq!(devilutionx_in(false, home), Some(shared));
        assert_eq!(usual_folder(true, |_| None), None);
        assert_eq!(usual_folder(false, |_| None), None);
    }
}
