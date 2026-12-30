//! Quest events: talking to the townspeople, quest monsters dying, quest
//! items picked up, and quest items lying on their levels (see
//! `docs/mechanics/quests.md` and `docs/mechanics/dialogue.md`).

use super::{Area, Greeting, WalkMap, World};
use crate::dungeon::{CRYPT_DEPTH, NEST_DEPTH};
use crate::floor::FloorItem;
use crate::item::Item;
use crate::item_data;
use crate::level::{GRID_SIZE, GridPos};
use crate::monster::Monster;
use crate::quest::{QuestId, Status, betrayer, mushroom, sign};
use crate::quest_level::QuestLevel;
use crate::rng::Rng;
use crate::speech::HeroLine;
use crate::talk::{Talk, Townsperson};
use crate::unique_data::uniques as uniques_table;

/// The cows' answers once the hero keeps clicking them, in turn.
const COW_LINES: [HeroLine; 3] = [
    HeroLine::JustACow,
    HeroLine::NotThirsty,
    HeroLine::NoMilkmaid,
];

impl World {
    /// The hero talks to townsperson `index` (after walking up to them):
    /// a quest event if one is due, otherwise their greeting and menu.
    pub fn talk_with(&mut self, index: usize) -> Talk {
        let Some(towner) = self.towners.get(index) else {
            return Talk::Nothing;
        };
        let Some(who) = Townsperson::of(&towner.data.name) else {
            return Talk::Nothing;
        };
        // Rewards land on the square in front of them.
        let (x, y) = towner.data.square;
        let at = (x, y + 1);
        if who != Townsperson::Cow {
            self.cow_clicks = 0;
            self.cow_line = 0;
        }
        let event = match who {
            Townsperson::Ogden => self.ogden_talks(index, at),
            Townsperson::Griswold => self.griswold_talks(at),
            Townsperson::Adria => self.adria_talks(),
            Townsperson::Pepin => self.pepin_talks(at),
            Townsperson::Cain => self.cain_talks(),
            Townsperson::WoundedMan => return self.wounded_man_talks(index),
            Townsperson::Cow => return self.cow_moos(),
            Townsperson::Lester => return self.farmer_talks(at),
            Townsperson::Gillian => self.gillian_talks(),
            Townsperson::Farnham | Townsperson::Wirt => None,
            // The game opens his menu itself.
            Townsperson::GraveKeeper => return Talk::Nothing,
        };
        match event {
            Some(line) => Talk::Says(line),
            None => who.greeting().map_or(Talk::Nothing, Talk::Menu),
        }
    }

    /// Would talking to townsperson `index` now start a quest line (their
    /// "!" mark)? Tried on a copy, so nothing changes.
    pub fn has_news(&self, index: usize) -> bool {
        let Some(who) = self
            .towners
            .get(index)
            .and_then(|t| Townsperson::of(&t.data.name))
        else {
            return false;
        };
        // Cows always moo; the rest only greet.
        if matches!(
            who,
            Townsperson::Cow | Townsperson::GraveKeeper | Townsperson::Farnham | Townsperson::Wirt
        ) {
            return false;
        }
        matches!(self.clone().talk_with(index), Talk::Says(_))
    }

    /// Is Cain's bounty done and waiting for its reward (his "?" mark)?
    pub fn bounty_ready(&self) -> bool {
        let hero = &self.player.stats;
        hero.bounty.as_ref().is_some_and(|b| b.is_done(hero))
    }

    /// Ogden (townsperson `index`): the hero's welcome home (once, as in the
    /// original; then his menu), then King Leoric and his sign.
    fn ogden_talks(&mut self, index: usize, at: GridPos) -> Option<&'static str> {
        if !self.quests.visited(0) {
            return self.towners[index].welcome().then_some("intro");
        }
        let quests = &mut self.quests;
        if quests.in_game(QuestId::KingLeoric) && (quests.visited(2) || quests.visited(4)) {
            let king = quests.get_mut(QuestId::KingLeoric);
            if king.told == 0 {
                king.told = 1;
                king.in_log = true;
                if king.status == Status::NotStarted {
                    king.status = Status::Active;
                    king.step = 1;
                }
                return Some("king2");
            }
            if king.status == Status::Done && king.told == 1 {
                king.told = 2;
                king.step = 2;
                return Some("king4");
            }
        }
        let sign = QuestId::OgdensSign;
        if quests.in_game(sign)
            && (quests.visited(3) || quests.visited(4))
            && quests.status(sign) != Status::Done
        {
            let state = quests.get_mut(sign);
            if state.told == 0 {
                state.told = 1;
                state.in_log = true;
                if state.status == Status::NotStarted {
                    state.status = Status::Active;
                    state.step = sign::OGDEN_ASKED;
                }
                return Some("banner2");
            }
            if state.told == 1 && self.take_carried("tavern_sign") {
                let state = self.quests.get_mut(sign);
                state.status = Status::Done;
                state.step = sign::HANDED_OVER;
                self.reward("harlequin_crest", sign, at);
                return Some("banner3");
            }
        }
        None
    }

    /// Griswold: the magic rock and the Anvil of Fury.
    fn griswold_talks(&mut self, at: GridPos) -> Option<&'static str> {
        let rock = QuestId::MagicRock;
        let quests = &mut self.quests;
        if quests.in_game(rock)
            && (quests.visited(4) || quests.visited(5))
            && quests.status(rock) != Status::Done
        {
            if quests.get(rock).told == 0 {
                quests.start(rock);
                quests.get_mut(rock).told = 1;
                return Some("infra5");
            }
            if quests.get(rock).told == 1 && self.take_carried("magic_rock") {
                self.quests.finish(rock);
                self.reward("empyrean_band", rock, at);
                return Some("infra7");
            }
        }
        let anvil = QuestId::AnvilOfFury;
        let quests = &mut self.quests;
        if !matches!(quests.status(anvil), Status::NotInGame | Status::Done) {
            if (quests.visited(9) || quests.visited(10)) && quests.get(anvil).told == 0 {
                quests.start(anvil);
                quests.get_mut(anvil).told = 1;
                return Some("anvil5");
            }
            if quests.get(anvil).told == 1 && self.take_carried("anvil_of_fury") {
                self.quests.finish(anvil);
                self.reward("griswolds_edge", anvil, at);
                return Some("anvil7");
            }
        }
        None
    }

    /// Adria: the Black Mushroom.
    fn adria_talks(&mut self) -> Option<&'static str> {
        let id = QuestId::BlackMushroom;
        let status = self.quests.status(id);
        if status == Status::NotStarted && self.take_carried("fungal_tome") {
            self.quests.start(id);
            self.quests.get_mut(id).step = mushroom::TOME_GIVEN;
            return Some("mush8");
        }
        if status != Status::Active {
            return None;
        }
        let step = self.quests.get(id).step;
        if (mushroom::TOME_GIVEN..mushroom::MUSHROOM_GIVEN).contains(&step) {
            if self.take_carried("black_mushroom") {
                self.quests.get_mut(id).step = mushroom::MUSHROOM_GIVEN;
                return Some("mush10");
            }
            // She asks for the mushroom once.
            let state = self.quests.get_mut(id);
            if state.told == 0 {
                state.told = 1;
                return Some("mush9");
            }
        }
        if step >= mushroom::MUSHROOM_GIVEN {
            if self.carries("brain", false) {
                self.quests.get_mut(id).told = mushroom::SENT_TO_PEPIN;
                return Some("mush11");
            }
            if self.carries("spectral_elixir", true) {
                self.quests.finish(id);
                return Some("mush12");
            }
        }
        None
    }

    /// Pepin: the Poisoned Water Supply and the brain for his elixir.
    fn pepin_talks(&mut self, at: GridPos) -> Option<&'static str> {
        let water = QuestId::PoisonedWater;
        let quests = &mut self.quests;
        if quests.in_game(water) {
            let state = *quests.get(water);
            // After the hero has been down once, or found the cave first.
            if (state.status == Status::NotStarted && (quests.visited(1) || quests.visited(5)))
                || (state.status == Status::Active && !state.in_log)
            {
                quests.start(water);
                return Some("poison3");
            }
            if state.status == Status::Done && state.step != 2 {
                quests.get_mut(water).step = 2;
                self.reward("ring_of_truth", water, at);
                return Some("poison5");
            }
        }
        let id = QuestId::BlackMushroom;
        let step = self.quests.get(id).step;
        if self.quests.status(id) == Status::Active
            && (mushroom::MUSHROOM_GIVEN..mushroom::BRAIN_GIVEN).contains(&step)
            && self.take_carried("brain")
        {
            self.reward("spectral_elixir", id, at);
            self.quests.get_mut(id).step = mushroom::BRAIN_GIVEN;
            return Some("mush4");
        }
        None
    }

    /// Cain: the Staff of Lazarus, and Diablo once Lazarus is dead.
    fn cain_talks(&mut self) -> Option<&'static str> {
        let id = QuestId::Lazarus;
        if self.quests.status(id) == Status::NotStarted && self.take_carried("staff_of_lazarus") {
            self.quests.start(id);
            self.quests.get_mut(id).step = 2;
            return Some("vile1");
        }
        let state = self.quests.get_mut(id);
        if state.status == Status::Done && state.step == 7 {
            state.step = 8;
            self.quests.get_mut(QuestId::Diablo).in_log = true;
            return Some("vile3");
        }
        None
    }

    /// The wounded man tells of the Butcher once: his last words. Afterwards
    /// the hero promises to avenge him. (He isn't in town at all if the
    /// Butcher isn't in this game or is dead: see
    /// [`World::place_wounded_man`].)
    fn wounded_man_talks(&mut self, index: usize) -> Talk {
        let state = self.quests.get_mut(QuestId::Butcher);
        match (state.status, state.step) {
            (Status::Done | Status::NotInGame, _) => Talk::Nothing,
            (_, 1) => Talk::Hero(HeroLine::DeathWillBeAvenged),
            _ => {
                state.status = Status::Active;
                state.in_log = true;
                state.step = 1;
                self.towners[index].freeze();
                Talk::Says("butch9")
            }
        }
    }

    /// The hero comes to town: the wounded man lies by the cathedral only
    /// if the Butcher is in this game and still alive, and he is dead if he
    /// has told his story.
    pub(super) fn place_wounded_man(&mut self) {
        let Some(index) = self.wounded_man() else {
            return;
        };
        let butcher = self.quests.get(QuestId::Butcher);
        if matches!(butcher.status, Status::NotInGame | Status::Done) {
            let gone = self.towners.remove(index);
            if let Some(i) = WalkMap::index(gone.data.square) {
                self.map.occupied[i] = false;
            }
        } else if butcher.step == 1 {
            self.towners[index].die();
        }
    }

    /// Whatever was being said is over: if it was the wounded man's story,
    /// he dies.
    pub(super) fn last_words_over(&mut self) {
        if self.quests.get(QuestId::Butcher).step == 1
            && let Some(index) = self.wounded_man()
        {
            self.towners[index].die();
        }
    }

    /// The wounded man, if he is here (by index into [`World::towners`]).
    fn wounded_man(&self) -> Option<usize> {
        self.towners
            .iter()
            .position(|t| Townsperson::of(&t.data.name) == Some(Townsperson::WoundedMan))
    }

    /// A cow moos; the fourth click gets the other moo, and from the
    /// eighth on, every fourth click the hero says something too.
    fn cow_moos(&mut self) -> Talk {
        self.cow_clicks += 1;
        if self.cow_clicks == 4 {
            return Talk::Moo("cow2", None);
        }
        if self.cow_clicks >= 8 {
            self.cow_clicks = 4;
            let line = COW_LINES[usize::from(self.cow_line)];
            self.cow_line = (self.cow_line + 1) % 3;
            return Talk::Moo("cow1", Some(line));
        }
        Talk::Moo("cow1", None)
    }

    /// Does the hero carry an item of base `id` in the pack (or, with
    /// `belt`, on the belt)?
    pub(super) fn carries(&self, id: &str, belt: bool) -> bool {
        let base = item_data::base(id);
        let inventory = &self.player.stats.inventory;
        inventory.grid().iter().any(|g| g.item.base == base)
            || (belt
                && (0..crate::inventory::BELT_SIZE)
                    .any(|i| inventory.belt(i).is_some_and(|item| item.base == base)))
    }

    /// On first coming to levels 1, 5, 9 and 13 the hero remarks on the
    /// place, two seconds in; level 16 has a sound of its own, and on levels
    /// 17 and 19 of Hellfire the Defiler speaks (with its text box). The
    /// Skeleton King calls out to the hero who first comes into his tomb
    /// while his quest is still to be done.
    pub(super) fn plan_greeting(&mut self) {
        let depth = match self.area {
            Area::Dungeon(depth) => depth,
            Area::Quest(QuestLevel::SkeletonKing) => {
                let king = QuestLevel::SkeletonKing;
                if !self.quests.visited_quest_level(king)
                    && self.quests.get(king.quest()).status != Status::Done
                {
                    let call = Greeting::Sound("sfx\\monsters\\sking01.wav");
                    self.greeting = Some((self.ticks + 10, call));
                }
                return;
            }
            _ => return,
        };
        if self.quests.visited(depth) {
            return;
        }
        let greeting = match depth {
            1 => Greeting::Hero(HeroLine::HolyPlaceFouled),
            5 => Greeting::Hero(HeroLine::SmellOfDeath),
            9 => Greeting::Hero(HeroLine::HotDownHere),
            13 => Greeting::Hero(HeroLine::GettingClose),
            16 => Greeting::Sound("sfx\\misc\\lvl16int.wav"),
            NEST_DEPTH => {
                // Something down here has woken up.
                let defiler = self.quests.get_mut(QuestId::Defiler);
                if defiler.status == Status::NotStarted {
                    defiler.status = Status::Active;
                    defiler.in_log = true;
                }
                Greeting::Says("defiler1")
            }
            // The Defiler speaks again, from further down.
            19 => Greeting::Says("defiler3"),
            CRYPT_DEPTH => Greeting::Hero(HeroLine::PlaceOfPower),
            _ => return,
        };
        self.greeting = Some((self.ticks + 40, greeting));
    }

    /// A townsperson's reward for `quest`: quest item `id` on the ground at
    /// `at` (or the nearest free square).
    fn reward(&mut self, id: &str, quest: QuestId, at: GridPos) {
        let mut dice = self.rng.split();
        let item = Item::quest_item(id, &mut dice);
        let item = self.fitting_reward(item, i32::from(quest.data().level));
        let _ = self.drop_item(item, at);
    }

    /// A quest monster died (by any hand): its quest is done and the hero
    /// says something about it.
    pub(super) fn quest_kill(&mut self, dead: &Monster) {
        let Some(unique) = dead.unique else {
            return;
        };
        let (quest, line) = match uniques_table()[usize::from(unique)].id.as_str() {
            "the_defiler" => {
                self.quests.finish(QuestId::Defiler);
                return;
            }
            "skeleton_king" => (QuestId::KingLeoric, HeroLine::RestLeoric),
            "the_butcher" => (QuestId::Butcher, HeroLine::DeadAvenged),
            "gharbad_the_weak" => (QuestId::Gharbad, HeroLine::NotImpressed),
            "zhar_the_mad" => (QuestId::Zhar, HeroLine::LostConcentration),
            "warlord_of_blood" => (QuestId::WarlordOfBlood, HeroLine::WarlordFalls),
            "arch_bishop_lazarus" => {
                self.quests.get_mut(QuestId::Lazarus).step = betrayer::DEAD;
                let diablo = self.quests.get_mut(QuestId::Diablo);
                if diablo.status != Status::NotInGame {
                    diablo.status = Status::Active;
                }
                (QuestId::Lazarus, HeroLine::BetrayerFalls)
            }
            _ => return,
        };
        self.quests.finish(quest);
        self.hero_line = Some(line);
        // Lazarus' death opens the red portal back to level 15.
        self.open_red_portals();
    }

    /// Instead of its usual drop, a monster drops the brain Pepin needs
    /// while the hero is looking for one. True if it did.
    pub(super) fn drops_brain(&mut self, dead: &Monster) -> bool {
        let id = QuestId::BlackMushroom;
        if dead.unique.is_some()
            || self.quests.status(id) != Status::Active
            || self.quests.get(id).step != mushroom::MUSHROOM_GIVEN
        {
            return false;
        }
        self.quests.get_mut(id).step = mushroom::BRAIN_DROPPED;
        let mut dice = self.rng.split();
        let _ = self.drop_item(Item::quest_item("brain", &mut dice), dead.square);
        true
    }

    /// The hero picked up `item`: some quest items move their quest on.
    pub(super) fn quest_pickup(&mut self, base: usize) {
        let id = item_data::item_tables().bases[base].id.as_str();
        let quests = &mut self.quests;
        match id {
            "optic_amulet" if quests.status(QuestId::HallsOfTheBlind) == Status::Active => {
                quests.finish(QuestId::HallsOfTheBlind);
            }
            "arkaines_valor" if quests.status(QuestId::Valor) == Status::Active => {
                quests.finish(QuestId::Valor);
                self.hero_line = Some(HeroLine::ArkaineProtects);
            }
            "black_mushroom"
                if quests.status(QuestId::BlackMushroom) == Status::Active
                    && quests.get(QuestId::BlackMushroom).step == mushroom::MUSHROOM_OUT =>
            {
                quests.get_mut(QuestId::BlackMushroom).step = mushroom::MUSHROOM_PICKED;
                self.hero_line = Some(HeroLine::BigMushroom);
            }
            "anvil_of_fury" | "magic_rock" => {
                let (quest, line) = if id == "magic_rock" {
                    (QuestId::MagicRock, HeroLine::WhatGriswoldWanted)
                } else {
                    (QuestId::AnvilOfFury, HeroLine::ForGriswold)
                };
                let state = quests.get_mut(quest);
                if state.status == Status::NotStarted {
                    state.status = Status::Active;
                }
                if state.in_log {
                    self.hero_line = Some(line);
                }
            }
            "golden_elixir" if quests.in_game(QuestId::Lachdanan) => {
                self.hero_line = Some(HeroLine::ForLachdanan);
            }
            _ => self.hellfire_pickup(id),
        }
    }

    /// Quest items that lie on a new level from the start: the fungal tome
    /// (Black Mushroom) and the Anvil of Fury on its island.
    pub(super) fn place_quest_items(&mut self, start: GridPos, rng: &mut Rng) {
        let depth = self.depth();
        let mushroom_quest = QuestId::BlackMushroom;
        let tome_due = self.quests.on_level(mushroom_quest, depth)
            && self.quests.status(mushroom_quest) == Status::NotStarted
            && self.quests.get(mushroom_quest).step == 0;
        if tome_due && self.random_quest_item("fungal_tome", start, rng) {
            self.quests.get_mut(mushroom_quest).step = mushroom::TOME_ON_LEVEL;
        }
        if let Some(note) = self.note_here() {
            self.random_quest_item(note, start, rng);
        }
        if self.quests.on_level(QuestId::AnvilOfFury, depth)
            && let Some(at) = self
                .dungeon
                .as_ref()
                .and_then(|d| d.set_piece_square((11, 11)))
        {
            let item = Item::quest_item("anvil_of_fury", rng);
            let _ = self.drop_item(item, at);
        }
    }

    /// The golden elixir lies on the level below Lachdanan once he has asked
    /// for it. This is seen to whenever a hero comes there: they may have
    /// been there before he asked.
    pub(super) fn place_elixir(&mut self) {
        let veil = QuestId::Lachdanan;
        if self.area != Area::Dungeon(veil.data().level + 1)
            || self.quests.status(veil) != Status::Active
            || self.quests.get(veil).step != 0
        {
            return;
        }
        let elixir = item_data::base("golden_elixir");
        let found = self.items.iter().any(|i| i.item.base == elixir)
            || self.carries("golden_elixir", false);
        let mut rng = self.rng.split();
        if found || self.random_quest_item("golden_elixir", self.player.square(), &mut rng) {
            self.quests.get_mut(veil).step = 1;
        }
    }

    /// Puts quest item `id` somewhere random in an open area. False if no
    /// place was found.
    fn random_quest_item(&mut self, id: &str, start: GridPos, rng: &mut Rng) -> bool {
        let Some(square) = self.random_item_spot(start, 5, rng) else {
            return false;
        };
        let item = Item::quest_item(id, rng);
        self.items.push(FloorItem {
            item,
            square,
            ticks: u32::MAX,
        });
        true
    }

    /// A random square where an item may lie, with the `area` × `area`
    /// block from it all free (so quest items land in the open). Not the
    /// hero's starting square.
    pub(super) fn random_item_spot(
        &self,
        start: GridPos,
        area: i32,
        rng: &mut Rng,
    ) -> Option<GridPos> {
        let size = GRID_SIZE as u32;
        (0..1000).find_map(|_| {
            let p = (rng.below(size) as i32, rng.below(size) as i32);
            let open = (0..area)
                .all(|dy| (0..area).all(|dx| self.free_for_item((p.0 + dx, p.1 + dy), true)));
            (p != start && open).then_some(p)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::Level;
    use crate::monster_data::kind_index;
    use crate::quest::Quests;
    use crate::towners::town_people;
    use crate::unique_data::unique_index;
    use crate::world::{Area, WorldEvent};
    use d1_formats::PillarFlags;

    /// Tristram's people on open floor, every quest in the game.
    fn town() -> World {
        let level = Level::filled(13, vec![PillarFlags(0); 600]);
        let mut world = World::town(level, town_people(false), (60, 60), 3);
        world.quests = Quests::every();
        world
    }

    /// The townsperson called `name` (first word).
    fn person(world: &World, name: &str) -> usize {
        world
            .towners
            .iter()
            .position(|t| t.data.name.starts_with(name))
            .unwrap()
    }

    fn give(world: &mut World, id: &str) {
        let item = Item::quest_item(id, &mut Rng::new(1));
        world.player.stats.inventory.auto_place(item).unwrap();
    }

    fn floor_items(world: &World) -> Vec<String> {
        world
            .items
            .iter()
            .map(|i| i.item.data().id.clone())
            .collect()
    }

    pub(super) fn carries(world: &World, id: &str) -> bool {
        world.carries(id, true)
    }

    #[test]
    fn the_wounded_man_tells_his_story_once() {
        let mut world = town();
        let man = person(&world, "Wounded");
        assert_eq!(world.talk_with(man), Talk::Says("butch9"));
        assert_eq!(world.quests.status(QuestId::Butcher), Status::Active);
        assert!(world.quests.get(QuestId::Butcher).in_log);
        assert_eq!(
            world.talk_with(man),
            Talk::Hero(HeroLine::DeathWillBeAvenged)
        );
        world.quests.finish(QuestId::Butcher);
        assert_eq!(world.talk_with(man), Talk::Nothing);
    }

    #[test]
    fn the_wounded_man_dies_once_his_story_is_told() {
        let mut world = town();
        world.arrived();
        let man = person(&world, "Wounded");
        let moves = |world: &mut World| {
            let first = world.towners[man].frame();
            (0..100).any(|_| {
                world.tick();
                world.towners[man].frame() != first
            })
        };
        assert!(moves(&mut world), "alive");
        assert_eq!(world.talk_with(man), Talk::Says("butch9"));
        assert!(!moves(&mut world), "still while he speaks");
        assert_eq!(world.towners[man].data.name, "Wounded Townsman");
        world.speech_over();
        assert_eq!(world.towners[man].data.name, "Slain Townsman");
        assert!(!moves(&mut world), "dead");
        assert_eq!(world.towners[man].frame(), 0);
        assert_eq!(
            world.talk_with(man),
            Talk::Hero(HeroLine::DeathWillBeAvenged)
        );
        // Still dead on coming back to town.
        let mut later = town();
        later.quests = world.quests.clone();
        later.arrived();
        assert_eq!(later.towners[man].data.name, "Slain Townsman");
    }

    #[test]
    fn the_wounded_man_is_there_only_while_the_butcher_lives() {
        for status in [Status::NotInGame, Status::Done] {
            let mut world = town();
            let people = world.towners.len();
            world.quests.get_mut(QuestId::Butcher).status = status;
            let square = world.towners[person(&world, "Wounded")].data.square;
            let i = WalkMap::index(square).unwrap();
            assert!(world.map.occupied[i]);
            world.arrived();
            assert_eq!(world.towners.len(), people - 1);
            assert_eq!(world.towner_at(square), None);
            assert!(!world.map.occupied[i], "nobody lies there");
        }
    }

    #[test]
    fn the_news_mark_shows_until_the_news_is_told() {
        let mut world = town();
        let ogden = person(&world, "Ogden");
        assert!(world.has_news(ogden), "his welcome is news");
        let _ = world.talk_with(ogden);
        assert!(!world.has_news(ogden), "told: no more mark");
        let cain = person(&world, "Cain");
        assert!(!world.has_news(cain));
        assert!(!world.bounty_ready());
    }

    #[test]
    fn ogden_welcomes_the_hero_then_tells_of_the_king_and_his_sign() {
        let mut world = town();
        let ogden = person(&world, "Ogden");
        assert_eq!(world.talk_with(ogden), Talk::Says("intro"));
        assert_eq!(world.talk_with(ogden), Talk::Menu("ogden1"), "said once");
        world.quests.leave(0);
        assert_eq!(world.talk_with(ogden), Talk::Menu("ogden1"));
        // Back from level 2: the king's story; level 3: the sign.
        world.quests.leave(2);
        assert_eq!(world.talk_with(ogden), Talk::Says("king2"));
        assert_eq!(world.quests.status(QuestId::KingLeoric), Status::Active);
        world.quests.leave(3);
        assert_eq!(world.talk_with(ogden), Talk::Says("banner2"));
        assert_eq!(world.talk_with(ogden), Talk::Menu("ogden1"));
        world.quests.finish(QuestId::KingLeoric);
        assert_eq!(world.talk_with(ogden), Talk::Says("king4"));
        give(&mut world, "tavern_sign");
        assert_eq!(world.talk_with(ogden), Talk::Says("banner3"));
        assert_eq!(world.quests.status(QuestId::OgdensSign), Status::Done);
        assert!(!carries(&world, "tavern_sign"));
        assert_eq!(floor_items(&world), ["harlequin_crest"]);
        assert_eq!(world.talk_with(ogden), Talk::Menu("ogden1"));
    }

    #[test]
    fn griswold_wants_the_rock_and_the_anvil() {
        let mut world = town();
        let griswold = person(&world, "Griswold");
        assert_eq!(world.talk_with(griswold), Talk::Menu("griswold1"));
        world.quests.leave(5);
        assert_eq!(world.talk_with(griswold), Talk::Says("infra5"));
        assert_eq!(world.talk_with(griswold), Talk::Menu("griswold1"));
        give(&mut world, "magic_rock");
        assert_eq!(world.talk_with(griswold), Talk::Says("infra7"));
        assert_eq!(world.quests.status(QuestId::MagicRock), Status::Done);
        world.quests.leave(9);
        assert_eq!(world.talk_with(griswold), Talk::Says("anvil5"));
        give(&mut world, "anvil_of_fury");
        assert_eq!(world.talk_with(griswold), Talk::Says("anvil7"));
        assert_eq!(floor_items(&world), ["empyrean_band", "griswolds_edge"]);
    }

    #[test]
    fn the_black_mushroom_goes_from_hand_to_hand() {
        let mut world = town();
        let adria = person(&world, "Adria");
        let pepin = person(&world, "Pepin");
        let id = QuestId::BlackMushroom;
        assert_eq!(world.talk_with(adria), Talk::Menu("adria1"));
        give(&mut world, "fungal_tome");
        assert_eq!(world.talk_with(adria), Talk::Says("mush8"));
        assert_eq!(world.quests.status(id), Status::Active);
        assert_eq!(world.talk_with(adria), Talk::Says("mush9"));
        assert_eq!(world.talk_with(adria), Talk::Menu("adria1"), "asked once");
        // The patch gave the mushroom and the hero picked it up.
        world.quests.get_mut(id).step = mushroom::MUSHROOM_OUT;
        world.quest_pickup(item_data::base("black_mushroom"));
        assert_eq!(world.hero_line, Some(HeroLine::BigMushroom));
        assert_eq!(world.quests.get(id).step, mushroom::MUSHROOM_PICKED);
        give(&mut world, "black_mushroom");
        assert_eq!(world.talk_with(adria), Talk::Says("mush10"));
        // The next monster to die drops the brain.
        world.area = Area::Dungeon(9);
        let fallen = Monster::spawn(
            kind_index("fallen_one_spear").unwrap(),
            (70, 70),
            &mut Rng::new(2),
        );
        assert!(world.drops_brain(&fallen));
        assert!(!world.drops_brain(&fallen), "only one brain");
        assert!(floor_items(&world).contains(&"brain".to_string()));
        world.area = Area::Town;
        give(&mut world, "brain");
        assert_eq!(world.talk_with(adria), Talk::Says("mush11"));
        assert_eq!(world.talk_with(pepin), Talk::Says("mush4"));
        assert!(floor_items(&world).contains(&"spectral_elixir".to_string()));
        assert_eq!(world.talk_with(adria), Talk::Menu("adria1"));
        give(&mut world, "spectral_elixir");
        assert_eq!(world.talk_with(adria), Talk::Says("mush12"));
        assert_eq!(world.quests.status(id), Status::Done);
    }

    #[test]
    fn pepin_and_cain_start_and_reward_their_quests() {
        let mut world = town();
        let pepin = person(&world, "Pepin");
        let cain = person(&world, "Cain");
        world.quests.leave(1);
        assert_eq!(world.talk_with(pepin), Talk::Says("poison3"));
        assert_eq!(world.talk_with(pepin), Talk::Menu("pepin1"));
        world.quests.finish(QuestId::PoisonedWater);
        assert_eq!(world.talk_with(pepin), Talk::Says("poison5"));
        assert_eq!(floor_items(&world), ["ring_of_truth"]);
        assert_eq!(world.talk_with(pepin), Talk::Menu("pepin1"));
        give(&mut world, "staff_of_lazarus");
        assert_eq!(world.talk_with(cain), Talk::Says("vile1"));
        assert_eq!(world.quests.status(QuestId::Lazarus), Status::Active);
        assert_eq!(world.talk_with(cain), Talk::Menu("story1"));
    }

    #[test]
    fn cows_moo_and_the_hero_gets_tired_of_them() {
        let mut world = town();
        let cow = person(&world, "Cow");
        let moos: Vec<Talk> = (0..9).map(|_| world.talk_with(cow)).collect();
        assert_eq!(moos[0], Talk::Moo("cow1", None));
        assert_eq!(moos[3], Talk::Moo("cow2", None));
        assert_eq!(moos[7], Talk::Moo("cow1", Some(HeroLine::JustACow)));
        assert_eq!(moos[8], Talk::Moo("cow1", None));
        // Talking to anyone else starts the count over.
        world.talk_with(person(&world, "Farnham"));
        assert_eq!(world.talk_with(cow), Talk::Moo("cow1", None));
    }

    #[test]
    fn killing_a_quest_monster_finishes_its_quest() {
        let mut world = town();
        world.area = Area::Dungeon(3);
        let mut king = Monster::spawn(
            kind_index("skeleton_king").unwrap(),
            (70, 70),
            &mut Rng::new(2),
        );
        king.unique = unique_index("skeleton_king").map(|u| u as u8);
        let id = world.add(king);
        world.quests.start(QuestId::KingLeoric);
        world.kill_monster(id, true);
        assert_eq!(world.quests.status(QuestId::KingLeoric), Status::Done);
        let events: Vec<WorldEvent> = (0..3).filter_map(|_| world.tick()).collect();
        assert!(events.contains(&WorldEvent::HeroSays(HeroLine::RestLeoric)));
        // Lazarus' death opens the way to Diablo.
        let mut lazarus = Monster::spawn(0, (72, 72), &mut Rng::new(2));
        lazarus.unique = unique_index("arch_bishop_lazarus").map(|u| u as u8);
        world.quest_kill(&lazarus);
        assert_eq!(world.quests.status(QuestId::Lazarus), Status::Done);
        assert_eq!(world.quests.status(QuestId::Diablo), Status::Active);
        world.area = Area::Town;
        let cain = person(&world, "Cain");
        assert_eq!(world.talk_with(cain), Talk::Says("vile3"));
        assert!(world.quests.get(QuestId::Diablo).in_log);
    }

    #[test]
    fn the_hero_remarks_on_first_coming_to_a_new_part_of_the_dungeon() {
        let heard = |depth: u8, visited: bool| {
            let mut world = town();
            world.towners.clear();
            world.area = Area::Dungeon(depth);
            if visited {
                world.quests.leave(depth);
            }
            world.plan_greeting();
            let events: Vec<WorldEvent> = (0..45).filter_map(|_| world.tick()).collect();
            events
        };
        assert_eq!(
            heard(1, false),
            [WorldEvent::HeroSays(HeroLine::HolyPlaceFouled)]
        );
        assert_eq!(
            heard(13, false),
            [WorldEvent::HeroSays(HeroLine::GettingClose)]
        );
        assert_eq!(
            heard(16, false),
            [WorldEvent::Sound("sfx\\misc\\lvl16int.wav")]
        );
        assert!(heard(2, false).is_empty());
        assert!(heard(5, true).is_empty(), "only the first time");
    }

    #[test]
    fn the_skeleton_king_calls_out_on_first_coming_to_his_tomb() {
        let king = QuestLevel::SkeletonKing;
        let heard = |left_before: bool, done: bool| {
            let mut world = town();
            world.towners.clear();
            world.area = Area::Quest(king);
            if left_before {
                world.quests.leave_quest_level(king);
            }
            if done {
                world.quests.get_mut(king.quest()).status = Status::Done;
            }
            world.plan_greeting();
            let events: Vec<WorldEvent> = (0..45).filter_map(|_| world.tick()).collect();
            events
        };
        let call = WorldEvent::Sound("sfx\\monsters\\sking01.wav");
        assert_eq!(heard(false, false), [call]);
        assert!(heard(true, false).is_empty(), "only the first time");
        assert!(heard(false, true).is_empty(), "not once he is dead");
    }

    #[test]
    fn books_are_read_out() {
        use crate::world::Reading;
        let blind = Reading::Quest(QuestId::HallsOfTheBlind).speech().unwrap();
        assert_eq!(blind.speaker, "Hero");
        let page = Reading::Story { tale: 2, depth: 8 }.speech().unwrap();
        assert_eq!(page.id, "book32");
        assert_eq!(page.speaker, "Narrator");
        assert!(Reading::Quest(QuestId::Lazarus).speech().is_none());
    }

    #[test]
    fn quest_items_lie_on_their_levels() {
        let mut world = town();
        world.towners.clear();
        world.area = Area::Dungeon(9);
        world.place_quest_items((60, 60), &mut Rng::new(4));
        assert_eq!(floor_items(&world), ["fungal_tome"]);
        assert_eq!(
            world.quests.get(QuestId::BlackMushroom).step,
            mushroom::TOME_ON_LEVEL
        );
        // Not twice.
        world.place_quest_items((60, 60), &mut Rng::new(4));
        assert_eq!(world.items.len(), 1);
        // The golden elixir only once Lachdanan asked for it.
        world.area = Area::Dungeon(15);
        world.place_quest_items((60, 60), &mut Rng::new(4));
        assert_eq!(world.items.len(), 1);
        // The heroes were there before he asked, and it comes only once.
        world.arrived();
        assert_eq!(world.items.len(), 1);
        world.quests.start(QuestId::Lachdanan);
        world.arrived();
        world.arrived();
        assert_eq!(world.items.len(), 2);
        assert!(floor_items(&world).contains(&"golden_elixir".to_string()));
    }
}
