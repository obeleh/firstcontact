# Tech stack

## Game client and headless server

- **Language**: Rust (Edition 2024). One Cargo workspace builds the desktop client (the default `client` feature), the headless Linux server (`--no-default-features`) and the offline `fc-map-convert` CLI. The workspace crates `fc-sim`, `fc-server`, `fc-client` and `fc-map-convert` in `crates/` compile the shared sources in `src/`.
- **Engine and rendering**: [Bevy 0.20.1](https://bevyengine.org/), pinned to the [obeleh/bevy](https://github.com/obeleh/bevy) `first-contact-0.20` fork with First Contact fixes (see `Cargo.toml`). It provides the ECS, PBR rendering on Metal / Vulkan / DX12, MSAA, cascaded shadows, spatial OGG audio and UI.
- **Physics and ballistics**: [Avian3d 0.8](https://github.com/Jondolf/avian) backed by **Parry 3D** (`parry-f32`). A shared 64 Hz fixed-timestep simulation handles movement, step climbing, trimesh/heightfield terrain, hitboxes, ballistic drop, penetration and grenades.
- **Procedural and media crates**: `image` (JPEG/PNG decoding, derived normal/roughness maps, coverage-preserving foliage mipmaps), `ab_glyph` (screenshot captions), `arboard` (clipboard), `base64`.

## Networking and security

- **Transport**: a custom 64 Hz authoritative client-prediction and reconciliation protocol (currently `FC87`, see `src/transport.rs`). **UDP** carries low-latency input batches and world snapshots. **TCP** carries session setup, map/asset downloads, chat and reliable event delivery.
- **Snapshots** travel as lossless patches against the newest one the client acknowledged; set `FC_SNAPSHOT_DELTAS=off` on the server to send them whole.
- **Lag compensation**: the server rewinds other soldiers, by up to 250 ms, to the poses the shooter was shown ([hit registration](hit-registration.md); `FC_LAG_COMPENSATION=off` disables it). An admin's inspect view (Inspect Last Shot in the F5 admin menu) shows the server's trace of each of their shots.
- **Serialization**: **Postcard** + **Serde** (compact binary wire messages) and **serde_json** (versioned `.map.json` schema v2).
- **Identity and integrity**: **HMAC-SHA256** (`hmac`, `sha2`) for short-lived signed lobby join tickets (`FC_JOIN_KEY`), SHA-256 content addressing for map revisions and `.glb` packages, and `getrandom` for nonces.

## Web lobby and accounts (`lobby/`)

- **Backend**: a Python 3 HTTP service (`lobby/service.py`) providing server discovery, heartbeats, accounts, nicknames, clans, match fixtures, Elo ladder, feedback issue relay and admin map package staging.
- **Frontend**: static HTML, CSS and vanilla JavaScript (`lobby/web/`).
- **Database and auth**: **PostgreSQL** via **psycopg 3**, **Argon2** (`argon2-cffi`) password hashing, `email-validator` + SMTPS for optional verification links, and **Pillow** for re-encoding feedback screenshots.

## Infrastructure and CI/CD

- **Containers**: multi-arch (`linux/amd64`, `linux/arm64`) **Docker** images, the game server on `debian:bookworm-slim` and the lobby on `python:3.13-slim`, published to GitHub Container Registry (`ghcr.io`).
- **Cluster (`deploy/`)**: **Kubernetes (K3s)** with **Traefik** (HTTPS / Let's Encrypt), **CloudNativePG** (PostgreSQL), dual-protocol TCP/UDP Services, and a shared **PersistentVolumeClaim** (`/packages`) for staged map packages.
- **CI/CD (`.github/workflows/`)**: **GitHub Actions** build and publish the Windows x64 and macOS arm64/x64 clients and the Linux server and lobby container images on push to `main`.
