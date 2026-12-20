//! Diablo's item tables: `data/items.ron` (base items, prefixes, suffixes,
//! unique items, item pictures) and `data/spells.ron` (what books, staves
//! and scrolls need to know about spells). See `docs/mechanics/items.md`
//! for what every value means.

use std::sync::OnceLock;

use serde::Deserialize;

/// Our data files, built into the program.
const ITEMS_RON: &str = include_str!("../../../data/items.ron");
const SPELLS_RON: &str = include_str!("../../../data/spells.ron");

/// Frame width of the floor animations (`items\*.cel`).
pub const DROP_ANIMATION_WIDTH: u32 = 96;

/// How many cursor frames come before the item pictures in
/// `data\inv\objcurs.cel` (item picture `n` is frame `n + 11`).
pub const CURSOR_FRAMES_BEFORE_ITEMS: usize = 11;

/// What an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[allow(missing_docs)] // the names say it
pub enum ItemKind {
    Misc,
    Sword,
    Axe,
    Bow,
    Mace,
    Shield,
    LightArmor,
    Helm,
    MediumArmor,
    HeavyArmor,
    Staff,
    Gold,
    Ring,
    Amulet,
}

impl ItemKind {
    /// Body armor (light, medium or heavy).
    pub fn is_body_armor(self) -> bool {
        matches!(
            self,
            ItemKind::LightArmor | ItemKind::MediumArmor | ItemKind::HeavyArmor
        )
    }
}

/// The broad class: who buys it, how it's shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[allow(missing_docs)] // the names say it
pub enum ItemClass {
    Weapon,
    Armor,
    Misc,
    Gold,
    Quest,
}

/// Where an item is worn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
pub enum Equip {
    /// One hand (weapons and shields).
    OneHand,
    /// Both hands (two-handed weapons, bows, staves).
    TwoHand,
    /// Body armor.
    Chest,
    /// Helms and crowns.
    Head,
    /// Rings.
    Finger,
    /// Amulets.
    Neck,
}

/// How often a base item is picked for random drops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
pub enum DropRate {
    /// Never at random (starting gear, quest items, uniques' own bases).
    Never,
    /// Normally.
    #[default]
    Regular,
    /// Twice as often.
    Double,
}

/// What a misc item is, or what using it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[allow(missing_docs)] // the names say it
pub enum Misc {
    Healing,
    FullHealing,
    Mana,
    FullMana,
    ElixirOfStrength,
    ElixirOfMagic,
    ElixirOfDexterity,
    ElixirOfVitality,
    Rejuvenation,
    FullRejuvenation,
    /// A scroll cast where the hero stands.
    Scroll,
    /// A scroll that needs a target.
    TargetedScroll,
    Staff,
    Book,
    Ring,
    Amulet,
    /// A base that exists only for one unique item.
    Unique,
    /// Multiplayer only.
    Ear,
    SpectralElixir,
    /// Hellfire: a stone that lies in wait where it is thrown.
    Rune,
    /// Hellfire: makes one thing of the hero's better.
    Oil(Oil),
    /// Hellfire: one of the oils, whichever the dice say.
    AnyOil,
    /// Hellfire: opens the way to the crypt.
    CathedralMap,
    /// Hellfire: the torn note, whole again.
    Note,
    /// Hellfire: an amulet that makes room for more gold.
    AuricAmulet,
}

/// What Hellfire's oils are good for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
pub enum Oil {
    /// A weapon hits a little more often.
    Accuracy,
    /// A weapon hits more often.
    Mastery,
    /// A weapon can do a point more damage.
    Sharpness,
    /// A weapon does more damage (but not a bow).
    Death,
    /// It needs less of the hero.
    Skill,
    /// Mends a fifth, or makes it last a little longer.
    Blacksmith,
    /// It lasts longer.
    Fortitude,
    /// It never wears out again.
    Permanence,
    /// Armor gets a little better.
    Hardening,
    /// Armor gets better.
    Imperviousness,
}

impl Oil {
    /// All of them in the original's order.
    pub const ALL: [Oil; 10] = [
        Oil::Accuracy,
        Oil::Mastery,
        Oil::Sharpness,
        Oil::Death,
        Oil::Skill,
        Oil::Blacksmith,
        Oil::Fortitude,
        Oil::Permanence,
        Oil::Hardening,
        Oil::Imperviousness,
    ];

    /// Its name, the lowest level it is found at and its price.
    pub fn data(self) -> (&'static str, i32, i32) {
        match self {
            Oil::Accuracy => ("Oil of Accuracy", 1, 500),
            Oil::Mastery => ("Oil of Mastery", 10, 2500),
            Oil::Sharpness => ("Oil of Sharpness", 1, 500),
            Oil::Death => ("Oil of Death", 10, 2500),
            Oil::Skill => ("Oil of Skill", 4, 1500),
            Oil::Blacksmith => ("Blacksmith Oil", 1, 100),
            Oil::Fortitude => ("Oil of Fortitude", 5, 2500),
            Oil::Permanence => ("Oil of Permanence", 17, 15000),
            Oil::Hardening => ("Oil of Hardening", 1, 500),
            Oil::Imperviousness => ("Oil of Imperviousness", 10, 2500),
        }
    }

    /// Does it do anything for weapons, and for armor?
    pub fn is_for(self) -> (bool, bool) {
        match self {
            Oil::Accuracy | Oil::Mastery | Oil::Sharpness | Oil::Death => (true, false),
            Oil::Hardening | Oil::Imperviousness => (false, true),
            _ => (true, true),
        }
    }
}

impl Misc {
    /// Things that cast their spell once and are gone.
    pub fn is_thrown_away(self) -> bool {
        matches!(self, Misc::Scroll | Misc::TargetedScroll | Misc::Rune)
    }

    /// Potions and elixirs (drunk, not cast).
    pub fn is_potion(self) -> bool {
        matches!(
            self,
            Misc::Healing
                | Misc::FullHealing
                | Misc::Mana
                | Misc::FullMana
                | Misc::ElixirOfStrength
                | Misc::ElixirOfMagic
                | Misc::ElixirOfDexterity
                | Misc::ElixirOfVitality
                | Misc::Rejuvenation
                | Misc::FullRejuvenation
                | Misc::SpectralElixir
        )
    }
}

/// Strength, magic and dexterity an item needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, serde::Serialize)]
#[serde(default)]
#[allow(missing_docs)] // the names say it
pub struct Needs {
    pub strength: i32,
    pub magic: i32,
    pub dexterity: i32,
}

/// One row of the base item table.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BaseItem {
    /// Our name for it (`"short_sword"`); copies of the same name end in
    /// `_2`, `_3`.
    pub id: String,
    /// The shown name.
    pub name: String,
    /// Shorter name for magic names that would be too long.
    #[serde(default)]
    pub short_name: Option<String>,
    /// What it is.
    pub kind: ItemKind,
    /// The broad class.
    pub class: ItemClass,
    /// Where it's worn (`None`: not worn).
    #[serde(default)]
    pub equip: Option<Equip>,
    /// Picture number (see [`ItemTables::graphics`]).
    pub graphic: u8,
    /// How often it drops at random.
    #[serde(default)]
    pub drop: DropRate,
    /// Only in Hellfire.
    #[serde(default)]
    pub hellfire: bool,
    /// Which unique items can be made from it (matches
    /// [`UniqueItem::base`]).
    #[serde(default)]
    pub unique_base: Option<String>,
    /// Lowest monster level that drops it.
    #[serde(default)]
    pub min_level: i32,
    /// Maximum durability (0: never wears out).
    #[serde(default)]
    pub durability: i32,
    /// Weapon damage range.
    #[serde(default)]
    pub damage: (i32, i32),
    /// Armor class range (rolled when made).
    #[serde(default)]
    pub armor: (i32, i32),
    /// Stats needed to use it.
    #[serde(default)]
    pub needs: Needs,
    /// Powers the base itself has (only the Undead Crown's base).
    #[serde(default)]
    pub effects: Vec<PowerKind>,
    /// What a misc item is or does.
    #[serde(default)]
    pub misc: Option<Misc>,
    /// The spell of a scroll, staff or book (id from `data/spells.ron`).
    #[serde(default)]
    pub spell: Option<String>,
    /// Can be used (drunk, read) from the inventory or belt.
    #[serde(default)]
    pub usable: bool,
    /// Price in gold.
    #[serde(default)]
    pub value: i32,
}

impl BaseItem {
    /// The short name if there is one, else the name.
    pub fn short_or_full_name(&self) -> &str {
        self.short_name.as_deref().unwrap_or(&self.name)
    }
}

/// What a prefix, suffix or unique item does. The `…Curse` kinds take away
/// what the plain kind gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum PowerKind {
    /// + chance to hit.
    ToHit,
    /// − chance to hit.
    ToHitCurse,
    /// + weapon damage in percent.
    DamagePercent,
    /// − weapon damage in percent.
    DamagePercentCurse,
    /// + damage % and a to-hit bonus by tier.
    ToHitAndDamagePercent,
    /// − damage % and a to-hit malus by tier.
    ToHitAndDamagePercentCurse,
    /// + armor class in percent.
    ArmorPercent,
    /// − armor class in percent.
    ArmorPercentCurse,
    /// + fire resistance.
    FireResist,
    /// + lightning resistance.
    LightningResist,
    /// + magic resistance.
    MagicResist,
    /// + all resistances.
    AllResists,
    /// + spell levels.
    SpellLevels,
    /// Staff charges multiplied by the first number.
    Charges,
    /// Melee hits add fire damage.
    FireDamage,
    /// Melee hits add lightning damage.
    LightningDamage,
    /// + strength.
    Strength,
    /// − strength.
    StrengthCurse,
    /// + magic.
    Magic,
    /// − magic.
    MagicCurse,
    /// + dexterity.
    Dexterity,
    /// − dexterity.
    DexterityCurse,
    /// + vitality.
    Vitality,
    /// − vitality.
    VitalityCurse,
    /// + all four stats.
    AllAttributes,
    /// − all four stats.
    AllAttributesCurse,
    /// The hero takes more damage from each hit.
    DamageTakenCurse,
    /// The hero takes less damage from each hit.
    DamageTaken,
    /// + life.
    Life,
    /// − life.
    LifeCurse,
    /// + mana.
    Mana,
    /// − mana.
    ManaCurse,
    /// + maximum durability in percent.
    Durability,
    /// − maximum durability in percent.
    DurabilityCurse,
    /// Never wears out.
    Indestructible,
    /// Light radius + first number × 10%.
    LightRadius,
    /// Light radius − first number × 10%.
    LightRadiusCurse,
    /// Fire arrows with that damage range.
    FireArrows,
    /// Lightning arrows with that damage range.
    LightningArrows,
    /// The item's picture becomes the first number.
    Graphic,
    /// Attackers who hit the hero in melee take 1–3 damage.
    Thorns,
    /// The hero has no mana.
    NoMana,
    /// Traps do half damage.
    HalfTrapDamage,
    /// Hit monsters are knocked back.
    Knockback,
    /// 3% or 5% of damage done comes back as mana.
    StealMana,
    /// 3% or 5% of damage done comes back as life.
    StealLife,
    /// + chance to hit (ignores some armor).
    ArmorPiercing,
    /// Attack speed 1 (quick) to 4 (fastest).
    FastAttack,
    /// Hit recovery speed 1 (fast) to 3 (fastest).
    FastHitRecovery,
    /// Faster block.
    FastBlock,
    /// + flat damage to each hit.
    DamageAdded,
    /// Arrows fly at random speeds.
    RandomArrowSpeed,
    /// The weapon's damage becomes that range.
    SetDamage,
    /// Maximum durability becomes the first number.
    SetDurability,
    /// No strength needed.
    NoStrengthNeeded,
    /// A spell (number in `data/spells.ron` order, from 1) with that many
    /// charges.
    Spell,
    /// A two-handed weapon that needs only one hand.
    OneHanded,
    /// Triple damage against demons.
    TripleDamageVsDemons,
    /// All resistances become 0.
    ZeroResists,
    /// The hero slowly loses life.
    DrainLife,
    /// A random part of the damage done comes back as life.
    RandomStealLife,
    /// The item's armor class becomes the rolled value.
    SetArmor,
    /// The item's armor class goes down by the rolled value.
    ArmorCurse,
    // From here on they are only in Hellfire.
    /// − fire resistance.
    FireResistCurse,
    /// − lightning resistance.
    LightningResistCurse,
    /// − magic resistance.
    MagicResistCurse,
    /// Each hit does from nothing to six times the damage.
    RandomDamage,
    /// Far more damage, but it breaks sooner.
    Crystalline,
    /// More damage and to hit; now and then a monster that is hit becomes
    /// two.
    Doubles,
    /// Now and then a hit does triple damage.
    Devastation,
    /// Much more damage, but less with every hit.
    Decay,
    /// Double damage, and the hero is hurt by each hit too.
    Peril,
    /// Three arrows at once.
    MoreArrows,
    /// Arrows that are balls of fire of that damage.
    FireballArrows,
    /// Arrows that are bolts of lightning of that damage.
    LightningBoltArrows,
    /// Each hit sends out charged bolts of that damage.
    ChargedBoltHits,
    /// 20 armor more against the undead.
    ArmorVsUndead,
    /// 40 armor more against demons.
    ArmorVsDemons,
    /// Half of the hero's mana becomes life.
    ManaToLife,
    /// 40% of the hero's life becomes mana.
    LifeToMana,
}

/// A power with its range, as in the tables: `(kind, low, high)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(from = "(PowerKind, i32, i32)")]
pub struct Power {
    /// What it does.
    pub kind: PowerKind,
    /// Lowest value (or the only number some kinds use).
    pub low: i32,
    /// Highest value.
    pub high: i32,
}

impl From<(PowerKind, i32, i32)> for Power {
    fn from((kind, low, high): (PowerKind, i32, i32)) -> Power {
        Power { kind, low, high }
    }
}

/// Which item kinds a prefix or suffix can go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[allow(missing_docs)] // the names say it
pub enum AffixTarget {
    Weapon,
    Bow,
    Staff,
    Armor,
    Shield,
    /// Rings and amulets.
    Jewelry,
}

/// Blessing, curse or neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
pub enum Alignment {
    /// Neither.
    #[default]
    Any,
    /// A blessing: no cursed suffix goes with it.
    Good,
    /// A curse: no blessed suffix goes with it.
    Evil,
}

/// One prefix or suffix.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Affix {
    /// The word in the item's name.
    pub name: String,
    /// What it does.
    pub power: Power,
    /// Lowest magic level it appears on.
    pub level: i32,
    /// The item kinds it can go on.
    pub on: Vec<AffixTarget>,
    /// Blessing, curse or neither.
    #[serde(default)]
    pub alignment: Alignment,
    /// Only in Hellfire.
    #[serde(default)]
    pub hellfire: bool,
    /// In Hellfire staves can have it too.
    #[serde(default)]
    pub hellfire_staff: bool,
    /// Counts twice when picking.
    #[serde(default)]
    pub double: bool,
    /// Allowed on "good only" items.
    #[serde(default)]
    pub good: bool,
    /// Gold added to the price, scaled by the rolled value.
    #[serde(default)]
    pub price: (i32, i32),
    /// Price multiplier.
    pub multiplier: i32,
}

impl Affix {
    /// Can it go on `target`, in Hellfire or in Diablo?
    pub fn fits(&self, target: AffixTarget, hellfire: bool) -> bool {
        let staff = target == AffixTarget::Staff && self.hellfire_staff;
        (hellfire || !self.hellfire) && (self.on.contains(&target) || hellfire && staff)
    }
}

/// One unique item.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UniqueItem {
    /// Its name.
    pub name: String,
    /// The base items it can come from ([`BaseItem::unique_base`]).
    pub base: String,
    /// Lowest magic level.
    pub level: i32,
    /// Fixed price.
    pub value: i32,
    /// Only in Hellfire.
    #[serde(default)]
    pub hellfire: bool,
    /// Our own (Emberfall): dropped only on Torment and Inferno, never made
    /// in the usual way.
    #[serde(default)]
    pub ember: bool,
    /// Its powers.
    pub powers: Vec<Power>,
}

/// How many item pictures Diablo has; the others are Hellfire's.
pub const DIABLO_PICTURES: usize = 168;

/// An item picture: its size in inventory cells and its floor animation.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(from = "(u8, u8, Option<String>)")]
pub struct Graphic {
    /// Width in cells (1 or 2).
    pub width: u8,
    /// Height in cells (1 to 3).
    pub height: u8,
    /// Floor animation file name (`None`: it never lies on the floor).
    pub drop: Option<String>,
}

impl From<(u8, u8, Option<String>)> for Graphic {
    fn from((width, height, drop): (u8, u8, Option<String>)) -> Graphic {
        Graphic {
            width,
            height,
            drop,
        }
    }
}

/// A floor animation: `items\<file>.cel`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DropAnimation {
    /// Only in Hellfire.
    #[serde(default)]
    pub hellfire: bool,
    /// File name without folder and extension.
    pub file: String,
    /// Frames it plays.
    pub frames: u32,
}

impl DropAnimation {
    /// The path in the MPQ.
    pub fn path(&self) -> String {
        format!("items\\{}.cel", self.file)
    }
}

/// All of `data/items.ron`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ItemTables {
    /// Floor animations.
    pub drop_animations: Vec<DropAnimation>,
    /// Item pictures, by picture number.
    pub graphics: Vec<Graphic>,
    /// Base items.
    pub bases: Vec<BaseItem>,
    /// Prefixes.
    pub prefixes: Vec<Affix>,
    /// Suffixes.
    pub suffixes: Vec<Affix>,
    /// Unique items.
    pub uniques: Vec<UniqueItem>,
}

impl ItemTables {
    /// The base item called `id`, by index.
    pub fn base_index(&self, id: &str) -> Option<usize> {
        self.bases.iter().position(|b| b.id == id)
    }

    /// The floor animation of picture `graphic`, by index into
    /// [`ItemTables::drop_animations`].
    pub fn drop_animation(&self, graphic: u8) -> Option<usize> {
        let file = self.graphics.get(graphic as usize)?.drop.as_deref()?;
        self.drop_animations.iter().position(|a| a.file == file)
    }
}

/// The item tables, read once.
pub fn item_tables() -> &'static ItemTables {
    static TABLES: OnceLock<ItemTables> = OnceLock::new();
    TABLES.get_or_init(|| ron::from_str(ITEMS_RON).expect("data/items.ron is checked by tests"))
}

/// The id of a base item in the table.
pub type ItemId = &'static str;

/// The base item called `id`, by index. Panics if there's none: the ids
/// the code uses are checked by tests.
pub fn base(id: &str) -> usize {
    item_tables()
        .base_index(id)
        .unwrap_or_else(|| panic!("no base item {id}"))
}

/// Which kind of magic a spell is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[allow(missing_docs)] // the names say it
pub enum School {
    Fire,
    Lightning,
    Magic,
}

/// One row of `data/spells.ron`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SpellData {
    /// Our name for it (`"firebolt"`).
    pub id: String,
    /// The shown name.
    pub name: String,
    /// Fire, lightning or magic.
    pub school: School,
    /// Mana cost at spell level 1.
    pub mana: i32,
    /// Lowest item level for a book of it (`None`: no books).
    #[serde(default)]
    pub book_level: Option<i32>,
    /// The same in Hellfire, for those that have no books in Diablo.
    #[serde(default)]
    pub hellfire_book_level: Option<i32>,
    /// Lowest item level for a staff of it (`None`: no staves).
    #[serde(default)]
    pub staff_level: Option<i32>,
    /// Magic needed to learn it from a book or use it from a staff.
    pub magic_needed: i32,
    /// Price of a book.
    pub book_price: i32,
    /// Price of one staff charge.
    pub charge_price: i32,
    /// Charges a staff of it gets.
    pub charges: (i32, i32),
    /// Mana cost change per spell level.
    pub mana_per_level: i32,
    /// Lowest mana cost.
    pub min_mana: i32,
    /// Needs a target.
    #[serde(default)]
    pub targeted: bool,
    /// Can be cast in town.
    #[serde(default)]
    pub in_town: bool,
}

impl SpellData {
    /// Lowest item level for a book of it in that game.
    pub fn book_level_in(&self, hellfire: bool) -> Option<i32> {
        let more = self.hellfire_book_level.filter(|_| hellfire);
        self.book_level.or(more)
    }
}

/// The spell table, read once. Spell number `n` (as in the original
/// tables, from 1) is `spells()[n - 1]`.
pub fn spells() -> &'static [SpellData] {
    static SPELLS: OnceLock<Vec<SpellData>> = OnceLock::new();
    SPELLS.get_or_init(|| ron::from_str(SPELLS_RON).expect("data/spells.ron is checked by tests"))
}

/// The spell called `id`, by index into [`spells`].
pub fn spell_index(id: &str) -> Option<usize> {
    spells().iter().position(|s| s.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn the_tables_read_and_ids_are_unique() {
        let t = item_tables();
        assert_eq!(t.bases.len(), 167);
        assert_eq!(t.prefixes.len(), 86);
        assert_eq!(t.suffixes.len(), 98);
        // 110 of the original and Hellfire, and 8 of our own.
        assert_eq!(t.uniques.len(), 118);
        assert_eq!(t.uniques.iter().filter(|u| u.ember).count(), 8);
        // Who has found which unique is kept in 128 bits.
        assert!(t.uniques.len() <= 128);
        assert_eq!(t.graphics.len(), DIABLO_PICTURES + 61);
        assert_eq!(t.drop_animations.len(), 43);
        assert_eq!(spells().len(), 51);
        let ids: HashSet<_> = t.bases.iter().map(|b| &b.id).collect();
        assert_eq!(ids.len(), t.bases.len());
        let spell_ids: HashSet<_> = spells().iter().map(|s| &s.id).collect();
        assert_eq!(spell_ids.len(), spells().len());
    }

    #[test]
    fn references_between_the_tables_hold() {
        let t = item_tables();
        for b in &t.bases {
            assert!(t.drop_animation(b.graphic).is_some(), "{}: picture", b.id);
            if let Some(spell) = &b.spell {
                assert!(spell_index(spell).is_some(), "{}: spell {spell}", b.id);
            }
        }
        let unique_bases: HashSet<_> = t
            .bases
            .iter()
            .filter_map(|b| b.unique_base.as_ref())
            .collect();
        for u in &t.uniques {
            assert!(
                unique_bases.contains(&u.base),
                "{}: base {}",
                u.name,
                u.base
            );
            for p in &u.powers {
                match p.kind {
                    PowerKind::Graphic => {
                        assert!(
                            t.drop_animation(p.low as u8).is_some(),
                            "{}: picture",
                            u.name
                        )
                    }
                    PowerKind::Spell => assert!(p.low >= 1 && p.low as usize <= spells().len()),
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn spot_checks_against_the_original_values() {
        let t = item_tables();
        let sword = &t.bases[base("short_sword")];
        assert_eq!(sword.drop, DropRate::Never);
        assert_eq!(
            (sword.damage, sword.durability, sword.value),
            ((2, 6), 20, 50)
        );
        assert_eq!(sword.needs.strength, 18);
        let dropped = &t.bases[base("short_sword_2")];
        assert_eq!((dropped.drop, dropped.value), (DropRate::Regular, 120));
        let potion = &t.bases[base("potion_of_healing")];
        assert_eq!((potion.misc, potion.usable), (Some(Misc::Healing), true));
        assert_eq!(t.graphics[potion.graphic as usize].width, 1);
        let plate = &t.bases[base("full_plate_mail")];
        assert_eq!((plate.kind, plate.armor), (ItemKind::HeavyArmor, (60, 75)));
        let g = &t.graphics[plate.graphic as usize];
        assert_eq!((g.width, g.height), (2, 3));
        let kings = t.prefixes.iter().find(|p| p.name == "King's").unwrap();
        assert_eq!(kings.power.kind, PowerKind::ToHitAndDamagePercent);
        let whale = t.suffixes.iter().find(|s| s.name == "the whale").unwrap();
        assert_eq!(whale.power, Power::from((PowerKind::Life, 81, 100)));
        // Diablo's own meaning of armor piercing's numbers (1 << 2, 3 << 2).
        let engagement = t
            .uniques
            .iter()
            .find(|u| u.name == "Ring of Engagement")
            .unwrap();
        assert!(
            engagement
                .powers
                .contains(&Power::from((PowerKind::ArmorPiercing, 4, 12)))
        );
        // Staves can't get these prefixes in Diablo.
        assert!(!t.prefixes[12].fits(AffixTarget::Staff, false));
        assert!(t.prefixes[12].fits(AffixTarget::Staff, true));
        assert!(!t.prefixes[83].fits(AffixTarget::Weapon, false));
        // Nothing of Diablo's needs what only Hellfire has.
        for base in t.bases.iter().filter(|b| !b.hellfire) {
            assert!(usize::from(base.graphic) < DIABLO_PICTURES, "{}", base.id);
            let spell = base.spell.as_deref().and_then(spell_index);
            assert!(spell.is_none_or(|s| s < crate::spell::Spell::IN_DIABLO));
        }
        let fireball = &spells()[spell_index("fireball").unwrap()];
        assert_eq!(
            (fireball.book_level, fireball.staff_level),
            (Some(8), Some(7))
        );
        assert_eq!(spells()[spell_index("nova").unwrap()].book_level, None);
    }
}
