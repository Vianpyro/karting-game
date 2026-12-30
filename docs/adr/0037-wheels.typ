#import "../template.typ": adr, validation

== ADR-0037: A kart is moved by its four wheels <adr-0037>

*Status:* accepted on 2026-12-28, to validate. Amends #adr("0036").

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

`Body` has an orientation, a spin and the angle of its front wheels. At each tick, every wheel looks for the road under it. A spring carries the kart there, a sideways force resists sliding, and the engine or the brakes push along the wheel. The sum of these forces moves and turns the body, and no other code sets its heading. For its contacts with others, each kart has two balls for its body and one for each wheel, so that a push on a corner turns it. Two karts side by side push each other along the ground, since wheels of different sizes would otherwise lift one kart over the other.

The driver turns the front wheels. The furthest angle shrinks with speed, so that full steering turns a kart as fast as before without making it slide. In a drift the front wheels point where the kart is going and the driver steers from there, which keeps the drift from growing into a spin. The charge of a drift only grows while a wheel behind slides.

A driven wheel in the air loses its share of the push. Every wheel on the ground brakes. A wheel that pushes holds the kart less sideways.

`Chassis` says where the wheels are, how large and heavy they are, how high the body carries its weight, and which axles the engine turns. The centre of gravity, the inertia and the share of each wheel follow from these. Each vehicle has its own, with the wheels of its model:

#table(
  columns: (1fr, 1fr, 1fr, 1fr),
  stroke: 0.5pt,
  [*Vehicle*], [*Centre of gravity*], [*Tips beyond*], [*Driven wheels*],
  [Clockwork], [0.46 m], [1.67 g], [Rear],
  [Soapbox], [0.53 m], [1.44 g], [Front],
  [Racer], [0.39 m], [2.04 g], [Rear],
  [Tractor], [0.56 m], [1.21 g], [All],
)

With a boost, full steering tips the soapbox and the tractor. Without one it tips none of them. A bar between the two wheels of an axle keeps a kart from leaning much before that.

Weight becomes a fifth quality, so a vehicle now has 15 points in all. The heavier of two karts that touch moves less, and a tractor pushes a soapbox 1.7 times as far as itself. Weight changes nothing for a kart alone. A point of speed is worth 0.75 % of the top speed, down from 1.5 %, because a kart that tips earlier also loses time in the turns.

A player who chose nothing gets the clockwork, which never rolls over in a turn. Before, the vehicle followed from the place on the grid, and a beginner could get the tractor. Bots still take turns with every vehicle. The computer remembers the vehicle and the driver of the first player who holds one of its devices.

The body touches the ground at twelve points. Under the edge of the road, a wheel or a point of the body is pushed out by the side of the road instead of being lifted through it. A kart whose body touches it while no driven wheel does is stranded, and one that then lies on its side stays so when it hops or when a wheel brushes the road. After one second it goes back to the middle of the road where it is, waits as after a fall, and is protected for two seconds, during which contacts push it without turning it. In the air, the brake stops the rotation of a kart and steering does nothing.

Three limits on the sideways force keep beginners on their wheels:

- With automatic acceleration, a drift turns no faster than what tips the kart. With manual acceleration it has no such limit, and a drift held to its side for a second rolls the soapbox and the tractor over. The input says which one the player uses.
- A kart that comes out of a drift, or was touched at less than 10 m/s, settles. Until its slide ends, its wheels hold it with three quarters of what would tip it. A harder contact has no limit.
- The same limit applies to a protected kart.

While a kart settles, its four wheels are limited together. Limiting each of them alone left no difference between the axles to straighten the kart, and one that braked out of a drift spun around, then tipped. For the same reason the brakes push along the kart, whatever the angle of its front wheels.

Two forces are weaker than in a real vehicle. A push away from the middle turns the kart by half of what it should, or two wheels on the verge would throw a beginner off the road. Braking moves the weight ahead by less than half, because a kart that braked in a turn used to spin. Both are knobs of the workshop.

=== Consequences

- The version of the messages and the format of the recordings go up. An older game cannot join, and older recordings are refused. The page of a phone sends the acceleration mode too, so the version of the pairing goes up. The server has to be updated with the game, or phones and rooms do not connect.
- A kart falls as soon as the wheels of one side pass the edge, where its middle had to pass it before.
- Around the track of the house, races of bots last as long as before within 1 %, and vehicles stay within 2 % of each other. A test checks the second figure. Another one checks that ten bots finish without rolling over.
- A tick with ten karts takes 12 µs on the desktop of the owner, against 6.5 µs before.
- A drift with automatic acceleration can hardly be tightened at full speed in the tractor, since a drift that is not steered is already close to its limit.

#validation("V-0037")[
  The owner finds driving at least as good as before on a keyboard, a gamepad and a phone. New players finish their first race without asking how to stay on the road.
]
