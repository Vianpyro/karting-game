#import "../template.typ": adr, validation

== ADR-0050: Objects and paint dress a track <adr-0050>

*Status:* accepted on 2026-12-29, to validate. Completes #adr("0040").

=== Context

A formula scattered plain boxes along every track. Nobody could choose what stood where, and all tracks looked alike. The owner wants players to decorate the tracks they will build, quickly and in the theme of the game, with toys of a house and with paint.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Keep the gestures of the brush in the file], [Very short files.], [One object cannot be moved or erased. A change of the brush changes old tracks.],
  [Keep each object that the brush laid], [Each one can be erased. The brush can change.], [About 15 bytes for each object.],
  [Objects as models made in Blender], [More detail.], [The ear, the cameras and the light need a second, simpler shape of each.],
  [Objects made of boxes and turned shapes], [One description for the eye and the ear.], [Plain shapes only.],
  [Paint as a picture laid on the ground], [Any drawing.], [Large files, and blurred from up close.],
  [Paint as strokes], [Short, and sharp at any distance.], [Straight segments with round ends.],
)

=== Decision

A track file ends with objects and strokes, which are both optional.

An object is a cube, a tower of cubes, a pencil, a pile of books, a cup, a button or a cotton reel. It has one of eight colours, a place on the floor, a turn and a height of 1 to 30 m. The colours look different in each look (#adr("0027")). `crates/shapes` says which parts each object is made of. The game draws these parts, and sounds, light and cameras meet boxes that fit inside them.

An object that touches a road, a wall or a tunnel makes the file invalid. It may stand under a road that is high enough. Karts never touch an object.

A brush lays objects at random around a gesture. The same seed gives the same objects, and it skips those that would touch something.

A stroke has a colour, a width and points. On the floor, the points are in metres from the first cell. On a road, they are in metres along it and across it, since two roads can pass over the same place. Paint stays between the white lines of the road, so that its edge is always seen, and does not cover the boost pads.

A track has at most 800 objects, 200 strokes and 10 km of paint. These are checked before any road is computed, because a server will read the files of strangers.

=== Consequences

- The formula is gone. The house, the roller coaster and the stairs are decorated by hand and with the brush. A track without objects is bare.
- The version of the rooms and the formats of the recordings and of the tapes go up, since older games cannot read a decorated track. The server has to be updated with the game. Tapes of the earlier formats are still read.
- Paint on a road moves with it when a piece is added before it. The editor will have to shift it.
- Until the editor exists, `cargo run -p track --example brush` prints the rows of a brush.

#validation("V-0050")[
  The owner finds the three tracks better than with the boxes, in the light and in the dark theme. On the target PC, a race on the house keeps its frame rate.
]
