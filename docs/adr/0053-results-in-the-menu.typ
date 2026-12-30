#import "../template.typ": adr, validation

== ADR-0053: A race ends in the menu, which shows its results <adr-0053>

*Status:* accepted on 2026-12-29, to validate. Replaces the end of the race of #adr("0042"), and its validation.

=== Context

The next track is chosen on the band of the Play tile (#adr("0051")). After a race the players stayed on its screen, where Enter raced again on the same track or voted for it. To choose another one they had to leave the race with Escape, each computer on its own. A band on the screen of the race would have needed the arrows, the mouse, the gamepads and the phones a second time, beside the systems of the menu.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [The band over the race], [Nobody leaves the race.], [Every device has to aim there as in the menu, with two sets of rules to keep alike. The views of a shared screen leave little room.],
  [Back to the menu, with the results there], [One way to choose, to vote and to be ready. The garage and the settings are at hand between two races.], [The same track again takes a press in the menu instead of one on the results.],
)

=== Decision

A race is over once every player has finished, or 45 seconds after the first finish, as the room already decides. The session gives this rule to the game too, so that both agree on the same tick. Three seconds later, each station goes back to the menu by itself. If the next race is drawn already, it goes at once.

The menu opens on the Play tile, with the results on a sheet of paper over the preview: the place, the number, the colour and the time of each kart, and the lines of the players of this screen in their colour. Whoever had not finished has no time. Leaving a race after one's own finish shows them as well.

The sheet stays until a player puts it away, with Escape or a click, or until another race starts. It hides during the draw. The band stays free below it. In a narrow window the sheet needs the room of the buttons of the tile, which come back when they are aimed at or when the sheet is gone.

Nothing on the screen of a race starts another one any more. Those who watch still say that they are ready with the drift button, and stay ready in the menu.

=== Consequences

- Those who still drive 45 seconds after the first finish are brought back too, without a time.
- The film of the last karts goes on only while a player still races. A race kept in the album ends three seconds after its last player, so late bots have no time there.
- The workshop has no room and keeps its own restart.
- No message changes.

#validation("V-0053")[
  On an evening with several players, everyone finds how they finished, then chooses the next track, without asking how to leave the race.
]
