//! Hellfire's own quests: Lester's orchard and the Nest under it, the
//! Defiler, the map to the Crypt, and Na-Krul (see "Hellfire's quests" in
//! `docs/mechanics/quests.md`).

use super::magic::blast_at;
use super::{Area, Greeting, Reading, World, WorldEvent};
use crate::dungeon::{CRYPT_DEPTH, NEST_DEPTH};
use crate::item::{Item, Making};
use crate::item_data;
use crate::item_data::ItemKind;
use crate::level::GridPos;
use crate::missile::{Blast, Owner};
use crate::monster::{Monster, THE_BUTCHER};
use crate::object::{ItemPick, na_kruls_wall};
use crate::quest::{QuestId, Status, na_krul};
use crate::speech::HeroLine;
use crate::talk::Talk;
use crate::unique_data::uniques;

/// The squares of the thing in Lester's orchard (least and greatest).
const ORCHARD: (GridPos, GridPos) = ((79, 61), (82, 64));
/// Those of the grave that hides the Crypt.
const GRAVE: (GridPos, GridPos) = ((35, 20), (38, 24));
/// The three pieces of the necromancer's note.
const NOTES: [&str; 3] = ["torn_note_1", "torn_note_2", "torn_note_3"];
/// What the bang in the orchard sounds like.
const BANG: &str = "sfx\\misc\\nestxpld.wav";

/// Is `at` in `area`, or right beside it?
fn near(at: GridPos, ((x1, y1), (x2, y2)): (GridPos, GridPos)) -> bool {
    (x1 - 1..=x2 + 1).contains(&at.0) && (y1 - 1..=y2 + 1).contains(&at.1)
}

impl World {
    /// Lester the farmer: he gives the hero a bomb for the thing in his
    /// orchard, once the hero is up to it, and thanks them afterwards.
    pub(super) fn farmer_talks(&mut self, at: GridPos) -> Talk {
        let id = QuestId::FarmersOrchard;
        let has_bomb = self.carries("rune_bomb", false);
        let quests = &mut self.quests;
        let line = match quests.status(id) {
            Status::NotInGame => return Talk::Nothing,
            Status::Done if quests.get(id).told != 0 => return Talk::Nothing,
            Status::Done => {
                quests.get_mut(id).told = 1;
                self.quest_gift("auric_amulet", at);
                "farmer4"
            }
            _ if has_bomb => {
                self.quests.start(id);
                "farmer2"
            }
            Status::Active => "farmer3",
            Status::NotStarted => {
                if !quests.visited(9) && self.player.stats.level < 15 {
                    if quests.visited(7) {
                        "farmer9"
                    } else if quests.visited(5) {
                        "farmer7"
                    } else if quests.visited(2) {
                        "farmer5"
                    } else {
                        "farmer8"
                    }
                } else {
                    quests.start(id);
                    self.quest_gift("rune_bomb", at);
                    "farmer1"
                }
            }
        };
        Talk::Says(line)
    }

    /// Gillian knows an old story about the cathedral map.
    pub(super) fn gillian_talks(&mut self) -> Option<&'static str> {
        let id = QuestId::GraveMatters;
        if !self.quests.in_game(id)
            || self.quests.visited(CRYPT_DEPTH)
            || self.quests.get(id).told != 0
            || !self.carries("cathedral_map", false)
        {
            return None;
        }
        self.quests.start(id);
        let state = self.quests.get_mut(id);
        state.in_log = true;
        state.told = 1;
        Some("grave8")
    }

    /// Puts quest item `id` on the ground near `at`.
    fn quest_gift(&mut self, id: &str, at: GridPos) {
        let mut dice = self.rng.split();
        let item = Item::quest_item(id, &mut dice);
        let _ = self.drop_item(item, at);
    }

    /// Would `item` open something if the hero put it down here: the bomb in
    /// the orchard, the cathedral map by the grave?
    pub fn opens_way(&self, item: &Item) -> bool {
        self.way_opened_by(item, self.player.square()).is_some()
    }

    /// The quest and the dungeon level that `item` is for, put down at `at`
    /// or by a hero who stands there.
    fn way_opened_by(&self, item: &Item, at: GridPos) -> Option<(QuestId, u8)> {
        let hero = self.player.square();
        let here = |place| self.area == Area::Town && (near(at, place) || near(hero, place));
        match item.data().id.as_str() {
            "rune_bomb" if here(ORCHARD) => Some((QuestId::FarmersOrchard, NEST_DEPTH)),
            "cathedral_map" if here(GRAVE) => Some((QuestId::GraveMatters, CRYPT_DEPTH)),
            _ => None,
        }
    }

    /// The hero puts `item` down at `at`. True if that opened the way to the
    /// Nest or the Crypt (the item is used up).
    pub(super) fn put_to_use(&mut self, item: &Item, at: GridPos) -> bool {
        let Some((quest, depth)) = self.way_opened_by(item, at) else {
            return false;
        };
        self.quests.finish(quest);
        self.quests.open_way(depth);
        self.show_ways();
        if depth == NEST_DEPTH {
            for square in [(80, 62), (80, 63), (81, 62), (81, 63)] {
                let blast = blast_at(Blast::Big, square, Owner::Trap);
                self.missiles.push(blast);
            }
            self.greeting = Some((self.ticks, Greeting::Sound(BANG)));
        } else {
            self.hear("crypt_door_open", Some(at));
        }
        self.see_anew();
        true
    }

    /// The hero has just picked up one of Hellfire's quest items.
    pub(super) fn hellfire_pickup(&mut self, id: &str) {
        match id {
            "cathedral_map" => {
                let state = self.quests.get_mut(QuestId::GraveMatters);
                if state.step == 0 && state.status != Status::NotInGame {
                    state.step = 1;
                    if state.status == Status::NotStarted {
                        state.status = Status::Active;
                    }
                    self.hero_line = Some(HeroLine::UhHuh);
                }
            }
            // The three pieces make one note.
            note if NOTES.contains(&note) && NOTES.iter().all(|n| self.carries(n, false)) => {
                for piece in NOTES {
                    self.take_carried(piece);
                }
                let mut dice = self.rng.split();
                let whole = Item::quest_item("reconstructed_note", &mut dice);
                let at = self.player.square();
                if let Err(whole) = self.player.stats.inventory.auto_place(whole) {
                    let _ = self.drop_item(whole, at);
                }
                self.hero_line = Some(HeroLine::WhatISought);
            }
            _ => {}
        }
    }

    /// The piece of the note that lies on this level of the Crypt.
    pub(super) fn note_here(&self) -> Option<&'static str> {
        let depth = self.depth();
        let piece = usize::from(depth.checked_sub(CRYPT_DEPTH)?);
        (self.area == Area::Dungeon(depth))
            .then(|| NOTES.get(piece).copied())
            .flatten()
    }

    /// The hero opens book `index` of the Crypt at `page`: a page of the
    /// journal is kept in the log; the three grimoires (6–8), read in this
    /// order, free a weakened Na-Krul.
    pub(super) fn crypt_book(&mut self, index: usize, page: u8) -> Option<WorldEvent> {
        let id = QuestId::NaKrul;
        self.objects[index].used = true;
        self.objects[index].frame = self.objects[index].data().frame + 1;
        let reading = Some(WorldEvent::Read(Reading::Crypt(page)));
        if page <= 5 {
            if self.quests.in_game(id) && self.quests.status(id) != Status::Done {
                self.quests.start(id);
                self.quests.get_mut(id).in_log = true;
            }
            return reading;
        }
        let state = self.quests.get_mut(id);
        if matches!(state.status, Status::Done | Status::NotInGame) {
            return reading;
        }
        state.step = match (page, state.step) {
            (6, _) => na_krul::FIRST_READ,
            (7, na_krul::FIRST_READ) => na_krul::SECOND_READ,
            (8, na_krul::SECOND_READ) => na_krul::WEAKENED,
            _ => 0,
        };
        if state.step == na_krul::WEAKENED {
            self.free_na_krul(true);
        }
        reading
    }

    /// The wall in front of Na-Krul goes: the lever lets him out with all
    /// his strength, his grimoires (`by_books`) with half of it.
    pub(super) fn free_na_krul(&mut self, by_books: bool) {
        let Some((x, y)) = na_kruls_wall(&self.map.level) else {
            return;
        };
        for (at, pillar) in [
            ((x, y), 297),
            ((x, y - 1), 300),
            ((x, y - 2), 299),
            ((x, y + 1), 298),
        ] {
            self.map.level.set_pillar(at, pillar);
        }
        self.hear("crypt_door_open", Some((x, y)));
        let state = self.quests.get_mut(QuestId::NaKrul);
        state.status = Status::Done;
        if by_books {
            for m in self.monsters.values_mut() {
                if m.data().id == NA_KRUL {
                    m.weaken();
                }
            }
        }
        self.see_anew();
    }

    /// What Hellfire's bosses leave. True if that was everything.
    pub(super) fn boss_loot(&mut self, dead: &Monster) -> bool {
        let at = dead.square;
        match dead.unique_data().map(|u| u.id.as_str()) {
            Some("the_defiler") => {
                self.quest_gift("cathedral_map", at);
                true
            }
            Some("hork_demon") => {
                let kind = ItemKind::Amulet;
                self.give_object_item(ItemPick::Kind { kind, good: true }, at);
                true
            }
            Some("na_krul") => {
                for base in ["great_sword", "war_staff", "long_war_bow"] {
                    let making = Making {
                        level: 2 * i32::from(self.depth()),
                        unique_chance: 1,
                        good_only: true,
                    };
                    let mut dice = self.rng.split();
                    let found = &mut self.player.stats.found_uniques;
                    let item = Item::make(item_data::base(base), making, found, &mut dice);
                    let _ = self.drop_item(item, at);
                }
                let mut dice = self.rng.split();
                let book = Item::spell_book("apocalypse", &mut dice);
                let _ = self.drop_item(book, at);
                true
            }
            _ => false,
        }
    }

    /// What monster `m` has to say when it has just woken up, if it is one
    /// of the bosses.
    pub(super) fn boss_cry(&self, m: &Monster) -> Option<&'static str> {
        Some(match m.data().id.as_str() {
            THE_BUTCHER => "butcher",
            "hell_bug" => "defiler",
            NA_KRUL if self.quests.get(QuestId::NaKrul).step == na_krul::WEAKENED => {
                "na_krul_weakened"
            }
            NA_KRUL => "na_krul",
            _ => return None,
        })
    }
}

/// Na-Krul's monster type.
pub(crate) const NA_KRUL: &str = "na_krul";

/// The place of a boss of Hellfire's who has one of his own.
pub(super) fn boss_square(unique: usize, level: &crate::level::Level) -> Option<GridPos> {
    let (x, y) = na_kruls_wall(level)?;
    (uniques()[unique].id == NA_KRUL).then_some((x - 2, y))
}
