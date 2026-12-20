//! Items: what one item is, and how it's made (base values, magic level,
//! unique items, prefixes and suffixes, staff spells, price, durability,
//! gold). The rules are in `docs/mechanics/items.md`; the tables in
//! [`crate::item_data`].

use crate::difficulty::Difficulty;
use crate::item_data::{
    Affix, AffixTarget, Alignment, BaseItem, Equip, ItemClass, ItemKind, Misc, Needs, Oil, Power,
    PowerKind, SpellData, base, item_tables, spell_index, spells,
};
use crate::origin::{self, Origin};
use crate::rng::{Dice, Rng};
use crate::save::{is_default, names};
use crate::spell::Spell;

/// The most gold in one pile.
pub const MAX_GOLD: i32 = 5000;
/// Durability of items that never wear out.
pub const INDESTRUCTIBLE: i32 = 255;
/// Charges of the staff a Sorcerer begins with, in Diablo and in Hellfire.
const FIRST_CHARGES: [i32; 2] = [40, 18];
/// Gold piles up to this many show the small heap.
const SMALL_GOLD: i32 = 1000;
/// Gold piles from this many show the large heap.
const LARGE_GOLD: i32 = 2500;
/// Pictures of the small, medium and large gold heap.
const GOLD_GRAPHICS: [u8; 3] = [4, 5, 6];
/// Book pictures by spell school (gray, red, blue).
const BOOK_GRAPHICS: [u8; 3] = [86, 87, 88];
/// Longest magic name that fits the item panel, in letters. (The original
/// measures 254 pixels in its font.)
const LONGEST_NAME: usize = 32;
/// What damage a Crystalline weapon gains beside twice what it loses in
/// durability.
const CRYSTAL_DAMAGE: i32 = 140;

/// A random number in `0..n`, or 0 when `n` is 0 or less (as the original
/// does).
pub fn rnd(rng: &mut impl Dice, n: i32) -> i32 {
    rng.roll(n)
}

/// A random number from `low` to `high`, both included.
pub fn rnd_range(rng: &mut impl Dice, low: i32, high: i32) -> i32 {
    low + rnd(rng, high - low + 1)
}

/// Normal, magic or unique.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Quality {
    /// No powers.
    #[default]
    Normal,
    /// A prefix, a suffix or both (or a staff's prefix).
    Magic,
    /// One of the unique items.
    Unique,
}

/// What an item's powers add up to. Several items' bonuses add up the same
/// way ([`Bonuses::add`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Bonuses {
    /// + chance to hit.
    pub to_hit: i32,
    /// + weapon damage in percent.
    pub damage_percent: i32,
    /// + the item's own armor class in percent.
    pub armor_percent: i32,
    /// Resistances: fire, lightning, magic.
    pub resists: [i32; 3],
    /// Strength, magic, dexterity, vitality (in [`crate::character::Stat`]
    /// order).
    pub stats: [i32; 4],
    /// + damage taken from each hit (negative: less).
    pub damage_taken: i32,
    /// + life points.
    pub life: i32,
    /// + mana points.
    pub mana: i32,
    /// + light radius (steps of 10%).
    pub light: i32,
    /// + flat damage to each hit.
    pub damage_added: i32,
    /// + chance to hit through armor.
    pub armor_piercing: i32,
    /// + spell levels.
    pub spell_levels: i32,
    /// Melee fire damage range.
    pub fire_damage: (i32, i32),
    /// Melee lightning damage range.
    pub lightning_damage: (i32, i32),
    /// Fire arrows' damage range.
    pub fire_arrows: (i32, i32),
    /// Lightning arrows' damage range.
    pub lightning_arrows: (i32, i32),
    /// Attack speed: 0 normal, 1 quick … 4 fastest.
    pub attack_speed: i32,
    /// Hit recovery: 0 normal, 1 fast … 3 fastest.
    pub recovery_speed: i32,
    /// Life steal in percent (0, 3 or 5).
    pub steal_life: i32,
    /// Mana steal in percent (0, 3 or 5).
    pub steal_mana: i32,
    /// Shorter block.
    pub fast_block: bool,
    /// Attackers take 1–3 damage.
    pub thorns: bool,
    /// Hit monsters are knocked back.
    pub knockback: bool,
    /// Triple damage against demons.
    pub demon_slayer: bool,
    /// Resistances are 0.
    pub zero_resists: bool,
    /// No mana.
    pub no_mana: bool,
    /// Traps do half damage.
    pub half_trap_damage: bool,
    /// Slowly loses life.
    pub drain_life: bool,
    /// A random part of damage done comes back as life.
    pub random_steal_life: bool,
    /// Arrows fly at random speeds.
    pub random_arrow_speed: bool,
    /// What Hellfire's powers do.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hellfire: HellfireBonuses,
}

/// What an item's powers are in Hellfire beside those of Diablo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct HellfireBonuses {
    /// How much of a monster's armor doesn't count: a quarter at 1, half at
    /// 2, three quarters at 3 ...
    pub pierces: i32,
    /// The damage of what flies instead of arrows, or from each hit.
    pub bolt_damage: (i32, i32),
    /// The arrows are balls of fire or bolts of lightning.
    pub arrows: Option<BoltArrows>,
    /// Each hit sends out charged bolts.
    pub charged_bolts: bool,
    /// Three arrows fly at once.
    pub more_arrows: bool,
    /// Damage is anything from nothing to six times as much.
    pub random_damage: bool,
    /// Now and then a monster that is hit becomes two.
    pub doubles: bool,
    /// Now and then damage is triple.
    pub devastation: bool,
    /// The weapon gets worse with every hit.
    pub decay: bool,
    /// Double damage, some of it to the hero.
    pub peril: bool,
    /// More armor against the undead.
    pub against_undead: bool,
    /// More armor against demons.
    pub against_demons: bool,
    /// Half of the mana becomes life.
    pub mana_to_life: bool,
    /// A part of the life becomes mana.
    pub life_to_mana: bool,
}

/// What flies from some bows of Hellfire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[allow(missing_docs)] // the names say it
pub enum BoltArrows {
    Fireballs,
    Lightning,
}

impl HellfireBonuses {
    fn add(&mut self, other: &HellfireBonuses) {
        self.pierces += other.pierces;
        self.bolt_damage.0 += other.bolt_damage.0;
        self.bolt_damage.1 += other.bolt_damage.1;
        self.arrows = self.arrows.or(other.arrows);
        self.charged_bolts |= other.charged_bolts;
        self.more_arrows |= other.more_arrows;
        self.random_damage |= other.random_damage;
        self.doubles |= other.doubles;
        self.devastation |= other.devastation;
        self.decay |= other.decay;
        self.peril |= other.peril;
        self.against_undead |= other.against_undead;
        self.against_demons |= other.against_demons;
        self.mana_to_life |= other.mana_to_life;
        self.life_to_mana |= other.life_to_mana;
    }
}

impl Bonuses {
    /// Adds `other` to these: numbers add up, speeds and steal take the
    /// best, switches are on if either is.
    pub fn add(&mut self, other: &Bonuses) {
        self.to_hit += other.to_hit;
        self.damage_percent += other.damage_percent;
        self.armor_percent += other.armor_percent;
        for (a, b) in self.resists.iter_mut().zip(other.resists) {
            *a += b;
        }
        for (a, b) in self.stats.iter_mut().zip(other.stats) {
            *a += b;
        }
        self.damage_taken += other.damage_taken;
        self.life += other.life;
        self.mana += other.mana;
        self.light += other.light;
        self.damage_added += other.damage_added;
        self.armor_piercing += other.armor_piercing;
        self.spell_levels += other.spell_levels;
        let add = |a: (i32, i32), b: (i32, i32)| (a.0 + b.0, a.1 + b.1);
        self.fire_damage = add(self.fire_damage, other.fire_damage);
        self.lightning_damage = add(self.lightning_damage, other.lightning_damage);
        self.fire_arrows = add(self.fire_arrows, other.fire_arrows);
        self.lightning_arrows = add(self.lightning_arrows, other.lightning_arrows);
        self.attack_speed = self.attack_speed.max(other.attack_speed);
        self.recovery_speed = self.recovery_speed.max(other.recovery_speed);
        self.steal_life = self.steal_life.max(other.steal_life);
        self.steal_mana = self.steal_mana.max(other.steal_mana);
        self.fast_block |= other.fast_block;
        self.thorns |= other.thorns;
        self.knockback |= other.knockback;
        self.demon_slayer |= other.demon_slayer;
        self.zero_resists |= other.zero_resists;
        self.no_mana |= other.no_mana;
        self.half_trap_damage |= other.half_trap_damage;
        self.drain_life |= other.drain_life;
        self.random_steal_life |= other.random_steal_life;
        self.random_arrow_speed |= other.random_arrow_speed;
        self.hellfire.add(&other.hellfire);
    }
}

/// One item.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Item {
    /// Index into the base item table.
    #[serde(with = "names::item")]
    pub base: usize,
    /// Normal, magic or unique.
    pub quality: Quality,
    /// Its powers are known and work. Normal items always count as
    /// identified.
    pub identified: bool,
    /// The plain name (books and staves add their spell).
    pub name: String,
    /// The full magic or unique name, shown once identified.
    pub magic_name: String,
    /// The prefix, by index into the prefix table.
    #[serde(with = "names::prefix::option")]
    #[serde(default, skip_serializing_if = "is_default")]
    pub prefix: Option<usize>,
    /// The suffix, by index into the suffix table.
    #[serde(with = "names::suffix::option")]
    #[serde(default, skip_serializing_if = "is_default")]
    pub suffix: Option<usize>,
    /// The unique item, by index into the unique table.
    #[serde(with = "names::unique_item::option")]
    #[serde(default, skip_serializing_if = "is_default")]
    pub unique: Option<usize>,
    /// Picture number.
    pub graphic: u8,
    /// Where it's worn (a power can make a two-handed weapon one-handed).
    #[serde(default, skip_serializing_if = "is_default")]
    pub equip: Option<Equip>,
    /// Weapon damage range.
    #[serde(default, skip_serializing_if = "is_default")]
    pub damage: (i32, i32),
    /// Armor class.
    #[serde(default, skip_serializing_if = "is_default")]
    pub armor: i32,
    /// Durability left ([`INDESTRUCTIBLE`]: never wears out; 0 with a
    /// maximum of 0: has none).
    #[serde(default, skip_serializing_if = "is_default")]
    pub durability: i32,
    /// Full durability.
    #[serde(default, skip_serializing_if = "is_default")]
    pub max_durability: i32,
    /// Stats needed to use it.
    #[serde(default, skip_serializing_if = "is_default")]
    pub needs: Needs,
    /// A book's, scroll's or staff's spell, by index into the spell table.
    #[serde(with = "names::spell::option")]
    #[serde(default, skip_serializing_if = "is_default")]
    pub spell: Option<usize>,
    /// Which of Hellfire's oils it is.
    #[serde(default, skip_serializing_if = "is_default")]
    pub oil: Option<Oil>,
    /// Staff charges left.
    #[serde(default, skip_serializing_if = "is_default")]
    pub charges: i32,
    /// Staff charges when full.
    #[serde(default, skip_serializing_if = "is_default")]
    pub max_charges: i32,
    /// Price as a normal item; for gold, the amount.
    pub value: i32,
    /// Price with its powers (the price once identified).
    pub magic_value: i32,
    /// What its powers add up to.
    #[serde(default, skip_serializing_if = "is_default")]
    pub bonuses: Bonuses,
    /// Where it comes from, so that the original can make it again. Plain
    /// things have none.
    #[serde(default, skip_serializing_if = "is_default")]
    pub origin: Option<Origin>,
}

/// How an item is made: its level, the chance of a unique, and whether
/// curses are left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Making {
    /// Item level: the monster's level for drops, the shop's level in
    /// stores.
    pub level: i32,
    /// A roll above this means no unique (1 normally, 15 for unique
    /// monsters).
    pub unique_chance: i32,
    /// No curses, and always a chance of magic.
    pub good_only: bool,
}

impl Making {
    /// A normal monster's drop.
    pub fn monster(level: i32) -> Making {
        Making {
            level,
            unique_chance: 1,
            good_only: false,
        }
    }
}

impl Item {
    /// A plain item of base `base`: armor rolled, everything else from the
    /// table. A book picks a spell of book level at most `spell_level`.
    pub fn plain(base: usize, spell_level: i32, rng: &mut impl Dice) -> Item {
        let data = &item_tables().bases[base];
        let mut item = Item {
            base,
            quality: Quality::Normal,
            identified: false,
            name: data.name.clone(),
            magic_name: data.name.clone(),
            prefix: None,
            suffix: None,
            unique: None,
            graphic: data.graphic,
            equip: data.equip,
            damage: data.damage,
            armor: rnd_range(rng, data.armor.0, data.armor.1),
            durability: data.durability,
            max_durability: data.durability,
            needs: data.needs,
            spell: data.spell.as_deref().and_then(spell_index),
            oil: match data.misc {
                Some(Misc::Oil(oil)) => Some(oil),
                _ => None,
            },
            charges: 0,
            max_charges: 0,
            value: data.value,
            magic_value: data.value,
            bonuses: Bonuses::default(),
            origin: None,
        };
        for &kind in &data.effects {
            apply_power(
                &mut item,
                Power {
                    kind,
                    low: 0,
                    high: 0,
                },
                // It has nothing to roll.
                &mut Rng::new(0),
            );
        }
        if data.misc == Some(Misc::Book) {
            item.learn_book_spell(spell_level, rng);
        }
        if data.misc == Some(Misc::AnyOil) {
            item.become_oil(spell_level, rng);
        }
        item
    }

    /// Can `oil` do anything for it?
    pub fn takes_oil(&self, oil: Oil) -> bool {
        let data = self.data();
        let (weapons, armor) = oil.is_for();
        let is_bow = self.kind() == ItemKind::Bow;
        match data.class {
            ItemClass::Weapon => weapons && !(is_bow && oil == Oil::Death),
            ItemClass::Armor => armor,
            _ => false,
        }
    }

    /// Puts `oil` on it. Returns false if that does nothing for it.
    pub fn put_on(&mut self, oil: Oil, rng: &mut impl Dice) -> bool {
        if !self.takes_oil(oil) {
            return false;
        }
        match oil {
            Oil::Accuracy if self.bonuses.to_hit < 50 => {
                self.bonuses.to_hit += rnd(rng, 2) + 1;
            }
            Oil::Mastery if self.bonuses.to_hit < 100 => {
                self.bonuses.to_hit += rnd(rng, 3) + 3;
            }
            Oil::Sharpness if self.damage.1 - self.damage.0 < 30 && self.damage.1 < 255 => {
                self.damage.1 += 1;
            }
            Oil::Death if self.damage.1 - self.damage.0 < 30 && self.damage.1 < 254 => {
                self.damage.0 += 1;
                self.damage.1 += 2;
            }
            Oil::Skill => {
                let less = rnd(rng, 6) + 5;
                let needs = &mut self.needs;
                for need in [&mut needs.strength, &mut needs.magic, &mut needs.dexterity] {
                    *need = (*need - less).max(0);
                }
            }
            Oil::Blacksmith if self.wears() => {
                if self.durability < self.max_durability {
                    let more = (self.max_durability + 4) / 5;
                    self.durability = (self.durability + more).min(self.max_durability);
                } else if self.max_durability < 100 {
                    self.max_durability += 1;
                    self.durability += 1;
                }
            }
            Oil::Fortitude if self.wears() && self.max_durability < 200 => {
                let more = rnd(rng, 41) + 10;
                self.max_durability += more;
                self.durability += more;
            }
            Oil::Permanence => {
                self.durability = INDESTRUCTIBLE;
                self.max_durability = INDESTRUCTIBLE;
            }
            Oil::Hardening if self.armor < 60 => self.armor += rnd(rng, 2) + 1,
            Oil::Imperviousness if self.armor < 120 => self.armor += rnd(rng, 3) + 3,
            _ => {}
        }
        true
    }

    /// What a hero begins with or somebody gives them: plain, with the least
    /// armor such a thing can have.
    pub(crate) fn first(base: usize, rng: &mut impl Dice) -> Item {
        let mut item = Item::plain(base, 1, rng);
        item.armor = item.data().armor.0;
        if item.data().misc == Some(Misc::Staff) {
            item.charges = FIRST_CHARGES[usize::from(rng.hellfire())];
            item.max_charges = item.charges;
        }
        item
    }

    /// The same, but identified.
    pub fn known(base: usize, rng: &mut impl Dice) -> Item {
        let mut item = Item::first(base, rng);
        item.identified = true;
        item
    }

    /// A pile of `amount` gold.
    pub fn gold(amount: i32) -> Item {
        let mut item = Item::plain(base("gold"), 0, &mut Rng::new(0));
        item.identified = true;
        item.set_gold(amount);
        item
    }

    /// Gold as found on dungeon level `depth` (1–16): 5 × depth +
    /// random(10 × depth), an eighth more on the last four levels, at most
    /// 5000. A harder game counts as a deeper dungeon.
    pub fn gold_for_level(depth: u8, difficulty: Difficulty, rng: &mut Rng) -> Item {
        let level = i32::from(depth) + difficulty.gold_levels();
        let mut amount = 5 * level + rnd(rng, 10 * level);
        if depth >= 13 {
            amount += amount / 8;
        }
        Item::gold(amount.min(MAX_GOLD))
    }

    /// Makes a random item of base `base` the way monsters and shops do:
    /// maybe magic or unique, then a bit worn. `found` marks the unique
    /// items already found in this game (bit `n` = unique `n`); a new
    /// unique is added to it.
    pub fn make(base: usize, making: Making, found: &mut u128, rng: &mut Rng) -> Item {
        loop {
            let mut origin = Origin::draw(making.bits(), making.level, rng);
            let mut item = Item::roll(base, making, *found, &mut origin.dice());
            // What it would be where no unique was found yet, as when the
            // hero goes on in another game.
            let there = Item::roll(base, making, 0, &mut origin.dice());
            if there.unique != item.unique {
                let Some(unique) = item.unique else {
                    continue;
                };
                // Another unique: look for a way to keep this one.
                origin = Origin::closest(&item, rng.hellfire()).unwrap_or(origin);
                let again = origin.make(base);
                if again.unique == Some(unique) {
                    item = again;
                }
            }
            if let Some(unique) = item.unique {
                *found |= 1 << unique;
                origin.made |= origin::made::UNIQUE;
            }
            item.origin = Some(origin);
            return item;
        }
    }

    /// Rolls an item for [`Item::make`].
    pub(crate) fn roll(base: usize, making: Making, found: u128, rng: &mut impl Dice) -> Item {
        let mut item = Item::plain(base, making.level / 2, rng);
        if item.data().misc == Some(Misc::Unique) {
            return item;
        }
        if let Some(magic_level) = magic_level(&item, making, rng) {
            match pick_unique(&item, magic_level, making.unique_chance, found, rng) {
                Some(unique) => {
                    rng.skip();
                    item.make_unique(unique, rng);
                }
                None => item.add_magic(magic_level / 2, magic_level, making.good_only, true, rng),
            }
        }
        if item.quality != Quality::Unique {
            item.wear_randomly(rng);
        }
        item
    }

    /// The quest item with base id `id`: one of the quest's unique items
    /// (the Optic Amulet…) gets its unique powers, anything else is plain.
    pub fn quest_item(id: &str, rng: &mut Rng) -> Item {
        let base = base(id);
        let tables = item_tables();
        let data = &tables.bases[base];
        let unique = data
            .unique_base
            .as_ref()
            .filter(|_| data.misc == Some(Misc::Unique))
            .and_then(|wanted| tables.uniques.iter().position(|u| &u.base == wanted));
        match unique {
            Some(unique) => Item::unique_item(unique, rng),
            None => Item::known(base, rng),
        }
    }

    /// Unique item `unique` (a boss's own item), unidentified, at full
    /// durability. Those that only quests and bosses give are always the
    /// same, as in the original.
    pub fn unique_item(unique: usize, rng: &mut Rng) -> Item {
        let tables = item_tables();
        let wanted = &tables.uniques[unique].base;
        let base = tables
            .bases
            .iter()
            .position(|b| b.unique_base.as_ref() == Some(wanted))
            .expect("every unique has a base (checked by tests)");
        if tables.bases[base].misc == Some(Misc::Unique) {
            return Origin::of_quest_unique(unique, rng.hellfire()).make(base);
        }
        let mut item = Item::plain(base, 1, rng);
        item.make_unique(unique, rng);
        item
    }

    /// This item's row in the base table.
    pub fn data(&self) -> &'static BaseItem {
        &item_tables().bases[self.base]
    }

    /// What it is.
    pub fn kind(&self) -> ItemKind {
        self.data().kind
    }

    /// True for gold.
    pub fn is_gold(&self) -> bool {
        self.kind() == ItemKind::Gold
    }

    /// The name shown: the magic or unique name once identified, else the
    /// plain name.
    pub fn shown_name(&self) -> &str {
        if self.quality != Quality::Normal && self.identified {
            &self.magic_name
        } else {
            &self.name
        }
    }

    /// Its powers work: normal, or identified.
    pub fn powers_work(&self) -> bool {
        self.quality == Quality::Normal || self.identified
    }

    /// Width and height in inventory cells.
    pub fn size(&self) -> (i32, i32) {
        let g = &item_tables().graphics[self.graphic as usize];
        (i32::from(g.width), i32::from(g.height))
    }

    /// Price in gold: the magic price once identified, else the plain
    /// price.
    pub fn price(&self) -> i32 {
        if self.quality != Quality::Normal && self.identified {
            self.magic_value
        } else {
            self.value
        }
    }

    /// Can wear out (has durability and isn't indestructible).
    pub fn wears(&self) -> bool {
        self.max_durability > 0 && self.durability != INDESTRUCTIBLE
    }

    /// Sets a gold pile's amount and picture.
    pub fn set_gold(&mut self, amount: i32) {
        self.value = amount;
        self.magic_value = amount;
        self.graphic = if amount <= SMALL_GOLD {
            GOLD_GRAPHICS[0]
        } else if amount >= LARGE_GOLD {
            GOLD_GRAPHICS[2]
        } else {
            GOLD_GRAPHICS[1]
        };
    }

    /// A found item is a bit worn: random(max ÷ 2) + max ÷ 4 + 1.
    fn wear_randomly(&mut self, rng: &mut impl Dice) {
        if self.wears() {
            self.durability = rnd(rng, self.max_durability / 2) + self.max_durability / 4 + 1;
        }
    }

    /// A book picks its spell: a random one of the spells whose book level
    /// is at most `level` (at least 1).
    fn learn_book_spell(&mut self, level: i32, rng: &mut impl Dice) {
        let level = level.max(1);
        let hellfire = rng.hellfire();
        let spell = walk_spells(level, |s| s.book_level_in(hellfire), rng);
        self.set_book_spell(spell);
    }

    /// Becomes one of the oils that are found at `level`.
    fn become_oil(&mut self, level: i32, rng: &mut impl Dice) {
        let oils = Oil::ALL.into_iter();
        let found: Vec<Oil> = oils.filter(|o| o.data().1 <= level.max(1)).collect();
        let Some(&oil) = pick(&found, rng) else {
            return;
        };
        let (name, _, price) = oil.data();
        self.oil = Some(oil);
        self.name = name.to_string();
        self.magic_name = self.name.clone();
        self.value = price;
        self.magic_value = price;
    }

    /// A book of the spell with id `spell` (the slain hero's Lightning).
    pub fn spell_book(spell: &str, rng: &mut Rng) -> Item {
        let spell = spell_index(spell).unwrap_or(0);
        if let Some(level) = spells()[spell].book_level_in(rng.hellfire()) {
            return origin::book_of(spell, level, rng);
        }
        // Such a book is never found, so there are no dice for it.
        let base = base("book_1");
        let blank = &item_tables().bases[base];
        let mut book = Item::plain(base, 1, rng);
        // Start over from a blank book.
        book.name = blank.name.clone();
        book.value = blank.value;
        book.magic_value = blank.value;
        book.set_book_spell(spell);
        book
    }

    /// Makes this book teach spell number `spell`.
    fn set_book_spell(&mut self, spell: usize) {
        let data = &spells()[spell];
        self.spell = Some(spell);
        self.name = format!("{}{}", self.name, data.name);
        self.magic_name = self.name.clone();
        self.needs.magic = data.magic_needed;
        self.value += data.book_price;
        self.magic_value += data.book_price;
        self.graphic = BOOK_GRAPHICS[data.school as usize];
    }

    /// Turns the item into unique `unique`.
    pub(crate) fn make_unique(&mut self, unique: usize, rng: &mut impl Dice) {
        let data = &item_tables().uniques[unique];
        for &power in &data.powers {
            apply_power(self, power, rng);
        }
        self.quality = Quality::Unique;
        self.unique = Some(unique);
        self.magic_name = data.name.clone();
        self.magic_value = data.value;
    }

    /// Gives the item powers with levels from `min_level` to `max_level`
    /// (by its kind; staves may get a spell instead when `spells` is set).
    pub fn add_magic(
        &mut self,
        min_level: i32,
        max_level: i32,
        good_only: bool,
        spells: bool,
        rng: &mut impl Dice,
    ) {
        let min_level = min_level.min(25);
        let target = match self.kind() {
            ItemKind::Sword | ItemKind::Axe | ItemKind::Mace => AffixTarget::Weapon,
            ItemKind::Bow => AffixTarget::Bow,
            ItemKind::Shield => AffixTarget::Shield,
            ItemKind::LightArmor
            | ItemKind::Helm
            | ItemKind::MediumArmor
            | ItemKind::HeavyArmor => AffixTarget::Armor,
            ItemKind::Ring | ItemKind::Amulet => AffixTarget::Jewelry,
            ItemKind::Staff if spells => {
                self.add_staff_spell(max_level, good_only, rng);
                return;
            }
            ItemKind::Staff => AffixTarget::Staff,
            ItemKind::Misc | ItemKind::Gold => return,
        };
        self.add_affixes(min_level, max_level, target, good_only, rng);
    }

    /// Picks a prefix, a suffix or both (see `items.md`) and applies them.
    fn add_affixes(
        &mut self,
        min_level: i32,
        max_level: i32,
        target: AffixTarget,
        good_only: bool,
        rng: &mut impl Dice,
    ) {
        let tables = item_tables();
        let mut want_prefix = rnd(rng, 4) == 0;
        let mut want_suffix = rnd(rng, 3) != 0;
        if !want_prefix && !want_suffix {
            if rnd(rng, 2) == 0 {
                want_prefix = true;
            } else {
                want_suffix = true;
            }
        }
        let good_only = good_only || rnd(rng, 3) != 0;
        let in_range = |level: i32| level >= min_level && level <= max_level;
        let hellfire = rng.hellfire();
        let mut alignment = Alignment::Any;
        let mut price = PriceParts::default();
        if want_prefix {
            let candidates = weighted(&tables.prefixes, |p| {
                p.fits(target, hellfire)
                    && in_range(p.level)
                    && (!good_only || p.good)
                    && !(target == AffixTarget::Staff && p.power.kind == PowerKind::Charges)
            });
            if let Some(&index) = pick(&candidates, rng) {
                let prefix = &tables.prefixes[index];
                alignment = prefix.alignment;
                let rolled = apply_power(self, prefix.power, rng);
                price.add(prefix, rolled);
                self.prefix = Some(index);
            }
        }
        if want_suffix {
            let opposite = |a: Alignment| {
                matches!(
                    (alignment, a),
                    (Alignment::Good, Alignment::Evil) | (Alignment::Evil, Alignment::Good)
                )
            };
            let candidates: Vec<usize> = (0..tables.suffixes.len())
                .filter(|&i| {
                    let s = &tables.suffixes[i];
                    s.fits(target, hellfire)
                        && in_range(s.level)
                        && !opposite(s.alignment)
                        && (!good_only || s.good)
                })
                .collect();
            if let Some(&index) = pick(&candidates, rng) {
                let suffix = &tables.suffixes[index];
                let rolled = apply_power(self, suffix.power, rng);
                price.add(suffix, rolled);
                self.suffix = Some(index);
            }
        }
        if self.prefix.is_some() || self.suffix.is_some() {
            self.quality = Quality::Magic;
            let prefix = self.prefix.map(|i| tables.prefixes[i].name.as_str());
            let suffix = self.suffix.map(|i| tables.suffixes[i].name.as_str());
            self.magic_name = magic_name(prefix, &self.name, suffix);
            if self.magic_name.len() > LONGEST_NAME {
                self.magic_name = magic_name(prefix, self.data().short_or_full_name(), suffix);
            }
            self.magic_value = price.total(self.value);
        }
    }

    /// A staff's magic: 1 in 4 get prefix and suffix powers (never in
    /// Hellfire); the others a spell with charges, and maybe a prefix.
    fn add_staff_spell(&mut self, level: i32, good_only: bool, rng: &mut impl Dice) {
        let hellfire = rng.hellfire();
        if !hellfire && rnd(rng, 4) == 0 {
            self.add_affixes(level / 2, level, AffixTarget::Staff, good_only, rng);
            return;
        }
        let spell = walk_spells((level / 2).max(1), |s| s.staff_level, rng);
        let data = &spells()[spell];
        self.spell = Some(spell);
        self.charges = rnd_range(rng, data.charges.0, data.charges.1);
        self.max_charges = self.charges;
        self.needs.magic = data.magic_needed;
        let worth = self.charges * data.charge_price / 5;
        self.value += worth;
        self.magic_value += worth;

        let base_name = &self.data().name;
        self.name = format!("{base_name} of {}", data.name);
        if self.name.len() > LONGEST_NAME {
            self.name = format!("{} of {}", self.data().short_or_full_name(), data.name);
        }
        self.magic_name = self.name.clone();

        if rnd(rng, 10) == 0 || good_only {
            let tables = item_tables();
            let candidates = weighted(&tables.prefixes, |p| {
                p.fits(AffixTarget::Staff, hellfire) && p.level <= level && (!good_only || p.good)
            });
            if let Some(&index) = pick(&candidates, rng) {
                let prefix = &tables.prefixes[index];
                let rolled = apply_power(self, prefix.power, rng);
                let mut price = PriceParts::default();
                price.add(prefix, rolled);
                self.prefix = Some(index);
                self.quality = Quality::Magic;
                self.magic_name = format!("{} {}", prefix.name, self.name);
                self.magic_value = price.total(self.value);
            }
        }
    }
}

/// "Prefix base of suffix", leaving out what's missing.
fn magic_name(prefix: Option<&str>, base: &str, suffix: Option<&str>) -> String {
    match (prefix, suffix) {
        (Some(p), Some(s)) => format!("{p} {base} of {s}"),
        (Some(p), None) => format!("{p} {base}"),
        (None, Some(s)) => format!("{base} of {s}"),
        (None, None) => base.to_string(),
    }
}

/// The magic level of an item being made, or `None` if it stays normal:
/// the item level 1 in 10 of the time, or when a roll is at most the
/// level, or for "good only" items, staves, rings and amulets; level + 4
/// for unique monsters' drops.
fn magic_level(item: &Item, making: Making, rng: &mut impl Dice) -> Option<i32> {
    let always = making.good_only
        || matches!(
            item.data().misc,
            Some(Misc::Staff) | Some(Misc::Ring) | Some(Misc::Amulet)
        );
    // Both rolls happen only if the first fails, as in the original.
    let magic = rnd(rng, 100) <= 10 || rnd(rng, 100) <= making.level || always;
    if making.unique_chance == 15 {
        Some(making.level + 4)
    } else {
        magic.then_some(making.level)
    }
}

/// Which unique item `item` becomes, if any: on a roll of at most
/// `chance`, the last unique in the table with the same base and a level
/// at most `magic_level` that hasn't been found yet (the original always
/// takes the last one).
fn pick_unique(
    item: &Item,
    magic_level: i32,
    chance: i32,
    found: u128,
    rng: &mut impl Dice,
) -> Option<usize> {
    if rnd(rng, 100) > chance {
        return None;
    }
    let base = item.data().unique_base.as_ref()?;
    let hellfire = rng.hellfire();
    item_tables()
        .uniques
        .iter()
        .enumerate()
        .filter(|&(i, u)| {
            (hellfire || !u.hellfire)
                && !u.ember
                && &u.base == base
                && u.level <= magic_level
                && found & (1 << i) == 0
        })
        .map(|(i, _)| i)
        .next_back()
}

/// Indices of the affixes that pass `ok`, those that count twice listed
/// twice.
fn weighted(affixes: &[Affix], ok: impl Fn(&Affix) -> bool) -> Vec<usize> {
    let mut list = Vec::new();
    for (i, a) in affixes.iter().enumerate() {
        if ok(a) {
            list.push(i);
            if a.double {
                list.push(i);
            }
        }
    }
    list
}

/// A random entry of `list`.
fn pick<'a, T>(list: &'a [T], rng: &mut impl Dice) -> Option<&'a T> {
    (!list.is_empty()).then(|| &list[rnd(rng, list.len() as i32) as usize])
}

/// The spell a book or staff gets: the original counts a random number of
/// steps (1 to the game's number of spells + 1) along the spells allowed at
/// `level` (by `level_of`), going round the list.
fn walk_spells(
    level: i32,
    level_of: impl Fn(&SpellData) -> Option<i32>,
    rng: &mut impl Dice,
) -> usize {
    let count = Spell::in_game(rng.hellfire()).len();
    let allowed: Vec<usize> = spells()[..count]
        .iter()
        .enumerate()
        .filter(|(_, s)| level_of(s).is_some_and(|l| l <= level))
        .map(|(i, _)| i)
        .collect();
    let steps = rnd(rng, count as i32 + 1) as usize; // 0-based
    allowed[steps % allowed.len()]
}

/// The price changes of up to two affixes.
#[derive(Debug, Default)]
struct PriceParts {
    added: i32,
    multiplier: i32,
}

impl PriceParts {
    /// Adds an affix whose power rolled `rolled`: its gold scaled by where
    /// the roll fell in the power's range, and its multiplier.
    fn add(&mut self, affix: &Affix, rolled: i32) {
        let Power { low, high, .. } = affix.power;
        let (min, max) = affix.price;
        self.added += if low == high || min == max {
            min
        } else {
            min + (max - min) * (100 * (rolled - low) / (high - low)) / 100
        };
        self.multiplier += affix.multiplier;
    }

    /// The magic price of an item worth `value`: (multiplier × value, or
    /// value ÷ multiplier for a negative one) + the gold, at least 1.
    fn total(&self, value: i32) -> i32 {
        let scaled = match self.multiplier {
            m if m > 0 => m * value,
            m if m < 0 => value / m,
            _ => 0,
        };
        (scaled + self.added).max(1)
    }
}

/// The to-hit part of "to hit and damage %" powers, by the power's first
/// number.
fn to_hit_tier(tier: i32, rng: &mut impl Dice) -> i32 {
    let (low, high) = match tier.abs() {
        25 => (1, 5),
        50 => (6, 10),
        20 => (1, 5),
        36 => (6, 10),
        51 => (11, 15),
        66 => (16, 20),
        81 => (21, 30),
        96 => (31, 40),
        111 => (41, 50),
        126 => (51, 75),
        151 => (76, 100),
        _ => panic!("no to-hit tier {tier}"),
    };
    rnd_range(rng, low, high) * tier.signum()
}

/// Rolls `power` and applies it to `item`. Returns the rolled value (it
/// sets the price).
pub fn apply_power(item: &mut Item, power: Power, rng: &mut impl Dice) -> i32 {
    use PowerKind as P;
    let Power { kind, low, high } = power;
    if matches!(kind, P::ToHitAndDamagePercent | P::Doubles) {
        rng.skip();
    }
    let r = rnd_range(rng, low, high);
    let hellfire = rng.hellfire();
    let b = &mut item.bonuses;
    match kind {
        P::ToHit => b.to_hit += r,
        P::ToHitCurse => b.to_hit -= r,
        P::DamagePercent => b.damage_percent += r,
        P::DamagePercentCurse => b.damage_percent -= r,
        P::ToHitAndDamagePercent | P::Doubles => {
            b.hellfire.doubles |= kind == P::Doubles;
            b.damage_percent += r;
            b.to_hit += to_hit_tier(low, rng);
        }
        P::ToHitAndDamagePercentCurse => {
            b.damage_percent -= r;
            b.to_hit += to_hit_tier(-low, rng);
        }
        P::ArmorPercent => b.armor_percent += r,
        P::ArmorPercentCurse => b.armor_percent -= r,
        P::SetArmor => item.armor = r,
        P::ArmorCurse => item.armor -= r,
        P::FireResist => b.resists[0] += r,
        P::LightningResist => b.resists[1] += r,
        P::MagicResist => b.resists[2] += r,
        P::AllResists => {
            for resist in &mut b.resists {
                *resist = (*resist + r).max(0);
            }
        }
        P::SpellLevels => b.spell_levels = r,
        P::Charges => {
            item.charges *= low;
            item.max_charges = item.charges;
        }
        P::Spell => {
            item.spell = Some((low - 1) as usize);
            item.charges = high;
            item.max_charges = high;
        }
        P::FireDamage => {
            b.fire_damage = (low, high);
            b.lightning_damage = (0, 0);
        }
        P::LightningDamage => {
            b.lightning_damage = (low, high);
            b.fire_damage = (0, 0);
        }
        P::Strength => b.stats[0] += r,
        P::StrengthCurse => b.stats[0] -= r,
        P::Magic => b.stats[1] += r,
        P::MagicCurse => b.stats[1] -= r,
        P::Dexterity => b.stats[2] += r,
        P::DexterityCurse => b.stats[2] -= r,
        P::Vitality => b.stats[3] += r,
        P::VitalityCurse => b.stats[3] -= r,
        P::AllAttributes => b.stats.iter_mut().for_each(|s| *s += r),
        P::AllAttributesCurse => b.stats.iter_mut().for_each(|s| *s -= r),
        P::DamageTakenCurse => b.damage_taken += r,
        P::DamageTaken => b.damage_taken -= r,
        P::Life => b.life += r,
        P::LifeCurse => b.life -= r,
        P::Mana => b.mana += r,
        P::ManaCurse => b.mana -= r,
        P::Durability => {
            let more = r * item.max_durability / 100;
            item.max_durability += more;
            item.durability += more;
        }
        P::DurabilityCurse => {
            item.max_durability = (item.max_durability - r * item.max_durability / 100).max(1);
            item.durability = item.max_durability;
        }
        P::Indestructible => {
            item.durability = INDESTRUCTIBLE;
            item.max_durability = INDESTRUCTIBLE;
        }
        P::LightRadius => b.light += low,
        P::LightRadiusCurse => b.light -= low,
        P::FireArrows => {
            b.fire_arrows = (low, high);
            b.lightning_arrows = (0, 0);
        }
        P::LightningArrows => {
            b.lightning_arrows = (low, high);
            b.fire_arrows = (0, 0);
        }
        P::Graphic => item.graphic = low as u8,
        P::Thorns => b.thorns = true,
        P::NoMana => b.no_mana = true,
        P::HalfTrapDamage => b.half_trap_damage = true,
        P::Knockback => b.knockback = true,
        P::StealMana => b.steal_mana = b.steal_mana.max(low),
        P::StealLife => b.steal_life = b.steal_life.max(low),
        // Diablo's numbers are 1 and 3 times a power of two, Hellfire's is
        // which power.
        P::ArmorPiercing if hellfire => b.hellfire.pierces = low.max(1).ilog2() as i32,
        P::ArmorPiercing => b.armor_piercing += r,
        P::FastAttack => b.attack_speed = b.attack_speed.max(low),
        P::FastHitRecovery => b.recovery_speed = b.recovery_speed.max(low),
        P::FastBlock => b.fast_block = true,
        P::DamageAdded => b.damage_added += r,
        P::RandomArrowSpeed => b.random_arrow_speed = true,
        P::SetDamage => item.damage = (low, high),
        P::SetDurability => {
            item.durability = low;
            item.max_durability = low;
        }
        P::NoStrengthNeeded => item.needs.strength = 0,
        P::OneHanded => item.equip = Some(Equip::OneHand),
        P::TripleDamageVsDemons => b.demon_slayer = true,
        P::ZeroResists => b.zero_resists = true,
        P::DrainLife => b.drain_life = true,
        P::RandomStealLife => b.random_steal_life = true,
        P::FireResistCurse => b.resists[0] -= r,
        P::LightningResistCurse => b.resists[1] -= r,
        P::MagicResistCurse => b.resists[2] -= r,
        P::RandomDamage => b.hellfire.random_damage = true,
        P::Crystalline => {
            b.damage_percent += CRYSTAL_DAMAGE + 2 * r;
            item.max_durability = (item.max_durability - r * item.max_durability / 100).max(1);
            item.durability = item.max_durability;
        }
        P::Devastation => b.hellfire.devastation = true,
        P::Decay => {
            b.hellfire.decay = true;
            b.damage_percent += r;
        }
        P::Peril => b.hellfire.peril = true,
        P::MoreArrows => b.hellfire.more_arrows = true,
        P::FireballArrows => {
            b.hellfire.arrows = Some(BoltArrows::Fireballs);
            b.hellfire.bolt_damage = (low, high);
        }
        P::LightningBoltArrows => {
            b.hellfire.arrows = Some(BoltArrows::Lightning);
            b.hellfire.bolt_damage = (low, high);
        }
        P::ChargedBoltHits => {
            b.hellfire.charged_bolts = true;
            b.hellfire.bolt_damage = (low, high);
        }
        P::ArmorVsUndead => b.hellfire.against_undead = true,
        P::ArmorVsDemons => b.hellfire.against_demons = true,
        P::ManaToLife => b.hellfire.mana_to_life = true,
        P::LifeToMana => b.hellfire.life_to_mana = true,
    }
    r
}

/// Which item a normal monster of level `level` drops: nothing (60%),
/// gold (three quarters of the rest), or a droppable base whose lowest
/// monster level is at most `level`, those that drop twice as often
/// counted twice.
pub fn monster_drop(level: i32, with_friends: bool, rng: &mut Rng) -> Option<DropChoice> {
    if rnd(rng, 100) > 40 {
        return None;
    }
    if rnd(rng, 100) > 25 {
        return Some(DropChoice::Gold);
    }
    let mut bases = droppable(true, rng.hellfire(), |b| b.min_level <= level);
    if with_friends {
        bases.push(base("scroll_of_resurrect_2"));
    }
    pick(&bases, rng).map(|&b| DropChoice::Item(b))
}

/// What a monster leaves behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropChoice {
    /// A pile of gold.
    Gold,
    /// An item of this base.
    Item(usize),
}

/// The base for a unique monster's drop: never gold or misc (but books
/// always qualify), level at most `level`.
pub fn unique_monster_drop(level: i32, rng: &mut Rng) -> usize {
    let bases = droppable(false, rng.hellfire(), |b| {
        b.misc == Some(Misc::Book)
            || (b.min_level <= level && !matches!(b.kind, ItemKind::Gold | ItemKind::Misc))
    });
    *pick(&bases, rng).expect("some base always qualifies")
}

/// Bases that can drop at random in that game and pass `ok`; with `by_rate`, those that
/// drop twice as often are listed twice. Scrolls of Resurrect are only for
/// those who play with others (see [`monster_drop`]).
pub fn droppable(by_rate: bool, hellfire: bool, ok: impl Fn(&BaseItem) -> bool) -> Vec<usize> {
    use crate::item_data::DropRate;
    let mut list = Vec::new();
    for (i, b) in item_tables().bases.iter().enumerate() {
        let multiplayer_only = matches!(b.spell.as_deref(), Some("resurrect") | Some("heal_other"));
        let elsewhere = b.hellfire && !hellfire;
        if b.drop == DropRate::Never || multiplayer_only || elsewhere || !ok(b) {
            continue;
        }
        list.push(i);
        if by_rate && b.drop == DropRate::Double {
            list.push(i);
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rng() -> Rng {
        Rng::new(7)
    }

    #[test]
    fn plain_items_take_the_table_values() {
        let mut r = rng();
        let sword = Item::plain(base("short_sword"), 1, &mut r);
        assert_eq!(sword.damage, (2, 6));
        assert_eq!((sword.durability, sword.max_durability), (20, 20));
        assert_eq!(sword.shown_name(), "Short Sword");
        assert_eq!(sword.size(), (1, 3));
        let plate = Item::plain(base("full_plate_mail"), 1, &mut r);
        assert!((60..=75).contains(&plate.armor));
        assert_eq!(plate.size(), (2, 3));
    }

    #[test]
    fn gold_piles_pick_their_picture_by_amount() {
        assert_eq!(Item::gold(1000).graphic, 4);
        assert_eq!(Item::gold(1001).graphic, 5);
        assert_eq!(Item::gold(2500).graphic, 6);
        let mut r = rng();
        for _ in 0..200 {
            let mut gold = |d| Item::gold_for_level(16, d, &mut r).value;
            // 5 × 16 + 0..160, plus an eighth; on Hell level 48 counts.
            let (normal, hell) = (gold(Difficulty::Normal), gold(Difficulty::Hell));
            assert!((90..=270).contains(&normal), "{normal}");
            assert!((270..=810).contains(&hell), "{hell}");
        }
    }

    #[test]
    fn books_pick_a_spell_they_can_have() {
        let mut r = rng();
        for _ in 0..200 {
            let book = Item::plain(base("book_1"), 3, &mut r);
            let spell = &spells()[book.spell.unwrap()];
            assert!(spell.book_level.unwrap() <= 3);
            assert_eq!(book.name, format!("Book of {}", spell.name));
            assert_eq!(book.value, spell.book_price);
        }
    }

    #[test]
    fn magic_items_get_names_prices_and_powers() {
        let mut r = rng();
        let mut found = 0;
        let mut magic = 0;
        for _ in 0..500 {
            let making = Making {
                level: 30,
                unique_chance: 1,
                good_only: true,
            };
            let item = Item::make(base("long_sword"), making, &mut found, &mut r);
            if item.quality != Quality::Magic {
                continue;
            }
            magic += 1;
            assert_ne!(item.magic_name, item.name);
            assert!(item.magic_value >= 1);
            // Good only: no curses.
            if let Some(p) = item.prefix {
                assert!(item_tables().prefixes[p].good);
            }
            assert!(item.durability <= item.max_durability || !item.wears());
        }
        assert!(magic > 400, "only {magic} magic");
    }

    #[test]
    fn the_last_matching_unique_is_chosen_and_only_once() {
        let mut r = rng();
        let mut found = 0u128;
        let mut seen = Vec::new();
        for _ in 0..20_000 {
            let item = Item::make(base("ring"), Making::monster(30), &mut found, &mut r);
            if let Some(u) = item.unique {
                assert_eq!(item.quality, Quality::Unique);
                assert_eq!(item.magic_value, item_tables().uniques[u].value);
                assert!(!seen.contains(&u), "{u} twice");
                seen.push(u);
            }
        }
        // Rings come in five uniques; each later find takes the next one
        // down from the end of the table.
        assert!(seen.len() >= 3, "{seen:?}");
        assert!(seen.windows(2).all(|w| w[0] > w[1]), "{seen:?}");
    }

    #[test]
    fn staves_get_spells_with_charges() {
        let mut r = rng();
        let mut found = 0;
        let mut with_spell = 0;
        for _ in 0..200 {
            let staff = Item::make(base("long_staff"), Making::monster(20), &mut found, &mut r);
            if let (None, Some(spell)) = (staff.unique, staff.spell) {
                with_spell += 1;
                let spell = &spells()[spell];
                assert!(spell.staff_level.unwrap() <= 10);
                // Plentiful and Bountiful double or triple the charges.
                let times = staff.prefix.map_or(1, |p| {
                    let power = item_tables().prefixes[p].power;
                    if power.kind == PowerKind::Charges {
                        power.low
                    } else {
                        1
                    }
                });
                let range = spell.charges.0 * times..=spell.charges.1 * times;
                assert!(
                    range.contains(&staff.charges),
                    "{range:?} {}",
                    staff.charges
                );
                assert!(staff.name.contains(" of "));
            }
        }
        // Staves always get magic; 3 in 4 of those a spell.
        assert!(with_spell > 120, "{with_spell}");
    }

    #[test]
    fn every_to_hit_and_damage_tier_is_known() {
        let mut r = rng();
        for affix in item_tables().prefixes.iter().chain(&item_tables().suffixes) {
            match affix.power.kind {
                PowerKind::ToHitAndDamagePercent => {
                    to_hit_tier(affix.power.low, &mut r);
                }
                PowerKind::ToHitAndDamagePercentCurse => {
                    to_hit_tier(-affix.power.low, &mut r);
                }
                _ => {}
            }
        }
    }

    #[test]
    fn monster_drops_follow_the_odds() {
        let mut r = rng();
        let (mut none, mut gold, mut items) = (0, 0, 0);
        for _ in 0..10_000 {
            match monster_drop(5, false, &mut r) {
                None => none += 1,
                Some(DropChoice::Gold) => gold += 1,
                Some(DropChoice::Item(b)) => {
                    items += 1;
                    assert!(item_tables().bases[b].min_level <= 5);
                }
            }
        }
        // 59% nothing, 41% × 74% gold, 41% × 26% items.
        assert!((5600..6200).contains(&none), "{none}");
        assert!((2700..3300).contains(&gold), "{gold}");
        assert!((800..1300).contains(&items), "{items}");
    }

    #[test]
    fn price_parts_follow_the_formula() {
        let tables = item_tables();
        let bronze = tables.prefixes.iter().find(|p| p.name == "Bronze").unwrap();
        let mut parts = PriceParts::default();
        // +3 to hit on a 1–5 range: 100 + 400 × 50% = 300 gold, ×2.
        parts.add(bronze, 3);
        assert_eq!(parts.total(100), 2 * 100 + 300);
        let tin = tables.prefixes.iter().find(|p| p.name == "Tin").unwrap();
        let mut cursed = PriceParts::default();
        cursed.add(tin, 8);
        assert_eq!(cursed.total(300), 1, "a negative price is at least 1");
    }
}
