#import "../template.typ": adr, validation

== ADR-0058: The tracks of a player are files of their computer <adr-0058>

*Status:* accepted on 2026-12-30, to validate. Completes #adr("0040").

=== Context

Tracks are made of pieces, so players can build their own. Before the editor, they need a place to keep their tracks and a way to race on them. The three official tracks are in the catalogue that the game and the server share, and the server only knows the identifiers of that catalogue.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Add them to the catalogue], [Votes and cups work as they are.], [Two computers no longer have the same catalogue, which the rooms rely on.],
  [One file for all the tracks], [One thing to read.], [One damaged byte loses every track.],
  [One file for each track], [A player can copy, send or delete one by hand.], [The page reads a folder.],
  [The file is named after the track], [Easy to find.], [Accents, slashes and two tracks with one name need rules on three systems.],
  [Start from an empty floor], [Nothing to make.], [Nothing to race on, and no example to follow.],
)

=== Decision

Each track is a file of its own, in the folder where the game keeps the data of the player. It is a normal track file under a line that gives its name. The name of the file means nothing: the page reads the folder and shows the names inside. A name has 1 to 32 characters, and a new track takes a free number when its name is taken.

A track starts as a small loop or as a copy, of an official track or of one's own. So there is always a road to race on.

A file with a name but without a track that can be raced on stays on the page, where it can be renamed, copied or deleted. A file without a name, or over 32 KiB, does not show on the page and is left as it is.

A race on one of these tracks takes the place of the cup for that race only. Nobody votes for it, and only a computer that plays at home can start it.

=== Consequences

- The formats of the tracks, the recordings and the rooms stay as they are. A recording already holds the whole file of its track, so such a race can be seen again.
- To send a track to a room, the host will have to send the file to the server, which will have to check it. That is left for later.
- The game never writes over an official track.

#validation("V-0058")[
  The owner makes a track, renames it, races on it, finds the race in their recordings, and deletes the track, with the keyboard, the mouse and a gamepad. The name itself needs a keyboard.
]
