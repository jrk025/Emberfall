//! All areas of a multiplayer game (see "Several levels" in
//! `docs/mechanics/multiplayer.md`).
//!
//! Heroes may be in different areas. Each area with a hero in it runs
//! ([`Realm::tick`]); the others stay frozen. The quests are shared: the
//! area being ticked holds them for that moment.

use std::collections::HashMap;
use std::mem::swap;

use d1_assets::Assets;

use super::quest_levels::BONE_TOME_MESSAGE;
use super::{Area, Arrival, HeroId, World, WorldEvent, town_portal};
use crate::character::{Character, POINT};
use crate::player::Player;
use crate::quest::Quests;

/// Every area of a game, for its host.
pub struct Realm<'a> {
    /// Where the host's own hero is (the acting one there). It has the
    /// quests as they stand.
    pub here: &'a mut World,
    /// The other areas anybody has been to.
    pub elsewhere: &'a mut HashMap<Area, World>,
    /// The game's seed.
    pub seed: u64,
}

/// Does `what` with `world`, which has the game's `quests` meanwhile.
fn with_quests<T>(quests: &mut Quests, world: &mut World, what: impl FnOnce(&mut World) -> T) -> T {
    swap(quests, &mut world.quests);
    let result = what(world);
    swap(quests, &mut world.quests);
    result
}

impl Realm<'_> {
    /// The areas with a hero in them.
    pub fn living(&self) -> impl Iterator<Item = &World> {
        let others = self.elsewhere.values().filter(|w| !w.is_deserted());
        std::iter::once(&*self.here).chain(others)
    }

    /// Everybody in the game.
    pub fn heroes(&self) -> impl Iterator<Item = (HeroId, &Player)> {
        self.living().flat_map(World::heroes)
    }

    /// Hero `id`, wherever they are.
    pub fn hero(&self, id: HeroId) -> Option<&Player> {
        self.living().find_map(|w| w.hero(id))
    }

    /// Where hero `id` is.
    pub fn area_of(&self, id: HeroId) -> Option<Area> {
        let there = self.living().find(|w| w.hero(id).is_some())?;
        Some(there.area)
    }

    /// Does `what` in `area`, if anybody has been there.
    pub fn in_area<T>(&mut self, area: Area, what: impl FnOnce(&mut World) -> T) -> Option<T> {
        if self.here.area == area {
            return Some(what(self.here));
        }
        let world = self.elsewhere.get_mut(&area)?;
        Some(with_quests(&mut self.here.quests, world, what))
    }

    /// Does `what` with hero `id` as the acting one (see
    /// [`World::as_hero`]), wherever they are.
    pub fn as_hero<T>(&mut self, id: HeroId, what: impl FnOnce(&mut World) -> T) -> Option<T> {
        let area = self.area_of(id)?;
        self.in_area(area, |world| world.as_hero(id, what))?
    }

    /// Runs one tick in every area with a hero. Returns what happened to whom.
    pub fn tick(&mut self) -> Vec<(HeroId, WorldEvent)> {
        let areas: Vec<Area> = self.living().map(|w| w.area).collect();
        let mut events = Vec::new();
        let mut opened = Vec::new();
        for area in areas {
            self.in_area(area, |world| {
                let before: Vec<_> = world.portals().collect();
                let event = world.tick();
                let new = world.portals().filter(|portal| !before.contains(portal));
                opened.extend(new.map(|(owner, _)| (owner, area)));
                events.extend(event.map(|event| (world.hero_id(), event)));
                events.extend(world.take_party_events());
            });
        }
        for (owner, area) in opened {
            self.connect_portal(owner, area);
        }
        events.retain_mut(|(id, event)| {
            if *event == WorldEvent::Portal {
                let Some(way) = self.way_through_portal(*id) else {
                    return false; // it has just closed
                };
                *event = way;
            }
            true
        });
        let taught = WorldEvent::Message(BONE_TOME_MESSAGE);
        if let Some(&(reader, _)) = events.iter().find(|(_, e)| *e == taught) {
            // One reads it, and everybody in the game learns.
            let friends: Vec<HeroId> = self.heroes().map(|(id, _)| id).collect();
            for id in friends.into_iter().filter(|&id| id != reader) {
                self.as_hero(id, |world| world.player.stats.learn_from_bone_tome());
                events.push((id, taught));
            }
        }
        if events.iter().any(|(_, e)| *e == WorldEvent::Victory) {
            // The game is won for those on other levels, too.
            events.retain(|(_, e)| *e != WorldEvent::Victory);
            let all: Vec<HeroId> = self.heroes().map(|(id, _)| id).collect();
            let difficulty = self.here.quests.difficulty;
            for id in all {
                self.as_hero(id, |world| world.player.stats.has_beaten(difficulty));
                events.push((id, WorldEvent::Victory));
            }
        }
        events
    }

    /// Hero `owner` has opened a town portal in `area`: it has another end in
    /// town, and any they had opened before is closed.
    fn connect_portal(&mut self, owner: HeroId, area: Area) {
        for world in self.areas().filter(|w| w.area != area) {
            world.close_portal(owner);
            if world.area == Area::Town {
                world.open_portal(owner, town_portal(owner));
            }
        }
    }

    fn areas(&mut self) -> impl Iterator<Item = &mut World> {
        std::iter::once(&mut *self.here).chain(self.elsewhere.values_mut())
    }

    /// Where the portal leads that hero `id` stands in.
    fn way_through_portal(&mut self, id: HeroId) -> Option<WorldEvent> {
        let here = self.area_of(id)?;
        let owner = self.as_hero(id, |world| world.portal_at(world.player.square()))??;
        let other_end = self
            .areas()
            .find(|w| w.area != here && w.portal_of(owner).is_some())?;
        Some(WorldEvent::Travel(other_end.area, Arrival::Portal(owner)))
    }

    /// Puts `hero`, who is nowhere yet, into `area` as number `id`.
    pub fn enter(
        &mut self,
        assets: &mut Assets,
        (id, hero): (HeroId, Character),
        (area, arrival): (Area, Arrival),
    ) -> d1_assets::Result<()> {
        self.make_sure_of(assets, area, arrival)?;
        self.in_area(area, |world| world.arrive(id, hero, arrival));
        Ok(())
    }

    /// Hero `id` goes to `area`. (They stay where they are if it can't be
    /// made.)
    pub fn travel(
        &mut self,
        assets: &mut Assets,
        id: HeroId,
        area: Area,
        arrival: Arrival,
    ) -> d1_assets::Result<()> {
        let Some(from) = self.area_of(id) else {
            return Ok(());
        };
        // What is left counts as visited.
        match from {
            Area::Town => self.here.quests.leave(0),
            Area::Dungeon(depth) => self.here.quests.leave(depth),
            Area::Quest(level) => self.here.quests.leave_quest_level(level),
            // (The pit is only for playing alone.)
            Area::Pit => {}
        }
        self.make_sure_of(assets, area, arrival)?;
        if from == area {
            return Ok(());
        }
        // (Somebody else is the acting one there afterwards.)
        let own = from == self.here.area && id == self.here.hero_id();
        let hero = self.in_area(from, |world| world.depart(id)).flatten();
        let Some(hero) = hero else {
            return Ok(());
        };
        self.in_area(area, |world| world.arrive(id, hero, arrival));
        if own && let Some(mut next) = self.elsewhere.remove(&area) {
            // The host's hero takes the quests along.
            next.quests = self.here.quests.clone();
            next.take_over(id);
            swap(self.here, &mut next);
            self.elsewhere.insert(next.area, next);
        }
        if arrival == Arrival::Portal(id) && area != Area::Town {
            // Back where they came from: their portal has done its work. (It
            // stays open behind a friend.)
            self.areas().for_each(|world| world.close_portal(id));
        }
        Ok(())
    }

    /// Creates `area` if no hero has been there yet.
    fn make_sure_of(
        &mut self,
        assets: &mut Assets,
        area: Area,
        arrival: Arrival,
    ) -> d1_assets::Result<()> {
        if self.here.area != area && !self.elsewhere.contains_key(&area) {
            let quests = &self.here.quests;
            let mut world = World::load_with(assets, area, arrival, self.seed, quests)?;
            world.wait_for_several();
            self.elsewhere.insert(area, world);
        }
        Ok(())
    }

    /// Hero `id` leaves the game. Their portal closes.
    pub fn leave(&mut self, id: HeroId) {
        self.areas().for_each(|world| world.close_portal(id));
        if let Some(area) = self.area_of(id) {
            self.in_area(area, |world| world.depart(id));
        }
        self.here.forget(id);
        for world in self.elsewhere.values_mut() {
            world.forget(id);
        }
    }

    /// Dead hero `id` begins again in town, barely alive. Returns false if
    /// they aren't dead.
    pub fn revive(&mut self, assets: &mut Assets, id: HeroId) -> d1_assets::Result<bool> {
        if !self.hero(id).is_some_and(Player::is_down) {
            return Ok(false);
        }
        self.travel(assets, id, Area::Town, Arrival::Start)?;
        self.as_hero(id, |world| {
            let hero = &mut world.player.stats;
            hero.life = POINT.min(hero.max_life);
            hero.mana = 0;
            hero.mana_shield = false;
        });
        Ok(true)
    }
}
