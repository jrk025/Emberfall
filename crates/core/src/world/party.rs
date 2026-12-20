//! Several heroes in one area (see `docs/mechanics/multiplayer.md`).
//!
//! The game rules are written for one hero: [`World::player`] and its
//! fields (what they see, where they are walking…). With more heroes, that
//! one is the **acting hero** and the others wait in [`World::others`].
//! When something concerns another hero (their turn, a monster attacking
//! them, their spell hitting), they swap in as the acting hero for that
//! moment ([`World::as_hero`]), so every rule works for all of them.

use std::mem::swap;

use super::{Arrival, Greeting, World, WorldEvent};
use crate::automap::Automap;
use crate::character::Character;
use crate::inventory::BodySlot;
use crate::item::Item;
use crate::level::GridPos;
use crate::light::Vision;
use crate::missile::{Missile, Owner};
use crate::monster::{Monster, MonsterId, distance};
use crate::player::Player;
use crate::speech::HeroLine;
use crate::spell::{Source, Spell};

/// Which hero of the game it is: 0 to [`MAX_HEROES`] − 1. A hero playing
/// alone is 0.
pub type HeroId = u8;

/// How many heroes can play together.
pub const MAX_HEROES: usize = 4;

/// Nothing hurts a hero who has just come to a level for so long: their
/// player may still be looking at a loading screen.
const SAFE_TICKS: u32 = 40;
/// Gold lies around in piles of at most so many.
const LARGEST_PILE: i32 = 5000;

/// What a hero who has left an area knows of it: their map.
#[derive(Debug, Clone)]
pub(super) struct Memory {
    id: HeroId,
    vision: Vision,
    automap: Option<Automap>,
}

/// A hero who isn't the acting one, with everything in [`World`] that is
/// theirs alone (see there what each is).
#[derive(Debug, Clone)]
pub(super) struct Member {
    id: HeroId,
    player: Player,
    vision: Vision,
    automap: Option<Automap>,
    infravision: u32,
    searching: u32,
    pending_cast: Option<(Spell, Source)>,
    invincible: u32,
    safe: u32,
    level_up: bool,
    pickup_target: Option<GridPos>,
    broke: bool,
    seen_from: Option<GridPos>,
    talk_target: Option<usize>,
    cow_clicks: u8,
    cow_line: u8,
    hero_line: Option<HeroLine>,
    monster_line: Option<&'static str>,
    greeting: Option<(u64, Greeting)>,
    attack_target: Option<(MonsterId, GridPos)>,
    operate_target: Option<usize>,
    disarming: bool,
    news: Option<WorldEvent>,
    /// What happened to them, until [`World::take_party_events`].
    events: Vec<WorldEvent>,
}

impl Member {
    fn new(id: HeroId, player: Player, automap: Option<Automap>) -> Member {
        Member {
            id,
            player,
            vision: Vision::new(),
            automap,
            infravision: 0,
            searching: 0,
            pending_cast: None,
            invincible: 0,
            safe: 0,
            level_up: false,
            pickup_target: None,
            broke: false,
            seen_from: None,
            talk_target: None,
            cow_clicks: 0,
            cow_line: 0,
            hero_line: None,
            monster_line: None,
            greeting: None,
            attack_target: None,
            operate_target: None,
            disarming: false,
            news: None,
            events: Vec::new(),
        }
    }

    /// The squares they take: their own and the one they step onto.
    fn squares(&self) -> [GridPos; 2] {
        [self.player.square(), self.player.future_square()]
    }
}

impl World {
    /// Which hero is the acting one: the one this computer plays.
    pub fn hero_id(&self) -> HeroId {
        self.hero
    }

    /// Makes the acting hero number `id` of the game.
    pub fn set_hero_id(&mut self, id: HeroId) {
        debug_assert!(self.others.iter().all(|m| m.id != id), "taken: {id}");
        self.hero = id;
    }

    /// Everyone here, the acting hero first.
    pub fn heroes(&self) -> impl Iterator<Item = (HeroId, &Player)> {
        let others = self.others.iter().map(|m| (m.id, &m.player));
        let acting = (!self.deserted).then_some((self.hero, &self.player));
        acting.into_iter().chain(others)
    }

    /// True if nobody is here any more (see [`World::depart`]).
    pub fn is_deserted(&self) -> bool {
        self.deserted
    }

    /// Hero `id`, if they are here.
    pub fn hero(&self, id: HeroId) -> Option<&Player> {
        self.heroes()
            .find(|&(other, _)| other == id)
            .map(|(_, p)| p)
    }

    /// Hero `id` comes to this area, onto `square` or the nearest free one.
    /// Returns false, changing nothing, if they are here already or there
    /// are too many heroes.
    pub fn join(&mut self, id: HeroId, hero: Character, square: GridPos) -> bool {
        if usize::from(id) >= MAX_HEROES || self.hero(id).is_some() {
            return false;
        }
        let automap = self.blank_map();
        let slot = self.others.len();
        // They see nothing and block nobody until they have a square.
        let mut player = Player::new(square);
        player.stats = hero;
        self.others.push(Member::new(id, player, automap));
        self.as_other(slot, |world| {
            let hero = world.player.stats.clone();
            world.player = Player::new(world.nearest_free(square));
            world.player.stats = hero;
            world.look_around();
        });
        true
    }

    /// Hero `id` leaves this area: their character, to come with them
    /// wherever they go. `None` if they aren't here or are the acting hero.
    pub fn leave(&mut self, id: HeroId) -> Option<Character> {
        let slot = self.slot_of(id)?;
        let member = self.others.remove(slot);
        self.refresh_hero_squares();
        Some(member.player.stats)
    }

    // Heroes arriving and leaving, across areas (see `realm.rs`).

    /// This new area is for several heroes, none of whom is here yet.
    pub(super) fn wait_for_several(&mut self) {
        self.deserted = true;
        self.play_with_several();
    }

    /// From now on this is a game for several heroes.
    pub fn play_with_several(&mut self) {
        if !std::mem::replace(&mut self.several, true) {
            self.monsters.values_mut().for_each(Monster::toughen);
        }
    }

    /// Hero `id` comes here the way `arrival` says.
    pub(super) fn arrive(&mut self, id: HeroId, hero: Character, arrival: Arrival) {
        let known = self.memories.iter().position(|m| m.id == id);
        let known = known.map(|i| self.memories.swap_remove(i));
        if self.deserted {
            self.deserted = false;
            self.hero = id;
            self.return_to(arrival);
            self.player.stats = hero;
            if let Some(memory) = known {
                self.vision = memory.vision;
                self.automap = memory.automap;
            } else {
                self.vision = Vision::new();
                self.automap = self.blank_map();
            }
        } else {
            let square = self.arrival_at(arrival);
            if !self.join(id, hero, square) {
                return;
            }
            if let (Some(memory), Some(m)) = (known, self.others.last_mut()) {
                m.vision = memory.vision;
                m.automap = memory.automap;
            }
        }
        self.as_hero(id, |world| {
            world.safe = SAFE_TICKS;
            world.arrived();
        });
    }

    /// Removes hero `id` from this area and returns their character, to take
    /// to another area. `None` if they aren't here.
    pub(super) fn depart(&mut self, id: HeroId) -> Option<Character> {
        if self.deserted {
            return None;
        }
        if id == self.hero && !self.others.is_empty() {
            self.take_over(self.others[0].id);
        }
        let (hero, vision, automap) = if id == self.hero {
            self.deserted = true;
            self.speech_over();
            let player = &self.player;
            (
                player.stats.clone(),
                self.vision.clone(),
                self.automap.clone(),
            )
        } else {
            let slot = self.slot_of(id)?;
            let member = self.others.remove(slot);
            self.refresh_hero_squares();
            (member.player.stats, member.vision, member.automap)
        };
        self.memories.push(Memory {
            id,
            vision,
            automap,
        });
        Some(hero)
    }

    /// Hero `id` is the acting one from now on. To be called between ticks,
    /// with all events taken.
    pub(super) fn take_over(&mut self, id: HeroId) {
        let Some(slot) = self.slot_of(id) else {
            return;
        };
        debug_assert!(self.others.iter().all(|m| m.events.is_empty()));
        self.change_places(slot);
        // For the player it begins now (see `World::ticks`).
        let before = std::mem::take(&mut self.ticks);
        let others = self.others.iter_mut().filter_map(|m| m.greeting.as_mut());
        for (due, _) in others.chain(&mut self.greeting) {
            *due = due.saturating_sub(before);
        }
    }

    /// Hero `id` has left the game: their number can be reused.
    pub(super) fn forget(&mut self, id: HeroId) {
        self.memories.retain(|m| m.id != id);
    }

    /// An empty automap, for a hero who hasn't explored here.
    fn blank_map(&self) -> Option<Automap> {
        let dungeon = self.dungeon.as_ref()?;
        Some(Automap::new(&dungeon.tiles, &self.map_looks))
    }

    /// The acting hero has died: what they wear and half of their gold lies
    /// around them (but not on Diablo's level).
    pub(super) fn leave_things_behind(&mut self) {
        if self.area == super::Area::Dungeon(crate::dungeon::DIABLO_DEPTH) {
            return;
        }
        let at = self.player.square();
        let worn: Vec<BodySlot> = self
            .player
            .stats
            .inventory
            .worn()
            .map(|(slot, _)| slot)
            .collect();
        for slot in worn {
            if let Some(item) = self.player.stats.inventory.take_from_body(slot)
                && let Err(item) = self.drop_item(item, at)
            {
                // No room: they keep it.
                let _ = self.player.stats.inventory.wear(item, slot);
            }
        }
        let mut gold = self.player.stats.inventory.gold() / 2;
        while gold > 0 {
            let pile = gold.min(LARGEST_PILE);
            if self.drop_item(Item::gold(pile), at).is_err() {
                break;
            }
            self.player.stats.inventory.take_gold(pile);
            gold -= pile;
        }
        self.player.stats.update_gear();
        self.player.stats.life = 0;
    }

    // Taking turns.

    /// Does `what` with hero `id` as the acting one: how the commands of
    /// another player reach their hero. `None` if they aren't here.
    pub fn as_hero<T>(&mut self, id: HeroId, what: impl FnOnce(&mut World) -> T) -> Option<T> {
        if id == self.hero && !self.deserted {
            return Some(what(self));
        }
        let slot = self.slot_of(id)?;
        Some(self.as_other(slot, what))
    }

    /// What happened to the other heroes since the last call (the acting
    /// hero's events come from [`World::tick`]).
    pub fn take_party_events(&mut self) -> Vec<(HeroId, WorldEvent)> {
        let mut all = Vec::new();
        for m in &mut self.others {
            all.extend(m.events.drain(..).map(|event| (m.id, event)));
        }
        all
    }

    fn slot_of(&self, id: HeroId) -> Option<usize> {
        self.others.iter().position(|m| m.id == id)
    }

    /// Does `what` with the hero in `others[slot]` as the acting one.
    pub(super) fn as_other<T>(&mut self, slot: usize, what: impl FnOnce(&mut World) -> T) -> T {
        let sounds_before = self.sounds.len();
        self.change_places(slot);
        let result = what(self);
        // What only they would hear "in their own ears" comes from where
        // they are, for everybody else.
        let at = self.player.square();
        for sound in self.sounds.iter_mut().skip(sounds_before) {
            sound.at.get_or_insert(at);
        }
        self.change_places(slot);
        result
    }

    /// The acting hero and the one in `others[slot]` change places.
    fn change_places(&mut self, slot: usize) {
        self.sign_missiles();
        let m = &mut self.others[slot];
        swap(&mut self.hero, &mut m.id);
        swap(&mut self.player, &mut m.player);
        swap(&mut self.vision, &mut m.vision);
        swap(&mut self.automap, &mut m.automap);
        swap(&mut self.infravision, &mut m.infravision);
        swap(&mut self.searching, &mut m.searching);
        swap(&mut self.pending_cast, &mut m.pending_cast);
        swap(&mut self.invincible, &mut m.invincible);
        swap(&mut self.safe, &mut m.safe);
        swap(&mut self.level_up, &mut m.level_up);
        swap(&mut self.pickup_target, &mut m.pickup_target);
        swap(&mut self.broke, &mut m.broke);
        swap(&mut self.seen_from, &mut m.seen_from);
        swap(&mut self.talk_target, &mut m.talk_target);
        swap(&mut self.cow_clicks, &mut m.cow_clicks);
        swap(&mut self.cow_line, &mut m.cow_line);
        swap(&mut self.hero_line, &mut m.hero_line);
        swap(&mut self.monster_line, &mut m.monster_line);
        swap(&mut self.greeting, &mut m.greeting);
        swap(&mut self.attack_target, &mut m.attack_target);
        swap(&mut self.operate_target, &mut m.operate_target);
        swap(&mut self.disarming, &mut m.disarming);
        swap(&mut self.news, &mut m.news);
        self.refresh_hero_squares();
    }

    /// Notes which squares the other heroes take (the dead are walked
    /// over).
    fn refresh_hero_squares(&mut self) {
        let standing = self.others.iter().filter(|m| !m.player.is_down());
        self.map.heroes.clear();
        self.map.heroes.extend(standing.flat_map(Member::squares));
    }

    /// Writes the acting hero's number on the missiles they have thrown.
    pub(super) fn sign_missiles(&mut self) {
        if self.others.is_empty() {
            return;
        }
        for m in &mut self.missiles {
            if m.owner == Owner::Player {
                m.hero.get_or_insert(self.hero);
            }
        }
    }

    /// Where in `others` the hero is who threw `m`, if it wasn't the acting
    /// one.
    pub(super) fn thrower(&self, m: &Missile) -> Option<usize> {
        match m.owner {
            Owner::Player => self.slot_of(m.hero?),
            Owner::Monster(_) | Owner::Trap => None,
        }
    }

    /// Where in `others` the hero is whom `monster` goes for, if it isn't
    /// the acting one: the nearest one standing, but first of all one who
    /// sees it.
    pub(super) fn prey_of(&self, monster: &Monster) -> Option<usize> {
        let at = monster.square;
        let rank = |player: &Player, vision: &Vision| {
            let far = distance(at, player.square());
            (player.is_down(), !vision.is_visible(at), far)
        };
        let ranks = self.others.iter().map(|m| rank(&m.player, &m.vision));
        let (slot, best) = ranks.enumerate().min_by_key(|&(_, rank)| rank)?;
        (best < rank(&self.player, &self.vision)).then_some(slot)
    }

    /// True if a hero (other than the dead) stands on `square` or steps
    /// onto it.
    pub(super) fn hero_on(&self, square: GridPos) -> bool {
        self.player.square() == square
            || self.player.future_square() == square
            || self.map.heroes.contains(&square)
    }

    /// True if any hero sees `square`.
    pub(super) fn anyone_sees(&self, square: GridPos) -> bool {
        self.vision.is_visible(square) || self.others.iter().any(|m| m.vision.is_visible(square))
    }

    /// The level has changed: what every hero sees is worked out again.
    pub(super) fn see_anew(&mut self) {
        for m in &mut self.others {
            m.seen_from = None;
        }
        self.seen_from = None;
        self.look_around();
    }

    /// Every hero's map of the level.
    pub(super) fn automaps(&mut self) -> impl Iterator<Item = &mut Automap> {
        let others = self.others.iter_mut().filter_map(|m| m.automap.as_mut());
        let memories = self.memories.iter_mut().filter_map(|m| m.automap.as_mut());
        self.automap.iter_mut().chain(others).chain(memories)
    }

    /// `event` concerns every hero.
    pub(super) fn tell_everyone(&mut self, event: WorldEvent) {
        self.news = Some(event);
        for m in &mut self.others {
            m.news = Some(event);
        }
    }

    /// Every hero hears a quest monster say `line`.
    pub(super) fn say_to_everyone(&mut self, line: &'static str) {
        self.monster_line = Some(line);
        for m in &mut self.others {
            m.monster_line = Some(line);
        }
    }

    /// `event` goes to the other heroes only.
    pub(super) fn tell_others(&mut self, event: WorldEvent) {
        for m in &mut self.others {
            m.events.push(event);
        }
    }

    /// Runs `what` for every other hero, as the acting one; what it returns
    /// is something that happened to them.
    pub(super) fn others_act(&mut self, mut what: impl FnMut(&mut World) -> Option<WorldEvent>) {
        for slot in 0..self.others.len() {
            let event = self.as_other(slot, &mut what);
            self.others[slot].events.extend(event);
        }
    }

    /// Everyone puts down what they were doing (the game is won).
    pub(super) fn heroes_rest(&mut self) {
        self.attack_target = None;
        self.pending_cast = None;
        for m in &mut self.others {
            m.attack_target = None;
            m.pending_cast = None;
        }
    }

    /// The experience for a dead monster, shared evenly by all who hit it
    /// (`hit_by` has a bit for each hero's number). The share of a hero who
    /// isn't here any more is lost. Returns true if it brought the acting
    /// hero a level up; the others are told with their events.
    pub(super) fn share_exp(&mut self, hit_by: u8, level: i32, exp: i32) -> bool {
        let share = exp / (hit_by.count_ones() as i32).max(1);
        let share = share * (100 + self.quests.rules.exp_bonus() as i32) / 100;
        let takes_part = |id: HeroId| hit_by & (1 << id) != 0;
        for m in &mut self.others {
            if takes_part(m.id) && m.player.stats.gain_exp(level, share) > 0 {
                m.level_up = true;
            }
        }
        takes_part(self.hero) && self.player.stats.gain_exp(level, share) > 0
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Area, TownerData};
    use super::*;
    use crate::character::{Class, POINT};
    use crate::level::Level;
    use crate::missile::Kind;
    use crate::monster_data::kind_index;
    use crate::rng::Rng;
    use d1_formats::PillarFlags;

    /// An open dungeon level with the Warrior (0) on (30, 30) and a
    /// Sorcerer (1) on `friend`.
    fn party(friend: GridPos) -> World {
        let level = Level::filled(0, vec![PillarFlags(0)]);
        let mut world = World::town(level, Vec::<TownerData>::new(), (30, 30), 7);
        world.area = Area::Dungeon(1);
        assert!(world.join(1, Character::new(Class::Sorcerer.data()), friend));
        world
    }

    fn zombie(world: &mut World, square: GridPos) -> MonsterId {
        let kind = kind_index("zombie").unwrap();
        let mut monster = Monster::spawn(kind, square, &mut Rng::new(1));
        monster.alert = u8::MAX;
        world.add(monster)
    }

    /// Ticks, returning what happened to the second hero.
    fn run(world: &mut World, ticks: usize) -> Vec<WorldEvent> {
        (0..ticks)
            .flat_map(|_| {
                world.tick();
                world.take_party_events()
            })
            .map(|(id, event)| {
                assert_eq!(id, 1);
                event
            })
            .collect()
    }

    #[test]
    fn heroes_come_and_go() {
        let mut world = party((30, 30));
        let friend = world.hero(1).unwrap();
        assert_ne!(friend.square(), (30, 30), "nobody stands on another");
        assert_eq!(distance(friend.square(), (30, 30)), 1);
        assert_eq!(world.heroes().count(), 2);
        let one_more = Character::new(Class::Rogue.data());
        assert!(!world.join(1, one_more.clone(), (40, 40)), "1 is here");
        assert!(!world.join(4, one_more.clone(), (40, 40)), "four at most");
        assert!(world.leave(0).is_none(), "the acting hero stays");
        let gone = world.leave(1).unwrap();
        assert_eq!(gone.class.class, Class::Sorcerer);
        assert!(world.hero(1).is_none());
        assert!(world.as_hero(1, |_| ()).is_none());
        assert!(world.join(1, one_more, (40, 40)));
    }

    #[test]
    fn each_hero_walks_and_sees_on_their_own() {
        let mut world = party((60, 60));
        assert!(!world.vision.is_visible((60, 60)));
        world.as_hero(1, |w| w.walk_to((64, 60)));
        world.walk_to((30, 34));
        run(&mut world, 60);
        assert_eq!(world.player.square(), (30, 34));
        assert_eq!(world.hero(1).unwrap().square(), (64, 60));
        assert_eq!(world.hero_id(), 0);
        world.as_hero(1, |w| {
            assert_eq!(w.hero_id(), 1);
            assert!(w.vision.is_visible((64, 60)));
            assert!(!w.vision.is_visible((30, 34)));
        });
    }

    #[test]
    fn heroes_dont_walk_through_each_other() {
        let mut world = party((33, 30));
        world.walk_to((33, 30));
        run(&mut world, 60);
        assert_ne!(world.player.square(), (33, 30));
        // Both at once toward the same square: only one gets it.
        world.walk_to((31, 36));
        world.as_hero(1, |w| w.walk_to((31, 36)));
        for _ in 0..80 {
            run(&mut world, 1);
            let friend = world.hero(1).unwrap().square();
            assert_ne!(world.player.square(), friend);
        }
    }

    #[test]
    fn heroes_walk_around_each_other() {
        let mut world = party((36, 30));
        world.walk_to((36, 30));
        world.as_hero(1, |w| w.walk_to((30, 30)));
        run(&mut world, 100);
        assert_eq!(world.player.square(), (36, 30));
        assert_eq!(world.hero(1).unwrap().square(), (30, 30));
    }

    #[test]
    fn monsters_go_for_the_nearest_hero_still_standing() {
        let mut world = party((36, 30));
        let id = zombie(&mut world, (38, 30));
        let full = world.player.stats.life;
        let before = world.hero(1).unwrap().stats.life;
        run(&mut world, 300);
        assert!(world.hero(1).unwrap().stats.life < before, "bitten");
        assert_eq!(world.player.stats.life, full, "nobody near him");
        // Once that hero is dead, it comes for the other.
        world.as_hero(1, |w| w.player.stats.life = POINT);
        let mut events = run(&mut world, 400);
        events.retain(|e| *e == WorldEvent::PlayerDied);
        assert_eq!(events, [WorldEvent::PlayerDied]);
        run(&mut world, 600);
        let zombie = world.monsters.get(id).unwrap();
        assert!(distance(zombie.square, world.player.square()) <= 1);
        assert!(world.player.stats.life < full);
    }

    #[test]
    fn those_who_hit_a_monster_share_its_experience() {
        let alone = {
            let mut world = party((31, 31));
            let id = zombie(&mut world, (31, 30));
            world.kill_monster(id, true);
            assert_eq!(world.hero(1).unwrap().stats.exp, 0, "didn't hit it");
            world.player.stats.exp
        };
        let mut world = party((31, 31));
        let id = zombie(&mut world, (31, 30));
        world.hurt_monster(id, 1);
        world.as_hero(1, |w| w.hurt_monster(id, 1000 * POINT));
        assert!(!world.monsters.get(id).unwrap().is_alive());
        let friend = world.hero(1).unwrap();
        assert_eq!(friend.stats.kills.of("zombie"), 1, "the last blow counts");
        assert_eq!(world.player.stats.kills.of("zombie"), 0);
        assert!((alone / 2 - 1..=alone / 2 + 1).contains(&friend.stats.exp));
        assert_eq!(world.player.stats.exp, friend.stats.exp);
    }

    #[test]
    fn a_level_up_is_told_to_the_one_who_earned_it() {
        let mut world = party((31, 31));
        let id = zombie(&mut world, (31, 30));
        world.as_hero(1, |w| {
            w.player.stats.exp = w.player.stats.next_level_exp().unwrap() - 1;
            assert!(w.hurt_monster(id, 1000 * POINT));
            w.level_up = true;
        });
        let events = run(&mut world, 1);
        assert_eq!(events, [WorldEvent::LevelUp]);
        assert_eq!(world.player.stats.level, 1);
        assert_eq!(world.hero(1).unwrap().stats.level, 2);
    }

    #[test]
    fn a_spell_works_for_the_one_who_cast_it() {
        let mut world = party((40, 30));
        let id = zombie(&mut world, (45, 30));
        let monster = world.monsters.get_mut(id).unwrap();
        monster.petrified = 1000; // always hit
        monster.life = 1000 * POINT;
        let cast = world.as_hero(1, |w| {
            w.player.stats.spell_levels[Spell::Firebolt.index()] = 3;
            w.cast(Spell::Firebolt, Source::Known, (45, 30))
        });
        assert_eq!(cast, Some(Ok(())));
        let mana = world.hero(1).unwrap().stats.mana;
        run(&mut world, 60);
        assert!(world.hero(1).unwrap().stats.mana < mana);
        assert_eq!(world.player.stats.mana, world.player.stats.max_mana);
        let hit = world.monsters.get(id).unwrap();
        assert!(hit.life < 1000 * POINT);
        assert_eq!(hit.hit_by, 0b10);
    }

    #[test]
    fn arrows_hit_whoever_is_in_the_way_but_friends_dont_hurt_each_other() {
        let mut world = party((34, 30));
        let full = [world.player.stats.life, world.hero(1).unwrap().stats.life];
        // The hero's bolt flies through their friend.
        for _ in 0..20 {
            let mut bolt = Missile::new(Kind::Firebolt, Owner::Player, (30, 30), (40, 30), 32);
            bolt.damage = (POINT, POINT);
            world.missiles.push(bolt);
            run(&mut world, 12);
        }
        let now = [world.player.stats.life, world.hero(1).unwrap().stats.life];
        assert_eq!(now, full);
        // A trap's doesn't. (It comes from the side: one that misses flies
        // on.)
        for _ in 0..20 {
            let mut bolt = Missile::new(Kind::Firebolt, Owner::Trap, (34, 40), (34, 30), 32);
            bolt.damage = (POINT, POINT);
            world.missiles.push(bolt);
            run(&mut world, 12);
        }
        assert!(world.hero(1).unwrap().stats.life < full[1]);
        assert_eq!(world.player.stats.life, full[0]);
    }

    #[test]
    fn a_missile_flies_on_when_its_hero_has_left() {
        let mut world = party((40, 30));
        world.as_hero(1, |w| {
            let mut bolt = Missile::new(Kind::Firebolt, Owner::Player, (40, 30), (60, 30), 16);
            bolt.damage = (POINT, POINT);
            w.missiles.push(bolt);
        });
        assert_eq!(world.missiles[0].hero, Some(1));
        world.leave(1);
        run(&mut world, 5);
        assert_eq!(world.missiles.len(), 1);
    }
}
