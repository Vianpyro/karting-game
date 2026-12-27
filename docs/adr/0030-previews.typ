#import "../template.typ": adr, validation

== ADR-0030: The tiles of the menu show a race <adr-0030>

*Status:* accepted on 2026-12-27, to validate.

=== Context

The menu is made of cardboard tiles, and the owner wants the game itself to be seen through them. A tile shows a still picture of a race, and that race starts to play once the tile has been chosen for half a second. When a player starts a race, the picture will later grow until it fills the screen.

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

`crates/director` chooses the kart that is followed. Ten bots drive, from places and at speeds drawn at random. When a kart has finished, the next cut goes to a new race, which was prepared on another thread.

The still pictures are taken once when the set of #adr("0028") is ready, and again when the set or the size of the window changes. Each one has the size of its hole. The drawings of the track are seen until then.

A line of the settings keeps the pictures still. The race also stops while another window has the focus.

=== Consequences

- The Online tiles show other karts of the same race. The Settings tile keeps its drawing until it has its own scene.
- The shaders of the hole and of the pictures are compiled behind the menu, once the set is ready.
- Resizing the window takes the pictures again, and the drawings are seen in the meantime.
- The two shaders repeat the shadow and the rounded corners of Bevy. A change of the cards has to be made there too.

#validation("V-0030")[
  On the target PC, the menu keeps its 60 frames per second in 99 % of frames while a preview plays. The figures of V-0028 do not change by more than 5 %, except the time until the still pictures appear, which is measured.
]
