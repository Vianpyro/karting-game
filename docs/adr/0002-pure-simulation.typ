#import "../template.typ": adr, validation

== ADR-0002: Pure simulation at a fixed step <adr-0002>

*Status:* proposed.

=== Context

Arcade karts slide, boost and recover in ways a realistic vehicle model fights against. Balancing them takes many small changes, each of which can break another case. The frame rate can also drop, and the result of a race must not depend on it.

=== Options considered

#table(
  columns: (3.4cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [General physics engine (Avian, Rapier)], [Collisions and stacking for free.], [Kart feel is obtained by working against the solver; the race depends on the engine's internals and on its upgrades.],
  [Kart model written for the game], [Every rule is explicit and tunable; no engine dependency; quick to test.], [Collision response has to be written, for spheres and track edges.],
)

=== Decision

`crates/sim` holds the whole race and has no dependency on Bevy, on the network or on a clock. It exposes one operation, which advances a race by one tick from one input per kart and returns the events of that tick.

The step is 1/120 s, so that a picture drawn 360 times per second (#adr("0014")) is never far behind the state. The renderer interpolates between the last two states. All randomness comes from a seed stored in the race. Karts are spheres for collisions, and the ground and edges come from the sampled track (#adr("0005")).

A race is therefore reproduced from its track, its seed and its inputs. This holds for a given build on a given machine. Identical results across processors are not promised, because nothing needs them.

=== Consequences

- The same crate runs in the server and in each station, which replays recent ticks to correct its prediction (#adr("0011")).
- A bug seen in play becomes a test by saving the inputs of that race.
- Bots can race thousands of laps in tests with no window.
- Loose objects that tumble are visual effects in the host and cannot affect karts.

#validation("V-0002")[
  Replaying a recorded ten-kart race gives the same state hash at every tick. One tick with ten karts takes less than 15 µs on the reference machine.
]
