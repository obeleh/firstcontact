# First Contact

Download a [preview](https://github.com/obeleh/firstcontact/releases) for Windows x64, Apple Silicon (arm64) or Intel Mac (x64). Extract the entire ZIP into its own folder. Keep the assets folder and its credits beside the executable.

Open first-contact.exe on Windows or run `./first-contact` from Terminal on macOS to play offline. These previews have no publisher signature or Apple notarization.

To join a server, run `./first-contact --connect HOST:4762` or `.\first-contact.exe --connect HOST:4762` in PowerShell. Use matching client and server revisions.

## Linux server

Run `docker run --rm -p 4762:4762 -p 4762:4762/udp ghcr.io/obeleh/firstcontact:latest` on amd64 or arm64. The server listens on TCP and UDP 4762. Use the full Git commit in place of latest to pin a build.

To build the image locally on Linux, run `cargo build --locked --release --no-default-features` then `docker build -f Dockerfile target/release`.

## Multiplayer preview

Run `./first-contact --connect firstcontact.kubemaster.com:30762` to join the hosted range. The [lobby](https://firstcontact.kubemaster.com/v1/servers) returns a JSON list of active servers. Gameplay uses binary UDP inputs and snapshots with TCP session setup, reliable shot confirmations and fallback. Gameplay is unencrypted and has no account authentication.

Each server needs a separate random bearer token registered with the lobby operator. The lobby reads REGISTRY as an array of objects with name, address and token from the server-registry Secret (key registry). The game pod reads only its own range-key Secret (key token). Use at least 32 random bytes per token. Never commit these Secrets.

The Linux companion shares the server network namespace and sends a one-byte player count (ASCII 0–4) to POST /v1/announce every ten seconds with Authorization set to Bearer followed by its token. Use HTTPS outside the cluster. Counts approximate occupancy from established connections. Entries expire after 45 seconds. The directory runs as a single in-memory replica.

The deploy folder targets K3s with Traefik. Apply the namespace, provision both Secrets, then substitute immutable commit tags for GAME_TAG and LOBBY_TAG before applying the remaining manifests.

Press Enter while alive to open range chat, Enter to send, or Escape to cancel. Messages go to every player on that server via TCP. The limit is 120 characters and one message per second.

## Updating

Close the game first. From the extracted preview folder run `./first-contact --update` on macOS or `.\first-contact.exe --update` on Windows. The updater verifies the SHA-256 digest published by GitHub, then replaces the executable, assets and README. It keeps the old files in a timestamped backup directory. To roll back, close the game and move those files back into the installation directory. Remove old backups when you no longer need them.

Use `--update-assets` instead to refresh only the assets from the latest published preview commit. This requires Git. It caches repository objects in .first-contact-git and restores the assets directory from the tagged revision. Local asset edits are moved into the backup. Use the complete update if the network version or game code changed. Ordinary launches work offline.

## Find a game

Press **F2** or start with `--lobby` to browse the live server list. Select with Up and Down, then click Join or press Enter. R refreshes and Escape closes the list. The directory uses HTTPS. After selection the client opens its own TCP and UDP connections to the game server. Offline play needs no network access.

For testing, append `--latency-ms 60` to `--lobby` or `--connect HOST:PORT` to add round-trip latency. The default is zero. Simulation rounds to the nearest 64 Hz tick, so 60 ms adds four ticks (62.5 ms) split evenly between outgoing and incoming messages. Real network and simulation time are additional. Set FC_DISABLE_CATCH_UP on a test server to compare the previous input handling.

On Linux, expose TCP and UDP with the same external port. Use server-side apply for the dual-protocol Kubernetes Service.

## Lobby operations

The [HTTPS lobby](https://firstcontact.kubemaster.com/) shows live listings and checks for GitHub release assets that match the revision in each X-Game-Revision heartbeat header. The game image tag and GAME_REVISION must both use the same full commit ID. Accounts are optional. A verified account can reserve a nickname.

The cluster needs CloudNativePG, local-path storage and a Traefik letsencrypt resolver. Apply deploy/00-namespace.yaml and deploy/05-postgres.yaml. Once the accounts cluster is ready run deploy/sync-database.py on the K3s host. Repeat after database credential or CA rotation, then restart the lobby. Provide the firstcontact-smtp Secret with SIGNUP_EMAIL_FROM and SIGNUP_SMTP_URL (authenticated smtps URL, port 465). Apply the network policies and services, substitute GAME_TAG and LOBBY_TAG in the deployment manifests and use kubectl apply --server-side. Never store credentials in this repository.

The database has a single persistent instance. Off-host backups and failover are not configured. Registration links expire after 30 minutes. Web sessions expire after seven days.

## Join from the web

On macOS open First Contact.app once from the extracted folder. On Windows run `.\first-contact.exe --enable-web-join` from that folder once to register the firstcontact URL scheme for your user account. Keep the executable in place. The Join button on the web lobby opens the game, which independently fetches the directory and accepts only an exact, available listing. If a browser blocks launching the app, choose your platform, click Copy command, then paste into a terminal in the extracted folder.

## Playing the embassy district

[Embassy ground plan](docs/embassy.png) · [Interactive map](docs/embassy.html) (open locally)

The 104 × 102 m district includes two outer streets, covered passages, a rear garden and a café across the avenue. The main gate faces the portico. Enter from the west alley under the mezzanine or cut in from the east to the atrium. Both alleys continue to the service yard.

Start an offline preview with `./first-contact --map embassy`. To host the district, run `./first-contact --server 0.0.0.0:4762 --map embassy`. For Docker, append `0.0.0.0:4762 --map embassy` after the image name. Connect normally with `--connect HOST:4762`. The server chooses the map and assigns one of four spawn positions. Omitting the map starts the training range.

## Team Deathmatch

Add `--mode team` to a server, for example `./first-contact --server 0.0.0.0:4762 --map embassy --mode team`. For a local practice match against bots, run `./first-contact --map embassy --bots 2,3 --mode team`. Without the flag the server runs free-for-all Deathmatch.

Press `` ` `` (backquote) to open the console, which also works while you are down. It shows command output and server notices. Type a command with or without the leading `/`. `status` lists every player with their id, team and ping in a table. Admins also see addresses. `kill` ends your own life, which the kill feed shows as SUICIDE. `help` lists the commands.

Players join during a warmup and land on the team with fewer players. Type `/team red`, `/team blue` or `/team auto` in chat to change sides. You cannot leave the other team with fewer players than yours. Bots take the smaller side and change sides to keep the teams within one member of each other. Remote soldiers wear an armband in their team's colour.

When both teams have a member and at least one human has joined, a 15-second countdown starts. The match then clears the scores and places each team on its own half of the map. Each kill scores one point for the killer's team. Friendly fire is on, and a teamkill takes one point away. The first team to 30 wins, or the team with the most points after 10 minutes. A draw is possible. Switching sides during a match counts as a death. Players who join mid-match spawn straight away on their team's half. The result stays on screen for 10 seconds, and then the next warmup starts. A banner at the top shows the team score, the clock and your team, and the Tab scoreboard groups players by team.

Press **F5** in a match for the server admin menu. If you are not an admin yet, it asks for the server's admin password. The password is `admin` until an admin changes it in the menu, and `FC_ADMIN_PASSWORD` sets a different starting password. The server keeps only a hash of the password, in `admin-password.sha256` or the file named by `FC_ADMIN_PASSWORD_FILE`. A connection that enters a wrong password five times is locked out until it reconnects. Change the default before you open a server to the internet. The menu shows the match state and can start, restart or end the match. It can also add or remove bots, switch maps from a dropdown and kick players. The same actions work as console commands (`/login`, `/kick <id or name>`, `/password <new>`). A kicked player can reconnect.

Server admins (see the bot commands below) control the match from chat. `/match start` starts the match from the warmup or countdown, even if a team is still empty. `/match restart` restarts a running match on the same map. It resets the scores and the clock and places everyone on their team's half. Players stay connected on their current teams. `/match end` ends a running match or countdown early and returns everyone to the warmup. A new countdown starts once both teams have players. Every player sees who ran the command, and the server logs it. There is no ranked play yet, so forced results affect nothing beyond the current match.

## Controls and nickname

Press **F1** to configure your keys. Click a binding, press the new key and select **Apply**. Keys, mouse sensitivity, invert and volume are also saved in `settings.cfg` in the game folder. It is a plain text file, so you can edit it in Notepad or TextEdit while the game is closed (for example `move_forward = W` or `sprint = ShiftLeft, ShiftRight`). Delete a line to restore its default. If the game folder is not writable, the settings go to `firstcontact/settings.json` in your user settings folder instead. **F2** opens the server list. **F3** cycles between High (4.6 megapixels), Native (full display resolution) and Performance (2.3 megapixels). High and Performance never exceed the window resolution. Enter opens chat during a match. Hold Tab for Deathmatch scores. After death, wait for the three-second countdown and click the left mouse button to respawn. Use Join on the signed-in website for your verified nickname. F2 and direct connections play as guests.

Sign in to the [web lobby](https://firstcontact.kubemaster.com/), choose a unique nickname and use **Join** to play under that name. Changes take effect on your next web join. Direct connections, reconnects and F2 joins use guest numbers. The game receives a single-use ticket valid for 90 seconds. Avoid sharing the launch URL. Operators enable this by setting PLAYER_NAMES=1 on the announcement companion and providing the registered per-server token as FC_JOIN_KEY to the game server.

## Multiplayer map downloads

Use F2, the website Join button or `--connect HOST:PORT` with a compatible game build. If the installed Range or Embassy layout differs from the server’s version or is missing, the client downloads the matching JSON over the game’s TCP connection before spawning. F2 shows download progress. Gameplay continues over UDP when available.

The client checks the SHA-256 digest and validates the layout before use. Each map can be up to 8 MiB. The client keeps the latest downloaded revision per level in the user cache and leaves `assets/maps` untouched. Set `FIRST_CONTACT_MAP_CACHE` to choose a different cache directory. If saving fails, the current session can still use the validated map.

Servers read `assets/maps/range.map.json` or `assets/maps/embassy.map.json` at startup. Edit these files to change spawns, solid geometry, scenery, decorations or lights. Restart the server to publish the new revision. Clients fetch the server's map on join. They need a game build that supports the visual fields and the bundled models, textures and sounds.

- `solids` are rendered and participate in gameplay collision. `decorations` are rendered primitives with no collision.
- `scenery` and `models` place bundled plants and rocks. A model can participate in the Range's concealment display.
- `lights` place point lights. `hideouts` give Range bots places where foliage obstructs their view. `stations` place Range training dummies.

Run `cargo test --locked --offline` to validate the shipped map files and check map transfer and gameplay. See the [map authoring guide](docs/map-format.md) for a starter file, field reference, and playtest steps.

## Local movement traces (#37)

Set `FIRST_CONTACT_NET_LOG` to a dedicated log directory when launching the desktop client. Logging is off when the variable is absent or empty. Example on macOS:

```sh
FIRST_CONTACT_NET_LOG="$HOME/Library/Logs/FirstContact" ./first-contact --connect firstcontact.kubemaster.com:30762
```

From the source checkout run `python3 scripts/net_report.py` for the latest Mac trace, or pass a file or directory. The background writer keeps four 8 MiB JSONL segments. Names contain the Unix start time of the segment in nanoseconds, level and simulated latency. No addresses, identity, chat, absolute coordinates or tickets are recorded. No automatic uploads. The last buffered rows may be lost on abrupt exit. A full queue drops telemetry instead of waiting. Check the cumulative dropped count.

Each row represents one successful local simulation step. Start with the worst correction, including the ticks just after releasing movement. Compare against a healthy run on the same map with the same simulated latency.

- `seq`, `ack`, `pending`, `replayed` describe local input numbering, latest acknowledged input, queue depth including this step, and inputs replayed on reconciliation. `input_ack_ms` is the elapsed time since submitting the acknowledged input locally. It is null without a newly matched acknowledgement. It measures neither ping nor bullet impact time.
- `snapshots` counts processed snapshots before filtering. `udp_frames` counts accepted UDP snapshots, and `stale` counts discarded ticks across both transports. `tick_delta` is the advance of the latest authoritative tick. `since_snapshot_ms` measures time since the previous advance or trace start. Updates can arrive in batches. Gaps alone do not prove packet loss.
- `shift_mm` is the signed eye correction after replay. `correction_mm` is its length. `offset_mm` is the remaining smoothing vector. `applied_mm` measures the net correction at the simulation endpoint including offset decay. It excludes normal movement, prediction lead, gait and render interpolation. `reset` indicates a smoothing reset. Separate life transitions and initial spawn from movement.
- Compare `step_ms` with `frames` and `max_frame_ms` to identify a local stall or several catch-up ticks in one frame. These are client processing times, not wire arrival timestamps. The report excludes initial placement, death and respawn from its percentiles.

### Matching server traces

Set `FIRST_CONTACT_SERVER_LOG` to a writable directory on the game server. The hosted deployment uses `/tmp/net-trace` in the game container. Samples cover connected players only and rotate through four 4 MiB files on the pod's temporary volume. A pod replacement clears this history. Copy traces before restarting. No player names, IPs, chat, input contents or positions are included. The peer number is local to one server process.

Capture a single run while the problem is happening. Use the same client session and server instance. From a workstation with the game cluster selected, run:

```sh
kubectl -n firstcontact exec deploy/firstcontact -c firstcontact -- sh -c 'cat /tmp/net-trace/*-server.jsonl' > server.jsonl
python3 scripts/net_report.py ~/Library/Logs/FirstContact server.jsonl
```

The report matches fresh client updates by peer, server tick and input acknowledgement. The client must have peer logging enabled. Use one server run per capture because ticks and peer numbers restart. Compare durations on each host independently. Clock synchronization is unnecessary.

- `tick_us` is the interval between simulation starts, `late_us` the delay past the scheduled start, and `rescheduled` marks a clock reset after a long stall.
- `udp_batches` and `tcp_batches` count accepted input batches. `new_inputs` excludes duplicate sequence numbers, `queued` and `first_queued` describe the remaining queue. `waiting` marks a simulation hold for a missing input. `catch_up` counts extra movement steps. `skipped` counts acknowledged inputs retired without their own simulation step.
- `send_at_us` measures elapsed time from server tracing startup to the snapshot send attempt completing. `send_us` measures the time from tick start to that point. Check `route` and `tcp_backlog` before interpreting a gap. A successful socket write does not prove delivery. The client observes snapshots when it processes them.

## Local commits

Install the required hooks with `python3 scripts/fc_version.py install`. Stage changes and run `git fc-commit "fix(net): describe the change"` to bump and commit automatically. See [CLAUDE.md](CLAUDE.md).

Both desktop and headless binaries report the compiled Cargo package version with `first-contact --version`. The client window title includes it too. For a hosted game, set `FC_VERSION_FILE` to the same shared file in the server and announcement containers. The server writes its version on startup. The companion reads it for each heartbeat and supplies `X-Game-Version`. The lobby displays the version beside the build ID and keeps using the full revision to select compatible downloads. Older servers show only the build ID.

## In-game feedback

Press **F8** while playing to capture just the game window. Drag in either direction to crop, right-click to reset the crop and type a note of up to 240 characters. **Enter** shows the cropped image with a caption attached underneath. Check for private details, including chat and player names. **Esc** returns to editing or discards the draft. The match continues during editing.

- **F6** on the review screen saves a JPEG to `Pictures/First Contact` under your home folder, without uploading.
- To publish, sign in at https://firstcontact.kubemaster.com/ and select **Feedback code**. Select **Copy code**, paste the eight visible characters on the review screen with **Cmd+V** or **Ctrl+V** and press **Ctrl+Enter**. Codes are single-use, valid for 24 hours and limited to five per hour per account.
- The report creates a **public** GitHub issue in `obeleh/firstcontact` with the note, map, game version and cropped screenshot. The original screenshot stays in memory. The public image is served by the lobby. If submission times out, check the issue list before retrying.

Only the lobby receives `FC_GITHUB_ISSUES_TOKEN`, from key `token` in the optional Kubernetes Secret `firstcontact-feedback`. Restrict it to this repository with Issues read/write. Removing the variable disables posting. The lobby stores re-encoded JPEGs in PostgreSQL with a 512 MiB storage threshold. Closing a GitHub issue does not delete its linked image.

### Upload a map package from the lobby (#63)

Sign in with a verified email on the server's allowlist. Expand **Server admin · Upload map** on its lobby card. Choose a standalone `.map.json` or a ZIP and select **Stage map**. Check the displayed revision against the server log after the next restart. Players stay connected during upload.

Package one layout for the server's current slot at `assets/maps/castle.map.json`, `assets/maps/embassy.map.json` or `assets/maps/range.map.json`. Include optional GLB, PNG, JPG, JPEG or WebP files under `assets/`. Use simple ASCII filenames without spaces. For example, from a project containing your own assets run `zip -X package.zip assets/maps/embassy.map.json assets/shrub.glb`. Use a fresh archive with stored or deflated files, no archive comment or links. Limits are 128 MiB compressed, 256 MiB expanded, 8 MiB per layout, 64 MiB per art file and 1,024 entries.

The lobby checks the archive and basic layout shape. At startup the dedicated server checks the full game schema and spawn clearance, then pins the validated layout or falls back to the bundled map. The latest upload replaces the staged package. Re-upload a known good package to roll back. Clients fetch the layout via #54. Clients fetch missing catalog textures and models and the single GLB referenced by `visual_scene` over TCP before joining. Embed all textures and buffers in the GLB. For example, set `"visual_scene": "maps/scene.glb"` and include `assets/maps/scene.glb` in the ZIP. Staging replaces the scene path with a SHA-256 filename, so a change to the art changes the map revision. Additional loose files are not distributed. Keep a copy of the input ZIP. Only upload content you can share with every joining player. Uploads stay outside Git and releases, but joining players can save their own copies.

For the single-node deployment apply `deploy/25-map-packages.yaml` before the lobby and game manifests. Mount the same persistent volume at `FC_PACKAGES` on both, read-only on the game server. Configure the game's announce container with `FC_MAP_ADMINS` (comma-separated verified email addresses from the optional `map-admins` key of its own `range-key` Secret). Restart the announcer after changes. Empty disables uploads. The private heartbeat supplies permissions for that server only. Use distinct addresses and tokens per server. The game uses the same token via `FC_JOIN_KEY` to locate its package, so token rotation requires a fresh upload.

The same admins manage bots during a match. Their lobby join ticket carries an admin role, so they can type `/bot add [skill 1-5]` or `/bot remove [bot number or name]` in chat. Without a number or name, `remove` takes the newest bot. Each server gives its bots distinct random names such as `BOT Rambo`. Bots fill free player slots without restarting the match, and everyone sees a notice. A server without `FC_JOIN_KEY` grants these commands to clients connecting from the same machine. Set `FC_BOT_COUNT_FILE` on the server and `BOT_COUNT_FILE` on the announcer to the same shared file so the lobby's player count includes bots.
