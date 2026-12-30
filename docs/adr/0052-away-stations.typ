#import "../template.typ": adr, validation

== ADR-0052: A lost station stays in the room, away <adr-0052>

*Status:* accepted on 2026-12-29, to validate. Changes the room messages of #adr("0038") and the wire version.

=== Context

A station that lost its connection left the room at once when it was not expected back, so the others saw neither it nor its players. A player who is in the room but not ready looked the same as one who is not in the room. The text "Connection lost" was written in the middle of the race, where it hid the karts.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Forget a lost station at once, as before], [No change to the room.], [The others do not know who is missing, and it is gone for good if it comes back late.],
  [Keep it listed, and give it a place in the next race], [Its karts are driven by bots if it does not return.], [Changes who starts, and the numbers of everyone shift when it drops.],
  [Keep it listed, without a place, until the next race], [The numbers of the others do not change, and it takes its place back on return.], [A station that never returns stays listed until the next race or the end of the room.],
)

=== Decision

A lost station keeps its players in the room, marked away. It has no number and no place in the next race, so the numbers of the others do not move. Away stations are removed at the next race or when the room closes, as before for those expected back. A full room first drops its away stations before it refuses a new one, unless a race is under way. When the station returns with its key, it gets its place back.

The portrait of an away station is an empty frame with a cross, and its name reads "other player". In the race, the centre of the screen shows a cross instead of the words "Connection lost" while the server is silent.

=== Consequences

- The room view has a reach for each station, and a station with no player is no longer a station of the view. The wire version goes from 15 to 16, so the server and the game have to be updated together.
- The lobby shows every station in the room, whether or not it is ready, and the tick still tells ready from present.
- The server keeps a lost lobby station until the next race, so it counts against the ten stations of a room until then. A station that leaves on purpose is forgotten at once: it closes its connection with the reason "left", which the server reads as a leave and not as a loss.
- No word is shown in the middle of the race for a connection, which is the rule for all the game.

#validation("V-0052")[
  A friend who drops in the lobby is shown with a cross, and comes back to the same place. During a race, the cross appears in the middle while the server is silent, and not otherwise.
]
