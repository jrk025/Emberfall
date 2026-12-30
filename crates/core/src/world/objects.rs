//! The world's side of dungeon objects: placing them when a level is made,
//! finding the one under a click, walking up and using it, and carrying out
//! what using or breaking it leads to. The rules are in [`crate::object`]
//! and [`crate::shrine`].

use super::{Area, HeroLine, Reading, WalkMap, World, WorldEvent};
use crate::character::Class;
use crate::character::{POINT, Stat};
use crate::direction::Direction;
use crate::dungeon::doors;
use crate::dungeon::{DIABLO_DEPTH, Theme, TileGrid, tile_to_pillar};
use crate::item::{Item, Making, rnd};
use crate::item_data;
use crate::level::{GRID_SIZE, GridPos};
use crate::missile::{Kind, Missile, Owner};
use crate::monster::{ALERT_TICKS, Mode, Monster, distance};
use crate::monster_data::monster_kinds;
use crate::object::{
    self, Object, Outcome, Placing, QuestPlaces, QuestThing, ShrineKind, Switch, TileRect, What,
    object_item,
};
use crate::path::Terrain;
use crate::quest::{QuestId, Status, mushroom};
use crate::rng::Rng;
use crate::shrine::{self, ShrineEffect};
use crate::spell::{Spell, scale};

/// Where the stash stands in town: on the town square, between Ogden's
/// tavern and the fountain (the owner chose the place).
const STASH_NEAR: GridPos = (57, 67);

impl World {
    /// Places the level's objects (after its monsters): squares with a
    /// monster, the stairs and `start` stay free.
    pub(super) fn place_level_objects(&mut self, start: GridPos) {
        let Some(dungeon) = self.dungeon.as_ref() else {
            return;
        };
        // Level 16 has only its chambers' skull levers.
        if dungeon.depth == DIABLO_DEPTH {
            let (theme, depth) = (dungeon.theme, dungeon.depth);
            let switches = dungeon.switches.clone();
            self.objects = object::place_map_objects(
                &mut self.map.level,
                theme,
                depth,
                &dungeon.map_objects,
                &mut self.rng,
            );
            for (square, group, opens) in switches {
                if let Some(o) = self.objects.iter_mut().find(|o| o.square == square) {
                    o.switch = Some(Switch { group, opens });
                }
            }
            self.refresh_object_squares();
            return;
        }
        let size = GRID_SIZE as i32;
        let mut taken = vec![false; GRID_SIZE * GRID_SIZE];
        for y in 0..size {
            for x in 0..size {
                let p = (x, y);
                if self.map.monster_on(p).is_some() || p == start || self.stairs_at(p).is_some() {
                    taken[(y * size + x) as usize] = true;
                }
            }
        }
        // Keep the squares next to the stairs free too, so arriving is
        // never blocked.
        for &(p, _) in &self.stairs {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if let Some(i) = WalkMap::index((p.0 + dx, p.1 + dy)) {
                        taken[i] = true;
                    }
                }
            }
        }
        let is_taken = |p: GridPos| WalkMap::index(p).is_none_or(|i| taken[i]);
        let tiles = dungeon.tiles.clone();
        let quests = QuestPlaces {
            here: QuestId::ALL
                .into_iter()
                .filter(|&q| self.quests.on_level(q, dungeon.depth))
                .collect(),
            set_piece: dungeon
                .set_piece
                .map(|(_, at)| (at, dungeon.set_piece_size)),
            map_objects: dungeon.map_objects.clone(),
            water_entrance: dungeon
                .quest_entrances
                .iter()
                .find(|&&(q, _)| q == QuestId::PoisonedWater)
                .map(|&(_, at)| at),
            library: self.library,
            tale: self.quests.tale,
        };
        let mut placing = Placing {
            level: &mut self.map.level,
            tiles: &tiles,
            theme: dungeon.theme,
            depth: dungeon.depth,
            taken: &is_taken,
            quests: &quests,
        };
        self.objects = object::place_objects(&mut placing, &mut self.rng);
        self.refresh_object_squares();
    }

    /// Marks the squares solid objects stand on as blocked for walking.
    pub(super) fn refresh_object_squares(&mut self) {
        self.map.object_blocked.fill(false);
        for o in &self.objects {
            if o.is_solid() {
                for square in o.squares() {
                    if let Some(i) = WalkMap::index(square) {
                        self.map.object_blocked[i] = true;
                    }
                }
            }
        }
    }

    /// The object on `square` (any of its squares), by index into
    /// [`World::objects`].
    pub fn object_on(&self, square: GridPos) -> Option<usize> {
        self.objects.iter().position(|o| o.is_on(square))
    }

    /// Whether the player can see an object on `square`. In town all is
    /// known. A closed door is also seen with the floor beside it: a wall
    /// straight ahead never counts as visible itself (see `Vision::look`).
    pub fn sees_object(&self, square: GridPos) -> bool {
        let (x, y) = square;
        self.area == Area::Town
            || self.vision.is_visible(square)
            || self.map.level.flags(square).blocks_light()
                && [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]
                    .into_iter()
                    .any(|p| !self.map.level.flags(p).blocks_light() && self.vision.is_visible(p))
    }

    /// The object a click on `square` is aimed at, the original's way:
    /// first one just in front whose picture sticks up over the square,
    /// then one on the square itself, then one diagonally in front. Only
    /// objects that can be used and that the player can see count (in
    /// town, where all is known, every one).
    pub fn object_at_click(&self, square: GridPos, right_half: bool) -> Option<usize> {
        let (x, y) = square;
        let side = if right_half { (x + 1, y) } else { (x, y + 1) };
        let usable = |p: GridPos, bit: u8| {
            let i = self.objects.iter().position(|o| o.square == p)?;
            let o = &self.objects[i];
            (o.can_use() && o.data().select & bit != 0 && self.sees_object(p)).then_some(i)
        };
        usable((x + 1, y + 1), 2)
            .or_else(|| usable((x, y), 1))
            .or_else(|| usable(side, 2))
    }

    /// Puts the stash in town, on the free square nearest [`STASH_NEAR`]
    /// with most squares around it free. A stash from an older save is
    /// moved there (and shut, in case it was saved open). A hero loaded
    /// onto that square is put beside it ([`World::put_hero`]).
    pub(super) fn add_stash(&mut self) {
        let kind = crate::object_data::object("stash");
        self.objects.retain(|o| o.kind != kind);
        // Its old square is free again before the new one is picked.
        self.refresh_object_squares();
        // Free, with most squares around it free too (not in a lane).
        let open = |p: GridPos| {
            let around = (-1..=1)
                .flat_map(|dy| (-1..=1).map(move |dx| (p.0 + dx, p.1 + dy)))
                .filter(|&q| q != p && self.map.walkable(q))
                .count();
            self.map.walkable(p) && around >= 6 && p != super::TOWN_START
        };
        let spot = (0..8).find_map(|r: i32| {
            (-r..=r)
                .flat_map(|dy| (-r..=r).map(move |dx| (dx, dy)))
                .filter(|&(dx, dy)| dx.abs().max(dy.abs()) == r)
                .map(|(dx, dy)| (STASH_NEAR.0 + dx, STASH_NEAR.1 + dy))
                .find(|&p| open(p))
        });
        let Some(square) = spot else {
            return;
        };
        // Its own dice, so the town's are not changed by it.
        let stash = Object::new(kind, square, 0, &mut Rng::new(0));
        self.objects.push(stash);
        self.refresh_object_squares();
    }

    /// Walk up to object `index` and use it (or break it, for barrels).
    /// In town only the stash can be used.
    pub fn operate(&mut self, index: usize) {
        let Some(o) = self.objects.get(index) else {
            return;
        };
        if self.player.is_down() || self.area == Area::Town && o.what != What::Stash {
            return;
        }
        let square = o.square;
        self.pickup_target = None;
        self.talk_target = None;
        self.attack_target = None;
        self.operate_target = Some(index);
        self.disarming = false;
        if distance(self.player.square(), square) > 1 || !self.player.is_free() {
            self.player.go_to(square, true);
        }
    }

    /// Next to the object the player went for: break it with a swing, or
    /// use it.
    pub(super) fn reach_object(&mut self) -> Option<WorldEvent> {
        let index = self.operate_target?;
        if !self.player.is_free() {
            return None;
        }
        self.operate_target = None;
        let disarm = std::mem::take(&mut self.disarming);
        let square = self.objects.get(index)?.square;
        let at = self.player.square();
        if distance(at, square) > 1 {
            return None; // couldn't get there
        }
        if disarm {
            self.try_disarm(index);
        }
        if self.objects[index].is_breakable() {
            if let Some(dir) = Direction::toward(at, square) {
                self.player.strike(dir);
            }
            return None;
        }
        self.player.face(square);
        self.use_object(index)
    }

    /// Trap Disarm on object `index`: it works if d100 (0–99) is at most
    /// 2 × Dexterity − 5 × the dungeon level; the trap is then gone.
    fn try_disarm(&mut self, index: usize) {
        if self.objects[index].trap.is_none() {
            return;
        }
        let dexterity = self.player.stats.stat(Stat::Dexterity);
        let chance = 2 * dexterity - 5 * i32::from(self.depth());
        if rnd(&mut self.rng, 100) <= chance {
            self.objects[index].trap = None;
        }
    }

    /// Uses object `index` and carries out what follows.
    fn use_object(&mut self, index: usize) -> Option<WorldEvent> {
        if self.objects[index].what == What::Stash {
            self.object_sound(index);
            return Some(WorldEvent::OpenStash);
        }
        let depth = self.depth();
        let hero = &self.player.stats;
        let life_full = hero.life >= hero.max_life;
        let mana_full = hero.mana >= hero.max_mana;
        let first_use = !self.objects[index].used;
        let outcomes = self.objects[index].use_it(depth, life_full, mana_full);
        if first_use || !outcomes.is_empty() {
            self.object_sound(index);
        }
        let mut news = None;
        for outcome in outcomes {
            if let Some(n) = self.carry_out_object(index, outcome) {
                news = Some(n);
            }
        }
        news
    }

    /// A blow or a missile lands on `square`: a barrel or crucified
    /// skeleton there breaks. Returns true if something broke.
    pub(super) fn break_object_at(&mut self, square: GridPos) -> bool {
        let Some(index) = self.object_on(square) else {
            return false;
        };
        if !self.objects[index].is_breakable() {
            return false;
        }
        let outcomes = self.objects[index].smash();
        self.object_sound(index);
        self.refresh_object_squares();
        for outcome in outcomes {
            self.carry_out_object(index, outcome);
        }
        true
    }

    /// Carries out one outcome of using or breaking object `index`.
    fn carry_out_object(&mut self, index: usize, outcome: Outcome) -> Option<WorldEvent> {
        let at = self.objects[index].square;
        let depth = self.depth();
        match outcome {
            Outcome::Drop(pick) => {
                let seed = u64::from(self.rng.next_u32()) ^ self.objects[index].seed;
                let mut dice = self.rng.others(seed);
                let found = &mut self.player.stats.found_uniques;
                let mut item = object_item(pick, (depth, self.quests.difficulty), found, &mut dice);
                // The MORE GOLD rule counts for chests and barrels too.
                if self.quests.rules.more_gold && item.is_gold() {
                    item.set_gold(2 * item.value);
                }
                let _ = self.drop_item(item, at);
            }
            Outcome::Skeleton => self.raise_skeleton(at),
            Outcome::Explode => self.explode(at),
            Outcome::Trap(trap) => {
                // It shoots at the object, or at the hero if he's next to it.
                let player = self.player.square();
                let target = if distance(player, at) <= 1 {
                    player
                } else {
                    at
                };
                self.trap_fires(trap.shot, trap.from, target);
            }
            Outcome::HealPoint => {
                let hero = &mut self.player.stats;
                hero.life = (hero.life + POINT).min(hero.max_life);
            }
            Outcome::ManaPoint => {
                let hero = &mut self.player.stats;
                hero.mana = (hero.mana + POINT).min(hero.max_mana);
            }
            Outcome::Infravision => {
                // The spell at level 2 × the theme number.
                let level = 2 * theme_number(Theme::of_depth(depth));
                self.infravision = self.infravision.max(scale(1584, level) as u32);
            }
            Outcome::StatSwap { down, up } => {
                let hero = &mut self.player.stats;
                hero.change_base_stat(Stat::ALL[usize::from(down)], -1);
                hero.change_base_stat(Stat::ALL[usize::from(up)], 1);
            }
            Outcome::Shrine(kind) => return self.shrine(index, kind),
            Outcome::RandomShrine => {
                let mut dice = self.rng.others(self.objects[index].seed);
                let kind = shrine::random_effect(depth, &mut dice);
                return self.shrine(index, kind);
            }
            Outcome::DoorMoved => self.toggle_door(index),
            Outcome::Quest(thing) => return self.quest_object(index, thing),
            Outcome::Switched => self.switched(index),
        }
        None
    }

    /// A quest object was used (see "Quest objects" in
    /// `docs/mechanics/quests.md`).
    fn quest_object(&mut self, index: usize, thing: QuestThing) -> Option<WorldEvent> {
        let at = self.objects[index].square;
        let first_use = !self.objects[index].used;
        let base_frame = self.objects[index].data().frame;
        match thing {
            QuestThing::Book { quest, opens } => {
                if first_use {
                    self.quests.start(quest);
                    let book = &mut self.objects[index];
                    book.used = true;
                    book.frame = base_frame + 1; // open
                    if let Some(rect) = opens {
                        self.open_map(rect);
                    }
                    match quest {
                        QuestId::HallsOfTheBlind => self.quest_drop("optic_amulet", (5, 5)),
                        QuestId::Valor => self.quest_drop("blood_stone", (9, 17)),
                        _ => {}
                    }
                }
                Some(WorldEvent::Read(Reading::Quest(quest)))
            }
            QuestThing::StoryBook { tale } => {
                self.objects[index].frame = 6 - 2 * u32::from(tale); // open
                let depth = self.depth();
                Some(WorldEvent::Read(Reading::Story { tale, depth }))
            }
            QuestThing::CryptBook { page } => self.crypt_book(index, page),
            QuestThing::NaKrulLever => {
                self.objects[index].used = true;
                self.objects[index].frame = 2;
                self.free_na_krul(false);
                None
            }
            QuestThing::Pedestal { stones } => {
                if stones >= 3 || !self.take_carried("blood_stone") {
                    return None;
                }
                let stones = stones + 1;
                let pedestal = &mut self.objects[index];
                pedestal.what = What::Quest(QuestThing::Pedestal { stones });
                pedestal.frame += 1;
                // Each stone opens a part of the set piece and shows where
                // the next one is; the third opens the rest.
                let ((x, y), (w, h)) = self
                    .dungeon
                    .as_ref()
                    .and_then(|d| Some((d.set_piece?.1, d.set_piece_size)))
                    .unwrap_or_default();
                let (opens, drop, offset) = match stones {
                    1 => (((x, y + 3), (x + 2, y + 7)), "blood_stone", (3, 10)),
                    2 => (((x + 6, y + 3), (x + w, y + 7)), "blood_stone", (15, 10)),
                    _ => (((x, y), (x + w, y + h)), "arkaines_valor", (9, 3)),
                };
                self.open_map(opens);
                self.quest_drop(drop, offset);
                if stones == 3 {
                    // Picking up the armor finishes the quest.
                    self.objects[index].used = true;
                }
                None
            }
            QuestThing::Holder(item) => {
                if !first_use {
                    return None;
                }
                let (ready, not_yet, opened_frames) = match item {
                    // After Snotspill sent the hero for it.
                    "tavern_sign" => (
                        self.quests.get(QuestId::OgdensSign).step >= 2,
                        HeroLine::CantOpenYet,
                        2,
                    ),
                    "black_mushroom" => (
                        self.quests.status(QuestId::BlackMushroom) == Status::Active,
                        HeroLine::CantUseYet,
                        1,
                    ),
                    // The rock just lies on its stand.
                    "magic_rock" => (true, HeroLine::CantUseYet, 0),
                    _ => (true, HeroLine::CantUseYet, 1),
                };
                if !ready {
                    return Some(WorldEvent::HeroSays(not_yet));
                }
                let holder = &mut self.objects[index];
                holder.used = true;
                holder.frame += opened_frames;
                let mut dice = self.rng.others(holder.seed);
                let level = i32::from(self.depth());
                let drop = self.fitting_reward(Item::quest_item(item, &mut dice), level);
                let _ = self.drop_item(drop, at);
                if item == "black_mushroom" {
                    self.quests.get_mut(QuestId::BlackMushroom).step = mushroom::MUSHROOM_OUT;
                }
                None
            }
            QuestThing::BoneTome => self.read_bone_tome(index),
            QuestThing::VileBook { to, opens } => {
                self.read_vile_book(index, to, opens);
                None
            }
            QuestThing::SlainHero => {
                if !first_use {
                    return None;
                }
                self.objects[index].used = true;
                let mut dice = self.rng.others(self.objects[index].seed);
                let item = self.slain_heros_item(&mut dice);
                let _ = self.drop_item(item, at);
                Some(WorldEvent::HeroSays(HeroLine::RestInPeace))
            }
        }
    }

    /// What the slain hero on level 9 leaves for the hero's class: magic
    /// armor, a magic bow or a book of Lightning.
    fn slain_heros_item(&mut self, dice: &mut Rng) -> Item {
        let level = 2 * i32::from(self.depth());
        let making = Making {
            level,
            unique_chance: 1,
            good_only: true,
        };
        let found = &mut self.player.stats.found_uniques;
        match self.player.stats.class.class {
            Class::Warrior => Item::make(item_data::base("breast_plate"), making, found, dice),
            Class::Rogue => Item::make(item_data::base("long_battle_bow"), making, found, dice),
            Class::Sorcerer => Item::spell_book("lightning", dice),
            Class::Monk => Item::make(item_data::base("war_staff"), making, found, dice),
        }
    }

    /// Drops quest item `id` on the square `offset` squares from the set
    /// piece's top-left square (or the nearest free one; next to the hero
    /// without a set piece).
    fn quest_drop(&mut self, id: &str, offset: GridPos) {
        let square = self
            .dungeon
            .as_ref()
            .and_then(|d| d.set_piece_square(offset))
            .unwrap_or(self.player.square());
        let mut dice = self.rng.split();
        let item = Item::quest_item(id, &mut dice);
        let item = self.fitting_reward(item, i32::from(self.depth()));
        if item.data().id != id {
            // Nobody could tell that this one finishes the quest once it is
            // picked up, so the quest is over now.
            match id {
                "optic_amulet" => self.quests.finish(QuestId::HallsOfTheBlind),
                "arkaines_valor" => self.quests.finish(QuestId::Valor),
                _ => {}
            }
        }
        let _ = self.drop_item(item, square);
    }

    /// Takes one item of base `id` from the hero's pack. False if there's
    /// none.
    pub(super) fn take_carried(&mut self, id: &str) -> bool {
        let base = item_data::base(id);
        let inventory = &mut self.player.stats.inventory;
        match inventory.grid().iter().position(|g| g.item.base == base) {
            Some(i) => {
                inventory.take_from_grid(i);
                true
            }
            None => false,
        }
    }

    /// A quest event changes the tiles of `rect` (see
    /// [`World::change_tiles`]) while the hero is there.
    pub(super) fn open_map(&mut self, rect: TileRect) {
        self.change_tiles(rect);
        // What the heroes see changes.
        self.see_anew();
    }

    /// Changes the tiles of `rect` to how a quest event leaves them
    /// (opening a sealed room): the pillars, the automap and any doors that
    /// appear. Doors that were there stay open or shut as they were.
    pub(super) fn change_tiles(&mut self, ((x1, y1), (x2, y2)): TileRect) {
        let (Some(dungeon), Some(opened)) = (self.dungeon.as_mut(), self.opened.as_ref()) else {
            return;
        };
        let theme = dungeon.theme;
        let (left, top) = tile_to_pillar(x1, y1);
        let (right, bottom) = tile_to_pillar(x2 + 1, y2 + 1);
        let inside = |(x, y): GridPos| (left..right).contains(&x) && (top..bottom).contains(&y);
        // New tiles come with their doors shut. So the doors there (or with
        // their frames there) are shut first, and the open ones opened
        // again at the end.
        let mut old_doors = Vec::new();
        for (i, o) in self.objects.iter_mut().enumerate() {
            if let Some(door) = o.as_door()
                && (inside(door.pos) || inside(doors::frame_square(door)))
            {
                let was_open = matches!(o.what, What::Door(d) if d.open);
                o.close_door(&mut self.map.level);
                old_doors.push((i, was_open));
            }
        }
        for ty in y1..=y2 {
            for tx in x1..=x2 {
                if !TileGrid::inside(tx, ty) {
                    continue;
                }
                dungeon.tiles.set(tx, ty, dungeon.changed_tiles.get(tx, ty));
                let (px, py) = tile_to_pillar(tx, ty);
                for p in [(px, py), (px + 1, py), (px, py + 1), (px + 1, py + 1)] {
                    self.map.level.set_pillar(p, opened.pillar(p).unwrap_or(0));
                    self.map
                        .level
                        .set_special(p, opened.special(p).unwrap_or(0));
                }
            }
        }
        let (tiles, looks) = (dungeon.tiles.clone(), self.map_looks.clone());
        for automap in self.automaps() {
            automap.retile(&tiles, &looks, (x1, y1), (x2, y2));
        }
        let doors_now = doors::find_doors(theme, &self.map.level);
        for &(i, _) in &old_doors {
            let o = &mut self.objects[i];
            if doors_now.iter().any(|door| door.pos == o.square) {
                o.rehang_door(theme, &mut self.map.level);
            }
        }
        for door in doors_now {
            if inside(door.pos) && !self.objects.iter().any(|o| o.square == door.pos) {
                let door = Object::door(theme, &mut self.map.level, door);
                self.objects.push(door);
            }
        }
        for (i, was_open) in old_doors {
            if was_open {
                self.objects[i].open_door(theme, &mut self.map.level);
            }
        }
        self.refresh_object_squares();
    }

    /// Opens a closed door, or shuts an open one if the doorway is clear
    /// (else it shows as blocked).
    fn toggle_door(&mut self, index: usize) {
        let theme = self
            .dungeon
            .as_ref()
            .map_or(Theme::of_depth(self.depth()), |d| d.theme);
        let What::Door(state) = self.objects[index].what else {
            return;
        };
        let at = Some(self.objects[index].square);
        let crypt = theme == Theme::Crypt;
        if state.open {
            // A blocked door still slams against what's in the way.
            self.hear(
                if crypt {
                    "crypt_door_close"
                } else {
                    "door_close"
                },
                at,
            );
            if !self.doorway_clear(self.objects[index].square) {
                self.objects[index].block_door();
                return;
            }
            self.objects[index].close_door(&mut self.map.level);
        } else {
            self.hear(
                if crypt {
                    "crypt_door_open"
                } else {
                    "door_open"
                },
                at,
            );
            self.objects[index].open_door(theme, &mut self.map.level);
        }
        // What the heroes see through the door changes.
        self.see_anew();
    }

    /// True if nobody and nothing is in the doorway on `square`.
    fn doorway_clear(&self, square: GridPos) -> bool {
        self.map.monster_on(square).is_none()
            && !self.hero_on(square)
            && self.item_on(square).is_none()
            && !self.corpses.iter().any(|c| c.square == square)
    }

    /// Opens every door on the level (tests and debugging use it to walk
    /// anywhere).
    pub fn open_all_doors(&mut self) {
        for i in 0..self.objects.len() {
            if matches!(self.objects[i].what, What::Door(d) if !d.open) {
                self.toggle_door(i);
            }
        }
    }

    /// Awake monsters that can open doors (goat men, the Skeleton King…)
    /// open the closed doors next to them.
    fn monsters_open_doors(&mut self) {
        let shut = |o: &Object| matches!(o.what, What::Door(d) if !d.open);
        for i in 0..self.objects.len() {
            if !shut(&self.objects[i]) {
                continue;
            }
            let door = self.objects[i].square;
            let someone_opens = self.monsters.values().any(|m| {
                distance(m.square, door) <= 1
                    && m.is_alive()
                    && m.alert > 0
                    && m.data().has(crate::monster_data::Ability::OpenDoors)
            });
            if someone_opens {
                self.toggle_door(i);
            }
        }
    }

    /// Keeps open doors' "blocked" look up to date.
    pub(super) fn tick_objects(&mut self) {
        self.monsters_open_doors();
        for i in 0..self.objects.len() {
            self.objects[i].tick();
            if let What::Door(d) = self.objects[i].what
                && d.open
            {
                let clear = self.doorway_clear(self.objects[i].square);
                if !clear {
                    self.objects[i].block_door();
                } else if d.blocked
                    && let What::Door(mut d) = self.objects[i].what
                {
                    d.blocked = false;
                    self.objects[i].what = What::Door(d);
                }
            }
        }
    }

    /// A skeleton of one of the level's skeleton kinds climbs out on `at`
    /// or a free square next to it.
    fn raise_skeleton(&mut self, at: GridPos) {
        let skeletons: Vec<usize> = self
            .kinds
            .iter()
            .copied()
            .filter(|&k| is_skeleton(k))
            .collect();
        if skeletons.is_empty() {
            return;
        }
        let kind = skeletons[rnd(&mut self.rng, skeletons.len() as i32) as usize];
        const AROUND: [GridPos; 8] = [
            (-1, -1),
            (0, -1),
            (1, -1),
            (-1, 0),
            (1, 1),
            (1, 0),
            (-1, 1),
            (0, 1),
        ];
        let free = |w: &World, p: GridPos| {
            w.map.walkable(p) && p != w.player.square() && p != w.player.future_square()
        };
        let square = if free(self, at) {
            Some(at)
        } else {
            let ok: Vec<GridPos> = AROUND
                .iter()
                .map(|&(dx, dy)| (at.0 + dx, at.1 + dy))
                .filter(|&p| free(self, p))
                .collect();
            (!ok.is_empty()).then(|| ok[(rnd(&mut self.rng, 15) as usize) % ok.len()])
        };
        let Some(square) = square else {
            return;
        };
        let mut skeleton = Monster::spawn(kind, square, &mut self.rng);
        // It climbs out (its special animation), facing the hero, and
        // knows where he is.
        skeleton.facing =
            Direction::toward(square, self.player.square()).unwrap_or(Direction::South);
        skeleton.set_mode(Mode::Special);
        skeleton.alert = ALERT_TICKS;
        skeleton.enemy = self.player.square();
        self.add(skeleton);
    }

    /// An explosive barrel bursts: fire over the 3 × 3 squares around
    /// `at` (monsters take 1–4, the hero 8–16, less his fire resistance);
    /// other explosive barrels there go off too.
    fn explode(&mut self, at: GridPos) {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let p = (at.0 + dx, at.1 + dy);
                if let Some(id) = self.map.monster_on(p) {
                    let damage = (1 + rnd(&mut self.rng, 4)) * POINT;
                    self.trap_hurts_monster(id, damage);
                }
                self.blast_hits_hero(p);
                self.others_act(|world| {
                    world.blast_hits_hero(p);
                    None
                });
                if let Some(i) = self.object_on(p)
                    && matches!(
                        self.objects[i].what,
                        What::Barrel {
                            explosive: true,
                            ..
                        }
                    )
                    && !self.objects[i].used
                {
                    self.break_object_at(p);
                }
            }
        }
    }

    /// A bursting barrel's fire on `square` burns the acting hero, if they
    /// stand there.
    fn blast_hits_hero(&mut self, square: GridPos) {
        if square != self.player.square() || self.player.is_down() {
            return;
        }
        let mut damage = (8 + rnd(&mut self.rng, 9)) * POINT;
        let resist = self.player.stats.gear.resists[0];
        damage -= damage * resist / 100;
        self.hurt_player(damage);
    }

    /// Monster `id` takes `damage` (64ths) from a trap or a bursting
    /// barrel: it may die, but nobody earns experience for it.
    fn trap_hurts_monster(&mut self, id: crate::monster::MonsterId, damage: i32) {
        let Some(m) = self.monsters.get_mut(id).filter(|m| m.is_alive()) else {
            return;
        };
        if m.mode == Mode::Dying {
            return;
        }
        m.life -= damage;
        m.alert = ALERT_TICKS;
        if m.life < POINT {
            self.kill_monster(id, false);
        } else {
            self.hear_monster(id, crate::sound::MonsterSound::Hit);
        }
    }

    /// A shrine of `kind` works on the hero (and maybe the level).
    fn shrine(&mut self, index: usize, kind: ShrineKind) -> Option<WorldEvent> {
        let depth = self.depth();
        let theme = theme_number(Theme::of_depth(depth));
        let mut dice = self.rng.others(self.objects[index].seed);
        let effect = shrine::apply(kind, &mut self.player.stats, depth, theme, &mut dice);
        let at = self.objects[index].square;
        match effect {
            Some(ShrineEffect::ManaShield(_)) => self.player.stats.mana_shield = true,
            Some(ShrineEffect::Nova(level)) => {
                let hero_level = self.player.stats.level;
                let roll = rnd(&mut self.rng, 6) * 5 + hero_level + 5;
                let damage = scale(roll / 2, level);
                self.add_nova(Owner::Player, self.player.square(), damage);
            }
            Some(ShrineEffect::Phasing) => {
                let at = self.player.square();
                let _ = self.spell_effect(Spell::Phasing, 1, at);
            }
            Some(ShrineEffect::Flames(damage)) => {
                let _ = self.spell_effect(Spell::FireWall, 1, at);
                for missile in &mut self.missiles {
                    if let Kind::FireWallBuilder { .. } = missile.kind
                        && missile.age == 0
                    {
                        missile.damage = (damage, damage);
                    }
                }
            }
            Some(ShrineEffect::Flash(damage)) => {
                let mut flash = Missile::new(Kind::Flash, Owner::Trap, at, at, 0);
                flash.damage = (damage, damage);
                flash.ticks_left = 19;
                flash.level = i32::from(depth);
                self.missiles.push(flash);
            }
            Some(ShrineEffect::Portal) => {
                let _ = self.spell_effect(Spell::TownPortal, 1, self.player.square());
            }
            Some(ShrineEffect::RevealMap) => {
                if let Some(automap) = &mut self.automap {
                    let size = GRID_SIZE as i32;
                    for y in 0..size {
                        for x in 0..size {
                            automap.explore((x, y));
                        }
                    }
                }
            }
            Some(ShrineEffect::CloseChests) => {
                for o in &mut self.objects {
                    o.reclose_chest(&mut self.rng);
                }
            }
            Some(ShrineEffect::Potions(ids)) => {
                for id in ids {
                    let potion = Item::known(item_data::base(id), &mut self.rng);
                    let _ = self.drop_item(potion, at);
                }
            }
            None => {}
        }
        Some(WorldEvent::Shrine(kind))
    }

    /// The light radius of each object that gives light, for
    /// [`World::light`].
    pub(super) fn object_lights(&self) -> impl Iterator<Item = (GridPos, u8)> + '_ {
        self.objects
            .iter()
            .filter(|o| o.data().light > 0)
            .map(|o| (o.square, o.data().light as u8))
    }
}

/// 1 for the Cathedral … 4 for Hell (the original's level type number).
fn theme_number(theme: Theme) -> i32 {
    match theme {
        Theme::Cathedral => 1,
        Theme::Catacombs => 2,
        Theme::Caves => 3,
        Theme::Hell => 4,
        Theme::Nest => 5,
        Theme::Crypt => 6,
    }
}

/// True for the skeleton kinds that climb out of barrels and sarcophagi.
fn is_skeleton(kind: usize) -> bool {
    let sprites = &monster_kinds()[kind].sprites;
    ["skelaxe", "skelbow", "skelsd"]
        .iter()
        .any(|s| sprites.starts_with(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dungeon::doors::{Door, DoorSide};
    use crate::level::Level;
    use crate::object::Object;
    use crate::object_data::object;
    use crate::towners::TownerData;
    use d1_formats::PillarFlags;

    /// Open floor on dungeon level `depth`, the hero on (10, 10). Pillars
    /// 537 and 539 (closed Catacombs doors) are solid and stop light.
    fn floor(depth: u8) -> World {
        let mut flags = vec![PillarFlags(0); 600];
        flags[537] = PillarFlags(3);
        flags[539] = PillarFlags(3);
        let level = Level::filled(13, flags);
        let mut world = World::town(level, Vec::<TownerData>::new(), (10, 10), 3);
        world.area = Area::Dungeon(depth);
        world.quests = crate::quest::Quests::every();
        world
    }

    /// Puts an object of kind `id` on `square`.
    fn put(world: &mut World, id: &str, square: GridPos) -> usize {
        let o = Object::new(object(id), square, world.depth(), &mut Rng::new(9));
        world.objects.push(o);
        world.refresh_object_squares();
        world.objects.len() - 1
    }

    /// The files of the sounds heard since last asked.
    fn files(world: &mut World) -> Vec<String> {
        world.take_sounds().into_iter().map(|h| h.file).collect()
    }

    /// Ticks until the player stands still again (at most 400 ticks).
    fn settle(world: &mut World) -> Vec<WorldEvent> {
        let mut events = Vec::new();
        for _ in 0..400 {
            events.extend(world.tick());
            if world.operate_target.is_none() && world.player.is_free() && world.ticks > 5 {
                break;
            }
        }
        events
    }

    #[test]
    fn the_town_has_one_stash_which_opens_its_window() {
        let level = Level::filled(13, vec![PillarFlags(0); 600]);
        let mut town = World::town(level, Vec::<TownerData>::new(), (70, 66), 3);
        let kind = object("stash");
        assert_eq!(town.objects.len(), 1);
        assert_eq!(town.objects[0].kind, kind);
        assert_eq!(town.objects[0].square, STASH_NEAR);
        // A stash saved somewhere else moves to its place, still only one.
        town.objects[0].square = (40, 40);
        town.add_stash();
        assert_eq!(town.objects.len(), 1, "only one");
        assert_eq!(town.objects[0].square, STASH_NEAR);
        // It can be clicked from far away, before the hero has seen it.
        assert!(!town.vision.is_visible(STASH_NEAR));
        assert_eq!(town.object_at_click(STASH_NEAR, false), Some(0));
        // In town only the stash can be used.
        let chest = put(&mut town, "chest", (66, 66));
        town.operate(chest);
        assert_eq!(town.operate_target, None);
        town.operate(0);
        assert!(settle(&mut town).contains(&WorldEvent::OpenStash));
    }

    #[test]
    fn walking_up_to_a_chest_opens_it_and_it_spills_its_items() {
        let mut world = floor(3);
        let chest = put(&mut world, "chest", (16, 10));
        world.objects[chest].what = What::Chest {
            count: 2,
            useful: false,
        };
        assert!(!world.map.walkable((16, 10)), "chests are solid");
        assert_eq!(world.object_at_click((16, 10), false), Some(chest));
        world.operate(chest);
        settle(&mut world);
        assert!(world.objects[chest].used);
        assert_eq!(world.items.len(), 2);
        // The items are heard while they fall.
        for _ in 0..10 {
            world.tick();
        }
        let heard = files(&mut world);
        assert!(
            heard.contains(&"sfx\\items\\chest.wav".to_string()),
            "{heard:?}"
        );
        let flips = heard
            .iter()
            .filter(|f| f.starts_with("sfx\\items\\flip"))
            .count();
        let gold = heard.iter().filter(|f| f.ends_with("gold.wav")).count();
        assert_eq!(flips + gold, 2, "each item lands with a sound: {heard:?}");
        assert!(distance(world.player.square(), (16, 10)) <= 1);
        assert_eq!(world.object_at_click((16, 10), false), None, "only once");
    }

    #[test]
    fn a_blow_breaks_a_barrel_and_a_bolt_breaks_a_skeleton() {
        let mut world = floor(2);
        let barrel = put(&mut world, "barrel", (13, 10));
        world.objects[barrel].what = What::Barrel {
            explosive: false,
            roll: 0,
            useful: true,
        };
        world.operate(barrel);
        for _ in 0..200 {
            world.tick();
        }
        assert!(world.objects[barrel].used, "smashed");
        assert!(files(&mut world).contains(&"sfx\\items\\barrel.wav".to_string()));
        assert!(
            world.map.walkable((13, 10)),
            "a broken barrel can be walked over"
        );
        assert_eq!(world.items.len(), 1);
        let misc = world.items[0].item.data().misc;
        assert!(misc.is_some_and(|m| m.is_potion() || m == crate::item_data::Misc::Scroll));

        // Missiles fly past barrels, but a crucified skeleton stops them
        // and breaks.
        let past = put(&mut world, "barrel", (10, 14));
        let crux = put(&mut world, "crucified_skeleton_1", (10, 17));
        world.add_bolt(crate::missile::Kind::Firebolt, (10, 10), (10, 18), 16, 1);
        for _ in 0..60 {
            world.tick();
        }
        assert!(!world.objects[past].used, "the bolt flew past the barrel");
        assert!(world.objects[crux].used, "the bolt broke the skeleton");
    }

    #[test]
    fn explosive_barrels_set_each_other_off() {
        let mut world = floor(2);
        let a = put(&mut world, "explosive_barrel", (20, 20));
        let b = put(&mut world, "explosive_barrel", (21, 20));
        let kind = crate::monster_data::kind_index("zombie").unwrap();
        let zombie = world.add(Monster::spawn(kind, (21, 21), &mut Rng::new(1)));
        let life = world.monsters.get(zombie).unwrap().life;
        assert!(world.break_object_at((20, 20)));
        assert!(world.objects[a].used && world.objects[b].used);
        let after = world.monsters.get(zombie).unwrap().life;
        assert!(after < life, "the blast hurt the zombie");
        assert_eq!(world.player.stats.exp, 0, "no experience from barrels");
    }

    #[test]
    fn doors_open_shut_and_stay_open_while_blocked() {
        let mut world = floor(6);
        world.map.level.set_pillar((14, 10), 12); // a Catacombs door
        let door = Door {
            pos: (14, 10),
            side: DoorSide::Left,
        };
        let o = Object::door(Theme::Catacombs, &mut world.map.level, door);
        world.objects.push(o);
        let index = world.objects.len() - 1;
        assert!(!world.map.walkable((14, 10)), "closed");
        // Straight in front of it, near and farther away.
        assert!(world.map.level.flags((14, 10)).blocks_light());
        for x in [13, 11] {
            world.walk_to((x, 10));
            settle(&mut world);
            assert_eq!(world.player.square(), (x, 10));
            assert_eq!(world.object_at_click((14, 10), false), Some(index));
        }
        world.walk_to((13, 10));
        settle(&mut world);
        let east = crate::direction::Direction::toward((13, 10), (14, 10));
        assert_eq!(
            world.target(east.unwrap()),
            Some(super::super::Target::Object(index))
        );
        world.operate(index);
        settle(&mut world);
        assert!(world.map.walkable((14, 10)), "opened");
        assert!(files(&mut world).contains(&"sfx\\items\\dooropen.wav".to_string()));
        assert_eq!(world.objects[index].name().as_deref(), Some("Open Door"));
        // Someone in the doorway: it can't shut.
        world.walk_to((14, 10));
        settle(&mut world);
        assert_eq!(world.player.square(), (14, 10));
        world.tick();
        assert_eq!(world.objects[index].name().as_deref(), Some("Blocked Door"));
        world.walk_to((12, 10));
        settle(&mut world);
        world.tick();
        assert_eq!(world.objects[index].name().as_deref(), Some("Open Door"));
        files(&mut world);
        world.operate(index);
        settle(&mut world);
        assert!(!world.map.walkable((14, 10)), "shut again");
        assert!(files(&mut world).contains(&"sfx\\items\\doorclos.wav".to_string()));
    }

    #[test]
    fn a_nimble_rogue_disarms_a_trapped_chest() {
        let mut world = floor(1);
        world.player.stats = crate::character::Character::starting(crate::character::Class::Rogue);
        let chest = put(&mut world, "small_chest", (12, 10));
        world.objects[chest].trap = Some(crate::object::Trap {
            shot: crate::object::TrapShot::Arrow,
            from: (12, 10),
        });
        // Dexterity 30 on level 1: 2 × 30 − 5 = 55, so 56 in 100.
        let mut disarmed = 0;
        for seed in 0..200 {
            let mut w = world.clone();
            w.rng = Rng::new(seed);
            w.operate(chest);
            w.disarming = true;
            settle(&mut w);
            assert!(w.objects[chest].used, "opened after the try");
            if w.missiles.is_empty() {
                disarmed += 1;
            }
        }
        assert!((85..=140).contains(&disarmed), "{disarmed} of 200");
    }

    #[test]
    fn a_wall_trap_shoots_out_of_its_wall_at_the_hero() {
        let mut world = floor(3);
        world.map.level.set_pillar((12, 4), 537); // a solid wall
        world.map.level.set_pillar((12, 5), 537);
        let chest = put(&mut world, "small_chest", (12, 10));
        world.objects[chest].trap = Some(crate::object::Trap {
            shot: crate::object::TrapShot::Arrow,
            from: (12, 5),
        });
        world.operate(chest);
        let mut flew = false;
        for _ in 0..200 {
            world.tick();
            flew |= world.missiles.iter().any(|m| m.square.1 > 6);
        }
        assert!(flew, "the arrow left the wall");
    }

    #[test]
    fn a_shrine_works_once_and_says_so() {
        let mut world = floor(2);
        let shrine = put(&mut world, "shrine_left", (12, 10));
        world.objects[shrine].what = What::Shrine(21); // Quiet: vitality + 2
        let vitality = world.player.stats.base_stat(Stat::Vitality);
        world.operate(shrine);
        let events = settle(&mut world);
        assert!(events.contains(&WorldEvent::Shrine(21)), "{events:?}");
        assert_eq!(world.player.stats.base_stat(Stat::Vitality), vitality + 2);
        world.operate(shrine);
        settle(&mut world);
        assert_eq!(world.player.stats.base_stat(Stat::Vitality), vitality + 2);
    }

    /// Puts quest object `id` doing `thing` on `square`.
    fn put_quest(world: &mut World, id: &str, square: GridPos, thing: QuestThing) -> usize {
        let index = put(world, id, square);
        world.objects[index].what = What::Quest(thing);
        index
    }

    /// The base ids of the items on the floor.
    fn floor_items(world: &World) -> Vec<String> {
        world
            .items
            .iter()
            .map(|f| f.item.data().id.clone())
            .collect()
    }

    #[test]
    fn the_slain_hero_leaves_an_item_for_the_heros_class() {
        let mut world = floor(9);
        let hero = put_quest(&mut world, "slain_hero", (12, 10), QuestThing::SlainHero);
        world.operate(hero);
        let events = settle(&mut world);
        assert!(events.contains(&WorldEvent::HeroSays(HeroLine::RestInPeace)));
        assert_eq!(floor_items(&world), ["breast_plate"], "a Warrior's");
        assert!(world.objects[hero].used);
        assert!(!world.objects[hero].can_use(), "only once");
    }

    #[test]
    fn quest_chests_and_patches_wait_for_their_quest() {
        let mut world = floor(4);
        let chest = QuestThing::Holder("tavern_sign");
        let chest = put_quest(&mut world, "sign_chest", (12, 10), chest);
        world.operate(chest);
        let events = settle(&mut world);
        assert!(events.contains(&WorldEvent::HeroSays(HeroLine::CantOpenYet)));
        assert!(world.items.is_empty());
        // Snotspill sent the hero for the sign.
        world.quests.get_mut(QuestId::OgdensSign).step = 2;
        world.operate(chest);
        settle(&mut world);
        assert_eq!(floor_items(&world), ["tavern_sign"]);
        assert!(world.objects[chest].used);

        let patch = QuestThing::Holder("black_mushroom");
        let patch = put_quest(&mut world, "mushroom_patch", (10, 13), patch);
        world.operate(patch);
        let events = settle(&mut world);
        assert!(events.contains(&WorldEvent::HeroSays(HeroLine::CantUseYet)));
        world.quests.start(QuestId::BlackMushroom);
        world.operate(patch);
        settle(&mut world);
        assert!(floor_items(&world).contains(&"black_mushroom".to_string()));
    }

    #[test]
    fn a_quest_book_starts_its_quest_and_can_be_read_again() {
        let mut world = floor(7);
        let book = QuestThing::Book {
            quest: QuestId::HallsOfTheBlind,
            opens: None,
        };
        let book = put_quest(&mut world, "book_of_the_blind", (12, 10), book);
        world.operate(book);
        let events = settle(&mut world);
        let read = WorldEvent::Read(Reading::Quest(QuestId::HallsOfTheBlind));
        assert!(events.contains(&read));
        assert_eq!(
            world.quests.status(QuestId::HallsOfTheBlind),
            Status::Active
        );
        assert_eq!(floor_items(&world), ["optic_amulet"]);
        assert_eq!(world.items[0].item.shown_name(), "Optic Amulet");
        // Reading it again only shows the text.
        world.operate(book);
        assert!(settle(&mut world).contains(&read));
        assert_eq!(world.items.len(), 1);
    }

    #[test]
    fn harder_games_give_another_amulet() {
        let mut world = floor(7);
        world.quests.difficulty = crate::difficulty::Difficulty::Nightmare;
        let book = QuestThing::Book {
            quest: QuestId::HallsOfTheBlind,
            opens: None,
        };
        let book = put_quest(&mut world, "book_of_the_blind", (12, 10), book);
        world.operate(book);
        settle(&mut world);
        let item = &world.items[0].item;
        assert_eq!(item.data().kind, crate::item_data::ItemKind::Amulet);
        assert_ne!(item.data().id, "optic_amulet");
        assert_ne!(item.quality, crate::item::Quality::Normal);
        // Any amulet could be picked up: the quest is over right away.
        let quest = QuestId::HallsOfTheBlind;
        assert_eq!(world.quests.status(quest), Status::Done);
    }

    #[test]
    fn a_click_on_the_stand_gives_the_magic_rock() {
        let mut world = floor(5);
        let rock = QuestThing::Holder("magic_rock");
        let stand = put_quest(&mut world, "rock_stand", (12, 10), rock);
        // On the stand itself, and on the rock above it.
        for square in [(12, 10), (11, 9)] {
            assert_eq!(world.object_at_click(square, false), Some(stand));
        }
        world.operate(stand);
        settle(&mut world);
        assert_eq!(floor_items(&world), ["magic_rock"]);
    }

    #[test]
    fn three_blood_stones_on_the_pedestal_give_arkaines_valor() {
        let mut world = floor(5);
        let pedestal = QuestThing::Pedestal { stones: 0 };
        let pedestal = put_quest(&mut world, "pedestal_of_blood", (12, 10), pedestal);
        // Without a stone nothing happens.
        world.operate(pedestal);
        settle(&mut world);
        assert!(world.items.is_empty());
        for stones in 1..=3u8 {
            let stone = Item::quest_item("blood_stone", &mut Rng::new(1));
            world.player.stats.inventory.auto_place(stone).unwrap();
            world.operate(pedestal);
            settle(&mut world);
            let on = world.objects[pedestal].what;
            assert_eq!(on, What::Quest(QuestThing::Pedestal { stones }));
            let mut carried = world.player.stats.inventory.grid().iter();
            let stone = item_data::base("blood_stone");
            assert!(carried.all(|g| g.item.base != stone), "the stone is set");
        }
        assert!(floor_items(&world).contains(&"arkaines_valor".to_string()));
        assert!(!world.objects[pedestal].can_use());
        // Picking up the armor finishes the quest.
        world.quests.start(QuestId::Valor);
        world.quest_pickup(item_data::base("arkaines_valor"));
        assert_eq!(world.quests.status(QuestId::Valor), Status::Done);
        assert_eq!(world.hero_line, Some(HeroLine::ArkaineProtects));
    }
}
