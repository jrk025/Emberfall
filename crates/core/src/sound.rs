//! Sound effects and music (see `docs/mechanics/sound.md`): the table in
//! `data/sounds.ron`, the sounds the world reports, and how loud and from
//! which side a sound is heard.
//!
//! The world only reports *what* was heard and *where*; playing it is up
//! to the audio crate.

use std::sync::OnceLock;

use serde::Deserialize;

use crate::character::Class;
use crate::dungeon::Theme;
use crate::item::Item;
use crate::item_data::item_tables;
use crate::level::GridPos;
use crate::rng::Rng;

const SOUNDS_RON: &str = include_str!("../../../data/sounds.ron");

/// A sound with one or more files (one is picked at random each time).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Effect {
    /// Our name for it ("swing").
    pub id: String,
    /// The WAV files in DIABDAT.MPQ.
    pub files: Vec<String>,
}

/// A sound of the hero's that differs by class.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HeroSound {
    /// Our name for it ("hurt").
    pub id: String,
    /// The Warrior's files.
    pub warrior: Vec<String>,
    /// The Rogue's files.
    pub rogue: Vec<String>,
    /// The Sorcerer's files.
    pub sorcerer: Vec<String>,
    /// The Monk's files, in Hellfire's archives.
    pub monk: Vec<String>,
}

impl HeroSound {
    /// The files for a hero of `class`.
    pub fn files(&self, class: Class) -> &[String] {
        match class {
            Class::Warrior => &self.warrior,
            Class::Rogue => &self.rogue,
            Class::Sorcerer => &self.sorcerer,
            Class::Monk => &self.monk,
        }
    }
}

/// The two sounds of an item look.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ItemSounds {
    /// The floor animation (`drop_animations` in `data/items.ron`).
    pub animation: String,
    /// Effect id: the item lands on the ground.
    pub drop: String,
    /// Effect id: the item is put down or picked up in the inventory.
    pub inventory: String,
}

/// A spell's casting sound.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SpellSound {
    /// The spell's id in `data/spells.ron`.
    pub spell: String,
    /// Effect id: the casting starts.
    pub cast: String,
    /// Effect id: the spell goes off (for spells whose missiles make no
    /// sound of their own).
    #[serde(default)]
    pub effect: Option<String>,
}

/// The looping music track of each area.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MusicFiles {
    /// Tristram.
    pub town: String,
    /// Levels 1–4.
    pub cathedral: String,
    /// Levels 5–8.
    pub catacombs: String,
    /// Levels 9–12.
    pub caves: String,
    /// Levels 13–16.
    pub hell: String,
    /// Levels 17–20 (Hellfire).
    pub nest: String,
    /// Levels 21–24 (Hellfire).
    pub crypt: String,
    /// The title screen and menus.
    pub title: String,
}

/// All of `data/sounds.ron`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SoundTables {
    /// Sounds by id.
    pub effects: Vec<Effect>,
    /// The hero's class sounds.
    pub hero: Vec<HeroSound>,
    /// Item sounds per floor animation.
    pub items: Vec<ItemSounds>,
    /// Casting sounds per spell.
    pub spells: Vec<SpellSound>,
    /// Music per area.
    pub music: MusicFiles,
}

impl SoundTables {
    /// The effect called `id`.
    pub fn effect(&self, id: &str) -> Option<&Effect> {
        self.effects.iter().find(|e| e.id == id)
    }

    /// The hero sound called `id`.
    pub fn hero_sound(&self, id: &str) -> Option<&HeroSound> {
        self.hero.iter().find(|h| h.id == id)
    }

    /// The sounds of floor animation `animation`.
    pub fn item(&self, animation: &str) -> Option<&ItemSounds> {
        self.items.iter().find(|i| i.animation == animation)
    }

    /// The casting sound (effect id) of spell `spell`.
    pub fn spell_cast(&self, spell: &str) -> Option<&str> {
        self.spells
            .iter()
            .find(|s| s.spell == spell)
            .map(|s| s.cast.as_str())
    }

    /// The sound (effect id) of spell `spell` going off, if it has one.
    pub fn spell_effect(&self, spell: &str) -> Option<&str> {
        self.spells
            .iter()
            .find(|s| s.spell == spell)
            .and_then(|s| s.effect.as_deref())
    }

    /// The music track of `music`.
    pub fn music_file(&self, music: Music) -> &str {
        let m = &self.music;
        match music {
            Music::Town => &m.town,
            Music::Theme(Theme::Cathedral) => &m.cathedral,
            Music::Theme(Theme::Catacombs) => &m.catacombs,
            Music::Theme(Theme::Caves) => &m.caves,
            Music::Theme(Theme::Hell) => &m.hell,
            Music::Theme(Theme::Nest) => &m.nest,
            Music::Theme(Theme::Crypt) => &m.crypt,
            Music::Title => &m.title,
        }
    }

    /// Every file the table names (for checking them against the MPQ).
    pub fn all_files(&self) -> Vec<&str> {
        let m = &self.music;
        let effects = self.effects.iter().flat_map(|e| &e.files);
        let hero = self
            .hero
            .iter()
            .flat_map(|h| h.warrior.iter().chain(&h.rogue).chain(&h.sorcerer));
        let music = [
            &m.town,
            &m.cathedral,
            &m.catacombs,
            &m.caves,
            &m.hell,
            &m.nest,
            &m.crypt,
            &m.title,
        ];
        effects
            .chain(hero)
            .chain(music)
            .map(String::as_str)
            .collect()
    }
}

/// The sound tables, read once.
pub fn sound_tables() -> &'static SoundTables {
    static TABLES: OnceLock<SoundTables> = OnceLock::new();
    TABLES.get_or_init(|| ron::from_str(SOUNDS_RON).expect("data/sounds.ron is checked by tests"))
}

/// The sounds of `item`: by its picture's floor animation.
pub fn item_sounds(item: &Item) -> Option<&'static ItemSounds> {
    let tables = item_tables();
    let animation = tables.drop_animation(item.graphic)?;
    sound_tables().item(&tables.drop_animations[animation].file)
}

/// The tick of its fall on which `item`'s sound starts: at the top, so that
/// it hits the ground together with the item. The magic rock doesn't fall.
pub fn drop_sound_tick(item: &Item) -> u32 {
    let tables = item_tables();
    let animation = tables.drop_animation(item.graphic);
    let falling = animation
        .map(|i| &tables.drop_animations[i])
        .filter(|a| a.file != "rock");
    falling.map_or(0, |a| (a.frames - 1) / 2)
}

/// Which music plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Music {
    /// Tristram's.
    Town,
    /// A dungeon type's (quest levels use their type's).
    Theme(Theme),
    /// The title screen's.
    Title,
}

/// A monster's four kinds of sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonsterSound {
    /// Attacking.
    Attack,
    /// Getting hit.
    Hit,
    /// Dying.
    Death,
    /// Its special move (only types that have one).
    Special,
}

impl MonsterSound {
    /// The letter in the file name.
    fn letter(self) -> char {
        match self {
            MonsterSound::Attack => 'a',
            MonsterSound::Hit => 'h',
            MonsterSound::Death => 'd',
            MonsterSound::Special => 's',
        }
    }
}

/// The file of a monster sound: `sounds` is the type's sound name from
/// `data/monsters.ron` ("zombie\\zombie"), `variant` 1 or 2.
pub fn monster_file(sounds: &str, sound: MonsterSound, variant: u8) -> String {
    format!("monsters\\{sounds}{}{variant}.wav", sound.letter())
}

/// A sound the world made.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Heard {
    /// The WAV file in DIABDAT.MPQ.
    pub file: String,
    /// Where it happened (`None`: heard at full loudness in the middle,
    /// like the inventory's sounds).
    pub at: Option<GridPos>,
    /// Not started again while the same file is still playing (monster
    /// sounds and the hero's lines); other sounds may overlap.
    pub once: bool,
}

/// Picks one of `files` at random (with the sound's own random numbers,
/// so sounds never change how the game plays out).
pub fn pick<'a>(files: &'a [String], rng: &mut Rng) -> Option<&'a str> {
    match files.len() {
        0 => None,
        1 => Some(&files[0]),
        n => Some(&files[rng.below(n as u32) as usize]),
    }
}

/// How a sound is heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loudness {
    /// Change of loudness in decibels (0 or below).
    pub decibels: f32,
    /// Side: −1 fully left, 0 middle, 1 fully right.
    pub pan: f32,
}

/// The original's quick distance in squares, within a few percent of
/// the straight-line one.
pub fn approx_distance(dx: i32, dy: i32) -> i32 {
    let (a, b) = (dx.abs(), dy.abs());
    let (min, max) = (a.min(b), a.max(b));
    let mut approx = max * 1007 + min * 441;
    if max < min * 16 {
        approx -= max * 40;
    }
    (approx + 512) / 1024
}

/// Squares from the hero past which a sound isn't heard.
pub const HEARING_RANGE: i32 = 100;

/// How a sound at `at` is heard by a hero on `hero`; `None` if it's too
/// far away. 0.64 dB quieter per square; the side follows the screen's
/// left–right offset `dx − dy`, fully to one side 25 squares away.
pub fn loudness(hero: GridPos, at: GridPos) -> Option<Loudness> {
    let (dx, dy) = (at.0 - hero.0, at.1 - hero.1);
    let distance = approx_distance(dx, dy);
    if distance >= HEARING_RANGE {
        return None;
    }
    let pan = ((dx - dy) * 256).clamp(-6400, 6400) as f32 / 6400.0;
    Some(Loudness {
        decibels: -(distance as f32 * 0.64) + 0.0, // + 0.0: never −0
        pan,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monster_data::monster_kinds;

    #[test]
    fn the_table_is_complete() {
        let t = sound_tables();
        for id in [
            "walk",
            "swing",
            "bow",
            "chest",
            "door_open",
            "door_close",
            "barrel",
            "shrine",
            "lever",
            "gold",
            "invsword",
        ] {
            assert!(t.effect(id).is_some(), "{id}");
        }
        for id in ["hurt", "death"] {
            let sound = t.hero_sound(id).unwrap();
            for class in [Class::Warrior, Class::Rogue, Class::Sorcerer] {
                assert!(!sound.files(class).is_empty());
            }
        }
        // Every effect id the table refers to exists, every floor
        // animation and every spell has its sounds.
        for item in &t.items {
            assert!(t.effect(&item.drop).is_some(), "{}", item.drop);
            assert!(t.effect(&item.inventory).is_some(), "{}", item.inventory);
        }
        for animation in &item_tables().drop_animations {
            assert!(t.item(&animation.file).is_some(), "{}", animation.file);
        }
        for spell in crate::item_data::spells() {
            let cast = t
                .spell_cast(&spell.id)
                .unwrap_or_else(|| panic!("{}", spell.id));
            assert!(t.effect(cast).is_some(), "{cast}");
            if let Some(effect) = t.spell_effect(&spell.id) {
                assert!(t.effect(effect).is_some(), "{effect}");
            }
        }
        let mut ids: Vec<_> = t.effects.iter().map(|e| &e.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), t.effects.len(), "effect ids are unique");
        for file in t.all_files() {
            assert!(file.ends_with(".wav") && !file.contains('/'), "{file}");
        }
        assert_eq!(t.music_file(Music::Theme(Theme::Caves)), "music\\dlvlc.wav");
        // Monster sound names come from data/monsters.ron.
        let zombie = &monster_kinds()[0];
        assert_eq!(
            monster_file(&zombie.sounds, MonsterSound::Death, 2),
            "monsters\\zombie\\zombied2.wav"
        );
    }

    #[test]
    fn items_sound_by_their_look() {
        let gold = item_sounds(&Item::gold(10)).unwrap();
        assert_eq!(
            (gold.drop.as_str(), gold.inventory.as_str()),
            ("gold", "gold")
        );
    }

    #[test]
    fn distance_is_close_to_the_real_one() {
        assert_eq!(approx_distance(0, 0), 0);
        assert_eq!(approx_distance(10, 0), 10);
        assert_eq!(approx_distance(0, -10), 10);
        assert_eq!(approx_distance(3, 4), 5);
        assert_eq!(approx_distance(10, 10), 14);
    }

    #[test]
    fn far_sounds_are_quieter_and_to_the_side() {
        let hero = (50, 50);
        let here = loudness(hero, hero).unwrap();
        assert_eq!(here.decibels, 0.0);
        assert_eq!(here.pan, 0.0);
        let near = loudness(hero, (55, 50)).unwrap();
        assert!((near.decibels + 3.2).abs() < 1e-4);
        // +x is down and right on the screen, +y down and left.
        assert!(near.pan > 0.0);
        assert!(loudness(hero, (50, 55)).unwrap().pan < 0.0);
        // Straight below the hero on the screen: in the middle.
        assert_eq!(loudness(hero, (55, 55)).unwrap().pan, 0.0);
        assert_eq!(loudness(hero, (80, 50)).unwrap().pan, 1.0);
        assert!(loudness(hero, (160, 50)).is_none());
    }

    #[test]
    fn picks_every_file_sometimes() {
        let files = vec!["a".to_string(), "b".to_string()];
        let mut rng = Rng::new(1);
        let picked: Vec<_> = (0..20).map(|_| pick(&files, &mut rng).unwrap()).collect();
        assert!(picked.contains(&"a") && picked.contains(&"b"));
        assert_eq!(pick(&[], &mut rng), None);
    }
}
