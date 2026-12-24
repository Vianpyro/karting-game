#import "../template.typ": adr, arch, validation

== ADR-0007: Split screen and its render budget <adr-0007>

*Status:* accepted on 2026-12-24, to validate.

=== Context

Each player follows their kart on the television. On a 65-inch screen, ten players get about 36 cm of width each. The number of pixels is that of a single 4K image, but the scene is culled and submitted once per view, so ten views multiply that part of the work by ten. No published measurement of Bevy in this situation was found.

=== Options considered

#table(
  columns: (3cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [One view per player], [Closest to the game people know; everyone watches the television.], [Small views at ten; cost grows with players.],
  [One shared camera], [One view to draw; large picture.], [Players who fall behind leave the frame.],
  [A view on each phone], [No limit on players.], [Nobody watches the television; thumbs cover the picture.],
)

=== Decision

One view per player, laid out by the table in #arch("views")[Views] of the architecture. Bots have no view.

The target is 60 frames per second. When a frame runs late, the resolution of the 3D views goes down, and text stays at full resolution. Scenery light is baked (#adr("0006")) and karts have a simple disc shadow. Real-time shadow maps are excluded because their cascades are fitted to each camera, so they would be drawn once per view.

=== Consequences

- Each track has a budget of 300 000 triangles in total and 200 draw batches per view. Both figures are hypotheses that the spike corrects.
- Text in a view is sized for the ten-player layout first.

#validation("V-0007")[
  A throwaway scene at the budget above, with ten moving karts, runs for 60 s in 4K on the reference machine. The 99th percentile frame time stays under 16.6 ms, with six views at full resolution and with ten views at 75 % or more of it. If it fails, the scene budget is halved, then the resolution of ten views may go down to 50 %. Past that point #adr("0001") is reopened.
]
