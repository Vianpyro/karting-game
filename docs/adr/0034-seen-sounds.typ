#import "../template.typ": adr, validation

== ADR-0034: Dots show where sounds land <adr-0034>

*Status:* accepted on 2026-12-27, to validate.

=== Context

#adr("0025") promised a display of sounds for players who are deaf or hard of hearing. The owner chose the system of its reference: rays leave whatever makes a noise, and a dot marks each surface they meet. The colour tells which sound it is, and louder sounds have larger dots. A first try in the game showed two limits. Nearly all the dots of a kart that comes from behind land behind the camera, and ten karts with as many dots each cover the road.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [All the rays of a kart again in each frame], [As in the reference.], [The dots slide along with the kart. Over a thousand rays for each picture, which need a thread and come late.],
  [A few rays in each tick, whose dots stay for a moment], [The dots stand still on the scenery and can be read at speed. At most sixty rays in a tick, so no thread.], [A fast kart leaves its dots a few metres behind it.],
  [Marks around the edge of the view only], [Nothing on the road.], [Tells a direction, and neither the place nor what the sound meets.],
)

=== Decision

In each tick, a kart that makes a noise sends rays around the horizon, against the boxes of #adr("0025"). A dot stays for half a second where each ray lands, and fades. Once the noise stops, nothing replaces the dots.

A kart shows its loudest noise: a shock, a boost, a drift, or else its engine. The louder the noise, the more rays it sends, the larger its dots, and the further from the player it is shown. An engine only has a few small dots. The driver of a kart is not shown its own noises.

A marker at the edge of the view, with the colour and the shape of the dots, points to each kart that is heard outside of the picture. It goes down the side of the view as the kart comes behind, and is in the middle of the lower edge when the kart is straight behind.

The settings show the sounds of no kart, of all karts, or of those that the player does not see, because they are outside of the picture or behind something. A second setting gives each sound its own shape, for players who do not tell the colours apart. It replaces what #adr("0025") says of shapes, since the owner prefers round dots by default.

Each dot knows the views that show it. All the dots of a race are in one buffer, and the graphics card leaves out those of the other views. Both settings are those of the computer for now, where #adr("0025") gives them to each player. The dots are ready for it, and the menu still has no place for the settings of one player.

=== Consequences

- The dots work without a sound card and at any volume.
- The dots may reveal a kart behind a wall, as hearing it does.
- The shader of the dots is compiled behind the menu with the others (#adr("0028")), even when the setting is off.
- Laps and the countdown have no dots, since the view already writes them.

#validation("V-0034")[
  Tests check who is shown which kart, how long dots stay, and that a dot is drawn only in its views. On the target PC, the dots of ten karts add less than 0.3 ms to the 99th centile of the frame times, with one view and with ten. The owner drives a race without sound and tells from which side a kart arrives. A deaf or hard-of-hearing player tries it before it is called finished.
]
