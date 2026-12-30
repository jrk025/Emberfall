//! Spells: which ones there are, how a hero gets to cast them (known
//! spells, scrolls, staff charges, the class skill), what they cost, and the
//! class skills that mend items. See `docs/mechanics/spells.md` and
//! `docs/mechanics/classes.md`. What each spell *does* in the world is in
//! `world/magic.rs`.

use crate::character::{Character, Class, MAX_SPELL_LEVEL, POINT, Stat};
use crate::item::{Item, rnd};
use crate::item_data::{self, Misc, SpellData};
use crate::rng::Rng;
use crate::shop::{Place, item_at};

/// Every spell, in the order of `data/spells.ron` (so `spell as usize` is
/// its number in the table).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[allow(missing_docs)] // the names say it
pub enum Spell {
    Firebolt,
    Healing,
    Lightning,
    Flash,
    Identify,
    FireWall,
    TownPortal,
    StoneCurse,
    Infravision,
    Phasing,
    ManaShield,
    Fireball,
    Guardian,
    ChainLightning,
    FlameWave,
    DoomSerpents,
    BloodRitual,
    Nova,
    Invisibility,
    Inferno,
    Golem,
    Rage,
    Teleport,
    Apocalypse,
    Etherealize,
    ItemRepair,
    StaffRecharge,
    TrapDisarm,
    Elemental,
    ChargedBolt,
    HolyBolt,
    Resurrect,
    Telekinesis,
    HealOther,
    BloodStar,
    BoneSpirit,
    // From here on they are only in Hellfire.
    Mana,
    Magi,
    Jester,
    LightningWall,
    Immolation,
    Warp,
    Reflect,
    Berserk,
    RingOfFire,
    Search,
    RuneOfFire,
    RuneOfLight,
    RuneOfNova,
    RuneOfImmolation,
    RuneOfStone,
}

impl Spell {
    /// All spells, in table order.
    pub const ALL: [Spell; 51] = [
        Spell::Firebolt,
        Spell::Healing,
        Spell::Lightning,
        Spell::Flash,
        Spell::Identify,
        Spell::FireWall,
        Spell::TownPortal,
        Spell::StoneCurse,
        Spell::Infravision,
        Spell::Phasing,
        Spell::ManaShield,
        Spell::Fireball,
        Spell::Guardian,
        Spell::ChainLightning,
        Spell::FlameWave,
        Spell::DoomSerpents,
        Spell::BloodRitual,
        Spell::Nova,
        Spell::Invisibility,
        Spell::Inferno,
        Spell::Golem,
        Spell::Rage,
        Spell::Teleport,
        Spell::Apocalypse,
        Spell::Etherealize,
        Spell::ItemRepair,
        Spell::StaffRecharge,
        Spell::TrapDisarm,
        Spell::Elemental,
        Spell::ChargedBolt,
        Spell::HolyBolt,
        Spell::Resurrect,
        Spell::Telekinesis,
        Spell::HealOther,
        Spell::BloodStar,
        Spell::BoneSpirit,
        Spell::Mana,
        Spell::Magi,
        Spell::Jester,
        Spell::LightningWall,
        Spell::Immolation,
        Spell::Warp,
        Spell::Reflect,
        Spell::Berserk,
        Spell::RingOfFire,
        Spell::Search,
        Spell::RuneOfFire,
        Spell::RuneOfLight,
        Spell::RuneOfNova,
        Spell::RuneOfImmolation,
        Spell::RuneOfStone,
    ];

    /// How many of them are in Diablo; the others are only in Hellfire.
    pub const IN_DIABLO: usize = 36;

    /// The spells of Diablo, or those of Hellfire.
    pub fn in_game(hellfire: bool) -> &'static [Spell] {
        let count = if hellfire {
            Spell::ALL.len()
        } else {
            Spell::IN_DIABLO
        };
        &Spell::ALL[..count]
    }

    /// The spell with table number `index`.
    pub fn from_index(index: usize) -> Option<Spell> {
        Spell::ALL.get(index).copied()
    }

    /// Its number in the spell table.
    pub fn index(self) -> usize {
        self as usize
    }

    /// Its row in the spell table.
    pub fn data(self) -> &'static SpellData {
        &item_data::spells()[self.index()]
    }

    /// The shown name.
    pub fn name(self) -> &'static str {
        &self.data().name
    }

    /// Spells we can cast so far. Golem, Berserk, Telekinesis and the unused
    /// ones come later.
    pub fn works(self) -> bool {
        !matches!(
            self,
            Spell::Golem
                | Spell::Berserk
                | Spell::Telekinesis
                | Spell::DoomSerpents
                | Spell::BloodRitual
                | Spell::Invisibility
                | Spell::Rage
                | Spell::Etherealize
        )
    }

    /// Hellfire's runes: stones that lie in wait where they are thrown.
    pub fn is_rune(self) -> bool {
        matches!(
            self,
            Spell::RuneOfFire
                | Spell::RuneOfLight
                | Spell::RuneOfNova
                | Spell::RuneOfImmolation
                | Spell::RuneOfStone
        )
    }

    /// Spells for another hero.
    pub fn for_friends(self) -> bool {
        matches!(self, Spell::HealOther | Spell::Resurrect)
    }
}

/// Where a cast comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Source {
    /// A learned spell: costs mana.
    Known,
    /// A scroll at this place in the inventory or belt: used up.
    Scroll(Place),
    /// A charge of the staff in hand.
    Staff,
    /// The class skill: free.
    Skill,
}

impl Source {
    /// True if both are the same kind of source (any two scrolls are).
    pub fn same_kind(self, other: Source) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }
}

/// What the spell book says a spell does: lowest and highest amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShownEffect {
    /// Damage points.
    Damage(i32, i32),
    /// Life points given back.
    Heals(i32, i32),
    /// A third of the target's life.
    ThirdOfLife,
}

/// Why a spell can't be cast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastError {
    /// Not enough mana.
    NoMana,
    /// Not learned, the scroll is gone or the staff is empty.
    NotReady,
    /// Can't be cast in town.
    NotInTown,
    /// Not working yet in this engine.
    NotYet,
    /// There is no other hero it would help.
    NoFriend,
}

/// Grows `base` by an eighth per spell level, like many spell effects do.
pub fn scale(mut base: i32, level: i32) -> i32 {
    for _ in 0..level.max(0) {
        base += base / 8;
    }
    base
}

/// The class skill of `class`.
pub fn skill_of(class: Class) -> Spell {
    match class {
        Class::Warrior => Spell::ItemRepair,
        Class::Rogue => Spell::TrapDisarm,
        Class::Sorcerer => Spell::StaffRecharge,
        Class::Monk => Spell::Search,
    }
}

impl Character {
    /// The level `spell` is cast at: what was learned plus items' "+ to all
    /// spell levels", at least 0.
    pub fn spell_level(&self, spell: Spell) -> i32 {
        (self.spell_levels[spell.index()] + self.gear.bonuses.spell_levels).max(0)
    }

    /// True if `spell` has been learned.
    pub fn knows(&self, spell: Spell) -> bool {
        self.spell_levels[spell.index()] > 0
    }

    /// Mana `spell` costs to cast from memory, in 64ths (see "Mana cost" in
    /// `docs/mechanics/spells.md`).
    pub fn mana_cost(&self, spell: Spell) -> i32 {
        let data = spell.data();
        let levels_above_first = (self.spell_level(spell) - 1).max(0);
        let mut adjust = levels_above_first * data.mana_per_level;
        if spell == Spell::Firebolt {
            adjust /= 2;
        }
        let cost = if spell == Spell::Healing {
            data.mana + 2 * self.level - adjust
        } else {
            data.mana - adjust
        };
        let mut cost = cost.max(0) * POINT;
        if self.hellfire && self.class.class == Class::Sorcerer {
            cost /= 2;
        } else if matches!(self.class.class, Class::Rogue | Class::Monk) {
            cost -= cost / 4;
        }
        cost.max(data.min_mana * POINT)
    }

    /// What the spell book says `spell` does when cast from memory, if it
    /// hurts or heals. These are the original's numbers (for spells that
    /// hit many times, about what they do in a second), except that it
    /// shows twice the Elemental's real damage.
    pub fn shown_effect(&self, spell: Spell) -> Option<ShownEffect> {
        let hero = self.level;
        let level = self.spell_level(spell);
        let magic = self.stat(Stat::Magic);
        let damage = match spell {
            Spell::Firebolt => (magic / 8 + level + 1, magic / 8 + level + 10),
            Spell::ChargedBolt => (1, 1 + magic / 4),
            Spell::HolyBolt => (hero + 9, hero + 18),
            Spell::Lightning => (2, 2 + hero),
            Spell::Flash => {
                let least = scale(hero, level) * 3 / 2;
                (least, 2 * least)
            }
            Spell::FireWall | Spell::LightningWall | Spell::RingOfFire => {
                (2 * hero + 4, 2 * hero + 40)
            }
            Spell::Fireball | Spell::RuneOfFire => {
                (scale(2 * hero + 4, level), scale(2 * hero + 40, level))
            }
            Spell::Elemental => (
                scale(2 * hero + 4, level) / 2,
                scale(2 * hero + 40, level) / 2,
            ),
            Spell::Guardian => (scale(hero / 2 + 1, level), scale(hero / 2 + 10, level)),
            Spell::ChainLightning => (4, 4 + 2 * hero),
            Spell::FlameWave => (6 * (hero + 1), 6 * (hero + 1) + 54),
            Spell::Nova | Spell::Immolation | Spell::RuneOfNova | Spell::RuneOfImmolation => (
                5 * scale((hero + 5) / 2, level),
                5 * scale((hero + 30) / 2, level),
            ),
            Spell::Inferno => (3, (hero + 4) * 3 / 2),
            Spell::Golem => (11, 17),
            Spell::Apocalypse => (hero, 6 * hero),
            Spell::BloodStar => {
                let amount = magic / 2 + 3 * level - magic / 8;
                (amount, amount)
            }
            Spell::BoneSpirit => return Some(ShownEffect::ThirdOfLife),
            Spell::Healing | Spell::HealOther => {
                let for_class = |points: i32| match self.class.class {
                    Class::Monk if spell == Spell::HealOther => 3 * points,
                    Class::Warrior | Class::Monk => 2 * points,
                    Class::Rogue => points + points / 2,
                    Class::Sorcerer => points,
                };
                let least = for_class(hero + level + 1);
                let most = for_class(4 * hero + 6 * level + 10);
                return Some(ShownEffect::Heals(least, most));
            }
            _ => return None,
        };
        Some(ShownEffect::Damage(damage.0, damage.1))
    }

    /// Checks that `spell` can be cast from `source` now (`in_town`: the
    /// hero is in town).
    pub fn can_cast(&self, spell: Spell, source: Source, in_town: bool) -> Result<(), CastError> {
        if !spell.works() {
            return Err(CastError::NotYet);
        }
        if in_town && !spell.data().in_town {
            return Err(CastError::NotInTown);
        }
        match source {
            Source::Known => {
                if !self.knows(spell) || self.spell_level(spell) == 0 {
                    return Err(CastError::NotReady);
                }
                if self.mana < self.mana_cost(spell) {
                    return Err(CastError::NoMana);
                }
            }
            Source::Scroll(place) => {
                let is_scroll = item_at(self, place).is_some_and(|i| {
                    i.spell == Some(spell.index())
                        && i.data().misc.is_some_and(Misc::is_thrown_away)
                });
                if !is_scroll {
                    return Err(CastError::NotReady);
                }
            }
            Source::Staff => {
                let staff = self.staff();
                if staff.is_none_or(|s| s.spell != Some(spell.index()) || s.charges <= 0) {
                    return Err(CastError::NotReady);
                }
            }
            Source::Skill => {
                if skill_of(self.class.class) != spell {
                    return Err(CastError::NotReady);
                }
            }
        }
        Ok(())
    }

    /// Everything the hero could pick to cast: the class skill, learned
    /// spells, the scrolls carried (the first one found of each spell, grid
    /// before belt) and the staff's spell while it has charges. Each kind
    /// is in spell-table order.
    pub fn spell_choices(&self) -> Vec<(Spell, Source)> {
        let mut choices = vec![(skill_of(self.class.class), Source::Skill)];
        for spell in Spell::ALL {
            if spell.works() && self.knows(spell) {
                choices.push((spell, Source::Known));
            }
        }
        let mut scrolls: Vec<(Spell, Source)> = Vec::new();
        let grid = (0..self.inventory.grid().len()).map(Place::Grid);
        let belt = (0..8).map(Place::Belt);
        for place in grid.chain(belt) {
            let Some(item) = item_at(self, place) else {
                continue;
            };
            if !matches!(item.data().misc, Some(Misc::Scroll | Misc::TargetedScroll)) {
                continue;
            }
            let Some(spell) = item.spell.and_then(Spell::from_index) else {
                continue;
            };
            let known = scrolls.iter().any(|&(s, _)| s == spell);
            if spell.works() && !known {
                scrolls.push((spell, Source::Scroll(place)));
            }
        }
        scrolls.sort_by_key(|(spell, _)| spell.index());
        choices.extend(scrolls);
        let charged = self.staff().filter(|s| s.charges > 0);
        if let Some(spell) = charged.and_then(|s| s.spell).and_then(Spell::from_index) {
            choices.push((spell, Source::Staff));
        }
        choices
    }

    /// `choice` as it is now: a scroll may have moved to another place.
    /// `None` if the hero can't pick it any more.
    pub fn current_choice(&self, (spell, source): (Spell, Source)) -> Option<(Spell, Source)> {
        let same = |&(s, from): &(Spell, Source)| s == spell && from.same_kind(source);
        self.spell_choices().into_iter().find(same)
    }

    /// How many scrolls of `spell` the hero carries.
    pub fn scroll_count(&self, spell: Spell) -> usize {
        let grid = self.inventory.grid().iter().map(|g| &g.item);
        let belt = (0..8).filter_map(|slot| self.inventory.belt(slot));
        let is_scroll = |item: &&Item| {
            item.spell == Some(spell.index())
                && matches!(item.data().misc, Some(Misc::Scroll | Misc::TargetedScroll))
        };
        grid.chain(belt).filter(is_scroll).count()
    }

    /// The working staff in hand, if any.
    pub fn staff(&self) -> Option<&Item> {
        use crate::inventory::BodySlot;
        [BodySlot::LeftHand, BodySlot::RightHand]
            .into_iter()
            .filter(|&s| self.gear.is_working(s))
            .filter_map(|s| self.inventory.body(s))
            .find(|i| i.data().misc == Some(Misc::Staff) && i.spell.is_some())
    }

    /// Pays for a cast of `spell` from `source` (checked with
    /// [`Character::can_cast`]): mana, the scroll or a staff charge. Blood
    /// Star and Bone Spirit also cost life (5 and 6 points).
    pub fn pay_for(&mut self, spell: Spell, source: Source) {
        match source {
            Source::Known => self.mana = (self.mana - self.mana_cost(spell)).max(0),
            Source::Scroll(place) => match place {
                Place::Grid(i) => {
                    self.inventory.take_from_grid(i);
                }
                Place::Belt(i) => {
                    self.inventory.take_from_belt(i);
                }
                Place::Body(_) => {}
            },
            Source::Staff => {
                use crate::inventory::BodySlot;
                for slot in [BodySlot::LeftHand, BodySlot::RightHand] {
                    if let Some(staff) = self.inventory.body_mut(slot)
                        && staff.spell == Some(spell.index())
                        && staff.charges > 0
                    {
                        staff.charges -= 1;
                        break;
                    }
                }
            }
            Source::Skill => {}
        }
        let life_cost = match spell {
            Spell::BloodStar => 5,
            Spell::BoneSpirit => 6,
            _ => 0,
        };
        if life_cost > 0 {
            // Never kills: the original leaves at least a sliver.
            self.life = (self.life - life_cost * POINT).max(POINT / 2);
        }
    }

    /// Reads a spell book: the spell's level goes up by one (to at most 15)
    /// and the spell's mana cost is added back to mana. Returns false,
    /// changing nothing, if `item` isn't a book.
    pub fn read_book(&mut self, item: &Item) -> bool {
        let Some(spell) = item
            .spell
            .filter(|_| item.data().misc == Some(Misc::Book))
            .and_then(Spell::from_index)
        else {
            return false;
        };
        let level = &mut self.spell_levels[spell.index()];
        *level = (*level + 1).min(MAX_SPELL_LEVEL);
        self.mana = (self.mana + spell.data().mana * POINT).min(self.max_mana);
        true
    }
}

/// The Warrior's skill on `item` at character level `level` (see
/// "Repairing" in `docs/mechanics/classes.md`). Returns false if the item
/// was destroyed (its maximum durability ran out).
pub fn repair_skill(item: &mut Item, level: i32, rng: &mut Rng) -> bool {
    if item.durability == item.max_durability || item.max_durability <= 0 {
        return item.max_durability > 0;
    }
    let level = level.max(1);
    let mut pool = 0;
    loop {
        pool += level + rnd(rng, level);
        item.max_durability -= (item.max_durability / (level + 9)).max(1);
        if item.max_durability <= 0 {
            item.max_durability = 0;
            return false;
        }
        if pool + item.durability >= item.max_durability {
            break;
        }
    }
    item.durability = (item.durability + pool).min(item.max_durability);
    true
}

/// The Sorcerer's skill on staff `item` at character level `level` (see
/// "Recharging" in `docs/mechanics/classes.md`).
pub fn recharge_skill(item: &mut Item, level: i32, rng: &mut Rng) {
    let Some(spell) = item.spell.and_then(Spell::from_index) else {
        return;
    };
    if item.data().misc != Some(Misc::Staff) || item.charges >= item.max_charges {
        return;
    }
    let staff_level = spell.data().staff_level.unwrap_or(1).max(1);
    let step = 1 + rnd(rng, level / staff_level);
    loop {
        item.max_charges -= 1;
        if item.max_charges <= 0 {
            item.max_charges = 0;
            item.charges = 0;
            return;
        }
        item.charges += step;
        if item.charges >= item.max_charges {
            break;
        }
    }
    item.charges = item.charges.min(item.max_charges);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::Class;

    #[test]
    fn the_spell_list_matches_the_table() {
        assert_eq!(Spell::ALL.len(), item_data::spells().len());
        let names = [
            (Spell::Firebolt, "firebolt"),
            (Spell::FireWall, "fire_wall"),
            (Spell::ChainLightning, "chain_lightning"),
            (Spell::Teleport, "teleport"),
            (Spell::ChargedBolt, "charged_bolt"),
            (Spell::BoneSpirit, "bone_spirit"),
        ];
        for (spell, id) in names {
            assert_eq!(spell.data().id, id);
        }
        for (i, spell) in Spell::ALL.iter().enumerate() {
            assert_eq!(spell.index(), i);
        }
    }

    #[test]
    fn spell_effects_grow_by_an_eighth_per_level() {
        assert_eq!(scale(10, 0), 10);
        assert_eq!(scale(10, 1), 11);
        assert_eq!(scale(16, 2), 20); // 16 → 18 → 20
        assert_eq!(scale(100, 3), 141); // 100 → 112 → 126 → 141
    }

    #[test]
    fn mana_costs_follow_the_original() {
        let sorcerer = Character::starting(Class::Sorcerer);
        // Firebolt level 2: 6 − (1 × 1) ÷ 2 = 6 (the half rounds down to 0).
        assert_eq!(sorcerer.mana_cost(Spell::Firebolt), 6 * POINT);
        // Healing for a level 1 hero, level 0 (unknown): 5 + 2 = 7.
        assert_eq!(sorcerer.mana_cost(Spell::Healing), 7 * POINT);
        // Fire Wall: 28, never below the minimum of 16.
        assert_eq!(sorcerer.mana_cost(Spell::FireWall), 28 * POINT);
        let rogue = Character::starting(Class::Rogue);
        // The Rogue pays a quarter less: Fireball 16 → 12 (minimum 10).
        assert_eq!(rogue.mana_cost(Spell::Fireball), 12 * POINT);
        // ... but never below the minimum: Mana Shield 33 → 24.75 → 33.
        assert_eq!(rogue.mana_cost(Spell::ManaShield), 33 * POINT);
    }

    #[test]
    fn the_sorcerer_starts_knowing_firebolt_and_holding_a_staff() {
        let s = Character::starting(Class::Sorcerer);
        assert_eq!(s.spell_level(Spell::Firebolt), 2);
        assert!(s.can_cast(Spell::Firebolt, Source::Known, false).is_ok());
        assert_eq!(
            s.can_cast(Spell::Firebolt, Source::Known, true),
            Err(CastError::NotInTown)
        );
        assert!(s.can_cast(Spell::ChargedBolt, Source::Staff, false).is_ok());
        assert_eq!(s.staff().map(|i| i.charges), Some(40));
        assert_eq!(s.max_mana, 70 * POINT);
        assert_eq!(s.max_life, 30 * POINT);
        let mut s = s;
        s.pay_for(Spell::ChargedBolt, Source::Staff);
        assert_eq!(s.staff().map(|i| i.charges), Some(39));
        s.pay_for(Spell::Firebolt, Source::Known);
        assert_eq!(s.mana, 64 * POINT);
    }

    #[test]
    fn books_teach_and_skills_mend() {
        let mut w = Character::starting(Class::Warrior);
        let mut rng = Rng::new(3);
        let mut book = Item::known(item_data::base("book_1"), &mut rng);
        book.spell = Some(Spell::Firebolt.index());
        assert!(w.read_book(&book));
        assert_eq!(w.spell_level(Spell::Firebolt), 1);

        let mut sword = Item::known(item_data::base("short_sword"), &mut rng);
        sword.durability = 5;
        let max_before = sword.max_durability;
        assert!(repair_skill(&mut sword, 10, &mut rng));
        assert_eq!(sword.durability, sword.max_durability);
        assert!(sword.max_durability < max_before);

        let mut staff = Item::known(item_data::base("sorcerer_short_staff"), &mut rng);
        staff.max_charges = 40;
        staff.charges = 3;
        recharge_skill(&mut staff, 10, &mut rng);
        assert!(staff.charges > 3 && staff.charges == staff.max_charges);
        assert!(staff.max_charges < 40);
    }

    #[test]
    fn choices_follow_the_things_the_hero_carries() {
        let mut s = Character::starting(Class::Sorcerer);
        let mut rng = Rng::new(3);
        let scroll = Item::known(item_data::base("scroll_of_town_portal"), &mut rng);
        s.inventory.auto_place(scroll.clone()).unwrap();
        s.inventory.auto_place(scroll).unwrap();
        assert_eq!(s.scroll_count(Spell::TownPortal), 2);
        let kinds: Vec<Spell> = s.spell_choices().iter().map(|c| c.0).collect();
        use Spell::{ChargedBolt, Firebolt, StaffRecharge, TownPortal};
        assert_eq!(kinds, [StaffRecharge, Firebolt, TownPortal, ChargedBolt]);
        // Reading one leaves the other; then the choice is gone.
        for left in [1, 0] {
            let (spell, source) = s
                .spell_choices()
                .into_iter()
                .find(|c| c.0 == TownPortal)
                .unwrap();
            s.pay_for(spell, source);
            assert_eq!(s.scroll_count(TownPortal), left);
            let now = s.current_choice((spell, source));
            assert_eq!(now.is_some(), left > 0);
        }
        // An empty staff offers nothing.
        for _ in 0..40 {
            s.pay_for(ChargedBolt, Source::Staff);
        }
        assert_eq!(s.current_choice((ChargedBolt, Source::Staff)), None);
    }

    #[test]
    fn the_book_shows_the_originals_numbers() {
        let mut s = Character::starting(Class::Sorcerer);
        s.level = 10;
        s.spell_levels.fill(2);
        let shown = |spell| s.shown_effect(spell);
        use ShownEffect::{Damage, Heals};
        assert_eq!(shown(Spell::Lightning), Some(Damage(2, 12)));
        assert_eq!(shown(Spell::Fireball), Some(Damage(30, 75)));
        assert_eq!(shown(Spell::Healing), Some(Heals(13, 62)));
        assert_eq!(shown(Spell::Phasing), None);
    }
}
