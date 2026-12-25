#import "../template.typ": adr, validation

== ADR-0019: 360 frames per second on a modest PC <adr-0019>

*Status:* proposed on 2026-12-24, to validate. Adds a second PC to the frame rates of #adr("0014").

=== Context

#adr("0014") sets 360 frames per second at 2560 × 1440 on the reference machine, which has eight cores and a GeForce RTX 3070 Ti. The owner wants that rate on a much smaller PC:

#table(
  columns: (3.4cm, 1fr),
  stroke: 0.5pt,
  [*Part*], [*Target PC*],
  [Computer], [The laptop of the owner, an Acer Nitro AN515-51],
  [Processor], [Intel Core i7-7700HQ, 4 cores],
  [Memory], [8 GB, shared with the system. The laptop has 16 GB, limited to 8 for the validation],
  [Graphics card], [GeForce GTX 1050 Ti Mobile, 4 GB, near the bottom of the DirectX 12 range],
  [Picture], [2560 × 1440, drawn off screen for the measurements],
)

On the reference machine, the spike of #adr("0014") takes 1.5 ms per frame for one view and 1.9 ms for two at the median, and 2.5 ms and 3.1 ms at the 99th centile. A frame at 360 per second lasts 2.78 ms.

The game itself, with the grey house track and no final model, was measured on that laptop on 2026-12-24 for 60 s, with its 16 GB. The case with 2 views ran just after the one with 1 view, on a warm machine:

#table(
  columns: (1fr, 2.6cm, 2.6cm, 4.2cm),
  stroke: 0.5pt,
  [*Case*], [*Median*], [*99th centile*], [*Median to divide by*],
  [1 view], [10.64 ms], [11.44 ms], [3.8 for 360 per second],
  [2 views, split screen], [14.87 ms], [16.19 ms], [5.4 for 360 per second],
  [1 view at 640 × 360, cold], [5.06 ms], [6.64 ms], [],
  [1 view at 640 × 360, warm], [5.07 ms], [11.23 ms], [],
)

Between the two sizes, 16 times fewer pixels save 5.6 ms. If the cost of the pixels is proportional to their number, they take about 5.9 ms of the frame at 2560 × 1440, and about 4.7 ms do not depend on them. Both parts have to shrink, since the second alone exceeds 2.78 ms.

These runs wait for the graphics card at the end of each frame, so the work of the processor and of the card add up. The figures of #adr("0014") let one frame queue, as in a window, where part of that work overlaps. The laptop is therefore likely to do better in a window, by an amount still to measure.

That build draws two real-time shadow maps for each view, which #adr("0014") replaces with baked light and one shadow of the karts shared by every view. How much this saves on the laptop is not known yet.

=== Options considered

#table(
  columns: (3.4cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Keep the reference machine], [Can be measured today.], [Says nothing about the PCs of most players.],
  [Target PC, picture lowered to fit], [The rate is easier to reach.], [Visible, so refused by #adr("0014").],
  [Target PC, one picture designed for it], [Same picture for everyone, and margin on faster PCs.], [Limits the models, light and effects from the start.],
)

=== Decision

On the target PC, at 2560 × 1440 with one or two views:

#table(
  columns: (1fr, 3.6cm, 3.6cm),
  stroke: 0.5pt,
  [*Track*], [*Median*], [*99th centile*],
  [Ordinary], [2.78 ms (360 per second)], [4.17 ms (240 per second)],
  [With more detail], [No separate limit], [4.17 ms (240 per second)],
)

Brief drops and detailed tracks may therefore go down to 240 frames per second. The table of #adr("0014") still applies to the reference machine.

The picture stays the same on every PC. Its cost is therefore set by the target PC, and a model, light or effect that does not fit there is redesigned for everyone.

=== Consequences

- The final models wait until the spike meets the table on the target PC, because that sets their budget. The 300 000 triangles and 1 400 instances of #adr("0007") were measured on the reference machine and are no longer a safe limit for one and two views.
- Memory becomes a limit to measure, on the graphics card as well as in the system.
- Two views at 360 frames per second are the hardest case of the table. The owner confirms that rate, or lowers it to 240, before this decision is accepted.

#validation("V-0019")[
  The spike of V-0014, then the game at each milestone, run on the target PC for 60 s, already warm, limited to 8 GB and with one frame queued, at 2560 × 1440 with one and two views. The frame times meet the table above, and neither memory overflows. If the spike fails, the owner chooses between a simpler picture, a lower rate and a faster card before any final model is made.
]
