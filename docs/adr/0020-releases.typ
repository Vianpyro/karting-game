#import "../template.typ": adr, validation

== ADR-0020: A version at each merge <adr-0020>

*Status:* accepted on 2026-12-25, to validate.

=== Context

#adr("0015") says which files a release holds, but not when one is made or how it is numbered. The game changes several times a week. A release made by hand is late or forgotten, and players then report bugs that are already fixed.

=== Options considered

#table(
  columns: (3.4cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [A tag pushed by hand], [Nothing to automate.], [One more thing to remember, and a number to choose.],
  [A release pull request, kept up to date by a tool], [The notes can be edited; one release for several changes.], [A second merge for each release, and a tool with write access.],
  [A version for each merge that players can notice], [What is on `main` is what people play.], [Many versions; the messages of the commits become the notes.],
)

=== Decision

Once every gate has passed on `main`, CI reads the messages of the commits since the last version. `feat` raises the second number, and `fix`, `perf`, `refactor`, `revert` and `build` raise the third. A breaking change raises the first, or the second until 1.0.0. Only commits that touch the programs, the crates, the tracks or their dependencies count. The others publish nothing.

The files of the three systems and the image of the server are built from that commit with the `dist` profile. The version is published once all of them exist, with their attestations and the licences of the libraries inside.

The number that a station and the server compare is not this version, as #adr("0015") said. It changes only when they could no longer play together, so that a fix does not lock out those who have not updated yet.

A released game cannot contain the `workshop` feature (#adr("0018")). The compiler refuses the two together.

=== Consequences

- The subject of a commit is read by players, so it says what changes for them.
- A push during a release cancels it. The next one holds both changes.
- The image of the server is published after the gates, and no longer beside them.
- CI writes to `main`: one commit for each version, with its number in the Cargo files. The tag is on that commit.
- A bad version is fixed by a new one, never replaced.

#validation("V-0020")[
  Two merges in a row, the second one of documents only, give one version, whose files start on the three systems.
]
