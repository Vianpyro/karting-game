#import "../template.typ": adr, validation

== ADR-0017: Recorded races <adr-0017>

*Status:* accepted on 2026-12-24.

=== Context

A bug seen while playing has to become a test (#adr("0002")), and the quality gates compare races by the hash of their state (#adr("0016")). Tuning the driving also asks to go back a few seconds and try the same turn again. All three need the same thing: the inputs of a race, and a way to run them again.

=== Options considered

#table(
  columns: (3.4cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Save the state at every tick], [Going back is immediate.], [About 120 copies of the race per second, and a file tied to the layout of the state.],
  [Save the inputs only], [Small, and proves that the simulation is deterministic.], [Going back means running the race again from its start.],
  [Save the inputs, and keep a copy of the state each second in memory], [Small files, and any tick is at most 119 ticks away from a copy.], [Two forms of the same race to keep in agreement.],
)

=== Decision

`crates/replay` holds a recording, which is made of the track file, the size of the grid, the tuning and the inputs of each tick. It also holds the timeline that plays it, with a copy of the race kept in memory each second.

A change made by hand, such as another tuning or a kart put elsewhere, is part of the recording. Without it, the replay of a race altered during a test would diverge.

The file contains a fingerprint of the state for each second. Opening it runs the race again and reports the first second that differs. The result is only guaranteed for one build on one machine, as #adr("0002") states, so a file from another version may open with that report.

A recording stops growing after 30 minutes. The race goes on without it.

=== Consequences

- The decoder reads files sent by other people. It allocates for the bytes that are present, whatever size the file announces, and has a fuzz target.
- The format carries a version number. Roads that split will change how a place on the track is written, and will take the next number.
- The track is stored whole, so a recording still opens after the track file has changed.
