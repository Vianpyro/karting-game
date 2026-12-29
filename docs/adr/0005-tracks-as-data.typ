#import "../template.typ": adr, validation

== ADR-0005: Tracks are data, sampled in one place <adr-0005>

*Status:* proposed. Amended by #adr("0040") on what a track file holds.

=== Context

The first track is set among toys in a house. The themes of the next three are still open, so nothing about a house may reach the game rules. The simulation needs the shape of the road, bots need a line to follow, and Blender needs the same shape to model it. If each computes the curve its own way, karts will float above the road or hit invisible edges.

=== Options considered

#table(
  columns: (3.6cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Collide with the exported mesh], [What is seen is what is hit.], [Game rules depend on art; a mesh has no notion of progress along the lap.],
  [Curve computed in Rust and again in Python], [No exchange file.], [Two implementations to keep identical.],
  [Track file, sampled by Rust, read by Blender], [One implementation; validation before any modelling.], [One extra build step.],
)

=== Decision

A track is a TOML file listing a closed centreline with its width, height, banking and surface, plus item boxes, boost pads, tunnels, walls and a theme name. The start grid is computed from the start line. `crates/track` parses it into a validated `Track` and is the only code that samples the curve. A command writes the samples to JSON for the Blender scripts.

A `Track` that exists is valid. Parsing rejects a road that touches itself, a turn tighter than its width allows, a slope too steep, a road too narrow for a grid of ten, and an item box off the road.

The position of a kart along the lap is searched near its previous position. A road that passes over itself on a bridge is therefore not ambiguous, and driving backwards or cutting across cannot earn a lap.

=== Consequences

- Adding a track means adding a data file and a scenery script, with no change to the rules.
- A track is one loop. Forked roads need a new ADR, because they change what progress means.

#validation("V-0005")[
  Property tests hold on every track in the repository. A bot finishes three laps on each, and each sample exported to Blender lies within 1 mm of the point the simulation uses.
]
