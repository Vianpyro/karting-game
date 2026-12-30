#import "../template.typ": adr, validation

== ADR-0011: Prediction and correction <adr-0011>

*Status:* proposed. Hits and draws of items amended by #adr("0057").

=== Context

A round trip over the Internet takes 20 to 80 ms. If a kart only turned when the server answers, driving would feel loose. Karts also bump into each other, so predicting one's own kart alone would make every contact wrong.

=== Options considered

#table(
  columns: (3.4cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Wait for the server], [Always exact.], [The delay is felt in every turn.],
  [Predict one's own kart, show others in the past], [Simple; the usual choice in shooters.], [Contacts happen against karts drawn where they no longer are.],
  [Predict the whole race, then correct it], [Contacts look right; the pure simulation can be replayed at will.], [Other karts are sometimes corrected when their driver changes direction.],
)

=== Decision

A station simulates the whole race ahead of the server, with the real inputs of its players and the last known inputs of the others. When a state arrives from the server, the station starts again from it and replays the ticks since then.

The correction applies at once to the simulation and is spread over about 100 ms on the picture, so that karts do not jump. An error above four metres is shown at once, since a kart sliding that far would look worse. The replay is limited to 250 ms. Beyond that the station waits, and shows that its connection is poor.

Prediction lives in `crates/prediction`, without Bevy or a socket, so that whole races between stations are tested over a simulated link.

Hits, item draws and finishing are announced by the server only. A station may start an effect early, but never its result.

=== Consequences

- The simulation has to replay 30 ticks well within one frame, which excludes a heavy physics engine (#adr("0002")).
- Small differences between processors are corrected like any other error, so identical arithmetic is not needed.

#validation("V-0011")[
  With 80 ms of round trip, 10 ms of jitter and 2 % of loss added on purpose, a player's own kart is corrected by less than 10 cm in 99 % of ticks without contact. Replaying 30 ticks of ten karts takes less than 0.5 ms on the reference machine.
]
