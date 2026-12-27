#import "../template.typ": adr, validation

== ADR-0027: Three looks, with light worked out before the race <adr-0027>

*Status:* accepted on 2026-12-26, to validate. Amends #adr("0006"), #adr("0014") and #adr("0019").

=== Context

The owner chose three directions on the mock-ups of `spikes/art` on 2026-12-25: toys in real materials under a low sun, the same toys by night, and plain colours. All three are kept. #adr("0014") refused any saving that shows, and #adr("0019") wanted one picture for every PC. The night has a string of bulbs along the road and two headlights on each of ten karts, more lights than the target PC can test for each pixel.

#adr("0006") bakes light into the models with Blender. The track is still built from its data file when a race starts, so there is no model to bake it into, and players will build tracks of their own.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [All the light baked in Blender], [Soft and indirect light at no cost while playing.], [The shadows of the karts do not match, and a player's track has no light.],
  [All the light live], [Nothing to prepare.], [Too many lamps for the target PC, and no indirect light.],
  [The sun live, the rest worked out once for each race], [Works on any track. Shadows are the same as before.], [Light that does not move is only as fine as the vertices.],
)

Textures could also be pictures in the repository. Computed ones follow the recipes of the mock-ups, take no room in the download and can be reviewed as text.

=== Decision

The theme and one setting choose the look. The light theme shows the workshop and the dark theme the night. With the setting on plain colours, both themes show those. A screen has one look at a time.

On the target PC at 2560 × 1440, plain colours keep the frame rates of #adr("0019"). The two others aim at these:

#table(
  columns: (1fr, 4cm, 4cm),
  stroke: 0.5pt,
  [*Look*], [*1 view, median*], [*2 views, 95th centile*],
  [Workshop and night], [4.17 ms (240 per second)], [6.06 ms (165 per second)],
)

In 4K, the limit of 16.7 ms with up to ten views applies to all three. Within a look, the picture stays the same on every PC, as in #adr("0014").

The sun and its shadows are drawn live, and so are the headlights. When a race starts, rays through the solids of #adr("0025") tell each vertex how open it is and what the fixed lamps give it. A kart gets the light of the road below it.

The depth of the scenery is drawn first, from a copy of its shape without anything else, so that only what is seen is lit. A grid seen from the sun lists the karts and the headlights that may reach each cell, and a pixel tests no other.

Twelve materials share one array of textures of 1024 × 1024, computed behind the first menu, or when a race starts before that menu is complete. Each holds slopes, roughness and tone, and the colour comes from the vertices. Slopes too small to be seen from afar become roughness in the smaller copies, so that they do not sparkle.

The player chooses what the headlights light up: everything, the road only, or nothing. With a fourth choice, the game decides from the frames that come late. It is the only case where the game changes the picture by itself, and only when asked.

=== Consequences

- The graphics card uses about 67 MB more for the textures.
- Changing the look during a race builds the scenery again, which stops the picture for a moment.
- Models made in Blender carry a material number and metres as texture coordinates. They bring no texture and no light of their own.
- Large faces need more vertices where a lamp or a corner should show.
- Colours and materials are judged by eye. `dress.rs` and the recipes of `matter.rs` have no test of their looks.

Measured on the target PC on 2026-12-26, on the house track, for 9 s, or 6 s before:

#table(
  columns: (1fr, 2.2cm, 2.2cm, 2.2cm, 2.2cm),
  stroke: 0.5pt,
  [*Case, median and 95th centile in ms*], [*Before*], [*Workshop*], [*Night*], [*Plain*],
  [1 view, 2560 × 1440], [1.67, 1.86], [2.25, 2.48], [2.91, 3.18], [1.37, 1.50],
  [2 views, 2560 × 1440], [1.99, 2.16], [2.28, 2.49], [3.06, 3.31], [1.50, 1.62],
  [10 views, 3840 × 2160], [4.73, 4.96], [6.97, 7.19], [8.71, 8.98], [4.86, 5.11],
)

The corner of the kitchen of the mock-ups, with about 130 000 triangles, takes the graphics card 2.79 ms in the workshop look and 3.29 ms by night, with one view at 2560 × 1440. It took 4.60 ms and 6.81 ms when hidden surfaces were lit too. A track with that much detail leaves about 0.9 ms by night for everything else.

#validation("V-0027")[
  The owner compares the game with the mock-ups in the three looks. The races of V-0019, 60 s each, meet the tables above, then again with the final models of the first track.
]
