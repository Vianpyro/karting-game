#import "../template.typ": adr, validation

== ADR-0049: Karts drift alone with automatic driving <adr-0049>

*Status:* accepted on 2026-12-29, to validate.

=== Context

A boost is earned by holding the drift button through a turn. Beginners do not know the button, or have enough to do with steering, so they never see a boost. The owner wants karts that drift alone for them, without taking away the advantage of players who drift themselves.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [The device presses the button for the player], [Nothing changes in the simulation.], [It does not know how the kart moves, and the page of the phone would need the same rules.],
  [A choice of its own, beside the acceleration], [Every combination is possible.], [Four modes to explain to a beginner. The phone packet changes.],
  [A part of automatic driving], [One choice, and nothing to learn. The inputs do not change.], [Nobody can hold the accelerator and let the kart drift alone, or the opposite.],
)

=== Decision

Automatic driving now covers the accelerator and the drift. Everyone has it at first, and manual driving leaves both to the player.

With it, a kart drifts alone once it is steered beyond 80 % to the same side for 0.25 s, without braking. The drift ends after 0.25 s without steering, or at once on the brake or when the kart is steered to the other side. The short wait keeps it alive for those who tap a key. It charges up to the small boost and no further. A player who presses the button takes the drift over, with the large boost and the usual steering.

This drift is gentler than that of the button. The wheels behind keep a grip of 12, against 3.5, and the kart turns 1.2 times as fast as it would by rolling, in proportion to the steering. With the grip of a usual drift, the kart first went wide, then turned too much and lost up to 5 m/s.

=== Consequences

- Simulated beginners, who see 9 to 13 m ahead and react late, were measured with every vehicle. Around the house they are 1.5 s faster on a keyboard and 1.0 s on a phone, and on the roller coaster 3.2 s and 0.6 s. They earn about ten boosts per race, where they had none.
- They fall a little more around the house, 12 times in 120 races against 4, and less on the roller coaster, 73 times against 96.
- Bots that drive automatically follow the same rules. They hold the button in most turns, so they drift alone for less than half a second per race.
- A kart that drifts alone into a wall stops drifting, without a boost, and does not start again along it.
- The format of the tapes goes up too, because they tell who drifts. Older ones are still read.
- The version of the rooms and the format of the recordings go up, so the server has to be updated with the game. The phone packet does not change.
- The delays, the grip and the turn are knobs of the workshop.

#validation("V-0049")[
  A beginner with automatic driving gets boosts in their first race without being told about the drift, and does not feel that the kart steers against them.
]
