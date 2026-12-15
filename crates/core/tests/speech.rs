//! Checks that every spoken line's voice file, for each class, is a WAV
//! in `DIABDAT.MPQ`. Skipped when the archive is missing.

use std::path::Path;

use d1_assets::Assets;
use d1_core::character::Class;
use d1_core::speech::{self, HeroLine};
use d1_formats::Wav;

fn open() -> Option<Assets> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let assets = Assets::open(&dir).ok();
    if assets.is_none() {
        eprintln!("skipping: assets/DIABDAT.MPQ not found");
    }
    assets
}

fn check_wav(assets: &mut Assets, path: &str) {
    let bytes = assets.read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let wav = Wav::parse(&bytes).unwrap_or_else(|e| panic!("{path}: {e}"));
    assert!(wav.seconds() > 0.1, "{path} is silent");
}

#[test]
fn every_voice_file_is_in_the_archive() {
    let Some(mut assets) = open() else { return };
    let classes = [Class::Warrior, Class::Rogue, Class::Sorcerer];
    let mut paths: Vec<String> = speech::all()
        .iter()
        .flat_map(|s| classes.map(|c| s.voice.path(c)))
        .collect();
    let lines = [
        HeroLine::CantOpenYet,
        HeroLine::RestLeoric,
        HeroLine::GettingClose,
        HeroLine::NoMilkmaid,
    ];
    for line in lines {
        paths.extend(classes.map(|c| line.voice(c)));
    }
    paths.sort();
    paths.dedup();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut hellfire = Assets::open_hellfire(&dir).ok();
    for path in &paths {
        // What Diablo doesn't have is Hellfire's. The wandering trader's
        // quest was left out of Hellfire, and his voice with it.
        if path.ends_with("trader1.wav") {
            continue;
        }
        if assets.read(path).is_ok() {
            check_wav(&mut assets, path);
        } else if let Some(hellfire) = &mut hellfire {
            check_wav(hellfire, path);
        } else {
            eprintln!("skipping {path}: Hellfire's archives not found");
        }
    }
}

/// Every line that scrolls through a text box has the original's words, if
/// `Diablo.exe` is in the folder too.
#[test]
fn the_original_has_words_for_every_line() {
    let Some(mut assets) = open() else { return };
    if assets.spoken_text("sfx\\towners\\storyt01.wav").is_none() {
        eprintln!("skipping: assets/Diablo.exe not found");
        return;
    }
    // Hellfire's lines come after Diablo's, from "grave1" on; their words
    // are not in Diablo's program.
    let all = speech::all();
    let diablos = all.iter().take_while(|line| line.id != "grave1");
    for line in diablos.filter(|line| line.scroll) {
        for class in [Class::Warrior, Class::Rogue, Class::Sorcerer] {
            let text = assets.spoken_text(&line.voice.path(class));
            let text = text.unwrap_or_else(|| panic!("{} has no words", line.id));
            assert!(text.len() > 10, "{}: {text}", line.id);
        }
    }
}
