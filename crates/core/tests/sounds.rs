//! Checks that every sound file named in `data/sounds.ron` and
//! `data/monsters.ron` is in `DIABDAT.MPQ` and is a readable WAV. Skipped
//! when the archive is missing.

use std::path::Path;

use d1_assets::Assets;
use d1_core::dungeon::DIABLO_DEPTH;
use d1_core::monster_data::{MonsterKind, monster_kinds};
use d1_core::sound::{MonsterSound, monster_file, sound_tables};
use d1_formats::Wav;

fn open() -> Option<Assets> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let assets = Assets::open(&dir).ok();
    if assets.is_none() {
        eprintln!("skipping: assets/DIABDAT.MPQ not found");
    }
    assets
}

/// The archives of Hellfire, if they are there.
fn hellfire() -> Option<Assets> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    Assets::open_hellfire(&dir).ok()
}

fn check_wav(assets: &mut Assets, path: &str) {
    let bytes = assets.read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let wav = Wav::parse(&bytes).unwrap_or_else(|e| panic!("{path}: {e}"));
    assert!(wav.seconds() > 0.0, "{path} is empty");
}

#[test]
fn every_sound_file_is_in_the_archive() {
    let Some(mut assets) = open() else { return };
    let mut hellfire = hellfire();
    for file in sound_tables().all_files() {
        if assets.read(file).is_ok() {
            check_wav(&mut assets, file);
        } else if let Some(hellfire) = &mut hellfire {
            check_wav(hellfire, file);
        }
    }
}

#[test]
fn the_greetings_on_first_coming_are_in_the_archive() {
    let Some(mut assets) = open() else { return };
    for file in ["sfx\\misc\\lvl16int.wav", "sfx\\monsters\\sking01.wav"] {
        check_wav(&mut assets, file);
    }
}

#[test]
fn every_monster_has_its_sounds() {
    let Some(mut assets) = open() else { return };
    // Types meant for deeper levels than Diablo's 16 are Hellfire's; Diablo
    // has no sounds for them.
    let kinds = monster_kinds()
        .iter()
        .filter(|k| k.dungeon_levels.0 <= DIABLO_DEPTH);
    check_voices(&mut assets, kinds);
    // Hellfire's are those its levels and bosses use (some rows of the
    // table are used by neither game).
    if let Some(mut hellfire) = hellfire() {
        let bosses = ["hork_demon", "hell_bug", "na_krul"];
        let kinds = monster_kinds().iter().filter(|k| {
            (17..=24).any(|depth| k.appears_on(depth)) || bosses.contains(&k.id.as_str())
        });
        check_voices(&mut hellfire, kinds);
    }
}

fn check_voices<'a>(assets: &mut Assets, kinds: impl Iterator<Item = &'a MonsterKind>) {
    let mut missing = Vec::new();
    for kind in kinds {
        let mut sounds = vec![MonsterSound::Attack, MonsterSound::Hit, MonsterSound::Death];
        if kind.special_sound {
            sounds.push(MonsterSound::Special);
        }
        for sound in sounds {
            for variant in [1, 2] {
                let file = monster_file(&kind.sounds, sound, variant);
                if assets.read(&file).is_err() {
                    missing.push(file);
                }
            }
        }
    }
    assert!(missing.is_empty(), "{missing:?}");
}
