//! A host and guests in one program, over a real connection on this
//! computer (skipped without the game data).

use std::collections::HashMap;
use std::io::Write;
use std::net::TcpStream;
use std::path::Path;
use std::time::{Duration, Instant};

use d1_assets::Assets;
use d1_core::character::{Character, Class, POINT};
use d1_core::difficulty::Difficulty;
use d1_core::dungeon::Stairs;
use d1_core::item::Item;
use d1_core::level::GridPos;
use d1_core::object::{QuestThing, What};
use d1_core::path::{Terrain, find_path};
use d1_core::quest::{QuestId, Quests, Status};
use d1_core::quest_level::QuestLevel;
use d1_core::spell::{CastError, Source, Spell};
use d1_core::talk::Talk;
use d1_core::world::{Area, Arrival, HeroId, Order, Realm, World, WorldEvent, town_portal};
use d1_net::{Belongings, Guest, Happening, Host, Joining, News};

const SEED: u64 = 42;

/// A guest with their own game.
struct Friend {
    guest: Guest,
    world: World,
    held: Option<Item>,
    events: Vec<WorldEvent>,
    talks: Vec<(usize, Talk)>,
    news: Vec<News>,
}

impl Friend {
    fn tick(&mut self, assets: &mut Assets) {
        let events = self.guest.tick(&mut self.world, &mut self.held);
        for event in events.expect("the host is there") {
            match event {
                Happening::Event(event) => self.events.push(event),
                Happening::Talk(index, talk) => self.talks.push((index, talk)),
                Happening::News(news) => self.news.push(news),
            }
        }
        if let Some(place) = self.guest.take_place() {
            let hero = self.world.player.stats.clone();
            self.world = self.guest.enter(place, hero, assets).unwrap();
        }
    }

    fn order(&mut self, order: Order) {
        self.guest.order(&self.world, &self.held, order);
    }
}

struct Game {
    assets: Assets,
    host: Host,
    world: World,
    elsewhere: HashMap<Area, World>,
    seed: u64,
    friends: Vec<Friend>,
    news: Vec<News>,
    /// What happened to the host's hero.
    events: Vec<WorldEvent>,
}

fn game() -> Option<Game> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let Ok(mut assets) = Assets::open(&dir) else {
        eprintln!("skipping: assets/DIABDAT.MPQ not found");
        return None;
    };
    let mut world = World::load(&mut assets, Area::Town, Arrival::Start, SEED).unwrap();
    world.player.stats = named(Class::Warrior, "Aidan");
    world.play_with_several();
    Some(Game {
        assets,
        host: Host::open(0).unwrap(),
        world,
        elsewhere: HashMap::new(),
        seed: SEED,
        friends: Vec::new(),
        news: Vec::new(),
        events: Vec::new(),
    })
}

fn named(class: Class, name: &str) -> Character {
    let mut hero = Character::starting(class);
    hero.name = name.to_string();
    hero
}

/// Somebody whom the first levels don't frighten.
fn strong(name: &str) -> Character {
    let mut hero = named(Class::Warrior, name);
    for _ in 0..12 {
        hero.gain_exp(50, 1_000_000);
    }
    hero.life = hero.max_life;
    hero
}

impl Game {
    fn knock(&self, hero: Character) -> Joining {
        let address = format!("127.0.0.1:{}", self.host.port());
        Joining::start(&address, Belongings { hero, held: None })
    }

    /// The host's tick, then everybody else's.
    fn tick(&mut self) {
        let mut realm = Realm {
            here: &mut self.world,
            elsewhere: &mut self.elsewhere,
            seed: self.seed,
        };
        let done = self.host.tick(&mut realm, &mut self.assets);
        self.news.extend(done.news);
        self.events.extend(done.events);
        std::thread::sleep(Duration::from_millis(1));
        self.guests_tick();
    }

    fn guests_tick(&mut self) {
        for f in &mut self.friends {
            f.tick(&mut self.assets);
        }
    }

    fn realm(&mut self) -> (Realm<'_>, &mut Assets) {
        let realm = Realm {
            here: &mut self.world,
            elsewhere: &mut self.elsewhere,
            seed: self.seed,
        };
        (realm, &mut self.assets)
    }

    fn around_mut(&mut self, id: HeroId, what: impl FnOnce(&mut World)) {
        let (mut realm, _) = self.realm();
        realm.as_hero(id, what);
    }

    /// The world hero `id` is in, as the host has it.
    fn around(&self, id: HeroId) -> &World {
        let others = self.elsewhere.values().filter(|w| !w.is_deserted());
        std::iter::once(&self.world)
            .chain(others)
            .find(|w| w.hero(id).is_some())
            .expect("they are somewhere")
    }

    /// Nothing more happens at the host's, and everything has reached the
    /// guests: they must see the same as the host.
    fn compare(&mut self) {
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(1));
            self.guests_tick();
        }
        for f in &self.friends {
            let (here, there) = (&f.world, self.around(f.world.hero_id()));
            assert_eq!(here.area, there.area);
            assert_eq!(Game::places(here), Game::places(there));
            let monsters = |w: &World| -> Vec<_> {
                let all = w.monsters.iter();
                all.map(|(id, m)| {
                    let at = m.interpolated_position(1.0);
                    let shown = (m.pose(), at, m.hidden);
                    (id, m.kind, m.square, m.facing, m.life, shown)
                })
                .collect()
            };
            assert_eq!(monsters(here), monsters(there));
            let missiles = |w: &World| -> Vec<_> {
                let seen = w.missiles.iter().filter(|m| !m.kind.invisible());
                seen.map(|m| (m.kind, m.age, m.interpolated_position(1.0)))
                    .collect()
            };
            assert_eq!(missiles(here), missiles(there));
            assert_eq!(here.corpses, there.corpses);
            assert_eq!(here.items, there.items);
            assert_eq!(here.objects, there.objects);
            let doors = here.map.level.changes_since(&there.map.level);
            assert_eq!(doors, [], "the same doors are open");
            assert_eq!(here.quests, self.world.quests);
            let hero = there.hero(here.hero_id()).unwrap();
            assert_eq!(here.player.stats, hero.stats);
        }
    }

    /// Hero `id` goes to `area`, by the stairs there.
    fn send(&mut self, id: HeroId, area: Area) {
        let stairs = match self.around(id).area {
            Area::Town => Stairs::Down,
            _ => Stairs::Up,
        };
        let began = Instant::now();
        let is_travel = |e: &WorldEvent| matches!(e, WorldEvent::Travel(..));
        self.events.clear();
        loop {
            let there = self.friends.iter().find(|f| f.world.hero_id() == id);
            match there {
                Some(f) if f.world.area == area => return,
                None if self.events.iter().any(is_travel) => break,
                _ => {}
            }
            assert!(began.elapsed() < Duration::from_secs(20), "never there");
            // Somebody has shown them the way: they walk the last step (as
            // often as something gets in the way).
            if self.around(id).area != area {
                let (mut realm, _) = self.realm();
                realm.as_hero(id, |world| {
                    let way = world.stairs.iter().find(|s| s.1 == stairs).unwrap().0;
                    if world.has_orders() {
                        return;
                    }
                    let map = &world.map;
                    let near = (-1..=1).flat_map(|y| (-1..=1).map(move |x| (way.0 + x, way.1 + y)));
                    let mut near = near.filter(|&p| p != way && map.walkable(p));
                    if let Some(near) = near.next() {
                        world.player.jump_to(near);
                        world.obey(Order::WalkTo(way));
                    }
                });
            }
            self.tick();
        }
        let (mut realm, assets) = self.realm();
        let arrival = Arrival::Stairs(stairs);
        realm.travel(assets, 0, area, arrival).unwrap();
        self.events.clear();
        assert_eq!(self.world.area, area);
    }

    /// Ticks until `done`.
    fn until(&mut self, what: &str, done: impl Fn(&Game) -> bool) {
        let began = Instant::now();
        while !done(self) {
            assert!(began.elapsed() < Duration::from_secs(20), "never: {what}");
            self.tick();
        }
    }

    fn answer(&mut self, mut joining: Joining) -> Result<(), &'static str> {
        let began = Instant::now();
        loop {
            assert!(began.elapsed() < Duration::from_secs(20), "no answer");
            if let Some(answer) = joining.answer() {
                let (guest, start) = answer?;
                assert_eq!(start.seed(), SEED);
                self.friends.push(Friend {
                    guest,
                    world: start.world(&mut self.assets).unwrap(),
                    held: None,
                    events: Vec::new(),
                    talks: Vec::new(),
                    news: Vec::new(),
                });
                return Ok(());
            }
            self.tick();
        }
    }

    fn join(&mut self, class: Class, name: &str) -> Result<(), &'static str> {
        let joining = self.knock(named(class, name));
        self.answer(joining)
    }

    /// Where everybody is, as `world` has it.
    fn places(world: &World) -> Vec<(u8, GridPos, String)> {
        let all = world.heroes();
        let mut all: Vec<_> = all
            .map(|(id, p)| (id, p.square(), p.stats.name.clone()))
            .collect();
        all.sort();
        all
    }

    /// The guest in `there` is the same `here`, but for the time: a guest is
    /// a few ticks behind.
    fn same(there: &World, here: &World) -> bool {
        let mut hero = there.player.stats.clone();
        let known = &here.hero(there.hero_id()).unwrap().stats;
        hero.record.played_ticks = known.record.played_ticks;
        hero.rested_ticks = known.rested_ticks;
        hero == *known
    }

    /// Everybody sees the same.
    fn agrees(&self) -> bool {
        let here = Game::places(&self.world);
        self.friends.iter().all(|f| {
            Game::places(&f.world) == here
                && f.world.items.len() == self.world.items.len()
                && Game::same(&f.world, &self.world)
                && !f.world.has_orders()
        }) && !self.world.has_orders()
    }
}

#[test]
fn friends_walk_around_town_together() {
    let Some(mut game) = game() else { return };
    game.join(Class::Rogue, "Moreina").unwrap();
    game.join(Class::Sorcerer, "Jazreth").unwrap();
    let joined = ["Moreina", "Jazreth"].map(|n| News::Joined(n.to_string()));
    assert_eq!(game.news, joined);
    game.until("everybody sees all three", |g| {
        g.friends.iter().all(|f| f.world.heroes().count() == 3) && g.agrees()
    });

    // Everybody walks; the host sees the guests and they see each other.
    let (x, y) = game.world.player.square();
    let free = (-6..=6)
        .flat_map(|dx| [(x + dx, y - 6), (x + dx, y + 6)])
        .filter(|&p| game.world.map.walkable(p))
        .filter(|&p| !find_path(&game.world.map, (x, y), p).is_empty());
    let free: Vec<GridPos> = free.step_by(3).take(3).collect();
    game.world.obey(Order::WalkTo(free[0]));
    game.friends[0].order(Order::WalkTo(free[1]));
    game.friends[1].order(Order::WalkTo(free[2]));
    for _ in 0..5 {
        game.tick();
    }
    game.until("everybody has arrived", Game::agrees);
    let places: Vec<GridPos> = Game::places(&game.world).iter().map(|p| p.1).collect();
    assert_eq!(places, free);
    // Footsteps are heard by those nearby.
    assert!(!game.friends[0].world.take_sounds().is_empty());

    // One of them goes to Griswold: only they hear about it.
    let griswold = game.world.towners.iter();
    let griswold = griswold
        .clone()
        .position(|t| t.data.name.starts_with("Griswold"));
    let griswold = griswold.unwrap();
    game.friends[1].order(Order::TalkTo(griswold));
    game.until("they meet", |g| {
        let talks = &g.friends[1].talks;
        talks.iter().any(|&(who, _)| who == griswold)
    });
    assert!(game.friends[0].talks.is_empty());

    // One leaves: the others don't see them any more.
    game.friends.remove(0);
    game.until("two are left", |g| {
        g.world.heroes().count() == 2 && g.friends[0].world.heroes().count() == 2
    });
    assert_eq!(game.news.last(), Some(&News::Left("Moreina".into())));
    assert_eq!(game.host.guests(), 1);
    // And another one takes their place.
    game.join(Class::Warrior, "Gotrek").unwrap();
    game.until("everybody sees the new one", |g| {
        g.friends[0].world.heroes().count() == 3 && g.agrees()
    });
}

#[test]
fn things_go_from_hand_to_hand() {
    let Some(mut game) = game() else { return };
    game.join(Class::Warrior, "Giver").unwrap();
    game.join(Class::Rogue, "Taker").unwrap();
    game.until("everybody is there", Game::agrees);
    let before = game.friends[1].world.player.stats.inventory.grid().len();

    // The first one takes an item off and drops it.
    let giver = &mut game.friends[0];
    let hero = &mut giver.world.player.stats;
    giver.held = hero
        .inventory
        .take_from_body(d1_core::inventory::BodySlot::LeftHand);
    hero.update_gear();
    let item = giver.held.clone().expect("a Warrior begins with a weapon");
    giver.guest.drop_held(&giver.world, &giver.held);
    game.until("it lies there", |g| {
        g.friends.iter().all(|f| f.world.items.len() == 1) && g.friends[0].held.is_none()
    });
    assert_eq!(game.friends[1].world.items[0].item, item);
    let gear = |w: &World| w.hero(1).unwrap().stats.gear.weapon_look;
    assert_eq!(gear(&game.world), gear(&game.friends[1].world));

    // The other one picks it up.
    let square = game.world.items[0].square;
    game.friends[1].order(Order::PickUp(square));
    game.until("it's picked up", |g| {
        g.friends[1].events.contains(&WorldEvent::PickedUp) && g.world.items.is_empty()
    });
    game.until("everybody agrees", Game::agrees);
    let after = game.friends[1].world.player.stats.inventory.grid().len();
    assert_eq!(after, before + 1);
}

#[test]
fn only_four_can_play_and_strangers_do_no_harm() {
    let Some(mut game) = game() else { return };
    // Somebody who isn't one of us.
    let mut stranger = TcpStream::connect(("127.0.0.1", game.host.port())).unwrap();
    stranger.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
    for name in ["B", "C", "D"] {
        game.join(Class::Rogue, name).unwrap();
    }
    assert_eq!(game.join(Class::Rogue, "E"), Err("THE GAME IS FULL"));
    game.until("all four agree", Game::agrees);
    assert_eq!(game.world.heroes().count(), 4);
}

#[test]
fn heroes_of_hellfire_play_only_hellfire() {
    let Some(mut game) = game() else { return };
    let mut monk = named(Class::Warrior, "Monk");
    monk.hellfire = true;
    let joining = game.knock(monk);
    assert_eq!(game.answer(joining), Err("THE HOST PLAYS THE OTHER GAME"));
    game.join(Class::Rogue, "Moreina").unwrap();
}

#[test]
fn anybody_can_join_a_hard_game() {
    let Some(mut game) = game() else { return };
    game.world.quests.difficulty = Difficulty::Hell;
    game.join(Class::Rogue, "Moreina").unwrap();
    let quests = &game.friends[0].world.quests;
    assert_eq!(quests.difficulty, Difficulty::Hell);
}

#[test]
fn guests_notice_when_the_host_is_gone() {
    let Some(mut game) = game() else { return };
    game.join(Class::Rogue, "B").unwrap();
    let address = format!("127.0.0.1:{}", game.host.port());
    let Game {
        host, mut friends, ..
    } = game;
    drop(host);
    let friend = &mut friends[0];
    let began = Instant::now();
    while friend
        .guest
        .tick(&mut friend.world, &mut friend.held)
        .is_some()
    {
        assert!(began.elapsed() < Duration::from_secs(10), "never");
        std::thread::sleep(Duration::from_millis(5));
    }
    // Nor can anybody come in now.
    let hero = named(Class::Rogue, "C");
    let mut joining = Joining::start(&address, Belongings { hero, held: None });
    let answer = loop {
        if let Some(answer) = joining.answer() {
            break answer;
        }
        assert!(began.elapsed() < Duration::from_secs(20), "never");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(answer.err(), Some("NOBODY HOSTS A GAME THERE"));
}

/// The friend's hero goes for the monsters until `done`, and nobody can hurt
/// either hero.
fn fight(game: &mut Game, what: &str, done: impl Fn(&Game) -> bool) {
    let began = Instant::now();
    while !done(game) {
        assert!(began.elapsed() < Duration::from_secs(60), "never: {what}");
        let friend = &mut game.friends[0];
        if !friend.world.has_orders() && !friend.world.player.is_down() {
            let at = friend.world.player.square();
            let far = |p: GridPos| (p.0 - at.0).abs().max((p.1 - at.1).abs());
            let alive = friend.world.monsters.iter().filter(|(_, m)| m.is_alive());
            let next = alive.min_by_key(|(_, m)| far(m.square));
            if let Some((id, _)) = next {
                friend.order(Order::Attack(id));
            }
        }
        game.tick();
    }
}

#[test]
fn friends_fight_in_the_dungeon() {
    let Some(mut game) = game() else { return };
    let hero = strong("Gotrek");
    game.world.player.stats = strong("Aidan");
    let joining = game.knock(hero);
    game.answer(joining).unwrap();
    game.until("everybody is there", Game::agrees);

    // The guest goes down alone: the host stays in town and sees them go.
    let below = Area::Dungeon(1);
    game.send(1, below);
    game.tick();
    assert_eq!(game.world.heroes().count(), 1);
    assert_eq!(game.friends[0].world.heroes().count(), 1);
    assert_eq!(game.world.quests, game.friends[0].world.quests);
    assert!(game.world.quests.visited(0));
    game.compare();

    // A fight there, with the host in town. Everything stays the same for
    // both all the time.
    let all = game.around(1).monsters.len();
    for left in [all - 1, all - 3] {
        fight(&mut game, "some monsters are dead", |g| {
            g.around(1).monsters.len() <= left
        });
        game.compare();
    }
    let friend = &game.friends[0].world;
    assert!(!friend.corpses.is_empty());
    let alone = friend.player.stats.exp;
    assert_eq!(game.around(1).hero(1).unwrap().stats.exp, alone);

    // The host comes after them, and finds the dead.
    game.send(0, below);
    assert_eq!(game.world.hero_id(), 0);
    assert!(!game.world.corpses.is_empty());
    assert!(game.elsewhere[&Area::Town].is_deserted());
    game.until("they see each other", |g| {
        g.friends[0].world.heroes().count() == 2 && g.world.heroes().count() == 2
    });
    let left = game.world.monsters.len() - 2;
    fight(&mut game, "more are dead", |g| {
        g.world.monsters.len() <= left
    });
    game.compare();

    // The host goes up again; the level lives on for the guest.
    game.send(0, Area::Town);
    assert_eq!(game.around(1).hero_id(), 1);
    let left = game.around(1).monsters.len() - 1;
    fight(&mut game, "another one is dead", |g| {
        g.around(1).monsters.len() <= left
    });
    game.compare();
    // Where they have been stays on their map, whoever was there meanwhile.
    let been = game.friends[0].world.player.square();
    game.send(1, Area::Town);
    game.until("everybody is in town", Game::agrees);
    game.send(1, below);
    assert!(game.friends[0].world.vision.is_explored(been));
}

#[test]
fn a_guest_far_from_the_host_uses_their_things() {
    let Some(mut game) = game() else { return };
    let mut hero = strong("Gotrek");
    hero.life = hero.max_life / 2;
    let joining = game.knock(hero);
    game.answer(joining).unwrap();
    game.until("everybody is there", Game::agrees);
    game.send(1, Area::Dungeon(1));
    for _ in 0..5 {
        game.tick();
    }
    // They drink a potion and take their shield off.
    let friend = &mut game.friends[0];
    let hero = &mut friend.world.player.stats;
    let before = hero.life;
    assert!(hero.inventory.take_from_belt(0).is_some());
    hero.life += 10 * POINT;
    let shield = d1_core::inventory::BodySlot::RightHand;
    friend.held = hero.inventory.take_from_body(shield);
    hero.update_gear();
    assert!(friend.held.is_some());
    for _ in 0..20 {
        game.tick();
    }
    let there = &game.around(1).hero(1).unwrap().stats;
    for hero in [there, &game.friends[0].world.player.stats] {
        assert!(hero.inventory.belt(0).is_none(), "the potion is gone");
        assert!(hero.life >= before + 10 * POINT);
        assert!(hero.inventory.body(shield).is_none());
    }
    assert!(game.friends[0].held.is_some(), "still in the hand");
    // Their time goes on for both of them alike.
    assert!(there.record.played_ticks > 20);
    game.compare();
}

#[test]
fn the_dead_begin_again_in_town() {
    let Some(mut game) = game() else { return };
    game.join(Class::Rogue, "Moreina").unwrap();
    let below = Area::Dungeon(1);
    game.send(1, below);
    game.send(0, below);
    let weapons = |w: &World, id| w.hero(id).unwrap().stats.inventory.worn().count();
    assert_eq!(weapons(&game.world, 1), 1);

    // The guest drinks a potion, badly hurt, then dies all the same.
    let hurt = |game: &mut Game, life: i32| {
        game.world.as_hero(1, |w| w.player.stats.life = life);
    };
    hurt(&mut game, 5 * POINT);
    game.until("they know", |g| {
        g.friends[0].world.player.stats.life == 5 * POINT
    });
    let hero = &mut game.friends[0].world.player.stats;
    hero.inventory.take_from_belt(0).unwrap();
    hero.life += 10 * POINT;
    game.until("it has helped", |g| {
        let hero = &g.world.hero(1).unwrap().stats;
        hero.life == 15 * POINT && hero.inventory.belt(0).is_none()
    });
    let lying = game.world.items.len();
    game.world.as_hero(1, |w| {
        w.player.stats.life = 0;
        w.player.die();
    });
    let died = WorldEvent::PlayerDied;
    game.until("they are dead", |g| g.friends[0].events.contains(&died));
    game.compare();
    // Their bow and half of their gold lie there.
    assert_eq!(game.world.items.len(), lying + 2);
    assert_eq!(weapons(&game.world, 1), 0);
    assert_eq!(game.friends[0].world.player.stats.inventory.gold(), 50);

    game.friends[0].guest.revive();
    game.until("they are in town", |g| {
        g.friends[0].world.area == Area::Town && !g.friends[0].world.player.is_down()
    });
    game.until("they are barely alive", |g| {
        g.friends[0].world.player.stats.life == POINT
    });
    game.compare();
    // The host's hero can do the same.
    game.world.player.die();
    game.until("the host is dead", |g| g.events.contains(&died));
    let (mut realm, assets) = game.realm();
    assert!(realm.revive(assets, 0).unwrap());
    assert!(!realm.revive(assets, 0).unwrap(), "not twice");
    assert_eq!(game.world.area, Area::Town);
    game.until("both are in town", Game::agrees);
}

#[test]
fn quests_are_the_same_for_everybody() {
    let Some(mut game) = game() else { return };
    game.join(Class::Rogue, "Moreina").unwrap();
    game.join(Class::Sorcerer, "Jazreth").unwrap();
    // One talks to the dying man while another is down in the dungeon.
    game.send(2, Area::Dungeon(1));
    let dying = game.world.towners.iter();
    let dying = dying
        .clone()
        .position(|t| t.data.name.starts_with("Wounded"));
    let Some(dying) = dying else { return };
    let at = game.world.towners[dying].data.square;
    game.world
        .as_hero(1, |w| w.player.jump_to((at.0 + 1, at.1 + 1)));
    game.friends[0].order(Order::TalkTo(dying));
    game.until("he talks", |g| {
        g.friends[0].talks == [(dying, Talk::Says("butch9"))]
    });
    let active = |w: &World| w.quests.status(QuestId::Butcher) == Status::Active;
    game.until("everybody knows", |g| {
        active(&g.world) && g.friends.iter().all(|f| active(&f.world))
    });
    game.compare();
}

/// Hero `id` walks into the portal on `at`, from right next to it.
fn step_into(game: &mut Game, id: HeroId, at: GridPos) {
    let (mut realm, _) = game.realm();
    realm.as_hero(id, |world| {
        world.player.jump_to((at.0 + 1, at.1));
        world.obey(Order::WalkTo(at));
    });
}

#[test]
fn portals_are_open_to_friends() {
    let Some(mut game) = game() else { return };
    let mut hero = strong("Gotrek");
    hero.spell_levels[Spell::TownPortal.index()] = 3;
    hero.max_mana = 500 * POINT;
    hero.mana = hero.max_mana;
    let joining = game.knock(hero);
    game.answer(joining).unwrap();
    game.until("everybody is there", Game::agrees);
    let below = Area::Dungeon(1);
    game.send(1, below);
    game.around_mut(1, |world| world.clear_monsters());

    // The guest opens a portal: it is in town at once.
    let cast = |game: &mut Game| {
        let at = game.friends[0].world.player.square();
        game.friends[0].order(Order::Cast(Spell::TownPortal, Source::Known, at));
    };
    cast(&mut game);
    game.until("there is a portal", |g| g.world.portal_of(1).is_some());
    assert_eq!(game.world.portal_of(1), Some(town_portal(1)));
    assert_eq!(game.world.portal_at(town_portal(1)), Some(1));
    game.compare();
    let first = game.friends[0].world.portal_of(1).unwrap();
    // Another one takes its place.
    game.around_mut(1, |world| {
        let (x, y) = world.player.square();
        world.player.jump_to((x, y + 2));
    });
    cast(&mut game);
    game.until("there is another one", |g| {
        let now = g.friends[0].world.portal_of(1);
        now.is_some_and(|now| now != first)
    });
    assert_eq!(game.friends[0].world.portals().count(), 1);
    assert_eq!(game.world.portals().count(), 1);

    // The host goes through, and comes out next to it. It stays open.
    step_into(&mut game, 0, town_portal(1));
    let way = WorldEvent::Travel(below, Arrival::Portal(1));
    game.until("the host is in it", |g| g.events.contains(&way));
    let (mut realm, assets) = game.realm();
    realm.travel(assets, 0, below, Arrival::Portal(1)).unwrap();
    let portal = game.world.portal_of(1).unwrap();
    let at = game.world.player.square();
    assert!((at.0 - portal.0).abs() <= 2 && (at.1 - portal.1).abs() <= 2);
    assert!(game.elsewhere[&Area::Town].portal_of(1).is_some());
    game.until("they meet", |g| g.friends[0].world.heroes().count() == 2);
    game.compare();

    // The guest goes to town and back: now it closes.
    step_into(&mut game, 1, portal);
    game.until("the guest is in town", |g| {
        g.friends[0].world.area == Area::Town
    });
    let guest = &game.friends[0].world;
    assert_eq!(guest.portal_of(1), Some(town_portal(1)));
    let at = guest.player.square();
    assert!((at.0 - 60).abs() <= 1 && (at.1 - 41).abs() <= 1, "{at:?}");
    step_into(&mut game, 1, town_portal(1));
    game.until("the guest is back", |g| g.friends[0].world.area == below);
    assert_eq!(game.world.portals().count(), 0);
    assert_eq!(game.elsewhere[&Area::Town].portals().count(), 0);
    game.compare();

    // Whoever leaves the game closes theirs.
    cast(&mut game);
    game.until("there is a portal", |g| g.world.portal_of(1).is_some());
    game.friends.clear();
    game.until("the guest has left", |g| g.world.heroes().count() == 1);
    assert_eq!(game.world.portals().count(), 0);
    assert_eq!(game.elsewhere[&Area::Town].portals().count(), 0);
}

#[test]
fn friends_help_each_other() {
    let Some(mut game) = game() else { return };
    let mut hero = strong("Jazreth");
    for spell in [Spell::HealOther, Spell::Resurrect] {
        hero.spell_levels[spell.index()] = 2;
    }
    hero.max_mana = 500 * POINT;
    hero.mana = hero.max_mana;
    let joining = game.knock(hero);
    game.answer(joining).unwrap();
    game.until("everybody is there", Game::agrees);
    let below = Area::Dungeon(1);
    game.send(1, below);
    game.around_mut(1, |world| world.clear_monsters());
    game.send(0, below);
    let next_to = game.world.player.square();
    game.world
        .as_hero(1, |w| w.player.jump_to((next_to.0, next_to.1 + 1)));
    game.until("they see each other", |g| {
        g.friends[0].world.heroes().count() == 2
    });
    game.compare();
    let target = game.world.player.square();

    let friend = &game.friends[0].world;
    assert_eq!(friend.friend_for(Spell::HealOther, target), Some(0));
    assert_eq!(friend.friend_for(Spell::Resurrect, target), None, "alive");
    let nobody = game.friends[0]
        .world
        .clone()
        .cast(Spell::Resurrect, Source::Known, target);
    assert_eq!(nobody, Err(CastError::NoFriend));

    game.world.player.stats.life = 5 * POINT;
    let own = game.friends[0].world.player.stats.life;
    game.friends[0].order(Order::Cast(Spell::HealOther, Source::Known, target));
    game.until("it has helped", |g| g.world.player.stats.life > 10 * POINT);
    assert_eq!(game.friends[0].world.player.stats.life, own);

    game.world.player.stats.life = 0;
    game.world.player.die();
    game.until("the host is dead", |g| {
        g.events.contains(&WorldEvent::PlayerDied)
    });
    game.compare();
    let friend = &game.friends[0].world;
    assert_eq!(friend.friend_for(Spell::HealOther, target), None, "dead");
    game.friends[0].order(Order::Cast(Spell::Resurrect, Source::Known, target));
    game.until("the host is back", |g| {
        g.events.contains(&WorldEvent::Revived)
    });
    let hero = &game.world.player;
    assert!(!hero.is_down());
    assert_eq!((hero.stats.life, hero.stats.mana), (10 * POINT, 0));
    game.compare();
}

#[test]
fn everybody_hears_what_is_said() {
    let Some(mut game) = game() else { return };
    game.join(Class::Rogue, "Moreina").unwrap();
    game.join(Class::Sorcerer, "Jazreth").unwrap();
    let said = |name: &str, text: &str| News::Said(name.into(), text.into());
    game.friends[0].guest.say("  down the stairs?\u{e9}\n ");
    game.friends[0].guest.say("\n");
    let first = said("Moreina", "down the stairs?");
    game.until("the question is heard", |g| {
        g.news.contains(&first) && g.friends.iter().all(|f| f.news.contains(&first))
    });
    game.host.say("Aidan", &"a".repeat(500));
    let answer = said("Aidan", &"a".repeat(d1_net::LONGEST_SAYING));
    game.until("the answer is heard", |g| {
        g.news.contains(&answer) && g.friends.iter().all(|f| f.news.contains(&answer))
    });
    // The first one was told who came, and is told who leaves.
    assert_eq!(game.friends[0].news[0], News::Joined("Jazreth".into()));
    assert_eq!(game.friends[0].news.len(), 3);
    game.friends.pop();
    let left = News::Left("Jazreth".into());
    game.until("it is told", |g| g.friends[0].news.contains(&left));
}

#[test]
fn after_diablo_everybody_goes_on_in_a_harder_game() {
    let Some(mut game) = game() else { return };
    game.join(Class::Rogue, "Moreina").unwrap();
    // The host kills Diablo while the guest is in town.
    let (mut realm, assets) = game.realm();
    let bottom = (Area::Dungeon(16), Arrival::Stairs(Stairs::Down));
    realm.travel(assets, 0, bottom.0, bottom.1).unwrap();
    game.world.kill_monsters();
    assert!(!game.world.hero_can_act(), "Diablo is dead");
    let won = |events: &[WorldEvent]| events.contains(&WorldEvent::Victory);
    game.until("both have won", |g| {
        won(&g.events) && won(&g.friends[0].events)
    });
    let beaten = |hero: &Character| hero.beaten == Some(Difficulty::Normal);
    game.until("both know it", |g| {
        beaten(&g.world.player.stats) && beaten(&g.friends[0].world.player.stats)
    });

    // The guest has gold, and is dead when the host goes on.
    game.around_mut(1, |world| {
        world.player.stats.inventory.add_gold(77);
        world.player.stats.life = 0;
        world.player.die();
    });
    game.until("the guest is dead", |g| g.friends[0].world.player.is_down());
    let (realm, _) = game.realm();
    let heroes: Vec<_> = realm
        .heroes()
        .map(|(id, h)| (id, h.stats.clone()))
        .collect();
    let gold = heroes.iter().find(|h| h.0 == 1).unwrap().1.inventory.gold();
    game.seed = SEED + 1;
    let quests = Quests::new(game.seed).on(Difficulty::Nightmare);
    let start = (Area::Town, Arrival::Start);
    let mut world =
        World::load_with(&mut game.assets, start.0, start.1, game.seed, &quests).unwrap();
    world.player.stats = game.world.player.stats.clone();
    world.play_with_several();
    game.world = world;
    game.elsewhere.clear();
    let mut realm = Realm {
        here: &mut game.world,
        elsewhere: &mut game.elsewhere,
        seed: game.seed,
    };
    game.host
        .go_on(heroes, &mut realm, &mut game.assets)
        .unwrap();
    game.until("both are in the new town", |g| {
        g.friends[0].guest.seed() == SEED + 1 && g.agrees()
    });
    let friend = &game.friends[0].world;
    assert_eq!(friend.quests.difficulty, Difficulty::Nightmare);
    assert!(!friend.player.is_down() && friend.player.stats.life > 0);
    assert_eq!(friend.player.stats.inventory.gold(), gold);
    assert!(beaten(&friend.player.stats));

    // The levels are the new game's, the same for both.
    game.send(1, Area::Dungeon(1));
    game.compare();
}

#[test]
fn the_bone_tome_teaches_everybody() {
    let Some(mut game) = game() else { return };
    game.join(Class::Rogue, "Moreina").unwrap();
    // The host reads it while the guest is in town.
    let (mut realm, assets) = game.realm();
    let chamber = Area::Quest(QuestLevel::ChamberOfBone);
    realm
        .travel(assets, 0, chamber, Arrival::Stairs(Stairs::Down))
        .unwrap();
    let is_tome = |what: &What| matches!(what, What::Quest(QuestThing::BoneTome));
    let tome = (game.world.objects.iter())
        .position(|o| is_tome(&o.what))
        .expect("the tome");
    game.world.clear_monsters();
    let (x, y) = game.world.objects[tome].square;
    game.world.player.jump_to((x + 1, y + 1));
    game.world.obey(Order::Operate(tome));
    let guardian = |hero: &Character| hero.spell_levels[Spell::Guardian.index()];
    game.until("both have learnt it", |g| {
        guardian(&g.world.player.stats) == 1 && guardian(&g.friends[0].world.player.stats) == 1
    });
    let told = |e: &WorldEvent| matches!(e, WorldEvent::Message(_));
    game.until("both are told", |g| {
        g.events.iter().any(told) && g.friends[0].events.iter().any(told)
    });
    for _ in 0..20 {
        game.tick();
    }
    assert_eq!(
        guardian(&game.friends[0].world.player.stats),
        1,
        "only once"
    );
}

/// Hero `id` takes the way between town and level 9.
fn take_way(game: &mut Game, id: HeroId, area: Area) {
    let began = Instant::now();
    while game.friends[usize::from(id) - 1].world.area != area {
        assert!(began.elapsed() < Duration::from_secs(10), "to {area:?}");
        if game.around(id).area != area {
            game.around_mut(id, |w| {
                w.clear_monsters();
                if w.has_orders() {
                    return;
                }
                let way = w.stairs.iter().find(|s| s.1 == Stairs::Town(9));
                let (x, y) = way.expect("the way").0;
                let near = [(x, y + 1), (x + 1, y), (x - 1, y), (x, y - 1)];
                let mut near = near.into_iter().filter(|&p| w.map.walkable(p));
                let near = near.next().expect("floor beside it");
                w.player.jump_to(near);
                w.obey(Order::WalkTo((x, y)));
            });
        }
        game.tick();
    }
}

/// Hero `id` picks up quest item `name` where they are.
fn pick_up(game: &mut Game, id: HeroId, name: &str) {
    let base = d1_core::item_data::base(name);
    let lies = |w: &World| {
        w.items
            .iter()
            .find(|i| i.item.base == base)
            .map(|i| i.square)
    };
    game.until(name, |g| lies(g.around(id)).is_some());
    let at = lies(game.around(id)).unwrap();
    game.around_mut(id, |w| {
        w.clear_monsters();
        w.player.jump_to(at);
        w.obey(Order::PickUp(at));
    });
    let has = |g: &Game| {
        let bag = &g.around(id).hero(id).unwrap().stats.inventory;
        bag.grid().iter().any(|i| i.item.base == base)
            || (0..8).any(|i| bag.belt(i).is_some_and(|i| i.base == base))
    };
    game.until(name, has);
}

/// Hero `id` talks to `name` in town, who answers with `line`.
fn ask(game: &mut Game, id: HeroId, name: &str, line: &'static str) {
    let mut towners = game.around(id).towners.iter();
    let who = towners.position(|t| t.data.name.starts_with(name)).unwrap();
    let at = game.around(id).towners[who].data.square;
    game.around_mut(id, |w| w.player.jump_to((at.0 + 1, at.1 + 1)));
    let friend = &mut game.friends[usize::from(id) - 1];
    friend.talks.clear();
    friend.order(Order::TalkTo(who));
    game.until(line, |g| !g.friends[usize::from(id) - 1].talks.is_empty());
    let said = &game.friends[usize::from(id) - 1].talks;
    assert_eq!(said[0].1, Talk::Says(line));
}

#[test]
fn friends_bring_the_black_mushroom_together() {
    let Some(mut game) = game() else { return };
    game.world.quests = Quests::every();
    game.world.quests.open_way(9);
    game.world.arrived();
    game.join(Class::Warrior, "Finder").unwrap();
    game.join(Class::Rogue, "Keeper").unwrap();
    let step = |g: &Game| g.world.quests.get(QuestId::BlackMushroom).step;
    let level = Area::Dungeon(9);
    take_way(&mut game, 1, level);
    pick_up(&mut game, 1, "fungal_tome");
    take_way(&mut game, 2, level);
    // The one who stays (out of the way) opens the patch.
    let patch = |o: &d1_core::object::Object| {
        matches!(o.what, What::Quest(QuestThing::Holder("black_mushroom")))
    };
    let patch = game
        .around(2)
        .objects
        .iter()
        .position(patch)
        .expect("the patch");
    let (x, y) = game.around(2).objects[patch].square;
    game.around_mut(2, |w| {
        w.clear_monsters();
        w.player.jump_to((x + 1, y + 1));
    });
    take_way(&mut game, 1, Area::Town);
    ask(&mut game, 1, "Adria", "mush8");
    ask(&mut game, 1, "Adria", "mush9");
    for _ in 0..30 {
        game.tick();
    }
    game.friends[1].order(Order::Operate(patch));
    pick_up(&mut game, 2, "black_mushroom");
    assert_eq!(step(&game), 4);
    take_way(&mut game, 2, Area::Town);
    ask(&mut game, 2, "Adria", "mush10");
    // The first one fights on level 1, and a monster has the brain.
    game.send(1, Area::Dungeon(1));
    game.around_mut(1, |w| {
        assert!(w.kill_monsters() > 0);
    });
    pick_up(&mut game, 1, "brain");
    game.send(1, Area::Town);
    ask(&mut game, 1, "Adria", "mush11");
    ask(&mut game, 1, "Pepin", "poison3"); // (another quest comes first)
    ask(&mut game, 1, "Pepin", "mush4");
    pick_up(&mut game, 1, "spectral_elixir");
    ask(&mut game, 1, "Adria", "mush12");
    game.until("all know", |g| {
        g.friends
            .iter()
            .all(|f| f.world.quests.status(QuestId::BlackMushroom) == Status::Done)
    });
}
