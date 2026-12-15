//! The character panel on the left: the hero's stats and the "+" buttons
//! for spending stat points. The art has the boxes and labels; we write the
//! values. See `docs/mechanics/ui.md`.

use d1_assets::Assets;
use d1_core::character::{Character, MAX_RESIST, POINT, Stat};
use d1_render::{Gpu, Shade, SpriteBatch, SpriteHandle, SpriteRenderer};

use crate::font::{Font, TextColor};
use crate::{Rect, load_pictures};

/// The whole panel, in the top-left corner of the screen.
const PANEL: Rect = Rect(0.0, 0.0, 320.0, 352.0);
/// How far below the top of its box a value's text starts.
const TEXT_TOP: f32 = 9.0;
/// Size of a "+" button.
const PLUS_SIZE: (f32, f32) = (41.0, 22.0);
/// The stats from top to bottom, each with the top of its boxes and of its
/// "+" button.
const STATS: [(Stat, f32, f32); 4] = [
    (Stat::Strength, 135.0, 136.0),
    (Stat::Magic, 163.0, 164.0),
    (Stat::Dexterity, 191.0, 193.0),
    (Stat::Vitality, 219.0, 221.0),
];
/// Left edge and width of the boxes in each column.
const BASE: (f32, f32) = (88.0, 45.0);
const NOW: (f32, f32) = (135.0, 45.0);
const WIDE: (f32, f32) = (211.0, 99.0);
const RIGHT: (f32, f32) = (253.0, 57.0);

/// Where things are on the panel (needs no GPU).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharacterPanel;

impl CharacterPanel {
    /// True if `point` is on the panel.
    pub fn contains(point: (f32, f32)) -> bool {
        PANEL.contains(point)
    }

    /// The stat whose "+" button is at `point`. A button is only there
    /// while a point can go into its stat.
    pub fn plus_at(point: (f32, f32), hero: &Character) -> Option<Stat> {
        STATS
            .into_iter()
            .find(|&(stat, _, top)| hero.can_raise(stat) && plus_rect(top).contains(point))
            .map(|(stat, _, _)| stat)
    }

    /// Where a pointer is put when the panel opens: on the first "+"
    /// button, or the middle without one.
    pub fn first_place(hero: &Character) -> (f32, f32) {
        STATS
            .into_iter()
            .find(|&(stat, _, _)| hero.can_raise(stat))
            .map_or(PANEL.middle(), |(_, _, top)| plus_rect(top).middle())
    }
}

/// The "+" button at height `top`; it covers the stat's "now" box.
fn plus_rect(top: f32) -> Rect {
    Rect(137.0, top, PLUS_SIZE.0, PLUS_SIZE.1)
}

/// A value on the panel.
#[derive(Debug, Clone, PartialEq)]
struct Value {
    /// Left edge and width of its box.
    column: (f32, f32),
    /// Top of its box.
    top: f32,
    text: String,
    color: TextColor,
}

/// Blue for something items make better, red for worse.
fn bonus_color(bonus: i32) -> TextColor {
    match bonus {
        1.. => TextColor::Blue,
        0 => TextColor::White,
        _ => TextColor::Red,
    }
}

/// Everything the panel says about `hero`.
fn values(hero: &Character) -> Vec<Value> {
    let mut values = Vec::new();
    let mut add = |column, top, text: String, color| {
        values.push(Value {
            column,
            top,
            text,
            color,
        });
    };
    let white = TextColor::White;
    add((9.0, 150.0), 14.0, hero.name.clone(), white);
    add((161.0, 149.0), 14.0, hero.class.name.to_string(), white);
    add((57.0, 57.0), 52.0, hero.level.to_string(), white);
    add(WIDE, 52.0, hero.exp.to_string(), white);
    match hero.next_level_exp() {
        Some(exp) => add(WIDE, 80.0, exp.to_string(), white),
        None => add(WIDE, 80.0, "NONE".into(), TextColor::Gold),
    }
    add(WIDE, 127.0, hero.inventory.gold().to_string(), white);

    for (stat, top, _) in STATS {
        let (base, now) = (hero.base_stat(stat), hero.stat(stat));
        let highest = base == hero.class.max[stat.index()];
        let base_color = if highest { TextColor::Gold } else { white };
        add(BASE, top, base.to_string(), base_color);
        add(NOW, top, now.to_string(), bonus_color(now - base));
    }
    let points = hero.points_to_spend();
    if points > 0 {
        add(BASE, 248.0, points.to_string(), TextColor::Red);
    }

    let gear = &hero.gear;
    for (top, now, max, from_items) in [
        (284.0, hero.life, hero.max_life, gear.life),
        (312.0, hero.mana, hero.max_mana, gear.mana),
    ] {
        let raised = if from_items > 0 {
            TextColor::Blue
        } else {
            white
        };
        let now_color = if now == max { raised } else { TextColor::Red };
        add(BASE, top, (max / POINT).to_string(), raised);
        add(NOW, top, (now.max(0) / POINT).to_string(), now_color);
    }

    let bonuses = &gear.bonuses;
    let armor_color = bonus_color(bonuses.armor_percent);
    add(RIGHT, 163.0, hero.armor().to_string(), armor_color);
    let to_hit = format!("{}%", hero.shown_to_hit());
    add(RIGHT, 191.0, to_hit, bonus_color(bonuses.to_hit));
    let (low, high) = hero.shown_damage();
    let damage_color = bonus_color(bonuses.damage_percent);
    add(RIGHT, 219.0, format!("{low}-{high}"), damage_color);

    let [fire, lightning, magic] = gear.resists;
    for (top, resist) in [(256.0, magic), (284.0, fire), (313.0, lightning)] {
        let color = if resist >= MAX_RESIST {
            TextColor::Gold
        } else {
            bonus_color(resist)
        };
        add(RIGHT, top, format!("{resist}%"), color);
    }
    values
}

/// The panel's original art, on the GPU.
pub struct CharacterArt {
    panel: SpriteHandle,
    /// The "+" buttons in [`STATS`] order: up and down.
    plus: [[SpriteHandle; 2]; 4],
}

impl CharacterArt {
    /// Loads the art from the game data.
    pub fn load(
        assets: &mut Assets,
        sprites: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<CharacterArt, String> {
        let panel = load_pictures(assets, sprites, gpu, "data\\char.cel", &|i| i)?[0];
        // The first picture is an old quest log button.
        let buttons = load_pictures(assets, sprites, gpu, "data\\charbut.cel", &|i| i)?;
        let plus = std::array::from_fn(|i| [buttons[1 + 2 * i], buttons[2 + 2 * i]]);
        Ok(CharacterArt { panel, plus })
    }

    /// Adds the panel with `hero`'s numbers to `batch`; `pressed` is the
    /// "+" button held down with the mouse.
    pub fn draw(
        &self,
        batch: &mut SpriteBatch,
        font: &Font,
        hero: &Character,
        pressed: Option<Stat>,
    ) {
        batch.sprite(self.panel, [PANEL.0, PANEL.1], Shade::PLAIN);
        for value in values(hero) {
            let (left, width) = value.column;
            let center = [(left + width / 2.0).floor(), value.top + TEXT_TOP];
            font.draw_centered(batch, &value.text, center, value.color);
        }
        for ((stat, _, top), pictures) in STATS.into_iter().zip(self.plus) {
            if hero.can_raise(stat) {
                let rect = plus_rect(top);
                let picture = pictures[usize::from(pressed == Some(stat))];
                batch.sprite(picture, [rect.0, rect.1], Shade::PLAIN);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value in the box at `column`, `top`.
    fn value(hero: &Character, column: (f32, f32), top: f32) -> Option<(String, TextColor)> {
        values(hero)
            .into_iter()
            .find(|v| v.column == column && v.top == top)
            .map(|v| (v.text, v.color))
    }

    #[test]
    fn plus_buttons_are_there_only_while_points_are_left() {
        let mut hero = Character::warrior();
        let vitality = (150.0, 230.0);
        assert_eq!(CharacterPanel::plus_at(vitality, &hero), None);
        hero.stat_points = 5;
        let plus = |p| CharacterPanel::plus_at(p, &hero);
        assert_eq!(plus(vitality), Some(Stat::Vitality));
        assert_eq!(plus((150.0, 145.0)), Some(Stat::Strength));
        assert_eq!(plus((100.0, 145.0)), None, "the base value's box");
        assert!(CharacterPanel::contains(vitality));
        assert!(!CharacterPanel::contains((321.0, 100.0)));
    }

    #[test]
    fn a_stat_at_its_highest_is_gold_and_has_no_button() {
        let mut hero = Character::warrior();
        hero.stat_points = 5;
        let missing = hero.class.max[0] - hero.base_stat(Stat::Strength);
        hero.change_base_stat(Stat::Strength, missing);
        assert_eq!(CharacterPanel::plus_at((150.0, 145.0), &hero), None);
        let strength = value(&hero, BASE, 135.0);
        assert_eq!(strength, Some(("250".into(), TextColor::Gold)));
    }

    #[test]
    fn colors_tell_what_items_and_wounds_change() {
        let mut hero = Character::warrior();
        assert_eq!(
            value(&hero, NOW, 284.0),
            Some(("70".into(), TextColor::White))
        );
        hero.life -= 10 * POINT;
        assert_eq!(
            value(&hero, NOW, 284.0),
            Some(("60".into(), TextColor::Red))
        );
        assert_eq!(
            value(&hero, BASE, 284.0),
            Some(("70".into(), TextColor::White))
        );
        hero.gear.bonuses.stats[Stat::Magic.index()] = 5;
        assert_eq!(
            value(&hero, NOW, 163.0),
            Some(("15".into(), TextColor::Blue))
        );
        hero.gear.bonuses.stats[Stat::Magic.index()] = -5;
        assert_eq!(value(&hero, NOW, 163.0), Some(("5".into(), TextColor::Red)));
        hero.gear.resists = [75, 30, 0];
        assert_eq!(
            value(&hero, RIGHT, 284.0),
            Some(("75%".into(), TextColor::Gold))
        );
        assert_eq!(
            value(&hero, RIGHT, 313.0),
            Some(("30%".into(), TextColor::Blue))
        );
    }

    #[test]
    fn points_to_spend_show_only_when_there_are_some() {
        let mut hero = Character::warrior();
        assert_eq!(value(&hero, BASE, 248.0), None);
        hero.stat_points = 5;
        assert_eq!(
            value(&hero, BASE, 248.0),
            Some(("5".into(), TextColor::Red))
        );
    }
}
