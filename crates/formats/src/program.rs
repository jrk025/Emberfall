//! Texts inside the original's own program files.
//!
//! `DIABDAT.MPQ` has the voice recordings, but their texts are in
//! `Diablo.exe`, and the credits are in `diabloui.dll`. Both are Windows PE
//! files; they are only read, never run. See "The original's texts" in
//! `docs/mechanics/dialogue.md`.

use std::collections::HashMap;

use crate::error::{FormatError, Result, u16_at, u32_at};

/// A record of the sound table: flags (1 byte), the address of the file's
/// name, and the address of the loaded sound (empty in the file).
const SOUND_RECORD: usize = 9;
/// A record of the text table: the text's address, whether it scrolls, how
/// fast, and the number of its sound.
const TEXT_RECORD: usize = 16;
/// The voice of the first record of the text table.
const FIRST_VOICE: &[u8] = b"storyt01.wav";
/// Ends every text.
const END_MARK: u8 = b'|';
/// The title screen's copyright line starts like this (other, shorter texts
/// may too).
const COPYRIGHT: &str = "Copyright ©";

/// A part of a program file.
#[derive(Debug, Clone, Copy)]
struct Section {
    /// Where it goes in memory, counted from the program's base.
    memory: usize,
    /// Where it is in the file.
    file: usize,
    /// Its size in the file.
    size: usize,
}

/// A 32-bit Windows program or library.
struct Program<'a> {
    bytes: &'a [u8],
    /// The address the program is loaded at.
    base: usize,
    sections: Vec<Section>,
    /// Where the resources are in memory, counted from the base.
    resources: usize,
}

impl Program<'_> {
    fn parse(bytes: &[u8]) -> Result<Program<'_>> {
        let invalid = |why: &str| Err(FormatError::Invalid(why.to_string()));
        if !bytes.starts_with(b"MZ") {
            return invalid("not a program file");
        }
        let header = u32_at(bytes, 0x3C, "program header")? as usize;
        if bytes.get(header..header + 4) != Some(b"PE\0\0") {
            return invalid("not a Windows program");
        }
        let section_count = usize::from(u16_at(bytes, header + 6, "section count")?);
        let optional_size = usize::from(u16_at(bytes, header + 20, "header size")?);
        let optional = header + 24;
        if u16_at(bytes, optional, "program kind")? != 0x10B {
            return invalid("not a 32-bit program");
        }
        let base = u32_at(bytes, optional + 28, "base address")? as usize;
        let resources = u32_at(bytes, optional + 112, "resource address")? as usize;
        let sections = (0..section_count)
            .map(|i| {
                let at = optional + optional_size + 40 * i;
                Ok(Section {
                    memory: u32_at(bytes, at + 12, "section address")? as usize,
                    size: u32_at(bytes, at + 16, "section size")? as usize,
                    file: u32_at(bytes, at + 20, "section place")? as usize,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Program {
            bytes,
            base,
            sections,
            resources,
        })
    }

    /// Where in the file the place `memory` (counted from the base) is.
    fn place(&self, memory: usize) -> Option<usize> {
        let in_it = |s: &&Section| (s.memory..s.memory + s.size).contains(&memory);
        let section = self.sections.iter().find(in_it)?;
        Some(memory - section.memory + section.file)
    }

    /// The address in memory of `place` in the file.
    fn address(&self, place: usize) -> Option<u32> {
        let in_it = |s: &&Section| (s.file..s.file + s.size).contains(&place);
        let section = self.sections.iter().find(in_it)?;
        u32::try_from(place - section.file + section.memory + self.base).ok()
    }

    /// The text at `address`, up to the zero that ends it.
    fn text(&self, address: u32) -> Option<&[u8]> {
        let place = self.place((address as usize).checked_sub(self.base)?)?;
        let rest = self.bytes.get(place..)?;
        let end = rest.iter().position(|&b| b == 0)?;
        Some(&rest[..end])
    }

    /// The name of the sound in the record at `place`, if there is one.
    fn sound_name(&self, place: usize) -> Option<String> {
        let name = self.text(u32_at(self.bytes, place + 1, "sound name").ok()?)?;
        let name = String::from_utf8_lossy(name).to_lowercase();
        name.ends_with(".wav").then_some(name)
    }

    /// The names of all sounds, in the order the program numbers them.
    fn sound_names(&self) -> Option<Vec<String>> {
        // Find the first voice's record by searching for its name's address.
        let name = find(self.bytes, |b| {
            b.len() >= FIRST_VOICE.len() && b[..FIRST_VOICE.len()].eq_ignore_ascii_case(FIRST_VOICE)
        })?;
        let name = self.bytes[..name].iter().rposition(|&b| b == 0)? + 1;
        let address = self.address(name)?.to_le_bytes();
        let mut first = find(self.bytes, |b| b.starts_with(&address))?.checked_sub(1)?;
        while let Some(before) = first.checked_sub(SOUND_RECORD)
            && self.sound_name(before).is_some()
        {
            first = before;
        }
        let records = (first..self.bytes.len()).step_by(SOUND_RECORD);
        Some(records.map_while(|place| self.sound_name(place)).collect())
    }

    /// The number of the sound and the text in the record at `place`, if
    /// there is one.
    fn spoken(&self, place: usize, sounds: usize) -> Option<(usize, &[u8])> {
        let field = |i: usize| u32_at(self.bytes, place + 4 * i, "text record").ok();
        let (scrolls, sound) = (field(1)?, field(3)? as usize);
        let text = self.text(field(0)?)?;
        (scrolls <= 1 && sound < sounds && !text.is_empty()).then_some((sound, text))
    }

    /// The contents of resource `name` of the given `kind`.
    fn resource(&self, kind: &str, name: &str) -> Option<&[u8]> {
        // Three directories inside each other: kinds, names, languages.
        let root = self.place(self.resources)?;
        let kind = self.resource_entry(root, 0, Some(kind))?;
        let name = self.resource_entry(root, kind, Some(name))?;
        let any_language = self.resource_entry(root, name, None)?;
        let field = |i: usize| u32_at(self.bytes, root + any_language + 4 * i, "resource").ok();
        let (memory, size) = (field(0)? as usize, field(1)? as usize);
        let place = self.place(memory)?;
        self.bytes.get(place..place + size)
    }

    /// Where the entry called `name` (or the first one) of the resource
    /// directory at `directory` leads, counted from `root`.
    fn resource_entry(&self, root: usize, directory: usize, name: Option<&str>) -> Option<usize> {
        /// Marks a name or a directory in the numbers of an entry.
        const MARK: usize = 0x8000_0000;
        let at = root + directory;
        let named = usize::from(u16_at(self.bytes, at + 12, "resource names").ok()?);
        let numbered = usize::from(u16_at(self.bytes, at + 14, "resource numbers").ok()?);
        (0..named + numbered).find_map(|i| {
            let field = |n| u32_at(self.bytes, at + 16 + 8 * i + n, "resource entry").ok();
            let (called, leads_to) = (field(0)? as usize, field(4)? as usize);
            let found = match name {
                None => true,
                Some(_) if called & MARK == 0 => false,
                Some(name) => {
                    let text = root + (called & !MARK);
                    let length = usize::from(u16_at(self.bytes, text, "resource name").ok()?);
                    let letter = |n| u16_at(self.bytes, text + 2 + 2 * n, "resource name").ok();
                    let letters: Option<Vec<u16>> = (0..length).map(letter).collect();
                    String::from_utf16_lossy(&letters?).eq_ignore_ascii_case(name)
                }
            };
            found.then_some(leads_to & !MARK)
        })
    }
}

/// The first position in `bytes` where the rest `fits`.
fn find(bytes: &[u8], fits: impl Fn(&[u8]) -> bool) -> Option<usize> {
    (0..bytes.len()).find(|&i| fits(&bytes[i..]))
}

/// Decodes Latin-1 text: each byte is the character with that code.
fn letters(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// A text from the table, without its end mark and with single spaces
/// between words. Line breaks are kept.
fn tidy(text: &[u8]) -> String {
    let end = text.iter().position(|&b| b == END_MARK);
    let text = letters(&text[..end.unwrap_or(text.len())]);
    let lines = text.trim().lines();
    let tidy_line = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
    lines.map(tidy_line).collect::<Vec<_>>().join("\n")
}

/// The text of every voice file, read from `Diablo.exe` (or `Hellfire.exe`):
/// file names (lower case, with backslashes) and their texts.
pub fn spoken_texts(program: &[u8]) -> Result<HashMap<String, String>> {
    let program = Program::parse(program)?;
    let missing = |what: &str| FormatError::Invalid(format!("the program has no {what}"));
    let sounds = program
        .sound_names()
        .ok_or_else(|| missing("table of sounds"))?;
    let is_first = |sound: usize| sounds[sound].as_bytes().ends_with(FIRST_VOICE);
    let first = (0..program.bytes.len())
        .step_by(4)
        .find(|&place| {
            let record = program.spoken(place, sounds.len());
            record.is_some_and(|(sound, _)| is_first(sound))
        })
        .ok_or_else(|| missing("table of spoken texts"))?;
    let mut texts = HashMap::new();
    let records = (first..program.bytes.len()).step_by(TEXT_RECORD);
    for (sound, text) in records.map_while(|place| program.spoken(place, sounds.len())) {
        let text = tidy(text);
        // Some voices have an empty text too.
        if !text.is_empty() {
            texts.entry(sounds[sound].clone()).or_insert(text);
        }
    }
    Ok(texts)
}

/// The lines of the credits, from the bytes of `diabloui.dll`. Names start
/// with a tab.
pub fn credits(library: &[u8]) -> Result<Vec<String>> {
    let program = Program::parse(library)?;
    let text = program
        .resource("TEXT_FILES", "IDR_CREDITS")
        .ok_or_else(|| FormatError::Invalid("the library has no credits".to_string()))?;
    let text = letters(text);
    let lines = text.trim_end().lines();
    Ok(lines.map(|line| line.trim_end().to_string()).collect())
}

/// The copyright line of the title screen, from the bytes of `diabloui.dll`.
pub fn copyright(library: &[u8]) -> Result<String> {
    Program::parse(library)?;
    let start: Vec<u8> = COPYRIGHT
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let texts = (0..library.len()).filter(|&at| library[at..].starts_with(&start));
    let texts = texts.map(|at| {
        let (pairs, _) = library[at..].as_chunks::<2>();
        let letters = pairs.iter().map(|&pair| u16::from_le_bytes(pair));
        let letters: Vec<u16> = letters.take_while(|&letter| letter != 0).collect();
        String::from_utf16_lossy(&letters)
    });
    texts
        .max_by_key(String::len)
        .ok_or_else(|| FormatError::Invalid("the library has no copyright line".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the test programs are loaded, and where their one section is in
    /// memory and in the file.
    const BASE: u32 = 0x40_0000;
    const MEMORY: u32 = 0x1000;
    const FILE: u32 = 0x200;

    /// A tiny program file whose one section holds `contents`.
    fn program(contents: &[u8]) -> Vec<u8> {
        let mut p = vec![0; FILE as usize];
        let mut put = |at: usize, bytes: &[u8]| p[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, b"MZ");
        put(0x3C, &0x40u32.to_le_bytes());
        put(0x40, b"PE\0\0");
        put(0x46, &1u16.to_le_bytes()); // one section
        put(0x54, &0xE0u16.to_le_bytes());
        let optional = 0x58;
        put(optional, &0x10Bu16.to_le_bytes());
        put(optional + 28, &BASE.to_le_bytes());
        put(optional + 112, &MEMORY.to_le_bytes()); // resources, if any
        let section = optional + 0xE0;
        put(section + 12, &MEMORY.to_le_bytes());
        put(section + 16, &(contents.len() as u32).to_le_bytes());
        put(section + 20, &FILE.to_le_bytes());
        p.extend(contents);
        p
    }

    /// The contents of a section, with texts and the addresses of them.
    #[derive(Default)]
    struct Contents(Vec<u8>);

    impl Contents {
        fn text(&mut self, text: &str) -> u32 {
            let address = BASE + MEMORY + self.0.len() as u32;
            self.0.extend(text.as_bytes());
            self.0.push(0);
            address
        }

        fn numbers(&mut self, numbers: &[u32]) {
            for n in numbers {
                self.0.extend(n.to_le_bytes());
            }
        }
    }

    #[test]
    fn texts_are_found_by_their_voice() {
        let mut c = Contents::default();
        c.text("");
        let sounds = [
            "Sfx\\Misc\\Walk1.wav",
            "Sfx\\Towners\\Storyt01.wav",
            "Sfx\\Monsters\\Butcher.wav",
            "Sfx\\Towners\\Bmaid01.wav",
        ]
        .map(|name| c.text(name));
        let texts = [
            " Good day.  Sit\ndown. |",
            "|",
            " |",
            "Hello!|",
            "Later words|",
        ];
        let texts = texts.map(|text| c.text(text));
        c.0.extend([0; 3]); // the sound table starts anywhere
        for name in sounds {
            c.0.push(1);
            c.numbers(&[name, 0]);
        }
        c.0.resize(c.0.len().next_multiple_of(4) + 4, 0);
        let sound_of = [1, 1, 2, 3, 3];
        for (text, sound) in texts.into_iter().zip(sound_of) {
            c.numbers(&[text, 1, 5, sound]);
        }
        c.numbers(&[0, 77]);

        let spoken = spoken_texts(&program(&c.0)).unwrap();
        assert_eq!(spoken["sfx\\towners\\storyt01.wav"], "Good day. Sit\ndown.");
        assert_eq!(spoken["sfx\\towners\\bmaid01.wav"], "Hello!");
        assert_eq!(spoken.len(), 2, "empty texts are left out");
    }

    #[test]
    fn the_longest_copyright_line_is_found() {
        let mut c = Contents::default();
        for text in ["Copyright", "Copyright © 1", "Copyright © 1 Someone", "B"] {
            let letters = text.encode_utf16().chain([0]);
            c.0.extend(letters.flat_map(u16::to_le_bytes));
        }
        let line = copyright(&program(&c.0)).unwrap();
        assert_eq!(line, "Copyright © 1 Someone");
        assert!(copyright(&program(b"nothing")).is_err());
    }

    #[test]
    fn credits_are_a_resource() {
        let mut c = Contents::default();
        let name = |text: &str| -> Vec<u8> {
            let letters = text.encode_utf16().flat_map(u16::to_le_bytes);
            let length = (text.len() as u16).to_le_bytes();
            length.into_iter().chain(letters).collect()
        };
        const MARK: u32 = 0x8000_0000;
        // Kinds at 0, names at 32, languages at 64, the entry at 96, then
        // the names' letters at 112 and 144 and the text at 176.
        c.numbers(&[0, 0, 0, 2]); // two named kinds
        c.numbers(&[MARK | 144, 0, MARK | 112, MARK | 32]);
        c.numbers(&[0, 0, 0, 1, MARK | 144, MARK | 64]);
        c.0.resize(64, 0);
        c.numbers(&[0, 0, 0, 1 << 16, 1033, 96]); // one numbered language
        c.0.resize(96, 0);
        let text = b"Programming\r\n\tS\xE9bastien \r\n\r\n";
        c.numbers(&[MEMORY + 176, text.len() as u32, 0, 0]);
        c.0.extend(name("TEXT_FILES"));
        c.0.resize(144, 0);
        c.0.extend(name("IDR_CREDITS"));
        c.0.resize(176, 0);
        c.0.extend(text);

        assert_eq!(
            credits(&program(&c.0)).unwrap(),
            ["Programming", "\tS\u{E9}bastien"]
        );
    }

    #[test]
    fn other_files_are_refused() {
        assert!(spoken_texts(b"").is_err());
        assert!(spoken_texts(b"MZ").is_err());
        assert!(credits(&[0; 2000]).is_err());
        // A program without the tables.
        let other = program(b"nothing of interest here\0");
        assert!(spoken_texts(&other).is_err());
        assert!(credits(&other).is_err());
        // A file cut short anywhere gives an error, not a panic.
        for end in 0..other.len() {
            assert!(spoken_texts(&other[..end]).is_err());
            assert!(credits(&other[..end]).is_err());
        }
    }
}
