#import "../template.typ": adr, validation

== ADR-0043: Jumps, walls that stop karts, and stages <adr-0043>

*Status:* accepted and validated on 2026-12-29, landings changed on 2026-12-30. Completes #adr("0040").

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

A jump is a piece of one or two cells without road, and nothing lies on it. The road before it keeps climbing up to its edge, and the road after it starts with its own slope. It needs 80 m of road before it. A kart that is lost at the jump, or anywhere in those 80 m, starts again at their beginning. That is what it takes from rest to reach the top speed of automatic acceleration, whatever the jump.

The wheels in front leave the edge first, so a kart dives and rolls over on landing if nothing is done. With automatic acceleration, it leans by itself towards the slope of the missing road, and goes on doing so while it bounces during the next 80 m.

Every take-off follows the same rule with both ways to accelerate, whether it comes from a jump, a bump, a crest or a fall. The air slows down a kart that turns. Once a wheel touches the ground, the kart is landing until it rests on all of them. Meanwhile its rolling and diving are slowed down, and it leans towards the road if it was less than 45° away from it. Beyond that nothing helps, and it rolls over. Nothing else changes, so a tall kart still tips in a turn with a boost. The brake in the air stops a kart faster, which can save a bad take-off.

Until 2026-12-30, a driver with manual acceleration had to balance the kart with the brake. Without braking, 292 of 300 jumps of the stairs taken between 24 and 40 m/s ended upside down. Two do now.

Walls and the sides of tunnels follow the side of the road, however wide it is. They stop karts on both sides, however thin they are and however fast karts go: the centre of gravity of a kart never goes through the middle of a wall, and tells the side where the kart comes out. A kart bounces off them at the height of its weight, so that it does not tip, and loses speed along them in proportion to the shock. One that faces a wall is turned along it, since it could otherwise stay there for ever. While it settles beside a wall, it is held level, or its wheels would push its bottom towards the wall and roll it over.

A lap whose last piece does not end where the first one starts is a stage. Its start line is 40 m after the beginning of the road and its finish 80 m before the end, since a finished kart coasts and the fastest ones need that much to stop. The way between the two is cut in three equal parts that count as laps.

=== Consequences

- At 25 m/s and with the gravity of the game, a jump of one cell needs a ramp and a landing at least one level lower, or a boost. A jump of two cells needs a ramp, a boost, and a landing eight levels lower. The file format does not check this: only a race between bots tells whether a track can be finished.
- Manual acceleration (#adr("0044")) takes karts to jumps at more than 40 m/s, from which they fly 50 m past the edge. A landing needs three pieces downhill and two flat ones before the next turn. On a flat road, a kart lost a third of its speed.
- The jumps of the stairs take 21 to 23 m/s. After a whole run-up, a kart leaves them at 24.4 m/s with automatic acceleration and at 25 or more by hand. With half of the run-up it barely makes it, and with a quarter it falls.
- Bots slow down before crests, but not before jumps. During the run-up they drive at full speed and change lanes slowly, since braking to go back to their line made them fall. They brake in the air only when their kart turns too fast.
- The walls of the house now stop karts. Its lap times with bots do not change.
- The version of the rooms and the format of the recordings go up, since the same inputs lead elsewhere.
- A lap that was left open by mistake is no longer an error. It is a stage, and is refused only when it is shorter than 140 m or touches itself.
- "The stairs" is a stage with three jumps, open to players since the owner drove it.

#validation("V-0043")[
  The owner drives the stairs in both modes of acceleration and the walls of the house, and finds that they feel right. Bots miss less than one jump in a hundred. No kart is caught or rolled over by a wall, at any angle and speed.
]
