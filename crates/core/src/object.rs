//! Dungeon objects: where they go on a level, and what using or breaking
//! one does. Plain rules: using an object changes the object and hands
//! back [`Outcome`]s, which the world then carries out (dropping items,
//! waking a skeleton, firing a trap). See `docs/mechanics/objects.md`.

use crate::difficulty::Difficulty;
use crate::dungeon::doors::{self, DoorSide};
use crate::dungeon::{Theme, TileGrid, tile_to_pillar};
use crate::item::{Item, Making, droppable, rnd};
use crate::item_data::{self, BaseItem, ItemClass, ItemId, ItemKind, Misc};
use crate::level::{GRID_SIZE, GridPos, Level};
use crate::object_data::{ObjectKind, kind, object};
use crate::quest::QuestId;
use crate::rng::{Dice, Rng};
use crate::save::{is_default, names};

/// The kinds of shrine (Diablo's 26; what each does is in
/// [`crate::shrine`]).
pub type ShrineKind = u8;

/// A shot a trap fires at the hero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TrapShot {
    /// An arrow.
    Arrow,
    /// A burning arrow.
    FireArrow,
    /// A Firebolt.
    Firebolt,
    /// A lightning.
    Lightning,
    /// A ring of fire balls all around.
    Nova,
}

/// A trap tied to an object: it fires the first time the object is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Trap {
    /// What it fires.
    pub shot: TrapShot,
    /// Where it fires from: a hole in a wall, or the object itself (a
    /// trapped chest).
    pub from: GridPos,
}

/// A door's state and the pillars it had when closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DoorState {
    /// Which wall it's in.
    pub side: DoorSide,
    /// Open (walkable).
    pub open: bool,
    /// Someone tried to shut it while the doorway wasn't clear.
    pub blocked: bool,
    /// Its pillar when closed.
    closed: u16,
    /// Its frame's pillar when closed.
    frame: Option<u16>,
}

impl DoorState {
    /// `door` standing shut in `level`, with the pillars it has there.
    fn shut(theme: Theme, level: &mut Level, door: doors::Door) -> DoorState {
        let closed = doors::closed_pillar(theme, door.side)
            .or_else(|| level.pillar(door.pos))
            .unwrap_or(0);
        level.set_pillar(door.pos, closed);
        level.set_special(door.pos, 0);
        DoorState {
            side: door.side,
            open: false,
            blocked: false,
            closed,
            frame: level.pillar(doors::frame_square(door)),
        }
    }
}

/// A rectangle of tiles, by its first and last tile (both included).
pub type TileRect = ((i32, i32), (i32, i32));

/// A quest object's part in its quest (see `docs/mechanics/quests.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum QuestThing {
    /// A book that starts `quest` when read, and opens up the tiles of
    /// `opens` (the sealed part of its set piece).
    Book {
        /// Its quest.
        quest: QuestId,
        /// The tiles it changes back to their opened look.
        opens: Option<TileRect>,
    },
    /// The pedestal of blood, with this many blood stones on it.
    Pedestal {
        /// Stones placed so far (3 finishes it).
        stones: u8,
    },
    /// A chest, stand or patch holding the quest item with this id.
    Holder(#[serde(with = "names::item_id")] ItemId),
    /// The slain hero on level 9 (an item for the hero's class).
    SlainHero,
    /// One of the story books on levels 4, 8 and 12: which of the three
    /// tales the game told.
    StoryBook {
        /// 0–2.
        tale: u8,
    },
    /// A book in the Crypt: pages 1–5 of the necromancer's journal, or one of
    /// his three grimoires (6–8; see "Na-Krul" in
    /// `docs/mechanics/quests.md`).
    CryptBook {
        /// 1–8.
        page: u8,
    },
    /// The lever that frees Na-Krul.
    NaKrulLever,
    /// The ancient tome in the Chamber of Bone (teaches Guardian).
    BoneTome,
    /// A book on the Lazarus level: read while standing on the small
    /// circle in front of it, it carries the hero to `to` and opens the
    /// tiles of `opens`.
    VileBook {
        /// Where it carries the hero.
        to: GridPos,
        /// The tiles it changes to their opened look.
        opens: TileRect,
    },
}

/// A lever, skull lever or crucified skeleton that is one of a group: once
/// every object of the group is pulled or broken, the tiles of `opens`
/// change to their opened look (see `docs/mechanics/quest-levels.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Switch {
    /// Its group (objects of one group open the same tiles together).
    pub group: u8,
    /// The tiles they open.
    pub opens: TileRect,
}

/// What kind of thing an object is, and what's left of what it holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum What {
    /// A quest object (the world carries out what using it means).
    Quest(QuestThing),
    /// Only to look at (or a quest object handled elsewhere).
    Plain,
    /// A door.
    Door(DoorState),
    /// A chest with `count` things in it, all "something useful" if
    /// `useful`, else random items.
    Chest {
        /// How many things.
        count: u8,
        /// Potions and scrolls only.
        useful: bool,
    },
    /// A barrel: `roll` 0–1 holds something (useful if `useful`), 8–9 a
    /// skeleton; an explosive one bursts into flames instead.
    Barrel {
        /// Explodes when broken.
        explosive: bool,
        /// 0–9.
        roll: u8,
        /// What it holds is "something useful".
        useful: bool,
    },
    /// A sarcophagus: `roll` 0–2 holds an item, 8–9 a skeleton.
    Sarcophagus {
        /// 0–9.
        roll: u8,
    },
    /// A crucified skeleton (breaks).
    Crux,
    /// A lever or skull lever (pulled once).
    Lever,
    /// A shrine of this kind.
    Shrine(ShrineKind),
    /// A goat shrine or a cauldron: a random shrine when used.
    RandomShrine,
    /// A bookcase (a spell book).
    Bookcase,
    /// A library book stand (a book or a scroll).
    BookStand,
    /// An armor stand.
    ArmorStand,
    /// A weapon rack.
    WeaponRack,
    /// A decapitated body (a random item).
    Body,
    /// The blood fountain: heals a point of life per use.
    BloodFountain,
    /// The purifying spring: a point of mana per use.
    PurifyingSpring,
    /// The murky pool: Infravision.
    MurkyPool,
    /// The stash in town (our own): the game opens its window.
    Stash,
    /// The fountain of tears: one stat down, another up.
    Tears {
        /// The stat that goes down (0 strength … 3 vitality).
        down: u8,
        /// The stat that goes up.
        up: u8,
    },
}

/// What using an object leads to; the world carries these out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// An item drops (made by [`object_item`]).
    Drop(ItemPick),
    /// A skeleton of the level's kinds climbs out next to the object.
    Skeleton,
    /// Fire bursts over the 3 × 3 squares around the object.
    Explode,
    /// The object's trap fires.
    Trap(Trap),
    /// The hero gets back one point of life.
    HealPoint,
    /// The hero gets back one point of mana.
    ManaPoint,
    /// The hero gets Infravision.
    Infravision,
    /// Base stat `down` −1, stat `up` +1 (0 strength … 3 vitality).
    StatSwap {
        /// The stat that goes down.
        down: u8,
        /// The stat that goes up.
        up: u8,
    },
    /// A shrine's effect.
    Shrine(ShrineKind),
    /// A random shrine's effect (never Thaumaturgic).
    RandomShrine,
    /// A door opened or shut: the map changed.
    DoorMoved,
    /// A quest object was used: the world decides what that does (it may
    /// not be time for it yet) and marks the object used.
    Quest(QuestThing),
    /// A lever was pulled or a crucified skeleton broken: if it is part of
    /// a [`Switch`] group, the world may open part of the map.
    Switched,
}

/// Which item an object drops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemPick {
    /// "A random item": mostly gold, else any droppable item.
    Random,
    /// "Something useful": a healing or mana potion, or a Town Portal
    /// scroll.
    Useful,
    /// A spell book.
    Book,
    /// A scroll.
    Scroll,
    /// An item of this kind, magic for sure if `good`.
    Kind {
        /// The item kind.
        kind: ItemKind,
        /// Made "good only" (never cursed, always a chance of magic).
        good: bool,
    },
}

/// One object on a level.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Object {
    /// Index of its kind in the object table.
    #[serde(with = "names::object")]
    pub kind: usize,
    /// The square it stands on.
    pub square: GridPos,
    /// The frame it shows (from 1).
    pub frame: u32,
    /// Ticks into the current frame of an animation.
    #[serde(default, skip_serializing_if = "is_default")]
    ticks: u32,
    /// Playing its use or break animation (once).
    #[serde(default, skip_serializing_if = "is_default")]
    pub animating: bool,
    /// Used up: opened, broken or emptied (it can't be used again).
    #[serde(default, skip_serializing_if = "is_default")]
    pub used: bool,
    /// What it is and holds.
    pub what: What,
    /// A trap that fires when it's used.
    #[serde(default, skip_serializing_if = "is_default")]
    pub trap: Option<Trap>,
    /// The group of objects it opens part of the map with, if any.
    #[serde(default, skip_serializing_if = "is_default")]
    pub switch: Option<Switch>,
    /// Dice for what it drops (fixed when the level is made).
    pub seed: u64,
}

impl Object {
    /// A new object of kind `kind_index` on `square`, with its contents
    /// rolled. `depth` is the dungeon level.
    pub fn new(kind_index: usize, square: GridPos, depth: u8, rng: &mut Rng) -> Object {
        let data = kind(kind_index);
        let mut frame = data.frame;
        let what = match data.id.as_str() {
            "small_chest" | "chest" | "large_chest" | "sign_chest" => {
                if rnd(rng, 2) == 1 {
                    frame += 3; // the other way round
                }
                let most = match data.id.as_str() {
                    "small_chest" => 2,
                    "chest" => 3,
                    _ => 4,
                };
                What::Chest {
                    count: rnd(rng, most) as u8,
                    useful: rnd(rng, 8) == 0,
                }
            }
            "barrel" | "explosive_barrel" | "pod" | "explosive_pod" | "urn" | "explosive_urn" => {
                let explosive = data.id.starts_with("explosive");
                What::Barrel {
                    explosive,
                    roll: if explosive { 0 } else { rnd(rng, 10) as u8 },
                    useful: rnd(rng, 3) == 0,
                }
            }
            "sarcophagus" | "crypt_sarcophagus" => What::Sarcophagus {
                roll: rnd(rng, 10) as u8,
            },
            "crucified_skeleton_1" | "crucified_skeleton_2" | "crucified_skeleton_3" => What::Crux,
            "lever" | "skull_lever" => What::Lever,
            "shrine_left" | "shrine_right" => {
                if rnd(rng, 2) == 1 {
                    frame = 12; // the other look
                }
                What::Shrine(crate::shrine::random_shrine(depth, rng))
            }
            "goat_shrine" | "cauldron" => What::RandomShrine,
            "bookcase_left" | "bookcase_right" => What::Bookcase,
            "library_book" => What::BookStand,
            "armor_stand" => What::ArmorStand,
            "weapon_rack" => What::WeaponRack,
            "decapitated_body" => {
                frame = 1 + rnd(rng, 8) as u32;
                What::Body
            }
            "blood_fountain" => What::BloodFountain,
            "purifying_spring" => What::PurifyingSpring,
            "murky_pool" => What::MurkyPool,
            "stash" => What::Stash,
            "fountain_of_tears" => {
                let roll = rnd(rng, 12) as u8;
                let down = roll / 3;
                let mut up = roll % 3;
                if up >= down {
                    up += 1;
                }
                What::Tears { down, up }
            }
            _ => What::Plain,
        };
        Object {
            kind: kind_index,
            square,
            frame,
            ticks: 0,
            animating: false,
            used: false,
            what,
            trap: None,
            switch: None,
            seed: u64::from(rng.next_u32()) << 32 | u64::from(rng.next_u32()),
        }
    }

    /// A door object for `door`, on its level `level`. Catacombs doors are
    /// generated open; this closes them.
    pub fn door(theme: Theme, level: &mut Level, door: doors::Door) -> Object {
        let id = match (theme, door.side) {
            (Theme::Cathedral, DoorSide::Left) => "cathedral_door_left",
            (Theme::Cathedral, DoorSide::Right) => "cathedral_door_right",
            (Theme::Catacombs, DoorSide::Left) => "catacombs_door_left",
            (Theme::Catacombs, DoorSide::Right) => "catacombs_door_right",
            (Theme::Crypt, DoorSide::Left) => "crypt_door_left",
            (Theme::Crypt, DoorSide::Right) => "crypt_door_right",
            (_, DoorSide::Left) => "caves_door_left",
            (_, DoorSide::Right) => "caves_door_right",
        };
        let kind_index = object(id);
        Object {
            kind: kind_index,
            square: door.pos,
            frame: kind(kind_index).frame,
            ticks: 0,
            animating: false,
            used: false,
            what: What::Door(DoorState::shut(theme, level, door)),
            trap: None,
            switch: None,
            seed: 0,
        }
    }

    /// Its kind's data.
    pub fn data(&self) -> &'static ObjectKind {
        kind(self.kind)
    }

    /// The name shown when the mouse is over it, if it can be used now.
    pub fn name(&self) -> Option<String> {
        match self.what {
            What::Door(d) if d.blocked => Some("Blocked Door".into()),
            What::Door(d) if d.open => Some("Open Door".into()),
            What::Door(_) => Some("Closed Door".into()),
            What::Shrine(s) => Some(format!("{} Shrine", crate::shrine::name(s))),
            What::Quest(
                QuestThing::Book { .. }
                | QuestThing::StoryBook { .. }
                | QuestThing::CryptBook { .. },
            ) => self.data().name.clone(),
            _ if self.used => None,
            _ => self.data().name.clone(),
        }
    }

    /// True if a trap waits in it that a Rogue can see.
    pub fn is_trapped(&self) -> bool {
        self.trap.is_some() && self.name().is_some()
    }

    /// True while it blocks walking.
    pub fn is_solid(&self) -> bool {
        match self.what {
            What::Door(_) => false, // the door's pillar blocks instead
            What::Barrel { .. } | What::Crux if self.used => false,
            _ => self.data().solid,
        }
    }

    /// True if missiles fly through it.
    pub fn lets_missiles_pass(&self) -> bool {
        match self.what {
            What::Door(d) => d.open,
            What::Barrel { .. } if self.used => true,
            _ => self.data().missiles_pass,
        }
    }

    /// The squares it takes up, counted from its own: a sarcophagus also
    /// the one behind it, pools two by two.
    fn footprint(&self) -> &'static [GridPos] {
        match self.data().id.as_str() {
            "sarcophagus" | "crypt_sarcophagus" => &[(0, 0), (0, -1)],
            "purifying_spring" | "murky_pool" | "fountain_of_tears" => {
                &[(0, 0), (-1, 0), (0, -1), (-1, -1)]
            }
            _ => &[(0, 0)],
        }
    }

    /// The squares it takes up.
    pub fn squares(&self) -> impl Iterator<Item = GridPos> + use<> {
        let (x, y) = self.square;
        self.footprint()
            .iter()
            .map(move |&(dx, dy)| (x + dx, y + dy))
    }

    /// True if it takes up `square`.
    pub fn is_on(&self, square: GridPos) -> bool {
        let offset = (square.0 - self.square.0, square.1 - self.square.1);
        // This is asked for every object many times a tick. Nearly always
        // the object is somewhere else, which the first two tests settle.
        (-1..=0).contains(&offset.0)
            && (-1..=0).contains(&offset.1)
            && self.footprint().contains(&offset)
    }

    /// True if hitting it breaks it (barrels, crucified skeletons).
    pub fn is_breakable(&self) -> bool {
        !self.used && self.data().breakable
    }

    /// True if clicking it does something.
    pub fn can_use(&self) -> bool {
        match self.what {
            What::Door(_) | What::BloodFountain | What::PurifyingSpring | What::Stash => true,
            // Books can be read again.
            What::Quest(
                QuestThing::Book { .. }
                | QuestThing::StoryBook { .. }
                | QuestThing::CryptBook { .. },
            ) => true,
            What::Plain => false,
            _ => !self.used && self.data().name.is_some(),
        }
    }

    /// Advances its animation by one tick.
    pub fn tick(&mut self) {
        let data = self.data();
        if data.animated {
            self.ticks += 1;
            if self.ticks >= data.ticks.max(1) {
                self.ticks = 0;
                self.frame = if self.frame >= data.frames {
                    1
                } else {
                    self.frame + 1
                };
            }
        } else if self.animating {
            self.ticks += 1;
            if self.ticks >= self.play_ticks() {
                self.ticks = 0;
                if self.frame >= self.last_frame() {
                    self.animating = false;
                } else {
                    self.frame += 1;
                }
            }
        }
    }

    /// Ticks per frame of its use animation.
    fn play_ticks(&self) -> u32 {
        match self.what {
            What::Sarcophagus { .. } => 3,
            What::Shrine(_) | What::RandomShrine => 2,
            _ => 1,
        }
    }

    /// The frame its use animation stops on.
    fn last_frame(&self) -> u32 {
        match self.what {
            What::Shrine(_) if self.data().frame < 12 && self.frame < 12 => 11,
            What::Shrine(_) => 22,
            _ => self.data().frames.max(1),
        }
    }

    /// Breaks it (barrels, crucified skeletons): the break animation
    /// starts and what it held comes out.
    pub fn smash(&mut self) -> Vec<Outcome> {
        if !self.is_breakable() {
            return Vec::new();
        }
        self.used = true;
        self.animating = true;
        self.frame = 1;
        self.ticks = 0;
        match self.what {
            What::Barrel {
                explosive: true, ..
            } => vec![Outcome::Explode],
            What::Barrel { roll, useful, .. } => {
                let mut out = Vec::new();
                if roll <= 1 {
                    out.push(Outcome::Drop(if useful {
                        ItemPick::Useful
                    } else {
                        ItemPick::Random
                    }));
                }
                if roll >= 8 {
                    out.push(Outcome::Skeleton);
                }
                out
            }
            What::Crux => vec![Outcome::Switched],
            _ => Vec::new(),
        }
    }

    /// Uses it (a click when standing next to it). `depth` is the dungeon
    /// level and `life_full` / `mana_full` say whether the hero needs any.
    pub fn use_it(&mut self, depth: u8, life_full: bool, mana_full: bool) -> Vec<Outcome> {
        if !self.can_use() {
            return Vec::new();
        }
        // Quest objects depend on the quests: the world handles them.
        if let What::Quest(thing) = self.what {
            return vec![Outcome::Quest(thing)];
        }
        let mut out = Vec::new();
        let first_use = !self.used;
        match self.what {
            What::Quest(_) => {}
            What::Door(mut d) => {
                // Opening and shutting is done by the world, which knows
                // whether the doorway is clear.
                d.blocked = false;
                self.what = What::Door(d);
                out.push(Outcome::DoorMoved);
            }
            What::Chest { count, useful } => {
                self.frame += 2;
                let pick = if useful {
                    ItemPick::Useful
                } else {
                    ItemPick::Random
                };
                out.extend((0..count).map(|_| Outcome::Drop(pick)));
            }
            What::Sarcophagus { roll } => {
                self.animating = true;
                if roll <= 2 {
                    out.push(Outcome::Drop(ItemPick::Random));
                }
                if roll >= 8 {
                    out.push(Outcome::Skeleton);
                }
            }
            What::Shrine(s) => {
                self.animating = true;
                out.push(Outcome::Shrine(s));
            }
            What::RandomShrine => {
                out.push(Outcome::RandomShrine);
            }
            What::Bookcase => {
                self.frame -= 2;
                out.push(Outcome::Drop(ItemPick::Book));
            }
            What::BookStand => {
                self.frame += 2;
                let mut dice = Rng::new(self.seed);
                out.push(Outcome::Drop(if rnd(&mut dice, 5) == 0 {
                    ItemPick::Book
                } else {
                    ItemPick::Scroll
                }));
            }
            What::ArmorStand => {
                self.frame += 1;
                let mut dice = Rng::new(self.seed);
                let coin = rnd(&mut dice, 2) == 0;
                let (kind, good) = match depth {
                    0..=5 => (ItemKind::LightArmor, true),
                    6..=9 => (ItemKind::MediumArmor, !coin),
                    10..=12 => (ItemKind::HeavyArmor, false),
                    _ => (ItemKind::HeavyArmor, true),
                };
                out.push(Outcome::Drop(ItemPick::Kind { kind, good }));
            }
            What::WeaponRack => {
                self.frame += 1;
                let mut dice = Rng::new(self.seed);
                let kinds = [
                    ItemKind::Sword,
                    ItemKind::Axe,
                    ItemKind::Bow,
                    ItemKind::Mace,
                ];
                let kind = kinds[rnd(&mut dice, 4) as usize];
                out.push(Outcome::Drop(ItemPick::Kind {
                    kind,
                    good: depth > 4,
                }));
            }
            What::Body => out.push(Outcome::Drop(ItemPick::Random)),
            What::BloodFountain if !life_full => out.push(Outcome::HealPoint),
            What::PurifyingSpring if !mana_full => out.push(Outcome::ManaPoint),
            What::BloodFountain | What::PurifyingSpring => {}
            What::MurkyPool => out.push(Outcome::Infravision),
            What::Tears { down, up } => out.push(Outcome::StatSwap { down, up }),
            What::Lever => {
                self.frame += 1;
                out.push(Outcome::Switched);
            }
            // The world opens the stash before it gets here.
            What::Barrel { .. } | What::Crux | What::Plain | What::Stash => {}
        }
        if !matches!(
            self.what,
            What::Door(_) | What::BloodFountain | What::PurifyingSpring
        ) {
            self.used = true;
        }
        if first_use && let Some(trap) = self.trap.take() {
            out.push(Outcome::Trap(trap));
        }
        out
    }

    /// The door as `doors` knows it, if this is one.
    pub fn as_door(&self) -> Option<doors::Door> {
        match self.what {
            What::Door(d) => Some(doors::Door {
                pos: self.square,
                side: d.side,
            }),
            _ => None,
        }
    }

    /// The tiles around this shut door were laid anew in `level`: it is
    /// put into the pillars that are there now.
    pub fn rehang_door(&mut self, theme: Theme, level: &mut Level) {
        if let Some(door) = self.as_door() {
            self.what = What::Door(DoorState::shut(theme, level, door));
        }
    }

    /// Opens a closed door (its pillars change in `level`).
    pub fn open_door(&mut self, theme: Theme, level: &mut Level) {
        if let What::Door(mut d) = self.what
            && !d.open
        {
            doors::open_door(
                theme,
                level,
                doors::Door {
                    pos: self.square,
                    side: d.side,
                },
            );
            d.open = true;
            d.blocked = false;
            self.frame = self.data().frame + 2;
            self.what = What::Door(d);
        }
    }

    /// Shuts an open door (its pillars go back in `level`). The caller
    /// checks the doorway is clear.
    pub fn close_door(&mut self, level: &mut Level) {
        if let What::Door(mut d) = self.what
            && d.open
        {
            let door = doors::Door {
                pos: self.square,
                side: d.side,
            };
            level.set_pillar(self.square, d.closed);
            level.set_special(self.square, 0);
            if let Some(frame) = d.frame {
                doors::restore_frame(level, door, frame);
            }
            d.open = false;
            d.blocked = false;
            self.frame = self.data().frame;
            self.what = What::Door(d);
        }
    }

    /// The Thaumaturgic shrine: an opened chest closes again, with new
    /// dice for what's inside.
    pub fn reclose_chest(&mut self, rng: &mut Rng) {
        if matches!(self.what, What::Chest { .. }) && self.used {
            self.used = false;
            self.frame -= 2;
            self.seed = u64::from(rng.next_u32()) << 32 | u64::from(rng.next_u32());
        }
    }

    /// Marks an open door as blocked (someone stands in the doorway).
    pub fn block_door(&mut self) {
        if let What::Door(mut d) = self.what {
            d.blocked = true;
            self.what = What::Door(d);
        }
    }
}

/// Makes the item an object drops. `depth` is the dungeon level (objects
/// make items at twice that), `difficulty` matters for gold, `found` the uniques found so far.
pub fn object_item(
    pick: ItemPick,
    (depth, difficulty): (u8, Difficulty),
    found: &mut u128,
    rng: &mut Rng,
) -> Item {
    let depth_i = i32::from(depth.max(1));
    let level = 2 * depth_i;
    let making = |good_only| Making {
        level,
        unique_chance: 1,
        good_only,
    };
    let make_from = |list: Vec<usize>, good: bool, found: &mut u128, rng: &mut Rng| {
        if list.is_empty() {
            return Item::gold_for_level(depth, difficulty, rng);
        }
        let base = list[rnd(rng, list.len() as i32) as usize];
        Item::make(base, making(good), found, rng)
    };
    match pick {
        ItemPick::Random => {
            if rnd(rng, 100) > 25 {
                return Item::gold_for_level(depth, difficulty, rng);
            }
            let list = droppable(false, rng.hellfire(), |b| b.min_level <= level);
            make_from(list, false, found, rng)
        }
        ItemPick::Useful => {
            let (healing, mana, portal) = (
                "potion_of_healing",
                "potion_of_mana",
                "scroll_of_town_portal",
            );
            let id = if rng.hellfire() {
                match rnd(rng, 7) {
                    0 | 3 if depth > 1 => portal,
                    0..=2 => healing,
                    3..=5 => mana,
                    _ => "oil",
                }
            } else {
                let drink = if rnd(rng, 2) == 0 { mana } else { healing };
                if depth > 1 && rnd(rng, 3) == 0 {
                    portal
                } else {
                    drink
                }
            };
            Item::plain(item_data::base(id), level, rng)
        }
        ItemPick::Book => {
            let list = droppable(false, rng.hellfire(), |b| {
                is_misc(b, Misc::Book) && b.min_level <= level
            });
            make_from(list, false, found, rng)
        }
        ItemPick::Scroll => {
            let list = droppable(false, rng.hellfire(), |b| {
                (is_misc(b, Misc::Scroll) || is_misc(b, Misc::TargetedScroll))
                    && b.min_level <= level
            });
            make_from(list, false, found, rng)
        }
        ItemPick::Kind { kind, good } => {
            let list = droppable(false, rng.hellfire(), |b| {
                b.kind == kind && b.min_level <= level
            });
            make_from(list, good, found, rng)
        }
    }
}

fn is_misc(base: &BaseItem, misc: Misc) -> bool {
    base.class == ItemClass::Misc && base.misc == Some(misc)
}

/// Where a level's quest objects go (see `docs/mechanics/quests.md`).
#[derive(Debug, Clone, Default)]
pub struct QuestPlaces {
    /// The game's quests that take place on this level.
    pub here: Vec<QuestId>,
    /// The quest set piece's top-left tile and its size in tiles.
    pub set_piece: Option<((i32, i32), (i32, i32))>,
    /// Objects the set piece's map file places (kind, square).
    pub map_objects: Vec<(usize, GridPos)>,
    /// The Poisoned Water Supply's entrance (candles stand around it).
    pub water_entrance: Option<GridPos>,
    /// The middle of the library set aside for Zhar the Mad.
    pub library: Option<GridPos>,
    /// Which of the three tales the story books tell (0–2, per game).
    pub tale: u8,
}

impl QuestPlaces {
    fn has(&self, quest: QuestId) -> bool {
        self.here.contains(&quest)
    }

    /// The square `offset` squares from the set piece's top-left square.
    fn piece_square(&self, (dx, dy): GridPos) -> Option<GridPos> {
        let ((x, y), _) = self.set_piece?;
        let (px, py) = tile_to_pillar(x, y);
        Some((px + dx, py + dy))
    }
}

/// What object placing needs to know about a level.
pub struct Placing<'a> {
    /// The finished level (pillars and their flags). Door pillars change
    /// as door objects are made.
    pub level: &'a mut Level,
    /// The generator's tile grid (Hell's hooked bodies look at it).
    pub tiles: &'a TileGrid,
    /// The level's theme.
    pub theme: Theme,
    /// Dungeon level 1–24.
    pub depth: u8,
    /// Squares taken by something else (monsters, the player's arrival
    /// square, stairs, quest areas).
    pub taken: &'a dyn Fn(GridPos) -> bool,
    /// Where the level's quest objects go.
    pub quests: &'a QuestPlaces,
}

/// Places a level's objects the way the original does: theme objects,
/// doors, barrels, chests and traps (see "Where objects go" in
/// `docs/mechanics/objects.md`). Theme spots (shrines, fountains,
/// libraries…) are ours: 2–4 of them on free 5 × 5 blocks.
pub fn place_objects(p: &mut Placing, rng: &mut Rng) -> Vec<Object> {
    let mut list = ObjectList {
        objects: Vec::new(),
        at: vec![None; GRID_SIZE * GRID_SIZE],
    };
    let depth = p.depth;
    list.quest_objects(p, rng);
    match p.theme {
        Theme::Cathedral => {
            list.random_big(p, rng, 10, 15, "sarcophagus");
            let size = GRID_SIZE as i32;
            for y in 0..size {
                for x in 0..size {
                    if p.level.pillar((x, y)) == Some(269) {
                        list.add(Object::new(object("brazier"), (x, y), depth, rng));
                    }
                }
            }
        }
        Theme::Catacombs => list.catacombs_torches(p, rng),
        Theme::Crypt => list.random_big(p, rng, 10, 15, "crypt_sarcophagus"),
        Theme::Caves | Theme::Nest => {}
        Theme::Hell => {
            list.hooked_bodies(p, rng);
            for id in [
                "tortured_man_1",
                "tortured_man_2",
                "tortured_man_3",
                "tortured_man_4",
                "tortured_woman_1",
                "tortured_woman_2",
                "tortured_woman_3",
                "decapitated_body",
            ] {
                list.random(p, rng, 2, 6, id);
            }
            list.random(p, rng, 1, 3, "cauldron");
        }
    }
    for door in doors::find_doors(p.theme, p.level) {
        list.add(Object::door(p.theme, p.level, door));
    }
    if !matches!(p.theme, Theme::Nest | Theme::Crypt) {
        list.theme_spots(p, rng);
    }
    list.barrels(p, rng);
    list.random(p, rng, 5, 10, "small_chest");
    list.random(p, rng, 3, 6, "chest");
    list.random(p, rng, 1, 5, "large_chest");
    if p.theme != Theme::Hell {
        list.wall_traps(p, rng);
    }
    if !matches!(p.theme, Theme::Cathedral | Theme::Crypt) {
        list.chest_traps(p.theme, rng);
    }
    list.objects
}

/// The objects of a level made from a map file (a quest level): the
/// map's own objects (kind, square), the Cathedral's braziers and the
/// doors. Nothing random: like the original, quest levels get no chests,
/// barrels or shrines of their own.
pub fn place_map_objects(
    level: &mut Level,
    theme: Theme,
    depth: u8,
    map_objects: &[(usize, GridPos)],
    rng: &mut Rng,
) -> Vec<Object> {
    let mut list = ObjectList {
        objects: Vec::new(),
        at: vec![None; GRID_SIZE * GRID_SIZE],
    };
    for &(kind, at) in map_objects {
        list.add(Object::new(kind, at, depth, rng));
    }
    if theme == Theme::Cathedral {
        let size = GRID_SIZE as i32;
        for y in 0..size {
            for x in 0..size {
                if level.pillar((x, y)) == Some(269) {
                    list.add(Object::new(object("brazier"), (x, y), depth, rng));
                }
            }
        }
    }
    for door in doors::find_doors(theme, level) {
        list.add(Object::door(theme, level, door));
    }
    list.objects
}

/// The square in the Crypt's last level by which Na-Krul's room is found: a
/// pillar of the wall that keeps him in.
pub fn na_kruls_wall(level: &Level) -> Option<GridPos> {
    const MARK: u16 = 289;
    let size = GRID_SIZE as i32;
    (0..size)
        .flat_map(|y| (0..size).map(move |x| (x, y)))
        .find(|&at| level.pillar(at) == Some(MARK))
}

/// Objects being placed, and which square holds which.
struct ObjectList {
    objects: Vec<Object>,
    at: Vec<Option<usize>>,
}

fn index(square: GridPos) -> Option<usize> {
    let size = GRID_SIZE as i32;
    (square.0 >= 0 && square.1 >= 0 && square.0 < size && square.1 < size)
        .then(|| (square.1 * size + square.0) as usize)
}

impl ObjectList {
    fn add(&mut self, object: Object) -> usize {
        let i = self.objects.len();
        for square in object.squares() {
            if let Some(s) = index(square) {
                self.at[s] = Some(i);
            }
        }
        self.objects.push(object);
        i
    }

    fn object_on(&self, square: GridPos) -> Option<usize> {
        index(square).and_then(|i| self.at[i])
    }

    /// The original's test for a free square: nothing there, not solid,
    /// and not one of the Cathedral's decorated floor pillars.
    fn free(&self, p: &Placing, square: GridPos) -> bool {
        index(square).is_some()
            && self.object_on(square).is_none()
            && !(p.taken)(square)
            && !p.level.flags(square).solid()
            && !(matches!(p.theme, Theme::Cathedral | Theme::Crypt)
                && p.level
                    .pillar(square)
                    .is_some_and(|n| (126..=142).contains(&n)))
    }

    fn block_free(
        &self,
        p: &Placing,
        at: GridPos,
        xs: std::ops::RangeInclusive<i32>,
        ys: std::ops::RangeInclusive<i32>,
    ) -> bool {
        ys.clone()
            .all(|dy| xs.clone().all(|dx| self.free(p, (at.0 + dx, at.1 + dy))))
    }

    fn random_square(rng: &mut Rng) -> GridPos {
        (16 + rnd(rng, 80), 16 + rnd(rng, 80))
    }

    /// `low` up to `high − 1` objects of kind `id`, each on a free 3 × 3
    /// block.
    fn random(&mut self, p: &Placing, rng: &mut Rng, low: i32, high: i32, id: &str) {
        let count = low + rnd(rng, high - low);
        for _ in 0..count {
            for _ in 0..20_000 {
                let at = Self::random_square(rng);
                if self.block_free(p, at, -1..=1, -1..=1) {
                    self.add(Object::new(object(id), at, p.depth, rng));
                    break;
                }
            }
        }
    }

    /// A random square whose block of `xs` × `ys` squares around it is
    /// free (20 000 tries).
    fn free_spot(
        &self,
        p: &Placing,
        rng: &mut Rng,
        xs: std::ops::RangeInclusive<i32>,
        ys: std::ops::RangeInclusive<i32>,
    ) -> Option<GridPos> {
        (0..20_000)
            .map(|_| Self::random_square(rng))
            .find(|&at| self.block_free(p, at, xs.clone(), ys.clone()))
    }

    /// Adds a quest object of kind `id` on `at` doing `thing`.
    fn add_quest(&mut self, p: &Placing, rng: &mut Rng, id: &str, at: GridPos, thing: QuestThing) {
        let mut object = Object::new(object(id), at, p.depth, rng);
        object.what = What::Quest(thing);
        object.frame = match thing {
            // Each tale has its own book.
            QuestThing::StoryBook { tale } => 5 - 2 * u32::from(tale),
            _ => object.data().frame,
        };
        self.add(object);
    }

    /// Adds a plain object of kind `id` on `at`.
    fn add_plain(&mut self, p: &Placing, rng: &mut Rng, id: &str, at: GridPos) {
        self.add(Object::new(object(id), at, p.depth, rng));
    }

    /// The quests' objects, like the original's (see "Quest objects" in
    /// `docs/mechanics/quests.md`).
    fn quest_objects(&mut self, p: &Placing, rng: &mut Rng) {
        let q = p.quests;
        let piece_rect = |grow: i32| {
            q.set_piece
                .map(|((x, y), (w, h))| ((x, y), (x + w + grow, y + h + grow)))
        };
        if p.depth == 9
            && let Some(at) = self.free_spot(p, rng, -2..=2, -2..=2)
        {
            self.add_quest(p, rng, "slain_hero", at, QuestThing::SlainHero);
        }
        if q.has(QuestId::BlackMushroom)
            && let Some(at) = self.free_spot(p, rng, -2..=2, -2..=2)
        {
            let patch = QuestThing::Holder("black_mushroom");
            self.add_quest(p, rng, "mushroom_patch", at, patch);
        }
        if matches!(p.depth, 4 | 8 | 12)
            && let Some((x, y)) = self.free_spot(p, rng, -3..=3, -2..=2)
        {
            let book = QuestThing::StoryBook { tale: q.tale };
            self.add_quest(p, rng, "story_book", (x, y), book);
            for (dx, dy) in [(-2, 1), (-2, 0), (-1, -1), (1, -1), (2, 0), (2, 1)] {
                self.add_plain(p, rng, "story_candle", (x + dx, y + dy));
            }
        }
        match p.theme {
            Theme::Cathedral => {
                if q.has(QuestId::Butcher) {
                    self.butchers_room(p, rng);
                }
                if q.has(QuestId::PoisonedWater)
                    && let Some((x, y)) = q.water_entrance
                {
                    for (dx, dy) in [(-2, 1), (3, 1), (-1, 2), (2, 2)] {
                        self.add_plain(p, rng, "story_candle", (x + dx, y + dy));
                    }
                }
                if q.has(QuestId::OgdensSign)
                    && let Some(at) = q.piece_square((10, 3))
                {
                    let chest = QuestThing::Holder("tavern_sign");
                    self.add_quest(p, rng, "sign_chest", at, chest);
                }
            }
            Theme::Catacombs => {
                if q.has(QuestId::MagicRock)
                    && let Some(at) = self.free_spot(p, rng, -2..=2, -2..=2)
                {
                    let stand = QuestThing::Holder("magic_rock");
                    self.add_quest(p, rng, "rock_stand", at, stand);
                }
                if q.has(QuestId::ChamberOfBone)
                    && let Some(at) = self.free_spot(p, rng, -2..=2, -2..=2)
                {
                    let book = QuestThing::Book {
                        quest: QuestId::ChamberOfBone,
                        opens: piece_rect(1),
                    };
                    self.add_quest(p, rng, "mythical_book", at, book);
                }
                if q.has(QuestId::HallsOfTheBlind)
                    && let Some(at) = self.free_spot(p, rng, -2..=2, -2..=2)
                {
                    let book = QuestThing::Book {
                        quest: QuestId::HallsOfTheBlind,
                        opens: piece_rect(1),
                    };
                    self.add_quest(p, rng, "book_of_the_blind", at, book);
                }
                if q.has(QuestId::Valor) {
                    if let Some(at) = q.piece_square((9, 24)) {
                        let book = QuestThing::Book {
                            quest: QuestId::Valor,
                            opens: None,
                        };
                        self.add_quest(p, rng, "book_of_blood", at, book);
                    }
                    if let Some(at) = q.piece_square((9, 16)) {
                        let pedestal = QuestThing::Pedestal { stones: 0 };
                        self.add_quest(p, rng, "pedestal_of_blood", at, pedestal);
                    }
                }
            }
            Theme::Caves | Theme::Nest => {}
            Theme::Crypt => self.crypt_books(p, rng),
            Theme::Hell => {
                if q.has(QuestId::WarlordOfBlood)
                    && let Some(at) = self.free_spot(p, rng, -2..=2, -2..=2)
                {
                    let book = QuestThing::Book {
                        quest: QuestId::WarlordOfBlood,
                        opens: piece_rect(0),
                    };
                    self.add_quest(p, rng, "steel_tome", at, book);
                }
                if q.has(QuestId::Lazarus)
                    && let Some((x, y)) = self.free_spot(p, rng, -2..=3, -3..=3)
                {
                    let stand = QuestThing::Holder("staff_of_lazarus");
                    self.add_quest(p, rng, "vile_stand", (x, y), stand);
                    for (id, (dx, dy)) in [
                        ("tortured_man_2", (0, 2)),
                        ("story_candle", (1, 2)),
                        ("tortured_man_3", (2, 2)),
                        ("tortured_woman_1", (0, -2)),
                        ("story_candle", (1, -2)),
                        ("tortured_woman_2", (2, -2)),
                    ] {
                        self.add_plain(p, rng, id, (x + dx, y + dy));
                    }
                }
            }
        }
        for &(kind, at) in &q.map_objects {
            self.add(Object::new(kind, at, p.depth, rng));
        }
    }

    /// The necromancer's journal, with candles around each page, and on the
    /// last level his grimoires and the lever by Na-Krul's wall.
    fn crypt_books(&mut self, p: &Placing, rng: &mut Rng) {
        let pages: &[u8] = match p.depth {
            21 => &[1],
            22 => &[2, 3],
            23 => &[4, 5],
            _ => &[],
        };
        for &page in pages {
            let Some((x, y)) = self.free_spot(p, rng, -3..=3, -2..=2) else {
                continue;
            };
            let book = QuestThing::CryptBook { page };
            self.add_quest(p, rng, "crypt_book", (x, y), book);
            for (dx, dy) in [(-2, 1), (-2, 0), (-1, -1), (1, -1), (2, 0), (2, 1)] {
                self.add_plain(p, rng, "crypt_candle", (x + dx, y + dy));
            }
        }
        let Some((x, y)) = na_kruls_wall(p.level) else {
            return;
        };
        self.add_quest(
            p,
            rng,
            "crypt_lever",
            (x + 3, y - 1),
            QuestThing::NaKrulLever,
        );
        let mut pages = vec![6, 7, 8];
        for at in [(x + 3, y), (x + 2, y - 3), (x + 2, y + 2)] {
            let page = pages.swap_remove(rng.below(pages.len() as u32) as usize);
            self.add_quest(p, rng, "crypt_book", at, QuestThing::CryptBook { page });
        }
    }

    /// The tortured souls and bodies of the Butcher's room, around each of
    /// its marked floor pillars (366).
    fn butchers_room(&mut self, p: &Placing, rng: &mut Rng) {
        let size = GRID_SIZE as i32;
        for y in 0..size {
            for x in 0..size {
                if p.level.pillar((x, y)) != Some(366) {
                    continue;
                }
                for (id, (dx, dy)) in [
                    ("tortured_soul_1", (0, 1)),
                    ("tortured_soul_3", (2, -1)),
                    ("tortured_soul_2", (0, 3)),
                    ("tortured_soul_4", (4, -1)),
                    ("tortured_soul_5", (0, 5)),
                    ("tortured_man_1", (1, 3)),
                    ("tortured_man_2", (4, 5)),
                    ("tortured_man_3", (2, 0)),
                    ("tortured_man_4", (3, 2)),
                    ("tortured_woman_1", (2, 4)),
                    ("tortured_woman_2", (2, 1)),
                    ("tortured_woman_3", (4, 2)),
                ] {
                    self.add_plain(p, rng, id, (x + dx, y + dy));
                }
            }
        }
    }

    /// Like [`ObjectList::random`], on a free 3 × 4 block (sarcophagi).
    fn random_big(&mut self, p: &Placing, rng: &mut Rng, low: i32, high: i32, id: &str) {
        let count = low + rnd(rng, high - low);
        for _ in 0..count {
            for _ in 0..20_000 {
                let at = Self::random_square(rng);
                if self.block_free(p, at, -1..=1, -2..=1) {
                    self.add(Object::new(object(id), at, p.depth, rng));
                    break;
                }
            }
        }
    }

    /// 3–7 groups of barrels (see the objects doc for how groups grow).
    fn barrels(&mut self, p: &Placing, rng: &mut Rng) {
        const STEPS: [GridPos; 8] = [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (-1, -1),
            (1, -1),
            (-1, 1),
            (1, 1),
        ];
        let (plain, explosive) = match p.theme {
            Theme::Nest => ("pod", "explosive_pod"),
            Theme::Crypt => ("urn", "explosive_urn"),
            _ => ("barrel", "explosive_barrel"),
        };
        let groups = 3 + rnd(rng, 5);
        for _ in 0..groups {
            let mut at = Self::random_square(rng);
            let mut tries = 0;
            while !self.free(p, at) {
                at = Self::random_square(rng);
                tries += 1;
                if tries > 20_000 {
                    return;
                }
            }
            let first = if rnd(rng, 4) == 0 { explosive } else { plain };
            self.add(Object::new(object(first), at, p.depth, rng));
            let mut count = 1;
            let mut chance = 0;
            let mut found = true;
            while found && rnd(rng, chance) == 0 {
                found = false;
                for _ in 0..3 {
                    let (dx, dy) = STEPS[rnd(rng, 8) as usize];
                    at = (at.0 + dx, at.1 + dy);
                    if self.free(p, at) {
                        found = true;
                        break;
                    }
                }
                if found {
                    let id = if rnd(rng, 5) == 0 { explosive } else { plain };
                    self.add(Object::new(object(id), at, p.depth, rng));
                    count += 1;
                }
                chance = count / 2;
            }
        }
    }

    /// Catacombs wall torches: on pillars 0 and 4 one in three gets a torch
    /// on it, on 36 and 40 one in ten gets one on the square in front.
    fn catacombs_torches(&mut self, p: &Placing, rng: &mut Rng) {
        let size = GRID_SIZE as i32;
        for y in 0..size {
            for x in 0..size {
                let (id, at, chance) = match p.level.pillar((x, y)) {
                    Some(0) => ("torch_left_2", (x, y), 3),
                    Some(4) => ("torch_right_2", (x, y), 3),
                    Some(36) => ("torch_left", (x - 1, y), 10),
                    Some(40) => ("torch_right", (x, y - 1), 10),
                    _ => continue,
                };
                if rnd(rng, chance) == 0 && self.object_on(at).is_none() {
                    self.add(Object::new(object(id), at, p.depth, rng));
                }
            }
        }
    }

    /// Hell's bodies hanging on walls: on wall tiles with floor in front,
    /// one in six.
    fn hooked_bodies(&mut self, p: &Placing, rng: &mut Rng) {
        let n = crate::dungeon::DUN_SIZE;
        for ty in 0..n {
            for tx in 0..n {
                let tile = p.tiles.get(tx, ty);
                if tile != 1 && tile != 2 {
                    continue;
                }
                if rnd(rng, 6) != 0 {
                    continue;
                }
                let (px, py) = tile_to_pillar(tx, ty);
                if tile == 1 && p.tiles.get(tx + 1, ty) == 6 {
                    let id = ["tortured_soul_1", "tortured_soul_2", "tortured_soul_5"]
                        [rnd(rng, 3) as usize];
                    self.add(Object::new(object(id), (px + 1, py), p.depth, rng));
                } else if tile == 2 && p.tiles.get(tx, ty + 1) == 6 {
                    let id = ["tortured_soul_3", "tortured_soul_4"][rnd(rng, 2) as usize];
                    self.add(Object::new(object(id), (px, py), p.depth, rng));
                }
            }
        }
    }

    /// Our theme spots: 2–4 of the original's theme room centerpieces,
    /// each on a free 5 × 5 block.
    fn theme_spots(&mut self, p: &Placing, rng: &mut Rng) {
        // Zhar's library comes first, on the spot set aside for it.
        if let Some(at) = p.quests.library {
            self.library(p, rng, at);
        }
        let mut choices = vec![
            "shrine",
            "shrine",
            "blood_fountain",
            "purifying_spring",
            "murky_pool",
            "fountain_of_tears",
            "library",
            "armor_stand",
            "weapon_rack",
        ];
        if p.theme != Theme::Cathedral {
            choices.push("goat_shrine");
        }
        if p.depth >= 5 {
            choices.push("skeleton_room");
        }
        let count = 2 + rnd(rng, 3);
        for _ in 0..count {
            let theme = choices[rnd(rng, choices.len() as i32) as usize];
            let Some(at) = (0..2_000)
                .map(|_| Self::random_square(rng))
                .find(|&at| self.block_free(p, at, -2..=2, -2..=2))
            else {
                return;
            };
            let (x, y) = at;
            match theme {
                "shrine" => {
                    let id = if rnd(rng, 2) == 0 {
                        "shrine_left"
                    } else {
                        "shrine_right"
                    };
                    self.add(Object::new(object(id), at, p.depth, rng));
                }
                "library" => self.library(p, rng, at),
                "skeleton_room" => {
                    self.add(Object::new(object("skeleton_tome"), at, p.depth, rng));
                    self.add(Object::new(
                        object("banner_left"),
                        (x - 2, y - 2),
                        p.depth,
                        rng,
                    ));
                    self.add(Object::new(
                        object("banner_right"),
                        (x + 2, y - 2),
                        p.depth,
                        rng,
                    ));
                }
                id => {
                    self.add(Object::new(object(id), at, p.depth, rng));
                }
            }
        }
    }

    /// A library around `at`: two bookcases behind a book stand between
    /// two candles.
    fn library(&mut self, p: &Placing, rng: &mut Rng, (x, y): GridPos) {
        self.add_plain(p, rng, "bookcase_left", (x - 1, y - 2));
        self.add_plain(p, rng, "bookcase_right", (x + 1, y - 2));
        self.add_plain(p, rng, "library_book", (x, y));
        self.add_plain(p, rng, "library_candle", (x - 2, y));
        self.add_plain(p, rng, "library_candle", (x + 2, y));
    }

    /// Wall traps tied to doors, chests, sarcophagi and levers.
    fn wall_traps(&mut self, p: &Placing, rng: &mut Rng) {
        let chance = match p.depth {
            1 => 10,
            2..=4 => 15,
            5..=6 => 20,
            _ => 25,
        };
        let count = self.objects.len();
        for i in 0..count {
            let trigger = &self.objects[i];
            if !trigger.data().trap_trigger || rnd(rng, 100) >= chance {
                continue;
            }
            let (x, y) = trigger.square;
            let left = rnd(rng, 2) == 0;
            let step = if left { (-1, 0) } else { (0, -1) };
            let mut at = (x + step.0, y + step.1);
            while index(at).is_some() && !p.level.flags(at).solid() {
                at = (at.0 + step.0, at.1 + step.1);
            }
            let far_enough = (x - at.0).max(y - at.1) > 1;
            if index(at).is_none()
                || !far_enough
                || !p.level.flags(at).trap()
                || self.object_on(at).is_some()
            {
                continue;
            }
            let id = if left {
                "wall_trap_left"
            } else {
                "wall_trap_right"
            };
            // Hellfire's levels have the traps of those above them.
            let strength = match p.theme {
                Theme::Nest => p.depth - 4,
                Theme::Crypt => p.depth - 8,
                _ => p.depth,
            };
            let shot = match rnd(rng, i32::from(strength) / 3 + 1) {
                0 => TrapShot::Arrow,
                1 => TrapShot::Firebolt,
                _ => TrapShot::Lightning,
            };
            self.objects[i].trap = Some(Trap { shot, from: at });
            self.add(Object::new(object(id), at, p.depth, rng));
        }
    }

    /// One chest in ten is trapped (Catacombs and deeper).
    fn chest_traps(&mut self, theme: Theme, rng: &mut Rng) {
        for chest in &mut self.objects {
            if !matches!(chest.what, What::Chest { .. }) || chest.trap.is_some() {
                continue;
            }
            if rnd(rng, 100) >= 10 {
                continue;
            }
            let kinds = if theme == Theme::Catacombs { 2 } else { 3 };
            let shot =
                [TrapShot::Arrow, TrapShot::FireArrow, TrapShot::Nova][rnd(rng, kinds) as usize];
            chest.trap = Some(Trap {
                shot,
                from: chest.square,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An open level: floor everywhere, nothing solid.
    fn open_level() -> Level {
        Level::filled(13, vec![d1_formats::PillarFlags::default(); 600])
    }

    fn placed(theme: Theme, depth: u8, seed: u64) -> Vec<Object> {
        let mut level = open_level();
        let tiles = TileGrid::filled(13);
        let taken = |_: GridPos| false;
        let quests = QuestPlaces::default();
        let mut p = Placing {
            level: &mut level,
            tiles: &tiles,
            theme,
            depth,
            taken: &taken,
            quests: &quests,
        };
        place_objects(&mut p, &mut Rng::new(seed))
    }

    fn count(objects: &[Object], ids: &[&str]) -> usize {
        objects
            .iter()
            .filter(|o| ids.contains(&o.data().id.as_str()))
            .count()
    }

    #[test]
    fn being_on_a_square_agrees_with_the_squares_taken_up() {
        let mut dice = Rng::new(4);
        for (id, count) in [("barrel", 1), ("sarcophagus", 2), ("murky_pool", 4)] {
            let o = Object::new(object(id), (20, 20), 5, &mut dice);
            let taken: Vec<GridPos> = o.squares().collect();
            assert_eq!(taken.len(), count, "{id}");
            for p in (17..24).flat_map(|y| (17..24).map(move |x| (x, y))) {
                assert_eq!(o.is_on(p), taken.contains(&p), "{id} on {p:?}");
            }
        }
    }

    #[test]
    fn levels_get_their_chests_and_barrels() {
        let themes = [
            (Theme::Cathedral, 2),
            (Theme::Catacombs, 6),
            (Theme::Caves, 10),
            (Theme::Hell, 14),
        ];
        for (theme, depth) in themes {
            for seed in 0..5 {
                let objects = placed(theme, depth, seed);
                let small = count(&objects, &["small_chest"]);
                assert!((5..=9).contains(&small), "{theme:?}: {small} small chests");
                assert!((3..=5).contains(&count(&objects, &["chest"])));
                assert!((1..=4).contains(&count(&objects, &["large_chest"])));
                assert!(count(&objects, &["barrel", "explosive_barrel"]) >= 9);
                // Nothing shares a square.
                let mut squares: Vec<GridPos> = objects.iter().flat_map(|o| o.squares()).collect();
                let all = squares.len();
                squares.sort_unstable();
                squares.dedup();
                assert_eq!(squares.len(), all, "{theme:?}");
            }
        }
        let cathedral = placed(Theme::Cathedral, 2, 8);
        assert!((10..=14).contains(&count(&cathedral, &["sarcophagus"])));
        let hell = placed(Theme::Hell, 14, 8);
        assert!((1..=2).contains(&count(&hell, &["cauldron"])));
    }

    #[test]
    fn doors_start_closed_and_open_and_shut() {
        let mut level = open_level();
        level.set_pillar((30, 30), 12); // a Catacombs door, generated open
        let door = doors::find_doors(Theme::Catacombs, &level)[0];
        let mut object = Object::door(Theme::Catacombs, &mut level, door);
        assert_eq!(level.pillar(door.pos), Some(537), "closed when placed");
        assert_eq!(object.name().as_deref(), Some("Closed Door"));
        object.open_door(Theme::Catacombs, &mut level);
        assert_eq!(level.pillar(door.pos), Some(12));
        assert_eq!(
            level.special(door.pos),
            Some(5),
            "the arch over the doorway"
        );
        assert_eq!(object.name().as_deref(), Some("Open Door"));
        object.block_door();
        assert_eq!(object.name().as_deref(), Some("Blocked Door"));
        object.close_door(&mut level);
        assert_eq!(level.pillar(door.pos), Some(537));
        assert_eq!(level.special(door.pos), None);
    }

    #[test]
    fn a_cathedral_door_puts_its_frame_back() {
        let mut level = open_level();
        level.set_pillar((30, 30), 43);
        level.set_pillar((30, 29), 49);
        let door = doors::find_doors(Theme::Cathedral, &level)[0];
        let mut object = Object::door(Theme::Cathedral, &mut level, door);
        object.open_door(Theme::Cathedral, &mut level);
        assert_eq!(level.pillar((30, 30)), Some(392));
        assert_eq!(level.pillar((30, 29)), Some(410));
        object.close_door(&mut level);
        assert_eq!(level.pillar((30, 30)), Some(43));
        assert_eq!(level.pillar((30, 29)), Some(49));
    }

    #[test]
    fn chests_open_once_and_spill_their_contents() {
        let mut rng = Rng::new(1);
        let mut chest = Object::new(object("large_chest"), (20, 20), 3, &mut rng);
        chest.what = What::Chest {
            count: 3,
            useful: false,
        };
        chest.trap = Some(Trap {
            shot: TrapShot::Arrow,
            from: (20, 20),
        });
        let frame = chest.frame;
        let out = chest.use_it(3, true, true);
        assert_eq!(
            out.iter()
                .filter(|o| **o == Outcome::Drop(ItemPick::Random))
                .count(),
            3
        );
        assert!(matches!(out.last(), Some(Outcome::Trap(_))));
        assert_eq!(chest.frame, frame + 2);
        assert!(chest.use_it(3, true, true).is_empty(), "already open");
        assert_eq!(chest.name(), None);
    }

    #[test]
    fn barrels_break_into_items_skeletons_or_fire() {
        let mut rng = Rng::new(2);
        let mut barrel = Object::new(object("barrel"), (20, 20), 1, &mut rng);
        barrel.what = What::Barrel {
            explosive: false,
            roll: 9,
            useful: false,
        };
        assert!(barrel.is_solid());
        assert_eq!(barrel.smash(), [Outcome::Skeleton]);
        assert!(!barrel.is_solid() && barrel.animating);
        assert!(barrel.smash().is_empty(), "broken already");
        let mut bomb = Object::new(object("explosive_barrel"), (21, 20), 1, &mut rng);
        assert_eq!(bomb.smash(), [Outcome::Explode]);
        for _ in 0..20 {
            bomb.tick();
        }
        assert_eq!(bomb.frame, 10, "the break animation ends on its last frame");
    }

    #[test]
    fn object_items_follow_the_original_odds() {
        let mut rng = Rng::new(3);
        let mut found = 0;
        let mut gold = 0;
        for _ in 0..2000 {
            if object_item(
                ItemPick::Random,
                (4, Difficulty::Normal),
                &mut found,
                &mut rng,
            )
            .is_gold()
            {
                gold += 1;
            }
        }
        assert!((1400..1600).contains(&gold), "about 74% gold: {gold}");
        for _ in 0..50 {
            let useful = object_item(
                ItemPick::Useful,
                (1, Difficulty::Normal),
                &mut found,
                &mut rng,
            );
            assert!(
                useful.data().id.starts_with("potion_of_"),
                "no portals on level 1"
            );
            let book = object_item(
                ItemPick::Book,
                (8, Difficulty::Normal),
                &mut found,
                &mut rng,
            );
            assert_eq!(book.data().misc, Some(Misc::Book));
            let armor = object_item(
                ItemPick::Kind {
                    kind: ItemKind::LightArmor,
                    good: true,
                },
                (3, Difficulty::Normal),
                &mut found,
                &mut rng,
            );
            assert_eq!(armor.kind(), ItemKind::LightArmor);
        }
    }

    #[test]
    fn the_fountain_of_tears_moves_a_point_between_two_stats() {
        let mut rng = Rng::new(4);
        for _ in 0..50 {
            let o = Object::new(object("fountain_of_tears"), (20, 20), 3, &mut rng);
            let What::Tears { down, up } = o.what else {
                panic!("not tears");
            };
            assert!(down < 4 && up < 4 && down != up);
        }
    }
}
