# Playing First Contact

This page covers installing, playing offline and online, updating, settings and the kits. [Hosting a server](hosting.md) covers servers and admin controls.

## Install

Download a [preview release](https://github.com/obeleh/firstcontact/releases) for **Windows x64**, **macOS Apple Silicon (arm64)** or **macOS Intel (x64)** and choose a download format:

- **Mac DMG**: open the disk image, drag the entire **First Contact** folder into **Applications**, then open **First Contact.app** inside the copied folder.
- **Windows or Mac ZIP**: extract the ZIP into its own folder and keep `assets/` next to the executable.

## Play offline

Open `first-contact.exe` (Windows) or `./first-contact` (macOS).

- Use `--map kestrel-pass`, `--map the-country`, `--map temple`, `--map waldau`, `--map oasis`, `--map embassy` or `--map range` to go straight to a bundled map. Other maps require a matching `assets/maps/<name>.map.json` in the game folder for offline play.
- Add `--bots 2,3 --mode team` for a local practice match.

## Play online

- Choose **JOIN GAME** in the main menu, or press **Escape** in-game and choose **SERVER BROWSER** (or launch with `--lobby`), to browse and join live servers.
- Choose **HOST GAME** in the main menu to run your own server for your local network; see [Host from the game](hosting.md#host-from-the-game).
- Or sign in at the [web lobby](https://firstcontact.kubemaster.com/), choose a nickname, and click **Join**. On macOS, open `First Contact.app` once first; on Windows, run `.\first-contact.exe --enable-web-join` once to register `firstcontact://` links.
- Or connect directly: `./first-contact --connect firstcontact.kubemaster.com:30762`.

## Update

Close the game and run `./first-contact --update`. The update is verified against the GitHub SHA-256 checksums and keeps an automatic backup. Use `--update-assets` to refresh only `assets/`.

## Mouse input

Press **Escape** in-game and choose **SETTINGS**, or choose it in the main menu.

On macOS, **Settings → Raw mouse input** defaults to on. To use it with a USB or Bluetooth mouse, add First Contact in **System Settings → Privacy & Security → Input Monitoring** and restart the game. With the cursor locked, aim uses relative mouse counts and the in-game sensitivity. Without access or raw movement reports, the game uses normal macOS input. Your system pointer settings stay unchanged.

[Graphics presets](graphics.md) explains the graphics settings.

## Screenshots

Press **F12** at any time to save a picture of the screen as you see it, HUD and menus included. Pictures go to the `screenshots/` folder beside the game as `YYYYMMDD_HH-MM-SS_<GameVersion>_<GameMode>_<MapName>.bmp`, named like [recordings](replays.md) and [demos](demos.md) of your own game, which **F10** records. The time is in UTC. Without a server the game mode is `Offline`.

## Kits and weapons

Press **K** for the kit menu, or use `/role` in chat.

- **Rifle finish**: press **K** and click **Factory**, **Service** or **Field**, or use Left/Right. Press Enter to apply or Esc to cancel. A finish alone keeps your ammunition and reload progress. Other players see your choice, which stays through kit changes and respawns for this session. `/finish <factory|service|field>` does the same.
- **Rocket launcher**: `/role grenadier rocket` (or the kit menu) swaps the 40mm launcher for an unguided shoulder-fired rocket launcher with an M4A1. Press 3 to shoulder it. The sight's marks hold for drop at 100 to 500 m, and a standing soldier who fits a numbered step of the stadia lines is that many hundred metres away. Rounds arm after 17 m, drift with the `/weather` wind and throw a lethal backblast behind the tube. Reloading takes 4 seconds and works while walking, but not while sprinting. You cannot fire while sprinting or peeking. A launch from the hip strays, so aim for anything far off. You carry two spares.
- **Suppressed M4A1**: `/role rifleman m4a1sopmod` or `/role sniper m4a1sopmod` (or the kit menu) gives an M4A1 with the SOPMOD Block I kit and the M16A4's iron sights. Its suppressor hides nearly all muzzle flash, its report is softer, carries about a quarter as far and does not show on the minimap. It kicks harder than the M4A1, strays more from the hip and is 10% slower to aim. A clean shot to the head kills at any range and one to the chest within about 60 m; from there its bullets lose damage, up to 15% at 130 m.
- **M18 pistol**: every soldier carries one with 17 rounds. Press 6 to draw it. A clean shot to the head kills within 50 m; any two hits to the torso kill within 30 m, and its bullets lose damage from there. Its bullets fly at 375 m/s, so they arrive later and drop sooner than a rifle's.

## Smoke

- **Smoke fills rooms**: a smoke grenade's cloud spreads through the open space around it. In a room it runs along the walls and out through doorways and windows, and it never passes a wall. Players, bots and teammate names are hidden by the same cloud. Shut doors and whole windows hold it back; once one opens or breaks, the smoke flows on through it.
- **Holes in smoke**: a bullet through a smoke grenade's cloud leaves a narrow tunnel that closes within two seconds. A frag, grenade launcher round or rocket going off in or beside it blows that part open; the smoke fills in again over five seconds. Players, bots and teammate names all see through the same holes.
- **Capture signal**: in Capture, while one team stands alone in the central zone and gains on it, faint smoke in that team's colour hangs over the zone. It clears when the zone is contested, empty or taken. The smoke is only a signal: it is too thin to hide anyone and does not block sight lines.

## Spectating

Down in an Elimination or Search & Destroy round, you watch a living teammate through their eyes once the death view or killcam ends. Left and right click switch between living teammates; enemies are never shown.
