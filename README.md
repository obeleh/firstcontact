# First Contact

**A tactical first-person shooter for Windows and macOS.** Practice on the range, run a match against bots or join a multiplayer server.

[Download the game](https://github.com/obeleh/firstcontact/releases) · [Browse live servers](https://firstcontact.kubemaster.com/) · [Controls](#controls)

![First-person view of the Embassy fountain and portico](docs/showcase/embassy.jpg)

Lean around a column, listen for a grenade bouncing across the lobby and decide whether to cross the open courtyard. A leg hit slows you down. An injured arm makes your next shot harder.

| The range | Inside Embassy |
| --- | --- |
| ![Rifle practice among trees and wooden shelters](docs/showcase/range.jpg) | ![The reception gallery from the carpeted entrance](docs/showcase/gallery.jpg) |
| Try a kit and learn its recoil. | Watch the gallery above the main hall. |

Captured in-game on macOS with the High preset and HUD visible. [See the target art and visual guide](.agents/skills/first-contact-art/SKILL.md#reference-boards) for the designs behind the environments, soldiers and weapons.

The client and Linux dedicated server share movement and shooting physics with 64 Hz ballistics.

## Quick Start

1. Download a [preview release](https://github.com/obeleh/firstcontact/releases) for **Windows x64**, **macOS Apple Silicon (arm64)**, or **macOS Intel (x64)** and extract the ZIP into its own folder (keep `assets/` next to the executable).
2. **Play offline**: open `first-contact.exe` (Windows) or `./first-contact` (macOS). Pass `--map embassy` or `--map castle`, or add `--bots 2,3 --mode team` for a local practice match.
3. **Play online**:
   - Press **F2** in-game (or launch with `--lobby`) to browse and join live servers.
   - Or sign in at the [web lobby](https://firstcontact.kubemaster.com/), choose a nickname, and click **Join** *(on macOS open `First Contact.app` once; on Windows run `.\first-contact.exe --enable-web-join` once to register `firstcontact://`)*.
   - Or connect directly: `./first-contact --connect firstcontact.kubemaster.com:30762`.
4. **Update**: close the game and run `./first-contact --update` (verified against GitHub SHA-256 checksums with automatic backup). Use `--update-assets` to refresh only `assets/`.

## Controls

On macOS, **F1 → Raw mouse input** defaults to on. To use it with a USB
or Bluetooth mouse, add First Contact in **System Settings → Privacy &
Security → Input Monitoring** and restart the game. With the cursor locked,
aim uses relative mouse counts and the in-game sensitivity. Without access
or raw movement reports, the game uses normal macOS input. Your system
pointer settings stay unchanged.

| Key | Action |
| --- | --- |
| **WASD / Shift / C / Z / Q / E** | Move, sprint, crouch, prone, lean left/right |
| **Left Ctrl** (hold) | Shuffle walk: 40% speed, footsteps hushed to a tenth and heard only within about 3 m |
| **LMB / RMB / R / B** | Fire, aim down sights, reload, semi/auto |
| **2 / 4, then hold LMB** | Frag / smoke grenade: tap for a short toss (about 6 m), hold up to a second to throw farther (a full frag throw lands up to about 40 m away); release to throw (**G** throws a frag at full strength) |
| **5, then LMB** | Motion sensor: set it down ahead of you. For 90 s it shows your team enemies moving within 25 m: walkers as a faint square, sprinters exactly. Standing still or a shuffle walk slips past. It blinks silently, and anyone's bullet or frag destroys it. The minimap rings the range of yours and your team's with a dotted circle |
| **V** | Open or close the door you look at, within 2 m |
| **F1** | Settings & key bindings (saved in `settings.cfg`) |
| **F2** | Server browser |
| **F3** | Resolution scale (High / Native / Performance); **F1 → Graphics** can also lower the world resolution to hold a target frame rate (`dynamic_resolution` in `settings.cfg`) |
| **F4** | Pre-match / between-round team lobby |
| **F5** | Server Controls (Admin login, match, bots, map switch, kick, Diagnostics Information) |
| **I** | Toggle Inspect Last Shot after verifying the admin password with F5 or `/login <password>`. Local and lobby admins can use `/login` to unlock inspection. |
| **F6** | Offline Level Editor (place cover/assets/spawns, save `.map.json`, playtest) |
| **F8** | In-game feedback screenshot & crop (save locally with F6 or submit via lobby code) |
| **F9** | Start or stop recording the match to `replays/` ([Record matches](docs/replays.md)) |
| **F11 / Alt+Enter** | Borderless fullscreen or a window; the game starts borderless and remembers the choice in `settings.cfg` |
| **Enter / `` ` `` / Tab** | Chat / command console / scoreboard |

Anti-aliasing is MSAA 4× by default. If foliage, railings or distant walls shimmer as you move, set `anti_aliasing = taa` in `settings.cfg` and restart. Temporal anti-aliasing calms the shimmer but softens the image a little and can leave faint trails behind fast movement.

In built-up areas, `occlusion_culling = true` in `settings.cfg` makes the graphics card skip scenery hidden behind walls, buildings and terrain. It is off by default because Bevy still calls it experimental. If an object goes missing while it should be visible, set it back to `false` and report where it happened.

## Hosting a Server

Run the multi-arch (`amd64` / `arm64`) Linux container on TCP + UDP port `4762`:

```sh
docker run --rm -p 4762:4762 -p 4762:4762/udp \
  ghcr.io/obeleh/firstcontact:latest 0.0.0.0:4762 --map embassy --mode team
```

- **Maps**: `range`, `embassy`, `castle` (plus uploaded map packages via `FC_PACKAGES` PVC).
- **Modes**: `--mode deathmatch` (default), `--mode team`, `--mode elimination`, `--mode capture`, `--mode snd`.
- **Capture signal**: in Capture, while one team stands alone in the central zone and gains on it, faint smoke in that team's colour hangs over the zone. It clears when the zone is contested, empty or taken. The smoke is only a signal: it is too thin to hide anyone and does not block sight lines.
- **Spectating**: down in an elimination or search and destroy round, you watch a living teammate through their eyes once the death view or killcam ends. Left and right click switch between living teammates; enemies are never shown.
- **Console log**: the game prints every kill, chat message, server notice and match change to the terminal it was started from, one line each, such as `[21:04:07Z] KILL   Ana (GOLD) [M16A4, HEADSHOT] Bo (BLUE)`. Tags are `KILL`, `CHAT`, `SERVER` and `MATCH`; times are UTC. A dedicated `--server` prints the same for its whole match, so `grep` or a log file keeps the match history.
- **Admin**: press **F5** (or run `/login <password>` in chat/console). Default password is `admin` unless `FC_ADMIN_PASSWORD` is set; change it immediately via F5 or `/password <new>` (stored hashed in `admin-password.sha256`). Players on a server's private lobby admin list skip the password when they join from the website; see [docs/server-admins.md](docs/server-admins.md).
- **Spawn protection**: every spawn and respawn is immune to damage for 3 seconds, or until the player fires, throws or plants/defuses. Set `FC_SPAWN_PROTECTION` to other seconds (`0` turns it off, at most 30).
- **Teammate names (IFF)** are set by the server for everyone. **Line of sight** (default) labels visible teammates. **Names** also shows teammates through walls and smoke. **Reticle** labels only a visible teammate under the crosshair. **Off** hides labels. Admins can use F5 or `/iff los|names|reticle|off`. Set `FC_IFF=los` to preserve the old `names` behavior. The old `friendly` setting still selects Reticle.
- **Freeze time** holds every player at spawn for the first seconds of each round in the team modes: they can look around, aim, reload and switch weapons, but not move or fire. Set `FC_FREEZE` to 0–30 seconds (default 10, 0 turns it off). Admins can use F5 or `/freeze <seconds>` to change it from the next round.
- **Map rotation**: set `FC_MAP_ROTATION` to a comma-separated list of maps, for example `embassy,range,castle`. In the team modes the server moves to the next map in the list when the match results have shown. Admins can use `/map next` to move on at once. Connected players follow the server to the new map without rejoining. Without the variable the map changes only when an admin uses `/map`.
- **Rifle finish** — Press **K** and click **Factory**, **Service** or **Field**, or use Left/Right. Press Enter to apply or Esc to cancel. A finish alone keeps your ammunition and reload progress. Other players see your choice, which stays through kit changes and respawns for this session.
- **Common commands**: `/map <range|embassy|castle>`, `/map next`, `/match <start|restart|end>`, `/bot add [1-5]`, `/bot remove [id|name|all]`, `/team <red|blue|auto>`, `/role <rifleman|sniper|medic|grenadier> [rifle [finish]]`, `/finish <factory|service|field>` (or **K**, the kit menu), `/name <name>` (alias `/nick`), `/kick <id|name>`, `/status`, `/help`.
- **Bots** (`/bot add [1-5]`) plan walking routes over any map's ground, through doorways and up stairs and ramps, to the enemies they lost and to patrol spawns; see [docs/bots.md](docs/bots.md).
- **Switching teams**: a player cannot leave their team with fewer humans than the one they join. When a bot plays on the full team, it takes the player's old place instead, so both teams keep their size. Switching during a live round still costs a life.
- Clients automatically download missing or updated maps and bundled/scene `.glb` art over TCP before spawning (verified by SHA-256, cached locally). F1 Settings › STORAGE shows the cache folder; players can open it, choose another folder, or restore the platform default. `FIRST_CONTACT_MAP_CACHE=<dir>` overrides the choice. Joins and map switches load in the background and show their stage (checking the cache, downloading with percent, verifying, loading); a failed switch retries twice before offering a rejoin.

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
- **More docs**: [plan.md](plan.md) · [CLAUDE.md](CLAUDE.md) · [docs/map-format.md](docs/map-format.md) · [docs/level-editor.md](docs/level-editor.md) · [docs/load-testing.md](docs/load-testing.md) · [docs/hit-registration.md](docs/hit-registration.md)
