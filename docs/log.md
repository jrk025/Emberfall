# The log and crashes

When something goes wrong, look here first. Code: `crates/game/src/journal.rs`
(the log), `crates/game/src/system.rs` (crashes).

## The files

They lie where our saved games are (`docs/save-format.md`), else in the folder
for temporary files. Nothing in them is sent anywhere.

| File | What |
|------|------|
| `emberfall.log` | this run, or the last one if the game is closed |
| `emberfall-last.log` | the run before |
| `emberfall-crash.log` | the last run that crashed; other runs don't touch it |

A line has the date and time, how bad it is (`INFO`, `WARN`, `ERROR`), which
part of the game says it, and the message:

    2026-12-14 15:20:36 INFO  emberfall::search: The original game: …

The log tells the versions of the game and Windows, where the original was
found, the graphics card, every saved game of the original with what became of
its hero, which areas were entered, what was saved and loaded, and everything
that couldn't be read, played or shown. It ends with "The end" if the game was
closed in the usual way. It stops at 4 MB.

In the code, use the `log` crate's `info!`, `warn!` and `error!`, not
`println!`. The same messages go to the terminal the game was started from.
Other libraries' warnings only go into the file.

## Crashes

* A mistake in our code is a panic. The log gets its message, its place, the
  thread and the way there (the functions and lines that led to it).
* A hard crash, e.g. in a graphics driver, isn't one: Windows ends the program
  at once. Just before, it calls us: the log gets Windows' error number, where
  it was, and the way there. The first lines are written without asking for
  memory, as that may be what is broken.

Either way the log is copied to `emberfall-crash.log`, and a message box says
what happened and where that file is (in a terminal it is printed instead).
Saved games are written in one step, so a crash leaves the last one whole.

The way there has names and lines only on the computer the game was built on,
as long as `target/release/emberfall.pdb` is of the same build. Elsewhere
there are few names; the place of a hard crash minus where "the program is"
then finds the function in that file.

`Emberfall.exe --crash panic` and `--crash hard` crash on purpose, to see it.
