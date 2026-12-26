//! Keyboard input: which key does what (bindings), and which actions are
//! active right now. Keys are matched by their *physical* position, so
//! they are in the same place on QWERTY, QWERTZ and AZERTY keyboards.

use std::collections::{HashMap, HashSet};

use winit::keyboard::KeyCode;

use crate::keys::KeyChoice;

/// Something the player (or developer) can do with a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Action {
    /// Move the camera up (held).
    CameraUp,
    /// Move the camera down (held).
    CameraDown,
    /// Move the camera left (held).
    CameraLeft,
    /// Move the camera right (held).
    CameraRight,
    /// Windowed ↔ fullscreen (Alt+Enter).
    ToggleFullscreen,
    /// Widescreen ↔ classic 4:3 (V).
    ToggleDisplayMode,
    /// Frames per second on/off (F).
    ToggleFps,
    /// Automap on/off (Tab).
    ToggleAutomap,
    /// Character panel on/off (C).
    ToggleCharacter,
    /// Inventory panel on/off (I).
    ToggleInventory,
    /// Spell book on/off (B).
    ToggleSpellBook,
    /// Spell list on/off (S).
    ToggleSpellList,
    /// Spell hotkey 0–7 (F1–F8): is given the spell under the mouse, or
    /// picks its spell.
    SpellHotkey(u8),
    /// Quest log on/off (Q).
    ToggleQuestLog,
    /// Hero stats on/off (H), in the quest log's place.
    ToggleHeroStats,
    /// Use what's in belt slot 0–7 (keys 1–8).
    UseBelt(u8),
    /// Camera follows the player ↔ free camera (Home, arrows).
    ToggleFreeCamera,
    /// Add 100 demo monsters (zoom the automap in while it's shown).
    SpawnMore,
    /// Remove 100 demo monsters (zoom the automap out while it's shown).
    SpawnFewer,
    /// Debug: jump one level down (Page Down).
    LevelDown,
    /// Debug: jump one level up (Page Up).
    LevelUp,
    /// Turn the music down a step (from off back to full).
    CycleMusicVolume,
    /// Turn sound effects and voices down a step (from off back to full).
    CycleSoundVolume,
    /// Close what is open, or open the game menu (Esc).
    Quit,
    /// Pause the game (P).
    Pause,
}

/// A key, optionally with Alt held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyBinding {
    /// The physical key.
    pub key: KeyCode,
    /// Whether Alt must be held.
    pub alt: bool,
}

impl KeyBinding {
    const fn plain(key: KeyCode) -> KeyBinding {
        KeyBinding { key, alt: false }
    }
}

/// The key → action table.
#[derive(Debug, Clone)]
pub struct Bindings {
    map: HashMap<KeyBinding, Action>,
}

impl Default for Bindings {
    fn default() -> Self {
        use Action::*;
        use KeyCode::*;
        let plain = [
            (ArrowUp, CameraUp),
            (ArrowDown, CameraDown),
            (ArrowLeft, CameraLeft),
            (ArrowRight, CameraRight),
            (KeyV, ToggleDisplayMode),
            (KeyF, ToggleFps),
            (Tab, ToggleAutomap),
            (KeyC, ToggleCharacter),
            (KeyI, ToggleInventory),
            (KeyB, ToggleSpellBook),
            (KeyS, ToggleSpellList),
            (F1, SpellHotkey(0)),
            (F2, SpellHotkey(1)),
            (F3, SpellHotkey(2)),
            (F4, SpellHotkey(3)),
            (F5, SpellHotkey(4)),
            (F6, SpellHotkey(5)),
            (F7, SpellHotkey(6)),
            (F8, SpellHotkey(7)),
            (KeyQ, ToggleQuestLog),
            (KeyH, ToggleHeroStats),
            (KeyM, CycleMusicVolume),
            (KeyN, CycleSoundVolume),
            (Digit1, UseBelt(0)),
            (Digit2, UseBelt(1)),
            (Digit3, UseBelt(2)),
            (Digit4, UseBelt(3)),
            (Digit5, UseBelt(4)),
            (Digit6, UseBelt(5)),
            (Digit7, UseBelt(6)),
            (Digit8, UseBelt(7)),
            (Home, ToggleFreeCamera),
            (Equal, SpawnMore),
            (NumpadAdd, SpawnMore),
            (Minus, SpawnFewer),
            (NumpadSubtract, SpawnFewer),
            (PageDown, LevelDown),
            (PageUp, LevelUp),
            (Escape, Quit),
            (KeyP, Action::Pause),
            (KeyCode::Pause, Action::Pause),
        ];
        let mut map: HashMap<KeyBinding, Action> = plain
            .into_iter()
            .map(|(key, action)| (KeyBinding::plain(key), action))
            .collect();
        for key in [Enter, NumpadEnter] {
            map.insert(KeyBinding { key, alt: true }, ToggleFullscreen);
        }
        Bindings { map }
    }
}

/// The key `action` has until the player changes it.
pub fn default_key(action: Action) -> Option<KeyCode> {
    if action == Action::Pause {
        return Some(KeyCode::KeyP); // not the Pause key, which always works
    }
    let map = Bindings::default().map;
    let mut keys = map.into_iter().filter(|(b, a)| *a == action && !b.alt);
    keys.next().map(|(b, _)| b.key)
}

impl Bindings {
    /// The usual keys with the player's `changes`.
    fn with(changes: &[KeyChoice]) -> Bindings {
        let mut map = Bindings::default().map;
        for old in changes.iter().filter_map(|c| default_key(c.action)) {
            map.remove(&KeyBinding::plain(old));
        }
        map.extend((changes.iter()).map(|c| (KeyBinding::plain(c.key), c.action)));
        Bindings { map }
    }

    /// The action bound to `binding`, if any.
    pub fn action(&self, binding: KeyBinding) -> Option<Action> {
        self.map.get(&binding).copied()
    }
}

/// Keys that mean something to the system (or, with Enter, the window) when
/// Alt is held.
pub fn is_system_key(key: KeyCode) -> bool {
    use KeyCode::*;
    matches!(key, Tab | F4 | Enter | NumpadEnter | Space | Escape)
}

/// The state of the actions and the mouse, updated from window events.
#[derive(Debug, Default)]
pub struct Input {
    bindings: Bindings,
    held: HashSet<Action>,
    /// Actions triggered since the last [`Input::take_pressed`] call.
    pressed: Vec<Action>,
    /// Mouse position in window pixels, if it's over the window.
    cursor: Option<(f32, f32)>,
    /// Left button held down.
    left_held: bool,
    /// Left-button presses since the last [`Input::take_click`] call.
    clicked: bool,
    /// Right-button presses since the last [`Input::take_right_click`]
    /// call.
    right_clicked: bool,
}

impl Input {
    /// Input with the default bindings.
    #[cfg(test)]
    pub fn new() -> Input {
        Input::default()
    }

    /// Input with the keys the player changed.
    pub fn with_keys(changes: &[KeyChoice]) -> Input {
        Input {
            bindings: Bindings::with(changes),
            ..Input::default()
        }
    }

    /// The player changed their keys.
    pub fn set_keys(&mut self, changes: &[KeyChoice]) {
        self.bindings = Bindings::with(changes);
        self.release_all();
    }

    /// What `key` does without Alt.
    pub fn action_of(&self, key: KeyCode) -> Option<Action> {
        self.bindings.action(KeyBinding::plain(key))
    }

    /// Feeds one key event. `repeat` is true for the auto-repeat events the
    /// OS sends while a key is held; they don't count as new presses.
    pub fn key(&mut self, key: KeyCode, alt: bool, down: bool, repeat: bool) {
        // Try Alt+key first, then the key alone, since Alt is held to show
        // item names while playing. Alt+Tab switches windows, so it must not
        // open the map.
        let action = self.bindings.action(KeyBinding { key, alt }).or_else(|| {
            self.bindings
                .action(KeyBinding::plain(key))
                .filter(|_| !alt || !is_system_key(key))
        });
        let Some(action) = action else { return };
        if down {
            if !repeat {
                self.pressed.push(action);
            }
            self.held.insert(action);
        } else {
            self.held.remove(&action);
        }
    }

    /// The mouse moved to `(x, y)` (window pixels), or left the window.
    pub fn cursor_moved(&mut self, position: Option<(f32, f32)>) {
        self.cursor = position;
    }

    /// The left mouse button went down or up.
    pub fn left_button(&mut self, down: bool) {
        if down && !self.left_held {
            self.clicked = true;
        }
        self.left_held = down;
    }

    /// The right button went down or up.
    pub fn right_button(&mut self, down: bool) {
        if down {
            self.right_clicked = true;
        }
    }

    /// True once per right-button press.
    pub fn take_right_click(&mut self) -> bool {
        std::mem::take(&mut self.right_clicked)
    }

    /// Mouse position in window pixels, if it's over the window.
    pub fn cursor(&self) -> Option<(f32, f32)> {
        self.cursor
    }

    /// True while the left button is held.
    pub fn left_held(&self) -> bool {
        self.left_held
    }

    /// True if the left button was pressed since the last call.
    pub fn take_click(&mut self) -> bool {
        std::mem::take(&mut self.clicked)
    }

    /// Forgets held keys (for example when the window loses focus, so the camera
    /// doesn't keep scrolling because the key-up event went elsewhere).
    pub fn release_all(&mut self) {
        self.held.clear();
        self.left_held = false;
    }

    /// True while a key bound to `action` is held down.
    pub fn is_held(&self, action: Action) -> bool {
        self.held.contains(&action)
    }

    /// Returns and forgets the actions pressed since the last call.
    pub fn take_pressed(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.pressed)
    }

    /// The camera direction from the held keys: x and y each -1, 0 or 1.
    pub fn camera_direction(&self) -> (f32, f32) {
        let axis = |neg, pos| {
            f32::from(u8::from(self.is_held(pos))) - f32::from(u8::from(self.is_held(neg)))
        };
        (
            axis(Action::CameraLeft, Action::CameraRight),
            axis(Action::CameraUp, Action::CameraDown),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presses_holds_and_repeats() {
        let mut input = Input::new();
        input.key(KeyCode::ArrowRight, false, true, false);
        input.key(KeyCode::ArrowRight, false, true, true); // auto-repeat
        assert_eq!(input.take_pressed(), vec![Action::CameraRight]);
        assert!(input.take_pressed().is_empty());
        assert_eq!(input.camera_direction(), (1.0, 0.0));
        input.key(KeyCode::ArrowUp, false, true, false);
        assert_eq!(input.camera_direction(), (1.0, -1.0));
        input.key(KeyCode::ArrowRight, false, false, false);
        assert_eq!(input.camera_direction(), (0.0, -1.0));
        input.release_all();
        assert_eq!(input.camera_direction(), (0.0, 0.0));
    }

    #[test]
    fn clicks_are_counted_once_and_holds_are_tracked() {
        let mut input = Input::new();
        input.cursor_moved(Some((10.0, 20.0)));
        input.left_button(true);
        input.left_button(true); // no new press without a release
        assert!(input.take_click());
        assert!(!input.take_click());
        assert!(input.left_held());
        input.release_all();
        assert!(!input.left_held());
        assert_eq!(input.cursor(), Some((10.0, 20.0)));
    }

    #[test]
    fn alt_enter_is_fullscreen_and_alt_tab_is_nothing() {
        let mut input = Input::new();
        input.key(KeyCode::Enter, false, true, false);
        assert!(input.take_pressed().is_empty());
        input.key(KeyCode::Enter, true, true, false);
        assert_eq!(input.take_pressed(), vec![Action::ToggleFullscreen]);
        // Alt+Tab switches windows and Alt+F4 closes this one: they must not
        // do anything else. Other keys don't mind Alt.
        input.key(KeyCode::Tab, true, true, false);
        input.key(KeyCode::F4, true, true, false);
        assert!(input.take_pressed().is_empty());
        input.key(KeyCode::ArrowUp, true, true, false);
        input.key(KeyCode::Digit1, true, true, false);
        let actions = vec![Action::CameraUp, Action::UseBelt(0)];
        assert_eq!(input.take_pressed(), actions);
    }

    #[test]
    fn f1_to_f8_are_spell_hotkeys() {
        let mut input = Input::new();
        for key in [KeyCode::F1, KeyCode::F4, KeyCode::F8, KeyCode::F9] {
            input.key(key, false, true, false);
        }
        let actions = [0, 3, 7].map(Action::SpellHotkey);
        assert_eq!(input.take_pressed(), actions);
    }
}
