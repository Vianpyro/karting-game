#import "../template.typ": adr, validation

== ADR-0027: Three looks, with light worked out before the race <adr-0027>

*Status:* proposed on 2026-12-26, until the owner accepts the pictures. Amends #adr("0006"), #adr("0014") and #adr("0019").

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

Twelve materials share one array of textures of 1024 × 1024, computed when the game starts. Each holds slopes, roughness and tone, and the colour comes from the vertices. Slopes too small to be seen from afar become roughness in the smaller copies, so that they do not sparkle.

The player chooses what the headlights light up: everything, the road only, or nothing. With a fourth choice, the game decides from the frames that come late. It is the only case where the game changes the picture by itself, and only when asked.

=== Consequences

- The graphics card uses about 67 MB more for the textures.
- Changing the look during a race builds the scenery again, which stops the picture for a moment.
- Models made in Blender carry a material number and metres as texture coordinates. They bring no texture and no light of their own.
- Large faces need more vertices where a lamp or a corner should show.
- Colours and materials are judged by eye. `dress.rs` and the recipes of `matter.rs` have no test of their looks.

Measured on the target PC on 2026-12-26, on the house track, for 6 s:

#table(
  columns: (1fr, 2.2cm, 2.2cm, 2.2cm, 2.2cm),
  stroke: 0.5pt,
  [*Case, median and 95th centile in ms*], [*Before*], [*Workshop*], [*Night*], [*Plain*],
  [1 view, 2560 × 1440], [1.67, 1.86], [2.46, 2.82], [3.53, 4.02], [1.63, 1.82],
  [2 views, 2560 × 1440], [1.99, 2.16], [2.79, 3.02], [3.98, 4.25], [1.97, 2.16],
  [10 views, 3840 × 2160], [4.73, 4.96], [8.19, 8.45], [11.22, 11.56], [5.62, 5.82],
)

The corner of the kitchen of the mock-ups, with about 130 000 triangles, takes the graphics card 4.60 ms in the workshop look and 6.86 ms by night. The final models of the first track therefore need fewer triangles or a cheaper shader.

#validation("V-0027")[
  The owner compares the game with the mock-ups in the three looks. The races of V-0019, 60 s each, meet the tables above, then again with the final models of the first track.
]
