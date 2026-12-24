#import "../template.typ": adr, validation

== ADR-0014: 360 frames per second without lowering quality <adr-0014>

*Status:* accepted on 2026-12-24, to validate. Supersedes two parts of #adr("0007"), the lowering of the resolution and the disc shadows.

=== Context

On a PC, the owner wants 360 frames per second, or 2.78 ms per frame, and refuses any saving that can be seen. The spike of #adr("0007") was run again at 2560 × 1440 with one frame queued, as in a window:

#table(
  columns: (1fr, 3cm, 3cm),
  stroke: 0.5pt,
  [*Case*], [*Median*], [*99th centile*],
  [1 view], [1.5 ms], [2.5 ms],
  [2 views, split screen], [1.9 ms], [3.1 ms],
)

That scene has no game logic, sound or network, and its models are simpler than the final ones.

=== Options considered

#table(
  columns: (3.4cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Lower resolution or detail under load], [Holds the rate anywhere.], [Visible, so refused.],
  [Generated frames or upscaling], [High figures.], [Artefacts, and more delay with generated frames.],
  [Same picture for less work], [Nothing is lost.], [Each saving has to be found and proved.],
)

=== Decision

#table(
  columns: (1fr, 4.4cm),
  stroke: 0.5pt,
  [*Station, on the reference machine*], [*99th centile of frame time*],
  [1 view, 2560 × 1440], [2.78 ms (360 per second)],
  [2 views, 2560 × 1440], [2.78 ms (360 per second)],
  [3 to 10 views, 3840 × 2160], [The refresh interval of the television],
)

The picture is always drawn at the resolution of the screen, with the same models, light and effects whatever the load or the number of players. An optimisation is accepted when its picture cannot be told from the reference one. That is measured by an image comparison in the tests, and judged by eye when a model or a light changes.

Savings are sought where the picture does not change. They include merging fixed scenery into large meshes, skipping what is hidden, sharing work between views, drawing the simulation's state without copying it, and keeping network and sound off the frame's path.

Karts cast real shadows. The shadow of the karts is drawn once per frame and used by every view, while the light of the scenery remains baked, which keeps its indirect light.

=== Consequences

- Ten views in 4K at 360 frames per second are out of reach, since they take 10.9 ms, and a television could not show them.
- A screen slower than 360 Hz gains only a shorter delay. The owner's fastest screen runs at 240 Hz, so the player can cap the rate to the screen.
- The simulation runs 120 times per second (#adr("0002")) and the picture interpolates, so frame rate never changes a race.

#validation("V-0014")[
  The spike is extended with shared kart shadows and the detailed models, and meets the table above. The real game is measured at each milestone on the reference machine, and a loss of more than 5 % stops the milestone.
]
