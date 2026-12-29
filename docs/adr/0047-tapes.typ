#import "../template.typ": adr, validation

== ADR-0047: Players see their races again <adr-0047>

*Status:* accepted on 2026-12-29, to validate.

=== Context

The owner wants players to see their own races again. The last twenty stay by themselves, a player can keep one for good, and a kept race must still play after an update of the game.

`replay` already has recordings, which hold the inputs of every kart and simulate the race again. They give another race as soon as the driving changes, so each format of theirs is refused by the next version. A race over the network has none, because a station does not know the inputs of everyone.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Play recordings again], [A few kilobytes. Already there.], [Lost at each change of the driving. Nothing for online races.],
  [Keep the driving of every version], [Small files, exact.], [Old code to carry for ever.],
  [Keep what the race looked like], [Nothing is simulated, so any version shows the same race. Works online.], [Files of a few megabytes.],
)

=== Decision

A `Tape` keeps the state of every kart twenty times per second, with what each driver asked, and the events of each tick. Between two states the karts go straight. Shocks and returns to the road are sudden, so the exact states around every event are kept as well.

The file holds the track itself, because the one of the game may change. It starts with a label, the date and the result, which the menu reads without the rest.

*Every format of a tape that was released is read for ever.* `crates/replay/tests/tapes` holds a file of each, and a test plays it. Recordings keep their own rule and remain a tool for development.

Races are files in the data folder of the player, in `recent` or in `kept`. A race goes to `recent` when a player of the computer has finished it, and the oldest leave beyond twenty. Keeping a race moves its file.

A race that is seen again is a third activity of `Driving`, beside the race of a room and the workshop. The cameras of #adr("0042") film it. The players' own controls act on it, so no key is added and phones work too.

=== Consequences

- Six karts take about 0.7 MB per minute. Twenty races of four minutes take less than 100 MB.
- The game never deletes a kept race. A player who wants the room back lets it go in the menu.
- A new event of the simulation needs a number in the tape. An old game refuses the file of a newer format.
- A tape proves nothing about who drove, since anyone can write one. A ranking will need the inputs.

#validation("V-0047")[
  Races kept with this version still play after three releases, one of which changes the driving.
]
