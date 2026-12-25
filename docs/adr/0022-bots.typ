#import "../template.typ": adr, arch, validation

== ADR-0022: Bots are a function of the race <adr-0022>

*Status:* proposed.

=== Context

Bots fill the grid up to the size chosen by the host player, and drive a kart whose player went silent (#adr("0008")). The second case asks for a driver that can start from any position, speed and drift. The server decides the race, but stations show it ahead of time (#adr("0011")), so they need to know what the bots are about to do.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [The server drives them and sends their inputs], [Stations need no code for bots.], [Between two states a station repeats their last input, so they are corrected at every turn; a race at home would be corrected too.],
  [Recorded laps, played again], [The bot drives as well as the person recorded.], [One recording per track, way and tuning; nothing to do after a contact or a take-over.],
  [A driver with a memory of its own], [Plans over several seconds are easy to write.], [That memory has to travel in every state, or the station and the server disagree.],
  [A function from the race to an input], [The station and the server find the same input; any kart can be taken over at any tick.], [Everything has to be read from the race again at each tick, including when a station replays.],
)

=== Decision

`bots::complete` takes the race and what each kart was asked, and gives the input of every kart. It drives those that nobody asked anything, and remembers nothing. The server and the stations both call it just before each tick. The server only says which karts have no driver, using a value that the three bytes of an input left free.

A bot follows a line across the road, some way ahead of it. It drifts in the turns that allow it, slows down for those that are too tight, and goes round slower karts. It only uses what a player can see, and its input obeys the same rules as a player's.

The place of a kart on the grid gives its bot a line, a pace, a reaction time at the start and a choice at each fork, which changes from lap to lap. These differences spread the bots out. There is no difficulty setting, as the game design excludes it, and no bot speeds up or waits depending on where the players are.

A kart goes to a bot when its device has been silent for half a second, whether the station still answers or not, and goes back to its player with the next input. A race is over when all the players have finished, without waiting for the bots.

=== Consequences

- A station predicts the bots as well as its own players, except when another player's input changes what they meet.
- Replaying a race costs more, since the bots drive again at each tick. V-0011 covers it.
- A station whose bots drive differently from those of the server is corrected more often, and the result of the race stays right.
- Recorded races hold the inputs of the bots like any other, so they can still be played after the driver changes.
- Items will need the bot to see the effects of the race, which are already part of its state.

#validation("V-0022")[
  Ten bots finish a race on every track of the repository without a fall, and take both ways of the test fork. A bot given a kart after six seconds of random driving completes a lap. Over a link with 80 ms of round trip, 10 ms of jitter and 2 % of loss, a bot away from other karts is corrected by less than 5 cm. How they are to race against is judged by playing.
]
