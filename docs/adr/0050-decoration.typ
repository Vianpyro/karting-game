#import "../template.typ": adr, validation

== ADR-0050: Objects and paint dress a track <adr-0050>

*Status:* accepted on 2026-12-29, to validate. Completes #adr("0040").

=== Context

A formula scattered plain boxes along every track. Nobody could choose what stood where, and all tracks looked alike. The owner wants players to decorate the tracks they will build, quickly and in the theme of the game, with toys of a house and with paint. The official tracks must also tell a story: a reason for each climb and each tunnel, no void around them, and no pairs of objects that mirror each other.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Keep the gestures of the brush in the file], [Very short files.], [One object cannot be moved or erased. A change of the brush changes old tracks.],
  [Keep each object that the brush laid], [Each one can be erased. The brush can change.], [About 15 bytes for each object.],
  [Objects as models made in Blender], [More detail.], [The ear, the cameras and the light need a second, simpler shape of each.],
  [Objects made of boxes and turned shapes], [One description for the eye and the ear.], [Plain shapes only.],
  [One mesh for the whole scenery], [Nothing to sort.], [The graphics card draws what is behind the camera. Four views took 7.2 ms on the target PC.],
  [Tiles of 64 m], [Four views take 3.9 ms.], [A few more things to sort for each view.],
  [Paint as a picture laid on the ground], [Any drawing.], [Large files, and blurred from up close.],
  [Paint as strokes], [Short, and sharp at any distance.], [Straight segments with round ends.],
)

=== Decision

A track file ends with a room, objects and strokes, which are all optional. A kart is a toy of 6 cm, so a metre of the game is 3 cm of the house, and every object has its size of a real house.

A room has four walls, a ceiling, windows, doors and lamps. Windows and lamps are described by what light they give (place, size, power, warm or cold), apart from their look, for the lighting to come. The room must hold every road. The walls cast no shadow, or the sun would never come in.

A road names what holds it up: piles of books, cubes, cartons or board games. The game puts a pile under it at uneven distances, wherever there is room, from the floor, a landing, a table or a desk up to the road. A wall beside a road is plain, a row of books or the side of a bookcase. A tunnel is a long carton, a shoe box painted as a ghost train or a cupboard, open at both ends.

A storey is a landing or a flight of stairs, solid down to the floor, with a carpet and banisters on the sides that ask for one. Objects and piles stand on it. The real steps of a house would be too steep for a road, so these are lower and deeper. A track has at most 32 storeys.

An object is a toy, a stall of a funfair, something from a kitchen or a desk, a carton, or a piece of furniture: 31 kinds in all. It has one of eight colours, a place, a turn and a height of 0.3 to 90 m. It stands or lies on its side, on the floor or on the object below it. The colours look different in each look (#adr("0027")). `crates/shapes` says which parts each object is made of. The game draws these parts, and sounds, light and cameras meet boxes that fit inside them.

An object that touches a road, a wall or a tunnel makes the file invalid. It may stand under a road that is high enough. Karts never touch an object.

A brush lays uneven groups at random around a gesture, and some of the objects have fallen. The same seed gives the same objects, and it skips those that would touch something.

A stroke has a colour, a width and points. On the floor, the points are in metres from the first cell. On a road, they are in metres along it and across it, since two roads can pass over the same place. Paint stays between the white lines of the road, so that its edge is always seen, and does not cover the boost pads.

A track has at most 800 objects, 200 strokes and 10 km of paint. These are checked before any road is computed, because a server will read the files of strangers.

=== Consequences

- The formula is gone. The three tracks are decorated by hand and with the brush. A test refuses two objects that mirror each other.
- The version of the rooms and the formats of the recordings and of the tapes go up, since older games cannot read a decorated track. The server has to be updated with the game. Tapes of the earlier formats are still read.
- Paint on a road moves with it when a piece is added before it. The editor will have to shift it.
- Until the editor exists, `cargo run -p track --example brush` prints the rows of a brush.

#validation("V-0050")[
  The owner finds each track rich and coherent, in the light and in the dark theme, and sees no void around it. On the target PC, a race on each track keeps the frame rate of ADR-0019.
]
