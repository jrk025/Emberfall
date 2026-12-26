//! The control panel at the bottom: life and mana orbs, belt, six buttons,
//! info box and current spell. [`ControlPanel`] is the layout (no GPU),
//! [`PanelArt`] draws it. See `docs/mechanics/ui.md`.

use d1_assets::Assets;
use d1_core::spell::Spell;
use d1_render::{Gpu, Shade, SpriteBatch, SpriteHandle, SpriteRenderer};

use crate::font::{Fonts, TextColor};
use crate::spell_icons::{IconColor, SpellIcons};
use crate::spell_list::draw_hotkey;
use crate::{Rect, load_pictures};

/// Width and height of the panel (its orbs stick out [`DOME`] above it).
pub const PANEL_SIZE: (f32, f32) = (640.0, 128.0);
/// Rows of the panel picture above the panel itself: the orbs' tops.
const DOME: f32 = 16.0;
/// Number of belt slots.
const BELT_SLOTS: usize = 8;
/// The first belt slot's corner; the slots are [`BELT_STEP`] apart.
const BELT: (f32, f32) = (205.0, 5.0);
const BELT_STEP: f32 = 29.0;
/// The info box: corner and size.
const INFO_BOX: Rect = Rect(177.0, 46.0, 288.0, 64.0);
/// The current spell's icon.
const SPELL: Rect = Rect(565.0, 64.0, 56.0, 56.0);
/// The orbs inside the panel.
const LIFE_ORB: Rect = Rect(96.0, -DOME, 88.0, 88.0);
const MANA_ORB: Rect = Rect(464.0, -DOME, 88.0, 88.0);
/// The XP bar with its dark edge, between the orbs on the panel's top edge.
const EXP_BAR: Rect = Rect(184.0, -6.0, 277.0, 5.0);
/// Where the numbers go on the life and mana orbs: their center x (the orbs
/// aren't centered in their pictures) and their top.
const LIFE_TEXT: (f32, f32) = (43.0, 40.0);
const MANA_TEXT: (f32, f32) = (40.0, 40.0);
/// What the mouse points at is lit in this color.
const LIGHT: [u8; 3] = [255, 224, 150];
/// How many steps an orb empties in.
pub const ORB_STEPS: u32 = 80;
/// The picture row below which an orb has no liquid.
const ORB_BOTTOM: u32 = 85;

/// A button of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// Opens the character panel.
    Character,
    /// Opens the quest log.
    Quests,
    /// Shows the automap.
    Map,
    /// Opens the game menu.
    Menu,
    /// Opens the inventory.
    Inventory,
    /// Opens the spell book.
    Spells,
    /// The red "+" above the panel while there are stat points to spend.
    LevelUp,
}

impl Button {
    /// The buttons on the panel itself, in the order of their pictures.
    const ON_PANEL: [Button; 6] = [
        Button::Character,
        Button::Quests,
        Button::Map,
        Button::Menu,
        Button::Inventory,
        Button::Spells,
    ];

    fn rect(self) -> Rect {
        match self {
            Button::Character => Rect(9.0, 9.0, 71.0, 19.0),
            Button::Quests => Rect(9.0, 35.0, 71.0, 19.0),
            Button::Map => Rect(9.0, 75.0, 71.0, 19.0),
            Button::Menu => Rect(9.0, 101.0, 71.0, 19.0),
            Button::Inventory => Rect(560.0, 9.0, 71.0, 19.0),
            Button::Spells => Rect(560.0, 35.0, 71.0, 19.0),
            Button::LevelUp => Rect(40.0, -39.0, 41.0, 22.0),
        }
    }

    /// What the button does, for the info box.
    pub fn description(self) -> &'static str {
        match self {
            Button::Character => "CHARACTER",
            Button::Quests => "QUEST LOG",
            Button::Map => "MAP",
            Button::Menu => "GAME MENU",
            Button::Inventory => "INVENTORY",
            Button::Spells => "SPELL BOOK",
            Button::LevelUp => "SPEND STAT POINTS",
        }
    }
}

/// Something on the panel the mouse can point at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelSpot {
    /// A button.
    Button(Button),
    /// The current spell.
    Spell,
    /// The life orb.
    Life,
    /// The mana orb.
    Mana,
    /// The XP bar.
    Exp,
}

/// Where the panel is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ControlPanel {
    /// The panel's top-left corner (the orbs reach a little above it).
    pub corner: [f32; 2],
}

impl ControlPanel {
    /// Centered at the bottom of a `ui_size` screen.
    pub fn new(ui_size: (f32, f32)) -> ControlPanel {
        ControlPanel {
            corner: [
                ((ui_size.0 - PANEL_SIZE.0) / 2.0).round(),
                (ui_size.1 - PANEL_SIZE.1).round(),
            ],
        }
    }

    /// The middle of the life orb's top edge, on the screen.
    pub fn life_orb_top(&self) -> [f32; 2] {
        let x = self.corner[0] + LIFE_ORB.0 + LIFE_ORB.2 / 2.0;
        [x, self.corner[1] + LIFE_ORB.1]
    }

    fn local(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (x - self.corner[0], y - self.corner[1])
    }

    /// True if `point` is on the panel.
    pub fn contains(&self, point: (f32, f32)) -> bool {
        Rect(0.0, 0.0, PANEL_SIZE.0, PANEL_SIZE.1).contains(self.local(point))
    }

    /// What is under `point`. The level-up button only counts while it's
    /// shown (`level_up`).
    pub fn spot_at(&self, point: (f32, f32), level_up: bool) -> Option<PanelSpot> {
        let p = self.local(point);
        if level_up && Button::LevelUp.rect().contains(p) {
            return Some(PanelSpot::Button(Button::LevelUp));
        }
        if !self.contains(point) {
            return None;
        }
        let button = Button::ON_PANEL.into_iter().find(|b| b.rect().contains(p));
        if let Some(button) = button {
            return Some(PanelSpot::Button(button));
        }
        [
            (SPELL, PanelSpot::Spell),
            (LIFE_ORB, PanelSpot::Life),
            (MANA_ORB, PanelSpot::Mana),
        ]
        .into_iter()
        .find_map(|(rect, spot)| rect.contains(p).then_some(spot))
    }

    /// True if `point` is on the XP bar.
    pub fn on_exp_bar(&self, point: (f32, f32)) -> bool {
        EXP_BAR.contains(self.local(point))
    }

    /// The highest point of the panel (UI units from the top of the
    /// screen): the orbs' domes.
    pub fn top(&self) -> f32 {
        self.corner[1] - DOME
    }

    /// The first belt slot's top-left corner.
    pub fn belt(&self) -> [f32; 2] {
        [self.corner[0] + BELT.0, self.corner[1] + BELT.1]
    }

    /// The belt slot under `point`.
    pub fn belt_slot_at(&self, point: (f32, f32)) -> Option<usize> {
        let p = self.local(point);
        let belt = Rect(BELT.0, BELT.1, BELT_STEP * BELT_SLOTS as f32, BELT_STEP);
        belt.contains(p)
            .then(|| ((p.0 - BELT.0) / BELT_STEP) as usize)
    }
}

/// How full an orb is, in [`ORB_STEPS`]ths.
pub fn orb_fill(now: i32, max: i32) -> u32 {
    if max <= 0 {
        return 0;
    }
    let steps = i64::from(now.max(0)) * i64::from(ORB_STEPS) / i64::from(max);
    (steps as u32).min(ORB_STEPS)
}

/// The rows of the empty orb's picture that cover the full one. Even a
/// full orb has the glass top of the empty one.
fn empty_rows(fill: u32) -> std::ops::Range<u32> {
    0..ORB_BOTTOM - fill.min(ORB_STEPS)
}

/// What the panel shows this frame.
pub struct PanelView<'a> {
    /// How full the life orb is ([`orb_fill`]).
    pub life: u32,
    /// How full the mana orb is.
    pub mana: u32,
    /// The button held down with the mouse.
    pub pressed: Option<Button>,
    /// The spell a right click casts.
    pub spell: Option<(Spell, IconColor)>,
    /// The name of the hotkey that picks that spell.
    pub hotkey: Option<&'a str>,
    /// What the mouse points at, or has just left, lit from 0 to 1.
    pub lit: &'a [(PanelSpot, f32)],
    /// Life and the most of it, and the same for mana, as the orbs show them.
    pub numbers: [(i32, i32); 2],
    /// The hero was just hurt or is close to death: life is written in red.
    pub alarm: bool,
    /// The hero's level and how full the XP bar is, 0 to 1. `None`: neither is
    /// shown.
    pub exp: Option<(i32, f32)>,
    /// There are stat points to spend: show the level-up button.
    pub level_up: bool,
    /// The lines in the info box.
    pub info: &'a [(String, TextColor)],
}

/// The panel's original art, on the GPU.
pub struct PanelArt {
    panel: SpriteHandle,
    /// The empty life and mana orbs.
    empty_orbs: [SpriteHandle; 2],
    /// The held-down buttons, in the order of [`Button::ON_PANEL`].
    pressed: Vec<SpriteHandle>,
    /// The level-up button, up and down.
    level_up: [SpriteHandle; 2],
    /// The spell icons.
    pub icons: SpellIcons,
}

impl PanelArt {
    /// Loads the art from the game data.
    pub fn load(
        assets: &mut Assets,
        sprites: &mut SpriteRenderer,
        gpu: &Gpu,
    ) -> Result<PanelArt, String> {
        let mut pictures = |file: &str, recolor: &dyn Fn(u8) -> u8| {
            load_pictures(assets, sprites, gpu, file, recolor)
        };
        let plain = |index| index;
        let panel = pictures("ctrlpan\\panel8.cel", &plain)?[0];
        let orbs = pictures("ctrlpan\\p8bulbs.cel", &plain)?;
        let pressed = pictures("ctrlpan\\panel8bu.cel", &plain)?;
        let plus = pictures("data\\charbut.cel", &plain)?;
        let icons = SpellIcons::load(assets, sprites, gpu)?;
        Ok(PanelArt {
            panel,
            empty_orbs: [orbs[0], orbs[1]],
            pressed,
            level_up: [plus[1], plus[2]],
            icons,
        })
    }

    /// Adds the panel to `batch` (without the belt's items).
    pub fn draw(
        &self,
        batch: &mut SpriteBatch,
        fonts: &Fonts,
        place: &ControlPanel,
        view: &PanelView,
    ) {
        let [x, y] = place.corner;
        let at = |rect: Rect| [x + rect.0, y + rect.1];
        // The panel picture has full orbs; the empty part covers them.
        batch.sprite(self.panel, [x, y - DOME], Shade::PLAIN);
        for (orb, rect, fill) in [
            (self.empty_orbs[0], LIFE_ORB, view.life),
            (self.empty_orbs[1], MANA_ORB, view.mana),
        ] {
            let columns = 0..rect.2 as u32;
            batch.sprite_part(orb, at(rect), columns, empty_rows(fill), Shade::PLAIN);
        }
        let life_color = if view.alarm {
            TextColor::Red
        } else {
            TextColor::White
        };
        for (rect, place, (now, max), color) in [
            (LIFE_ORB, LIFE_TEXT, view.numbers[0], life_color),
            (MANA_ORB, MANA_TEXT, view.numbers[1], TextColor::White),
        ] {
            let [left, top] = at(rect);
            let middle = [left + place.0, top + place.1];
            let text = format!("{now}/{max}");
            fonts.small.draw_outlined(batch, &text, middle, color);
        }
        for (button, &picture) in Button::ON_PANEL.into_iter().zip(&self.pressed) {
            if view.pressed == Some(button) {
                batch.sprite(picture, at(button.rect()), Shade::PLAIN);
            }
        }
        self.icons.draw_large(batch, view.spell, at(SPELL));
        for &(spot, strength) in view.lit {
            let rect = match spot {
                PanelSpot::Button(Button::LevelUp) if !view.level_up => continue,
                PanelSpot::Button(button) => button.rect(),
                PanelSpot::Spell => SPELL,
                PanelSpot::Life | PanelSpot::Mana | PanelSpot::Exp => continue,
            };
            let [r, g, b] = LIGHT;
            let color = [r, g, b, (44.0 * strength) as u8];
            batch.rect(at(rect), [rect.2, rect.3], color);
        }
        if let Some(key) = view.hotkey {
            draw_hotkey(batch, &fonts.small, key, at(SPELL));
        }
        if view.level_up {
            let down = view.pressed == Some(Button::LevelUp);
            let rect = Button::LevelUp.rect();
            batch.sprite(self.level_up[usize::from(down)], at(rect), Shade::PLAIN);
            let label_at = [x + rect.0 + rect.2 / 2.0, y + rect.1 - 14.0];
            let white = TextColor::White;
            fonts
                .small
                .draw_centered(batch, "LEVEL UP", label_at, white);
        }
        if let Some((level, full)) = view.exp {
            let [left, top] = at(EXP_BAR);
            draw_exp_bar(batch, [left, top], full);
            let above = [left + (EXP_BAR.2 / 2.0).floor(), top - 14.0];
            let text = format!("LEVEL {level}");
            fonts
                .small
                .draw_outlined(batch, &text, above, TextColor::Gold);
        }
        draw_info(batch, fonts, at(INFO_BOX), view.info);
    }
}

impl PanelArt {
    /// Draws the empty belt slot `slot` again as `shade` says (the colored
    /// background of an item).
    pub fn draw_belt_slot(
        &self,
        batch: &mut SpriteBatch,
        place: &ControlPanel,
        slot: usize,
        shade: Shade,
    ) {
        let [x, y] = place.corner;
        let left = (BELT.0 + slot as f32 * BELT_STEP) as u32;
        let top = (DOME + BELT.1) as u32 + 1;
        let side = BELT_STEP as u32 - 1;
        let (columns, rows) = (left..left + side, top..top + side);
        batch.sprite_part(self.panel, [x, y - DOME], columns, rows, shade);
    }
}

/// Draws the XP bar at `corner`, `full` from 0 to 1: a thin gold line in ten
/// parts.
fn draw_exp_bar(batch: &mut SpriteBatch, [x, y]: [f32; 2], full: f32) {
    const EDGE: [u8; 4] = [0, 0, 0, 255];
    let (width, height) = (EXP_BAR.2 - 2.0, EXP_BAR.3 - 2.0);
    let (left, top) = (x + 1.0, y + 1.0);
    batch.rect([x, y], [EXP_BAR.2, EXP_BAR.3], EDGE);
    batch.rect([left, top], [width, height], [52, 44, 30, 255]);
    let gold = (width * full.clamp(0.0, 1.0)).round();
    batch.rect([left, top], [gold, height], [196, 160, 90, 255]);
    batch.rect([left, top], [gold, 1.0], [236, 208, 140, 255]);
    for part in 1..10 {
        let line = left + (width * part as f32 / 10.0).floor();
        batch.rect([line, top], [1.0, height], EDGE);
    }
}

/// Writes `lines` in the middle of the info box at `corner`, further apart
/// the fewer there are.
fn draw_info(
    batch: &mut SpriteBatch,
    fonts: &Fonts,
    corner: [f32; 2],
    lines: &[(String, TextColor)],
) {
    let font = &fonts.small;
    let fitting: Vec<(String, TextColor)> = lines
        .iter()
        .flat_map(|(text, color)| {
            let width = INFO_BOX.2 - 4.0;
            let parts = if font.width(text) <= width {
                vec![text.clone()]
            } else {
                font.metrics().wrap(text, width)
            };
            parts.into_iter().map(|part| (part, *color))
        })
        .collect();
    let center = corner[0] + INFO_BOX.2 / 2.0;
    for ((text, color), y) in fitting.iter().zip(info_rows(fitting.len())) {
        font.draw_centered(batch, text, [center, corner[1] + y], *color);
    }
}

/// The top of each of `count` lines in the info box.
fn info_rows(count: usize) -> impl Iterator<Item = f32> {
    let space = match count {
        0 | 1 => 18.0,
        2 => 12.0,
        3 => 6.0,
        4 => 3.0,
        _ => 0.0,
    };
    let step = crate::FontSize::Small.line_height() + space;
    let height = count as f32 * step - space;
    let top = ((INFO_BOX.3 - height) / 2.0).round().max(0.0);
    (0..count).map(move |i| top + i as f32 * step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_is_centered_at_the_bottom() {
        let wide = ControlPanel::new((960.0, 540.0));
        assert_eq!(wide.corner, [160.0, 412.0]);
        assert!(wide.contains((160.0, 412.0)) && !wide.contains((159.0, 500.0)));
        // Classic 4:3: where the original has it.
        assert_eq!(ControlPanel::new((640.0, 480.0)).corner, [0.0, 352.0]);
    }

    #[test]
    fn the_mouse_finds_buttons_spell_orbs_and_belt() {
        let panel = ControlPanel::new((640.0, 480.0));
        let at = |x: f32, y: f32| panel.spot_at((x, 352.0 + y), true);
        assert_eq!(at(10.0, 10.0), Some(PanelSpot::Button(Button::Character)));
        assert_eq!(at(79.0, 119.0), Some(PanelSpot::Button(Button::Menu)));
        assert_eq!(at(600.0, 40.0), Some(PanelSpot::Button(Button::Spells)));
        assert_eq!(at(590.0, 90.0), Some(PanelSpot::Spell));
        assert_eq!(at(140.0, 30.0), Some(PanelSpot::Life));
        assert_eq!(at(500.0, 30.0), Some(PanelSpot::Mana));
        assert_eq!(at(320.0, 80.0), None, "the info box");
        assert_eq!(at(60.0, -30.0), Some(PanelSpot::Button(Button::LevelUp)));
        assert_eq!(panel.spot_at((60.0, 322.0), false), None, "not shown");
        assert!(panel.on_exp_bar((320.0, 348.0)));
        assert!(!panel.on_exp_bar((320.0, 352.0)) && !panel.on_exp_bar((470.0, 348.0)));
        assert_eq!(panel.belt_slot_at((205.0, 360.0)), Some(0));
        assert_eq!(panel.belt_slot_at((436.0, 360.0)), Some(7));
        assert_eq!(panel.belt_slot_at((437.0, 360.0)), None);
    }

    #[test]
    fn orbs_empty_from_the_top() {
        assert_eq!(orb_fill(70, 70), 80);
        assert_eq!(orb_fill(35, 70), 40);
        assert_eq!(orb_fill(-64, 70), 0);
        assert_eq!(orb_fill(90, 70), 80);
        assert_eq!(orb_fill(5, 0), 0);
        assert_eq!(empty_rows(80), 0..5);
        assert_eq!(empty_rows(0), 0..85);
    }

    #[test]
    fn info_lines_are_spread_around_the_middle() {
        assert_eq!(info_rows(1).collect::<Vec<_>>(), [26.0]);
        assert_eq!(info_rows(2).collect::<Vec<_>>(), [14.0, 38.0]);
        let five: Vec<_> = info_rows(5).collect();
        assert!(five[0] >= 0.0 && five[4] + 12.0 <= INFO_BOX.3);
    }
}
