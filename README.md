# First Contact

**A tactical first-person shooter for Windows and macOS.** Practice on the range, run a match against bots or join a multiplayer server.

[Download the game](https://github.com/obeleh/firstcontact/releases) · [Browse live servers](https://firstcontact.kubemaster.com/)

![First-person view of the Embassy fountain and portico](docs/showcase/embassy.jpg)

Lean around a column, listen for a grenade bouncing across the lobby and decide whether to cross the open courtyard. A leg hit slows you down. An injured arm makes your next shot harder.

| The range | Inside Embassy |
| --- | --- |
| ![Rifle practice among trees and wooden shelters](docs/showcase/range.jpg) | ![The reception gallery from the carpeted entrance](docs/showcase/gallery.jpg) |
| Try a kit and learn its recoil. | Watch the gallery above the main hall. |

Captured in-game on macOS with the High preset and HUD visible. [See the target art and visual guide](.agents/skills/first-contact-art/SKILL.md#reference-boards) for the designs behind the environments, soldiers and weapons.

The client and Linux dedicated server share movement and shooting physics with 64 Hz ballistics.

## Quick Start

1. Download a [preview release](https://github.com/obeleh/firstcontact/releases) for **Windows x64**, **macOS Apple Silicon (arm64)**, or **macOS Intel (x64)** and choose a download format.
   - **Mac DMG** — open the disk image, drag the entire **First Contact** folder into **Applications**, then open **First Contact.app** inside the copied folder.
   - **Windows or Mac ZIP** — extract the ZIP into its own folder and keep `assets/` next to the executable.
2. **Play offline** by opening `first-contact.exe` (Windows) or `./first-contact` (macOS). Use `--map kestrel-pass`, `--map the-country`, `--map temple`, `--map waldau`, `--map oasis`, `--map embassy` or `--map range` to go straight to a bundled map. Add `--bots 2,3 --mode team` for a local practice match. Other maps require a matching `assets/maps/<name>.map.json` in the game folder for offline play.
3. **Play online**:
   - Choose **JOIN GAME** in the main menu, or press **Escape** in-game and choose **SERVER BROWSER** (or launch with `--lobby`), to browse and join live servers.
   - Choose **HOST GAME** in the main menu to run your own server for your local network: set its name, map, mode, player limit and match settings, and make it public, password-protected or invite-only with a join code. Friends find it under **JOIN GAME**, or press **C** there and type the code. It runs until you stop it or close the game. Hosting over the internet is not available yet.
   - Or sign in at the [web lobby](https://firstcontact.kubemaster.com/), choose a nickname, and click **Join** *(on macOS open `First Contact.app` once; on Windows run `.\first-contact.exe --enable-web-join` once to register `firstcontact://`)*.
   - Or connect directly: `./first-contact --connect firstcontact.kubemaster.com:30762`.
4. **Update**: close the game and run `./first-contact --update` (verified against GitHub SHA-256 checksums with automatic backup). Use `--update-assets` to refresh only `assets/`.

## Mouse and Graphics Settings

Press **Escape** in-game and choose **SETTINGS**, or choose it in the main menu.

On macOS, **Settings → Raw mouse input** defaults to on. To use it with a USB
or Bluetooth mouse, add First Contact in **System Settings → Privacy &
Security → Input Monitoring** and restart the game. With the cursor locked,
aim uses relative mouse counts and the in-game sensitivity. Without access
or raw movement reports, the game uses normal macOS input. Your system
pointer settings stay unchanged.

Anti-aliasing is MSAA 4× by default. If foliage, railings or distant walls shimmer as you move, set `anti_aliasing = taa` in `settings.cfg` and restart. Temporal anti-aliasing calms the shimmer but softens the image a little and can leave faint trails behind fast movement.

Sun shadows use a fixed filter by default. To try variable shadow softness, set `pcss = true` in `settings.cfg` and restart. PCSS works only on the High preset, which has full shadow resolution, and can introduce grain along shadow edges with MSAA.

In built-up areas, `occlusion_culling = true` in `settings.cfg` makes the graphics card skip scenery hidden behind walls, buildings and terrain. It is off by default because Bevy still calls it experimental. If an object goes missing while it should be visible, set it back to `false` and report where it happened.

The High preset adds HDR colour and bloom. Shaded areas and interiors pick up light bounced from their surroundings, surfaces reflect the sky and bright spots glow slightly. The bounced light appears a few seconds after a map loads. HDR takes effect after a restart and lowers the frame rate by about a fifth on an M5 Pro at 1440p.

[docs/graphics.md](docs/graphics.md) lists what each graphics preset (Performance, Balanced and High) turns on, and what each costs.

## Screenshots

Press **F12** at any time to save a picture of the screen as you see it, HUD and menus included. Pictures go to the `screenshots/` folder beside the game as `YYYYMMDD_HH-MM-SS_<GameVersion>_<GameMode>_<MapName>.bmp`, like [recordings](docs/replays.md) and [demos](docs/demos.md) of your own game, which **F10** records. The time is in UTC. Without a server the game mode is `Offline`.

## Design maps with an agent

Use the [First Contact MCP quick start](.agents/skills/first-contact-mcp/SKILL.md) to connect Codex or Claude, inspect your view and preview an edit. See the [F7 controls](docs/scene-mcp.md#try-it-locally) for drawing, undo and saving.

## Hosting a Server

Run the multi-arch (`amd64` / `arm64`) Linux container on TCP + UDP port `4762`:

```sh
docker run --rm -p 4762:4762 -p 4762:4762/udp \
  ghcr.io/obeleh/firstcontact:latest 0.0.0.0:4762 --map embassy --mode team
```

- **Maps**: `range`, `embassy`, `castle` (plus uploaded map packages via `FC_PACKAGES` PVC).
- **Modes**: `--mode deathmatch` (default), `--mode team`, `--mode elimination`, `--mode capture`, `--mode snd`.
- **Capture signal**: in Capture, while one team stands alone in the central zone and gains on it, faint smoke in that team's colour hangs over the zone. It clears when the zone is contested, empty or taken. The smoke is only a signal: it is too thin to hide anyone and does not block sight lines.
- **Smoke fills rooms**: a smoke grenade's cloud spreads through the open space around it. In a room it runs along the walls and out through doorways and windows, and it never passes a wall. Players, bots and teammate names are hidden by the same cloud. Shut doors and whole windows hold it back; once one opens or breaks, the smoke flows on through it.
- **Holes in smoke**: a bullet through a smoke grenade's cloud leaves a narrow tunnel that closes within two seconds. A frag, grenade launcher round or rocket going off in or beside it blows that part open; the smoke fills in again over five seconds. Players, bots and teammate names all see through the same holes.
- **Spectating**: down in an elimination or search and destroy round, you watch a living teammate through their eyes once the death view or killcam ends. Left and right click switch between living teammates; enemies are never shown.
- **Console log**: the game prints every kill, chat message, server notice and match change to the terminal it was started from, one line each, such as `[21:04:07Z] KILL   Ana (GOLD) [M16A4, HEADSHOT] Bo (BLUE)`. Tags are `KILL`, `CHAT`, `SERVER` and `MATCH`; times are UTC. A dedicated `--server` prints the same for its whole match, so `grep` or a log file keeps the match history.
- **Admin**: press **F5** (or run `/login <password>` in chat/console). Default password is `admin` unless `FC_ADMIN_PASSWORD` is set; change it immediately via F5 or `/password <new>` (stored hashed in `admin-password.sha256`). Players on a server's private lobby admin list skip the password when they join from the website; see [docs/server-admins.md](docs/server-admins.md).
- **Spawn protection**: every spawn and respawn is immune to damage for 3 seconds, or until the player fires, throws or plants/defuses. Set `FC_SPAWN_PROTECTION` to other seconds (`0` turns it off, at most 30).
- **Teammate names (IFF)** are set by the server for everyone. **Line of sight** (default) labels visible teammates. **Names** also shows teammates through walls and smoke. **Reticle** labels only a visible teammate under the crosshair. **Off** hides labels. Admins can use F5 or `/iff los|names|reticle|off`. Set `FC_IFF=los` to preserve the old `names` behavior. The old `friendly` setting still selects Reticle.
- **Enemies on the minimap** are set by the server for everyone, bots included. Admins tick any mix of three ways to spot them: **Line of Sight** shows enemies you or a teammate see, **Noise** those you or a teammate hear, and **Sensor** those your side's motion sensors pick up. All three are on by default; **All ON** and **All OFF** set them together. Use the Match tab in F5, or `/minimap all|off` or any of `los`, `noise` and `sensor`, such as `/minimap los+noise`.
- **Diagnostics tab (F5)** collects the tools for testing. Admins can change sprint, walk and shuffle speeds, jumping height, the height from which falls hurt, frag and smoke grenade throwing distance, frag damage and killzone radius, and smoke radius and burn time with `<<` and `>>`, or click a value to type it. These apply to everyone at once, bots included, last across map switches and return to normal when the server restarts; `/tune reset` or **Reset to Defaults** does it sooner. **Infinite Ammo** (`/ammo on`) and **Heal Player** (`/heal`) affect only the admin who uses them. **Red Bullet Impacts** changes only your own view.
- **Map and mode together**: pick a map, a mode or both under **Maps & Mode** and press **Apply Map & Mode** to change them in one restart, or use `/map <name> <mode>`.
- **Respawns** can be limited by an admin with F5 → Match or `/respawns`. **None** gives everyone one life, **Individual** gives each player a number of respawns and **Team** gives each team a number to share (1–99, 4 to start with). **Unlimited** is the default, except that Elimination and Search & Destroy always have a limit and start with None. Without a respawn left you wait for the next round or match: with a team you watch your teammates, in Deathmatch you keep your last view. A team that is down with no respawns left loses at once; in Deathmatch the last one standing wins.
- **Freeze time** holds every player at spawn for the first seconds of each round in the team modes: they can look around, aim, reload and switch weapons, but not move or fire. Set `FC_FREEZE` to 0–30 seconds (default 10, 0 turns it off). Admins can use F5 or `/freeze <seconds>` to change it from the next round.
- **Map rotation**: set `FC_MAP_ROTATION` to a comma-separated list of maps, for example `embassy,range,castle`. In the team modes the server moves to the next map in the list when the match results have shown. Admins can use `/map next` to move on at once. Connected players follow the server to the new map without rejoining. Without the variable the map changes only when an admin uses `/map`.
- **Rifle finish** — Press **K** and click **Factory**, **Service** or **Field**, or use Left/Right. Press Enter to apply or Esc to cancel. A finish alone keeps your ammunition and reload progress. Other players see your choice, which stays through kit changes and respawns for this session.
- **Common commands**: `/map <range|embassy|castle>`, `/map next`, `/match <start|restart|end>`, `/bot add [1-5]`, `/bot remove [id|name|all]`, `/team <red|blue|auto>`, `/role <rifleman|sniper|medic|grenadier> [rifle [finish]]`, `/finish <factory|service|field>` (or **K**, the kit menu), `/name <name>` (alias `/nick`), `/kick <id|name>`, `/status`, `/help`.
- **Rocket launcher**: `/role grenadier rocket` (or the kit menu) swaps the 40mm launcher for an unguided shoulder-fired rocket launcher with an M4A1. Press 3 to shoulder it. The sight's marks hold for drop at 100 to 500 m, and a standing soldier who fits a numbered step of the stadia lines is that many hundred metres away. Rounds arm after 17 m, drift with the `/weather` wind and throw a lethal backblast behind the tube. Reloading takes 4 seconds and works while walking, but not while sprinting. You cannot fire while sprinting or peeking. A launch from the hip strays, so aim for anything far off. You carry two spares.
- **Suppressed M4A1**: `/role rifleman m4a1sopmod` or `/role sniper m4a1sopmod` (or the kit menu) gives an M4A1 with the SOPMOD Block I kit and the M16A4's iron sights. Its suppressor hides nearly all muzzle flash, its report is softer, carries about a quarter as far and does not show on the minimap. It kicks harder than the M4A1, strays more from the hip and is 10% slower to aim. A clean shot to the head kills at any range and one to the chest within about 60 m; from there its bullets lose damage, up to 15% at 130 m.
- **M18 pistol**: every soldier carries one with 17 rounds. Press 6 to draw it. A clean shot to the head kills within 50 m; any two hits to the torso kill within 30 m, and its bullets lose damage from there. Its bullets fly at 375 m/s, so they arrive later and drop sooner than a rifle's.
- **Bots** (`/bot add [1-5]`) plan walking routes over any map's ground, through doorways and up stairs and ramps, to the enemies they lost and to patrol spawns; see [docs/bots.md](docs/bots.md).
- **Switching teams**: a player cannot leave their team with fewer humans than the one they join. When a bot plays on the full team, it takes the player's old place instead, so both teams keep their size. Switching during a live round still costs a life.
- Clients automatically download missing or updated maps and bundled/scene `.glb` art over TCP before spawning (verified by SHA-256, cached locally). Settings › STORAGE shows the cache folder; players can open it, choose another folder, or restore the platform default. `FIRST_CONTACT_MAP_CACHE=<dir>` overrides the choice. Joins and map switches load in the background and show their stage (checking the cache, downloading with percent, verifying, loading); a failed switch retries twice before offering a rejoin.

## Tech Stack

### Game Client & Headless Server
- **Language**: Rust (Edition 2024) — single crate compiling both the desktop client (`default = ["client"]`) and the headless Linux server (`--no-default-features`), plus the offline `fc-map-convert` CLI.
- **Engine & Rendering**: [Bevy 0.18](https://bevyengine.org/) (ECS, PBR rendering on Metal / Vulkan / DX12, MSAA, cascaded shadows, spatial OGG audio, UI).
- **Physics & Ballistics**: [Avian3d 0.5](https://github.com/Jondolf/avian) backed by **Parry 3D** (`parry-f32`) — shared 64 Hz fixed-timestep simulation for movement, step climbing, trimesh/heightfield terrain, hitboxes, ballistic drop, penetration, and grenades.
- **Procedural & Media Crates**: `image` (JPEG/PNG decoding, derived normal/roughness maps, coverage-preserving foliage mipmaps), `ab_glyph` (screenshot captions), `arboard` (clipboard), `base64`.

### Networking & Security
- **Transport**: Custom 64 Hz authoritative client-prediction & reconciliation protocol (`FC34`) using **UDP** for low-latency input batches and world snapshots, paired with **TCP** for session setup, map/asset downloads, chat, and reliable event delivery. Snapshots travel as lossless patches against the newest one the client acknowledged; set `FC_SNAPSHOT_DELTAS=off` on the server to send them whole. Bullets are lag compensated: the server rewinds other soldiers, by up to 250 ms, to the poses the shooter was shown ([docs/hit-registration.md](docs/hit-registration.md); `FC_LAG_COMPENSATION=off` disables it). An admin's inspect view (Inspect Last Shot in the F5 admin menu) shows the server's trace of each of their shots.
- **Serialization**: **Postcard** + **Serde** (compact binary wire messages) and **serde_json** (versioned `.map.json` schema v2).
- **Identity & Integrity**: **HMAC-SHA256** (`hmac`, `sha2`) for short-lived signed lobby join tickets (`FC_JOIN_KEY`), SHA-256 content addressing for map revisions and `.glb` packages, and `getrandom` for nonces.

### Web Lobby & Accounts (`lobby/`)
- **Backend**: Python 3 HTTP service (`lobby/service.py`) providing server discovery, heartbeats, accounts, nicknames, clans, match fixtures, Elo ladder, feedback issue relay, and admin map package staging.
- **Frontend**: Static HTML, CSS, and vanilla JavaScript (`lobby/web/`).
- **Database & Auth**: **PostgreSQL** via **psycopg 3**, **Argon2** (`argon2-cffi`) password hashing, `email-validator` + SMTPS for optional verification links, and **Pillow** for re-encoding feedback screenshots.

### Infrastructure & CI/CD
- **Containers**: Multi-arch (`linux/amd64`, `linux/arm64`) **Docker** images on `debian:bookworm-slim` published to GitHub Container Registry (`ghcr.io`).
- **Cluster (`deploy/`)**: **Kubernetes (K3s)** with **Traefik** (HTTPS / Let's Encrypt), **CloudNativePG** (PostgreSQL), dual-protocol TCP/UDP Services, and a shared **PersistentVolumeClaim** (`/packages`) for staged map packages.
- **CI/CD (`.github/workflows/`)**: **GitHub Actions** building and publishing Windows x64, macOS arm64/x64, and Linux server/lobby container images on push to `main`.

## Development

The game uses the committed soldier models. To regenerate the face shapes or
mouth, first run `python3 scripts/fetch-face-sources.py` from the repository
root. Run `python3 scripts/fetch-face-sources.py --check` to verify the local
[MakeHuman](assets-src/makehuman/) and [ICT-FaceKit](assets-src/ict-facekit/)
inputs offline.

```sh
# Run client and headless test suites
cargo test --locked --offline
cargo test --locked --offline --no-default-features

# Build headless Linux server binary
cargo build --locked --release --no-default-features

# Fail on rustfmt or Clippy problems in the lines you changed since origin/main
# (add --no-default-features for the headless build). CI runs the same check.
python3 scripts/lint-changed.py

# Install commit hooks and make a Conventional Commit (release CI assigns versions after merge)
python3 scripts/fc_version.py install
git fc-commit "fix(net): describe the change"
```

- **Movement & server trace diagnostics**: set `FIRST_CONTACT_NET_LOG=<dir>` on the client and/or `FIRST_CONTACT_SERVER_LOG=<dir>` on the server, then analyze with `python3 scripts/net_report.py`.
- **More docs**: [CLAUDE.md](CLAUDE.md) · [docs/map-format.md](docs/map-format.md) · [docs/level-editor.md](docs/level-editor.md) · [docs/load-testing.md](docs/load-testing.md) · [docs/hit-registration.md](docs/hit-registration.md) · [docs/graphics.md](docs/graphics.md)
