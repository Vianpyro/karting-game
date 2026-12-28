#import "../template.typ": adr, validation

== ADR-0036: Vehicles share the same number of points <adr-0036>

*Status:* accepted on 2026-12-27, to validate. Amended by #adr("0037") on the number of points and on what a player gets without choosing.

=== Context

The owner wants each kart of #adr("0035") to drive in its own way, players to see how they differ, and new vehicles to be easy to add. The server, the stations and the recordings must agree on how each kart of a race drives.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [A complete tuning for each vehicle], [Any difference is possible.], [Thirty values to balance each time. The screen would show figures written apart from what is driven.],
  [Points shared between four qualities], [One line for a vehicle. The screen shows what the simulation reads.], [Two vehicles can only differ by these qualities.],
  [Files of vehicles], [New ones without a build.], [The server and the stations could read different files, for shapes that need a build anyway.],
)

=== Decision

A vehicle has 1 to 5 points in speed, acceleration, handling and off the road, and 12 in all. The build stops on any other total. Three points everywhere is the tuning as it is, and `Tuning::suited` says what a point changes. The workshop still turns the common tuning, from which each vehicle starts.

`Grid` holds the entrant of every kart, which is a vehicle and a driver, in the room, the race and the recordings. The simulation carries the driver without reading it, because two lists could stop matching. A station tells the server the wish of each of its players in place of their number. What a player has not chosen follows from their place in the room, so friends who choose nothing differ even from two stations. Two players may take the same driver, and bots take those that are left. The version of the messages goes up with every new vehicle or driver, and a test holds both together.

Players choose at the same time, each with what they drive with, on two shelves. The first one has the vehicles, with pegs in a board that count their points, and the second one the drivers, seen in the kart of the first player. A phone is a remote for the whole menu, so its player has arrows too. The game prepares every vehicle and every driver in the colours of every place, so that a choice shows at once.

Adding a vehicle takes a shape in `models/karts.py`, a line in `vehicles!`, its shape in `toys.rs` and its name in both languages. The compiler asks for the last two. A driver takes a hat in `models/drivers.py`, a name in `drivers!`, its hat and its wood in `toys.rs` and its name in both languages.

=== Consequences

- Recordings made before are refused.
- Around the track of the house, bots alone finish within 2 % of each other with every vehicle, which a test checks. They never leave the road, so the points of the tractor off the road earn it nothing there.
- Each vehicle takes about 10 MB on the graphics card, one for each place of the grid.
- A shelf holds as many vehicles or drivers as the grid has places. Drivers who can be dressed piece by piece will have too many looks to prepare them all.

#validation("V-0036")[
  In ten races between players of the same level, no vehicle wins more than half, and new players say from the shelf alone which one is the fastest and which one turns best.
]
