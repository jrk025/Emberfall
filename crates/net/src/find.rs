//! Finding games on the home network. A player who looks for games sends a
//! question as a UDP broadcast. Each host answers with its game's details
//! and port. Nothing is sent while nobody is looking.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use d1_core::character::Class;
use d1_core::difficulty::Difficulty;
use serde::{Deserialize, Serialize};

use crate::messages::GAME;

/// How often the question is sent again.
const ASK_EVERY: Duration = Duration::from_secs(1);
/// A game that doesn't answer for this long is removed from the list.
const GONE_AFTER: Duration = Duration::from_secs(4);
/// The question a looking player sends.
const QUESTION: &[u8] = b"d1-in-rust: who hosts?";
/// The biggest answer we read. Longer ones are not from our game.
const LONGEST: usize = 512;

/// The details a host sends about its game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameInfo {
    /// The host's hero.
    pub hero: String,
    /// Their class.
    pub class: Class,
    /// Their level.
    pub level: i32,
    /// How hard the game is.
    pub difficulty: Difficulty,
    /// How many heroes are in it, the host's included.
    pub players: usize,
    /// True for a Hellfire game.
    pub hellfire: bool,
}

/// A game found on the home network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundGame {
    /// Where to join it.
    pub address: SocketAddr,
    /// Its details.
    pub info: GameInfo,
}

/// A host's answer.
#[derive(Serialize, Deserialize)]
struct Answer {
    /// Always [`GAME`], so we know the answer comes from our game.
    game: String,
    /// A number for each host. A host on the same computer answers twice
    /// (from two addresses); with this it is listed only once.
    id: u64,
    /// The host's port for guests.
    port: u16,
    info: GameInfo,
}

/// The host side: answers players who look for games.
pub struct Beacon {
    socket: UdpSocket,
    id: u64,
}

impl Beacon {
    /// Listens for questions on UDP `port`. Returns `None` if the port is
    /// already used (for example by another host on this computer).
    pub fn open(port: u16) -> Option<Beacon> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))
            .inspect_err(|e| log::warn!("nobody can find this game at home: {e}"))
            .ok()?;
        socket.set_nonblocking(true).ok()?;
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |t| t.as_nanos() as u64);
        Some(Beacon { socket, id })
    }

    /// Answers all questions that have arrived. `info` is the game's
    /// details, `port` is the TCP port guests connect to.
    pub fn answer(&self, info: &GameInfo, port: u16) {
        let mut question = [0; 64];
        while let Ok((size, from)) = self.socket.recv_from(&mut question) {
            if &question[..size] != QUESTION {
                continue;
            }
            let answer = Answer {
                game: GAME.to_string(),
                id: self.id,
                port,
                info: info.clone(),
            };
            if let Ok(bytes) = rmp_serde::to_vec(&answer) {
                let _ = self.socket.send_to(&bytes, from);
            }
        }
    }
}

/// The player side: sends the question and keeps a list of the games that
/// answer.
pub struct Finder {
    socket: UdpSocket,
    /// The hosts' UDP port.
    port: u16,
    asked: Option<Instant>,
    /// The found games by host number, with the time of their last answer.
    found: HashMap<u64, (FoundGame, Instant)>,
}

impl Finder {
    /// Starts looking for hosts on UDP `port`. Returns `None` without a
    /// network.
    pub fn start(port: u16) -> Option<Finder> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
        socket.set_broadcast(true).ok()?;
        socket.set_nonblocking(true).ok()?;
        Some(Finder {
            socket,
            port,
            asked: None,
            found: HashMap::new(),
        })
    }

    /// Sends the question again when it is time, and reads the answers.
    /// Returns true if the list changed.
    pub fn look(&mut self) -> bool {
        let now = Instant::now();
        if self.asked.is_none_or(|asked| now - asked >= ASK_EVERY) {
            self.asked = Some(now);
            // shortcut: only the main network and this computer are asked, so
            // games in a VPN need the address typed; ask every network
            // adapter if that is ever needed.
            for to in [Ipv4Addr::BROADCAST, Ipv4Addr::LOCALHOST] {
                let _ = self.socket.send_to(QUESTION, (to, self.port));
            }
        }
        let before = self.games();
        let mut bytes = [0; LONGEST];
        while let Ok((size, from)) = self.socket.recv_from(&mut bytes) {
            let Ok(answer) = rmp_serde::from_slice::<Answer>(&bytes[..size]) else {
                continue;
            };
            if answer.game != GAME {
                continue;
            }
            let address = SocketAddr::new(from.ip(), answer.port);
            let entry = self.found.entry(answer.id).or_insert_with(|| {
                let game = FoundGame {
                    address,
                    info: answer.info.clone(),
                };
                (game, now)
            });
            // Prefer the network address over 127.0.0.1.
            if !address.ip().is_loopback() {
                entry.0.address = address;
            }
            entry.0.info = answer.info;
            entry.1 = now;
        }
        self.found.retain(|_, (_, seen)| now - *seen < GONE_AFTER);
        self.games() != before
    }

    /// The found games, sorted by address.
    pub fn games(&self) -> Vec<FoundGame> {
        let mut games: Vec<FoundGame> = self.found.values().map(|(g, _)| g.clone()).collect();
        games.sort_by_key(|g| g.address);
        games
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_is_found_on_this_computer() {
        // Use a free port, not 6113, so the test works next to a running game.
        let probe = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);
        let Some(beacon) = Beacon::open(port) else {
            return; // someone took the port in the meantime
        };
        let info = GameInfo {
            hero: "Aidan".to_string(),
            class: Class::Warrior,
            level: 7,
            difficulty: Difficulty::Nightmare,
            players: 2,
            hellfire: false,
        };
        let mut finder = Finder::start(port).unwrap();
        let begun = Instant::now();
        while finder.games().is_empty() {
            assert!(begun.elapsed() < Duration::from_secs(5), "not found");
            finder.look();
            beacon.answer(&info, 7777);
            std::thread::sleep(Duration::from_millis(10));
        }
        let games = finder.games();
        assert_eq!(games.len(), 1, "one game, however many ways it answers");
        assert_eq!((games[0].address.port(), &games[0].info), (7777, &info));
        // A wrong question gets no answer.
        let stranger = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        stranger.set_nonblocking(true).unwrap();
        stranger
            .send_to(b"hello?", (Ipv4Addr::LOCALHOST, port))
            .unwrap();
        std::thread::sleep(Duration::from_millis(50));
        beacon.answer(&info, 7777);
        std::thread::sleep(Duration::from_millis(50));
        assert!(stranger.recv_from(&mut [0; LONGEST]).is_err());
    }
}
