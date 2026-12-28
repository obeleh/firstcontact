# Operation First Contact

**Stage 2 implemented · Local multiplayer playtest · Player feedback pending**

Build an original tactical FPS in Rust and Bevy. The first Ghost Recon is the reference for deliberate movement, atmosphere and readable terrain. The first playable should answer one question: **when I aim and fire, can I explain exactly where the shot landed and why?**

[Original discussion](https://chatgpt.com/c/6b2a2942-d94c-83eb-bf02-2246a3562d28) · [AI development rules](AGENTS.md)

## Licensing direction

First Contact is a noncommercial game. Include noncommercial assets in the shortlist when their terms cover our intended use. Record permission for modification, packaging with the game and sharing source files separately. Record any attribution requirements. Check the terms of code and artwork independently.

## Multiplayer maps

| Issue | Owner | Local implementation | Release |
| --- | --- | --- | --- |
| #34 | Codex | DONE · Loaded Range and Embassy layouts from versioned JSON. Editing Range cover changed the rendered obstacle and shot distance from 10 m to 3.875 m without rebuilding. | TODO |
| #54 | Codex | DONE · Joined Embassy over TCP with missing, cached, stale and matching layouts. All four sessions reached UDP gameplay. | TODO |
| #58 | Codex | DONE · Verified local TCP scene downloads, cached rejoin and UDP play. | TODO |

Passed `cargo test --locked --offline` with and without `--no-default-features`. Verify desktop packages and the Linux image together before rolling out FC07. Issue #58 adds recovery of missing catalog textures and scenery. Audio, player and weapon assets still ship with the client.

## Local playtest

**3.4 body hits and injury effects · DONE** — Press H, look left at the 15 m dummy and select semi-auto with B. Shoot the upper arm, then the thigh, then the head. Watch the rifle drop, the stance buckle and the dummy fall. The HUD shows hit region, HP lost, target hit count and HP left. T resets all four dummies and the shooter offline. Dead dummies stop intercepting shots.

The 100 HP scale is a first gameplay tuning pass. A head hit is lethal. Chest hits cost 85, abdomen 60, pelvis 55, thigh 40, lower leg 30, upper arm 28 and forearm 20. The closest region along the shot path takes the hit. No penetration, armor, bleeding or medical simulation is modeled.

An arm injury introduces aim sway and reduces sight transition speed to 58%, then 36% on further hits. Leg or pelvis damage disables jumping and jogging, with speed reduced to 56% and then 32%. Injuries last until reset or respawn. Both connected clients observed the same 72 → 32 → 0 HP sequence on the local Linux server. An attempted shot while down was rejected, and Enter restored a fresh player. Rendered offline checks confirmed all three dummy reactions.


**1.2 airborne movement** — Jumping preserves horizontal takeoff velocity until landing or collision. Aim stays free. A local Linux server test held strafe and turned 180° after takeoff. Forward speed remained 3.8 m/s across all 43 airborne snapshots, then ground steering resumed.

**4.1 soldier detail** — The torso assembly has 77,084 triangles, including the scanned head. The carrier, harness and pockets follow the chest and hips. Upper sleeves, forearms, left and right cargo trousers and fitted knee guards use separate meshes. Inspect the face, wraparound glasses, helmet and collar at the 15 m station with H enabled. The four reference soldiers and remote players share this model. Facial animation is outside the current range test.

**4.1 woodland** — Both sides of the range have a clearing and a second belt of firs beyond the walkable boundary. The 188 distant trees use an 8,788-triangle mesh that shares textures with the 70,406-triangle near mesh. Check both horizons and the view behind the barn.

**4.1 concealment check** — At spawn, look left toward the barn. Try spotting the four stationary soldiers unaided, then through the sights. Press H to hide left-side undergrowth and reveal distance signs at 15, 30, 50 and 70 metres. Press H again to restore cover. The soldiers react to hits but have no AI. Knee-to-waist shrubs fill the space between ground cover and taller bushes. Four shrub varieties and ferns share warmer sunlight, cooler shade and gradual distance haze.

**3.3 recoil and stance check** — With no mouse correction, the local server measured 0.17° of lasting rise after the first shot and 8.99° after a 20-round burst. Pausing resets the extra climb on the next shot. Calibration disables recoil. Z twice followed by Space twice triggered four distinct clothing sounds in the rendered client.

**1.2 and 3.3 update** — Standing peeks ease out up to 42 cm with a small head dip and about 3° of camera roll. Crouch and prone reduce reach. The rifle trails the head at low ready and stays centered through the sights. Both sides of the doorway passed the sightline and shot checks. A local Linux server fired six rounds at six-tick intervals and reloaded to 20. The rendered client triggered magazine release, insertion and the empty-reload bolt cue. Check the feel of the weight shift and audio levels in play.

**3.3 and 4.1 playtest update** — Recorded gravel and grass steps alternate feet with small changes in stride, pitch and loudness. Jogging is louder and crouching quieter. Prone movement fades a separate crawl recording in and out with speed. The rifle uses an outdoor recording and impacts arrive after a distance-dependent delay. Two rendered clients showed the updated soldier, smoother shading and additional gear detail. A six-second audio preview covered both surfaces. Check the mix in the range with the rifle firing.

**1.2 and 3.3 playtest update** — The HUD shows stance and FPS. Rendering requests unsynchronized presentation, with a 64 Hz simulation. Diagonal walking keeps 3.8 m/s forward speed and adds 2.28 m/s sideways. Revisit the resulting 17% diagonal speed increase after playtesting.

`cargo test --locked --offline` passed 22 tests on Mac. Adding `--no-default-features` passed 20 tests on Linux. A live local server run confirmed forward and diagonal speed, crouch, prone, jump, peek and recoil recovery. Check cloud placement, lean feel and recoil strength in the latest build.

Run `cargo run --locked --offline` from the project root on this Mac. Click once to capture the mouse. WASD moves, hold Shift to jog, hold Q/E to peek left/right, tap Z to lower one stance and Space to raise one stance or jump when fully standing, right mouse aims, hold left mouse for automatic fire, B toggles semi-auto, R reloads, C toggles between default recoil and calibration, F inspects collisions and shot data, T resets and Escape releases the mouse. Walk right to reach the wall and doorway.

Build c57fd9c used Bevy 0.18.0 and Avian 0.5.0; the game now uses Bevy 0.20.1 and Avian 0.8.0 (see FPS-22). Shots follow a straight ray from the rifle muzzle with a close-cover check. The moving plate travels at 18 m. The 100 m board sits farther left to give hip fire a clear path past the 10 m board. See [asset credits](assets/CREDITS.md) for the woodland models and surface materials.

Seven tests passed with `cargo test --locked --offline`. On Apple M5 Pro with Metal, a temporary scripted run fired from the hip and through the sights, recorded 18 rounds remaining and a centre hit at 10 m, then walked through the range house. Reviewed three in-engine views. Across frames 240–600 after the screenshot captures, 361 debug frame samples measured 16.61 ms median, 21.17 ms p99 and 22.00 ms maximum. Earlier screenshot capture frames included stalls. The script was removed before rebuilding.

Claude reviewed the implementation. Follow-up fixes covered near misses, moving targets, recoil recovery, rotated collision bounds, tree width, distant fog and shadow reach. The rifle, hands and uniform use original modular models with procedural animation. The shared soldier model incorporates a licensed head scan documented in assets/CREDITS.md. Tree collisions approximate the trunks and small decorative rocks have no collision. Physical controls, sound, recoil feel and the final visual direction still need player review.

## Stage 1 — A local shooting range

Launch directly into a small outdoor range on the development machine. Walk, crouch, aim down sights, shoot, reload and reset in seconds. One player, one rifle, one map. Run the simulation in-process and offline. Use the separate multiplayer mode for stage 2. Missions, enemy AI and co-op objectives stay outside both stages.

### Phase 1 — Establish the engine loop

The local [Chenzhui template](references/chenzhui-fps-template) at 157e8d1 pins Bevy 0.18.0, Lightyear 0.26.3 and Avian 0.5.0. [Noob Tube](references/noob-tube) at e191d4d declares Bevy 0.19.1 with a Git patch, Lightyear 0.29 and Avian 0.7. Its workspace declares AGPL-3.0-or-later. Keep the dependency sets separate during comparison. The manifests have been inspected. Runtime behavior remains unverified.

Use the references to assess controller and collision code reuse. Start with a compatible Bevy and Avian pair, pin the resolved versions and record the choice. Prefer the smallest working setup that can run locally without a server. Keep input, fixed-step simulation and presentation separate. Simulation owns ammunition, weapon timing and hit results. The view and audio consume those results.

| Task | Work | Pass condition | Needs | State |
| --- | --- | --- | --- | --- |
| 1.1 | Launch a window with a lit floor, scale markers, mouse look and keyboard movement. Document the local run command. | A clean build opens directly into the scene. Losing focus releases the mouse and clears held inputs. | — | IN PROGRESS |
| 1.2 | Add a colliding player body, gravity, crouch, slopes and a first-person camera. | Walk a measured path at two frame caps. Speed stays consistent, walls stop the body and a low ceiling prevents standing. | 1.1 | DONE |

### Phase 2 — Build the first test map

Block out the test map with simple geometry at one metre per world unit. Keep a flat calibration lane beside a rough woodland lane. Mark distances from the firing line. Put contrasting target boards in front of a solid backstop so a miss leaves a visible mark. Keep target positions and lighting repeatable between runs.

| Task | Work | Pass condition | Needs | State |
| --- | --- | --- | --- | --- |
| 2.1 | Place boards at 10, 25, 50 and 100 m as initial test distances. Add a reset action. | Distances match world coordinates. Reset restores the same position, orientation and target state without relaunching. | 1.2 | DONE |
| 2.2 | Add a low wall, doorway, tree trunk, grassy bank and elevated target. Provide a toggle for collider outlines. | Check from standing and crouched views that solid surfaces align with their collision shapes. Grass leaves the shot path clear. | 2.1 | DONE |

### Phase 3 — Make every shot accountable

Use a select-fire rifle with instantaneous hitscan. Both modes share a six-tick firing interval at 64 Hz. Disable random spread and recoil for calibration. Resolve the intended aim point from the centre of the view, then check the path from the muzzle to that point for nearer obstructions. Exclude the shooter. Prevent the muzzle from passing through solid cover. Use the first solid impact for both the target response and the visible mark. Treat projectile travel, drop and penetration as later design decisions.

| Task | Work | Pass condition | Needs | State |
| --- | --- | --- | --- | --- |
| 3.1 | Add hip fire, sight alignment, trigger handling, magazine and reload. | One valid press produces one shot and consumes one round. Holding the trigger, firing empty or firing during reload adds no shots. Reset restores ammunition. | 2.2 | DONE |
| 3.2 | Resolve collisions and show a toggleable last-shot view with aim point, muzzle path, hit object, distance and impact. | Centre and edge hits, near misses, backstop hits and blocked shots pass the checks below. Reset clears marks and diagnostics. | 3.1 | DONE |
| 3.3 | Add shot sound, impact cues, recoil and recovery. Keep a calibration toggle. | Recoil affects subsequent aim consistently. Each shot produces one report and the visible impact agrees with the recorded result. | 3.2 | IN PROGRESS |

### Phase 4 — Validate feel and visual clarity

| Task | Work | Pass condition | Needs | State |
| --- | --- | --- | --- | --- |
| 4.1 | Dress the woodland lane using the asset direction below. Keep the calibration lane intact. | Compare the three views and repeat the cover tests after dressing. Record any mismatch between visible and physical surfaces. | 3.3 | IN PROGRESS |
| 4.2 | Run the full range checklist on the local machine. Record hardware, frame caps, frame times, shot results and feedback on aim and recoil. | Explain every discrepancy, fix reproducible errors and rerun. Review the feel with Sjuul before starting networking. | 4.1 | IN PROGRESS |

### Range checklist

1. **Precision.** With recoil and spread disabled, fire five aimed shots at each board centre from the marked line. Each group should overlap at the intended point. Repeat just inside and outside each edge. Misses should reach the backstop.
2. **Cover.** Aim over the low wall while the muzzle is obstructed. The wall must take the hit. Step clear and repeat. Check the doorway edge, tree trunk and elevated target from both stances.
3. **Timing.** Repeat the same trigger sequence at two sustainable frame caps. Compare shot counts, ammunition, reload duration and impact positions. Check a quick click between simulation ticks and a held trigger across reload.
4. **Feel.** Enable recoil, hide diagnostics and move between lanes. Check that the sights settle predictably, footsteps match the surface and the player can distinguish a hit from a miss. Record subjective feedback separately from collision failures.

## How the scene should look and sound

Aim for **high-quality, grounded realism**. Apply the [visual quality requirements](AGENTS.md#visual-quality) to finished maps and models. Avoid a faceted low-poly look. High polygon counts carry no extra value on their own. Spend detail where the player sees it most often, especially hands, equipment, doorways, tree trunks and the silhouette of a target. Use smooth contours, natural proportions and believable material response. Avoid retro pixel effects and exaggerated wear.

Build one short section of the test range first. A damp track crosses a stand of pines, passes a broken plaster wall and ends at a brick relay building. Use overcast daylight, muted greens, cool grey stone and weathered red tile. A rusty antenna gives players a landmark from the ridge. Keep the same sky, exposure and scale while comparing assets.

| Layer | First combination to try | Acceptance check |
| --- | --- | --- |
| Ground and forest | Sample [Poly Haven](https://polyhaven.com/) soil, rock and bark with one consistent family of pine, birch, fern and grass models. Blend leaf litter into the track. | Roots meet the ground, foliage holds up in motion and distant tree changes preserve the skyline. |
| Range building | Build original modular walls, roofs and openings in Blender. Try [PanelkaPack](https://kureca.itch.io/panelka-pack) surfaces on concrete outbuildings and selected [FPS Buildings](https://github.com/petroulacl/fps-buildings-env-kit) props where they match. | The doorway fits the player and its visible edges match the collider. |
| Hands and rifle | Fit one pair of first-person hands to the rifle. Defer the full character rig to multiplayer. | Hands follow the weapon during reload and sights stay aligned while crouching. |
| Sound | Combine a quiet wind bed, local tree movement, gravel and leaf footsteps, and a distinct indoor room tone. | Footsteps change with the surface and shots sound distinct from distant impacts. |

These are candidates awaiting in-engine review. For every sample, record source URL, author, license, attribution, modification and redistribution terms before inclusion. Keep restricted originals outside Git. Prefer an original replacement when rights or visual fit are unclear. Normalize models in Blender to metres, align pivots and texture density, and export GLB with consistent roughness and normal maps. Use separate collision shapes. Keep older PSX packs out of the default set.

Capture the same three views after each art pass, at arm’s length, across the track and from the firing line. Compare them side by side and walk the route in motion. Check material consistency, camouflage, shadow transitions and whether a change in foliage detail changes the apparent edge of cover. Get Sjuul’s visual review before expanding the asset set.

## Stage 2 — Multiplayer networking on the same range

The same range runs in-process offline or on a 64 Hz authoritative server. The reference template pins Lightyear 0.26.3 for Bevy 0.18. We chose ordered TCP messages for this four-player LAN prototype to reuse the existing fixed-step simulation. A delayed TCP packet can stall later snapshots. Both sides should use the same build. The protocol is intended for trusted local play.

From the project directory, start one server and run the client command in each separate terminal. Both commands default to 127.0.0.1:4762. For the first build on a fresh machine, let Cargo download dependencies.

```sh
cargo run --locked --no-default-features -- --server
cargo run --locked -- --connect
```

For LAN use, pass the server's LAN address and port after each flag. After a disconnect, press Enter to rejoin with a fresh session, then click to capture the mouse. Local hits are orange and other players’ hits are blue. Marks follow the plate while inspection retains the original hit coordinates. The server holds up to four slots. Online play disables the local reset shortcut. The server resolves hits against other players and shared dummies. Enter respawns a downed player. Launch without arguments for the offline range.

### Verification on 22 December 2026

Two rendered Mac clients joined the headless Linux server and observed movement, crouching and identical shots. Four scripted clients using the real prediction and socket code ran separate clean and impaired trials. Each trial produced 24 shots and 96 matching impact records, including 20 observations of blocked shots. Every client ended with 14 rounds before the reconnect check. The replacement joined with 20 rounds and no past shots.

| Server egress | Median shot acknowledgement | p95 | Maximum |
| --- | --- | --- | --- |
| Local baseline | 17.2 ms | 32.1 ms | 32.3 ms |
| 35 ms delay, 8 ms jitter, 2% configured loss | 59.7 ms | 90.5 ms | 137.7 ms |

Linux netem recorded 40 additional drops in the final impaired trial. Across 2,036 correction samples in that trial the median was zero. The 4 m maximum occurred on replacement at the spawn point. All four clients settled within 1 mm. Eight automated tests pass on both macOS and headless Linux. Temporary input drivers were removed. Claude reviewed prediction, catch-up and sound. Local firing feedback is immediate, and the server confirms the final impact at its simulation tick. Moving targets can shift while the input travels.

### Follow-up verification

Two rendered clients recorded all four server-confirmed moving plate hits at identical offsets as the plate moved. A forced disconnect after one shot rejoined with a new player ID, 20 rounds and no previous shot history. The reconnect check invoked the reconnect action programmatically. Nine client tests passed with `cargo test --locked --offline`.

### Milestones

| Task | Work | Pass condition | Needs | State |
| --- | --- | --- | --- | --- |
| 5.1 | Run the simulation on a headless Linux server and connect two clients. | Both players see each other move, crouch, leave and rejoin. The server runs without a GPU. | 4.2 | DONE |
| 5.2 | Add client prediction, reconciliation and remote interpolation. Give the server authority over ammo, timing and hits. | Repeat the range checks with two clients. Match shot IDs across server and clients. Both see the same final impacts, including blocked shots. | 5.1 | DONE |
| 5.3 | Repeat with measured latency, jitter and packet loss, then four clients. | Record corrections and shot acknowledgement times. Verify no duplicate shots, permanent divergence or stale impacts after reconnect. | 5.2 | DONE |
| 5.4 | Publish desktop previews and Linux server images. | Check download contents and connect to a container. | 5.3 | DONE |
| 5.5 | Host the lobby and range. | Local Mac client joined and left, stale listing expired. Hosted client joined via TCP 30762 and fired. GET /v1/servers showed 1/4. | 5.3 | DONE |
| 5.6 | Smooth local and remote movement. | Tested interpolation and reconnect to VPS. | 5.3 | DONE |
| 5.7 | Update installed previews and sync assets with Git. | Staged Git assets match 45 source files. Verify downloaded archives on both desktop systems. | 5.4 | IN PROGRESS |
| 5.8 | Binary UDP gameplay with TCP fallback. | Measured 170 shot confirmations in delay and loss tests. Linux VPS joined via UDP with TCP chat. | 5.6 | DONE |
| 5.9 | Add reliable text chat. | Two local clients received ordered text over TCP while UDP remained active. Verify keyboard interaction manually. | 5.8 | DONE |
| 5.10 | Simulated latency and run speed. | 17 shots confirmed at both 0 and 60 ms, Shift reached 6 m/s in movement test. | 5.8 | DONE |
| 5.11 | Grounded death animation. | Verified standing, fall, grounded pose and T reset in rendered frames. Remote falls use momentum. | 5.6 | DONE |
| 5.12 | In-game server browser. | Live discover_and_join test retrieved a server and joined over UDP. | 5.5 | DONE |
| 5.13 | Web lobby with build-matched downloads. | Show only released clients corresponding to the announced game revision. | 5.5 | DONE |
| 5.14 | PostgreSQL accounts and email verification. | CI tested redemption, replay rejection, login and logout. Verified live PostgreSQL TLS and SMTP login. No external email sent. | 5.13 | DONE |
| 5.15 | Join from the web or copy an OS-specific command. | Test listed destinations and platform changes. | 5.12 | DONE |
| 5.16 | Increase prone peek reach to 21 cm. | Check both directions and cover clipping. | 5.1 | DONE |
| 5.17 | Preserve the lobby origin for account requests. | Check browser POST origin and rejection of foreign origins. | 5.14 | DONE |
| 5.18 | Distinct audible impacts for six materials. | Check world hits, character strikes and misses. | 3.3 | DONE |
| 5.19 | Smooth the reload across render frames and timing corrections. | Compare 60, 120, 144 and 240 Hz. | 3.3 | DONE |
| 5.20 | Original detailed diplomatic district multiplayer map. | Test multiple clients, cover, spawn safety and street and interior views. | 5.12 | IN PROGRESS |
| 5.21 | Pick an account nickname and use it in multiplayer. | Verify uniqueness, session checks, guest fallback, chat and HUD. | 5.14 | IN PROGRESS |
| 5.22 | In-game HUD settings and persistent key mappings. | Remap, conflict, cancel, restore defaults and restart. | 3.3 | IN PROGRESS |
| 5.23 | Optional conventional AI players at five skill levels. | Check sight, reaction, movement, fire, reload and multiplayer damage. | 5.20 | IN PROGRESS |
| 5.24 | Plant human-height cover inside the range. | Check movement, trunk collisions, views and calibration lanes. | 3.2 | IN PROGRESS |

## Handoff

Use local main and keep the reference clones outside project history. Record each completed task’s commit, run command, observed result and remaining gaps. Only move to the next stage when its prerequisite has been demonstrated. Future mission design can use the proven multiplayer range as a starting point.

### Range preview 2bd4fbf and lobby 6392226 verification

- `cargo test --locked --offline` passed 33 tests with three opt-in tests skipped. Prone Q/E reaches 21 cm each way. The Mac URL launcher connected to the deployed range.
- Headless Chrome rendered Join and Download game. The platform selector produced the expected host and port commands. All three live links passed `unzip -tq`. Both `--update-assets` and `--update` succeeded in a disposable Apple silicon install. Windows execution remains unverified. The preview tag was pushed manually before publication after an older workflow received HTTP 403 creating a release.
- Signup CI passed with mock mail. Live empty JSON with redacted Origin and same-origin Fetch Metadata reached field validation. Cross-site and same-site probes returned 403. No test email was sent.

Tasks 5.18 and 5.19 passed 35 tests with cargo test --locked --offline. An instrumented range shot and partial reload produced one metal cue, one magazine removal and one insertion. All 50 rendered reload samples advanced. The simulated corrections test covers 60, 120, 144 and 240 Hz.

5.20 IN PROGRESS — Expanded the district beyond the first overview to 104 × 102 m. Both covered passages lead to the embassy alleys. Local cargo test --locked --offline passed 64 tests, with 3 opt-in tests skipped. Adding --no-default-features passed 37 tests. The ignored chat_two_clients test passed against the local Embassy server. Captured the gate, west passage and hall. The hall is dark and needs a lighting pass. Human balance testing remains open.

5.6 reopened in #37. The server now queues short bursts instead of acknowledging a batch after one movement step. Local A/B runs of measure_walk against 5179a89 and the candidate with 100 ms round trip, packet reordering and four consecutive UDP losses per 59 packets showed maximum correction 219.140 mm and 0.000 mm respectively (1,024 steady movement samples each). Live comparison and subjective rendering review pending.

### Embassy playtest

- 5.20 and 5.23 IN PROGRESS. The next hosted playtest uses Embassy with one skill-3 bot. Check the avenue and both side routes. The bot chooses nearby solid cover after taking damage or firing a burst, then moves back out. It has no global pathfinder.
- Player feedback (#40–42). The fir canopy uses the original branch mesh and masked twigs. A push-off and two footholds allow climbing the range bank. On a fatal hit, follow the collapsing head until Enter requests a random server-selected respawn. The local Embassy smoke test recorded a bot kill and a respawn at a different site with full health.
- Aim follows stride and movement speed. Aiming reduces sway. Calibration keeps the static zero. Use cargo test --locked --offline and cargo test --locked --offline --no-default-features to check simulation and presentation.
- On the M5 Pro, nine-second stationary 3456 × 2234 debug captures measured 13.3 to 55.9 FPS on Range and 64.8 to 70.9 on Embassy. These are isolated window-size comparisons. Live fullscreen frame rates depend on the scene. The world now scales to at most approximately 2.3 million pixels and the HUD retains window resolution.

## #37 Local netcode diagnostics

DONE · Codex added opt-in client movement traces and scripts/net_report.py. The offline client suite passed. A loopback run of the ignored measure_walk test with 60 ms simulated latency logged 832 ticks with zero dropped rows. Live Embassy confirmed a 1.75 m reset after 447 ms without a newer snapshot. TODO · Compare client scheduling with server send timing before tuning smoothing.

## #1 Embassy and #37 client logging release

DONE · Integrated the six Embassy commits through 7c36d59 and the local façade fixes with client diagnostics. Offline client and headless tests passed, including fence collision and map parity. A local render confirmed the south windows and front fence. Verify the hosted map hash 9f774ff3f3a3 on join.

### #37 Server trace correlation

Codex · Local verification passed with 60 ms simulated latency. An injected 180 ms local server pause yielded a 189.6 ms send interval and a 196.8 ms client observation gap at tick 1265. The same tick retired four inputs and produced a 237.5 mm correction. Verify hosted capture by matching peer, tick and acknowledgement. Do not infer the cause of earlier live incidents from a synthetic pause.

## #64 Conventional Commits

DONE locally. Install with `python3 scripts/fc_version.py install`, then use `git fc-commit` after staging. Verified with `sh scripts/test-version.sh` in a disposable repository including a linked worktree and merge. The checks reject missing, incomplete and mismatched bumps. Preview distribution continues to use commit SHAs.

## #66 Compiled game version

DONE locally. Desktop and headless `first-contact --version` reported 0.2.0. Verified the server's version file through an authenticated local heartbeat and Chrome server card at 390 and 1280 px. All three lobby tests passed with isolated PostgreSQL. Release TODO. Roll out the new lobby, announcement companion and game server with the shared version volume.

## #68 In-game feedback

Local editor DONE. Verified an F8 capture, crop and caption preview in the Metal client with synthetic controls. The PostgreSQL-backed lobby tests cover sign-in, expiry, one-time codes, issue construction and JPEG retrieval with GitHub mocked. No real player feedback is sent by tests.

#66 release titles DONE locally. Tested the publish step with a stub GitHub CLI and the Cargo manifest from e1d919b5. Expected First Contact v0.4.0 (e1d919b5). Existing preview tags and download links are unchanged.

## #63 Lobby map packages

Local implementation DONE · Release TODO. Verified a signed-in Chrome upload of an Embassy ZIP with a GLB on isolated PostgreSQL. The headless server started with the matching revision 900ce54e36b4. Checked with `cargo test --locked --no-default-features` and `python -B lobby/test_accounts.py`. Configure server admin emails and shared storage before deployment. Client art transfer remains #58.

#63 follow-up DONE locally. Added Castle, standalone JSON, archive reference checks and spawn elevation validation. Chrome upload to an isolated lobby produced revision 40d68af118e6 for a synthetic Castle slot layout, matching the restarted local server. Embassy ZIP revision 900ce54e36b4 also matched. Passed all 96 headless checks with `cargo test --locked --offline --no-default-features` and 3 PostgreSQL tests with `python -B lobby/test_accounts.py`. Hosted rollout and #58 art transfer remain TODO.

#58 and #63 integration · Local DONE. Verified TCP recovery of missing catalog files, scene digest validation, private admin ZIP staging and cached reconnect. The client joined Castle slot revision 1a01d53130b5 with a test scene. Passed cargo test --locked --offline with and without --no-default-features and isolated lobby PostgreSQL tests. Hosted verification pending.

#119 · IN PROGRESS · Faster desktop downloads. In run 51227914094 Mac arm64 queued for 603 seconds out of 742 seconds total. Use one macos-15 allocation for both targets and keep Windows and Linux parallel. Build only the shipped desktop binary and avoid recompressing ZIPs in artifact storage.

Local checks passed with actionlint 1.7.12 and the workflow packaging and archive scripts using v0.55.0 binaries. Verified both signed Join launchers and games with lipo and codesign, all three ZIPs with unzip, and failure when the arm64 archive was absent. Hosted cold and warm runs still needed to measure the combined cache and check the five-minute target.

#119 · Test cleanup DONE. Combined six overlapping spawn and cache tests into three. Preserved map fixture, on-disk, parsed, hash, slice identity and invalid spawn checks. Passed `cargo test --release --locked --offline --no-default-features` (139 tests), `sh scripts/test-version.sh` and actionlint.

#119 · IN PROGRESS · Manual Windows cross-build benchmark on a single-use Linux worker. Restrict dispatch to main and the two maintainers. Measure the first build with any existing dependencies and a forced warm game rebuild, check PE format and list DLL imports. This job does not publish binaries. Windows gameplay and macOS packaging remain separate checks.

### #119 — Optional Linux cross-builder (IN PROGRESS)

Players receive the usual Windows x64 ZIP. Run the manual benchmark and release instructions in scripts/runner/README.md. Keep native Windows on push and after a failed manual cross-build. Mac signing stays on macOS. Publication stays on GitHub-hosted Linux.

The isolated three-CPU builder completed the initial cargo build --locked --release --bin first-contact --target x86_64-pc-windows-gnu in 32m04s. file identified PE32+ x86-64, objdump showed no MinGW runtime DLL dependency and unzip -tq passed for the packaged client. The first Actions worker exited 139. Retried with .NET hardware intrinsics and ReadyToRun disabled. Checked both workflows with actionlint, the launcher and packaging with shellcheck and the pod with kubectl apply --dry-run=server. A Windows launch, cache transfer between disposable pods and a five-minute release remain unverified.

GitHub Actions run 51290758714 on fc-linux-cross-02 passed at eb76e79 in 4m18s. Both passes reused dependencies (1m58s, then 1m46s after touching src/main.rs). bash packaging/windows-cross.sh and unzip -tq passed in that same checkout.

#119 — Run gh workflow run publish.yml --ref main -f cross_windows=true -f windows_only=true with a fresh runner to produce a Windows Actions ZIP independently of queued Mac jobs. Actionlint passed. Check the cross job and archive separately from publication.

#119 — Registration previously crashed with exit 139 before the runtime settings took effect. Apply them before config.sh and disable core dumps before reading the registration token. ShellCheck passed. A clean pod registered and accepted cross job 51293280426 with mac skipped.

#119 — Linux cross-compilation is the default for Windows. Run 51293280426 uploaded a verified x64 ZIP 35m22s after push. Hosted Linux is used without an available trusted runner. A replacement pod read 1.9 GiB of build outputs and 143 MiB of crate data from the new 100 GiB PVC. A simulated 90 GiB threshold on disposable Linux storage cleared both cache directories and preserved the unrelated file. ShellCheck and Actionlint passed. Warm end-to-end time pending fresh registration.

#119 — Prioritize idle VPS builders by role for trusted main commits. Keep ARM, Docker and release credentials hosted. Publish validated Windows and Mac archives independently under a per-SHA lock. Actionlint, ShellCheck and simulated create/append paths using the verified Windows ZIP passed. Runner discovery needs a repository runner read credential.

#119 — Manual mac_test dispatch uses the fc-native-mac label and omits publication and Windows jobs. The local Swift launcher compiled and passed codesign verification with the Command Line Tools. Actionlint passed. Verify both architectures via the workflow artifact.

#119 — Automatic Mac selection uses an expiring idle signal and a hosted fallback. The first laptop run needed SDKROOT for the C compiler. Confirmed C headers, Swift compilation, signing and runner registration before enabling routing. Check Mac job assignment and release files separately.

## FPS-06 · Direct world and HUD output

DONE in v0.268.1 (#766) with obeleh/bevy 3397efe. Only the two game
cameras opt in.
Keep the existing resolution, four MSAA samples, weapon, fog, glass and
HUD. Compare stock and direct paths at High 1440p with six level-3 bots on
Embassy after one full warm-up lap. Target a median offscreen FPS gain
above 10%, check p99 and the worst interval and compare the same poses
with and without night vision. Check the normal window path separately.

Ran the four-launch command in docs/profiling.md on Apple M5 Pro at
2175210 with obeleh/bevy a57a940. All 4,032 measured frames per path
were 2560×1440. Stock and direct medians were 109.2 and 108.1 FPS.
The p99 fell from 15.27 to 14.82 ms but max rose from 29.52 to
33.67 ms. The two pairs gained 2.1% and lost 3.0%. This earlier build
missed the cutoff. The later fork also defers empty HUD clears. Its direct
output is already enabled in both FPS-03 baselines.

## FPS-03 · Limit work to visible shadow receivers

DONE. Compared the shipped v0.268.1 renderer with its stock path,
then tested conservative cascade culling on 23b5db6 with the same renderer
and bot code in both modes. Keep 2560×1440 High, MSAA 4×, four 4096
shadow maps, the existing light projection, fog and full distance. Preserve
offscreen casters whose shadows reach the camera, including both cascades
in a blend. Test a separate exclusion for the HUD camera's unused shadow
lists. Warm up one complete Embassy lap with six level-3 bots, then time
2,016 frames. Reverse block order and repeat whole launches. Retain game
changes above 1% median FPS gain with consistent tails and matching views.
Report p99, max, 1% low and the share within 5 ms. Inspect normal and
night vision captures before keeping any change.

As a second FPS-03 trial in the pinned Bevy fork, use the same padded
side planes to scissor directional shadow draws. Large buildings that
straddle the planes can still fill pixels outside the useful rectangle.
Keep a full clear and unchanged texel coordinates. The fork has already cleared
the adoption threshold. Require more than 1% median FPS for each new
change in either repository with equivalent visuals and stable tails.

Built with `cargo build --release --locked --bin first-contact`. Used
the six-bot command in docs/profiling.md with FC_STOCK_RENDERER=0 in
both builds. Used scripts/background-app.sh on M5 Pro Metal. Measured
4,032 frames per build in release, candidate, candidate, release order.
The local candidate includes #775. The v0.268.1 comparison also includes
that change in bot behavior and every launch overlapped compilation.
The v0.269.0 preview (23b5db6) and candidate have identical bot code.

| Baseline | Median FPS | Pair gains | p99 ms | Max ms | 1% low FPS | ≤5 ms |
| --- | --- | --- | --- | --- | --- | --- |
| v0.268.1 | 111.4 → 114.9 | +10.4%, −5.2% | 20.54 → 45.09 | 139.25 → 77.86 | 24.1 → 18.2 | 0 → 19 |
| v0.269.0 | 109.5 → 122.2 | +30.8%, +2.3% | 14.20 → 15.74 | 35.41 → 37.07 | 56.9 → 51.6 | 12 → 135 |

In the v0.269.0 comparison the first pair had no sampled compiler during
timing. Both runs in the second pair overlapped the Mac CI build. The
+11.6% pooled median is load sensitive. Slow frames still need work.

Repeated the two game changes together against unmodified 23b5db6 in
four local matches. In the temporary test build, each view used eight
84-frame blocks in ABBA BAAB order. Reverse the order in alternate
matches and retain offsets 10–79 to exclude switches. No compiler or
second game was sampled. Both paths rendered 3,360 timed frames.
Median rose 118.1 → 129.3 FPS (+9.48%), winning 38/48 adjacent pairs.
West Alley gained 1.8%, taxi 12.7% and garden 21.7%. Mean world shadow
entries fell from 12,483 to 7,373 and HUD entries from 19,973 to zero.
The maximum fell from 27.82 to 24.07 ms and budget hits rose from
0 to 106. But p99 rose from 12.72 to 14.95 ms and 1% low fell from 61.3
to 58.0 FPS. FPS-17 and FPS-18 below investigate those slow frames.
Two shorter isolation tests disagreed between pooled and paired medians.
There is no reliable separate FPS estimate for the HUD exclusion.

In separate no-bot checks against v0.269.0, used FC_SHOT_DIR in place of
FC_SHOT_TIMING_ONLY with FC_SHOT_SETTLE=96, repeating with FC_SHOT_ADS=1.
Inspected 18 pairs at 1440p including normal, aiming and night vision.
Mean absolute RGB differences were 0.06–1.54 out of 255. No obvious lost
shadows. Moving silhouettes, smoke, rapid turns and other maps remain open.

Rejected the fork scissor trial. Used a temporary bevy_pbr override of
3397efe and the same four-match block protocol, now with the game change
always enabled. The draw rectangle covered 49.5% of the shadow texels.
Across 3,360 samples per mode the pooled median fell 154.7 → 152.6 FPS.
The paired median gain was 0.81% (27/48 wins). P99 fell 13.34 → 10.80 ms,
max 28.43 → 25.99 ms and 1% low rose 60.8 → 76.0 FPS. Budget hits fell
752 → 697. One mixed-mode run reached 202.1 median FPS, but only 1,043
of 2,016 frames met 5 ms. The previous run reached 142.8. The fork pin
is unchanged.

`cargo test --release --locked -p fc-client --lib` passed 405 tests with
one ignored. Includes offscreen casters and the 2D compositor exclusion.
`cargo fmt --all --check` and `python3 scripts/lint-changed.py origin/main --release` passed.

## FPS · Next ten experiments

TODO in priority order for six bots on Embassy. The targets below guide
measurement. They are not projected FPS gains. Compare each change against
the fastest retained build, then recheck combined costs. Use the same
two-lap route, reverse order, include cuts in whole runs and separate
concurrent builds. Require over 1% median FPS, no repeatable regression
in slow frames and matching visuals. At 7.73 ms the cutoff saves about
0.077 ms. Steady 200 FPS needs 5 ms including the slow frames.

1. Draw the HUD on the 3D camera when sizes match. Remove one full-screen
   image read and draw. Retain the compositor for night vision and scaling.
2. Specialize the common opaque shader. Avoid irrelevant material branches
   and skip sun lighting only where its contribution is zero. Target
   10% less shading time in West Alley, including a glass and flash check.
3. Instance repeated soldier gear across players using a shared mesh and
   separate joint transforms. Cut gear submissions by 25% with six visible
   players. Keep hit tests, silhouettes and animation timing unchanged.
4. Sort opaque batches by approximate depth within compatible materials.
   Test whether drawing large close walls first saves 10% of fragment
   work without another depth pass or disturbing transparent draw order.
5. Keep static shadow depth in reusable tiles. Redraw dynamic casters
   each frame and invalidate moved geometry, sun and projection changes.
   Save 0.25 ms after accounting for depth copies and tile management.
6. Replace distant building detail with screen-error-bounded geometry.
   Target 30% fewer distant triangles under 0.5 pixel error. Recalculate
   for zoom and preserve windows, doorways and breakable cover.
7. Retain static draw commands across frames. Refresh changed bins on
   visibility, material, pipeline or mesh changes. Cut CPU queue time by
   20% without expanding the bounds of individual objects.
8. Share deformation across world and shadow passes. Start with two-bone
   garments and wind-driven hedges. Require 15% less vertex processing
   time including any compute pass and temporary buffers.
9. Reject hidden actor parts as a group before doing individual render
   preparation. Keep each actor that could contribute a visible shadow.
   Cut hidden-player render CPU time by 25% while leaving simulation live.
10. Reproject only validated smoke lighting samples under GPU pressure.
    Keep new pixels, moving silhouettes, opacity and the HUD current.
    Cut smoke p99 by 25% with three grenades and check the clear route too.

## FPS-17 · Prevent sustained drops below 100 FPS

DONE locally. Prioritize reductions in frames over 10 ms, the longest
consecutive run over 10 ms, p99 and 1% lows. Retain the 200 FPS goal.
In two prior matches 700 of 980 slow frames were in West Alley, including
a 96-frame streak. First test skipping sun shading when its contribution
is zero in Bevy, retaining coat and transmission. Track visible point
light changes around spikes. Test West Alley with six level-3 bots and
the full Embassy lap, High 1440p MSAA 4× after 2,016 warm-up frames.
Reverse trial order, count frames and streaks over 10 ms, separate camera
cuts, monitor host load and inspect comparable shots. Target 20% fewer
slow frames, over 1% median FPS gain and no change to visual quality.

### What changed in the Bevy fork

A point light that disappeared from every cluster could still schedule
six shadow faces indefinitely. Clearing the caster lists left the light
in the render world. A 45 ms flash could keep work alive for hundreds
of frames. In one trace Bevy was preparing five cubes after several
shooters had fired.

On the local Bevy branch perf/embassy-stalls, 54cd8bb releases absent
point and spot lights while preserving their synchronized entities.
7393741 keeps at most one unused point shadow cube for up to 24 frames
after the last active point shadow. It has no casters or cluster entries.
This avoids repeated teardown during a burst. Additional active lights
still receive their own shadows immediately. Shadow map size, filtering,
flash strength, duration, distance and simulation are unchanged.
Both commits are included in the 92d0943 pin below.

### Experiments and rejection criteria

M5 Pro Metal, FC 07e0f2c plus the FPS-03 candidate. Used the six-bot
command in docs/profiling.md. Every launch used 2,016 warm-up and 2,016
measured frames. Compare the number of frames over 10 ms and the longest
streak in complete matches, including camera cuts.

- The sunlight shortcut gained only 0.2% on the route and lost 0.3%
  in West Alley. Dropped it.
- Immediate removal alone looked promising in short blocks. In the
  alley the temporary local muzzle effect pulsed every 21 frames.
  Eight 84-frame blocks per view in ABBA BAAB order, then reversed,
  retaining offsets 10–79, gave 400 → 50 slow frames in 1,680 per path.
  An already removed light stays absent until it becomes visible again.
  On the ordinary route slow frames were rare, 2 → 3 per 1,680.
- Continuous removal alone gained 9% median FPS, but slow frames rose
  from 65 to 525 per 4,032, concentrated during active shots. Rejected
  that version in favor of bounded reuse. A point-light shading shortcut
  had inconsistent results, including a 319 ms hitch and one match where
  the player died and the local flash stopped. Dropped the shortcut.

### Fixed firing schedule

To keep the light schedule independent of player death, the temporary
test used three camera-mounted lights with the same range, intensity
and shadow settings as the local flash. Two appeared for six frames
each in warm-up (frames 1686–1691 and 1692–1697). The third appeared
for the first six frames out of every 21. Six level-3 bots were still
free to fire and move. Repeat West Alley for all views. Keep one mode
for the entire launch. Both paths logged active and prepared light
counts. The control reproduced the old behavior of clearing caster
lists without removing stale point lights. No pulses, extra lights,
diagnostic switches or tracing remain in the clean build.

| West Alley launch | Frames over 10 ms / 2,016 | Longest streak | Median FPS | p99 / max ms | 1% low FPS |
| --- | ---: | ---: | ---: | ---: | ---: |
| Control 1 | 1,516 | 596 | 91.4 | 13.79 / 31.43 | 58.8 |
| Bounded reuse 1 | 2 | 1 | 126.8 | 8.59 / 14.56 | 108.7 |
| Bounded reuse 2 | 4 | 1 | 126.6 | 8.64 / 15.93 | 104.7 |
| Control 2 (concurrent compiler) | 1,405 | 263 | 96.0 | 20.65 / 42.71 | 38.0 |
| Control 3 (concurrent compiler) | 1,592 | 896 | 89.4 | 33.68 / 145.20 | 18.8 |
| Control 4 (concurrent compiler) | 1,831 | 321 | 88.5 | 26.52 / 65.22 | 26.6 |

The first pair without compiler overlap gained 38.7% median FPS. The
second bounded run repeated the result. Compiler activity overlapped
all three remaining controls, so the clean comparison has only one
control. This measures a specific buildup of inactive lights. Bot
movement and gunfire still varied between launches.

### Ordinary Embassy route

The final release build without any test lights or diagnostic switches
ran the three views with six bots after the same warm-up. With no
compiler overlap, 10 of 2,016 frames exceeded 10 ms, all isolated.
Three were near camera cuts. Median 166.8 FPS, p99 9.54 ms, max
23.56 ms, 1% low 86.1 FPS, 427 frames within 5 ms. An earlier run of
the same binary during a build had 247 slow frames (longest run 15),
139.0 median FPS, p99 37.98 ms and max 100.31 ms. Fixed simulation
peaked at 28.15 ms during the build and 0.57 ms in the repeat.
There is no paired clean baseline for this route. Recheck the taxi
view and fixed simulation under load separately.

Used a local Cargo paths override for bevy_pbr only with
`cargo build --release --locked --bin first-contact`,
`cargo test --release --locked -p bevy_pbr --lib` and
`cargo test --release --locked -p fc-client --lib`. Three engine
tests and 408 client tests passed, one client test ignored.
`cargo fmt --all --check` and
`python3 scripts/lint-changed.py origin/main --release` passed.
Nine matched 1440p views without bots, including indoor, outdoor and
night vision shots, showed no obvious loss of lighting or shadows.
Live multiplayer and other hardware remain unverified.

## FPS-18 · Raise the frame rate floor to 110 FPS

IN PROGRESS. First Contact pins obeleh/bevy de98411. A steady 110 FPS
floor remains unverified. A slow interval exceeds 1000/110 ms. Track counts and
streaks alongside 1% lows, p99, max and the 5 ms goal. On the prior
six-bot run 30 of 41 misses were in West Alley. Target p99 at or
below 9.09 ms, no consecutive misses and a 1% low of 110 FPS. Test
whether batching shadow passes reduces CPU submission and GPU waits.
Compare against 7393741 in offscreen High 1440p MSAA 4× through the
same six-bot Embassy route, 2,016 warm-up and 2,016 measured frames.
Use the fixed firing schedule from FPS-17 for reproducibility. Retain
only repeatable gains over 1% with better tails and identical settings.

### Tests in one match

Built a temporary release client with the FPS-17 light schedule and
switches for batching and dormant views. Alternated 84-frame blocks
in ABBA BAAB order within each view, reversed the next match and kept
offsets 10–79. Counts below include only these block interiors. Use
whole matches for streaks. Both paths used the same binary, with the
control issuing one task per shadow pass. The temporary client staged
the control passes individually. This can add CPU overhead compared
with the prior clean build.

- Batching alone reduced West Alley misses from 444 to 57 per 840
  frames without concurrent compilation. Median FPS rose 109.5 → 127.3
  and p99 fell 15.57 → 10.34 ms. The trial with compiler overlap had
  more misses (589 → 800) and lost 11.6% median FPS.
- Rejected skipping dormant views on its own. Two whole West Alley
  launches with no compiler during measurement gave 92 → 573 misses
  per 2,016 frames even though the median rose from 117.3 to 127.3.
  The six frames during a pulse were particularly slow.
- Combined both changes. West Alley misses fell 459 → 12 then
  531 → 76 per 840 frames. Both runs were free of compiler overlap.
  Across 1,680 frames per path median FPS rose 106.9 → 142.9, p99
  fell 16.55 → 10.56 ms, max rose 22.02 → 22.38 ms and the 1% low
  improved from 57.7 to 75.4 FPS.
- On the ordinary route with no extra lights, misses fell 83 → 29
  then 66 → 6. The second launch overlapped compilation. Across
  1,680 frames per path median FPS rose 169.4 → 171.2 (+1.07%),
  p99 fell 12.35 → 9.74 ms and 1% low rose 69.8 → 83.8 FPS,
  but max rose 15.99 → 20.69 ms.

### Whole matches under sustained fire

Kept the setting fixed for all 4,032 frames in West Alley, including
the warm-up. These launches had different host loads and bot actions.
CPU percentages below are medians across the measured seconds for all
other processes, with 100% representing a single core. Compiler samples
come from one-second process checks. The lack of a compiler does not
guarantee an idle host.

| Mode | Other CPU | Compiler | Misses / 2,016 | Streak | Median FPS | p99 / max ms | 1% low FPS |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| Control | 336% | yes | 98 | 7 | 121.1 | 11.61 / 18.95 | 71.8 |
| Batch | 290% | yes | 36 | 1 | 121.2 | 9.19 / 10.24 | 107.0 |
| Batch | 602% | yes | 542 | 139 | 118.7 | 42.33 / 118.52 | 15.2 |
| Control | 880% | warm-up | 1,308 | 165 | 90.1 | 30.60 / 60.16 | 26.7 |
| Combined | 573% | no | 283 | 14 | 120.8 | 11.29 / 18.89 | 78.0 |
| Combined | 696% | no | 1,337 | 113 | 100.8 | 26.13 / 95.40 | 27.5 |

The combined change improved the alternating comparisons. The full
matches do not establish a sustained 110 FPS floor. The diagnostic
build batched all shadows of a camera together.
The clean version batches up to ten passes (one cube plus four cascades)
on macOS, leaving larger scenes parallel. It keeps clear/load decisions
in graph order and each pass's shadow texture, samples and diagnostics.
Other platforms keep one pass per buffer and the prior handling of
dormant shadows. No changes to shadow distance, filtering or resolution.

### Local verification

Bevy 92d0943 on top of 7393741. Used the same bevy_pbr paths override
as FPS-17 with `cargo build --release --locked --bin first-contact`.
The two `cargo test --release --locked -p <package> --lib` runs passed
3 bevy_pbr and 408 fc-client tests with one client test ignored.
`cargo fmt --all --check`, rustfmt on the changed light module and
`python3 scripts/lint-changed.py origin/main --release` passed.
The client logs both floors, with a test for exact budgets and streaks
ending on the last frame. No trial switches or extra lights in the
final build. These trials used 3397efe with the local override.

The trial build captured nine pairs with FC_SHOT_DIR, FC_SHOT_SETTLE=96
and no bots. Mean absolute RGB differences were 0.08–0.97 out of 255.
West Alley, taxi and night vision comparisons showed no obvious lighting
loss. Motion and live multiplayer are unverified.

### Final binaries, ordinary route

Compared clean 7393741 and 92d0943 builds via the offscreen six-bot
command in docs/profiling.md with FC_STOCK_RENDERER=0. Measured each
full lap after 2,016 warm-up frames. Kept cuts and the entire tail.
The first four launches used ABBA order. After the compiler stopped,
the extra pair used BA. New compilations started during the retry.

| Mode | Other CPU | Compiler | Misses / 2,016 | Streak | Median FPS | p99 / max ms | 1% low FPS |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| Control | 285% | none | 27 | 4 | 205.8 | 9.55 / 22.17 | 77.2 |
| Candidate | 1008% | active | 818 | 96 | 118.7 | 56.06 / 131.61 | 13.6 |
| Candidate | 579% | active | 78 | 11 | 166.4 | 15.37 / 93.78 | 30.8 |
| Control | 507% | active | 148 | 8 | 162.0 | 23.12 / 96.23 | 23.2 |
| Candidate | 1133% | active | 1362 | 160 | 98.9 | 59.69 / 133.98 | 12.8 |
| Control | 1159% | active | 355 | 21 | 148.1 | 50.45 / 124.56 | 14.5 |
| Candidate | 278% | idle cargo | 16 | 2 | 182.7 | 8.94 / 27.67 | 89.2 |

A final candidate launch after compilation stopped had an idle Cargo
process. P99 met the 110 FPS budget at 8.94 ms. There were 16 misses,
11 in the taxi view, with two consecutive at most. Compared with the
only quiet control, the median fell and maximum rose, while p99 and
1% low improved. Under heavy load the last BA pair also showed more
misses with the candidate. Bot actions vary. This is insufficient to
claim a general speedup or a stable floor.
Next isolate the taxi transition and record frame waits near the
remaining spikes before deciding whether to adopt the candidate.

### Integration

The game uses the published obeleh/bevy first-contact-0.18 revision
92d094360d3ae77368f9dc652b202974cd132468. Verified the pinned source
with `cargo metadata --locked --format-version 1 --filter-platform aarch64-apple-darwin`.
The timings above predate the rebase onto a808902, which includes
changes to the Embassy map. Repeat the six-bot run on the updated map.

## FPS-19 · Identify the cost of the slow Embassy views

DONE locally. Target fewer dips below 110 FPS and
more frames within 5 ms without changing gameplay or visual settings.
Use the normal release six-bot command from docs/profiling.md, offscreen
High 1440p MSAA 4×. Measure 2,016 frames after a full 2,016-frame
warm-up. Base interval p50 / p99 / max 5.42 / 9.75 / 31.42 ms,
32 misses, longest 4. Fixed simulation p99 0.28 ms. FC_FRAME_PASSES=1
failed on Metal (cannot allocate counter sample buffer). Temporarily
isolate scene layers in alternating blocks to identify expensive work.
Restore every layer, require over 1% median improvement on the affected
workload, check p99, streaks and screenshots before keeping changes.

The layer diagnostic used 16 blocks of 42 frames per view, cycling
eight modes then reversing them. Reversed the next match. Kept offsets
10–37. Removing the last two cascades' casters saved 1.32, 0.47 and
0.41 ms in alley, taxi and garden on the compiler-free run. Test
tighter caster bounds along the direction of incoming sunlight. Keep
both cascades, overlap, map sizes, bias, filtering and render distance.

The serial and parallel trials used identical bounds and the same
client. Both preserved entity order. Timings included scheduling
on Bevy's compute pool.

### Where the time went

The #788 baseline above used cc6ff9a. The complete layer tests and
culling trials used 97073ce (same Embassy map revision 9da2917cdeaa).
An initial vertex counter failed on GPU-only meshes. Retried with
fallible position access. The counts below exclude unreadable vertices,
include repeated instances and cascades and precede GPU culling.

Median frame intervals in ms in the compiler-free diagnostic, 168
measured frames per mode. Removing a layer estimates its marginal
cost, including changes to occlusion and queueing. These savings
overlap and cannot be added.

| Temporarily omitted | West Alley | Taxi | Garden |
| --- | ---: | ---: | ---: |
| Nothing | 5.56 | 5.35 | 4.20 |
| All sun casters | 3.82 | 4.63 | 3.89 |
| Two far sun caster lists | 4.25 | 4.88 | 3.80 |
| Camera Mesh3d list | 5.53 | 4.98 | 3.99 |
| Meshes outside the scenery hierarchy | 5.58 | 5.94 | 4.27 |

In one alley sample, 13.3 million of 14.0 million readable vertex
references were in the sun lists. The largest two meshes by repeated
vertex count were distant privet (3.83 million) and shrubs (3.30
million). Actors were a smaller contributor in these views. This does
not measure a room containing six directly visible opponents.

### Tighter bounds on distant casters

Retain the two near cascades. For each farther perspective slice,
extrude its corners toward the light. Test each world-space bounding
box against the resulting planes. Reject only a box lying entirely
beyond a padded plane. Include the blend region, retain meshes without
bounds and respect NoFrustumCulling. Recompute from the current view
and light each frame and reuse the storage.

The first four launches used temporary release switches in shadow_detail.
Each view had eight 84-frame blocks in ABBA BAAB order, reversed in
launches two and three. Kept offsets 10–79 to exclude switches. Two launches
overlapped builds during measurement and one during warm-up. Among
3,360 measured frames per mode the median rose 124.3 → 127.3 FPS
(+2.43%), p99 fell 31.99 → 22.92 ms, max fell 103.00 → 91.09 ms,
1% low rose 17.6 → 23.9 FPS and 5 ms hits rose 281 → 365. Misses
below 110 FPS fell 736 → 541. The worst single frame in West Alley
rose 25.43 → 81.79 ms and garden median fell 0.4%. Median counts in
the two far cascades in West Alley fell from 9,344 to 3,740 entries.
For the two launches without builds during measurement, the median
rose 131.9 → 140.0 FPS and misses fell 258 → 200 per 1,680 frames,
but max rose 48.51 → 59.36 ms. Host load and bot actions varied.

### CPU scheduling

Compared one worker task per cascade with serial filtering in the same
alternating blocks. In the first two launches, during builds,
median FPS rose 4.9%, but p99 culling time rose 0.32 → 1.95 ms.
In a compiler-free repeat the median culling time fell 0.110 → 0.077 ms,
but its p99 rose 0.185 → 1.041 ms and frame misses rose 70 → 107 per
840 samples. The next repeat also lost median FPS. Keep the CPU filter
serial. It runs after Bevy's existing parallel visibility pass.

### Combined results and remaining risk

Two more paired launches with CPU timing added 1,680 frames per mode.
The culling pass went from 0.029 to 0.136 ms median, 0.078 to 0.281 ms
p99 and 0.198 to 1.264 ms max. Median FPS rose 130.3 → 150.8 and
misses fell 298 → 156, but frame p99 rose 20.57 → 24.18 ms and max
rose 54.81 → 74.71 ms.

The six paired launches yielded 5,040 frames per mode, including busy periods.

| Metric | Existing | Tighter bounds |
| --- | ---: | ---: |
| Median FPS | 126.1 | 136.2 |
| West Alley median FPS | 120.0 | 140.7 |
| Frames below 110 FPS | 1,034 | 697 |
| Longest streak within a measured block | 36 | 24 |
| Frames within 5 ms | 389 | 626 |
| 1% low FPS | 20.8 | 23.9 |
| p99 frame time (ms) | 26.48 | 23.67 |
| Max frame time (ms) | 103.00 | 91.09 |

For the three launches without sampled compiler activity during timing,
2,520 frames per mode, median FPS rose 132.0 → 146.7 and misses fell
391 → 230. P99 fell 19.31 → 14.23 ms but max rose 54.81 → 66.08 ms.
Garden misses rose 24 → 50 in this subset. The improvement is clearest
in West Alley. Investigate individual stalls in Taxi and Garden next.
The timings do not establish a steady 110 or 200 FPS.

### Release verification

Removed diagnostic switches and counters. Ran the following commands
with CARGO_TARGET_DIR set to the worktree's tmp/target.

```sh
cargo build --release --locked --bin first-contact
cargo test --release --locked -p fc-client --lib
cargo fmt --all --check
git diff --check
python3 scripts/lint-changed.py 97073ce --release
cp "$CARGO_TARGET_DIR/release/first-contact" tmp/matched19
game="$(scripts/background-app.sh "$PWD/tmp/matched19")"
FC_SHOT_OFFSCREEN=1 FC_SHOT_1440P=1 FC_SHOT_FIXED_VIEW=1 \
FC_SHOT_TIMING_ONLY=1 FC_SHOT_SETTLE=672 FC_FRAME_WARMUP=2016 \
FC_FRAME_COUNT=2016 FC_FRAME_LOG="$PWD/tmp/live19a.txt" \
FC_SHOT='-27,0,-13,36,-11;6,0,7,0,-12;-25,0,-63.3,64,-6;-27,0,-13,36,-11;6,0,7,0,-12;-25,0,-63.3,64,-6' \
"$game" --map embassy --bots 3,3,3,3,3,3
```

415 client tests passed, one ignored. Formatting and diff checks
passed. No new Clippy findings. The release run overlapped a build.
Median 144.4 FPS, 1% low 35.2 FPS, p99 19.75 ms, max 82.70 ms,
229 of 2,016 frames within 5 ms, 341 below 110 FPS, longest streak 46.
Taxi contributed 219 misses. Fixed simulation p99 was 0.49 ms.
Compare paired blocks above for the effect of this change. Background
load varied too much to compare separate launches directly.

Compared nine fixed 1440p stills without bots after 96 frames per
pose, including the tunnel, lobby, outdoor views and night vision.
Mean absolute RGB differences per image ranged from 0.032 to 0.302
on a 0–255 scale. No visible loss of shadows in these views. The
first pose was under the map and adds little coverage. Motion, other
hardware and live multiplayer remain unverified.

## FPS-20 · Avoid shadows for empty space below the scene

DONE locally. Started from #818 (aab7451). Tested whether the
downward view in Taxi includes empty space below the lowest visible
receiver. Keep the existing shadow quality, overlap and wind allowance.
Compare the same offscreen six-bot route and inverted block order as
FPS-19. Aim for over 1% median FPS gain with fewer frames beyond
9.09 ms. Check p99, max, longest streak and reference images including
night vision before retaining the change.

### Height measurements

The merged release build at aab7451 used Embassy 9da2917cdeaa. In a
full lap during compilation, 695 of 2,016 frames missed the 110 FPS
budget, 376 of them in Taxi. Only 18 misses fell in the first 12
frames after each cut combined. Median 123.9 FPS, p99 33.57 ms, max
113.59 ms. The host was busy enough for a fixed simulation peak of
47.18 ms. Use within-view comparisons for attribution.

The first two trials counted the unlit sky sphere in the visible bounds.
The minimum stayed at −700 m. Discarded that approach. Marked the sky,
stars and moon as non-receivers. The lowest bound was then usually −2 m.
Fall back to the full view for missing bounds and volumetric smoke.

Testing the additional planes after Bevy visibility cut Taxi's median
counts in cascades 3 and 4 from 2,382 and 2,226 to 2,155 and 1,248.
In four launches with compiler overlap, 3,360 samples per mode, median
FPS rose 124.7 → 129.4, misses fell 1,040 → 997 and Taxi misses fell
379 → 326. P99 rose 21.94 → 23.25 ms and max fell 74.78 → 71.45 ms.
The host load was variable enough to warrant a second approach.

### Updated Embassy

Repeated on a723224 with the new playground blocks (revision
a1dadcbd04da). Tested clipping all camera slices to the lowest visible
receiver before Bevy builds the lists, in addition to the extra planes
afterwards. Four launches without sampled compiler activity, 3,360
frames per mode, gave 134.2 → 127.7 median FPS. P99 fell 20.29 →
17.69 ms and max fell 81.71 → 66.06 ms, but 911 → 1,022 frames took
over 9.09 ms. Dropped the early clip.

Retested only the extra planes. The temporary binary computed the
height before light visibility so the variants could share a switch.
Use the normal release six-bot command from docs/profiling.md, High
1440p MSAA 4×. Each view alternated eight 84-frame blocks as in FPS-19,
retaining offsets 10–79 and reversing the sequence in launches two
and three. Kept the entire 2,016-frame warm-up out of the samples.

| Updated map, 3,360 samples per mode | Existing | Extra planes |
| --- | ---: | ---: |
| Median FPS | 126.12 | 132.72 |
| Frames within 5 ms | 608 | 711 |
| Frames below 110 FPS | 787 | 680 |
| Longest streak within a measured block | 16 | 29 |
| p99 frame time (ms) | 29.33 | 24.44 |
| Max frame time (ms) | 81.86 | 73.03 |
| 1% low FPS | 23.7 | 28.9 |

All four launches overlapped compilation. West Alley gained the most,
117.54 → 131.16 median FPS and 319 → 217 misses. Taxi had 289 → 322
misses and 125.42 → 124.70 median FPS. Garden had 179 → 141 misses,
but median FPS fell 178.92 → 150.99. In the two launches with less
background CPU use, Garden medians were 231.48 → 229.70 and Taxi
134.53 → 145.21. Treat isolated view results as noisy. The tighter
test is most effective in West Alley, where the summed median counts
in the two distant lists fell from about 3,937 to 1,160.

### Implementation

Recompute the floor from the current visible meshes after camera
culling. Use the same world bounds as caster testing and account for
vertex sway on both sides. Combine the floor constraint with each
camera plane that points away from the sun, making the new normal
perpendicular to the sun. An offscreen object that can shadow a
visible surface still passes. Only the two far cascades use this
extra test. No cross-frame cache or new render targets are needed.

### Release verification

Removed trial switches and counters. The final implementation reads
the visible meshes after both visibility passes. Ran the following
with CARGO_TARGET_DIR set to the worktree's tmp/target.

```sh
cargo build --release --locked --bin first-contact
cargo test --release --locked -p fc-client --lib
cargo fmt --all --check
git diff --check
python3 scripts/lint-changed.py a723224 --release
```

419 client tests passed, one ignored, including a new test that keeps
casters along rays from the clipped boundary and rejects a caster that
can only reach below it. Formatting, diff and changed-line lint passed.
Ran the FPS-19 release command with matched20 and live20a.txt. No
compiler was sampled. Across 2,016 frames after 2,016 warm-up frames,
median 156.7 FPS, 1% low 88.3 FPS, p99 10.57 ms, max 20.08 ms. There
were 640 frames within 5 ms, 102 below 110 FPS (longest run two) and
47 below 100 FPS (longest run one). West Alley contributed 71 misses,
Taxi 29, Garden two. Fixed simulation p99 0.30 ms and max 0.49 ms.
A single full lap cannot establish the speedup.

Compared the nine FPS-19 fixed views with the updated map in both
builds, 96 frames per pose without bots. Mean absolute RGB differences
were 0.016–1.026 out of 255. No apparent loss of shadows outdoors,
inside or in night vision. The under-map pose remains unrepresentative.
Motion, grenade smoke and live multiplayer remain unverified.

### Repeat and decision

Two more alternating trials on the updated map started after a quiet
period but compilation resumed. Among 1,680 frames per mode, median
FPS rose 135.11 → 148.73, misses fell 199 → 138, p99 fell 16.46 →
11.69 ms and max rose 40.72 → 88.44 ms.

Pooled all six updated-map comparisons, 5,040 frames per mode. No
failed launches. Each run had some build activity during timing.
The same game process rendered both paths with no external frame
pacing. The numbers include changes in combat and machine load.

| View | Median FPS before → after | Below 110 FPS before → after |
| --- | ---: | ---: |
| West Alley | 119.30 → 129.14 | 362 → 277 |
| Taxi | 127.86 → 132.77 | 353 → 359 |
| Garden | 169.62 → 157.67 | 271 → 182 |
| All | 128.40 → 136.41 | 986 → 818 |

Keep the late filter. Pooled median FPS rose 6.2%, misses fell 17.0%,
5 ms hits rose 869 → 1,119, 1% lows rose 26.4 → 31.3 FPS and p99
fell 25.38 → 21.17 ms. The longest streak within a measured block
rose 16 → 29 and max rose 81.86 → 88.44 ms. Taxi contributed both.
Garden lost median throughput while reducing misses. The 110 FPS floor
and steady 200 FPS remain open. Next isolate the periods of elevated
frame times around player death, killcam and flash lighting with
matched game events before attributing the remaining stalls.

## FPS-21 · Identify sustained drops in six-bot combat

DONE locally. On fe5294a, align health, killcam, muzzle light and
smoke transitions with the existing raw frame intervals. Compare
like-for-like views after 2,016 warm-up frames. Reproduce the most
expensive state in alternating blocks with rendering layers isolated
temporarily. Keep improvements over 1% with fewer misses over 9.09 ms,
inspect p99, max and 5 ms hits and retain the same combat and visuals.
For the fork, prototype reuse of unchanged static directional shadow
depth, invalidating changed views and geometry. Target at least 0.25 ms
saved after cache maintenance without stale casters.

### Combat and timing

The map with #824 is d53bbe8c3d91. The rebased baseline reached
153.2 median FPS, p99 15.07 ms and max 54.44 ms with 356 of 2,016
frames below 110 FPS. Load and bot routes vary. The earlier FPS-20
paired results cover the previous map.

Added state changes before the raw intervals in FC_FRAME_LOG. A full
six-bot run spent 637 frames alive in West Alley without muzzle lights
or smoke, median 118.4 FPS and 36 misses. All 35 lit frames in that
view met 110 FPS. A separate stationary West Alley run showed 115.5
FPS alive before death and 115.6 FPS afterwards in the middle block
without muzzle lights. The slow state occurs without a killcam.

The fixed-view route disables killcam playback. Repeated the Taxi
pose with FC_SHOT_FIXED_VIEW=0, 720 warm-up frames and 3,310 measured.
The player died at sample 2,021, replay started at 2,274 and 8 of
1,036 replay frames took over 9.09 ms. The camera moves during replay,
so this cannot isolate its cost. Whole run p99 8.69 ms, max 16.12 ms.

### Cursor release

Used `sample "$pid" 8 2 -file tmp/combat21.sample` in a fixed West Alley
run. The main thread was in Winit cursor grab for 282 of 2,461 samples,
280 waiting on the window server. Bevy retries grab on every changed
CursorOptions, even for an identical value. Skip the redundant write
when the cursor is already released and visible. Preserve the explicit
capture request on click. In the repeated sample, zero of 2,475 main
thread samples were in cursor grab. The sampled West Alley median
changed only from 116.8 to 117.1 FPS.

Four paired runs used the FPS-19 protocol and the same executable.
The control marked existing released cursor state changed on each
PostUpdate to reproduce the original Winit work. No compiler activity
was sampled during timing. This measures a background window, not
active play with a captured mouse.

| View | Median FPS before → after | Frames below 110 | p99 ms | Max ms |
| --- | --- | --- | --- | --- |
| West Alley | 118.98 → 119.90 | 134 → 109 | 10.50 → 10.78 | 15.81 → 13.42 |
| Taxi | 139.32 → 165.49 | 112 → 40 | 11.12 → 10.19 | 26.51 → 19.76 |
| Garden | 218.03 → 257.73 | 29 → 0 | 9.64 → 6.55 | 30.54 → 8.00 |
| All | 144.83 → 184.88 | 275 → 149 | 10.62 → 10.32 | 30.54 → 19.76 |

Each mode covers 1,120 frames per view, 3,360 total. Median FPS rose
27.7%, 1% low rose 72.4 → 87.4 FPS, 5 ms hits rose 906 → 1,399 and
the longest streak within a block stayed at four. Future background
comparisons need this same cursor behavior on both sides.

### Static directional depth experiment

Built the local obeleh/bevy prototype on 92d0943 with
`cargo --config 'paths=["tmp/pbr-21"]' build --release --locked --bin first-contact`.
In the temporary client, mark fixed Embassy solids and non-pool box
props after excluding moving plates. Split visible casters per cascade,
bake static depth on a miss, copy it to the working array and draw moving
casters each frame. At four 4096² Depth32Float layers the extra texture
and each full copy cost 256 MiB apiece. The cache key tracks light,
view, matrices, caster membership and revision. Asset reloads and
pipeline changes still need explicit invalidation. The experiment
logged refreshes to stderr, replaced with trace logging in the local
fork branch perf/embassy-static-depth (0bdc129).

Repeated the four alternating launches with FC_MODE=2, FC_FLIP=0,1,1,0.
Saw 7,123 hits and 241 refreshes including warm-up and switches.
Among 3,360 retained frames per mode, median FPS rose 151.11 → 155.24
(0.176 ms saved), misses fell 647 → 507, 5 ms hits rose 873 → 918
and max fell 33.70 → 25.22 ms. However p99 rose 11.55 → 12.75 ms
and the longest streak rose 14 → 23 frames. Taxi accounted for 97
fewer misses while Garden added 12. Excluding launch two with compiler
activity, median rose 153.62 → 155.00 (+0.9%, 2,520 frames each), p99
rose 11.98 → 13.01 ms and West Alley fell 115.21 → 113.97 FPS.

Compared twelve 2560×1440 no-bot pairs. Mean absolute differences
were below 0.50 on an 8-bit scale. Inspected West Alley, Taxi, Garden,
interior and night vision. No obvious missing shadows in those views.
These checks cannot establish correctness during motion or asset changes.
Keep the prototype local. It missed the savings target and prolonged
dips. The game keeps its existing renderer and dependency pin.

### Release verification

Repeated the FPS-19 release commands using base fe5294a, executable
tmp/done21 and report tmp/live21a.txt. The client suite passed 421
tests, one ignored. Formatting, diff and changed-line lint passed.
The release used the pinned fork without experimental switches.
No compiler activity was sampled. All 2,016 frames after 2,016 warm-up
frames rendered at 2560×1440. Median 161.5 FPS, 1% low 90.3 FPS,
p99 10.04 ms, max 17.35 ms. Fixed simulation p99 0.27 ms. There
were 724 frames within 5 ms, 42 below 110 FPS (longest four), and
21 below 100 FPS (longest one). Separate launches had different
background load and bot movement. Use the paired results for attribution.

West Alley accounted for 27 misses, Taxi 14 and Garden one. All 27 in
West Alley occurred while alive with no muzzle light or fog volume.
Investigate that steady view next, separating opaque shading and
geometry submission from full-screen passes. A steady 110 FPS floor,
200 FPS, and any benefit with the mouse captured remain unverified.

## FPS-22 · Reduce West Alley stalls

DONE. The performance trials used main 160a8f3 and the FPS-21 cursor and logging fixes.
Separate opaque pixel cost from geometry submission, shadow rendering
and other layers with temporary render controls. Use the FPS-19
six-bot offscreen route at High 1440p MSAA 4× after 2,016 warm-up
frames. Target more than 1% improvement in the affected view with
fewer frames over 9.09 ms. Compare p99, max, longest streak and
5 ms hits. Restore all layers and compare matched views before keeping
an optimization. Preserve lighting, moving foliage and player detail.

### Attribution and GPU queue depth

The new Embassy revision is cbec6a3c10cf. The unbounded six-bot
baseline on 30cab61 overlapped a build. Median 129.1 FPS, p99
45.01 ms, max 91.69 ms and 781 of 2,016 frames over 9.09 ms.
Several subsequent runs also overlapped a second game.

A temporary build used the pinned engine sources with per-frame
render diagnostics in bevy_core_pipeline and bevy_pbr. Scissoring
opaque draws to one pixel retains geometry submission and removes
almost all raster work. Skipping those draws also removes encoding
and geometry. Neither test removes CPU phase preparation. Other
modes isolate alpha mask, sky and transparency together, and sun
draws by cascade. These controls are only for attribution. Skipping
an opaque draw also changes depth and later overdraw.

In an unbounded run the slow intervals shifted well past camera
changes. Registered queue completion callbacks after render submission
and sampled the distance to the latest completed frame every tenth
render update. In the measured lap, the West Alley median gap was
114 frames, Taxi 105 and Garden 92.5. Peak 114. This is a pipeline
backlog measurement including callback delivery. There was other
work on the host. A busy GPU can move the cost into the next
84-frame block. Discard unbounded short-block results for GPU
attribution, including earlier renderer trials. Recheck the size
of the FPS-21 cursor gain with a bounded queue as well.

Added FC_FRAME_QUEUE=3 for offscreen timings with FC_FRAME_LOG.
An ordered completion marker after the render graph bounds the
frames in flight. A temporary probe confirmed a maximum gap of
three frames before waiting. It initially ran before RenderApp
existed, so moved it after plugin installation. Unset or zero
preserves the original protocol. This setting adds a submission
and can stall the renderer. Keep it identical in both variants.

### Which work matters

Two reversed, queue-limited trials ran sixteen 42-frame blocks per
view, cycling eight modes and reversing, retaining offsets 10–37.
Pooled West Alley medians across 112 intervals per mode follow.
Both launches had background work, heavier on the first. These
are overlapping diagnostic costs. The camera test without opaque
pixels also allows later draws behind them to reach the screen.

| Diagnostic | West Alley ms |
| --- | ---: |
| Full frame | 16.61 |
| Scissor camera opaque to 1 pixel | 13.44 |
| Skip camera opaque draws | 12.88 |
| Skip combined alpha mask, sky and transparent draws | 15.28 |
| Scissor shadow draws to 1 pixel | 8.16 |
| Skip all shadow draws | 5.39 |
| Skip two far cascades | 12.74 |
| Skip two near cascades | 7.69 |

Both orders identified the near shadow passes as more expensive
than the far ones. In the fork test a conservative scissor around
the camera slice already fitted by fit_shadows. Keep full resolution,
the cascade matrices, overlap, filter footprint, wind and bias padding.

### Hidden receivers

A distant caster behind a wall can still shadow a visible surface.
Project each of the wall's five inward-facing planes along the
downward sunlight ray as far as the lowest receiver. Drop an
inflated box only when the entire segment stays behind one opaque
panel. Retain all candidates during volumetric fog, for shallow
sunlight or missing receiver bounds. Leave near cascades unchanged.

In the west view the two far lists fell from 774 + 299 entries to
294 + 64. In four launches using FPS-19 alternating blocks and a
three-frame queue, West Alley median rose 98.08 → 102.80 FPS
(1,120 frames each), misses fell 764 → 712, p99 rose 17.80 → 18.30
ms and max fell 80.24 → 75.41 ms. Two runs had concurrent builds or
another game. The two without sampled contention gave 106.97 → 108.25
FPS and 326 → 302 misses in West Alley. Taxi spent extra CPU work
without removing casters. Across all views and launches the median
fell 131.63 → 129.23 FPS and misses rose 1,273 → 1,278. Restrict
the test to large panels the camera faces and repeat.

### Cursor retest

Recreated the redundant Winit notification in the control as in
FPS-21, with the three-frame limit on both sides. One run without
sampled build or game contention gave median 164.58 → 169.02 FPS
(+2.7%), p99 10.72 → 10.63 ms, max 14.46 → 14.76 ms and 69 → 86
misses in 840 frames per mode. Garden had the clearest gain,
241.28 → 268.96 FPS. A second run overlapped other work. Pooled
median was 141.90 → 150.22 FPS, p99 16.86 → 13.81 ms, max 44.13 →
19.34 ms and misses 407 → 368. The original 27.7% estimate is
unreliable. This still only applies to an unfocused window.

### Directional shadow scissors

Keep all caster geometry. Convert the inward translation of each
fitted cascade side into texels using the orthographic projection.
Round outwards with four extra texels beyond the game's padded planes.
Fall back for nonparallel planes, invalid bounds and normal unfitted
maps. Scissors leave clear operations and the sampling transform
alone. In West Alley the first cascade drew into a 3,201 × 2,950
rectangle within the original 4,096² texture, about 44% less area.

Two reversed launches on the same binary with the gated wall test on
both sides had no sampled compiler or second game. Used the FPS-19
blocks with FC_FRAME_QUEUE=3. Across 1,680 frames per mode median
rose 160.38 → 178.09 FPS, p99 fell 10.14 → 8.94 ms, max fell
11.34 → 10.33 ms, 1% low rose 94.4 → 107.7 FPS, 5 ms hits rose
586 → 735, misses fell 157 → 11 and longest streak fell 2 → 1.
West Alley rose 117.79 → 132.68 FPS, Taxi 162.69 → 173.94 FPS
and Garden 245.88 → 316.36 FPS.

The narrower wall test on its own gave 119.83 → 119.45 FPS in the
target view, p99 11.02 → 10.72 ms, max 11.94 → 16.97 ms and
178 → 157 misses (560 frames each). It missed the median target.
With scissors active it also gave 119.47 → 119.61 FPS in the one
uncontended West Alley comparison, with 93 → 98 misses. Across
that lap the median fell 162.47 → 153.44 FPS and misses rose
107 → 136. Drop the wall test.

The first two runs of scissors alone overlapped CI and local builds.
At median background use of 9.5 and 13.4 CPU cores, 1,680 frames
per mode gave 123.44 → 115.92 FPS, p99 31.21 → 22.39 ms, max
86.73 → 90.24 ms and 696 → 768 misses. This test showed no
reliable improvement under build contention.

Repeated the standalone comparison. The run without sampled compiler
or game contention gave 164.11 → 180.78 FPS, p99 15.61 → 13.14 ms,
max 20.92 → 28.55 ms, 5 ms hits 300 → 366 and 135 → 97 misses
(840 frames each). West Alley improved 121.46 → 130.42 FPS and
91 → 57 misses, Taxi 157.85 → 172.27 FPS and Garden 250.13 →
315.81 FPS. The reversed run overlapped compilation.

Across **all four standalone runs**, including three with sampled
contention, 3,360 frames per mode, the same six bots, settings,
three-frame queue and map revision produced the following results.

| Metric | Full shadow area | Scissored |
| --- | ---: | ---: |
| Median FPS | 133.15 | 140.98 |
| West Alley median FPS | 107.81 | 114.84 |
| West Alley below 110 FPS | 587 | 491 |
| Frames below 110 FPS | 1,100 | 967 |
| Longest streak within a block | 24 | 30 |
| Frames within 5 ms | 673 | 837 |
| 1% low FPS | 24.7 | 34.0 |
| p99 ms | 27.32 | 18.98 |
| Maximum ms | 86.73 | 90.24 |

The median and number of misses cleared the target. Worst-case
time and longest streak regressed in the pooled data. The result
does not establish a steady 110 or 200 FPS.

### Local verification

The initial comparison used Bevy f602199 on perf/embassy-shadow-scissor
against the previous game pin 92d0943.
For local verification only, tmp/pbr-21 supplies the candidate
bevy_pbr sources with all other engine crates at the pinned revision.
No temporary visibility modes, cursor overrides or timing probes
remain in the release build. Set CARGO_TARGET_DIR to tmp/target.

```sh
cargo --config 'paths=["tmp/pbr-21"]' test --release --locked -p bevy_pbr --lib
cargo --config 'paths=["tmp/pbr-21"]' build --release --locked --bin first-contact
cargo test --release --locked -p fc-client --lib
cargo fmt --all --check
git diff --check
python3 scripts/lint-changed.py 160a8f3 --release
```

All four renderer tests and 427 client tests passed, one client
test ignored. No new changed-line lint findings. Formatting and
diff checks passed. Compared 13 matched no-bot 1440p shots of
West Alley, Taxi, Garden, a tunnel, interiors, doorway approaches
and night vision after 126 frames per pose. Mean absolute RGB
differences ranged from 0.018 to 0.724 on a 0–255 scale. No obvious
loss of shadows. These stills do not cover every sun angle, fast
motion, live multiplayer or other GPUs.

Repeated the FPS-19 release command using scripts/background-app.sh,
tmp/done22 and FC_FRAME_QUEUE=3. In tmp/live22.txt, after 2,016
warm-up frames, 2,016 frames at 2560×1440 gave median 176.6 FPS,
1% low 107.0 FPS, p99 8.90 ms, max 11.76 ms. 878 frames met 5 ms,
11 missed 110 FPS, two missed 100 FPS and no misses were consecutive.
Nine of the 11 misses were in West Alley, two immediately after
switching to Taxi. No compiler or second game was sampled.

The repeat tmp/live22b.txt had the same sample size and no sampled
compiler or second game. Median 175.0 FPS, 1% low 102.8 FPS,
p99 8.99 ms, max 12.65 ms, 878 frames within 5 ms, 17 below
110 FPS and three below 100 FPS. Again, no consecutive misses.
Both maxima were at sample 673, the second frame of Taxi. Check
the cost of view changes separately from sustained West Alley load.

### Integration with main

Pin the published obeleh/bevy first-contact-0.18 revision
336581362cd95ccb6d14be0b7223f07f7b881b5b in the workspace manifest
and lockfile. Repeat the six-bot route on the latest Embassy with
FC_FRAME_QUEUE=3 and no local source override. Track the remaining
West Alley stalls and the first frames of Taxi in #574.

### Bevy 0.20

The game now uses Bevy 0.20.1 and Avian 0.8.0 from obeleh/bevy
first-contact-0.20 ef4382fb2710e9bc798b90c2eb1b4e8cd505f1ac. That
branch carries the 0.18 fork's culling, light probe, directional shadow
scissor and direct output changes. Upstream now covers hidden light
shadow views. On macOS a point light's six cube faces share one command
buffer again. Each face still queues its own preprocessing first, so
this saves five of about 30 buffers per shadowed point light. The game shaders are WESL,
menus keep a local Button marker over the deprecated Interaction, and
the world camera sets ShadowLodOrigin. All six maps rendered offline
without shader or asset errors. Repeat the frame time comparison
against the 0.18 build before relying on the earlier figures.
