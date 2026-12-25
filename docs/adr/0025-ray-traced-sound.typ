#import "../template.typ": adr, validation

== ADR-0025: Rays find what the scenery does to sound <adr-0025>

*Status:* accepted on 2026-12-25, to validate.

=== Context

The sounds of #adr("0024") ignore the scenery. A kart behind a wall is as clear as one in the open, and a tunnel sounds like a field. Players will build their own tracks, so nobody can be asked to mark the rooms of each one by hand.

The reference is #link("https://www.youtube.com/watch?v=u6EuAUjq92k")[_A First Look At Raytraced Audio_], by Vercidium. It sends rays from the listener through a grid of voxels, on threads of the processor. They tell how muffled a sound is, how strong and how late the echo is, where the outside is, and how thick the walls are. Rays sent from a source also draw dots where they land, which shows the sound to deaf players.

A prototype in `spikes/sound` sent 96 rays with three bounces from a kart. This took about 50 µs in the scenery of the house track, and 500 µs with 152 more blocks. The echo went from about 10 % in the open to 70 % under a covered passage.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Rooms marked on each track], [Almost free to compute.], [Work for every author of a track, and sudden changes at the edge of a room.],
  [Rays against the triangles that are drawn], [Nothing else to describe.], [Costs more with each detail of a model, most of which no ear can tell.],
  [Rays against a grid of voxels, as in the reference], [The cost does not depend on the number of objects.], [A long track in fine voxels takes memory, and thin walls disappear in coarse ones.],
  [Rays against the boxes that the scenery is made of], [Exact for walls of any thickness, and small. The prototype did this.], [The cost grows with the number of boxes, which then need a tree to search.],
)

=== Decision

Rays are traced against boxes. The scenery is described once as solid shapes, from which both the picture and the sound are made, so that they cannot disagree. The road is one of these shapes, since it hides a kart that drives below. When tracks are built from blocks, each block carries its boxes.

The tracing is in `crates/sound`, on a thread of its own. It receives the positions of the views and of the karts, and gives its latest answer to the mixer, which moves towards it smoothly. A late answer leaves the previous one in place and delays neither the picture nor the samples.

For each view, the rays give:
- the echo on the left and on the right, with its delay
- how closed the place is, which sets how long a sound lingers
- the direction of the open air, for the sounds of the surroundings
- for each kart, how much gets through, from the rays that go around the obstacle and the thickness of those that cross it.

Displaying sounds for deaf and hard-of-hearing players is the next piece of work, on the same shapes. Rays leave the kart that is heard, and marks appear where they land. The size of a mark tells how loud the sound is, and its shape tells which sound it is, with colour only as a help. Each view shows what its own player would hear, and the setting belongs to that player. That work gets its own decision, once mock-ups have been tried on ten views.

=== Consequences

- `scenery.rs` has to separate the shapes from their drawing before anything else.
- Nothing here reaches `sim`, so a player without sound or without rays drives the same race.
- With several views on one pair of speakers, each view keeps its echo on its own side of the screen.
- A display of sounds may reveal a kart behind a wall. Hearing it already does.

#validation("V-0025")[
  Tests place a kart behind a thin wall, a thick wall and an open door, and compare what gets through. Others compare the echo in the open and under a cover. The cost is measured with ten views on the largest track and on the target PC of #adr("0019"), whose frame times must not change. The owner compares races with and without rays.
]
