#import "../template.typ": adr, validation

== ADR-0032: Values of the debug mode can be pinned <adr-0032>

*Status:* accepted on 2026-12-27, to validate.

=== Context

The owner wants a few numbers on screen at all times, such as the frame rate, the ping and the temperatures, without opening the debug mode (#adr("0018")). While looking for a bug, any other value of its windows may be the one to watch. The windows showed nothing about the network.

=== Options considered

#table(
  columns: (3.6cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [A fixed overlay with the usual numbers], [Short to write.], [Useless for any other value.],
  [Keep a whole window open], [Already possible.], [Hides the race, and draws the windows in every frame.],
  [Pin any value], [One mechanism for all of them.], [Every value needs a name of its own.],
)

=== Decision

Every value that a window shows as a line has a name, an identifier and a source. A pin beside the line, the menu of the debug mode or the command `epingler` keeps it in the bottom left corner of the screen. The pins are saved with the other preferences.

A single system reads the values ten times per second, for the windows and the pins alike. It reads only the sources that somebody looks at. The pins are drawn with the interface of the game, so `bevy_egui` draws nothing while the debug mode is closed.

The network window shows what the connection of the station measures itself. The server and its messages do not change.

Temperatures come from the system, without any right of an administrator:

- the processor, from the sensors of the Linux kernel;
- an NVIDIA card, from the library of its driver on Linux and Windows, loaded while playing through `nvml-wrapper`;
- another card, from the sensors of the Linux kernel.

Elsewhere the value reads "indisponible". Windows gives the temperature of the processor to administrators only, and the game must not ask for that. A thread reads the sensors once per second, and only lives while a temperature is shown.

=== Consequences

- A new line in a window has to be added to the list of values, and can then be pinned.
- With several views and no board, the pins are in the corner of the last view.
- The letters that open tools with F3 are all taken, so the network window has none until the player gives it one.

#validation("V-0032")[
  The owner pins the frame rate, the ping and both temperatures, and still finds them there after restarting the game.
]
