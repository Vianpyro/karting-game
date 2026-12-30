#import "../template.typ": adr, validation

== ADR-0054: The draw is a light that jumps over the votes <adr-0054>

*Status:* accepted on 2026-12-30, to validate.

=== Context

The room draws one vote among all, then the race starts three seconds later (#adr("0045")). The menu only counted these seconds down and moved to the drawn track at once. Players did not see that a track with three votes had three times the odds of another one, nor whose vote had won.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [A wheel with a share for each track], [Everyone knows it.], [One more screen, over the votes it is about.],
  [A light on the badges of the band], [The votes are there already, and each one is seen as a chance.], [Tracks of another page of the band are not seen.],
  [Only the name of the winner], [Nothing to draw.], [The odds stay hidden.],
)

=== Decision

The badge under the light grows and gets a red edge. The light goes over the votes in the order of the band, at least fourteen times, slower and slower, and stops after two seconds on the vote that the room drew. The tile then says the name of the track and the number of the player, and the large preview goes to that track. Without any vote the light goes over the tracks, in a frame.

The game draws nothing itself: the path of the light is made backwards from the winner that the room gave. A station that hears of the draw late joins the light where the others have it. With still previews in the settings the winner is told at once.

Nobody can change the race during these three seconds. The game now refuses it with a sound, where it showed a vote that the room had already refused. The size of the grid and the races of the album are hidden meanwhile, which leaves their room to the winner.

The set of the drawn track is prepared from the start of the draw, not from the end of the light, so slow computers keep the whole three seconds.

=== Consequences

- A preview in 3D that was playing goes back to its outline when another track is drawn, since only one set is kept.
- With more tracks than the band holds, the light is not seen while it is on another page. The page turns to the winner when it stops.
- No message changes. The number of the drawn vote was already in the view of the room.

#validation("V-0054")[
  On an evening with several players, they look at the light together, and nobody asks why this track was taken.
]
