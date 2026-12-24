# Game design

A kart racing game on one television for one to ten players, each driving with their phone. Console kart games stop at four players on one screen, which excludes part of a group of six. Six players is the minimum to support well, and ten is the target.

This document says what the game does. [`architecture.typ`](architecture.typ) describes how it is built and [`adr/`](adr/) explains why.

## Goals

- One to ten players in the same room, on one screen, with nothing to install on phones.
- A full cup of four tracks, with items, points and bots.
- A steady 60 frames per second, and at most 80 ms from touch to picture.
- Original models, characters and tracks.

## Non-goals

- Play over the Internet, accounts, saved statistics.
- Wireless projection to the television, whose delay is too long for driving.
- Names, characters, items or tracks taken from an existing game.
- A steering aid, since everyone in the group knows the genre.
- Forked roads, bot difficulty levels, sound from the phones and a Windows build.

## An evening

1. The PC shows the lobby and a QR code on the television.
2. Each player scans it, enters a name, and chooses touch or tilt steering and automatic or manual acceleration. Tilt asks for permission and a short calibration.
3. The first player to join chooses the size of the grid, from the number of players up to ten. Bots fill the remaining places.
4. The cup runs its tracks in order. After each race the ranking and points are shown, then the next race starts when the host player says so.
5. The podium shows the final standings, and everyone returns to the lobby without scanning again.

## Driving

The phone is held in landscape. The left side steers by touch, or shows the tilt. The right side has drift, item and brake, and an accelerator in manual mode. Buttons are large and keep clear of the edges, where iOS gestures start. Sliding down on the item button throws it backwards.

Holding drift through a turn charges a boost in two levels, released with the button. Pressing drift at the right moment of the countdown gives a boosted start. It is on the drift button so that both acceleration modes have it.

Leaving the road slows the kart. Falling off returns it to the road after a short wait, at the point where it left.

## Races and points

- A race has three laps and should last 90 to 120 seconds.
- It ends when every player has finished, or 45 seconds after the first player does. Karts still running are ranked by their progress.
- Points from first to tenth are 15, 12, 10, 8, 7, 6, 5, 4, 3 and 2.
- Equal totals are separated by the better rank in the last race.
- The first race's grid is random. Later grids are the reverse of the standings.

## Items

| Item | Effect |
|---|---|
| Building brick | Dropped behind or thrown ahead; spins out the kart that hits it |
| Rubber ball | Rolls straight and bounces off edges |
| Paper plane | Follows the next kart ahead |
| Wind-up key | Short boost |
| Soap bubble | Absorbs one hit |
| Alarm clock | Slows every kart ahead for a moment |

Item boxes are drawn with odds that depend on rank divided by grid size, so that they behave the same with three karts or ten. The last places get the stronger items, and speed is never changed in secret. The leader cannot draw the paper plane or the alarm clock.

After a hit, a kart cannot be hit again for two seconds. With ten karts, a player could otherwise be stopped continuously. A view warns its player when a paper plane is approaching.

## Tracks

The first track is set in a house where the karts are toy-sized. The themes of the other three are chosen after it has been played. Each track is a data file with its own scenery script, so no rule depends on the theme.

## Disconnection and late arrival

If a phone stops sending input for half a second, a bot drives its kart. The player takes over again on returning, with their seat and points. Someone who arrives during a cup replaces a bot at the next race, or waits for the next cup if there is none.

## Security considerations

The game is reachable from the home network only. It is served over HTTPS, joining needs the token in the QR code, and connections and messages are limited in number and size. Names are held in memory and forgotten when the game closes. The full list is in the Security section of the architecture.

## Open questions

| Question | Needed before |
|---|---|
| Subdomain and local address of the PC | Step 1b |
| Sound and music: synthesised by scripts, or free recordings | Step 5 |
| Themes of tracks 2 to 4 | Step 7 |
| Final name and licence | First public release |

## Build order

```text
1a render spike ──┐
1b phone spike ───┼── 2 foundation ── 3 driving ── 4 full race ── 5 items, sound ── 6 house track ── 7 cup
1c model spike ───┘
```

Each step ends with a stop for review. The spikes are independent and their code is deleted once the ADR they validate is settled.

1. Spikes.
   - 1a. Ten views in 4K with a scene at budget (V-0007). *Stop: the figures confirm or reopen the stack.*
   - 1b. A page on real iPhones with the real certificate, tilt, data channel and filmed delay (V-0003, V-0004).
   - 1c. One kart and one corner of the kitchen from scripts (V-0006). *Stop: the owner judges the look.*
2. Foundation: workspace, flake, CI, dependency check, empty crates with their boundaries.
3. Driving: `track`, `sim` without items, one view, a grey track, phones as controllers. *Stop: does driving feel good?*
4. Full race: `session` with cups from the start, lobby, all layouts, bots, disconnection.
5. Items and sound.
6. The house track with its final models. *Stop: first evening with six players.*
7. The other three tracks, podium and balancing. *Stop: evening with ten players.*
