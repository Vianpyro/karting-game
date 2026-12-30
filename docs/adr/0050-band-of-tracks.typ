#import "../template.typ": adr, validation

== ADR-0050: The tracks of a cup are a band in the Play tile <adr-0050>

*Status:* accepted on 2026-12-29, to validate. Replaces the cards of the cups for players of #adr("0045") and #adr("0046").

=== Context

Choosing a track took two steps through cards, each reached from a tile, with a "Change" button in the Play tile. Players had to leave the tile to vote, and the vote was hidden in the cards. The owner wants one press and a view of every track at once, with the votes of the others visible on each track.

=== Options considered

#table(
  columns: (3.8cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Keep the cards, with the votes shown on them], [Nothing new to learn.], [Two steps for each choice, and the votes stay hidden until a card is open.],
  [A band of the tracks under the preview, in the Play tile], [Every track and its voters are seen at once. One press starts or votes. It holds more tracks later.], [A band that is too narrow for many tracks needs pages, and the names must fit.],
  [A list beside the preview], [Reads like a menu.], [Takes the width the preview needs on wide screens, and does not fit a square or tall window.],
)

=== Decision

In the Play tile, the tracks of the cup are a band under the large preview. Each track shows its outline, its name and the badges of those who voted for it. A last cell, "Prêt, sans voter" ("Ready, no vote"), says that its player is ready without a vote. The large preview shows the aimed track.

The arrows aim along the band, and a click or a touch on a track starts it, or votes for it when there are several players. A player alone starts at once. Beyond the band's capacity, the arrows turn the page. The cards of the cups stay for debug builds, which keep the steps (`Steps::All`); release builds skip the steps when a choice has one option.

=== Consequences

- A track is chosen with the same press that starts it, and the votes are visible without a second screen.
- The band holds three tracks per page. Its layout changes with the format of the window: a row for wide windows, two rows of pairs for square ones.
- The names of the tracks and the badges shrink before they overlap the title. Ten voters or more make the badges smaller.
- The screens tests check the texts for overlaps in each format, and the play tests walk the arrows to the room tile past the Ready cell.
- The "Change" button and the steps leave the players' menu, so the old keys for steps work only in debug builds.

#validation("V-0050")[
  A new player finds a track and starts it, or votes for it, in one press, with the others' votes visible on the same band. A window of each format shows every name in full.
]
