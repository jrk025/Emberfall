//! A monster in the running game: where it is, what it's doing, how hurt
//! it is and which animation frame to show. Its behavior is in
//! [`crate::monster_ai`]; the rules are in `docs/mechanics/monsters.md`.

use crate::arena::Id;
use crate::character::POINT;
use crate::difficulty::Difficulty;
use crate::direction::Direction;
use crate::level::{GridPos, pillar_center};
use crate::math::Vec2;
use crate::missile::MonsterSpell;
use crate::monster_data::{Ability, Ai, Anim, Hit, MonsterKind, Resists, monster_kinds};
use crate::rng::{Dice, Rng};
use crate::save::{is_default, names};
use crate::speech::LineId;
use crate::unique_data::{UniqueKind, uniques};

/// How the world refers to a monster.
pub type MonsterId = Id<Monster>;

/// Ticks a monster stays alert after losing sight of the player.
pub const ALERT_TICKS: u8 = 255;

/// What a monster is doing. Each mode plays one animation; `anim_tick`
/// counts its ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    /// Standing still, waiting for its behavior to decide.
    Stand,
    /// One step from `from` to `to` (both squares are taken meanwhile).
    Walk {
        /// The square being left.
        from: GridPos,
        /// The square being entered.
        to: GridPos,
    },
    /// The normal attack (melee).
    Melee,
    /// The special attack (special animation, special hit).
    SpecialMelee,
    /// Shooting an arrow at `target` (attack animation).
    Shoot {
        /// Where the arrow flies to.
        target: GridPos,
    },
    /// Casting `spell` at `target`: the attack animation, or the special
    /// one if `special` (magma, storm and acid demons). The spell leaves on
    /// that attack's hit frame.
    Cast {
        /// What it throws.
        spell: MonsterSpell,
        /// Where to.
        target: GridPos,
        /// Plays the special animation.
        special: bool,
    },
    /// Playing the special animation without attacking (a Fallen One's
    /// shout, a scavenger eating, a hidden monster appearing).
    Special,
    /// Playing the special animation backwards, then turning invisible.
    FadeOut,
    /// Reeling from a hit.
    Recoil,
    /// Waiting `left` more ticks, facing the player.
    Delay {
        /// Ticks left.
        left: u32,
    },
    /// Turned to stone (a gargoyle): frozen on the first special frame,
    /// healing `heal` 64ths per tick if hurt.
    Stone {
        /// Life regained per tick.
        heal: i32,
    },
    /// Turning to stone: the special animation backwards (a gargoyle about
    /// to heal `heal` per tick).
    Petrify {
        /// Life it will regain per tick once stone.
        heal: i32,
    },
    /// Playing the death animation; becomes a corpse at the end.
    Dying,
}

/// The kind of mode a monster was in before it last stood still (some
/// behaviors react to it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Previous {
    /// Nothing worth noting.
    Other,
    /// Finished a step.
    Walk,
    /// Finished waiting.
    Delay,
    /// Finished shooting.
    Shoot,
    /// Finished reeling from a hit.
    Recoil,
}

/// A longer-term plan some behaviors follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Goal {
    /// No plan: the behavior decides each time.
    Normal,
    /// Swinging round the player in a curve: steps taken so far, and which
    /// way it turns.
    Circle {
        /// Steps taken.
        steps: i32,
        /// Turns clockwise (on screen) or the other way.
        clockwise: bool,
    },
    /// Running away in `dir` (Fallen Ones, bats, hidden monsters);
    /// `left` counts down (or up, for hidden monsters).
    Retreat {
        /// Steps or ticks left (meaning depends on the behavior).
        left: i32,
        /// The way to run.
        dir: Direction,
    },
    /// Fired up by a Fallen One's shout: charge the player for `left` ticks.
    Rush {
        /// Ticks left.
        left: i32,
    },
    /// A hurt scavenger looking for food: `tries` left, and the corpse it
    /// is heading for.
    Feed {
        /// Attempts left.
        tries: i32,
        /// The corpse found, if any.
        corpse: Option<GridPos>,
    },
}

/// A quest monster's talk with the hero, before it fights (see "Talking
/// quest monsters" in `docs/mechanics/quests.md`). While it has one, it
/// stands its ground and can't be struck in melee: clicking it talks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Chat {
    /// What it says next: an id in `data/speech.ron`.
    #[serde(with = "names::line")]
    pub line: LineId,
    /// It has said `line` and waits: for its words to end, or for the
    /// hero to go out of sight (then it has something new to say).
    pub talking: bool,
    /// The one-off part of its talk has happened (an item handed over, a
    /// wall opened).
    pub done: bool,
}

/// Which of the six animations ([`crate::monster_data::ANIMATION_LETTERS`])
/// and which frame to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonsterPose {
    /// 0 stand, 1 walk, 2 attack, 3 got hit, 4 death, 5 special.
    pub animation: usize,
    /// Frame within it.
    pub frame: u32,
}

/// The animation numbers used by [`MonsterPose`].
pub mod anim {
    /// Standing.
    pub const STAND: usize = 0;
    /// Walking.
    pub const WALK: usize = 1;
    /// Attacking or shooting.
    pub const ATTACK: usize = 2;
    /// Reeling from a hit.
    pub const HIT: usize = 3;
    /// Dying (the last frame is the corpse).
    pub const DEATH: usize = 4;
    /// The special animation.
    pub const SPECIAL: usize = 5;
}

/// One monster.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Monster {
    /// Index of its type in [`monster_kinds`].
    #[serde(with = "names::monster")]
    pub kind: usize,
    /// The square it stands on (the one being left, while walking).
    pub square: GridPos,
    /// The way it faces.
    pub facing: Direction,
    /// What it's doing.
    pub mode: Mode,
    /// Ticks into the current mode's animation.
    #[serde(default, skip_serializing_if = "is_default")]
    pub anim_tick: u32,
    /// Ticks the stand animation has run (it loops on its own).
    #[serde(default, skip_serializing_if = "is_default")]
    pub idle_tick: u32,
    /// Life in 64ths.
    pub life: i32,
    /// Maximum life in 64ths.
    pub max_life: i32,
    /// 0–3: higher acts more eagerly.
    pub intelligence: i32,
    /// Ticks it stays alert (255 while it sees the player).
    #[serde(default, skip_serializing_if = "is_default")]
    pub alert: u8,
    /// Where it last saw the player heading.
    pub last_seen: GridPos,
    /// Where the player is heading now (monsters always know this; most
    /// only act on it while alert).
    pub enemy: GridPos,
    /// Its longer-term plan.
    pub goal: Goal,
    /// What it did before it last stood still.
    pub previous: Previous,
    /// Ticks it has stood still since then.
    #[serde(default, skip_serializing_if = "is_default")]
    pub stood: u32,
    /// Ticks the straight way to the player has been blocked.
    #[serde(default, skip_serializing_if = "is_default")]
    pub blocked: u32,
    /// Invisible (the "Hidden" family).
    #[serde(default, skip_serializing_if = "is_default")]
    pub hidden: bool,
    /// Ticks left turned to stone by Stone Curse (0: not).
    #[serde(default, skip_serializing_if = "is_default")]
    pub petrified: u32,
    /// Na-Krul, let out by his own grimoires.
    #[serde(default, skip_serializing_if = "is_default")]
    pub weakened: bool,
    /// It lives in a game of Hellfire.
    #[serde(default, skip_serializing_if = "is_default")]
    pub of_hellfire: bool,
    /// The unique monster it is (index into [`uniques`]), if any.
    #[serde(with = "names::unique_monster::option")]
    #[serde(default, skip_serializing_if = "is_default")]
    pub unique: Option<u8>,
    /// The unique whose pack it belongs to, if it stays with one.
    #[serde(default, skip_serializing_if = "is_default")]
    pub leader: Option<MonsterId>,
    /// A pack member that lost sight of its leader: it acts on its own
    /// until it's back within a few squares.
    #[serde(default, skip_serializing_if = "is_default")]
    pub separated: bool,
    /// A quest monster that wants to talk first.
    #[serde(default, skip_serializing_if = "is_default")]
    pub talk: Option<Chat>,
    /// The heroes who hit it, a bit for each one's number: they share its
    /// experience.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hit_by: u8,
    /// How hard the game is it belongs to (see [`Monster::harden`]).
    #[serde(default, skip_serializing_if = "is_default")]
    difficulty: Difficulty,
    /// Belongs to a unique's pack, whether it stays with it or not.
    #[serde(default, skip_serializing_if = "is_default")]
    in_pack: bool,
    /// Feet position in world pixels after the previous and current tick.
    previous_pos: Vec2,
    current_pos: Vec2,
}

/// Diablo's id in the monster table.
pub const DIABLO: &str = "the_dark_lord";
/// The Butcher's id in the monster table.
pub const THE_BUTCHER: &str = "the_butcher";

impl Monster {
    /// A new monster of type `kind` standing on `square`, with random life
    /// (see [`MonsterKind::life_range`]), facing and point in its stand
    /// animation.
    pub fn spawn(kind: usize, square: GridPos, rng: &mut Rng) -> Monster {
        let data = &monster_kinds()[kind];
        let (low, high) = data.life;
        let mut life = low + rng.below((high - low + 1).max(1) as u32) as i32;
        if data.id == DIABLO && !rng.hellfire() {
            life /= 2;
        }
        let max_life = (life * POINT / 2).max(POINT);
        let stand_length = data.stand.map_or(1, |a| a.length().max(1));
        let at = pillar_center(square);
        let mut monster = Monster {
            kind,
            square,
            facing: Direction::ALL[rng.below(8) as usize],
            mode: Mode::Stand,
            anim_tick: 0,
            idle_tick: rng.below(stand_length),
            life: max_life,
            max_life,
            intelligence: data.intelligence,
            alert: 0,
            last_seen: square,
            enemy: square,
            goal: Goal::Normal,
            previous: Previous::Other,
            stood: 0,
            blocked: 0,
            hidden: data.has(Ability::Hidden),
            petrified: 0,
            weakened: false,
            of_hellfire: rng.hellfire(),
            unique: None,
            leader: None,
            separated: false,
            talk: None,
            hit_by: 0,
            difficulty: Difficulty::Normal,
            in_pack: false,
            previous_pos: at,
            current_pos: at,
        };
        if data.ai == Ai::Gargoyle {
            // Gargoyles wait as statues until the player comes close.
            monster.mode = Mode::Stone { heal: 0 };
        }
        monster
    }

    /// Its type's data.
    pub fn data(&self) -> &'static MonsterKind {
        &monster_kinds()[self.kind]
    }

    /// Turns it into unique monster `index` (see `docs/mechanics/uniques.md`):
    /// its own life (halved in single player), intelligence and the rest.
    pub fn make_unique(&mut self, index: usize) {
        let u = &uniques()[index];
        self.unique = Some(index as u8);
        self.max_life = (u.life * POINT / 2).max(POINT);
        self.life = self.max_life;
        self.intelligence = u.intelligence;
        self.talk = u.talk.as_deref().map(|line| Chat {
            line,
            talking: false,
            done: false,
        });
        // Its behavior may differ from its type's: only gargoyles wait as
        // statues.
        if u.ai == Ai::Gargoyle {
            self.mode = Mode::Stone { heal: 0 };
        } else if matches!(self.mode, Mode::Stone { .. }) {
            self.mode = Mode::Stand;
        }
    }

    /// Half of its life, much of its armor and all it can resist are gone.
    pub fn weaken(&mut self) {
        self.weakened = true;
        self.max_life /= 2;
        self.life = self.life.min(self.max_life);
    }

    /// Makes it a member of `leader`'s pack: twice the life and the
    /// leader's intelligence. (A gargoyle in a pack doesn't wait as a
    /// statue.)
    pub fn join_pack(&mut self, leader: &Monster) {
        self.in_pack = true;
        self.max_life *= 2;
        self.life = self.max_life;
        self.intelligence = leader.intelligence;
        if matches!(self.mode, Mode::Stone { .. }) && self.ai() != Ai::Gargoyle {
            self.mode = Mode::Stand;
        }
    }

    /// Makes it as strong as monsters are in a game on `difficulty`: more
    /// life now, and a higher level, armor and so on from now on (see
    /// `docs/mechanics/difficulty.md`).
    pub fn harden(&mut self, difficulty: Difficulty) {
        self.difficulty = difficulty;
        self.max_life = difficulty.life().0 * self.max_life + self.extra_life();
        self.life = self.max_life;
    }

    /// The part of its life (in 64ths) that it has on top because of the
    /// difficulty, however strong its kind is.
    fn extra_life(&self) -> i32 {
        let extra = self.difficulty.life().1 * POINT;
        if self.in_pack { 2 * extra } else { extra }
    }

    /// How hard the game is it belongs to.
    pub fn difficulty(&self) -> Difficulty {
        self.difficulty
    }

    /// The unique monster it is, if any.
    pub fn unique_data(&self) -> Option<&'static UniqueKind> {
        self.unique.map(|u| &uniques()[usize::from(u)])
    }

    /// Its name: the unique's own, or its type's.
    pub fn name(&self) -> &'static str {
        match self.unique_data() {
            Some(u) => &u.name,
            None => &self.data().name,
        }
    }

    /// Its behavior (a unique can act unlike its type).
    pub fn ai(&self) -> Ai {
        self.unique_data().map_or(self.data().ai, |u| u.ai)
    }

    /// Its normal attack: a unique's damage and chance to hit replace the
    /// type's, and it grows with the difficulty.
    pub fn attack(&self) -> Hit {
        self.with_unique(self.data().attack_hit)
    }

    /// Its special attack, if its type has one.
    pub fn special_attack(&self) -> Option<Hit> {
        self.data().special_hit.map(|h| self.with_unique(h))
    }

    fn with_unique(&self, mut hit: Hit) -> Hit {
        if let Some(u) = self.unique_data() {
            hit.damage = u.damage;
            if let Some(to_hit) = u.to_hit {
                hit.to_hit = to_hit;
            }
        }
        self.difficulty.attack(hit)
    }

    /// Its armor class.
    pub fn armor(&self) -> i32 {
        self.unique_data()
            .and_then(|u| u.armor)
            .unwrap_or(self.data().armor)
            + self.difficulty.armor()
            - if self.weakened { 50 } else { 0 }
    }

    /// Its resistances (a unique's replace its type's, which has others on
    /// Hell).
    pub fn resists(&self) -> Resists {
        match self.unique_data() {
            _ if self.weakened => Resists::default(),
            Some(u) => u.resists,
            None if self.difficulty >= Difficulty::Hell => self.data().hell_resists,
            None => self.data().resists,
        }
    }

    /// Experience for killing it, before the level adjustment: twice the
    /// type's for a unique.
    pub fn exp(&self) -> i32 {
        let exp = self.difficulty.exp(self.data().exp);
        if self.unique.is_some() { 2 * exp } else { exp }
    }

    /// Monster level (used in the hit formulas and for experience): a
    /// unique's is higher than its type's, and everybody's is higher in a
    /// harder game. (The table has the expansion's level for Diablo: in the
    /// original game it is 15 lower.)
    pub fn level(&self) -> i32 {
        let level = match self.unique_data() {
            Some(u) => u.monster_level(),
            None if self.data().id == DIABLO && !self.of_hellfire => self.data().level - 15,
            None => self.data().level,
        };
        level + self.difficulty.levels()
    }

    /// The light it carries (uniques light up the squares around them).
    pub fn light_radius(&self) -> u8 {
        if self.unique.is_some() { 3 } else { 0 }
    }

    /// True until it starts dying.
    pub fn is_alive(&self) -> bool {
        self.mode != Mode::Dying && self.life / POINT > 0
    }

    /// The square it is heading for in this step (its own square when not
    /// walking).
    pub fn future_square(&self) -> GridPos {
        match self.mode {
            Mode::Walk { to, .. } => to,
            _ => self.square,
        }
    }

    /// The squares it takes up: both while walking (the same one twice
    /// otherwise).
    pub fn squares(&self) -> [GridPos; 2] {
        match self.mode {
            Mode::Walk { from, to } => [from, to],
            _ => [self.square, self.square],
        }
    }

    /// Walking distance to the player's destination square.
    pub fn distance_to_enemy(&self) -> i32 {
        distance(self.square, self.enemy)
    }

    /// Changes mode, restarting the animation count.
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.anim_tick = 0;
    }

    /// Back to standing after `finished`, which the behaviors remember.
    pub fn stand(&mut self, finished: Previous) {
        self.set_mode(Mode::Stand);
        self.previous = finished;
        self.stood = 0;
        // The stand animation starts over, except after waiting (it was
        // already playing).
        if finished != Previous::Delay {
            self.idle_tick = 0;
        }
    }

    /// The animation `mode` plays, as an index (see [`anim`]).
    fn animation_of(mode: Mode) -> usize {
        match mode {
            Mode::Stand | Mode::Delay { .. } => anim::STAND,
            Mode::Walk { .. } => anim::WALK,
            Mode::Melee | Mode::Shoot { .. } | Mode::Cast { special: false, .. } => anim::ATTACK,
            Mode::Recoil => anim::HIT,
            Mode::Dying => anim::DEATH,
            Mode::SpecialMelee
            | Mode::Cast { special: true, .. }
            | Mode::Special
            | Mode::FadeOut
            | Mode::Stone { .. }
            | Mode::Petrify { .. } => anim::SPECIAL,
        }
    }

    /// The table's numbers for animation `index` (stand stands in for a
    /// missing animation, for example the golem has no stand).
    pub fn anim_data(&self, index: usize) -> Anim {
        let all = self.data().animations();
        all[index].or(all[anim::WALK]).unwrap_or(Anim {
            frames: 1,
            ticks: 1,
        })
    }

    /// The current mode's animation length in ticks.
    pub fn mode_length(&self) -> u32 {
        self.anim_data(Monster::animation_of(self.mode)).length()
    }

    /// Which animation and frame to show now.
    pub fn pose(&self) -> MonsterPose {
        let animation = Monster::animation_of(self.mode);
        let data = self.anim_data(animation);
        let frame = match self.mode {
            Mode::Stand | Mode::Delay { .. } => {
                self.idle_tick / data.ticks.max(1) % data.frames.max(1)
            }
            // Frozen on the first frame.
            Mode::Stone { .. } => 0,
            // Played backwards.
            Mode::FadeOut | Mode::Petrify { .. } => {
                data.frames.saturating_sub(1) - data.frame_at(self.anim_tick)
            }
            _ => data.frame_at(self.anim_tick),
        };
        MonsterPose { animation, frame }
    }

    /// Runs one tick in which it only finishes what it is doing: what
    /// [`crate::monster_ai::update`] does, without deciding anything. Other
    /// computers show a monster like this until the host says otherwise.
    pub(crate) fn drift(&mut self) {
        if self.mode == Mode::Dying {
            self.anim_tick += 1;
            return;
        }
        if self.petrified > 0 {
            self.petrified -= 1;
            return;
        }
        crate::monster_ai::regenerate(self);
        self.anim_tick += 1;
        let over = self.anim_tick >= self.mode_length();
        match self.mode {
            Mode::Stand => self.waits(),
            Mode::Delay { left: 0 } => {
                self.idle_tick += 1;
                self.stand(Previous::Delay);
                self.waits();
            }
            Mode::Delay { left } => {
                self.idle_tick += 1;
                self.mode = Mode::Delay { left: left - 1 };
            }
            Mode::Stone { .. } => self.anim_tick = 0,
            Mode::Petrify { heal } if over => self.set_mode(Mode::Stone { heal }),
            Mode::Petrify { .. } | Mode::Dying => {}
            mode if over => {
                match mode {
                    Mode::Walk { to, .. } => self.square = to,
                    Mode::FadeOut => self.hidden = true,
                    _ => {}
                }
                self.stand(Previous::Other);
                self.waits();
            }
            _ => {}
        }
        self.update_position();
    }

    /// A tick of standing.
    fn waits(&mut self) {
        self.anim_tick = 0;
        self.idle_tick += 1;
    }

    /// True if nobody can see a difference between it and `other` (what
    /// they are up to is another matter).
    pub(crate) fn looks_like(&self, other: &Monster) -> bool {
        self.kind == other.kind
            && self.unique == other.unique
            && self.square == other.square
            && self.facing == other.facing
            && self.mode == other.mode
            && (self.anim_tick, self.idle_tick) == (other.anim_tick, other.idle_tick)
            && (self.life, self.max_life) == (other.life, other.max_life)
            && self.hidden == other.hidden
            && self.petrified == other.petrified
            && self.talk.is_some() == other.talk.is_some()
            && self.current_pos == other.current_pos
    }

    /// Twice as hard to kill, for several heroes (a hero alone meets
    /// monsters with half the life of the tables). What the difficulty adds
    /// is the same for everybody.
    pub(crate) fn toughen(&mut self) {
        let wounds = self.max_life - self.life;
        self.max_life = 2 * self.max_life - self.extra_life();
        self.life = self.max_life - 2 * wounds;
    }

    /// Moves the drawing position along a step (or onto its square).
    pub fn update_position(&mut self) {
        self.previous_pos = self.current_pos;
        self.current_pos = match self.mode {
            Mode::Walk { from, to } => {
                let t = self.anim_tick as f32 / self.mode_length().max(1) as f32;
                pillar_center(from).lerp(pillar_center(to), t)
            }
            _ => pillar_center(self.square),
        };
    }

    /// No time goes by: it is where it was.
    pub(crate) fn hold_still(&mut self) {
        self.previous_pos = self.current_pos;
    }

    /// Jumps the drawing position onto its square (no sliding), for example after
    /// a step was cut short.
    pub fn snap(&mut self) {
        self.current_pos = pillar_center(self.square);
        self.previous_pos = self.current_pos;
    }

    /// Feet position in world pixels, `alpha` (0–1) of the way from the
    /// previous tick to the current one.
    pub fn interpolated_position(&self, alpha: f32) -> Vec2 {
        self.previous_pos.lerp(self.current_pos, alpha)
    }

    /// The square in whose drawing turn it is drawn: while walking, the one
    /// of the two squares further in front.
    pub fn draw_square(&self) -> GridPos {
        match self.mode {
            Mode::Walk { from, to } => (from.0.max(to.0), from.1.max(to.1)),
            _ => self.square,
        }
    }
}

/// Walking distance between two squares: the larger of the x and y
/// differences (a diagonal step counts as one).
pub fn distance(a: GridPos, b: GridPos) -> i32 {
    (a.0 - b.0).abs().max((a.1 - b.1).abs())
}

/// A dead monster's body on the floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Corpse {
    /// The monster's type (its death animation's last frame is drawn).
    #[serde(with = "names::monster")]
    pub kind: usize,
    /// Where it lies.
    pub square: GridPos,
    /// The way it fell.
    pub facing: Direction,
    /// The unique monster it was (its body keeps its colors).
    #[serde(with = "names::unique_monster::option")]
    #[serde(default, skip_serializing_if = "is_default")]
    pub unique: Option<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monster_data::kind_index;

    #[test]
    fn spawned_monsters_get_half_the_table_life_and_a_stand_frame() {
        let zombie = kind_index("zombie").unwrap();
        let mut rng = Rng::new(1);
        for _ in 0..50 {
            let m = Monster::spawn(zombie, (20, 20), &mut rng);
            // 4–7 points, halved: 2–3.5.
            assert!((2 * POINT..=7 * POINT / 2).contains(&m.max_life));
            assert_eq!(m.life, m.max_life);
            assert!(m.is_alive());
            assert_eq!(m.pose().animation, anim::STAND);
            assert!(m.pose().frame < 11);
        }
        let gargoyle = Monster::spawn(kind_index("gargoyle").unwrap(), (5, 5), &mut rng);
        assert_eq!(gargoyle.mode, Mode::Stone { heal: 0 });
        assert_eq!(
            gargoyle.pose(),
            MonsterPose {
                animation: anim::SPECIAL,
                frame: 0
            }
        );
        let hidden = Monster::spawn(kind_index("hidden").unwrap(), (5, 5), &mut rng);
        assert!(hidden.hidden);
    }

    #[test]
    fn steps_slide_and_poses_follow_the_mode() {
        let zombie = kind_index("zombie").unwrap();
        let mut m = Monster::spawn(zombie, (10, 10), &mut Rng::new(2));
        m.set_mode(Mode::Walk {
            from: (10, 10),
            to: (11, 10),
        });
        assert_eq!(m.mode_length(), 24, "zombies are slow");
        m.anim_tick = 12;
        m.update_position();
        let halfway = pillar_center((10, 10)).lerp(pillar_center((11, 10)), 0.5);
        assert!((m.interpolated_position(1.0) - halfway).length() < 1e-3);
        assert_eq!(m.draw_square(), (11, 10));
        assert_eq!(m.future_square(), (11, 10));
        assert_eq!(
            m.pose(),
            MonsterPose {
                animation: anim::WALK,
                frame: 12
            }
        );
        m.set_mode(Mode::Melee);
        m.anim_tick = 40;
        assert_eq!(m.pose().frame, 11, "holds the last frame");
        assert_eq!(distance((0, 0), (3, -2)), 3);
    }
}
