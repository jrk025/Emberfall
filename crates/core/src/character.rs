//! The hero's stats, life and mana, experience and level, and what follows
//! from them (to-hit, armor, block, damage). See `docs/mechanics/combat.md`.
//!
//! Life and mana are stored in 64ths of a point, like in Diablo, so damage
//! and regeneration can be fractions.

use crate::inventory::{BodySlot, Inventory};
use crate::item::{Bonuses, Item, Quality, rnd};
use crate::item_data::{self, Equip, ItemClass, ItemKind, Misc};
use crate::rng::Rng;
use crate::save::{self, is_default};

/// One point of life or mana in the 64ths everything is counted in.
pub const POINT: i32 = 64;
/// The highest character level.
pub const MAX_LEVEL: i32 = 50;
/// The highest spell level books can teach.
pub const MAX_SPELL_LEVEL: i32 = 15;

/// Experience needed to reach each level: `EXP_TABLE[n]` takes you to
/// level `n + 1` (level 1 starts at 0).
pub const EXP_TABLE: [u32; MAX_LEVEL as usize] = [
    0, 2000, 4620, 8040, 12489, 18258, 25712, 35309, 47622, 63364, 83419, 108879, 141086, 181683,
    231075, 313656, 424067, 571190, 766569, 1025154, 1366227, 1814568, 2401895, 3168651, 4166200,
    5459523, 7130496, 9281874, 12042092, 15571031, 20066900, 25774405, 32994399, 42095202,
    53525811, 67831218, 85670061, 107834823, 135274799, 169122009, 210720231, 261657253, 323800420,
    399335440, 490808349, 601170414, 733825617, 892680222, 1082908612, 1310707109,
];

/// Stat points gained per level.
const POINTS_PER_LEVEL: i32 = 5;

/// One of the four stats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stat {
    /// Raises melee damage.
    Strength,
    /// Raises mana.
    Magic,
    /// Raises to-hit, armor and block.
    Dexterity,
    /// Raises life.
    Vitality,
}

impl Stat {
    /// All four, in the order the character panel lists them.
    pub const ALL: [Stat; 4] = [Stat::Strength, Stat::Magic, Stat::Dexterity, Stat::Vitality];

    /// Position in the stat lists (strength 0 … vitality 3).
    pub fn index(self) -> usize {
        self as usize
    }
}

/// Which of the heroes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Class {
    /// Strong in melee, heals double from potions.
    Warrior,
    /// Deadly with bows.
    Rogue,
    /// Lives by spells.
    Sorcerer,
    /// Fights with a staff or bare hands. Only in Hellfire.
    Monk,
}

impl Class {
    /// All, in the order the character screen lists them.
    pub const ALL: [Class; 4] = [Class::Warrior, Class::Rogue, Class::Sorcerer, Class::Monk];

    /// Those that can be played in Diablo, or in Hellfire if it is `hellfire`.
    pub fn playable(hellfire: bool) -> &'static [Class] {
        if hellfire {
            &Class::ALL
        } else {
            &Class::ALL[..3]
        }
    }

    /// The class's fixed numbers.
    pub fn data(self) -> ClassData {
        match self {
            Class::Warrior => WARRIOR,
            Class::Rogue => ROGUE,
            Class::Sorcerer => SORCERER,
            Class::Monk => MONK,
        }
    }
}

/// How long a class's animations run (see `docs/mechanics/classes.md`).
/// Pairs are (frames, the 1-based frame on which the blow lands or the
/// spell goes off); every frame lasts one tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frames {
    /// Attacks, by [`WeaponLook`] (in its order).
    pub attack: [(u32, u32); 9],
    /// Casting a spell.
    pub cast: (u32, u32),
    /// Reeling from a hit.
    pub hit: u32,
    /// Raising the shield.
    pub block: u32,
}

/// A character class's fixed numbers. Life and mana rates are in 64ths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassData {
    /// Which class.
    pub class: Class,
    /// The class name.
    pub name: &'static str,
    /// The folder under `plrgfx\` with its sprites.
    pub folder: &'static str,
    /// Starting stats (strength, magic, dexterity, vitality).
    pub base: [i32; 4],
    /// Highest stats reachable with stat points.
    pub max: [i32; 4],
    /// Added to the block chance.
    pub block_bonus: i32,
    /// Added to the melee chance to hit.
    pub melee_bonus: i32,
    /// Added to the bow chance to hit.
    pub ranged_bonus: i32,
    /// Added to the spell chance to hit.
    pub magic_bonus: i32,
    /// Life = start + per level × level + per vitality × vitality, plus
    /// per item vitality × the items' vitality: those four, in 64ths.
    pub life: [i32; 4],
    /// Mana the same way, with magic.
    pub mana: [i32; 4],
    /// Character damage uses (strength + dexterity) ÷ this number instead of
    /// strength ÷ 100.
    pub damage_from_dexterity: Option<i32>,
    /// Animation lengths.
    pub frames: Frames,
}

/// 64ths for a rate given in points (halves allowed).
const fn rate(points_times_two: i32) -> i32 {
    points_times_two * POINT / 2
}

/// The Warrior.
pub const WARRIOR: ClassData = ClassData {
    class: Class::Warrior,
    name: "Warrior",
    folder: "warrior",
    base: [30, 10, 20, 25],
    max: [250, 50, 60, 100],
    block_bonus: 30,
    melee_bonus: 20,
    ranged_bonus: 10,
    magic_bonus: 0,
    life: [rate(36), rate(4), rate(4), rate(4)],
    mana: [rate(-2), rate(2), rate(2), rate(2)],
    damage_from_dexterity: None,
    frames: Frames {
        attack: [
            (16, 9),
            (16, 9),
            (16, 9),
            (16, 9),
            (16, 11),
            (20, 10),
            (16, 9),
            (16, 9),
            (16, 11),
        ],
        cast: (20, 14),
        hit: 6,
        block: 2,
    },
};

/// The Rogue.
pub const ROGUE: ClassData = ClassData {
    class: Class::Rogue,
    name: "Rogue",
    folder: "rogue",
    base: [20, 15, 30, 20],
    max: [55, 70, 250, 80],
    block_bonus: 20,
    melee_bonus: 0,
    ranged_bonus: 20,
    magic_bonus: 0,
    life: [rate(46), rate(4), rate(2), rate(3)],
    mana: [rate(11), rate(4), rate(2), rate(3)],
    damage_from_dexterity: Some(200),
    frames: Frames {
        attack: [
            (18, 10),
            (18, 10),
            (18, 10),
            (18, 10),
            (12, 7),
            (22, 13),
            (18, 10),
            (18, 10),
            (16, 11),
        ],
        cast: (16, 12),
        hit: 7,
        block: 4,
    },
};

/// The Sorcerer.
pub const SORCERER: ClassData = ClassData {
    class: Class::Sorcerer,
    name: "Sorcerer",
    folder: "sorceror",
    base: [15, 35, 15, 20],
    max: [45, 250, 85, 80],
    block_bonus: 10,
    melee_bonus: 0,
    ranged_bonus: 0,
    magic_bonus: 20,
    life: [rate(18), rate(2), rate(2), rate(2)],
    mana: [rate(-4), rate(4), rate(4), rate(4)],
    damage_from_dexterity: None,
    frames: Frames {
        attack: [
            (20, 12),
            (16, 9),
            (16, 12),
            (16, 12),
            (20, 16),
            (24, 16),
            (16, 12),
            (16, 12),
            (16, 12),
        ],
        cast: (12, 8),
        hit: 8,
        block: 6,
    },
};

/// The Monk of Hellfire.
pub const MONK: ClassData = ClassData {
    class: Class::Monk,
    name: "Monk",
    folder: "monk",
    base: [25, 15, 25, 20],
    max: [150, 80, 150, 80],
    block_bonus: 25,
    melee_bonus: 0,
    ranged_bonus: 0,
    magic_bonus: 0,
    life: [rate(46), rate(4), rate(2), rate(3)],
    mana: [rate(11), rate(4), rate(2), rate(3)],
    damage_from_dexterity: Some(150),
    frames: Frames {
        attack: [
            (12, 7),
            (12, 7),
            (16, 12),
            (16, 12),
            (20, 14),
            (23, 14),
            (16, 12),
            (16, 12),
            (13, 8),
        ],
        cast: (18, 13),
        hit: 6,
        block: 3,
    },
};

impl ClassData {
    /// The attack for what the hero holds: (frames, frame the blow lands
    /// on).
    pub fn attack_timing(&self, look: WeaponLook) -> (u32, u32) {
        self.frames.attack[look as usize]
    }
}

/// Which bar a potion fills.
#[derive(Clone, Copy)]
enum Potion {
    Life,
    Mana,
}

/// The base chance to hit everyone has.
const BASE_HIT_CHANCE: i32 = 50;

/// Which kind of weapon is in hand (matters against undead and animals).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WeaponClass {
    /// Bare hands, or anything else.
    #[default]
    None,
    /// Swords: less against undead, more against animals.
    Sword,
    /// Clubs and maces: more against undead, less against animals.
    Mace,
}

/// The hero's armor, as his sprites show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ArmorLook {
    /// No armor, or light armor.
    #[default]
    Light,
    /// Medium armor (mail).
    Medium,
    /// Heavy armor (plate).
    Heavy,
}

/// What the hero holds, as his sprites show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[allow(missing_docs)] // the names say it
pub enum WeaponLook {
    #[default]
    Unarmed,
    UnarmedShield,
    Sword,
    SwordShield,
    Bow,
    Axe,
    Mace,
    MaceShield,
    Staff,
}

/// What the worn items add up to. Worked out again by
/// [`Character::update_gear`] whenever something changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gear {
    /// Lowest and highest weapon damage (bare hands: 1–1, 1–3 with a
    /// shield).
    pub damage: (i32, i32),
    /// The weapon's kind (for undead and animals).
    pub weapon: WeaponClass,
    /// Armor class of everything worn, armor % bonuses included.
    pub armor: i32,
    /// A shield is in hand.
    pub shield: bool,
    /// The hero can block: with a shield, or as a Monk.
    pub can_block: bool,
    /// The Monk's damage is halved: there is something else than a staff in
    /// his hands.
    pub clumsy: bool,
    /// The powers of the worn items whose powers work, added up.
    pub bonuses: Bonuses,
    /// Resistances (fire, lightning, magic), between 0 and 75.
    pub resists: [i32; 3],
    /// Light radius, 2 to 15.
    pub light_radius: i32,
    /// Life the items give (vitality included), in 64ths.
    pub life: i32,
    /// Mana the items give (magic included), in 64ths.
    pub mana: i32,
    /// Which body slots hold an item whose needs are met (only those
    /// count).
    pub working: [bool; 7],
    /// The armor the sprites show.
    pub armor_look: ArmorLook,
    /// What the sprites hold.
    pub weapon_look: WeaponLook,
}

/// The highest resistance.
pub const MAX_RESIST: i32 = 75;

impl Gear {
    /// Works out what `inventory`'s worn items give a hero of `class` with
    /// base stats `base`. Items whose needs aren't met count for nothing;
    /// as in the original, taking away one item's stat bonus can make
    /// another stop working too.
    pub fn of(inventory: &Inventory, class: &ClassData, level: i32, base: [i32; 4]) -> Gear {
        let slot_index = |s: BodySlot| BodySlot::ALL.iter().position(|&b| b == s).unwrap_or(0);
        let mut working = [false; 7];
        let mut added = [0; 4];
        for (slot, item) in inventory.worn() {
            working[slot_index(slot)] = true;
            if item.powers_work() {
                for (a, b) in added.iter_mut().zip(item.bonuses.stats) {
                    *a += b;
                }
            }
        }
        loop {
            let current = |s: usize, added: &[i32; 4]| (base[s] + added[s]).max(0);
            let mut changed = false;
            for (slot, item) in inventory.worn() {
                let i = slot_index(slot);
                let needs = item.needs;
                if working[i]
                    && (current(0, &added) < needs.strength
                        || current(1, &added) < needs.magic
                        || current(2, &added) < needs.dexterity)
                {
                    working[i] = false;
                    changed = true;
                    if item.powers_work() {
                        for (a, b) in added.iter_mut().zip(item.bonuses.stats) {
                            *a -= b;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }

        let mut gear = Gear {
            working,
            ..Gear::default()
        };
        let mut armor_bonus = 0;
        for (slot, item) in inventory.worn() {
            if !working[slot_index(slot)] {
                continue;
            }
            gear.damage.0 += item.damage.0;
            gear.damage.1 += item.damage.1;
            gear.armor += item.armor;
            if item.powers_work() {
                gear.bonuses.add(&item.bonuses);
                let percent = item.bonuses.armor_percent;
                if percent != 0 {
                    let more = item.armor * percent / 100;
                    armor_bonus += if more == 0 { percent.signum() } else { more };
                }
            }
        }
        gear.armor += armor_bonus;
        let is_monk = class.class == Class::Monk;

        let hands = [BodySlot::LeftHand, BodySlot::RightHand];
        let in_hand = |kind: ItemKind| {
            hands
                .iter()
                .any(|&s| inventory.body(s).is_some_and(|i| i.kind() == kind))
        };
        gear.shield = hands.iter().any(|&s| {
            working[slot_index(s)]
                && inventory
                    .body(s)
                    .is_some_and(|i| i.kind() == ItemKind::Shield)
        });
        if gear.damage == (0, 0) {
            gear.damage = if gear.shield { (1, 3) } else { (1, 1) };
            if is_monk {
                let (least, most) = gear.damage;
                gear.damage = (least.max(level / 2), most.max(level));
            }
        }
        gear.can_block = gear.shield;
        if is_monk {
            let held = hands.map(|s| inventory.body(s));
            let staff = hands.iter().any(|&s| {
                let its = inventory.body(s);
                working[slot_index(s)] && its.is_some_and(|i| i.kind() == ItemKind::Staff)
            });
            // A staff, or at most one hand in use, and not for an axe or a bow.
            let light = |item: &Item| {
                item.data().class == ItemClass::Weapon && item.equip != Some(Equip::TwoHand)
            };
            gear.can_block |= staff
                || match held {
                    [None, None] => true,
                    [Some(item), None] | [None, Some(item)] => light(item),
                    _ => false,
                };
            gear.bonuses.fast_block |= staff;
            let mut held = held.iter().flatten();
            gear.clumsy = held.any(|i| i.kind() != ItemKind::Staff);
        }
        // Maces win over swords when both are held (as in the original).
        gear.weapon = if in_hand(ItemKind::Mace) {
            WeaponClass::Mace
        } else if in_hand(ItemKind::Sword) {
            WeaponClass::Sword
        } else {
            WeaponClass::None
        };

        let b = &gear.bonuses;
        gear.resists = if b.zero_resists {
            [0; 3]
        } else {
            b.resists.map(|r| r.clamp(0, MAX_RESIST))
        };
        gear.light_radius = (10 + b.light).clamp(2, 15);
        // Item vitality and magic count at the class's item rate, in whole
        // points (fractions dropped, as in the original).
        let by_rate = |amount: i32, rate: i32| (amount * rate).div_euclid(POINT) * POINT;
        gear.life = b.life * POINT + by_rate(b.stats[Stat::Vitality.index()], class.life[3]);
        gear.mana = b.mana * POINT + by_rate(b.stats[Stat::Magic.index()], class.mana[3]);

        // The sprites: the right hand's weapon wins over the left's.
        let mut weapon = None;
        for &s in &hands {
            if let Some(item) = inventory.body(s)
                && working[slot_index(s)]
                && item.data().class == ItemClass::Weapon
            {
                weapon = Some(item.kind());
            }
        }
        let shield = gear.shield;
        gear.weapon_look = match weapon {
            Some(ItemKind::Sword) if shield => WeaponLook::SwordShield,
            Some(ItemKind::Sword) => WeaponLook::Sword,
            Some(ItemKind::Axe) => WeaponLook::Axe,
            Some(ItemKind::Bow) => WeaponLook::Bow,
            Some(ItemKind::Mace) if shield => WeaponLook::MaceShield,
            Some(ItemKind::Mace) => WeaponLook::Mace,
            Some(ItemKind::Staff) => WeaponLook::Staff,
            _ if shield => WeaponLook::UnarmedShield,
            _ => WeaponLook::Unarmed,
        };
        let chest = inventory
            .body(BodySlot::Chest)
            .filter(|_| working[slot_index(BodySlot::Chest)]);
        gear.armor_look = match chest.map(|i| i.kind()) {
            Some(ItemKind::HeavyArmor) => ArmorLook::Heavy,
            Some(ItemKind::MediumArmor) => ArmorLook::Medium,
            _ => ArmorLook::Light,
        };
        if is_monk {
            // The less he wears the better he dodges; uniques hinder him less.
            let unique = chest.is_some_and(|i| i.quality == Quality::Unique);
            gear.armor += match gear.armor_look {
                ArmorLook::Light => 2 * level,
                ArmorLook::Medium if unique => 2 * level,
                ArmorLook::Medium => level / 2,
                ArmorLook::Heavy if unique => level / 2,
                ArmorLook::Heavy => 0,
            };
        }
        gear
    }

    /// Is the item in `slot` counted (its needs met)?
    pub fn is_working(&self, slot: BodySlot) -> bool {
        BodySlot::ALL
            .iter()
            .position(|&b| b == slot)
            .is_some_and(|i| self.working[i])
    }
}

/// How many monsters of each type have died in this game: the more the hero
/// has killed, the more the game tells about them.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Kills(std::collections::BTreeMap<String, u32>);

/// What a hero has done in all their games (our own; the stats page).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Record {
    /// Time played, in ticks.
    #[serde(default)]
    pub played_ticks: u64,
    /// Monsters slain.
    #[serde(default)]
    pub slain: u32,
    /// Unique monsters slain.
    #[serde(default)]
    pub bosses_slain: u32,
    /// Deaths.
    #[serde(default)]
    pub deaths: u32,
    /// Gold picked up.
    #[serde(default)]
    pub gold_found: u64,
    /// The deepest dungeon level reached in any game.
    #[serde(default)]
    pub deepest: u8,
    /// Wirt's lucky boxes opened.
    #[serde(default)]
    pub boxes_opened: u32,
    /// Nights rested at Ogden's.
    #[serde(default)]
    pub rests: u32,
}

impl Kills {
    /// One more of the monster type with id `kind` is dead.
    pub fn add(&mut self, kind: &str) {
        match self.0.get_mut(kind) {
            Some(count) => *count += 1,
            None => {
                self.0.insert(kind.to_string(), 1);
            }
        }
    }

    /// `count` of the monster type with id `kind` are dead.
    pub(crate) fn set(&mut self, kind: &str, count: u32) {
        if count > 0 {
            self.0.insert(kind.to_string(), count);
        }
    }

    /// How many of the monster type with id `kind` are dead.
    pub fn of(&self, kind: &str) -> u32 {
        self.0.get(kind).copied().unwrap_or(0)
    }

    /// All kills together.
    pub fn total(&self) -> u32 {
        self.0.values().sum()
    }
}

/// The hero's stats, life and mana, experience and things.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Character {
    /// The name the player gave (empty: none, only the class).
    pub name: String,
    /// The class.
    #[serde(with = "save::class")]
    pub class: ClassData,
    /// Character level, 1–50.
    pub level: i32,
    /// Experience points.
    pub exp: u32,
    /// Stats raised by stat points (items' bonuses come on top).
    stats: [i32; 4],
    /// Unspent stat points.
    pub stat_points: i32,
    /// Life in 64ths (items' life included).
    pub life: i32,
    /// Maximum life in 64ths (items' life included).
    pub max_life: i32,
    /// Mana in 64ths (items' mana included).
    pub mana: i32,
    /// Maximum mana in 64ths (items' mana included).
    pub max_mana: i32,
    /// Everything carried and worn.
    pub inventory: Inventory,
    /// What the worn items add up to.
    #[serde(skip)]
    pub gear: Gear,
    /// Unique items found in this game (bit `n`: unique item `n`); each
    /// drops only once.
    #[serde(with = "save::found_uniques")]
    pub found_uniques: u128,
    /// The deepest dungeon level visited (the shops' stock follows it).
    pub deepest_level: u8,
    /// Learned spell levels, by spell number (0: not known). Books raise
    /// them up to [`MAX_SPELL_LEVEL`].
    #[serde(with = "save::spell_levels")]
    pub spell_levels: Vec<i32>,
    /// Mana Shield is up: damage comes off mana first.
    pub mana_shield: bool,
    /// How many more blows Hellfire's Reflect gives back.
    #[serde(default)] // not in our saves from before Hellfire
    pub reflections: i32,
    /// The monsters killed in this game, by type.
    #[serde(default)]
    pub kills: Kills,
    /// The bounty from Cain they are on, if any.
    #[serde(default, skip_serializing_if = "is_default")]
    pub bounty: Option<crate::bounty::Bounty>,
    /// How many of Cain's bounties they have done.
    #[serde(default, skip_serializing_if = "is_default")]
    pub bounties_done: u32,
    /// What they have done in all their games, for the stats page (our own).
    #[serde(default, skip_serializing_if = "is_default")]
    pub record: Record,
    /// Ticks of fighting in the dungeon left with Ogden's rest boost.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rested_ticks: u32,
    /// When (in `record.played_ticks`) they may rest at Ogden's again.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rest_again_at: u64,
    /// Wirt's lucky boxes bought since they last came up to town.
    #[serde(default, skip_serializing_if = "is_default")]
    pub boxes_this_visit: u8,
    /// The hardest difficulty they have beaten Diablo on (our own): the next
    /// one is open to them.
    #[serde(default, skip_serializing_if = "is_default")]
    pub beaten: Option<crate::difficulty::Difficulty>,
    /// They are a hero of Hellfire, where some rules are others.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hellfire: bool,
    /// A hardcore hero: saved only in town, and gone for good when they die.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hardcore: bool,
    /// Nothing takes life from the hero (for trying things out; never
    /// saved).
    #[serde(skip)]
    pub immortal: bool,
}

impl Character {
    /// A new level 1 character of `class` with full life and mana and
    /// nothing in hand.
    pub fn new(class: ClassData) -> Character {
        let stats = class.base;
        let life = class.life[0] + class.life[1] + class.life[2] * stats[Stat::Vitality.index()];
        let mana = class.mana[0] + class.mana[1] + class.mana[2] * stats[Stat::Magic.index()];
        let mut hero = Character {
            name: String::new(),
            class,
            level: 1,
            exp: 0,
            stats,
            stat_points: 0,
            life,
            max_life: life,
            mana,
            max_mana: mana,
            inventory: Inventory::new(),
            gear: Gear::default(),
            found_uniques: 0,
            deepest_level: 0,
            spell_levels: vec![0; item_data::spells().len()],
            mana_shield: false,
            reflections: 0,
            kills: Kills::default(),
            bounty: None,
            bounties_done: 0,
            record: Record::default(),
            rested_ticks: 0,
            rest_again_at: 0,
            boxes_this_visit: 0,
            beaten: None,
            hellfire: false,
            hardcore: false,
            immortal: false,
        };
        hero.update_gear();
        hero
    }

    /// Sets the stats without items, as a hero of the original has them.
    pub(crate) fn set_base_stats(&mut self, stats: [i32; 4]) {
        for ((stat, new), max) in self.stats.iter_mut().zip(stats).zip(self.class.max) {
            *stat = new.clamp(0, max);
        }
    }

    /// A new Warrior with the class's starting things (see
    /// [`Character::starting`]).
    pub fn warrior() -> Character {
        Character::starting(Class::Warrior)
    }

    /// A new hero of `class` with the class's starting things: 100 gold and
    /// two potions for everyone; the Warrior has a Short Sword, a Buckler
    /// and a Club, the Rogue a Short Bow, the Sorcerer a Short Staff of
    /// Charged Bolt (40 charges) and Firebolt at spell level 2, the Monk a
    /// plain Short Staff.
    pub fn starting(class: Class) -> Character {
        Character::starting_in(class, false)
    }

    /// The same for a hero of Hellfire: there the Sorcerer has a Short Staff
    /// of Mana (18 charges) and healing potions.
    pub fn starting_in(class: Class, hellfire: bool) -> Character {
        let mut hero = Character::new(class.data());
        hero.hellfire = hellfire;
        let mut rng = Rng::new(0).of_hellfire(hellfire);
        let mut known = |id: &str| Item::known(item_data::base(id), &mut rng);
        let potion = match class {
            Class::Sorcerer if !hellfire => "potion_of_mana",
            _ => "potion_of_healing",
        };
        let inv = &mut hero.inventory;
        let mut ok = vec![
            inv.put_in_grid(Item::gold(100), (0, 3)).is_ok(),
            inv.put_in_belt(known(potion), 0).is_ok(),
            inv.put_in_belt(known(potion), 1).is_ok(),
        ];
        match class {
            Class::Warrior => {
                ok.push(inv.wear(known("short_sword"), BodySlot::LeftHand).is_ok());
                ok.push(inv.wear(known("buckler"), BodySlot::RightHand).is_ok());
                ok.push(inv.put_in_grid(known("club"), (0, 0)).is_ok());
            }
            Class::Rogue => ok.push(inv.wear(known("short_bow"), BodySlot::LeftHand).is_ok()),
            Class::Monk => {
                ok.push(inv.wear(known("monk_staff"), BodySlot::LeftHand).is_ok());
            }
            Class::Sorcerer => {
                let staff = if hellfire {
                    known("short_staff_of_mana")
                } else {
                    known("sorcerer_short_staff")
                };
                ok.push(inv.wear(staff, BodySlot::LeftHand).is_ok());
                if let Some(firebolt) = item_data::spell_index("firebolt") {
                    hero.spell_levels[firebolt] = 2;
                }
            }
        }
        debug_assert!(ok.iter().all(|&ok| ok));
        hero.update_gear();
        hero
    }

    /// Works out [`Character::gear`] again after the worn items changed.
    /// Life and mana move with what the items give (but taking off an item
    /// never leaves less than one point of life).
    pub fn update_gear(&mut self) {
        let old = self.gear;
        self.gear = self.weigh(&old);
        let more_life = self.gear.life - old.life;
        self.max_life = (self.max_life + more_life).max(POINT);
        if !self.is_dead() {
            self.life = (self.life + more_life).clamp(POINT, self.max_life);
        }
        let more_mana = self.gear.mana - old.mana;
        self.max_mana = (self.max_mana + more_mana).max(0);
        self.mana = (self.mana + more_mana).clamp(0, self.max_mana);
    }

    /// The Chamber of Bone's tome teaches one more level of Guardian.
    pub(crate) fn learn_from_bone_tome(&mut self) {
        let level = &mut self.spell_levels[crate::spell::Spell::Guardian.index()];
        *level = (*level + 1).min(MAX_SPELL_LEVEL);
    }

    /// The hero has won the game on `difficulty`.
    pub fn has_beaten(&mut self, difficulty: crate::difficulty::Difficulty) {
        self.beaten = self.beaten.max(Some(difficulty));
    }

    /// Gets the hero ready for another game from the beginning: they keep what
    /// they are and have, but no longer know the dungeon.
    pub fn begin_again(&mut self) {
        self.found_uniques = 0;
        self.deepest_level = 0;
        self.mana_shield = false;
        self.reflections = 0;
        self.kills = Kills::default();
        // Its kills were counted in the old game.
        self.bounty = None;
    }

    /// Recomputes what isn't saved, for a hero loaded from a file or
    /// received over the network. Life and mana already include the items.
    pub fn complete(&mut self) {
        let mut gear = Gear::of(&self.inventory, &self.class, self.level, self.stats);
        // What of life and mana is theirs and what their things' only comes
        // out once what is moved between the two is known.
        for _ in 0..8 {
            gear = self.weigh(&gear);
        }
        self.gear = gear;
    }

    /// What the worn items add up to, while life and mana still count what
    /// `now` gives.
    fn weigh(&self, now: &Gear) -> Gear {
        let mut gear = Gear::of(&self.inventory, &self.class, self.level, self.stats);
        let part = |of: i32, percent: i32| (of / POINT).max(0) * percent / 100 * POINT;
        let powers = gear.bonuses.hellfire;
        if powers.mana_to_life {
            let moved = part(self.max_mana - now.mana, 50);
            gear.mana -= moved;
            gear.life += moved;
        }
        if powers.life_to_mana {
            let moved = part(self.max_life - now.life, 40);
            gear.life -= moved;
            gear.mana += moved;
        }
        gear
    }

    /// The current value of `stat`: stat points plus items, at least 0.
    pub fn stat(&self, stat: Stat) -> i32 {
        (self.stats[stat.index()] + self.gear.bonuses.stats[stat.index()]).max(0)
    }

    /// The value of `stat` without items.
    pub fn base_stat(&self, stat: Stat) -> i32 {
        self.stats[stat.index()]
    }

    /// True if the hero's stats reach what `item` needs.
    pub fn can_use(&self, item: &Item) -> bool {
        self.stat(Stat::Strength) >= item.needs.strength
            && self.stat(Stat::Magic) >= item.needs.magic
            && self.stat(Stat::Dexterity) >= item.needs.dexterity
    }

    /// True if a stat point can go into `stat`.
    pub fn can_raise(&self, stat: Stat) -> bool {
        self.stat_points > 0 && self.base_stat(stat) < self.class.max[stat.index()]
    }

    /// Spends a stat point on `stat`. Vitality also raises life (current
    /// and maximum), magic raises mana. Returns false if not possible.
    pub fn raise(&mut self, stat: Stat) -> bool {
        if !self.can_raise(stat) {
            return false;
        }
        self.stat_points -= 1;
        self.add_to_stat(stat);
        true
    }

    /// One more point of `stat` for good (a stat point or an elixir).
    /// Vitality also raises life (current and maximum), magic raises mana.
    fn add_to_stat(&mut self, stat: Stat) {
        self.change_base_stat(stat, 1);
    }

    /// Changes the base value of `stat` by `amount`, kept between 0 and the
    /// class's highest (shrines, fountains, elixirs). Vitality moves life
    /// with it and magic moves mana, at the class's rate per point.
    pub fn change_base_stat(&mut self, stat: Stat, amount: i32) {
        let base = self.stats[stat.index()];
        let amount = amount.clamp(-base, self.class.max[stat.index()] - base);
        self.stats[stat.index()] += amount;
        match stat {
            Stat::Vitality => {
                let more = amount * self.class.life[2];
                self.life += more;
                self.max_life += more;
            }
            Stat::Magic => {
                let more = amount * self.class.mana[2];
                self.mana += more;
                self.max_mana += more;
            }
            Stat::Strength | Stat::Dexterity => {}
        }
        // A changed stat can bring an item's needs within reach, or out.
        self.update_gear();
    }

    /// Drinks `item` if it's a potion or elixir (see "Potions and elixirs"
    /// in `docs/mechanics/items.md`). Returns false, changing nothing, for
    /// anything else, for an elixir whose stat is already at the class's
    /// highest, and for a dead hero.
    pub fn drink(&mut self, item: &Item, rng: &mut Rng) -> bool {
        let Some(misc) = item.data().misc.filter(|m| m.is_potion()) else {
            return false;
        };
        if self.is_dead() {
            return false;
        }
        let elixir = match misc {
            Misc::ElixirOfStrength => Some(Stat::Strength),
            Misc::ElixirOfMagic => Some(Stat::Magic),
            Misc::ElixirOfDexterity => Some(Stat::Dexterity),
            Misc::ElixirOfVitality => Some(Stat::Vitality),
            _ => None,
        };
        if let Some(stat) = elixir {
            if self.base_stat(stat) >= self.class.max[stat.index()] {
                return false;
            }
            self.add_to_stat(stat);
            return true;
        }
        let class = self.class.class;
        let heal = |max: i32, potion: Potion, rng: &mut Rng| {
            let amount = max / 8 + rnd(rng, max / 4);
            match (class, potion) {
                (Class::Warrior, Potion::Life) | (Class::Sorcerer, Potion::Mana) => amount * 2,
                (Class::Rogue | Class::Monk, _) => amount + amount / 2,
                _ => amount,
            }
        };
        let (life, mana) = match misc {
            Misc::Healing => (Some(false), None),
            Misc::FullHealing => (Some(true), None),
            Misc::Mana => (None, Some(false)),
            Misc::FullMana => (None, Some(true)),
            Misc::Rejuvenation => (Some(false), Some(false)),
            _ => (Some(true), Some(true)), // full rejuvenation
        };
        if let Some(full) = life {
            let more = if full {
                self.max_life
            } else {
                heal(self.max_life, Potion::Life, rng)
            };
            self.life = (self.life + more).min(self.max_life);
        }
        if let Some(full) = mana {
            let more = if full {
                self.max_mana
            } else {
                heal(self.max_mana, Potion::Mana, rng)
            };
            self.mana = (self.mana + more).min(self.max_mana);
        }
        true
    }

    /// Drinks what's in belt slot `slot` (0–7). Returns false if the slot
    /// is empty or holds something that can't be drunk now (it stays).
    pub fn drink_from_belt(&mut self, slot: usize, rng: &mut Rng) -> bool {
        let Some(item) = self.inventory.belt(slot).cloned() else {
            return false;
        };
        if !self.drink(&item, rng) {
            return false;
        }
        self.inventory.take_from_belt(slot);
        true
    }

    /// The first belt slot holding a potion of `misc`, for the "drink a
    /// healing / mana potion" keys.
    pub fn belt_slot_with(&self, wanted: impl Fn(Misc) -> bool) -> Option<usize> {
        (0..crate::inventory::BELT_SIZE).find(|&s| {
            self.inventory
                .belt(s)
                .and_then(|i| i.data().misc)
                .is_some_and(&wanted)
        })
    }

    /// Armor class: the worn items' armor + dexterity ÷ 5.
    pub fn armor(&self) -> i32 {
        self.gear.armor + self.stat(Stat::Dexterity) / 5
    }

    /// Melee chance to hit before the target's armor.
    pub fn melee_to_hit(&self) -> i32 {
        BASE_HIT_CHANCE
            + self.stat(Stat::Dexterity) / 2
            + self.level
            + self.class.melee_bonus
            + self.gear.bonuses.to_hit
    }

    /// Chance to block (in %), before the attacker's level is taken off.
    /// `with_level`: melee blocks also get 2 per character level, arrows
    /// don't. Zero without a shield (for most).
    pub fn block_chance(&self, with_level: bool) -> i32 {
        if !self.gear.can_block {
            return 0;
        }
        let level = if with_level { 2 * self.level } else { 0 };
        self.stat(Stat::Dexterity) + self.class.block_bonus + level
    }

    /// Bow chance to hit before the target's armor and the distance.
    pub fn ranged_to_hit(&self) -> i32 {
        BASE_HIT_CHANCE
            + self.stat(Stat::Dexterity)
            + self.level
            + self.class.ranged_bonus
            + self.gear.bonuses.to_hit
    }

    /// Spell chance to hit before the target's level and the distance.
    pub fn magic_to_hit(&self) -> i32 {
        BASE_HIT_CHANCE + self.stat(Stat::Magic) + self.class.magic_bonus
    }

    /// Damage added to every melee hit: level × strength ÷ 100, or level ×
    /// (strength + dexterity) ÷ 200 for the Rogue and ÷ 150 for the Monk, who
    /// gets half with something else than a staff.
    pub fn damage_bonus(&self) -> i32 {
        let strength = self.stat(Stat::Strength);
        let bonus = match self.class.damage_from_dexterity {
            Some(part) => self.level * (strength + self.stat(Stat::Dexterity)) / part,
            None => self.level * strength / 100,
        };
        bonus / if self.gear.clumsy { 2 } else { 1 }
    }

    /// Chance to hit with what's in hand, as the character panel shows it:
    /// the bow's with a bow, the melee one otherwise.
    pub fn shown_to_hit(&self) -> i32 {
        if self.gear.weapon_look == WeaponLook::Bow {
            self.ranged_to_hit()
        } else {
            self.melee_to_hit()
        }
    }

    /// Lowest and highest damage of a hit, as the character panel shows it:
    /// with the items' bonuses and the hero's own, of which only the Rogue
    /// gets more than half with a bow.
    pub fn shown_damage(&self) -> (i32, i32) {
        let bonuses = &self.gear.bonuses;
        let halved = self.gear.weapon_look == WeaponLook::Bow && self.class.class != Class::Rogue;
        let own = self.damage_bonus() / if halved { 2 } else { 1 };
        let shown =
            |base: i32| base + base * bonuses.damage_percent / 100 + bonuses.damage_added + own;
        (shown(self.gear.damage.0), shown(self.gear.damage.1))
    }

    /// Stat points that can still be spent: no more than there is room for
    /// below the class's highest stats.
    pub fn points_to_spend(&self) -> i32 {
        let room = (self.class.max.iter().zip(self.stats)).map(|(max, now)| (max - now).max(0));
        self.stat_points.min(room.sum())
    }

    /// Life in whole points (what the player sees).
    pub fn life_points(&self) -> i32 {
        self.life / POINT
    }

    /// True once life has run out.
    pub fn is_dead(&self) -> bool {
        self.life / POINT <= 0
    }

    /// Takes `damage` (64ths) of life, unless the hero is immortal. Returns
    /// true if this killed them.
    pub fn take_damage(&mut self, damage: i32) -> bool {
        if self.immortal {
            return false;
        }
        let was_alive = !self.is_dead();
        self.life = (self.life - damage).min(self.max_life);
        was_alive && self.is_dead()
    }

    /// Refills life and mana.
    pub fn heal_fully(&mut self) {
        self.life = self.max_life;
        self.mana = self.max_mana;
    }

    /// Takes one point of maximum life (Black Death's touch), as long as
    /// more than one point is left.
    pub fn drain_max_life(&mut self) {
        if self.max_life > POINT {
            self.max_life -= POINT;
            self.life = self.life.min(self.max_life);
        }
    }

    /// Experience needed for the next level (`None` at the highest level).
    pub fn next_level_exp(&self) -> Option<u32> {
        (self.level < MAX_LEVEL).then(|| EXP_TABLE[self.level as usize])
    }

    /// How far the hero is from this level to the next, 0 to 1 (1 at the
    /// highest level).
    pub fn level_progress(&self) -> f32 {
        let Some(next) = self.next_level_exp() else {
            return 1.0;
        };
        let start = EXP_TABLE[self.level as usize - 1];
        self.exp.saturating_sub(start) as f32 / (next - start) as f32
    }

    /// Experience for killing a level `monster_level` monster worth
    /// `monster_exp`: more for tougher monsters, less for weaker ones.
    pub fn exp_for_kill(&self, monster_level: i32, monster_exp: i32) -> u32 {
        // exp × (1 + (monster level − character level) ÷ 10), rounded down.
        let scaled = monster_exp as f64 * (1.0 + f64::from(monster_level - self.level) / 10.0);
        scaled.max(0.0) as u32
    }

    /// Adds experience for a kill and goes up as many levels as it reaches.
    /// Returns the number of new levels.
    pub fn gain_exp(&mut self, monster_level: i32, monster_exp: i32) -> i32 {
        if self.is_dead() {
            return 0;
        }
        let exp = self.exp_for_kill(monster_level, monster_exp);
        // Rested at Ogden's: a tenth more.
        let exp = if self.rested_ticks > 0 {
            exp + exp / 10
        } else {
            exp
        };
        self.add_exp(exp)
    }

    /// Adds `amount` experience, levelling up as far as it reaches (never
    /// past the last level). Returns the levels gained.
    pub fn add_exp(&mut self, amount: u32) -> i32 {
        if self.level >= MAX_LEVEL {
            return 0;
        }
        let top = EXP_TABLE[MAX_LEVEL as usize - 1];
        self.exp = (self.exp + amount).min(top);
        let mut gained = 0;
        while let Some(next) = self.next_level_exp() {
            if self.exp < next {
                break;
            }
            self.level_up();
            gained += 1;
        }
        gained
    }

    /// Goes up to `level` at once (for trying things out), with the stat
    /// points spread evenly.
    pub fn rise_to(&mut self, level: i32) {
        while self.level < level
            && let Some(exp) = self.next_level_exp()
        {
            self.exp = exp;
            self.level_up();
        }
        while Stat::ALL.map(|stat| self.raise(stat)).contains(&true) {}
        self.heal_fully();
    }

    /// One level up: stat points, more life and mana, both refilled.
    fn level_up(&mut self) {
        self.level += 1;
        // Not more points than the stats have room left for.
        let room: i32 = Stat::ALL
            .iter()
            .map(|&s| self.class.max[s.index()] - self.stat(s))
            .sum();
        if room < POINTS_PER_LEVEL {
            self.stat_points = room;
        } else {
            self.stat_points += POINTS_PER_LEVEL;
        }
        self.max_life += self.class.life[1];
        self.max_mana += self.class.mana[1];
        // The Monk gets better with his hands and at dodging.
        self.update_gear();
        self.heal_fully();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_monk_fights_best_with_little() {
        let mut monk = Character::starting(Class::Monk);
        monk.rise_to(20);
        let wear = |monk: &mut Character, id: &str, slot: BodySlot| {
            let mut item = Item::known(item_data::base(id), &mut Rng::new(1));
            item.needs = Default::default();
            let _ = monk.inventory.wear(item, slot).unwrap();
            monk.update_gear();
        };
        // With his staff.
        let dodging = 2 * 20;
        assert!(monk.gear.can_block && !monk.gear.shield && !monk.gear.clumsy);
        assert!(monk.gear.bonuses.fast_block);
        assert_eq!(monk.gear.armor, dodging);
        let full = monk.damage_bonus();
        // With bare hands.
        monk.inventory.take_from_body(BodySlot::LeftHand);
        monk.update_gear();
        assert!(monk.gear.can_block && !monk.gear.bonuses.fast_block);
        assert_eq!((monk.gear.damage, monk.damage_bonus()), ((10, 20), full));
        wear(&mut monk, "short_sword", BodySlot::LeftHand);
        assert!(monk.gear.can_block);
        assert_eq!(monk.damage_bonus(), full / 2);
        wear(&mut monk, "short_bow", BodySlot::LeftHand);
        assert!(!monk.gear.can_block);
        wear(&mut monk, "chain_mail", BodySlot::Chest);
        let mail = monk.inventory.body(BodySlot::Chest).unwrap().armor;
        assert_eq!(monk.gear.armor, mail + 20 / 2);
        assert_eq!(Class::playable(false).len(), 3);
    }

    #[test]
    fn an_immortal_hero_loses_no_life() {
        let mut w = Character::warrior();
        w.immortal = true;
        assert!(!w.take_damage(100_000 * POINT));
        assert_eq!(w.life, w.max_life);
        w.immortal = false;
        assert!(w.take_damage(100_000 * POINT));
    }

    #[test]
    fn rising_to_a_level_spends_the_stat_points() {
        let mut w = Character::warrior();
        let before = w.clone();
        w.rise_to(30);
        assert_eq!((w.level, w.stat_points), (30, 0));
        assert_eq!(w.exp, EXP_TABLE[29]);
        assert_eq!(w.level_progress(), 0.0);
        w.exp = (EXP_TABLE[29] + EXP_TABLE[30]) / 2;
        assert!((w.level_progress() - 0.5).abs() < 0.001);
        assert_eq!(w.life, w.max_life);
        for stat in Stat::ALL {
            assert!(w.stat(stat) >= before.stat(stat) + 20, "{stat:?}");
        }
        // There is no level above the highest, and no way back.
        w.rise_to(99);
        assert_eq!(w.level, MAX_LEVEL);
        w.rise_to(1);
        assert_eq!(w.level, MAX_LEVEL);
    }

    #[test]
    fn potions_heal_and_elixirs_raise_a_stat() {
        let known = |id: &str| Item::known(item_data::base(id), &mut Rng::new(1));
        let mut rng = Rng::new(5);
        let mut w = Character::warrior();
        let max = w.max_life;
        w.take_damage(max / 2);
        let before = w.life;
        assert!(
            w.drink_from_belt(0, &mut rng),
            "the starting belt has healing potions"
        );
        let healed = w.life - before;
        // Warriors heal double: 2 × (max / 8 + 0 … max / 4 − 1).
        assert!(
            healed >= 2 * (max / 8) && healed < 2 * (max / 8 + max / 4),
            "{healed}"
        );
        assert!(w.inventory.belt(0).is_none(), "the potion is gone");
        assert!(!w.drink_from_belt(0, &mut rng), "an empty slot");
        // Only the same kind comes from the pack into the empty slot.
        let healing = known("potion_of_healing");
        w.inventory.refill_belt(0, healing.base);
        assert!(w.inventory.belt(0).is_none(), "none in the pack");
        for id in ["potion_of_mana", "potion_of_healing"] {
            assert!(w.inventory.auto_place(known(id)).is_ok());
        }
        let packed = w.inventory.grid().len();
        w.inventory.refill_belt(0, healing.base);
        assert_eq!(w.inventory.belt(0).map(|i| i.base), Some(healing.base));
        assert_eq!(w.inventory.grid().len(), packed - 1);
        w.inventory.refill_belt(0, known("potion_of_mana").base);
        assert_eq!(w.inventory.grid().len(), packed - 1, "a full slot stays");
        w.inventory.take_from_belt(0);
        w.take_damage(max / 2);
        assert!(w.drink(&known("potion_of_full_healing"), &mut rng));
        assert_eq!(w.life, w.max_life);

        let vitality = w.stat(Stat::Vitality);
        assert!(w.drink(&known("elixir_of_vitality"), &mut rng));
        assert_eq!(w.stat(Stat::Vitality), vitality + 1);
        assert_eq!(w.max_life, max + 2 * POINT, "vitality raises life");
        assert!(!w.drink(&known("short_sword"), &mut rng), "not a potion");
        assert_eq!(w.belt_slot_with(|m| m == Misc::Healing), Some(1));
        // The dead don't drink: the potion stays.
        assert!(w.take_damage(w.life));
        assert!(!w.drink_from_belt(1, &mut rng) && w.is_dead());
        assert_eq!(w.belt_slot_with(|m| m == Misc::Healing), Some(1));
    }

    #[test]
    fn a_new_warrior_has_the_original_numbers() {
        let w = Character::warrior();
        assert_eq!(w.life_points(), 70);
        assert_eq!(w.max_mana / POINT, 10);
        assert_eq!(w.armor(), 3 + 20 / 5);
        assert_eq!(w.melee_to_hit(), 50 + 10 + 1 + 20);
        assert_eq!(w.block_chance(true), 20 + 30 + 2);
        assert_eq!(w.block_chance(false), 50);
        assert_eq!(w.damage_bonus(), 0);
        assert_eq!(w.next_level_exp(), Some(2000));
        assert_eq!(w.level_progress(), 0.0);
    }

    #[test]
    fn the_panel_shows_the_damage_and_hit_chance_of_the_weapon_in_hand() {
        let mut w = Character::warrior();
        w.level = 20;
        w.stats[Stat::Strength.index()] = 100;
        w.gear.damage = (4, 10);
        w.gear.bonuses.damage_percent = 50;
        w.gear.bonuses.damage_added = 3;
        let own = 20;
        assert_eq!(w.damage_bonus(), own);
        assert_eq!(w.shown_damage(), (4 + 2 + 3 + own, 10 + 5 + 3 + own));
        assert_eq!(w.shown_to_hit(), w.melee_to_hit());
        w.gear.weapon_look = WeaponLook::Bow;
        assert_eq!(w.shown_damage().0, 4 + 2 + 3 + own / 2);
        assert_eq!(w.shown_to_hit(), w.ranged_to_hit());
    }

    #[test]
    fn points_to_spend_stop_at_the_highest_stats() {
        let mut w = Character::warrior();
        w.stat_points = 5;
        assert_eq!(w.points_to_spend(), 5);
        w.stats = w.class.max;
        w.stats[Stat::Magic.index()] -= 2;
        assert_eq!(w.points_to_spend(), 2);
    }

    #[test]
    fn experience_depends_on_the_level_difference() {
        let mut w = Character::warrior();
        assert_eq!(w.exp_for_kill(1, 54), 54);
        assert_eq!(w.exp_for_kill(3, 100), 120);
        w.level = 5;
        assert_eq!(w.exp_for_kill(1, 54), 32, "54 × 0.6");
        w.level = 20;
        assert_eq!(w.exp_for_kill(1, 54), 0, "never negative");
    }

    #[test]
    fn levelling_up_gives_points_life_and_mana() {
        let mut w = Character::warrior();
        w.life = 10 * POINT;
        // Enough for two levels at once (2000 and 4620).
        assert_eq!(w.gain_exp(1, 5000), 2);
        assert_eq!(w.level, 3);
        assert_eq!(w.stat_points, 10);
        assert_eq!(w.max_life / POINT, 74);
        assert_eq!(w.life, w.max_life, "refilled");
        assert_eq!(w.max_mana / POINT, 12);
        // Points go into stats; vitality also adds life.
        assert!(w.raise(Stat::Vitality));
        assert_eq!(w.stat(Stat::Vitality), 26);
        assert_eq!(w.max_life / POINT, 76);
        assert!(w.raise(Stat::Magic));
        assert_eq!(w.max_mana / POINT, 13);
        assert_eq!(w.stat_points, 8);
    }

    #[test]
    fn stats_stop_at_the_class_maximum() {
        let mut w = Character::warrior();
        w.stat_points = 100;
        let mut raised = 0;
        while w.raise(Stat::Magic) {
            raised += 1;
        }
        assert_eq!(raised, 40, "10 → 50");
        assert!(!w.can_raise(Stat::Magic));
        assert!(w.can_raise(Stat::Strength));
    }

    #[test]
    fn damage_kills_once() {
        let mut w = Character::warrior();
        assert!(!w.take_damage(60 * POINT));
        assert!(w.take_damage(10 * POINT + 10));
        assert!(w.is_dead());
        assert!(!w.take_damage(POINT), "already dead");
        assert_eq!(w.gain_exp(1, 54), 0, "the dead don't learn");
        w.drain_max_life();
        assert_eq!(w.max_life, 69 * POINT);
    }
}
