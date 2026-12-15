//! Sending only the changes of a list both sides already have (see "What
//! is sent" in `docs/mechanics/multiplayer.md`).
//!
//! Things that happen on their own (an arrow flying on, a monster finishing
//! its step) need not be sent. Both sides run a tick ([`Drift::drift`]),
//! and only the differences are sent ([`changes`]).

use serde::{Deserialize, Serialize};

use crate::floor::FloorItem;
use crate::missile::{Kind, Missile};
use crate::monster::{Corpse, Monster, MonsterId};
use crate::object::Object;

/// Something that goes on by itself.
pub(super) trait Drift: Clone {
    /// Runs one tick in which nothing unexpected happens.
    fn drift(&mut self);
    /// Nobody can see a difference.
    fn looks_like(&self, other: &Self) -> bool;
}

/// A part of the new list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Piece<T> {
    /// The old list from here on, so many.
    Keep(u32, u32),
    /// Something that isn't in the old list like this.
    New(T),
}

/// How to make `new` out of `old`, or `None` if they look the same.
pub(super) fn changes<T: Drift>(old: &[T], new: &[T]) -> Option<Vec<Piece<T>>> {
    if old.len() == new.len() && old.iter().zip(new).all(|(a, b)| a.looks_like(b)) {
        return None;
    }
    let mut pieces = Vec::new();
    // Where the next one would be if nothing had changed.
    let mut next = 0;
    for (i, thing) in new.iter().enumerate() {
        let is_at = |&at: &usize| old.get(at).is_some_and(|o| o.looks_like(thing));
        // Mostly it is where it was, or the last one has taken the place of
        // one that is gone.
        let near = [next, i, old.len().saturating_sub(1)];
        let found = near.into_iter().find(is_at);
        match found.or_else(|| (next..old.len()).find(is_at)) {
            Some(at) => {
                match pieces.last_mut() {
                    Some(Piece::Keep(from, count)) if (*from + *count) as usize == at => {
                        *count += 1;
                    }
                    _ => pieces.push(Piece::Keep(at as u32, 1)),
                }
                next = at + 1;
            }
            None => {
                pieces.push(Piece::New(thing.clone()));
                next += 1;
            }
        }
    }
    Some(pieces)
}

/// Makes the new list out of `old`.
pub(super) fn change<T: Drift>(old: &mut Vec<T>, pieces: Vec<Piece<T>>) {
    let mut new = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Keep(from, count) => {
                let kept = old.iter().skip(from as usize).take(count as usize);
                new.extend(kept.cloned());
            }
            Piece::New(thing) => new.push(thing),
        }
    }
    *old = new;
}

impl Drift for (MonsterId, Monster) {
    fn drift(&mut self) {
        self.1.drift();
    }

    fn looks_like(&self, other: &Self) -> bool {
        self.0 == other.0 && self.1.looks_like(&other.1)
    }
}

impl Drift for Corpse {
    fn drift(&mut self) {}

    fn looks_like(&self, other: &Self) -> bool {
        self == other
    }
}

impl Drift for FloorItem {
    fn drift(&mut self) {
        self.ticks = self.ticks.saturating_add(1);
    }

    fn looks_like(&self, other: &Self) -> bool {
        self == other
    }
}

impl Drift for Object {
    fn drift(&mut self) {
        self.tick();
    }

    fn looks_like(&self, other: &Self) -> bool {
        self == other
    }
}

impl Drift for Missile {
    fn drift(&mut self) {
        self.age += 1;
        if self.ticks_left != u32::MAX {
            self.ticks_left = self.ticks_left.saturating_sub(1);
        }
        if let Kind::ChargedBolt { straight, .. } = &mut self.kind {
            *straight = straight.saturating_sub(1);
        }
        self.fly();
    }

    fn looks_like(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.square == other.square
            && self.group == other.group
            && (self.age, self.ticks_left) == (other.age, other.ticks_left)
            && self.frame_offset == other.frame_offset
            && self.interpolated_position(1.0) == other.interpolated_position(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq)]
    struct Thing(i32);

    impl Drift for Thing {
        fn drift(&mut self) {}

        fn looks_like(&self, other: &Self) -> bool {
            self == other
        }
    }

    fn things(all: &[i32]) -> Vec<Thing> {
        all.iter().copied().map(Thing).collect()
    }

    #[test]
    fn lists_are_made_of_their_changes() {
        let lists: [&[i32]; 8] = [
            &[],
            &[1, 2, 3, 4, 5],
            &[1, 2, 5, 4],
            &[1, 2, 5, 4, 9],
            &[7, 2, 5, 4, 9],
            &[2, 5, 4, 9],
            &[9, 9, 9],
            &[3],
        ];
        for old in lists {
            for new in lists {
                let mut list = things(old);
                match changes(&list, &things(new)) {
                    Some(pieces) => change(&mut list, pieces),
                    None => assert_eq!(old, new),
                }
                assert_eq!(list, things(new), "from {old:?}");
            }
        }
        // One has gone and the last one took its place: nothing is new.
        let pieces = changes(&things(&[1, 2, 3, 4, 5]), &things(&[1, 2, 5, 4])).unwrap();
        assert!(pieces.iter().all(|p| matches!(p, Piece::Keep(..))));
        // Nonsense does no harm.
        let mut list = things(&[1, 2]);
        change(&mut list, vec![Piece::Keep(1, u32::MAX), Piece::Keep(9, 9)]);
        assert_eq!(list, things(&[2]));
    }
}
