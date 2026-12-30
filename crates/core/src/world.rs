//! The area the player is in (Tristram or one dungeon level) with its
//! heroes, townspeople, monsters, missiles and stairs, advanced one tick at
//! a time. The game turns input into commands here and draws the result.

use d1_formats::MapTile;

use crate::arena::Arena;
use crate::automap::Automap;
use crate::character::{Character, Class, POINT};
use crate::combat;
use crate::difficulty::Difficulty;
use crate::direction::Direction;
use crate::dungeon::{self, Dungeon, Stairs, Theme, TileGrid};
use crate::floor::{FloorItem, landing_square, level_potions};
use crate::inventory::BodySlot;
use crate::item::{
    DropChoice, Item, Making, Quality, droppable, monster_drop, rnd, unique_monster_drop,
};
use crate::item_data::{self, ItemClass};
use crate::level::{GRID_SIZE, GridPos, Level, LevelChange, pillar_at};
use crate::light::{self, LightMap, Vision};
use crate::missile::{ARROW_SPEED, Kind as MissileKind, Missile, Owner};
use crate::monster::{ALERT_TICKS, Corpse, DIABLO, Goal, Mode, Monster, MonsterId, distance};
use crate::monster_ai::{self, Effect, Surroundings, grid_index};
use crate::monster_data::{Ability, Ai, Drops};
use crate::object::{Object, ShrineKind};
use crate::path::{Terrain, step};
use crate::player::{FAST_PACE, Player, PlayerEvent, WALK_PACE};
use crate::quest::{QuestId, Quests, Status};
use crate::quest_level::QuestLevel;
use crate::rng::{Dice, Rng};
use crate::save::names;
use crate::sound::{Heard, MonsterSound};
use crate::spawn;
pub use crate::speech::HeroLine;
use crate::speech::{LineId, Speech, speech};
use crate::spell::{Source, Spell};
use crate::town;
pub use saved::SavedArea;

use crate::towners::{Towner, TownerData, town_people};
use crate::unique_data::{unique_index, uniques as uniques_table};

mod aim;
pub use aim::Target;
mod battle;
mod blows;
mod changes;
mod ending;
mod hellfire;
pub use ending::Ending;
mod lights;
pub use lights::CATHEDRAL_WALLS;
mod magic;
mod objects;
mod packs;
mod party;
mod pit;
pub use party::{HeroId, MAX_HEROES};
pub use pit::{PASSAGE_EVERY, PIT_LEVEL, Pit};
mod quest_levels;
mod quests;
mod realm;
pub use realm::Realm;
mod saved;
mod shared;
pub use shared::{Order, Scene, Snapshot};
mod sounds;
mod talkers;

/// Where a new game starts in town (by the well).
pub const TOWN_START: GridPos = (75, 68);
/// The town square that leads down into the Cathedral.
pub const TOWN_STAIRS_DOWN: GridPos = (25, 29);
/// Where hero `owner`'s town portal opens in town (who comes through steps
/// out one square south-east of it).
pub fn town_portal(owner: HeroId) -> GridPos {
    (57 + 2 * i32::from(owner), 40)
}
/// Where the player appears in town after coming up from level 1.
pub const TOWN_FROM_BELOW: GridPos = (25, 31);
/// Where the zombie who leads into the pit stands, in the graveyard (see
/// `data/towners.ron`).
pub const GRAVE_KEEPER: GridPos = (36, 27);
/// Where the hero appears in town after the pit: before the zombie.
pub const FROM_THE_PIT: GridPos = (36, 29);

/// Which place a world is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Area {
    /// Tristram.
    Town,
    /// Dungeon level 1–24.
    Dungeon(u8),
    /// A quest level.
    Quest(QuestLevel),
    /// The pit (our own): waves of monsters in one closed room.
    Pit,
}

impl Area {
    /// A tick goes by for `hero` here: what only counts the time.
    pub fn time_passes(self, hero: &mut Character) {
        if !hero.is_dead() {
            hero.record.played_ticks += 1;
        }
        if self != Area::Town {
            // Ogden's boost runs down in the dungeon; Wirt has new boxes.
            hero.rested_ticks = hero.rested_ticks.saturating_sub(1);
            hero.boxes_this_visit = 0;
            if let Area::Dungeon(depth) = self {
                hero.record.deepest = hero.record.deepest.max(depth);
            }
        }
    }

    /// Where taking `stairs` from here leads, if anywhere. A quest level's
    /// way up leads back to the level its entrance is on.
    pub fn through(self, stairs: Stairs) -> Option<Area> {
        match (self, stairs) {
            (Area::Town, Stairs::Down) => Some(Area::Dungeon(1)),
            (Area::Town, Stairs::Town(depth)) => Some(Area::Dungeon(depth)),
            (Area::Town, Stairs::Up) => None,
            (Area::Dungeon(_), Stairs::Town(_)) => Some(Area::Town),
            (Area::Dungeon(depth), Stairs::Up) if dungeon::leads_to_town(depth) => Some(Area::Town),
            (Area::Dungeon(depth), Stairs::Up) => Some(Area::Dungeon(depth - 1)),
            (Area::Dungeon(depth), Stairs::Down) => {
                (!dungeon::is_bottom(depth)).then_some(Area::Dungeon(depth + 1))
            }
            (Area::Quest(q), Stairs::Up) => Some(Area::Dungeon(q.depth())),
            (Area::Quest(_) | Area::Pit, _) => None,
        }
    }

    /// How the hero arrives after taking `stairs` from here.
    pub fn arrival_through(self, stairs: Stairs) -> Arrival {
        match self {
            Area::Quest(q) => Arrival::BackFrom(q),
            Area::Dungeon(depth @ (dungeon::NEST_DEPTH | dungeon::CRYPT_DEPTH))
                if stairs == Stairs::Up =>
            {
                Arrival::Stairs(Stairs::Town(depth))
            }
            _ => Arrival::Stairs(stairs),
        }
    }

    /// The area's name as the player sees it.
    pub fn name(self) -> String {
        match self {
            Area::Town => "Tristram".to_string(),
            Area::Dungeon(depth) => level_name(depth),
            Area::Quest(q) => q.name().to_string(),
            Area::Pit => "The Pit".to_string(),
        }
    }

    /// What the automap's corner says about where this is (nothing in
    /// town, which has no map).
    pub fn map_label(self) -> Option<String> {
        match self {
            Area::Town => None,
            Area::Dungeon(depth) => Some(format!("Level: {}", level_number(depth))),
            Area::Quest(q) => Some(q.name().to_string()),
            Area::Pit => Some("The Pit".to_string()),
        }
    }
}

/// A dungeon level's number as the player knows it: the Nest's and the
/// Crypt's levels are counted by themselves.
fn level_number(depth: u8) -> String {
    match Theme::of_depth(depth) {
        Theme::Nest => format!("Nest {}", depth + 1 - dungeon::NEST_DEPTH),
        Theme::Crypt => format!("Crypt {}", depth + 1 - dungeon::CRYPT_DEPTH),
        _ => depth.to_string(),
    }
}

/// What a dungeon level is called ("Level 3", "Nest 2").
fn level_name(depth: u8) -> String {
    match Theme::of_depth(depth) {
        Theme::Nest | Theme::Crypt => level_number(depth),
        _ => format!("Level {depth}"),
    }
}

/// How the hero comes into an area: it decides where they appear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Arrival {
    /// A new game, or a jump straight there: the town's start square, a
    /// level's up stairs, a quest level's arrival square.
    Start,
    /// Took stairs going this way: down stairs lead to the new level's up
    /// stairs and the other way round.
    Stairs(Stairs),
    /// Through this hero's town portal: next to it.
    Portal(HeroId),
    /// Into a quest level through its entrance: its arrival square.
    Entrance,
    /// Back from a quest level: next to its entrance.
    BackFrom(QuestLevel),
    /// Back from the pit: before the zombie in the graveyard.
    FromPit,
}

/// A text of the program's own. (It needs a name: serde would want to borrow
/// a plain `&'static str` from what it reads.)
pub type Text = &'static str;

/// Something the game should react to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WorldEvent {
    /// The player reached townsperson number `0` and starts talking.
    Talk(usize),
    /// The player reached the stash in town: the game opens it.
    OpenStash,
    /// The player stopped on stairs, a quest level's entrance or a red
    /// portal: the game moves them to this area, arriving this way.
    Travel(Area, Arrival),
    /// The player gained a level (or several).
    LevelUp,
    /// The player's death animation has finished.
    PlayerDied,
    /// The player picked up the floor item they went for.
    PickedUp,
    /// The player went for an item but there was no room for it.
    NoRoom,
    /// A worn item wore out and broke.
    ItemBroke,
    /// The player stepped into a town portal. (With several heroes it becomes
    /// [`WorldEvent::Travel`] in [`Realm::tick`].)
    Portal,
    /// Another hero has called the dead player back to life.
    Revived,
    /// A spell or skill needs the player to pick an item (Identify, the
    /// Warrior's repair, the Sorcerer's recharge).
    ChooseItem(Spell),
    /// The player used a shrine of this kind.
    Shrine(ShrineKind),
    /// The player read a book (the game shows its text and plays it).
    Read(Reading),
    /// The hero says something about what they tried.
    HeroSays(HeroLine),
    /// A quest monster speaks (a line in `data/speech.ron`); the game
    /// calls [`World::speech_over`] once it's over or the player closed it.
    MonsterSays(#[serde(with = "names::line")] LineId),
    /// A sound to play (a file in DIABDAT.MPQ).
    Sound(#[serde(with = "names::text")] Text),
    /// A short message to show.
    Message(#[serde(with = "names::text")] Text),
    /// The area's palette changed (the Poisoned Water Supply's water
    /// turned clean): the game loads it again.
    PaletteChanged,
    /// Diablo is dead and the view has rested on him: the game is won.
    Victory,
    /// A wave of the pit came (new monster types may need their pictures).
    WaveBegins,
}

/// What is heard on first coming to a level (see "Coming to a level" in
/// `docs/mechanics/dialogue.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Greeting {
    /// The hero says something.
    Hero(HeroLine),
    /// A sound plays.
    Sound(&'static str),
    /// Someone far away speaks: the line's text box opens.
    Says(crate::speech::LineId),
}

/// A book the hero reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Reading {
    /// A quest's book (the Book of the Blind…).
    Quest(QuestId),
    /// A story book: which of the three tales (0–2), and the level it's
    /// on (4, 8 or 12).
    Story {
        /// 0–2.
        tale: u8,
        /// 4, 8 or 12.
        depth: u8,
    },
    /// A page of the necromancer's journal (1–5) or one of his grimoires
    /// (6–8), in the Crypt.
    Crypt(u8),
    /// The note that its three torn pieces make.
    CryptNote,
}

impl Reading {
    /// What the book is called.
    pub fn title(self) -> &'static str {
        match self {
            Reading::Quest(quest) => quest.data().name.as_str(),
            Reading::Story { .. } => "An Ancient Tome",
            Reading::Crypt(1..=5) => "Journal of the Necromancer",
            Reading::Crypt(_) => "Necromancer's Grimoire",
            Reading::CryptNote => "Cathedral Note",
        }
    }

    /// What is read out: the hero reads the quest books, a narrator the
    /// story books (one page per level of the tale).
    pub fn speech(self) -> Option<&'static Speech> {
        let id = match self {
            Reading::Quest(QuestId::HallsOfTheBlind) => "blinding".to_string(),
            Reading::Quest(QuestId::Valor) => "bloody".to_string(),
            Reading::Quest(QuestId::ChamberOfBone) => "boner".to_string(),
            Reading::Quest(QuestId::WarlordOfBlood) => "bloodwar".to_string(),
            Reading::Quest(_) => return None,
            Reading::Crypt(page @ 1..=5) => format!("book{}", page + 3),
            Reading::Crypt(6) => "booka".to_string(),
            Reading::Crypt(7) => "bookb".to_string(),
            Reading::Crypt(_) => "bookc".to_string(),
            Reading::CryptNote => "book9".to_string(),
            Reading::Story { tale, depth } => format!("book{}{}", tale + 1, depth / 4),
        };
        Some(speech(&id))
    }
}

/// Where the player appears in town (`dungeon` is `None`) or on a dungeon
/// level after taking `arrived_by` (see [`World::load`]).
fn arrival_square(dungeon: Option<&Dungeon>, arrival: Arrival) -> GridPos {
    match (dungeon, arrival) {
        (None, Arrival::Stairs(Stairs::Up)) => TOWN_FROM_BELOW,
        (None, Arrival::Stairs(Stairs::Town(depth))) => {
            town::way_to(depth).map_or(TOWN_FROM_BELOW, |way| way.arrival)
        }
        (None, Arrival::FromPit) => FROM_THE_PIT,
        (None, _) => TOWN_START,
        (Some(d), Arrival::Stairs(Stairs::Up)) => {
            d.arrive_from_below.unwrap_or(d.arrive_from_above)
        }
        (Some(d), Arrival::Stairs(Stairs::Town(_))) => {
            d.arrive_from_town.unwrap_or(d.arrive_from_above)
        }
        (Some(d), Arrival::BackFrom(q)) => d
            .quest_entrances
            .iter()
            .find(|&&(quest, _)| quest == q.quest())
            .map_or(d.arrive_from_above, |&(_, at)| step(at, q.back_step())),
        (Some(d), _) => d.arrive_from_above,
    }
}

/// The level plus who blocks which square: what walking needs to know.
#[derive(Debug, Clone)]
pub struct WalkMap {
    /// The area's layout.
    pub level: Level,
    /// Squares taken by townspeople.
    occupied: Vec<bool>,
    /// The monster on each square (both squares while it walks).
    monster_at: Vec<Option<MonsterId>>,
    /// Squares a solid object (a barrel, a chest…) stands on.
    object_blocked: Vec<bool>,
    /// Squares the heroes other than the acting one stand on or step onto.
    heroes: Vec<GridPos>,
}

impl WalkMap {
    fn new(level: Level) -> WalkMap {
        WalkMap {
            level,
            occupied: vec![false; GRID_SIZE * GRID_SIZE],
            monster_at: vec![None; GRID_SIZE * GRID_SIZE],
            object_blocked: vec![false; GRID_SIZE * GRID_SIZE],
            heroes: Vec::new(),
        }
    }

    fn index(pos: GridPos) -> Option<usize> {
        grid_index(pos)
    }

    /// The monster on `pos`, if any.
    pub fn monster_on(&self, pos: GridPos) -> Option<MonsterId> {
        Self::index(pos).and_then(|i| self.monster_at[i])
    }

    /// Moves monster `id` in the grid from squares `before` to `after`.
    fn move_monster(&mut self, id: MonsterId, before: &[GridPos], after: &[GridPos]) {
        for &pos in before {
            if let Some(i) = Self::index(pos)
                && self.monster_at[i] == Some(id)
            {
                self.monster_at[i] = None;
            }
        }
        for &pos in after {
            if let Some(i) = Self::index(pos) {
                self.monster_at[i] = Some(id);
            }
        }
    }
}

impl Terrain for WalkMap {
    fn walkable(&self, pos: GridPos) -> bool {
        Self::index(pos).is_some_and(|i| {
            !self.occupied[i] && self.monster_at[i].is_none() && !self.object_blocked[i]
        }) && !self.level.flags(pos).solid()
            && !self.heroes.contains(&pos)
    }

    fn wall(&self, pos: GridPos) -> bool {
        self.level.flags(pos).solid() || Self::index(pos).is_some_and(|i| self.object_blocked[i])
    }

    fn friend_on(&self, pos: GridPos) -> bool {
        self.heroes.contains(&pos)
    }
}

/// A level as it was made, before anything happened there.
#[derive(Debug, Clone)]
struct Made {
    level: Level,
    /// Its tiles (none in town).
    tiles: Option<TileGrid>,
    /// How the hunt for Diablo stood then: level 15 is made with its gate
    /// shut or open after it.
    diablo: Status,
}

/// One area with everyone in it.
#[derive(Debug, Clone)]
pub struct World {
    /// The level as it was made, to tell what has changed.
    made: Made,
    /// Which area this is.
    pub area: Area,
    /// The generated dungeon level (`None` in town).
    pub dungeon: Option<Dungeon>,
    /// The town's other ways down, and how the town looks with them open.
    town_ways: Vec<(u8, Vec<LevelChange>)>,
    /// Layout and blocked squares.
    pub map: WalkMap,
    /// The acting hero: the only one, or the one whose turn it is. Much of
    /// what follows is theirs alone (see `world/party.rs`).
    pub player: Player,
    /// The acting hero's number.
    hero: HeroId,
    /// The other heroes here.
    others: Vec<party::Member>,
    /// Nobody is here: the acting hero is only who was here last.
    deserted: bool,
    /// Several heroes play: monsters are harder to kill, and the dead leave
    /// their things behind.
    several: bool,
    /// What heroes who have left know of this area.
    memories: Vec<party::Memory>,
    /// The acting hero has something to do, as the computer says on which
    /// the game runs (see [`World::follow`]).
    busy_elsewhere: bool,
    /// The townspeople (none in the dungeon).
    pub towners: Vec<Towner>,
    /// Stairs squares: stopping on one leads up or down.
    pub stairs: Vec<(GridPos, Stairs)>,
    /// What the player sees and has explored.
    pub vision: Vision,
    /// The level's map, as far as the player has explored it (`None` in
    /// town: Diablo has no town map).
    pub automap: Option<Automap>,
    /// The monsters (none in town).
    pub monsters: Arena<Monster>,
    /// Bodies of dead monsters.
    pub corpses: Vec<Corpse>,
    /// Missiles: arrows, spells, walls of fire, portals.
    pub missiles: Vec<Missile>,
    /// Ticks left of Infravision (monsters show through the dark).
    pub infravision: u32,
    /// Ticks left of Search (the names of all things are shown).
    pub searching: u32,
    /// The spell the player is casting and where it comes from.
    pending_cast: Option<(Spell, Source)>,
    /// Ticks the player can't be hurt (casting Flash).
    invincible: u32,
    /// Ticks nothing hurts the player: with others in the game a level
    /// doesn't wait until the newcomer sees it.
    safe: u32,
    /// A spell killed a monster and that brought a level up this tick.
    level_up: bool,
    /// Items on the ground.
    pub items: Vec<FloorItem>,
    /// The square of the floor item the player is walking to, to pick up.
    pickup_target: Option<GridPos>,
    /// A worn item broke this tick (reported as [`WorldEvent::ItemBroke`]).
    broke: bool,
    /// The square [`World::vision`] was last worked out from.
    seen_from: Option<GridPos>,
    /// Who the player is walking up to, to talk.
    talk_target: Option<usize>,
    /// Cow clicks in a row (see [`World::talk_with`]).
    cow_clicks: u8,
    /// The hero's next answer to a cow.
    cow_line: u8,
    /// Something the hero says, reported with the next tick's events.
    hero_line: Option<HeroLine>,
    /// A quest monster's words, reported with the next tick's events.
    monster_line: Option<&'static str>,
    /// What is heard on first coming to some levels, and the tick it's
    /// due on.
    greeting: Option<(u64, Greeting)>,
    /// The monsters stand still, frozen as they are (while a text box is
    /// open in a game alone). Not saved.
    pub monsters_wait: bool,
    /// A classic game is played: without what is ours. Not saved.
    pub classic: bool,
    /// Heroes walk twice as fast in town (FAST TOWN WALK). Not saved.
    pub fast_town: bool,
    /// The quest monster line being spoken until the game reports it over
    /// ([`World::speech_over`]).
    speaking: Option<&'static str>,
    /// The monster the player is going for, and the square it was on when
    /// the player last set off toward it.
    attack_target: Option<(MonsterId, GridPos)>,
    /// The dungeon objects: doors, chests, barrels, shrines…
    pub objects: Vec<Object>,
    /// The object the player is walking up to use.
    operate_target: Option<usize>,
    /// Where the ground glows (the lava of the Nest and the Crypt), and
    /// the light it gives, worked out the first time it is asked for.
    ground_glow: std::cell::OnceCell<(Vec<GridPos>, LightMap)>,
    /// Trying to disarm that object's trap first (the Rogue's skill).
    disarming: bool,
    /// The monster kinds of this level (skeletons climb out of barrels).
    kinds: Vec<usize>,
    /// The middle of the library set aside for Zhar the Mad.
    library: Option<GridPos>,
    /// The level as quest events leave it (see
    /// [`Dungeon::changed_tiles`]): an event copies its part over.
    opened: Option<Level>,
    /// How each tile number looks on the automap (the theme's AMP file).
    map_looks: Vec<MapTile>,
    /// Something to report with the next tick's events (a message, a
    /// palette change).
    news: Option<WorldEvent>,
    /// Diablo has died: the end is playing out.
    pub ending: Option<Ending>,
    /// In the pit: how its waves stand.
    pub pit: Option<Pit>,
    /// The game's quests and how far the hero got (they travel with the
    /// hero from area to area, like the hero's stats).
    pub quests: Quests,
    /// Dice for everything that happens here.
    rng: Rng,
    /// The sounds made since the game last took them.
    sounds: Vec<Heard>,
    /// Dice for which file of a sound plays (kept apart from `rng` so
    /// sounds never change how the game plays out).
    sound_rng: Rng,
    ticks: u64,
}

impl World {
    /// An empty area: `level` with the player on `start`, nobody else and
    /// nothing in it yet.
    fn blank(area: Area, level: Level, start: GridPos, quests: Quests) -> World {
        World {
            area,
            made: Made {
                level: level.clone(),
                tiles: None,
                diablo: quests.status(QuestId::Diablo),
            },
            dungeon: None,
            town_ways: Vec::new(),
            map: WalkMap::new(level),
            player: Player::new(start),
            hero: 0,
            others: Vec::new(),
            deserted: false,
            several: false,
            memories: Vec::new(),
            busy_elsewhere: false,
            towners: Vec::new(),
            stairs: Vec::new(),
            vision: Vision::new(),
            automap: None,
            monsters: Arena::new(),
            corpses: Vec::new(),
            missiles: Vec::new(),
            infravision: 0,
            searching: 0,
            pending_cast: None,
            invincible: 0,
            safe: 0,
            level_up: false,
            items: Vec::new(),
            pickup_target: None,
            broke: false,
            seen_from: None,
            talk_target: None,
            cow_clicks: 0,
            cow_line: 0,
            hero_line: None,
            monster_line: None,
            greeting: None,
            monsters_wait: false,
            classic: false,
            fast_town: false,
            speaking: None,
            attack_target: None,
            objects: Vec::new(),
            operate_target: None,
            ground_glow: Default::default(),
            disarming: false,
            kinds: Vec::new(),
            quests,
            library: None,
            opened: None,
            map_looks: Vec::new(),
            news: None,
            ending: None,
            pit: None,
            rng: Rng::new(0),
            sounds: Vec::new(),
            sound_rng: Rng::new(0),
            ticks: 0,
        }
    }

    /// The town with the player on `start` and the townspeople on their
    /// squares.
    pub fn town(level: Level, people: Vec<TownerData>, start: GridPos, seed: u64) -> World {
        let mut rng = Rng::new(seed);
        let mut world = World::blank(Area::Town, level, start, Quests::new(seed));
        for person in &people {
            for square in person.blocked_squares() {
                if let Some(i) = WalkMap::index(square) {
                    world.map.occupied[i] = true;
                }
            }
        }
        world.towners = people
            .into_iter()
            .map(|p| Towner::new(p, &mut rng))
            .collect();
        world.stairs = vec![(TOWN_STAIRS_DOWN, Stairs::Down)];
        world.rng = rng;
        world.add_stash();
        world.looked_around()
    }

    /// A dungeon level built from `dungeon`, with the player on `start` and
    /// the level's monsters placed. `map_looks` is how each tile looks on
    /// the automap (the theme's AMP file). `seed` decides the monsters (and
    /// everything random that happens later); `quests` are the game's
    /// quests (their monsters and objects join the level). `opened` is the
    /// level as quest events leave it.
    pub fn dungeon(
        dungeon: Dungeon,
        (level, opened): (Level, Level),
        start: GridPos,
        map_looks: &[MapTile],
        seed: u64,
        quests: &Quests,
    ) -> World {
        let depth = dungeon.depth;
        let mut rng =
            Rng::new(seed ^ 0x6d6f_6e73_7465_7273 ^ u64::from(depth)).of_hellfire(quests.hellfire);
        let stairs = dungeon.triggers(&level);
        let mut world = World::blank(Area::Dungeon(depth), level, start, quests.clone());
        world.automap = Some(Automap::new(&dungeon.tiles, map_looks));
        world.made.tiles = Some(dungeon.tiles.clone());
        world.dungeon = Some(dungeon);
        world.opened = Some(opened);
        world.map_looks = map_looks.to_vec();
        world.stairs = stairs;
        // The quests' monster types are reserved first.
        let (reserved, scatter) = spawn::quest_kinds(depth, quests);
        let mut kinds = spawn::level_kinds(depth, &mut rng, &reserved);
        for kind in scatter {
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
        let stairs_squares: Vec<GridPos> = world.stairs.iter().map(|&(p, _)| p).collect();
        // Zhar the Mad lives in a library: one is set aside for him.
        if quests.on_level(QuestId::Zhar, depth) {
            world.library = world.find_library_spot(start, &mut rng);
        }
        let map = &world.map;
        let Some(dungeon) = world.dungeon.as_ref() else {
            unreachable!("just built");
        };
        // Quest monsters with a place of their own.
        let library = world.library;
        // The library's bookcases, book and candles go on the row of the
        // spot and the two behind it.
        let in_library = |(x, y): GridPos| {
            library.is_some_and(|(lx, ly)| {
                (lx - 2..=lx + 2).contains(&x) && (ly - 2..=ly).contains(&y)
            })
        };
        let free =
            |p: GridPos| map.walkable(p) && p != start && !dungeon.reserved(p) && !in_library(p);
        let spot = |unique: usize| match uniques_table()[unique].id.as_str() {
            "the_butcher" => dungeon.set_piece_square((4, 4)),
            "snotspill" => dungeon.set_piece_square((8, 12)),
            "warlord_of_blood" => dungeon.set_piece_square((6, 7)),
            "zhar_the_mad" => library.map(|(x, y)| (x, y + 2)),
            _ => hellfire::boss_square(unique, &map.level),
        };
        let mut uniques: Vec<(usize, Option<GridPos>)> = Vec::new();
        if quests.on_level(QuestId::Butcher, depth)
            && let Some(butcher) = unique_index("the_butcher")
        {
            uniques.push((butcher, spot(butcher)));
        }
        for unique in spawn::level_uniques(depth, &kinds, quests) {
            uniques.push((unique, spot(unique)));
        }
        let placed = spawn::place_monsters(
            &map.level,
            &free,
            &kinds,
            &dungeon.map_monsters,
            &uniques,
            depth,
            &stairs_squares,
            &mut rng,
        );
        let mut ids = Vec::with_capacity(placed.len());
        for p in placed {
            let mut monster = p.monster;
            // Leaders come before their packs.
            monster.leader = p.leader.map(|i| ids[i]);
            ids.push(world.add(monster));
        }
        world.kinds = kinds;
        // Then the objects (they draw from the same dice).
        world.rng = rng;
        world.place_level_objects(start);
        let mut rng = std::mem::replace(&mut world.rng, Rng::new(0));
        // A few potions lie around on random free squares.
        for potion in level_potions(&mut rng) {
            if let Some(square) = world.random_item_spot(start, 1, &mut rng) {
                world.items.push(FloorItem {
                    item: potion,
                    square,
                    ticks: u32::MAX,
                });
            }
        }
        world.place_quest_items(start, &mut rng);
        world.rng = rng;
        world.looked_around()
    }

    /// True if an item may land on `square`: open floor with no item and
    /// no stairs; with `empty`, also nobody standing there.
    fn free_for_item(&self, square: GridPos, empty: bool) -> bool {
        grid_index(square).is_some()
            && !self.map.level.flags(square).solid()
            && !grid_index(square).is_some_and(|i| self.map.object_blocked[i])
            && self.item_on(square).is_none()
            && self.stairs_at(square).is_none()
            && (!empty || (self.map.walkable(square) && square != self.player.square()))
    }

    /// The floor item lying on `square`, by index into [`World::items`].
    pub fn item_on(&self, square: GridPos) -> Option<usize> {
        self.items.iter().position(|i| i.square == square)
    }

    /// The floor item a click on `square` is aimed at: the one there, or
    /// one just in front whose picture sticks up over it. Only items the
    /// player can see count.
    pub fn item_at_click(&self, square: GridPos) -> Option<usize> {
        let (x, y) = square;
        [(x, y), (x + 1, y + 1)].into_iter().find_map(|p| {
            self.item_on(p)
                .filter(|_| self.area == Area::Town || self.vision.is_visible(p))
        })
    }

    /// Puts `item` on the ground at `at`, or on the nearest free square
    /// around it (see [`landing_square`]). Returns where it landed, or
    /// gives the item back if nothing is free nearby.
    #[allow(clippy::result_large_err)] // the error is the item, given back
    pub fn drop_item(&mut self, item: Item, at: GridPos) -> Result<GridPos, Item> {
        if self.put_to_use(&item, at) {
            return Ok(at);
        }
        // The dice are borrowed out while the closure looks at the world.
        let mut dice = self.rng.clone();
        let spot = landing_square(at, true, |p| self.free_for_item(p, p != at), &mut dice);
        self.rng = dice;
        match spot {
            Some(square) => {
                self.items.push(FloorItem {
                    item,
                    square,
                    ticks: 0,
                });
                Ok(square)
            }
            None => Err(item),
        }
    }

    /// Walk up to floor item `index` and pick it up.
    pub fn pick_up(&mut self, index: usize) {
        if self.player.is_down() {
            return;
        }
        let Some(square) = self.items.get(index).map(|i| i.square) else {
            return;
        };
        self.talk_target = None;
        self.attack_target = None;
        self.operate_target = None;
        self.pickup_target = Some(square);
        if distance(self.player.square(), square) > 1 || !self.player.is_free() {
            self.player.go_to(square, true);
        }
    }

    /// Picks up the item on `square` if the player is next to it (or on
    /// it): gold into the purse, anything else into the inventory.
    fn take_item_at(&mut self, square: GridPos) -> Option<WorldEvent> {
        if distance(self.player.square(), square) > 1 {
            return None;
        }
        let index = self.item_on(square)?;
        let hero = &mut self.player.stats;
        let item = self.items.swap_remove(index).item;
        if item.is_gold() {
            let left = hero.inventory.add_gold(item.value);
            hero.record.gold_found += (item.value - left).max(0) as u64;
            self.hear("gold", None);
            if left == 0 {
                return Some(WorldEvent::PickedUp);
            }
            let mut rest = item;
            rest.set_gold(left);
            self.items.push(FloorItem {
                item: rest,
                square,
                ticks: u32::MAX,
            });
            return Some(WorldEvent::NoRoom);
        }
        let base = item.base;
        let sounds = crate::sound::item_sounds(&item);
        let usable = hero.can_use(&item);
        // Weapons go into empty hands (but the Monk may like them empty). In
        // our game the rest is put on, too.
        let wanted = match item.data().class {
            ItemClass::Weapon => hero.class.class != Class::Monk,
            _ => !self.classic,
        };
        let not_worn = match usable && wanted {
            true => hero.inventory.auto_equip(item).err(),
            false => Some(item),
        };
        let put_away = match not_worn {
            Some(item) => hero.inventory.stow(item, usable),
            None => Ok(()),
        };
        match put_away {
            Ok(()) => {
                hero.update_gear();
                if let Some(sounds) = sounds {
                    self.hear(&sounds.inventory, None);
                }
                self.quest_pickup(base);
                Some(WorldEvent::PickedUp)
            }
            Err(item) => {
                self.items.push(FloorItem {
                    item,
                    square,
                    ticks: u32::MAX,
                });
                Some(WorldEvent::NoRoom)
            }
        }
    }

    /// Picks up the gold on the hero's square and the squares around it,
    /// without a click. Gold that doesn't fit stays where it is.
    pub fn gather_gold(&mut self) {
        if self.player.is_down() {
            return;
        }
        let here = self.player.square();
        let near: Vec<GridPos> = (self.items.iter())
            .filter(|f| f.item.is_gold() && distance(here, f.square) <= 1)
            .map(|f| f.square)
            .collect();
        for square in near {
            // (Asked first, so a full pack doesn't clink at every step.)
            if self.player.stats.inventory.clone().add_gold(1) > 0 {
                return;
            }
            self.take_item_at(square);
        }
    }

    /// Takes every monster away but the bosses: the unique ones and
    /// Diablo (who is a monster kind of his own, not a unique), alone
    /// (for trying them out).
    pub fn keep_only_bosses(&mut self) {
        let others: Vec<(MonsterId, [GridPos; 2])> = self
            .monsters
            .iter()
            .filter(|(_, m)| m.unique.is_none() && m.data().id != DIABLO)
            .map(|(id, m)| (id, m.squares()))
            .collect();
        for (id, squares) in others {
            self.map.move_monster(id, &squares, &[]);
            self.monsters.remove(id);
        }
        self.attack_target = None;
    }

    /// Debug: moves the hero next to Diablo, or else the first boss.
    pub fn start_beside_boss(&mut self) {
        let boss = self
            .monsters
            .iter()
            .filter(|(_, m)| m.unique.is_some() || m.data().id == DIABLO)
            .min_by_key(|(_, m)| m.data().id != DIABLO)
            .map(|(_, m)| m.square);
        let Some((x, y)) = boss else {
            return;
        };
        let start = self.nearest_free((x + 2, y + 2));
        // A new player stands there; the hero stays who they are.
        let hero = std::mem::replace(&mut self.player, Player::new(start)).stats;
        self.player.stats = hero;
        self.look_around();
    }

    /// This is part of a classic game: town has no stash chest and no grave
    /// keeper. (A saved town gets them back when it is read.)
    pub fn make_classic(&mut self) {
        self.classic = true;
        if self.area != Area::Town {
            return;
        }
        use crate::talk::Townsperson;
        let of_pit = |t: &Towner| Townsperson::of(&t.data.name) == Some(Townsperson::GraveKeeper);
        for square in
            (self.towners.iter().filter(|t| of_pit(t))).flat_map(|t| t.data.blocked_squares())
        {
            if let Some(i) = WalkMap::index(square) {
                self.map.occupied[i] = false;
            }
        }
        self.towners.retain(|t| !of_pit(t));
        self.objects
            .retain(|o| o.what != crate::object::What::Stash);
        self.refresh_object_squares();
    }

    /// Debug: puts the whole level on the automap.
    pub fn explore_map(&mut self) {
        if let Some(automap) = &mut self.automap {
            automap.explore_all();
        }
    }

    /// Takes every monster, body and arrow away (a peaceful level).
    pub fn clear_monsters(&mut self) {
        self.monsters.clear();
        self.corpses.clear();
        self.missiles.retain(|m| m.kind.is_portal());
        self.pending_cast = None;
        self.invincible = 0;
        self.attack_target = None;
        self.map.monster_at.fill(None);
    }

    /// The monster kinds of this level (empty in town).
    pub fn level_kinds(&self) -> &[usize] {
        &self.kinds
    }

    /// Puts `monster` into the world (on a free square).
    pub fn add(&mut self, mut monster: Monster) -> MonsterId {
        monster.harden(self.quests.difficulty);
        if self.quests.rules.tough_monsters {
            monster.max_life += monster.max_life / 2;
            monster.life = monster.max_life;
        }
        if self.several {
            monster.toughen();
        }
        let id = self.monsters.insert(monster);
        self.map.move_monster(id, &[], &monster.squares());
        id
    }

    fn looked_around(mut self) -> World {
        self.look_around();
        self
    }

    /// Works out what the player sees, if they have moved to another
    /// square (the one under their feet, past halfway through a step).
    fn look_around(&mut self) {
        let at = pillar_at(self.player.interpolated_position(1.0));
        if self.seen_from != Some(at) {
            self.vision.look(&self.map.level, at, light::PLAYER_RADIUS);
            self.seen_from = Some(at);
            if let Some(automap) = &mut self.automap {
                // Everything seen goes on the map.
                let reach = i32::from(light::PLAYER_RADIUS) + 1;
                for y in at.1 - reach..=at.1 + reach {
                    for x in at.0 - reach..=at.0 + reach {
                        if self.vision.is_visible((x, y)) {
                            automap.explore((x, y));
                        }
                    }
                }
            }
        }
    }

    /// Loads `area` from the game data, the hero arriving the way
    /// `arrival` says (a town portal's arrival is finished by
    /// [`World::arrive_by_portal`]). `seed` is the game's seed: each level
    /// is generated from it, so a level looks the same every time the
    /// player comes back. The game's quests are the ones a new game with
    /// `seed` has.
    pub fn load(
        assets: &mut d1_assets::Assets,
        area: Area,
        arrival: Arrival,
        seed: u64,
    ) -> d1_assets::Result<World> {
        World::load_with(assets, area, arrival, seed, &Quests::new(seed))
    }

    /// Like [`World::load`], for a game whose quests stand as `quests`
    /// (they decide the level's quest set pieces).
    pub fn load_with(
        assets: &mut d1_assets::Assets,
        area: Area,
        arrival: Arrival,
        seed: u64,
        quests: &Quests,
    ) -> d1_assets::Result<World> {
        let mut world = match area {
            Area::Town => {
                let start = arrival_square(None, arrival);
                let built = town::load(assets, quests.hellfire)?;
                let mut town = World::town(built.level, town_people(quests.hellfire), start, seed);
                town.town_ways = built.ways;
                town
            }
            Area::Dungeon(depth) => {
                let (dungeon, level, opened) = dungeon::load(assets, depth, seed, quests)?;
                let map_looks = assets.map_tiles(dungeon.theme.files().amp)?;
                let start = arrival_square(Some(&dungeon), arrival);
                World::dungeon(dungeon, (level, opened), start, &map_looks, seed, quests)
            }
            Area::Quest(q) => {
                let (dungeon, level, opened) = dungeon::fixed::load(assets, q, seed)?;
                let map_looks = assets.map_tiles(dungeon.theme.files().amp)?;
                World::quest_level(q, dungeon, (level, opened), &map_looks, seed, quests)
            }
            Area::Pit => {
                let (dungeon, level, opened) = dungeon::pit::load(assets, seed)?;
                let map_looks = assets.map_tiles(dungeon.theme.files().amp)?;
                World::pit(dungeon, (level, opened), &map_looks, seed, quests)
            }
        };
        world.rng = world.rng.of_hellfire(quests.hellfire);
        world.quests = quests.clone();
        world.made.diablo = quests.status(QuestId::Diablo);
        world.arrived();
        Ok(world)
    }

    /// Brings the player back into this area as it was left (monsters,
    /// bodies, explored map), arriving the way `arrival` says (see
    /// [`World::load`]), or on the nearest free square if a monster stands
    /// there. The hero's stats and the quests are the caller's to restore
    /// (before calling [`World::arrived`]).
    pub fn return_to(&mut self, arrival: Arrival) {
        let wanted = self.arrival_at(arrival);
        let start = self.nearest_free(wanted);
        self.player = Player::new(start);
        self.missiles.retain(|m| m.kind.is_portal());
        self.pending_cast = None;
        self.invincible = 0;
        self.pickup_target = None;
        self.talk_target = None;
        self.attack_target = None;
        self.seen_from = None;
        self.ticks = 0;
        self.look_around();
    }

    /// Where a hero appears who comes the way `arrival` says.
    fn arrival_at(&self, arrival: Arrival) -> GridPos {
        if let Arrival::Portal(owner) = arrival
            && let Some((x, y)) = self.portal_of(owner)
        {
            return (x + 1, y + 1);
        }
        arrival_square(self.dungeon.as_ref(), arrival)
    }

    /// The hero has just come into this area (new or returned to, with
    /// the game's quests as they stand): plans what is heard on first
    /// coming, and opens the red portals and the ways the quests call for.
    pub fn arrived(&mut self) {
        // What was "heard" while the level was being built (items put in
        // place) isn't played.
        self.sounds.clear();
        self.place_wounded_man();
        self.show_ways();
        self.plan_greeting();
        self.open_red_portals();
        self.open_gate();
        self.open_hideout();
        self.enter_quest_level();
        self.place_elixir();
        // What the hero sees may have changed.
        self.seen_from = None;
        self.look_around();
    }

    /// Is the town's shortcut down to dungeon level `depth` open? It is if a
    /// hero came up it (or a quest opened it), if the heroes of a Hellfire
    /// game are strong enough, or in multiplayer.
    fn way_is_open(&self, depth: u8) -> bool {
        let strong = |level: i32| self.heroes().any(|(_, h)| h.stats.level >= level);
        self.quests.way_is_open(depth)
            || self.several && depth != dungeon::NEST_DEPTH && self.quests.shortcuts
            || self.quests.hellfire
                && self.quests.shortcuts
                && match depth {
                    5 => strong(10),
                    9 => strong(15),
                    13 => strong(20),
                    _ => false,
                }
    }

    /// In town, the ways down that are open by now can be seen and taken.
    pub(super) fn show_ways(&mut self) {
        for i in 0..self.town_ways.len() {
            let depth = self.town_ways[i].0;
            let leads = (town::way_to(depth)).map(|way| (way.stairs, Stairs::Town(depth)));
            let Some(stairs) = leads.filter(|_| self.way_is_open(depth)) else {
                continue;
            };
            if !self.stairs.contains(&stairs) {
                self.map.level.change(&self.town_ways[i].1);
                self.stairs.push(stairs);
            }
        }
    }

    /// The player, alone in the game, comes through their town portal: in
    /// town one opens at [`town_portal`]; in a dungeon they step out by the
    /// portal left there. The player's character is kept.
    pub fn arrive_by_portal(&mut self) {
        if self.area == Area::Town {
            self.open_portal(self.hero, town_portal(self.hero));
        }
        let portal = self.portal_of(self.hero).unwrap_or(self.player.square());
        let stats = self.player.stats.clone();
        let start = self.nearest_free((portal.0 + 1, portal.1 + 1));
        self.player = Player::new(start);
        self.player.stats = stats;
        self.look_around();
    }

    /// A spot for Zhar's library: a random square whose 5 × 5 block (and
    /// the squares in front, where Zhar stands) can be walked, away from
    /// the arrival square and the stairs.
    fn find_library_spot(&self, start: GridPos, rng: &mut Rng) -> Option<GridPos> {
        let away = |p: GridPos| {
            distance(p, start) > 6 && self.stairs.iter().all(|&(s, _)| distance(p, s) > 6)
        };
        (0..2_000).find_map(|_| {
            let (x, y) = (16 + rnd(rng, 80), 16 + rnd(rng, 80));
            let open = (-2..=3).all(|dy| (-2..=2).all(|dx| self.map.walkable((x + dx, y + dy))));
            (open && away((x, y))).then_some((x, y))
        })
    }

    fn nearest_free(&self, wanted: GridPos) -> GridPos {
        (0..=5_i32)
            .flat_map(|r| {
                (-r..=r)
                    .flat_map(move |dy| (-r..=r).map(move |dx| (dx, dy)))
                    .filter(move |&(dx, dy)| dx.abs().max(dy.abs()) == r)
            })
            .map(|(dx, dy)| (wanted.0 + dx, wanted.1 + dy))
            .find(|&p| self.map.walkable(p))
            .unwrap_or(wanted)
    }

    /// Ticks run so far in this area.
    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    /// The dungeon level number (0 in town), used by the hit formulas.
    pub fn depth(&self) -> u8 {
        match self.area {
            Area::Town => 0,
            Area::Dungeon(depth) => depth,
            Area::Quest(q) => q.depth(),
            Area::Pit => self.pit.map_or(1, |pit| pit.depth()),
        }
    }

    /// The monster a click on `square` is aimed at: one standing there, or
    /// a large one just in front whose picture covers the square. Only live
    /// monsters the player can see count.
    pub fn monster_at_click(&self, square: GridPos) -> Option<MonsterId> {
        let (x, y) = square;
        // (square, the click-area bit a monster there needs), best first.
        let candidates = [
            ((x + 1, y + 1), 2),
            ((x, y), 1),
            ((x + 1, y), 2),
            ((x, y + 1), 2),
            ((x + 2, y + 2), 4),
            ((x + 2, y + 1), 4),
            ((x + 1, y + 2), 4),
        ];
        candidates.into_iter().find_map(|(pos, bit)| {
            let id = self.map.monster_on(pos)?;
            let m = self.monsters.get(id)?;
            (m.is_alive()
                && !m.hidden
                && self.vision.is_visible(pos)
                && m.data().click_area & bit != 0)
                .then_some(id)
        })
    }

    /// The townsperson a click on `square` is aimed at: theirs, or one
    /// directly behind them (their sprite sticks up over it).
    pub fn towner_at(&self, square: GridPos) -> Option<usize> {
        let (x, y) = square;
        // Front-most candidates first.
        let candidates = [(x + 1, y + 1), (x + 1, y), (x, y + 1), (x, y)];
        candidates
            .into_iter()
            .find_map(|c| self.towners.iter().position(|t| t.data.square == c))
    }

    /// Where the stairs on `square` lead, if it has any.
    pub fn stairs_at(&self, square: GridPos) -> Option<Stairs> {
        self.stairs
            .iter()
            .find(|(pos, _)| *pos == square)
            .map(|&(_, stairs)| stairs)
    }

    /// Walk to `square` (as close as possible).
    pub fn walk_to(&mut self, square: GridPos) {
        if self.player.is_down() {
            return;
        }
        self.pickup_target = None;
        self.talk_target = None;
        self.attack_target = None;
        self.operate_target = None;
        self.player.go_to(square, false);
    }

    /// Go for monster `id`: walk up to it and swing (again if it moves
    /// away), or talk to it if it's a quest monster with something to say.
    /// Asking again while already going for it changes nothing.
    pub fn attack(&mut self, id: MonsterId) {
        if self.player.is_down() || self.attack_target.is_some_and(|(t, _)| t == id) {
            return;
        }
        let Some(m) = self.monsters.get(id).filter(|m| m.is_alive()) else {
            return;
        };
        self.pickup_target = None;
        self.talk_target = None;
        self.operate_target = None;
        if m.talk.is_none()
            && self.player.stats.gear.weapon_look == crate::character::WeaponLook::Bow
        {
            // A bow shoots from where the player stands.
            self.attack_target = None;
            self.player.shoot_at(m.square);
            return;
        }
        self.attack_target = Some((id, m.square));
        self.player.go_to(m.square, true);
    }

    /// Swing at `square` without moving (Shift+click). Nobody fights in
    /// town.
    pub fn attack_toward(&mut self, square: GridPos) {
        if self.player.is_down() || self.area == Area::Town {
            return;
        }
        if let Some(id) = self.map.monster_on(square)
            && self.monsters.get(id).is_some_and(|m| m.talk.is_some())
        {
            // Quest monsters with something to say are talked to.
            self.attack(id);
            return;
        }
        self.pickup_target = None;
        self.talk_target = None;
        self.attack_target = None;
        self.operate_target = None;
        if self.player.stats.gear.weapon_look == crate::character::WeaponLook::Bow {
            self.player.shoot_at(square);
        } else if let Some(dir) = Direction::toward(self.player.future_square(), square) {
            self.player.strike(dir);
        }
    }

    /// Walk up to townsperson `index` and talk to them.
    pub fn talk_to(&mut self, index: usize) {
        if let Some(t) = self.towners.get(index) {
            self.pickup_target = None;
            self.talk_target = Some(index);
            self.player.go_to(t.data.square, true);
        }
    }

    /// Advances the area by one tick: the heroes, then the monsters, then
    /// the missiles. Returns what happened to the acting hero; what happened
    /// to the others is kept for [`World::take_party_events`].
    pub fn tick(&mut self) -> Option<WorldEvent> {
        self.ticks += 1;
        for t in &mut self.towners {
            t.tick();
        }
        self.sign_missiles();
        let acted = self.hero_acts();
        // (Nothing is allocated for a hero alone.)
        let mut others_acted = Vec::new();
        for slot in 0..self.others.len() {
            others_acted.push(self.as_other(slot, World::hero_acts));
        }
        self.tick_talkers();
        self.tick_monsters();
        self.tick_missiles();
        self.tick_objects();
        self.tick_quest_level();
        let wave = self.tick_pit();
        if let Some(event) = self.tick_ending() {
            self.tell_others(event);
            return Some(event);
        }
        let event = self.hero_finishes(acted);
        let mut others_acted = others_acted.into_iter();
        self.others_act(|world| world.hero_finishes(others_acted.next()?));
        let mut falling = Vec::new();
        for floor_item in &mut self.items {
            if floor_item.ticks == crate::sound::drop_sound_tick(&floor_item.item) {
                let sounds = crate::sound::item_sounds(&floor_item.item);
                falling.extend(sounds.map(|s| (&s.drop, floor_item.square)));
            }
            floor_item.ticks = floor_item.ticks.saturating_add(1);
        }
        for (sound, square) in falling {
            self.hear(sound, Some(square));
        }
        event.or(wave)
    }

    /// The acting hero's part of a tick before the monsters': they walk,
    /// strike, shoot or cast. Returns what their body did, and what came of
    /// it.
    fn hero_acts(&mut self) -> (Option<PlayerEvent>, Option<WorldEvent>) {
        self.area.time_passes(&mut self.player.stats);
        self.chase();
        self.gear_weighs();
        let fast = self.fast_town && self.area == Area::Town;
        self.player.pace = if fast { FAST_PACE } else { WALK_PACE };
        let event = self.player.tick(&self.map);
        self.hero_body_sounds();
        let mut result = None;
        match event {
            Some(PlayerEvent::Swing(square)) => {
                if self.player_strikes(square) {
                    result = Some(WorldEvent::LevelUp);
                }
            }
            Some(PlayerEvent::Shoot(target)) => self.player_shoots(target),
            Some(PlayerEvent::Cast(target)) => result = self.spell_goes_off(target),
            Some(PlayerEvent::Died) => {
                if self.several {
                    self.leave_things_behind();
                }
                result = Some(WorldEvent::PlayerDied);
            }
            _ => {}
        }
        self.look_around();
        (event, result)
    }

    /// The acting hero's part of a tick after everybody else's: they reach
    /// what they were walking up to, and what there is to tell them is told.
    fn hero_finishes(
        &mut self,
        (event, mut result): (Option<PlayerEvent>, Option<WorldEvent>),
    ) -> Option<WorldEvent> {
        if let Some(used) = self.reach_object()
            && result.is_none()
        {
            result = Some(used);
        }
        if result.is_none() {
            result = self.news.take();
        }
        if std::mem::take(&mut self.level_up) && result.is_none() {
            result = Some(WorldEvent::LevelUp);
        }
        if result.is_none()
            && let Some(line) = self.monster_line.take()
        {
            result = Some(WorldEvent::MonsterSays(line));
        }
        if result.is_none()
            && let Some((due, greeting)) = self.greeting
            && self.ticks >= due
        {
            self.greeting = None;
            match greeting {
                Greeting::Hero(line) => self.hero_line = Some(line),
                Greeting::Sound(file) => result = Some(WorldEvent::Sound(file)),
                Greeting::Says(line) => result = Some(WorldEvent::MonsterSays(line)),
            }
        }
        if result.is_none()
            && let Some(line) = self.hero_line.take()
        {
            result = Some(WorldEvent::HeroSays(line));
        }
        if std::mem::take(&mut self.broke) && result.is_none() {
            result = Some(WorldEvent::ItemBroke);
        }
        if let Some(square) = self.pickup_target
            && self.player.is_free()
        {
            // Got there (or as close as possible): pick it up if in reach.
            self.pickup_target = None;
            if let Some(picked) = self.take_item_at(square) {
                return Some(picked);
            }
        }
        if event != Some(PlayerEvent::Arrived) || self.attack_target.is_some() {
            return result;
        }
        if self.portal_at(self.player.square()).is_some() && self.talk_target.is_none() {
            return Some(WorldEvent::Portal);
        }
        let Some(index) = self.talk_target.take() else {
            let way = self
                .way_out(self.player.square())
                .map(|(area, arrival)| WorldEvent::Travel(area, arrival));
            if let Some(WorldEvent::Travel(Area::Town, Arrival::Stairs(Stairs::Town(depth)))) = way
            {
                // From now on it can be taken down, too.
                self.quests.open_way(depth);
            }
            return result.or(way);
        };
        let Some(towner) = self.towners.get(index) else {
            return None; // gone while the hero was on the way
        };
        let square = towner.data.square;
        let (dx, dy) = (
            square.0 - self.player.square().0,
            square.1 - self.player.square().1,
        );
        if dx.abs().max(dy.abs()) != 1 {
            return None; // couldn't get there
        }
        self.player.face(square);
        Some(WorldEvent::Talk(index))
    }

    /// Going for a monster: swing once next to it, or follow it if it has
    /// moved.
    fn chase(&mut self) {
        let Some((id, went_for)) = self.attack_target else {
            return;
        };
        let Some(&m) = self.monsters.get(id).filter(|m| m.is_alive() && !m.hidden) else {
            self.attack_target = None;
            return;
        };
        let at = self.player.future_square();
        if distance(at, m.square) <= 1 {
            if m.talk.is_some() {
                self.player.face(m.square);
                self.hear_out(id);
            } else if let Some(dir) = Direction::toward(at, m.square) {
                self.player.strike(dir);
            }
            self.attack_target = None;
        } else if m.square != went_for {
            self.attack_target = Some((id, m.square));
            self.player.go_to(m.square, true);
        }
    }

    /// A blocked blow may wear the shield (1 in 10).
    fn wear_shield(&mut self) {
        if rnd(&mut self.rng, 10) != 0 {
            return;
        }
        let inventory = &self.player.stats.inventory;
        let shield = [BodySlot::LeftHand, BodySlot::RightHand]
            .into_iter()
            .find(|&s| {
                inventory
                    .body(s)
                    .is_some_and(|i| i.kind() == crate::item_data::ItemKind::Shield)
            });
        if let Some(slot) = shield {
            self.wear(slot);
        }
    }

    /// Reeling from a hit may wear the armor (3 in 4): the helm 1 time in
    /// 3, else the body armor, whichever is worn.
    fn wear_armor(&mut self) {
        if rnd(&mut self.rng, 4) == 0 {
            return;
        }
        let inventory = &self.player.stats.inventory;
        let helm = inventory.body(BodySlot::Head).is_some();
        let chest = inventory.body(BodySlot::Chest).is_some();
        let slot = match (helm, chest) {
            (true, true) if rnd(&mut self.rng, 3) == 0 => BodySlot::Head,
            (true, true) => BodySlot::Chest,
            (true, false) => BodySlot::Head,
            (false, true) => BodySlot::Chest,
            (false, false) => return,
        };
        self.wear(slot);
    }

    /// Takes a point of durability off the item worn in `slot`; if it
    /// breaks, the hero's numbers are worked out again.
    fn wear(&mut self, slot: BodySlot) {
        let hero = &mut self.player.stats;
        if hero.inventory.wear_down(slot) {
            hero.update_gear();
            self.broke = true;
        }
    }

    /// Monster `id` takes `damage` (64ths) from the player: it dies, or
    /// reels back from a hard hit. Returns true if its death brought a
    /// level up.
    fn hurt_monster(&mut self, id: MonsterId, damage: i32) -> bool {
        let player_at = self.player.square();
        let Some(m) = self.monsters.get_mut(id) else {
            return false;
        };
        m.hit_by |= 1 << self.hero;
        m.life -= damage;
        m.alert = ALERT_TICKS;
        if m.life < POINT {
            return self.kill_monster(id, true);
        }
        self.hear_monster(id, MonsterSound::Hit);
        let Some(m) = self.monsters.get_mut(id) else {
            return false;
        };
        let data = m.data();
        if !combat::monster_flinches(m.level(), damage) && !data.has(Ability::Hidden) {
            return false;
        }
        if m.ai() == Ai::Scavenger {
            m.goal = Goal::Normal;
        }
        let before = m.squares();
        // A step under way is undone: back on the square being left.
        if let Mode::Walk { from, .. } = m.mode {
            m.square = from;
        }
        if data.id == "blink" {
            self.teleport_near_player(id);
        }
        let Some(m) = self.monsters.get_mut(id) else {
            return false;
        };
        m.facing = Direction::toward(m.square, player_at).unwrap_or(m.facing);
        m.set_mode(Mode::Recoil);
        m.snap();
        let after = m.squares();
        self.map.move_monster(id, &before, &after);
        false
    }

    /// A Blink that is hit hard jumps to a free square next to the player.
    fn teleport_near_player(&mut self, id: MonsterId) {
        let center = self.player.future_square();
        let first = self.rng.below(8) as usize;
        for k in 0..8 {
            let dir = Direction::ALL[(first + k) % 8];
            let to = step(center, dir);
            if self.map.walkable(to) && to != self.player.square() {
                if let Some(m) = self.monsters.get_mut(id) {
                    m.square = to;
                }
                return;
            }
        }
    }

    /// Monster `id` dies: it falls (its body stays where it falls), the
    /// heroes who hit it gain experience and nearby Fallen Ones flee. Returns
    /// true if that brought the acting hero a level up.
    fn kill_monster(&mut self, id: MonsterId, by_hero: bool) -> bool {
        let Some(m) = self.monsters.get_mut(id) else {
            return false;
        };
        let before = m.squares();
        if let Mode::Walk { from, .. } = m.mode {
            m.square = from;
        }
        m.life = 0;
        m.hidden = false;
        if by_hero {
            m.hit_by |= 1 << self.hero;
        }
        m.set_mode(Mode::Dying);
        m.snap();
        let dead = *m;
        let hero = &mut self.player.stats;
        hero.kills.add(&dead.data().id);
        hero.record.slain += 1;
        if dead.unique.is_some() || dead.data().id == DIABLO {
            hero.record.bosses_slain += 1;
        }
        let (at, level, exp) = (m.square, m.level(), m.exp());
        self.map.move_monster(id, &before, &[at]);
        if self.attack_target.is_some_and(|(t, _)| t == id) {
            self.attack_target = None;
        }
        // Diablo's death has a sound of its own (see `ending.rs`).
        if dead.data().id != crate::monster::DIABLO {
            self.hear_monster(id, MonsterSound::Death);
        }
        self.release_pack(id);
        if !self.quest_loot(&dead) && !self.boss_loot(&dead) {
            self.monster_drops(&dead);
        }
        self.quest_kill(&dead);
        if dead.data().id == DIABLO {
            self.diablo_dies(id);
        }
        self.fallen_flee(at);
        by_hero && self.share_exp(dead.hit_by, level, exp)
    }

    /// What monster `dead` leaves behind: its type's own unique item,
    /// nothing, or the usual roll (nothing, gold or a random item made at
    /// the monster's level). A unique monster always drops a good item
    /// (never gold), with a better chance of a unique item.
    fn monster_drops(&mut self, dead: &Monster) {
        if !matches!(dead.data().drops, Drops::Unique(_)) && self.drops_brain(dead) {
            return;
        }
        // The pit gives half: every other drop is lost.
        if self.area == Area::Pit && self.rng.below(2) == 0 {
            return;
        }
        let (at, level, drops) = (dead.square, dead.level(), &dead.data().drops);
        let depth = self.depth().max(1);
        if !matches!(drops, Drops::Nothing | Drops::Unique(_))
            && let Some(item) = self.ember_unique(dead.unique.is_some())
        {
            let _ = self.drop_item(item, at);
            return;
        }
        let rng = &mut self.rng;
        let hero = &mut self.player.stats;
        let item = match drops {
            Drops::Nothing => return,
            Drops::Unique(name) => {
                let tables = item_data::item_tables();
                let Some(unique) = tables.uniques.iter().position(|u| &u.name == name) else {
                    return;
                };
                hero.found_uniques |= 1 << unique;
                let item = Item::unique_item(unique, rng);
                self.fitting_reward(item, i32::from(depth))
            }
            Drops::Normal if dead.unique.is_some() => {
                let base = unique_monster_drop(level, rng);
                let making = Making {
                    level: dead.data().level,
                    unique_chance: 15,
                    good_only: true,
                };
                Item::make(base, making, &mut hero.found_uniques, rng)
            }
            Drops::Normal => match monster_drop(level, self.several, rng) {
                None => return,
                Some(DropChoice::Gold) => {
                    let mut gold = Item::gold_for_level(depth, self.quests.difficulty, rng);
                    if self.quests.rules.more_gold {
                        gold.set_gold(2 * gold.value);
                    }
                    gold
                }
                Some(DropChoice::Item(base)) => {
                    let making = Making::monster(dead.data().level);
                    Item::make(base, making, &mut hero.found_uniques, rng)
                }
            },
        };
        // Nothing free nearby (very rare): the item is lost, as in the
        // original.
        let _ = self.drop_item(item, at);
    }

    /// Sometimes, on Torment and Inferno: one of our own unique items the
    /// hero hasn't found yet. Unique monsters give one 1 time in 8 (in 5 on
    /// Inferno), the others 1 in 300 (1 in 200).
    fn ember_unique(&mut self, boss: bool) -> Option<Item> {
        let inferno = match self.quests.difficulty {
            Difficulty::Torment => false,
            Difficulty::Inferno => true,
            _ => return None,
        };
        let one_in = match (boss, inferno) {
            (true, false) => 8,
            (true, true) => 5,
            (false, false) => 300,
            (false, true) => 200,
        };
        if self.rng.below(one_in) != 0 {
            return None;
        }
        let found = self.player.stats.found_uniques;
        let left: Vec<usize> = item_data::item_tables()
            .uniques
            .iter()
            .enumerate()
            .filter(|&(i, u)| u.ember && found & (1 << i) == 0)
            .map(|(i, _)| i)
            .collect();
        let unique = *left.get(self.rng.below(left.len().max(1) as u32) as usize)?;
        self.player.stats.found_uniques |= 1 << unique;
        Some(Item::unique_item(unique, &mut self.rng))
    }

    /// The unique item a quest or a boss gives on Normal. In harder games a
    /// random good item of the same kind takes its place, made at twice
    /// `level`. Anything but a unique item stays what it is.
    fn fitting_reward(&mut self, item: Item, level: i32) -> Item {
        if self.quests.difficulty == Difficulty::Normal || item.quality != Quality::Unique {
            return item;
        }
        let kind = item.data().kind;
        let bases = droppable(false, self.rng.hellfire(), |b| b.kind == kind);
        if bases.is_empty() {
            return item;
        }
        let base = bases[rnd(&mut self.rng, bases.len() as i32) as usize];
        let making = Making {
            level: 2 * level,
            unique_chance: 15,
            good_only: true,
        };
        let found = &mut self.player.stats.found_uniques;
        Item::make(base, making, found, &mut self.rng)
    }

    /// Every Fallen One within 4 squares of a death runs away from it.
    fn fallen_flee(&mut self, from: GridPos) {
        for m in self.monsters.values_mut() {
            if m.data().ai != Ai::Fallen || !m.is_alive() || distance(m.square, from) > 4 {
                continue;
            }
            let dir = Direction::toward(from, m.square).unwrap_or(m.facing);
            m.goal = Goal::Retreat {
                left: (8 - m.level()).max(2),
                dir,
            };
        }
    }

    /// Runs every monster for one tick and carries out what they do.
    fn tick_monsters(&mut self) {
        if self.monsters_wait {
            return;
        }
        let ids: Vec<MonsterId> = self.monsters.iter().map(|(id, _)| id).collect();
        let mut effects = Vec::new();
        for id in ids {
            let Some(m) = self.monsters.get(id) else {
                continue;
            };
            effects.clear();
            // Whoever it goes for is the acting hero while it acts.
            match self.prey_of(m) {
                Some(slot) => self.as_other(slot, |world| world.tick_monster(id, &mut effects)),
                None => self.tick_monster(id, &mut effects),
            }
        }
    }

    /// Monster `id`, as `m`, is gone: only its body is left.
    fn leave_body(&mut self, id: MonsterId, m: &Monster) {
        self.map.move_monster(id, &m.squares(), &[]);
        self.monsters.remove(id);
        self.corpses.push(Corpse {
            kind: m.kind,
            square: m.square,
            facing: m.facing,
            unique: m.unique,
        });
    }

    /// Runs monster `id` for one tick. `effects` is an empty list to use.
    fn tick_monster(&mut self, id: MonsterId, effects: &mut Vec<Effect>) {
        let Some(&before) = self.monsters.get(id) else {
            return;
        };
        let mut m = before;
        self.boss_wakes(&m);
        self.follow_the_leader(&mut m);
        let leash = self.leash(id, &m);
        let surroundings = Surroundings {
            level: &self.map.level,
            sight: &self.vision,
            monster_at: &self.map.monster_at,
            object_blocked: &self.map.object_blocked,
            corpses: &self.corpses,
            player: self.player.square(),
            player_next: self.player.future_square(),
            player_down: self.player.is_down(),
            other_heroes: &self.map.heroes,
            light_radius: i32::from(light::PLAYER_RADIUS),
            leash,
        };
        monster_ai::update(id, &mut m, &surroundings, &mut self.rng, effects);
        if m.mode == Mode::Dying && m.anim_tick >= m.mode_length() {
            if m.data().id == DIABLO && self.ending.is_some() {
                // Diablo falls again and again until his end has played out.
                m.anim_tick = 0;
            } else {
                // The fall is over: only the body is left.
                self.leave_body(id, &m);
                return;
            }
        }
        self.map.move_monster(id, &before.squares(), &m.squares());
        if let Some(slot) = self.monsters.get_mut(id) {
            *slot = m;
        }
        self.keep_with_pack(id);
        for &effect in effects.iter() {
            self.carry_out(id, effect);
        }
    }

    /// The Butcher and Hellfire's bosses have words of their own for a hero
    /// they see for the first time (or again, after they gave up looking).
    fn boss_wakes(&mut self, m: &Monster) {
        if m.alert == 0
            && m.is_alive()
            && m.petrified == 0
            && !self.player.is_down()
            && self.vision.is_visible(m.square)
            && let Some(cry) = self.boss_cry(m)
        {
            self.hear(cry, None);
        }
    }

    /// Does what monster `id`'s action reaches out to do.
    fn carry_out(&mut self, id: MonsterId, effect: Effect) {
        let Some(&m) = self.monsters.get(id) else {
            return;
        };
        // Its voice: attacks (blows, arrows, spells) and special moves.
        let sound = match effect {
            Effect::Strike { special: true } | Effect::Shout { .. } => MonsterSound::Special,
            _ => MonsterSound::Attack,
        };
        self.hear_monster(id, sound);
        match effect {
            Effect::Strike { special } => {
                let hit = if special {
                    m.special_attack()
                } else {
                    Some(m.attack())
                };
                if let Some(hit) = hit {
                    self.monster_strikes(&m, hit.to_hit, hit.damage);
                }
            }
            Effect::Shoot { target } => {
                let hit = m.attack();
                let mut arrow = Missile::new(
                    MissileKind::Arrow,
                    Owner::Monster(id),
                    m.square,
                    target,
                    ARROW_SPEED,
                );
                arrow.level = m.level();
                arrow.to_hit = hit.to_hit;
                arrow.damage = hit.damage;
                self.missiles.push(arrow);
            }
            Effect::Cast { spell, target } => self.monster_casts(id, spell, target),
            Effect::Shout { radius, ticks } => {
                for other in self.monsters.values_mut() {
                    if other.data().ai == Ai::Fallen
                        && other.is_alive()
                        && distance(other.square, m.square) <= radius
                    {
                        other.goal = Goal::Rush { left: ticks };
                    }
                }
            }
        }
    }

    /// Monster `m`'s blow lands, if the player is still next to it: a roll
    /// to hit, a chance to block, then damage (and the special touches of
    /// some types).
    fn monster_strikes(&mut self, m: &Monster, to_hit: i32, damage: (i32, i32)) {
        if self.player.is_down() || distance(m.square, self.player.square()) >= 2 {
            return;
        }
        let depth = self.depth();
        let hero = &self.player.stats;
        let to_hit = to_hit - combat::armor_against(hero, m.data().class);
        let chance = combat::monster_melee_chance(to_hit, m.level(), hero, depth);
        if combat::roll(&mut self.rng) >= chance {
            return;
        }
        if self.player.can_block() {
            let block = combat::melee_block_chance(&self.player.stats, m.level());
            if combat::roll(&mut self.rng) < block {
                self.player.block(m.square);
                self.hear("invsword", Some(self.player.square()));
                self.wear_shield();
                let dealt = combat::monster_damage(&mut self.rng, damage);
                self.reflect(m, dealt);
                return;
            }
        }
        if m.data().id == "black_death" {
            self.player.stats.drain_max_life();
        }
        let dealt = combat::monster_damage(&mut self.rng, damage);
        let dealt = dealt - self.reflect(m, dealt);
        self.hurt_player(dealt);
        self.thorns(m.square);
        if m.data().has(Ability::Knockback) && !self.player.is_down() {
            let to = step(self.player.square(), m.facing);
            if self.map.walkable(to) {
                self.player.push_to(to);
            }
        }
    }

    /// With Reflect a fifth to a third of a blow's `damage` goes back to
    /// monster `m`. Returns how much.
    fn reflect(&mut self, m: &Monster, damage: i32) -> i32 {
        if self.player.stats.reflections <= 0 {
            return 0;
        }
        self.player.stats.reflections -= 1;
        let back = damage * (20 + rnd(&mut self.rng, 11)) / 100;
        if let Some(id) = self.map.monster_on(m.square)
            && self.hurt_monster(id, back)
        {
            self.level_up = true;
        }
        back
    }

    /// The player takes `damage` (64ths): they die, or reel from a hard
    /// hit.
    fn hurt_player(&mut self, damage: i32) {
        if self.safe > 0 {
            return;
        }
        let damage = combat::damage_to_player(&self.player.stats, damage);
        let damage = self.through_mana_shield(damage);
        if damage == 0 {
            return;
        }
        if self.player.stats.take_damage(damage) {
            self.player.die();
            self.hear_hero("death");
            self.attack_target = None;
            self.talk_target = None;
        } else {
            self.hear_hero("hurt");
            if combat::player_flinches(&self.player.stats, damage) {
                self.player.recoil();
                self.wear_armor();
            }
        }
    }

    /// The player takes `damage` (64ths) without reeling (resisted spell
    /// damage).
    fn hurt_player_quietly(&mut self, damage: i32) {
        if self.safe > 0 {
            return;
        }
        let damage = self.through_mana_shield(damage);
        if damage <= 0 {
            return;
        }
        if self.player.stats.take_damage(damage) {
            self.player.die();
            self.hear_hero("death");
            self.attack_target = None;
            self.talk_target = None;
        } else {
            self.hear_hero("hurt");
        }
    }

    /// With Mana Shield up, damage comes off mana first (a little less of
    /// it with the spell learned: see "Mana Shield" in
    /// `docs/mechanics/spells.md`). Returns what is left for life.
    fn through_mana_shield(&mut self, damage: i32) -> i32 {
        let hero = &mut self.player.stats;
        if !hero.mana_shield || damage <= 0 {
            return damage;
        }
        let level = hero.spell_levels[Spell::ManaShield.index()];
        let reduction = 24 - level.min(7) * 3;
        let mut damage = damage;
        if level > 0 {
            damage -= damage / reduction;
        }
        if hero.mana >= damage {
            hero.mana -= damage;
            return 0;
        }
        damage -= hero.mana;
        if level > 0 {
            damage += damage / (reduction - 1);
        }
        hero.mana = 0;
        hero.mana_shield = false;
        damage
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::direction::Direction;
    use d1_formats::PillarFlags;

    fn person(square: GridPos) -> TownerData {
        TownerData {
            name: "Test".into(),
            square,
            facing: Direction::South,
            sprite: "towners\\test.cel".into(),
            width: 96,
            frames: 4,
            ticks_per_frame: 2,
            sequence: vec![],
            directional: false,
            large: false,
            random_start: false,
            hellfire: false,
        }
    }

    fn open_town(people: Vec<TownerData>) -> World {
        let level = Level::filled(0, vec![PillarFlags(0)]);
        World::town(level, people, (10, 10), 7)
    }

    /// Ticks until something happens (at most `limit` ticks).
    fn run(world: &mut World, limit: usize) -> Option<WorldEvent> {
        (0..limit).find_map(|_| world.tick())
    }

    #[test]
    fn a_falling_item_is_heard_from_the_top_of_its_fall() {
        let mut world = open_town(vec![]);
        let gold = Item::gold(50);
        world.drop_item(gold, (20, 20)).unwrap();
        world.sounds.clear();
        let mut heard = Vec::new();
        for tick in 0..30 {
            world.tick();
            let falls = |s: &crate::sound::Heard| s.file.contains("gold");
            if world.sounds.drain(..).any(|s| falls(&s)) {
                heard.push(tick);
            }
        }
        assert_eq!(heard, [4], "once, half way through 10 frames");
    }

    #[test]
    fn items_drop_on_free_squares_and_get_picked_up() {
        let mut world = open_town(vec![]);
        let gold = |n| Item::gold(n);
        assert_eq!(world.drop_item(gold(100), (20, 20)), Ok((20, 20)));
        let second = world.drop_item(gold(50), (20, 20)).unwrap();
        assert_ne!(second, (20, 20), "one item per square");
        assert_eq!(
            world.item_at_click((19, 19)),
            Some(0),
            "clicked on its picture"
        );

        let purse = world.player.stats.inventory.gold();
        world.pick_up(0);
        assert_eq!(run(&mut world, 400), Some(WorldEvent::PickedUp));
        assert_eq!(world.player.stats.inventory.gold(), purse + 100);
        assert!(world.item_on((20, 20)).is_none());
        assert_eq!(world.items.len(), 1);

        // Walking off somewhere else forgets the pickup.
        world.pick_up(0);
        world.walk_to((10, 10));
        assert_eq!(run(&mut world, 400), None);
        assert_eq!(world.items.len(), 1);

        // A full inventory leaves things on the ground.
        let inv = &mut world.player.stats.inventory;
        let healing = Item::known(
            crate::item_data::base("potion_of_healing"),
            &mut Rng::new(1),
        );
        while inv.stow(healing.clone(), true).is_ok() {}
        let potion = Item::known(crate::item_data::base("potion_of_mana"), &mut Rng::new(1));
        let at = world.drop_item(potion, (12, 12)).unwrap();
        let index = world.item_on(at).unwrap();
        world.pick_up(index);
        assert_eq!(run(&mut world, 400), Some(WorldEvent::NoRoom));
        assert!(world.item_on(at).is_some());
    }

    #[test]
    fn gold_close_by_is_gathered_and_nothing_else() {
        let mut world = open_town(vec![]);
        let purse = world.player.stats.inventory.gold();
        let potion = Item::known(crate::item_data::base("potion_of_mana"), &mut Rng::new(1));
        world.drop_item(Item::gold(100), (11, 10)).unwrap();
        world.drop_item(Item::gold(30), (9, 9)).unwrap();
        world.drop_item(Item::gold(50), (12, 10)).unwrap();
        world.drop_item(potion, (10, 11)).unwrap();
        world.gather_gold();
        assert_eq!(world.player.stats.inventory.gold(), purse + 130);
        assert_eq!(world.items.len(), 2, "the far gold and the potion");
    }

    #[test]
    fn people_block_their_square_and_clicks_find_them() {
        let world = open_town(vec![person((20, 20))]);
        assert!(!world.map.walkable((20, 20)));
        assert!(world.map.walkable((21, 20)));
        assert_eq!(world.towner_at((20, 20)), Some(0));
        assert_eq!(world.towner_at((19, 19)), Some(0), "clicked on their head");
        assert_eq!(world.towner_at((21, 21)), None, "in front of them");
    }

    #[test]
    fn talking_walks_up_and_faces_them() {
        let mut world = open_town(vec![person((14, 10))]);
        world.talk_to(0);
        assert_eq!(run(&mut world, 200), Some(WorldEvent::Talk(0)));
        assert_eq!(world.player.square(), (13, 10));
        assert_eq!(world.player.facing(), Direction::SouthEast);
        // Walking somewhere afterwards doesn't talk again.
        world.walk_to((10, 10));
        assert_eq!(run(&mut world, 200), None);
        assert_eq!(world.player.square(), (10, 10));
    }

    #[test]
    fn stopping_on_stairs_reports_them() {
        let mut world = open_town(vec![]);
        world.player = Player::new((25, 33));
        world.walk_to((25, 31));
        assert_eq!(run(&mut world, 100), None, "next to the stairs: nothing");
        world.walk_to(TOWN_STAIRS_DOWN);
        assert_eq!(
            run(&mut world, 100),
            Some(WorldEvent::Travel(
                Area::Dungeon(1),
                Arrival::Stairs(Stairs::Down)
            ))
        );
    }

    #[test]
    fn sight_follows_the_player() {
        let mut world = open_town(vec![]);
        assert!(world.vision.is_visible((10, 10)));
        assert!(world.vision.is_visible((18, 10)));
        assert!(!world.vision.is_visible((40, 10)));
        world.walk_to((40, 10));
        run(&mut world, 400);
        assert!(world.vision.is_visible((40, 10)));
        assert!(!world.vision.is_visible((10, 10)), "left behind");
        assert!(world.vision.is_explored((10, 10)), "but explored");
        // Town is never dark.
        let mut map = light::LightMap::new(light::BLACK);
        world.light(&mut map, 1.0);
        assert_eq!(map.get((90, 90)), 0);
    }

    /// An open field (no townspeople) with a monster of type `id` on
    /// `square`.
    fn field_with(id: &str, square: GridPos) -> (World, MonsterId) {
        let mut world = open_town(vec![]);
        let kind = crate::monster_data::kind_index(id).unwrap();
        let monster = Monster::spawn(kind, square, &mut Rng::new(1));
        let id = world.add(monster);
        (world, id)
    }

    #[test]
    fn the_player_hunts_a_monster_down_and_gains_experience() {
        let (mut world, id) = field_with("zombie", (16, 10));
        assert!(!world.map.walkable((16, 10)), "monsters block their square");
        assert_eq!(world.monster_at_click((16, 10)), Some(id));
        let mut died = false;
        for _ in 0..3000 {
            if world.monsters.get(id).is_none() {
                died = true;
                break;
            }
            world.attack(id);
            world.tick();
        }
        assert!(died, "the zombie survived");
        assert_eq!(world.corpses.len(), 1);
        let body = world.corpses[0].square;
        assert!(world.map.walkable(body), "bodies don't block");
        assert!(world.player.stats.exp > 0);
        assert_eq!(world.monster_at_click(body), None);
    }

    #[test]
    fn waiting_monsters_stand_still_until_let_go() {
        let (mut world, id) = field_with("skeleton_axe", (14, 10));
        let full = world.player.stats.life;
        world.monsters_wait = true;
        let before = *world.monsters.get(id).unwrap();
        for _ in 0..500 {
            world.tick();
        }
        let after = world.monsters.get(id).unwrap();
        assert_eq!(
            (after.square, after.anim_tick),
            (before.square, before.anim_tick)
        );
        assert_eq!(world.player.stats.life, full, "nothing came to hit");
        world.monsters_wait = false;
        let moved = (0..500).any(|_| {
            world.tick();
            world.monsters.get(id).unwrap().square != before.square
        });
        assert!(moved, "let go, it comes");
    }

    #[test]
    fn monsters_wear_the_player_down() {
        let (mut world, _) = field_with("skeleton_axe", (11, 10));
        let full = world.player.stats.life;
        let mut hurt = false;
        for _ in 0..2000 {
            world.tick();
            if world.player.stats.life < full {
                hurt = true;
                break;
            }
        }
        assert!(hurt, "the skeleton never hit");
        // Taking the rest of the player's life ends in death.
        world.hurt_player(world.player.stats.life);
        assert!(world.player.is_down());
        let event = run(&mut world, 100);
        assert_eq!(event, Some(WorldEvent::PlayerDied));
        world.walk_to((20, 20));
        assert!(world.player.is_down(), "the dead don't walk");
    }

    /// An open dungeon floor with a Sorcerer and one monster of kind `id`.
    fn sorcerer_with(id: &str, square: GridPos) -> (World, MonsterId) {
        let (mut world, monster) = field_with(id, square);
        world.area = Area::Dungeon(1);
        world.player.stats =
            crate::character::Character::starting(crate::character::Class::Sorcerer);
        (world, monster)
    }

    #[test]
    fn a_firebolt_is_heard_from_cast_to_impact() {
        let (mut world, _) = sorcerer_with("zombie", (16, 10));
        world.take_sounds();
        assert_eq!(world.cast(Spell::Firebolt, Source::Known, (16, 10)), Ok(()));
        let mut heard = Vec::new();
        for _ in 0..40 {
            world.tick();
            heard.extend(world.take_sounds().into_iter().map(|h| h.file));
        }
        let at = |file: &str| heard.iter().position(|f| f == file);
        let cast = at("sfx\\misc\\cast2.wav").expect("casting");
        let flies = at("sfx\\misc\\fbolt1.wav").expect("the bolt flies");
        let hits = at("sfx\\misc\\firimp2.wav").expect("the bolt hits");
        assert!(cast < flies && flies < hits, "{heard:?}");
    }

    #[test]
    fn a_sorcerers_firebolts_burn_a_monster_down() {
        let (mut world, id) = sorcerer_with("zombie", (16, 10));
        let mana = world.player.stats.mana;
        assert_eq!(world.cast(Spell::Firebolt, Source::Known, (16, 10)), Ok(()));
        run(&mut world, 20);
        assert!(world.player.stats.mana < mana, "paid on the cast frame");
        assert!(
            world
                .missiles
                .iter()
                .any(|m| m.kind == MissileKind::Firebolt)
                || world.monsters.get(id).is_none_or(|m| m.life < m.max_life),
            "a firebolt flew"
        );
        let mut killed = false;
        for _ in 0..4000 {
            if world.monsters.get(id).is_none_or(|m| !m.is_alive()) {
                killed = true;
                break;
            }
            world.player.stats.mana = world.player.stats.max_mana;
            if world.player.is_free() {
                let _ = world.cast(Spell::Firebolt, Source::Known, (16, 10));
            }
            world.tick();
        }
        assert!(killed, "the zombie survived the firebolts");
        assert!(world.player.stats.exp > 0);
    }

    #[test]
    fn spells_need_mana_and_most_dont_work_in_town() {
        let (mut world, _) = sorcerer_with("zombie", (30, 30));
        world.player.stats.mana = 0;
        assert_eq!(
            world.cast(Spell::Firebolt, Source::Known, (16, 10)),
            Err(crate::spell::CastError::NoMana)
        );
        world.player.stats.mana = world.player.stats.max_mana;
        world.area = Area::Town;
        assert_eq!(
            world.cast(Spell::Firebolt, Source::Known, (16, 10)),
            Err(crate::spell::CastError::NotInTown)
        );
    }

    #[test]
    fn mana_shield_takes_damage_from_mana_first() {
        let (mut world, _) = sorcerer_with("zombie", (40, 40));
        world.player.stats.mana_shield = true;
        let (life, mana) = (world.player.stats.life, world.player.stats.mana);
        world.hurt_player(10 * POINT);
        assert_eq!(world.player.stats.life, life);
        assert_eq!(world.player.stats.mana, mana - 10 * POINT);
        // More than the mana left: the rest comes off life and the shield
        // drops.
        world.hurt_player(mana);
        assert_eq!(world.player.stats.mana, 0);
        assert_eq!(world.player.stats.life, life - 10 * POINT);
        assert!(!world.player.stats.mana_shield);
    }

    #[test]
    fn an_acid_puddle_burns_slowly_and_the_shield_takes_it() {
        let (mut world, beast) = sorcerer_with("acid_beast", (40, 40));
        let at = world.player.square();
        let mut spit = Missile::new(MissileKind::Acid, Owner::Monster(beast), at, at, 16);
        spit.damage = (10 * POINT, 20 * POINT);
        let mut spawned = Vec::new();
        world.burst(&spit, &mut spawned);
        let puddle = spawned.iter().find(|m| m.kind == MissileKind::AcidPuddle);
        let puddle = *puddle.expect("it leaves a puddle");
        world.player.stats.mana_shield = true;
        let (life, mana) = (world.player.stats.life, world.player.stats.mana);
        while !world.missile_hits_player(&puddle) {}
        assert_eq!(world.player.stats.life, life);
        assert_eq!(world.player.stats.mana, mana - POINT);
        // Without the shield it is life, a point at a time.
        world.player.stats.mana_shield = false;
        while !world.missile_hits_player(&puddle) {}
        assert_eq!(world.player.stats.life, life - POINT);
    }

    #[test]
    fn a_traps_arrow_does_the_level_to_twice_the_level() {
        use crate::object::TrapShot;
        let (mut world, _) = sorcerer_with("zombie", (40, 40));
        let at = world.player.square();
        world.player.stats.max_life = 1000 * POINT;
        for shot in [TrapShot::Arrow, TrapShot::FireArrow] {
            world.missiles.clear();
            world.trap_fires(shot, (at.0 - 5, at.1), at);
            let arrow = world.missiles[0];
            for _ in 0..50 {
                world.player.stats.life = 1000 * POINT;
                while !world.missile_hits_player(&arrow) {}
                let lost = 1000 * POINT - world.player.stats.life;
                assert!(
                    (arrow.level * POINT..=2 * arrow.level * POINT).contains(&lost),
                    "{shot:?}: {lost}"
                );
            }
        }
    }

    #[test]
    fn a_succubus_throws_blood_stars() {
        let (mut world, _) = sorcerer_with("succubus", (10, 16));
        world.player.stats.life = 10_000 * POINT;
        world.player.stats.max_life = 10_000 * POINT;
        let full = world.player.stats.life;
        let mut cast = false;
        for _ in 0..3000 {
            world.tick();
            cast |= world
                .missiles
                .iter()
                .any(|m| m.kind == MissileKind::BloodStar);
            if world.player.stats.life < full {
                break;
            }
        }
        assert!(cast, "the succubus never cast");
        assert!(world.player.stats.life < full, "no blood star hit");
    }

    #[test]
    fn a_bow_shoots_from_where_the_player_stands() {
        let (mut world, id) = sorcerer_with("zombie", (16, 10));
        world.player.stats = crate::character::Character::starting(crate::character::Class::Rogue);
        world.attack(id);
        let mut flew = false;
        for _ in 0..40 {
            world.tick();
            flew |= world.missiles.iter().any(|m| m.kind == MissileKind::Arrow);
        }
        assert!(flew, "no arrow");
        assert_eq!(world.player.square(), (10, 10), "didn't walk up");
    }

    #[test]
    fn a_bow_with_knockback_pushes_monsters_away() {
        let (mut world, id) = sorcerer_with("zombie", (16, 10));
        world.player.stats = crate::character::Character::starting(Class::Rogue);
        world.player.stats.gear.bonuses.knockback = true;
        let m = world.monsters.get_mut(id).unwrap();
        (m.life, m.max_life) = (1000 * POINT, 1000 * POINT);
        let mut pushed = false;
        for _ in 0..200 {
            world.attack(id);
            let before = world.monsters.get(id).unwrap().square;
            world.tick();
            let after = world.monsters.get(id).unwrap().square;
            pushed |= after.0 > before.0;
        }
        assert!(pushed);
    }

    #[test]
    fn what_is_picked_up_is_worn_or_goes_into_the_belt() {
        use crate::inventory::Inventory;
        let find = |world: &mut World, name: &str| {
            let item = Item::known(crate::item_data::base(name), &mut Rng::new(1));
            let at = world.drop_item(item, world.player.square()).unwrap();
            assert_eq!(world.take_item_at(at), Some(WorldEvent::PickedUp));
        };
        for classic in [false, true] {
            let mut world = open_town(vec![]);
            world.classic = classic;
            world.player.stats.inventory = Inventory::default();
            world.player.stats.update_gear();
            let bare = world.player.stats.gear;
            for name in ["short_sword", "buckler", "cap", "potion_of_healing"] {
                find(&mut world, name);
            }
            let hero = &world.player.stats;
            let worn = |slot| hero.inventory.body(slot).is_some();
            assert!(worn(BodySlot::LeftHand));
            assert_ne!(hero.gear.weapon_look, bare.weapon_look, "it counts at once");
            assert_eq!(worn(BodySlot::RightHand), !classic);
            assert_eq!(worn(BodySlot::Head), !classic);
            assert!(hero.inventory.belt(0).is_some());
            // What is worn stays on; what can't be used is only carried.
            let sword = hero.inventory.body(BodySlot::LeftHand).cloned();
            find(&mut world, "short_sword");
            find(&mut world, "full_plate_mail");
            let hero = &world.player.stats;
            assert_eq!(hero.inventory.body(BodySlot::LeftHand).cloned(), sword);
            assert!(hero.inventory.body(BodySlot::Chest).is_none());
        }
    }

    #[test]
    fn arrows_fly_until_they_hit_or_drop() {
        let (mut world, _) = field_with("skeleton_bow", (10, 17));
        let full = world.player.stats.life;
        let mut shot = false;
        for _ in 0..3000 {
            world.tick();
            shot |= !world.missiles.is_empty();
            if world.player.stats.life < full {
                break;
            }
        }
        assert!(shot, "the archer never shot");
        assert!(world.player.stats.life < full, "no arrow ever hit");
    }

    #[test]
    fn coming_back_finds_the_area_as_it_was_left() {
        let (mut world, id) = field_with("zombie", TOWN_START);
        world.walk_to((30, 30));
        run(&mut world, 50);
        world.return_to(Arrival::Start);
        assert!(
            world.monsters.get(id).is_some(),
            "the monster is still there"
        );
        let at = world.player.square();
        assert_ne!(at, TOWN_START, "not on top of the monster");
        assert_eq!(distance(at, TOWN_START), 1);
        assert_eq!(world.ticks(), 0);
    }

    #[test]
    fn stairs_lead_between_town_and_the_levels() {
        assert_eq!(Area::Town.through(Stairs::Down), Some(Area::Dungeon(1)));
        assert_eq!(Area::Town.through(Stairs::Up), None);
        assert_eq!(Area::Dungeon(1).through(Stairs::Up), Some(Area::Town));
        assert_eq!(Area::Dungeon(5).through(Stairs::Up), Some(Area::Dungeon(4)));
        assert_eq!(
            Area::Dungeon(5).through(Stairs::Down),
            Some(Area::Dungeon(6))
        );
        assert_eq!(Area::Dungeon(16).through(Stairs::Down), None);
        // A quest level's stairs lead back to its entrance's level.
        let tomb = Area::Quest(QuestLevel::SkeletonKing);
        assert_eq!(tomb.through(Stairs::Up), Some(Area::Dungeon(3)));
        assert_eq!(tomb.through(Stairs::Down), None);
        assert_eq!(
            tomb.arrival_through(Stairs::Up),
            Arrival::BackFrom(QuestLevel::SkeletonKing)
        );
        assert_eq!(tomb.name(), "Skeleton King's Lair");
    }
}
