#import "../template.typ": adr, validation

== ADR-0044: Manual acceleration has no speed limit <adr-0044>

*Status:* accepted on 2026-12-29, to validate.

=== Context

Every kart stopped gaining speed at 25 m/s. Above that, the engine braked, even down a slope with the accelerator held. The straight parts of a track were a wait, and nobody had to measure the accelerator or the brake. The owner wants an acceleration closer to that of TrackMania, without a limit, that beginners can still manage.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [A higher limit for everybody], [One number.], [Beginners leave the road, and straight parts are still a wait.],
  [No limit for everybody], [Same rules for all.], [Automatic acceleration never lets go, so it would enter every turn too fast.],
  [No limit with manual acceleration], [Whoever measures the accelerator gains from it. Automatic acceleration drives as before.], [Two players of one race do not have the same speed.],
)

=== Decision

Automatic acceleration holds 25 m/s, as before.

With manual acceleration, the engine pushes as before up to about 23 m/s. It then keeps a weaker push, which fades until the air holds it back at 38 m/s on a flat road (`open_speed`). Slopes add to it or take from it. Above 38 m/s only the air slows the kart, so speed gained in a descent or from a boost lasts.

A boost adds as much to a fast kart as to one at 25 m/s. Without that, a boost would have braked a kart that was already above 33 m/s.

Every other bot accelerates by hand, so that players of both kinds have someone to race. It aims for the open speed when its way is free. It slows down before a crest that would throw it off the road, and while it goes round another kart. In a drift it holds back as automatic acceleration does, or the kart would roll over. The two new values can be changed during a race with the tuning tools, like the others.

=== Consequences

- Driven by bots that never tip in a drift, a race around the house takes 83 to 88 s with manual acceleration, depending on the vehicle. It takes 96 to 101 s with automatic acceleration.
- In a race of ten bots around the house, those who accelerate by hand finish about ten seconds before the others.
- A manual drift can already roll a kart over (#adr("0037")). It does so sooner at these speeds.
- The version of the rooms and the format of the recordings go up.

#validation("V-0044")[
  A player who drives with manual acceleration brakes before the sharp turns of both tracks, and prefers it after a few races. A beginner with automatic acceleration still finishes without falling more than before.
]
