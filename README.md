# First Contact

**A tactical first-person shooter for Windows and macOS.** Practice on the range, play a match against bots or join a multiplayer server. Every bullet, wound and smoke cloud follows the same rules on your machine and on the server, so a match is decided by where you stand and how you move.

[Download the game](https://github.com/obeleh/firstcontact/releases) · [Browse live servers](https://firstcontact.kubemaster.com/)

![A covered wooden bridge over a mountain creek on The Country, with pines and snowy peaks behind](docs/showcase/the-country-covered-bridge.jpg)

Lean around a column, listen for a grenade bouncing across the lobby and decide whether to cross the open courtyard. A leg hit slows you down. An injured arm makes your next shot harder.

## Gallery

| Embassy | Embassy Main Street |
| --- | --- |
| ![The embassy front gate with its flag, lamps and a parked SUV](docs/showcase/embassy-front-gate.jpg) | ![Main Street with Luigi's espresso bar, a crosswalk and a taxi](docs/showcase/embassy-main-street.jpg) |
| Cross the street to the embassy gate. | Fight along Main Street past the shops. |
| **Temple** | **The range** |
| ![A cherry tree in bloom in front of the temple pavilion](docs/showcase/temple-cherry-pavilion.jpg) | ![Targets and a wooden shelter among the trees of the range](docs/showcase/range-targets.jpg) |
| Move through the temple garden under the cherry trees. | Try a kit on the targets and learn its recoil. |
| **Squad** | **Ghillie** |
| ![A ghillie sniper, an operator and a rifleman advancing across a meadow with rifles raised](docs/showcase/squad-patrol.jpg) | ![A ghillie-suited sniper kneeling and aiming among the temple bamboo](docs/showcase/ghillie-bamboo.jpg) |
| A squad advances past a log cabin on The Country. | A ghillie sniper blends into the bamboo. |

Captured in-game on macOS with the High preset and HUD visible. The two soldier pictures are cropped from full frames. [See the target art and visual guide](.agents/skills/first-contact-art/SKILL.md#reference-boards) for the designs behind the environments, soldiers and weapons.

## What makes it different

- **Cover behaves the way it looks.** Each material lets a round through to its own depth: up to 35 cm of wood, 8 cm of masonry and about 1 cm of steel. Earth, berms and water stop every round. A round that gets through can still hit the soldier behind.
- **Wounds change how you play.** A leg hit makes you limp and slows you down. An arm hit makes your aim wobble.
- **Smoke behaves like smoke.** A cloud fills the room it lands in, flows out through open doors and windows and never passes a wall. A bullet leaves a short tunnel through it; an explosion blows it open.
- **Windows break, doors swing.** Bullets pass through glass and shatter it, which opens a new line of sight. Doors open and close, and a bullet meets a door as wood.
- **Bots see like players.** A bot spots you by how large you look and where you are in its field of view, and it tells its team, so you show up on their minimap. Bots pick their weapons by how open the map is.
- **Soldiers look different.** Riflemen, operators, ghillie-suited snipers and veterans each have their own face, gear and camouflage, and their lips move when they call out.
- **Maps change with the light.** Weather and time of day change what you can see. Night vision, binoculars and motion sensors help you find the enemy.
- **Shared physics.** The client and the Linux dedicated server run the same movement and shooting physics with 64 Hz ballistics.
- **Host on your network.** Start a server from the main menu and share an 8-character invite code with your friends.

## Quick Start

1. **Download** a [preview release](https://github.com/obeleh/firstcontact/releases) for **Windows x64**, **macOS Apple Silicon (arm64)** or **macOS Intel (x64)**. On a Mac, open the DMG and drag the whole **First Contact** folder into **Applications**. From a ZIP, keep `assets/` next to the executable.
2. **Play offline**: open `first-contact.exe` (Windows) or `./first-contact` (macOS). Add `--map the-country` to go straight to a map, and `--bots 2,3 --mode team` for a practice match against bots.
3. **Update**: close the game and run `./first-contact --update`.

[Playing First Contact](docs/playing.md) covers every install option and map, mouse input, screenshots, the kits and weapons, smoke and spectating. [Graphics presets](docs/graphics.md) explains the Performance, Balanced and High presets and the options in `settings.cfg`.

## Play online

Choose **JOIN GAME** in the main menu to browse the live servers, or sign in at the [web lobby](https://firstcontact.kubemaster.com/) and click **Join**. To connect to a server directly, run `./first-contact --connect firstcontact.kubemaster.com:30762`. See [Play online](docs/playing.md#play-online).

## Host a server

Choose **HOST GAME** in the main menu to run a server for your local network. Hosting over the internet is not available yet.

For a server that stays up, run the multi-arch (`amd64` / `arm64`) Linux container on TCP + UDP port `4762`:

```sh
docker run --rm -p 4762:4762 -p 4762:4762/udp \
  ghcr.io/obeleh/firstcontact:latest 0.0.0.0:4762 --map embassy --mode team
```

[Hosting a server](docs/hosting.md) lists the maps and modes, the admin controls (**F5**), the match settings and the chat commands. [Server admins](docs/server-admins.md) explains admin access from the lobby.

## Design maps with an agent

Use the [First Contact MCP quick start](.agents/skills/first-contact-mcp/SKILL.md) to connect Codex or Claude, inspect your view and preview an edit. See the [F7 controls](docs/scene-mcp.md#try-it-locally) for drawing, undo and saving.

## Tech Stack

- **Game client and server**: Rust (Edition 2024) in one Cargo workspace, on [Bevy 0.20](https://bevyengine.org/) (a First Contact fork) with [Avian3d 0.8](https://github.com/Jondolf/avian) physics.
- **Networking**: a custom 64 Hz authoritative protocol with client prediction, over UDP for inputs and snapshots and TCP for setup, downloads and chat.
- **Web lobby**: a Python service with PostgreSQL and a static HTML/JavaScript frontend.
- **Infrastructure**: multi-arch Docker images on GitHub Container Registry, deployed to Kubernetes (K3s) and built by GitHub Actions.

[Tech stack](docs/tech-stack.md) has the details.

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
# (add --no-default-features for the headless build). Pull request CI runs the same check.
python3 scripts/lint-changed.py

# Install commit hooks and make a Conventional Commit (release CI assigns versions after merge)
python3 scripts/fc_version.py install
git fc-commit "fix(net): describe the change"
```

- **Movement & server trace diagnostics**: set `FIRST_CONTACT_NET_LOG=<dir>` on the client and/or `FIRST_CONTACT_SERVER_LOG=<dir>` on the server, then analyze with `python3 scripts/net_report.py`.
- **More docs**: [CLAUDE.md](CLAUDE.md) · [docs/playing.md](docs/playing.md) · [docs/hosting.md](docs/hosting.md) · [docs/graphics.md](docs/graphics.md) · [docs/tech-stack.md](docs/tech-stack.md) · [docs/map-format.md](docs/map-format.md) · [docs/level-editor.md](docs/level-editor.md) · [docs/load-testing.md](docs/load-testing.md) · [docs/hit-registration.md](docs/hit-registration.md)
