#import "../template.typ": adr, validation

== ADR-0033: A picture is drawn as soon as its input is read <adr-0033>

*Status:* accepted on 2026-12-27, to validate. Completes #adr("0019").

=== Context

Bevy draws on a thread of its own. The game reads the devices, moves the race, then hands the frame over to that thread. The wait that holds the frame rate of the player was the last system of the game, just before this hand-over, so a frame that was ready stayed in memory until the wait ended. On a screen of 60 Hz, each input was 17 ms old when its drawing began.

The game also let a single frame queue, to keep the delay short. The compositor holds one picture while the screen shows it. That left the game waiting for a free one. On the target PC of #adr("0019"), a race by night at 1920 × 1080 takes 1.8 ms per frame off screen, and took 3.8 ms in a window.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Wait at the start of a frame], [A single system to move.], [The keys pressed during the wait are only read one frame later, because the window collects them before the frame.],
  [Let the screen set the rhythm], [Even pictures, no clock of our own.], [Frames queue behind the screen, which adds delay.],
  [Wait once the frame is handed over], [The keys pressed during the wait count for the next frame, and drawing starts at once.], [The wait has to wrap a function of Bevy, since no schedule runs at that moment.],
)

=== Decision

The game waits after it has handed the frame over, and reads the devices when the wait ends. Two frames may queue.

=== Consequences

- With a frame rate limit, the queue stays empty and the second frame costs no delay.
- Without a limit, the delay also gets shorter, because the game no longer reads the devices and then waits for a picture.
- On macOS the screen already sets the rhythm of a race, and two frames already queued there. The wait still moves, for the part of it that the game keeps.
- The plugin of the frame rate has to be added after those of Bevy. Without a renderer the game does not wait.

Measured on the target PC on 2026-12-27, in a full screen of 1920 × 1080 at 60 Hz, with one view by night. Each figure is the middle of four runs of 8 s, old and new in turn. The delay goes from the moment the game reads the devices to the end of the drawing by the graphics card:

#table(
  columns: (1fr, 3cm, 3cm),
  stroke: 0.5pt,
  [*In ms*], [*Before*], [*After*],
  [Median delay in a race, at the rate of the screen], [19.8], [4.3],
  [Median delay in a race, at 240 per second], [7.3], [4.2],
  [Median delay in a race, without a limit], [9.1], [7.0],
  [Median delay in the menu, at 60 per second], [18.1], [2.2],
  [Frame time without a limit, median], [3.8], [2.5],
  [Frame time without a limit, 99th centile], [4.9], [3.8],
)

With a limit, the frame times did not change. The time from the end of the drawing to the light of the screen is not part of these figures.

#validation("V-0033")[
  The delay is measured again on Windows and on a real Mac, where nothing has been tried. A slow-motion film of the screen and of a key confirms the gain at 60 Hz.
]
