//! The hero in a saved game of the original (`single_0.sv`, …), as described
//! in `docs/mechanics/original-saves.md`.

use std::io::Cursor;

use d1_mpq::{Archive, write_archive};

use crate::{FormatError, Result};

/// What the original scrambles the heroes who play alone with.
const ALONE: &[u8; 8] = b"xrgyrkj1";
/// The same for those who play with others.
const WITH_OTHERS: &[u8; 8] = b"szqnlsk1";
/// The file in a saved game that is only ours.
const OURS: &str = "emberfall";
/// Bytes before the name (save time and position).
const BEFORE_NAME: usize = 16;
/// Mixed with the password to get the key.
const KEY_BASE: [u32; 16] = [
    2908958655, 4146550480, 658981742, 1113311088, 3927878744, 679301322, 1760465731, 3305370375,
    2269115995, 3928541685, 580724401, 2607446661, 2233092279, 2416822349, 4106933702, 3046442503,
];
/// Bytes encrypted at a time.
const BLOCK: usize = 64;
/// Bytes after the last block: a checksum, an error mark and the length of
/// what the last block holds.
const TRAILER: usize = 8;
/// Size of a decrypted hero, in bytes.
const HERO_SIZE: usize = 1266;

/// How many spells there is room for after the first 36.
const MORE_SPELLS: usize = 10;

/// What a saved game without Hellfire begins with.
const GAME_MARK: &[u8; 4] = b"RETL";
/// The first class that only Hellfire has.
const MONK: u8 = 3;
/// Where the "visited" flags of the dungeon levels are, one byte each.
const VISITED: usize = 679;
/// How many levels there are, the town included.
const LEVELS: usize = 17;
/// Where the difficulty is.
const DIFFICULTY: usize = 21831;
/// Where the quests begin, how many there are and how long each is.
const QUESTS: usize = 21859;
const QUEST_COUNT: usize = 16;
const QUEST_SIZE: usize = 44;
/// Where the kill counts begin (after four town portals), and how many
/// monster kinds there are.
const KILLS: usize = QUESTS + QUEST_COUNT * QUEST_SIZE + 4 * 24;
const KINDS: usize = 112;

/// Cells of the inventory, and how many are in a row.
const CELLS: usize = 40;
const ROW: usize = 10;
/// The longest name that fits, in bytes.
const LONGEST_NAME: usize = 31;
/// The item number that means "no item".
const NO_ITEM: u16 = 0xFFFF;

/// An item as the original keeps it: not what it is like, but what is needed
/// to make it again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OriginalItem {
    /// The dice's seed.
    pub seed: u32,
    /// Where it comes from: level, who sold or dropped it.
    pub made: u16,
    /// Its number in the original's table of items.
    pub number: u16,
    /// Its powers are known.
    pub identified: bool,
    /// Durability left and when full.
    pub durability: (u8, u8),
    /// Charges left and when full.
    pub charges: (u8, u8),
    /// How much gold it is, for gold.
    pub gold: u16,
}

/// Something that lies in the inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OriginalThing {
    /// Its top left cell (column, row).
    pub cell: (i32, i32),
    /// How many cells wide and high it is.
    pub size: (i32, i32),
    /// What it is.
    pub item: OriginalItem,
}

/// A hero of the original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalHero {
    /// The hero's name.
    pub name: String,
    /// They are from Hellfire, where items have other numbers and are rolled
    /// another way.
    pub hellfire: bool,
    /// 0 Warrior, 1 Rogue, 2 Sorcerer, 3 Monk.
    pub class: u8,
    /// Strength, magic, dexterity and vitality without items.
    pub stats: [u8; 4],
    /// Character level.
    pub level: u8,
    /// Stat points not given out yet.
    pub stat_points: u8,
    /// Experience.
    pub experience: u32,
    /// Life left and when full, without items, in 64ths.
    pub life: (i32, i32),
    /// The same for mana.
    pub mana: (i32, i32),
    /// The level of each spell; the first is spell number 1.
    pub spell_levels: Vec<u8>,
    /// The spells that are learned: bit 0 is spell number 1.
    pub learned: u64,
    /// How many more blows Hellfire's Reflect gives back.
    pub reflections: u16,
    /// What is worn: head, left and right ring, neck, left and right hand,
    /// chest.
    pub body: Vec<Option<OriginalItem>>,
    /// What is in the inventory.
    pub inventory: Vec<OriginalThing>,
    /// What is in the belt.
    pub belt: Vec<Option<OriginalItem>>,
    /// How far the story has got, if a game is saved and not only the hero.
    pub game: Option<OriginalGame>,
    /// A number that is another one whenever something about the hero is.
    pub fingerprint: u64,
}

/// How far the story has got in a saved game of the original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalGame {
    /// 0 Normal, 1 Nightmare, 2 Hell.
    pub difficulty: u8,
    /// The levels the hero has been to; the first is the town.
    pub visited: Vec<bool>,
    /// All quests, by number.
    pub quests: Vec<OriginalQuest>,
    /// How many of each kind of monster are dead.
    pub kills: Vec<u32>,
}

/// Where a quest of the original stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OriginalQuest {
    /// 0 not in this game, 1 not begun, 2 under way, 3 done.
    pub status: u8,
    /// How far it has got.
    pub step: u8,
    /// What the hero has been told about it.
    pub told: u8,
    /// It is in the quest log.
    pub in_log: bool,
}

impl OriginalGame {
    /// Reads the game progress from a decrypted saved game. `None` if it
    /// isn't one of the original's.
    fn parse(bytes: &[u8]) -> Option<OriginalGame> {
        if !bytes.starts_with(GAME_MARK) || bytes.len() < KILLS + 4 * KINDS {
            return None;
        }
        let (quests, _) = bytes[QUESTS..].as_chunks::<QUEST_SIZE>();
        let quests = quests.iter().take(QUEST_COUNT);
        // Every quest record starts with its number; otherwise it's not a save.
        if quests
            .clone()
            .enumerate()
            .any(|(i, quest)| usize::from(quest[1]) != i)
        {
            return None;
        }
        let quest = |quest: &[u8; QUEST_SIZE]| OriginalQuest {
            status: quest[2],
            step: quest[15],
            told: quest[16],
            in_log: quest[20] != 0,
        };
        let (kills, _) = bytes[KILLS..].as_chunks::<4>();
        Some(OriginalGame {
            difficulty: bytes[DIFFICULTY],
            visited: bytes[VISITED..][..LEVELS].iter().map(|&b| b != 0).collect(),
            quests: quests.map(quest).collect(),
            kills: kills[..KINDS]
                .iter()
                .map(|b| u32::from_be_bytes(*b))
                .collect(),
        })
    }
}

/// A file of the original: a hero and, if one is saved, their game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSave {
    #[allow(missing_docs)]
    pub hero: OriginalHero,
    /// It is a multiplayer save.
    pub with_others: bool,
    /// What our game has put in for itself.
    pub ours: Option<Ours>,
}

/// Our own part of a saved game, which the original doesn't look at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ours {
    /// The fingerprint of the hero when this was written.
    hero: u64,
    /// Whatever we need.
    pub text: String,
}

impl OriginalSave {
    /// Reads the saved game `file`.
    pub fn read(file: &[u8]) -> Result<OriginalSave> {
        let invalid = |e: d1_mpq::MpqError| FormatError::Invalid(e.to_string());
        let mut archive = Archive::from_reader(Cursor::new(file)).map_err(invalid)?;
        let scrambled = archive.read_file("hero").map_err(invalid)?;
        // Single and multiplayer saves look alike, so try both.
        let (hero, with_others) = match unscramble(&scrambled, ALONE) {
            Ok(hero) => (hero, false),
            Err(_) => (unscramble(&scrambled, WITH_OTHERS)?, true),
        };
        let mut hero = OriginalHero::parse(&hero)?;
        // A newly created hero's save has only the hero in it.
        if archive.contains("game") {
            let game = unscramble(&archive.read_file("game").map_err(invalid)?, ALONE)?;
            hero.game = OriginalGame::parse(&game);
            // Hellfire doesn't mark its heroes as Hellfire's.
            hero.hellfire = match game.first_chunk::<4>() {
                Some(b"HELF" | b"SHLF") => true,
                Some(GAME_MARK) => false,
                _ => hero.hellfire,
            };
            hero.fingerprint ^= match &hero.game {
                Some(game) => fingerprint(format!("{game:?}").as_bytes()),
                // We can't read it, but a game was saved there.
                None => 1,
            };
        }
        let ours = match archive.contains(OURS) {
            true => Ours::parse(&archive.read_file(OURS).map_err(invalid)?),
            false => None,
        };
        Ok(OriginalSave {
            hero,
            with_others,
            ours,
        })
    }

    /// True if nobody but us has saved anything in it.
    pub fn as_we_left_it(&self) -> bool {
        let ours = self.ours.as_ref();
        ours.is_some_and(|ours| ours.hero == self.hero.fingerprint)
    }
}

impl Ours {
    fn parse(bytes: &[u8]) -> Option<Ours> {
        let (hero, text) = bytes.split_first_chunk()?;
        Some(Ours {
            hero: u64::from_le_bytes(*hero),
            text: String::from_utf8(text.to_vec()).ok()?,
        })
    }
}

impl OriginalHero {
    fn parse(bytes: &[u8]) -> Result<OriginalHero> {
        if bytes.len() != HERO_SIZE {
            let why = format!("a hero of {} bytes", bytes.len());
            return Err(FormatError::Invalid(why));
        }
        let mut from = Reader(bytes);
        from.skip(BEFORE_NAME);
        let about_the_hero = from.0;
        let name = from.take(32);
        let name = name.split(|&b| b == 0).next().unwrap_or_default();
        let class = from.byte();
        let stats = [from.byte(), from.byte(), from.byte(), from.byte()];
        let (level, stat_points) = (from.byte(), from.byte());
        let experience = from.long();
        from.skip(4); // all gold together
        let life = (from.long() as i32, from.long() as i32);
        let mana = (from.long() as i32, from.long() as i32);
        let mut spell_levels = from.take(37)[1..].to_vec();
        let learned = u64::from(from.long()) | u64::from(from.long()) << 32;
        let body = (0..7).map(|_| from.item()).collect();
        let things: Vec<_> = (0..CELLS).map(|_| from.item()).collect();
        let cells = from.take(CELLS);
        let count = usize::from(from.byte()).min(CELLS);
        let belt = (0..8).map(|_| from.item()).collect();
        from.skip(6);
        // Only Hellfire has Monks, even if the save isn't marked.
        let hellfire = from.byte() != 0 || class >= MONK;
        from.skip(1);
        let reflections = from.short();
        from.skip(2);
        spell_levels.extend(from.take(MORE_SPELLS));

        // Each cell holds the item's index plus 1. Only one cell per item is
        // positive; its other cells are negative.
        let place = |thing: usize| {
            let its =
                |&(_, &cell): &(usize, &u8)| usize::from((cell as i8).unsigned_abs()) == thing + 1;
            let its = cells.iter().enumerate().filter(its);
            let places = its.map(|(i, _)| ((i % ROW) as i32, (i / ROW) as i32));
            let first = places.clone().reduce(|a, b| (a.0.min(b.0), a.1.min(b.1)))?;
            let last = places.reduce(|a, b| (a.0.max(b.0), a.1.max(b.1)))?;
            Some((first, (last.0 - first.0 + 1, last.1 - first.1 + 1)))
        };
        let inventory = things[..count].iter().enumerate();
        let inventory = inventory.filter_map(|(i, thing)| {
            let ((cell, size), item) = (place(i)?, (*thing)?);
            Some(OriginalThing { cell, size, item })
        });
        Ok(OriginalHero {
            name: String::from_utf8_lossy(name).into_owned(),
            hellfire,
            class,
            stats,
            level,
            stat_points,
            experience,
            life,
            mana,
            spell_levels,
            learned,
            reflections,
            body,
            inventory: inventory.collect(),
            belt,
            game: None,
            fingerprint: fingerprint(about_the_hero),
        })
    }
}

impl OriginalHero {
    /// A saved game with only the hero in it, as the original writes it for a
    /// new hero; choosing it starts a new game with everything they carry.
    /// Our own part, `ours`, is added if given.
    pub fn to_save(&self, with_others: bool, ours: Option<&str>) -> Vec<u8> {
        let bytes = self.to_bytes();
        let password = if with_others { WITH_OTHERS } else { ALONE };
        let hero = scramble(&bytes, password);
        let ours = ours.map(|text| {
            let mark = fingerprint(&bytes[BEFORE_NAME..]).to_le_bytes();
            [&mark, text.as_bytes()].concat()
        });
        let mut files: Vec<(&str, &[u8])> = vec![("hero", &hero)];
        files.extend(ours.as_ref().map(|ours| (OURS, &ours[..])));
        write_archive(&files)
    }

    fn to_bytes(&self) -> Vec<u8> {
        let mut to = Writer(Vec::with_capacity(HERO_SIZE));
        to.zeros(BEFORE_NAME);
        let mut name = String::new();
        for c in self.name.chars() {
            if name.len() + c.len_utf8() <= LONGEST_NAME {
                name.push(c);
            }
        }
        to.0.extend(name.as_bytes());
        to.zeros(32 - name.len());
        to.0.push(self.class);
        to.0.extend(self.stats);
        to.0.extend([self.level, self.stat_points]);
        to.long(self.experience);
        let gold = self
            .inventory
            .iter()
            .map(|thing| u32::from(thing.item.gold));
        to.long(gold.sum());
        for points in [self.life.0, self.life.1, self.mana.0, self.mana.1] {
            to.long(points as u32);
        }
        to.0.push(0);
        let levels = self.spell_levels.iter().copied();
        to.0.extend(levels.chain(std::iter::repeat(0)).take(36));
        to.0.extend(self.learned.to_le_bytes());
        to.items(self.body.iter().copied(), 7);
        let things = &self.inventory[..self.inventory.len().min(CELLS)];
        to.items(things.iter().map(|thing| Some(thing.item)), CELLS);

        let mut cells = [0u8; CELLS];
        for (number, thing) in (1i8..).zip(things) {
            let (columns, rows) = thing.size;
            for (x, y) in (0..rows).flat_map(|y| (0..columns).map(move |x| (x, y))) {
                let cell = (thing.cell.1 + y) as usize * ROW + (thing.cell.0 + x) as usize;
                // The lower left cell is the positive one.
                let main = x == 0 && y == rows - 1;
                if let Some(cell) = cells.get_mut(cell) {
                    *cell = if main { number } else { -number } as u8;
                }
            }
        }
        to.0.extend(cells);
        to.0.push(things.len() as u8);
        to.items(self.belt.iter().copied(), 8);
        to.zeros(6);
        to.0.extend([u8::from(self.hellfire), 0]);
        to.short(self.reflections);
        to.zeros(2);
        let more = self.spell_levels.iter().skip(36).copied();
        to.0.extend(more.chain(std::iter::repeat(0)).take(MORE_SPELLS));
        to.zeros(HERO_SIZE - to.0.len());
        to.0
    }
}

/// Writes one thing after the other, as [`Reader`] reads them.
struct Writer(Vec<u8>);

impl Writer {
    fn zeros(&mut self, count: usize) {
        self.0.resize(self.0.len() + count, 0);
    }

    fn short(&mut self, number: u16) {
        self.0.extend(number.to_le_bytes());
    }

    fn long(&mut self, number: u32) {
        self.0.extend(number.to_le_bytes());
    }

    /// Writes `count` item slots, filled with `items`.
    fn items(&mut self, items: impl Iterator<Item = Option<OriginalItem>>, count: usize) {
        for item in items.chain(std::iter::repeat(None)).take(count) {
            let Some(item) = item else {
                self.zeros(6);
                self.short(NO_ITEM);
                self.zeros(11);
                continue;
            };
            self.long(item.seed);
            self.short(item.made);
            self.short(item.number);
            // The quality bits of the next byte stay 0: the original works
            // them out itself.
            self.0.push(u8::from(item.identified));
            self.0.extend([item.durability.0, item.durability.1]);
            self.0.extend([item.charges.0, item.charges.1]);
            self.short(item.gold);
            self.zeros(4);
        }
    }
}

/// A number for `bytes` (FNV-1a).
pub fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |sum, &byte| {
        (sum ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

/// Reads one thing after the other. The caller has checked the length.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> &'a [u8] {
        let (taken, rest) = self.0.split_at(count);
        self.0 = rest;
        taken
    }

    fn skip(&mut self, count: usize) {
        self.take(count);
    }

    fn byte(&mut self) -> u8 {
        self.take(1)[0]
    }

    fn short(&mut self) -> u16 {
        u16::from_le_bytes([self.byte(), self.byte()])
    }

    fn long(&mut self) -> u32 {
        u32::from(self.short()) | u32::from(self.short()) << 16
    }

    fn item(&mut self) -> Option<OriginalItem> {
        let (seed, made, number) = (self.long(), self.short(), self.short());
        let identified = self.byte() & 1 != 0;
        let item = OriginalItem {
            seed,
            made,
            number,
            identified,
            durability: (self.byte(), self.byte()),
            charges: (self.byte(), self.byte()),
            gold: self.short(),
        };
        self.skip(4); // only Hellfire uses them
        (number != NO_ITEM).then_some(item)
    }
}

/// The original's variant of SHA-1: it shifts signed numbers, so the sign
/// bit spreads.
#[derive(Clone)]
struct Sum([u32; 5]);

impl Sum {
    fn new() -> Sum {
        Sum([
            0x6745_2301,
            0xEFCD_AB89,
            0x98BA_DCFE,
            0x1032_5476,
            0xC3D2_E1F0,
        ])
    }

    fn add(&mut self, block: &[u32; 16]) {
        let turn = |word: u32, by: u32| word << by | ((word as i32) >> (32 - by)) as u32;
        let mut words = [0; 80];
        words[..16].copy_from_slice(block);
        for i in 16..80 {
            words[i] = words[i - 16] ^ words[i - 14] ^ words[i - 8] ^ words[i - 3];
        }
        let [mut a, mut b, mut c, mut d, mut e] = self.0;
        for (i, word) in words.into_iter().enumerate() {
            let (mixed, constant) = match i / 20 {
                0 => ((b & c) | (!b & d), 0x5A82_7999),
                1 => (b ^ c ^ d, 0x6ED9_EBA1),
                2 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6_u32),
            };
            let next = [mixed, e, word, constant];
            let next = next.into_iter().fold(turn(a, 5), u32::wrapping_add);
            (e, d, c, b, a) = (d, c, turn(b, 30), a, next);
        }
        for (sum, more) in self.0.iter_mut().zip([a, b, c, d, e]) {
            *sum = sum.wrapping_add(more);
        }
    }

    /// The hash state the encryption starts from, made from the password.
    fn of_password(password: &[u8; 8]) -> Sum {
        let mut words = words_of(password.repeat(8).as_slice());
        let mut key = Sum::new();
        key.add(&words);
        for (i, word) in words.iter_mut().enumerate() {
            *word = KEY_BASE[i] ^ key.0[(i + 3) % 5];
        }
        let mut sum = Sum::new();
        sum.add(&words);
        sum
    }
}

/// The 16 numbers in a block.
fn words_of(block: &[u8]) -> [u32; 16] {
    let mut words = [0; 16];
    for (word, bytes) in words.iter_mut().zip(block.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*bytes);
    }
    words
}

/// Encrypts a file the way the original does before saving it.
fn scramble(bytes: &[u8], password: &[u8; 8]) -> Vec<u8> {
    let mut sum = Sum::of_password(password);
    let mut out = Vec::new();
    for chunk in bytes.chunks(BLOCK) {
        let mut block = [0; BLOCK];
        block[..chunk.len()].copy_from_slice(chunk);
        let words = words_of(&block);
        let before = sum.clone();
        sum.add(&words);
        let mixed = words.iter().enumerate().map(|(i, w)| w ^ before.0[i % 5]);
        out.extend(mixed.flat_map(u32::to_le_bytes));
    }
    out.extend(sum.0[0].to_le_bytes());
    let last = bytes.len() - (bytes.len() - 1) / BLOCK * BLOCK;
    out.extend([0, last as u8, 0, 0]);
    out
}

/// Decrypts a file from a saved game. Fails if the checksum doesn't match
/// (the file was changed outside the game).
fn unscramble(bytes: &[u8], password: &[u8; 8]) -> Result<Vec<u8>> {
    let invalid = |why: &str| Err(FormatError::Invalid(why.to_string()));
    let Some(size) = bytes.len().checked_sub(TRAILER).filter(|&size| size > 0) else {
        return Err(FormatError::TooShort { what: "a hero" });
    };
    let (blocks, trailer) = bytes.split_at(size);
    let last = usize::from(trailer[5]);
    if size % BLOCK != 0 || last > BLOCK || trailer[4] != 0 {
        return invalid("a hero that isn't scrambled the usual way");
    }
    let mut sum = Sum::of_password(password);
    let mut readable = Vec::with_capacity(size);
    for block in blocks.as_chunks::<BLOCK>().0 {
        let mut words = words_of(block);
        for (i, word) in words.iter_mut().enumerate() {
            *word ^= sum.0[i % 5];
        }
        sum.add(&words);
        readable.extend(words.iter().flat_map(|word| word.to_le_bytes()));
    }
    if trailer[..4] != sum.0[0].to_le_bytes() {
        return invalid("the hero's checksum is wrong");
    }
    readable.truncate(size - BLOCK + last);
    Ok(readable)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hero with a club (1 by 3 cells) and gold.
    fn hero() -> Vec<u8> {
        let mut bytes = vec![0; HERO_SIZE];
        bytes[16..20].copy_from_slice(b"Adam");
        bytes[48..55].copy_from_slice(&[1, 20, 15, 30, 22, 7, 5]);
        bytes[55..59].copy_from_slice(&25_000u32.to_le_bytes());
        bytes[63..67].copy_from_slice(&640i32.to_le_bytes());
        bytes[67..71].copy_from_slice(&1280i32.to_le_bytes());
        bytes[80] = 3; // Firebolt
        bytes[116] = 1;
        let empty = (124..1017).step_by(19).chain((1058..1210).step_by(19));
        for at in empty {
            bytes[at + 6..at + 8].fill(0xFF);
        }
        let things = 124 + 7 * 19;
        bytes[things + 6..things + 8].copy_from_slice(&3u16.to_le_bytes());
        bytes[things + 8] = 1;
        bytes[things + 9..things + 11].copy_from_slice(&[11, 20]);
        bytes[things + 25..things + 27].fill(0);
        bytes[things + 32..things + 34].copy_from_slice(&250u16.to_le_bytes());
        let cells = 1017;
        (bytes[cells + 14], bytes[cells + 24], bytes[cells + 34]) = (0xFF, 0xFF, 1);
        bytes[cells + 30] = 2;
        bytes[1057] = 2;
        bytes
    }

    #[test]
    fn a_hero_is_read() {
        let bytes = unscramble(&scramble(&hero(), ALONE), ALONE).unwrap();
        assert_eq!(bytes, hero());
        let hero = OriginalHero::parse(&bytes).unwrap();
        assert_eq!((hero.name.as_str(), hero.class), ("Adam", 1));
        assert_eq!(hero.stats, [20, 15, 30, 22]);
        assert_eq!((hero.level, hero.stat_points), (7, 5));
        assert_eq!((hero.experience, hero.life), (25_000, (640, 1280)));
        assert_eq!((hero.spell_levels[0], hero.learned), (3, 1));
        assert!(hero.body.iter().chain(&hero.belt).all(Option::is_none));
        let [club, gold] = hero.inventory[..] else {
            panic!("{:?}", hero.inventory);
        };
        assert_eq!((club.cell, club.size), ((4, 1), (1, 3)));
        assert_eq!((club.item.number, club.item.durability), (3, (11, 20)));
        assert_eq!((gold.cell, gold.size), ((0, 3), (1, 1)));
        assert_eq!((gold.item.number, gold.item.gold), (0, 250));
    }

    #[test]
    fn a_hero_is_written_as_the_original_does() {
        let mut bytes = hero();
        bytes[59..63].copy_from_slice(&250u32.to_le_bytes()); // all the gold
        let read = OriginalHero::parse(&bytes).unwrap();
        assert!(read.to_bytes() == bytes);

        let file = read.to_save(false, None);
        assert_eq!(file.len(), 66_936);
        let save = OriginalSave::read(&file).unwrap();
        assert_eq!((&save.hero, save.with_others), (&read, false));
        assert!(save.ours.is_none() && !save.as_we_left_it());

        // The same hero, had they played with others.
        let other = OriginalSave::read(&read.to_save(true, Some("more"))).unwrap();
        assert_eq!((&other.hero, other.with_others), (&read, true));
        assert_eq!(other.ours.as_ref().unwrap().text, "more");
        assert!(other.as_we_left_it());

        // The original has saved over it, but leaves what it doesn't know.
        let played = scramble(
            &OriginalHero {
                level: read.level + 1,
                ..read.clone()
            }
            .to_bytes(),
            WITH_OTHERS,
        );
        let mark = read.fingerprint.to_le_bytes();
        let ours = [&mark[..], b"more"].concat();
        let file = write_archive(&[("hero", &played), (OURS, &ours)]);
        let played = OriginalSave::read(&file).unwrap();
        assert!(played.ours.is_some() && !played.as_we_left_it());

        // A name that is too long ends with a whole letter.
        let long = OriginalHero {
            name: "x".repeat(30) + "éa",
            ..read
        };
        let long = OriginalHero::parse(&long.to_bytes()).unwrap();
        assert_eq!(long.name, "x".repeat(30) + "a");
    }

    #[test]
    fn heroes_of_hellfire_come_and_go() {
        let mut bytes = hero();
        bytes[59..63].copy_from_slice(&250u32.to_le_bytes());
        bytes[48] = 3; // a Monk
        bytes[1216] = 1;
        bytes[1218] = 5;
        bytes[1222] = 2;
        let read = OriginalHero::parse(&bytes).unwrap();
        assert!(read.hellfire);
        assert_eq!((read.class, read.reflections), (3, 5));
        assert_eq!(read.spell_levels[36], 2);
        assert!(read.to_bytes() == bytes);
    }

    #[test]
    fn only_changes_of_the_hero_change_the_fingerprint() {
        let print = |bytes: &[u8]| OriginalHero::parse(bytes).unwrap().fingerprint;
        let mut moved = hero();
        moved[12] = 40;
        assert_eq!(print(&moved), print(&hero()));
        moved[55] += 1;
        assert_ne!(print(&moved), print(&hero()));
    }

    #[test]
    fn the_story_is_read() {
        let mut bytes = vec![0; KILLS + 4 * KINDS];
        bytes[..4].copy_from_slice(GAME_MARK);
        bytes[VISITED..VISITED + 3].fill(1);
        bytes[DIFFICULTY] = 2;
        for number in 0..QUEST_COUNT {
            bytes[QUESTS + number * QUEST_SIZE + 1] = number as u8;
        }
        let butcher = QUESTS + 6 * QUEST_SIZE;
        bytes[butcher + 2] = 3;
        bytes[butcher + 15..butcher + 17].copy_from_slice(&[1, 4]);
        bytes[butcher + 20] = 1;
        bytes[KILLS + 4 + 3] = 9;
        let game = OriginalGame::parse(&bytes).unwrap();
        assert_eq!((game.difficulty, game.kills[1]), (2, 9));
        assert_eq!(game.visited.iter().filter(|v| **v).count(), 3);
        let done = OriginalQuest {
            status: 3,
            step: 1,
            told: 4,
            in_log: true,
        };
        assert_eq!(game.quests[6], done);
        assert_eq!(game.quests[7], OriginalQuest::default());
        // Hellfire's, or cut short.
        assert_eq!(OriginalGame::parse(&bytes[..KILLS]), None);
        bytes[0] = b'H';
        assert_eq!(OriginalGame::parse(&bytes), None);
    }

    #[test]
    fn damaged_files_are_refused() {
        let mut bytes = scramble(&hero(), ALONE);
        bytes[100] ^= 1;
        for bytes in [&bytes[..], &bytes[..6], &[0; 70]] {
            assert!(unscramble(bytes, ALONE).is_err());
        }
        assert!(OriginalSave::read(b"no archive at all").is_err());
        assert!(OriginalHero::parse(&[0; 100]).is_err());
    }
}
