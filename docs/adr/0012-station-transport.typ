#import "../template.typ": adr, validation

== ADR-0012: QUIC and invitations <adr-0012>

*Status:* proposed, to validate.

=== Context

The server is reachable from the Internet. Stations need messages that may be lost, for inputs and states, and messages that must arrive, for the lobby. The home server's web proxy handles HTTPS but not game traffic over UDP.

=== Options considered

#table(
  columns: (3.4cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Raw UDP with a small protocol], [Full control.], [Encryption, connection and congestion control to write, on a public port.],
  [WebRTC, as for phones], [One protocol for all.], [Negotiation meant for browsers, of no use between two native programs.],
  [QUIC (`quinn`)], [Always encrypted; streams and datagrams in one connection; address validation against forged senders.], [One UDP port to open to the Internet.],
)

=== Decision

Stations talk to the server over QUIC with `quinn`. Datagrams carry inputs and states, and one stream carries the lobby. Each input datagram repeats the previous ones not yet acknowledged, so a single loss changes nothing.

A room is joined by invitation. The station sends the room's code to the server over HTTPS, through the web proxy. It receives a ticket with the UDP address, the QUIC certificate and a token that works once and expires after 30 seconds. The server makes that certificate when it starts, and the station accepts no other. It therefore needs no authority, and the HTTPS one vouches for it.

A station chooses a random key when it opens, and sends it with its token. A station that was cut asks for a new ticket with the same code, and its key gives it its karts back.

=== Consequences

- There are no accounts. Whoever has the code can enter, until the room is full or the host player closes it.
- Room codes hold 40 random bits, written as eight letters and digits that are not mistaken for each other. Wrong codes are limited per address and for the whole server.
- A sender has to prove its address before the server keeps anything for it, which costs one more round trip when entering.
- Every message has a maximum size and rate, and the decoders are fuzzed (#adr("0016")).

#validation("V-0012")[
  A station outside the home joins with a code and plays a race. A flood of invalid packets at 10 Mbit/s does not disturb a race in progress. A used or expired ticket is refused.
]
