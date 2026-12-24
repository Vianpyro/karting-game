#import "../template.typ": adr, validation

== ADR-0015: Windows, Linux and macOS builds <adr-0015>

*Status:* accepted on 2026-12-24, to validate.

=== Context

Players' PCs run Windows, Linux or macOS. macOS checks that a downloaded application is signed with a Developer ID certificate and notarised by Apple. Both need the paid developer programme. A free Apple account does not give that certificate, and tools that sign without a Mac, such as `rcodesign`, need it too.

=== Options considered

#table(
  columns: (3.4cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Paid Apple account], [No warning.], [A yearly fee for a family game.],
  [Ad hoc signature], [Free.], [Each player allows the application once in the system settings.],
  [No macOS build], [Nothing to maintain.], [Excludes the players on a Mac.],
)

=== Decision

Each release has a build for Windows x86-64, Linux x86-64 and macOS on Apple silicon, made by CI from the tagged commit with a provenance attestation. The macOS application has an ad hoc signature, and the download page explains the one authorisation it needs. Instructions never ask to turn off a protection of the whole system.

Tests run on the three systems for every change. A station and a server of different versions refuse each other with a message that names both versions.

=== Consequences

- Windows also warns about unsigned programs. The same page covers it.
- Rendering on macOS is checked in CI on what its machines allow. Its frame rate is not promised, since there is no Mac to measure on.
- Moving to a paid Apple account later changes one step of the release.

#validation("V-0015")[
  A person who did not build the game installs a release and joins a room on each system, with the download page as their only help.
]
