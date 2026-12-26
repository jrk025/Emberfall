//! A whole game as text and back (see `docs/save-format.md`).
//!
//! A save is a RON file, like our data files. Things from our tables
//! (monsters, items, spells…) are written by name rather than by number,
//! so a save stays good when a table grows; see [`names`].

use std::collections::BTreeMap;
use std::fmt;

use serde::de::{DeserializeOwned, Error as _, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::character::{Character, Class};
use crate::direction::Direction;
use crate::item::Item;
use crate::item_data;
use crate::level::GridPos;
use crate::quest::Quests;
use crate::rng::Rng;
use crate::shop::Shops;
use crate::spell::{Source, Spell};
use crate::world::{Area, SavedArea};

/// The version of the format this program writes. It goes up when old saves
/// need converting; new fields with a default value don't need that.
pub const VERSION: u32 = 1;

/// The first line of every save.
const HEADER: &str = "// A saved game of d1 (see docs/save-format.md).\n";

/// A spell and where it's cast from.
pub type SpellChoice = Option<(Spell, Source)>;

/// What the keys F1 to F8 pick.
pub type Hotkeys = [SpellChoice; 8];

/// Reads the hotkeys. Older saves only have those of F5 to F8.
fn read_hotkeys<'de, D: Deserializer<'de>>(from: D) -> Result<Hotkeys, D::Error> {
    struct Keys;

    impl<'de> Visitor<'de> for Keys {
        type Value = Hotkeys;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("what 8 (or 4) keys pick")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Hotkeys, A::Error> {
            let mut keys = Hotkeys::default();
            let mut count = 0;
            while count < keys.len() {
                let Some(key) = seq.next_element()? else {
                    break;
                };
                keys[count] = key;
                count += 1;
            }
            if count == 4 {
                keys.rotate_right(4);
            }
            Ok(keys)
        }
    }

    from.deserialize_tuple(Hotkeys::default().len(), Keys)
}

/// Everything there is to know about a game.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedGame {
    /// The format's version ([`VERSION`]).
    pub version: u32,
    /// A classic game, without what is ours: its hero only plays those.
    #[serde(default, skip_serializing_if = "is_default")]
    pub classic: bool,
    /// The game's seed: it makes the same levels again.
    pub seed: u64,
    /// The hero with everything they carry.
    pub hero: Character,
    /// The item in the hand (on the mouse cursor).
    #[serde(default)]
    pub held: Option<Item>,
    /// Where the hero is.
    pub area: Area,
    /// The square the hero stands on.
    pub square: GridPos,
    /// Which way the hero faces.
    pub facing: Direction,
    /// What a right click casts.
    #[serde(default)]
    pub spell: SpellChoice,
    /// What F1 to F8 pick.
    #[serde(default, deserialize_with = "read_hotkeys")]
    pub hotkeys: Hotkeys,
    /// The quests and how far the hero got.
    pub quests: Quests,
    /// What the town's shops have for sale.
    pub shops: Shops,
    /// The dice for restocking them.
    pub shop_rng: Rng,
    /// The area a town portal leads back to.
    #[serde(default)]
    pub portal_from: Option<Area>,
    /// Every area the hero has been to, the one they are in included.
    pub areas: Vec<SavedArea>,
}

/// A hero who plays with others: those games aren't kept, only the heroes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedFriend {
    /// The format's version ([`VERSION`]).
    pub version: u32,
    /// The hero with everything they carry.
    pub hero: Character,
    /// The item in the hand (on the mouse cursor).
    #[serde(default)]
    pub held: Option<Item>,
    /// What a right click casts.
    #[serde(default)]
    pub spell: SpellChoice,
    /// What F1 to F8 pick.
    #[serde(default, deserialize_with = "read_hotkeys")]
    pub hotkeys: Hotkeys,
}

/// Just the version, which every version of the format has.
#[derive(Deserialize)]
struct Version {
    version: u32,
}

impl SavedGame {
    /// The game as the text of a save file.
    pub fn to_text(&self) -> Result<String, String> {
        write(self)
    }

    /// Reads the text of a save file.
    pub fn from_text(text: &str) -> Result<SavedGame, String> {
        let mut game: SavedGame = read(text)?;
        game.hero.complete();
        Ok(game)
    }
}

impl SavedFriend {
    /// The hero as the text of a save file.
    pub fn to_text(&self) -> Result<String, String> {
        write(self)
    }

    /// Reads the text of a save file.
    pub fn from_text(text: &str) -> Result<SavedFriend, String> {
        let mut friend: SavedFriend = read(text)?;
        friend.hero.complete();
        Ok(friend)
    }
}

fn write(saved: &impl Serialize) -> Result<String, String> {
    // Deeper lists stay on one line: one monster or item per line.
    let style = ron::ser::PrettyConfig::new()
        .depth_limit(4)
        .new_line("\n")
        .extensions(ron::extensions::Extensions::IMPLICIT_SOME);
    let text = ron::ser::to_string_pretty(saved, style).map_err(|e| e.to_string())?;
    Ok(format!("{HEADER}{text}\n"))
}

fn read<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    let Version { version } =
        ron::from_str(text).map_err(|e| format!("this isn't a saved game: {e}"))?;
    if version > VERSION {
        return Err("the game was saved by a newer version of d1".to_string());
    }
    ron::from_str(text).map_err(|e| format!("the saved game is damaged: {e}"))
}

/// Returns true if the save `text` holds a hardcore hero. Reads only that
/// flag (the hero list uses it).
pub fn is_hardcore(text: &str) -> bool {
    #[derive(Deserialize)]
    struct Hero {
        #[serde(default)]
        hardcore: bool,
    }
    #[derive(Deserialize)]
    struct Mark {
        hero: Hero,
    }
    ron::from_str::<Mark>(text).is_ok_and(|mark| mark.hero.hardcore)
}

/// Returns true if the game saved in `text` is a classic one.
pub fn is_classic(text: &str) -> bool {
    #[derive(Deserialize)]
    struct Mark {
        #[serde(default)]
        classic: bool,
    }
    ron::from_str::<Mark>(text).is_ok_and(|mark| mark.classic)
}

/// The hardest difficulty the hero saved in `text` has beaten Diablo on,
/// read without the rest of the save.
pub fn hardest_beaten(text: &str) -> Option<crate::difficulty::Difficulty> {
    #[derive(Deserialize)]
    struct Hero {
        #[serde(default)]
        beaten: Option<crate::difficulty::Difficulty>,
    }
    #[derive(Deserialize)]
    struct Mark {
        hero: Hero,
    }
    ron::from_str::<Mark>(text)
        .ok()
        .and_then(|mark| mark.hero.beaten)
}

/// The difficulty of the game saved in `text` (Normal if it can't be read).
pub fn saved_difficulty(text: &str) -> crate::difficulty::Difficulty {
    #[derive(Deserialize)]
    struct Quests {
        #[serde(default)]
        difficulty: crate::difficulty::Difficulty,
    }
    #[derive(Deserialize)]
    struct Mark {
        quests: Quests,
    }
    ron::from_str::<Mark>(text).map_or_else(|_| Default::default(), |mark| mark.quests.difficulty)
}

/// For leaving out what has its usual value.
pub(crate) fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// Things of our tables by name: modules for `#[serde(with = "…")]` on
/// fields that hold a place in a table. Where a table has the same name
/// twice, the second one is called `name #2`.
pub(crate) mod names {
    use std::sync::OnceLock;

    use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};

    use crate::{item_data, monster_data, object_data, speech, unique_data};

    /// `names`, with the repeated ones numbered.
    fn numbered<'a>(names: impl Iterator<Item = &'a String>) -> Vec<String> {
        let names: Vec<&String> = names.collect();
        (0..names.len())
            .map(
                |i| match names[..i].iter().filter(|&&n| n == names[i]).count() {
                    0 => names[i].clone(),
                    before => format!("{} #{}", names[i], before + 1),
                },
            )
            .collect()
    }

    macro_rules! table {
        ($(#[$doc:meta])* $module:ident, $what:literal, $names:expr) => {
            $(#[$doc])*
            #[allow(dead_code)] // not every table needs every form
            pub(crate) mod $module {
                use super::*;

                pub(crate) fn all() -> &'static [String] {
                    static ALL: OnceLock<Vec<String>> = OnceLock::new();
                    ALL.get_or_init(|| numbered($names))
                }

                pub(crate) fn find(name: &str) -> Result<usize, String> {
                    let found = all().iter().position(|n| n == name);
                    found.ok_or_else(|| format!("there is no {} called {name:?}", $what))
                }

                pub(crate) fn serialize<S: Serializer>(
                    index: &usize,
                    to: S,
                ) -> Result<S::Ok, S::Error> {
                    all()[*index].serialize(to)
                }

                pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
                    from: D,
                ) -> Result<usize, D::Error> {
                    find(&String::deserialize(from)?).map_err(D::Error::custom)
                }

                /// The same for a field that may be empty.
                pub(crate) mod option {
                    use super::*;

                    pub(crate) fn serialize<T, S>(index: &Option<T>, to: S) -> Result<S::Ok, S::Error>
                    where
                        T: Copy + TryInto<usize>,
                        S: Serializer,
                    {
                        let index = index.and_then(|i| i.try_into().ok());
                        index.map(|i| &all()[i]).serialize(to)
                    }

                    pub(crate) fn deserialize<'de, T, D>(from: D) -> Result<Option<T>, D::Error>
                    where
                        T: TryFrom<usize>,
                        D: Deserializer<'de>,
                    {
                        let Some(name) = Option::<String>::deserialize(from)? else {
                            return Ok(None);
                        };
                        let index = find(&name).map_err(D::Error::custom)?;
                        Ok(T::try_from(index).ok())
                    }
                }

                /// The same for a list.
                pub(crate) mod list {
                    use super::*;

                    pub(crate) fn serialize<S: Serializer>(
                        list: &[usize],
                        to: S,
                    ) -> Result<S::Ok, S::Error> {
                        to.collect_seq(list.iter().map(|&i| &all()[i]))
                    }

                    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
                        from: D,
                    ) -> Result<Vec<usize>, D::Error> {
                        Vec::<String>::deserialize(from)?
                            .iter()
                            .map(|name| find(name).map_err(D::Error::custom))
                            .collect()
                    }
                }
            }
        };
    }

    table!(
        /// Monster types.
        monster, "monster", monster_data::monster_kinds().iter().map(|k| &k.id)
    );
    table!(
        /// Unique monsters.
        unique_monster, "unique monster", unique_data::uniques().iter().map(|u| &u.id)
    );
    table!(
        /// Kinds of objects.
        object, "object", object_data::object_tables().objects.iter().map(|o| &o.id)
    );
    table!(
        /// Base items.
        item, "item", item_data::item_tables().bases.iter().map(|b| &b.id)
    );
    table!(
        /// Prefixes of magic items.
        prefix, "prefix", item_data::item_tables().prefixes.iter().map(|a| &a.name)
    );
    table!(
        /// Suffixes of magic items.
        suffix, "suffix", item_data::item_tables().suffixes.iter().map(|a| &a.name)
    );
    table!(
        /// Unique items.
        unique_item, "unique item", item_data::item_tables().uniques.iter().map(|u| &u.name)
    );
    table!(
        /// Spells.
        spell, "spell", item_data::spells().iter().map(|s| &s.id)
    );

    /// A line of `data/speech.ron`.
    pub(crate) mod line {
        use super::*;

        pub(crate) fn serialize<S: Serializer>(
            line: &speech::LineId,
            to: S,
        ) -> Result<S::Ok, S::Error> {
            line.serialize(to)
        }

        pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
            from: D,
        ) -> Result<speech::LineId, D::Error> {
            let id = String::deserialize(from)?;
            let found = speech::all().iter().find(|s| s.id == id);
            found
                .map(|s| s.id.as_str())
                .ok_or_else(|| D::Error::custom(format!("there is no line called {id:?}")))
        }
    }

    /// A built-in text (a message or sound name) sent between games over
    /// the network. Each one read is kept forever, so their number is
    /// limited.
    pub(crate) mod text {
        use std::collections::HashSet;
        use std::sync::Mutex;

        use super::*;

        const MOST: usize = 500;
        const LONGEST: usize = 200;
        static READ: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);

        pub(crate) fn serialize<S: Serializer>(text: &str, to: S) -> Result<S::Ok, S::Error> {
            text.serialize(to)
        }

        pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
            from: D,
        ) -> Result<&'static str, D::Error> {
            let text = String::deserialize(from)?;
            let mut read = READ.lock().map_err(D::Error::custom)?;
            let read = read.get_or_insert_default();
            if let Some(known) = read.get(text.as_str()) {
                return Ok(known);
            }
            if text.len() > LONGEST || read.len() >= MOST {
                return Err(D::Error::custom("too much text"));
            }
            let kept: &'static str = Box::leak(text.into_boxed_str());
            read.insert(kept);
            Ok(kept)
        }
    }

    /// A base item held by its id.
    pub(crate) mod item_id {
        use super::*;

        pub(crate) fn serialize<S: Serializer>(
            id: &item_data::ItemId,
            to: S,
        ) -> Result<S::Ok, S::Error> {
            id.serialize(to)
        }

        pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
            from: D,
        ) -> Result<item_data::ItemId, D::Error> {
            let index = item::deserialize(from)?;
            Ok(&item_data::item_tables().bases[index].id)
        }
    }
}

/// A class's numbers, written as the class.
pub(crate) mod class {
    use super::*;
    use crate::character::ClassData;

    pub(crate) fn serialize<S: Serializer>(data: &ClassData, to: S) -> Result<S::Ok, S::Error> {
        data.class.serialize(to)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<ClassData, D::Error> {
        Ok(Class::deserialize(from)?.data())
    }
}

/// The unique items found (a bit each), as a list of names.
pub(crate) mod found_uniques {
    use super::*;

    pub(crate) fn serialize<S: Serializer>(found: &u128, to: S) -> Result<S::Ok, S::Error> {
        let count = names::unique_item::all().len();
        let list: Vec<usize> = (0..count).filter(|i| found & (1 << i) != 0).collect();
        names::unique_item::list::serialize(&list, to)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<u128, D::Error> {
        let list = names::unique_item::list::deserialize(from)?;
        Ok(list.into_iter().fold(0, |found, i| found | 1 << i))
    }
}

/// The learned spells: name and level.
pub(crate) mod spell_levels {
    use super::*;

    pub(crate) fn serialize<S: Serializer>(levels: &[i32], to: S) -> Result<S::Ok, S::Error> {
        let known = names::spell::all().iter().zip(levels);
        let known: BTreeMap<&String, i32> = known
            .filter(|&(_, &level)| level != 0)
            .map(|(name, &level)| (name, level))
            .collect();
        known.serialize(to)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<i32>, D::Error> {
        let mut levels = vec![0; item_data::spells().len()];
        for (name, level) in BTreeMap::<String, i32>::deserialize(from)? {
            levels[names::spell::find(&name).map_err(D::Error::custom)?] = level;
        }
        Ok(levels)
    }
}

/// A grid of yes and no as a drawing: a text per row, `#` for yes and `.`
/// for no. What is missing at a row's end or at the bottom is no.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Drawing(Vec<String>);

impl Drawing {
    pub(crate) fn of(cells: &[bool], width: usize) -> Drawing {
        let row = |row: &[bool]| {
            let drawn: String = row.iter().map(|&c| if c { '#' } else { '.' }).collect();
            drawn.trim_end_matches('.').to_string()
        };
        let mut rows: Vec<String> = cells.chunks(width).map(row).collect();
        while rows.last().is_some_and(String::is_empty) {
            rows.pop();
        }
        Drawing(rows)
    }

    pub(crate) fn cells(&self, width: usize, height: usize) -> Vec<bool> {
        let mut cells = vec![false; width * height];
        for (row, drawn) in cells.chunks_mut(width).zip(&self.0) {
            for (cell, c) in row.iter_mut().zip(drawn.chars()) {
                *cell = c == '#';
            }
        }
        cells
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item_data::item_tables;

    #[test]
    fn names_lead_back_to_the_same_place() {
        for (all, find) in [
            (
                names::monster::all(),
                names::monster::find as fn(&str) -> Result<usize, String>,
            ),
            (names::unique_monster::all(), names::unique_monster::find),
            (names::object::all(), names::object::find),
            (names::item::all(), names::item::find),
            (names::prefix::all(), names::prefix::find),
            (names::suffix::all(), names::suffix::find),
            (names::unique_item::all(), names::unique_item::find),
            (names::spell::all(), names::spell::find),
        ] {
            assert!(!all.is_empty());
            for (i, name) in all.iter().enumerate() {
                assert_eq!(find(name), Ok(i), "{name}");
            }
        }
        assert!(names::monster::find("no such monster").is_err());
        assert!(item_tables().uniques.len() <= 128, "they fit in the bits");
    }

    #[test]
    fn drawings_keep_every_cell() {
        let cells: Vec<bool> = (0..35).map(|i| i % 3 == 0 && i < 25).collect();
        let drawing = Drawing::of(&cells, 7);
        assert_eq!(drawing.0[0], "#..#..#");
        assert_eq!(drawing.0.len(), 4, "empty rows at the end are left out");
        assert_eq!(drawing.cells(7, 5), cells);
    }

    #[test]
    fn other_files_and_newer_versions_are_refused() {
        assert!(SavedGame::from_text("hello").is_err());
        assert!(SavedGame::from_text("").is_err());
        let newer = format!("(version: {}, something: new)", VERSION + 1);
        assert!(SavedGame::from_text(&newer).unwrap_err().contains("newer"));
        assert!(
            SavedGame::from_text("(version: 1, seed: 3)")
                .unwrap_err()
                .contains("damaged")
        );
    }

    #[test]
    fn heroes_from_before_hellfire_can_be_read() {
        let friend = SavedFriend {
            version: VERSION,
            hero: Character::warrior(),
            held: None,
            spell: None,
            hotkeys: Hotkeys::default(),
        };
        let text = friend.to_text().unwrap();
        let old = text.replace("reflections: 0,", "");
        assert_ne!(old, text);
        assert_eq!(SavedFriend::from_text(&old).unwrap().hero, friend.hero);
    }
}
