//! Quests: which of the original's a game has, and how far the hero got with
//! each (see `docs/mechanics/quests.md`). The table is in
//! `data/quests.ron`; what starts, moves on and ends each quest is spread
//! over the townspeople's talk, the quest monsters and objects, and the
//! levels.

use std::sync::OnceLock;

use serde::Deserialize;

use crate::difficulty::Difficulty;
use crate::rng::Rng;
use crate::save::is_default;
use crate::speech::LineId;

/// Our data file, built into the program.
const QUESTS_RON: &str = include_str!("../../../data/quests.ron");

/// One quest's fixed data.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct QuestData {
    /// Our id ("magic_rock").
    pub id: String,
    /// Its name in the quest log.
    pub name: String,
    /// The dungeon level it takes place on.
    pub level: u8,
    /// The spoken line the quest log repeats, at first (see
    /// [`Quests::log_line`]).
    pub line: String,
}

/// The table of all quests, in the original order.
fn quest_table() -> &'static [QuestData] {
    static TABLE: OnceLock<Vec<QuestData>> = OnceLock::new();
    TABLE.get_or_init(|| ron::from_str(QUESTS_RON).expect("data/quests.ron is checked by tests"))
}

/// The quests in the table's order: Diablo's sixteen, then Hellfire's eight.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[allow(missing_docs)] // the names say it
pub enum QuestId {
    MagicRock,
    BlackMushroom,
    Gharbad,
    Zhar,
    Lachdanan,
    Diablo,
    Butcher,
    OgdensSign,
    HallsOfTheBlind,
    Valor,
    AnvilOfFury,
    WarlordOfBlood,
    KingLeoric,
    PoisonedWater,
    ChamberOfBone,
    Lazarus,
    GraveMatters,
    FarmersOrchard,
    LittleGirl,
    WanderingTrader,
    Defiler,
    NaKrul,
    Cornerstone,
    Jersey,
}

/// How many quests Diablo has.
const OF_DIABLO: usize = 16;
/// How many Hellfire adds.
const OF_HELLFIRE: usize = 8;
/// Those of Hellfire's that a usual game of it has. (The others are in its
/// files, but the original never shows them by itself.)
const IN_HELLFIRE: [QuestId; 4] = [
    QuestId::GraveMatters,
    QuestId::FarmersOrchard,
    QuestId::Defiler,
    QuestId::NaKrul,
];

impl QuestId {
    /// Every quest, in the table's order.
    pub const ALL: [QuestId; OF_DIABLO + OF_HELLFIRE] = [
        QuestId::MagicRock,
        QuestId::BlackMushroom,
        QuestId::Gharbad,
        QuestId::Zhar,
        QuestId::Lachdanan,
        QuestId::Diablo,
        QuestId::Butcher,
        QuestId::OgdensSign,
        QuestId::HallsOfTheBlind,
        QuestId::Valor,
        QuestId::AnvilOfFury,
        QuestId::WarlordOfBlood,
        QuestId::KingLeoric,
        QuestId::PoisonedWater,
        QuestId::ChamberOfBone,
        QuestId::Lazarus,
        QuestId::GraveMatters,
        QuestId::FarmersOrchard,
        QuestId::LittleGirl,
        QuestId::WanderingTrader,
        QuestId::Defiler,
        QuestId::NaKrul,
        QuestId::Cornerstone,
        QuestId::Jersey,
    ];

    /// Its fixed data.
    pub fn data(self) -> &'static QuestData {
        &quest_table()[self as usize]
    }
}

/// The Black Mushroom's steps (its [`QuestState::step`]).
pub mod mushroom {
    /// The fungal tome lies on the quest's level.
    pub const TOME_ON_LEVEL: u8 = 1;
    /// Adria has the tome (the quest starts).
    pub const TOME_GIVEN: u8 = 2;
    /// The mushroom patch gave the mushroom.
    pub const MUSHROOM_OUT: u8 = 3;
    /// The hero picked the mushroom up.
    pub const MUSHROOM_PICKED: u8 = 4;
    /// Adria has the mushroom and wants a demon's brain for Pepin.
    pub const MUSHROOM_GIVEN: u8 = 5;
    /// A monster dropped the brain.
    pub const BRAIN_DROPPED: u8 = 6;
    /// Pepin has the brain and gave the hero the spectral elixir.
    pub const BRAIN_GIVEN: u8 = 7;
    /// What [`QuestState::told`](super::QuestState::told) is once Adria has
    /// said to take the brain to Pepin.
    pub const SENT_TO_PEPIN: u8 = 2;
}

/// Ogden's Sign's steps.
pub mod sign {
    /// Ogden asked the hero to look for his sign.
    pub const OGDEN_ASKED: u8 = 1;
    /// Snotspill asked the hero to bring it to him.
    pub const SNOTSPILL_ASKED: u8 = 2;
    /// The sign went to Ogden or to Snotspill (who then attacks).
    pub const HANDED_OVER: u8 = 3;
}

/// Gharbad the Weak's steps.
pub mod gharbad {
    /// He promised something and the hero went away: it's ready.
    pub const FIRST_READY: u8 = 1;
    /// He handed it over.
    pub const FIRST_GIVEN: u8 = 2;
    /// He says his next piece is nearly done.
    pub const SECOND_NEARLY_DONE: u8 = 3;
    /// He says it's done (and attacks once he has said so).
    pub const SECOND_READY: u8 = 4;
    /// He attacks.
    pub const ATTACKING: u8 = 5;
}

/// Zhar the Mad's steps.
pub mod zhar {
    /// He gave the hero a book.
    pub const BOOK_GIVEN: u8 = 1;
    /// The hero came back: he is angry.
    pub const ANGRY: u8 = 2;
    /// He attacks.
    pub const ATTACKING: u8 = 3;
}

/// The Warlord of Blood's steps.
pub mod warlord {
    /// He is speaking.
    pub const TALKING: u8 = 2;
    /// He attacks.
    pub const ATTACKING: u8 = 3;
}

/// Lachdanan's steps: `step` 1 once the golden elixir lies on the level
/// below; `told` as below.
pub mod veil {
    /// The hero went away after Lachdanan's plea (`told`).
    pub const CAME_BACK: u8 = 1;
    /// Lachdanan has the elixir and left the Veil of Steel (`told`).
    pub const VEIL_GIVEN: u8 = 2;
}

/// The Archbishop Lazarus quest's steps (on his level).
pub mod betrayer {
    /// Lazarus is speaking.
    pub const TALKING: u8 = 5;
    /// He and his helpers attack.
    pub const ATTACKING: u8 = 6;
    /// He is dead.
    pub const DEAD: u8 = 7;
}

/// Na-Krul's steps: how far his three grimoires have been read in order.
pub mod na_krul {
    /// The first was read.
    pub const FIRST_READ: u8 = 1;
    /// Then the second.
    pub const SECOND_READ: u8 = 2;
    /// Then the third: he is let out, weakened.
    pub const WEAKENED: u8 = 3;
}

/// Where a quest stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Status {
    /// This game doesn't have it.
    NotInGame,
    /// In the game, not begun yet.
    #[default]
    NotStarted,
    /// Under way.
    Active,
    /// Finished.
    Done,
}

/// How far the hero got with one quest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct QuestState {
    /// Where it stands.
    pub status: Status,
    /// The hero has heard of it: it shows in the quest log.
    pub in_log: bool,
    /// Quest-specific progress (each quest's steps are listed with its
    /// rules in `quests.md`); starts at 0.
    pub step: u8,
    /// Quest-specific: the hero has been told about it (0 = not yet), or
    /// how far the townsperson's part has gone.
    pub told: u8,
}

/// The single player quest groups: from each, one quest is left out of a
/// game (so a game has two of the first three groups' quests and one of
/// the last).
const GROUPS: [&[QuestId]; 4] = [
    &[QuestId::Butcher, QuestId::OgdensSign, QuestId::Gharbad],
    &[QuestId::HallsOfTheBlind, QuestId::MagicRock, QuestId::Valor],
    &[QuestId::BlackMushroom, QuestId::Zhar, QuestId::AnvilOfFury],
    &[QuestId::Lachdanan, QuestId::WarlordOfBlood],
];

/// Salt for the quest dice (so they don't repeat a level's).
const QUEST_SALT: u64 = 0x5155_4553_5453;

/// The quests of one game, and how hard it is.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Quests {
    states: [QuestState; OF_DIABLO],
    /// The same for Hellfire's quests.
    #[serde(default = "none_of_hellfire", skip_serializing_if = "are_none")]
    of_hellfire: [QuestState; OF_HELLFIRE],
    /// Which of the town's other ways down are open: bit `n` for the one to
    /// dungeon level `n` (see [`crate::town::WAYS`]).
    #[serde(default, skip_serializing_if = "is_default")]
    ways: u32,
    /// The dungeon has the shortcuts up to town (games begun before there
    /// were any don't).
    #[serde(default, skip_serializing_if = "is_default")]
    pub shortcuts: bool,
    /// Which of the three tales the story books of levels 4, 8 and 12
    /// tell (0–2).
    pub tale: u8,
    /// The areas the hero has left at least once: bit 0 is the town, bit
    /// `n` dungeon level `n` (the townspeople's talk depends on it), and
    /// bits 28–31 the quest levels.
    visited: u32,
    /// How hard the game is. It is kept here because whatever makes or keeps
    /// an area knows the quests. (Games saved before there was a choice are
    /// Normal.)
    #[serde(default, skip_serializing_if = "is_default")]
    pub difficulty: Difficulty,
    /// It is a game of Hellfire.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hellfire: bool,
    /// The twists picked when the game began (our own).
    #[serde(default, skip_serializing_if = "is_default")]
    pub rules: crate::rules::Rules,
}

fn none_of_hellfire() -> [QuestState; OF_HELLFIRE] {
    let none = QuestState {
        status: Status::NotInGame,
        ..QuestState::default()
    };
    [none; OF_HELLFIRE]
}

fn are_none(states: &[QuestState; OF_HELLFIRE]) -> bool {
    *states == none_of_hellfire()
}

impl Quests {
    /// The quests of the single player game with this `seed`: one of King
    /// Leoric and the Poisoned Water Supply is left out, and one quest of
    /// each group (see `quests.md`). The same seed always gives the same
    /// quests.
    pub fn new(seed: u64) -> Quests {
        let mut quests = Quests::every();
        let mut rng = Rng::new(seed ^ QUEST_SALT);
        let pair = [QuestId::KingLeoric, QuestId::PoisonedWater];
        quests.leave_out(pair[rng.below(2) as usize]);
        for group in GROUPS {
            quests.leave_out(group[rng.below(group.len() as u32) as usize]);
        }
        quests.tale = rng.below(3) as u8;
        quests
    }

    /// Every quest in the game, none begun (for tests).
    pub fn every() -> Quests {
        Quests {
            states: [QuestState::default(); OF_DIABLO],
            of_hellfire: none_of_hellfire(),
            ways: 0,
            shortcuts: true,
            tale: 0,
            visited: 0,
            difficulty: Difficulty::Normal,
            hellfire: false,
            rules: crate::rules::Rules::default(),
        }
    }

    /// The same quests in a game of Hellfire, or of Diablo.
    pub fn of_hellfire(mut self, hellfire: bool) -> Quests {
        self.hellfire = hellfire;
        if !hellfire {
            self.of_hellfire = none_of_hellfire();
        } else if are_none(&self.of_hellfire) {
            for id in IN_HELLFIRE {
                self.get_mut(id).status = Status::NotStarted;
            }
        }
        self
    }

    /// The town's way down to dungeon level `depth` opens for good.
    pub fn open_way(&mut self, depth: u8) {
        self.ways |= 1 << depth;
    }

    /// Is the town's way down to dungeon level `depth` open?
    pub fn way_is_open(&self, depth: u8) -> bool {
        self.ways & (1 << depth) != 0
    }

    /// The same quests in a game as hard as `difficulty`.
    pub fn on(mut self, difficulty: Difficulty) -> Quests {
        self.difficulty = difficulty;
        self
    }

    /// The hero left dungeon level `depth` (0: the town): from now on it
    /// counts as visited.
    pub fn leave(&mut self, depth: u8) {
        self.visited |= 1 << depth;
    }

    /// The hero left quest level `level`: from now on it counts as
    /// visited.
    pub fn leave_quest_level(&mut self, level: crate::quest_level::QuestLevel) {
        self.visited |= quest_level_bit(level);
    }

    /// Has the hero been to (and left) quest level `level`?
    pub fn visited_quest_level(&self, level: crate::quest_level::QuestLevel) -> bool {
        self.visited & quest_level_bit(level) != 0
    }

    /// Has the hero been to (and left) dungeon level `depth` (0: the
    /// town)?
    pub fn visited(&self, depth: u8) -> bool {
        self.visited & (1 << depth) != 0
    }

    fn leave_out(&mut self, id: QuestId) {
        self.get_mut(id).status = Status::NotInGame;
    }

    /// Quest `id`'s state.
    pub fn get(&self, id: QuestId) -> &QuestState {
        let n = id as usize;
        match n.checked_sub(OF_DIABLO) {
            Some(n) => &self.of_hellfire[n],
            None => &self.states[n],
        }
    }

    /// Quest `id`'s state, to change.
    pub fn get_mut(&mut self, id: QuestId) -> &mut QuestState {
        let n = id as usize;
        match n.checked_sub(OF_DIABLO) {
            Some(n) => &mut self.of_hellfire[n],
            None => &mut self.states[n],
        }
    }

    /// Does this game have quest `id`?
    pub fn in_game(&self, id: QuestId) -> bool {
        self.get(id).status != Status::NotInGame
    }

    /// Does this game have quest `id`, and does it take place on dungeon
    /// level `depth`?
    pub fn on_level(&self, id: QuestId, depth: u8) -> bool {
        self.in_game(id) && id.data().level == depth
    }

    /// The quest's status.
    pub fn status(&self, id: QuestId) -> Status {
        self.get(id).status
    }

    /// Starts quest `id` (if this game has it and it isn't under way or
    /// done) and puts it in the log.
    pub fn start(&mut self, id: QuestId) {
        let q = self.get_mut(id);
        if q.status == Status::NotStarted {
            q.status = Status::Active;
        }
        if q.status != Status::NotInGame {
            q.in_log = true;
        }
    }

    /// Finishes quest `id` (if this game has it).
    pub fn finish(&mut self, id: QuestId) {
        let q = self.get_mut(id);
        if q.status != Status::NotInGame {
            q.status = Status::Done;
        }
    }

    /// What the quest log repeats of quest `id`: the line that gave the hero
    /// the quest, or what Adria has asked for since.
    pub fn log_line(&self, id: QuestId) -> LineId {
        let q = self.get(id);
        if id != QuestId::BlackMushroom {
            return &id.data().line;
        }
        match (q.step >= mushroom::MUSHROOM_GIVEN, q.told) {
            (true, mushroom::SENT_TO_PEPIN) => "mush11",
            (true, _) => "mush10",
            (false, 0) => &id.data().line,
            (false, _) => "mush9",
        }
    }

    /// The quests in the log: those under way first, then the finished
    /// ones, each in the table's order.
    pub fn log(&self) -> Vec<(QuestId, Status)> {
        // By level; Diablo comes last.
        let mut ids = QuestId::ALL;
        ids.sort_by_key(|&id| (id.data().level, id == QuestId::Diablo));
        let shown = |done: bool| {
            ids.into_iter().filter(move |&id| {
                let q = self.get(id);
                q.in_log && (q.status == Status::Done) == done
            })
        };
        shown(false)
            .chain(shown(true))
            .map(|id| (id, self.status(id)))
            .collect()
    }
}

/// The bit of [`Quests`]' `visited` for quest level `level`: after those of
/// the town and the 24 dungeon levels.
fn quest_level_bit(level: crate::quest_level::QuestLevel) -> u32 {
    1 << (28 + level as u32)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_saved_without_a_difficulty_are_normal() {
        let normal = Quests::new(5);
        let text = ron::to_string(&normal).unwrap();
        assert!(!text.contains("difficulty"), "as it always was: {text}");
        assert_eq!(ron::from_str::<Quests>(&text).unwrap(), normal);
        let hell = normal.on(Difficulty::Hell);
        let text = ron::to_string(&hell).unwrap();
        assert_eq!(ron::from_str::<Quests>(&text).unwrap(), hell);
    }
    use crate::speech::speech;

    #[test]
    fn the_table_matches_the_list() {
        assert_eq!(quest_table().len(), 24, "16 of Diablo, 8 of Hellfire");
        for id in QuestId::ALL {
            assert!(speech(&id.data().line).scroll);
        }
        assert_eq!(QuestId::Butcher.data().name, "The Butcher");
        assert_eq!(QuestId::Butcher.data().level, 2);
        assert_eq!(QuestId::KingLeoric.data().level, 3);
        assert_eq!(QuestId::Lazarus.data().id, "lazarus");
    }

    #[test]
    fn a_game_gets_eleven_quests_by_the_original_rules() {
        let mut left_out_counts = [0; 24];
        for seed in 0..300 {
            let quests = Quests::new(seed);
            let in_game = QuestId::ALL.iter().filter(|&&q| quests.in_game(q)).count();
            assert_eq!(in_game, 11, "seed {seed}");
            // Exactly one of the pair, and one of each group, is left out.
            let out = |ids: &[QuestId]| ids.iter().filter(|&&q| !quests.in_game(q)).count();
            assert_eq!(out(&[QuestId::KingLeoric, QuestId::PoisonedWater]), 1);
            for group in GROUPS {
                assert_eq!(out(group), 1);
            }
            // These are always there.
            for always in [QuestId::Diablo, QuestId::Lazarus, QuestId::ChamberOfBone] {
                assert!(quests.in_game(always));
            }
            assert_eq!(quests, Quests::new(seed), "the seed decides");
            assert!(!quests.in_game(QuestId::NaKrul), "that is Hellfire's");
            for id in QuestId::ALL {
                if !quests.in_game(id) {
                    left_out_counts[id as usize] += 1;
                }
            }
        }
        // Every quest that can be left out sometimes is.
        for id in [QuestId::KingLeoric, QuestId::Butcher, QuestId::Lachdanan] {
            assert!(left_out_counts[id as usize] > 50, "{id:?}");
        }
    }

    #[test]
    fn the_log_repeats_what_was_said_last() {
        let mut quests = Quests::every();
        assert_eq!(quests.log_line(QuestId::KingLeoric), "king2");
        let id = QuestId::BlackMushroom;
        assert_eq!(quests.log_line(id), "mush8");
        quests.get_mut(id).told = 1;
        assert_eq!(quests.log_line(id), "mush9");
        quests.get_mut(id).step = mushroom::MUSHROOM_GIVEN;
        assert_eq!(quests.log_line(id), "mush10");
        quests.get_mut(id).told = mushroom::SENT_TO_PEPIN;
        assert_eq!(quests.log_line(id), "mush11");
    }

    #[test]
    fn starting_and_finishing_fill_the_log() {
        let mut quests = Quests::every();
        assert!(quests.log().is_empty());
        quests.start(QuestId::Butcher);
        quests.start(QuestId::MagicRock);
        quests.finish(QuestId::MagicRock);
        quests.start(QuestId::Valor);
        assert_eq!(
            quests.log(),
            vec![
                (QuestId::Butcher, Status::Active),
                (QuestId::Valor, Status::Active),
                (QuestId::MagicRock, Status::Done),
            ]
        );
        // A quest this game doesn't have never starts.
        let mut quests = Quests::new(1);
        let missing = *QuestId::ALL.iter().find(|&&q| !quests.in_game(q)).unwrap();
        quests.start(missing);
        quests.finish(missing);
        assert_eq!(quests.status(missing), Status::NotInGame);
        assert!(quests.log().is_empty());
        assert!(quests.on_level(QuestId::Diablo, 15));
        assert!(!quests.on_level(QuestId::Diablo, 16));
    }
}
