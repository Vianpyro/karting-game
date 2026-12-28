#import "../template.typ": adr, validation

== ADR-0037: A kart is moved by its four wheels <adr-0037>

*Status:* accepted on 2026-12-28, to validate.

=== Context

Until now a kart was a point with a heading. Steering turned the heading at a rate read from the tuning, and the engine pushed as long as the kart was on the road. A wheel over the edge or in the air changed nothing, and two vehicles could only differ by their figures. The owner wants karts that behave like those of TrackMania, where each wheel acts through the ground under it, and where the place of the weight matters. The simulation must stay cheap enough to replay 30 ticks within a frame (#adr("0011")).

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Keep the point, and add rules for tipping], [Driving stays as it is.], [One rule for each case, which contradict each other on slopes and edges.],
  [Four wheels on springs, written for the game], [Leaning, sliding and jumps follow from the same forces. A vehicle is a row of data.], [Driving has to be tuned again.],
  [Vehicle of a physics engine], [Written and tested by others.], [The reasons of #adr("0002") still hold.],
)

=== Decision

`Body` has an orientation, a spin and the angle of its front wheels. At each tick, every wheel looks for the road under it. A spring carries the kart there, a sideways force resists sliding, and the engine or the brakes push along the wheel. The sum of these forces moves and turns the body, and no other code sets its heading. Contacts between karts are still those of spheres.

The driver turns the front wheels. The furthest angle shrinks with speed, so that full steering turns a kart as fast as before without making it slide. In a drift the front wheels point where the kart is going and the driver steers from there, which keeps the drift from growing into a spin. The charge of a drift only grows while a wheel behind slides.

A driven wheel in the air loses its share of the push. Every wheel on the ground brakes. A wheel that pushes holds the kart less sideways.

`Chassis` says where the wheels and the weight are, and which axle the engine turns. Every vehicle has the same one for now, with a weight too low to tip on a flat road.

Two forces are weaker than in a real vehicle. A push away from the middle turns the kart by half of what it should, or two wheels on the verge would throw a beginner off the road. Braking moves the weight ahead by less than half, because a kart that braked in a turn used to spin. Both are knobs of the workshop.

=== Consequences

- The version of the messages and the format of the recordings go up. An older game cannot join, and older recordings are refused.
- A kart falls as soon as the wheels of one side pass the edge, where its middle had to pass it before.
- Around the track of the house, races of bots are 1.4 to 2.5 % shorter, and vehicles stay within 2 % of each other. A test checks the second figure.
- A tick with ten karts takes 10 µs on the desktop of the owner, against 6.5 µs before.
- A long drift steered to its side loses less speed than before, 21 m/s in place of 17, and its circle is wider.

#validation("V-0037")[
  The owner finds driving at least as good as before on a keyboard, a gamepad and a phone. New players finish their first race without asking how to stay on the road.
]
