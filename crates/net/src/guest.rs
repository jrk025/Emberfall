//! A guest's side: comes in, sends what the player wants, and shows what the
//! host says happens.

use std::collections::{HashMap, VecDeque};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;
use std::time::Duration;

use d1_assets::Assets;
use d1_core::character::Character;
use d1_core::direction::Direction;
use d1_core::item::Item;
use d1_core::talk::Talk;
use d1_core::world::{Area, Arrival, HeroId, Order, World, WorldEvent};

use crate::PORT;
use crate::belongings::Belongings;
use crate::link::{Link, Lost};
use crate::messages::{GAME, News, Place, Refusal, ToGuest, ToHost, VERSION, Welcome};

/// How long to try to connect to one address.
const KNOCK: Duration = Duration::from_secs(5);
/// With more ticks waiting than this (the game was held up), all but
/// [`CAUGHT_UP`] are run at once.
const FAR_BEHIND: usize = 8;
const CAUGHT_UP: usize = 2;
/// How often (in ticks) to check whether the waiting queue stays too long.
const LOOK_BACK: u32 = 40;

const NOT_FOUND: &str = "THERE IS NO SUCH ADDRESS";
const NO_ANSWER: &str = "NOBODY HOSTS A GAME THERE";
const WENT_AWAY: &str = "THE HOST DOES NOT ANSWER";
const FULL: &str = "THE GAME IS FULL";
const OTHER_VERSION: &str = "THE HOST HAS ANOTHER VERSION OF D1";
const OTHER_GAME: &str = "THE HOST PLAYS THE OTHER GAME";

/// A connection attempt to a host's game.
pub struct Joining {
    /// The connection, once there is one, or why there isn't.
    line: Receiver<Result<Link<ToGuest>, &'static str>>,
    link: Option<Link<ToGuest>>,
    belongings: Belongings,
}

impl Joining {
    /// Starts connecting to the host at `address` (a name or an IP address,
    /// with or without a `:port`).
    pub fn start(address: &str, belongings: Belongings) -> Joining {
        let address = address.trim().to_string();
        let (done, line) = channel();
        // If the thread can't start, the channel closes and `answer` reports it.
        let _ = thread::Builder::new()
            .name("joining".to_string())
            .spawn(move || done.send(knock(&address)));
        Joining {
            line,
            link: None,
            belongings,
        }
    }

    /// Checks whether the host has answered: the game to join, or a message
    /// for the player saying why not.
    pub fn answer(&mut self) -> Option<Result<(Guest, Start), &'static str>> {
        let Some(link) = &mut self.link else {
            let mut link = match self.line.try_recv() {
                Ok(Ok(link)) => link,
                Ok(Err(why)) => return Some(Err(why)),
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => return Some(Err(NO_ANSWER)),
            };
            link.send(&ToHost::Hello {
                game: GAME.to_string(),
                version: VERSION,
                belongings: Box::new(self.belongings.clone()),
            });
            self.link = Some(link);
            return None;
        };
        let welcome = match link.receive() {
            Ok(None) => return None,
            Ok(Some(ToGuest::Welcome(welcome))) => *welcome,
            Ok(Some(ToGuest::Refused(Refusal::Full))) => return Some(Err(FULL)),
            Ok(Some(ToGuest::Refused(Refusal::OtherVersion))) => return Some(Err(OTHER_VERSION)),
            Ok(Some(ToGuest::Refused(Refusal::OtherGame))) => return Some(Err(OTHER_GAME)),
            Ok(Some(_)) | Err(Lost) => return Some(Err(WENT_AWAY)),
        };
        let guest = Guest {
            id: welcome.id,
            seed: welcome.seed,
            link: self.link.take()?,
            known: self.belongings.clone(),
            change: 0,
            others: HashMap::new(),
            waiting: VecDeque::new(),
            spare: usize::MAX,
            ticks: 0,
            place: None,
            travelling: false,
            listening: false,
            ahead: false,
        };
        let start = Start {
            welcome,
            hero: self.belongings.hero.clone(),
        };
        Some(Ok((guest, start)))
    }
}

/// Connects to the host at `address`.
fn knock(address: &str) -> Result<Link<ToGuest>, &'static str> {
    let with_port = match address.rsplit_once(':') {
        Some((_, port)) if port.parse::<u16>().is_ok() => address.to_string(),
        _ => format!("{address}:{PORT}"),
    };
    let places = with_port.to_socket_addrs().map_err(|_| NOT_FOUND)?;
    places
        .filter_map(|place| TcpStream::connect_timeout(&place, KNOCK).ok())
        .find_map(|stream| Link::new(stream).ok())
        .ok_or(NO_ANSWER)
}

/// Where a guest begins.
pub struct Start {
    welcome: Welcome,
    hero: Character,
}

impl Start {
    /// The seed of the host's game.
    pub fn seed(&self) -> u64 {
        self.welcome.seed
    }

    /// The place the guest comes to, as the host has it, with the guest's
    /// hero in it.
    pub fn world(self, assets: &mut Assets) -> Result<World, String> {
        let Welcome { id, seed, place } = self.welcome;
        place.world(assets, seed, (id, self.hero))
    }
}

impl Place {
    /// Which area it is.
    pub fn area(&self) -> Area {
        self.area.area
    }

    /// How the hero comes there.
    pub fn arrival(&self) -> Arrival {
        self.arrival
    }

    fn world(
        self,
        assets: &mut Assets,
        seed: u64,
        (id, hero): (HeroId, Character),
    ) -> Result<World, String> {
        let world = World::restore(assets, self.area, seed, &self.quests);
        let mut world = world.map_err(|e| e.to_string())?;
        world.only_watch();
        world.set_hero_id(id);
        world.put_hero(hero, self.square, Direction::South);
        Ok(world)
    }
}

/// Something that happened to a guest's hero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Happening {
    /// What the world tells.
    Event(WorldEvent),
    /// The townsperson with this number talks to them.
    Talk(usize, Talk),
    /// Somebody came, went or said something.
    News(News),
}

/// Somebody who plays in another's game.
pub struct Guest {
    id: HeroId,
    seed: u64,
    link: Link<ToGuest>,
    /// What the host knows (or will soon) that the player has.
    known: Belongings,
    /// The last change of the host's to it.
    change: u32,
    /// What the other heroes are like.
    others: HashMap<HeroId, Character>,
    /// Ticks from the host not yet played here. A few are kept waiting, so a
    /// slow one doesn't cause a stall.
    waiting: VecDeque<ToGuest>,
    /// The fewest ticks waiting since the last check.
    spare: usize,
    ticks: u32,
    /// Where the hero has gone, until the game fetches it.
    place: Option<Place>,
    /// They aren't there yet: what happens there has to wait.
    travelling: bool,
    /// A quest monster is speaking, as far as the host knows.
    listening: bool,
    /// The host has just sent the hero as they are after the next tick.
    ahead: bool,
}

impl Guest {
    /// Sends what the player wants their hero in `world` to do.
    pub fn order(&mut self, world: &World, held: &Option<Item>, order: Order) {
        self.share(world, held);
        self.link.send(&ToHost::Order(order));
    }

    /// Puts the item in the hand on the ground (once the host has done it).
    pub fn drop_held(&mut self, world: &World, held: &Option<Item>) {
        self.share(world, held);
        self.link.send(&ToHost::Drop);
    }

    /// What a quest monster has said is over, or the player has closed it.
    pub fn speech_over(&mut self) {
        if std::mem::take(&mut self.listening) {
            self.link.send(&ToHost::SpeechOver);
        }
    }

    /// The dead hero begins again in town (once the host has done it).
    pub fn revive(&mut self) {
        self.link.send(&ToHost::Revive);
    }

    /// Says `text` to everybody (the host sends it back to this player, too).
    pub fn say(&mut self, text: &str) {
        self.link.send(&ToHost::Say(text.to_string()));
    }

    /// Where the hero has gone, if they have left their area: the game goes
    /// on once [`Guest::enter`] has made that place.
    pub fn take_place(&mut self) -> Option<Place> {
        self.place.take()
    }

    /// The seed of the host's game: another one once the host has gone on in
    /// a harder game.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Makes `place`, with the player's `hero` in it.
    pub fn enter(
        &mut self,
        place: Place,
        hero: Character,
        assets: &mut Assets,
    ) -> Result<World, String> {
        let world = place.world(assets, self.seed, (self.id, hero))?;
        self.travelling = false;
        self.listening = false;
        Ok(world)
    }

    /// Tells the host if the player has changed something about their hero.
    fn share(&mut self, world: &World, held: &Option<Item>) {
        let hero = &world.player.stats;
        if *hero != self.known.hero || *held != self.known.held {
            self.known = Belongings {
                hero: hero.clone(),
                held: held.clone(),
            };
            self.link.send(&ToHost::Belongings {
                belongings: Box::new(self.known.clone()),
                after: self.change,
            });
        }
    }

    /// Lets in `world` happen what the host says happens in a tick. Returns
    /// what happened to the player's hero, or `None` if the host is gone.
    pub fn tick(&mut self, world: &mut World, held: &mut Option<Item>) -> Option<Vec<Happening>> {
        self.share(world, held);
        let lost = loop {
            match self.link.receive() {
                Ok(Some(message)) => self.waiting.push_back(message),
                Ok(None) => break false,
                Err(Lost) => break true,
            }
        };
        if self.travelling {
            return Some(Vec::new());
        }
        let is_tick = |m: &&ToGuest| matches!(m, ToGuest::Tick { .. });
        let waiting = self.waiting.iter().filter(is_tick).count();
        if waiting == 0 {
            world.hold_still();
            self.spare = 0;
            return (!lost).then(Vec::new);
        }
        let ticks = self.ticks_to_do(waiting);
        let mut events = Vec::new();
        let mut done = 0;
        while done < ticks
            && !self.travelling
            && let Some(message) = self.waiting.pop_front()
        {
            done += usize::from(is_tick(&&message));
            events.extend(self.happens(message, world, held));
        }
        Some(events)
    }

    /// How many of the `waiting` ticks to do now: usually one.
    fn ticks_to_do(&mut self, waiting: usize) -> usize {
        if waiting > FAR_BEHIND {
            return waiting - CAUGHT_UP;
        }
        self.spare = self.spare.min(waiting - 1);
        self.ticks += 1;
        if self.ticks.is_multiple_of(LOOK_BACK) {
            // Ticks that always wait only add delay: catch up by one.
            let late = std::mem::replace(&mut self.spare, usize::MAX) >= CAUGHT_UP;
            return if late { 2 } else { 1 };
        }
        1
    }

    fn happens(
        &mut self,
        message: ToGuest,
        world: &mut World,
        held: &mut Option<Item>,
    ) -> Option<Happening> {
        match message {
            ToGuest::Welcome(_) | ToGuest::Refused(_) => {}
            ToGuest::Hero(id, mut hero) => {
                hero.complete();
                if id != self.id {
                    world.set_character(id, (*hero).clone());
                    self.others.insert(id, *hero);
                }
            }
            ToGuest::Belongings { belongings, change } => {
                self.known = belongings.complete();
                self.change = change;
                self.ahead = true;
                world.set_character(self.id, self.known.hero.clone());
                held.clone_from(&self.known.held);
            }
            ToGuest::Vitals { vitals, change } => {
                vitals.give(&mut self.known.hero);
                self.change = change;
                vitals.give(&mut world.player.stats);
            }
            ToGuest::Quests(quests) => world.quests = *quests,
            ToGuest::Place(place) => {
                self.place = Some(*place);
                self.travelling = true;
            }
            ToGuest::NewGame(seed, place) => {
                self.seed = seed;
                self.place = Some(*place);
                self.travelling = true;
            }
            ToGuest::Talk(index, talk) => return Some(Happening::Talk(index, talk)),
            ToGuest::News(news) => return Some(Happening::News(news)),
            ToGuest::Happened(event) => {
                self.listening |= matches!(event, WorldEvent::MonsterSays(_));
                return Some(Happening::Event(event));
            }
            ToGuest::Tick { now, sounds } => {
                if !std::mem::take(&mut self.ahead) {
                    world.area.time_passes(&mut world.player.stats);
                    world.area.time_passes(&mut self.known.hero);
                }
                world.follow(*now, |id| self.others.get(&id).cloned());
                world.hear_from_afar(sounds);
            }
        }
        None
    }
}
