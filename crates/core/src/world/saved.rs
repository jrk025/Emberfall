//! An area as it goes into a save and comes back (see
//! `docs/save-format.md`). The level itself isn't saved: the game's seed
//! makes it again, and only what has changed on it is kept.

use serde::{Deserialize, Serialize};

use super::{Area, Arrival, World};
use crate::arena::Arena;
use crate::automap::Automap;
use crate::character::Character;
use crate::direction::Direction;
use crate::dungeon::DUN_SIZE;
use crate::floor::FloorItem;
use crate::level::{GRID_SIZE, GridPos};
use crate::missile::Missile;
use crate::monster::{Corpse, Monster};
use crate::object::Object;
use crate::player::Player;
use crate::quest::{QuestId, Quests, Status};
use crate::rng::Rng;
use crate::save::{Drawing, names};

/// What is kept of an area.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedArea {
    /// Which area it is.
    pub area: Area,
    /// How the hunt for Diablo stood when the area was made: level 15's
    /// gate depends on it.
    made_with_diablo: Status,
    /// Dice for what happens next.
    rng: Rng,
    #[serde(default)]
    infravision: u32,
    /// The middle of Zhar's library.
    #[serde(default)]
    library: Option<GridPos>,
    #[serde(with = "names::monster::list")]
    kinds: Vec<usize>,
    monsters: Arena<Monster>,
    corpses: Vec<Corpse>,
    missiles: Vec<Missile>,
    items: Vec<FloorItem>,
    objects: Vec<Object>,
    /// Tiles that aren't as the level was made.
    tiles: Vec<(GridPos, u8)>,
    /// Pillars that aren't as the level was made: which pillar and which
    /// special sprite is there now.
    pillars: Vec<(GridPos, u16, u8)>,
    /// The pillars the hero has seen.
    explored: Drawing,
    /// The tiles on the automap.
    map: Drawing,
}

impl World {
    /// True if the game can be saved now: not while the hero is dying or
    /// Diablo's end plays out.
    pub fn can_be_saved(&self) -> bool {
        !self.player.is_down() && self.ending.is_none()
    }

    /// What has to be kept of this area. The hero and the quests are saved
    /// once for all areas.
    pub fn save(&self) -> SavedArea {
        let tiles = match (&self.dungeon, &self.made.tiles) {
            (Some(dungeon), Some(before)) => dungeon.tiles.changes_since(before),
            _ => Vec::new(),
        };
        let map = self.automap.as_ref().map_or(&[][..], Automap::explored);
        SavedArea {
            area: self.area,
            made_with_diablo: self.made.diablo,
            rng: self.rng.clone(),
            infravision: self.infravision,
            library: self.library,
            kinds: self.kinds.clone(),
            monsters: self.monsters.clone(),
            corpses: self.corpses.clone(),
            missiles: self.missiles.clone(),
            items: self.items.clone(),
            objects: self.objects.clone(),
            tiles,
            pillars: self.map.level.changes_since(&self.made.level),
            explored: Drawing::of(self.vision.explored(), GRID_SIZE),
            map: Drawing::of(map, DUN_SIZE as usize),
        }
    }

    /// Puts `hero` on `square` (or the nearest free one), facing `facing`.
    pub fn put_hero(&mut self, hero: Character, square: GridPos, facing: Direction) {
        self.player = Player::new(self.nearest_free(square));
        self.player.turn_to(facing);
        self.player.stats = hero;
        // Whatever the hero was up to is forgotten.
        self.pending_cast = None;
        self.invincible = 0;
        self.pickup_target = None;
        self.talk_target = None;
        self.attack_target = None;
        self.operate_target = None;
        self.disarming = false;
        self.seen_from = None;
        self.look_around();
    }

    /// Notes again which squares the monsters take.
    pub(super) fn refresh_monster_squares(&mut self) {
        self.map.monster_at.fill(None);
        for (id, m) in self.monsters.iter() {
            self.map.move_monster(id, &[], &m.squares());
        }
    }

    /// Makes the area `saved` was taken from again, in the game with `seed`
    /// whose quests stand as `quests`. The hero is the caller's to put
    /// there ([`World::put_hero`]).
    pub fn restore(
        assets: &mut d1_assets::Assets,
        saved: SavedArea,
        seed: u64,
        quests: &Quests,
    ) -> d1_assets::Result<World> {
        // Make the area anew, then put everything as it was.
        let mut then = quests.clone();
        then.get_mut(QuestId::Diablo).status = saved.made_with_diablo;
        let mut world = World::load_with(assets, saved.area, Arrival::Start, seed, &then)?;
        world.quests = quests.clone();
        world.rng = saved.rng;
        world.infravision = saved.infravision;
        world.library = saved.library;
        world.kinds = saved.kinds;
        world.corpses = saved.corpses;
        world.missiles = saved.missiles;
        world.items = saved.items;
        world.objects = saved.objects;
        // A town saved before there was a stash gets one.
        if world.area == Area::Town {
            world.add_stash();
        }
        // Coming to a level for the first time is over.
        world.greeting = None;
        world.news = None;
        world.sounds.clear();

        world.map.level = world.made.level.clone();
        world.map.level.change(&saved.pillars);
        if let (Some(dungeon), Some(tiles)) = (&mut world.dungeon, &world.made.tiles) {
            dungeon.tiles = tiles.clone();
            for ((x, y), tile) in saved.tiles {
                dungeon.tiles.set(x, y, tile);
            }
            let mut automap = Automap::new(&dungeon.tiles, &world.map_looks);
            let size = DUN_SIZE as usize;
            automap.set_explored(saved.map.cells(size, size));
            world.automap = Some(automap);
            // Opening the gate to Diablo makes new stairs.
            if matches!(world.area, Area::Dungeon(_)) {
                world.stairs = dungeon.triggers(&world.map.level);
            }
        }
        world
            .vision
            .set_explored(saved.explored.cells(GRID_SIZE, GRID_SIZE));

        world.monsters = saved.monsters;
        world.refresh_monster_squares();
        world.refresh_object_squares();
        // (Games saved by early versions have it closed.)
        world.open_hideout();
        world.show_ways();
        Ok(world)
    }
}
