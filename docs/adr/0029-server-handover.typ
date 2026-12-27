#import "../template.typ": adr, validation

== ADR-0029: A new server takes over without cutting races <adr-0029>

*Status:* accepted on 2026-12-27, to validate.

=== Context

A version is published at each merge (#adr("0020")), several times a week. Replacing the container of the server cut every race in progress and closed every room. The owner could only do it when nobody played, and had to ask.

Two servers therefore have to run at the same time, for as long as the old one has races. Both need the UDP port of the races and the address of the page. A second port would have to be opened in the router and the firewall of everyone who hosts a server, and the owner wants that to stay easy.

=== Options considered

#table(
  columns: (3.6cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Wait until nobody plays], [Nothing to write.], [A public server may never be empty. A fix waits for days.],
  [One port for each server], [The servers do not know each other.], [Two ports to open at home. The web proxy has to change its target at each version.],
  [Send the state of a race to the new server], [The old server stops at once.], [Both versions must compute the same race, which a change of the rules prevents.],
  [A front that holds the ports, and passes each packet to its server], [One port. Races end on the version that started them.], [One more program, which must rarely be replaced.],
)

=== Decision

The front is a second command of the server's program, `karting-server front`. It holds the UDP port and the address of the page. It decides nothing about a race and keeps nothing on disk. A host who accepts to cut races runs a single server without it, as before.

Each server draws a random number of 16 bits when it starts. The number is the beginning of the identifier of every QUIC connection of that server, and of every pass it gives. A station starts its connection with the number found in its pass. The front reads the number in each packet, so it does not have to remember who speaks to whom. Packets of phones carry no number. They go to every server, and each server drops those that name none of its sessions (#adr("0026")).

A server announces itself to the front every second, once it is ready. The last one that started is the newest, and gets every request of the web proxy. The front tells the others that they are leaving. A server that never becomes ready is never announced, so it changes nothing. If the newest server stops, the one before it takes its place again.

The servers share a private network, on which they also speak to each other directly.

- The newest server asks those that leave about a room code or a phone it does not know. A station that was cut finds its race again in this way.
- A server that leaves gives its rooms to the newest one, with their codes, the size of their grid and the keys of their stations. A room in the lobby moves at once. A room that races moves when its host asks for the next race or goes back to the lobby.
- After 15 minutes, a room moves even during a race.

The stations of a room that moves lose their connection and ask for a new ticket with the same code, as they do after a cut. No message of theirs changes, so games already released follow too. A game too old for the newest server ends its race on the old one, and is asked to update when its room moves.

`deploy/update.sh` starts the new server beside the old one, waits until the front knows it, then removes the old one when it has no room and no phone left.

=== Consequences

- The lobby shows for a second or two that it connects again. A host who asked for another race asks once more.
- Games released before this decision start their connection with a random number. They reach the newest server, so one that is cut while its race ends on an old server does not find it again.
- A phone that goes through the server is cut when the old server is removed, at the latest after 16 minutes. The game then shows a new QR code. The phones that reach their station directly go on, but need that new code after a later cut.
- Between the front and a server, a packet carries 19 more bytes. It still fits in a normal network.
- Replacing the front closes the pairing of the phones, and stops races for as long as it takes to start.
- Anyone who reaches the private network could pose as a server. Only the front and its servers may be on it.

#validation("V-0029")[
  With containers built for release, a server is replaced during a race. The race goes on without a cut and is found by its code. A waiting room is on the new server within 5 s with the same code. The old server is gone after its last race. A new server that does not start changes nothing.
]
