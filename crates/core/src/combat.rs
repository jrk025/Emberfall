//! The fight formulas: chances to hit and block, damage rolls, and when a
//! hit knocks someone back. Plain functions, so each rule can be tested on
//! its own. See `docs/mechanics/combat.md`.

use crate::character::{Character, Class, POINT, WeaponClass};
use crate::monster_data::MonsterClass;
use crate::rng::Rng;

/// A roll from 0 to 99.
pub fn roll(rng: &mut Rng) -> i32 {
    rng.below(100) as i32
}

/// The lowest chance a monster's melee attack can have on dungeon level
/// `depth` (deeper levels are more dangerous).
pub fn min_melee_chance(depth: u8) -> i32 {
    match depth {
        16 => 30,
        15 => 25,
        14 => 20,
        _ => 15,
    }
}

/// The lowest chance a monster's arrow can have on dungeon level `depth`.
pub fn min_arrow_chance(depth: u8) -> i32 {
    match depth {
        16 => 30,
        15 => 25,
        14 => 20,
        _ => 10,
    }
}

/// The player's chance to hit a monster with `armor` in melee: their chance
/// to hit (armor piercing included) minus the armor, kept between 5 and
/// 95.
pub fn player_melee_chance(hero: &Character, armor: i32) -> i32 {
    let armor = armor_left(hero, armor);
    (hero.melee_to_hit() + hero.gear.bonuses.armor_piercing - armor).clamp(5, 95)
}

/// The same for the monsters beside the one a Monk's staff is meant for.
pub fn sweep_chance(hero: &Character, armor: i32) -> i32 {
    let harder = match hero.level {
        21.. => 30,
        level => (35 - level) * 2,
    };
    let chance = hero.melee_to_hit() + hero.gear.bonuses.armor_piercing - harder;
    (chance - armor_left(hero, armor)).clamp(5, 95)
}

/// What is left of a monster's `armor` against a weapon of Hellfire that
/// pierces it.
fn armor_left(hero: &Character, armor: i32) -> i32 {
    match hero.gear.bonuses.hellfire.pierces {
        0 => armor,
        1 => armor - armor / 4,
        more => armor >> (more - 1).clamp(0, 31),
    }
}

/// The player's arrow's chance to hit a monster with `armor` after
/// flying `flown` ticks, kept between 5 and 95.
pub fn player_arrow_chance(hero: &Character, armor: i32, flown: i32) -> i32 {
    let armor = armor_left(hero, armor);
    let chance = hero.ranged_to_hit() + hero.gear.bonuses.armor_piercing - armor;
    (chance - flown * flown / 2).clamp(5, 95)
}

/// The player's spell's chance to hit a monster of `monster_level`, kept
/// between 5 and 95.
pub fn player_spell_chance(hero: &Character, monster_level: i32) -> i32 {
    (hero.magic_to_hit() - 2 * monster_level).clamp(5, 95)
}

/// A monster's spell's chance to hit the player (`None` for the hero's own
/// fire wall).
pub fn spell_chance_on_player(monster_level: Option<i32>, hero: &Character, depth: u8) -> i32 {
    let chance = match monster_level {
        Some(level) => 40 + 2 * (level - hero.level),
        None => 40,
    };
    chance.max(min_arrow_chance(depth))
}

/// Damage (64ths) of the player's arrow on a monster of `class`: the bow's
/// roll with the items' damage bonuses, plus the character damage (all of
/// it for the Rogue, half for the others).
pub fn arrow_damage(rng: &mut Rng, hero: &Character, class: MonsterClass) -> i32 {
    let (min, max) = hero.gear.damage;
    let bonuses = &hero.gear.bonuses;
    let mut damage = min + rng.below((max - min + 1).max(1) as u32) as i32;
    damage += damage * bonuses.damage_percent / 100 + bonuses.damage_added;
    damage += if hero.class.class == Class::Rogue {
        hero.damage_bonus()
    } else {
        hero.damage_bonus() / 2
    };
    if class == MonsterClass::Demon && bonuses.demon_slayer {
        damage *= 3;
    }
    damage.max(0) * POINT
}

/// How much more armor `hero` has against monsters of `class`: some things
/// of Hellfire protect from the undead or from demons.
pub fn armor_against(hero: &Character, class: MonsterClass) -> i32 {
    let powers = &hero.gear.bonuses.hellfire;
    match class {
        MonsterClass::Undead if powers.against_undead => 20,
        MonsterClass::Demon if powers.against_demons => 40,
        _ => 0,
    }
}

/// A monster's chance to hit the player in melee.
pub fn monster_melee_chance(to_hit: i32, monster_level: i32, hero: &Character, depth: u8) -> i32 {
    let chance = to_hit + 2 * (monster_level - hero.level) + 30 - hero.armor();
    chance.max(min_melee_chance(depth))
}

/// A monster's arrow's chance to hit the player after flying `flown` ticks.
pub fn arrow_chance(
    to_hit: i32,
    monster_level: i32,
    hero: &Character,
    flown: i32,
    depth: u8,
) -> i32 {
    let chance = to_hit + 2 * (monster_level - hero.level) + 30 - 2 * flown - hero.armor();
    chance.max(min_arrow_chance(depth))
}

/// A trap's arrow's chance to hit the player: 100 − half the armor − 2
/// per square flown, at least the level's minimum.
pub fn trap_arrow_chance(hero: &Character, flown: i32, depth: u8) -> i32 {
    (100 - hero.armor() / 2 - 2 * flown).max(min_arrow_chance(depth))
}

/// The player's chance to block a monster's melee attack.
pub fn melee_block_chance(hero: &Character, monster_level: i32) -> i32 {
    if !hero.gear.can_block {
        return 0;
    }
    (hero.block_chance(true) - 2 * monster_level).clamp(0, 100)
}

/// The player's chance to block a monster's arrow.
pub fn arrow_block_chance(hero: &Character, monster_level: i32) -> i32 {
    if !hero.gear.can_block {
        return 0;
    }
    (hero.block_chance(false) - 2 * (monster_level - hero.level)).clamp(0, 100)
}

/// A monster's damage roll in 64ths: anywhere from `min` to `max` points
/// (fractions included), at least one point.
pub fn monster_damage(rng: &mut Rng, (min, max): (i32, i32)) -> i32 {
    let spread = ((max - min).max(0) * POINT + 1) as u32;
    (min * POINT + rng.below(spread) as i32).max(POINT)
}

/// The player's melee damage roll against a monster of `class`, in 64ths:
/// weapon roll, + the items' damage % of that roll, + the items' added
/// damage, + character damage; sometimes doubled (Warrior critical hit:
/// chance = character level in %); then the weapon-against-class
/// adjustment, and triple against demons with a demon slayer item. Some
/// weapons of Hellfire change it further.
pub fn player_damage(rng: &mut Rng, hero: &Character, class: MonsterClass) -> Blow {
    let (min, max) = hero.gear.damage;
    let bonuses = &hero.gear.bonuses;
    let mut damage = min + rng.below((max - min + 1).max(1) as u32) as i32;
    damage += damage * bonuses.damage_percent / 100;
    damage += bonuses.damage_added;
    let weapon = damage;
    damage += hero.damage_bonus();
    if hero.class.class == Class::Warrior && roll(rng) < hero.level {
        damage *= 2;
    }
    damage = adjust_for_class(damage, hero.gear.weapon, class);
    if class == MonsterClass::Demon && bonuses.demon_slayer {
        damage *= 3;
    }
    let powers = &bonuses.hellfire;
    if powers.devastation && roll(rng) < 5 {
        damage *= 3;
    }
    // Curses can push it below zero; a hit never heals.
    damage = damage.max(0) * POINT;
    if powers.random_damage {
        let percent = rng.below(201) as i32;
        let percent = percent + (percent - 100).max(0) * 4;
        damage = damage / 100 * percent;
    }
    let mut blow = Blow {
        damage,
        to_the_hero: 0,
    };
    if powers.peril {
        blow.damage *= 2;
        blow.to_the_hero = (weapon + bonuses.damage_taken).max(0) * POINT;
    }
    blow
}

/// What a blow of the hero does, in 64ths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Blow {
    /// To the monster.
    pub damage: i32,
    /// To the hero: weapons of peril hurt both.
    pub to_the_hero: i32,
}

/// The damage (64ths) the player takes from a monster's `damage`: the
/// items' "damage taken" changes it by whole points, at least 1 point is
/// left.
pub fn damage_to_player(hero: &Character, damage: i32) -> i32 {
    (damage + hero.gear.bonuses.damage_taken * POINT).max(POINT)
}

/// Swords cut animals better and undead worse; maces the other way round.
pub fn adjust_for_class(damage: i32, weapon: WeaponClass, class: MonsterClass) -> i32 {
    match (weapon, class) {
        (WeaponClass::Sword, MonsterClass::Undead) | (WeaponClass::Mace, MonsterClass::Animal) => {
            damage - damage / 2
        }
        (WeaponClass::Sword, MonsterClass::Animal) | (WeaponClass::Mace, MonsterClass::Undead) => {
            damage + damage / 2
        }
        _ => damage,
    }
}

/// Does `damage` (64ths) make the player flinch (hit animation)? Only hits
/// of at least their level in points do.
pub fn player_flinches(hero: &Character, damage: i32) -> bool {
    damage / POINT >= hero.level
}

/// Does `damage` (64ths) knock a level `monster_level` monster into its hit
/// animation? Only hits of at least its level + 3 points do.
pub fn monster_flinches(monster_level: i32, damage: i32) -> bool {
    damage / POINT >= monster_level + 3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chances_follow_the_formulas() {
        let w = Character::warrior(); // to-hit 81, armor 7, level 1
        assert_eq!(player_melee_chance(&w, 5), 76);
        assert_eq!(player_melee_chance(&w, 0), 81);
        assert_eq!(player_melee_chance(&w, 100), 5, "never below 5");
        // A zombie: to-hit 10, level 1.
        assert_eq!(monster_melee_chance(10, 1, &w, 1), 10 + 30 - 7);
        // Tiny chances (a weak monster against a strong hero) are raised
        // to the level's minimum.
        let mut strong = w.clone();
        strong.level = 20;
        assert_eq!(monster_melee_chance(0, 1, &strong, 1), 15);
        assert_eq!(monster_melee_chance(0, 1, &strong, 16), 30);
        // An archer with to-hit 20 and level 3, after 5 ticks of flight.
        assert_eq!(arrow_chance(20, 3, &w, 5, 2), 20 + 4 + 30 - 10 - 7);
        assert_eq!(arrow_chance(0, 1, &w, 20, 2), 10);
        // Blocking: 52 against melee, minus twice the monster level.
        assert_eq!(melee_block_chance(&w, 1), 50);
        assert_eq!(arrow_block_chance(&w, 3), 50 - 4);
    }

    #[test]
    fn damage_rolls_stay_in_range() {
        let mut rng = Rng::new(3);
        for _ in 0..500 {
            let d = monster_damage(&mut rng, (2, 5));
            assert!((2 * POINT..=5 * POINT).contains(&d));
            assert_eq!(monster_damage(&mut rng, (0, 0)), POINT, "at least 1");
        }
        let w = Character::warrior();
        let mut seen_max = 0;
        for _ in 0..2000 {
            // Animals take 1.5× from a sword: 2–6 → 3–9, doubled up to 18
            // on a critical hit (1% at level 1).
            let d = player_damage(&mut rng, &w, MonsterClass::Animal).damage / POINT;
            assert!((3..=18).contains(&d), "{d}");
            seen_max = seen_max.max(d);
            let d = player_damage(&mut rng, &w, MonsterClass::Undead).damage / POINT;
            assert!((1..=6).contains(&d), "{d}");
        }
        assert!(seen_max >= 9);
    }

    #[test]
    fn weapons_of_hellfire_hit_harder() {
        let mut rng = Rng::new(3);
        let mut hero = Character::starting(Class::Rogue);
        let mut most = |change: fn(&mut crate::item::HellfireBonuses)| {
            change(&mut hero.gear.bonuses.hellfire);
            let mut blows = (0..5000).map(|_| player_damage(&mut rng, &hero, MonsterClass::Demon));
            let hardest = blows.by_ref().max_by_key(|blow| blow.damage).unwrap();
            hero.gear.bonuses = Default::default();
            hardest
        };
        let plain = most(|_| ()).damage;
        assert_eq!(most(|b| b.devastation = true).damage, 3 * plain);
        assert!(most(|b| b.random_damage = true).damage > 4 * plain);
        let peril = most(|b| b.peril = true);
        assert_eq!(peril.damage, 2 * plain);
        assert!(peril.to_the_hero > 0);

        let before = player_melee_chance(&hero, 40);
        hero.gear.bonuses.hellfire.pierces = 1;
        assert_eq!(player_melee_chance(&hero, 40), before + 10);
        hero.gear.bonuses.hellfire.pierces = 2;
        assert_eq!(player_melee_chance(&hero, 40), before + 20);
    }

    #[test]
    fn only_hard_hits_make_anyone_flinch() {
        let w = Character::warrior();
        assert!(player_flinches(&w, POINT));
        assert!(!player_flinches(&w, POINT - 1));
        assert!(!monster_flinches(1, 3 * POINT));
        assert!(monster_flinches(1, 4 * POINT));
    }
}
