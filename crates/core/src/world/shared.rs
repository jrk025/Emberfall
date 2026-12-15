//! A world shown on several computers (see "How the computers talk" in
//! `docs/mechanics/multiplayer.md`).
//!
//! Only the host's world runs [`World::tick`]. A player's action is an
//! [`Order`], carried out the same way whichever computer sent it. After
//! each tick the host takes a [`Snapshot`], and the guests' worlds follow
//! it ([`World::follow`]).

use serde::{Deserialize, Serialize};

use super::changes::{Drift, Piece, change, changes};
use super::{Area, Ending, HeroId, World};
use crate::arena::Arena;
use crate::character::Character;
use crate::dungeon::TileGrid;
use crate::floor::FloorItem;
use crate::level::{GridPos, Level};
use crate::missile::Missile;
use crate::monster::{Corpse, Monster, MonsterId};
use crate::monster_ai::grid_index;
use crate::object::Object;
use crate::player::Moves;
use crate::sound::Heard;
use crate::spell::{Source, Spell};

/// Something a player tells their hero to do.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Order {
    /// See [`World::walk_to`].
    WalkTo(GridPos),
    /// See [`World::steer`].
    Steer(f32, f32),
    /// See [`World::halt`].
    Halt,
    /// See [`World::attack`].
    Attack(MonsterId),
    /// See [`World::attack_toward`].
    AttackToward(GridPos),
    /// See [`World::talk_to`].
    TalkTo(usize),
    /// See [`World::operate`].
    Operate(usize),
    /// Pick up the item on this square (see [`World::pick_up`]).
    PickUp(GridPos),
    /// See [`World::cast`].
    Cast(Spell, Source, GridPos),
}

impl Order {
    /// Orders may come from anywhere: those for squares that don't exist are
    /// not carried out.
    fn is_possible(&self) -> bool {
        match *self {
            Order::WalkTo(square)
            | Order::AttackToward(square)
            | Order::PickUp(square)
            | Order::Cast(_, _, square) => grid_index(square).is_some(),
            Order::Steer(right, up) => right.is_finite() && up.is_finite(),
            Order::Halt | Order::Attack(_) | Order::TalkTo(_) | Order::Operate(_) => true,
        }
    }
}

/// What a tick has brought, as far as others can't know it by themselves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Everybody here.
    pub heroes: Vec<(HeroId, Moves)>,
    /// Diablo's death plays out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ending: Option<Ending>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    monsters: Option<Vec<Piece<(MonsterId, Monster)>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    corpses: Option<Vec<Piece<Corpse>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    missiles: Option<Vec<Piece<Missile>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    items: Option<Vec<Piece<FloorItem>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    objects: Option<Vec<Piece<Object>>>,
    /// Doors and walls that have opened (see [`Level::changes_since`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pillars: Vec<(GridPos, u16, u8)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tiles: Vec<(GridPos, u8)>,
}

/// An area as the others see it, kept by the host to know what they have to
/// be told.
#[derive(Debug, Clone)]
pub struct Scene {
    monsters: Vec<(MonsterId, Monster)>,
    corpses: Vec<Corpse>,
    missiles: Vec<Missile>,
    items: Vec<FloorItem>,
    objects: Vec<Object>,
    level: Level,
    tiles: Option<TileGrid>,
}

impl Scene {
    /// How `world` looks now.
    pub fn of(world: &World) -> Scene {
        Scene {
            monsters: world.monsters.iter().map(|(id, m)| (id, *m)).collect(),
            corpses: world.corpses.clone(),
            missiles: world.visible_missiles(),
            items: world.items.clone(),
            objects: world.objects.clone(),
            level: world.map.level.clone(),
            tiles: world.dungeon.as_ref().map(|d| d.tiles.clone()),
        }
    }
}

/// Runs one tick for everything in `list`. What then differs from `now` is noted in
/// it, and returned.
fn catch_up<T: Drift>(list: &mut Vec<T>, now: &[T]) -> Option<Vec<Piece<T>>> {
    list.iter_mut().for_each(T::drift);
    let pieces = changes(list, now)?;
    change(list, pieces.clone());
    Some(pieces)
}

/// Runs one tick for everything in `list`, with these changes. Returns whether
/// there were any.
fn go_on<T: Drift>(list: &mut Vec<T>, pieces: Option<Vec<Piece<T>>>) -> bool {
    list.iter_mut().for_each(T::drift);
    let changed = pieces.is_some();
    if let Some(pieces) = pieces {
        change(list, pieces);
    }
    changed
}

impl World {
    /// The acting hero does what their player wants.
    pub fn obey(&mut self, order: Order) {
        if !order.is_possible() {
            return;
        }
        match order {
            Order::WalkTo(square) => self.walk_to(square),
            Order::Steer(right, up) => self.steer(right, up),
            Order::Halt => self.halt(),
            Order::Attack(id) => self.attack(id),
            Order::AttackToward(square) => self.attack_toward(square),
            Order::TalkTo(index) => self.talk_to(index),
            Order::Operate(index) => self.operate(index),
            Order::PickUp(square) => {
                if let Some(index) = self.item_on(square) {
                    self.pick_up(index);
                }
            }
            Order::Cast(spell, source, target) => {
                // Their own computer has told the player why, if it can't be.
                let _ = self.cast(spell, source, target);
            }
        }
    }

    /// The missiles that can be seen.
    fn visible_missiles(&self) -> Vec<Missile> {
        let seen = self.missiles.iter().filter(|m| !m.kind.invisible());
        seen.copied().collect()
    }

    /// What has to be told to those who have seen `scene` before this tick.
    pub fn snapshot(&mut self, scene: &mut Scene) -> Snapshot {
        let ids: Vec<HeroId> = self.heroes().map(|(id, _)| id).collect();
        let moves = ids.into_iter().filter_map(|id| {
            let moves = self.as_hero(id, |world| Moves {
                busy: world.has_orders(),
                infravision: world.infravision,
                searching: world.searching,
                ..world.player.moves()
            })?;
            Some((id, moves))
        });
        let heroes = moves.collect();
        let monsters: Vec<_> = self.monsters.iter().map(|(id, m)| (id, *m)).collect();
        let pillars = self.map.level.changes_since(&scene.level);
        scene.level.change(&pillars);
        let tiles = match (&self.dungeon, &mut scene.tiles) {
            (Some(dungeon), Some(before)) => {
                let tiles = dungeon.tiles.changes_since(before);
                for &((x, y), tile) in &tiles {
                    before.set(x, y, tile);
                }
                tiles
            }
            _ => Vec::new(),
        };
        Snapshot {
            heroes,
            ending: self.ending,
            monsters: catch_up(&mut scene.monsters, &monsters),
            corpses: catch_up(&mut scene.corpses, &self.corpses),
            missiles: catch_up(&mut scene.missiles, &self.visible_missiles()),
            items: catch_up(&mut scene.items, &self.items),
            objects: catch_up(&mut scene.objects, &self.objects),
            pillars,
            tiles,
        }
    }

    /// From now on this world follows its host's: what can't be seen isn't
    /// kept.
    pub fn only_watch(&mut self) {
        self.missiles = self.visible_missiles();
    }

    /// The next tick of a world whose host is elsewhere: everybody does what
    /// `now` says. `who` knows the heroes who are new here.
    pub fn follow(&mut self, now: Snapshot, who: impl Fn(HeroId) -> Option<Character>) {
        self.ticks += 1;
        for t in &mut self.towners {
            t.tick();
        }
        let monsters = self.monsters.iter().map(|(id, m)| (id, *m));
        let mut monsters: Vec<_> = monsters.collect();
        go_on(&mut monsters, now.monsters);
        self.monsters = Arena::with(monsters);
        self.refresh_monster_squares();
        go_on(&mut self.corpses, now.corpses);
        go_on(&mut self.missiles, now.missiles);
        go_on(&mut self.items, now.items);
        if go_on(&mut self.objects, now.objects) {
            self.refresh_object_squares();
        }
        self.ending = now.ending;
        self.show_changes(&now.pillars, &now.tiles);
        self.show_ways();
        let gone: Vec<HeroId> = self
            .heroes()
            .map(|(id, _)| id)
            .filter(|id| now.heroes.iter().all(|(other, _)| other != id))
            .collect();
        for id in gone {
            self.leave(id);
        }
        for (id, moves) in now.heroes {
            if self.hero(id).is_none()
                && let Some(hero) = who(id)
            {
                self.join(id, hero, moves.square);
            }
            self.as_hero(id, |world| {
                world.player.follow(&moves);
                world.busy_elsewhere = moves.busy;
                world.infravision = moves.infravision;
                world.searching = moves.searching;
                world.look_around();
            });
        }
    }

    /// Doors and walls have opened somewhere.
    fn show_changes(&mut self, pillars: &[(GridPos, u16, u8)], tiles: &[(GridPos, u8)]) {
        if pillars.is_empty() && tiles.is_empty() {
            return;
        }
        self.map.level.change(pillars);
        if let Some(dungeon) = &mut self.dungeon {
            for &((x, y), tile) in tiles {
                dungeon.tiles.set(x, y, tile);
            }
            let (all, looks) = (dungeon.tiles.clone(), self.map_looks.clone());
            if matches!(self.area, Area::Dungeon(_)) {
                // The gate to Diablo makes new stairs.
                self.stairs = dungeon.triggers(&self.map.level);
            }
            for automap in self.automaps() {
                for &(at, _) in tiles {
                    automap.retile(&all, &looks, at, at);
                }
            }
        }
        self.see_anew();
    }

    /// The host's next tick is late: nothing moves.
    pub fn hold_still(&mut self) {
        let ids: Vec<HeroId> = self.heroes().map(|(id, _)| id).collect();
        for id in ids {
            self.as_hero(id, |world| {
                let moves = world.player.moves();
                world.player.follow(&moves);
            });
        }
        for m in self.monsters.values_mut() {
            m.hold_still();
        }
        for m in &mut self.missiles {
            m.hold_still();
        }
    }

    /// What the host heard is heard here too.
    pub fn hear_from_afar(&mut self, sounds: Vec<Heard>) {
        self.sounds.extend(sounds);
    }

    /// Hero `id` is now `hero` (what they wear, their life…).
    pub fn set_character(&mut self, id: HeroId, hero: Character) {
        self.as_hero(id, |world| world.player.stats = hero);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::Class;
    use crate::direction::Direction;
    use crate::level::Level;
    use d1_formats::PillarFlags;

    /// An open level with nobody but the hero, on `square`.
    fn open_world(square: GridPos) -> World {
        let level = Level::filled(0, vec![PillarFlags(0)]);
        let mut world = World::town(level, Vec::new(), square, 7);
        world.area = Area::Dungeon(1);
        world
    }

    #[test]
    fn a_world_follows_its_host() {
        let mut host = open_world((40, 30));
        let mut guest = host.clone();
        guest.set_hero_id(1);
        let rogue = Character::new(Class::Rogue.data());
        guest.put_hero(rogue.clone(), (42, 30), Direction::South);
        assert!(host.join(1, rogue, (42, 30)));
        host.as_hero(1, |w| w.obey(Order::WalkTo((45, 30))));
        host.obey(Order::WalkTo((36, 30)));
        let warrior = host.player.stats.clone();
        let mut scene = Scene::of(&host);
        for _ in 0..100 {
            host.tick();
            // As it comes out of a cable.
            let text = ron::to_string(&host.snapshot(&mut scene)).unwrap();
            guest.follow(ron::from_str(&text).unwrap(), |_| Some(warrior.clone()));
            for id in [0, 1] {
                let (there, here) = (host.hero(id).unwrap(), guest.hero(id).unwrap());
                assert_eq!(there.pose(), here.pose());
                for alpha in [0.0, 0.5, 1.0] {
                    let places = [there, here].map(|p| p.interpolated_position(alpha));
                    assert!((places[0] - places[1]).length() < 0.01, "{places:?}");
                }
            }
        }
        assert_eq!(guest.hero_id(), 1);
        assert_eq!(guest.player.square(), (45, 30));
        assert_eq!(guest.hero(0).unwrap().square(), (36, 30));
        host.leave(1);
        assert_eq!(host.snapshot(&mut scene).heroes.len(), 1);
    }

    #[test]
    fn nobody_walks_out_of_the_world() {
        let mut world = open_world((40, 30));
        for order in [
            Order::WalkTo((i32::MAX, i32::MIN)),
            Order::AttackToward((-1, 5)),
            Order::PickUp((500, 500)),
            Order::Steer(f32::NAN, 1.0),
            Order::TalkTo(usize::MAX),
            Order::Operate(usize::MAX),
            Order::Cast(Spell::Teleport, Source::Known, (i32::MIN, 0)),
        ] {
            world.obey(order);
        }
        for _ in 0..10 {
            world.tick();
        }
        assert_eq!(world.player.square(), (40, 30));
    }
}
