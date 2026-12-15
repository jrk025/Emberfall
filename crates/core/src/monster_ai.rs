//! What monsters decide to do, and how their actions play out tick by tick
//! (the behaviors in `docs/mechanics/monsters.md`). The world calls
//! [`update`] once per monster per tick; anything that reaches beyond the
//! monster itself (a blow, an arrow, a shout) comes back as an [`Effect`]
//! for the world to carry out.

use crate::character::POINT;
use crate::combat::roll;
use crate::direction::Direction;
use crate::level::{GRID_SIZE, GridPos, Level};
use crate::light::Vision;
use crate::missile::{Flare, MonsterSpell};
use crate::monster::{
    ALERT_TICKS, Corpse, Goal, Mode, Monster, MonsterId, Previous, anim, distance,
};
use crate::monster_data::{Ability, Ai};
use crate::path::{Terrain, can_step, find_short_path, step};
use crate::rng::Rng;

/// How far ahead monsters with the `Search` ability plan a way around.
const SEARCH_STEPS: u32 = 25;
/// Ticks the straight way must be blocked before they plan one.
const SEARCH_AFTER: u32 = 5;

/// What a monster can know about the world around it.
pub struct Surroundings<'a> {
    /// The level's layout.
    pub level: &'a Level,
    /// What the player sees: a monster standing in it sees the player too.
    pub sight: &'a Vision,
    /// Which monster stands on each square (row by row).
    pub monster_at: &'a [Option<MonsterId>],
    /// Squares a solid object (a barrel, a chest…) stands on, row by row.
    pub object_blocked: &'a [bool],
    /// Bodies on the floor (scavengers eat them).
    pub corpses: &'a [Corpse],
    /// The player's square.
    pub player: GridPos,
    /// The square the player is stepping onto (their own when standing).
    pub player_next: GridPos,
    /// The player is dying or dead: nobody attacks any more.
    pub player_down: bool,
    /// Squares other heroes are on or step onto: they are in the way too.
    pub other_heroes: &'a [GridPos],
    /// How far the player's light reaches (hidden monsters keep to it).
    pub light_radius: i32,
    /// How the monster's pack limits its steps.
    pub leash: Leash,
}

/// How a pack limits a monster's steps (see `docs/mechanics/uniques.md`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Leash {
    /// It goes where it likes.
    #[default]
    Free,
    /// A pack member: it stays within 3 squares of its leader, who is
    /// heading for `leader`.
    Member {
        /// The leader's square (the one it is stepping onto).
        leader: GridPos,
    },
    /// A unique with a pack: it only steps where all of its pack (standing
    /// on `pack`) stay within 3 squares.
    Leader {
        /// Its pack's squares.
        pack: Vec<GridPos>,
    },
}

impl Leash {
    /// May the monster step onto `to`?
    pub fn allows(&self, to: GridPos) -> bool {
        match self {
            Leash::Free => true,
            Leash::Member { leader } => distance(to, *leader) < 4,
            Leash::Leader { pack } => pack.iter().all(|&p| distance(to, p) <= 3),
        }
    }
}

impl Surroundings<'_> {
    /// The monster on `pos`, if any.
    pub fn monster_on(&self, pos: GridPos) -> Option<MonsterId> {
        grid_index(pos).and_then(|i| self.monster_at[i])
    }

    /// Is `pos` inside the player's light?
    fn lit(&self, pos: GridPos) -> bool {
        let (dx, dy) = (pos.0 - self.player.0, pos.1 - self.player.1);
        dx * dx + dy * dy < self.light_radius * self.light_radius
    }

    /// Is there a body on `pos`?
    fn corpse_on(&self, pos: GridPos) -> bool {
        self.corpses.iter().any(|c| c.square == pos)
    }
}

/// The square's index in a row-by-row grid, if it is on the grid.
pub fn grid_index(pos: GridPos) -> Option<usize> {
    let size = GRID_SIZE as i32;
    ((0..size).contains(&pos.0) && (0..size).contains(&pos.1))
        .then(|| pos.1 as usize * GRID_SIZE + pos.0 as usize)
}

/// Something a monster's action does to the world beyond itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// The blow of its normal (or special) attack lands now: the player is
    /// struck if they are still next to it.
    Strike {
        /// The special attack (special hit values).
        special: bool,
    },
    /// It looses an arrow at `target`.
    Shoot {
        /// Where the arrow flies to.
        target: GridPos,
    },
    /// It casts `spell` at `target`.
    Cast {
        /// What it throws.
        spell: MonsterSpell,
        /// Where to.
        target: GridPos,
    },
    /// A Fallen One's shout: every Fallen within `radius` squares rushes
    /// the player for `ticks` ticks.
    Shout {
        /// Reach in squares.
        radius: i32,
        /// How long they rush.
        ticks: i32,
    },
}

/// The ground as one monster sees it: walls, other monsters and the player
/// are in the way.
struct Ground<'a> {
    s: &'a Surroundings<'a>,
    me: MonsterId,
}

impl Terrain for Ground<'_> {
    fn walkable(&self, pos: GridPos) -> bool {
        let Some(i) = grid_index(pos) else {
            return false;
        };
        !self.s.level.flags(pos).solid()
            && !self.s.object_blocked[i]
            && self.s.monster_at[i].is_none_or(|id| id == self.me)
            && pos != self.s.player
            && pos != self.s.player_next
            && !self.s.other_heroes.contains(&pos)
    }

    fn wall(&self, pos: GridPos) -> bool {
        self.s.level.flags(pos).solid() || grid_index(pos).is_some_and(|i| self.s.object_blocked[i])
    }
}

/// Everything a behavior works with besides the monster itself.
struct Ctx<'a, 'b> {
    ground: Ground<'a>,
    rng: &'b mut Rng,
    out: &'b mut Vec<Effect>,
}

impl Ctx<'_, '_> {
    fn s(&self) -> &Surroundings<'_> {
        self.ground.s
    }

    /// A roll of 0–99.
    fn roll(&mut self) -> i32 {
        roll(self.rng)
    }

    /// True half of the time.
    fn coin(&mut self) -> bool {
        self.rng.below(2) == 0
    }

    /// A random number in `0..n`.
    fn below(&mut self, n: u32) -> i32 {
        self.rng.below(n) as i32
    }
}

/// Advances monster `me` by one tick: it regains life, notices the player,
/// decides what to do if it is free, and carries on with its action. When
/// an action finishes, it decides again at once (so steps follow each
/// other without pauses).
pub fn update(
    me: MonsterId,
    m: &mut Monster,
    s: &Surroundings<'_>,
    rng: &mut Rng,
    out: &mut Vec<Effect>,
) {
    if m.mode == Mode::Dying {
        // The world turns it into a body once the animation is over.
        m.anim_tick += 1;
        return;
    }
    if m.petrified > 0 {
        // Turned to stone: frozen in place, thinking nothing.
        m.petrified -= 1;
        return;
    }
    regenerate(m);
    m.enemy = s.player_next;
    if s.sight.is_visible(m.square) && !s.player_down {
        m.alert = ALERT_TICKS;
        m.last_seen = s.player_next;
    } else {
        m.alert = m.alert.saturating_sub(1);
    }
    let mut c = Ctx {
        ground: Ground { s, me },
        rng,
        out,
    };
    // A quest monster that wants to talk stands and faces the hero; the
    // world moves its talk on (`World::tick_talkers`).
    let waits_to_talk = m.talk.is_some();
    if waits_to_talk && m.mode == Mode::Stand && s.sight.is_visible(m.square) {
        m.facing = toward(m, s.player);
    }
    // A finished action is followed by a new decision in the same tick; a
    // few rounds at most.
    for _ in 0..4 {
        if !s.player_down && !waits_to_talk {
            let searched = m.mode == Mode::Stand && search(m, &mut c);
            if !searched && matches!(m.mode, Mode::Stand | Mode::Stone { .. }) {
                think(m, &mut c);
            }
        }
        if !act(m, &mut c) {
            break;
        }
    }
    m.update_position();
}

/// Slowly regains life while hurt: half its level in 64ths per tick (its
/// level, for level 1 monsters).
pub(crate) fn regenerate(m: &mut Monster) {
    if m.life < m.max_life && m.life >= POINT {
        let level = m.level();
        let gain = if level > 1 { level / 2 } else { level };
        m.life = (m.life + gain).min(m.max_life);
    }
}

/// Runs one tick of the current action. Returns true when it finished (the
/// monster is standing again and may decide on something new).
fn act(m: &mut Monster, c: &mut Ctx) -> bool {
    let tick = m.anim_tick;
    m.anim_tick += 1;
    let over = m.anim_tick >= m.mode_length();
    match m.mode {
        Mode::Stand => {
            m.anim_tick = 0;
            m.idle_tick += 1;
            m.stood += 1;
            false
        }
        Mode::Delay { left } => {
            m.idle_tick += 1;
            m.facing = Direction::toward(m.square, m.enemy).unwrap_or(m.facing);
            if left == 0 {
                m.stand(Previous::Delay);
                return true;
            }
            m.mode = Mode::Delay { left: left - 1 };
            false
        }
        Mode::Walk { to, .. } => {
            if over {
                m.square = to;
                m.stand(Previous::Walk);
            }
            over
        }
        Mode::Melee | Mode::SpecialMelee => {
            let special = m.mode == Mode::SpecialMelee;
            let (hit, animation) = if special {
                (m.special_attack(), anim::SPECIAL)
            } else {
                (Some(m.attack()), anim::ATTACK)
            };
            if let Some(hit) = hit
                && hit.frame > 0
                && tick == (hit.frame - 1) * m.anim_data(animation).ticks
            {
                c.out.push(Effect::Strike { special });
            }
            if over {
                m.stand(Previous::Other);
            }
            over
        }
        Mode::Shoot { target } => {
            let frame = m.data().attack_hit.frame.max(1);
            if tick == (frame - 1) * m.anim_data(anim::ATTACK).ticks {
                c.out.push(Effect::Shoot { target });
            }
            if over {
                m.stand(Previous::Shoot);
            }
            over
        }
        Mode::Cast {
            spell,
            target,
            special,
        } => {
            let (hit, animation) = if special {
                (m.data().special_hit, anim::SPECIAL)
            } else {
                (Some(m.data().attack_hit), anim::ATTACK)
            };
            let length = m.anim_data(animation).length();
            // A hit frame of 0 means the spell leaves at the end.
            let leaves = match hit {
                Some(h) if h.frame > 0 => (h.frame - 1) * m.anim_data(animation).ticks,
                _ => length.saturating_sub(1),
            };
            if tick == leaves {
                c.out.push(Effect::Cast { spell, target });
            }
            if over {
                m.stand(Previous::Shoot);
            }
            over
        }
        Mode::Special => {
            if over {
                m.stand(Previous::Other);
            }
            over
        }
        Mode::FadeOut => {
            if over {
                m.hidden = true;
                m.stand(Previous::Other);
            }
            over
        }
        Mode::Recoil => {
            if over {
                m.stand(Previous::Recoil);
            }
            over
        }
        Mode::Petrify { heal } => {
            if over {
                m.set_mode(Mode::Stone { heal });
            }
            false
        }
        Mode::Stone { heal } => {
            m.anim_tick = 0;
            if heal > 0 {
                m.life += heal;
                if m.life >= m.max_life {
                    // Healed: wakes up (the special animation forwards).
                    m.life = m.max_life;
                    m.set_mode(Mode::SpecialMelee);
                }
            }
            false
        }
        Mode::Dying => false,
    }
}

/// Picks the behavior of the monster's type.
fn think(m: &mut Monster, c: &mut Ctx) {
    let i = m.intelligence;
    match m.ai() {
        Ai::Zombie => zombie(m, c),
        // The quest monsters fight like their type until their quests
        // give them their talk.
        Ai::Skeleton | Ai::Lachdanan | Ai::Warlord => skeleton(m, c),
        Ai::Snotspill => fallen(m, c),
        Ai::Zhar | Ai::Lazarus => counselor(m, c),
        Ai::LazarusSuccubus => caster(m, c, MonsterSpell::BloodStar),
        Ai::AcidUnique => caster(m, c, MonsterSpell::Acid),
        Ai::SkeletonArcher => skeleton_archer(m, c),
        Ai::Fallen => fallen(m, c),
        Ai::Scavenger => scavenger(m, c),
        Ai::Overlord => overlord(m, c),
        Ai::Bat => bat(m, c),
        Ai::GoatArcher => archer(m, c),
        Ai::Gargoyle => gargoyle(m, c),
        Ai::Hidden => sneak(m, c),
        Ai::HornedDemon => keep_distance(m, c, 2 * i + 28),
        Ai::Succubus => caster(m, c, MonsterSpell::BloodStar),
        Ai::Incinerator | Ai::FireBat => caster(m, c, MonsterSpell::Firebolt),
        Ai::Torchant => caster(m, c, MonsterSpell::Fireball),
        Ai::Lich => caster(m, c, MonsterSpell::Flare(Flare::Orange)),
        Ai::ArchLich => caster(m, c, MonsterSpell::Flare(Flare::Yellow)),
        Ai::Psychorb => caster(m, c, MonsterSpell::Flare(Flare::Blue)),
        Ai::Necromorb => caster(m, c, MonsterSpell::Flare(Flare::Red)),
        Ai::BoneDemon => circling_caster(m, c, MonsterSpell::Flare(Flare::Bone), false),
        Ai::HorkDemon => hork_demon(m, c),
        Ai::MagmaDemon => circling_caster(m, c, MonsterSpell::MagmaBall, false),
        Ai::Storm => circling_caster(m, c, MonsterSpell::ThinLightning, false),
        Ai::AcidBeast => circling_caster(m, c, MonsterSpell::Acid, true),
        Ai::Counselor => counselor(m, c),
        Ai::Diablo => circling_caster(m, c, MonsterSpell::Apocalypse, false),
        // Chargers and the rest move and melee like goat men.
        _ => keep_distance(m, c, 2 * i + 23),
    }
}

// Moving.

/// The direction from the monster toward `target` (its own facing if it is
/// already there).
fn toward(m: &Monster, target: GridPos) -> Direction {
    Direction::toward(m.square, target).unwrap_or(m.facing)
}

/// Starts a step in `dir` if that square is free.
fn walk(m: &mut Monster, c: &Ctx, dir: Direction) -> bool {
    if !can_step(&c.ground, m.square, dir) || !c.s().leash.allows(step(m.square, dir)) {
        return false;
    }
    m.facing = dir;
    m.set_mode(Mode::Walk {
        from: m.square,
        to: step(m.square, dir),
    });
    true
}

/// "Walk toward": a step in `dir`, or else 45° to either side (random order),
/// or else 90°.
fn walk_toward(m: &mut Monster, c: &mut Ctx, dir: Direction) -> bool {
    if walk(m, c, dir) {
        return true;
    }
    for turns in 1..=2 {
        let clockwise = c.coin();
        for side in [clockwise, !clockwise] {
            let mut d = dir;
            for _ in 0..turns {
                d = d.turned(side);
            }
            if walk(m, c, d) {
                return true;
            }
        }
    }
    false
}

/// "Circling": a step 90° to one side of `dir`, else 45°, else straight;
/// failing all that, it switches sides and walks the other way round.
fn walk_round(m: &mut Monster, c: &mut Ctx, dir: Direction, clockwise: &mut bool) -> bool {
    let turn45 = dir.turned(*clockwise);
    let turn90 = turn45.turned(*clockwise);
    if walk(m, c, turn90) || walk(m, c, turn45) || walk(m, c, dir) {
        return true;
    }
    *clockwise = !*clockwise;
    walk_toward(m, c, turn90.opposite())
}

/// Waits `ticks` (+1) ticks facing the player.
fn wait(m: &mut Monster, ticks: i32) {
    if ticks > 0 {
        m.set_mode(Mode::Delay { left: ticks as u32 });
    }
}

/// Starts its normal attack toward `dir`.
fn attack(m: &mut Monster, dir: Direction) {
    m.facing = dir;
    m.set_mode(Mode::Melee);
}

/// True right after finishing a step (it may keep walking).
fn just_moved(m: &Monster) -> bool {
    m.previous == Previous::Walk && m.stood == 0
}

/// Walks around whatever blocks the straight way to the player, for
/// monsters with the `Search` ability: once the way has been blocked for 5
/// ticks they plan a path (up to 25 steps) and take its first step.
/// Returns true if it started a step.
fn search(m: &mut Monster, c: &mut Ctx) -> bool {
    if !m.data().has(Ability::Search) || m.alert == 0 {
        return false;
    }
    if !matches!(
        m.goal,
        Goal::Normal | Goal::Circle { .. } | Goal::Rush { .. }
    ) {
        return false;
    }
    let clear = line_clear(m.square, m.enemy, |p| c.ground.walkable(p));
    if !clear || (SEARCH_AFTER..SEARCH_AFTER + 3).contains(&m.blocked) {
        m.blocked += 1;
        if m.blocked < SEARCH_AFTER {
            return false;
        }
        let path = find_short_path(&c.ground, m.square, m.enemy, SEARCH_STEPS);
        if let Some(&first) = path.first()
            && walk_toward(m, c, first)
        {
            return true;
        }
    }
    m.blocked = 0;
    false
}

/// True if every square strictly between `from` and `to` on a straight
/// line passes `open`.
pub fn line_clear(from: GridPos, to: GridPos, open: impl Fn(GridPos) -> bool) -> bool {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let steps = dx.abs().max(dy.abs());
    (1..steps).all(|k| {
        // Rounded to the nearest square along the line.
        let x = from.0 + (2 * dx * k + steps).div_euclid(2 * steps);
        let y = from.1 + (2 * dy * k + steps).div_euclid(2 * steps);
        open((x, y))
    })
}

/// True if an arrow from `from` would get to `to` without hitting a wall.
fn arrow_line_clear(c: &Ctx, from: GridPos, to: GridPos) -> bool {
    line_clear(from, to, |p| !c.s().level.flags(p).blocks_missiles())
}

// Behaviors.

/// Zombies shamble about while in sight, and hit what is next to them.
fn zombie(m: &mut Monster, c: &mut Ctx) {
    if m.mode != Mode::Stand || !c.s().sight.is_visible(m.square) {
        return;
    }
    let i = m.intelligence;
    if c.roll() >= 2 * i + 10 {
        return;
    }
    let dist = m.distance_to_enemy();
    if dist < 2 {
        attack(m, toward(m, m.enemy));
    } else if dist >= 2 * i + 4 {
        let dir = if c.roll() < 2 * i + 20 {
            Direction::ALL[c.below(8) as usize]
        } else {
            m.facing
        };
        walk(m, c, dir);
    } else {
        walk_toward(m, c, toward(m, m.enemy));
    }
}

/// Skeletons walk up and attack, with short waits in between.
fn skeleton(m: &mut Monster, c: &mut Ctx) {
    if m.mode != Mode::Stand || m.alert == 0 {
        return;
    }
    let i = m.intelligence;
    let dir = toward(m, m.last_seen);
    m.facing = dir;
    let waited = m.previous == Previous::Delay;
    if m.distance_to_enemy() >= 2 {
        if waited || c.roll() >= 35 - 4 * i {
            walk_toward(m, c, dir);
        } else {
            let ticks = 15 - 2 * i + c.below(10);
            wait(m, ticks);
        }
    } else if waited || c.roll() < 2 * i + 20 {
        attack(m, dir);
    } else {
        let ticks = 2 * (5 - i) + c.below(10);
        wait(m, ticks);
    }
}

/// Skeleton archers back away from a close player and shoot.
fn skeleton_archer(m: &mut Monster, c: &mut Ctx) {
    if m.mode != Mode::Stand || m.alert == 0 {
        return;
    }
    let i = m.intelligence;
    let dir = toward(m, m.enemy);
    m.facing = dir;
    let v = c.roll();
    let mut walked = false;
    if m.distance_to_enemy() < 4
        && ((m.stood > 20 && v < 2 * i + 13) || (just_moved(m) && v < 2 * i + 63))
    {
        walked = walk(m, c, dir.opposite());
    }
    if !walked && c.roll() < 2 * i + 3 && arrow_line_clear(c, m.square, m.enemy) {
        m.set_mode(Mode::Shoot { target: m.enemy });
    }
}

/// Fallen Ones fight like skeletons, but shout to rally each other, rush
/// the player when rallied, and run when one of them dies.
fn fallen(m: &mut Monster, c: &mut Ctx) {
    if let Goal::Rush { left } = m.goal {
        m.goal = if left > 0 {
            Goal::Rush { left: left - 1 }
        } else {
            Goal::Normal
        };
    }
    if m.mode != Mode::Stand || m.alert == 0 {
        return;
    }
    if let Goal::Retreat { left, dir } = m.goal {
        if left == 0 {
            // Done running: turn round.
            m.goal = Goal::Normal;
            m.facing = dir.opposite();
            m.stand(Previous::Other);
        } else {
            m.goal = Goal::Retreat {
                left: left - 1,
                dir,
            };
        }
    }
    let stand_frames = m.anim_data(anim::STAND).frames;
    if m.pose().frame + 1 == stand_frames {
        // The end of a stand animation: one time in four, a shout.
        if c.below(4) != 0 {
            return;
        }
        let i = m.intelligence;
        m.set_mode(Mode::Special);
        m.life = (m.life + 2 * i + 2).min(m.max_life);
        c.out.push(Effect::Shout {
            radius: 2 * i + 4,
            ticks: 30 * i + 105,
        });
    } else if let Goal::Retreat { dir, .. } = m.goal {
        walk_toward(m, c, dir);
    } else if let Goal::Rush { .. } = m.goal {
        let dir = toward(m, m.enemy);
        if m.distance_to_enemy() < 2 {
            attack(m, dir);
        } else {
            walk_toward(m, c, dir);
        }
    } else {
        skeleton(m, c);
    }
}

/// Scavengers eat corpses to heal when hurt, and otherwise fight like
/// skeletons.
fn scavenger(m: &mut Monster, c: &mut Ctx) {
    if m.mode != Mode::Stand {
        return;
    }
    if m.life < m.max_life / 2 && !matches!(m.goal, Goal::Feed { .. }) {
        // Off to feed: it leaves its pack for good.
        m.leader = None;
        m.goal = Goal::Feed {
            tries: 10,
            corpse: None,
        };
    }
    if let Goal::Feed { tries, corpse } = m.goal
        && tries > 0
    {
        let tries = tries - 1;
        m.goal = Goal::Feed { tries, corpse };
        if c.s().corpse_on(m.square) {
            m.set_mode(Mode::Special);
            m.life = (m.life + POINT).min(m.max_life);
            if m.life >= m.max_life / 2 + m.max_life / 4 {
                m.goal = Goal::Normal;
            }
        } else {
            let corpse = corpse.or_else(|| find_corpse(m, c));
            m.goal = Goal::Feed { tries, corpse };
            if let Some(at) = corpse {
                let dir = toward(m, at);
                m.facing = dir;
                walk_toward(m, c, dir);
            }
        }
    }
    if m.mode == Mode::Stand {
        skeleton(m, c);
    }
}

/// The nearest body within 4 squares that the monster can see.
fn find_corpse(m: &Monster, c: &Ctx) -> Option<GridPos> {
    let level = c.s().level;
    c.s()
        .corpses
        .iter()
        .map(|corpse| corpse.square)
        .filter(|&p| distance(p, m.square) <= 4)
        .filter(|&p| line_clear(m.square, p, |q| !level.flags(q).solid()))
        .min_by_key(|&p| distance(p, m.square))
}

/// Overlords (the fat ones) lumber up and hit, sometimes with their special
/// attack.
fn overlord(m: &mut Monster, c: &mut Ctx) {
    if m.mode != Mode::Stand || m.alert == 0 {
        return;
    }
    let i = m.intelligence;
    let dir = toward(m, m.enemy);
    m.facing = dir;
    let v = c.roll();
    if m.distance_to_enemy() >= 2 {
        if (m.stood > 20 && v < 4 * i + 20) || (just_moved(m) && v < 4 * i + 70) {
            walk_toward(m, c, dir);
        }
    } else if v < 4 * i + 15 {
        attack(m, dir);
    } else if v < 4 * i + 20 && m.data().special_hit.is_some() {
        m.set_mode(Mode::SpecialMelee);
    }
}

/// Bats dart in, bite and flutter away.
fn bat(m: &mut Monster, c: &mut Ctx) {
    if m.mode != Mode::Stand || m.alert == 0 {
        return;
    }
    let i = m.intelligence;
    let dir = toward(m, m.last_seen);
    m.facing = dir;
    let v = c.roll();
    if let Goal::Retreat { left, .. } = m.goal {
        if left == 0 {
            walk_toward(m, c, dir.opposite());
            m.goal = Goal::Retreat { left: 1, dir };
        } else {
            let side = c.coin();
            walk_toward(m, c, dir.turned(side));
            m.goal = Goal::Normal;
        }
        return;
    }
    if m.distance_to_enemy() >= 2 {
        if (m.stood > 20 && v < i + 13) || (just_moved(m) && v < i + 63) {
            walk_toward(m, c, dir);
        }
    } else if v < 4 * i + 8 {
        attack(m, dir);
        m.goal = Goal::Retreat { left: 0, dir };
    }
}

/// Goat men, gargoyles and most Hell monsters: they circle round a player
/// in the same room, walk up and attack. `attack_chance` is the chance to
/// attack when next to the player.
fn keep_distance(m: &mut Monster, c: &mut Ctx, attack_chance: i32) {
    if m.mode != Mode::Stand || m.alert == 0 {
        return;
    }
    let i = m.intelligence;
    let dir = toward(m, m.last_seen);
    let v = c.roll();
    let dist = m.distance_to_enemy();
    let level = c.s().level;
    let same_room = level.room(m.square) == level.room(m.enemy);
    if dist >= 2 && m.alert == ALERT_TICKS && same_room {
        let circling = matches!(m.goal, Goal::Circle { .. });
        if circling || (dist >= 4 && c.below(4) == 0) {
            let (steps, mut clockwise) = match m.goal {
                Goal::Circle { steps, clockwise } => (steps, clockwise),
                _ => (0, c.coin()),
            };
            if steps >= 2 * dist && can_step(&c.ground, m.square, dir) {
                m.goal = Goal::Normal;
            } else {
                if !walk_round(m, c, dir, &mut clockwise) {
                    let ticks = 10 + c.below(10);
                    wait(m, ticks);
                }
                m.goal = Goal::Circle {
                    steps: steps + 1,
                    clockwise,
                };
            }
        }
    } else {
        m.goal = Goal::Normal;
    }
    if m.goal != Goal::Normal {
        return;
    }
    if dist >= 2 {
        if (m.stood > 20 && v < 2 * i + 28) || (just_moved(m) && v < 2 * i + 78) {
            walk_toward(m, c, dir);
        }
    } else if v < attack_chance {
        // A hurt goat man with a special attack uses it half the time.
        let data = m.data();
        let special = m.ai() == Ai::GoatMan
            && data.special_hit.is_some()
            && data.special.is_some()
            && m.life < m.max_life / 2
            && c.coin();
        m.facing = dir;
        m.set_mode(if special {
            Mode::SpecialMelee
        } else {
            Mode::Melee
        });
    }
}

/// Goat archers face the player and shoot, backing off when they come
/// close.
fn archer(m: &mut Monster, c: &mut Ctx) {
    if m.mode != Mode::Stand {
        return;
    }
    if m.alert == ALERT_TICKS {
        let dir = toward(m, m.enemy);
        m.facing = dir;
        if m.previous == Previous::Shoot {
            let ticks = c.below(20);
            wait(m, ticks);
        } else if m.distance_to_enemy() < 4 && c.roll() < 10 * (m.intelligence + 7) {
            walk_toward(m, c, dir.opposite());
        }
        if m.mode == Mode::Stand && arrow_line_clear(c, m.square, m.enemy) {
            m.set_mode(Mode::Shoot { target: m.enemy });
        }
    } else if m.alert > 0 {
        walk_toward(m, c, toward(m, m.last_seen));
    }
}

/// Starts casting `spell` at the player (the attack animation).
fn cast(m: &mut Monster, spell: MonsterSpell, special: bool) {
    m.facing = toward(m, m.enemy);
    m.set_mode(Mode::Cast {
        spell,
        target: m.enemy,
        special,
    });
}

/// Succubi and incinerators: like goat archers, but with a spell.
fn caster(m: &mut Monster, c: &mut Ctx, spell: MonsterSpell) {
    if m.mode != Mode::Stand {
        return;
    }
    if m.alert == ALERT_TICKS {
        let dir = toward(m, m.enemy);
        m.facing = dir;
        if m.previous == Previous::Shoot {
            let ticks = c.below(20);
            wait(m, ticks);
        } else if m.distance_to_enemy() < 4 && c.roll() < 10 * (m.intelligence + 7) {
            walk_toward(m, c, dir.opposite());
        }
        if m.mode == Mode::Stand && arrow_line_clear(c, m.square, m.enemy) {
            cast(m, spell, false);
        }
    } else if m.alert > 0 {
        walk_toward(m, c, toward(m, m.last_seen));
    }
}

/// Magma, storm and acid demons: circle the player in the same room and
/// cast now and then, otherwise walk up and fight. After acting they wait
/// a little. `lazy` halves how often they cast (acid beasts).
fn circling_caster(m: &mut Monster, c: &mut Ctx, spell: MonsterSpell, lazy: bool) {
    if m.mode != Mode::Stand || m.alert == 0 {
        return;
    }
    if m.previous == Previous::Shoot || m.previous == Previous::Other && m.stood == 0 {
        let ticks = 5 + c.below(10);
        wait(m, ticks);
        m.previous = Previous::Delay;
        return;
    }
    let i = m.intelligence;
    let dir = toward(m, m.last_seen);
    let dist = m.distance_to_enemy();
    let level = c.s().level;
    let same_room = level.room(m.square) == level.room(m.enemy);
    let clear = arrow_line_clear(c, m.square, m.enemy);
    let chance = |base: i32| if lazy { base / 2 } else { base };
    if dist >= 2 && m.alert == ALERT_TICKS && same_room {
        let (steps, mut clockwise) = match m.goal {
            Goal::Circle { steps, clockwise } => (steps, clockwise),
            _ => (0, c.coin()),
        };
        if c.roll() < chance(5 * (i + 1)) && clear {
            m.goal = Goal::Normal;
            cast(m, spell, true);
            return;
        }
        if steps < 2 * dist && walk_round(m, c, dir, &mut clockwise) {
            m.goal = Goal::Circle {
                steps: steps + 1,
                clockwise,
            };
            return;
        }
        m.goal = Goal::Normal;
    } else {
        m.goal = Goal::Normal;
    }
    let v = c.roll();
    let odds = if dist >= 3 { 5 * (i + 2) } else { 5 * (i + 1) };
    if dist >= 2 && clear && v < chance(odds) {
        cast(m, spell, true);
    } else if dist >= 2 {
        if !walk_toward(m, c, dir) {
            let ticks = 5 + c.below(10);
            wait(m, ticks);
        }
    } else if v < 2 * i + 28 {
        attack(m, dir);
    }
}

/// The Hork Demon: circles from afar, spits out its spawn now and then, and
/// otherwise comes closer to fight.
fn hork_demon(m: &mut Monster, c: &mut Ctx) {
    if m.mode != Mode::Stand || m.alert == 0 {
        return;
    }
    let i = m.intelligence;
    let dir = toward(m, m.last_seen);
    let v = c.roll();
    let dist = m.distance_to_enemy();
    let level = c.s().level;
    let same_room = level.room(m.square) == level.room(m.enemy);
    let circling = matches!(m.goal, Goal::Circle { .. });
    if dist >= 2 && (circling || dist >= 5 && c.below(4) != 0) {
        let (steps, mut clockwise) = match m.goal {
            Goal::Circle { steps, clockwise } => (steps, clockwise),
            _ => (0, c.coin()),
        };
        if steps >= 2 * dist || !same_room {
            m.goal = Goal::Normal;
        } else {
            if !walk_round(m, c, dir, &mut clockwise) {
                let ticks = 10 + c.below(10);
                wait(m, ticks);
            }
            m.goal = Goal::Circle {
                steps: steps + 1,
                clockwise,
            };
            return;
        }
    } else {
        m.goal = Goal::Normal;
    }
    if dist >= 3 && v < 2 * i + 43 {
        m.facing = dir;
        if can_step(&c.ground, m.square, dir) {
            cast(m, MonsterSpell::HorkSpawn, true);
            return;
        }
    }
    if dist < 2 {
        if v < 2 * i + 28 {
            attack(m, dir);
        }
    } else if v < 2 * i + 33 || just_moved(m) && v < 2 * i + 83 {
        walk_toward(m, c, dir);
    }
    if m.mode == Mode::Stand {
        let ticks = 5 + c.below(10);
        wait(m, ticks);
    }
}

/// Counselors and their kin: cast from afar by intelligence (firebolt,
/// charged bolt, lightning, fireball); next to the player Flash around
/// themselves, or fade out and back off when hurt.
fn counselor(m: &mut Monster, c: &mut Ctx) {
    if m.mode != Mode::Stand || m.alert == 0 {
        return;
    }
    if m.hidden {
        // Faded out: come back in when away from the player or done
        // retreating.
        let done = !matches!(m.goal, Goal::Retreat { .. }) || m.distance_to_enemy() >= 4;
        if done || !walk_toward(m, c, toward(m, m.enemy).opposite()) {
            m.goal = Goal::Normal;
            m.hidden = false;
            m.set_mode(Mode::Special);
        }
        return;
    }
    let spell = match m.intelligence {
        0 => MonsterSpell::Firebolt,
        1 => MonsterSpell::ChargedBolt,
        2 => MonsterSpell::Lightning,
        _ => MonsterSpell::Fireball,
    };
    let i = m.intelligence;
    let dist = m.distance_to_enemy();
    let v = c.roll();
    if dist >= 2 {
        if v < 5 * (i + 10) && arrow_line_clear(c, m.square, m.enemy) {
            cast(m, spell, false);
        } else if c.roll() < 30 {
            m.set_mode(Mode::FadeOut);
        } else {
            let dir = toward(m, m.enemy);
            if !walk_toward(m, c, dir) {
                let ticks = 10 + c.below(10);
                wait(m, ticks);
            }
        }
    } else if m.life < m.max_life / 2 {
        m.goal = Goal::Retreat {
            left: 0,
            dir: m.facing,
        };
        m.set_mode(Mode::FadeOut);
    } else {
        m.facing = toward(m, m.enemy);
        m.set_mode(Mode::Cast {
            spell: MonsterSpell::Flash,
            target: m.square,
            special: true,
        });
    }
}

/// Gargoyles wait as statues, wake when the player comes close, and turn
/// back to stone to heal when hurt.
fn gargoyle(m: &mut Monster, c: &mut Ctx) {
    let i = m.intelligence;
    let dist = m.distance_to_enemy();
    if let Mode::Stone { heal } = m.mode {
        if heal == 0 && m.alert > 0 && dist < i + 2 {
            // Wakes up (the special animation forwards).
            m.set_mode(Mode::SpecialMelee);
        }
        return;
    }
    if m.mode != Mode::Stand || m.alert == 0 {
        return;
    }
    if m.life < m.max_life / 2 {
        m.goal = Goal::Retreat {
            left: 0,
            dir: m.facing,
        };
    }
    if let Goal::Retreat { .. } = m.goal {
        if dist >= i + 2 {
            m.goal = Goal::Normal;
            let heal = (m.max_life / (16 * (4 + c.below(5)))).max(1);
            m.set_mode(Mode::Petrify { heal });
            return;
        }
        if !walk_toward(m, c, toward(m, m.enemy).opposite()) {
            m.goal = Goal::Normal;
        }
    }
    keep_distance(m, c, 2 * i + 23);
}

/// The Hidden family: invisible until close, they fade in to strike and
/// fade out when the player is far, and run after being hit.
fn sneak(m: &mut Monster, c: &mut Ctx) {
    if m.mode != Mode::Stand || !c.s().lit(m.square) {
        return;
    }
    let i = m.intelligence;
    let reach = 5 - i;
    let far = m.distance_to_enemy();
    if m.previous == Previous::Recoil {
        m.goal = Goal::Retreat {
            left: 0,
            dir: m.facing,
        };
    } else if far >= reach + 3 || matches!(m.goal, Goal::Retreat { left, .. } if left > 8) {
        m.goal = Goal::Normal;
    }
    let retreating = matches!(m.goal, Goal::Retreat { .. });
    let mut dir = toward(m, m.enemy);
    if retreating {
        dir = toward(m, c.s().player).opposite();
        if m.data().id == "unseen" {
            let side = c.coin();
            dir = dir.turned(side);
        }
    }
    m.facing = dir;
    let v = c.roll();
    if far < reach && m.hidden {
        m.hidden = false;
        m.set_mode(Mode::Special);
    } else if far > reach && !m.hidden {
        m.set_mode(Mode::FadeOut);
    } else if retreating
        || (far >= 2 && ((m.stood > 20 && v < 4 * i + 14) || (just_moved(m) && v < 4 * i + 64)))
    {
        if let Goal::Retreat { left, dir } = m.goal {
            m.goal = Goal::Retreat {
                left: left + 1,
                dir,
            };
        }
        walk_toward(m, c, dir);
    }
    if m.mode == Mode::Stand && far < 2 && v < 4 * i + 10 {
        attack(m, dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::Arena;
    use crate::monster_data::kind_index;
    use d1_formats::PillarFlags;

    /// An open level, a player at `player` (who sees everything around
    /// them) and the given monsters.
    struct Scene {
        level: Level,
        sight: Vision,
        monsters: Arena<Monster>,
        grid: Vec<Option<MonsterId>>,
        blocked: Vec<bool>,
        corpses: Vec<Corpse>,
        player: GridPos,
        rng: Rng,
    }

    impl Scene {
        fn new(player: GridPos) -> Scene {
            let level = Level::filled(0, vec![PillarFlags(0)]);
            let mut sight = Vision::new();
            sight.look(&level, player, 15);
            Scene {
                level,
                sight,
                monsters: Arena::new(),
                grid: vec![None; GRID_SIZE * GRID_SIZE],
                blocked: vec![false; GRID_SIZE * GRID_SIZE],
                corpses: Vec::new(),
                player,
                rng: Rng::new(3),
            }
        }

        fn add(&mut self, id: &str, square: GridPos) -> MonsterId {
            let m = Monster::spawn(kind_index(id).unwrap(), square, &mut self.rng);
            let id = self.monsters.insert(m);
            self.grid[grid_index(square).unwrap()] = Some(id);
            id
        }

        /// Runs `ticks` ticks, returning every effect with its tick.
        fn run(&mut self, ticks: u32) -> Vec<(u32, MonsterId, Effect)> {
            let mut all = Vec::new();
            for t in 0..ticks {
                let ids: Vec<MonsterId> = self.monsters.iter().map(|(id, _)| id).collect();
                for id in ids {
                    let mut m = *self.monsters.get(id).unwrap();
                    let before = occupied(&m);
                    let mut out = Vec::new();
                    let s = Surroundings {
                        level: &self.level,
                        sight: &self.sight,
                        monster_at: &self.grid,
                        object_blocked: &self.blocked,
                        corpses: &self.corpses,
                        player: self.player,
                        player_next: self.player,
                        player_down: false,
                        other_heroes: &[],
                        light_radius: 10,
                        leash: Leash::Free,
                    };
                    update(id, &mut m, &s, &mut self.rng, &mut out);
                    for p in before {
                        self.grid[grid_index(p).unwrap()] = None;
                    }
                    for p in occupied(&m) {
                        self.grid[grid_index(p).unwrap()] = Some(id);
                    }
                    *self.monsters.get_mut(id).unwrap() = m;
                    all.extend(out.into_iter().map(|e| (t, id, e)));
                }
            }
            all
        }

        fn get(&self, id: MonsterId) -> &Monster {
            self.monsters.get(id).unwrap()
        }
    }

    fn occupied(m: &Monster) -> Vec<GridPos> {
        match m.mode {
            Mode::Walk { from, to } => vec![from, to],
            _ => vec![m.square],
        }
    }

    #[test]
    fn skeletons_walk_up_and_attack() {
        let mut scene = Scene::new((30, 30));
        let id = scene.add("skeleton_axe", (30, 38));
        let effects = scene.run(400);
        let m = scene.get(id);
        assert_eq!(distance(m.square, (30, 30)), 1, "came next to the player");
        assert!(
            effects
                .iter()
                .any(|(_, _, e)| *e == Effect::Strike { special: false })
        );
    }

    #[test]
    fn monsters_out_of_sight_stay_put() {
        let mut scene = Scene::new((30, 30));
        let id = scene.add("skeleton_axe", (30, 60));
        scene.run(200);
        assert_eq!(scene.get(id).square, (30, 60));
        assert_eq!(scene.get(id).alert, 0);
    }

    #[test]
    fn steps_take_the_walk_animation_and_block_both_squares() {
        let mut scene = Scene::new((30, 30));
        let id = scene.add("zombie", (34, 30));
        // Zombies act rarely; run until it starts a step.
        let mut started = None;
        for t in 0..2000 {
            scene.run(1);
            if let Mode::Walk { from, to } = scene.get(id).mode {
                assert_eq!(scene.grid[grid_index(from).unwrap()], Some(id));
                assert_eq!(scene.grid[grid_index(to).unwrap()], Some(id));
                started = Some(t);
                break;
            }
        }
        assert!(started.is_some(), "the zombie never moved");
        // The starting tick counts: 22 more ticks still walking, the 24th
        // ends the step.
        let from = scene.get(id).square;
        scene.run(22);
        assert!(
            matches!(scene.get(id).mode, Mode::Walk { .. }),
            "24 ticks a step"
        );
        scene.run(1);
        assert_ne!(scene.get(id).square, from);
    }

    #[test]
    fn archers_shoot_from_a_distance() {
        let mut scene = Scene::new((30, 30));
        scene.add("skeleton_bow", (30, 37));
        let effects = scene.run(300);
        assert!(
            effects
                .iter()
                .any(|(_, _, e)| *e == Effect::Shoot { target: (30, 30) })
        );
    }

    #[test]
    fn gargoyles_sleep_until_the_player_comes_close() {
        let mut scene = Scene::new((30, 30));
        let id = scene.add("gargoyle", (30, 38));
        scene.run(100);
        assert!(matches!(scene.get(id).mode, Mode::Stone { .. }));
        scene.monsters.get_mut(id).unwrap().square = (30, 32);
        scene.grid[grid_index((30, 38)).unwrap()] = None;
        scene.grid[grid_index((30, 32)).unwrap()] = Some(id);
        scene.run(1);
        assert_eq!(scene.get(id).mode, Mode::SpecialMelee, "woke up");
    }

    #[test]
    fn hidden_monsters_appear_close_up() {
        let mut scene = Scene::new((30, 30));
        let id = scene.add("hidden", (30, 33));
        assert!(scene.get(id).hidden);
        scene.run(1);
        assert!(!scene.get(id).hidden);
        assert_eq!(scene.get(id).mode, Mode::Special, "fading in");
    }

    #[test]
    fn lines_are_blocked_by_what_is_between() {
        assert!(line_clear((0, 0), (5, 2), |_| true));
        assert!(line_clear((0, 0), (1, 1), |_| false), "neighbours");
        assert!(!line_clear((0, 0), (4, 0), |p| p != (2, 0)));
        assert!(
            line_clear((0, 0), (4, 0), |p| p != (4, 0)),
            "ends don't count"
        );
    }
}
