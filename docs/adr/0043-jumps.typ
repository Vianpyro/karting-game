#import "../template.typ": adr, validation

== ADR-0043: Jumps, walls that stop karts, and stages <adr-0043>

*Status:* accepted on 2026-12-29, to validate. Completes #adr("0040").

=== Context

The owner wants the pieces of #adr("0040") to include jumps, walls that karts hit, and tracks that finish elsewhere than they start. Until now a wall was only drawn and heard: a kart that left the verge went through it and fell. Every part of the game assumed that a lap closes.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [A jump as a piece without road], [The place of a kart, the ranking and the cameras follow the missing road as they follow any other.], [Its length is a whole number of cells.],
  [A jump as a gap between two roads], [Any length, any direction.], [A track is no longer one road, and the place of a kart in the air has to be guessed.],
  [Walls as solids that a kart meets anywhere], [Toys could stop karts too.], [A search among all the solids for each corner of each kart.],
  [Walls that belong to a road], [They are found from their own line, and cannot stand in the way.], [Toys still let karts through.],
  [A stage with its own count of progress], [Any number of parts.], [Laps are read by the display, the sounds, the ranking and the messages, which would all need two cases.],
  [A stage in as many parts as a race has laps], [Nothing that reads laps changes.], [The display says lap where it is a part.],
)

=== Decision

A jump is a piece of one or two cells without road, and nothing lies on it. The road before it keeps climbing up to its edge, and the road after it starts with its own slope. It needs 40 m of road before it. A kart that misses it starts again there, not at the edge.

Over a jump, a kart leans towards the slope of the missing road, and goes on doing so while it bounces during the next 80 m. The wheels in front leave the edge first, and a kart that was left alone dived and rolled over on landing.

Walls and the sides of tunnels stop karts on both sides. A kart bounces off them at the height of its weight, so that it does not tip, and loses speed along them in proportion to the shock. One that faces a wall is turned along it, since it could otherwise stay there for ever.

A lap whose last piece does not end where the first one starts is a stage. Its start line is 40 m after the beginning of the road and its finish 80 m before the end, since a finished kart coasts and the fastest ones need that much to stop. The way between the two is cut in three equal parts that count as laps.

=== Consequences

- At 25 m/s and with the gravity of the game, a jump of one cell needs a ramp and a landing at least one level lower, or a boost. A jump of two cells needs a ramp, a boost, and a landing eight levels lower. The file format does not check this: only a race between bots tells whether a track can be finished.
- Manual acceleration (#adr("0044")) takes karts to jumps at more than 40 m/s, from which they fly 50 m past the edge. A landing needs three pieces downhill and two flat ones before the next turn. On a flat road, a kart lost a third of its speed.
- Bots slow down before crests, but not before jumps.
- The walls of the house now stop karts. Its lap times with bots do not change.
- The version of the rooms and the format of the recordings go up, since the same inputs lead elsewhere.
- A lap that was left open by mistake is no longer an error. It is a stage, and is refused only when it is shorter than 140 m or touches itself.
- "The stairs" is a stage with three jumps. It stays a draft until the owner has driven it.

#validation("V-0043")[
  The owner drives the stairs and the walls of the house, and finds that they feel right. Ten bots go down the stairs without a fall. No kart stays against a wall while it accelerates.
]
