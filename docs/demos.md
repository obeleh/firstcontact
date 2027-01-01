# Record a demo of your own game

A demo shows your match again as you played it. It differs from a [replay](replays.md):

| | Replay (**F9**) | Demo (**F10**) |
| --- | --- | --- |
| Keeps | Where every soldier was on each tick | Your input on each tick, your aim on each drawn frame and what the server sent you |
| Shows | Any player, from several cameras | Your own view, or a free camera |
| Sounds, HUD, minimap, names | Rebuilt by the viewer | Made by the game itself, as in live play |
| Plays on | Any version with the same replay format | Only a version with the same demo format and network protocol |

## Record

Press **F10** during an online match to start and again to stop. The chat confirms each step and the top-left corner shows **Recording demo**. A demo also ends when you disconnect, when the map changes and when an admin edits the map.

Demos are saved in the `replays/` folder beside the game, named like replays but ending in `.demo`. The file includes the map.

## Watch

- Offline, **F10** plays the newest demo.
- **REPLAYS** in the main menu lists demos with your replays, marked **DEMO**.
- `first-contact --demo <file>` plays a file at startup.

| Control | Action |
| --- | --- |
| **Space** | Play or pause. At the end, starts again. |
| **Up** / **Down** | Speed: 0.25×, 0.5×, 1×, 2× or 4×. |
| **Left** / **Right** | Skip 5 seconds back or forward. |
| Click the timeline | Jump to that moment. |
| Scoreboard key | Show the scoreboard. It also shows when you had it open. |
| **C** | Fly free of the player, and return to their view. |
| Mouse, **W A S D**, **Q** / **E**, **Shift** | Free camera: look around, fly, go down and up, fly faster. It also flies while paused. |
| Hold the right button | Free camera: show the pointer, to click the timeline. |
| **K** | Turn the killcam on or off. |
| **H** | Hide or show the whole HUD, this viewer's panel included. The crosshair and the view through a scope or goggles stay. |
| **X** | Hide or show the crosshair. A scope keeps its own. |
| **O** | Show or hide every player's name and health, such as `Player (33hp)`, also through walls. The player's own side is blue and enemies are gold, whichever team they play for; without teams everyone else is an enemy. The health is green from 70, amber from 35 and red below, as on the scoreboard. The player whose eyes you look through is left out. |
| **Esc** | Leave. |

The free camera starts just behind the recorded player. In it you see the recorded player's own soldier. The scope, night vision, crosshair and hit direction belong to their view and are hidden. Sounds are still heard from where the player stands.

## Killcam

Demos and replays leave the killcam out, so you see the fall and what happens next. To show it, press **K** or turn on **Killcam in demos and replays** in the settings, under **CONTROLS**. The choice is kept in `settings.cfg` as `playback_killcam` and does not change live matches. The free camera never shows it.

## What it does not keep

- Menus you had open and text you were typing, which may hold a password. Sent chat is shown.
- Console output, which may hold addresses.
- Your settings. A demo uses the viewer's graphics and volume.
- The exact movement of wind, clouds and other scenery.

## How it works

`src/demo.rs` holds the file format. `net::Client` records inside `Client::update` and can take its messages and input from a file instead of a connection. `src/demo_view.rs` holds the keys, the panel and the state only the player's own screen has, such as night vision.

A file holds chunks of 320 ticks, about five seconds. Each opens with the whole session state, so a file cut off by a crash plays up to its last whole chunk. Skipping starts two chunks early and plays the ticks between unseen, so the killcam and the kill feed are right.
