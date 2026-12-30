//! Playing without a mouse (a gamepad): steering the hero with a stick, and
//! choosing what the action button is meant for. Our own rules; the
//! original had no gamepad.

use super::{Area, World};
use crate::direction::Direction;
use crate::dungeon::{DIABLO_DEPTH, Stairs, Theme};
use crate::level::GridPos;
use crate::monster::{Monster, MonsterId, distance};
use crate::object::What;
use crate::path::{Terrain, can_step, step};
use crate::quest_level::QuestLevel;

/// Things closer than this many squares (or exactly so) are at hand.
const REACH: i32 = 2;

/// No staircase's picture reaches further than this from the square that
/// leads away.
const STAIRS_REACH: i32 = 6;

/// Something the hero can act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A monster to fight (or talk to).
    Monster(MonsterId),
    /// A townsperson, by index into [`World::towners`].
    Person(usize),
    /// An object, by index into [`World::objects`].
    Object(usize),
    /// An item on the floor, by index into [`World::items`].
    Item(usize),
    /// A square that leads to another area.
    Way(GridPos),
}

impl World {
    /// The way out a click on `square` is meant for: one right there, or one
    /// whose picture (stairs, a portal) covers that square.
    pub fn way_at_click(&self, square: GridPos) -> Option<GridPos> {
        if self.way_name(square).is_some() {
            return Some(square);
        }
        let (x, y) = square;
        // Portals and quest levels' entrances stick up over these.
        let behind = [(1, 0), (0, 1), (1, 1), (2, 1), (1, 2), (2, 2)];
        let portal = behind.map(|(dx, dy)| (x + dx, y + dy));
        if let Some(at) = (portal.into_iter())
            .find(|&at| self.stairs_at(at).is_none() && self.way_name(at).is_some())
        {
            return Some(at);
        }
        let near = self.stairs.iter().filter(|&&(at, stairs)| {
            let (pillars, wide) = match self.area {
                Area::Town => (crate::town::stairs_pillars(stairs), false),
                Area::Dungeon(depth) => {
                    let theme = Theme::of_depth(depth);
                    let wide = matches!(theme, Theme::Caves | Theme::Nest);
                    (theme.stairs_pillars(stairs), wide && stairs == Stairs::Down)
                }
                // The way back from the tomb and from the Chamber of Bone
                // look like the levels' own stairs.
                Area::Quest(QuestLevel::SkeletonKing) => {
                    (Theme::Cathedral.stairs_pillars(Stairs::Up), false)
                }
                Area::Quest(QuestLevel::ChamberOfBone) => {
                    (Theme::Catacombs.stairs_pillars(Stairs::Down), false)
                }
                Area::Quest(QuestLevel::PoisonedWater) => {
                    (Theme::Caves.stairs_pillars(Stairs::Down), false)
                }
                _ => (&[][..], false),
            };
            // (These go down so low that the squares before them count.)
            let shows = (0..=if wide { 2 } else { 0 }).any(|dx| {
                let pillar = self.map.level.pillar((x + dx, y));
                pillar.is_some_and(|p| pillars.iter().any(|&(a, z)| (a..=z).contains(&p)))
            });
            shows && distance(square, at) <= STAIRS_REACH
        });
        near.min_by_key(|(at, _)| distance(square, *at))
            .map(|&(at, _)| at)
    }

    /// Walks on the way a stick is pushed: `right` and `up` on screen, any
    /// length. Takes the free step that fits best, up to 45° to either
    /// side, so the hero slides along walls. To be called every tick while
    /// the stick is pushed, then [`World::halt`].
    pub fn steer(&mut self, right: f32, up: f32) {
        if self.player.is_down() {
            return;
        }
        let from = self.player.future_square();
        let ways = Direction::around_stick(right, up);
        match ways.into_iter().find(|&d| can_step(&self.map, from, d)) {
            Some(dir) => self.walk_to(step(from, dir)),
            None => {
                self.halt();
                if self.player.is_free() {
                    self.player.turn_to(ways[0]);
                }
            }
        }
    }

    /// Stops walking after the step under way.
    pub fn halt(&mut self) {
        self.walk_to(self.player.future_square());
    }

    /// True while the hero still has something to do: a walk, a blow, or
    /// someone or something to go to.
    pub fn has_orders(&self) -> bool {
        self.busy_elsewhere
            || self.player.is_busy()
            || self.pickup_target.is_some()
            || self.talk_target.is_some()
            || self.attack_target.is_some()
            || self.operate_target.is_some()
    }

    /// Where stepping onto `square` leads, in words ("Down to level 3").
    pub fn way_name(&self, square: GridPos) -> Option<String> {
        if let Some(owner) = self.portal_at(square) {
            let others = owner != self.hero_id();
            let name = self.hero(owner).map(|h| h.stats.name.as_str());
            return Some(match name {
                Some(name) if others && !name.is_empty() => format!("{name}'s town portal"),
                _ if others => "A friend's town portal".to_string(),
                _ => "Town portal".to_string(),
            });
        }
        let (to, _) = self.way_out(square)?;
        let place = |depth| match Theme::of_depth(depth) {
            Theme::Nest | Theme::Crypt => super::level_name(depth),
            _ => format!("level {depth}"),
        };
        Some(match (self.area, to) {
            (Area::Town, _) => match self.stairs_at(square) {
                Some(Stairs::Town(depth)) => {
                    let way = crate::town::way_to(depth).map_or("dungeon", |way| way.name);
                    format!("Down to {way}")
                }
                _ => "Down to dungeon".to_string(),
            },
            (_, Area::Town) => "Up to town".to_string(),
            (Area::Quest(_), Area::Dungeon(depth)) => format!("Back to level {depth}"),
            (_, Area::Dungeon(DIABLO_DEPTH)) => "Down to Diablo".to_string(),
            (Area::Dungeon(from), Area::Dungeon(depth)) if depth > from => {
                format!("Down to {}", place(depth))
            }
            (_, Area::Dungeon(depth)) => format!("Up to {}", place(depth)),
            (_, Area::Quest(level)) => format!("To {}", level.name()),
            (_, Area::Pit) => "Into the pit".to_string(),
        })
    }

    /// What the hero, turned `toward`, would act on now: a monster at hand,
    /// else a thing or person at hand, else the nearest monster in sight,
    /// else a way out of the area, and last a door to close.
    pub fn target(&self, toward: Direction) -> Option<Target> {
        let score = |square| self.aim_score(toward, square);
        let at_hand = |square| self.hero_distance(square) <= REACH;
        let seen = |square| self.area == Area::Town || self.vision.is_visible(square);

        let monster = self.nearest_monster(toward);
        if let Some((id, square)) = monster
            && at_hand(square)
        {
            return Some(Target::Monster(id));
        }
        let people = self.towners.iter().map(|t| t.data.square).enumerate();
        let items = self.items.iter().map(|i| i.square).enumerate();
        let objects = self.objects.iter().enumerate();
        let usable =
            objects.filter(|(_, o)| o.can_use() && at_hand(o.square) && self.sees_object(o.square));
        let (open_doors, things): (Vec<_>, Vec<_>) =
            usable.partition(|(_, o)| matches!(o.what, What::Door(d) if d.open));
        let things = things
            .into_iter()
            .map(|(i, o)| (Target::Object(i), o.square));
        let thing = people
            .map(|(i, square)| (Target::Person(i), square))
            .chain(items.map(|(i, square)| (Target::Item(i), square)))
            .filter(|&(_, square)| at_hand(square) && seen(square))
            .chain(things)
            .min_by_key(|&(_, square)| score(square));
        if let Some((target, _)) = thing {
            return Some(target);
        }
        if let Some((id, _)) = monster {
            return Some(Target::Monster(id));
        }
        let (x, y) = self.player.future_square();
        let way = (-REACH..=REACH)
            .flat_map(|dy| (-REACH..=REACH).map(move |dx| (x + dx, y + dy)))
            .filter(|&square| self.portal_at(square).is_some() || self.way_out(square).is_some())
            .min_by_key(|&square| score(square));
        let door = open_doors.into_iter().min_by_key(|(_, o)| score(o.square));
        way.map(Target::Way)
            .or(door.map(|(i, _)| Target::Object(i)))
    }

    /// The monster in sight that is closest to the hero, turned `toward`,
    /// and its square. Those ahead come before those to the side.
    pub fn nearest_monster(&self, toward: Direction) -> Option<(MonsterId, GridPos)> {
        self.monsters
            .iter()
            .filter(|(_, m)| self.can_aim_at(m))
            .map(|(id, m)| (id, m.square))
            .min_by_key(|&(_, square)| self.aim_score(toward, square))
    }

    /// True if the hero sees `monster` and it lives.
    pub fn can_aim_at(&self, monster: &Monster) -> bool {
        monster.is_alive() && !monster.hidden && self.vision.is_visible(monster.square)
    }

    /// The square up to `steps` steps `toward` from the hero, stopping
    /// before walls and what can't be seen.
    pub fn ahead(&self, toward: Direction, steps: u32) -> GridPos {
        let mut at = self.player.future_square();
        for _ in 0..steps {
            let next = step(at, toward);
            let seen = self.area == Area::Town || self.vision.is_visible(next);
            if !seen || self.map.wall(next) {
                break;
            }
            at = next;
        }
        at
    }

    /// How far `square` is from where the hero is or is stepping to.
    pub fn hero_distance(&self, square: GridPos) -> i32 {
        distance(self.player.future_square(), square)
    }

    /// How well `square` suits a hero turned `toward`; less is better. A
    /// half turn counts as much as two squares.
    fn aim_score(&self, toward: Direction, square: GridPos) -> i32 {
        let from = self.player.future_square();
        let turn = Direction::toward(from, square).map_or(0, |d| d.turns_to(toward));
        2 * distance(from, square) + turn
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::Item;
    use crate::level::Level;
    use crate::monster_data::kind_index;
    use crate::object::Object;
    use crate::object_data::object;
    use crate::rng::Rng;
    use crate::towners::TownerData;
    use crate::world::WorldEvent;
    use d1_formats::PillarFlags;

    /// Open floor with the hero on (10, 10), and solid pillars (number 1)
    /// on `walls`.
    fn floor(walls: &[GridPos]) -> World {
        let mut level = Level::filled(0, vec![PillarFlags(0), PillarFlags(1)]);
        for &wall in walls {
            level.set_pillar(wall, 1);
        }
        let mut world = World::town(level, Vec::<TownerData>::new(), (10, 10), 3);
        world.area = Area::Dungeon(2);
        // No town stash on this dungeon floor.
        world.objects.clear();
        world.refresh_object_squares();
        world
    }

    fn run(world: &mut World, ticks: usize) -> Vec<WorldEvent> {
        (0..ticks).filter_map(|_| world.tick()).collect()
    }

    #[test]
    fn the_stick_walks_without_stopping_until_let_go() {
        let mut world = floor(&[]);
        for _ in 0..20 {
            world.steer(1.0, 0.0);
            world.tick();
        }
        // Two squares (8 ticks each) and a part of the third, to the right.
        assert_eq!(world.player.square(), (12, 8));
        world.halt();
        run(&mut world, 30);
        assert_eq!(world.player.square(), (13, 7), "only that step is finished");
        assert!(world.player.is_free());
    }

    #[test]
    fn the_hero_slides_along_walls_and_turns_to_a_dead_end() {
        // A wall all along y = 9, up and to the right of the hero.
        let wall: Vec<GridPos> = (0..30).map(|x| (x, 9)).collect();
        let mut world = floor(&wall);
        for _ in 0..16 {
            world.steer(0.1, 1.0); // up the screen: (-1, -1) is wall
            world.tick();
        }
        assert_eq!(world.player.square(), (8, 10), "along the wall");

        let around = Direction::ALL.map(|d| step((10, 10), d));
        let mut world = floor(&around);
        world.steer(-1.0, 0.0);
        run(&mut world, 10);
        assert_eq!(world.player.square(), (10, 10));
        assert_eq!(world.player.facing(), Direction::West);
    }

    #[test]
    fn monsters_at_hand_come_first_then_things_then_monsters_further_off() {
        let mut world = floor(&[]);
        world.tick(); // look around
        let south = Direction::South;
        assert_eq!(world.target(south), None);

        let zombie = kind_index("zombie").unwrap();
        let add = |world: &mut World, square| {
            let monster = Monster::spawn(zombie, square, &mut Rng::new(1));
            world.add(monster)
        };
        let far = add(&mut world, (14, 14));
        assert_eq!(world.target(south), Some(Target::Monster(far)));

        let chest = Object::new(object("small_chest"), (9, 9), 2, &mut Rng::new(9));
        world.objects.push(chest);
        assert_eq!(world.target(south), Some(Target::Object(0)));
        // An item just as close, but ahead, is meant rather than the chest
        // behind.
        world.drop_item(Item::gold(5), (11, 11)).unwrap();
        assert_eq!(world.target(south), Some(Target::Item(0)));
        assert_eq!(world.target(south.opposite()), Some(Target::Object(0)));

        let near = add(&mut world, (9, 11));
        assert_eq!(world.target(south), Some(Target::Monster(near)));
        assert_eq!(world.nearest_monster(south).unwrap().0, near);
    }

    #[test]
    fn spells_without_a_monster_go_ahead_up_to_a_wall() {
        let mut world = floor(&[(10, 13)]);
        world.tick();
        let southwest = Direction::toward((10, 10), (10, 11)).unwrap();
        assert_eq!(world.ahead(southwest, 1), (10, 11));
        assert_eq!(world.ahead(southwest, 6), (10, 12));
        assert_eq!(world.ahead(southwest.opposite(), 3), (10, 7));
    }

    #[test]
    fn stairs_are_a_target_when_nothing_else_is() {
        let mut world = floor(&[]);
        world.stairs = vec![((11, 9), crate::dungeon::Stairs::Down)];
        world.tick();
        let target = world.target(Direction::South);
        assert_eq!(target, Some(Target::Way((11, 9))));
        assert_eq!(world.way_name((11, 9)).unwrap(), "Down to level 3");
        assert_eq!(world.way_name((11, 10)), None);
        assert!(!world.has_orders());
        world.walk_to((11, 9));
        assert!(world.has_orders());
        let events = run(&mut world, 20);
        let down = |e: &WorldEvent| matches!(e, WorldEvent::Travel(Area::Dungeon(3), _));
        assert!(events.iter().any(down), "{events:?}");
    }
}
