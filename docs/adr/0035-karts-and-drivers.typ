#import "../template.typ": adr, validation

== ADR-0035: Karts and drivers are put together in the game <adr-0035>

*Status:* accepted on 2026-12-27, to validate.

=== Context

The owner chose four shapes of kart and ten wooden peg drivers from their renders: a wind-up toy, a soapbox, a racing car of the thirties and a tractor. Any driver sits in any kart, in the colours of any place on the grid, with a race number. Players will later choose their kart, and change the hat, the skin or the clothes of their driver. #adr("0006") has the models made by Blender, but says neither how they reach the game nor who checks them.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [One model for each kart, driver and colour], [The game only loads files.], [Four hundred of them already, and many more with clothes to choose.],
  [Files loaded by the game when it starts], [The loader of Bevy.], [A missing part shows only once the game runs, and the models arrive after the first screen.],
  [Parts checked and laid out when the game is built], [A missing part stops the build. The parts are there at once, on any thread.], [A build script to keep.],
)

=== Decision

The scripts of `models/` write every part once in a single glTF file: bodies, bonnets, wheels, the peg, hats and numbers. The name of a material holds what the surface is made of, and what gives it its colour: itself, the kart, the accent, the wood of the driver or the headlights. The scripts bake only the shade of the creases, on each part alone because parts move.

The build script of `apps/game` takes the place of the manifest of #adr("0006"). It refuses a file with a part missing, a part the game does not know or a part over its budget of triangles, then writes the parts as constants. The game joins them for each place of the grid. A kart is one shape, its wheels and its key are others that turn, and its driver is one more on its seat, so that any driver goes with any kart. Each kart casts one shadow with its driver.

A wheel turns by the distance that its kart covers on the screen, so the simulation, the recordings and the network know nothing of wheels.

In the CI, Blender runs once for all the jobs, and only when the models have changed.

=== Consequences

- A clone needs `models/build.sh` before the first build. Without Blender, the file can be taken from a run of the CI.
- `cargo mutants` builds in a copy of the repository without the file, whose place it reads from `KARTING_MODELS`.
- A driver is at most 2.4 m high on its kart, which is what the shadow maps have room for.
- The contact sheet of #adr("0006") is replaced by the pictures of the `film` example, which show the models as players see them.

#validation("V-0035")[
  On the target PC, a race of ten players on one screen stays above 144 frames per second in 99 % of frames, and the owner tells the four karts apart from the far end of the grid.
]
