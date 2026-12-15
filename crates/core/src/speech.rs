//! Spoken lines: the table in `data/speech.ron` (speaker, voice file, and
//! our own short summary for when the original text can't be read from
//! `Diablo.exe`), and the hero's own remarks (see
//! `docs/mechanics/dialogue.md`).

use std::sync::OnceLock;

use serde::Deserialize;

use crate::character::Class;

/// Our data file, built into the program.
const SPEECH_RON: &str = include_str!("../../../data/speech.ron");

/// Where a line's voice comes from.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub enum Voice {
    /// A WAV file in DIABDAT.MPQ.
    File(String),
    /// The hero's own line number `n`: each class has its own recording.
    Hero(u8),
}

impl Voice {
    /// The WAV file in DIABDAT.MPQ, for a hero of `class`.
    pub fn path(&self, class: Class) -> String {
        match self {
            Voice::File(path) => path.clone(),
            Voice::Hero(n) => hero_voice(class, *n),
        }
    }
}

/// One spoken line.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Speech {
    /// Our name for it ("king2").
    pub id: String,
    /// Who says it.
    pub speaker: String,
    /// The recording.
    pub voice: Voice,
    /// Shown in a scrolling text box while it plays (false: only heard).
    #[serde(default = "yes")]
    pub scroll: bool,
    /// What is said, in our own words.
    #[serde(default)]
    pub text: String,
}

fn yes() -> bool {
    true
}

/// Every line, in the table's order.
pub fn all() -> &'static [Speech] {
    static TABLE: OnceLock<Vec<Speech>> = OnceLock::new();
    TABLE.get_or_init(|| ron::from_str(SPEECH_RON).expect("data/speech.ron is checked by tests"))
}

/// The id of a line in the table.
pub type LineId = &'static str;

/// The line called `id`. Our code only asks for lines in the table (a
/// test checks them all), so an unknown id is a bug.
pub fn speech(id: &str) -> &'static Speech {
    all()
        .iter()
        .find(|s| s.id == id)
        .unwrap_or_else(|| panic!("no line {id:?} in data/speech.ron"))
}

/// The hero's recording number `n` for `class`.
pub fn hero_voice(class: Class, n: u8) -> String {
    match class {
        Class::Warrior => format!("sfx\\warrior\\warior{n:02}.wav"),
        Class::Rogue => format!("sfx\\rogue\\rogue{n:02}.wav"),
        Class::Sorcerer => format!("sfx\\sorceror\\mage{n:02}.wav"),
        Class::Monk => format!("sfx\\monk\\monk{n:02}.wav"),
    }
}

/// Something the hero says (only heard in the original; we also show it
/// for a moment, in our own words).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[allow(missing_docs)] // the text says it
pub enum HeroLine {
    CantOpenYet,
    CantUseYet,
    RestInPeace,
    DeathWillBeAvenged,
    NothingHappened,
    NotImpressed,
    LostConcentration,
    DeadAvenged,
    RestLeoric,
    BetrayerFalls,
    ForLachdanan,
    ForGriswold,
    WhatGriswoldWanted,
    ArkaineProtects,
    WarlordFalls,
    BigMushroom,
    UhHuh,
    WhatISought,
    PlaceOfPower,
    HolyPlaceFouled,
    SmellOfDeath,
    HotDownHere,
    GettingClose,
    JustACow,
    NotThirsty,
    NoMilkmaid,
    CantCarryMore,
    CantCastHere,
    CantCastYet,
    NoSpellReady,
    NotEnoughMana,
}

impl HeroLine {
    /// The recording's number (the same for every class).
    pub fn number(self) -> u8 {
        match self {
            HeroLine::DeathWillBeAvenged => 8,
            HeroLine::RestInPeace => 9,
            HeroLine::CantUseYet => 13,
            HeroLine::CantCarryMore => 14,
            HeroLine::CantOpenYet => 24,
            HeroLine::CantCastHere => 27,
            HeroLine::CantCastYet => 28,
            HeroLine::NothingHappened => 29,
            HeroLine::NoSpellReady => 34,
            HeroLine::NotEnoughMana => 35,
            HeroLine::NotThirsty => 49,
            HeroLine::NoMilkmaid => 50,
            HeroLine::JustACow => 52,
            HeroLine::NotImpressed => 61,
            HeroLine::LostConcentration => 62,
            HeroLine::DeadAvenged => 80,
            HeroLine::RestLeoric => 82,
            HeroLine::BetrayerFalls => 83,
            HeroLine::WhatGriswoldWanted => 87,
            HeroLine::ForLachdanan => 88,
            HeroLine::ForGriswold => 89,
            HeroLine::WhatISought => 46,
            HeroLine::UhHuh => 79,
            HeroLine::ArkaineProtects => 91,
            HeroLine::PlaceOfPower => 92,
            HeroLine::WarlordFalls => 94,
            HeroLine::BigMushroom => 95,
            HeroLine::SmellOfDeath => 96,
            HeroLine::HolyPlaceFouled => 97,
            HeroLine::HotDownHere => 98,
            HeroLine::GettingClose => 99,
        }
    }

    /// The recording for a hero of `class`.
    pub fn voice(self, class: Class) -> String {
        hero_voice(class, self.number())
    }

    /// What the hero means, in our own words.
    pub fn text(self) -> &'static str {
        match self {
            HeroLine::CantOpenYet => "I can't open this yet.",
            HeroLine::CantUseYet => "I can't use this yet.",
            HeroLine::RestInPeace => "Rest in peace, my friend.",
            HeroLine::DeathWillBeAvenged => "I will avenge you.",
            HeroLine::NothingHappened => "Nothing happened.",
            HeroLine::NotImpressed => "Hardly a fearsome foe.",
            HeroLine::LostConcentration => "Lost your focus, Zhar?",
            HeroLine::DeadAvenged => "The dead are avenged now.",
            HeroLine::RestLeoric => "Rest, Leoric. I will find your son.",
            HeroLine::BetrayerFalls => "Your betrayal is over, Lazarus.",
            HeroLine::ForLachdanan => "Lachdanan needs this.",
            HeroLine::ForGriswold => "Griswold should see this.",
            HeroLine::WhatGriswoldWanted => "This is the stone Griswold wanted.",
            HeroLine::ArkaineProtects => "Arkaine's spirit will guard me.",
            HeroLine::WarlordFalls => "No more blood for you, Warlord.",
            HeroLine::UhHuh => "A map?",
            HeroLine::WhatISought => "These pieces fit together.",
            HeroLine::PlaceOfPower => "I feel great power here.",
            HeroLine::BigMushroom => "What a huge mushroom!",
            HeroLine::HolyPlaceFouled => "This holy place has been defiled.",
            HeroLine::SmellOfDeath => "Death hangs in the air here.",
            HeroLine::HotDownHere => "The heat down here...",
            HeroLine::GettingClose => "I'm near the end now.",
            HeroLine::JustACow => "It's a cow, all right.",
            HeroLine::NotThirsty => "No thanks, I'm not thirsty.",
            HeroLine::NoMilkmaid => "I don't milk cows.",
            HeroLine::CantCarryMore => "My bags are full.",
            HeroLine::CantCastHere => "I can't cast that here.",
            HeroLine::CantCastYet => "I can't cast that yet.",
            HeroLine::NoSpellReady => "I have no spell ready.",
            HeroLine::NotEnoughMana => "I need more mana.",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_reads_and_every_line_is_complete() {
        let lines = all();
        assert!(lines.len() > 200);
        for s in lines {
            assert!(!s.speaker.is_empty(), "{}", s.id);
            // Only the cows' moos have nothing to read.
            assert!(!s.text.is_empty() || s.speaker == "Cow", "{}", s.id);
        }
        let king2 = speech("king2");
        assert_eq!(king2.speaker, "Ogden");
        assert_eq!(king2.voice.path(Class::Rogue), "sfx\\towners\\tavown21.wav");
        assert!(king2.scroll);
        assert!(!speech("ogden1").scroll, "greetings are only heard");
        // A book read aloud by the hero.
        assert_eq!(
            speech("boner").voice.path(Class::Sorcerer),
            "sfx\\sorceror\\mage01.wav"
        );
    }

    #[test]
    fn hero_lines_use_the_class_voice() {
        assert_eq!(
            HeroLine::RestLeoric.voice(Class::Warrior),
            "sfx\\warrior\\warior82.wav"
        );
        assert_eq!(
            HeroLine::CantOpenYet.voice(Class::Rogue),
            "sfx\\rogue\\rogue24.wav"
        );
        assert_eq!(
            HeroLine::CantCastHere.voice(Class::Sorcerer),
            "sfx\\sorceror\\mage27.wav"
        );
    }
}
