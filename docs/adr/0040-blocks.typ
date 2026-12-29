#import "../template.typ": adr, validation

== ADR-0040: Roads are made of pieces laid on a grid <adr-0040>

*Status:* accepted on 2026-12-28, to validate. Amends #adr("0005") and #adr("0021") on what a track file holds. Completed by #adr("0043").

=== Context

A track was a list of points with their height, width and banking. Writing one took a programmer, many trials, and a drawing program to see the result. The owner wants players to build tracks in the game from blocks, as in TrackMania, and wants every track in the same format. The simulation, the bots, the sound and the map all read the samples of `crates/track`, and none of them should have to change.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Keep the points, with an editor for curves], [Any shape. The two tracks stay as they are.], [Curves are hard to edit by hand, and two roads side by side never line up.],
  [Blocks placed one by one, each with its position], [What TrackMania does. Any order of building.], [A file can hold a road with gaps. Reading one means searching for the neighbours of each block.],
  [Roads as lists of pieces, each starting where the previous one ends], [A road with a gap cannot be written. Files are short.], [Taking a piece out of the middle moves the rest, unless an editor cuts the road in two.],
)

=== Decision

A track file has a lap and up to eight forks. Each is a first cell, a direction and a list of pieces. Cells are 20 m wide and levels 2 m high.

A piece is a straight of one cell, a turn of one to four cells, or a shift, which goes three cells ahead and one aside. It says how many levels it climbs, how wide it is, what lies in its middle, whether a tunnel covers it and whether a wall stands on each side. Only turns and shifts can lean.

A piece does not say how steep, how wide or how banked its ends are. These come from its neighbours. Between two pieces that climb, the road keeps climbing, and it is level at the top and at the bottom. Two pieces therefore always fit, and the kit has no piece whose only use is to join two others.

A fork starts and ends on the lap, where two pieces of the lap meet. Its distances are found from there, and the rules of #adr("0021") hold from that point on.

`Track::parse` turns the pieces into points a quarter of a metre apart, then samples and checks them as before. A `Track` that exists is still one that karts can race on.

The format with points remains behind the feature `curves` of the crate. Only tests turn it on, because they need circles and slopes that no piece makes.

=== Consequences

- The house and the roller coaster are built again. They keep their main turns, the fork and the drop, but every line changes, and so do the times. The lap of the house is 839 m long.
- Walls and tunnels can stand along a fork.
- The version of the rooms and the format of the recordings go up, since both hold a track file. The server has to be updated with the game.
- A steep slope is only refused once the neighbours are known. The error gives its distance, not its piece.
- A tunnel or a wall that goes on across the start line has a gap of half a metre there.
- A kart could hang for ever between the lap and a fork, with a driven wheel on the road and its body against the side. A kart that rubs the ground and stays slower than 1 m/s while it accelerates now goes back to the road after a second, like the stranded ones of #adr("0037").

#validation("V-0040")[
  The owner drives both tracks and finds them at least as good as before. Ten bots finish each of them. The property tests of the format hold on random laps.
]
