//! Missiles: everything that flies or burns on its own once thrown —
//! arrows, bolts, fire walls, lightning, explosions (see
//! `docs/mechanics/spells.md`). This module knows how they move and what
//! they are; what they do when they hit is in `world/magic.rs`.

use crate::direction::Direction;
use crate::level::{GridPos, pillar_at, pillar_center};
use crate::math::Vec2;
use crate::monster::MonsterId;
use crate::spell::Spell;

/// Screen-measured pixels (vertical counted double) in one square: missile
/// speeds in the original are pixels per tick on that scale.
pub const PIXELS_PER_SQUARE: f32 = 45.254_834;
/// Speed of an arrow (pixels per tick).
pub const ARROW_SPEED: i32 = 32;
/// Ticks most missiles fly before they drop.
pub const FLIGHT_TICKS: u32 = 256;

/// What a missile hurts with (resistances and immunities go by this).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Element {
    /// Weapons, arrows, holy bolts, bone spirits.
    Physical,
    /// Fire.
    Fire,
    /// Lightning.
    Lightning,
    /// Magic.
    Magic,
    /// Acid (counts as magic for the hero's resistance).
    Acid,
}

/// The short animations left where something bursts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Blast {
    /// A firebolt or magma ball hitting (`magblos`).
    Small,
    /// A fireball or elemental exploding (`bigexp`).
    Big,
    /// A holy bolt hitting (`holyexpl`).
    Holy,
    /// A blood star hitting (`flareexp`).
    Blood,
    /// Acid splashing (`acidspla`).
    AcidSplash,
    /// A charged bolt's spark hitting (`lghning`).
    Spark,
    /// A bone spirit bursting (`sklball9`).
    Bone,
    /// The light around a hero called back to life (`ressur1`).
    Revival,
    /// A flare hitting.
    Flare(Flare),
}

impl Blast {
    /// How many ticks it shows (its frame count; one frame per tick, the
    /// small blast two).
    pub fn ticks(self) -> u32 {
        match self {
            Blast::Small => 20,
            Blast::Big => 15,
            Blast::Holy => 8,
            Blast::Blood => 7,
            Blast::AcidSplash => 8,
            Blast::Spark => 8,
            Blast::Bone => 7,
            Blast::Revival => 16,
            Blast::Flare(Flare::Orange) => 13,
            Blast::Flare(Flare::Yellow | Flare::Blue) => 10,
            Blast::Flare(Flare::Red | Flare::Bone) => 7,
        }
    }
}

/// The colors of the flares that Hellfire's liches, orbs and bone demons
/// throw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Flare {
    /// A lich's.
    Orange,
    /// An arch lich's.
    Yellow,
    /// A psychorb's.
    Blue,
    /// A necromorb's.
    Red,
    /// A bone demon's: blue, too, but it bursts more.
    Bone,
}

/// What kind of missile it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    /// A burning arrow.
    FireArrow,
    /// An arrow with lightning around it.
    LightningArrow,
    /// An arrow.
    Arrow,
    /// A fire bolt.
    Firebolt,
    /// A fireball (explodes around where it stops).
    Fireball,
    /// A holy bolt (hurts only the undead).
    HolyBolt,
    /// A blood star.
    BloodStar,
    /// A flare of one of Hellfire's monsters.
    Flare(Flare),
    /// What a Hork Demon spits out: a Hork Spawn.
    HorkSpawn,
    /// A magma demon's ball.
    MagmaBall,
    /// An acid beast's spit (leaves a puddle).
    Acid,
    /// One wandering spark of Charged Bolt; `pattern` is where it is in its
    /// turn pattern, `straight` the ticks left before the next turn.
    ChargedBolt {
        /// Position in the 16-step turn pattern.
        pattern: u8,
        /// Ticks before the next turn.
        straight: u8,
    },
    /// The invisible head of a lightning bolt: it leaves a [`Kind::Lightning`]
    /// on every square it passes. `thin` for storm demons' lightning.
    LightningHead {
        /// Storm demons' thin lightning.
        thin: bool,
    },
    /// Lightning crackling on one square.
    Lightning {
        /// Storm demons' thin lightning.
        thin: bool,
    },
    /// One flame of a fire wall.
    FireWall,
    /// The invisible builder of a fire wall: grows it a square a tick in
    /// both directions. `left`/`right` are the ends so far (`None` once an
    /// end hit a wall).
    FireWallBuilder {
        /// The end growing one way.
        left: Option<GridPos>,
        /// The end growing the other way.
        right: Option<GridPos>,
    },
    /// One spark of Hellfire's lightning wall.
    LightningWall,
    /// The invisible builder of a lightning wall, see
    /// [`Kind::FireWallBuilder`].
    LightningWallBuilder {
        /// The end growing one way.
        left: Option<GridPos>,
        /// The end growing the other way.
        right: Option<GridPos>,
    },
    /// A rune of Hellfire: it lies there until somebody steps on it.
    Rune(Spell),
    /// One flame of a flame wave.
    FlameWave,
    /// The invisible head of Inferno, spitting flames on the first squares.
    InfernoHead {
        /// Flames spat so far.
        spat: u8,
    },
    /// One flame of Inferno; it shows after `delay` ticks.
    Inferno {
        /// Ticks before it shows.
        delay: u32,
    },
    /// A ball of Nova.
    NovaBall,
    /// Elemental: flies to the clicked square, then seeks a monster.
    Elemental,
    /// Bone Spirit: like Elemental, takes a third of the life it touches.
    BoneSpirit,
    /// The Guardian hydra, spitting fire bolts.
    Guardian,
    /// Flash: a burst around the caster.
    Flash,
    /// An acid puddle.
    AcidPuddle,
    /// A burst animation (does nothing).
    Blast(Blast),
    /// A town portal.
    TownPortal,
    /// Diablo's apocalypse: a blast of fire on the hero's square
    /// (`fireplar`).
    Apocalypse,
    /// The hero's Apocalypse: a blast on a monster's square (`newexp`).
    Doom,
    /// A red portal: to and from Archbishop Lazarus' lair.
    RedPortal,
}

impl Kind {
    /// Portals: they stay until closed, and are kept when the hero leaves
    /// and comes back.
    pub fn is_portal(self) -> bool {
        matches!(self, Kind::TownPortal | Kind::RedPortal)
    }
}

impl Kind {
    /// Missiles that stop on what they hit and at walls.
    pub fn blockable(self) -> bool {
        matches!(
            self,
            Kind::Arrow
                | Kind::FireArrow
                | Kind::LightningArrow
                | Kind::Firebolt
                | Kind::Fireball
                | Kind::HolyBolt
                | Kind::BloodStar
                | Kind::Flare(_)
                | Kind::MagmaBall
                | Kind::Acid
                | Kind::ChargedBolt { .. }
                | Kind::BoneSpirit
        )
    }

    /// An arrow, whatever is around it.
    pub fn is_arrow(self) -> bool {
        matches!(self, Kind::Arrow | Kind::FireArrow | Kind::LightningArrow)
    }

    /// The element it hurts with.
    pub fn element(self) -> Element {
        match self {
            Kind::Arrow
            | Kind::HolyBolt
            | Kind::BoneSpirit
            | Kind::Rune(_)
            | Kind::Blast(_)
            | Kind::Doom
            | Kind::HorkSpawn
            | Kind::Apocalypse => Element::Physical,
            Kind::FireArrow
            | Kind::Firebolt
            | Kind::Fireball
            | Kind::MagmaBall
            | Kind::FireWall
            | Kind::FireWallBuilder { .. }
            | Kind::FlameWave
            | Kind::InfernoHead { .. }
            | Kind::Inferno { .. }
            | Kind::Elemental
            | Kind::Guardian => Element::Fire,
            Kind::LightningArrow
            | Kind::ChargedBolt { .. }
            | Kind::LightningHead { .. }
            | Kind::Lightning { .. }
            | Kind::LightningWall
            | Kind::LightningWallBuilder { .. }
            | Kind::NovaBall => Element::Lightning,
            Kind::BloodStar | Kind::Flare(_) | Kind::Flash | Kind::TownPortal | Kind::RedPortal => {
                Element::Magic
            }
            Kind::Acid | Kind::AcidPuddle => Element::Acid,
        }
    }

    /// True for the invisible helpers that are never drawn.
    pub fn invisible(self) -> bool {
        matches!(
            self,
            Kind::LightningHead { .. }
                | Kind::FireWallBuilder { .. }
                | Kind::LightningWallBuilder { .. }
                | Kind::InfernoHead { .. }
        ) || matches!(self, Kind::Inferno { delay } if delay > 0)
    }
}

/// The spells monsters throw (see "Monsters' spells" in
/// `docs/mechanics/spells.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[allow(missing_docs)] // the names say it
pub enum MonsterSpell {
    Firebolt,
    ChargedBolt,
    Lightning,
    Fireball,
    Flash,
    BloodStar,
    Flare(Flare),
    HorkSpawn,
    MagmaBall,
    ThinLightning,
    Acid,
    Apocalypse,
}

/// Who threw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Owner {
    /// The hero.
    Player,
    /// A monster.
    Monster(MonsterId),
    /// A trap in a wall or a chest (it only hurts the hero).
    Trap,
}

/// A missile in the world.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Missile {
    /// What it is.
    pub kind: Kind,
    /// Who threw it.
    pub owner: Owner,
    /// Which hero threw it, once there are several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hero: Option<u8>,
    /// Hurts the hero too (fire walls).
    pub hurts_player_too: bool,
    /// Where it started.
    pub from: GridPos,
    /// The square it is over.
    pub square: GridPos,
    /// The square it was aimed at (seekers and builders use it).
    pub target: GridPos,
    /// Ticks it has existed.
    pub age: u32,
    /// Ticks it has flown (arrows lose accuracy with distance).
    pub flown: i32,
    /// Ticks left before it goes (or changes, for bolts that burst).
    pub ticks_left: u32,
    /// Damage range in 64ths.
    pub damage: (i32, i32),
    /// The thrower's level (monster level, or character level).
    pub level: i32,
    /// A monster thrower's to-hit (arrows).
    pub to_hit: i32,
    /// The spell level it was cast at.
    pub spell_level: i32,
    /// Which picture group to show (16 or 8 directions, or the phase of a
    /// wall or guardian).
    pub group: usize,
    /// A random first frame, for missiles that start anywhere in their
    /// animation (lightning).
    pub frame_offset: u32,
    /// The way the caster faced (charged bolts zig-zag around it, walls
    /// grow across it).
    pub heading: Direction,
    /// The square whose occupant it last hit (slow missiles hit each one
    /// only once).
    pub last_hit: Option<GridPos>,
    /// World pixel position after the previous and current tick.
    previous: Vec2,
    current: Vec2,
    /// World pixels per tick.
    velocity: Vec2,
}

impl Missile {
    /// A missile of `kind` thrown by `owner` from `from`, aimed at `to`,
    /// moving `speed` pixels per tick (0: stays put). It lasts
    /// [`FLIGHT_TICKS`] unless changed.
    pub fn new(kind: Kind, owner: Owner, from: GridPos, to: GridPos, speed: i32) -> Missile {
        let at = pillar_center(from);
        let mut missile = Missile {
            kind,
            owner,
            hero: None,
            hurts_player_too: false,
            from,
            square: from,
            target: to,
            age: 0,
            flown: 0,
            ticks_left: FLIGHT_TICKS,
            damage: (0, 0),
            level: 0,
            to_hit: 0,
            spell_level: 0,
            group: 0,
            frame_offset: 0,
            last_hit: None,
            heading: Direction::South,
            previous: at,
            current: at,
            velocity: Vec2::new(0.0, 0.0),
        };
        missile.aim(to, speed);
        missile.group = direction16_between(from, to);
        missile
    }

    /// Sets off toward `to` at `speed` pixels per tick from where it is
    /// now (a missile already on `to` stays put).
    pub fn aim(&mut self, to: GridPos, speed: i32) {
        let (dx, dy) = ((to.0 - self.square.0) as f32, (to.1 - self.square.1) as f32);
        if (dx, dy) == (0.0, 0.0) || speed == 0 {
            self.velocity = Vec2::new(0.0, 0.0);
            return;
        }
        // Speed is measured on the grid; turn the step into world pixels.
        let squares_per_tick = speed as f32 / PIXELS_PER_SQUARE;
        let scale = squares_per_tick / (dx * dx + dy * dy).sqrt();
        let (gx, gy) = (dx * scale, dy * scale);
        self.velocity = Vec2::new((gx - gy) * 32.0, (gx + gy) * 16.0);
    }

    /// Stops moving where it is.
    pub fn stop(&mut self) {
        self.velocity = Vec2::new(0.0, 0.0);
    }

    /// True while it moves.
    pub fn is_moving(&self) -> bool {
        self.velocity.x != 0.0 || self.velocity.y != 0.0
    }

    /// Puts it on `square` (not moving between ticks).
    pub fn place(&mut self, square: GridPos) {
        self.square = square;
        self.current = pillar_center(square);
        self.previous = self.current;
    }

    /// Moves one tick on. Returns the squares it entered, in order (more
    /// than one when it is fast: none is skipped).
    pub fn fly(&mut self) -> Vec<GridPos> {
        self.previous = self.current;
        let mut entered = Vec::new();
        if !self.is_moving() {
            return entered;
        }
        // Small sub-steps so a fast missile can't jump over a square.
        let length = (self.velocity.x / 32.0)
            .abs()
            .max((self.velocity.y / 16.0).abs());
        let steps = (length / 0.25).ceil().max(1.0) as i32;
        let part = Vec2::new(
            self.velocity.x / steps as f32,
            self.velocity.y / steps as f32,
        );
        for _ in 0..steps {
            self.current += part;
            let square = pillar_at(self.current);
            if square != self.square {
                self.square = square;
                entered.push(square);
            }
        }
        entered
    }

    /// No time goes by: it is where it was.
    pub(crate) fn hold_still(&mut self) {
        self.previous = self.current;
    }

    /// Takes back the last `part` of a tick's flight, stopping it on the
    /// square it hit (bolts that burst on a wall stay in front of it).
    pub fn back_to(&mut self, square: GridPos) {
        self.square = square;
        self.current = pillar_center(square);
        self.stop();
    }

    /// World pixel position, `alpha` (0–1) of the way from the previous
    /// tick to the current one.
    pub fn interpolated_position(&self, alpha: f32) -> Vec2 {
        self.previous.lerp(self.current, alpha)
    }
}

/// Which of 16 directions a flight along grid vector (`dx`, `dy`) points:
/// 0 is south (down the screen, grid (1, 1)), then clockwise on screen in
/// steps of 22.5° on the grid.
pub fn direction16(dx: f32, dy: f32) -> usize {
    let angle = dy.atan2(dx).to_degrees() - 45.0;
    (angle / 22.5).round().rem_euclid(16.0) as usize
}

/// [`direction16`] from `from` toward `to` (south when they are the same).
pub fn direction16_between(from: GridPos, to: GridPos) -> usize {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    if (dx, dy) == (0, 0) {
        return 0;
    }
    direction16(dx as f32, dy as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missiles_point_and_fly_the_right_way() {
        assert_eq!(direction16(1.0, 1.0), 0, "south");
        assert_eq!(direction16(0.0, 1.0), 2, "south-west");
        assert_eq!(direction16(-1.0, 1.0), 4, "west");
        assert_eq!(direction16(-1.0, -1.0), 8, "north");
        assert_eq!(direction16(1.0, -1.0), 12, "east");
        assert_eq!(direction16(1.0, 0.0), 14, "south-east");

        // An arrow covers 32 / 45.25 of a square a tick: eight squares
        // along one grid axis take about 11 ticks.
        let mut arrow = Missile::new(Kind::Arrow, Owner::Player, (10, 10), (18, 10), ARROW_SPEED);
        let mut entered = Vec::new();
        for _ in 0..12 {
            entered.extend(arrow.fly());
        }
        assert_eq!(entered.first(), Some(&(11, 10)));
        assert_eq!(arrow.square, (18, 10));
        assert!(entered.iter().all(|&(_, y)| y == 10), "{entered:?}");
        assert_eq!(arrow.group, 14);
    }

    #[test]
    fn fast_missiles_skip_no_square() {
        // A fireball at level 15 (speed 50) moves more than a square a
        // tick diagonally on screen, yet enters every square on its way.
        let mut ball = Missile::new(Kind::Fireball, Owner::Player, (10, 10), (30, 10), 50);
        let mut entered = Vec::new();
        for _ in 0..10 {
            entered.extend(ball.fly());
        }
        for (i, square) in entered.iter().enumerate() {
            assert_eq!(*square, (11 + i as i32, 10));
        }
    }
}
