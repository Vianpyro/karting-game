#import "../template.typ": adr, validation

== ADR-0031: The tiles of the menu show a race <adr-0031>

*Status:* accepted on 2026-12-27, to validate.

=== Context

The menu is made of cardboard tiles, and the owner wants the game itself to be seen through them. A tile shows a still picture of a race, and that race starts to play as soon as the tile is chosen, without a wait that anyone could notice. When a player starts a race, the picture grows until it fills the screen.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Film the race in a picture, and show it in the tile], [An ordinary picture in the interface.], [One more target with its samples. Growing to the whole screen needs another way to draw at the last moment.],
  [Recorded films], [No race to run.], [A large download, one film for each look and track, and none for the tracks of players.],
  [Draw the race in the window, below the interface], [The camera and the pipelines of a real race.], [The interface needs a hole over the race.],
)

=== Decision

The race is drawn in the window, in the part that the tile covers. A shader of the interface then draws the ground and the card with a hole in them. It takes their place only while a race plays, so the first screen does not wait for it. A tile that leans has a hole that leans, and the card covers what the race draws around it.

The race behind the menu is a resource of its own, `Demo`. It is never `Driving`, which the sounds, the phones, the recording, Discord and the debug mode follow as a real race. The systems that place karts, shadows and cameras read either one through the type `Seen`, which holds one race at most.

The race of the picture is the one that plays, so it starts from the picture itself. The picture then fades out over the race in a quarter of a second. Nothing waits for the fade, which only covers the first frames.

`crates/director` chooses the shots. Ten bots drive, from places and at speeds drawn at random. Nobody plays this race, so it is simulated three and a half seconds ahead of what is shown, and the director knows what is about to happen. No camera has a place of its own in a track. For each shot, the director tries cameras around every kart and beside the road it is going to take, and scores them on the karts and the actions they will really show, walls included. A kart or a kind of camera that has just been seen counts less. When a kart has finished, the next cut goes to a new race, which was prepared on another thread.

The still pictures are taken once when the set of #adr("0028") is ready, and again when the set or the size of the window changes. Each one has the size of its hole. Until the first ones are there, something closes each hole from the first frame of the menu: a theatre curtain for a race on this screen, a garage shutter for a new room, a chequered flag for a room to join, a toolbox for the settings. It opens as soon as its picture is ready, on the race that already plays, so a slow disk only keeps it closed for longer. The theatre curtain first parts a little and stops for an instant, as on a stage. It is made of plain rectangles, which need no shader or image of their own. It does not come back after a race. When the settings keep the pictures still, it goes away without moving.

When a race starts, its countdown begins at once and the hole of the first tile grows to the whole screen in 0.4 s. The menu is already gone by then. What is seen around the hole is a sheet of the ground and one of the card, drawn by a camera that only lives for that long. The race is drawn in the whole window from its first frame, through a projection that makes the final picture smaller, because a viewport that changes would lay out the texts of the race again on each frame. Those texts, and the other players, appear at the end.

The race of a tile is heard as from behind a wall, through the filter of #adr("0025"), around the camera that films it. It fades in and out in 0.3 s. When the first tile grows, the race of the players starts behind the same wall, which opens with the picture. Only the motions of the karts are heard: contacts leave nothing in the state of a race, and nobody would recognise them there. A slider of its own turns these sounds down to silence.

A line of the settings keeps the pictures still, and then a race opens at once. The race also stops while another window has the focus.

=== Consequences

- The Online tiles show other karts of the same race. The Settings tile does not show the race: a kart at rest on the starting grid opens its bonnet there, and a toy engine comes out. That kart is another model, with parts that move. The ones that race are not changed by it.
- `Seen` also holds the grid at rest. Its picture is taken after those of the race, a few frames later, because the first kart is not the same in both.
- The shaders of the hole and of the pictures are compiled behind the menu, once the set is ready.
- Resizing the window takes the pictures again, and the old ones are stretched in the meantime. When the new shape needs another layout, the tiles are built again and closed until then.
- The two shaders repeat the shadow and the rounded corners of Bevy. A change of the cards has to be made there too.

#validation("V-0031")[
  On the target PC, the menu keeps its 60 frames per second in 99 % of frames while a preview plays. The figures of V-0028 do not change by more than 5 %, except the time until the still pictures appear, which is measured.
]
