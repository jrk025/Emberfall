//! What the player is doing, shown on their Discord profile (DISCORD STATUS).
//!
//! The Discord app on the same computer listens on a named pipe. A thread
//! of its own writes the status there, so the game never waits for Discord.
//! Without Discord nothing happens. When the pipe closes, Discord takes the
//! status away.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use d1_core::character::Class;
use d1_core::difficulty::Difficulty;
use d1_core::dungeon::Theme;
use d1_core::quest_level::QuestLevel;
use d1_core::world::Area;

/// Emberfall's number at Discord. It is public.
const APPLICATION: &str = "1584937157250777251";
/// Where the button on the profile leads.
const PAGE: &str = "https://www.moddb.com/mods/emberfall";
/// Discord takes 5 changes in 20 seconds.
const BETWEEN: Duration = Duration::from_secs(4);
/// The status is sent again this often, in case Discord was started later.
const AGAIN: Duration = Duration::from_secs(30);
/// Discord's answers are far shorter.
const LONGEST_ANSWER: usize = 1 << 16;

/// What the player is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Menu,
    Playing {
        level: i32,
        class: Class,
        difficulty: Difficulty,
        area: Area,
        /// The wave in the pit.
        wave: u32,
    },
}

/// The way to the thread that talks to Discord.
pub struct Discord {
    send: Sender<Option<Status>>,
    last: Option<Status>,
}

impl Discord {
    /// `developer`: the status says "Developer build".
    pub fn start(developer: bool) -> Discord {
        let (send, receive) = mpsc::channel();
        let talking = std::thread::Builder::new()
            .name("discord".to_string())
            .spawn(move || talk(&receive, developer));
        if let Err(e) = talking {
            log::warn!("cannot start the Discord status: {e}");
        }
        Discord { send, last: None }
    }

    /// Shows `status`, or nothing. Cheap when it hasn't changed.
    pub fn show(&mut self, status: Option<Status>) {
        if self.last != status {
            self.last = status;
            let _ = self.send.send(status);
        }
    }
}

/// Keeps Discord told of the newest status until the game ends.
fn talk(news: &Receiver<Option<Status>>, developer: bool) {
    let start = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| t.as_secs());
    let mut status = None;
    let mut pipe: Option<File> = None;
    loop {
        match news.recv_timeout(AGAIN) {
            Ok(new) => status = new,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // Only the newest one counts.
        while let Ok(new) = news.try_recv() {
            status = new;
        }
        let Some(shown) = status else {
            pipe = None;
            continue;
        };
        if pipe.is_none() {
            pipe = connect();
        }
        if let Some(open) = &mut pipe
            && let Err(e) = command(open, 1, &activity(lines(shown, developer), start))
        {
            log::info!("Discord doesn't show the status: {e}");
            pipe = None;
        }
        std::thread::sleep(BETWEEN);
    }
}

/// The pipe of a running Discord, once it has said hello.
fn connect() -> Option<File> {
    (0..10).find_map(|n| {
        let path = format!(r"\\.\pipe\discord-ipc-{n}");
        let mut pipe = OpenOptions::new().read(true).write(true).open(path).ok()?;
        let hello = format!(r#"{{"v":1,"client_id":"{APPLICATION}"}}"#);
        command(&mut pipe, 0, &hello).ok()?;
        log::info!("Connected to Discord");
        Some(pipe)
    })
}

/// Sends one message and reads the answer. `kind`: 0 is the hello, 1 a
/// command. A message is its kind, its length and its JSON text.
fn command(pipe: &mut (impl Read + Write), kind: u32, json: &str) -> io::Result<String> {
    let mut message = Vec::with_capacity(8 + json.len());
    message.extend(kind.to_le_bytes());
    message.extend((json.len() as u32).to_le_bytes());
    message.extend(json.as_bytes());
    pipe.write_all(&message)?;

    let mut word = [0; 4];
    pipe.read_exact(&mut word)?;
    let answer_kind = u32::from_le_bytes(word);
    pipe.read_exact(&mut word)?;
    let length = u32::from_le_bytes(word) as usize;
    if length > LONGEST_ANSWER {
        return Err(io::Error::other("the answer is too long"));
    }
    let mut answer = vec![0; length];
    pipe.read_exact(&mut answer)?;
    let answer = String::from_utf8_lossy(&answer).into_owned();
    // Any other kind is a goodbye, with the reason.
    if answer_kind != 1 || answer.contains(r#""evt":"ERROR""#) {
        return Err(io::Error::other(answer));
    }
    Ok(answer)
}

/// The command that shows the two lines. `start`: when the game was started, in
/// seconds since 1970. All texts are our own, so none needs escaping.
fn activity((first, second): (String, Option<String>), start: u64) -> String {
    let second = second.map_or(String::new(), |text| format!(r#""state":"{text}","#));
    let pid = std::process::id();
    format!(
        r#"{{"cmd":"SET_ACTIVITY","nonce":"1","args":{{"pid":{pid},"activity":{{"details":"{first}",{second}"timestamps":{{"start":{start}}},"assets":{{"large_image":"emberfall-logo-square","large_text":"Emberfall"}},"buttons":[{{"label":"Get Emberfall","url":"{PAGE}"}}]}}}}}}"#
    )
}

/// The two lines under the game's name.
fn lines(status: Status, developer: bool) -> (String, Option<String>) {
    let (first, second) = match status {
        Status::Menu => ("In the main menu".to_string(), None),
        Status::Playing {
            level,
            class,
            difficulty,
            area,
            wave,
        } => {
            let (class, difficulty) = (class.data().name, difficulty.name());
            let place = match area {
                Area::Town => "In Tristram".to_string(),
                Area::Pit => format!("In the pit, wave {}", wave.max(1)),
                Area::Quest(QuestLevel::SkeletonKing) => "King Leoric's Tomb".to_string(),
                Area::Quest(QuestLevel::ChamberOfBone) => "Chamber of Bone".to_string(),
                Area::Quest(QuestLevel::PoisonedWater) => "Poisoned Water Supply".to_string(),
                Area::Quest(QuestLevel::Lazarus) => "Lazarus' Lair".to_string(),
                Area::Dungeon(depth) => {
                    let name = match Theme::of_depth(depth) {
                        Theme::Cathedral => "Cathedral",
                        Theme::Catacombs => "Catacombs",
                        Theme::Caves => "Caves",
                        Theme::Hell => "Hell",
                        Theme::Nest => "Nest",
                        Theme::Crypt => "Crypt",
                    };
                    format!("{name}, level {depth}")
                }
            };
            (format!("Level {level} {class}, {difficulty}"), Some(place))
        }
    };
    if !developer {
        return (first, second);
    }
    let all = second.map_or(first.clone(), |place| format!("{first} - {place}"));
    ("Developer build".to_string(), Some(all))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERO: Status = Status::Playing {
        level: 23,
        class: Class::Sorcerer,
        difficulty: Difficulty::Nightmare,
        area: Area::Dungeon(7),
        wave: 0,
    };

    /// A pipe with an answer waiting in it.
    struct Pipe {
        answer: io::Cursor<Vec<u8>>,
        written: Vec<u8>,
    }

    impl Read for Pipe {
        fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
            self.answer.read(to)
        }
    }

    impl Write for Pipe {
        fn write(&mut self, from: &[u8]) -> io::Result<usize> {
            self.written.write(from)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn pipe(kind: u32, answer: &str) -> Pipe {
        let mut bytes = kind.to_le_bytes().to_vec();
        bytes.extend((answer.len() as u32).to_le_bytes());
        bytes.extend(answer.as_bytes());
        Pipe {
            answer: io::Cursor::new(bytes),
            written: Vec::new(),
        }
    }

    #[test]
    fn the_status_says_who_and_where() {
        let (first, second) = lines(HERO, false);
        assert_eq!(first, "Level 23 Sorcerer, Nightmare");
        assert_eq!(second.as_deref(), Some("Catacombs, level 7"));
        assert_eq!(lines(Status::Menu, false).1, None);
        let (first, second) = lines(HERO, true);
        assert_eq!(first, "Developer build");
        let all = "Level 23 Sorcerer, Nightmare - Catacombs, level 7";
        assert_eq!(second.as_deref(), Some(all));
        let (_, second) = lines(Status::Menu, true);
        assert_eq!(second.as_deref(), Some("In the main menu"));
    }

    #[test]
    fn a_message_has_its_kind_and_length_in_front() {
        let mut good = pipe(1, "{}");
        assert_eq!(command(&mut good, 1, "{\"a\":1}").unwrap(), "{}");
        assert_eq!(good.written, b"\x01\0\0\0\x07\0\0\0{\"a\":1}");
        assert!(command(&mut pipe(2, "bye"), 0, "{}").is_err());
        assert!(command(&mut pipe(1, r#"{"evt":"ERROR"}"#), 1, "{}").is_err());
    }

    /// Shows a status on the Discord running here for a few seconds.
    #[test]
    #[ignore = "needs a running Discord"]
    fn discord_takes_the_status() {
        let mut pipe = connect().expect("Discord is running");
        for status in [Status::Menu, HERO] {
            let answer =
                command(&mut pipe, 1, &activity(lines(status, true), 1_700_000_000)).unwrap();
            println!("{answer}");
        }
    }
}
