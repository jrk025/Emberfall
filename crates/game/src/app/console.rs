//! The console: a box over the top half of the screen to type commands in, to
//! try things out quickly. The commands do nothing until `emb_commands 1`
//! turns them on. It also shows what happens in the game and what is logged.

use std::collections::BTreeMap;

use d1_core::character::{MAX_LEVEL, MAX_SPELL_LEVEL, POINT, Stat};
use d1_core::item::Item;
use d1_core::item_data::item_tables;
use d1_core::monster_data::monster_kinds;
use d1_core::quest::{QuestId, Status};
use d1_core::rng::Rng;
use d1_core::spell::Spell;
use d1_core::world::{Area, Arrival};
use winit::keyboard::KeyCode;

use super::{App, watch};
use crate::console_box::Kind;
use crate::journal;

/// Opens and closes the console: the key left of 1 (0 on a Hungarian
/// keyboard, ` on an English one).
pub(super) const KEY: KeyCode = KeyCode::Backquote;

/// Every command: how it is typed and what it does.
const COMMANDS: [(&str, &str); 35] = [
    ("emb_commands 1", "turns the commands on (0: off)"),
    ("help [word]", "all commands, or those with this word"),
    ("cls", "empties the console"),
    ("log 0", "hides what happens in the game here (1: shows it)"),
    ("", "HERO"),
    ("god", "nothing can hurt the hero (again: off)"),
    ("heal", "full life and mana"),
    ("level 20", "raises the hero to this level"),
    ("exp 5000", "more experience"),
    ("points 10", "more stat points to spend"),
    (
        "stat strength 100",
        "sets strength, magic, dexterity or vitality",
    ),
    (
        "spell fireball 5",
        "teaches a spell; spell all 5 teaches every one",
    ),
    ("gold 5000", "more gold in the pack"),
    (
        "item grandfather",
        "puts an item with this name on the ground",
    ),
    ("gear", "puts some of the best unique items on"),
    ("repair", "repairs, recharges and identifies everything"),
    ("", "WORLD"),
    (
        "goto 5",
        "to this level; also town, leoric, bone, water, lazarus",
    ),
    ("tp 40 52", "to this square of the level"),
    ("where", "the level, the square and the game's seed"),
    ("boss", "next to Diablo or the first boss of this level"),
    (
        "spawn skeleton 5",
        "monsters with this name around the hero",
    ),
    ("monsters", "counts the monsters on this level"),
    ("kill", "all monsters die, with what they give"),
    ("clear", "takes all monsters away"),
    ("freeze", "the monsters stand still (again: off)"),
    ("doors", "opens every door"),
    ("map", "shows the whole map of this level"),
    (
        "quest butcher done",
        "sets a quest to start or done; quests lists them",
    ),
    ("", "ENGINE"),
    (
        "speed 50",
        "how fast the game runs, in percent (100: normal)",
    ),
    ("overlay", "frame times and engine numbers (again: off)"),
    ("fps", "frames per second (again: off)"),
    ("sounds", "logs every sound (again: off)"),
    ("camera", "free camera, moved with the arrows (again: off)"),
];

/// What the commands have changed about how the game runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Dev {
    /// The commands do something.
    pub on: bool,
    /// The monsters stand still.
    pub frozen: bool,
    /// How fast the game runs; 1 is normal.
    pub rate: f32,
    /// What happens in the game isn't told in the console.
    pub quiet: bool,
}

impl Default for Dev {
    fn default() -> Dev {
        Dev {
            on: false,
            frozen: false,
            rate: 1.0,
            quiet: false,
        }
    }
}

/// What was typed.
#[derive(Debug, PartialEq)]
enum Command {
    Help(String),
    Enable(bool),
    Clean,
    Log(bool),
    God,
    Heal,
    Level(i32),
    Exp(i32),
    Points(i32),
    Stat(Stat, i32),
    Spell(String, i32),
    Gold(i32),
    Item(String),
    Gear,
    Repair,
    Goto(Area),
    Teleport(i32, i32),
    Where,
    Boss,
    Spawn(String, i32),
    Monsters,
    Kill,
    Clear,
    Freeze,
    Doors,
    Map,
    Quests,
    Quest(String, bool),
    Speed(i32),
    Overlay,
    Fps,
    Sounds,
    Camera,
}

impl Command {
    /// It only looks or concerns this player's screen, so it also works with
    /// others and for a dead hero.
    fn is_harmless(&self) -> bool {
        use Command::*;
        matches!(self, Where | Monsters | Quests | Overlay | Fps | Sounds)
    }
}

/// `text` as a number from 1 to `most`, for the command `name`.
fn number(name: &str, text: &str, most: i32) -> Result<i32, String> {
    let n = text.parse().ok().filter(|n| (1..=most).contains(n));
    n.ok_or_else(|| format!("{name} needs a number from 1 to {most}"))
}

/// A name and the number after it (1 if there is none), up to `most`.
fn named(command: &str, text: &str, most: i32) -> Result<(String, i32), String> {
    if text.is_empty() {
        return Err(format!("{command} needs a name"));
    }
    match text.rsplit_once(' ') {
        Some((name, n)) if n.parse::<i32>().is_ok() => {
            Ok((name.trim().into(), number(command, n, most)?))
        }
        _ => Ok((text.into(), 1)),
    }
}

/// Reads a line. The error is what to tell the player.
fn parse(line: &str) -> Result<Command, String> {
    let line = line.trim().to_lowercase();
    let (name, value) = line.split_once(' ').unwrap_or((&line, ""));
    let value = value.trim();
    let switch = || match value {
        "1" => Ok(true),
        "0" => Ok(false),
        _ => Err(format!("{name} needs 1 or 0")),
    };
    Ok(match name {
        "help" => Command::Help(value.into()),
        "emb_commands" => Command::Enable(switch()?),
        "cls" => Command::Clean,
        "log" => Command::Log(switch()?),
        "god" => Command::God,
        "heal" => Command::Heal,
        "level" => Command::Level(number(name, value, MAX_LEVEL)?),
        "exp" => Command::Exp(number(name, value, 2_000_000_000)?),
        "points" => Command::Points(number(name, value, 1000)?),
        "stat" => {
            let (stat, to) = named(name, value, 1000)?;
            let is = |s: &Stat| format!("{s:?}").to_lowercase().starts_with(&stat);
            let stat = Stat::ALL.into_iter().find(is);
            let stat = stat.ok_or("stat needs strength, magic, dexterity or vitality")?;
            Command::Stat(stat, to)
        }
        "spell" => {
            let (spell, level) = named(name, value, MAX_SPELL_LEVEL)?;
            Command::Spell(spell, level)
        }
        "gold" => Command::Gold(number(name, value, 1_000_000)?),
        "item" if value.is_empty() => return Err("item needs a name".into()),
        "item" => Command::Item(value.into()),
        "gear" => Command::Gear,
        "repair" => Command::Repair,
        "goto" if value == "town" => Command::Goto(Area::Town),
        "goto" => Command::Goto(
            crate::parse_level(value)
                .map_err(|_| "goto needs town, a level, leoric, bone, water or lazarus")?,
        ),
        "tp" => {
            let numbers = value.split([' ', ',']).filter(|n| !n.is_empty());
            let numbers: Vec<i32> = numbers.filter_map(|n| n.parse().ok()).collect();
            match numbers[..] {
                [x, y] if [x, y].iter().all(|n| (0..=111).contains(n)) => Command::Teleport(x, y),
                _ => return Err("tp needs a square, like tp 40 52".into()),
            }
        }
        "where" => Command::Where,
        "boss" => Command::Boss,
        "spawn" => {
            let (monster, count) = named(name, value, 50)?;
            Command::Spawn(monster, count)
        }
        "monsters" => Command::Monsters,
        "kill" => Command::Kill,
        "clear" => Command::Clear,
        "freeze" => Command::Freeze,
        "doors" => Command::Doors,
        "map" => Command::Map,
        "quests" => Command::Quests,
        "quest" => match value.rsplit_once(' ') {
            Some((quest, "start")) => Command::Quest(quest.trim().into(), false),
            Some((quest, "done")) => Command::Quest(quest.trim().into(), true),
            _ => return Err("quest needs a name and start or done".into()),
        },
        "speed" => Command::Speed(number(name, value, 1000)?),
        "overlay" => Command::Overlay,
        "fps" => Command::Fps,
        "sounds" => Command::Sounds,
        "camera" => Command::Camera,
        _ => return Err(format!("There is no command {name}. Type help")),
    })
}

/// How well `name` answers to `wanted`: the smaller the better, `None` not at
/// all.
fn likeness(name: &str, wanted: &str) -> Option<usize> {
    let name = name.to_lowercase().replace('_', " ");
    match name.find(wanted) {
        Some(_) if name == wanted => Some(0),
        // Names that begin with it come first, then the shorter ones.
        Some(at) => Some(1 + name.len() + if at == 0 { 0 } else { 100 }),
        None => None,
    }
}

/// "on" or "off".
fn on_off(what: &str, on: bool) -> String {
    format!("{what} is {}", if on { "on" } else { "off" })
}

impl App {
    /// A key went down while the console is open.
    pub(super) fn console_key(&mut self, key: KeyCode, text: Option<&str>) {
        // In a line that was begun, the key is a 0 on some keyboards.
        if key == KEY && self.console.is_empty() {
            self.console.close();
        } else if let Some(line) = self.console.key(key, text) {
            self.command(&line);
        }
    }

    /// Tells in the console what was logged since the last picture.
    pub(super) fn console_log(&mut self) {
        for (level, text) in journal::fresh() {
            self.console.add(Kind::Log(level), &text);
        }
    }

    /// Tells in the console what has happened in this tick.
    pub(super) fn console_news(&mut self) {
        // (Looked at even if it isn't told, so it isn't all told later.)
        let news = self.watch.look(&self.world);
        if !self.dev.quiet {
            for line in news {
                self.console.add(Kind::Event, &line);
            }
        }
    }

    /// Tells in the console of `event`.
    pub(super) fn console_event(&mut self, event: &d1_core::world::WorldEvent) {
        if let Some(line) = watch::told(event).filter(|_| !self.dev.quiet) {
            self.console.add(Kind::Event, &line);
        }
    }

    /// Does what `line` says and answers in the console.
    fn command(&mut self, line: &str) {
        self.console.add(Kind::Typed, line.trim());
        match parse(line).and_then(|command| self.obey(command)) {
            Ok(answer) => self.console.add(Kind::Answer, &answer),
            Err(error) => self.console.add(Kind::Refusal, &error),
        }
    }

    fn obey(&mut self, command: Command) -> Result<String, String> {
        match command {
            Command::Help(word) => return help(&word),
            Command::Enable(on) => {
                self.dev = Dev {
                    on,
                    quiet: self.dev.quiet,
                    ..Dev::default()
                };
                if !on {
                    self.options.immortal = false;
                }
                return Ok(on_off("Commands", on).replace(" is ", " are "));
            }
            Command::Clean => {
                self.console.clear();
                return Ok(String::new());
            }
            Command::Log(on) => {
                self.dev.quiet = !on;
                return Ok(on_off("The game's log", on));
            }
            _ if !self.dev.on => return Err("First type emb_commands 1".into()),
            _ if command.is_harmless() => {}
            _ if self.party.is_some() => return Err("Not while others play along".into()),
            _ if self.world.player.is_down() => return Err("The hero is dead".into()),
            _ => {}
        }
        let hellfire = self.hellfire();
        let hero = &mut self.world.player.stats;
        Ok(match command {
            Command::Help(_) | Command::Enable(_) | Command::Clean | Command::Log(_) => {
                String::new()
            }
            Command::God => {
                self.options.immortal = !self.options.immortal;
                on_off("God mode", self.options.immortal)
            }
            Command::Heal => {
                hero.heal_fully();
                format!("Life {}, mana {}", hero.life / POINT, hero.mana / POINT)
            }
            Command::Level(level) if level <= hero.level => {
                return Err(format!("The hero is level {} already", hero.level));
            }
            Command::Level(level) => {
                hero.rise_to(level);
                format!("The hero is level {} now", hero.level)
            }
            Command::Exp(amount) => {
                let gained = hero.add_exp(amount as u32);
                format!("{} experience, {gained} levels gained", hero.exp)
            }
            Command::Points(amount) => {
                hero.stat_points += amount;
                format!("{} points to spend", hero.points_to_spend())
            }
            Command::Stat(stat, to) => {
                hero.change_base_stat(stat, to - hero.base_stat(stat));
                format!("{stat:?} is {} now", hero.base_stat(stat))
            }
            Command::Spell(name, level) => {
                // Those with a book: the others can't be learned.
                let all = Spell::in_game(hellfire).iter().copied();
                let all = all.filter(|s| s.data().book_level_in(hellfire).is_some());
                let spells: Vec<Spell> = if name == "all" {
                    all.collect()
                } else {
                    let best = all.filter_map(|s| Some((likeness(s.name(), &name)?, s)));
                    let best = best.min_by_key(|&(how, _)| how);
                    let (_, spell) = best.ok_or(format!("There is no spell {name} to learn"))?;
                    vec![spell]
                };
                for spell in &spells {
                    hero.spell_levels[spell.index()] = level;
                }
                match spells[..] {
                    [spell] => format!("{} is level {level} now", spell.name()),
                    _ => format!("{} spells are level {level} now", spells.len()),
                }
            }
            Command::Gold(amount) => {
                let left = hero.inventory.add_gold(amount);
                format!("{} gold added", amount - left)
            }
            Command::Item(name) => {
                let item = find_item(&name, hellfire, &mut Rng::new(self.world.ticks()))?;
                let what = item.shown_name().to_string();
                let here = self.world.player.square();
                let at = self.world.drop_item(item, here);
                let at = at.map_err(|_| "There is no room on the ground")?;
                format!("{what} lies at {},{}", at.0, at.1)
            }
            Command::Gear => {
                super::wear_best(hero, &mut Rng::new(1));
                "The hero wears the best there is".into()
            }
            Command::Repair => {
                for item in hero.inventory.all_items_mut() {
                    item.durability = item.max_durability;
                    item.charges = item.max_charges;
                    item.identified = true;
                }
                hero.update_gear();
                "Everything is whole, charged and identified".into()
            }
            Command::Goto(area) if area == self.world.area => {
                return Err("The hero is there already".into());
            }
            Command::Goto(Area::Dungeon(17..)) if !hellfire => {
                return Err("Only Hellfire has this level".into());
            }
            Command::Goto(area) => {
                self.pending_area = Some((area, Arrival::Start));
                format!("To {}", area.name())
            }
            Command::Teleport(x, y) => {
                let (hero, facing) = (hero.clone(), self.world.player.facing());
                self.world.put_hero(hero, (x, y), facing);
                let (x, y) = self.world.player.square();
                format!("The hero is at {x},{y}")
            }
            Command::Where => super::location(&self.world, self.seed),
            Command::Boss => {
                self.world.start_beside_boss();
                "Next to the boss, if there is one".into()
            }
            Command::Spawn(name, count) => self.spawn(&name, count)?,
            Command::Monsters => {
                let mut kinds = BTreeMap::new();
                for m in self.world.monsters.values().filter(|m| m.is_alive()) {
                    *kinds.entry(m.name()).or_insert(0) += 1;
                }
                let all: i32 = kinds.values().sum();
                let kinds = kinds.iter().map(|(name, n)| format!("\n{n:4} {name}"));
                format!("{all} monsters{}", kinds.collect::<String>())
            }
            Command::Kill => format!("{} monsters died", self.world.kill_monsters()),
            Command::Clear => {
                self.world.clear_monsters();
                "All monsters are gone".into()
            }
            Command::Freeze => {
                self.dev.frozen = !self.dev.frozen;
                on_off("Freezing the monsters", self.dev.frozen)
            }
            Command::Doors => {
                self.world.open_all_doors();
                "All doors are open".into()
            }
            Command::Map => {
                self.world.explore_map();
                "The whole map is known".into()
            }
            Command::Quests => {
                let quests = QuestId::ALL.into_iter();
                let quests = quests.filter(|&id| self.world.quests.in_game(id));
                let line = |id: QuestId| {
                    let status = format!("{:?}", self.world.quests.status(id));
                    format!(
                        "{status:<11} {} (level {})",
                        id.data().name,
                        id.data().level
                    )
                };
                quests.map(line).collect::<Vec<_>>().join("\n")
            }
            Command::Quest(name, done) => {
                let quests = &mut self.world.quests;
                let all = QuestId::ALL.into_iter().filter(|&id| quests.in_game(id));
                let best = all.filter_map(|id| Some((likeness(&id.data().name, &name)?, id)));
                let best = best.min_by_key(|&(how, _)| how);
                let (_, id) = best.ok_or(format!("This game has no quest {name}"))?;
                if done {
                    quests.finish(id);
                } else {
                    // One that is done can be begun again.
                    quests.get_mut(id).status = Status::NotStarted;
                    quests.start(id);
                }
                self.news_stale = true;
                format!("{}: {:?}", id.data().name, self.world.quests.status(id))
            }
            Command::Speed(percent) => {
                self.dev.rate = percent as f32 / 100.0;
                format!("The game runs at {percent}%")
            }
            Command::Overlay => {
                self.settings.show_overlay = !self.settings.show_overlay;
                on_off("The overlay", self.settings.show_overlay)
            }
            Command::Fps => {
                self.settings.show_fps = !self.settings.show_fps;
                on_off("The frame counter", self.settings.show_fps)
            }
            Command::Sounds => {
                self.sound_log = !self.sound_log;
                on_off("Logging sounds", self.sound_log)
            }
            Command::Camera => {
                self.toggle_free_camera();
                on_off("The free camera", self.free_camera)
            }
        })
    }

    /// Puts `count` monsters called `name` around the hero.
    fn spawn(&mut self, name: &str, count: i32) -> Result<String, String> {
        if self.world.area == Area::Town {
            return Err("No monsters in town".into());
        }
        let mut found: Vec<(usize, usize)> = (monster_kinds().iter().enumerate())
            // (The golem has no picture to stand still.)
            .filter(|(_, k)| k.stand.is_some())
            .filter_map(|(i, k)| {
                let how = [&k.name, &k.id].map(|n| likeness(n, name));
                Some((how.into_iter().flatten().min()?, i))
            })
            .collect();
        found.sort_unstable();
        // Some are only in Hellfire's files, and some in none.
        let kind = (found.into_iter().map(|(_, i)| i))
            .find(|&i| self.assets.read(&monster_kinds()[i].sprite_file(0)).is_ok())
            .ok_or(format!("There is no monster {name}"))?;
        let known = self.world.level_kinds().contains(&kind);
        let came = self.world.call_monsters(kind, count as usize);
        if !known {
            self.load_monsters();
        }
        Ok(format!("{came} × {}", monster_kinds()[kind].name).replace('×', "x"))
    }
}

/// The commands with `word` in them, or all.
fn help(word: &str) -> Result<String, String> {
    let lines: Vec<String> = (COMMANDS.iter())
        .filter(|(usage, about)| {
            word.is_empty() || (!usage.is_empty() && (usage.contains(word) || about.contains(word)))
        })
        .map(|(usage, about)| match usage.is_empty() {
            true => format!("-- {about}"),
            false => format!("  {usage:<20} {about}"),
        })
        .collect();
    if lines.is_empty() {
        return Err(format!("There is no command with {word}"));
    }
    Ok(lines.join("\n"))
}

/// The item whose name is most like `name`, identified: a unique one or a
/// plain one.
fn find_item(name: &str, hellfire: bool, rng: &mut Rng) -> Result<Item, String> {
    let tables = item_tables();
    let uniques = (tables.uniques.iter().enumerate())
        .filter(|(_, u)| hellfire || !u.hellfire)
        .filter_map(|(i, u)| Some((likeness(&u.name, name)?, true, i)));
    let bases = (tables.bases.iter().enumerate())
        .filter(|(_, b)| hellfire || !b.hellfire)
        .filter_map(|(i, b)| Some((likeness(&b.name, name)?, false, i)));
    let best = bases.chain(uniques).min();
    let (_, unique, i) = best.ok_or(format!("There is no item {name}"))?;
    let mut item = if unique {
        Item::unique_item(i, rng)
    } else {
        Item::known(i, rng)
    };
    item.identified = true;
    Ok(item)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_read_and_mistakes_explained() {
        assert_eq!(parse(" EMB_COMMANDS 1 "), Ok(Command::Enable(true)));
        assert_eq!(parse("gold 5000"), Ok(Command::Gold(5000)));
        assert_eq!(parse("goto 5"), Ok(Command::Goto(Area::Dungeon(5))));
        assert_eq!(parse("goto town"), Ok(Command::Goto(Area::Town)));
        assert_eq!(parse("tp 40, 52"), Ok(Command::Teleport(40, 52)));
        assert_eq!(parse("stat str 90"), Ok(Command::Stat(Stat::Strength, 90)));
        let spawn = Command::Spawn("fallen one".into(), 3);
        assert_eq!(parse("spawn Fallen One 3"), Ok(spawn));
        for wrong in [
            "gold",
            "gold -5",
            "level 51",
            "goto 99",
            "emb_commands",
            "fly",
            "tp 5",
            "tp 5 900",
            "spawn",
            "item",
            "stat luck 5",
            "quest butcher",
            "speed 0",
        ] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn help_only_lists_what_there_is() {
        for (usage, _) in COMMANDS.iter().filter(|(usage, _)| !usage.is_empty()) {
            let usage = usage.split(" [").next().unwrap();
            assert!(parse(usage).is_ok(), "{usage}");
        }
        assert!(help("monsters").unwrap().contains("freeze"));
        assert!(help("nonsense").is_err());
    }

    #[test]
    fn its_key_closes_it_and_types_a_0() {
        let Some(mut app) = super::super::party::tests::app() else {
            return;
        };
        app.console.open();
        app.console_key(KeyCode::KeyG, Some("goto 1"));
        app.console_key(KEY, Some("0"));
        assert!(app.console.is_open());
        app.console_key(KeyCode::Enter, None);
        assert!(app.console.lines().any(|l| l == "> goto 10"));
        app.console_key(KEY, Some("0"));
        assert!(!app.console.is_open());
    }

    #[test]
    fn commands_wait_for_emb_commands() {
        let Some(mut app) = super::super::party::tests::app() else {
            return;
        };
        let gold = |app: &App| app.world.player.stats.inventory.gold();
        let before = gold(&app);
        app.command("gold 500");
        assert_eq!(gold(&app), before);
        app.command("emb_commands 1");
        app.command("gold 500");
        assert_eq!(gold(&app), before + 500);
        app.command("god");
        assert!(app.options.immortal);
        app.command("goto 3");
        assert_eq!(app.pending_area, Some((Area::Dungeon(3), Arrival::Start)));
        app.command("speed 50");
        assert_eq!(app.dev.rate, 0.5);
        app.command("emb_commands 0");
        assert!(!app.options.immortal && app.dev == Dev::default());
    }

    #[test]
    fn heroes_things_and_quests_change() {
        let Some(mut app) = super::super::party::tests::app() else {
            return;
        };
        app.command("emb_commands 1");
        for line in ["stat strength 60", "spell all 4", "item grandfather"] {
            app.command(line);
        }
        let hero = &app.world.player.stats;
        assert_eq!(hero.base_stat(Stat::Strength), 60);
        assert_eq!(hero.spell_levels[Spell::Firebolt.index()], 4);
        let lying = |app: &App, name: &str| {
            let mut items = app.world.items.iter();
            items.any(|f| f.item.shown_name() == name)
        };
        assert!(lying(&app, "The Grandfather"));
        app.command("item short sword");
        assert!(lying(&app, "Short Sword"));
        app.command("quest diablo done");
        assert_eq!(app.world.quests.status(QuestId::Diablo), Status::Done);
        app.command("spawn skeleton 3");
        assert!(app.world.monsters.is_empty(), "not in town");
    }
}
