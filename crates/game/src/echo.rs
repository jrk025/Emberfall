//! How the dungeon sounds: an echo for each of its looks (see "Echo" in
//! `docs/mechanics/sound.md`). The original has none.

use d1_audio::Echo;
use d1_core::dungeon::Theme;
use d1_core::world::World;

/// The echo where `world`'s hero is; none under the open sky.
pub fn of_place(world: &World) -> Option<Echo> {
    let theme = world.dungeon.as_ref()?.theme;
    let (size, softness, strength, answer) = match theme {
        // High halls of bare stone.
        Theme::Cathedral => (0.86, 0.25, 0.35, 0.25),
        // Low, narrow and dusty.
        Theme::Catacombs => (0.78, 0.45, 0.28, 0.22),
        // Wide, but earth takes the high tones.
        Theme::Caves => (0.88, 0.60, 0.34, 0.22),
        // Soft walls that swallow nearly everything.
        Theme::Nest => (0.70, 0.75, 0.24, 0.12),
        // Stone boxes, deep down.
        Theme::Crypt => (0.84, 0.30, 0.36, 0.26),
        // Endless.
        Theme::Hell => (0.90, 0.35, 0.38, 0.28),
    };
    Some(Echo {
        size,
        softness,
        strength,
        answer,
    })
}

/// True if the speaker of voice file `path` is in the same place as the
/// hero. Townspeople heard in the dungeon are memories, and a narrator is
/// nowhere, so those don't echo.
pub fn is_there(path: &str) -> bool {
    !path.contains("\\towners\\") && !path.contains("\\narrator\\")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_who_is_there_echoes() {
        assert!(is_there("sfx\\warrior\\warior24.wav"));
        assert!(is_there("sfx\\monsters\\laz01.wav"));
        assert!(!is_there("sfx\\towners\\storyt01.wav"));
        assert!(!is_there("sfx\\narrator\\nar01.wav"));
    }
}
