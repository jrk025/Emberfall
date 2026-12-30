//! The host's side: lets guests in, does what they want, and tells them what
//! happens.

use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::time::{Duration, Instant};

use d1_assets::Assets;
use d1_core::character::{Character, POINT};
use d1_core::item::Item;
use d1_core::path::step;
use d1_core::quest::Quests;
use d1_core::sound::Heard;
use d1_core::world::{Area, Arrival, HeroId, MAX_HEROES, Realm, Scene, World, WorldEvent};

use crate::belongings::{Belongings, Known, Vitals, at_the_time_of, calm};
use crate::link::{Link, Lost, pack};
use crate::messages::{GAME, News, Place, Refusal, ToGuest, ToHost, VERSION, Welcome, saying};

/// How long a new connection has to say hello.
const PATIENCE: Duration = Duration::from_secs(10);
/// The most connections that may wait to say hello at once.
const DOOR: usize = 8;
/// The most chat messages one player may send in a tick.
const SAYINGS: usize = 4;

/// What a tick has brought the host's own player.
#[derive(Debug, Default)]
pub struct Ticked {
    /// Who came, who left, and what was said.
    pub news: Vec<News>,
    /// What happened to the host's hero.
    pub events: Vec<WorldEvent>,
}

struct Player {
    id: HeroId,
    link: Link<ToHost>,
    name: String,
    /// The item in their hand.
    held: Option<Item>,
    /// What they know they have.
    known: Known,
    /// What they know about the other heroes.
    others: HashMap<HeroId, Character>,
    /// The quests as they know them.
    quests: Quests,
    /// They want to begin again in town.
    reviving: bool,
    /// What they have just said.
    said: Vec<String>,
}

/// A game others can join.
pub struct Host {
    listener: TcpListener,
    /// Those who haven't said hello yet, and since when.
    door: Vec<(Link<ToHost>, Instant)>,
    players: Vec<Player>,
    /// The areas with guests, as these see them.
    scenes: HashMap<Area, Scene>,
    /// What the host's player has just said.
    said: Vec<News>,
}

impl Host {
    /// Opens a game to others, at `port` (0: any free one).
    pub fn open(port: u16) -> io::Result<Host> {
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))?;
        listener.set_nonblocking(true)?;
        Ok(Host {
            listener,
            door: Vec::new(),
            players: Vec::new(),
            scenes: HashMap::new(),
            said: Vec::new(),
        })
    }

    /// The port it listens at.
    pub fn port(&self) -> u16 {
        self.listener.local_addr().map_or(0, |a| a.port())
    }

    /// How many guests there are.
    pub fn guests(&self) -> usize {
        self.players.len()
    }

    /// The host's player, whose hero is called `name`, says `text` to
    /// everybody.
    pub fn say(&mut self, name: &str, text: &str) {
        let text = saying(text);
        self.said
            .extend(text.map(|text| News::Said(name.to_string(), text)));
    }

    /// Everybody goes on together in another game: `realm` is new and has only
    /// the host's hero so far. `heroes` are all there were in the old one.
    pub fn go_on(
        &mut self,
        heroes: Vec<(HeroId, Character)>,
        realm: &mut Realm<'_>,
        assets: &mut Assets,
    ) -> d1_assets::Result<()> {
        self.scenes.clear();
        for (id, mut hero) in heroes {
            if !self.players.iter().any(|p| p.id == id) {
                continue;
            }
            hero.begin_again();
            // The dead begin their next game barely alive.
            hero.life = hero.life.max(POINT.min(hero.max_life));
            realm.enter(assets, (id, hero), (Area::Town, Arrival::Start))?;
        }
        let ids: Vec<HeroId> = self.players.iter().map(|p| p.id).collect();
        for id in ids {
            let place = self.place_of(realm, id, Arrival::Start).map(Box::new);
            let player = self.players.iter_mut().find(|p| p.id == id);
            if let (Some(player), Some(place)) = (player, place) {
                player.quests = place.quests.clone();
                player.reviving = false;
                player.link.send(&ToGuest::NewGame(realm.seed, place));
            }
        }
        Ok(())
    }

    /// Runs one tick of the whole game: does what the guests asked for and
    /// sends them the result. Sounds near the host's hero are kept for the
    /// host to play.
    pub fn tick(&mut self, realm: &mut Realm<'_>, assets: &mut Assets) -> Ticked {
        let mut news = self.receive(realm, assets);
        news.append(&mut self.said);
        for player in &mut self.players {
            let name = &player.name;
            news.extend(player.said.drain(..).map(|s| News::Said(name.clone(), s)));
        }
        for item in &news {
            for player in &mut self.players {
                // Nobody has to be told that they are there themselves.
                if !matches!(item, News::Joined(name) if *name == player.name) {
                    player.link.send(&ToGuest::News(item.clone()));
                }
            }
        }
        let mut events = realm.tick();
        // Moves between areas come last, so everyone stays put for this tick.
        let mut travels = Vec::new();
        for player in &mut self.players {
            player.reviving &= realm.hero(player.id).is_some_and(|p| p.is_down());
            if std::mem::take(&mut player.reviving) {
                travels.push((player.id, None));
            }
        }
        let mut told = Vec::new();
        events.retain(|&(id, event)| {
            if !self.players.iter().any(|p| p.id == id) {
                return true;
            }
            match event {
                WorldEvent::Travel(area, arrival) => travels.push((id, Some((area, arrival)))),
                WorldEvent::Talk(index) => {
                    let talk = realm.as_hero(id, |world| world.talk_with(index));
                    told.extend(talk.map(|talk| (id, ToGuest::Talk(index, talk))));
                }
                event => told.push((id, ToGuest::Happened(event))),
            }
            false
        });
        self.tell(realm, &told);
        for (id, to) in travels {
            let done = match to {
                Some((area, arrival)) => realm.travel(assets, id, area, arrival),
                None => realm.revive(assets, id).map(|_| ()),
            };
            match done {
                Ok(()) => self.show_place(realm, id, to.map_or(Arrival::Start, |to| to.1)),
                Err(e) => log::error!("{e}"),
            }
        }
        let events = events.into_iter().map(|(_, event)| event).collect();
        Ticked { news, events }
    }

    /// Does what the guests have asked for. Returns who came and who left.
    fn receive(&mut self, realm: &mut Realm<'_>, assets: &mut Assets) -> Vec<News> {
        let mut news = Vec::new();
        let mut staying = Vec::new();
        for mut player in std::mem::take(&mut self.players) {
            match listen(&mut player, realm) {
                Ok(()) => staying.push(player),
                Err(Lost) => {
                    realm.leave(player.id);
                    news.push(News::Left(player.name));
                }
            }
        }
        self.players = staying;
        while let Ok((stream, _)) = self.listener.accept() {
            if self.door.len() < DOOR
                && let Ok(link) = Link::new(stream)
            {
                self.door.push((link, Instant::now()));
            }
        }
        for (mut link, since) in std::mem::take(&mut self.door) {
            match link.receive() {
                Ok(Some(ToHost::Hello {
                    game,
                    version,
                    belongings,
                })) if game == GAME => {
                    if version != VERSION {
                        link.send(&ToGuest::Refused(Refusal::OtherVersion));
                    } else if belongings.hero.hellfire != realm.here.quests.hellfire {
                        link.send(&ToGuest::Refused(Refusal::OtherGame));
                    } else if let Some(name) = self.let_in(link, *belongings, realm, assets) {
                        news.push(News::Joined(name));
                    }
                }
                Ok(None) if since.elapsed() < PATIENCE => self.door.push((link, since)),
                // Gone, or not our game.
                _ => {}
            }
        }
        news
    }

    /// Puts a new guest into town. Returns their name, or `None` if there is
    /// no room.
    fn let_in(
        &mut self,
        mut link: Link<ToHost>,
        belongings: Belongings,
        realm: &mut Realm<'_>,
        assets: &mut Assets,
    ) -> Option<String> {
        let free = (0..MAX_HEROES as HeroId).find(|&id| realm.hero(id).is_none());
        let Some(id) = free else {
            link.send(&ToGuest::Refused(Refusal::Full));
            return None;
        };
        let known = belongings.complete();
        let hero = known.hero.clone();
        let town = (Area::Town, Arrival::Start);
        if let Err(e) = realm.enter(assets, (id, hero), town) {
            log::error!("{e}");
            return None;
        }
        let place = self.place_of(realm, id, Arrival::Start)?;
        let quests = place.quests.clone();
        link.send(&ToGuest::Welcome(Box::new(Welcome {
            id,
            seed: realm.seed,
            place,
        })));
        let name = match known.hero.name.as_str() {
            "" => known.hero.class.name.to_string(),
            name => name.to_string(),
        };
        self.players.push(Player {
            id,
            link,
            name: name.clone(),
            held: known.held.clone(),
            known: Known::new(known),
            others: HashMap::new(),
            quests,
            reviving: false,
            said: Vec::new(),
        });
        Some(name)
    }

    /// Where hero `id` is now, with everything there. From now on that area
    /// is told about.
    fn place_of(&mut self, realm: &mut Realm<'_>, id: HeroId, arrival: Arrival) -> Option<Place> {
        let area = realm.area_of(id)?;
        realm.as_hero(id, |world| {
            self.scenes.entry(area).or_insert_with(|| Scene::of(world));
            Place {
                quests: world.quests.clone(),
                area: world.save(),
                square: world.player.square(),
                arrival,
            }
        })
    }

    fn show_place(&mut self, realm: &mut Realm<'_>, id: HeroId, arrival: Arrival) {
        let place = self.place_of(realm, id, arrival).map(Box::new);
        let player = self.players.iter_mut().find(|p| p.id == id);
        if let (Some(player), Some(place)) = (player, place) {
            player.quests = place.quests.clone();
            player.link.send(&ToGuest::Place(place));
        }
    }

    /// Tells the guests about the tick that has just gone by, with what was
    /// `told` to single ones.
    fn tell(&mut self, realm: &mut Realm<'_>, told: &[(HeroId, ToGuest)]) {
        let quests = &realm.here.quests;
        for player in &mut self.players {
            if player.quests != *quests {
                player.quests = quests.clone();
                let quests = Box::new(quests.clone());
                player.link.send(&ToGuest::Quests(quests));
            }
            tell_of_heroes(player, realm);
            for (_, message) in told.iter().filter(|(id, _)| *id == player.id) {
                player.link.send(message);
            }
        }
        let living: Vec<Area> = realm.living().map(|w| w.area).collect();
        let home = realm.here.area;
        self.scenes.retain(|area, _| living.contains(area));
        for area in living {
            realm.in_area(area, |world| {
                let sounds = world.take_sounds();
                if area == home {
                    // The host hears this, too.
                    world.hear_from_afar(sounds.clone());
                }
                self.tell_area(world, sounds);
            });
        }
    }

    /// Tells the guests in `world`'s area about it.
    fn tell_area(&mut self, world: &mut World, sounds: Vec<Heard>) {
        let is_here = |p: &&mut Player| world.hero(p.id).is_some();
        let mut guests: Vec<&mut Player> = self.players.iter_mut().filter(is_here).collect();
        if guests.is_empty() {
            self.scenes.remove(&world.area);
            return;
        }
        let Some(scene) = self.scenes.get_mut(&world.area) else {
            return;
        };
        // What the acting hero hears in their own ears comes from them.
        let at = world.player.square();
        let sounds = sounds.into_iter().map(|mut sound| {
            sound.at.get_or_insert(at);
            sound
        });
        let tick = pack(&ToGuest::Tick {
            now: Box::new(world.snapshot(scene)),
            sounds: sounds.collect(),
        });
        for player in &mut guests {
            player.link.send_packed(tick.clone());
        }
    }
}

/// Does what `player` has asked for.
fn listen(player: &mut Player, realm: &mut Realm<'_>) -> Result<(), Lost> {
    let id = player.id;
    while let Some(message) = player.link.receive()? {
        match message {
            ToHost::Hello { .. } => return Err(Lost), // once is enough
            ToHost::Order(order) => {
                realm.as_hero(id, |world| world.obey(order));
            }
            ToHost::Belongings { belongings, after } => {
                let Some(hero) = realm.hero(id) else {
                    continue;
                };
                let now = Belongings {
                    hero: hero.stats.clone(),
                    held: player.held.clone(),
                };
                let theirs = belongings.complete();
                if let Some(result) = player.known.theirs(theirs, after, &now) {
                    player.held = result.held;
                    realm.as_hero(id, |world| world.set_character(id, result.hero));
                }
            }
            ToHost::Drop => {
                if let Some(item) = player.held.take() {
                    player.held = realm.as_hero(id, |world| drop_ahead(world, item)).flatten();
                }
            }
            ToHost::SpeechOver => {
                realm.as_hero(id, World::speech_over);
            }
            ToHost::Revive => player.reviving = true,
            ToHost::Say(text) => {
                if player.said.len() < SAYINGS {
                    player.said.extend(saying(&text));
                }
            }
        }
    }
    Ok(())
}

/// Puts `item` on the ground in front of the acting hero, or gives it back.
fn drop_ahead(world: &mut World, item: Item) -> Option<Item> {
    let hero = &world.player;
    let at = step(hero.square(), hero.facing());
    world.drop_item(item, at).err()
}

/// Tells `player` what has changed about their own hero and the others.
fn tell_of_heroes(player: &mut Player, realm: &Realm<'_>) {
    for (id, hero) in realm.heroes() {
        let hero = &hero.stats;
        if id == player.id {
            let known = player.known.last();
            if player.held == known.held && at_the_time_of(hero, &known.hero) == known.hero {
                continue;
            }
            let only_vitals = player.held == known.held
                && hero.kills == known.hero.kills
                && calm(hero) == calm(&known.hero);
            let now = Belongings {
                hero: hero.clone(),
                held: player.held.clone(),
            };
            let change = player.known.sent(now.clone(), only_vitals);
            player.link.send(&if only_vitals {
                let vitals = Vitals::of(hero);
                ToGuest::Vitals { vitals, change }
            } else {
                let belongings = Box::new(now);
                ToGuest::Belongings { belongings, change }
            });
        } else {
            let hero = calm(hero);
            if player.others.get(&id) != Some(&hero) {
                player.others.insert(id, hero.clone());
                player.link.send(&ToGuest::Hero(id, Box::new(hero)));
            }
        }
    }
}
