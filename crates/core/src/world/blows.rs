//! The hero's blows and shots, and what the powers of their things add to
//! them (see "Powers in a fight" in `docs/mechanics/combat.md`).

use super::{Area, World, magic};
use crate::character::{Class, POINT};
use crate::combat;
use crate::direction::Direction;
use crate::inventory::BodySlot;
use crate::item::{BoltArrows, rnd};
use crate::item_data::ItemKind;
use crate::level::GridPos;
use crate::missile::{ARROW_SPEED, Blast, Element, Kind, Missile, Owner};
use crate::monster::{DIABLO, Mode, Monster, MonsterId};
use crate::monster_data::Resistance;
use crate::path::{Terrain, step};

/// How often the fire or lightning of a weapon tries to take hold.
const ELEMENT_TRIES: u32 = 9;
/// A landed blow or a shot wears the weapon one time in so many.
const BLOWS_PER_WEAR: i32 = 30;
const SHOTS_PER_WEAR: i32 = 40;
/// How fast balls of fire fly from a bow.
const FIREBALL_SPEED: i32 = 16;
/// How fast charged bolts wander.
const SPARK_SPEED: i32 = 8;
/// What the life-draining things take each tick, in 64ths.
const DRAIN: i32 = 4;

impl World {
    /// The player's swing lands on `square`. Returns true if it killed a
    /// monster and that brought a level up.
    pub(super) fn player_strikes(&mut self, square: GridPos) -> bool {
        if self.break_object_at(square) {
            return false;
        }
        let powers = self.player.stats.gear.bonuses;
        let mut level_up = false;
        if self.enemy_on(square).is_some() {
            for (element, damage) in [
                (Element::Fire, powers.fire_damage),
                (Element::Lightning, powers.lightning_damage),
            ] {
                level_up |= self.weapon_burns(square, element, damage, ELEMENT_TRIES);
            }
        }
        let mut landed = false;
        if let Some((id, m)) = self.enemy_on(square) {
            let chance = combat::player_melee_chance(&self.player.stats, m.armor());
            landed |= self.blow_at(id, chance, 1, &mut level_up);
        }
        if self.sweeps() {
            let (at, ahead) = (self.player.square(), self.player.facing());
            for beside in [ahead.turned(false), ahead.turned(true)] {
                let Some((id, m)) = self.enemy_on(step(at, beside)) else {
                    continue;
                };
                // Not one that is just coming.
                if !matches!(m.mode, Mode::Walk { .. }) {
                    let chance = combat::sweep_chance(&self.player.stats, m.armor());
                    landed |= self.blow_at(id, chance, 4, &mut level_up);
                }
            }
        }
        if landed {
            self.wear_weapon(BLOWS_PER_WEAR);
        }
        level_up
    }

    /// The monster on `square` that can be struck (a quest monster that
    /// wants to talk can't).
    fn enemy_on(&self, square: GridPos) -> Option<(MonsterId, Monster)> {
        let id = self.map.monster_on(square)?;
        let m = self.monsters.get(id).copied()?;
        (m.is_alive() && m.talk.is_none()).then_some((id, m))
    }

    /// A Monk's staff also hits what stands beside the one it is meant for.
    fn sweeps(&self) -> bool {
        let hero = &self.player.stats;
        let hands = [BodySlot::LeftHand, BodySlot::RightHand];
        let is_staff = |slot| {
            let held = hero.inventory.body(slot);
            held.is_some_and(|item| item.kind() == ItemKind::Staff)
        };
        hero.class.class == Class::Monk && hands.into_iter().any(is_staff)
    }

    /// One blow at monster `id` that lands with `chance` and does one
    /// `part`th of the damage. Returns true if it landed.
    fn blow_at(&mut self, id: MonsterId, chance: i32, part: i32, level_up: &mut bool) -> bool {
        let Some(m) = self.monsters.get(id).copied() else {
            return false;
        };
        if combat::roll(&mut self.rng) >= chance && m.petrified == 0 {
            return false;
        }
        let powers = self.player.stats.gear.bonuses;
        if powers.hellfire.charged_bolts {
            self.sparks_fly(m.square);
        }
        let blow = combat::player_damage(&mut self.rng, &self.player.stats, m.data().class);
        let damage = blow.damage / part;
        if powers.hellfire.doubles
            && m.unique.is_none()
            && m.data().id != DIABLO
            && rnd(&mut self.rng, 10) == 0
        {
            self.double(&m);
        }
        if blow.to_the_hero > 0 {
            self.hurt_by_own_weapon(blow.to_the_hero);
        }
        self.steal_from(damage);
        *level_up |= self.hurt_monster(id, damage);
        if powers.knockback && m.petrified == 0 {
            self.knock_back(id);
        }
        true
    }

    /// Fire or lightning from a weapon or an arrow takes hold of what stands
    /// on `square`, if one of the `tries` works. Returns true if that brought
    /// a level up.
    fn weapon_burns(
        &mut self,
        square: GridPos,
        element: Element,
        (low, high): (i32, i32),
        tries: u32,
    ) -> bool {
        if high <= 0 {
            return false;
        }
        let blast = match element {
            Element::Lightning => Blast::Spark,
            _ => Blast::Small,
        };
        self.missiles
            .push(magic::blast_at(blast, square, Owner::Player));
        let Some((id, m)) = self.enemy_on(square) else {
            return false;
        };
        let resists = m.resists();
        let resistance = match element {
            Element::Lightning => resists.lightning,
            _ => resists.fire,
        };
        if resistance == Resistance::Immune {
            return false;
        }
        let chance = combat::player_spell_chance(&self.player.stats, m.level());
        let mut tries = 0..tries;
        if m.petrified == 0 && !tries.any(|_| combat::roll(&mut self.rng) < chance) {
            return false;
        }
        let mut damage = (low + rnd(&mut self.rng, high - low + 1)) * POINT;
        if resistance == Resistance::Resist {
            damage /= 4;
        }
        self.hurt_monster(id, damage)
    }

    /// A burning or crackling arrow of the hero's stops on `square`.
    pub(super) fn arrow_bursts(&mut self, kind: Kind, square: GridPos) {
        let powers = self.player.stats.gear.bonuses;
        let (element, damage) = match kind {
            Kind::LightningArrow => (Element::Lightning, powers.lightning_arrows),
            _ => (Element::Fire, powers.fire_arrows),
        };
        if self.weapon_burns(square, element, damage, 1) {
            self.level_up = true;
        }
    }

    /// Life and mana from the `damage` (64ths) of a blow.
    fn steal_from(&mut self, damage: i32) {
        let powers = self.player.stats.gear.bonuses;
        let mut life = damage * powers.steal_life / 100;
        if powers.random_steal_life {
            life += rnd(&mut self.rng, damage / 8);
        }
        let hero = &mut self.player.stats;
        hero.life = (hero.life + life).min(hero.max_life);
        if !powers.no_mana {
            hero.mana = (hero.mana + damage * powers.steal_mana / 100).min(hero.max_mana);
        }
    }

    /// Monster `id` goes back a square, if it can.
    pub(super) fn knock_back(&mut self, id: MonsterId) {
        let Some(m) = self.monsters.get_mut(id).filter(|m| m.is_alive()) else {
            return;
        };
        let before = m.squares();
        let from = match m.mode {
            Mode::Walk { from, .. } => from,
            _ => m.square,
        };
        let to = step(from, m.facing.opposite());
        if !self.map.walkable(to) || to == self.player.square() {
            return;
        }
        m.square = to;
        m.set_mode(Mode::Recoil);
        m.snap();
        let after = m.squares();
        self.map.move_monster(id, &before, &after);
    }

    /// Another monster like `m` stands beside it, if there is room.
    fn double(&mut self, m: &Monster) {
        let mut around = Direction::ALL.into_iter().map(|dir| step(m.square, dir));
        let free = |at: &GridPos| self.map.walkable(*at) && *at != self.player.square();
        if let Some(square) = around.find(free) {
            let mut other = Monster::spawn(m.kind, square, &mut self.rng);
            other.facing = m.facing;
            self.add(other);
        }
    }

    /// The hero is hurt by the weapon in their own hand.
    fn hurt_by_own_weapon(&mut self, damage: i32) {
        if self.safe > 0 {
            return;
        }
        let damage = self.through_mana_shield(damage);
        if damage > 0 && self.player.stats.take_damage(damage) {
            self.player.die();
            self.hear_hero("death");
            self.attack_target = None;
        }
    }

    /// Three charged bolts leave a weapon toward `target`.
    fn sparks_fly(&mut self, target: GridPos) {
        for _ in 0..3 {
            let damage = self.bolt_damage();
            let pattern = (rnd(&mut self.rng, 15) + 1) as u8;
            let kind = Kind::ChargedBolt {
                pattern,
                straight: 0,
            };
            let at = self.player.square();
            let mut spark = Missile::new(kind, Owner::Player, at, target, SPARK_SPEED);
            spark.heading = self.player.facing();
            spark.damage = (damage, damage);
            spark.frame_offset = rnd(&mut self.rng, 8) as u32;
            self.missiles.push(spark);
        }
    }

    /// What one of the bolts from the hero's weapon does, in 64ths.
    fn bolt_damage(&mut self) -> i32 {
        let (low, high) = self.player.stats.gear.bonuses.hellfire.bolt_damage;
        (low + rnd(&mut self.rng, high - low)) * POINT
    }

    /// The hero's bow shot leaves toward `target`.
    pub(super) fn player_shoots(&mut self, target: GridPos) {
        let at = self.player.square();
        let aim = if target == at {
            step(at, self.player.facing())
        } else {
            target
        };
        self.one_shot(at, aim);
        if self.player.stats.gear.bonuses.hellfire.more_arrows {
            // One more to each side.
            let (dx, dy) = ((aim.0 - at.0).signum(), (aim.1 - at.1).signum());
            self.one_shot(at, (aim.0 - dy, aim.1 + dx));
            self.one_shot(at, (aim.0 + dy, aim.1 - dx));
        }
        self.hear("bow", Some(at));
        self.wear_weapon(SHOTS_PER_WEAR);
    }

    /// One arrow, or what flies in its place.
    fn one_shot(&mut self, at: GridPos, aim: GridPos) {
        let hero = &self.player.stats;
        let powers = hero.gear.bonuses;
        match powers.hellfire.arrows {
            Some(BoltArrows::Fireballs) => {
                let damage = self.bolt_damage() / POINT;
                self.add_bolt(Kind::Fireball, at, aim, FIREBALL_SPEED, damage);
                return;
            }
            Some(BoltArrows::Lightning) => {
                let damage = self.bolt_damage();
                self.add_lightning(Owner::Player, at, aim, 0, false);
                if let Some(head) = self.missiles.last_mut() {
                    head.damage = (damage, damage);
                }
                return;
            }
            None => {}
        }
        let mut speed = ARROW_SPEED
            + match hero.class.class {
                Class::Rogue => (hero.level - 1) / 4,
                Class::Warrior => (hero.level - 1) / 8,
                Class::Sorcerer | Class::Monk => 0,
            };
        if hero.hellfire && powers.attack_speed > 0 {
            speed += 1 << (powers.attack_speed - 1).min(3);
        }
        if powers.random_arrow_speed {
            speed += rnd(&mut self.rng, 32) + 16 - ARROW_SPEED;
        }
        let kind = if powers.lightning_arrows.1 > 0 {
            Kind::LightningArrow
        } else if powers.fire_arrows.1 > 0 {
            Kind::FireArrow
        } else {
            Kind::Arrow
        };
        let arrow = Missile::new(kind, Owner::Player, at, aim, speed);
        self.missiles.push(arrow);
    }

    /// The weapon in hand has been used: a decaying one gets worse, and one
    /// time in `uses` it wears.
    fn wear_weapon(&mut self, uses: i32) {
        let hero = &mut self.player.stats;
        if hero.gear.bonuses.hellfire.decay {
            self.broke |= hero.inventory.decay();
            hero.update_gear();
        }
        if rnd(&mut self.rng, uses) == 0
            && let Some(slot) = self.player.stats.inventory.striking_item()
        {
            self.wear(slot);
        }
    }

    /// An attacker who landed a blow on a hero with thorns is hurt.
    pub(super) fn thorns(&mut self, attacker: GridPos) {
        if !self.player.stats.gear.bonuses.thorns {
            return;
        }
        let damage = (rnd(&mut self.rng, 3) + 1) * POINT;
        if let Some((id, _)) = self.enemy_on(attacker)
            && self.hurt_monster(id, damage)
        {
            self.level_up = true;
        }
    }

    /// What some things do to their owner all the time.
    pub(super) fn gear_weighs(&mut self) {
        let powers = self.player.stats.gear.bonuses;
        if self.player.is_down() {
            return;
        }
        if powers.drain_life && self.area != Area::Town && self.safe == 0 {
            self.drain_life(DRAIN);
        }
        if powers.no_mana {
            self.player.stats.mana = 0;
        }
    }

    fn drain_life(&mut self, damage: i32) {
        if self.player.stats.take_damage(damage) {
            self.player.die();
            self.hear_hero("death");
        }
    }
}
