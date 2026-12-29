#import "../template.typ": adr, validation

== ADR-0041: The number of a kart does not say where it starts <adr-0041>

*Status:* accepted on 2026-12-28, to validate.

=== Context

A kart had one number for everything: its colour, who drives it, and its place at the start. Players have the first numbers, so they always started ahead of the bots, and the host always had the best place. The owner wants players and bots mixed at random in each race.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Mix the numbers], [`Race` does not change.], [The karts of a station no longer follow each other, and the colour of a player changes at each race.],
  [Keep the numbers, and draw a place for each kart], [Colours, stations and messages keep their numbers.], [The entrants of a race carry one more value.],
  [Mix the players, with the bots behind], [Players keep an advantage on the bots.], [A player alone always starts first.],
)

=== Decision

`Grid` holds the entrant and the place of each kart. Every place is taken once, which is checked when a grid comes from a message or a file. `Race::new` puts each kart at its place, and everything else goes on using its number.

The session draws the places when a race starts, for the game at home and for the server alike. Its generator is seeded when the room opens, by the system. A test gives the seed, and gets the same races each time.

=== Consequences

- A player can start last, behind nine bots.
- The version of the rooms and the format of the recordings go up. The server has to be updated with the game, and older recordings are refused.
- A race made without a session, in a test or in the pictures of the menu, keeps the order of the numbers.

#validation("V-0041")[
  The owner plays an evening with others, and nobody finds the start unfair or looks for their kart for long.
]
