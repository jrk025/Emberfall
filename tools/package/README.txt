Emberfall - an unofficial engine for Diablo (1996)
==================================================

A free fan project. It is not made, supported or approved by Blizzard
Entertainment.

You need your own copy of the original game, for example from GOG.com. No
part of it is in here.

How to start
------------
1. Put Emberfall.exe into your Diablo folder, next to DIABDAT.MPQ. None of the
   game's files are changed. It only starts from there: anywhere else it
   tells you to move it.
2. Double-click Emberfall.exe. Any key skips the movies.

What people say and the credits are read from Diablo.exe and diabloui.dll in
the same folder. Without them you see short summaries.

Your heroes are saved as Diablo does it: one file for each, single_0.sv and so
on, in the Diablo folder next to this program (or in "Saved Games\d1" in your
Windows user folder if Windows protects that one). The same heroes can be
played in Emberfall, Diablo and DevilutionX. The levels of a game stay where it
was played: in the other program the hero begins in town, with all they have.
Don't have the same hero open in two programs at once.

Before Emberfall saves over a file that Diablo or DevilutionX has saved, it
keeps a copy: single_0.sv.bak. Heroes from older versions of Emberfall
(hero-*.ron) get new files by themselves; the old ones are then in the folder
old-emberfall-saves.

If something goes wrong, look into emberfall.log next to your heroes, or
emberfall-crash.log after a crash.

Windows may warn about an unknown program, as Emberfall.exe isn't signed.

At start Emberfall asks GitHub once whether a newer version is out; if so,
the main menu says so in its lower left corner. Nothing is downloaded or
installed by itself. To turn this off, write  no_update_check: true,  into
settings.ron.

While the Discord app is open, your profile shows your hero's class, level,
difficulty and place, but not the name. To turn this off: OPTIONS, EXTRAS,
DISCORD STATUS.

Classic
-------
SINGLE PLAYER (CLASSIC) in the main menu is Diablo without the things Emberfall
added. It has heroes of its own.

Hardcore
--------
A new hero can be made HARDCORE (after the name). They are saved only in
town: in the dungeon there is no saving, and leaving from there goes back
to the last save in town. If a hardcore hero dies, their file is deleted
and they are gone for good. Hardcore heroes only play alone.

Multi player
------------
One player chooses Multi Player and Host Game; allow it when Windows asks.
The others choose Join Game: games on the same home network are listed by
themselves, click one twice. For a game elsewhere choose Enter Address and
type the address in the corner of the host's screen. All need the same version of Emberfall. Over the internet use a VPN (type the
host's address in it), or open TCP port 6113 in the host's router.
Whoever dies leaves their gear there and can begin again in town (Esc).
Enter writes to the others. A scroll of Resurrect (from Pepin) brings a dead
friend back: right click on them. Town portals are open to everybody.
Your hero is saved by itself, apart from your single player game. The levels
and quests are new in every game.

Keys
----
Left click         walk, attack, talk, open, pick up
Right click        cast the chosen spell; drink or read an item
Shift + click      attack without walking
I C B Q            inventory, character, spell book, quest log
S                  choose a spell
F1 to F8           pick a spell; point at one to give it the key
1 to 8             drink from the belt
Tab                map
P                  pause
Esc                close, or the game menu: save, load, options, quit
Alt + Enter        window or fullscreen
V                  widescreen or the original 640x480
F                  frames per second
Alt (hold)         names of the items on the ground; click one to pick it up
Enter              chat

Gamepad
-------
Left stick         walk; move the pointer over open panels
A                  attack, talk, open, pick up; hold it to keep fighting
X                  cast the chosen spell; drink or read an item
B                  close
Y                  choose a spell
D-pad              pick spell 1 to 4; give it one while choosing
LB, RB             drink a healing or a mana potion
LT, RT             character, inventory
Sticks pressed in  quest log, spell book
View, Menu         map, game menu

Thanks
------
To the DevilutionX project and Jarulf's Guide to Diablo and Hellfire, which
taught us how the original works, and to the makers of the libraries in
LICENSES.txt.

This is a non-commercial hobby project. It is not affiliated with, endorsed
by or sponsored by Blizzard Entertainment. Diablo is a trademark of Blizzard
Entertainment.

Emberfall's own license is in LICENSE.txt: it may be used and shared only for
free and for non-commercial purposes, and never sold.
