//! The game executable.
//!
//! Opens the window and runs the fixed 20-ticks-per-second game loop with
//! interpolated drawing. Run with `--help` for the options.

// No console window beside the game. Debug builds keep it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod afterglow;
mod app;
mod automap_view;
mod blood;
mod blood_shapes;
mod camera;
mod chat;
mod cursor;
mod echo;
mod exp_text;
mod files;
mod footprints;
mod gamepad;
mod gold_split;
mod hud;
mod hud_motion;
mod input;
mod item_names;
mod item_view;
mod journal;
mod level_view;
mod life_bars;
mod missile_view;
mod overlay;
mod search;
mod settings;
mod sparks;
mod speech_view;
mod spell_view;
mod stats;
mod system;
mod update;
mod world_view;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use d1_render::layout::{ClassicScaling, DisplayMode};
use winit::event_loop::{ControlFlow, EventLoop};

use d1_core::character::{Class, MAX_LEVEL};
use d1_core::difficulty::Difficulty;
use d1_core::dungeon::MAX_DEPTH;
use d1_core::quest_level::QuestLevel;
use d1_core::spell::Spell;
use d1_core::world::Area;

use crate::app::{App, Options};
use crate::files::SaveFolder;
use crate::gamepad::Script;
use crate::search::find_game;
use crate::settings::{Settings, WindowMode};

const HELP: &str = "\
Emberfall — our own engine for Diablo 1

USAGE: Emberfall [OPTIONS]

Without options about the game itself the menus open first. --level, --seed,
--at, --class, --difficulty, --hero-level, --autocast, --peaceful,
--only-bosses, --gear, --by-boss, --hover, --descend, --walkers, --battle and --benchmark start a
game at once.

Display options count for this run only, over what the settings file has.

  --windowed           start in a window (default)
  --fullscreen         start in borderless fullscreen
  --exclusive          start in exclusive fullscreen
  --size WxH           exclusive fullscreen resolution (default 1920x1080)
  --window WxH         window size (default 1280x720)
  --classic            classic 4:3 (640x480) instead of widescreen
  --widescreen         widescreen instead of classic 4:3
  --smooth             smooth instead of integer scaling in classic mode
  --vsync, --no-vsync  turn VSync on or off
  --fps-cap N          limit the frame rate to N
  --walkers N          number of demo monsters roaming the town (default 0)
  --benchmark [SECS]   measure frame times for SECS seconds (default 10),
                       print the result and quit; implies borderless
                       fullscreen, no VSync and 2000 monsters unless set
  --overlay            debug: show frame times, counts and the keys
  --battle             debug: a level full of monsters (13 unless --level is
                       given) fights a hero who can't die and never stops
                       casting; with --benchmark, measures that instead
  --assets DIR         folder with DIABDAT.MPQ, for development (without it
                       Emberfall runs only from the Diablo folder)
  --saves DIR          folder for the settings and saved games (default: the
                       original game's or DevilutionX's, with the same saved
                       games; if there is none or it can't be written to,
                       Saved Games\\d1 in your Windows user folder)
  --level N            start on dungeon level N (1-16, 17-24 with Hellfire)
                       or on a quest level (leoric, bone, water, lazarus)
                       instead of in town
  --seed S             the game's seed (hex), which decides every dungeon
                       level's layout (default: random)
  --at X,Y             start the player on square X,Y (default: the
                       area's arrival square, 75,68 in town)
  --hellfire           play Hellfire: its files hellfire.mpq, hfmonk.mpq,
                       hfmusic.mpq and hfvoice.mpq must be with DIABDAT.MPQ
                       or in a folder called hellfire there or beside it
  --diablo             play Diablo (default: what was played last)
  --class C            play a warrior (default), rogue, sorcerer or, in
                       Hellfire, monk
  --difficulty D       play on normal (default), nightmare, hell, torment
                       or inferno
  --hero-level N       debug: start as a hero of level N (1-50)
  --immortal           debug: nothing can take life from the hero, in new
                       and in saved games
  --gold N             debug: N more gold in the pack when a game starts,
                       new or saved (as much as fits)
  --autocast SPELL     debug: learn SPELL (e.g. fireball) and keep casting
                       it at the nearest monster in sight
  --peaceful           no monsters (to look around the levels)
  --only-bosses        debug: no monsters but the bosses (unique monsters),
                       to fight them alone
  --gear               debug: wear some of the best unique items
  --by-boss            debug: start next to Diablo, or else the level's first
                       boss
  --hover X,Y          debug: act as if the mouse were over square X,Y
                       (shows what is there: names, life bars)
  --crash HOW          debug: crash at once, to see what is then told:
                       \"panic\", or \"hard\" as a faulty driver would
  --mute               no sound
  --no-movies          leave out the movies
  --sound-log          debug: print every sound and music change
  --keep-mouse         debug: remember the mouse position when it leaves the
                       window (for scripted clicks)
  --no-pointer         debug: don't draw where the gamepad points (for
                       recordings)
  --pad STEPS          debug: play these steps of a gamepad, e.g.
                       \"1,0:20 a wait:10 lb+x\": the left stick to the right
                       for 20 ticks, A, a pause, LB and X together
  --descend            debug autopilot: walk to the down stairs on every
                       level, all the way to the bottom (implies --peaceful)
  --help               show this text

The keys are listed in the game's settings, under CONTROLS.";

/// Where `--battle` takes place unless `--level` says otherwise: Hell, which
/// has the most monster types with attacks of their own.
const BATTLEFIELD: Area = Area::Dungeon(13);

/// The options that are about the game itself: any of them skips the menus.
const GAME_OPTIONS: [&str; 16] = [
    "--level",
    "--seed",
    "--at",
    "--class",
    "--difficulty",
    "--hero-level",
    "--autocast",
    "--peaceful",
    "--only-bosses",
    "--gear",
    "--by-boss",
    "--hover",
    "--descend",
    "--walkers",
    "--benchmark",
    "--battle",
];

/// What the command line asked for.
#[derive(Debug)]
enum Command {
    Run(Box<Options>),
    Crash(system::Crash),
    Help,
}

/// Parses `WxH` (for example `1920x1080`).
fn parse_size(text: &str) -> Result<(u32, u32), String> {
    let (w, h) = text
        .split_once(['x', 'X'])
        .ok_or_else(|| format!("expected WIDTHxHEIGHT, got '{text}'"))?;
    let parse = |n: &str| n.trim().parse::<u32>().ok().filter(|&n| n > 0);
    match (parse(w), parse(h)) {
        (Some(w), Some(h)) => Ok((w, h)),
        _ => Err(format!("expected WIDTHxHEIGHT, got '{text}'")),
    }
}

/// Parses "X,Y" (a town square).
fn parse_position(text: &str) -> Result<(i32, i32), String> {
    let (x, y) = text
        .split_once(',')
        .ok_or_else(|| format!("expected X,Y, got '{text}'"))?;
    let parse = |n: &str| {
        n.trim()
            .parse::<i32>()
            .ok()
            .filter(|n| (0..112).contains(n))
    };
    match (parse(x), parse(y)) {
        (Some(x), Some(y)) => Ok((x, y)),
        _ => Err(format!(
            "--at: '{text}' is not a square between 0,0 and 111,111"
        )),
    }
}

/// Parses a dungeon level number (1–16).
fn parse_level(text: &str) -> Result<Area, String> {
    let text = text.trim();
    let quest_level = match text.to_lowercase().as_str() {
        "leoric" => Some(QuestLevel::SkeletonKing),
        "bone" => Some(QuestLevel::ChamberOfBone),
        "water" => Some(QuestLevel::PoisonedWater),
        "lazarus" => Some(QuestLevel::Lazarus),
        _ => None,
    };
    if let Some(q) = quest_level {
        return Ok(Area::Quest(q));
    }
    text.parse::<u8>()
        .ok()
        .filter(|n| (1..=MAX_DEPTH).contains(n))
        .map(Area::Dungeon)
        .ok_or_else(|| {
            format!(
                "--level: '{text}' is not a level between 1 and {MAX_DEPTH} \
                 or one of leoric, bone, water, lazarus"
            )
        })
}

/// Parses a spell id from `data/spells.ron` (for example `fire_wall`).
fn parse_spell(text: &str) -> Result<Spell, String> {
    let id = text.trim().to_lowercase();
    Spell::ALL
        .into_iter()
        .find(|s| s.data().id == id)
        .ok_or_else(|| format!("--autocast: '{text}' is not a spell id (e.g. firebolt, fire_wall)"))
}

/// Parses a class name.
fn parse_class(text: &str) -> Result<Class, String> {
    match text.trim().to_lowercase().as_str() {
        "warrior" => Ok(Class::Warrior),
        "rogue" => Ok(Class::Rogue),
        "sorcerer" | "sorceror" => Ok(Class::Sorcerer),
        "monk" => Ok(Class::Monk),
        _ => Err(format!(
            "--class: '{text}' is not warrior, rogue, sorcerer or monk"
        )),
    }
}

/// Parses how hard the game is.
fn parse_difficulty(text: &str) -> Result<Difficulty, String> {
    let wanted = text.trim();
    let found = Difficulty::ALL.into_iter();
    let mut found = found.filter(|d| d.name().eq_ignore_ascii_case(wanted));
    found.next().ok_or_else(|| {
        format!("--difficulty: '{text}' is not normal, nightmare, hell, torment or inferno")
    })
}

/// Parses how to crash.
fn parse_crash(text: &str) -> Result<system::Crash, String> {
    match text {
        "panic" => Ok(system::Crash::Panic),
        "hard" => Ok(system::Crash::Hard),
        _ => Err(format!("--crash: '{text}' is not panic or hard")),
    }
}

/// Parses a seed written in hexadecimal (an optional `0x` is allowed).
fn parse_seed(text: &str) -> Result<u64, String> {
    let digits = text.trim().trim_start_matches("0x");
    u64::from_str_radix(digits, 16).map_err(|_| format!("--seed: '{text}' is not a hex number"))
}

/// A seed for a new game when none is given: the current time.
pub(crate) fn random_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0xD1AB, |t| t.as_nanos() as u64)
}

/// Turns the command-line arguments (without the program name) into options.
/// `kept` is what the settings file holds.
fn parse_args(args: impl IntoIterator<Item = String>, kept: &Settings) -> Result<Command, String> {
    let mut settings = kept.display.clone();
    let mut saves = None;
    let mut assets_dir = None;
    let mut walkers = None;
    let mut start = None;
    let mut area = None;
    let mut seed = None;
    let mut benchmark = None;
    let mut battle = false;
    let mut descend = false;
    let mut peaceful = false;
    let mut only_bosses = false;
    let mut gear = false;
    let mut by_boss = false;
    let mut crash = None;
    let mut mute = false;
    let mut movies = true;
    let mut hellfire = None;
    let mut class = Class::Warrior;
    let mut difficulty = Difficulty::Normal;
    let mut hero_level = 1;
    let mut gold = 0;
    let mut immortal = false;
    let mut autocast = None;
    let mut hover = None;
    let mut sound_log = false;
    let mut keep_mouse = false;
    let mut no_pointer = false;
    let mut pad = None;
    let mut window_mode = None;
    let mut vsync = None;

    let mut args = args.into_iter().peekable();
    let mut menu = true;
    while let Some(arg) = args.next() {
        menu &= !GAME_OPTIONS.contains(&arg.as_str());
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--windowed" => window_mode = Some(WindowMode::Windowed),
            "--fullscreen" => window_mode = Some(WindowMode::Borderless),
            "--exclusive" => window_mode = Some(WindowMode::Exclusive),
            "--size" => settings.fullscreen_size = parse_size(&value("--size")?)?,
            "--window" => settings.windowed_size = parse_size(&value("--window")?)?,
            "--widescreen" => settings.display_mode = DisplayMode::Widescreen,
            "--classic" => settings.display_mode = DisplayMode::Classic,
            "--smooth" => settings.classic_scaling = ClassicScaling::Smooth,
            "--vsync" => vsync = Some(true),
            "--no-vsync" => vsync = Some(false),
            "--fps-cap" => {
                let text = value("--fps-cap")?;
                let cap = text
                    .parse::<u32>()
                    .ok()
                    .filter(|&n| n > 0)
                    .ok_or_else(|| format!("--fps-cap: '{text}' is not a positive number"))?;
                settings.fps_cap = Some(cap);
            }
            "--walkers" => {
                let text = value("--walkers")?;
                walkers = Some(
                    text.parse::<usize>()
                        .map_err(|_| format!("--walkers: '{text}' is not a number"))?,
                );
            }
            "--assets" => assets_dir = Some(PathBuf::from(value("--assets")?)),
            "--saves" => saves = Some(SaveFolder::new(PathBuf::from(value("--saves")?))),
            "--at" => start = Some(parse_position(&value("--at")?)?),
            "--level" => area = Some(parse_level(&value("--level")?)?),
            "--seed" => seed = Some(parse_seed(&value("--seed")?)?),
            "--descend" => descend = true,
            "--battle" => battle = true,
            "--overlay" => settings.show_overlay = true,
            "--peaceful" => peaceful = true,
            "--only-bosses" => only_bosses = true,
            "--gear" => gear = true,
            "--by-boss" => by_boss = true,
            "--crash" => crash = Some(parse_crash(&value("--crash")?)?),
            "--mute" => mute = true,
            "--no-movies" => movies = false,
            "--hellfire" => hellfire = Some(true),
            "--diablo" => hellfire = Some(false),
            "--class" => class = parse_class(&value("--class")?)?,
            "--difficulty" => difficulty = parse_difficulty(&value("--difficulty")?)?,
            "--hero-level" => {
                let text = value("--hero-level")?;
                hero_level = text
                    .parse::<i32>()
                    .ok()
                    .filter(|n| (1..=MAX_LEVEL).contains(n))
                    .ok_or_else(|| {
                        format!("--hero-level: '{text}' is not a level between 1 and {MAX_LEVEL}")
                    })?;
            }
            "--immortal" => immortal = true,
            "--gold" => {
                let text = value("--gold")?;
                gold = text
                    .parse::<i32>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| format!("--gold: '{text}' is not an amount of gold"))?;
            }
            "--autocast" => autocast = Some(parse_spell(&value("--autocast")?)?),
            "--hover" => hover = Some(parse_position(&value("--hover")?)?),
            "--sound-log" => sound_log = true,
            "--keep-mouse" => keep_mouse = true,
            "--no-pointer" => no_pointer = true,
            "--pad" => pad = Some(Script::parse(&value("--pad")?)?),
            "--benchmark" => {
                // The number of seconds is optional.
                let seconds = match args.peek().and_then(|next| next.parse::<u64>().ok()) {
                    Some(seconds) => {
                        args.next();
                        seconds
                    }
                    None => 10,
                };
                benchmark = Some(Duration::from_secs(seconds.max(1)));
            }
            other => return Err(format!("unknown option '{other}' (see --help)")),
        }
    }

    if let Some(crash) = crash {
        return Ok(Command::Crash(crash));
    }
    let benchmarking = benchmark.is_some();
    if class == Class::Monk {
        // There are only monks in Hellfire.
        hellfire = Some(true);
    }
    settings.window_mode = window_mode.unwrap_or(if benchmarking {
        WindowMode::Borderless
    } else {
        settings.window_mode
    });
    if settings.window_mode != WindowMode::Windowed {
        settings.fullscreen_kind = settings.window_mode;
    }
    settings.vsync = vsync.unwrap_or(!benchmarking && settings.vsync);
    Ok(Command::Run(Box::new(Options {
        settings,
        kept: kept.clone(),
        // The benchmark always measures the same: it neither reads nor
        // changes the settings.
        saves: saves.filter(|_| !benchmarking),
        menu,
        movies,
        assets_dir,
        walkers: walkers.unwrap_or(if benchmarking && !battle { 2000 } else { 0 }),
        area: area.unwrap_or(if battle { BATTLEFIELD } else { Area::Town }),
        start,
        seed: seed.unwrap_or_else(random_seed),
        benchmark,
        battle,
        descend,
        peaceful: peaceful || descend,
        only_bosses,
        gear,
        by_boss,
        // The benchmark runs silent.
        mute: mute || benchmarking,
        autocast,
        hover,
        sound_log,
        keep_mouse,
        no_pointer,
        pad,
        launcher: hellfire.is_none(),
        hellfire: hellfire.unwrap_or(kept.hellfire && !benchmarking),
        keep_game: None,
        class,
        difficulty,
        hero_level,
        immortal,
        gold,
    })))
}

/// The options for this run: the command line on top of the settings file.
/// The command line may choose the settings folder; otherwise it is the
/// original game's folder, and its heroes are brought over.
fn read_options() -> Result<Command, String> {
    let args = || std::env::args().skip(1);
    let first = match parse_args(args(), &Settings::default())? {
        Command::Run(options) if options.benchmark.is_none() => options,
        other => return Ok(other),
    };
    let mut data = first.assets_dir;
    let saves = match first.saves {
        Some(saves) => Some(saves),
        None => {
            data = data.or_else(|| find_game().ok());
            let program = std::env::current_exe().ok();
            let original = files::original_folder(
                program.and_then(|exe| Some(exe.parent()?.to_path_buf())),
                data.clone(),
                system::gog_folder(),
                files::devilutionx_folder(),
            );
            let usual = SaveFolder::usual();
            match &original {
                Some(original) => SaveFolder::in_original(original, usual),
                None => usual,
            }
        }
    };
    let settings = saves.as_ref().map(Settings::load).unwrap_or_default();
    let mut command = parse_args(args(), &settings)?;
    if let Command::Run(options) = &mut command {
        options.assets_dir = data;
        options.saves = saves;
    }
    Ok(command)
}

fn main() -> ExitCode {
    if system::run(play) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Writes into the log what everything else depends on.
fn say_what_runs() {
    let version = env!("CARGO_PKG_VERSION");
    log::info!("Emberfall v{version} on {}", system::version());
    if let Ok(exe) = std::env::current_exe() {
        log::info!("Started as {}", exe.display());
    }
}

/// The whole program. Fails with the reason why the game can't go on.
fn play() -> Result<(), String> {
    say_what_runs();
    let mut options = match read_options()? {
        Command::Run(options) => *options,
        Command::Crash(how) => {
            journal::keep_in(SaveFolder::usual().as_ref().map(SaveFolder::folder));
            return system::crash(how);
        }
        Command::Help => {
            println!("{HELP}");
            return Ok(());
        }
    };
    let saves = options.saves.clone().or_else(SaveFolder::usual);
    journal::keep_in(saves.as_ref().map(SaveFolder::folder));
    if let Some(folder) = options.saves.as_ref().map(SaveFolder::folder) {
        log::info!("The heroes are in {}", folder.display());
    }
    if options.assets_dir.is_none() {
        options.assets_dir = Some(find_game()?);
    }

    let mut app = App::new(options).map_err(|e| e.to_string())?;
    app.check_for_updates();
    let event_loop = EventLoop::new().map_err(|e| format!("cannot start the event loop: {e}"))?;
    // Keep running even without input events: we draw continuously.
    event_loop.set_control_flow(ControlFlow::Poll);
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;

    if let Some(report) = &app.report {
        println!("{report}");
    }
    app.error.take().map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Options {
        match parse_args(args.iter().map(|s| s.to_string()), &Settings::default()) {
            Ok(Command::Run(options)) => *options,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn without_a_game_chosen_the_launcher_comes_first() {
        assert!(run(&[]).launcher);
        assert!(!run(&["--diablo"]).launcher);
        assert!(!run(&["--hellfire"]).launcher);
    }

    #[test]
    fn defaults_are_windowed_with_vsync() {
        let o = run(&[]);
        assert_eq!(o.settings.window_mode, WindowMode::Windowed);
        assert!(o.settings.vsync);
        assert_eq!(o.walkers, 0);
        assert_eq!(o.benchmark, None);
    }

    #[test]
    fn options_about_the_game_skip_the_menus() {
        assert!(run(&[]).menu);
        assert!(run(&["--fullscreen", "--mute", "--no-movies"]).menu);
        assert!(!run(&["--class", "rogue"]).menu);
        let hard = run(&["--difficulty", "nightmare"]);
        assert_eq!((hard.menu, hard.difficulty), (false, Difficulty::Nightmare));
        assert!(!run(&["--hero-level", "30"]).menu);
        let alone = run(&["--only-bosses"]);
        assert!(alone.only_bosses && !alone.menu && !alone.peaceful);
        assert!(run(&["--immortal"]).menu, "for saved heroes too");
        let rich = run(&["--gold", "50000"]);
        assert!(rich.menu && rich.gold == 50_000, "for saved heroes too");
        assert!(!run(&["--benchmark"]).menu);
        let o = run(&["--hellfire"]);
        assert!(o.menu && o.hellfire);
        assert!(run(&["--class", "monk"]).hellfire && !run(&[]).hellfire);
    }

    #[test]
    fn options_are_applied() {
        let o = run(&[
            "--exclusive",
            "--size",
            "2560x1440",
            "--classic",
            "--smooth",
            "--fps-cap",
            "144",
            "--walkers",
            "50",
        ]);
        assert_eq!(o.settings.window_mode, WindowMode::Exclusive);
        assert_eq!(o.settings.fullscreen_kind, WindowMode::Exclusive);
        assert_eq!(o.settings.fullscreen_size, (2560, 1440));
        assert_eq!(o.settings.display_mode, DisplayMode::Classic);
        assert_eq!(o.settings.classic_scaling, ClassicScaling::Smooth);
        assert_eq!(o.settings.fps_cap, Some(144));
        assert_eq!(o.walkers, 50);
        let o = run(&["--level", "7", "--seed", "0xd1ab"]);
        assert_eq!(o.area, Area::Dungeon(7));
        assert_eq!(o.seed, 0xD1AB);
        assert_eq!(run(&[]).area, Area::Town);
        let o = run(&["--level", "Leoric"]);
        assert_eq!(o.area, Area::Quest(QuestLevel::SkeletonKing));
        assert_eq!(
            run(&["--level", "lazarus"]).area,
            Area::Quest(QuestLevel::Lazarus)
        );
        assert_eq!(run(&["--hover", "12,34"]).hover, Some((12, 34)));
        assert_eq!(run(&[]).hover, None);
        assert!(run(&["--sound-log"]).sound_log);
        assert!(run(&["--keep-mouse"]).keep_mouse && !run(&[]).keep_mouse);
        assert!(run(&["--no-pointer"]).no_pointer && !run(&[]).no_pointer);
        assert!(!run(&[]).sound_log);
    }

    #[test]
    fn the_command_line_goes_over_the_settings_file() {
        let mut kept = Settings::default();
        kept.display.window_mode = WindowMode::Borderless;
        kept.display.vsync = false;
        let with = |args: &[&str]| match parse_args(args.iter().map(|s| s.to_string()), &kept) {
            Ok(Command::Run(options)) => *options,
            other => panic!("{other:?}"),
        };
        assert_eq!(with(&[]).settings, kept.display);
        let o = with(&["--windowed", "--vsync", "--saves", "here"]);
        assert_eq!(o.settings.window_mode, WindowMode::Windowed);
        assert!(o.settings.vsync);
        assert_eq!(o.kept, kept);
        assert_eq!(o.saves, Some(SaveFolder::new(PathBuf::from("here"))));
        assert_eq!(with(&["--benchmark", "--saves", "here"]).saves, None);
    }

    #[test]
    fn benchmark_defaults() {
        let o = run(&["--benchmark"]);
        assert_eq!(o.benchmark, Some(Duration::from_secs(10)));
        assert_eq!(o.settings.window_mode, WindowMode::Borderless);
        assert!(!o.settings.vsync);
        assert_eq!(o.walkers, 2000);
        let o = run(&["--benchmark", "5", "--windowed"]);
        assert_eq!(o.benchmark, Some(Duration::from_secs(5)));
        assert_eq!(o.settings.window_mode, WindowMode::Windowed);
        // A battle has its own monsters, and a level unless one is given.
        let o = run(&["--benchmark", "--battle"]);
        assert!(o.battle && !o.menu);
        assert_eq!((o.walkers, o.area), (0, BATTLEFIELD));
        let o = run(&["--battle", "--level", "5"]);
        assert_eq!((o.benchmark, o.area), (None, Area::Dungeon(5)));
    }

    #[test]
    fn bad_arguments_are_reported() {
        let bad = |args: &[&str]| {
            parse_args(args.iter().map(|s| s.to_string()), &Settings::default()).is_err()
        };
        assert!(bad(&["--size", "big"]));
        assert!(bad(&["--fps-cap", "0"]));
        assert!(bad(&["--walkers"]));
        assert!(bad(&["--at", "200,3"]));
        assert!(bad(&["--at", "5"]));
        assert!(bad(&["--level", "0"]));
        assert!(bad(&["--level", "25"]));
        assert!(bad(&["--level", "butcher"]));
        assert!(bad(&["--seed", "xyz"]));
        assert_eq!(parse_position(" 12, 34"), Ok((12, 34)));
        assert!(bad(&["--frobnicate"]));
        assert!(matches!(
            parse_args(["--help".to_string()], &Settings::default()),
            Ok(Command::Help)
        ));
    }
}
