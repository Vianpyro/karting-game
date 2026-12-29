#import "../template.typ": adr, validation

== ADR-0021: Forks leave the lap and join it again <adr-0021>

*Status:* proposed. Amended by #adr("0040") on what a track file holds.

=== Context

Some tracks have roads that split and join again, of equal length or as a shortcut (`docs/game-design.md`). ADR-0005 made a track a single loop, where the progress of a kart is its distance from the start line. With two roads between the same places, a kart ahead on one has to be compared with a kart on the other, and the search for a kart near its previous position has to know which road it is on.

=== Options considered

#table(
  columns: (3.6cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [A graph of roads], [Any shape, forks inside forks included.], [No distance is common to all roads, so ranks need a search in the graph at every tick; most graphs are not tracks.],
  [Checkpoints, with free ground between them], [The usual answer in kart games.], [Falls, bots and the side of the road all need a centreline; cutting between two points has to be forbidden by hand.],
  [One lap, and forks that borrow its distance], [Ranks, laps and the start line stay as they are.], [A fork cannot leave another fork or cross the start line.],
)

=== Decision

The lap of ADR-0005 stays the reference. A track may add up to eight forks. Each one names the distances where it leaves the lap and joins it again, and the points in between.

Every point of a fork is worth a distance along the lap, which grows from one end to the other. Karts on different roads are then compared by one number, and a shortcut gains what it saves in metres. A kart keeps its distance and the road it is on, `Way::Lap` or `Way::Fork`.

A kart changes road only where the grounds of the two overlap. There it stays on its road as long as it is on its tarmac, then goes to the road it is closest to. Elsewhere the other road does not exist for it, so jumping from one to the other ends in a fall. A kart that falls returns to the road it left.

A fork takes the height and the banking of the lap while they overlap, and reaches its own over 12 m. The author of a track gives neither at the ends.

Parsing refuses a fork that never gets clear of the lap, goes back along it, or touches any road other than where it leaves and joins. The rules of ADR-0005 on widths, turns and slopes hold for it too.

=== Consequences

- The same place is not worth quite the same on two roads. Changing road in a turn can move a kart by a few metres in the ranking, and never across the start line.
- States sent over the network and recorded races hold one more byte per kart. A state that names a road the track does not have is refused.
- Bots choose a road before the place where it leaves, and then follow it like the lap.
- A fork is on the map unless its file says `visibility = "hidden"`. The scenery then has to hide it too.

#validation("V-0021")[
  Going along a fork in both directions, a kart changes road twice and finds no step above 10 cm. A driver who takes the test shortcut finishes the section before one who stays on the lap.
]
