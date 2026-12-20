//! Reads the texts out of the owner's `Diablo.exe` and `diabloui.dll`.
//!
//! Skipped when they aren't in `assets`, for example on CI. The texts must not be
//! in this repository, so only their count and size are checked.

use std::path::Path;

fn program_file(name: &str) -> Option<Vec<u8>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let bytes = std::fs::read(path.join(name)).ok();
    if bytes.is_none() {
        eprintln!("skipping: assets/{name} not found");
    }
    bytes
}

#[test]
fn what_everyone_says() {
    let Some(program) = program_file("Diablo.exe") else {
        return;
    };
    let texts = d1_formats::spoken_texts(&program).unwrap();
    assert!((250..260).contains(&texts.len()), "{}", texts.len());
    for (voice, text) in &texts {
        assert!(voice.starts_with("sfx\\"), "{voice}");
        assert!(text.len() > 10, "{voice}: {text}");
        assert!(text.is_ascii() && !text.contains("  "), "{voice}: {text}");
    }
    let king = &texts["sfx\\towners\\storyt01.wav"];
    assert!(king.contains("Leoric") && king.len() > 300);
}

#[test]
fn the_credits() {
    let Some(library) = program_file("diabloui.dll") else {
        return;
    };
    let lines = d1_formats::credits(&library).unwrap();
    assert_eq!(lines[0], "Game Design");
    assert_eq!(lines[1], "\tBlizzard North");
    assert!((440..456).contains(&lines.len()), "{}", lines.len());
    let line = d1_formats::copyright(&library).unwrap();
    assert!(line.ends_with("Entertainment"), "{line}");
    assert!((40..50).contains(&line.chars().count()), "{line}");
}
