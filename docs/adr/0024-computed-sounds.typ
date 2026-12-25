#import "../template.typ": adr, validation

== ADR-0024: Sounds are computed while playing <adr-0024>

*Status:* accepted on 2026-12-25, to validate.

=== Context

A race lasts minutes and an evening lasts hours, so an engine that loops over a recording soon tires. Up to ten karts are heard at once, from one pair of speakers or in the headphones of one player. More vehicles and more kinds of ground will come, and each should sound different without a new recording. The code is under the AGPL, and a file from elsewhere would bring its own licence.

The race that a station shows is ahead of the server and gets corrected (#adr("0011")). In 16 simulated races of a minute, with 80 ms of round trip and 2 % of loss, 168 boosts out of 737 never appeared in the events of the station. One was missing from the state of the karts.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Free recordings], [Real engines, no synthesis to write.], [One licence to follow per file, loops that are heard as loops, and new files for each vehicle.],
  [Files written by a script], [No licence, and any player of files reads them.], [As repetitive as recordings.],
  [Computed while playing, through the sound of Bevy], [No other library to choose.], [Bevy plays one source per entity, while the mix needs every kart at once to share the loudness between them.],
  [Computed while playing, in a crate of its own], [Never the same twice. An engine is a few numbers. Tests can listen to the samples.], [Everything has to be written, and judged by ear.],
)

=== Decision

`crates/sound` turns a description of the race into samples, and knows neither Bevy nor `sim`. `apps/game` describes the race at each tick and sends that to the thread of the sound card through a bounded channel. `rodio` opens the card.

An engine and a ground are rows of data. Their values carry a margin, from which each kart draws its own, and which lets them drift slowly during the race. A new vehicle is a new row. Boosts, contacts and falls each have several recipes, and the same one is never played twice in a row. The countdown is always identical, because players time their start on it.

Sounds follow the state of the karts, which corrections repair. The same sound of the same kart then waits a quarter of a second, the most a station can be ahead of the server. Contacts leave no trace in the state and come from the events.

With one view, the sounds surround the player as they would in headphones. With several, a kart is heard on the side of the screen where its view is, and a kart without a view on the side of the nearest one. The more views there are, the quieter each engine. A limiter holds the peaks.

=== Consequences

- The mix of ten karts takes 2.4 % of a core with one view and 1.7 % with ten, on the development PC.
- A computer without a sound card plays in silence.
- Linux needs the library of ALSA, which desktop systems already have.
- A contact that the server alone saw stays silent, about 3 % of them in the same simulation.
- Each player can change the loudness of eight layers, how clear the karts are and how much they vary. The mixer applies these to the same recipes.

#validation("V-0024")[
  Tests check that a corrected fall is heard once, that a boost known late is heard, that no sample passes the ceiling, and that engines of the same row differ. The owner judges the sounds by driving, then in a recorded race of thirty minutes at low volume. The cost is measured on the target PC of #adr("0019").
]
