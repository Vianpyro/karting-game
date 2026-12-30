#import "../template.typ": adr, validation

== ADR-0055: Light traced with rays, as an experiment <adr-0055>

*Status:* accepted on 2026-12-30, to validate. Completes #adr("0027").

=== Context

Recent graphics cards trace rays, and the owner wants the game to use them. The target PC of #adr("0019") has no such card, so the usual picture has to stay as it is, with the same speed.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [A renderer of our own for the rays], [Knows the materials of the game.], [Months of work on what Bevy already does.],
  [`bevy_solari` with DLSS], [The filter comes with it.], [NVIDIA cards only, with a licence of its own.],
  [`bevy_solari` with our own filter], [Free, for every card that traces rays.], [A filter to maintain. Bevy calls Solari experimental.],
  [A separate download], [Nothing changes for the others.], [Two games to build, to test and to explain.],
  [Loaded when the game opens, if it was chosen], [One download. Nothing changes for the others.], [The game has to restart once.],
)

=== Decision

"Ray tracing, experimental" is a third choice for the picture, next to real materials and plain colours. It is only offered by a graphics card that has what Solari needs, and never on a Mac, where nobody has tried it. Every release contains it.

The rays are loaded when the game opens, only if the player had chosen them. Otherwise the menu says that they come once the game restarts. They light a race when a single view fills the screen. With more views the race is drawn as usual, because Solari ignores the limits of a view.

Everything visible gets a twin in the materials of Bevy, which only the traced view sees. Our filter gathers the light of several pictures and of neighbouring pixels. The headlights, the sparks and the flames are computed exactly, outside of the filter, since they move too fast for it. The rays light 60 % of each side of the screen, and the last step rebuilds the full size.

=== Consequences

- A race at 2560 × 1440 takes about 10.5 ms per picture by night on an RTX 3070 Ti.
- Karts that should be seen through stay solid, and the shadows near the karts have a light grain by night.
- The looks have a second set of lamps to keep in step. The lighting planned for modest PCs should describe them once for both.
- An update of Bevy can break this picture alone. The usual one does not depend on it.

#validation("V-0055")[
  A race with rays has no trails behind the karts and stays above 60 pictures per second at 2560 × 1440 on an RTX 3070 Ti. Without rays, the times of #adr("0019") do not change.
]
