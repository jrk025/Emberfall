//! Tristram's townspeople: data from `data/towners.ron` and their idle
//! animation (see `docs/mechanics/towners.md`).

use serde::Deserialize;

use crate::direction::Direction;
use crate::level::GridPos;
use crate::rng::Rng;

/// Our data file, built into the program.
const TOWNERS_RON: &str = include_str!("../../../data/towners.ron");

/// One townsperson as described in the data file.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TownerData {
    /// Name shown when talking to them.
    pub name: String,
    /// The grid square they stand on.
    pub square: GridPos,
    /// Which way they face.
    pub facing: Direction,
    /// Their CEL sprite in DIABDAT.MPQ.
    pub sprite: String,
    /// Frame width of the sprite.
    pub width: u32,
    /// Frames per direction.
    pub frames: u32,
    /// Ticks each frame is shown.
    pub ticks_per_frame: u32,
    /// Order of frames to show (empty: 0, 1, 2, ...).
    #[serde(default)]
    pub sequence: Vec<u32>,
    /// The sprite has one group per direction.
    #[serde(default)]
    pub directional: bool,
    /// Also blocks the squares north-west, north and north-east of them.
    #[serde(default)]
    pub large: bool,
    /// Starts at a random frame.
    #[serde(default)]
    pub random_start: bool,
    /// Lives only in Hellfire's Tristram.
    #[serde(default)]
    pub hellfire: bool,
}

impl TownerData {
    /// The squares nobody else can stand on.
    pub fn blocked_squares(&self) -> Vec<GridPos> {
        let (x, y) = self.square;
        if self.large {
            vec![(x, y), (x - 1, y), (x - 1, y - 1), (x, y - 1)]
        } else {
            vec![(x, y)]
        }
    }
}

/// The people of Diablo's Tristram, or of Hellfire's, from our data file.
pub fn town_people(hellfire: bool) -> Vec<TownerData> {
    let mut people: Vec<TownerData> =
        ron::from_str(TOWNERS_RON).expect("data/towners.ron is checked by tests");
    people.retain(|p| hellfire || !p.hellfire);
    people
}

/// A townsperson in the running game.
#[derive(Debug, Clone)]
pub struct Towner {
    /// Their data.
    pub data: TownerData,
    /// Position in the frame order.
    step: usize,
    /// Ticks the current frame has been shown.
    ticks: u32,
    /// Doesn't move at all (the wounded townsman while his last words are
    /// heard, and ever after).
    still: bool,
    /// Has said their welcome (Ogden's, once).
    welcomed: bool,
}

impl Towner {
    /// A townsperson at the start of their animation (or a random point).
    pub fn new(data: TownerData, rng: &mut Rng) -> Towner {
        let step = if data.random_start {
            rng.below(data.frames - 1) as usize
        } else {
            0
        };
        Towner {
            data,
            step,
            ticks: 0,
            still: false,
            welcomed: false,
        }
    }

    /// True the first time it is asked: the welcome is said only once.
    pub fn welcome(&mut self) -> bool {
        !std::mem::replace(&mut self.welcomed, true)
    }

    /// Stops moving, as they are now.
    pub fn freeze(&mut self) {
        self.still = true;
    }

    /// Lies dead from now on, under another name (the wounded townsman
    /// after his last words).
    pub fn die(&mut self) {
        self.still = true;
        self.data.name = "Slain Townsman".to_string();
        // His first picture is the one that lies still.
        self.data.sequence.clear();
        self.step = 0;
    }

    fn order_len(&self) -> usize {
        if self.data.sequence.is_empty() {
            self.data.frames as usize
        } else {
            self.data.sequence.len()
        }
    }

    /// Advances the idle animation by one tick.
    pub fn tick(&mut self) {
        if self.still {
            return;
        }
        self.ticks += 1;
        if self.ticks >= self.data.ticks_per_frame {
            self.ticks = 0;
            self.step = (self.step + 1) % self.order_len();
        }
    }

    /// The sprite frame to show now.
    pub fn frame(&self) -> u32 {
        match self.data.sequence.get(self.step) {
            Some(&frame) => frame,
            None => self.step as u32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::talk::Townsperson;

    #[test]
    fn data_file_is_complete_and_consistent() {
        let people = town_people(false);
        assert_eq!(people.len(), 13, "9 people, 3 cows and the grave keeper");
        let mut squares = Vec::new();
        for p in &people {
            assert!(!p.name.is_empty());
            assert!(p.frames > 0 && p.ticks_per_frame > 0, "{}", p.name);
            // (The grave keeper is a zombie.)
            let folder = p.sprite.starts_with("towners\\") || p.sprite.starts_with("monsters\\");
            assert!(folder, "{}", p.name);
            assert!(p.sequence.iter().all(|&f| f < p.frames), "{}", p.name);
            assert!((0..96).contains(&p.square.0) && (0..96).contains(&p.square.1));
            squares.extend(p.blocked_squares());
        }
        let count = squares.len();
        squares.sort();
        squares.dedup();
        assert_eq!(squares.len(), count, "nobody overlaps");
        let last = people.last().unwrap();
        let last = Townsperson::of(&last.name);
        assert_eq!(last, Some(Townsperson::WoundedMan), "the only one who goes");
        let griswold = &people[0];
        assert_eq!((griswold.square, griswold.sequence.len()), ((62, 63), 130));
    }

    #[test]
    fn animation_follows_the_sequence() {
        let mut rng = Rng::new(1);
        let data = town_people(false).remove(0); // Griswold: 4, 5, 6, ... every 3 ticks
        let mut t = Towner::new(data, &mut rng);
        assert_eq!(t.frame(), 4);
        for _ in 0..3 {
            t.tick();
        }
        assert_eq!(t.frame(), 5);
        for _ in 0..(130 - 1) * 3 {
            t.tick();
        }
        assert_eq!(t.frame(), 4, "wraps around");
    }
}
