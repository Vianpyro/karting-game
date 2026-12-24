#import "../template.typ": adr, validation

== ADR-0003: Phones as browser controllers over WebRTC <adr-0003>

*Status:* proposed, to validate.

=== Context

Players join by scanning a QR code, mostly with iPhones, and install nothing. While driving, only the newest input matters. A transport that resends a lost packet before delivering the next one turns a short Wi-Fi loss into a visible freeze.

=== Options considered

#table(
  columns: (3cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [WebSocket only], [Simplest; works everywhere.], [Ordered and reliable, so one loss delays every later input.],
  [WebRTC data channel], [Unordered delivery without retransmission; long supported by Safari.], [Needs an offer and answer exchange; a larger protocol on the station.],
  [WebTransport], [Datagrams with a simpler model.], [On iPhones only since iOS 26.4, with reports of unsettled behaviour.],
)

=== Decision

Each phone holds two links. A WebSocket to the server carries what must arrive, namely joining, settings, lobby actions and the WebRTC exchange (#adr("0013")). A data channel to the station, unordered and with zero retransmissions, carries driving input 60 times per second. The server handles the first with `axum`, and the station the second with `str0m`, on a thread separate from the game.

Every input packet is complete on its own. It holds a sequence number, the steering, the pedal, the drift button, and a counter of item uses with the direction of the last one. An item press lost in one packet is recovered from the counter in the next.

Touch or tilt steering, and automatic or manual acceleration, are resolved on the phone. The station receives the same packet in all four cases, and the packet carries the same input as a keyboard or a gamepad.

The controller is TypeScript in strict mode built by Vite, without a UI framework, since it has three screens. WebSocket messages are JSON, with TypeScript types generated from the Rust ones. The input packet is a fixed binary layout checked on both sides against the same test vectors.

=== Consequences

- There is no second path for driving input. If the data channel cannot open, the phone says so and names the likely cause, such as a guest Wi-Fi that isolates devices.
- Safari cannot lock the screen orientation, and steering by tilt would make the page flip. The page therefore draws its controls in landscape relative to the device whatever the viewport reports, and reads gravity in device axes.
- Safari offers no vibration, so hits are shown on the television and by a flash on the phone.

#validation("V-0003")[
  On real iPhones, the data channel opens on the home Wi-Fi within 2 s of joining. Steering by tilt through 60 degrees each way does not disturb the page. The delay from touch to television, filmed at 240 frames per second with the television in game mode, is at most 80 ms at the median.
]
