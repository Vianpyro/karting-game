#import "../template.typ": adr, validation

== ADR-0028: The race is prepared behind the menu <adr-0028>

*Status:* accepted on 2026-12-26, to validate. Amends #adr("0027").

=== Context

A race used to be built when it started, and thrown away when it ended. On the target PC of #adr("0019"), 489 ms went by between the start and the first complete picture, every time. During most of that wait the window did not answer. Light alone, worked out from the solids as #adr("0027") asks, took more than a third of it.

The menu leaves the computer almost idle, and the owner wants the race on screen as soon as it is asked for.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Build at the start, only faster], [Nothing to keep in memory.], [Even without light, the shapes and the shaders take several frames.],
  [Files worked out in advance, in the download], [Short start.], [A larger download, one more format, and nothing for the tracks of players.],
  [Prepare behind the menu, and keep the result], [Works on any track. The next race starts as fast as the first.], [The memory of a race is taken in the menu too.],
)

=== Decision

What a race is drawn from is called a set. The game prepares one as soon as its first screen is complete, and keeps it from one race to the next. A track file and a look are its key, and two equal keys give the same set. There is one set at a time. When the key changes, the old set goes at once and what was being prepared for another key is dropped.

Shapes, light and places are worked out by a function of the key alone, on the threads that Bevy keeps for long work. The main thread only puts the result in the world, and gives the graphics card a part of the shapes in each frame.

A set has the ten karts of a full grid. Those that do not race are hidden and cast no shadow, so that changing the size of the grid prepares nothing again.

A start is accepted at any time. If the set is not ready, the menu says so, stays alive and gives way to the race once it is. Over the network the server does not wait, and the station joins the race under way. When the look changes during a race, the picture still stops until the new set is there.

The textures of #adr("0027") are computed once the first screen is complete, together with the set.

A shader is only compiled for something that is drawn, in the format of what it is drawn on. A camera of the race therefore draws the whole set in the window, below the menu, as soon as its first shapes arrive. The set is ready when three pictures in a row had everything. The camera then goes away. The menu draws straight into the window like the interface of a race, so both use the same pipelines.

=== Consequences

- The menu takes as much memory on the graphics card as a race.
- A track that cannot be read holds nobody back. The race that asks for it gives the reason.
- A new material needs nothing more, as long as it is in the set and shown to the camera behind the menu. In every look, a test accepts no new pipeline between the moment the set is ready and 5 s after the start of a race, nor in the first pictures of races with 2 and 10 views.
- A start asked before the set is ready waits for the shaders too. It takes about 0.1 s longer than when the first pictures of a race lacked what was still being compiled.
- The texts of a race are still drawn at its start, about 10 ms, because their size depends on the number of views.

Measured on the target PC on 2026-12-26 with a release build, on the house track by night, median of 10 launches, except the first figure, which comes from 7:

#table(
  columns: (1fr, 3cm, 3cm),
  stroke: 0.5pt,
  [*In ms*], [*Before*], [*After*],
  [Start to the first complete picture, once the race is ready], [491], [100],
  [The same, when the start is asked as the menu opens], [1762], [1697],
  [Launch to a complete menu], [398], [395],
  [Launch to a race that is ready], [], [1822],
  [Longest frame of the menu during the preparation], [], [22],
)

What remains of a start asked at once is the time that the textures take, about 1.3 s on every core but one.

These figures come from before the shaders were compiled behind the menu. On 2026-12-27, the same start took 65 ms with a race that is ready instead of 102, and 64 ms instead of 150 when the driver had no shader in its cache, as after an installation (medians of 10 and 4 launches). The race was ready 1955 ms after the launch, and no frame of the menu took more than 25 ms. The game was closed 20 times while it prepared, without a crash.

The race itself is not slower. Over two runs of 9 s per case, the median frame by night went from 2.9 to 2.7 ms with one view and from 8.7 to 8.3 ms with ten views in 4K. The slowest frames (99.9th centile) grew by 5 % at most.

#validation("V-0028")[
  On the target PC, with a build of a release, the race is ready within 3 s of the launch and no frame of the menu takes more than 33 ms while it is prepared. The frame times of V-0019 do not grow by more than 5 %. The same is tried on Windows and macOS, where nothing has been measured.
]
