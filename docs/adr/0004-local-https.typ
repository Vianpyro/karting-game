#import "../template.typ": adr, validation

== ADR-0004: HTTPS on the local network with an owned domain <adr-0004>

*Status:* accepted on 2026-12-24, to validate.

=== Context

Browsers give motion sensors and the screen wake lock only to pages served over HTTPS with a certificate the phone trusts. The host lives on a home network. The project owner already has a domain and certificates.

=== Options considered

#table(
  columns: (3.4cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Owned domain resolving to the PC's private address], [Trusted by every phone; the game stays on the local network.], [Needs a DNS record and a renewed certificate.],
  [Controller page hosted on the Internet], [No certificate at home.], [Needs a public signalling service to protect and keep running.],
  [Private certificate authority], [No domain needed.], [A profile to install and approve on each phone.],
)

=== Decision

A subdomain resolves to the PC's fixed local address. The host terminates TLS itself, and reads the certificate and key from paths given in its configuration. Obtaining and renewing the certificate, through a DNS challenge, stays outside the game.

At startup the host refuses a certificate that has expired or does not cover the configured name, and a key file that other users can read. The domain, the certificate and the key are not in the repository.

The QR code holds the room token in the URL fragment, which browsers do not send in HTTP requests.

=== Consequences

- The PC needs a reserved address, and its firewall opens one TCP port and one UDP port to the local network.
- Some routers drop public DNS answers that contain private addresses. A record in the home's own DNS resolver avoids this, and also covers an Internet outage.
- iCloud Private Relay may get in the way of a local address reached by a public name. This has to be tried on a real phone.

#validation("V-0004")[
  An iPhone that has never visited the page opens it from the QR code without a warning, with Private Relay on and then off, and is offered the motion permission.
]
