//! Diablo's monster types: the table in `data/monsters.ron` (see
//! `docs/mechanics/monsters.md` for what every value means).

use std::sync::OnceLock;

use serde::Deserialize;

/// Our data file, built into the program.
const MONSTERS_RON: &str = include_str!("../../../data/monsters.ron");
const DUN_MONSTERS_RON: &str = include_str!("../../../data/dun_monsters.ron");

/// The letters of the animation files, in [`MonsterKind::animations`] order:
/// stand, walk, attack, got hit, death, special.
pub const ANIMATION_LETTERS: [char; 6] = ['n', 'w', 'a', 'h', 'd', 's'];

/// One animation: how many frames, and how many ticks each is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Anim {
    /// Frames per direction.
    pub frames: u32,
    /// Ticks each frame is shown.
    pub ticks: u32,
}

impl Anim {
    /// Ticks the whole animation takes.
    pub fn length(&self) -> u32 {
        self.frames * self.ticks
    }

    /// The frame (0-based) shown `tick` ticks after the animation started.
    pub fn frame_at(&self, tick: u32) -> u32 {
        (tick / self.ticks.max(1)).min(self.frames.saturating_sub(1))
    }
}

/// Which behavior a monster type uses (see the list in `monsters.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[allow(missing_docs)] // the names are the monster families
pub enum Ai {
    Zombie,
    Overlord,
    Skeleton,
    SkeletonArcher,
    Scavenger,
    HornedDemon,
    GoatMan,
    GoatArcher,
    Fallen,
    MagmaDemon,
    SkeletonKing,
    Bat,
    Gargoyle,
    Butcher,
    Succubus,
    Hidden,
    Storm,
    Incinerator,
    Gharbad,
    AcidBeast,
    Golem,
    Snake,
    Counselor,
    Slayer,
    Diablo,
    // Those of Hellfire.
    FireBat,
    Torchant,
    HorkDemon,
    Lich,
    ArchLich,
    Psychorb,
    Necromorb,
    BoneDemon,
    // Unique monsters' own behaviors (data/uniques.ron).
    AcidUnique,
    Zhar,
    Snotspill,
    Lazarus,
    LazarusSuccubus,
    Lachdanan,
    Warlord,
}

/// Special abilities from the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Ability {
    /// Starts invisible.
    Hidden,
    /// Looks for a path when the way to the player is blocked.
    Search,
    /// Can open doors.
    OpenDoors,
    /// Pushes the player back one square on a hit.
    Knockback,
}

/// An attack's chance to hit, the frame it lands on and its damage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Hit {
    /// The monster's base chance to hit.
    pub to_hit: i32,
    /// The animation frame (1-based, as in the table) the hit lands on.
    pub frame: u32,
    /// Lowest and highest damage in points.
    pub damage: (i32, i32),
}

/// What kind of creature it is (some weapons work better against some).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[allow(missing_docs)]
pub enum MonsterClass {
    Undead,
    Demon,
    Animal,
}

/// How much of one kind of magic damage a monster takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
pub enum Resistance {
    /// Full damage.
    #[default]
    Normal,
    /// Reduced damage.
    Resist,
    /// No damage.
    Immune,
}

/// Resistances per element; elements not listed are [`Resistance::Normal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
#[allow(missing_docs)]
pub struct Resists {
    pub magic: Resistance,
    pub fire: Resistance,
    pub lightning: Resistance,
    pub acid: Resistance,
}

/// What a monster drops when it dies.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub enum Drops {
    /// The usual random drop.
    #[default]
    Normal,
    /// Nothing.
    Nothing,
    /// This unique item.
    Unique(String),
}

/// Where the type can be placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
pub enum Availability {
    /// In every version of the game.
    #[default]
    Always,
    /// Not in the shareware version.
    Retail,
    /// Never placed (unused leftovers in the original data).
    Never,
}

/// One monster type.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MonsterKind {
    /// Our key for the type (names repeat, for example two kinds of "Skeleton").
    pub id: String,
    /// The name the player sees.
    pub name: String,
    /// Sprite files: `monsters\<sprites><letter>.cl2`.
    pub sprites: String,
    /// Sound files.
    pub sounds: String,
    /// Color translation `monsters\<recolor>.trn`, if any.
    pub recolor: Option<String>,
    /// Frame width in pixels.
    pub width: u32,
    /// Weight of its graphics in the per-level budget.
    pub budget: u32,
    /// Standing animation (missing for the golem).
    pub stand: Option<Anim>,
    /// Walking: one step takes the whole animation.
    pub walk: Option<Anim>,
    /// Melee or shooting animation.
    pub attack: Option<Anim>,
    /// Got-hit animation.
    pub hit: Option<Anim>,
    /// Death animation; its last frame is the corpse.
    pub death: Option<Anim>,
    /// Special animation (shout, eat, stone form...), if any.
    pub special: Option<Anim>,
    /// Has a sound for the special animation.
    #[serde(default)]
    pub special_sound: bool,
    /// First and last dungeon level it can appear on.
    pub dungeon_levels: (u8, u8),
    /// Monster level.
    pub level: i32,
    /// Lowest and highest life in points.
    pub life: (i32, i32),
    /// Behavior.
    pub ai: Ai,
    /// 0–3: higher is more eager.
    pub intelligence: i32,
    /// Special abilities.
    #[serde(default)]
    pub abilities: Vec<Ability>,
    /// The normal attack.
    pub attack_hit: Hit,
    /// The special attack, if it has one.
    pub special_hit: Option<Hit>,
    /// Armor class.
    pub armor: i32,
    /// Undead, demon or animal.
    pub class: MonsterClass,
    /// Resistances (normal difficulty).
    pub resists: Resists,
    /// Resistances on Hell difficulty.
    pub hell_resists: Resists,
    /// Which squares a click can select it on: bit 1 its own square, bit 2
    /// the square diagonally behind it, bit 4 two squares up.
    pub click_area: u8,
    /// What it drops.
    #[serde(default)]
    pub drops: Drops,
    /// Experience for killing it (before the level adjustment).
    pub exp: i32,
    /// Where the type can appear.
    #[serde(default)]
    pub availability: Availability,
}

impl MonsterKind {
    /// The least and the most life (in points) one of them starts with:
    /// single player halves the table's, like the original; Diablo's is
    /// halved once more (the table has the expansion's value).
    pub fn life_range(&self, hellfire: bool) -> (i32, i32) {
        // Diablo has only half of that again, outside Hellfire.
        let part = if self.id == crate::monster::DIABLO && !hellfire {
            4
        } else {
            2
        };
        let halved = |life: i32| (life / part).max(1);
        (halved(self.life.0), halved(self.life.1))
    }

    /// The six animations in file-letter order ([`ANIMATION_LETTERS`]).
    pub fn animations(&self) -> [Option<Anim>; 6] {
        [
            self.stand,
            self.walk,
            self.attack,
            self.hit,
            self.death,
            self.special,
        ]
    }

    /// The sprite file of animation number `index` (see
    /// [`ANIMATION_LETTERS`]).
    pub fn sprite_file(&self, index: usize) -> String {
        format!("monsters\\{}{}.cl2", self.sprites, ANIMATION_LETTERS[index])
    }

    /// The TRN file that recolors it, if any.
    pub fn recolor_file(&self) -> Option<String> {
        self.recolor.as_ref().map(|r| format!("monsters\\{r}.trn"))
    }

    /// True if it has `ability`.
    pub fn has(&self, ability: Ability) -> bool {
        self.abilities.contains(&ability)
    }

    /// True if it can be placed on dungeon level `depth`.
    pub fn appears_on(&self, depth: u8) -> bool {
        self.availability != Availability::Never
            && (self.dungeon_levels.0..=self.dungeon_levels.1).contains(&depth)
    }
}

/// All monster types, in the original order (read once).
pub fn monster_kinds() -> &'static [MonsterKind] {
    static KINDS: OnceLock<Vec<MonsterKind>> = OnceLock::new();
    KINDS
        .get_or_init(|| ron::from_str(MONSTERS_RON).expect("data/monsters.ron is checked by tests"))
}

/// The index of the type with this `id`.
pub fn kind_index(id: &str) -> Option<usize> {
    monster_kinds().iter().position(|k| k.id == id)
}

/// The monster type a DUN file's monster layer places with `number`.
pub fn dun_monster(number: u16) -> Option<usize> {
    static TABLE: OnceLock<Vec<Option<String>>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        ron::from_str(DUN_MONSTERS_RON).expect("data/dun_monsters.ron is checked by tests")
    });
    let id = table.get(usize::from(number).checked_sub(1)?)?.as_ref()?;
    kind_index(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dun_monster_numbers_name_known_types() {
        assert_eq!(dun_monster(1), kind_index("zombie"));
        assert_eq!(dun_monster(50), kind_index("overlord"));
        assert_eq!(dun_monster(0), None);
        assert_eq!(dun_monster(51), None);
        // Every number that names a type names one of ours.
        let table: Vec<Option<String>> = ron::from_str(DUN_MONSTERS_RON).unwrap();
        for (i, id) in table.iter().enumerate() {
            if let Some(id) = id {
                assert!(kind_index(id).is_some(), "number {}: {id}", i + 1);
            }
        }
    }

    #[test]
    fn the_table_reads_and_ids_are_unique() {
        let kinds = monster_kinds();
        assert_eq!(kinds.len(), 136, "110 of Diablo, 26 of Hellfire");
        for (i, k) in kinds.iter().enumerate() {
            assert_eq!(kind_index(&k.id), Some(i), "{} is not unique", k.id);
            assert!(k.dungeon_levels.0 <= k.dungeon_levels.1, "{}", k.id);
            assert!(k.life.0 <= k.life.1, "{}", k.id);
            assert!(k.walk.is_some() && k.death.is_some(), "{}", k.id);
        }
    }

    #[test]
    fn spot_checks_against_the_original_values() {
        let zombie = &monster_kinds()[kind_index("zombie").unwrap()];
        assert_eq!(zombie.name, "Zombie");
        assert_eq!(
            zombie.walk,
            Some(Anim {
                frames: 24,
                ticks: 1
            })
        );
        assert_eq!(zombie.life, (4, 7));
        assert_eq!(zombie.exp, 54);
        assert_eq!(zombie.resists.magic, Resistance::Immune);
        assert_eq!(zombie.sprite_file(1), "monsters\\zombie\\zombiew.cl2");
        assert!(zombie.appears_on(2) && !zombie.appears_on(3));

        let skeleton = &monster_kinds()[kind_index("skeleton_axe").unwrap()];
        assert_eq!(skeleton.name, "Skeleton");
        assert_eq!(
            skeleton.recolor_file().as_deref(),
            Some("monsters\\skelaxe\\white.trn")
        );
        let knight = &monster_kinds()[kind_index("black_knight").unwrap()];
        assert_eq!(knight.armor, 75);
        assert!(knight.has(Ability::Search));

        let never = &monster_kinds()[kind_index("invisible_lord").unwrap()];
        assert_eq!(never.availability, Availability::Never);
        assert!(!never.appears_on(14));
    }

    #[test]
    fn frames_follow_the_ticks() {
        let a = Anim {
            frames: 4,
            ticks: 3,
        };
        assert_eq!(a.length(), 12);
        assert_eq!(a.frame_at(0), 0);
        assert_eq!(a.frame_at(5), 1);
        assert_eq!(a.frame_at(11), 3);
        assert_eq!(a.frame_at(40), 3, "holds the last frame");
    }
}
