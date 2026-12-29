#import "../template.typ": adr, validation

== ADR-0045: The players choose the race together <adr-0045>

*Status:* accepted on 2026-12-29, to validate. Supersedes two parts of #adr("0038"), the start by the host and the countdown that stops.

=== Context

The host chose the cup, the number of karts, the start and the way back to the menu. The others could only say that they were ready. The owner wants every human player to have the same rights, and still wants a streamer to be able to decide alone.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [The cup with the most votes wins], [Easy to explain.], [A player who likes another cup never sees it. Ties need a second rule.],
  [One vote is drawn among all of them], [Each vote counts, and there is no tie.], [The least wanted cup wins now and then.],
  [Each player chooses in turn], [Everyone gets their cup.], [Someone who comes for two races may never choose.],
)

=== Decision

A player votes for a cup, or says that they are ready without a vote. A vote makes its player ready, so `Stance` is `Preparing`, `Ready` or `Voted(cup)`. Votes and answers can change until the draw.

Once everyone is ready, `session` draws one vote, each with the same odds. Without any vote, it draws a cup. The race starts three seconds later. From the draw to the start, nobody can change the cup, the grid, the rules or what they said.

When half of the players are ready, the others have thirty seconds left. The draw then takes place without them, and they race all the same.

`Governance` says who decides. It is `Together` by default, and `Host` when the host asks for it in the settings. The host then chooses the cup and the start, being ready starts nothing, and the votes of the others are only shown. Under both, a player who is alone in the game chooses and starts at once.

Any player can change the number of karts when they decide together. Leaving a race takes out one station only. Bots drive its karts to the end, and the race ends when no station is left in it.

=== Consequences

- The version of the rooms goes up to 10, and that of the messages between two servers to 3. The server has to be updated with the game.
- A room that moves to a new server keeps who decides. The votes are lost, and take one press each.
- Two people on one computer both have to press a button before a race. Enter used to be enough.
- A player with the code of a room can change its grid. The code remains the only protection.

#validation("V-0045")[
  On an evening with several players, nobody asks aloud how to choose the track or whom the game waits for, and the thirty seconds surprise nobody.
]
