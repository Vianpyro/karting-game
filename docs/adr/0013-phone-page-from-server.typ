#import "../template.typ": adr, validation

== ADR-0013: The phone page comes from the server <adr-0013>

*Status:* accepted on 2026-12-24, to validate. Supersedes #adr("0004").

=== Context

#adr("0004") gave the PC a certificate for a name that resolves to its private address. That was right for one PC. Now that any family PC can be a station (#adr("0010")), each would need its own name, certificate and renewal. The home server is public and already has a trusted certificate.

=== Options considered

#table(
  columns: (3.4cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [One name and certificate per PC (#adr("0004"))], [Works without the server.], [To set up on every PC; routers and Private Relay may block private addresses under public names.],
  [Page and signalling from the server, input straight to the station], [Nothing to set up on a PC; input stays on the local network.], [The server must be reachable to pair a phone.],
  [Everything through the server], [Works from any network.], [Every input makes a detour, over the Internet for a station outside the home.],
)

=== Decision

The server delivers the phone page over HTTPS. The station shows a QR code with a pairing token in the URL fragment. The server relays the WebRTC offer and answer between the phone and that station, then takes no further part. Driving input goes from the phone to the station over the local network, as described in #adr("0003").

=== Consequences

- A PC needs no domain, certificate or fixed address. Its firewall must accept UDP from the local network.
- Without the server, phones cannot be used. Keyboards and gamepads still can.
- The phone and the station must be on the same network. There is no relay for the others, and the page says so.

#validation("V-0013")[
  An iPhone on the home Wi-Fi pairs with a PC within 3 s of scanning, with Private Relay on and then off. A capture shows no driving packet going through the server.
]
