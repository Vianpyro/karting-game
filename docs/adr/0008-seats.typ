#import "../template.typ": adr, validation

== ADR-0008: Seats, stand-ins and reconnection <adr-0008>

*Status:* proposed.

=== Context

A phone locks itself, receives a call or loses Wi-Fi in the middle of a race. People also arrive late. The host player chooses a grid larger than the number of players, and bots fill it.

=== Options considered

#table(
  columns: (3.4cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Pause for everyone], [Fair to the absent player.], [One phone stops up to nine people.],
  [Remove the kart], [Simple.], [A locked screen costs the whole cup.],
  [A bot drives until the player returns], [The race goes on; the player keeps their place.], [Bots must be able to take over from any state.],
)

=== Decision

A cup has a fixed list of seats, from one to ten. A seat owns a kart and its points, and is held by a player or by a bot. The simulation sees one input per kart and cannot tell who produced it.

When no input has arrived from a player for 500 ms, because of their device or of their station, the server lets a bot drive that kart. The first valid packet gives it back. The points stay with the seat. A device or a station proves it owns a seat with a random token received on joining.

A person who joins during a cup takes over a bot's seat, with its points, at the start of the next race. With no bot on the grid, they wait for the next cup.

The first player to join is the host player and controls the lobby. If they leave, the role goes to the player who has been present longest.

=== Consequences

- Bots receive the same information a player sees, and drive through the same input type.
- The server writes no name, token or result to disk. They disappear with the room, which closes after 10 minutes without a station.

#validation("V-0008")[
  In a test with ten seats, each player is disconnected and reconnected at random moments of a cup. Every kart finishes or is ranked, and every returning token gets its own seat back.
]
