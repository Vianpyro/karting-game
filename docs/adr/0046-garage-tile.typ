#import "../template.typ": adr, validation

== ADR-0046: The menu shows what each player drives <adr-0046>

*Status:* accepted on 2026-12-29, to validate. Adds a tile to those of #adr("0031").

=== Context

Karts and drivers could be chosen behind a small button in a corner of the first tile. Players did not see that they could. The owner wants the menu to show it, both on a tile and beside each player.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Draw each kart and driver in advance, and ship the pictures], [Nothing to draw in the menu.], [Forty pictures for each of ten colours, to make again with each model.],
  [Film every player all the time], [Always up to date.], [Up to ten more cameras in each frame, and the race of the first tile needs the same karts.],
  [Take pictures when players change something], [A few frames, then nothing.], [The race of the first tile stops while they are taken.],
)

=== Decision

The tile of the garage shows the kart and the driver of the first player of the screen, or those that the computer remembers when nobody plays yet. The camera goes around them while the tile is chosen. The list of players has a portrait of each one, those of the other computers included. On this screen, a portrait is a button: a click opens the garage, and the mouse then chooses for that player.

The pictures are taken on the road, where the sun shines, with the karts of the shelves. They come after those of the race and of the engine, since a kart can only be in one place. New ones are taken once nobody has changed anything for 0.3 s. The old ones stay until all the new ones are complete.

`RoomView` now holds the players of each station, with what they drive, instead of only what they say.

=== Consequences

- The version of the rooms goes up to 11, so the server has to be updated with the game.
- The race of the first tile goes back to its still picture for a few frames when someone comes, leaves or changes their kart. It then fades in again.
- The tiles of the garage and of the settings share the place of the settings, below the room.
- The tests of the menu use the real cups, on the one with the longest name. A name that does not fit fails there.

#validation("V-0046")[
  Someone who opens the game for the first time finds how to change their kart without being told. On the target PC, nobody notices when the pictures are taken.
]
