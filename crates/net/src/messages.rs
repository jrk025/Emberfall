//! What host and guests tell each other.

use d1_core::character::Character;
use d1_core::level::GridPos;
use d1_core::quest::Quests;
use d1_core::sound::Heard;
use d1_core::talk::Talk;
use d1_core::world::{Arrival, HeroId, Order, SavedArea, Snapshot, WorldEvent};
use serde::{Deserialize, Serialize};

use crate::belongings::{Belongings, Vitals};

/// Says that it is our game at the other end.
pub(crate) const GAME: &str = "d1-in-rust";
/// Goes up whenever a message (or the data the game is made from) changes:
/// only the same versions play together.
pub(crate) const VERSION: u32 = 10;

/// What a guest tells the host.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) enum ToHost {
    /// The first message: may I come in?
    Hello {
        game: String,
        version: u32,
        belongings: Box<Belongings>,
    },
    /// What the guest wants their hero to do.
    Order(Order),
    /// The guest has moved items, shopped, spent a point… on top of change
    /// number `after` of the host's (see [`crate::belongings`]).
    Belongings {
        belongings: Box<Belongings>,
        after: u32,
    },
    /// Puts the item in the hand on the ground.
    Drop,
    /// What a quest monster has said is over, or the player has closed it.
    SpeechOver,
    /// The dead hero wants to begin again in town.
    Revive,
    /// The player says this to everybody.
    Say(String),
}

/// What the host tells a guest.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) enum ToGuest {
    /// Come in.
    Welcome(Box<Welcome>),
    /// No, and why.
    Refused(Refusal),
    /// What another hero is like (before they first appear, and whenever it
    /// changes, other than their life and so on).
    Hero(HeroId, Box<Character>),
    /// Something of the guest's was changed by the game: change number
    /// `change`.
    Belongings {
        belongings: Box<Belongings>,
        change: u32,
    },
    /// Only that much of it has changed.
    Vitals { vitals: Vitals, change: u32 },
    /// How the quests stand.
    Quests(Box<Quests>),
    /// The guest's hero has come to another area.
    Place(Box<Place>),
    /// Diablo is dead and the host goes on in a harder game with this seed:
    /// the guest's hero is in town there.
    NewGame(u64, Box<Place>),
    /// Townsperson number `0` tells the guest's hero this.
    Talk(usize, Talk),
    /// Somebody came, went or said something.
    News(News),
    /// Something happened to the guest's hero.
    Happened(WorldEvent),
    /// A tick is over.
    Tick {
        now: Box<Snapshot>,
        sounds: Vec<Heard>,
    },
}

/// What the players are told about each other. The first text is always the
/// name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(missing_docs)] // the names say it
pub enum News {
    Joined(String),
    Left(String),
    Said(String, String),
}

/// The longest thing a player can say at once.
pub const LONGEST_SAYING: usize = 80;

/// `text` with only what the fonts can show, and not too long. `None` if
/// nothing is left.
pub(crate) fn saying(text: &str) -> Option<String> {
    let plain = text.chars().filter(|c| c.is_ascii_graphic() || *c == ' ');
    let text: String = plain.take(LONGEST_SAYING).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// All a guest needs to begin.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Welcome {
    pub id: HeroId,
    pub seed: u64,
    pub place: Place,
}

/// An area with everything in it, and where the guest's hero is there.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Place {
    pub(crate) quests: Quests,
    pub(crate) area: SavedArea,
    pub(crate) square: GridPos,
    pub(crate) arrival: Arrival,
}

/// Why somebody can't come in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Refusal {
    Full,
    OtherVersion,
    /// The host plays Diablo and the guest's hero is of Hellfire, or the
    /// other way round.
    OtherGame,
}
