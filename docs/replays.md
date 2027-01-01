# Record matches

First Contact can record the online matches you play. A recording holds what your client saw on each server tick:
- every soldier's position and pose;
- the shots fired and where they landed;
- kills, grenades, smoke and doors;
- the match state and the scoreboard.

To record your own view exactly as you saw it, make a [demo](demos.md) instead.

## Record a match

- Press **F9** during an online match to start recording. Press it again to stop. The chat confirms each step.
- To record every match, add this line to `settings.cfg` beside the game:

  ```
  record_matches = true
  ```

  F9 still stops or starts a recording by hand, until the next connection.

Recordings are saved in the `replays/` folder beside the game. A recording ends when you disconnect, when the server changes map or when the connection is rebuilt. With `record_matches = true`, the next one starts on its own.

Files are named `YYYYMMDD_HH-MM-SS_<GameVersion>_<GameMode>_<MapName>.replay`. The time is when recording started, in UTC. A second recording started in the same second gets `-2` added to its name.

## File format

A `.replay` file starts with these parts:
1. The 4 bytes `FCRP`.
2. A little-endian `u16` format version. Format 12 records the chosen rifle finish with each player's weapon in the scoreboard.
3. A `u32` header length.
4. The postcard-encoded header: game version, map, mode, start time and the recording player's id.

Chunks follow. Each chunk holds up to 320 ticks, about five seconds, and has this layout:

| Bytes | Content |
| --- | --- |
| 4 | Compressed data length (`u32`) |
| 8 | First tick (`u64`) |
| 8 | Last tick (`u64`) |
| 4 | Frame count (`u32`) |
| rest | Deflate-compressed postcard list of frames |

Every frame holds the complete visible state. A chunk therefore plays on its own, and seeking reads one chunk only. The scoreboard is stored on each chunk's first frame and wherever it changed.

The game refuses some files with a clear message and does not crash:
- a file from a game with another format version;
- a file that is not a replay;
- a file with a damaged chunk.

A file that a crash cut off plays up to its last complete chunk.

## Replays menu

Choose **REPLAYS** in the main menu or in the match bar to list your recordings, newest first. Each row shows:
- the date and time the recording started, in UTC;
- the map and the mode;
- how long the match ran;
- the final team score, or the deathmatch leader's kills.

Choose a row with **Up**/**Down**, **Page Up**/**Page Down** or the mouse to see its scoreboard and the game version that recorded it. A file that cannot be played is listed in orange with the reason. **Enter** or **WATCH** plays the chosen recording in the game world. **Esc** closes the menu. The menu reads the `replays/` folder again each time it opens.

## Watch a recording

Watching needs the offline game: leave the server first. The recording's map replaces the offline map until you leave, and every soldier moves as recorded. You look through the recording player's eyes, with the crosshair where they aim. The chase and free cameras have no crosshair. When the player you watch goes down, the camera circles where they fell. With the [killcam](demos.md#killcam) turned on, it then shows the kill through the killer's eyes, until it ends or the player is up again.

Shots fire with muzzle flashes, tracers and impact marks. Gunshots and impacts are heard from where the watched player stands. Grenades, smoke clouds and doors follow the recording. Effects run at the playback speed and freeze while paused. After a seek they start again from the new time, without replaying the shots in between.

Click **IFF** or press **I** to cycle teammate names for the player you follow. **Always** is the default and shows names through cover. **Line of sight** hides names behind walls, camouflage nets and smoke. **Reticle** shows only a visible teammate under the crosshair in first person. **Off** hides teammate names. The viewer remembers this choice across recordings and restarts. The server controls names during live play.

The overlay (**O**) shows each living player's name and health over their head, such as `Player (33hp)`, also through walls. The followed player's own side is blue and enemies are gold, whichever team they play for; without teams everyone else is an enemy. The health is green from 70, amber from 35 and red below, as on the scoreboard. The player whose eyes you look through has no overlay.

| Control | Action |
| --- | --- |
| **Space** | Play or pause. Playing from the end starts again. |
| **Up** / **Down** | Speed: 0.25×, 0.5×, 1×, 2× or 4×. |
| **Left** / **Right** | Skip 5 seconds back or forward. |
| Click the timeline | Jump to that moment. Green marks are your kills, red your deaths, orange round starts. Yellow marks a bomb plant, blue a defuse, deep orange a detonation and violet a zone capture. |
| Left / right click in the view | First person: look through the next or previous living player. Chase: a left click moves to the next player. |
| **C** | Change the camera: first person, chase, free. |
| Mouse | Free: look around. Hold the right button to show the pointer. |
| Right drag | Chase: turn around the player. |
| Mouse wheel | Chase: move closer or further away. |
| **W A S D**, **Q** / **E**, **Shift** | Free camera: fly forward, left, back and right, down and up; Shift flies faster. |
| **K** | Turn the killcam on or off. |
| **I** | Cycle teammate names. |
| **O** | Show or hide the overlay. |
| **H** | Hide or show the whole HUD, this viewer's panel included. The crosshair and the view through a scope or goggles stay, and so does the overlay. |
| **X** | Hide or show the crosshair. A scope keeps its own. |
| **Esc** | Stop watching and return to the offline map. |

## Playback

`src/replay.rs` contains the playback model, `Playback`. It provides:
- play and pause;
- speeds of 0.25×, 0.5×, 1×, 2× and 4×;
- seeking to any time;
- the frame and the scoreboard at the playhead;
- timeline markers for your kills and deaths, round starts, bomb plants, defuses and detonations, zone captures and the end of the match. The objective markers come from the `site` field of the replicated `Match`, which the server sets when the event happens and clears when the next round goes live.

`replay::list` reads the `replays/` folder, newest first. For each file it gives the map, mode, date, duration and final score, or the reason the file cannot be played.
