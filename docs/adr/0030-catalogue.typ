#import "../template.typ": adr, validation

== ADR-0030: A catalogue names the cups and their tracks <adr-0030>

*Status:* accepted on 2026-12-27.

=== Context

The game and the server each had the house track written in their code, and a player could choose nothing. Three more tracks are planned, then other modes that use the same ones. The last choice of a player is kept on their computer, so what it names has to last longer than one version of the game.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [List the files of the folder `tracks/`], [Nothing to write for a new track.], [No order, no cups, no names, and trials of materials are listed with the tracks.],
  [Lists written in Rust], [Checked by the compiler.], [Tracks are data (#adr("0005")), and the server and the game would need a common crate for them anyway.],
  [One data file, built into both programs], [Order, names and drafts in one place, read by the crate that already reads tracks.], [The file and the folder can disagree, so a test has to compare them.],
)

=== Decision

`tracks/catalog.toml` lists the cups in the order players see them, and the tracks of each cup in the order they are raced. Cups and tracks have an id and a name in each language. `crates/track` reads the file into a `Catalog` which holds at least one cup, and each cup at least one track.

An id is a short word that never changes, because the settings of players hold it. A name can change at any time. A position in the list is never saved or sent.

A cup or a track marked as a draft is only known to debug builds, which show it with a label.

What is raced is one type, `Choice`, with a case for each mode. Each case holds what its mode is played on, so a Grand Prix always has a cup. The settings keep the last choice when a race starts. A choice that this version does not know is replaced by the first cup.

A mode or a cup is asked for only when there is more than one, and always in a debug build so that the screens can be tried. Today a release has a single choice, and the start button goes straight to the race.

=== Consequences

- A track is added with its file and one line in the catalogue.
- The catalogue is part of the program. A new track needs a new version of the game, and of the server for races over the network.
- The host of a room sends the id of the cup, and everyone in the room is told which one is next. A change made during a race waits for the next one. The server reads its own catalogue and ignores a cup it does not have, so no track comes from a player.
