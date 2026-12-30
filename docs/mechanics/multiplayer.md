# Playing together

Up to four heroes play the same game and fight the monsters side by side.
What is described here are the rules; how the computers talk to each other
is further down. See also Phase 18 and D37 in `ENGINE.md`.

## In the original

Sources: DevilutionX 1.5.5 (`player.cpp`, `monster.cpp`, `multi.cpp`).

* **Experience**: a monster remembers who has hit it. When it dies, its
  experience is divided evenly among them. Others get nothing. In multiplayer
  one kill gives at most 1/20 of the hero's next level and at most 200 × the
  hero's level.
* **Whom monsters attack**: the nearest living hero, but one in the same room
  comes before one who isn't.
* Heroes are in each other's way, the dead aren't.
* Monsters have twice the life they have in single player, and a level has half
  as many again. Quests are fewer.
* A hero killed by a monster or a trap leaves what they wear and half of their
  gold around them (not on level 16). They can begin again in town, with one
  point of life and no mana.
* **Town portals**: one per hero, with a place of its own in town ((57, 40),
  and two squares further on for each next hero). Both ends open at once, for
  everybody. It closes when its owner goes back down through it, opens another
  one, or leaves the game; not when a friend uses it.
* **Heal Other** heals another hero by as much as Healing would the caster (a
  Monk by half as much again).
  **Resurrect** lets a dead one stand up where they lie, with 10 points of life
  and no mana. Both turn the pointer into a target to click on somebody with.
  Monsters drop scrolls of Resurrect, and Pepin always has one.
* Whoever hosts the game chooses how hard it is. The original wants
  heroes of level 20 for Nightmare and 30 for Hell; ours lets everybody play
  (`difficulty.md`).
* Only the heroes are kept, not the game: a new game has new levels and quests.
  They are other heroes than those of single player.

## In our game

* The experience is shared like that. The share of a hero who has left the
  level is lost. The kill counts for whoever struck the last blow.
* A monster goes for the nearest hero standing; a hero who sees it comes before
  one who doesn't (instead of "in the same room").
* A hero's arrows, spells and fire walls never hurt the other heroes. Traps,
  monsters' missiles and exploding barrels hurt everybody they reach.
* Heroes walk around each other. One only stops if there is no other way.
* Every hero sees and maps the level on their own, but the light of the others
  shows too.
* What quest monsters say is heard by everybody, and the quests are the same
  for all.
* Monsters have twice the life they have for a hero alone, but there aren't
  more of them, and the experience has no limit: friends of different levels
  can play together.
* The dead leave their things behind like in the original. The others can pick
  them up.
* For the first two seconds on a level nothing hurts a hero: the level doesn't
  wait until their computer shows it.
* Town portals are as above. Pointing at one says whose it is.
* The spells for friends are cast like all others: right click on the friend.
  They reach whoever needs them and is nearest to that square, at most 3 away
  and in sight. If there is nobody, nothing is spent. Pepin has a scroll of
  Resurrect and Adria a Book of Heal Other each time one comes to town. The
  things lost on dying stay where they lie.
* The automap shows the friends on the same level as blue arrows.
* Enter opens the chat (see `ui.md`), Enter again sends the line, Esc doesn't.
  It has at most 80 letters, and accents are left out (the fonts have none).
* When Diablo falls the game is won for everybody, wherever they are. After the
  ending everybody sees the same window as when playing alone (DIABLO IS DEAD):
  the host picks GO ON or NOT NOW, the others wait (Esc leaves). GO ON throws
  everybody into town again, in a new game one step harder, with all they have;
  those who still watch the ending come along at once. NOT NOW ends the game. Heroes who are dead begin it barely alive. After
  the hardest difficulty the game ends in the main menu.

## Playing it

"Multi player" in the main menu: choose or make a hero, then host a game or
join one by its address. The host's address is shown to them as long as they
are alone (another one counts in a virtual private network: the one its
program shows). The port is 6113 (TCP); an address may name another one
(`name:port`). Windows asks the host once whether the game may be reached
from the network.

"Join game" first lists the games found on the home network: the host's
hero, and above the list what the marked game is like (level, class,
difficulty, how many play; or "a game of Hellfire" for the other game). A
second click joins. "Enter address" below the list is for games elsewhere
(a VPN, the internet).

It is a new world with new quests each time; the heroes bring what they have.

A hero who plays with others is saved apart from the one who plays alone. The
list for multi player has both: whoever has only played alone so far begins
with a copy of what they have, and from then on there are two, so nothing that
happens with friends changes the game played alone. The hero is saved on
entering a game, on going from area to area, every minute, and on leaving,
however that comes about; who leaves dead begins the next game with one point
of life. (In the list for multi player only those who have played with others
can be deleted.)

The game
doesn't stop for anybody's menu, loading screen or movie, can't be paused and
always has the normal speed. If the host leaves, the game is over for everybody,
and everybody's hero is saved.

## How the computers talk

The crate `d1-net` (`crates/net`) has both sides, and knows nothing about
windows or sound. Messages are MessagePack with field names, each after its
length, over one TCP connection per guest. Two threads per connection do the
waiting; the game only looks at what has come.

* The guest says hello with their hero (and the version: only the same ones
  play together) and gets the number of their hero, the quests and the area
  as it would be saved.
* What a player wants is an `Order` (walk there, talk to them, pick that
  up…). A player alone gives it to their own world, the host too; a guest's
  is sent, and the host's world carries it out for their hero.
* After each tick the host sends a `Snapshot` of the area the guest is in
  (see "What is sent"), and the sounds. The guest's world doesn't tick; it
  follows (`World::follow`).
* A guest does one such tick per tick of their own. If one is late the
  picture stands still for a moment, and from then on one more is waiting, so
  the next late one isn't noticed. If some always wait in vain for two
  seconds, one is done at once.
* When a guest's hero takes the stairs, the host moves them and sends the new
  area as it would be saved. The guest's computer makes the level from the
  game's seed and puts everything in its place, behind the loading screen.
* Talking to townspeople is done at the host's, because of the quests; what
  they say is sent. The shops are each player's own.
* What players say goes to the host, who sends it to everybody, also to the one
  who said it.
* Empty messages every 2 seconds show that the other one is still there;
  after 20 seconds of silence the connection is over. Messages that aren't
  ours, or too long, end it too, and orders for places that don't exist are
  ignored.
* Finding games at home (`find.rs`): while "join game" is open, the player
  asks once a second, with a UDP broadcast to port 6113 (and to this
  computer), who hosts. A host listens there (UDP) and answers each such
  question with its port for guests and what its game is like, so nothing is
  sent while nobody looks. A game that hasn't answered for 4 seconds leaves
  the list. Only the main network's broadcast address is asked: in a VPN the
  address is typed.

### What is sent

Most of what moves goes on by itself: an arrow flies, a monster finishes its
step or its blow, a torch flickers. The host keeps the area as the guests see
it (`Scene`). In each tick host and guests let everything there go on by itself
(`Drift` in `world/changes.rs`), and the host sends only what came out
otherwise: a monster that has decided something, a new missile, a door. For the
lists of monsters, bodies, missiles, items and objects that is "keep these, and
this is new". What monsters are up to isn't sent, as guests don't see it. Four
heroes fighting make 6 to 25 KB a second for each guest.

### What heroes have

Two computers change it: their own, where the player moves items, drinks,
shops and spends points, and the host's, where the hero gets hurt, finds things
and learns. The guest sends the result of what they did, and which of the
host's changes they knew of; the host remembers the last 64 (`Known` in
`crates/net/src/belongings.rs`).

* Life, mana and experience can be changed by both at once: the difference the
  guest made is added to what the hero has by now. So a potion helps in the
  middle of a fight.
* Everything else belongs together. If the game has changed some of it in the
  meantime, what the guest did doesn't count and they are told how it is. It
  happens rarely, and nothing is ever lost or there twice.

* The time played and what is left of Ogden's rest run on both computers by
  themselves (`Area::time_passes`), so they never count as a change. (In 0.2.1
  they did: a guest alone on a level could use nothing they had.)

## Several levels

Each area with somebody in it lives; the others wait as they were left
(`Realm` in `world/realm.rs`). The quests are the same everywhere: the area
whose turn it is has them. A town portal is a missile that has its owner's
number; the realm opens and closes the other end, and knows from them where one
leads. A hero's map of a level is kept for them until they
come back. When the last one leaves an area it is deserted until somebody
comes.

## How the rules work for several heroes

`World` has one *acting hero* (`World::player` and the fields that are theirs
alone); the others wait in a list. Whenever something concerns one of them,
they change places with the acting hero for that moment
(`crates/core/src/world/party.rs`). So every rule is written once, for "the
hero". Nothing changes places when a hero is alone: single player runs exactly
as before.
