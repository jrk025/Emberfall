//! Tells the program its build number, and embeds the icon into the Windows
//! program. The resource file is simple enough to write here, so no resource
//! compiler is needed.

use std::path::Path;
use std::process::Command;

/// Our icon, drawn by `tools/icon/make_icon.py`.
const ICON: &str = "emberfall.ico";

/// Windows' numbers for a single picture and for an icon made of them.
const PICTURE: u16 = 3;
const ICON_GROUP: u16 = 14;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={ICON}");
    println!("cargo::rustc-env=EMBERFALL_BUILD={}", build_number());
    let is = |name: &str, wanted: &str| std::env::var(name).is_ok_and(|v| v == wanted);
    if !is("CARGO_CFG_TARGET_OS", "windows") || !is("CARGO_CFG_TARGET_ENV", "msvc") {
        return;
    }
    let icon = std::fs::read(ICON).expect("the icon is beside the build script");
    let folder = std::env::var("OUT_DIR").expect("cargo says where to write");
    let file = Path::new(&folder).join("emberfall.res");
    std::fs::write(&file, resources(&icon)).expect("the build folder can be written to");
    println!("cargo::rustc-link-arg-bins={}", file.display());
}

/// How many commits this is built from, and the last one's short name.
fn build_number() -> String {
    let git = |args: &[&str]| {
        let output = Command::new("git").args(args).output().ok()?;
        let text = String::from_utf8(output.stdout).ok()?;
        output.status.success().then(|| text.trim().to_string())
    };
    // It grows with every commit.
    if let Some(log) = git(&["rev-parse", "--git-path", "logs/HEAD"])
        && Path::new(&log).exists()
    {
        println!("cargo::rerun-if-changed={log}");
    }
    match (
        git(&["rev-list", "--count", "HEAD"]),
        git(&["rev-parse", "--short", "HEAD"]),
    ) {
        (Some(count), Some(commit)) => format!("{count} ({commit})"),
        _ => "unknown".into(),
    }
}

/// The resource file for the icon file `icon`.
fn resources(icon: &[u8]) -> Vec<u8> {
    let mut file = Vec::new();
    // It begins with an empty resource.
    add(&mut file, 0, 0, &[]);
    let count = u16::from_le_bytes([icon[4], icon[5]]);
    let mut group = icon[..6].to_vec();
    for number in 1..=count {
        let entry = &icon[6 + 16 * usize::from(number - 1)..][..16];
        let at = |i: usize| u32::from_le_bytes([0, 1, 2, 3].map(|k| entry[i + k])) as usize;
        let (size, start) = (at(8), at(12));
        add(&mut file, PICTURE, number, &icon[start..start + size]);
        // The same as in the icon file, but with the picture's number
        // instead of where it starts.
        group.extend(&entry[..12]);
        group.extend(number.to_le_bytes());
    }
    add(&mut file, ICON_GROUP, 1, &group);
    file
}

/// Adds the resource `number` of the kind `kind` to `file`.
fn add(file: &mut Vec<u8>, kind: u16, number: u16, data: &[u8]) {
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(32u32.to_le_bytes()); // this head's size
    for id in [kind, number] {
        file.extend([0xFF, 0xFF]); // a number follows, not a name
        file.extend(id.to_le_bytes());
    }
    file.extend([0; 16]); // versions, flags and language: nothing special
    file.extend(data);
    file.resize(file.len().next_multiple_of(4), 0);
}
