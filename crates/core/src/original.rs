//! Converts heroes between the original's save format and ours (see
//! `docs/mechanics/original-saves.md`).
//!
//! The original saves only an item's seed and source and rolls the item
//! again. [`crate::item`] and [`crate::shop`] use the original's random
//! numbers in the same order, so they make the same items.

use d1_formats::{OriginalGame, OriginalHero, OriginalItem, OriginalThing};

use crate::character::{Character, Class, MAX_LEVEL, MAX_SPELL_LEVEL, POINT, Stat};
use crate::difficulty::Difficulty;
use crate::inventory::{BELT_SIZE, BodySlot};
use crate::item::{INDESTRUCTIBLE, Item, MAX_GOLD, Quality};
use crate::item_data::{item_tables, spells};
use crate::monster_data::monster_kinds;
use crate::origin::{Origin, made};
use crate::quest::{QuestId, QuestState, Quests, Status};

/// Diablo leaves this number of Hellfire's table, the Sorcerer's other first
/// staff, to its own, which Hellfire has at the end.
const FIRST_STAFF: usize = 5;

/// Our tables follow Hellfire's order, which has extra rows. From each given
/// Diablo row number on, our number is this much higher.
const SHIFTS: [(u16, usize); 3] = [(156, 5), (88, 1), (83, 4)];

/// Our base item for number `number` of the original's table.
fn base_of(number: u16, hellfire: bool) -> Option<usize> {
    let bases = &item_tables().bases;
    let mut base = usize::from(number);
    if !hellfire {
        if base == FIRST_STAFF {
            return Some(bases.len() - 1);
        }
        let shifts = SHIFTS.iter().filter(|(from, _)| number >= *from);
        base += shifts.map(|(_, by)| by).sum::<usize>();
    }
    let found = bases.get(base)?;
    (hellfire || !found.hellfire).then_some(base)
}

/// The number of our base item `base` in the original's table.
fn number_of(base: usize, hellfire: bool) -> Option<u16> {
    let mut numbers = 0..item_tables().bases.len() as u16;
    numbers.find(|&n| base_of(n, hellfire) == Some(base))
}

/// An item we gave to the original, as it is there and as it is here.
type Known = (OriginalItem, Item);

/// Makes an item of the original again. `None` if there is no such thing in
/// our game. If we gave it there ourselves (it is in `known`), it is still
/// what it was here: the original has nothing like our own unique items.
fn remake(item: &OriginalItem, hellfire: bool, known: &mut Vec<Known>) -> Option<Item> {
    let base = base_of(item.number, hellfire)?;
    if item.number == 0 {
        return Some(Item::gold(i32::from(item.gold).clamp(1, MAX_GOLD)));
    }
    let origin = Origin {
        seed: item.seed,
        made: item.made,
        hellfire,
    };
    // Others forget that it is unique if they don't make a unique item of it.
    let mark = |item: &OriginalItem| (item.seed, item.made & !made::UNIQUE, item.number);
    let same = |(there, _): &Known| mark(there) == mark(item);
    // Each is used once: two of a kind can still have different powers.
    let mut made = match known.iter().position(same) {
        Some(index) => known.remove(index).1,
        None => origin.make(base),
    };
    made.identified = item.identified || made.quality == Quality::Normal;
    made.max_durability = i32::from(item.durability.1);
    made.durability = i32::from(item.durability.0).min(made.max_durability);
    made.max_charges = i32::from(item.charges.1).min(made.max_charges);
    made.charges = i32::from(item.charges.0).min(made.max_charges);
    Some(made)
}

/// What `hero` is. `None` if there is no such class in our game.
pub fn class_of(hero: &OriginalHero) -> Option<Class> {
    match hero.class {
        0 => Some(Class::Warrior),
        1 => Some(Class::Rogue),
        2 => Some(Class::Sorcerer),
        3 => Some(Class::Monk),
        _ => None,
    }
}

/// The hero `from` as one of ours, and how many of their things couldn't come
/// along.
pub fn bring_over(from: &OriginalHero) -> (Character, usize) {
    bring_with(from, Vec::new())
}

fn bring_with(from: &OriginalHero, mut known: Vec<Known>) -> (Character, usize) {
    let class = class_of(from).unwrap_or(Class::Warrior);
    let mut hero = Character::new(class.data());
    hero.name.clone_from(&from.name);
    hero.hellfire = from.hellfire;
    hero.reflections = i32::from(from.reflections);
    hero.set_base_stats(from.stats.map(i32::from));
    hero.level = i32::from(from.level).clamp(1, MAX_LEVEL);
    hero.exp = from.experience;
    hero.stat_points = i32::from(from.stat_points);
    hero.max_life = from.life.1.max(POINT);
    hero.life = from.life.0.clamp(POINT, hero.max_life);
    hero.max_mana = from.mana.1.max(0);
    hero.mana = from.mana.0.clamp(0, hero.max_mana);
    hero.spell_levels = (0..spells().len())
        .map(|spell| {
            let level = from.spell_levels.get(spell).copied().unwrap_or(0);
            match from.learned >> spell & 1 {
                0 => 0,
                _ => i32::from(level).clamp(1, MAX_SPELL_LEVEL),
            }
        })
        .collect();

    let mut lost = 0;
    let mut homeless = Vec::new();
    // `place` gives back what has to go elsewhere.
    let mut keep = |item: &OriginalItem, place: &mut dyn FnMut(Item) -> Option<Item>| match remake(
        item,
        from.hellfire,
        &mut known,
    ) {
        Some(item) => homeless.extend(place(item)),
        None => lost += 1,
    };
    let things = &mut hero.inventory;
    for (slot, item) in BodySlot::ALL.into_iter().zip(&from.body) {
        if let Some(item) = item {
            keep(item, &mut |item| {
                things.wear(item, slot).unwrap_or_else(Some)
            });
        }
    }
    for thing in &from.inventory {
        keep(&thing.item, &mut |item| {
            things.put_in_grid(item, thing.cell).unwrap_or_else(Some)
        });
    }
    for (slot, item) in from.belt.iter().enumerate() {
        if let Some(item) = item {
            keep(item, &mut |item| {
                things.put_in_belt(item, slot).unwrap_or_else(Some)
            });
        }
    }
    for item in homeless {
        lost += usize::from(things.auto_place(item).is_err());
    }
    hero.update_gear();
    (hero, lost)
}

/// Gives all things of `hero` that are from before origins were kept one that
/// makes them again, or something much like them.
pub fn find_origins(hero: &mut Character) {
    let hellfire = hero.hellfire;
    let things = &mut hero.inventory;
    let find = |item: Option<&mut Item>| {
        if let Some(item) = item
            && item.origin.is_none()
        {
            item.origin = Origin::closest(item, hellfire);
        }
    };
    for slot in BodySlot::ALL {
        find(things.body_mut(slot));
    }
    for index in 0..things.grid().len() {
        find(things.grid_mut(index));
    }
    for slot in 0..BELT_SIZE {
        find(things.belt_mut(slot));
    }
}

/// `item` as the original keeps it. Plain things get the seed `spare`. `None`
/// if the original has no such thing.
fn write_down(item: &Item, spare: u32, hellfire: bool) -> Option<OriginalItem> {
    // 255 means that it never wears out.
    let durability = |points: i32| match points {
        INDESTRUCTIBLE => u8::MAX,
        points => points.clamp(0, INDESTRUCTIBLE - 1) as u8,
    };
    let charges = |count: i32| count.clamp(0, 255) as u8;
    let origin = item.origin.unwrap_or(Origin {
        seed: spare,
        made: 0,
        hellfire,
    });
    Some(OriginalItem {
        seed: origin.seed,
        made: origin.made,
        number: number_of(item.base, hellfire)?,
        identified: item.identified,
        durability: (durability(item.durability), durability(item.max_durability)),
        charges: (charges(item.charges), charges(item.max_charges)),
        gold: if item.is_gold() { item.value as u16 } else { 0 },
    })
}

/// `hero` (with `held` in the hand) as an original hero, and how many items
/// couldn't be converted. Quest progress is not converted.
pub fn hand_over(hero: &Character, held: Option<&Item>) -> (OriginalHero, usize) {
    let (original, lost, _) = hand_all_over(hero, held);
    (original, lost)
}

/// The same, with every item as it is there and here.
fn hand_all_over(hero: &Character, held: Option<&Item>) -> (OriginalHero, usize, Vec<Known>) {
    let mut hero = hero.clone();
    let mut lost = 0;
    if let Some(held) = held {
        lost += usize::from(hero.inventory.auto_place(held.clone()).is_err());
    }
    find_origins(&mut hero);
    let hellfire = hero.hellfire;
    let mut spare = 0u32;
    let mut known = Vec::new();
    let mut write = |item: &Item| {
        // No two piles of gold may have the same seed.
        spare += 1;
        let written = write_down(item, spare.wrapping_mul(0x9E37_79B9), hellfire);
        lost += usize::from(written.is_none());
        known.extend(written.map(|there| (there, item.clone())));
        written
    };
    let things = &hero.inventory;
    let body = BodySlot::ALL.map(|slot| things.body(slot).and_then(&mut write));
    let grid = things.grid().iter();
    let inventory = grid.filter_map(|lying| {
        Some(OriginalThing {
            cell: lying.cell,
            size: lying.item.size(),
            item: write(&lying.item)?,
        })
    });
    let inventory = inventory.collect();
    let belt = (0..BELT_SIZE).map(|slot| things.belt(slot).and_then(&mut write));
    let belt = belt.collect();

    let (life, mana) = (hero.gear.life, hero.gear.mana);
    let levels = hero.spell_levels.iter().enumerate();
    let learned = levels.filter(|(_, level)| **level > 0);
    let name = match hero.name.as_str() {
        "" => hero.class.name,
        name => name,
    };
    let original = OriginalHero {
        name: name.to_string(),
        hellfire,
        class: match hero.class.class {
            Class::Warrior => 0,
            Class::Rogue => 1,
            Class::Sorcerer => 2,
            Class::Monk => 3,
        },
        stats: Stat::ALL.map(|stat| hero.base_stat(stat).clamp(0, 255) as u8),
        level: hero.level as u8,
        stat_points: hero.stat_points.clamp(0, 255) as u8,
        experience: hero.exp,
        life: ((hero.life - life).max(POINT), hero.max_life - life),
        mana: (hero.mana - mana, hero.max_mana - mana),
        spell_levels: hero.spell_levels.iter().map(|&l| l as u8).collect(),
        reflections: hero.reflections.clamp(0, i32::from(u16::MAX)) as u16,
        learned: learned.fold(0, |all, (spell, _)| all | 1 << spell),
        body: body.to_vec(),
        inventory,
        belt,
        game: None,
        fingerprint: 0,
    };
    (original, lost, known)
}

/// `hero`, who had `held` in the hand, has played on in the original and is now
/// `there`. What only we know of them and their things stays.
pub fn come_back(
    hero: &Character,
    held: Option<&Item>,
    there: &OriginalHero,
) -> (Character, usize) {
    let (_, _, known) = hand_all_over(hero, held);
    let (mut back, lost) = bring_with(there, known);
    back.name.clone_from(&hero.name);
    back.found_uniques = hero.found_uniques;
    back.deepest_level = hero.deepest_level;
    back.kills = hero.kills.clone();
    back.hardcore = hero.hardcore;
    back.beaten = hero.beaten;
    back.bounty = hero.bounty.clone();
    back.bounties_done = hero.bounties_done;
    back.record = hero.record.clone();
    back.rested_ticks = hero.rested_ticks;
    back.rest_again_at = hero.rest_again_at;
    back.boxes_this_visit = hero.boxes_this_visit;
    (back, lost)
}

/// How hard the original's saved game is.
pub fn difficulty_of(game: &OriginalGame) -> Difficulty {
    // The original has only Normal, Nightmare and Hell.
    let difficulty = Difficulty::ALL[..3].get(usize::from(game.difficulty));
    difficulty.copied().unwrap_or_default()
}

/// Quests that can go on in a new dungeon. The others need things the hero
/// may have left lying in the old one, so they begin again.
const GO_ON: [QuestId; 6] = [
    QuestId::Butcher,
    QuestId::KingLeoric,
    QuestId::PoisonedWater,
    QuestId::MagicRock,
    QuestId::AnvilOfFury,
    QuestId::ChamberOfBone,
];

/// Goes on with the story of `game` where it can: `quests` and `hero` are
/// those of a new game. The levels can't come along, because we make others.
pub fn go_on_with(game: &OriginalGame, quests: &mut Quests, hero: &mut Character) {
    quests.difficulty = difficulty_of(game);
    for (id, from) in QuestId::ALL.into_iter().zip(&game.quests) {
        let as_it_was = |status| QuestState {
            status,
            in_log: from.in_log,
            step: from.step,
            told: from.told,
        };
        *quests.get_mut(id) = match from.status {
            0 => as_it_was(Status::NotInGame),
            2 if GO_ON.contains(&id) => as_it_was(Status::Active),
            // With Diablo the game is over: he is always still there.
            3 if id != QuestId::Diablo => as_it_was(Status::Done),
            _ => QuestState::default(),
        };
    }
    for (depth, _) in (0..).zip(&game.visited).filter(|(_, been)| **been) {
        quests.leave(depth);
        hero.deepest_level = hero.deepest_level.max(depth);
    }
    for (kind, &dead) in monster_kinds().iter().zip(&game.kills) {
        hero.kills.set(&kind.id, dead);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::Making;
    use crate::item_data::base;
    use crate::rng::Rng;

    fn item(seed: u32, made: u16, number: u16, durability: u8) -> OriginalItem {
        OriginalItem {
            seed,
            made,
            number,
            identified: true,
            durability: (durability, durability),
            charges: (0, 0),
            gold: 0,
        }
    }

    #[test]
    fn the_story_goes_on() {
        use d1_formats::OriginalQuest;
        let mut quest = [OriginalQuest {
            status: 1,
            ..OriginalQuest::default()
        }; 16];
        let mut set = |id: QuestId, status, step, told| {
            quest[id as usize] = OriginalQuest {
                status,
                step,
                told,
                in_log: true,
            };
        };
        set(QuestId::Butcher, 3, 1, 0);
        set(QuestId::KingLeoric, 2, 1, 1);
        set(QuestId::BlackMushroom, 2, 6, 1);
        set(QuestId::PoisonedWater, 0, 0, 0);
        set(QuestId::Diablo, 3, 0, 0);
        let mut kills = vec![0; 112];
        (kills[0], kills[110]) = (30, 5);
        let game = OriginalGame {
            difficulty: 1,
            visited: (0..17).map(|depth| depth < 4).collect(),
            quests: quest.to_vec(),
            kills,
        };
        let (mut quests, mut hero) = (Quests::new(1), Character::new(Class::Rogue.data()));
        go_on_with(&game, &mut quests, &mut hero);
        assert_eq!(quests.difficulty, Difficulty::Nightmare);
        assert_eq!(quests.status(QuestId::Butcher), Status::Done);
        let king = quests.get(QuestId::KingLeoric);
        assert_eq!((king.status, king.step, king.told), (Status::Active, 1, 1));
        // The brain may lie in a dungeon that is no more.
        let mushroom = *quests.get(QuestId::BlackMushroom);
        assert_eq!(mushroom, QuestState::default());
        assert_eq!(quests.status(QuestId::PoisonedWater), Status::NotInGame);
        assert_eq!(quests.status(QuestId::Diablo), Status::NotStarted);
        assert!(quests.visited(3) && !quests.visited(4));
        assert_eq!((hero.deepest_level, hero.kills.of("zombie")), (3, 30));
        assert_eq!(hero.kills.of("skeleton"), 0);
    }

    #[test]
    fn the_tables_belong_together() {
        let name = |number| base_of(number, false).map(|i| item_tables().bases[i].id.as_str());
        for (number, id) in [
            (0, "gold"),
            (5, "sorcerer_short_staff"),
            (21, "blood_stone"),
            (23, "heart"),
            (33, "staff_of_lazarus"),
            (48, "cap"),
            (109, "book_1"),
            (155, "amulet_2"),
        ] {
            assert_eq!(name(number), Some(id));
        }
        assert_eq!(name(22), None);
        assert_eq!(name(156), Some("sorcerer_short_staff"));
        assert_eq!(name(157), None);
        // Hellfire's numbers are ours.
        assert_eq!(base_of(161, true), Some(base("rune_of_fire")));
        assert_eq!(base_of(5, true), Some(base("short_staff_of_mana")));
        assert_eq!(base_of(167, true), None);
    }

    /// Things whose seeds and powers are known from the original.
    #[test]
    fn items_are_made_as_the_original_does() {
        let made = |item| remake(&item, false, &mut Vec::new()).unwrap();
        // Dropped by a monster.
        let ring = made(item(1_884_424_756, 6 | 256 | 64, 151, 0));
        assert_eq!(ring.magic_name, "Steel Ring of the jaguar");
        assert_eq!(ring.bonuses.life, 16);
        // From Griswold's better things.
        let helm = made(item(896_239_556, 20 | made::PREMIUM, 53, 60));
        assert_eq!(helm.magic_name, "Jade Great Helm of the wolf");
        assert_eq!(helm.bonuses.life, 33);
        // A unique from a unique monster's hoard.
        let coat = made(item(1_504_248_345, 26 | 256 | 64 | 512, 70, 255));
        assert_eq!(coat.magic_name, "Demonspike Coat");
        assert_eq!(coat.quality, Quality::Unique);
        // A quest's reward.
        let veil = made(item(6, 15 | 128 | 512, 14, 60));
        assert_eq!(
            (veil.magic_name.as_str(), veil.armor),
            ("Veil of Steel", 18)
        );
        assert_eq!(veil.bonuses.armor_percent, 60);
        // What was worn down stays so.
        let mut worn = item(1, 0, 3, 20);
        worn.durability.0 = 11;
        let club = made(worn);
        assert_eq!((club.durability, club.max_durability), (11, 20));
        assert_eq!(club.quality, Quality::Normal);
        assert!(remake(&item(1, 0, 22, 0), false, &mut Vec::new()).is_none());
    }

    #[test]
    fn a_hero_comes_with_all_they_have() {
        let gold = OriginalItem {
            gold: 777,
            ..item(1, 0, 0, 0)
        };
        let potion = item(1, 0, 24, 0);
        let mut body = vec![None; 7];
        body[4] = Some(item(1, 0, 4, 30)); // a bow, held with both hands
        body[1] = Some(item(1_884_424_756, 326, 151, 0)); // +16 life
        let mut belt = vec![None; 8];
        belt[2] = Some(potion);
        let mut spell_levels = vec![0; 36];
        spell_levels[0] = 4;
        spell_levels[1] = 2;
        let from = OriginalHero {
            game: None,
            hellfire: false,
            reflections: 0,
            name: "Moira".to_string(),
            class: 1,
            stats: [25, 18, 40, 20],
            level: 9,
            stat_points: 1,
            experience: 50_000,
            life: (50 * 64, 70 * 64),
            mana: (20 * 64, 30 * 64),
            spell_levels,
            learned: 1,
            body,
            // Two things where only one fits, and one we don't have.
            inventory: [
                ((2, 0), gold),
                ((3, 0), item(1, 0, 3, 20)),
                ((4, 2), potion),
                ((4, 2), potion),
                ((9, 0), item(1, 0, 40, 0)),
            ]
            .map(|(cell, item)| OriginalThing {
                cell,
                size: (1, 1),
                item,
            })
            .to_vec(),
            belt,
            fingerprint: 0,
        };
        let (hero, lost) = bring_over(&from);
        assert_eq!(lost, 1);
        assert_eq!(hero.class.class, Class::Rogue);
        assert_eq!((hero.level, hero.exp, hero.stat_points), (9, 50_000, 1));
        assert_eq!(hero.max_life, (70 + 16) * 64);
        assert_eq!((hero.spell_levels[0], hero.spell_levels[1]), (4, 0));
        let things = &hero.inventory;
        assert_eq!(things.gold(), 777);
        assert!(things.body(BodySlot::LeftHand).is_some());
        assert!(things.belt(2).is_some() && things.belt(0).is_none());
        assert_eq!(things.grid().len(), 4, "nothing got lost");
    }

    #[test]
    fn heroes_of_ours_go_there_and_come_back() {
        let rng = &mut Rng::new(21);
        for class in Class::ALL {
            let hellfire = class == Class::Monk;
            let rng = &mut rng.others(class as u64).of_hellfire(hellfire);
            let mut hero = Character::starting_in(class, hellfire);
            hero.name = "Wanderer".to_string();
            (hero.level, hero.exp, hero.stat_points) = (14, 300_000, 3);
            hero.spell_levels[4] = 2;
            // Only we know these.
            hero.hardcore = true;
            hero.beaten = Some(Difficulty::Nightmare);
            (hero.bounties_done, hero.boxes_this_visit) = (4, 1);
            (hero.rested_ticks, hero.rest_again_at) = (500, 9000);
            hero.record.played_ticks = 7000;
            let making = Making {
                level: 20,
                unique_chance: 15,
                good_only: true,
            };
            for (id, slot) in [
                ("ring", BodySlot::LeftRing),
                ("amulet", BodySlot::Neck),
                ("cap", BodySlot::Head),
                ("rags", BodySlot::Chest),
            ] {
                let mut item = Item::make(base(id), making, &mut 0, rng);
                item.identified = id != "amulet";
                item.needs = Default::default();
                let _ = hero.inventory.wear(item, slot);
            }
            let mut book = Item::spell_book("fireball", rng);
            book.identified = true;
            assert!(hero.inventory.auto_place(book).is_ok());
            hero.update_gear();
            hero.take_damage(20 * POINT);

            let held = Item::known(base("potion_of_healing"), rng);
            let (there, lost) = hand_over(&hero, Some(&held));
            assert_eq!(lost, 0);
            // Through the file and back.
            let there = d1_formats::OriginalSave::read(&there.to_save(false, None))
                .unwrap()
                .hero;
            assert!(there.game.is_none());
            let (back, lost) = come_back(&hero, Some(&held), &there);
            assert_eq!(lost, 0);
            let mut expected = hero.clone();
            assert!(expected.inventory.auto_place(held).is_ok());
            assert!(back == expected, "{class:?}");
        }
    }

    #[test]
    fn our_own_unique_items_stay_what_they_are() {
        let rng = &mut Rng::new(5);
        let uniques = item_tables().uniques.iter().enumerate();
        for (unique, data) in uniques.filter(|(_, u)| u.ember) {
            let mut hero = Character::new(Class::Warrior.data());
            let mut item = Item::unique_item(unique, rng);
            item.identified = true;
            assert!(hero.inventory.auto_place(item.clone()).is_ok());
            let (mut there, _) = hand_over(&hero, None);
            // It was worn down there.
            there.inventory[0].item.durability.0 = 0;
            there.inventory[0].item.made &= !made::UNIQUE;
            item.durability = 0;
            let (back, lost) = come_back(&hero, None, &there);
            assert_eq!((lost, back.inventory.grid().len()), (0, 1));
            let came = &back.inventory.grid()[0].item;
            assert_eq!(came.magic_name, data.name);
            assert_eq!((came.unique, came.bonuses), (item.unique, item.bonuses));
            assert_eq!((came.durability, came.armor), (0, item.armor));
        }
    }

    #[test]
    fn two_of_a_kind_keep_their_own_powers() {
        let rng = &mut Rng::new(5);
        let uniques = &item_tables().uniques;
        let ring = uniques.iter().position(|u| u.name == "Ring of Engagement");
        let mut hero = Character::new(Class::Warrior.data());
        for _ in 0..4 {
            let ring = Item::unique_item(ring.unwrap(), rng);
            assert!(hero.inventory.auto_place(ring).is_ok());
        }
        let (back, _) = come_back(&hero, None, &hand_over(&hero, None).0);
        let powers = |hero: &Character| -> Vec<_> {
            let rings = hero.inventory.all_items();
            rings.map(|ring| ring.bonuses).collect()
        };
        assert_ne!(
            powers(&hero)[0],
            powers(&hero)[1],
            "the test needs two kinds"
        );
        assert_eq!(powers(&back), powers(&hero));
    }

    #[test]
    fn every_thing_has_a_number_there() {
        for (base, data) in item_tables().bases.iter().enumerate() {
            let number = number_of(base, false);
            assert_eq!(number.is_none(), data.hellfire, "{}", data.id);
            if let Some(number) = number {
                assert_eq!(base_of(number, false), Some(base));
            }
            assert_eq!(number_of(base, true), Some(base as u16));
        }
        let first = number_of(base("sorcerer_short_staff"), false);
        assert_eq!(first, Some(FIRST_STAFF as u16));
    }
}
