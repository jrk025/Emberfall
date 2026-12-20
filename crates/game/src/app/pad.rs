//! The part of [`App`] for playing with a gamepad (the buttons are listed in
//! docs/controls.md).
//!
//! Depending on what is open ([`PadMode`]), the pad sends menu keys, moves
//! a pointer over the panels, or walks and fights in the world. Targets in
//! the world are picked in `d1_core`'s `world/aim.rs`.

use std::time::Duration;

use d1_core::direction::Direction;
use d1_core::item_data::Misc;
use d1_core::level::GridPos;
use d1_core::monster::MonsterId;
use d1_core::spell::Spell;
use d1_core::world::{Order, Target};
use d1_ui::{CharacterPanel, ControlPanel, MenuKey, SpellBook, SpellList};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::KeyCode;

use super::App;
use super::windows::Pane;
use crate::gamepad::{Arrow, PadButton};
use crate::input::Action;

/// How fast the pointer goes, in UI units per second.
const POINTER_SPEED: f32 = 480.0;
/// How far the D-pad moves the pointer: one cell of the inventory.
const POINTER_STEP: f32 = 29.0;
/// How far ahead of the hero a spell is cast when there is no monster, and
/// how far Teleport goes.
const CAST_AHEAD: u32 = 3;
const TELEPORT_AHEAD: u32 = 6;
/// What the potion buttons drink, the first kind first.
const HEALING: [Misc; 4] = [
    Misc::Healing,
    Misc::FullHealing,
    Misc::Rejuvenation,
    Misc::FullRejuvenation,
];
const MANA: [Misc; 4] = [
    Misc::Mana,
    Misc::FullMana,
    Misc::Rejuvenation,
    Misc::FullRejuvenation,
];

/// What the gamepad does at the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PadMode {
    /// Presses keys for a menu, a shop or a text.
    Keys,
    /// Moves a pointer over the open panels.
    Pointer,
    /// Walks and fights.
    World,
}

/// What the gamepad is in the middle of.
#[derive(Debug, Default)]
pub(super) struct PadPlay {
    /// The player uses the gamepad now, not the mouse.
    pub in_use: bool,
    /// Where the mouse is, in window pixels: moving it ends [`Self::in_use`].
    mouse: Option<(f32, f32)>,
    /// Where the pointer is, in UI units, while there is one.
    pub pointer: Option<(f32, f32)>,
    /// The panel button pressed last, whose panel the pointer goes to.
    panel: Option<PadButton>,
    /// A and X were pressed in the world since the last tick.
    act: bool,
    cast: bool,
    /// The monster A was pressed for. Holding the button fights on, then
    /// takes the next one.
    foe: Option<MonsterId>,
    /// A is held since a fight began.
    fighting: bool,
    /// The hero follows the stick.
    steering: bool,
    /// The hero was told to do something while the stick was pushed this
    /// way. It counts again once he is done, or it is let go or turned.
    ordered: Option<Direction>,
}

impl App {
    /// What the gamepad does now.
    fn pad_mode(&self) -> PadMode {
        let panel = self.panel_open
            || self.inventory_open
            || self.spell_book_open
            || self.spell_list_open
            || self.held.is_some()
            || self.choosing.is_some();
        if self.something_asks() || (self.quest_log_open && !panel) {
            PadMode::Keys
        } else if panel {
            PadMode::Pointer
        } else {
            PadMode::World
        }
    }

    /// True while a menu, a shop or a text wants an answer before anything
    /// else.
    fn something_asks(&self) -> bool {
        self.menu.is_some()
            || self.menu_in_front()
            || self.speech.is_some()
            || self.shop.is_some()
            || self.gold_split.is_some()
    }

    /// Does what the gamepad asks for this frame, except what the hero does
    /// (see [`App::pad_tick`]).
    pub(super) fn use_gamepad(&mut self, elapsed: Duration, event_loop: &ActiveEventLoop) {
        self.gamepad.update(elapsed, self.focused);
        let used = self.gamepad.pad.is_used() || self.pad_play.in_use;
        if self.benchmark.is_some() || !used {
            return;
        }
        self.pad_play.in_use = true;
        if self.in_interlude() {
            self.input.left_button(false);
            if self.gamepad.pad.take_events().iter().any(|&(_, down)| down) {
                self.skip_interlude();
            }
            return;
        }
        let arrow = self.gamepad.pad.arrow(elapsed);
        for (button, down) in self.gamepad.pad.take_events() {
            match self.pad_mode() {
                _ if !down => {
                    if button == PadButton::A {
                        self.input.left_button(false);
                    }
                }
                PadMode::Keys => self.pad_key(button, event_loop),
                PadMode::Pointer | PadMode::World => self.pad_button(button),
            }
        }
        let Some(arrow) = arrow else { return };
        match self.pad_mode() {
            PadMode::Keys => self.pad_arrow(arrow, event_loop),
            // In the spell list the D-pad gives out hotkeys instead.
            PadMode::Pointer if !arrow.by_stick && !self.spell_list_open => {
                self.nudge_pointer(arrow.button);
            }
            _ => {}
        }
    }

    /// A button went down while a menu, a shop or a text is open.
    fn pad_key(&mut self, button: PadButton, event_loop: &ActiveEventLoop) {
        if !self.something_asks() {
            // Only the quest log is open: it leaves the other panels'
            // buttons alone.
            match button {
                PadButton::A => self.type_key(KeyCode::Enter, false, event_loop),
                PadButton::Up | PadButton::Down | PadButton::Left | PadButton::Right => {}
                _ => self.pad_button(button),
            }
            return;
        }
        let still = self.menu_in_front();
        let in_menu = self.menu.is_some() && self.game_menu.is_none();
        let shopping = self.shop.is_some() && self.speech.is_none() && !still;
        let key = match button {
            PadButton::A => KeyCode::Enter,
            PadButton::B => KeyCode::Escape,
            PadButton::Start if in_menu => KeyCode::Enter,
            PadButton::Start if still => KeyCode::Escape,
            PadButton::X if in_menu => KeyCode::Delete,
            PadButton::LeftShoulder if shopping => KeyCode::PageUp,
            PadButton::RightShoulder if shopping => KeyCode::PageDown,
            PadButton::LeftShoulder | PadButton::RightShoulder => {
                if let Some(split) = &mut self.gold_split {
                    let more = button == PadButton::RightShoulder;
                    split.change(if more { 500 } else { -500 });
                }
                return;
            }
            _ => return,
        };
        self.type_key(key, false, event_loop);
        if let Some(menu) = &mut self.menu {
            menu.suggest_name();
        }
    }

    /// An arrow acts while a menu, a shop or a text is open.
    fn pad_arrow(&mut self, arrow: Arrow, event_loop: &ActiveEventLoop) {
        if let Some(split) = &mut self.gold_split {
            split.change(match arrow.button {
                PadButton::Up => 10,
                PadButton::Down => -10,
                PadButton::Right => 1,
                _ => -1,
            });
            return;
        }
        if let Some(menu) = &mut self.menu
            && self.game_menu.is_none()
            && menu.is_typing()
        {
            let event = menu.key(match arrow.button {
                PadButton::Up => MenuKey::NextLetter,
                PadButton::Down => MenuKey::PreviousLetter,
                PadButton::Right => MenuKey::AddLetter,
                _ => MenuKey::Backspace,
            });
            self.handle_menu_event(event, event_loop);
            return;
        }
        let key = match arrow.button {
            PadButton::Up => KeyCode::ArrowUp,
            PadButton::Down => KeyCode::ArrowDown,
            PadButton::Left => KeyCode::ArrowLeft,
            _ => KeyCode::ArrowRight,
        };
        self.type_key(key, arrow.repeat, event_loop);
    }

    /// Presses a key of the keyboard and lets it go again.
    fn type_key(&mut self, key: KeyCode, repeat: bool, event_loop: &ActiveEventLoop) {
        self.use_key(key, None, (true, repeat), false, event_loop);
        self.use_key(key, None, (false, false), false, event_loop);
    }

    /// A button went down in the world or while panels are open.
    fn pad_button(&mut self, button: PadButton) {
        let pointing = self.pad_mode() == PadMode::Pointer;
        let action = match button {
            PadButton::A if pointing => return self.input.left_button(true),
            PadButton::X if pointing => return self.input.right_button(true),
            PadButton::A => {
                self.pad_play.act = true;
                return;
            }
            PadButton::X => {
                self.pad_play.cast = true;
                return;
            }
            PadButton::B if self.any_panel_open() => Action::Quit,
            // Only an item in hand keeps the pointer: back to where it can
            // be put down.
            PadButton::B if pointing => Action::ToggleInventory,
            PadButton::B => return,
            PadButton::LeftShoulder => {
                return self.drink_first_of(&HEALING, "NO HEALING POTION IN YOUR BELT");
            }
            PadButton::RightShoulder => {
                return self.drink_first_of(&MANA, "NO MANA POTION IN YOUR BELT");
            }
            PadButton::Start => return self.open_game_menu(),
            PadButton::Select => Action::ToggleAutomap,
            PadButton::Y => Action::ToggleSpellList,
            PadButton::LeftTrigger => Action::ToggleCharacter,
            PadButton::RightTrigger => Action::ToggleInventory,
            PadButton::LeftStick => Action::ToggleQuestLog,
            PadButton::RightStick => Action::ToggleSpellBook,
            // Over other panels the D-pad moves the pointer.
            _ if pointing && !self.spell_list_open => return,
            PadButton::Up => Action::SpellHotkey(0),
            PadButton::Right => Action::SpellHotkey(1),
            PadButton::Down => Action::SpellHotkey(2),
            PadButton::Left => Action::SpellHotkey(3),
        };
        if !matches!(action, Action::SpellHotkey(_) | Action::ToggleAutomap) {
            // The pointer begins anew on the panel that opens.
            self.pad_play.pointer = None;
            self.pad_play.panel = Some(button);
        }
        self.button_actions.push(action);
    }

    /// True if there is a panel for Esc to close.
    fn any_panel_open(&self) -> bool {
        self.panel_open
            || self.inventory_open
            || self.spell_book_open
            || self.spell_list_open
            || self.quest_log_open
            || self.choosing.is_some()
    }

    /// Drinks the first potion of these kinds in the belt, or says that
    /// there is `none`.
    fn drink_first_of(&mut self, kinds: &[Misc], none: &'static str) {
        let hero = &self.world.player.stats;
        let slot = |&kind: &Misc| hero.belt_slot_with(|misc| misc == kind);
        match kinds.iter().find_map(slot) {
            Some(slot) => self.drink_from_belt(slot),
            None => self.notice = Some((self.world.ticks(), none)),
        }
    }

    /// Moves the pointer one step with the D-pad.
    fn nudge_pointer(&mut self, arrow: PadButton) {
        if let Some((x, y)) = &mut self.pad_play.pointer {
            match arrow {
                PadButton::Up => *y -= POINTER_STEP,
                PadButton::Down => *y += POINTER_STEP,
                PadButton::Left => *x -= POINTER_STEP,
                _ => *x += POINTER_STEP,
            }
        }
    }

    /// Puts the gamepad's pointer in the place of the mouse while there are
    /// panels to point at, and takes the mouse out of the game otherwise.
    pub(super) fn move_pointer(&mut self, elapsed: Duration) {
        if !self.pad_play.in_use {
            return;
        }
        let frame = self.ui_frame();
        let (Some(frame), PadMode::Pointer) = (frame, self.pad_mode()) else {
            self.pad_play.pointer = None;
            self.input.cursor_moved(None);
            return;
        };
        let (right, up) = self.gamepad.pad.pointer_push();
        let far = POINTER_SPEED * elapsed.as_secs_f32().min(0.1);
        let pointer = self.pad_play.pointer;
        let (x, y) = pointer.unwrap_or_else(|| self.first_place(frame.size));
        let at = (
            (x + right * far).clamp(0.0, frame.size.0 - 1.0),
            (y - up * far).clamp(0.0, frame.size.1 - 1.0),
        );
        self.pad_play.pointer = Some(at);
        self.input.cursor_moved(Some(frame.window_position(at)));
    }

    /// Where the pointer appears: on what is most likely wanted of the
    /// panel opened last, or else of the one that is open.
    fn first_place(&self, ui_size: (f32, f32)) -> (f32, f32) {
        let hero = &self.world.player.stats;
        let on_the_right = self.inventory_open || self.spell_book_open;
        let wanted = self.pad_play.panel == Some(PadButton::LeftTrigger);
        if self.spell_list_open {
            let list = SpellList::new(hero, &ControlPanel::new(ui_size));
            if let Some(place) = list.first_place(self.spell) {
                return place;
            }
        }
        // A moved window takes its first place with it.
        let moved = |window, (x, y): (f32, f32)| {
            let [dx, dy] = self.window_offset(window);
            (x + dx, y + dy)
        };
        if self.panel_open && (wanted || !on_the_right) {
            return moved(Pane::Character, CharacterPanel::first_place(hero));
        }
        match self.item_layout() {
            Some(layout) if self.inventory_open => layout.first_place(),
            _ if self.spell_book_open => {
                let book = SpellBook::new(ui_size, self.hellfire());
                moved(Pane::Book, book.first_place())
            }
            _ => (ui_size.0 / 2.0, ui_size.1 / 2.0),
        }
    }

    /// The mouse went to `at` (window pixels) or out of the window. If it
    /// really moved, the player has put the gamepad down.
    pub(super) fn mouse_moved(&mut self, at: Option<(f32, f32)>) {
        // Windows also tells of "moves" that go nowhere.
        let moved = at.is_some() && at != self.pad_play.mouse;
        self.pad_play.mouse = at;
        if moved {
            self.use_mouse();
        }
        if !self.pad_play.in_use {
            self.input.cursor_moved(at);
        }
    }

    /// The player uses the mouse: the game goes by it again.
    pub(super) fn use_mouse(&mut self) {
        if self.pad_play.in_use {
            self.stop_pad_orders();
            self.pad_play.in_use = false;
            self.pad_play.pointer = None;
            self.input.cursor_moved(self.pad_play.mouse);
        }
    }

    /// Whom or what the A button is meant for now.
    pub(super) fn pad_target(&self) -> Option<Target> {
        if !self.pad_play.in_use || self.pad_mode() != PadMode::World || self.dead {
            return None;
        }
        self.foe()
            .map(Target::Monster)
            .or_else(|| self.world.target(self.pad_toward()))
    }

    /// The monster being fought, while it lives and can be seen.
    fn foe(&self) -> Option<MonsterId> {
        self.pad_play.foe.filter(|&id| {
            self.world
                .monsters
                .get(id)
                .is_some_and(|m| self.world.can_aim_at(m))
        })
    }

    /// Where the stick points, or else the hero looks.
    fn pad_toward(&self) -> Direction {
        self.pad_stick().unwrap_or(self.world.player.facing())
    }

    /// Where the stick points, if it is pushed.
    fn pad_stick(&self) -> Option<Direction> {
        let (right, up) = self.gamepad.pad.stick()?;
        Some(Direction::around_stick(right, up)[0])
    }

    /// Forgets what the gamepad was about to make the hero do. If he walks
    /// after the stick he stops.
    fn stop_pad_orders(&mut self) {
        let play = &mut self.pad_play;
        (play.act, play.cast, play.fighting) = (false, false, false);
        (play.foe, play.ordered) = (None, None);
        if std::mem::take(&mut play.steering) {
            self.order(Order::Halt);
        }
    }

    /// Makes the hero do what the gamepad says (once per logic tick).
    pub(super) fn pad_tick(&mut self) {
        if !self.pad_play.in_use {
            return;
        }
        let acts = self.pad_mode() == PadMode::World && self.world.hero_can_act();
        if self.dead && std::mem::take(&mut self.pad_play.act) {
            self.open_game_menu();
        }
        if !acts || self.dead {
            self.stop_pad_orders();
            return;
        }
        let act = std::mem::take(&mut self.pad_play.act);
        let cast = std::mem::take(&mut self.pad_play.cast);
        let held = self.gamepad.pad.is_held(PadButton::A);
        self.pad_play.fighting &= held;
        self.pad_play.foe = self.foe().filter(|_| held);
        let pushed = self.pad_stick();
        if cast {
            let at = self.pad_spell_place();
            self.cast_spell(at);
        } else if act {
            self.pad_act();
        } else if !self.fight_on() {
            self.follow_stick(pushed);
            return;
        }
        self.pad_play.ordered = pushed;
        self.pad_play.steering = false;
    }

    /// While A is held the hero keeps fighting, whoever is next. False if
    /// there is nobody to fight.
    fn fight_on(&mut self) -> bool {
        if !self.pad_play.fighting {
            return false;
        }
        let Some(Target::Monster(id)) = self.pad_target() else {
            return false;
        };
        self.pad_play.foe = Some(id);
        self.order(Order::Attack(id));
        true
    }

    /// Walks where the stick is `pushed`, unless the hero still has
    /// something else to do.
    fn follow_stick(&mut self, pushed: Option<Direction>) {
        let (Some(toward), Some((right, up))) = (pushed, self.gamepad.pad.stick()) else {
            self.pad_play.ordered = None;
            if std::mem::take(&mut self.pad_play.steering) {
                self.order(Order::Halt);
            }
            return;
        };
        // Pushed on the same way, the stick waits for the order to be done.
        let ordered = self.pad_play.ordered;
        let waits = ordered.is_some_and(|before| before.turns_to(toward) < 2);
        if waits && self.world.has_orders() {
            return;
        }
        self.pad_play.ordered = None;
        self.pad_play.steering = true;
        self.order(Order::Steer(right, up));
    }

    /// A was pressed: fights, talks, uses or picks up what is marked, or
    /// swings at nothing.
    fn pad_act(&mut self) {
        match self.pad_target() {
            Some(Target::Monster(id)) => {
                self.pad_play.foe = Some(id);
                self.pad_play.fighting = true;
                self.order(Order::Attack(id));
            }
            Some(Target::Person(index)) => self.order(Order::TalkTo(index)),
            Some(Target::Object(index)) => self.order(Order::Operate(index)),
            Some(Target::Item(index)) => self.pick_up(index),
            Some(Target::Way(square)) => self.order(Order::WalkTo(square)),
            None => {
                let from = self.world.player.future_square();
                let at = d1_core::path::step(from, self.pad_toward());
                self.order(Order::AttackToward(at));
            }
        }
    }

    /// Where X casts the chosen spell: at the nearest monster, or ahead.
    fn pad_spell_place(&self) -> GridPos {
        let toward = self.pad_toward();
        if matches!(self.spell, Some((Spell::Teleport, _))) {
            return self.world.ahead(toward, TELEPORT_AHEAD);
        }
        let monster = match self.foe() {
            Some(id) => self.world.monsters.get(id).map(|m| m.square),
            None => self.world.nearest_monster(toward).map(|(_, square)| square),
        };
        monster.unwrap_or_else(|| self.world.ahead(toward, CAST_AHEAD))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use d1_core::inventory::BELT_SIZE;
    use d1_core::item::Item;
    use d1_core::world::Area;

    use super::*;
    use crate::settings::Settings;

    /// A game with a gamepad in use and no window, on an empty level 2.
    /// `None` without the game's data.
    fn app(more: &[&str]) -> Option<App> {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        d1_assets::find_diabdat(&assets)?;
        let assets = assets.display().to_string();
        let args = ["--mute", "--assets", &assets, "--seed", "d1ab"];
        let args = args.iter().chain(more).map(|a| a.to_string());
        let Ok(crate::Command::Run(options)) = crate::parse_args(args, &Settings::default()) else {
            panic!("wrong options");
        };
        let mut app = App::new(*options).unwrap();
        app.pad_play.in_use = true;
        Some(app)
    }

    fn run(app: &mut App, ticks: usize) {
        for _ in 0..ticks {
            app.pad_tick();
            app.world.tick();
        }
    }

    #[test]
    fn the_mode_follows_what_is_open() {
        let Some(mut app) = app(&[]) else { return };
        assert_eq!(app.pad_mode(), PadMode::World);
        app.quest_log_open = true;
        assert_eq!(app.pad_mode(), PadMode::Keys);
        app.inventory_open = true;
        assert_eq!(app.pad_mode(), PadMode::Pointer);
        app.open_game_menu();
        assert_eq!(app.pad_mode(), PadMode::Keys);
        app.game_menu = None;
        (app.quest_log_open, app.inventory_open) = (false, false);
        app.held = Some(Item::gold(3));
        assert_eq!(app.pad_mode(), PadMode::Pointer);
        // With nothing but an item in hand, B opens the inventory.
        app.pad_button(PadButton::B);
        assert_eq!(app.button_actions, vec![Action::ToggleInventory]);
    }

    #[test]
    fn the_stick_walks_and_panels_stop_it() {
        let Some(mut app) = app(&[]) else { return };
        let start = app.world.player.square();
        app.gamepad.pad.push_left(0.0, -1.0);
        run(&mut app, 20);
        let walked = app.world.player.square();
        assert_ne!(walked, start);
        app.inventory_open = true;
        run(&mut app, 20);
        let stopped = app.world.player.square();
        assert!(!app.world.has_orders(), "stopped");
        run(&mut app, 20);
        assert_eq!(app.world.player.square(), stopped);
    }

    #[test]
    fn a_fights_until_it_is_let_go() {
        let Some(mut app) = app(&["--level", "2", "--peaceful"]) else {
            return;
        };
        assert_eq!(app.world.area, Area::Dungeon(2));
        app.world.player.stats.max_life = 1 << 20;
        app.world.player.stats.life = 1 << 20;
        app.world.surround_hero(3);
        app.world.tick();
        app.gamepad.pad.button(PadButton::A, true);
        app.pad_button(PadButton::A);
        run(&mut app, 1);
        let first = app.foe().expect("somebody to fight");
        for _ in 0..4000 {
            run(&mut app, 1);
            if app.world.monsters.values().all(|m| !m.is_alive()) {
                break;
            }
        }
        let alive = app.world.monsters.values().filter(|m| m.is_alive()).count();
        assert_eq!(alive, 0, "one press fights them all");
        assert_ne!(app.foe(), Some(first));
        app.gamepad.pad.button(PadButton::A, false);
        run(&mut app, 1);
        assert!(!app.pad_play.fighting);
    }

    #[test]
    fn a_pushed_stick_waits_for_an_order_unless_it_turns() {
        let Some(mut app) = app(&["--level", "2", "--peaceful"]) else {
            return;
        };
        app.world.tick();
        // A blow at nothing while walking: swung before the walk goes on.
        app.gamepad.pad.push_left(1.0, 0.0);
        run(&mut app, 1);
        app.pad_play.foe = None;
        let here = app.world.player.future_square();
        app.world.attack_toward((here.0 + 1, here.1));
        app.pad_play.ordered = app.pad_stick();
        app.pad_play.steering = false;
        run(&mut app, 2);
        assert!(!app.pad_play.steering && app.world.has_orders());
        run(&mut app, 60);
        assert!(app.pad_play.steering, "the walk goes on");

        app.world.attack_toward((here.0 + 1, here.1));
        app.pad_play.ordered = app.pad_stick();
        app.pad_play.steering = false;
        app.gamepad.pad.push_left(-1.0, 0.0);
        run(&mut app, 1);
        assert!(app.pad_play.steering, "turned: off at once");
    }

    #[test]
    fn left_and_right_in_the_quest_log_show_the_hero_stats() {
        let Some(mut app) = app(&[]) else { return };
        app.quest_log_open = true;
        assert_eq!(app.pad_mode(), PadMode::Keys, "the D-pad sends arrow keys");
        assert!(app.menu_key(KeyCode::ArrowRight));
        assert!(app.quest_log_open && app.hero_stats);
        assert!(app.menu_key(KeyCode::ArrowLeft));
        assert!(app.quest_log_open && !app.hero_stats);
    }

    #[test]
    fn the_shoulder_buttons_drink_from_the_belt() {
        let Some(mut app) = app(&[]) else { return };
        // A new warrior has two potions of healing in the belt.
        let potions = |app: &App| {
            let belt = |slot| app.world.player.stats.inventory.belt(slot);
            (0..BELT_SIZE).filter(|&s| belt(s).is_some()).count()
        };
        assert_eq!(potions(&app), 2);
        app.pad_button(PadButton::RightShoulder);
        assert_eq!(potions(&app), 2);
        assert_eq!(app.notice.unwrap().1, "NO MANA POTION IN YOUR BELT");
        app.pad_button(PadButton::LeftShoulder);
        assert_eq!(potions(&app), 1);
    }

    #[test]
    fn moving_the_mouse_takes_over() {
        let Some(mut app) = app(&[]) else { return };
        app.mouse_moved(Some((5.0, 5.0)));
        assert!(!app.pad_play.in_use);
        assert_eq!(app.input.cursor(), Some((5.0, 5.0)));
        app.pad_play.in_use = true;
        app.move_pointer(Duration::from_millis(16));
        assert_eq!(app.input.cursor(), None, "nothing to point at");
        app.mouse_moved(Some((5.0, 5.0))); // told again, not moved
        assert!(app.pad_play.in_use);
        assert_eq!(app.input.cursor(), None);
        app.mouse_moved(Some((6.0, 5.0)));
        assert!(!app.pad_play.in_use);
        assert_eq!(app.input.cursor(), Some((6.0, 5.0)));
    }
}
