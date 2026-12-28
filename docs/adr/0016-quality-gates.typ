#import "../template.typ": adr, validation

== ADR-0016: Quality gates <adr-0016>

*Status:* accepted on 2026-12-24.

=== Context

The game has a public server, three systems and strict limits on time and picture. Most mistakes would only show during an evening of play.

=== Options considered

#table(
  columns: (3.4cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Unit tests and a linter], [Quick to set up.], [Says nothing about how good the tests are, hostile input or dependencies.],
  [The gates of the PALS project, adapted], [Already proven by the owner; covers code, tests, workflows and dependencies.], [More jobs to keep working.],
)

=== Decision

Every change passes these gates in CI, and one final job reports whether all of them passed.

#table(
  columns: (3.4cm, 1fr),
  stroke: 0.5pt,
  [*Subject*], [*Gate*],
  [Code], [Format, Clippy with warnings refused, no `unsafe`, no `unwrap` outside tests],
  [Tests], [Unit and property tests on Windows, Linux and macOS, with at least 90 % of lines covered],
  [Screen], [The game played in a window with a software renderer, from the lobby to a race, with the debug mode open],
  [Tests of the tests], [Mutation testing of the changed lines outside the game, and of everything twice a week],
  [Hostile input], [Fuzzing of each decoder, for 5 minutes on a change and 30 minutes each night],
  [Structure], [Dependencies between crates compared with the list in the architecture; form of the ADRs],
  [Dependencies], [Licences, sources, known vulnerabilities, locked versions],
  [Repository], [Secrets, workflows, shell scripts, commit messages, CodeQL, OpenSSF Scorecard],
)

As the game appears, it adds recorded races compared by state hash, pictures compared with reference ones on a software renderer, matches played by bots over a bad simulated network, and the phone page in Chromium and WebKit.

Frame rate is measured on the reference machine, because the machines of CI have no comparable graphics card.

=== Consequences

- A missed mutant is a missing test. It is fixed or excluded with a reason.
- A mutant of `apps/game` takes a minute or more, because the tests that draw run again for each one. These mutants took most of the time of CI and held changes back for up to 99 minutes, so since 2026-12-27 they only run twice a week, every three days and a half. A run that fails opens an issue. A test missing there is found up to four days later.
- Actions and tools are pinned by commit or version, and Renovate proposes their updates.
