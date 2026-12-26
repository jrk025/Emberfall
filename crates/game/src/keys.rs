//! The keys the player can change in the settings, and what they are called.

use serde::{Deserialize, Serialize};
use winit::keyboard::KeyCode;

use crate::input::{Action, default_key};

/// A key the player chose for an action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyChoice {
    /// What the key does.
    pub action: Action,
    /// The key.
    pub key: KeyCode,
    /// What is printed on it.
    pub name: String,
}

/// Where the spell keys and the belt keys start in [`listed`].
pub const SPELLS: usize = 12;
pub const BELT: usize = 20;

/// The actions whose keys can be changed, as the settings list them.
pub fn listed() -> Vec<(Action, String)> {
    use Action::*;
    let functions = [
        (ToggleInventory, "INVENTORY"),
        (ToggleCharacter, "CHARACTER"),
        (ToggleSpellBook, "SPELL BOOK"),
        (ToggleSpellList, "SPELL LIST"),
        (ToggleQuestLog, "QUEST LOG"),
        (ToggleAutomap, "MAP"),
        (Pause, "PAUSE"),
        (ToggleDisplayMode, "WIDE OR 4:3"),
        (ToggleFps, "SHOW FPS"),
        (CycleMusicVolume, "MUSIC VOLUME"),
        (CycleSoundVolume, "SOUND VOLUME"),
        // The last: a classic game leaves its place empty.
        (ToggleHeroStats, "HERO STATS"),
    ];
    let functions = functions.map(|(action, name)| (action, name.to_string()));
    let spells = (0..8).map(|i| (SpellHotkey(i), format!("SPELL {}", i + 1)));
    let belt = (0..8).map(|i| (UseBelt(i), format!("BELT {}", i + 1)));
    functions.into_iter().chain(spells).chain(belt).collect()
}

/// What `key` is called, or `None` if it can't be chosen (keys the menus
/// need, and those with a fixed use).
fn usual_name(key: KeyCode) -> Option<String> {
    let id = format!("{key:?}");
    let number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    if let Some(letter) = id.strip_prefix("Key").or(id.strip_prefix("Digit")) {
        return Some(letter.to_string());
    }
    if let Some(digit) = id.strip_prefix("Numpad").filter(|d| number(d)) {
        return Some(format!("NUM {digit}"));
    }
    if id.strip_prefix('F').is_some_and(number) {
        return Some(id);
    }
    let name = match key {
        KeyCode::Tab => "TAB",
        KeyCode::Space => "SPACE",
        KeyCode::Backspace => "BKSP",
        KeyCode::CapsLock => "CAPS",
        KeyCode::Insert => "INS",
        KeyCode::Delete => "DEL",
        KeyCode::Backquote => "TILDE",
        KeyCode::Comma => "COMMA",
        KeyCode::Period => "DOT",
        KeyCode::Slash => "SLASH",
        KeyCode::Semicolon => "SEMI",
        KeyCode::Quote => "QUOTE",
        KeyCode::BracketLeft => "LEFT [",
        KeyCode::BracketRight => "RIGHT ]",
        KeyCode::Backslash => "BACKSL",
        KeyCode::IntlBackslash => "INTL",
        _ => return None,
    };
    Some(name.to_string())
}

/// What `key`, which typed `text`, is called on this keyboard: on a
/// Hungarian one Y and Z are swapped, for example. `None` if the key can't
/// be chosen.
pub fn name_of(key: KeyCode, text: Option<&str>) -> Option<String> {
    let usual = usual_name(key)?;
    let typed = text.filter(|t| t.len() == 1 && t.bytes().all(|b| b.is_ascii_alphanumeric()));
    Some(match typed {
        Some(typed) if !usual.starts_with("NUM ") => typed.to_uppercase(),
        _ => usual,
    })
}

/// The key of `action` and its name.
fn key_of(changes: &[KeyChoice], action: Action) -> Option<(KeyCode, String)> {
    if let Some(c) = changes.iter().find(|c| c.action == action) {
        return Some((c.key, c.name.clone()));
    }
    let key = default_key(action)?;
    Some((key, usual_name(key)?))
}

/// What the key of `action` is called.
pub fn name_for(changes: &[KeyChoice], action: Action) -> String {
    key_of(changes, action).map_or(String::new(), |(_, name)| name)
}

/// The names of the keys now, in the order of [`listed`].
pub fn names(changes: &[KeyChoice]) -> Vec<String> {
    let listed = listed().into_iter();
    listed
        .map(|(action, _)| name_for(changes, action))
        .collect()
}

/// Gives `action` a new key. If another action had it, that one gets the
/// old key of this one, so nothing is left without a key.
pub fn change(changes: &mut Vec<KeyChoice>, action: Action, key: KeyCode, name: String) {
    let had = key_of(changes, action);
    let other = listed()
        .into_iter()
        .map(|(a, _)| a)
        .find(|&a| a != action && key_of(changes, a).is_some_and(|(now, _)| now == key));
    changes.retain(|c| c.action != action && Some(c.action) != other);
    changes.push(KeyChoice { action, key, name });
    if let (Some(action), Some((key, name))) = (other, had) {
        changes.push(KeyChoice { action, key, name });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Input;

    #[test]
    fn a_taken_key_is_swapped() {
        let mut changes = Vec::new();
        change(
            &mut changes,
            Action::ToggleInventory,
            KeyCode::KeyC,
            "C".into(),
        );
        let names = names(&changes);
        assert_eq!((names[0].as_str(), names[1].as_str()), ("C", "I"));
        let input = Input::with_keys(&changes);
        assert_eq!(
            input.action_of(KeyCode::KeyC),
            Some(Action::ToggleInventory)
        );
        assert_eq!(
            input.action_of(KeyCode::KeyI),
            Some(Action::ToggleCharacter)
        );
    }

    #[test]
    fn the_old_key_does_nothing_any_more() {
        let mut changes = Vec::new();
        change(&mut changes, Action::UseBelt(0), KeyCode::KeyX, "X".into());
        change(&mut changes, Action::UseBelt(0), KeyCode::KeyZ, "Y".into());
        let input = Input::with_keys(&changes);
        assert_eq!(input.action_of(KeyCode::Digit1), None);
        assert_eq!(input.action_of(KeyCode::KeyX), None);
        assert_eq!(input.action_of(KeyCode::KeyZ), Some(Action::UseBelt(0)));
        assert_eq!(names(&changes)[BELT], "Y");
        assert_eq!(name_for(&changes, Action::UseBelt(0)), "Y");
        assert_eq!(name_for(&changes, Action::ToggleAutomap), "TAB");
    }

    #[test]
    fn every_listed_action_has_a_key_and_the_menu_keys_stay_free() {
        assert!(names(&[]).iter().all(|name| !name.is_empty()));
        assert_eq!(names(&[])[SPELLS], "F1");
        for key in [
            KeyCode::Escape,
            KeyCode::Enter,
            KeyCode::ArrowUp,
            KeyCode::AltLeft,
        ] {
            assert_eq!(name_of(key, None), None);
        }
        assert_eq!(name_of(KeyCode::KeyZ, Some("y")).as_deref(), Some("Y"));
        assert_eq!(
            name_of(KeyCode::Numpad1, Some("1")).as_deref(),
            Some("NUM 1")
        );
        assert_eq!(name_of(KeyCode::Digit1, Some("!")).as_deref(), Some("1"));
    }
}
