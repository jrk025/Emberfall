//! A hero's belongings, which two computers change (see "What heroes have"
//! in `docs/mechanics/multiplayer.md`): the guest's own, where the player
//! moves items, drinks and shops, and the host's, where the hero gets hurt,
//! finds things and gains experience.

use std::collections::VecDeque;

use d1_core::character::{Character, Kills, POINT};
use d1_core::item::Item;
use serde::{Deserialize, Serialize};

/// A hero with everything they have, the item in the hand included.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Belongings {
    /// The hero.
    pub hero: Character,
    /// The item on the mouse cursor.
    pub held: Option<Item>,
}

impl Belongings {
    /// Works out what isn't sent.
    pub(crate) fn complete(mut self) -> Belongings {
        self.hero.complete();
        self
    }
}

/// What changes all the time in a fight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Vitals {
    pub life: i32,
    pub mana: i32,
    pub exp: u32,
}

impl Vitals {
    pub fn of(hero: &Character) -> Vitals {
        let &Character {
            life, mana, exp, ..
        } = hero;
        Vitals { life, mana, exp }
    }

    pub fn give(self, hero: &mut Character) {
        (hero.life, hero.mana, hero.exp) = (self.life, self.mana, self.exp);
    }
}

/// `hero` with the clocks of `other`. They run on both computers by
/// themselves, so it is no change when they differ.
pub(crate) fn at_the_time_of(hero: &Character, other: &Character) -> Character {
    let mut hero = hero.clone();
    hero.record.played_ticks = other.record.played_ticks;
    hero.rested_ticks = other.rested_ticks;
    hero
}

/// `hero` apart from what changes in a fight or with time. Two who are the same here look
/// the same to others.
pub(crate) fn calm(hero: &Character) -> Character {
    let mut hero = hero.clone();
    let none = Vitals {
        life: 0,
        mana: 0,
        exp: 0,
    };
    none.give(&mut hero);
    hero.kills = Kills::default();
    hero.record.slain = 0;
    hero.record.bosses_slain = 0;
    hero.record.played_ticks = 0;
    hero.rested_ticks = 0;
    hero
}

/// How many versions the host keeps, so a late answer from a guest can still
/// be matched.
const REMEMBERED: usize = 64;

/// What a guest has, as they know it.
pub(crate) struct Known {
    /// What was sent, the last change at the end. The first is what the
    /// guest last worked with, with everything they have done since then.
    versions: VecDeque<Version>,
}

struct Version {
    /// The number of the change.
    number: u32,
    /// What the guest has once it has reached them.
    all: Belongings,
    /// Only the vitals were sent: the rest is as the guest had it.
    only_vitals: bool,
}

impl Known {
    pub fn new(now: Belongings) -> Known {
        Known {
            versions: VecDeque::from([Version {
                number: 0,
                all: now,
                only_vitals: false,
            }]),
        }
    }

    /// What the guest has (or will have, once it has reached them).
    pub fn last(&self) -> &Belongings {
        &self.versions.back().expect("there is always one").all
    }

    /// The guest is told that they have `now`, or only the vitals of it: the
    /// number of this change.
    pub fn sent(&mut self, now: Belongings, only_vitals: bool) -> u32 {
        let number = self.versions.back().map_or(0, |last| last.number + 1);
        self.versions.push_back(Version {
            number,
            all: now,
            only_vitals,
        });
        if self.versions.len() > REMEMBERED {
            self.versions.pop_front();
        }
        number
    }

    /// The guest, who knew of change `after`, now has `theirs`, while they
    /// have `now` here. What becomes of both, if it fits together.
    pub fn theirs(
        &mut self,
        theirs: Belongings,
        after: u32,
        now: &Belongings,
    ) -> Option<Belongings> {
        let at = self.versions.iter().position(|v| v.number == after)?;
        self.versions.drain(..at);
        // They keep their things when only new vitals reach them.
        let on_their_way = self.versions.iter_mut().skip(1);
        for version in on_their_way.take_while(|v| v.only_vitals) {
            let vitals = Vitals::of(&version.all.hero);
            version.all = theirs.clone();
            vitals.give(&mut version.all.hero);
        }
        let base = std::mem::replace(&mut self.versions[0].all, theirs.clone());
        both(now, &base, theirs)
    }
}

/// Merges two changes of `base`: `now` on the host and `theirs` on the guest.
/// If the items changed on the host, the guest's item changes are dropped,
/// but a potion the guest drank still counts.
fn both(now: &Belongings, base: &Belongings, theirs: Belongings) -> Option<Belongings> {
    let same_things = now.held == base.held && calm(&now.hero) == calm(&base.hero);
    if !same_things || now.hero.life < POINT {
        return None;
    }
    let (here, before) = (&now.hero, &base.hero);
    let mut result = theirs;
    let hero = &mut result.hero;
    hero.life = (here.life + hero.life - before.life).clamp(POINT, hero.max_life.max(POINT));
    hero.mana = (here.mana + hero.mana - before.mana).clamp(0, hero.max_mana.max(0));
    hero.exp = here.exp;
    hero.kills = here.kills.clone();
    hero.record.slain = here.record.slain;
    hero.record.bosses_slain = here.record.bosses_slain;
    hero.record.played_ticks = here.record.played_ticks;
    if hero.rest_again_at == before.rest_again_at {
        // (Else they have just slept at Ogden's.)
        hero.rested_ticks = here.rested_ticks;
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use d1_core::character::Class;

    fn hero() -> Belongings {
        Belongings {
            hero: Character::starting(Class::Warrior),
            held: None,
        }
    }

    #[test]
    fn a_potion_helps_in_the_middle_of_a_fight() {
        let start = hero();
        let mut known = Known::new(start.clone());
        // Hurt twice; only the first one has reached the guest…
        let mut now = start.clone();
        now.hero.life -= 20 * POINT;
        assert_eq!(known.sent(now.clone(), true), 1);
        let mut there = now.clone();
        now.hero.life -= 5 * POINT;
        now.hero.exp += 30;
        assert_eq!(known.sent(now.clone(), true), 2);
        // …who drinks now.
        there.hero.inventory.take_from_belt(0).unwrap();
        there.hero.life += 10 * POINT;
        let after = known.theirs(there.clone(), 1, &now).unwrap();
        assert_eq!(after.hero.life, start.hero.life - 15 * POINT);
        assert_eq!(after.hero.exp, 30);
        assert!(after.hero.inventory.belt(0).is_none());
        // And another one, still without knowing of the second blow: only
        // the new one counts.
        there.hero.inventory.take_from_belt(1).unwrap();
        there.hero.life += 3 * POINT;
        let after = known.theirs(there.clone(), 1, &after).unwrap();
        assert_eq!(after.hero.life, start.hero.life - 12 * POINT);
        // Now they know of it, and put something away.
        Vitals::of(&now.hero).give(&mut there.hero);
        assert!(known.last() == &there, "as far as was sent");
        there.hero.inventory.add_gold(10);
        let last = known.theirs(there, 2, &after).unwrap();
        assert_eq!(last.hero.life, after.hero.life);
        assert_eq!(last.hero.inventory.gold(), 110);
    }

    #[test]
    fn nothing_is_there_twice() {
        let start = hero();
        let mut known = Known::new(start.clone());
        // The host puts a potion into the pack while the guest takes one
        // into the hand.
        let mut now = start.clone();
        now.hero.inventory.add_gold(50);
        let mut there = start.clone();
        there.held = there.hero.inventory.take_from_belt(0);
        assert_eq!(known.theirs(there.clone(), 0, &now), None);
        assert_eq!(known.last(), &there, "to be told better");
        // Something from long ago doesn't count either.
        for _ in 0..REMEMBERED {
            known.sent(now.clone(), false);
        }
        assert_eq!(known.theirs(there.clone(), 0, &now), None);
        // A dead hero can't drink.
        now.hero.life = 0;
        let change = known.sent(now.clone(), false);
        let mut there = now.clone();
        there.hero.life = 20 * POINT;
        assert_eq!(known.theirs(there, change, &now), None);
    }
}
