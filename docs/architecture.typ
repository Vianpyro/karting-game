#import "template.typ": adr, arch

= Overview

One PC runs the game and draws it on a television. Phones on the same Wi-Fi open a page served by that PC and act as controllers. No component runs on the Internet.

```text
Phone page --- WebSocket: lobby, settings -----+
     |                                         v
     +-------- data channel: driving -------> net
                                               |
                                               v
                                 bots -----> session
                                               |  one input per kart
                                               v
                                              sim
                                               |  state and events
                                               v
Television <------- views, sound ------------ host
```

This document describes the structure. The reasons are in the decision records, and the rules of the game are in `docs/game-design.md`.

= Components

#table(
  columns: (3.2cm, 1fr, 3.6cm),
  stroke: 0.5pt,
  [*Component*], [*Responsibility*], [*May depend on*],
  [`crates/track`], [Parses, validates and samples tracks; exports samples for Blender (#adr("0005")).], [none],
  [`crates/sim`], [Advances a race by one tick (#adr("0002")).], [`track`],
  [`crates/bots`], [Chooses an input from what a player could see.], [`sim`, `track`],
  [`crates/session`], [Lobby, seats, cup, points (#adr("0008")).], [`sim`, `track`, `bots`],
  [`crates/protocol`], [Messages between phone and host; generates the TypeScript types.], [none],
  [`crates/net`], [HTTPS, WebSocket and WebRTC (#adr("0003"), #adr("0004")).], [`protocol`],
  [`apps/host`], [Bevy application: window, views, sound, and the wiring of the others (#adr("0001")).], [all crates],
  [`apps/controller`], [The phone page, in TypeScript.], [generated types],
  [`models/`], [Blender scripts and the model manifest (#adr("0006")).], [exported samples],
  [`tracks/`], [One TOML file per track.], [none],
)

A CI check reads the crate graph and fails on any dependency missing from this table. Bevy may appear under `apps/host` only, and the network libraries under `crates/net` only.

`session` does not know about connections. The host translates network messages into session commands, which keeps lobby and cup rules testable without a socket.

= Types that carry the rules

The sketches below fix the shape of the state. Field names may change during implementation.

== Session

```rust
enum Session {
    Lobby(Lobby),
    Cup(Cup),
}

struct Cup {
    seats: Seats,          // 1 to 10, fixed for the cup
    tracks: CupTracks,     // at least one
    stage: Stage,
}

enum Stage {
    Countdown { race: Race, starts_at: Tick },
    Racing { race: Race },
    Results { ranking: Ranking },
    Podium { standings: Standings },
}

struct Seat { kart: KartId, points: Points, holder: Holder }

enum Holder {
    Player { player: Player, control: Control },
    Bot,
}

enum Control { Phone, StandIn }
```

A race exists only during the countdown and the racing stage, so no code can read a race from the lobby. A bot has no `Control`, since nobody can reconnect to it.

== Kart

```rust
struct Kart {
    body: Body,            // position, velocity, heading
    motion: Motion,
    effects: Effects,      // expiry ticks: boost, shield, slowed, protected
    item: ItemSlot,
    course: Course,
}

enum Motion {
    Rolling,
    Drifting { side: Side, charge: Charge },
    Airborne,
    SpunOut { until: Tick },
    Respawning { until: Tick },
}

enum ItemSlot {
    Empty,
    Drawing { until: Tick },
    Holding(Item),
}

enum Course {
    Running(Progress),
    Finished { at: Tick },
}
```

A kart cannot drift while spun out or hold an item while one is being drawn. Boost, shield, slowing and the protection after a hit can overlap with any motion. They are therefore expiry ticks in `Effects`, and an expired tick needs no cleanup.

== Input

```rust
struct DriveInput {
    steer: Steer,          // -1.0 to 1.0, checked on construction
    pedal: Pedal,
    drift: Button,
    item: Option<Throw>,
}

enum Pedal { Accelerate, Coast, Brake }
enum Button { Up, Down }
enum Throw { Forward, Backward }
```

Phones, bots and recorded races all produce this type.

= Protocol

== Driving packet

The packet has eight bytes, sent 60 times per second on the unordered data channel.

#table(
  columns: (2cm, 3cm, 1fr),
  stroke: 0.5pt,
  [*Bytes*], [*Field*], [*Meaning*],
  [0], [version], [Refused when it differs from the host's.],
  [1 to 2], [sequence], [Wraps around; a packet older than the last one is dropped.],
  [3 to 4], [steer], [Signed 16-bit integer, little endian like the sequence.],
  [5], [pedal and drift], [Two bits for the pedal, one for drift; other bits must be zero.],
  [6], [item uses], [Counter that wraps around. A change means one use.],
  [7], [throw direction], [0 forward, 1 backward.],
)

The host keeps the newest packet of each phone and reads it at each tick. The first packet after a connection sets the item counter without firing.

== Session messages

Each direction has one tagged union, defined in `crates/protocol`. The phone sends `Join`, `Resume`, `SetName`, `SetControls`, `Offer`, and, for the host player, `SetGrid`, `StartCup` and `StartNextRace`. The host sends `Welcome`, `Answer`, `Lobby`, `Driving`, `Results` and `Refused`, the last with a reason the page can explain.

= Threads and timing

The network runs on its own thread with its own runtime, and exchanges messages with the game through bounded channels. A full channel drops driving packets, and closes the connection that filled it with session messages. The game thread runs as many 1/60 s ticks as real time requires, up to four per frame. Beyond that the race slows down, which avoids a spiral of late frames.

The target of 80 ms from touch to picture is split as follows. These are estimates until the spike measures them.

#table(
  columns: (1fr, 3cm),
  stroke: 0.5pt,
  [*Step*], [*Estimate*],
  [Touch sampling and sending], [15 ms],
  [Wi-Fi], [5 ms],
  [Wait for the next tick, and interpolation], [25 ms],
  [Drawing and output], [17 ms],
  [Television in game mode], [15 ms],
)

= Views <arch-views>

#table(
  columns: (2.4cm, 2.4cm, 3.4cm, 1fr),
  stroke: 0.5pt,
  [*Players*], [*Grid*], [*View in 4K*], [*Free cells*],
  [1], [1 × 1], [3840 × 2160], [none],
  [2], [2 × 1], [1920 × 2160], [none],
  [3 to 4], [2 × 2], [1920 × 1080], [one at 3 players],
  [5 to 6], [3 × 2], [1280 × 1080], [one at 5 players],
  [7 to 9], [3 × 3], [1280 × 720], [two at 7, one at 8],
  [10], [4 × 3], [960 × 720], [two],
)

Free cells show the map and the standings. Every view shows its player's name, number and colour, their rank, lap and item. The phone shows the same colour and number. Numbers are always present because ten colours cannot all be told apart by everyone.

A player keeps the same cell for the whole cup.

= Security

The host listens on the local network only. Anyone on that network can reach it, so its inputs are treated as untrusted.

- Joining needs the 128-bit room token from the QR code. A new one is drawn at each launch.
- WebSocket requests whose `Origin` is not the configured name are refused.
- The host accepts at most 20 connections, 20 session messages per second each and 16 KB per message, and 120 driving packets per second per phone. A connection that exceeds a limit is closed.
- Names have 1 to 16 visible characters and are always drawn as text.
- Certificate and key handling is described in #adr("0004"). Nothing about players is stored on disk (#adr("0008")).

= Tests

- `track`: property tests, and one refusal test per validation rule.
- `sim`: recorded races compared by state hash, and scenarios for each item and each motion.
- `session`: random sequences of joins, losses and returns across a full cup.
- `protocol`: the same test vectors read by Rust and TypeScript.
- `net`: a headless browser joins, drives and reconnects. Safari on a real iPhone is checked by hand at each milestone.
- `host`: the benchmark scene of #adr("0007") is run on the reference PC at each milestone, since CI machines have no comparable GPU.
