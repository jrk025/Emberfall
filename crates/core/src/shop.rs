//! The town's shops: what Griswold, Adria, Pepin and Wirt have for sale,
//! and buying, selling, repairing and identifying (see "Town" in
//! `docs/mechanics/items.md`).

// Item moves give the item back on failure (`Err(item)`).
#![allow(clippy::result_large_err)]

use crate::character::{Character, Class, Stat};
use crate::inventory::{BodySlot, Inventory};
use crate::item::{Item, Quality, droppable, rnd};
use crate::item_data::{BaseItem, ItemClass, ItemKind, Misc, base, item_tables, spells};
use crate::origin::{Origin, made};
use crate::rng::{Dice, Rng};

/// The most an item in Griswold's, Adria's or Pepin's shop may cost, in
/// Diablo and in Hellfire.
const MAX_VALUE: [i32; 2] = [140_000, 200_000];
/// The most Wirt's item may be worth.
const MAX_WIRT_VALUE: [i32; 2] = [90_000, 200_000];
/// What Cain charges to identify an item.
pub const IDENTIFY_COST: i32 = 100;
/// What Wirt charges to show his item.
pub const WIRT_LOOK_COST: i32 = 50;
/// How many premium items Griswold has.
pub const PREMIUM_COUNT: usize = 6;
/// The premium items' levels, relative to the premium level.
const PREMIUM_LEVEL_ADD: [i32; PREMIUM_COUNT] = [-1, -1, 0, 0, 1, 2];
/// The same in Hellfire, where he has more.
const HELLFIRE_PREMIUM_LEVEL_ADD: [i32; 15] = [-1, -1, -1, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 3, 3];
/// How often Hellfire's shops try to make something better than what the hero
/// has, and how often Wirt insists that it is for the hero's class.
const PREMIUM_TRIES: i32 = 150;
const WIRT_TRIES: i32 = 250;
const WIRT_CLASS_TRIES: i32 = 200;
/// The books Adria always has some of in Hellfire.
const BOOKS: [&str; 4] = ["book_1", "book_2", "book_3", "book_4"];

/// Which list of goods to buy from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stock {
    /// Griswold's basic items.
    Smith,
    /// Griswold's premium items.
    Premium,
    /// Adria's.
    Witch,
    /// Pepin's.
    Healer,
    /// Wirt's one item.
    Wirt,
}

/// Who buys an item from the hero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Buyer {
    /// Griswold buys weapons and armor.
    Smith,
    /// Adria buys misc items and staves.
    Witch,
}

/// Where one of the hero's items is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Place {
    /// Worn in this body slot.
    Body(BodySlot),
    /// In the inventory grid, by index into [`Inventory::grid`].
    Grid(usize),
    /// In this belt slot.
    Belt(usize),
}

/// Why a deal didn't happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShopError {
    /// Not enough gold.
    NoGold,
    /// No room in the inventory (for the item or the gold).
    NoRoom,
    /// Nothing there, or the shop doesn't deal in it.
    NotPossible,
}

/// Everything the shops have for sale. Restocked each time the hero comes
/// to town; Griswold's premium items and Wirt's item stay until bought.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Shops {
    /// Griswold's basic items (sorted by base).
    pub smith: Vec<Item>,
    /// Griswold's premium items (an empty place is filled at the next
    /// restock).
    premium: [Option<Item>; PREMIUM_COUNT],
    /// The places after those in Hellfire.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    more_premium: Vec<Option<Item>>,
    /// Hero level the premium items were last moved up for.
    premium_level: i32,
    /// Adria's items: a Potion of Mana, a Potion of Full Mana and a Scroll
    /// of Town Portal first, then the rest sorted by base.
    pub witch: Vec<Item>,
    /// Pepin's items: a Potion of Healing and a Potion of Full Healing
    /// first, then the rest sorted by base.
    pub healer: Vec<Item>,
    /// Wirt's item.
    pub wirt: Option<Item>,
    /// Half the hero level when Wirt's item was made.
    wirt_level: i32,
}

impl Default for Shops {
    fn default() -> Self {
        Shops::new()
    }
}

impl Shops {
    /// Empty shops (filled by [`Shops::restock`]).
    pub fn new() -> Shops {
        Shops {
            smith: Vec::new(),
            premium: Default::default(),
            more_premium: Vec::new(),
            premium_level: 1,
            witch: Vec::new(),
            healer: Vec::new(),
            wirt: None,
            wirt_level: 0,
        }
    }

    /// The shops' item level: the deepest level the hero has been to + 2,
    /// between 6 and 16.
    pub fn level(hero: &Character) -> i32 {
        (i32::from(hero.deepest_level) + 2).clamp(6, 16)
    }

    /// New goods for Griswold, Adria and Pepin; Griswold's premium items
    /// and Wirt's item are topped up and moved on with the hero's level.
    pub fn restock(&mut self, hero: &Character, rng: &mut Rng) {
        let level = Shops::level(hero);
        self.smith = smith_items(level, rng);
        self.witch = witch_items(level, rng);
        self.healer = healer_items(level, rng);
        self.restock_premium(hero, rng);
        if self.wirt.is_none() || self.wirt_level < hero.level / 2 {
            self.wirt = Some(wirt_item(hero, rng));
            self.wirt_level = hero.level / 2;
        }
    }

    /// What else there is when friends play together: Pepin has a scroll that
    /// calls them back to life, and Adria the book that heals them.
    pub fn stock_for_friends(&mut self, rng: &mut Rng) {
        let mut scroll = Item::plain(base("scroll_of_resurrect"), 1, rng);
        scroll.identified = true;
        self.healer.insert(2, scroll);
        let mut book = Item::spell_book("heal_other", rng);
        book.identified = true;
        self.witch.insert(3, book);
    }

    /// Fills empty premium places; for each hero level gained, drops the
    /// first two items (three in Hellfire) and moves the others up.
    fn restock_premium(&mut self, hero: &Character, rng: &mut Rng) {
        if rng.hellfire() {
            self.restock_more_premium(hero, rng);
            return;
        }
        for (i, place) in self.premium.iter_mut().enumerate() {
            if place.is_none() {
                let level = self.premium_level + PREMIUM_LEVEL_ADD[i];
                *place = Some(premium_item(level, hero, rng));
            }
        }
        while self.premium_level < hero.level {
            self.premium_level += 1;
            let p = &mut self.premium;
            p.rotate_left(2); // 2,3,4,5 move to 0..3
            // Places 3 and 5 get new items, 4 takes the old place 5.
            p[4] = p[3].take();
            for i in [3, 5] {
                let level = self.premium_level + PREMIUM_LEVEL_ADD[i];
                p[i] = Some(premium_item(level, hero, rng));
            }
        }
    }

    /// The same with Hellfire's fifteen places.
    fn restock_more_premium(&mut self, hero: &Character, rng: &mut Rng) {
        const ADD: [i32; 15] = HELLFIRE_PREMIUM_LEVEL_ADD;
        let mut places: Vec<_> = self.premium.iter_mut().map(Option::take).collect();
        places.append(&mut self.more_premium);
        places.resize(ADD.len(), None);
        for (place, add) in places.iter_mut().zip(ADD) {
            if place.is_none() {
                *place = Some(premium_item(self.premium_level + add, hero, rng));
            }
        }
        while self.premium_level < hero.level {
            self.premium_level += 1;
            let mut new = |i: usize| Some(premium_item(self.premium_level + ADD[i], hero, rng));
            places[..13].rotate_left(3); // 3 to 12 move to 0..10
            places[10] = new(10);
            places[11] = places[13].take();
            places[12] = new(12);
            places[13] = places[14].take();
            places[14] = new(14);
        }
        self.more_premium = places.split_off(PREMIUM_COUNT);
        for (place, item) in self.premium.iter_mut().zip(places) {
            *place = item;
        }
    }

    /// Griswold's premium items, sold ones included as `None`.
    pub fn premium(&self) -> impl Iterator<Item = &Option<Item>> {
        self.premium.iter().chain(&self.more_premium)
    }

    /// The items for sale in `stock` (Wirt's as a list of at most one).
    pub fn items(&self, stock: Stock) -> Vec<&Item> {
        match stock {
            Stock::Smith => self.smith.iter().collect(),
            Stock::Premium => self.premium().flatten().collect(),
            Stock::Witch => self.witch.iter().collect(),
            Stock::Healer => self.healer.iter().collect(),
            Stock::Wirt => self.wirt.iter().collect(),
        }
    }

    /// Buys item `index` of `stock` (as listed by [`Shops::items`]): the
    /// gold is paid and the item goes into the belt (potions and scrolls,
    /// if a slot is free) or the inventory.
    pub fn buy(
        &mut self,
        stock: Stock,
        index: usize,
        hero: &mut Character,
    ) -> Result<(), ShopError> {
        let item = *self.items(stock).get(index).ok_or(ShopError::NotPossible)?;
        let price = buy_price(stock, item);
        if hero.inventory.gold() < price {
            return Err(ShopError::NoGold);
        }
        // Paying may free a gold pile's cell: try on a copy first.
        let mut inventory = hero.inventory.clone();
        inventory.take_gold(price);
        let item = item.clone();
        let belt_ok = Inventory::fits_belt(&item) && hero.can_use(&item);
        let placed = if belt_ok {
            inventory
                .auto_belt(item)
                .or_else(|item| inventory.auto_place(item))
        } else {
            inventory.auto_place(item)
        };
        if placed.is_err() {
            return Err(ShopError::NoRoom);
        }
        hero.inventory = inventory;
        // Pinned items (the first potions and the scroll) never run out.
        match stock {
            Stock::Smith => {
                self.smith.remove(index);
            }
            Stock::Premium => {
                let places = self.premium.iter_mut().chain(&mut self.more_premium);
                if let Some(place) = places.filter(|p| p.is_some()).nth(index) {
                    *place = None;
                }
            }
            Stock::Witch if index >= 3 => {
                self.witch.remove(index);
            }
            Stock::Healer if index >= 2 => {
                self.healer.remove(index);
            }
            Stock::Witch | Stock::Healer => {}
            Stock::Wirt => self.wirt = None,
        }
        Ok(())
    }
}

/// What an item costs in `stock`: its price, or 1.5 × for Wirt's.
pub fn buy_price(stock: Stock, item: &Item) -> i32 {
    let price = item.price();
    if stock == Stock::Wirt {
        price + price / 2
    } else {
        price
    }
}

/// What the hero gets for selling `item`: a quarter of its price, at
/// least 1.
pub fn sell_price(item: &Item) -> i32 {
    (item.price() / 4).max(1)
}

/// True if `buyer` buys `item`: Griswold weapons, armor and oils, Adria misc
/// items and staves (in Hellfire only those with a spell, Griswold takes the
/// others); never gold or quest items.
pub fn buys(buyer: Buyer, item: &Item) -> bool {
    let data = item.data();
    if item.is_gold() || data.class == ItemClass::Quest || data.misc == Some(Misc::Unique) {
        return false;
    }
    if item.oil.is_some() {
        return buyer == Buyer::Smith;
    }
    let hellfire = data.hellfire || item.origin.is_some_and(|origin| origin.hellfire);
    let is_staff = data.kind == ItemKind::Staff;
    let just_wood = is_staff && hellfire && item.spell.is_none();
    match buyer {
        Buyer::Smith => {
            just_wood
                || !matches!(
                    data.kind,
                    ItemKind::Misc | ItemKind::Staff | ItemKind::Ring | ItemKind::Amulet
                )
        }
        Buyer::Witch => !just_wood && (is_staff || data.kind == ItemKind::Misc),
    }
}

/// What repairing `item` costs, or `None` if it doesn't need it: half the
/// price × the share of durability lost (15 % of the magic price for
/// identified magic items), at least 1.
pub fn repair_cost(item: &Item) -> Option<i32> {
    if !item.wears() || item.durability >= item.max_durability {
        return None;
    }
    let lost = item.max_durability - item.durability;
    let magic = item.quality != Quality::Normal && item.identified;
    let base = if magic {
        item.magic_value * 15 / 100
    } else {
        item.value / 2
    };
    Some((base * lost / item.max_durability).max(1))
}

/// The hero's item at `place`.
pub fn item_at(hero: &Character, place: Place) -> Option<&Item> {
    match place {
        Place::Body(slot) => hero.inventory.body(slot),
        Place::Grid(i) => hero.inventory.grid().get(i).map(|g| &g.item),
        Place::Belt(slot) => hero.inventory.belt(slot),
    }
}

fn item_at_mut(hero: &mut Character, place: Place) -> Option<&mut Item> {
    match place {
        Place::Body(slot) => hero.inventory.body_mut(slot),
        Place::Grid(i) => hero.inventory.grid_mut(i),
        Place::Belt(slot) => hero.inventory.belt_mut(slot),
    }
}

/// Sells the item at `place` (inventory or belt) to `buyer`. Returns the
/// gold received.
pub fn sell(hero: &mut Character, place: Place, buyer: Buyer) -> Result<i32, ShopError> {
    let item = item_at(hero, place).ok_or(ShopError::NotPossible)?;
    if matches!(place, Place::Body(_)) || !buys(buyer, item) {
        return Err(ShopError::NotPossible);
    }
    let gold = sell_price(item);
    let mut inventory = hero.inventory.clone();
    match place {
        Place::Grid(i) => {
            inventory.take_from_grid(i);
        }
        Place::Belt(slot) => {
            inventory.take_from_belt(slot);
        }
        Place::Body(_) => unreachable!("checked above"),
    }
    if inventory.add_gold(gold) > 0 {
        return Err(ShopError::NoRoom);
    }
    hero.inventory = inventory;
    Ok(gold)
}

/// Takes `cost` gold and returns where the item at `place` is afterwards:
/// paying can use up gold piles, which moves up the items behind them.
fn pay(hero: &mut Character, place: Place, cost: i32) -> Result<Place, ShopError> {
    let cell = match place {
        Place::Grid(i) => hero.inventory.grid().get(i).map(|g| g.cell),
        _ => None,
    };
    if !hero.inventory.take_gold(cost) {
        return Err(ShopError::NoGold);
    }
    let index = cell.and_then(|cell| hero.inventory.grid_item_at(cell));
    Ok(index.map_or(place, Place::Grid))
}

/// Has Griswold repair the item at `place` back to full durability.
pub fn repair(hero: &mut Character, place: Place) -> Result<(), ShopError> {
    let cost = item_at(hero, place)
        .and_then(repair_cost)
        .ok_or(ShopError::NotPossible)?;
    let place = pay(hero, place, cost)?;
    let item = item_at_mut(hero, place).expect("checked above");
    item.durability = item.max_durability;
    Ok(())
}

/// What recharging the staff `item` costs, or `None` if it isn't one that
/// needs it: half of its plain price and its spell's charge price together
/// × the share of charges used, at least 1.
pub fn recharge_cost(item: &Item) -> Option<i32> {
    let spell = item.spell.filter(|_| item.charges < item.max_charges)?;
    let used = item.max_charges - item.charges;
    let full = item.value + spells()[spell].charge_price;
    Some((full * used / (2 * item.max_charges)).max(1))
}

/// Has Adria recharge the staff at `place` fully.
pub fn recharge(hero: &mut Character, place: Place) -> Result<(), ShopError> {
    let cost = item_at(hero, place)
        .and_then(recharge_cost)
        .ok_or(ShopError::NotPossible)?;
    let place = pay(hero, place, cost)?;
    let item = item_at_mut(hero, place).expect("checked above");
    item.charges = item.max_charges;
    Ok(())
}

/// True if Cain can identify `item`: magic or unique and not yet known.
pub fn needs_identifying(item: &Item) -> bool {
    !item.identified && item.quality != Quality::Normal
}

/// Has Cain identify the item at `place` for [`IDENTIFY_COST`]. A worn
/// item's powers start working at once. Returns where the item is now.
pub fn identify(hero: &mut Character, place: Place) -> Result<Place, ShopError> {
    if !item_at(hero, place).is_some_and(needs_identifying) {
        return Err(ShopError::NotPossible);
    }
    let place = pay(hero, place, IDENTIFY_COST)?;
    item_at_mut(hero, place).expect("checked above").identified = true;
    hero.update_gear();
    Ok(place)
}

/// A random base that passes `ok` with a lowest monster level from
/// `min` to `max` (with `by_rate`, bases that drop twice as often count
/// twice).
fn vendor_base(
    by_rate: bool,
    min: i32,
    max: i32,
    ok: impl Fn(&BaseItem) -> bool,
    rng: &mut impl Dice,
) -> usize {
    let bases = droppable(by_rate, rng.hellfire(), |b| {
        ok(b) && (min..=max).contains(&b.min_level)
    });
    bases[rnd(rng, bases.len() as i32) as usize]
}

/// Makes items for the shop `made` (one of the bits in [`made`]) until one is
/// worth at most `max` (for Diablo and for Hellfire).
fn worth_at_most(max: [i32; 2], made: u16, level: i32, rng: &mut Rng) -> Item {
    loop {
        let item = Origin::sold(made, level, rng);
        if item.magic_value <= max[usize::from(rng.hellfire())] {
            return item;
        }
    }
}

/// Is `item` something Hellfire's shops would offer to `hero`: one they can
/// use, or nearly, and not much worse than the best they have of its kind?
fn suits(item: &Item, hero: &Character) -> bool {
    let most = |stat: Stat| {
        let points = hero.stat(stat).max(hero.class.max[stat.index()]);
        points + points / 5
    };
    let alike = |other: &Item| {
        other.kind() == item.kind() || other.kind().is_body_armor() && item.kind().is_body_armor()
    };
    let theirs = hero.inventory.all_items().filter(|other| alike(other));
    let best = theirs.map(|other| other.magic_value).max().unwrap_or(0);
    item.needs.strength <= most(Stat::Strength)
        && item.needs.magic <= most(Stat::Magic)
        && item.needs.dexterity <= most(Stat::Dexterity)
        && item.magic_value >= best * 4 / 5
}

/// Things that Hellfire's Wirt has no use for with a hero of `class`.
fn not_for(class: Class, kind: ItemKind) -> bool {
    use ItemKind as K;
    match class {
        Class::Warrior => matches!(kind, K::Bow | K::Staff),
        Class::Rogue => matches!(kind, K::Sword | K::Staff | K::Axe | K::Mace | K::Shield),
        Class::Sorcerer => matches!(kind, K::Staff | K::Axe | K::Bow | K::Mace),
        Class::Monk => matches!(kind, K::Bow | K::MediumArmor | K::Shield | K::Mace),
    }
}

/// A shop item: identified, sorted with the rest by base.
fn sorted(mut items: Vec<Item>, pinned: usize) -> Vec<Item> {
    for item in &mut items {
        item.identified = true;
    }
    items[pinned..].sort_by_key(|i| i.base);
    items
}

/// Griswold only has staves in Hellfire (and none with a spell).
fn smith_ok(b: &BaseItem, hellfire: bool) -> bool {
    premium_ok(b, hellfire) && !matches!(b.kind, ItemKind::Ring | ItemKind::Amulet)
}

fn premium_ok(b: &BaseItem, hellfire: bool) -> bool {
    let staff = b.kind == ItemKind::Staff;
    !matches!(b.kind, ItemKind::Misc | ItemKind::Gold) && (hellfire || !staff)
}

/// One of Griswold's plain items, whatever its price.
pub(crate) fn any_smith_item(level: i32, rng: &mut impl Dice) -> Item {
    let hellfire = rng.hellfire();
    let base = vendor_base(true, 0, level, |b| smith_ok(b, hellfire), rng);
    Item::plain(base, level, rng)
}

/// One of his premium items, whatever its price.
pub(crate) fn any_premium_item(level: i32, rng: &mut impl Dice) -> Item {
    let hellfire = rng.hellfire();
    let base = vendor_base(false, level / 4, level, |b| premium_ok(b, hellfire), rng);
    let mut item = Item::plain(base, level, rng);
    item.add_magic(level / 2, level, true, !hellfire, rng);
    item
}

/// One of Adria's items that come and go, whatever its price.
pub(crate) fn any_witch_item(level: i32, rng: &mut impl Dice) -> Item {
    let mut item = Item::plain(vendor_base(false, 0, level, witch_ok, rng), level, rng);
    let magic = rnd(rng, 100) <= 5 || item.data().misc == Some(Misc::Staff);
    if magic {
        item.add_magic(level, 2 * level, true, true, rng);
    }
    item
}

/// One of Pepin's items that come and go.
pub(crate) fn any_healer_item(level: i32, rng: &mut impl Dice) -> Item {
    Item::plain(vendor_base(false, 0, level, healer_ok, rng), level, rng)
}

/// An item of Wirt's, whatever its price.
pub(crate) fn any_wirt_item(level: i32, rng: &mut impl Dice) -> Item {
    let hellfire = rng.hellfire();
    let base = vendor_base(false, 0, level, |b| premium_ok(b, hellfire), rng);
    let mut item = Item::plain(base, level, rng);
    item.add_magic(level, 2 * level, true, true, rng);
    item
}

/// Griswold's 10–19 plain weapons and armor (10–24 in Hellfire).
fn smith_items(level: i32, rng: &mut Rng) -> Vec<Item> {
    let count = 10 + rnd(rng, if rng.hellfire() { 15 } else { 10 });
    let items = (0..count)
        .map(|_| worth_at_most(MAX_VALUE, made::SMITH, level, rng))
        .collect();
    sorted(items, 0)
}

/// One of Griswold's premium items, made at `level` (1–30): always magic,
/// "good only". In Hellfire he tries to have what suits the hero.
fn premium_item(level: i32, hero: &Character, rng: &mut Rng) -> Item {
    let level = level.clamp(1, 30);
    let mut item = worth_at_most(MAX_VALUE, made::PREMIUM, level, rng);
    let mut tries = 1;
    while rng.hellfire() && tries < PREMIUM_TRIES && !suits(&item, hero) {
        item = worth_at_most(MAX_VALUE, made::PREMIUM, level, rng);
        tries += 1;
    }
    item.identified = true;
    item
}

fn witch_ok(b: &BaseItem) -> bool {
    matches!(b.kind, ItemKind::Misc | ItemKind::Staff)
        && !matches!(
            b.misc,
            Some(Misc::Mana | Misc::FullMana | Misc::Healing | Misc::FullHealing)
        )
        && !matches!(b.misc, Some(Misc::Oil(_) | Misc::AnyOil))
        && b.spell.as_deref() != Some("town_portal")
}

/// Adria's 10–17 items: mana potions and a Town Portal scroll, then misc
/// items and staves; staves and a few others get magic powers. In Hellfire
/// there are up to 24, and up to three books among them.
fn witch_items(level: i32, rng: &mut Rng) -> Vec<Item> {
    let books = if rng.hellfire() { rnd(rng, 4) } else { 0 };
    let count = 10 + rnd(rng, if rng.hellfire() { 15 } else { 8 });
    let mut items: Vec<Item> = [
        "potion_of_mana",
        "potion_of_full_mana",
        "scroll_of_town_portal",
    ]
    .iter()
    .map(|id| Item::plain(base(id), 1, rng))
    .collect();
    let tables = item_tables();
    let books = BOOKS.map(base).into_iter().take(books as usize);
    for book in books.filter(|&book| level >= tables.bases[book].min_level) {
        items.push(Origin::draw(made::WITCH, level, rng).make(book));
    }
    while (items.len() as i32) < count {
        items.push(worth_at_most(MAX_VALUE, made::WITCH, level, rng));
    }
    sorted(items, 3)
}

fn healer_ok(b: &BaseItem) -> bool {
    if b.kind != ItemKind::Misc {
        return false;
    }
    match b.misc {
        Some(Misc::Scroll) => b.spell.as_deref() == Some("healing"),
        Some(
            Misc::ElixirOfStrength
            | Misc::ElixirOfMagic
            | Misc::ElixirOfDexterity
            | Misc::ElixirOfVitality
            | Misc::Rejuvenation
            | Misc::FullRejuvenation,
        ) => true,
        _ => false,
    }
}

/// Pepin's 10–17 items (10–19 in Hellfire): healing potions, then healing
/// scrolls, elixirs and rejuvenation potions.
fn healer_items(level: i32, rng: &mut Rng) -> Vec<Item> {
    let count = 10 + rnd(rng, if rng.hellfire() { 10 } else { 8 });
    let mut items: Vec<Item> = ["potion_of_healing", "potion_of_full_healing"]
        .iter()
        .map(|id| Item::plain(base(id), 1, rng))
        .collect();
    while (items.len() as i32) < count {
        items.push(Origin::sold(made::HEALER, level, rng));
    }
    sorted(items, 2)
}

/// Wirt's item for `hero`: a weapon, armor or jewelry item with "good only"
/// powers of the hero's level to twice that. In Hellfire he tries to have
/// something for the hero's class.
fn wirt_item(hero: &Character, rng: &mut Rng) -> Item {
    let mut item = worth_at_most(MAX_WIRT_VALUE, made::WIRT, hero.level, rng);
    let mut tries = 1;
    while rng.hellfire()
        && tries < WIRT_TRIES
        && (!suits(&item, hero)
            || tries < WIRT_CLASS_TRIES && not_for(hero.class.class, item.kind()))
    {
        item = worth_at_most(MAX_WIRT_VALUE, made::WIRT, hero.level, rng);
        tries += 1;
    }
    item.identified = true;
    item
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stocked(seed: u64) -> (Shops, Character) {
        let hero = Character::warrior();
        let mut shops = Shops::new();
        shops.restock(&hero, &mut Rng::new(seed));
        (shops, hero)
    }

    #[test]
    fn the_shops_stock_what_the_original_does() {
        for seed in 0..20 {
            let (shops, hero) = stocked(seed);
            assert_eq!(
                Shops::level(&hero),
                6,
                "a new hero: level 0 + 2, at least 6"
            );
            assert!((10..=19).contains(&shops.smith.len()));
            assert!(shops.smith.iter().all(|i| {
                i.quality == Quality::Normal
                    && i.durability == i.max_durability
                    && smith_ok(i.data(), false)
                    && i.data().min_level <= 6
            }));
            assert!(shops.premium.iter().all(|p| {
                p.as_ref()
                    .is_some_and(|i| i.quality == Quality::Magic && i.identified)
            }));
            assert!((10..=17).contains(&shops.witch.len()));
            assert_eq!(shops.witch[2].name, "Scroll of Town Portal");
            assert!((10..=17).contains(&shops.healer.len()));
            assert_eq!(shops.healer[0].name, "Potion of Healing");
            assert!(shops.healer[2..].iter().all(|i| healer_ok(i.data())));
            let wirt = shops.wirt.as_ref().unwrap();
            assert_eq!(wirt.quality, Quality::Magic);
            assert!(wirt.price() <= MAX_WIRT_VALUE[0]);
        }
    }

    #[test]
    fn buying_pays_and_puts_potions_in_the_belt() {
        let (mut shops, mut hero) = stocked(1);
        hero.inventory.add_gold(1000);
        let gold = hero.inventory.gold();
        let healer_count = shops.healer.len();
        shops.buy(Stock::Healer, 0, &mut hero).unwrap();
        assert_eq!(hero.inventory.gold(), gold - 50);
        assert_eq!(
            hero.inventory.belt(2).map(|i| i.name.as_str()),
            Some("Potion of Healing")
        );
        assert_eq!(
            shops.healer.len(),
            healer_count,
            "pinned items never run out"
        );

        let smith_count = shops.smith.len();
        let price = shops.smith[0].price();
        if price <= hero.inventory.gold() {
            shops.buy(Stock::Smith, 0, &mut hero).unwrap();
            assert_eq!(shops.smith.len(), smith_count - 1);
        }
        hero.inventory.take_gold(hero.inventory.gold());
        assert_eq!(
            shops.buy(Stock::Healer, 0, &mut hero),
            Err(ShopError::NoGold)
        );
    }

    #[test]
    fn selling_repairing_and_identifying() {
        let mut hero = Character::warrior();
        // The starting Club sits in the inventory.
        let club = hero
            .inventory
            .grid()
            .iter()
            .position(|g| g.item.name == "Club")
            .unwrap();
        let club_price = hero.inventory.grid()[club].item.price();
        let gold = hero.inventory.gold();
        assert_eq!(
            sell(&mut hero, Place::Grid(club), Buyer::Witch),
            Err(ShopError::NotPossible)
        );
        assert_eq!(
            sell(&mut hero, Place::Grid(club), Buyer::Smith),
            Ok(club_price / 4)
        );
        assert_eq!(hero.inventory.gold(), gold + club_price / 4);

        // A worn sword: half its price × the share lost.
        let hand = Place::Body(BodySlot::LeftHand);
        let sword = hero.inventory.body_mut(BodySlot::LeftHand).unwrap();
        sword.durability = sword.max_durability / 2;
        let expected = sword.value / 2 / 2;
        assert_eq!(
            repair_cost(item_at(&hero, hand).unwrap()),
            Some(expected.max(1))
        );
        repair(&mut hero, hand).unwrap();
        let sword = item_at(&hero, hand).unwrap();
        assert_eq!(sword.durability, sword.max_durability);
        assert_eq!(repair(&mut hero, hand), Err(ShopError::NotPossible));

        // Identifying a magic ring makes its powers count.
        let mut ring = Item::plain(base("ring"), 5, &mut Rng::new(3));
        ring.add_magic(5, 10, true, false, &mut Rng::new(4));
        ring.identified = false;
        hero.inventory.wear(ring, BodySlot::LeftRing).unwrap();
        let place = Place::Body(BodySlot::LeftRing);
        hero.inventory.add_gold(500);
        let gold = hero.inventory.gold();
        identify(&mut hero, place).unwrap();
        assert!(item_at(&hero, place).unwrap().identified);
        assert_eq!(hero.inventory.gold(), gold - IDENTIFY_COST);
        assert_eq!(identify(&mut hero, place), Err(ShopError::NotPossible));
    }

    #[test]
    fn premium_items_move_up_with_the_hero() {
        let (mut shops, mut hero) = stocked(9);
        let before = shops.premium.clone();
        hero.level = 2;
        shops.restock(&hero, &mut Rng::new(10));
        assert_eq!(shops.premium[0], before[2]);
        assert_eq!(shops.premium[1], before[3]);
        assert_eq!(shops.premium[2], before[4]);
        assert_eq!(shops.premium[4], before[5]);
        assert!(shops.premium.iter().all(Option::is_some));
    }

    #[test]
    fn adria_recharges_staves() {
        let mut hero = Character::starting(Class::Sorcerer);
        let hand = Place::Body(BodySlot::LeftHand);
        assert_eq!(recharge(&mut hero, hand), Err(ShopError::NotPossible));
        hero.inventory.body_mut(BodySlot::LeftHand).unwrap().charges = 10;
        let staff = hero.inventory.body(BodySlot::LeftHand).unwrap();
        let full = staff.value + spells()[staff.spell.unwrap()].charge_price;
        // 30 of 40 charges used.
        assert_eq!(recharge_cost(staff), Some(full * 30 / 80));
        hero.inventory.add_gold(1000);
        let before = hero.inventory.gold();
        recharge(&mut hero, hand).unwrap();
        assert_eq!(before - hero.inventory.gold(), full * 30 / 80);
        assert_eq!(hero.staff().unwrap().charges, 40);
    }

    #[test]
    fn paying_with_whole_piles_still_works_on_the_right_item() {
        let mut rng = Rng::new(1);
        let mut hero = Character::starting(Class::Warrior);
        let had = hero.inventory.gold();
        hero.inventory.take_gold(had);
        hero.inventory.add_gold(IDENTIFY_COST); // in front of the items
        for index in [3, 40] {
            let item = Item::unique_item(index, &mut rng);
            hero.inventory.auto_place(item).unwrap();
        }
        let grid = hero.inventory.grid();
        let axe = grid.len() - 1;
        let name = grid[axe].item.magic_name.clone();
        hero.inventory.grid_mut(axe).unwrap().identified = false;
        let now = identify(&mut hero, Place::Grid(axe)).unwrap();
        assert_eq!(now, Place::Grid(axe - 1));
        let item = item_at(&hero, now).unwrap();
        assert!(item.identified && item.magic_name == name);
    }
}
