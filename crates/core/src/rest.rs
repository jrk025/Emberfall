//! Resting at Ogden's (our own): a night in the tavern gives a tenth more
//! experience for a while of fighting in the dungeon. It costs gold and
//! can't be done again soon. See `docs/mechanics/rest.md`.

use crate::character::Character;

/// How long the boost lasts: 10 minutes of the dungeon, in ticks.
pub const BOOST_TICKS: u32 = 10 * 60 * 20;
/// How long until the hero may rest again: 30 minutes of play, in ticks.
pub const AGAIN_TICKS: u64 = 30 * 60 * 20;

/// What a night costs `hero`: 100 gold for every level.
pub fn price(hero: &Character) -> i32 {
    100 * hero.level
}

/// Minutes of play until `hero` may rest again (0: now).
pub fn minutes_to_wait(hero: &Character) -> u64 {
    let left = hero.rest_again_at.saturating_sub(hero.record.played_ticks);
    left.div_ceil(60 * 20)
}

/// Why `hero` can't rest now, if they can't.
pub fn refused(hero: &Character) -> Option<&'static str> {
    if minutes_to_wait(hero) > 0 {
        Some("YOU ARE NOT TIRED YET")
    } else if hero.inventory.gold() < price(hero) {
        Some("THAT IS MORE GOLD THAN YOU HAVE")
    } else {
        None
    }
}

/// `hero` rests: pays and gets the boost. Returns false (and nothing
/// changes) if they can't.
pub fn rest(hero: &mut Character) -> bool {
    if refused(hero).is_some() || !hero.inventory.take_gold(price(hero)) {
        return false;
    }
    hero.rested_ticks = BOOST_TICKS;
    hero.rest_again_at = hero.record.played_ticks + AGAIN_TICKS;
    hero.record.rests += 1;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_night_costs_gold_and_comes_once_in_a_while() {
        let mut hero = Character::warrior();
        let start = hero.inventory.gold();
        hero.inventory.take_gold(start);
        assert!(!rest(&mut hero), "no gold");
        hero.inventory.add_gold(1000);
        assert!(rest(&mut hero));
        assert_eq!(hero.inventory.gold(), 1000 - price(&hero));
        assert_eq!(hero.rested_ticks, BOOST_TICKS);
        assert_eq!(minutes_to_wait(&hero), 30);
        assert!(!rest(&mut hero), "not tired yet");
        hero.record.played_ticks += AGAIN_TICKS;
        assert!(rest(&mut hero));
    }

    #[test]
    fn rested_heroes_gain_a_tenth_more() {
        let mut hero = Character::warrior();
        hero.gain_exp(1, 100);
        let plain = hero.exp;
        let mut rested = Character::warrior();
        rested.rested_ticks = 1;
        rested.gain_exp(1, 100);
        assert_eq!(rested.exp, plain + plain / 10);
    }
}
