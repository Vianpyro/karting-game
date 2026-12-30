#import "../template.typ": adr, validation

== ADR-0056: Tracks have storeys, and tunnels are things of the house <adr-0056>

*Status:* accepted on 2026-12-30, to validate. Completes #adr("0050").

=== Context

The house has a room and tells a story, but the roller coaster and the stairs only had paint. The owner accepted a story for each: a funfair in a bedroom, around the desk, and toys that flee down a staircase at night. Two things were missing. The stairs had no steps to go down, and a carton was the only tunnel, which suits a day of moving but neither of these places.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Steps as rows of objects], [Nothing new in the file.], [Hundreds of objects, and nothing can stand on them.],
  [Storeys described by the file], [A flight of stairs is one entry, and objects and piles stand on it.], [One more thing to check.],
  [The steps of a real house], [The right size.], [Too steep for a road.],
  [A tunnel for each theme], [Nothing to write in the file.], [A track cannot mix them.],
  [Each covered piece names its tunnel], [The author chooses.], [Two more words in the file.],
)

=== Decision

A storey is a landing or a flight of stairs. It is solid down to the floor, with a carpet, and banisters on the sides that ask for one. Its steps are lower and deeper than real ones. It must touch no road and stay in the room, and a track has at most 32 of them. Objects and piles stand on it. Karts never touch it.

A covered piece is a carton, a shoe box painted as a ghost train or a cupboard. All three have the same inside, so the choice does not change how a kart drives.

Piles can also be made of board games. The objects gain the furniture of a bedroom, the stalls of a funfair and what the toys flee with: there are 31 kinds in all.

=== Consequences

- The roller coaster and the stairs each have their room. A test refuses two objects that mirror each other on any of the three tracks.
- The formats of the recordings and of the tapes go up, since older games cannot read these tracks. Tapes of the earlier formats are still read.
- The version of the rooms stays, since the roads, the walls and the grids are the same as before.

#validation("V-0056")[
  The owner finds both tracks rich and coherent once driven, in the light and in the dark theme, and sees no void around them. On the target PC, a race on each keeps the frame rate of ADR-0019.
]
