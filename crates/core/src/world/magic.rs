//! What spells and missiles do in an area: casting each spell, moving the
//! missiles every tick, and their hits on monsters and on the hero. The
//! rules are described in `docs/mechanics/spells.md`.

use super::{Area, HeroId, World, WorldEvent};
use crate::character::{Class, POINT};
use crate::combat;
use crate::direction::Direction;
use crate::item::rnd;
use crate::level::GridPos;
use crate::missile::{Blast, Element, Kind, Missile, MonsterSpell, Owner};
use crate::monster::{DIABLO, Mode, Monster, MonsterId, distance};
use crate::monster_ai::line_clear;
use crate::monster_data::{MonsterClass, Resistance, kind_index};
use crate::path::{Terrain, step};
use crate::spell::{CastError, Source, Spell, scale};

/// The eight squares around a spot plus the spot: where a fireball's
/// explosion reaches.
const AROUND: [(i32, i32); 9] = [
    (0, 0),
    (-1, 1),
    (1, -1),
    (1, 1),
    (1, 0),
    (0, 1),
    (-1, -1),
    (-1, 0),
    (0, -1),
];

/// A spell for a friend reaches one at most so many squares from where the
/// player points.
const FRIEND_REACH: i32 = 3;
/// The life a hero has who was called back.
const REVIVED_LIFE: i32 = 10 * POINT;

/// The points of damage Diablo's apocalypse does.
const APOCALYPSE_DAMAGE: i32 = 40;
/// How long the apocalypse's blast shows (its frames).
const APOCALYPSE_TICKS: u32 = 17;
/// How fast and for how many ticks a Hork Spawn flies.
const HORK_SPEED: i32 = 8;
const HORK_TICKS: u32 = 9;

/// Charged Bolt's turn pattern: −1 turns left, 1 right, 0 keeps the way.
const SPARK_TURNS: [i32; 16] = [-1, 0, 1, -1, 0, 1, -1, -1, 0, 0, 1, 1, 0, 1, -1, 0];

/// A number from `low` to `high` (both included).
fn between(rng: &mut crate::rng::Rng, low: i32, high: i32) -> i32 {
    low + rnd(rng, (high - low + 1).max(1))
}

/// `square` moved `n` steps toward `dir`.
fn steps(square: GridPos, dir: Direction, n: i32) -> GridPos {
    let (dx, dy) = dir.grid_step();
    (square.0 + dx * n, square.1 + dy * n)
}

impl World {
    // Casting.

    /// Starts casting `spell` from `source` toward `target`: the hero turns
    /// and plays the casting animation, and the spell goes off on its cast
    /// frame (it is paid for then). Fails, changing nothing, if it can't be
    /// cast now.
    pub fn cast(&mut self, spell: Spell, source: Source, target: GridPos) -> Result<(), CastError> {
        if self.player.is_down() {
            return Err(CastError::NotReady);
        }
        let in_town = self.depth() == 0;
        self.player.stats.can_cast(spell, source, in_town)?;
        // The pit has no way out but its own.
        if spell == Spell::TownPortal && self.area == Area::Pit {
            return Err(CastError::NotInTown);
        }
        if spell.for_friends() && self.friend_for(spell, target).is_none() {
            return Err(CastError::NoFriend);
        }
        self.pickup_target = None;
        self.talk_target = None;
        self.attack_target = None;
        self.pending_cast = Some((spell, source));
        self.player.cast_toward(target, spell.data().school);
        Ok(())
    }

    /// The hero's cast frame came: the waiting spell goes off toward
    /// `target` and is paid for (unless it fizzled). Returns what the game
    /// must do next, for spells that need a choice from the player.
    pub(super) fn spell_goes_off(&mut self, target: GridPos) -> Option<WorldEvent> {
        let (spell, source) = self.pending_cast.take()?;
        let in_town = self.depth() == 0;
        if self.player.stats.can_cast(spell, source, in_town).is_err() {
            return None; // the scroll or mana went meanwhile
        }
        let level = self.player.stats.spell_level(spell);
        let (went_off, event) = self.spell_effect(spell, level, target);
        if went_off {
            self.player.stats.pay_for(spell, source);
            self.spell_sound(spell);
        }
        event
    }

    /// Does what `spell` at spell `level` does toward `target`. Returns
    /// whether it went off (it fizzles when there's nowhere for it to go)
    /// and an event for spells the game must finish.
    pub(super) fn spell_effect(
        &mut self,
        spell: Spell,
        level: i32,
        target: GridPos,
    ) -> (bool, Option<WorldEvent>) {
        let at = self.player.square();
        let hero_level = self.player.stats.level;
        let magic = self.player.stats.stat(crate::character::Stat::Magic);
        let facing = Direction::toward(at, target).unwrap_or(self.player.facing());
        let aim = if target == at {
            step(at, facing)
        } else {
            target
        };
        let rng = &mut self.rng;
        match spell {
            Spell::Firebolt => {
                let damage = rnd(rng, 10) + magic / 8 + level + 1;
                self.add_bolt(Kind::Firebolt, at, aim, 16 + (2 * level).min(47), damage);
            }
            Spell::HolyBolt => {
                let damage = rnd(rng, 10) + hero_level + 9;
                self.add_bolt(Kind::HolyBolt, at, aim, 16 + (2 * level).min(47), damage);
            }
            Spell::Fireball => {
                let damage = scale(2 * (hero_level + rnd(rng, 10) + rnd(rng, 10)) + 4, level);
                self.add_bolt(Kind::Fireball, at, aim, 16 + (2 * level).min(34), damage);
            }
            Spell::BloodStar => {
                let damage = 3 * level - magic / 8 + magic / 2;
                self.add_bolt(Kind::BloodStar, at, aim, 16, damage);
            }
            Spell::ChargedBolt => {
                for _ in 0..level / 2 + 4 {
                    let damage = rnd(&mut self.rng, magic / 4) + 1;
                    let pattern = (rnd(&mut self.rng, 15) + 1) as u8;
                    let mut spark = Missile::new(
                        Kind::ChargedBolt {
                            pattern,
                            straight: 0,
                        },
                        Owner::Player,
                        at,
                        aim,
                        8,
                    );
                    spark.heading = facing;
                    spark.damage = (damage * POINT, damage * POINT);
                    spark.frame_offset = rnd(&mut self.rng, 8) as u32;
                    self.missiles.push(spark);
                }
            }
            Spell::Lightning => self.add_lightning(Owner::Player, at, aim, level, false),
            Spell::ChainLightning => {
                self.add_lightning(Owner::Player, at, aim, level, false);
                let reach = level + 3;
                let targets: Vec<GridPos> = self
                    .monsters
                    .iter()
                    .map(|(_, x)| x)
                    .filter(|m| m.is_alive() && distance(m.square, at) <= reach)
                    .map(|m| m.square)
                    .collect();
                for square in targets {
                    self.add_lightning(Owner::Player, at, square, level, false);
                }
            }
            Spell::Healing => {
                let amount = self.healing(level);
                let hero = &mut self.player.stats;
                hero.life = (hero.life + amount).min(hero.max_life);
            }
            Spell::HealOther => {
                let Some(friend) = self.friend_for(spell, target) else {
                    return (false, None);
                };
                let mut amount = self.healing(level);
                if self.player.stats.class.class == Class::Monk {
                    amount += amount / 2; // three times as much, not twice
                }
                self.as_hero(friend, |world| {
                    let hero = &mut world.player.stats;
                    hero.life = (hero.life + amount).min(hero.max_life);
                });
            }
            Spell::Resurrect => {
                let Some(friend) = self.friend_for(spell, target) else {
                    return (false, None);
                };
                self.as_hero(friend, World::rise_again);
            }
            Spell::Flash => {
                let rng = &mut self.rng;
                let mut damage = hero_level + 1;
                for _ in 0..=hero_level {
                    damage += rnd(rng, 20);
                }
                let damage = scale(damage, level);
                let damage = damage + damage / 2;
                let mut flash = Missile::new(Kind::Flash, Owner::Player, at, at, 0);
                flash.damage = (damage, damage);
                flash.ticks_left = 19;
                self.missiles.push(flash);
                self.invincible = 19;
            }
            Spell::FireWall | Spell::LightningWall => {
                let Some(spot) = self.nearest(target, 5, |w, p| {
                    p != at && !w.map.level.flags(p).solid() && w.missile_line_clear(at, p)
                }) else {
                    return (false, None);
                };
                let (left, right) = (Some(spot), Some(spot));
                let kind = if spell == Spell::FireWall {
                    Kind::FireWallBuilder { left, right }
                } else {
                    Kind::LightningWallBuilder { left, right }
                };
                let mut builder = Missile::new(kind, Owner::Player, spot, spot, 0);
                builder.heading = facing;
                builder.ticks_left = 7;
                builder.spell_level = level;
                builder.level = hero_level;
                self.missiles.push(builder);
            }
            Spell::FlameWave => {
                let first = step(at, facing);
                if self.map.level.flags(first).blocks_missiles() {
                    return (true, None);
                }
                let left = facing.turned(false).turned(false);
                let right = facing.turned(true).turned(true);
                let mut squares = vec![first];
                for side in [left, right] {
                    for n in 1..=level / 2 + 2 {
                        let square = steps(first, side, n);
                        if self.map.level.flags(square).blocks_missiles() {
                            break;
                        }
                        squares.push(square);
                    }
                }
                for square in squares {
                    let damage = rnd(&mut self.rng, 10) + hero_level + 1;
                    let mut flame = Missile::new(
                        Kind::FlameWave,
                        Owner::Player,
                        square,
                        step(square, facing),
                        16,
                    );
                    flame.damage = (damage * POINT, damage * POINT);
                    flame.ticks_left = 255;
                    self.missiles.push(flame);
                }
            }
            Spell::Inferno => {
                let mut head =
                    Missile::new(Kind::InfernoHead { spat: 0 }, Owner::Player, at, aim, 32);
                head.level = hero_level;
                self.missiles.push(head);
            }
            Spell::Nova => {
                let damage = scale((rnd(rng, 6) * 5 + hero_level + 5) / 2, level);
                self.add_nova(Owner::Player, at, damage);
            }
            Spell::Immolation => {
                let damage = scale((rnd(rng, 6) * 5 + hero_level + 5) / 2, level);
                self.add_ring(Kind::Fireball, at, 16 + level.min(34), damage);
            }
            Spell::RingOfFire => self.ring_of_fire(at, level),
            Spell::Mana => {
                let hero = &mut self.player.stats;
                let mut points = rnd(rng, 10) + 1 + hero_level + level;
                for _ in 0..hero_level {
                    points += rnd(rng, 4);
                }
                for _ in 0..level {
                    points += rnd(rng, 6);
                }
                let amount = match hero.class.class {
                    Class::Sorcerer => 2 * points * POINT,
                    Class::Rogue => points * POINT * 3 / 2,
                    Class::Warrior | Class::Monk => points * POINT,
                };
                hero.mana = (hero.mana + amount).min(hero.max_mana);
            }
            Spell::Magi => {
                let hero = &mut self.player.stats;
                hero.mana = hero.max_mana;
            }
            Spell::Jester => {
                let joke = JESTS[rnd(rng, JESTS.len() as i32) as usize];
                return self.spell_effect(joke, level, target);
            }
            Spell::Reflect => {
                let more = if level > 0 { level } else { 2 } * hero_level;
                self.player.stats.reflections += more;
            }
            Spell::Search => {
                // While it lasts the names of all things are shown.
                self.searching += (2 * hero_level + 10 * level + 245) as u32;
            }
            Spell::Warp => {
                let way = self.stairs.iter().map(|(square, _)| *square);
                let Some(way) = way.min_by_key(|&square| distance(square, at)) else {
                    return (false, None);
                };
                let free = |w: &World, p| w.map.walkable(p) && w.stairs_at(p).is_none();
                let Some(spot) = self.nearest(way, 5, free) else {
                    return (false, None);
                };
                self.player.jump_to(spot);
            }
            rune if rune.is_rune() => {
                if !self.missile_line_clear(at, target) {
                    return (false, None);
                }
                let Some(spot) = self.nearest(target, 9, |w, p| {
                    !w.map.level.flags(p).solid()
                        && !w.stops_missiles(p)
                        && w.missiles.iter().all(|m| m.square != p)
                }) else {
                    return (false, None);
                };
                let mut stone = Missile::new(Kind::Rune(rune), Owner::Player, spot, spot, 0);
                stone.ticks_left = u32::MAX;
                stone.spell_level = level;
                self.missiles.push(stone);
            }
            Spell::Elemental => {
                let damage = scale(2 * (hero_level + rnd(rng, 10) + rnd(rng, 10)) + 4, level) / 2;
                self.add_bolt(Kind::Elemental, at, aim, 16, damage);
                if let Some(last) = self.missiles.last_mut() {
                    last.group = direction8(at, aim);
                }
            }
            Spell::BoneSpirit => {
                self.add_bolt(Kind::BoneSpirit, at, aim, 16, 0);
                if let Some(last) = self.missiles.last_mut() {
                    last.group = direction8(at, aim);
                }
            }
            Spell::Guardian => {
                let Some(spot) = self.nearest(target, 5, |w, p| {
                    w.map.monster_on(p).is_none()
                        && !w.map.level.flags(p).solid()
                        && !w.map.level.flags(p).blocks_missiles()
                        && w.missile_line_clear(at, p)
                }) else {
                    return (false, None);
                };
                let ticks = ((level + hero_level / 2).min(30) * 16).max(30) as u32;
                let mut guardian = Missile::new(Kind::Guardian, Owner::Player, spot, spot, 0);
                guardian.ticks_left = ticks;
                guardian.spell_level = level;
                self.missiles.push(guardian);
            }
            Spell::StoneCurse => {
                let Some(spot) = self.nearest(target, 5, |w, p| {
                    w.map
                        .monster_on(p)
                        .and_then(|id| w.monsters.get(id))
                        .is_some_and(|m| m.is_alive() && m.data().id != DIABLO && !m.hidden)
                }) else {
                    return (false, None);
                };
                self.turn_to_stone(spot, level);
            }
            Spell::Apocalypse => {
                let mut damage = hero_level;
                for _ in 0..hero_level {
                    damage += rnd(rng, 6);
                }
                let near = |m: &&crate::monster::Monster| {
                    (m.square.0 - at.0).abs() <= 8 && (m.square.1 - at.1).abs() <= 8
                };
                let there = self.monsters.iter().map(|(_, m)| m).filter(near);
                let there: Vec<GridPos> =
                    there.filter(|m| m.is_alive()).map(|m| m.square).collect();
                for square in there {
                    let mut blast = Missile::new(Kind::Doom, Owner::Player, square, square, 0);
                    blast.damage = (damage * POINT, damage * POINT);
                    blast.ticks_left = 15;
                    self.missiles.push(blast);
                }
            }
            Spell::ManaShield => {
                if self.player.stats.mana_shield {
                    return (false, None);
                }
                self.player.stats.mana_shield = true;
            }
            Spell::Teleport => {
                let Some(spot) = self.nearest(target, 5, |w, p| w.map.walkable(p)) else {
                    return (false, None);
                };
                self.player.jump_to(spot);
            }
            Spell::Phasing => {
                let mut spots = Vec::new();
                for dy in -6..=6_i32 {
                    for dx in -6..=6_i32 {
                        if dx.abs() <= 3 || dy.abs() <= 3 {
                            continue;
                        }
                        let p = (at.0 + dx, at.1 + dy);
                        if self.map.walkable(p) {
                            spots.push(p);
                        }
                    }
                }
                if spots.is_empty() {
                    return (false, None);
                }
                let pick = spots[rnd(&mut self.rng, spots.len() as i32) as usize];
                self.player.jump_to(pick);
            }
            Spell::Infravision => self.infravision = scale(1584, level) as u32,
            Spell::TrapDisarm => {
                // Walk up to the object, try to disarm it, then use it.
                let Some(index) = self.object_at_click(target, false) else {
                    return (false, None);
                };
                self.operate(index);
                self.disarming = true;
            }
            Spell::TownPortal if self.area == Area::Pit => return (false, None),
            Spell::TownPortal => {
                let Some(spot) = self.nearest(target, 5, |w, p| {
                    w.map.walkable(p)
                        && w.stairs_at(p).is_none()
                        && w.portal_at(p).is_none()
                        && p != at
                }) else {
                    return (false, None);
                };
                self.open_portal(self.hero_id(), spot);
            }
            Spell::Identify | Spell::ItemRepair | Spell::StaffRecharge => {
                return (true, Some(WorldEvent::ChooseItem(spell)));
            }
            _ => return (false, None),
        }
        (true, None)
    }

    /// The monster on `square` turns to stone for a while.
    fn turn_to_stone(&mut self, square: GridPos, level: i32) {
        if let Some(id) = self.map.monster_on(square)
            && let Some(m) = self.monsters.get_mut(id)
            && m.petrified == 0
            && m.data().id != DIABLO
        {
            m.petrified = ((level + 6).min(15) * 16) as u32;
        }
    }

    /// Fire burns three squares from `center` all around.
    fn ring_of_fire(&mut self, center: GridPos, level: i32) {
        let hero_level = self.player.stats.level;
        let rng = &mut self.rng;
        let damage = (rnd(rng, 10) + rnd(rng, 10) + 2 + hero_level) * 8;
        for dy in -3..=3_i32 {
            for dx in -3..=3_i32 {
                // Round, without the corners.
                let around = dx.abs().max(dy.abs()) == 3 && dx.abs() + dy.abs() < 6;
                let square = (center.0 + dx, center.1 + dy);
                if !around
                    || self.stops_missiles(square)
                    || !self.missile_line_clear(center, square)
                {
                    continue;
                }
                let mut flame = Missile::new(Kind::FireWall, Owner::Player, square, square, 0);
                flame.hurts_player_too = true;
                flame.damage = (damage, damage);
                flame.ticks_left = (10 * (level + 1).max(1) * 16) as u32;
                flame.frame_offset = rnd(&mut self.rng, 11) as u32;
                self.missiles.push(flame);
            }
        }
    }

    /// Somebody stepped on `rune`: what it held goes off.
    fn rune_goes_off(&mut self, rune: &Missile, spell: Spell, spawned: &mut Vec<Missile>) {
        let (at, level) = (rune.square, rune.spell_level);
        let hero_level = self.player.stats.level;
        let rng = &mut self.rng;
        match spell {
            Spell::RuneOfFire => {
                let damage = scale(2 * (hero_level + rnd(rng, 10) + rnd(rng, 10)) + 4, level);
                let mut fire = Missile::new(Kind::Fireball, Owner::Player, at, at, 0);
                fire.damage = (damage * POINT, damage * POINT);
                fire.hurts_player_too = true;
                self.burst(&fire, spawned);
            }
            Spell::RuneOfLight => {
                let damage = (rnd(rng, 10) + rnd(rng, 10) + 2 + hero_level) * 16;
                let mut spark = Missile::new(Kind::LightningWall, Owner::Player, at, at, 0);
                spark.hurts_player_too = true;
                spark.damage = (damage, damage);
                spark.ticks_left = (255 * (level + 1)) as u32;
                spawned.push(spark);
            }
            Spell::RuneOfNova | Spell::RuneOfImmolation => {
                let damage = scale((rnd(rng, 6) * 5 + hero_level + 5) / 2, level);
                // (`spawned` can't be used: these make their own missiles.)
                if spell == Spell::RuneOfNova {
                    self.add_nova(Owner::Player, at, damage);
                } else {
                    self.add_ring(Kind::Fireball, at, 16 + level.min(34), damage);
                }
            }
            _ => self.turn_to_stone(at, level),
        }
    }

    /// What a healing spell at `level` gives, cast by the acting hero.
    fn healing(&mut self, level: i32) -> i32 {
        let hero_level = self.player.stats.level;
        let rng = &mut self.rng;
        let mut points = rnd(rng, 10) + 1 + hero_level + level;
        for _ in 0..hero_level {
            points += rnd(rng, 4);
        }
        for _ in 0..level {
            points += rnd(rng, 6);
        }
        let amount = points * POINT;
        match self.player.stats.class.class {
            Class::Warrior | Class::Monk => 2 * amount,
            Class::Rogue => amount + amount / 2,
            Class::Sorcerer => amount,
        }
    }

    /// The other hero whom `spell`, cast toward `target`, helps: the nearest
    /// one to it in sight who is alive, or for Resurrect who is dead.
    pub fn friend_for(&self, spell: Spell, target: GridPos) -> Option<HeroId> {
        let own = self.hero_id();
        self.heroes()
            .filter(|&(id, hero)| {
                let needs_it = match spell {
                    Spell::Resurrect => hero.is_dead(),
                    _ => !hero.is_down(),
                };
                let at = hero.square();
                let seen = self.area == super::Area::Town || self.vision.is_visible(at);
                id != own && needs_it && seen && distance(at, target) <= FRIEND_REACH
            })
            .min_by_key(|(_, hero)| distance(hero.square(), target))
            .map(|(id, _)| id)
    }

    /// The acting hero, who is dead, stands up again, barely alive.
    fn rise_again(&mut self) {
        let stats = self.player.stats.clone();
        let facing = self.player.facing();
        let at = self.nearest_free(self.player.square());
        self.put_hero(stats, at, facing);
        let hero = &mut self.player.stats;
        hero.life = REVIVED_LIFE.min(hero.max_life);
        hero.mana = 0;
        hero.mana_shield = false;
        self.news = Some(WorldEvent::Revived);
        let blast = blast_at(Blast::Revival, at, Owner::Player);
        self.missiles.push(blast);
    }

    /// Opens hero `owner`'s town portal on `square` (closing any other of
    /// theirs in this area).
    pub fn open_portal(&mut self, owner: HeroId, square: GridPos) {
        self.close_portal(owner);
        let mut portal = Missile::new(Kind::TownPortal, Owner::Player, square, square, 0);
        portal.ticks_left = u32::MAX;
        portal.hero = Some(owner);
        self.missiles.push(portal);
    }

    /// Closes hero `owner`'s town portal here, if any.
    pub fn close_portal(&mut self, owner: HeroId) {
        self.missiles
            .retain(|m| m.kind != Kind::TownPortal || m.hero.unwrap_or(0) != owner);
    }

    /// The town portals open in this area: whose, and where. (Those in old
    /// saves are nobody's: they belong to the hero, who is alone.)
    pub fn portals(&self) -> impl Iterator<Item = (HeroId, GridPos)> {
        let portals = self.missiles.iter().filter(|m| m.kind == Kind::TownPortal);
        portals.map(|m| (m.hero.unwrap_or(0), m.square))
    }

    /// Whose town portal is on `square`.
    pub fn portal_at(&self, square: GridPos) -> Option<HeroId> {
        let portal = self.portals().find(|&(_, at)| at == square)?;
        Some(portal.0)
    }

    /// Where hero `owner`'s town portal is.
    pub fn portal_of(&self, owner: HeroId) -> Option<GridPos> {
        let portal = self.portals().find(|&(whose, _)| whose == owner)?;
        Some(portal.1)
    }

    /// A flying bolt of `kind` from `from` toward `to` at `speed`, doing
    /// `damage` points.
    pub(super) fn add_bolt(
        &mut self,
        kind: Kind,
        from: GridPos,
        to: GridPos,
        speed: i32,
        damage: i32,
    ) {
        let mut bolt = Missile::new(kind, Owner::Player, from, to, speed);
        bolt.damage = (damage * POINT, damage * POINT);
        bolt.level = self.player.stats.level;
        self.missiles.push(bolt);
    }

    /// A ring of fire balls flying out from `at`, each doing `damage`
    /// points (a Nova).
    pub(super) fn add_nova(&mut self, owner: Owner, at: GridPos, damage: i32) {
        for to in nova_targets(at) {
            let mut ball = Missile::new(Kind::NovaBall, owner, at, to, 16);
            ball.damage = (damage * POINT, damage * POINT);
            ball.ticks_left = 255;
            ball.frame_offset = rnd(&mut self.rng, 8) as u32;
            self.missiles.push(ball);
        }
    }

    /// Bolts of `kind` fly from `at` to all sides.
    fn add_ring(&mut self, kind: Kind, at: GridPos, speed: i32, damage: i32) {
        for to in nova_targets(at) {
            self.add_bolt(kind, at, to, speed, damage);
        }
    }

    /// A trap fires `shot` from `from` at `target` (see "Traps" in
    /// `docs/mechanics/objects.md`): arrows do the level to twice the level,
    /// a Firebolt the level plus up to twice more, lightning and Novas less.
    pub(super) fn trap_fires(
        &mut self,
        shot: crate::object::TrapShot,
        from: GridPos,
        target: GridPos,
    ) {
        self.hear("trap", Some(from));
        use crate::object::TrapShot;
        let depth = i32::from(self.depth().max(1));
        match shot {
            TrapShot::Arrow | TrapShot::FireArrow => {
                let kind = if shot == TrapShot::Arrow {
                    Kind::Arrow
                } else {
                    Kind::FireArrow
                };
                let mut arrow =
                    Missile::new(kind, Owner::Trap, from, target, crate::missile::ARROW_SPEED);
                // In whole points, like every arrow's.
                arrow.damage = (depth, 2 * depth);
                arrow.level = depth;
                self.missiles.push(arrow);
            }
            TrapShot::Firebolt => {
                let damage = depth + rnd(&mut self.rng, 2 * depth);
                let mut bolt = Missile::new(Kind::Firebolt, Owner::Trap, from, target, 16);
                bolt.damage = (damage * POINT, damage * POINT);
                bolt.level = depth;
                self.missiles.push(bolt);
            }
            TrapShot::Lightning => {
                let mut head = Missile::new(
                    Kind::LightningHead { thin: false },
                    Owner::Trap,
                    from,
                    target,
                    32,
                );
                head.level = depth;
                head.damage = (depth / 2, depth / 2);
                self.missiles.push(head);
            }
            TrapShot::Nova => {
                let rng = &mut self.rng;
                let damage = depth / 2 + rnd(rng, 3) + rnd(rng, 3) + rnd(rng, 3) + 3;
                self.add_nova(Owner::Trap, from, damage);
            }
        }
    }

    /// A lightning bolt from `from` toward `to`.
    pub(super) fn add_lightning(
        &mut self,
        owner: Owner,
        from: GridPos,
        to: GridPos,
        level: i32,
        thin: bool,
    ) {
        let mut head = Missile::new(Kind::LightningHead { thin }, owner, from, to, 32);
        head.spell_level = level;
        head.level = self.player.stats.level;
        if let Owner::Monster(id) = owner
            && let Some(m) = self.monsters.get(id)
        {
            head.level = m.level();
            head.damage = m.attack().damage;
        }
        self.missiles.push(head);
    }

    /// The square nearest `center` (rings out to `reach`) that passes `ok`.
    fn nearest(
        &self,
        center: GridPos,
        reach: i32,
        ok: impl Fn(&World, GridPos) -> bool,
    ) -> Option<GridPos> {
        (0..=reach)
            .flat_map(|r| {
                (-r..=r)
                    .flat_map(move |dy| (-r..=r).map(move |dx| (dx, dy)))
                    .filter(move |&(dx, dy)| dx.abs().max(dy.abs()) == r)
            })
            .map(|(dx, dy)| (center.0 + dx, center.1 + dy))
            .find(|&p| super::WalkMap::index(p).is_some() && ok(self, p))
    }

    /// True if nothing between `from` and `to` stops missiles.
    fn missile_line_clear(&self, from: GridPos, to: GridPos) -> bool {
        line_clear(from, to, |p| !self.map.level.flags(p).blocks_missiles())
    }

    /// True if `square` stops missiles (or is off the map): a wall, a
    /// closed door or a solid object such as a barrel.
    fn stops_missiles(&self, square: GridPos) -> bool {
        super::WalkMap::index(square).is_none()
            || self.map.level.flags(square).blocks_missiles()
            || self
                .object_on(square)
                .is_some_and(|i| !self.objects[i].lets_missiles_pass())
    }

    // Monsters casting.

    /// Monster `id` throws `spell` toward `target`.
    pub(super) fn monster_casts(&mut self, id: MonsterId, spell: MonsterSpell, target: GridPos) {
        let Some(&m) = self.monsters.get(id) else {
            return;
        };
        let owner = Owner::Monster(id);
        let (low, high) = m.attack().damage;
        let roll = between(&mut self.rng, low, high);
        let bolt = |kind: Kind, speed: i32| {
            let mut missile = Missile::new(kind, owner, m.square, target, speed);
            missile.damage = (low * POINT, high * POINT);
            missile.level = m.level();
            missile
        };
        match spell {
            MonsterSpell::Firebolt => {
                let mut b = bolt(Kind::Firebolt, 26);
                b.damage = (roll * POINT, roll * POINT);
                self.missiles.push(b);
            }
            MonsterSpell::Fireball => {
                let mut b = bolt(Kind::Fireball, 16);
                b.damage = (roll * POINT, roll * POINT);
                self.missiles.push(b);
            }
            MonsterSpell::BloodStar => {
                let b = bolt(Kind::BloodStar, 16);
                self.missiles.push(b);
            }
            MonsterSpell::Flare(color) => {
                let b = bolt(Kind::Flare(color), 16);
                self.missiles.push(b);
            }
            MonsterSpell::HorkSpawn => {
                let mut spawn = bolt(Kind::HorkSpawn, HORK_SPEED);
                spawn.ticks_left = HORK_TICKS;
                spawn.heading = m.facing;
                self.missiles.push(spawn);
            }
            MonsterSpell::MagmaBall => {
                let b = bolt(Kind::MagmaBall, 16);
                self.missiles.push(b);
            }
            MonsterSpell::Acid => {
                let mut b = bolt(Kind::Acid, 16);
                b.ticks_left = (5 * (m.intelligence + 4)) as u32;
                b.spell_level = m.intelligence;
                self.missiles.push(b);
            }
            MonsterSpell::ChargedBolt => {
                let facing = Direction::toward(m.square, target).unwrap_or(m.facing);
                let mut spark = bolt(
                    Kind::ChargedBolt {
                        pattern: (rnd(&mut self.rng, 15) + 1) as u8,
                        straight: 0,
                    },
                    8,
                );
                spark.heading = facing;
                spark.damage = (15 * POINT, 15 * POINT);
                self.missiles.push(spark);
            }
            MonsterSpell::Lightning | MonsterSpell::ThinLightning => {
                let thin = spell == MonsterSpell::ThinLightning;
                self.add_lightning(owner, m.square, target, 0, thin);
            }
            MonsterSpell::Apocalypse => {
                // A blast of fire on the hero, if in a clear line.
                let at = self.player.future_square();
                if self.missile_line_clear(m.square, at) {
                    let mut boom = Missile::new(Kind::Apocalypse, owner, at, at, 0);
                    boom.damage = (APOCALYPSE_DAMAGE * POINT, APOCALYPSE_DAMAGE * POINT);
                    boom.level = m.level();
                    boom.ticks_left = APOCALYPSE_TICKS;
                    self.missiles.push(boom);
                }
            }
            MonsterSpell::Flash => {
                let mut flash = Missile::new(Kind::Flash, owner, m.square, m.square, 0);
                flash.damage = (m.level() * 2, m.level() * 2);
                flash.ticks_left = 19;
                flash.level = m.level();
                self.missiles.push(flash);
            }
        }
    }

    /// What the Hork Demon has spat out gets on its feet.
    fn hork_spawn_lands(&mut self, m: &Missile) {
        let free = |w: &World, p: GridPos| w.map.walkable(p) && p != w.player.square();
        let full = self.monsters.len() >= crate::spawn::MAX_MONSTERS;
        let Some(kind) = kind_index("hork_spawn").filter(|_| !full) else {
            return;
        };
        if let Some(square) = self.nearest(m.square, 1, free) {
            let mut spawn = Monster::spawn(kind, square, &mut self.rng);
            spawn.facing = m.heading;
            self.add(spawn);
        }
    }

    // Every tick.

    /// Moves every missile on one tick and lets it hit what it meets.
    pub(super) fn tick_missiles(&mut self) {
        self.spells_run_down();
        self.others_act(|world| {
            world.spells_run_down();
            world.shield_needs_mana();
            None
        });
        let mut spawned = Vec::new();
        let mut i = 0;
        while i < self.missiles.len() {
            let mut missile = self.missiles[i];
            if missile.age == 0 {
                self.missile_sound(&missile, false);
            }
            // Whoever threw it is the acting hero while it flies on.
            let first_new = spawned.len();
            let flies_on = match self.thrower(&missile) {
                Some(slot) => self.as_other(slot, |w| w.advance(&mut missile, &mut spawned)),
                None => self.advance(&mut missile, &mut spawned),
            };
            for new in &mut spawned[first_new..] {
                new.hero = missile.hero;
            }
            if flies_on {
                self.missiles[i] = missile;
                i += 1;
            } else {
                if missile.ticks_left > 0 {
                    // It ended on something, not by running out.
                    self.missile_sound(&missile, true);
                }
                self.missiles.swap_remove(i);
            }
        }
        self.missiles.extend(spawned);
        self.shield_needs_mana();
    }

    /// The acting hero's spells that last a while run down by a tick.
    fn spells_run_down(&mut self) {
        self.invincible = self.invincible.saturating_sub(1);
        self.safe = self.safe.saturating_sub(1);
        self.infravision = self.infravision.saturating_sub(1);
        self.searching = self.searching.saturating_sub(1);
    }

    /// The acting hero's Mana Shield goes when there is no mana left.
    fn shield_needs_mana(&mut self) {
        if self.player.stats.mana_shield && self.player.stats.mana <= 0 {
            self.player.stats.mana_shield = false;
        }
    }

    /// One tick of one missile. Returns false when it is gone.
    fn advance(&mut self, m: &mut Missile, spawned: &mut Vec<Missile>) -> bool {
        m.age += 1;
        if m.ticks_left != u32::MAX {
            m.ticks_left = m.ticks_left.saturating_sub(1);
        }
        match m.kind {
            Kind::Arrow
            | Kind::FireArrow
            | Kind::LightningArrow
            | Kind::Firebolt
            | Kind::Fireball
            | Kind::HolyBolt
            | Kind::BloodStar
            | Kind::Flare(_)
            | Kind::MagmaBall
            | Kind::Acid => self.fly_bolt(m, spawned),
            Kind::HorkSpawn => {
                let mut blocked = false;
                let before = m.square;
                for square in m.fly() {
                    if self.stops_missiles(square) {
                        blocked = true;
                        break;
                    }
                }
                if blocked {
                    m.back_to(before);
                }
                let flies_on = m.ticks_left > 0 && !blocked;
                if !flies_on {
                    self.hork_spawn_lands(m);
                }
                flies_on
            }
            Kind::ChargedBolt { pattern, straight } => {
                let (pattern, straight) = if straight == 0 {
                    let dir = match SPARK_TURNS[usize::from(pattern) % 16] {
                        -1 => m.heading.turned(false),
                        1 => m.heading.turned(true),
                        _ => m.heading,
                    };
                    m.aim(step(m.square, dir), 8);
                    ((pattern + 1) & 15, 16)
                } else {
                    (pattern, straight - 1)
                };
                m.kind = Kind::ChargedBolt { pattern, straight };
                for square in m.fly() {
                    if self.stops_missiles(square) {
                        return false;
                    }
                    if self.hit_square(m, square) {
                        spawned.push(blast_at(Blast::Spark, square, m.owner));
                        return false;
                    }
                }
                m.ticks_left > 0
            }
            Kind::LightningHead { thin } => {
                for square in m.fly() {
                    if self.stops_missiles(square) {
                        return false;
                    }
                    let mut bolt =
                        Missile::new(Kind::Lightning { thin }, m.owner, square, square, 0);
                    bolt.from = m.from;
                    bolt.level = m.level;
                    bolt.frame_offset = rnd(&mut self.rng, 8) as u32;
                    bolt.damage = self.lightning_damage(m);
                    bolt.ticks_left = match m.owner {
                        Owner::Player => (m.spell_level / 2 + 6) as u32,
                        Owner::Monster(_) | Owner::Trap => 10,
                    };
                    spawned.push(bolt);
                }
                m.ticks_left > 0
            }
            Kind::Lightning { .. } => {
                if m.square != m.from {
                    self.hit_square(m, m.square);
                }
                m.ticks_left > 0
            }
            Kind::Rune(spell) => {
                let at = m.square;
                let stepped_on = self.map.monster_on(at).is_some()
                    || at == self.player.square()
                    || self.map.heroes.contains(&at);
                if stepped_on {
                    self.rune_goes_off(m, spell, spawned);
                }
                !stepped_on
            }
            Kind::FireWall | Kind::LightningWall | Kind::AcidPuddle => {
                self.hit_square(m, m.square);
                m.ticks_left > 0
            }
            Kind::FireWallBuilder { left, right } | Kind::LightningWallBuilder { left, right } => {
                if m.ticks_left == 0 {
                    return false;
                }
                let fire = matches!(m.kind, Kind::FireWallBuilder { .. });
                let grow = |w: &mut World,
                            end: Option<GridPos>,
                            dir: Direction,
                            out: &mut Vec<Missile>| {
                    let at = end?;
                    let next = step(at, dir);
                    if w.stops_missiles(at) || super::WalkMap::index(next).is_none() {
                        return None;
                    }
                    let rng = &mut w.rng;
                    let damage = (rnd(rng, 10) + rnd(rng, 10) + 2 + m.level) * 8;
                    if !fire {
                        let mut spark = Missile::new(Kind::LightningWall, m.owner, at, at, 0);
                        spark.hurts_player_too = true;
                        spark.damage = (2 * damage, 2 * damage);
                        spark.ticks_left = (255 * (m.spell_level + 1).max(1)) as u32;
                        spark.frame_offset = rnd(rng, 8) as u32;
                        out.push(spark);
                        return Some(next);
                    }
                    let mut flame = Missile::new(Kind::FireWall, Owner::Player, at, at, 0);
                    flame.hurts_player_too = true;
                    flame.damage = (damage, damage);
                    flame.ticks_left = (10 * (m.spell_level + 1).max(1) * 16) as u32;
                    flame.frame_offset = rnd(rng, 11) as u32;
                    out.push(flame);
                    Some(next)
                };
                let left_dir = m.heading.turned(false).turned(false);
                let right_dir = m.heading.turned(true).turned(true);
                let left = grow(self, left, left_dir, spawned);
                let right = grow(self, right, right_dir, spawned);
                m.kind = if fire {
                    Kind::FireWallBuilder { left, right }
                } else {
                    Kind::LightningWallBuilder { left, right }
                };
                true
            }
            Kind::FlameWave | Kind::NovaBall => {
                for square in m.fly() {
                    if self.stops_missiles(square) {
                        return false;
                    }
                    self.hit_square(m, square);
                }
                m.ticks_left > 0
            }
            Kind::InfernoHead { spat } => {
                for square in m.fly() {
                    if self.stops_missiles(square) || spat >= 3 {
                        return false;
                    }
                    let i = rnd(&mut self.rng, m.level.max(1)) + rnd(&mut self.rng, 2);
                    let damage = 8 * i + 16;
                    let damage = damage + damage / 2;
                    let delay = 5 * u32::from(spat);
                    let mut flame =
                        Missile::new(Kind::Inferno { delay }, m.owner, square, square, 0);
                    flame.damage = (damage, damage);
                    flame.ticks_left = delay + 20;
                    spawned.push(flame);
                    m.kind = Kind::InfernoHead { spat: spat + 1 };
                }
                matches!(m.kind, Kind::InfernoHead { spat } if spat < 3) && m.ticks_left > 0
            }
            Kind::Inferno { delay } => {
                m.kind = Kind::Inferno {
                    delay: delay.saturating_sub(1),
                };
                self.hit_square(m, m.square);
                m.ticks_left > 0
            }
            Kind::Elemental | Kind::BoneSpirit => self.fly_seeker(m, spawned),
            Kind::Guardian => {
                if m.ticks_left.is_multiple_of(16) && m.ticks_left > 0 {
                    self.guardian_spits(m, spawned);
                }
                m.ticks_left > 0
            }
            Kind::Flash => {
                for (dx, dy) in AROUND {
                    let square = (m.square.0 + dx, m.square.1 + dy);
                    self.hit_square(m, square);
                }
                m.ticks_left > 0
            }
            Kind::Blast(_) => m.ticks_left > 0,
            Kind::Doom => {
                if m.age == 1 {
                    self.hit_square(m, m.square);
                }
                m.ticks_left > 0
            }
            Kind::Apocalypse => {
                // It hits the hero once, if the hero is (still) there.
                if m.last_hit.is_none() && self.hit_square(m, m.square) {
                    m.last_hit = Some(m.square);
                }
                m.ticks_left > 0
            }
            Kind::TownPortal | Kind::RedPortal => true,
        }
    }

    /// The per-tick damage (64ths) a lightning bolt's squares do: for the
    /// hero 2 + rnd(2) + rnd(level) points, for monsters twice their roll
    /// in 64ths.
    fn lightning_damage(&mut self, head: &Missile) -> (i32, i32) {
        match head.owner {
            // A bow's lightning has its damage from the start.
            Owner::Player if head.damage.1 > 0 => head.damage,
            Owner::Player => {
                let rng = &mut self.rng;
                let points = rnd(rng, 2) + rnd(rng, head.level.max(1)) + 2;
                (points * POINT, points * POINT)
            }
            Owner::Monster(_) | Owner::Trap => {
                let roll = between(&mut self.rng, head.damage.0, head.damage.1);
                (2 * roll, 2 * roll)
            }
        }
    }

    /// A bolt flies on; it bursts on what it hits, at a wall, or when its
    /// time runs out.
    fn fly_bolt(&mut self, m: &mut Missile, spawned: &mut Vec<Missile>) -> bool {
        if m.kind.is_arrow() {
            m.flown += 1;
        }
        let before = m.square;
        let mut last_open = before;
        for square in m.fly() {
            if self.stops_missiles(square) {
                // A barrel it runs into breaks.
                self.break_object_at(square);
                m.back_to(last_open);
                self.burst(m, spawned);
                return false;
            }
            if self.hit_square(m, square) {
                m.back_to(square);
                self.burst(m, spawned);
                return false;
            }
            last_open = square;
        }
        if m.ticks_left == 0 {
            self.burst(m, spawned);
            return false;
        }
        true
    }

    /// What a bolt leaves where it stops.
    pub(super) fn burst(&mut self, m: &Missile, spawned: &mut Vec<Missile>) {
        let at = m.square;
        match m.kind {
            Kind::Firebolt | Kind::MagmaBall => spawned.push(blast_at(Blast::Small, at, m.owner)),
            Kind::FireArrow | Kind::LightningArrow if m.owner == Owner::Player => {
                self.arrow_bursts(m.kind, at);
            }
            Kind::HolyBolt => spawned.push(blast_at(Blast::Holy, at, m.owner)),
            Kind::BloodStar => spawned.push(blast_at(Blast::Blood, at, m.owner)),
            Kind::Flare(color) => {
                spawned.push(blast_at(Blast::Flare(color), at, m.owner));
            }
            Kind::Fireball | Kind::Elemental => {
                for (dx, dy) in AROUND {
                    let square = (at.0 + dx, at.1 + dy);
                    if !self.stops_missiles(square) && self.missile_line_clear(m.from, square) {
                        self.hit_square(m, square);
                    }
                }
                spawned.push(blast_at(Blast::Big, at, m.owner));
            }
            Kind::Acid => {
                spawned.push(blast_at(Blast::AcidSplash, at, m.owner));
                let mut puddle = Missile::new(Kind::AcidPuddle, m.owner, at, at, 0);
                // The original gives it 1 or 2 64ths, which count as one
                // whole point of life.
                puddle.damage = (POINT, POINT);
                puddle.level = m.level;
                puddle.ticks_left = (rnd(&mut self.rng, 15) + 40 * (m.spell_level + 1)) as u32;
                spawned.push(puddle);
            }
            Kind::BoneSpirit => spawned.push(blast_at(Blast::Bone, at, m.owner)),
            _ => {}
        }
    }

    /// Elemental and Bone Spirit: fly to the clicked square, then turn
    /// toward the nearest monster in sight within 19 squares.
    fn fly_seeker(&mut self, m: &mut Missile, spawned: &mut Vec<Missile>) -> bool {
        let mut last_open = m.square;
        for square in m.fly() {
            if self.stops_missiles(square) {
                // A barrel it runs into breaks.
                self.break_object_at(square);
                m.back_to(last_open);
                self.burst(m, spawned);
                return false;
            }
            if self.hit_square(m, square) {
                m.back_to(square);
                self.burst(m, spawned);
                return false;
            }
            last_open = square;
            if square == m.target && m.spell_level >= 0 {
                // Reached the target: hunt the nearest monster.
                m.spell_level = -1;
                m.ticks_left = 255;
                let prey = self
                    .monsters
                    .iter()
                    .map(|(_, x)| x)
                    .filter(|x| x.is_alive() && !x.hidden && distance(x.square, square) <= 19)
                    .filter(|x| self.missile_line_clear(square, x.square))
                    .min_by_key(|x| distance(x.square, square))
                    .map(|x| x.square);
                let next = prey.unwrap_or_else(|| step(square, self.player.facing()));
                m.aim(next, 16);
                m.group = direction8(square, next);
            }
        }
        if m.ticks_left == 0 {
            self.burst(m, spawned);
            return false;
        }
        true
    }

    /// The Guardian spits a firebolt at the nearest monster it can see
    /// within 6 squares.
    fn guardian_spits(&mut self, g: &Missile, spawned: &mut Vec<Missile>) {
        let at = g.square;
        let prey = self
            .monsters
            .iter()
            .map(|(_, x)| x)
            .filter(|x| x.is_alive() && !x.hidden && distance(x.square, at) <= 6)
            .filter(|x| self.missile_line_clear(at, x.square))
            .min_by_key(|x| distance(x.square, at))
            .map(|x| x.square);
        let Some(prey) = prey else {
            return;
        };
        let magic = self.player.stats.stat(crate::character::Stat::Magic);
        let damage = rnd(&mut self.rng, 10) + magic / 8 + g.spell_level + 1;
        let mut bolt = Missile::new(
            Kind::Firebolt,
            Owner::Player,
            at,
            prey,
            16 + (2 * g.spell_level).min(47),
        );
        bolt.damage = (damage * POINT, damage * POINT);
        spawned.push(bolt);
    }

    // Hits.

    /// Lets missile `m` hit whoever stands on `square`. Returns true if it
    /// hit someone. A hero's missiles never hurt the other heroes.
    fn hit_square(&mut self, m: &Missile, square: GridPos) -> bool {
        let mut hit = false;
        let hurts_monsters = matches!(m.owner, Owner::Player);
        if hurts_monsters && let Some(id) = self.map.monster_on(square) {
            hit |= self.missile_hits_monster(m, id);
        }
        let hurts_player = matches!(m.owner, Owner::Monster(_) | Owner::Trap) || m.hurts_player_too;
        let on_player = square == self.player.square() || square == self.player.future_square();
        if hurts_player && on_player {
            hit |= self.missile_hits_player(m);
        }
        if !matches!(m.owner, Owner::Player) && self.map.heroes.contains(&square) {
            self.others_act(|world| {
                let there = [world.player.square(), world.player.future_square()];
                if there.contains(&square) {
                    hit |= world.missile_hits_player(m);
                }
                None
            });
        }
        hit
    }

    /// The hero's missile `m` meets monster `id`: immunities, a roll to
    /// hit, damage (a quarter if resistant). Returns true if it hit.
    fn missile_hits_monster(&mut self, m: &Missile, id: MonsterId) -> bool {
        let Some(&monster) = self.monsters.get(id) else {
            return false;
        };
        if !monster.is_alive() || monster.mode == Mode::Dying {
            return false;
        }
        let data = monster.data();
        let resists = monster.resists();
        // (An arrow burns only where it stops.)
        let element = if m.kind.is_arrow() {
            Element::Physical
        } else {
            m.kind.element()
        };
        let resistance = match element {
            Element::Physical => Resistance::Normal,
            Element::Fire => resists.fire,
            Element::Lightning => resists.lightning,
            Element::Magic => resists.magic,
            Element::Acid => resists.acid,
        };
        let holy_proof = m.kind == Kind::HolyBolt
            && (data.class != MonsterClass::Undead && data.id != DIABLO || data.id == "bone_demon");
        if resistance == Resistance::Immune || holy_proof {
            return false;
        }
        let hero = &self.player.stats;
        let chance = if m.kind.is_arrow() {
            combat::player_arrow_chance(hero, monster.armor(), m.flown)
        } else {
            combat::player_spell_chance(hero, monster.level())
        };
        if monster.petrified == 0 && combat::roll(&mut self.rng) >= chance {
            return false;
        }
        let mut damage = match m.kind {
            kind if kind.is_arrow() => combat::arrow_damage(&mut self.rng, hero, data.class),
            Kind::BoneSpirit => monster.life / 3,
            _ => between(&mut self.rng, m.damage.0, m.damage.1),
        };
        if resistance == Resistance::Resist {
            damage /= 4;
        }
        if self.hurt_monster(id, damage) {
            self.level_up = true;
        }
        if m.kind.is_arrow() && self.player.stats.gear.bonuses.knockback && monster.petrified == 0 {
            self.knock_back(id);
        }
        true
    }

    /// A monster's missile (or the hero's own fire wall) meets the hero: a
    /// roll to hit, maybe a block, resistance, then damage. Returns true if
    /// it hit (or was blocked).
    pub(super) fn missile_hits_player(&mut self, m: &Missile) -> bool {
        if self.player.is_down() || self.invincible > 0 {
            return false;
        }
        let depth = self.depth();
        let monster = match m.owner {
            Owner::Monster(id) => self.monsters.get(id).copied(),
            Owner::Player | Owner::Trap => None,
        };
        let hero = &self.player.stats;
        let hero_powers = hero.gear.bonuses;
        let arrow = m.kind.is_arrow();
        let chance = match (m.kind, monster) {
            _ if arrow && m.owner == Owner::Trap => combat::trap_arrow_chance(hero, m.flown, depth),
            (Kind::Arrow, _) => combat::arrow_chance(m.to_hit, m.level, hero, m.flown, depth),
            (_, Some(_)) => combat::spell_chance_on_player(Some(m.level), hero, depth),
            (_, None) => combat::spell_chance_on_player(None, hero, depth),
        };
        if combat::roll(&mut self.rng) >= chance {
            return false;
        }
        // Area missiles (walls, lightning, flashes, puddles) do their damage
        // in 64ths and can't be blocked.
        let area = matches!(
            m.kind,
            Kind::Lightning { .. }
                | Kind::FireWall
                | Kind::LightningWall
                | Kind::Flash
                | Kind::AcidPuddle
                | Kind::Inferno { .. }
        );
        let element = m.kind.element();
        let resist = match element {
            Element::Fire => hero.gear.resists[0],
            Element::Lightning => hero.gear.resists[1],
            Element::Magic | Element::Acid => hero.gear.resists[2],
            Element::Physical => 0,
        };
        if !area && resist <= 0 && self.player.can_block() {
            let level = monster.map_or(m.level, |x| x.level());
            let block = combat::arrow_block_chance(hero, level);
            if combat::roll(&mut self.rng) < block {
                let from = monster.map_or(m.from, |x| x.square);
                self.player.block(from);
                self.wear_shield();
                return true;
            }
        }
        let mut damage = if area {
            between(&mut self.rng, m.damage.0, m.damage.1).max(POINT)
        } else if arrow {
            combat::monster_damage(&mut self.rng, m.damage)
        } else {
            between(&mut self.rng, m.damage.0, m.damage.1).max(POINT)
        };
        if m.owner == Owner::Trap && hero_powers.half_trap_damage {
            damage /= 2;
        }
        if resist > 0 {
            damage -= damage * resist / 100;
            self.hurt_player_quietly(damage);
        } else {
            self.hurt_player(damage);
        }
        true
    }
}

/// What the Jester's staff may do; Firebolt is twice as likely.
const JESTS: [Spell; 10] = [
    Spell::Firebolt,
    Spell::Firebolt,
    Spell::Fireball,
    Spell::FireWall,
    Spell::Guardian,
    Spell::ChainLightning,
    Spell::TownPortal,
    Spell::Teleport,
    Spell::Apocalypse,
    Spell::StoneCurse,
];

/// Where the balls of a Nova at `at` fly, all around.
fn nova_targets(at: GridPos) -> impl Iterator<Item = GridPos> {
    let quarter = [
        (4, 0),
        (4, 1),
        (4, 2),
        (4, 3),
        (4, 4),
        (3, 4),
        (2, 4),
        (1, 4),
        (0, 4),
    ];
    quarter
        .into_iter()
        .flat_map(|(x, y)| [(x, y), (-x, -y), (-x, y), (x, -y)])
        .map(move |(dx, dy)| (at.0 + dx, at.1 + dy))
}

/// A burst animation of `blast` on `square`.
pub(super) fn blast_at(blast: Blast, square: GridPos, owner: Owner) -> Missile {
    let mut missile = Missile::new(Kind::Blast(blast), owner, square, square, 0);
    missile.ticks_left = blast.ticks();
    missile
}

/// Which of 8 directions (south first, clockwise) points from `from` to
/// `to`: the picture groups of 8-direction missiles.
fn direction8(from: GridPos, to: GridPos) -> usize {
    Direction::toward(from, to).map_or(0, |d| d as usize)
}
