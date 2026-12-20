//! Storage for game objects addressed by generational IDs
//! (design decision D8 in ENGINE.md).
//!
//! An [`Id`] is a slot number plus a *generation* counter. Removing an object
//! bumps its slot's generation, so old IDs stop matching and `get` returns
//! `None` instead of the new object in that slot (for example a missile must not
//! follow a new monster that took its dead target's slot).

use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

/// The ID of an object of type `T` stored in an [`Arena<T>`].
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(bound = "")]
pub struct Id<T> {
    index: u32,
    generation: u32,
    // `fn() -> T` makes `Id<T>` Copy/Send/Sync no matter what `T` is.
    #[serde(skip)]
    _type: PhantomData<fn() -> T>,
}

// Implemented by hand: `#[derive]` would wrongly require `T: Copy` and more.
impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Id<T> {}
impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index && self.generation == other.generation
    }
}
impl<T> Eq for Id<T> {}
impl<T> Hash for Id<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.index.hash(state);
        self.generation.hash(state);
    }
}
impl<T> fmt::Debug for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({}v{})", self.index, self.generation)
    }
}

/// One storage slot: either holds a value or is free for reuse.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
enum Slot<T> {
    Occupied { generation: u32, value: T },
    Free { generation: u32 },
}

/// A collection of `T`s, each addressed by an [`Id<T>`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Arena<T> {
    slots: Vec<Slot<T>>,
    /// Indices of free slots, reused before the vector grows.
    free: Vec<u32>,
    len: usize,
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Arena<T> {
    /// An empty arena.
    pub fn new() -> Arena<T> {
        Arena {
            slots: Vec::new(),
            free: Vec::new(),
            len: 0,
        }
    }

    /// An arena with exactly these objects under these IDs, as another
    /// computer has it. (IDs no game could have are left out.)
    pub fn with(all: impl IntoIterator<Item = (Id<T>, T)>) -> Arena<T> {
        const MOST: u32 = 1 << 16;
        let mut arena = Arena::new();
        for (id, value) in all {
            let index = id.index as usize;
            if id.index >= MOST {
                continue;
            }
            while arena.slots.len() <= index {
                arena.slots.push(Slot::Free { generation: 0 });
            }
            let generation = id.generation;
            arena.slots[index] = Slot::Occupied { generation, value };
        }
        let is_free = |slot: &Slot<T>| matches!(slot, Slot::Free { .. });
        let free = (0..).zip(&arena.slots).filter(|(_, slot)| is_free(slot));
        arena.free = free.map(|(index, _)| index).collect();
        arena.len = arena.slots.len() - arena.free.len();
        arena
    }

    /// Number of stored objects.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns true if the arena holds no objects.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Stores `value` and returns its new ID.
    pub fn insert(&mut self, value: T) -> Id<T> {
        self.len += 1;
        if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index as usize];
            let generation = match slot {
                Slot::Free { generation } => *generation,
                Slot::Occupied { .. } => unreachable!("free list points at an occupied slot"),
            };
            *slot = Slot::Occupied { generation, value };
            return Id {
                index,
                generation,
                _type: PhantomData,
            };
        }
        let index = self.slots.len() as u32;
        self.slots.push(Slot::Occupied {
            generation: 0,
            value,
        });
        Id {
            index,
            generation: 0,
            _type: PhantomData,
        }
    }

    /// Removes and returns the object, or `None` if the ID is stale.
    pub fn remove(&mut self, id: Id<T>) -> Option<T> {
        let slot = self.slots.get_mut(id.index as usize)?;
        match slot {
            Slot::Occupied { generation, .. } if *generation == id.generation => {
                let next = Slot::Free {
                    generation: id.generation.wrapping_add(1),
                };
                let Slot::Occupied { value, .. } = std::mem::replace(slot, next) else {
                    unreachable!()
                };
                self.free.push(id.index);
                self.len -= 1;
                Some(value)
            }
            _ => None,
        }
    }

    /// The object with this ID, or `None` if it was removed.
    pub fn get(&self, id: Id<T>) -> Option<&T> {
        match self.slots.get(id.index as usize)? {
            Slot::Occupied { generation, value } if *generation == id.generation => Some(value),
            _ => None,
        }
    }

    /// Mutable access to the object with this ID.
    pub fn get_mut(&mut self, id: Id<T>) -> Option<&mut T> {
        match self.slots.get_mut(id.index as usize)? {
            Slot::Occupied { generation, value } if *generation == id.generation => Some(value),
            _ => None,
        }
    }

    /// All objects with their IDs.
    pub fn iter(&self) -> impl Iterator<Item = (Id<T>, &T)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| match slot {
                Slot::Occupied { generation, value } => Some((
                    Id {
                        index: index as u32,
                        generation: *generation,
                        _type: PhantomData,
                    },
                    value,
                )),
                Slot::Free { .. } => None,
            })
    }

    /// All objects.
    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.iter().map(|(_, value)| value)
    }

    /// All objects, mutable.
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.slots.iter_mut().filter_map(|slot| match slot {
            Slot::Occupied { value, .. } => Some(value),
            Slot::Free { .. } => None,
        })
    }

    /// Removes every object. Existing IDs become stale.
    pub fn clear(&mut self) {
        let ids: Vec<Id<T>> = self.iter().map(|(id, _)| id).collect();
        for id in ids {
            self.remove(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_get_remove() {
        let mut arena = Arena::new();
        let a = arena.insert("zombie");
        let b = arena.insert("skeleton");
        assert_eq!(arena.len(), 2);
        assert_eq!(arena.get(a), Some(&"zombie"));
        assert_eq!(arena.remove(a), Some("zombie"));
        assert_eq!(arena.get(a), None);
        assert_eq!(arena.remove(a), None, "removing twice does nothing");
        assert_eq!(arena.get(b), Some(&"skeleton"));
        assert_eq!(arena.len(), 1);
    }

    #[test]
    fn stale_ids_do_not_see_the_slot_reuser() {
        let mut arena = Arena::new();
        let old = arena.insert(1);
        arena.remove(old);
        let new = arena.insert(2);
        assert_ne!(old, new);
        assert_eq!(arena.get(old), None);
        assert_eq!(arena.get(new), Some(&2));
        assert_eq!(arena.slots.len(), 1, "the slot was reused");
    }

    #[test]
    fn iterate_and_mutate() {
        let mut arena = Arena::new();
        for i in 0..5 {
            arena.insert(i);
        }
        let ids: Vec<_> = arena.iter().map(|(id, _)| id).collect();
        arena.remove(ids[2]);
        for value in arena.values_mut() {
            *value *= 10;
        }
        let values: Vec<i32> = arena.iter().map(|(_, v)| *v).collect();
        assert_eq!(values, vec![0, 10, 30, 40]);
        arena.clear();
        assert!(arena.is_empty());
        assert_eq!(arena.get(ids[0]), None);
    }
}
