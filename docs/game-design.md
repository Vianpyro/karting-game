# Game design

A kart racing game for one to ten players. They play together on one television with their phones, each on their own PC over the network, or in any mix of the two. Console kart games stop at four players on one screen, which excludes part of a group of six. Six players is the minimum to support well, and ten is the target.

This document says what the game does. [`architecture.typ`](architecture.typ) describes how it is built and [`adr/`](adr/) explains why.

## Goals

- One to ten players in a race, on one television, on several PCs, or both at once.
- Two players on one PC, in split screen or in two copies of the game with different controls.
- Phones as controllers with nothing to install, next to keyboards and gamepads.
- A full cup of four tracks, with items, points and bots.
- 360 frames per second at 2560 × 1440 with one view, without any visible loss of quality, on a PC with 4 cores, 8 GB of memory and a GeForce GTX 1050 Ti Mobile. Drops and the most detailed tracks stay at 240 or more in 99 % of frames. With two views, the same PC draws 240 or more in 95 % of frames, and 165 or more in 99.9 %. In 4K, the same PC draws at least 60 in 99.9 % of frames with one to ten views (ADR-0019). The refresh rate of the television otherwise. These rates are those of plain colours. Real materials and the night aim at 240 with one view and 165 with two (ADR-0027).
- At most 80 ms from touch to picture on the television.
- Original models, characters and tracks, detailed enough to be looked at up close.

## Non-goals

- Accounts, saved statistics, a public list of rooms, matches with strangers.
- Wireless projection to the television, whose delay is too long for driving.
- Names, characters, items or tracks taken from an existing game.
- A steering aid, since everyone in the group knows the genre.
- Bot difficulty levels and sound from the phones.

## Playing together

A player opens the game and chooses to play here or online.

- *Here*: the game runs its own server and nothing else is needed for keyboards and gamepads.
- *Online*: the player creates a room on the home server, or joins one with its code. The code is all a friend needs.

Each copy of the game then adds its local players, from one to ten. Each one picks a device by pressing a button on it, or by scanning the QR code on the screen with their phone. One press is still enough to race alone. When nobody has joined, whoever presses Enter or Start plays, with the half of the keyboard whose keys were used last in the menu, or the left one. The whole menu is reached with any device. A phone becomes a remote while its screen is in the menu, with arrows, OK, back and a button for the next page, and it can start the race unless that screen is a guest in a room.

Each player says that they are ready with their own device, by pressing drift again or with a button on the phone, and a green tick appears on their card. Voting for a track makes ready too, and the band then shows the track (ADR-0051). Once everyone is ready, one vote is drawn, each with the same odds: a light jumps over the badges and stops on it, and the race starts three seconds after the draw (ADR-0054). When half of the players are ready, the others have thirty seconds left. The settings let the host decide alone, for a stream for example, and the votes are then only shown. Whoever plays alone starts at once. Holding drift for one second leaves the game (ADR-0038, ADR-0045).

| Situation | Copies of the game | Views | Devices |
|---|---|---|---|
| Evening on the television | 1 | 1 to 10 | Phones, gamepads |
| Each on their PC | 1 per PC | 1 | Keyboard, gamepad or phone |
| Two on one PC, split screen | 1 | 2 | Halves of the keyboard, gamepads or phones |
| Two on one PC, two windows | 2 | 1 each | Keyboard for the active window, gamepad or phone for the other |

A race is chosen in two steps, the mode then the cup. A step with a single choice is skipped, so today the game starts its only cup at once. The game remembers the last race started on the computer and offers it first (ADR-0030).

Any player chooses the size of the grid, from the number of players up to ten. Bots fill the remaining places. The players vote for the next cup in the menu, where each race ends. Leaving a race takes out one computer, and the others go on. The cup runs its tracks in order. After the podium, everyone returns to the lobby without joining again.

The menu is made of cardboard tiles. The largest one starts a race here, with buttons for the size of the grid. The one beside it creates a room or joins one, then shows the code of the room and leaves it. Below it, the garage shows the kart and the driver of the player, and the last one opens the settings. The first two show a race of bots in still pictures, and the race plays in the tile that is chosen, unless the settings say otherwise. In the one of the settings, a kart opens its bonnet on a toy engine (ADR-0031). The Play tile holds a band of the tracks of the cup, each with its outline, its name and the badges of those who voted for it. The large preview shows the aimed track, in 3D while it is chosen (ADR-0048, ADR-0051). When a race starts, the first tile grows until it is the whole screen, while the countdown has already begun. The QR code and the players stay on the right of every screen, each player with a portrait of their kart and driver. A click on a portrait of this screen opens the garage for that player (ADR-0046). The line at the bottom says what the keys do, for the device used last.

Each player takes one of four karts, and several can take the same one. The wind-up toy is average at everything. The soapbox turns best, the racer is the fastest, and the tractor has the best acceleration and is the heaviest, so it pushes the others away. Each one has its own centre of gravity and driven wheels, and the soapbox and the tractor can roll over in a turn taken too fast (ADR-0037). A shelf shows them where the sun reaches the road, with pegs in a board for what each one is good at. Everybody chooses there at the same time, with what they drive with, and a phone has the arrows of its remote. A second shelf has ten drivers, who change nothing to the driving. Any of them fits any kart, and two players may take the same one. Whoever chooses nothing gets the wind-up toy, and a driver from the number of their kart. The game remembers the kart and the driver of the first player at the computer (ADR-0037). The card of a player shows the key that switches between automatic and manual driving.

Every action of the menu can be reached with the keyboard, a gamepad or the mouse. On a gamepad, the code of a room is chosen in a grid of letters. A click on the code of the room copies it to send it to friends, who can paste it. Leaving the game takes an answer, or the key that asked held for one second. The version of the game and that of the server are written above the tiles. When a newer release is out, a button takes their place and opens its page (ADR-0039). Each press is answered in the next image and by a short sound of wood and cardboard.

The game prepares the race behind the menu. A start asked before it is ready is kept, and the menu says that the engines are warming up (ADR-0028).

## Language and settings

The game and the phone page speak English and French. A phone follows its own language. The game follows the system until F9 changes it, and the choice is kept on the computer with the other settings. The debug mode is in French only.

The menus are light or dark, as the system asks until F8 changes it. The phone page always follows the phone.

The races follow the theme. In the light one, the toys are made of wood, felt and ceramic under a low sun. In the dark one, the same house is lit by strings of bulbs, a few lamps and the headlights of the karts. A setting shows plain colours in both themes, for slower PCs. On graphics cards that trace rays, it can also light the race with them, as an experiment and for a single view (ADR-0055). Another one says whether the headlights light up everything, the road only or nothing, or lets the game choose from the frame rate (ADR-0027).

Each player can hold a button to see the standings in their view, Tab or right Ctrl on a keyboard, Y on a gamepad. Someone who has the keyboard alone can use either key. The phone has one of its own. It also shows the rank of its player while they drive, then the standings with the times once they have finished, or while they wait for the next race.

Three seconds after their finish, a player watches those who still race through automatic cameras, players before bots. Once everyone on a screen has finished, one picture fills it. The drift button then tells that a player is ready for the next race (ADR-0042). Three seconds after the last player, or 48 after the first kart, everyone is back in the menu, with the results over the preview of the Play tile until someone puts them away (ADR-0053).

The menu keeps the last twenty races that a player of the computer finished, and those that they chose to keep for good. A race that is seen again goes five seconds back or forward with the steering, and the drift button changes its camera, from the automatic ones to the view behind each player (ADR-0047).

The speed of each kart is on a wooden flip clock behind its driver, in kilometres per hour, so that everyone reads their own and those of the karts ahead. F10 shows in each view what its driver presses, for a stream or to learn from another player.

F1 opens every setting, on a page for the game and one for the sound. The menus are drawn 60 times per second and a race as often as the screen can show, and the player can choose other rates or none. While another window has the keyboard, the game draws 10 times per second and is silent, unless the player asks otherwise. The race and the network go on. The sound leaves by the card that the system chooses, or by the one chosen there.

Page Up and Page Down change the volume. On the page of the sound, each part of it has its own slider, from silence to half as much again, with three presets. The race behind the menu has one too. A kart plays what is being set, or the race does when there is one. The computer keeps all of it.

When Discord runs on the same computer, it shows the game on the profile of the player, with the time since the game was opened and whether they are in the lobby or in a race, and with how many players. In a race it adds the lap and the place of the best placed player of the screen, a few seconds late. A line of the settings turns it off, and the game then does not talk to Discord.

In a room of the server that has a place left, the player can invite friends from Discord. A friend who accepts arrives in the room a few seconds later, even from a race, without typing the code. Others can ask to come, and the player accepts them or not. Discord receives the code for this but never shows it, since it would let anyone in. It also starts the game of a friend who has closed it, once that copy has been opened before. A friend without the game finds it behind the text and the picture of the status, which lead to the latest release.

## Driving

Steering, brake, drift and item exist on every device. Keys and buttons can be changed.

The phone is held in landscape. The left side steers by touch, or shows the tilt. The right side has drift, item and brake, and an accelerator in manual mode, with a smaller button for the standings above them. Buttons are large and keep clear of the edges, where iOS gestures start. Sliding down on the item button throws it backwards.

A kart is moved by its wheels, and each one acts through the ground under it (ADR-0037). Steering turns the front wheels, so it does nothing in the air or at a standstill. The engine only pushes through the wheels it turns, and only when they touch the ground.

Holding drift through a turn charges a boost in two levels, released with the button. The charge waits while the wheels behind do not slide. Pressing drift at the right moment of the countdown gives a boosted start. It is on the drift button so that both driving modes have it.

With automatic driving, which everyone has at first, a kart also drifts alone once it is steered far to one side for a quarter of a second (ADR-0049). It turns a little tighter and never tips. Straightening the wheels ends the drift and gives the small boost if it has charged. The large one is only for those who hold the button, which takes the drift over at any time.

On each side of the road, two metres of ground slow the karts, unless they are boosted. With two wheels there, a kart is pulled to that side. Beyond them is the drop, where a kart falls once the wheels of one side pass the edge. Falling off returns it to the road after a short wait, at the point where it left.

A kart can roll over, after a jump, a fall from the edge, a hard contact or full steering during a boost. If it lands on its wheels it drives on. Otherwise it goes back to the middle of the road after one second. While it waits there, it is seen through and the others pass through it. For the next two seconds it glows softly twice per second, and contacts push it without rolling it over. A kart that takes off straight lands on its wheels, which then slow down its rolling and its diving. One that comes down leaning a lot or upside down rolls over (ADR-0043). Braking in the air stops the kart from turning, which can still save it.

Automatic driving holds a speed that leaves time for the turns. Manual driving goes on gaining speed, less and less, and slopes and boosts take it further, so its player has to let go or brake before a sharp turn. Every other bot drives that way (ADR-0044).

With automatic driving, a drift never rolls a kart over. With manual driving it turns tighter, and does when it is held to its side for too long.

The wheels of a drifting kart smoke first, with a few white sparks. Once the drift is worth a small boost they burn in blue, with a light at each wheel, small bolts of lightning and many more sparks, while the smoke thins out. A large boost turns all of it orange, larger and denser, and each new level starts with a flash. A boost lights the pipes with a burst of fire, blue where it comes out and torn at its end, which draws back just before the boost is over. Karts throw toys around them too: scraps of felt when a wheel is on the verge, brass stars from a hard contact, and paper at the finish. A jump lands in smoke. All this stays low or goes quickly, so that it never hides the road, and it does not change how anything drives. A boost lies on the road as a rubber mat in a brass frame, whose arrows roll forward and flash when a kart takes it.

The sounds tell how the kart behaves: the effort of the engine, the charge of a drift, the ground under the wheels, boosts, landings, contacts and falls (ADR-0024). Players hear their own engine over all the others, and each change of gear, on the way out of corners as at the start. Short tunes of wooden bars, which never change, tell each new lap, the last one, and the finish: first, on the podium, further back or last. The tyres squeal in a drift, higher and louder as it charges, with a hint of electricity. Walls send echoes back, a covered road lingers, and a kart behind a wall is muffled (ADR-0025). They stay low and muffled, and vary all the time so that a long evening does not tire.

## Races and points

- A race has three laps and should last 90 to 120 seconds.
- It ends when every player has finished, or 45 seconds after the first player does. Karts still running are ranked by their progress.
- Points from first to tenth are 15, 12, 10, 8, 7, 6, 5, 4, 3 and 2.
- Equal totals are separated by the better rank in the last race.
- The grid of each race is random, and mixes players and bots (ADR-0041).

## Items

| Item | Effect |
|---|---|
| Building brick | Dropped behind or thrown ahead; spins out the kart that meets it |
| Rubber ball | Rolls straight and bounces off edges |
| Paper plane | Follows the next kart ahead |
| Wind-up key | Short boost |
| Soap bubble | Absorbs one hit |
| Alarm clock | Slows every kart ahead for a moment |

The key, the brick and the bubble are in the game. The ball, the paper plane and the alarm clock come later.

The boxes are presents laid in rows across the road, each back one second after it was opened. An item takes a little over a second to come out, while pictures of all of them pass in the view of its player, and a kart carries one at a time. The same button uses all of them: E or right Alt on the keyboard, X on a gamepad, and a large button on a phone. A brick goes 45 m ahead of its kart, or falls behind for whoever brakes. It has the colour of the kart that threw it, follows the turns of the road and stays there until someone meets it. Each kart has one on the road at most. A bubble lasts ten seconds. The person who opens a room can put the boxes away in their settings, and they are there otherwise (ADR-0057).

Items are drawn with odds that depend on rank divided by grid size, so that they behave the same with three karts or ten. The last places get the stronger items, and speed is never changed in secret. The leader cannot draw the paper plane or the alarm clock.

After a hit, a kart cannot be hit again for two seconds. With ten karts, a player could otherwise be stopped continuously. A view warns its player when a paper plane is approaching.

## Tracks

The first track is set in a house where the karts are toy-sized. The themes of the other three are chosen after it has been played. The roller coaster stands in the same house, with a cup of its own until a cup runs several races. It climbs 26 m, drops at 30°, and has two humps where a boosted kart takes off.

The camera leans with the slope of the road, so that it stays above it in a drop. It never turns with a kart that rolls over. Each track is a data file with its own scenery script, so no rule depends on the theme.

Tracks are made of pieces laid on a grid: straights, turns, and shifts to the side, each of which can climb. Slopes, banking and width ease from one piece into the next (ADR-0040). Some pieces have no road and are jumped over, and walls stop the karts that hit them. A kart is a toy of 6 cm, and the official tracks cross rooms of its real size, with walls, a ceiling, furniture and toys. Each room tells a story: the house is on moving day, the roller coaster is the funfair of a child in their bedroom, and on the stairs the toys escape by night to a party in the hall. Piles of books, cubes, cartons and board games hold the roads up, and paint covers parts of the floor and of the road. None of it changes how a kart drives (ADR-0050, ADR-0056). A track that does not come back to its start is a stage, raced once, and its three parts count as laps (ADR-0043).

The width of the road changes along a lap, and from one track to another. Wide parts leave room for ten karts to overtake, and narrow ones make them fight for the line.

Some tracks have roads that split and join again. The two ways are either equal in length and difficulty, or one is shorter and harder to drive. A track may also hide a shortcut, which nothing on the screen or the map announces.

## Disconnection and late arrival

If a device or a whole PC stops sending input for half a second, a bot drives its karts. The players take over again on returning, with their seats and points. Someone who arrives during a cup replaces a bot at the next race, or waits for the next cup if there is none. In the lobby, a station that is lost stays in the list with a cross on its portrait, without a number, until the next race or the end of the room; it takes its place back when it returns (ADR-0052). During a race, the screen shows a cross in the middle while the server is silent.

## Security considerations

The server is on the Internet and has no accounts, so a room is protected by its code. Connections are encrypted, attempts and messages are limited, and the server alone decides the race. Names are held in memory and forgotten with the room. The full list is in the Security section of the architecture.

## Open questions

| Question | Needed before |
|---|---|
| Music, computed like the sounds or free recordings | Step 6 |
| Themes of tracks 2 to 4 | Step 8 |
| Final name | First release for players |

## Build order

Each step ends with a stop for review.

1. Spikes, whose code is deleted once the ADR they settle is final.
   - 1a. Ten views in 4K. *Done, see ADR-0007.*
   - 1b. The phone page on real iPhones. *Merged into step 3, which needs the phone.*
   - 1c. One kart and one corner of the kitchen from scripts. *Done, style accepted with more detail asked.*
   - 1d. Shared kart shadows and detailed models at 360 frames per second (V-0014), then on the target PC (V-0019). In this order:
     1. `film` lets one frame queue, as a window does, and reports the 95th and 99.9th centiles and the time of the processor and of the graphics card separately.
     2. The target PC runs it with and without shadow maps, then with and without 4x MSAA, which gives what each costs. MSAA stays in the game, since removing it would show. The slow frames seen at 640 × 360 are looked for in the same runs.
     3. Baked light and the shared shadow of the karts replace the shadow maps. The scenery moves to a cheaper material in the same change, because baked light no longer needs the full one of Bevy. The target PC is measured again. *Done another way: the shadows are drawn once for all the views, which draw straight on the screen, and a fork of wgpu gives them faster memory (ADR-0023).* On 2026-12-25, over three races of 100 s, the grey track takes 2.4 ms at the median and 2.8 ms at the 99th centile with one view, 3.3 ms at the 95th and 4.8 ms at the 99.9th with two, and 8.8 ms at the 99.9th with ten views in 4K. Limited to 8 GB of memory, the races of 100 s give the same times, and five minutes in 4K take 5.7 ms at the 99.9th centile with one view, 8.2 ms with two, 9.1 ms with six and 8.9 ms with ten. At least 5 GB of system memory stay free, and the graphics card uses 0.9 GB of its 4 GB.
     4. The detailed models get their budget from what is left.
2. Foundation: workspace, quality gates, input, tracks and the driving packet.
3. Driving: `sim` without items, the grey house track, one and two views, with all three devices.
   - 3a. Keyboard and gamepad. *Done, to be judged by driving.*
   - 3b. Phone: the controller page, and a first server on the home server that delivers it and pairs phones. *Done. Touch, tilt and the data channel work on a real iPhone.* iCloud Private Relay and the filmed delay remain to be checked (V-0003, V-0013). *Stop: does driving feel good on each device?*
   - 3c. Driving sounds and the volume (ADR-0024). *To be judged by ear.*
   - 3d. The screen of sound settings, on F1. *Done.*
   - 3e. Echoes and muffled karts from the scenery (ADR-0025). *Written, to be judged by ear and measured on the target PC.*
   - 3f. Materials and light in three looks, on the grey track (ADR-0027). *Done, and measured on the target PC.*
   - 3g. A display of sounds for deaf and hard-of-hearing players, on the same shapes (ADR-0034). *Written, to be judged in a race and measured on the target PC.*
4. Network. *Stop: a race between two houses.*
   - 4a. `session`, `authority` and `prediction`, tested over a simulated link with stations of every size. *Done.*
   - 4b. QUIC, rooms and their codes on the home server. *Done, to be deployed.*
   - 4c. The game plays online, with any mix of screens. *Done, to be tried between two houses.*
5. Full race: roads that split and shortcuts, bots, every layout, disconnection. *Stop: an evening with six players.*
   - 5a. Roads that split (ADR-0021).
   - 5b. Bots and stand-ins for silent players (ADR-0022). *Done, to be judged by racing them.* The menu chooses the size of the grid.
6. Items with their sounds, and music.
7. The house track with its final models.
8. The other three tracks, podium, balancing and releases for the three systems. *Stop: a race with ten players.*

Splitting roads change what progress along a lap means, which ADR-0021 decides. They come before the bots, which have to choose a way, and before the final models of the first track.

The network comes before the full race because prediction shapes the simulation, and adding it later would mean writing the race twice.
