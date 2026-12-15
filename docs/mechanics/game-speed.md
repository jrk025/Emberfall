# Game speed

Diablo's game logic advances in fixed steps called **ticks**: **20 per
second** (one every 50 ms). Every speed in the game data — walking, attack
animations, missile flight, regeneration — is measured in ticks, so the tick
rate *is* the game's speed. (Multiplayer "fast" options in later versions
changed it; the original single-player game always uses 20.)

Drawing is separate from logic in our engine: the screen is redrawn as often
as the display allows (60, 120, 144 Hz...). Between two ticks, positions are
**interpolated**: if a monster moved from A to B during the last tick and we
are 40% of the way to the next tick, it's drawn at 40% from A to B. This
looks smooth without changing any game timing. The cost is that what's on
screen lags the logic by up to one tick (50 ms) — the same lag the original
had, since it only showed new positions once per tick.

If the computer stalls (e.g. the window is dragged), the clock doesn't try
to catch up with hundreds of ticks at once: at most a few ticks run per
frame and the rest of the backlog is dropped, so the game slows down briefly
instead of freezing.

## Sources

* DevilutionX 1.5.5 `Source/diablo.cpp`: `gnTickDelay = 50` (ms per tick);
  `Source/options.cpp`: default "Speed" (ticks per second) = 20.
* Jarulf's Guide to Diablo and Hellfire gives all durations in frames of
  1/20 s.
