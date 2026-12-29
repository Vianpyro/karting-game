#import "../template.typ": adr, validation

== ADR-0042: Whoever has finished watches the others <adr-0042>

*Status:* accepted on 2026-12-28, to validate.

=== Context

A player who finished kept the view of their own kart, stopped on the road, until everybody had finished. The menu already films races of bots with automatic cameras. The owner wants the same after the finish, with players filmed long before bots.

These cameras choose a shot from what it is going to show, so they simulate the race a few seconds ahead. A race of bots happens as it was foreseen. Nobody knows what a player will do.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Film without foreseeing], [Cheap.], [Cameras beside the road stand where a kart was, and shots end too soon.],
  [Show the race a few seconds late], [Everything is known.], [Two views of one screen would show two moments, and the sound of one of them.],
  [Let bots go on from where the race is], [Same rules as in the menu. Bots do nearly what a player does over a few seconds.], [Has to be done again and again.],
)

=== Decision

`director` has a second kind of film, a `Broadcast`, which follows a race that others drive. It copies the race and lets bots go on with the copy, nine ticks in each tick of the race. After half a second the copy goes four seconds ahead. It then replaces the one in use, and a new copy starts from the race as it is.

A shot follows a player who still races. When none is left it follows a bot who still races, then anyone. Whoever finishes is still filmed for two seconds. At equal interest, a player who accelerates by hand is preferred: a shot that follows them counts for 15 % more.

The view of a player shows their result for three seconds, then the film. The other views of the screen do not change. Once every player of the screen watches, a single picture takes the place of the views and of the map between them. It shows the standings when the last kart has finished.

A player who watches says that they are ready for the next race with the drift button, as in the lobby (#adr("0038")). On a phone the same button comes back above the standings.

=== Consequences

- Following a race costs 0.2 ms in each tick on the desktop of the owner, and only once somebody has finished. No tick is longer than the others.
- Several views that watch show the same film.
- A station finds the players among the first karts of the grid, from the players of the room when the race starts.
- No message changes. The page of a phone does, so phones get the button once the server is updated.

#validation("V-0042")[
  On an evening with several players, those who finish first stay in front of the screen, and the next race starts without anyone going back to the menu.
]
