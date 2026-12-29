#import "../template.typ": adr, validation

== ADR-0039: The server tells the games which release is the newest <adr-0039>

*Status:* accepted on 2026-12-28.

=== Context

Releases come out several times a week (#adr("0020")), and some of them need a new server. A player whose game is late could only find out when a room refused them. The menu should say which version runs, and lead to the newer one.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Each game asks GitHub], [Works without a server.], [GitHub sees the address of every player, and limits how often one address may ask.],
  [The number is a setting of the server], [The server needs no way out.], [Whoever runs a server has to change it after each release.],
  [The server asks GitHub for all the games], [GitHub sees one server, twice an hour at most when it answers.], [The server makes a request to the outside, which it never did.],
)

=== Decision

The server answers on `/versions` with its own version, the version of its rooms and the newest release. This path and these three fields stay the same in later versions, because a game asks before it knows what the server speaks.

To find the newest release, the server reads where the page `releases/latest` of GitHub leads, without following it. It keeps the answer for 30 minutes, which is about half the time a release takes to build. Games that ask at the same moment wait for the same request. When GitHub fails, the server keeps the last answer it had and tries again after a minute.

The menu shows the version of the game and that of the server in small. A newer release replaces them with a button, which opens its page in the browser. The game downloads nothing by itself.

When a room refuses a game, the version of the rooms says whether the game or the server is late, and the menu names the one to update. The server has no list of the games it accepts, since equal versions of the rooms are the whole rule.

=== Consequences

- The container of the server needs to reach `github.com` over HTTPS. Without it, games still see the version of the server and are told of no update.
- `crates/net` gains an HTTPS client.
- The image is built before the version is raised, so its build receives the number as an argument.
- A game without a server only shows its own version.
