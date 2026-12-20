//! How hard a game is: Normal, Nightmare, Hell, or our own Torment and
//! Inferno. It is chosen when a game begins and stays that way. See `docs/mechanics/difficulty.md`.

use crate::monster_data::Hit;

/// How hard a game is.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
)]
#[allow(missing_docs)] // the names say it
pub enum Difficulty {
    #[default]
    Normal,
    Nightmare,
    Hell,
    /// Our own, harder than Hell.
    Torment,
    /// Our own, the hardest.
    Inferno,
}

impl Difficulty {
    /// All of them, the easiest first.
    pub const ALL: [Difficulty; 5] = [
        Difficulty::Normal,
        Difficulty::Nightmare,
        Difficulty::Hell,
        Difficulty::Torment,
        Difficulty::Inferno,
    ];

    /// The next harder one, if there is one.
    pub fn next(self) -> Option<Difficulty> {
        Difficulty::ALL.get(self as usize + 1).copied()
    }

    /// True if a hero who has beaten Diablo on `beaten` (or on none) may
    /// play this one: Normal, and the one after the hardest beaten.
    pub fn open_after(self, beaten: Option<Difficulty>) -> bool {
        match beaten {
            None => self == Difficulty::Normal,
            Some(beaten) => self as usize <= beaten as usize + 1,
        }
    }

    /// Its name, for the player to read.
    pub fn name(self) -> &'static str {
        self.pick(["Normal", "Nightmare", "Hell", "Torment", "Inferno"])
    }

    /// One of five things, the easiest first.
    fn pick<T: Copy>(self, of: [T; 5]) -> T {
        of[self as usize]
    }

    /// How many times as much life monsters have, and how many points they
    /// get on top.
    pub fn life(self) -> (i32, i32) {
        self.pick([(1, 0), (3, 100), (4, 200), (5, 300), (6, 400)])
    }

    /// The least and the most life (in points) of monsters who have
    /// `range` on Normal.
    pub fn life_range(self, range: (i32, i32)) -> (i32, i32) {
        let (times, more) = self.life();
        (times * range.0 + more, times * range.1 + more)
    }

    /// A monster's attack: it hits more often, and harder.
    pub fn attack(self, mut hit: Hit) -> Hit {
        let harder = |damage| match self {
            Difficulty::Normal => damage,
            Difficulty::Nightmare => 2 * (damage + 2),
            Difficulty::Hell => 4 * damage + 6,
            Difficulty::Torment => 6 * damage + 10,
            Difficulty::Inferno => 8 * damage + 14,
        };
        hit.damage = (harder(hit.damage.0), harder(hit.damage.1));
        hit.to_hit += self.pick([0, 85, 120, 150, 180]);
        hit
    }

    /// What monsters have on top of their armor.
    pub fn armor(self) -> i32 {
        self.pick([0, 50, 80, 110, 140])
    }

    /// How many levels monsters are above their usual one.
    pub fn levels(self) -> i32 {
        self.pick([0, 15, 30, 45, 60])
    }

    /// The experience for a monster worth `exp` on Normal.
    pub fn exp(self, exp: i32) -> i32 {
        let (times, more) = self.pick([(1, 0), (2, 1000), (4, 1000), (6, 1000), (8, 1000)]);
        times * (exp + more)
    }

    /// Gold lies around as if the dungeon were this many levels deeper.
    pub fn gold_levels(self) -> i32 {
        self.pick([0, 16, 32, 48, 64])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harder_games_have_harder_monsters() {
        let hit = Hit {
            to_hit: 10,
            frame: 8,
            damage: (2, 5),
        };
        let of = |d: Difficulty| (d.attack(hit).to_hit, d.attack(hit).damage);
        assert_eq!(of(Difficulty::Normal), (10, (2, 5)));
        assert_eq!(of(Difficulty::Nightmare), (95, (8, 14)));
        assert_eq!(of(Difficulty::Hell), (130, (14, 26)));
        assert_eq!(of(Difficulty::Torment), (160, (22, 40)));
        assert_eq!(of(Difficulty::Inferno), (190, (30, 54)));
        let exp = Difficulty::ALL.map(|d| d.exp(54));
        assert_eq!(exp, [54, 2108, 4216, 6324, 8432]);
        let life = Difficulty::ALL.map(|d| d.life_range((2, 3)));
        assert_eq!(
            life,
            [(2, 3), (106, 109), (208, 212), (310, 315), (412, 418)]
        );
    }
}
