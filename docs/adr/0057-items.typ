#import "../template.typ": adr, validation

== ADR-0057: Items follow from the state of the race <adr-0057>

*Status:* accepted on 2026-12-30, to validate. Amends #adr("0011").

=== Context

The tracks have had boxes since the first one, with nothing in them. The owner asked for three simple items to begin with: the wind-up key, the brick and the soap bubble. A room chooses whether it plays with them, and they are there by default.

#adr("0011") said that only the server announces hits and draws. A station would then learn what its player got, or that a brick hit them, one round trip after everyone else.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [The server announces draws and hits], [Nobody can know a draw before it happens.], [A round trip before each effect, and new messages that can be lost.],
  [Draws and hits are part of the simulation], [Predicted and corrected like the rest. Replays and bots have nothing more to learn.], [A modified game can read a draw a second early.],
  [A brick is a body with its own physics], [It can bounce and be pushed.], [Ten more bodies in each state and each replayed tick.],
  [A brick is a place on the road], [A few bytes, and it follows the turns.], [It never bounces.],
)

=== Decision

Draws and hits belong to `sim`. A draw depends on the tick, on the kart, on the order of the grid and on the rank, which every station knows. When a station is wrong about one of them, the next state of the server corrects it like any other error.

A brick is a spot of the road, an offset and the tick at which it lands. Before that tick it flies above the road. Each kart keeps the last brick it threw, so that the state of ten karts still fits in one datagram, and throwing another one takes the first away. A brick spares the kart that threw it for two seconds. A kart that meets one spins for a second and cannot be hit again during the next two.

Without items the race has no boxes in its state, and its fingerprint is the same as before. The choice belongs to the room, next to who decides in it. Recordings and tapes keep it, and those made earlier are played without items.

Bots use items from what they see, without any memory, and steer around the bricks.

=== Consequences

- The version of the rooms goes up, so the server and the games have to be updated together.
- The sounds and the pictures of items are worked out from the difference between two states.
- The items that chase or roll will need more than a spot of the road.

#validation("V-0057")[
  Ten players over the Internet see no item change after it is drawn, and no kart that starts to spin then drives on. The race stays fun for whoever is first, and whoever is last still gets presents.
]
