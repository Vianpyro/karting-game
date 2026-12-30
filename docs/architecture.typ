#import "template.typ": adr, arch

= Overview

A server runs the race. Each PC or television is a station, which draws one view for each of its local players and predicts the race between two answers of the server. Phones act as controllers of a station (#adr("0010")).

```text
        HTTPS: invitation, phone page, pairing
   +-----------------------------------------------+
   |                                               v
 Phone                                          Server: session, bots, sim
   |                                               ^
   | WebRTC on the local network                   | QUIC: inputs, states, lobby
   v                                               v
 Station: sim (prediction), views, sound  <--------+
   ^
   | keyboard, gamepad
```

For an evening without a network, the station runs the server inside itself and exchanges the same messages in memory.

This document describes the structure. The reasons are in the decision records, and the rules of the game are in `docs/game-design.md`.

= Components <arch-components>

#table(
  columns: (3.2cm, 1fr, 4.2cm),
  stroke: 0.5pt,
  [*Component*], [*Responsibility*], [*May depend on*],
  [`crates/input`], [What a driver can ask of a kart.], [none],
  [`crates/track`], [Parses, validates and samples tracks; exports samples for Blender (#adr("0005"), #adr("0021"), #adr("0040")). Lists the cups (#adr("0030")).], [none],
  [`crates/sim`], [Advances a race by one tick (#adr("0002")).], [`input`, `track`],
  [`crates/replay`], [Records a race, plays it again and goes back in it (#adr("0017")).], [`input`, `sim`, `track`],
  [`crates/bots`], [Chooses an input from what a player could see (#adr("0022")).], [`input`, `sim`, `track`],
  [`crates/director`], [Films a race that nobody drives, simulated a few seconds ahead of what is shown.], [`bots`, `sim`, `track`; `shapes` and `sound` for its tests],
  [`crates/session`], [Lobby, seats, cup, points (#adr("0008")).], [`input`, `sim`, `track`],
  [`crates/shapes`], [The solid shapes of the scenery, once for the eye, the ear and the cameras (#adr("0025")).], [`sound`, `track`],
  [`crates/sound`], [Computes what a race sounds like, without a sound card (#adr("0024"), #adr("0025")).], [none],
  [`crates/prediction`], [The race ahead of the server, and its corrections (#adr("0011")).], [`input`, `protocol`, `sim`, `bots`],
  [`crates/protocol`], [Messages between phone, station and server; generates the TypeScript types.], [`input`, `sim`],
  [`crates/net`], [QUIC, HTTPS and WebRTC (#adr("0003"), #adr("0012"), #adr("0013"), #adr("0026")). Its server half gives each room of `authority` its sockets and its clock. Its front holds the ports while a new server replaces another (#adr("0029")).], [`protocol`, `authority`, `session`, `sim`],
  [`crates/authority`], [The server's loop, without sockets: rooms, inputs received, states sent.], [`protocol`, `session`, `sim`, `track`, `bots`],
  [`apps/server`], [The settings of the server and of the front, as a container for the home server.], [`net`, `track`],
  [`apps/game`], [The station, a Bevy application: prediction, views, sound, devices, debug mode (#adr("0001"), #adr("0011"), #adr("0018"), #adr("0024")).], [all crates],
  [`apps/controller`], [The phone page, in TypeScript.], [generated types],
  [`models/`], [Blender scripts of the karts, their drivers and the race numbers. The build script of `apps/game` checks what they make (#adr("0006"), #adr("0035")).], [none],
  [`tracks/`], [One TOML file per track, and the catalogue of the cups.], [none],
)

A crate is created with its first working code. `tests/architecture/boundaries.sh` reads the crate graph and fails on any dependency missing from this table. Bevy and the library that opens the sound card may appear in `apps/game` only, and the network libraries in `crates/net` only.

`session` does not know about connections. Messages are translated into session commands, which keeps lobby and cup rules testable without a socket.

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
    Racing { race: Race }, // countdown included
    Results { ranking: Ranking },
    Podium { standings: Standings },
}

struct Seat { kart: KartId, points: Points, holder: Holder }

enum Holder {
    Player { player: Player, control: Control },
    Bot,
}

enum Control { Station(StationId), StandIn }
```

Before a race, `session` waits for the players, draws one of their votes and counts three seconds (#adr("0045")). The countdown on the starting line belongs to the race, because pressing drift during it can give a boost. A race exists only in the racing stage, so no code can read a race from the lobby. A bot has no `Control`, since nobody can reconnect to it.

== Kart

```rust
struct Kart {
    body: Body,            // position, velocity, heading
    motion: Motion,
    progress: Progress,    // laps completed, distance from the line
    finished: Option<Tick>,
    boost_until: Tick,
    protected_until: Tick,
    bag: Bag,
}

struct Bag {
    slot: Slot,
    bubble_until: Tick,
    brick: Option<Brick>,  // the last one thrown, until someone meets it
}

enum Motion {
    OnGrid { pressed: Option<Tick> },
    Rolling,
    Drifting { side: Side, charge: Charge },
    Airborne { left: f32 },  // where to put the kart back
    SpunOut { until: Tick },
    Respawning { until: Tick },
}

enum Slot {
    Empty,
    Drawing { until: Tick },
    Holding(Item),
}
```

A kart cannot drift while spun out or hold an item while one is being drawn. A boost, a bubble and the protection after a hit can overlap with any motion. They are therefore expiry ticks, and an expired tick needs no cleanup. What comes out of a box follows from the state of the race (#adr("0057")).

== Station

```rust
struct Table {
    home: Home,               // a room of its own, run in memory
    away: Option<Online>,     // a room of the server, which then replaces it
    view: Option<RoomView>,   // the last one known
}

enum Activity {
    Race(Live),               // a prediction, and at home its recording
    Film(Playback),           // the tape of a race that is over
    Workshop(Timeline),       // development builds only
}

enum LocalPlayer {
    Holding { device: Device, driving: DrivingMode },
    Phone(PhoneKey),          // its page knows how the player drives
}

enum Device {
    Keyboard(Half),
    Gamepad(Entity),
}
```

Two players cannot hold the same half of the keyboard, the same gamepad or the same phone. `LocalPlayers` checks this when a player is added.

A race goes through a room and a prediction in both cases, and only the way their messages travel changes. The room at home answers within the tick, so its races are never corrected. Tests check it. They are also recorded, because the station then knows what every kart was asked at every tick. The workshop goes back in such a recording and drives on from there, which nobody could do in a race shared with others, so it is refused online.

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

Every device, bots and recorded races produce this type. It is defined in `crates/input`.

= Protocol

== Driving packet

A phone sends this packet to its station 60 times per second, on the unordered data channel. It has eight bytes.

#table(
  columns: (2cm, 3cm, 1fr),
  stroke: 0.5pt,
  [*Bytes*], [*Field*], [*Meaning*],
  [0], [version], [Refused when it differs from the station's.],
  [1 to 2], [sequence], [Wraps around; a packet older than the last one is dropped.],
  [3 to 4], [steer], [Signed 16-bit integer from -32767 to 32767, little endian like the sequence.],
  [5], [pedal and buttons], [Two bits for the pedal, one for drift, one for the standings; other bits must be zero.],
  [6], [item uses], [Counter that wraps around. A change means one use.],
  [7], [throw direction], [0 forward, 1 backward.],
)

The station keeps the newest packet of each phone and reads it at each tick. The first packet after a connection sets the item counter without firing.

== Pairing a phone

A station keeps one WebSocket open to the server, which gives it a random token of 128 bits. The token is the fragment of the address in the QR code, and it lasts as long as that connection. The page sends the server the token, its WebRTC offer and the key of the phone. The server hands the offer to the station and returns its answer, or a refusal with a reason.

The key is a random number that the page keeps in the phone. A phone that comes back with the same key takes its place back. The server and the other phones never show it.

The page removes the addresses of the phone from its offer. The station answers with its own, and learns that of the phone from the first datagram. It listens on the first free UDP port from 53282 to 53285, so that a firewall can be opened for it.

The answer also holds the address of the relay (#adr("0026")). The browser uses it when the direct road fails. The phone then writes to the UDP port of the races, and the server passes its packets on to the station, still encrypted, over a QUIC connection that the station keeps open. A sender that has named no known session is ignored.

A connection has four data channels. `drive` is unordered, drops what is lost and carries the packets above. `seat` is reliable and tells the phone its number and colour, or that it waits for the next race. `standings` is reliable too and tells it the ranks of the race on the screen, at most ten times per second. `menu` is reliable and goes both ways. The game says on it whether its menu is open, and whether its station may start a race. The phone sends what its player presses, which are the arrows, OK, back, the next page, ready and the start of a race. The station ignores what its menu does not allow, and keeps at most a hundred presses for a game that is late. An older page does not open these last two, and an older game ignores them.

== Inputs and states

A station sends a datagram 60 times per second. It holds, for each local player, the inputs of every tick the server has not acknowledged, up to 30. The server answers 60 times per second with the state of the race at one tick, what each kart was last asked for, and the first tick for which it has nothing from this station.

An input takes three bytes, which can also say that nobody drives, and the station drives with what those bytes say, so that both sides use the same steering. The state is sent exactly as it is. Ten karts take about 600 bytes, which leaves room in one datagram, and a station that starts again from an exact state finds the same race as the server. A state that no race could reach is refused.

== Replacing the server

Several servers can run behind one front, which holds the public ports (#adr("0029")). The first two bytes of a QUIC connection identifier are the number of a server, and the front passes the packet to it. It puts 19 bytes before each packet, which hold a kind and the address of the client, so that a server still sees who writes.

New rooms open on the server that started last. The others end their races and give it their rooms. A station whose room moves is cut, asks for a ticket with the same code and enters the same room.

== Versions

The server answers on `/versions` with its version, that of its rooms and the newest release (#adr("0039")). Every other message may change between two versions, and this one may not.

== Session messages

Each pair of programs has tagged unions, one for each direction, defined in `crates/protocol`. They cover joining and returning, names, votes, who decides, the size of the grid, the start of a race, the results, and refusals with a reason that can be shown. The versions of both programs are compared in the first message.

= Threads and timing

The network, the sound and the loading of files run on their own threads and exchange messages with the game through bounded channels. A full channel drops driving input, and closes the connection that filled it with other messages. The inputs of phones are the exception. Their thread keeps the newest packet of each phone, and the game takes it at each tick, because a queue would only add delay.

What a race is drawn from is prepared behind the menu, on the threads of Bevy for long work, and kept from one race to the next (#adr("0028")). A camera draws it below the menu until all its shaders are compiled. The tiles then show a race of bots in it, which is never the race of a player (#adr("0031")).

Players who do not hear the race can see its sounds. Rays leave the karts that make a noise, and dots stay for half a second where they land (#adr("0034")). Without this setting, nothing of it runs.

The server runs 120 ticks per second. A station runs as many ticks as real time requires, up to fifteen per frame, and draws as often as it can or as the player's cap allows (#adr("0014")). Its clock runs up to 10 % faster or slower so that its inputs reach the server two ticks before they are needed. The worst moment of each half second decides, and a station that is late hurries at once.

On a television with phones, the target of 80 ms from touch to picture is split as follows. These are estimates until the spike measures them.

#table(
  columns: (1fr, 3cm),
  stroke: 0.5pt,
  [*Step*], [*Estimate*],
  [Touch sampling and sending], [15 ms],
  [Wi-Fi], [5 ms],
  [Wait for the next tick, and interpolation], [13 ms],
  [Drawing and output at 60 Hz], [25 ms],
  [Television in game mode], [15 ms],
)

= Views <arch-views>

A station draws one view per local player. Two views may also be stacked, at the player's choice.

#table(
  columns: (2.4cm, 2.4cm, 3.4cm, 1fr),
  stroke: 0.5pt,
  [*Local players*], [*Grid*], [*View in 4K*], [*Free cells*],
  [1], [1 × 1], [3840 × 2160], [none],
  [2], [2 × 1], [1920 × 2160], [none],
  [3 to 4], [2 × 2], [1920 × 1080], [bottom right at 3 players],
  [5 to 6], [3 × 2], [1280 × 1080], [bottom centre at 5 players],
  [7 to 9], [3 × 3], [1280 × 720], [centre at 7 and 8, bottom centre at 7],
  [10], [4 × 3], [960 × 720], [the two in the centre],
)

Views go around the free cells, which show the map and the standings to everyone. No view is made smaller to free a cell. Up to four players, each view has its own map in a corner. With six or nine there is no free cell, and the map comes with the standings when a player asks for them.

A button of each device shows the standings in the view of its player for as long as it is held. It does not reach `sim`, and a phone sends it in the driving packet so that a lost one is made up for.

A view sees at least 75° from left to right. A wide one sees 60° from bottom to top, and a narrow one sees higher to keep the 75°, so that two views side by side show the turns.

The map has north at the top for everyone. Karts on it have their number and colour, and those ahead cover the others. A fork whose file says `visibility = "hidden"` is left out, and a kart on it shows beside it on the lap.

Every view shows its player's name, number and colour, their rank, lap and item. The phone shows the same colour and number. Numbers are always present because ten colours cannot all be told apart by everyone.

A player keeps the same cell for the whole cup.

All the views of a screen are drawn in a single pass over the picture of the window, each in its own rectangle, and their interfaces in a second one. The camera of the last view draws both, because the positions of the objects are sent to the graphics card just before it starts. A camera that drew earlier would show them where they were one frame ago. A pass for each view costs more on the target PC of #adr("0019"), since the card has to load and store the whole picture every time.

= Security

The server is reachable from the Internet, and stations accept packets from the local network. Every input from outside is treated as hostile.

- A room is entered with an invitation, exchanged over HTTPS for a ticket that works once (#adr("0012")). A phone is paired with the token of the QR code (#adr("0013")).
- The relay forwards only between a station and the senders that named one of its sessions, at a limited rate. It cannot read what it forwards (#adr("0026")).
- The server alone decides positions, hits and results. A modified station can only send inputs, which have the same limits as everyone's.
- The server makes one kind of request to the outside, to ask GitHub for the newest release (#adr("0039")). Its address is a constant of the program, and a game cannot make it ask more often.
- WebSocket requests whose `Origin` is not the configured name are refused.
- Connections, rooms, attempts and messages are limited per address and in total. A message has a maximum size, checked before it is decoded. A connection that exceeds a limit is closed.
- Names have 1 to 16 visible characters and are always drawn as text.
- Nothing about players is written to disk (#adr("0008")). Logs hold no name, and addresses only for refused attempts, for 7 days.
- The front and its servers trust each other, on a private network that nothing else may join (#adr("0029")). The front publishes only the page and the UDP port.
- The server's container has no privilege, a read-only disk and limits on memory and processor. It shares nothing with the home server's other services.

= Tests

The gates applied to every change are in #adr("0016"). Each component is tested as follows.

- `track`: property tests on generated tracks, one refusal test per validation rule, and every file of `tracks/`.
- `sim`: recorded races compared by state hash, and scenarios for each item and each motion.
- `session`: random sequences of joins, losses and returns across a full cup.
- `protocol`: round trips, fuzzing, and the same test vectors read by Rust and TypeScript.
- `director`: the rhythm of its shots over 12 races drawn from fixed seeds.
- `authority` and prediction: bots on several stations over a simulated network that delays, loses and reorders packets.
- `apps/game`: pictures compared with reference ones, and frame times measured on the reference machine and on the target PC of #adr("0019") at each milestone.
- `apps/controller`: Chromium and WebKit in CI, and a real iPhone at each milestone.
