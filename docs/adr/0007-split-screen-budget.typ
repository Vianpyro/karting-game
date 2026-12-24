#import "../template.typ": adr, arch, validation

== ADR-0007: Split screen and its render budget <adr-0007>

*Status:* accepted and validated on 2026-12-24. #adr("0014") supersedes the lowering of the resolution and the disc shadows.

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

- A race has a budget of 300 000 triangles and 1 400 mesh instances, karts and effects included. This is what the spike measured.
- Text in a view is sized for the ten-player layout first.

#validation("V-0007")[
  A throwaway scene at the budget above, with ten moving karts, runs for 60 s in 4K on the reference machine. The 99th percentile frame time stays under 16.6 ms, with six views at full resolution and with ten views at 75 % or more of it. If it fails, the scene budget is halved, then the resolution of ten views may go down to 50 %. Past that point #adr("0001") is reopened.
]

=== Result

Measured on the reference machine with `spikes/render`, Bevy 0.20.1 and 4x MSAA. The image is drawn off screen in 4K and each frame waits for the GPU. Text and the final composition are included.

#table(
  columns: (1fr, 2.4cm, 2.4cm, 2.4cm, 2.4cm),
  stroke: 0.5pt,
  [*Case*], [*Duration*], [*Median*], [*99th centile*], [*Longest*],
  [10 views, full resolution], [60 s], [10.9 ms], [12.9 ms], [16.5 ms],
  [6 views, full resolution], [60 s], [7.9 ms], [9.5 ms], [13.0 ms],
  [10 views, 75 % resolution], [10 s], [9.5 ms], [11.3 ms], [13.5 ms],
  [10 views, shadow maps], [10 s], [13.2 ms], [16.3 ms], [18.6 ms],
)

Ten views hold 60 frames per second without lowering the resolution. Lowering it to 75 % saves only 1.6 ms, because about half of the frame is processor work that grows with the number of views and instances. The number of instances is therefore the first thing to reduce if a track is too slow. Shadow maps leave no margin, which confirms their exclusion.

The spike does not cover the output to a real television, the simulation, bots or sound. The benchmark is repeated with the real game at each milestone.
