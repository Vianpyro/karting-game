#import "../template.typ": adr, validation

== ADR-0026: The server relays phones that cannot reach the station <adr-0026>

*Status:* accepted on 2026-12-26, to validate. Amends #adr("0013").

=== Context

A phone sends its input straight to the station (#adr("0013")), so the firewall of the PC has to let it in. NixOS blocks it without a word. Windows asks once, blocks the game for good if the question is dismissed, and may leave a player without administrator rights no way to accept. Guest networks and mobile data keep the phone away from the PC whatever its firewall does. In all these cases the QR code opens the page, and the phone then fails to connect.

Firewalls normally let a program connect outwards. Stations already do so to race over the network (#adr("0012")).

=== Options considered

#table(
  columns: (3.6cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Explain the firewall], [Nothing to run.], [No help on a guest network, on mobile data or without administrator rights.],
  [WebSocket through the server], [Works wherever the page does.], [A lost packet delays the next ones (#adr("0003")). The page and the station each get a second path to maintain.],
  [Standard TURN server], [A known protocol.], [Another service, with its accounts and its range of ports. The station has to speak TURN.],
  [Encrypted packets forwarded by our server], [The same WebRTC connection by another road, still without retransmission.], [The forwarding is ours to write and to protect.],
)

=== Decision

The server forwards the WebRTC packets of a phone to its station and back. They stay encrypted between the two. The browser tries the direct road and the relay as two addresses of the same station. The relay has the lowest priority, so it carries the input only when the direct road fails.

The station opens a QUIC connection to the server when it shows its QR code, on the UDP port of the races and with a protocol name of its own. The welcome message of the pairing gives it the address, the certificate and a pass, which works as long as the QR code does. Each packet travels in a QUIC datagram with the address of the phone.

Phones send to that same UDP port, 53281. The first byte of a packet tells WebRTC from QUIC (RFC 9443), and the server sorts them before QUIC sees them. QUIC may normally change the bit that tells them apart, so the server asks its clients not to. The first packet of a WebRTC connection names the session it is for, and the server has read that name in the answer of the station. It drops a packet from an unknown sender that names no session it knows. Each sender and each station has a maximum rate, and the server sends nothing to an address that has not written first.

The answer holds two addresses of the server, the one that the station uses and the one that the server finds by looking up its own public name. On the home network that name leads to a private address, which a phone on mobile data cannot use, so the server has to ask a public DNS. Sending the name to the phone would have been simpler, but Chromium ignores a candidate that is not an address.

The game marks the phones that go through the server, since their input makes a detour.

=== Consequences

- A PC needs no open port to use phones. An open one still gives the shortest road.
- There is still one path for driving input in the code of the page, as #adr("0003") asks.
- The welcome message changes, so the version of the pairing protocol goes from 1 to 2. Games already released cannot use phones with the new server until they are updated.
- The container of the server uses a public DNS. With that of the home network, only the phones on mobile data or on a guest network lose the relay.
- The server opens no new port. Phones and races share the port, so a flood of one can slow the other.
- A phone that goes through the server is cut when the station loses its connection to the server. One on the direct road is not.
- A network that blocks UDP still keeps phones away, and the page says so.
- A phone far from the server feels the detour in every turn.

#validation("V-0026")[
  With ports 53282 to 53285 closed on the PC, an iPhone on the home Wi-Fi drives within 5 s of scanning, and so does one on mobile data. With the ports open, a capture on the server shows no driving packet. A flood of invalid packets at 10 Mbit/s of WebRTC on port 53281 does not disturb a race in progress.
]
