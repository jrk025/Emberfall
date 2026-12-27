<p align="center"><b>EMBERFALL</b></p>

<p align="center">A free, unofficial engine for Diablo and Hellfire, written in Rust</p>

---

> Emberfall is not made, supported, endorsed or approved by Blizzard
> Entertainment, GOG, or the DevilutionX project. You need your own copy of
> the game.

# Discord server: https://discord.com/invite/6VZvaekayf

# Support: https://ko-fi.com/burek025

# What is Emberfall

Emberfall plays **Diablo** (1996) and its expansion **Hellfire** with a new
engine of its own: every line of its code was written for this project. The
game's pictures, sounds, music and texts come from your own copy of Diablo;
Emberfall brings everything around them.

What it adds:

- Widescreen or the original 4:3, at any resolution and high frame rates
- Smooth movement and light, and soft animations in the menus
- Gamepad support
- Hardcore heroes: saved only in town, and one death ends them
- Two more difficulties after Hell, Torment and Inferno. Each one opens when
  Diablo dies on the one before, and the hero can go on with everything
  they have
- Eight unique items of our own, found only on Torment and Inferno
- A stash chest in Tristram for gold and items, shared by your heroes
- Cain's bounties: hunts and item requests that grow harder over time
- Wirt's lucky box, a rest at Ogden's for more experience, and a hero stats
  page (H)
- The pit: survive waves of monsters, from hero level 10
- Game rules for a new game (more gold, tough foes, no potions), light
  settings, and windows you can move
- Multiplayer for up to four players, on a home network (games there are
  found by themselves) or over a VPN
- Optional extras you can turn off: monster life bars, floating experience
  numbers, a smoother light
- Heroes that can be played in Emberfall, the original Diablo and DevilutionX
  alike

The keys and gamepad buttons are listed in [docs/controls.md](docs/controls.md).

# How to Install

You need your own, legally bought copy of Diablo (it is sold, for example, on
GOG.com). Emberfall contains none of the game's files and will not run
without them. Please don't ask for the game's files; they will not be shared.

1. Download `Emberfall.exe` from the [releases page](../../releases).
2. Put it into your **Diablo 1 folder**, next to `DIABDAT.MPQ`. It only starts
   from there.
3. Double-click it.

**Hellfire:** with Hellfire's files (`hellfire.mpq`, `hfmonk.mpq`,
`hfmusic.mpq`, `hfvoice.mpq`) in the Diablo folder, or in a `hellfire` folder
there, Emberfall asks which of the two games to play.

Emberfall changes none of the original game's files. Before it saves over a
hero that another program saved, it keeps a copy (`single_0.sv.bak`).

Windows may warn about an unknown program, as `Emberfall.exe` isn't signed.

**Updates:** at start, Emberfall asks GitHub once whether a newer release is
out, and if so the main menu says so in its lower left corner. Nothing is
downloaded or installed by itself, and nothing about you is sent. To turn the
check off, write `no_update_check: true,` into `settings.ron`.

# How Emberfall Was Made

**Our own code.** No code was copied from Blizzard's game or from any other
project.

**Facts from public sources.** To make the game behave like the original we
used facts about it: numbers such as monster and item values, the game's
rules, and file names. They come from **Jarulf's Guide to Diablo and
Hellfire** and from **DevilutionX**, which was only read as a reference. For
each topic, a short description was first written in our own words (in
[docs/mechanics/](docs/mechanics/)), and our own code was written from that.
No DevilutionX code or text is in Emberfall.

**The game's content stays yours.** Pictures, sounds, music, movies and the
words people say are read at runtime from your own copy, never copied into
this project or shared.

# AI Use

Emberfall was written with the help of an AI coding assistant (Claude Code, by
Anthropic). The project's owner led the work and checked every step: they
decided what to build, reviewed the changes, and asked for fixes until each
one was right.

**Done by hand:** the configuration, and everything else the AI couldn't do,
was set up and solved by the owner.

**Tested properly:** every change had to pass formatting, the linter (with
warnings counted as errors) and the full automated test suite of over 600
tests before it was saved. On top of that, the owner played and tested every
change in the game themselves.

The AI also worked under fixed rules: no game files in the repository, no
copied code or text from any other project, and small, described steps. The
design decisions are written down in [ENGINE.md](ENGINE.md).

# Free, and How to Support It

Emberfall is a free, non-commercial hobby project, and **it must never be
sold**. Everyone gets the same game: there are no paid features and no early
versions for money.

If you like it and want to support its author, you can do that here:

**<https://ko-fi.com/burek025>**

It is completely optional, and you get nothing extra for it. A donation is a
gift to the author, not a payment for the game or for anything in it. This is
the only donation page: anyone else asking for money for Emberfall is not
connected to it.

# The Only Real Source

This repository is the only official place for Emberfall:
**<https://github.com/jrk025/Emberfall>**

Copies from anywhere else may be changed or unsafe.

# Building from Source

1. Install Rust from <https://rustup.rs>.
2. Build it: `cargo build --release --bin emberfall`
3. Copy `target/release/emberfall.exe` into your Diablo folder.

For development, `--assets FOLDER` points the game to a Diablo folder
elsewhere, and `Emberfall.exe --help` lists all options. The checks that run
before every commit:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

# Credits

- **Blizzard Entertainment** (and Blizzard North), for Diablo;
  **Synergistic Software / Sierra**, for Hellfire
- The **DevilutionX** contributors, whose open-source project helped us
  understand how the game works. It is under its own Sustainable Use License;
  none of its code is part of Emberfall.
- **Jarulf's Guide to Diablo and Hellfire**
- The community's documentation of the MPQ, CEL and CL2 file formats
- The authors of the Rust libraries Emberfall uses (their licenses come with
  the game)

# Legal

Emberfall is a fan project. It is not made, supported, endorsed or approved by
Blizzard Entertainment, GOG, or the DevilutionX project. Diablo and Hellfire
are trademarks of Blizzard Entertainment, Inc. All of the game's art, sound,
music and text belong to Blizzard Entertainment and are not part of this
project.

If you hold rights to Diablo, Hellfire or DevilutionX and something here
concerns you, please open an issue in this repository. We will change or
remove it.

Emberfall has a license of its own, the Emberfall License: you may use, copy,
change and share it only for free and for non-commercial purposes, and it may
never be sold. See [LICENSE.md](LICENSE.md).
