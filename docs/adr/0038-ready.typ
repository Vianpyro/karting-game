#import "../template.typ": adr, validation

== ADR-0038: The race starts once everyone is ready <adr-0038>

*Status:* accepted on 2026-12-28, to validate. #adr("0045") supersedes the start by the host and the countdown that stops.

=== Context

The host of a room started the race for everyone, and could not see whether a friend on another PC was still choosing a kart. The owner wants each player to say that they are ready, and wants the game to keep few keys.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [The host starts, and sees who is ready], [Nothing changes for a host who plays alone.], [Everyone still waits for one person.],
  [Only the ready players start the race], [One rule.], [A player who has left their seat blocks all the others.],
  [The race starts when everyone is ready, or when the host says so], [Nobody waits for the host, and nobody can block the room.], [Two ways to start.],
)

=== Decision

Each player says that they are ready with the device they drive with, and takes it back the same way. On a keyboard or a gamepad it is the drift button, which already joins the game. Holding it for one second leaves. A phone has a button of its own in the menu.

When all the players of a room are ready, a countdown of three seconds begins. It stops if one of them takes it back, and starts again when somebody arrives. The host can still start at once. Every start clears what was said, so it is said again before the next race.

`session` holds one `Readiness` for each player, next to the kart and the driver they wish for, and counts the ticks. A game without a room runs the same session, so both follow the same rule. A station without players, such as one that only watches, counts as ready.

=== Consequences

- The messages of the rooms change, and their version goes up to 7. The server has to be updated with the game.
- A press on the drift button used to leave the game. It now has to be held.
- The countdown to the race is separate from the one on the starting line, which belongs to the race and gives a boost.
- A server that is being replaced (#adr("0029")) starts no race this way. When a countdown begins there, the room moves to the newest server first.

#validation("V-0038")[
  On an evening with several players, races start without anyone asking aloud whether the others are ready, and nobody leaves the game by mistake.
]
