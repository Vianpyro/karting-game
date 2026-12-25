#import "../template.typ": adr, validation

== ADR-0018: A debug mode in every build <adr-0018>

*Status:* accepted on 2026-12-24, to validate.

=== Context

The owner wants to see what the simulation, the picture and the computer are doing while playing, and to change the driving without compiling again. A friend who meets a bug should be able to send enough to reproduce it. None of this may help anyone cheat, or slow down the game of those who do not use it (#adr("0014")).

=== Options considered

#table(
  columns: (3.4cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Development builds only], [Nothing to protect in the released game.], [A friend cannot report a bug from their own PC.],
  [Everything in every build], [One version to test.], [Pause, teleport and tuning in the hands of any player.],
  [Observe in every build, change in development builds], [Reports from anyone, and no command to abuse.], [Two builds to test.],
)

The windows use `bevy_egui`. With the widgets of Bevy, the tables, text fields and movable windows would have to be written and maintained here.

=== Decision

F3 opens the debug mode in every build. It shows the race, the karts, the frame times and the messages of the program, draws what the simulation uses over the picture, and saves a report with the recording of the race (#adr("0017")).

Pausing, going back, moving a kart, tuning and opening a recording need the `workshop` feature. It belongs to `apps/game`, is off by default, and must stay off in a released build. The simulation has a single version, without any feature.

The values that decide how driving feels are one validated `Tuning` that the race carries. It never goes through the protocol, and the server always builds its own.

What is shown comes from the simulation itself. The forces, for example, are computed by the function that moves the karts. A tool that has to estimate says so and gives the reason.

During an online race, the debug mode will only describe the karts of its own station. After the finish it may describe all of them.

=== Consequences

- CI checks and tests the game with and without `workshop`.
- `bevy_egui` has to follow each new version of Bevy before the game can.
- The recording runs in every race, since a report has to hold what came before the bug.
- The server protects an online race. A modified station can still read the state that prediction needs (#adr("0011")).

At 1920 × 1080 with one view, on the reference machine, with the build of players:

#table(
  columns: (1fr, 3cm, 3cm),
  stroke: 0.5pt,
  [*Case*], [*Median*], [*99th centile*],
  [Without the debug mode], [2.28 ms], [3.73 ms],
  [Closed], [2.26 ms], [3.72 ms],
  [Open, performance profile], [2.75 ms], [3.92 ms],
  [Open, driving profile], [2.94 ms], [4.34 ms],
)

The `workshop` feature adds about 0.2 to 0.4 ms even when closed, mostly to time the graphics card.

#validation("V-0018")[
  In play with a keyboard and gamepads, typing in a window never drives a kart, and the owner can change the grip, go back one turn and try it again without leaving the race.
]
