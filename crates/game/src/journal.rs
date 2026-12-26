//! The log file next to the saved games (see `docs/log.md`).
//!
//! Our crates write to it with the `log` macros, and also to the terminal if
//! there is one. Other libraries only log warnings and errors, to the file.

use std::collections::VecDeque;
use std::fmt;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};

use log::{Level, LevelFilter, Log, Metadata, Record};

use crate::system;

/// This run's log, and the one of the run before.
const LOG: &str = "emberfall.log";
const LAST_LOG: &str = "emberfall-last.log";
/// The log of the last run that crashed.
const CRASH: &str = "emberfall-crash.log";

/// A log doesn't get longer than about this many bytes: something that goes
/// wrong in every picture would fill the disk.
const LONGEST: usize = 4 << 20;

/// What has been written so far.
struct Journal {
    /// The file and where it is, once a folder is known.
    file: Option<(File, PathBuf)>,
    /// Until then: what is to go into it.
    waiting: String,
    /// How long the log is.
    length: usize,
}

static JOURNAL: Mutex<Journal> = Mutex::new(Journal {
    file: None,
    waiting: String::new(),
    length: 0,
});

/// The newest messages of our own crates, until the console takes them.
static FRESH: Mutex<VecDeque<(Level, String)>> = Mutex::new(VecDeque::new());
/// So many of them wait at most.
const WAITING: usize = 500;

/// Takes the messages that came since the last time.
pub fn fresh() -> Vec<(Level, String)> {
    let mut fresh = FRESH.lock().unwrap_or_else(PoisonError::into_inner);
    fresh.drain(..).collect()
}

/// A panic somewhere else is no reason to stop writing.
fn journal() -> MutexGuard<'static, Journal> {
    JOURNAL.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Journal {
    fn add(&mut self, text: &str) {
        if self.length > LONGEST {
            return;
        }
        self.length += text.len();
        let end = match self.length > LONGEST {
            true => "The log is full.\n",
            false => "",
        };
        for text in [text, end] {
            match &mut self.file {
                // Nobody could be told if this fails.
                Some((file, _)) => drop(file.write_all(text.as_bytes())),
                None => self.waiting.push_str(text),
            }
        }
    }
}

/// Gets everything that is said with the `log` crate's macros.
struct Writer;

/// True for messages of our own crates.
fn is_ours(from: &str) -> bool {
    from.starts_with("d1_") || from.starts_with("emberfall")
}

impl Log for Writer {
    fn enabled(&self, message: &Metadata) -> bool {
        let lowest = match is_ours(message.target()) {
            true => Level::Info,
            false => Level::Warn,
        };
        message.level() <= lowest
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let text = record.args().to_string();
        if is_ours(record.target()) {
            print(record.level(), &text);
            let mut fresh = FRESH.lock().unwrap_or_else(PoisonError::into_inner);
            if fresh.len() == WAITING {
                fresh.pop_front();
            }
            fresh.push_back((record.level(), text.clone()));
        }
        let line = line(&system::time(), record.level(), record.target(), &text);
        journal().add(&line);
    }

    fn flush(&self) {}
}

/// Tells the terminal, if there is one.
fn print(level: Level, text: &str) {
    let mut err = std::io::stderr();
    let _ = match level {
        Level::Error => writeln!(err, "error: {text}"),
        Level::Warn => writeln!(err, "warning: {text}"),
        _ => writeln!(std::io::stdout(), "{text}"),
    };
}

/// A message as it stands in the file. Further lines of it are moved in.
fn line(time: &str, level: Level, from: &str, text: &str) -> String {
    let text = text.trim_end().replace('\n', "\n    ");
    format!("{time} {level:5} {from}: {text}\n")
}

/// From now on messages are kept, though not in a file yet.
pub fn start() {
    // It only fails if there is a logger already.
    if log::set_logger(&Writer).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}

/// Writes the log into `folder`, or into the folder for temporary files if
/// nothing can be written there. Only the first call counts.
pub fn keep_in(folder: Option<&Path>) {
    let mut journal = journal();
    if journal.file.is_some() {
        return;
    }
    let temporary = std::env::temp_dir();
    let mut folders = folder.into_iter().chain([temporary.as_path()]);
    journal.file = folders.find_map(|folder| open(folder).ok());
    if journal.file.is_some() {
        let waiting = std::mem::take(&mut journal.waiting);
        journal.length = 0;
        journal.add(&waiting);
    }
}

/// A new log in `folder`. The last one gets another name; if it can't,
/// because more than one game is running, this one goes on after it.
fn open(folder: &Path) -> std::io::Result<(File, PathBuf)> {
    fs::create_dir_all(folder)?;
    let path = folder.join(LOG);
    let _ = fs::rename(&path, folder.join(LAST_LOG));
    let file = File::options().append(true).create(true).open(&path)?;
    Ok((file, path))
}

/// Writes `text` without waiting for anybody and without asking for memory:
/// for when the program has crashed and nothing can be relied on.
pub fn last_words(text: fmt::Arguments) {
    let mut journal = match JOURNAL.try_lock() {
        Ok(journal) => journal,
        Err(TryLockError::Poisoned(journal)) => journal.into_inner(),
        Err(TryLockError::WouldBlock) => return,
    };
    if let Some((file, _)) = &mut journal.file {
        let _ = file.write_fmt(text);
        let _ = file.sync_all();
    }
}

/// Keeps a copy of the log as that of a crash, which the next runs don't
/// touch. Returns where it is.
pub fn keep_crash() -> Option<PathBuf> {
    let path = path()?;
    let crash = path.with_file_name(CRASH);
    match fs::copy(&path, &crash) {
        Ok(_) => Some(crash),
        Err(_) => Some(path),
    }
}

/// Where the log is, if there is a file. (It isn't waited for: after a crash
/// somebody may hold it for good.)
pub fn path() -> Option<PathBuf> {
    let journal = match JOURNAL.try_lock() {
        Ok(journal) => journal,
        Err(TryLockError::Poisoned(journal)) => journal.into_inner(),
        Err(TryLockError::WouldBlock) => return None,
    };
    journal.file.as_ref().map(|(_, path)| path.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_say_when_and_where_from() {
        let text = line("12:00:01", Level::Warn, "d1_audio", "no sound:\nwhy\n");
        assert_eq!(text, "12:00:01 WARN  d1_audio: no sound:\n    why\n");
    }

    #[test]
    fn other_libraries_only_warn() {
        let heard = |level, from| {
            let message = Metadata::builder().level(level).target(from).build();
            Writer.enabled(&message)
        };
        assert!(heard(Level::Info, "d1_net::host"));
        assert!(heard(Level::Info, "emberfall::app"));
        assert!(!heard(Level::Debug, "emberfall::app"));
        assert!(heard(Level::Warn, "wgpu_core"));
        assert!(!heard(Level::Info, "wgpu_core"));
    }

    #[test]
    fn a_log_doesnt_fill_the_disk() {
        let mut journal = Journal {
            file: None,
            waiting: String::new(),
            length: LONGEST - 5,
        };
        for text in ["five\n", "six..\n", "seven\n"] {
            journal.add(text);
        }
        assert_eq!(journal.waiting, "five\nsix..\nThe log is full.\n");
    }

    #[test]
    fn the_last_log_is_kept() {
        let folder = std::env::temp_dir().join(format!("d1-test-{}-log", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        for text in ["first", "second", "third"] {
            let (mut file, _) = open(&folder).unwrap();
            file.write_all(text.as_bytes()).unwrap();
        }
        let read = |name| fs::read_to_string(folder.join(name)).unwrap();
        assert_eq!([read(LOG), read(LAST_LOG)], ["third", "second"]);
        fs::remove_dir_all(&folder).unwrap();
    }
}
