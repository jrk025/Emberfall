//! Quest levels in the world: building one from its map, the ways in and
//! out (quest entrances, red portals), and what happens there (levers,
//! skull levers and crucified skeletons opening walls, the Chamber of
//! Bone's tome, the books and magic circles of Lazarus' lair, the water
//! turning clean). See `docs/mechanics/quest-levels.md`.

use d1_formats::MapTile;

use super::{Area, Arrival, World, WorldEvent};
use crate::automap::Automap;
use crate::character::MAX_SPELL_LEVEL;
use crate::dungeon::{Dungeon, Stairs};
use crate::level::{GridPos, Level};
use crate::missile::{Kind as MissileKind, Missile, Owner};
use crate::monster::Monster;
use crate::object::{self, QuestThing, Switch, TileRect, What};
use crate::object_data::object;
use crate::quest::{QuestId, Quests, Status};
use crate::quest_level::{
    BONE_TOME, LAZARUS_CIRCLE, LAZARUS_CIRCLE_OPENS, LAZARUS_STAGE, QuestLevel, VILE_BOOKS,
};
use crate::rng::Rng;
use crate::spell::Spell;
use crate::unique_data::{unique_index, uniques as uniques_table};

/// The Lazarus quest's step once Cain has the staff (the red portal on
/// level 15 opens).
const STAFF_GIVEN: u8 = 2;
/// Its step once the red portal on level 15 has opened.
const PORTAL_OPEN: u8 = 3;
/// Its step once the big circle has opened the way to Lazarus.
const WAY_OPEN: u8 = 4;

/// The message when the Chamber of Bone's tome is read (our words).
pub const BONE_TOME_MESSAGE: &str = "THE TOME TEACHES YOU GUARDIAN";

impl World {
    /// Quest level `q` built from `dungeon` (made from its map files), with
    /// the hero on its arrival square: the map's monsters and objects, its
    /// quest monsters, and the objects' parts in the quest. `opened` is
    /// the level once its walls have opened; `map_looks` how each tile
    /// looks on the automap; `seed` decides everything random that happens
    /// there.
    pub fn quest_level(
        q: QuestLevel,
        dungeon: Dungeon,
        (level, opened): (Level, Level),
        map_looks: &[MapTile],
        seed: u64,
        quests: &Quests,
    ) -> World {
        let mut rng =
            Rng::new(seed ^ 0x7175_6573_746c_766c ^ (q as u64) << 8).of_hellfire(quests.hellfire);
        let mut world = World::blank(Area::Quest(q), level, q.arrival(), quests.clone());
        world.automap = Some(Automap::new(&dungeon.tiles, map_looks));
        world.map_looks = map_looks.to_vec();
        world.opened = Some(opened);
        if !q.exit_is_portal() {
            world.stairs = vec![(q.exit(), Stairs::Up)];
        }
        // The map's monsters, then the quest's own (without packs).
        let mut kinds = Vec::new();
        for &(kind, square) in &dungeon.map_monsters {
            world.add(Monster::spawn(kind, square, &mut rng));
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
        for &(id, square) in q.uniques() {
            let Some(unique) = unique_index(id) else {
                continue;
            };
            let mut monster =
                Monster::spawn(uniques_table()[unique].kind_index(), square, &mut rng);
            monster.make_unique(unique);
            world.add(monster);
        }
        world.kinds = kinds;
        world.objects = object::place_map_objects(
            &mut world.map.level,
            dungeon.theme,
            q.depth(),
            &dungeon.map_objects,
            &mut rng,
        );
        world.give_quest_parts(q);
        world.made.tiles = Some(dungeon.tiles.clone());
        world.dungeon = Some(dungeon);
        world.refresh_object_squares();
        world.rng = rng;
        world.looked_around()
    }

    /// Gives the map's objects their parts in the quest: the levers and
    /// such that open walls, the Chamber of Bone's tome, Lazarus' books.
    fn give_quest_parts(&mut self, q: QuestLevel) {
        for &(square, group, opens) in q.switches() {
            if let Some(o) = self.objects.iter_mut().find(|o| o.square == square) {
                o.switch = Some(Switch { group, opens });
            }
        }
        for o in &mut self.objects {
            match q {
                QuestLevel::ChamberOfBone if o.square == BONE_TOME => {
                    o.what = What::Quest(QuestThing::BoneTome);
                }
                QuestLevel::Lazarus => {
                    let Some(&(_, to, opens)) = VILE_BOOKS.iter().find(|b| b.0 == o.square) else {
                        continue;
                    };
                    o.kind = object("book_of_vileness");
                    o.frame = o.data().frame;
                    o.what = What::Quest(QuestThing::VileBook { to, opens });
                }
                _ => {}
            }
        }
    }

    /// Where stepping onto `square` leads, and how the hero arrives there:
    /// stairs, a quest level's entrance, a red portal.
    pub fn way_out(&self, square: GridPos) -> Option<(Area, Arrival)> {
        if let Some(stairs) = self.stairs_at(square) {
            let to = self.area.through(stairs)?;
            return Some((to, self.area.arrival_through(stairs)));
        }
        if self.red_portal_at(square) {
            return Some(match self.area {
                Area::Quest(q) => (Area::Dungeon(q.depth()), Arrival::BackFrom(q)),
                // The pit's way out.
                Area::Pit => (Area::Town, Arrival::FromPit),
                _ => (Area::Quest(QuestLevel::Lazarus), Arrival::Entrance),
            });
        }
        // Lazarus' entrance is the red portal on it.
        let &(quest, _) = self
            .dungeon
            .as_ref()?
            .quest_entrances
            .iter()
            .find(|&&(q, at)| at == square && q != QuestId::Lazarus && self.quests.in_game(q))?;
        Some((Area::Quest(QuestLevel::of(quest)?), Arrival::Entrance))
    }

    /// Is there a red portal on `square`?
    pub fn red_portal_at(&self, square: GridPos) -> bool {
        self.missiles
            .iter()
            .any(|m| m.kind == MissileKind::RedPortal && m.square == square)
    }

    /// Opens the red portals the Lazarus quest calls for here: on level 15
    /// once Cain has the Staff of Lazarus, in Lazarus' lair once he is
    /// dead.
    pub(super) fn open_red_portals(&mut self) {
        let lazarus = *self.quests.get(QuestId::Lazarus);
        let under_way = matches!(lazarus.status, Status::Active | Status::Done);
        let at = match self.area {
            Area::Dungeon(depth)
                if depth == QuestLevel::Lazarus.depth()
                    && under_way
                    && lazarus.step >= STAFF_GIVEN =>
            {
                self.dungeon.as_ref().and_then(|d| {
                    d.quest_entrances
                        .iter()
                        .find(|&&(q, _)| q == QuestId::Lazarus)
                        .map(|&(_, at)| at)
                })
            }
            Area::Quest(QuestLevel::Lazarus) if lazarus.status == Status::Done => {
                Some(QuestLevel::Lazarus.exit())
            }
            _ => None,
        };
        let Some(at) = at else {
            return;
        };
        if !self.red_portal_at(at) {
            let mut portal = Missile::new(MissileKind::RedPortal, Owner::Player, at, at, 0);
            portal.ticks_left = u32::MAX;
            self.missiles.push(portal);
        }
        let state = self.quests.get_mut(QuestId::Lazarus);
        if self.area == Area::Dungeon(QuestLevel::Lazarus.depth()) && state.step == STAFF_GIVEN {
            state.step = PORTAL_OPEN;
        }
    }

    /// Level 15's gate to Diablo: a sealed pentagram until Lazarus is
    /// dead, then open whenever the hero comes to the level (a level 15
    /// seen before keeps its sealed look until then).
    pub(super) fn open_gate(&mut self) {
        let diablo = self.quests.status(QuestId::Diablo);
        if self.area != Area::Dungeon(QuestLevel::Lazarus.depth())
            || !matches!(diablo, Status::Active | Status::Done)
        {
            return;
        }
        let Some((x, y)) = self.dungeon.as_ref().and_then(|d| d.gate) else {
            return;
        };
        if self.stairs.iter().any(|&(_, s)| s == Stairs::Down) {
            return;
        }
        self.open_map(((x, y), (x + 4, y + 4)));
        if let Some(dungeon) = &self.dungeon {
            self.stairs = dungeon.triggers(&self.map.level);
        }
    }

    /// Coming into a quest level starts some quests: King Leoric's (at
    /// step 1) and the Poisoned Water Supply (not in the log until Pepin
    /// tells of it).
    pub(super) fn enter_quest_level(&mut self) {
        let Area::Quest(q) = self.area else {
            return;
        };
        let state = self.quests.get_mut(q.quest());
        if state.status != Status::NotStarted {
            return;
        }
        match q {
            QuestLevel::SkeletonKing => {
                state.status = Status::Active;
                state.step = 1;
            }
            QuestLevel::PoisonedWater => state.status = Status::Active,
            QuestLevel::ChamberOfBone | QuestLevel::Lazarus => {}
        }
    }

    /// What happens on a quest level each tick: magic circles light up
    /// under the hero, the big circle in Lazarus' lair carries him to
    /// Lazarus, and the water clears once the Poisoned Water Supply's
    /// monsters are all dead.
    pub(super) fn tick_quest_level(&mut self) {
        let Area::Quest(q) = self.area else {
            return;
        };
        let heroes: Vec<GridPos> = self.heroes().map(|(_, p)| p.square()).collect();
        for o in &mut self.objects {
            if matches!(o.data().id.as_str(), "magic_circle_1" | "magic_circle_2") {
                o.frame = o.data().frame + u32::from(heroes.contains(&o.square));
            }
        }
        match q {
            QuestLevel::Lazarus => {
                self.near_lazarus();
                self.others_act(|world| {
                    world.near_lazarus();
                    None
                });
            }
            QuestLevel::PoisonedWater => self.purify_water(),
            _ => {}
        }
    }

    /// What the square the acting hero stands on does in Lazarus' lair.
    fn near_lazarus(&mut self) {
        match self.player.square() {
            LAZARUS_CIRCLE => self.big_circle(),
            // However the hero got there (by Teleport, say).
            LAZARUS_STAGE => self.open_way_to_lazarus(),
            _ => {}
        }
    }

    /// The hero stands on the big circle: once both books are read, it
    /// opens the way to Lazarus (the first time) and carries the hero onto
    /// his stage.
    fn big_circle(&mut self) {
        let books_read = self
            .objects
            .iter()
            .filter(|o| matches!(o.what, What::Quest(QuestThing::VileBook { .. })))
            .all(|o| o.used);
        if !books_read {
            return;
        }
        self.open_way_to_lazarus();
        self.carry_hero(LAZARUS_STAGE);
    }

    /// Opens the walls between Lazarus and his stage, the first time.
    fn open_way_to_lazarus(&mut self) {
        if self.quests.get(QuestId::Lazarus).step < WAY_OPEN {
            self.open_map(LAZARUS_CIRCLE_OPENS);
            self.quests.get_mut(QuestId::Lazarus).step = WAY_OPEN;
        }
    }

    /// Once no monster is left alive in the Poisoned Water Supply, its
    /// quest is done (and in the log) and the water turns clean.
    fn purify_water(&mut self) {
        if self.quests.status(QuestId::PoisonedWater) != Status::Active
            || self.monsters.values().any(|m| m.is_alive())
        {
            return;
        }
        let water = self.quests.get_mut(QuestId::PoisonedWater);
        water.status = Status::Done;
        water.in_log = true;
        self.tell_everyone(WorldEvent::PaletteChanged);
    }

    /// Moves the hero straight onto `square` (a magic circle or book
    /// carries them there), with the sound of a teleport: whatever they were
    /// doing stops.
    fn carry_hero(&mut self, square: GridPos) {
        self.player.jump_to(square);
        self.hear("teleport", Some(square));
        self.pickup_target = None;
        self.talk_target = None;
        self.attack_target = None;
        self.operate_target = None;
        self.seen_from = None;
        self.look_around();
    }

    /// A lever was pulled or a crucified skeleton broken: once every
    /// object of its group is, their part of the map opens.
    pub(super) fn switched(&mut self, index: usize) {
        let Some(switch) = self.objects[index].switch else {
            return;
        };
        let all = self
            .objects
            .iter()
            .filter(|o| o.switch.is_some_and(|s| s.group == switch.group))
            .all(|o| o.used);
        if all {
            self.open_map(switch.opens);
        }
    }

    /// The hero reads the Chamber of Bone's tome (object `index`): one more
    /// level of Guardian, the quest is done, and a guardian rises in front
    /// of the book.
    pub(super) fn read_bone_tome(&mut self, index: usize) -> Option<WorldEvent> {
        let book = &mut self.objects[index];
        if book.used {
            return None;
        }
        book.used = true;
        book.frame += 1;
        let (x, y) = book.square;
        let hero = &mut self.player.stats;
        let level = &mut hero.spell_levels[Spell::Guardian.index()];
        *level = (*level + 1).min(MAX_SPELL_LEVEL);
        self.quests.finish(QuestId::ChamberOfBone);
        let spot = (x - 2, y - 4);
        let mut guardian = Missile::new(MissileKind::Guardian, Owner::Player, spot, spot, 0);
        guardian.ticks_left = ((self.player.stats.level / 2).min(30) * 16).max(30) as u32;
        self.missiles.push(guardian);
        Some(WorldEvent::Message(BONE_TOME_MESSAGE))
    }

    /// The hero reads one of the books in Lazarus' lair (object `index`):
    /// only while standing on the small circle in front of it; it opens
    /// the tiles of `opens` and carries the hero to `to`.
    pub(super) fn read_vile_book(&mut self, index: usize, to: GridPos, opens: TileRect) {
        let book = &mut self.objects[index];
        let (x, y) = book.square;
        if book.used || self.player.square() != (x, y + 1) {
            return;
        }
        book.used = true;
        book.frame += 1;
        self.open_map(opens);
        self.carry_hero(to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dungeon::fixed;
    use crate::monster::MonsterId;
    use crate::quest::betrayer;
    use d1_formats::{Dun, PillarFlags};

    /// A map of `w` × `h` tiles of floor, with these objects (DUN numbers)
    /// and monsters (DUN numbers) on map squares.
    fn map(w: usize, h: usize, objects: &[(u16, GridPos)], monsters: &[(u16, GridPos)]) -> Dun {
        let layer = |things: &[(u16, GridPos)]| {
            let mut values = vec![0; 4 * w * h];
            for &(n, (x, y)) in things {
                values[y as usize * 2 * w + x as usize] = n;
            }
            values
        };
        Dun {
            width: w,
            height: h,
            tiles: vec![0; w * h],
            layers: vec![layer(&[]), layer(monsters), layer(objects)],
        }
    }

    /// Map square of grid square `(x, y)`.
    fn on_map((x, y): GridPos) -> GridPos {
        (x - 16, y - 16)
    }

    /// Quest level `q` on open floor built from `dun`, every quest in the
    /// game.
    fn level_of(q: QuestLevel, dun: &Dun) -> World {
        let dungeon = fixed::from_maps(q.theme(), q.depth(), (dun, dun), q.arrival(), 1, 0);
        let floor = || Level::filled(13, vec![PillarFlags(0); 600]);
        World::quest_level(q, dungeon, (floor(), floor()), &[], 9, &Quests::every())
    }

    fn run(world: &mut World, ticks: usize) -> Vec<WorldEvent> {
        (0..ticks).filter_map(|_| world.tick()).collect()
    }

    /// Where the teleports heard since last asked were.
    fn teleports(world: &mut World) -> Vec<Option<GridPos>> {
        let sounds = world.take_sounds().into_iter();
        sounds
            .filter(|s| s.file.ends_with("teleport.wav"))
            .map(|s| s.at)
            .collect()
    }

    fn object_at(world: &World, square: GridPos) -> usize {
        world.object_on(square).expect("an object there")
    }

    #[test]
    fn the_skeleton_kings_lair_has_its_king_and_opens_by_levers_and_skeletons() {
        let objects = [
            (1, on_map((64, 34))), // a lever
            (2, on_map((27, 37))), // the four crucified skeletons
            (3, on_map((46, 35))),
            (4, on_map((49, 53))),
            (2, on_map((27, 53))),
        ];
        let dun = map(37, 25, &objects, &[(11, on_map((40, 40)))]);
        let mut world = level_of(QuestLevel::SkeletonKing, &dun);
        world.arrived();
        assert_eq!(world.player.square(), (83, 44));
        assert_eq!(world.quests.status(QuestId::KingLeoric), Status::Active);
        assert!(!world.quests.get(QuestId::KingLeoric).in_log);
        let names: Vec<&str> = world
            .monsters
            .values()
            .map(|m| m.data().id.as_str())
            .collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&"skeleton_king"));
        let king = world
            .monsters
            .values()
            .find(|m| m.unique.is_some())
            .unwrap();
        assert_eq!(king.square, (35, 47));
        // The lever opens its room.
        let lever = object_at(&world, (64, 34));
        assert_eq!(world.objects[lever].name().as_deref(), Some("Lever"));
        world.player.jump_to((65, 35));
        world.operate(lever);
        run(&mut world, 2);
        assert!(world.objects[lever].used);
        assert_eq!(world.objects[lever].frame, 2, "pulled");
        // The skeletons open the big room only once all four are broken.
        let cruxes: Vec<usize> = [(27, 37), (46, 35), (49, 53), (27, 53)]
            .map(|p| object_at(&world, p))
            .to_vec();
        for (n, &crux) in cruxes.iter().enumerate() {
            let at = world.objects[crux].square;
            world.break_object_at(at);
            assert!(world.objects[crux].used, "skeleton {n}");
        }
        assert!(world.objects.iter().all(|o| o.switch.is_none() || o.used));
        // The way back up.
        assert_eq!(
            world.way_out((82, 42)),
            Some((
                Area::Dungeon(3),
                Arrival::BackFrom(QuestLevel::SkeletonKing)
            ))
        );
    }

    #[test]
    fn a_group_opens_the_map_only_when_all_its_members_are_used() {
        let objects = [(51, on_map((37, 30))), (51, on_map((37, 46)))];
        let mut dun = map(32, 18, &objects, &[]);
        // The opened map has a different tile in each lever's room.
        let mut opened = dun.clone();
        opened.tiles[18] = 5; // tile (18, 0): lever 1's part
        opened.tiles[14] = 6; // tile (14, 0): lever 2's part
        dun.tiles[0] = 1;
        let q = QuestLevel::ChamberOfBone;
        let dungeon = fixed::from_maps(q.theme(), q.depth(), (&dun, &opened), q.arrival(), 1, 0);
        let floor = || Level::filled(13, vec![PillarFlags(0); 600]);
        let mut world =
            World::quest_level(q, dungeon, (floor(), floor()), &[], 9, &Quests::every());
        let tiles = |w: &World| {
            let d = w.dungeon.as_ref().unwrap();
            (d.tiles.get(18, 0), d.tiles.get(14, 0))
        };
        assert_eq!(tiles(&world), (3, 3));
        let first = object_at(&world, (37, 30));
        world.objects[first].use_it(6, true, true);
        world.switched(first);
        assert_eq!(tiles(&world), (5, 3), "each skull lever opens its own part");
        let second = object_at(&world, (37, 46));
        world.objects[second].use_it(6, true, true);
        world.switched(second);
        assert_eq!(tiles(&world), (5, 6));
    }

    #[test]
    fn the_bone_tome_teaches_guardian_and_finishes_the_quest() {
        let dun = map(32, 18, &[(14, on_map(BONE_TOME))], &[]);
        let mut world = level_of(QuestLevel::ChamberOfBone, &dun);
        world.quests.start(QuestId::ChamberOfBone);
        let tome = object_at(&world, BONE_TOME);
        assert_eq!(world.objects[tome].name().as_deref(), Some("Ancient Tome"));
        let before = world.player.stats.spell_levels[Spell::Guardian.index()];
        world.player.jump_to((24, 38));
        world.operate(tome);
        let events = run(&mut world, 3);
        assert!(events.contains(&WorldEvent::Message(BONE_TOME_MESSAGE)));
        assert_eq!(
            world.player.stats.spell_levels[Spell::Guardian.index()],
            before + 1
        );
        assert_eq!(world.quests.status(QuestId::ChamberOfBone), Status::Done);
        assert!(
            world
                .missiles
                .iter()
                .any(|m| m.kind == MissileKind::Guardian && m.square == (21, 33))
        );
        assert!(world.objects[tome].name().is_none(), "read once");
    }

    #[test]
    fn the_water_clears_once_every_monster_is_dead() {
        let dun = map(19, 37, &[], &[(15, on_map((40, 40)))]);
        let mut world = level_of(QuestLevel::PoisonedWater, &dun);
        world.arrived();
        assert_eq!(world.quests.status(QuestId::PoisonedWater), Status::Active);
        run(&mut world, 3);
        assert_eq!(world.quests.status(QuestId::PoisonedWater), Status::Active);
        let ids: Vec<MonsterId> = world.monsters.iter().map(|(id, _)| id).collect();
        for id in ids {
            world.kill_monster(id, true);
        }
        let events = run(&mut world, 3);
        assert!(events.contains(&WorldEvent::PaletteChanged));
        let water = world.quests.get(QuestId::PoisonedWater);
        assert_eq!(water.status, Status::Done);
        assert!(water.in_log);
        assert_eq!(world.quests.get(QuestId::PoisonedWater).step, 0);
    }

    #[test]
    fn lazarus_books_and_the_big_circle_lead_to_him() {
        let objects = [
            (37, on_map(LAZARUS_CIRCLE)),
            (14, on_map((26, 45))),
            (37, on_map((26, 46))),
            (14, on_map((45, 46))),
            (37, on_map((45, 47))),
            (36, on_map(LAZARUS_STAGE)),
        ];
        let dun = map(21, 23, &objects, &[]);
        let mut world = level_of(QuestLevel::Lazarus, &dun);
        world.quests.start(QuestId::Lazarus);
        world.quests.get_mut(QuestId::Lazarus).step = PORTAL_OPEN;
        world.arrived();
        assert_eq!(world.player.square(), LAZARUS_CIRCLE);
        let lazarus = world
            .monsters
            .values()
            .find(|m| m.square == (32, 46))
            .expect("Lazarus on his square");
        assert!(lazarus.unique.is_some());
        assert_eq!(world.monsters.len(), 3, "Lazarus, Red Vex, Black Jade");
        // The circle under the hero lights up; nothing happens yet.
        run(&mut world, 1);
        let circle = object_at(&world, LAZARUS_CIRCLE);
        assert_eq!(world.objects[circle].frame, 4);
        assert_eq!(world.player.square(), LAZARUS_CIRCLE);
        // A book does nothing unless the hero stands on its circle.
        let book = object_at(&world, (26, 45));
        assert_eq!(
            world.objects[book].name().as_deref(),
            Some("Book of Vileness")
        );
        world.player.jump_to((25, 45));
        world.operate(book);
        run(&mut world, 2);
        assert!(!world.objects[book].used);
        world.player.jump_to((26, 46));
        world.take_sounds();
        world.operate(book);
        run(&mut world, 2);
        assert!(world.objects[book].used);
        assert_eq!(teleports(&mut world), [Some((27, 29))]);
        assert_eq!(world.player.square(), (27, 29), "carried away");
        let other = object_at(&world, (45, 46));
        world.player.jump_to((45, 47));
        world.operate(other);
        run(&mut world, 2);
        assert_eq!(world.player.square(), (43, 29));
        assert_eq!(teleports(&mut world), [Some((43, 29))]);
        // Now the big circle opens the way and carries the hero to Lazarus.
        world.player.jump_to(LAZARUS_CIRCLE);
        run(&mut world, 1);
        assert_eq!(world.player.square(), LAZARUS_STAGE);
        assert_eq!(teleports(&mut world), [Some(LAZARUS_STAGE)]);
        assert_eq!(world.quests.get(QuestId::Lazarus).step, WAY_OPEN);
        assert!(world.way_out(QuestLevel::Lazarus.exit()).is_none());
        // Once Lazarus is dead, a red portal leads back to level 15.
        let id = world
            .monsters
            .iter()
            .find(|(_, m)| m.square == (32, 46))
            .map(|(id, _)| id)
            .unwrap();
        world.kill_monster(id, true);
        assert_eq!(world.quests.get(QuestId::Lazarus).step, betrayer::DEAD);
        assert!(world.red_portal_at(QuestLevel::Lazarus.exit()));
        assert_eq!(
            world.way_out(QuestLevel::Lazarus.exit()),
            Some((Area::Dungeon(15), Arrival::BackFrom(QuestLevel::Lazarus)))
        );
    }

    #[test]
    fn level_15_gets_its_red_portal_once_cain_has_the_staff() {
        let level = Level::filled(13, vec![PillarFlags(0); 600]);
        let mut world = World::town(level, Vec::new(), (60, 60), 3);
        world.area = Area::Dungeon(15);
        world.quests = Quests::every();
        let mut dungeon = crate::dungeon::generate(15, 1);
        dungeon.quest_entrances = vec![(QuestId::Lazarus, (50, 50))];
        world.dungeon = Some(dungeon);
        world.arrived();
        assert!(
            !world.red_portal_at((50, 50)),
            "not before Cain has the staff"
        );
        assert_eq!(world.way_out((50, 50)), None);
        world.quests.start(QuestId::Lazarus);
        world.quests.get_mut(QuestId::Lazarus).step = STAFF_GIVEN;
        world.return_to(Arrival::Start);
        world.arrived();
        assert!(world.red_portal_at((50, 50)));
        assert_eq!(world.quests.get(QuestId::Lazarus).step, PORTAL_OPEN);
        assert_eq!(
            world.way_out((50, 50)),
            Some((Area::Quest(QuestLevel::Lazarus), Arrival::Entrance))
        );
        // Coming back through it, the hero steps out one square south.
        world.return_to(Arrival::BackFrom(QuestLevel::Lazarus));
        assert_eq!(world.player.square(), (51, 51));
        assert_eq!(world.missiles.len(), 1, "one portal, kept");
    }

    #[test]
    fn quest_entrances_lead_to_their_levels() {
        let level = Level::filled(13, vec![PillarFlags(0); 600]);
        let mut world = World::town(level, Vec::new(), (60, 60), 3);
        world.area = Area::Dungeon(3);
        world.quests = Quests::every();
        let mut dungeon = crate::dungeon::generate(3, 1);
        dungeon.quest_entrances = vec![(QuestId::KingLeoric, (40, 40))];
        world.dungeon = Some(dungeon);
        assert_eq!(
            world.way_out((40, 40)),
            Some((Area::Quest(QuestLevel::SkeletonKing), Arrival::Entrance))
        );
        world.return_to(Arrival::BackFrom(QuestLevel::SkeletonKing));
        assert_eq!(world.player.square(), (41, 40), "one square south-east");
        world.quests.get_mut(QuestId::KingLeoric).status = Status::NotInGame;
        assert_eq!(world.way_out((40, 40)), None);
    }
}
