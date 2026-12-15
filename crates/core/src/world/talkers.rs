//! Quest monsters that talk to the hero before they fight (see "Talking
//! quest monsters" in `docs/mechanics/quests.md`).
//!
//! Such a monster has a [`Chat`]: the line it says next. It doesn't move
//! and can't be hit in melee; clicking it walks up and talks
//! ([`World::hear_out`]). When it speaks again or starts to fight depends
//! on whether the hero sees it and whether its voice is still playing
//! ([`World::tick_talkers`]).

use super::{Area, World};
use crate::direction::Direction;
use crate::item::Item;
use crate::item_data::{ItemKind, item_tables};
use crate::level::GridPos;
use crate::monster::{ALERT_TICKS, Chat, Monster, MonsterId};
use crate::object::{ItemPick, object_item};
use crate::quest::{QuestId, Status, betrayer, gharbad, sign, veil, warlord, zhar};

/// The square where the hero's arrival makes Lazarus speak, on his level.
const LAZARUS_STAGE: GridPos = (35, 46);

/// The talking quest monsters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Talker {
    Gharbad,
    Zhar,
    Snotspill,
    Lazarus,
    /// Red Vex and Black Jade, who wait for Lazarus.
    LazarusHelper,
    Lachdanan,
    Warlord,
}

impl Talker {
    fn of(m: &Monster) -> Option<Talker> {
        Some(match m.unique_data()?.id.as_str() {
            "gharbad_the_weak" => Talker::Gharbad,
            "zhar_the_mad" => Talker::Zhar,
            "snotspill" => Talker::Snotspill,
            "arch_bishop_lazarus" => Talker::Lazarus,
            "red_vex" | "black_jade" => Talker::LazarusHelper,
            "lachdanan" => Talker::Lachdanan,
            "warlord_of_blood" => Talker::Warlord,
            _ => return None,
        })
    }
}

/// `square` moved by `(dx, dy)`.
fn offset((x, y): GridPos, (dx, dy): (i32, i32)) -> GridPos {
    (x + dx, y + dy)
}

impl World {
    /// The game finished speaking a quest monster's words (or the player
    /// closed them): monsters waiting for that may now act. The wounded
    /// townsman's words are his last.
    pub fn speech_over(&mut self) {
        self.speaking = None;
        self.last_words_over();
    }

    /// The hero, next to quest monster `id`, talks to it: first whatever
    /// the hero brings or the talk sets off, then its line.
    pub(super) fn hear_out(&mut self, id: MonsterId) {
        let Some(&m) = self.monsters.get(id) else {
            return;
        };
        let (Some(mut chat), Some(who)) = (m.talk, Talker::of(&m)) else {
            return;
        };
        match who {
            Talker::Snotspill
                if self.quests.in_game(QuestId::OgdensSign)
                    && self.quests.get(QuestId::OgdensSign).step == sign::SNOTSPILL_ASKED
                    && self.take_carried("tavern_sign") =>
            {
                self.quests.finish(QuestId::OgdensSign);
                chat.line = "banner12";
                chat.talking = false;
            }
            Talker::Lachdanan
                if self.quests.in_game(QuestId::Lachdanan)
                    && !chat.done
                    && self.take_carried("golden_elixir") =>
            {
                chat.line = "veil11";
                chat.talking = false;
                chat.done = true;
                self.give_unique(
                    "Veil of Steel",
                    offset(m.square, Direction::South.grid_step()),
                );
                self.quests.get_mut(QuestId::Lachdanan).told = veil::VEIL_GIVEN;
            }
            Talker::Zhar if chat.line == "zhar1" && !chat.done => {
                self.quests.start(QuestId::Zhar);
                self.quests.get_mut(QuestId::Zhar).step = zhar::BOOK_GIVEN;
                self.give_object_item(ItemPick::Book, offset(m.square, (1, 1)));
                chat.done = true;
            }
            Talker::Gharbad if chat.line == "garbud1" => self.quests.start(QuestId::Gharbad),
            Talker::Gharbad if chat.line == "garbud2" && !chat.done => {
                // What he made: dropped like a unique monster's loot.
                let mut maker = m;
                maker.square = offset(m.square, (1, 1));
                self.monster_drops(&maker);
                chat.done = true;
                self.quests.get_mut(QuestId::Gharbad).step = gharbad::FIRST_GIVEN;
            }
            _ => {}
        }
        self.say(id, who, chat);
    }

    /// Quest monster `id` says its line (unless it's still being spoken),
    /// with what its first words set off.
    fn say(&mut self, id: MonsterId, who: Talker, mut chat: Chat) {
        chat.talking = true;
        if self.speaking != Some(chat.line) {
            self.speaking = Some(chat.line);
            self.say_to_everyone(chat.line);
            match who {
                Talker::Snotspill if chat.line == "banner10" && !chat.done => {
                    // He lets the hero into the first part of his lair.
                    if let Some(((x, y), (w, h))) = self.set_piece() {
                        self.open_map(((x, y), (x + w / 2 + 2, y + h / 2 - 2)));
                    }
                    let state = self.quests.get_mut(QuestId::OgdensSign);
                    state.step = sign::SNOTSPILL_ASKED;
                    if state.status == Status::NotStarted {
                        state.status = Status::Active;
                    }
                    chat.done = true;
                }
                Talker::Lachdanan if chat.line == "veil9" => self.quests.start(QuestId::Lachdanan),
                Talker::Warlord => {
                    self.quests.get_mut(QuestId::WarlordOfBlood).step = warlord::TALKING;
                }
                _ => {}
            }
        }
        if let Some(m) = self.monsters.get_mut(id) {
            m.talk = Some(chat);
        }
    }

    /// Once a tick: the talking quest monsters move their talk on (see the
    /// module notes).
    pub(super) fn tick_talkers(&mut self) {
        let talkers: Vec<MonsterId> = self
            .monsters
            .iter()
            .filter(|(_, m)| m.talk.is_some() && m.is_alive())
            .map(|(id, _)| id)
            .collect();
        for id in talkers {
            let Some(&m) = self.monsters.get(id) else {
                continue;
            };
            let (Some(mut chat), Some(who)) = (m.talk, Talker::of(&m)) else {
                continue;
            };
            if m.mode != crate::monster::Mode::Stand {
                continue;
            }
            let visible = self.anyone_sees(m.square);
            // Its words have been spoken (or the player closed them).
            let said = chat.talking && self.speaking != Some(chat.line);
            let went_away = chat.talking && !visible;
            let mut fight = false;
            match who {
                Talker::Gharbad => {
                    let next = match chat.line {
                        "garbud1" => Some(("garbud2", gharbad::FIRST_READY)),
                        "garbud2" => Some(("garbud3", gharbad::SECOND_NEARLY_DONE)),
                        "garbud3" => Some(("garbud4", gharbad::SECOND_READY)),
                        _ => None,
                    };
                    if let Some((line, step)) = next.filter(|_| went_away) {
                        chat.line = line;
                        chat.talking = false;
                        self.quests.get_mut(QuestId::Gharbad).step = step;
                    } else if visible && chat.line == "garbud4" && said {
                        fight = true;
                        self.quests.get_mut(QuestId::Gharbad).step = gharbad::ATTACKING;
                    }
                }
                Talker::Snotspill => {
                    let step = self.quests.get(QuestId::OgdensSign).step;
                    if chat.line == "banner10" && went_away {
                        chat.line = "banner11";
                        chat.talking = false;
                    } else if chat.line == "banner11" && step == sign::HANDED_OVER {
                        // Ogden got his sign after all.
                        fight = true;
                    } else if visible && chat.line == "banner12" && said {
                        if let Some(((x, y), (w, h))) = self.set_piece() {
                            self.open_map(((x, y), (x + w + 1, y + h + 1)));
                        }
                        self.quests.get_mut(QuestId::OgdensSign).step = sign::HANDED_OVER;
                        fight = true;
                    }
                }
                Talker::Zhar => {
                    if chat.line == "zhar1" && went_away {
                        chat.line = "zhar2";
                        chat.talking = false;
                        self.quests.get_mut(QuestId::Zhar).step = zhar::ANGRY;
                    } else if visible && chat.line == "zhar2" && said {
                        fight = true;
                        self.quests.get_mut(QuestId::Zhar).step = zhar::ATTACKING;
                    }
                }
                Talker::Lazarus if visible => {
                    if !chat.talking && self.hero_on(LAZARUS_STAGE) {
                        self.quests.get_mut(QuestId::Lazarus).step = betrayer::TALKING;
                        self.say(id, who, chat);
                        continue;
                    }
                    if said {
                        // The way to him opens.
                        self.open_map(((1, 18), (20, 24)));
                        self.quests.get_mut(QuestId::Lazarus).step = betrayer::ATTACKING;
                        fight = true;
                    }
                }
                Talker::LazarusHelper if visible => {
                    if self.quests.get(QuestId::Lazarus).step <= betrayer::TALKING {
                        chat.talking = false;
                    } else {
                        fight = true;
                    }
                }
                Talker::Lachdanan => {
                    if chat.line == "veil9" && went_away {
                        chat.line = "veil10";
                        chat.talking = false;
                        self.quests.get_mut(QuestId::Lachdanan).told = veil::CAME_BACK;
                    } else if visible && chat.line == "veil11" && said {
                        // At peace at last: he dies.
                        self.quests.finish(QuestId::Lachdanan);
                        if let Some(m) = self.monsters.get_mut(id) {
                            m.talk = None;
                        }
                        if self.kill_monster(id, true) {
                            self.level_up = true;
                        }
                        continue;
                    }
                }
                Talker::Warlord if visible => {
                    if !chat.talking {
                        // He speaks as soon as the hero sees him.
                        self.say(id, who, chat);
                        continue;
                    }
                    if said {
                        fight = true;
                        self.quests.get_mut(QuestId::WarlordOfBlood).step = warlord::ATTACKING;
                    }
                }
                Talker::Lazarus | Talker::LazarusHelper | Talker::Warlord => {}
            }
            if let Some(m) = self.monsters.get_mut(id) {
                if fight {
                    m.talk = None;
                    m.alert = ALERT_TICKS;
                } else {
                    m.talk = Some(chat);
                }
            }
        }
    }

    /// Instead of its usual drop, a dead quest monster may leave a quest
    /// reward. True if it did: Gharbad leaves a good mace.
    pub(super) fn quest_loot(&mut self, dead: &Monster) -> bool {
        if Talker::of(dead) != Some(Talker::Gharbad) || !self.quests.in_game(QuestId::Gharbad) {
            return false;
        }
        let kind = ItemKind::Mace;
        self.give_object_item(
            ItemPick::Kind { kind, good: true },
            offset(dead.square, (1, 1)),
        );
        true
    }

    /// Opens Snotspill's hideout as far as his quest has come. The map has
    /// it closed. When the hero arrives, the corner where he waits opens so
    /// the hero can talk to him; the rest, with the stairs down, opens once
    /// the sign went to him or to Ogden.
    pub(super) fn open_hideout(&mut self) {
        let quest = QuestId::OgdensSign;
        if self.area != Area::Dungeon(quest.data().level) || !self.quests.in_game(quest) {
            return;
        }
        let Some(((x, y), (w, h))) = self.set_piece() else {
            return;
        };
        let corner = if self.quests.get(quest).step == sign::HANDED_OVER {
            (x, y)
        } else {
            (x + w - 2, y + h - 2)
        };
        self.change_tiles((corner, (x + w + 1, y + h + 1)));
    }

    /// The quest set piece's top-left tile and its size in tiles, if this
    /// level has one.
    fn set_piece(&self) -> Option<((i32, i32), (i32, i32))> {
        let dungeon = self.dungeon.as_ref()?;
        Some((dungeon.set_piece?.1, dungeon.set_piece_size))
    }

    /// Drops an item made like an object's (`pick`, at this level) near
    /// `at`.
    pub(super) fn give_object_item(&mut self, pick: ItemPick, at: GridPos) {
        let mut dice = self.rng.split();
        let depth = self.depth();
        let found = &mut self.player.stats.found_uniques;
        let item = object_item(pick, (depth, self.quests.difficulty), found, &mut dice);
        let _ = self.drop_item(item, at);
    }

    /// Drops the unique item called `name` near `at`.
    fn give_unique(&mut self, name: &str, at: GridPos) {
        let Some(unique) = item_tables().uniques.iter().position(|u| u.name == name) else {
            return;
        };
        let mut dice = self.rng.split();
        self.player.stats.found_uniques |= 1 << unique;
        let item = Item::unique_item(unique, &mut dice);
        let item = self.fitting_reward(item, i32::from(self.depth()));
        let _ = self.drop_item(item, at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::Level;
    use crate::quest::Quests;
    use crate::rng::Rng;
    use crate::unique_data::{unique_index, uniques};
    use crate::world::{Area, WorldEvent};
    use d1_formats::PillarFlags;

    const HERO: GridPos = (60, 60);
    const FAR_AWAY: GridPos = (60, 85);

    /// Open floor on dungeon level `depth`, every quest in the game, and
    /// quest monster `unique` two squares from the hero.
    fn meet(unique: &str, depth: u8) -> (World, MonsterId) {
        let level = Level::filled(13, vec![PillarFlags(0); 600]);
        let mut world = World::town(level, Vec::new(), HERO, 3);
        world.area = Area::Dungeon(depth);
        world.quests = Quests::every();
        let u = unique_index(unique).unwrap();
        let mut m = Monster::spawn(uniques()[u].kind_index(), (62, 60), &mut Rng::new(2));
        m.make_unique(u);
        let id = world.add(m);
        (world, id)
    }

    fn chat(world: &World, id: MonsterId) -> Option<Chat> {
        world.monsters.get(id).and_then(|m| m.talk)
    }

    /// What the monster says when the hero walks up to it.
    fn talk(world: &mut World, id: MonsterId) -> &'static str {
        world.attack(id);
        heard(world).expect("it speaks")
    }

    /// The next thing a monster says within a few seconds.
    fn heard(world: &mut World) -> Option<&'static str> {
        (0..100).find_map(|_| match world.tick() {
            Some(WorldEvent::MonsterSays(line)) => Some(line),
            _ => None,
        })
    }

    /// The hero goes out of the monster's sight and comes back.
    fn away_and_back(world: &mut World) {
        world.player.jump_to(FAR_AWAY);
        for _ in 0..5 {
            world.tick();
        }
        world.player.jump_to(HERO);
        for _ in 0..5 {
            world.tick();
        }
    }

    fn give(world: &mut World, id: &str) {
        let item = Item::quest_item(id, &mut Rng::new(1));
        world.player.stats.inventory.auto_place(item).unwrap();
    }

    fn floor_kinds(world: &World) -> Vec<ItemKind> {
        world.items.iter().map(|i| i.item.kind()).collect()
    }

    #[test]
    fn gharbad_talks_four_times_then_fights() {
        let (mut world, id) = meet("gharbad_the_weak", 4);
        assert_eq!(talk(&mut world, id), "garbud1");
        assert_eq!(world.quests.status(QuestId::Gharbad), Status::Active);
        assert!(world.quests.get(QuestId::Gharbad).in_log);
        // He can't be struck while he talks.
        let life = world.monsters.get(id).unwrap().life;
        assert!(!world.player_strikes((62, 60)));
        assert_eq!(world.monsters.get(id).unwrap().life, life);
        world.speech_over();
        away_and_back(&mut world);
        assert_eq!(
            world.quests.get(QuestId::Gharbad).step,
            gharbad::FIRST_READY
        );
        assert_eq!(talk(&mut world, id), "garbud2");
        assert_eq!(world.items.len(), 1, "he hands over what he made");
        world.speech_over();
        away_and_back(&mut world);
        assert_eq!(talk(&mut world, id), "garbud3");
        world.speech_over();
        away_and_back(&mut world);
        assert_eq!(talk(&mut world, id), "garbud4");
        world.tick();
        assert!(chat(&world, id).is_some(), "waits for his words to end");
        world.speech_over();
        world.tick();
        assert!(chat(&world, id).is_none());
        assert_eq!(world.quests.get(QuestId::Gharbad).step, gharbad::ATTACKING);
        // Dead, he leaves a mace (and his quest is done).
        world.kill_monster(id, true);
        assert_eq!(floor_kinds(&world).last(), Some(&ItemKind::Mace));
        assert_eq!(world.quests.status(QuestId::Gharbad), Status::Done);
    }

    #[test]
    fn snotspill_wants_the_sign_then_attacks() {
        let (mut world, id) = meet("snotspill", 4);
        assert_eq!(talk(&mut world, id), "banner10");
        let sign_quest = world.quests.get(QuestId::OgdensSign);
        assert_eq!(sign_quest.step, sign::SNOTSPILL_ASKED);
        assert_eq!(sign_quest.status, Status::Active);
        world.speech_over();
        away_and_back(&mut world);
        assert_eq!(talk(&mut world, id), "banner11", "no sign yet");
        world.speech_over();
        give(&mut world, "tavern_sign");
        assert_eq!(talk(&mut world, id), "banner12");
        assert_eq!(world.quests.status(QuestId::OgdensSign), Status::Done);
        assert!(!world.carries("tavern_sign", true));
        world.speech_over();
        world.tick();
        assert!(chat(&world, id).is_none(), "he attacks");
    }

    #[test]
    fn zhar_gives_a_book_then_turns_angry() {
        let (mut world, id) = meet("zhar_the_mad", 8);
        assert_eq!(talk(&mut world, id), "zhar1");
        assert_eq!(world.quests.status(QuestId::Zhar), Status::Active);
        assert_eq!(floor_kinds(&world), [ItemKind::Misc], "a book");
        world.speech_over();
        // Talking again while he is in sight changes nothing.
        assert_eq!(talk(&mut world, id), "zhar1");
        assert_eq!(world.items.len(), 1);
        world.speech_over();
        away_and_back(&mut world);
        assert_eq!(world.quests.get(QuestId::Zhar).step, zhar::ANGRY);
        assert_eq!(talk(&mut world, id), "zhar2");
        world.speech_over();
        world.tick();
        assert!(chat(&world, id).is_none(), "he attacks");
    }

    #[test]
    fn lachdanan_finds_peace_with_the_golden_elixir() {
        let (mut world, id) = meet("lachdanan", 14);
        assert_eq!(talk(&mut world, id), "veil9");
        assert_eq!(world.quests.status(QuestId::Lachdanan), Status::Active);
        world.speech_over();
        away_and_back(&mut world);
        assert_eq!(talk(&mut world, id), "veil10");
        world.speech_over();
        give(&mut world, "golden_elixir");
        assert_eq!(talk(&mut world, id), "veil11");
        let veil = world.items.iter().find(|i| i.item.name == "Veil of Steel");
        assert_eq!(veil.map(|i| i.square), Some((63, 61)), "south of him");
        world.speech_over();
        world.tick();
        assert_eq!(world.quests.status(QuestId::Lachdanan), Status::Done);
        assert!(!world.monsters.get(id).is_some_and(|m| m.is_alive()));
    }

    #[test]
    fn the_warlord_speaks_as_soon_as_he_is_seen() {
        let (mut world, id) = meet("warlord_of_blood", 13);
        assert_eq!(heard(&mut world), Some("warlrd9"));
        let quest = QuestId::WarlordOfBlood;
        assert_eq!(world.quests.get(quest).step, warlord::TALKING);
        world.tick();
        assert!(chat(&world, id).is_some());
        world.speech_over();
        world.tick();
        assert!(chat(&world, id).is_none(), "he attacks");
        assert_eq!(world.quests.get(quest).step, warlord::ATTACKING);
    }

    #[test]
    fn lazarus_speaks_when_the_hero_reaches_his_stage() {
        let (mut world, id) = meet("arch_bishop_lazarus", 15);
        for _ in 0..5 {
            assert_eq!(world.tick(), None);
        }
        world.player.jump_to(LAZARUS_STAGE);
        let m = world.monsters.get(id).copied().unwrap();
        world.map.move_monster(id, &m.squares(), &[(37, 46)]);
        world.monsters.get_mut(id).unwrap().square = (37, 46);
        assert_eq!(heard(&mut world), Some("vile13"));
        assert_eq!(world.quests.get(QuestId::Lazarus).step, betrayer::TALKING);
        world.speech_over();
        world.tick();
        assert!(chat(&world, id).is_none(), "he attacks");
        assert_eq!(world.quests.get(QuestId::Lazarus).step, betrayer::ATTACKING);
    }
}
