//! `mpq-tool` — inspect, list and extract files from MPQ archives.
//!
//! Diablo's archive doesn't store file names, so listing and extracting
//! everything needs a *listfile*: a text file with one file name per line.
//! By default `data/listfiles/diabdat.txt` is used.

use std::fs;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use d1_mpq::tables::BlockFlags;
use d1_mpq::{Archive, MpqError};

/// Listfile used when none is given with `--listfile`.
const DEFAULT_LISTFILE: &str = "data/listfiles/diabdat.txt";

const USAGE: &str = "\
mpq-tool — inspect, list and extract MPQ archives

USAGE:
    mpq-tool info        <archive>
    mpq-tool list        <archive> [--listfile <file>]
    mpq-tool extract     <archive> <name> [<output-file>]
    mpq-tool extract-all <archive> <output-dir> [--listfile <file>]
    mpq-tool check       <archive> <names-file>

COMMANDS:
    info         Show the archive header and statistics
    list         List every file from the listfile that exists in the archive
    extract      Extract one file (default output: its base name)
    extract-all  Extract every file from the listfile into a folder
    check        Print the names from <names-file> that exist in the archive
                 (useful to grow the listfile)

Names use backslashes like the game does (levels\\towndata\\town.cel);
forward slashes work too. Upper/lower case doesn't matter.
";

/// Anything that can stop a command, with a message for the user.
type CmdResult = Result<(), String>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("info") => with_archive(&args, 2, |archive, _| cmd_info(archive)),
        Some("list") => with_archive(&args, 2, |archive, rest| {
            cmd_list(archive, &listfile_option(rest)?)
        }),
        Some("extract") => with_archive(&args, 3, |archive, rest| {
            cmd_extract(archive, &rest[0], rest.get(1).map(PathBuf::from))
        }),
        Some("extract-all") => with_archive(&args, 3, |archive, rest| {
            let listfile = listfile_option(&rest[1..])?;
            cmd_extract_all(archive, Path::new(&rest[0]), &listfile)
        }),
        Some("check") => with_archive(&args, 3, |archive, rest| {
            cmd_check(archive, Path::new(&rest[0]))
        }),
        Some("help" | "--help" | "-h") | None => {
            print!("{USAGE}");
            Ok(())
        }
        Some(other) => Err(format!("unknown command '{other}'\n\n{USAGE}")),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

type FileArchive = Archive<BufReader<fs::File>>;

/// Checks the argument count, opens the archive (`args[1]`) and runs
/// `command` with the remaining arguments.
fn with_archive(
    args: &[String],
    min_args: usize,
    command: impl FnOnce(&mut FileArchive, &[String]) -> CmdResult,
) -> CmdResult {
    if args.len() < min_args {
        return Err(format!("not enough arguments\n\n{USAGE}"));
    }
    let path = &args[1];
    let mut archive = Archive::open(path).map_err(|e| format!("cannot open {path}: {e}"))?;
    command(&mut archive, &args[2..])
}

/// Reads an optional `--listfile <file>` from the remaining arguments.
fn listfile_option(rest: &[String]) -> Result<PathBuf, String> {
    match rest {
        [] => Ok(PathBuf::from(DEFAULT_LISTFILE)),
        [flag, path] if flag == "--listfile" => Ok(PathBuf::from(path)),
        _ => Err(format!("unexpected arguments: {}", rest.join(" "))),
    }
}

/// Reads a listfile: one name per line; blank lines and `#` comments are skipped.
fn read_listfile(path: &Path) -> Result<Vec<String>, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read listfile {}: {e}", path.display()))?;
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(String::from)
        .collect())
}

/// Short text describing how a file is stored, for example `imploded+encrypted`.
fn describe_flags(flags: BlockFlags) -> String {
    let names = [
        (BlockFlags::IMPLODE, "imploded"),
        (BlockFlags::COMPRESS, "compressed"),
        (BlockFlags::ENCRYPTED, "encrypted"),
        (BlockFlags::FIX_KEY, "fixkey"),
        (BlockFlags::SINGLE_UNIT, "single"),
        (BlockFlags::SECTOR_CRC, "crc"),
    ];
    let parts: Vec<&str> = names
        .iter()
        .filter(|(bit, _)| flags.has(*bit))
        .map(|(_, name)| *name)
        .collect();
    if parts.is_empty() {
        "stored".to_string()
    } else {
        parts.join("+")
    }
}

fn cmd_info(archive: &mut FileArchive) -> CmdResult {
    let h = archive.header().clone();
    println!("Format version:     {}", h.format_version);
    println!("Archive size:       {} bytes", h.archive_size);
    println!("Sector size:        {} bytes", h.sector_size);
    println!(
        "Hash table:         {} entries at offset {}",
        h.hash_table_entries, h.hash_table_offset
    );
    println!(
        "Block table:        {} entries at offset {}",
        h.block_table_entries, h.block_table_offset
    );
    println!("Files:              {}", archive.file_count());

    // How many blocks use each storage method?
    let mut counts: Vec<(String, usize)> = Vec::new();
    for block in archive.block_table() {
        if !block.flags.has(BlockFlags::EXISTS) {
            continue;
        }
        let kind = describe_flags(block.flags);
        match counts.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, n)) => *n += 1,
            None => counts.push((kind, 1)),
        }
    }
    println!("Storage methods:");
    for (kind, n) in counts {
        println!("  {kind:<30} {n}");
    }
    Ok(())
}

fn cmd_list(archive: &mut FileArchive, listfile: &Path) -> CmdResult {
    let names = read_listfile(listfile)?;
    let mut found = 0;
    println!("{:>10} {:>10}  {:<28} name", "size", "stored", "storage");
    for name in &names {
        if let Some(info) = archive.find(name) {
            found += 1;
            println!(
                "{:>10} {:>10}  {:<28} {name}",
                info.block.file_size,
                info.block.stored_size,
                describe_flags(info.block.flags)
            );
        }
    }
    println!(
        "\n{found} files listed; the archive holds {} files ({} names unknown).",
        archive.file_count(),
        archive.file_count().saturating_sub(found)
    );
    Ok(())
}

fn cmd_extract(archive: &mut FileArchive, name: &str, output: Option<PathBuf>) -> CmdResult {
    let data = archive.read_file(name).map_err(|e| e.to_string())?;
    let output =
        output.unwrap_or_else(|| PathBuf::from(name.rsplit(['\\', '/']).next().unwrap_or(name)));
    fs::write(&output, &data).map_err(|e| format!("cannot write {}: {e}", output.display()))?;
    println!("{name} → {} ({} bytes)", output.display(), data.len());
    Ok(())
}

fn cmd_extract_all(archive: &mut FileArchive, out_dir: &Path, listfile: &Path) -> CmdResult {
    let names = read_listfile(listfile)?;
    let (mut extracted, mut failed) = (0, 0);
    for name in &names {
        let data = match archive.read_file(name) {
            Ok(data) => data,
            Err(MpqError::FileNotFound(_)) => continue,
            Err(e) => {
                eprintln!("  failed: {e}");
                failed += 1;
                continue;
            }
        };
        // `levels\towndata\town.cel` → `<out_dir>/levels/towndata/town.cel`
        let path = name
            .split(['\\', '/'])
            .fold(out_dir.to_path_buf(), |path, part| path.join(part));
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        fs::write(&path, &data).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        extracted += 1;
    }
    println!(
        "Extracted {extracted} files to {} ({failed} failed).",
        out_dir.display()
    );
    if failed > 0 {
        Err(format!("{failed} files could not be extracted"))
    } else {
        Ok(())
    }
}

fn cmd_check(archive: &mut FileArchive, names_file: &Path) -> CmdResult {
    let names = read_listfile(names_file)?;
    let mut out = std::io::stdout().lock();
    for name in &names {
        if archive.contains(name) {
            writeln!(out, "{name}").map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
