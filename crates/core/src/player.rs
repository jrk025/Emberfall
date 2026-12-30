//! The player character: walking square by square along a path, swinging,
//! blocking, flinching and dying, and which animation frame to show (see
//! `docs/mechanics/player-movement.md` and `docs/mechanics/combat.md`).

use crate::character::{Character, WeaponLook};
use crate::direction::Direction;
use crate::item_data::School;
use crate::level::{GridPos, pillar_center};
use crate::math::Vec2;
use crate::path::{Terrain, can_step, find_path, step};

/// Ticks to walk one square (0.4 s).
pub const WALK_TICKS: u32 = 8;
/// A step is made of so many parts, and each walk frame shows for
/// [`FRAME_PARTS`] of them.
const STEP_PARTS: u32 = WALK_TICKS * WALK_PACE;
const FRAME_PARTS: u32 = STEP_PARTS / WALK_FRAMES;
/// How many parts of a step one tick makes, and with the fast walk (five
/// ticks a step).
pub(crate) const WALK_PACE: u32 = 5;
pub(crate) const FAST_PACE: u32 = 8;
/// Ticks each stand-animation frame is shown.
pub const STAND_TICKS_PER_FRAME: u32 = 4;
/// Frames in the town stand animation.
pub const TOWN_STAND_FRAMES: u32 = 20;
/// Frames in the walk animation.
pub const WALK_FRAMES: u32 = 8;
/// Ticks each block frame is shown.
pub const BLOCK_TICKS_PER_FRAME: u32 = 3;
/// Frames of a block that things which make it faster leave.
const FAST_BLOCK_FRAMES: u32 = 2;
/// Frames of the death animation.
pub const DEATH_FRAMES: u32 = 20;
/// Ticks each death frame is shown.
pub const DEATH_TICKS_PER_FRAME: u32 = 2;

/// What the player is doing right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Activity {
    /// Standing still for `ticks` ticks.
    Standing {
        /// Ticks spent standing (drives the idle animation).
        ticks: u32,
    },
    /// Walking from one square to the next.
    Walking {
        /// The square being left.
        from: GridPos,
        /// The square being entered.
        to: GridPos,
        /// Parts of this step done so far (0..STEP_PARTS).
        done: u32,
    },
    /// Swinging the weapon (in the facing direction).
    Attacking {
        /// Ticks since the swing started (the frame shown).
        tick: u32,
    },
    /// Casting a spell (in the facing direction).
    Casting {
        /// Ticks since the cast started.
        tick: u32,
        /// Where the spell goes.
        target: GridPos,
        /// The spell's school (which casting animation shows).
        school: School,
    },
    /// Raising the shield against a blow.
    Blocking {
        /// Ticks since the block started.
        tick: u32,
    },
    /// Reeling from a hard hit.
    Recoiling {
        /// Ticks since the hit.
        tick: u32,
    },
    /// Falling down.
    Dying {
        /// Ticks since death.
        tick: u32,
    },
    /// Lying dead.
    Dead,
}

/// Where a player is and what they do there: all that others need to show
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[allow(missing_docs)] // see `Player`
pub struct Moves {
    pub square: GridPos,
    pub facing: Direction,
    pub activity: Activity,
    /// They still have something to do (see `World::has_orders`).
    pub busy: bool,
    /// How much of their life is left, in percent (never 0 while they live).
    pub life: u8,
    /// Ticks left of Infravision.
    #[serde(default, skip_serializing_if = "crate::save::is_default")]
    pub infravision: u32,
    /// Ticks left of Search.
    #[serde(default, skip_serializing_if = "crate::save::is_default")]
    pub searching: u32,
}

/// Which animation to show, and its frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pose {
    /// Idle animation frame.
    Stand(u32),
    /// Walk animation frame.
    Walk(u32),
    /// Attack animation frame.
    Attack(u32),
    /// Block animation frame.
    Block(u32),
    /// Casting animation frame, for a spell of this school.
    Cast(u32, School),
    /// Got-hit animation frame.
    Hit(u32),
    /// Death animation frame (the last one stays while dead).
    Death(u32),
}

/// Something that happened to the player this tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerEvent {
    /// Reached the destination (or got as close as possible).
    Arrived,
    /// A swing reached its hitting frame: whoever stands on this square is
    /// struck.
    Swing(GridPos),
    /// A bow shot reached its frame: an arrow leaves toward this square.
    Shoot(GridPos),
    /// A cast reached its frame: the spell goes off toward this square.
    Cast(GridPos),
    /// The death animation has finished.
    Died,
}

/// Where the player wants to go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Destination {
    square: GridPos,
    /// Stop on any square next to `square` (for example to talk to someone).
    next_to: bool,
}

/// The player character.
#[derive(Debug, Clone)]
pub struct Player {
    square: GridPos,
    facing: Direction,
    activity: Activity,
    destination: Option<Destination>,
    /// Remaining steps, last step first (so the next one is `pop`ped).
    path: Vec<Direction>,
    /// Set when the path must be worked out again before the next step.
    replan: bool,
    /// A swing to make in this direction as soon as the current step or
    /// action is over.
    strike: Option<Direction>,
    /// Where a bow shot (with `strike`) is aimed.
    aim: Option<GridPos>,
    /// A spell to cast as soon as the current step or action is over:
    /// where to, and its school.
    cast: Option<(GridPos, School)>,
    /// Feet position in world pixels after the previous and current tick.
    previous: Vec2,
    current: Vec2,
    /// How many of a step's parts each tick makes.
    pub(crate) pace: u32,
    /// How much of their life is left, as their game last told it.
    told_life: Option<u8>,
    /// Stats, life and experience.
    pub stats: Character,
}

impl Player {
    /// A player standing on `square`, facing south.
    pub fn new(square: GridPos) -> Player {
        let at = pillar_center(square);
        Player {
            square,
            facing: Direction::South,
            activity: Activity::Standing { ticks: 0 },
            destination: None,
            path: Vec::new(),
            replan: false,
            strike: None,
            aim: None,
            cast: None,
            previous: at,
            current: at,
            pace: WALK_PACE,
            told_life: None,
            stats: Character::warrior(),
        }
    }

    /// Turns the (standing) player to face `facing`.
    pub fn turn_to(&mut self, facing: Direction) {
        self.facing = facing;
    }

    /// The square the player stands on (the one being left, while walking).
    pub fn square(&self) -> GridPos {
        self.square
    }

    /// The way the player faces.
    pub fn facing(&self) -> Direction {
        self.facing
    }

    /// What the player is doing.
    pub fn activity(&self) -> Activity {
        self.activity
    }

    /// Walk to `square`, or as close as possible. If `next_to`, stop on any
    /// neighbouring square instead. A step already under way is finished
    /// first.
    pub fn go_to(&mut self, square: GridPos, next_to: bool) {
        self.destination = Some(Destination { square, next_to });
        self.replan = true;
        self.strike = None;
    }

    /// Swing toward `dir` as soon as the current step or action is over
    /// (forgetting any walk).
    pub fn strike(&mut self, dir: Direction) {
        self.strike = Some(dir);
        self.aim = None;
        self.cast = None;
        self.finish();
    }

    /// Shoots the bow at `square` (from where the player stands) as soon as
    /// the current step or action is over.
    pub fn shoot_at(&mut self, square: GridPos) {
        let from = self.future_square();
        let dir = Direction::toward(from, square).unwrap_or(self.facing);
        self.strike(dir);
        self.aim = Some(square);
    }

    /// Casts a spell of `school` toward `square` as soon as the current
    /// step or action is over (forgetting any walk).
    pub fn cast_toward(&mut self, square: GridPos, school: School) {
        self.strike = None;
        self.aim = None;
        self.cast = Some((square, school));
        self.finish();
    }

    /// Moves straight onto `square` (teleporting, phasing): whatever was
    /// going on stops.
    pub fn jump_to(&mut self, square: GridPos) {
        self.settle();
        self.finish();
        self.square = square;
        self.current = pillar_center(square);
        self.previous = self.current;
        self.activity = Activity::Standing { ticks: 0 };
    }

    /// The square the player is heading for in the current step (their own
    /// square when not walking): where monsters aim.
    pub fn future_square(&self) -> GridPos {
        match self.activity {
            Activity::Walking { to, .. } => to,
            _ => self.square,
        }
    }

    /// What the player does now, for other computers to show.
    pub fn moves(&self) -> Moves {
        Moves {
            square: self.square,
            facing: self.facing,
            activity: self.activity,
            busy: self.is_busy(),
            life: self.life_left(),
            infravision: 0,
            searching: 0,
        }
    }

    /// How much of their life is left, in percent. (Of a friend's life only
    /// this is known where another computer runs the game.)
    pub fn life_left(&self) -> u8 {
        self.told_life.unwrap_or_else(|| {
            let (life, most) = (self.stats.life.max(0), self.stats.max_life.max(1));
            let percent = (i64::from(life) * 100 / i64::from(most)).min(100) as u8;
            percent.max((life > 0).into())
        })
    }

    /// Does what `moves` says instead of [`Player::tick`]: this player's
    /// game runs on another computer.
    pub fn follow(&mut self, moves: &Moves) {
        self.told_life = Some(moves.life);
        self.square = moves.square;
        self.facing = moves.facing;
        if let Activity::Walking {
            done: now @ 1.., ..
        } = moves.activity
        {
            let before = match self.activity {
                Activity::Walking { done, .. } if done < now => done,
                _ => 0,
            };
            self.pace = (now - before).clamp(WALK_PACE, FAST_PACE);
        }
        self.activity = moves.activity;
        let at = match self.activity {
            Activity::Walking { from, to, done } => {
                let way = done.min(STEP_PARTS) as f32 / STEP_PARTS as f32;
                pillar_center(from).lerp(pillar_center(to), way)
            }
            _ => pillar_center(self.square),
        };
        self.previous = self.current;
        self.current = at;
        let far = pillar_center(step(self.square, Direction::South)) - pillar_center(self.square);
        if (at - self.previous).length() > 2.0 * far.length() {
            self.previous = at; // they were put there
        }
    }

    /// True while the player is doing something, or is about to.
    pub fn is_busy(&self) -> bool {
        !self.is_free()
            || self.destination.is_some()
            || self.strike.is_some()
            || self.cast.is_some()
    }

    /// True when the player can start something new right now.
    pub fn is_free(&self) -> bool {
        matches!(self.activity, Activity::Standing { .. })
    }

    /// True while standing or swinging: the only times a shield blocks.
    pub fn can_block(&self) -> bool {
        matches!(
            self.activity,
            Activity::Standing { .. } | Activity::Attacking { .. }
        )
    }

    /// True once the player is dying or dead.
    pub fn is_down(&self) -> bool {
        matches!(self.activity, Activity::Dying { .. } | Activity::Dead)
    }

    /// True once the player lies dead.
    pub fn is_dead(&self) -> bool {
        self.activity == Activity::Dead
    }

    /// Raises the shield, turned toward `attacker`, interrupting a swing.
    pub fn block(&mut self, attacker: GridPos) {
        self.face(attacker);
        self.activity = Activity::Blocking { tick: 0 };
    }

    /// Reels from a hard hit: a step under way is undone (back to the
    /// square being left) and a swing is lost. Walking goes on afterwards.
    pub fn recoil(&mut self) {
        if self.is_down() {
            return;
        }
        self.settle();
        self.activity = Activity::Recoiling { tick: 0 };
        self.replan = true;
    }

    /// Starts the death animation and forgets every plan.
    pub fn die(&mut self) {
        if self.is_down() {
            return;
        }
        self.stats.record.deaths += 1;
        self.settle();
        self.finish();
        self.strike = None;
        self.activity = Activity::Dying { tick: 0 };
    }

    /// Pushed one square back to `square` (a monster's knockback), if the
    /// world found it free.
    pub fn push_to(&mut self, square: GridPos) {
        self.settle();
        self.square = square;
        self.current = pillar_center(square);
        self.previous = self.current;
        self.replan = true;
    }

    /// Stops any step half way: back on the square being left.
    fn settle(&mut self) {
        if let Activity::Walking { from, .. } = self.activity {
            self.square = from;
        }
        self.current = pillar_center(self.square);
    }

    /// Turns to face `square` (when standing next to it).
    pub fn face(&mut self, square: GridPos) {
        if let Some(dir) = Direction::toward(self.square, square) {
            self.facing = dir;
        }
    }

    /// How many ticks a swing or shot takes, and on which it lands. Things
    /// that make attacks faster leave out some at the beginning; bows only
    /// gain by it in Diablo, and at most two (in Hellfire their arrows fly
    /// faster).
    fn attack_timing(&self) -> (u32, u32) {
        let gear = &self.stats.gear;
        let (frames, hit) = self.stats.class.attack_timing(gear.weapon_look);
        let speed = gear.bonuses.attack_speed.clamp(0, 4) as u32;
        let less = match gear.weapon_look {
            WeaponLook::Bow if self.stats.hellfire || speed > 2 => 0,
            _ => speed.min(hit.saturating_sub(2)),
        };
        (frames - less, hit - less)
    }

    /// How many ticks it takes to get over a hit.
    fn recovery_ticks(&self) -> u32 {
        let less = self.stats.gear.bonuses.recovery_speed.clamp(0, 3) as u32;
        self.stats.class.frames.hit.saturating_sub(less).max(1)
    }

    /// How many ticks a block takes.
    fn block_ticks(&self) -> u32 {
        let frames = self.stats.class.frames.block;
        let shown = if self.stats.gear.bonuses.fast_block {
            frames.min(FAST_BLOCK_FRAMES)
        } else {
            frames
        };
        shown * BLOCK_TICKS_PER_FRAME
    }

    /// Advances one tick. Reports reaching the destination, a swing
    /// landing, and the end of the death animation.
    pub fn tick(&mut self, terrain: &impl Terrain) -> Option<PlayerEvent> {
        self.previous = self.current;
        let mut event = None;
        // Actions other than walking: count the tick, maybe finish.
        let mut freed = false;
        let class = self.stats.class;
        let (attack_frames, hit_frame) = self.attack_timing();
        let (block_ticks, recovery_ticks) = (self.block_ticks(), self.recovery_ticks());
        match &mut self.activity {
            Activity::Attacking { tick } => {
                *tick += 1;
                if *tick == hit_frame - 1 {
                    event = Some(match self.aim.take() {
                        Some(target) => PlayerEvent::Shoot(target),
                        None => PlayerEvent::Swing(step(self.square, self.facing)),
                    });
                }
                // The next blow or shot doesn't wait for the rest of this one.
                freed = *tick >= attack_frames || *tick >= hit_frame && self.strike.is_some();
            }
            Activity::Casting { tick, target, .. } => {
                *tick += 1;
                if *tick == class.frames.cast.1 - 1 {
                    event = Some(PlayerEvent::Cast(*target));
                }
                let (frames, goes_off) = class.frames.cast;
                freed = *tick >= frames || *tick >= goes_off && self.cast.is_some();
            }
            Activity::Blocking { tick } => {
                *tick += 1;
                freed = *tick >= block_ticks;
            }
            Activity::Recoiling { tick } => {
                *tick += 1;
                freed = *tick >= recovery_ticks;
            }
            Activity::Dying { tick } => {
                *tick += 1;
                if *tick >= DEATH_FRAMES * DEATH_TICKS_PER_FRAME {
                    self.activity = Activity::Dead;
                    return Some(PlayerEvent::Died);
                }
            }
            Activity::Standing { .. } | Activity::Walking { .. } | Activity::Dead => {}
        }
        if freed {
            self.activity = Activity::Standing { ticks: 0 };
        }
        // Free: swing if asked to, otherwise take the next step.
        if let Activity::Standing { .. } = self.activity {
            if self.start_cast() {
                return event;
            }
            if let Some(dir) = self.strike.take() {
                self.facing = dir;
                self.activity = Activity::Attacking { tick: 0 };
                return event;
            }
            if self.start_step(terrain) {
                event = Some(PlayerEvent::Arrived);
            }
        }
        match &mut self.activity {
            Activity::Walking { from, to, done } => {
                *done = (*done + self.pace).min(STEP_PARTS);
                let (from, to, done) = (*from, *to, *done);
                self.current =
                    pillar_center(from).lerp(pillar_center(to), done as f32 / STEP_PARTS as f32);
                if done == STEP_PARTS {
                    // Arrived on the new square; carry straight on if there
                    // are more steps, so walking never pauses between squares.
                    self.square = to;
                    self.current = pillar_center(to);
                    self.activity = Activity::Standing { ticks: 0 };
                    if self.start_cast() {
                        // Casting starts right away.
                    } else if let Some(dir) = self.strike.take() {
                        self.facing = dir;
                        self.activity = Activity::Attacking { tick: 0 };
                    } else if self.start_step(terrain) {
                        event = Some(PlayerEvent::Arrived);
                    }
                }
            }
            Activity::Standing { ticks } if !freed => *ticks += 1,
            _ => {}
        }
        event
    }

    /// True on the ticks a foot comes down: the first and fifth frame of
    /// each step (see `docs/mechanics/sound.md`).
    pub fn footfall(&self) -> bool {
        let Activity::Walking { done, .. } = self.activity else {
            return false;
        };
        let ticked = done.saturating_sub(self.pace) + 1..=done;
        [1, 5].iter().any(|f| ticked.contains(&(f * FRAME_PARTS)))
    }

    /// True on the first tick of a cast (when its sound plays).
    pub fn cast_starts(&self) -> bool {
        matches!(self.activity, Activity::Casting { tick: 1, .. })
    }

    /// True on the tick a melee swing whooshes: one frame before the blow
    /// lands (bows make their sound when the arrow leaves).
    pub fn swing_whooshes(&self) -> bool {
        let Activity::Attacking { tick } = self.activity else {
            return false;
        };
        let (_, hit_frame) = self.attack_timing();
        self.aim.is_none() && hit_frame >= 2 && tick == hit_frame - 2
    }

    /// When free: starts the waiting cast, if any, turned toward its target.
    /// Returns true if it did.
    fn start_cast(&mut self) -> bool {
        let Some((target, school)) = self.cast.take() else {
            return false;
        };
        if let Some(dir) = Direction::toward(self.square, target) {
            self.facing = dir;
        }
        self.activity = Activity::Casting {
            tick: 0,
            target,
            school,
        };
        true
    }

    /// When standing: checks for arrival, or starts the next step.
    /// Returns true if the destination has just been reached.
    fn start_step(&mut self, terrain: &impl Terrain) -> bool {
        let Some(dest) = self.destination else {
            return false;
        };
        if self.reached(dest) {
            self.finish();
            return true;
        }
        if self.replan {
            self.replan = false;
            self.path = find_path(terrain, self.square, dest.square);
            self.path.reverse();
        }
        if let Some(&dir) = self.path.last()
            && terrain.friend_on(step(self.square, dir))
        {
            // Another hero has come in the way: around them.
            self.path = find_path(terrain, self.square, dest.square);
            self.path.reverse();
        }
        match self.path.last() {
            Some(&dir) if can_step(terrain, self.square, dir) => {
                self.path.pop();
                self.facing = dir;
                self.activity = Activity::Walking {
                    from: self.square,
                    to: step(self.square, dir),
                    done: 0,
                };
                false
            }
            // Blocked or no way closer: this is as far as we get.
            _ => {
                self.finish();
                true
            }
        }
    }

    fn reached(&self, dest: Destination) -> bool {
        let (dx, dy) = (dest.square.0 - self.square.0, dest.square.1 - self.square.1);
        if dest.next_to {
            dx.abs().max(dy.abs()) == 1
        } else {
            (dx, dy) == (0, 0)
        }
    }

    fn finish(&mut self) {
        self.destination = None;
        self.path.clear();
    }

    /// Feet position in world pixels, `alpha` (0–1) of the way from the
    /// previous tick to the current one.
    pub fn interpolated_position(&self, alpha: f32) -> Vec2 {
        self.previous.lerp(self.current, alpha)
    }

    /// The square in whose drawing turn the player is drawn: while walking,
    /// the one of the two squares further in front.
    pub fn draw_square(&self) -> GridPos {
        match self.activity {
            Activity::Walking { from, to, .. } => (from.0.max(to.0), from.1.max(to.1)),
            _ => self.square,
        }
    }

    /// The pose to draw `alpha` (0-1) of the way from the previous tick to
    /// the current one. The fast walk makes more than one frame in a tick,
    /// so all are shown, and the legs move until the feet stop.
    pub fn pose_at(&self, alpha: f32) -> Pose {
        let done = match self.activity {
            Activity::Walking {
                done: done @ 1.., ..
            } => done,
            Activity::Walking { .. } | Activity::Standing { .. } => STEP_PARTS,
            _ => return self.pose(),
        };
        if self.pace == WALK_PACE || self.previous == self.current {
            return self.pose();
        }
        let before = done.saturating_sub(self.pace) as f32;
        let now = before + (done as f32 - before) * alpha;
        Pose::Walk((now / FRAME_PARTS as f32).ceil() as u32 % WALK_FRAMES)
    }

    /// The animation and frame to show (town stand frame numbers; the
    /// dungeon's shorter stand animation wraps around).
    pub fn pose(&self) -> Pose {
        match self.activity {
            Activity::Standing { ticks } => {
                Pose::Stand(ticks / STAND_TICKS_PER_FRAME % TOWN_STAND_FRAMES)
            }
            Activity::Walking { done, .. } => Pose::Walk(done / FRAME_PARTS % WALK_FRAMES),
            Activity::Attacking { tick } => {
                // A faster swing shows the same movement in less time.
                let (frames, _) = self.stats.class.attack_timing(self.stats.gear.weapon_look);
                let (ticks, _) = self.attack_timing();
                Pose::Attack((tick * frames / ticks).min(frames - 1))
            }
            Activity::Casting { tick, school, .. } => {
                Pose::Cast(tick.min(self.stats.class.frames.cast.0 - 1), school)
            }
            Activity::Blocking { tick } => {
                Pose::Block((tick / BLOCK_TICKS_PER_FRAME).min(self.stats.class.frames.block - 1))
            }
            Activity::Recoiling { tick } => {
                let frames = self.stats.class.frames.hit;
                Pose::Hit((tick * frames / self.recovery_ticks()).min(frames - 1))
            }
            Activity::Dying { tick } => {
                Pose::Death((tick / DEATH_TICKS_PER_FRAME).min(DEATH_FRAMES - 1))
            }
            Activity::Dead => Pose::Death(DEATH_FRAMES - 1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Open 20×20 ground with a wall at x = 5 from y = 0 to 9.
    struct Field;
    impl Terrain for Field {
        fn walkable(&self, pos: GridPos) -> bool {
            (0..20).contains(&pos.0) && (0..20).contains(&pos.1) && !self.wall(pos)
        }
        fn wall(&self, pos: GridPos) -> bool {
            pos.0 == 5 && pos.1 < 10
        }
    }

    #[test]
    fn one_square_takes_exactly_eight_ticks_and_moves_smoothly() {
        let mut p = Player::new((2, 2));
        p.go_to((4, 2), false);
        let start = pillar_center((2, 2));
        let mut positions = vec![start];
        let mut arrived_at = None;
        for t in 1..=20 {
            if p.tick(&Field) == Some(PlayerEvent::Arrived) {
                arrived_at = Some(t);
                break;
            }
            positions.push(p.interpolated_position(1.0));
        }
        // Two squares = 16 ticks of walking; arrival is noticed on the
        // tick that ends the last step.
        assert_eq!(p.square(), (4, 2));
        assert_eq!(arrived_at, Some(16));
        // Every tick moves the same distance: no pause between squares.
        let step = (positions[1] - positions[0]).length();
        for pair in positions.windows(2).take(16) {
            assert!(((pair[1] - pair[0]).length() - step).abs() < 1e-3);
        }
        assert_eq!(positions[8], pillar_center((3, 2)));
    }

    #[test]
    fn walks_around_walls_and_reports_arrival_next_to_a_target() {
        let mut p = Player::new((3, 3));
        p.go_to((8, 3), true);
        let mut ticks = 0;
        while p.tick(&Field) != Some(PlayerEvent::Arrived) {
            ticks += 1;
            assert!(ticks < 400, "never arrived");
            assert!(Field.walkable(p.square()));
        }
        let (dx, dy) = (8 - p.square().0, 3 - p.square().1);
        assert_eq!(dx.abs().max(dy.abs()), 1);
    }

    #[test]
    fn a_faster_pace_takes_five_ticks_with_the_same_footsteps() {
        for (pace, ticks, steps) in [(WALK_PACE, 16, 4), (FAST_PACE, 10, 4)] {
            let mut p = Player::new((2, 2));
            p.pace = pace;
            p.go_to((2, 4), false);
            let (mut took, mut feet) = (0, 0);
            loop {
                let arrived = p.tick(&Field) == Some(PlayerEvent::Arrived);
                took += 1;
                feet += u32::from(p.footfall());
                if arrived {
                    break;
                }
                assert!(took < 100, "never arrived");
            }
            assert_eq!(
                (p.square(), took, feet),
                ((2, 4), ticks, steps),
                "pace {pace}"
            );
        }
        // Switched on in the middle of a step, the step still ends.
        let mut p = Player::new((2, 2));
        p.go_to((2, 3), false);
        p.tick(&Field);
        p.pace = FAST_PACE;
        for _ in 0..5 {
            p.tick(&Field);
        }
        assert_eq!(p.square(), (2, 3));
    }

    #[test]
    fn the_fast_walk_shows_every_frame_until_the_feet_stop() {
        let mut p = Player::new((2, 2));
        p.pace = FAST_PACE;
        // Another computer sees the same.
        let mut seen = Player::new((2, 2));
        p.go_to((2, 4), false);
        let mut frames = Vec::new();
        for _ in 0..10 {
            p.tick(&Field);
            seen.follow(&p.moves());
            for alpha in [0.1, 0.3, 0.5, 0.7, 0.9] {
                assert_eq!(p.pose_at(alpha), seen.pose_at(alpha));
                match p.pose_at(alpha) {
                    Pose::Walk(f) if frames.last() == Some(&f) => {}
                    Pose::Walk(f) => frames.push(f),
                    other => panic!("{other:?} while moving"),
                }
            }
        }
        let expected: Vec<u32> = (1..=16).map(|f| f % WALK_FRAMES).collect();
        assert_eq!(frames, expected);
        p.tick(&Field);
        assert!(matches!(p.pose_at(0.25), Pose::Stand(_)));
    }

    #[test]
    fn a_new_click_waits_for_the_current_step_and_poses_follow() {
        let mut p = Player::new((2, 2));
        assert_eq!(p.pose(), Pose::Stand(0));
        p.go_to((2, 8), false);
        p.tick(&Field);
        assert!(matches!(
            p.activity(),
            Activity::Walking {
                done: WALK_PACE,
                ..
            }
        ));
        assert_eq!(p.pose(), Pose::Walk(1));
        assert_eq!(p.facing(), Direction::SouthWest);
        // Change of mind halfway through the first step.
        p.go_to((0, 2), false);
        for _ in 0..7 {
            p.tick(&Field);
        }
        assert_eq!(p.square(), (2, 3), "the step under way was finished");
        while p.tick(&Field) != Some(PlayerEvent::Arrived) {}
        assert_eq!(p.square(), (0, 2));
        // Standing: the idle animation advances every 4 ticks.
        for _ in 0..4 {
            p.tick(&Field);
        }
        assert_eq!(p.pose(), Pose::Stand(1));
    }

    #[test]
    fn a_swing_lands_on_frame_nine_and_lasts_sixteen_ticks() {
        let mut p = Player::new((4, 4));
        p.strike(Direction::SouthEast);
        let mut swings = Vec::new();
        for t in 1..=40 {
            if let Some(PlayerEvent::Swing(square)) = p.tick(&Field) {
                swings.push((t, square));
            }
        }
        // Starts on tick 1, lands 8 ticks later; one swing per order.
        assert_eq!(swings, vec![(9, (5, 4))]);
        assert!(p.is_free());
        assert_eq!(p.facing(), Direction::SouthEast);
        // A swing ordered while walking waits for the step to end.
        p.go_to((4, 8), false);
        p.tick(&Field);
        p.strike(Direction::North);
        assert!(matches!(p.activity(), Activity::Walking { .. }));
        for _ in 0..7 {
            p.tick(&Field);
        }
        assert!(matches!(p.activity(), Activity::Attacking { tick: 0 }));
        assert_eq!(p.square(), (4, 5), "the walk was dropped after the step");
    }

    #[test]
    fn the_next_blow_or_spell_begins_once_this_one_has_landed() {
        let mut p = Player::new((4, 4));
        let mut blows = Vec::new();
        for t in 1..=30 {
            p.strike(Direction::South); // the button is held
            if let Some(PlayerEvent::Swing(_)) = p.tick(&Field) {
                blows.push(t);
            }
        }
        assert_eq!(blows, [9, 18, 27], "every nine ticks, not every sixteen");
        // Walking away waits for the end of the swing.
        let mut p = Player::new((4, 4));
        p.strike(Direction::South);
        p.tick(&Field);
        p.go_to((4, 8), false);
        for _ in 0..15 {
            p.tick(&Field);
            assert!(matches!(p.activity(), Activity::Attacking { .. }));
        }
        p.tick(&Field);
        assert!(matches!(p.activity(), Activity::Walking { .. }));
        // Spells do the same.
        let mut p = Player::new((4, 4));
        let mut spells = Vec::new();
        for t in 1..=60 {
            p.cast_toward((4, 8), School::Fire);
            if let Some(PlayerEvent::Cast(_)) = p.tick(&Field) {
                spells.push(t);
            }
        }
        let goes_off = p.stats.class.frames.cast.1;
        assert_eq!(spells[1] - spells[0], goes_off);
    }

    #[test]
    fn a_hard_hit_undoes_the_step_and_death_ends_everything() {
        let mut p = Player::new((4, 4));
        p.go_to((4, 8), false);
        for _ in 0..5 {
            p.tick(&Field);
        }
        p.recoil();
        assert_eq!(p.square(), (4, 4), "back on the square being left");
        assert_eq!(p.pose(), Pose::Hit(0));
        for _ in 0..p.stats.class.frames.hit {
            p.tick(&Field);
        }
        assert!(
            matches!(p.activity(), Activity::Walking { .. }),
            "walks on afterwards"
        );
        p.die();
        let mut died_at = None;
        for t in 1..=100 {
            if p.tick(&Field) == Some(PlayerEvent::Died) {
                died_at = Some(t);
            }
        }
        assert_eq!(died_at, Some(DEATH_FRAMES * DEATH_TICKS_PER_FRAME));
        assert_eq!(p.pose(), Pose::Death(DEATH_FRAMES - 1));
        assert!(p.is_down());
    }

    #[test]
    fn draws_on_the_front_square_while_walking() {
        let mut p = Player::new((4, 4));
        p.go_to((3, 5), false); // West: same screen row
        p.tick(&Field);
        assert_eq!(p.draw_square(), (4, 5));
    }
}
