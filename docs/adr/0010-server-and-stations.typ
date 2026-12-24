#import "../template.typ": adr, validation

== ADR-0010: One server and stations of local players <adr-0010>

*Status:* accepted on 2026-12-24, to validate.

=== Context

The game was first designed for one PC and one television. The owner also wants each player on their own PC with their own screen, over the home network or the Internet, and two players on one PC, either in split screen or in two copies of the game. These have to be one game and not three.

=== Options considered

#table(
  columns: (3.4cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [One PC hosts, others connect to it], [No server to run.], [The host plays without delay and the others do not; the race stops when the host leaves; home routers block incoming connections.],
  [Lockstep between PCs], [Very little traffic.], [Everyone waits for the slowest link; needs identical arithmetic on every processor.],
  [A server decides, stations play], [Same rules and same delay for everyone; one code path.], [A server has to run, even inside the game for a local evening.],
)

=== Decision

A server always runs the race. It is the only one to decide positions, hits, items and results. It exists as a program without graphics, deployed on the home server, and as a library that the game runs inside itself when no network is wanted.

A station is one running copy of the game. It holds one to ten local players and draws one view for each. A PC with one player, a PC with two players in split screen and a television with ten are stations that differ only by that number. Two copies on one PC are two stations.

Each local player has a device, which is a half or the whole of the keyboard, a gamepad or a phone. All of them produce the same input type.

A room holds at most ten karts, across all its stations.

=== Consequences

- The game and the server exchange the same messages in memory and over the network, so a local evening exercises the network code.
- The keyboard goes to the focused window only. With two copies on one PC, the other copy needs a gamepad or a phone. Two players share a keyboard in split screen.
- The server must run on modest hardware, which the cost of the simulation allows (#adr("0002")).

#validation("V-0010")[
  The same recorded race gives the same result with the server inside the game and on the home server. Two rooms of ten stations each use less than half of one core of the home server.
]
