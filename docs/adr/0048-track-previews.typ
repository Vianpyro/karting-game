#import "../template.typ": adr, validation

== ADR-0048: A card shows its tracks in 3D while it is chosen <adr-0048>

*Status:* accepted on 2026-12-29, to validate. Adds the cards of the cups to the previews of #adr("0031").

=== Context

The cards of the cups only showed the outlines of their tracks. The owner wants to see the tracks in 3D while the mouse is on a card, with a fade between the two. One set exists at a time (#adr("0028")), and a set takes graphics memory and work.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Films or pictures shipped with the game], [Shown at once.], [Larger download, to make again with each change of a track or of a kart.],
  [A set for each track, all kept], [Shown at once after the first time.], [Memory grows with each track.],
  [The one set follows the chosen card], [Nothing more in memory. The race then starts on a set that is already there.], [A moment on the outline before each preview.],
)

=== Decision

The set of the menu follows the card that is chosen, with the mouse or with the keys. The outline stays until the set and its race are ready, then fades over the race in a quarter of a second. It comes back in the same way, and the set only changes after that. A fade that is interrupted goes back from where it is.

A cup with several tracks shows them in turn, for eight seconds each, in the hole of each track.

The home keeps its pictures meanwhile. They are taken again on return if the set has changed.

=== Consequences

- Whoever chooses the card that plays has no set to wait for. Whoever goes back without a choice has the former set prepared again, behind the still pictures of the home.
- Nothing plays when the settings keep the pictures still, nor while another window has the focus.

#validation("V-0048")[
  On the target PC, the time from the choice of a card to its race is measured, and the menu keeps its 60 frames per second in 99 % of frames while the set changes.
]
