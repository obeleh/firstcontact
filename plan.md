# Operation First Contact

**Draft · 22 December 2026 · Local development · Next task 1.1**

Build an original tactical co-op FPS in Rust and Bevy. Capture the patience, tension and freedom of approach of the first Ghost Recon. Give the squad time to study the ground, choose a route and change its mind when a patrol appears. Reuse existing technology and compatible assets wherever that gets us to a convincing playable mission sooner.

[Original discussion](https://chatgpt.com/c/6b2a2942-d94c-83eb-bf02-2246a3562d28) · [Local product spec](plans/first-contact/spec.md) · [AI development rules](AGENTS.md)

## What the first mission should feel like

From a wooded ridge, the squad can see an old relay station on the edge of a village. The road is quick and exposed. A shallow stream winds through the trees and conceals the approach, but the banks block the view of a moving patrol. Players can split up, wait or change course. Once the first shot breaks the quiet, they must decide whether to press on or regroup.

**Proposed objective:** recover a field recorder and carry it to extraction. A downed carrier leaves it where a teammate can recover it. Everyone gets one life. Extraction with the recorder wins. Losing the whole squad ends the attempt. This premise gives us a way to test cooperation, navigation and shared mission state in a single outing.

Start with four players on a dedicated Linux server, then test six on roughly 1 km² of rolling woodland and village terrain. The objective, setting details and scale are working proposals. Leave the tactical map, squad commands, extra missions and progression for later.

## How the scene should look and sound

Aim for **grounded, moderately detailed realism**. Avoid a faceted low-poly look. High polygon counts carry no extra value on their own. Spend detail where the player sees it most often, especially hands, equipment, doorways, tree trunks and the outline of a moving soldier. Use smooth contours, natural proportions and believable material response. Avoid retro pixel effects and exaggerated wear.

Build one small stretch of the actual mission first. A damp track crosses a stand of pines, passes a broken plaster wall and ends at a brick relay building. Use overcast daylight, muted greens, cool grey stone and weathered red tile. A rusty antenna gives players a landmark from the ridge. Keep the same sky, exposure and scale while comparing assets.

| Layer | First combination to try | Acceptance check |
| --- | --- | --- |
| Ground and forest | Sample [Poly Haven](https://polyhaven.com/) soil, rock and bark with one consistent family of pine, birch, fern and grass models. Blend leaf litter into the track. | Roots meet the ground, foliage holds up in motion and distant tree changes preserve the skyline. |
| Village | Build simple original modular walls, roofs and openings in Blender. Try [PanelkaPack](https://kureca.itch.io/panelka-pack) surfaces on concrete outbuildings and selected [FPS Buildings](https://github.com/petroulacl/fps-buildings-env-kit) props where they match. | Doors fit the soldier, brick sizes agree across buildings and the village looks lived in without repeated stains. |
| People and equipment | Start with one realistically proportioned soldier, one shared skeleton and a rifle. Test [Mixamo](https://www.mixamo.com/) movement against the rig. Fit first-person hands and third-person poses together. | Boots plant on the slope, hands follow the weapon and crouching changes both silhouette and exposure. |
| Sound | Combine a quiet wind bed, local tree movement, gravel and leaf footsteps, and a distinct indoor room tone. | A teammate can hear the change from track to forest and locate another player by sound. |

These are candidates awaiting in-engine review. For every sample, record source URL, author, license, attribution, modification and redistribution terms before inclusion. Keep restricted originals outside Git. Prefer an original replacement when rights or visual fit are unclear. Normalize models in Blender to metres, align pivots and texture density, and export GLB with consistent roughness and normal maps. Use separate collision shapes. Keep older PSX packs out of the default set.

Capture the same three views after each art pass, at arm’s length, across the track and from the ridge. Compare them side by side and walk the route in motion. Check material consistency, camouflage, shadow transitions and whether a change in foliage detail reveals a hidden player. Get Sjuul’s visual review before extending this set across the map.

## Build sequence

Each row ends in an observable result. Work down the dependency column. Asset sampling can start alongside the network trial. Once the first client runs, the art scene and gameplay can advance independently until phase 4.

### Phase 1 — Pick a playable foundation

The local [Chenzhui template](references/chenzhui-fps-template) at 157e8d1 pins Bevy 0.18.0, Lightyear 0.26.3 and Avian 0.5.0. [Noob Tube](references/noob-tube) at e191d4d declares Bevy 0.19.1 with a Git patch, Lightyear 0.29 and Avian 0.7. Its workspace declares AGPL-3.0-or-later. Keep the dependency sets separate during comparison. The manifests have been inspected. Runtime behavior remains unverified.

| Task | Work and completion evidence | Needs | State |
| --- | --- | --- | --- |
| 1.1 | Check code and asset terms independently. Run each candidate on Linux without a server GPU. Record commands, revisions, blockers and what four clients see when moving together. | — | TODO |
| 1.2 | Repeat with delay and packet loss, a small outdoor scene and one replicated moving NPC. Compare corrections, missing features and adaptation cost. Choose one supported dependency set and document why. If neither fits, start from the smallest working Bevy example. | 1.1 | TODO |
| 1.3 | Bring up our own local client and server using the chosen foundation. From a clean checkout, two clients can join, walk, disconnect and rejoin. Record the launch commands. | 1.2 | TODO |

### Phase 2 — Prove the visual direction

| Task | Work and completion evidence | Needs | State |
| --- | --- | --- | --- |
| 2.1 | Gather a small licensed sample for each layer above. Assemble the track, wall, soldier and building in Blender. Verify scale against a doorway and export the scene. | — | TODO |
| 2.2 | Walk through the scene in Bevy. Capture the three comparison views and a moving pass with sound. Record which assets to keep, replace or adjust after review. | 1.3, 2.1 | TODO |

### Phase 3 — Make one encounter worth replaying

| Task | Work and completion evidence | Needs | State |
| --- | --- | --- | --- |
| 3.1 | Add walking, crouching, aiming, firing and reloading with one weapon. Use server decisions for hits and life state. Two clients agree on cover, ammunition and casualties during a delayed connection. | 1.3 | TODO |
| 3.2 | Give one patrol a route, sight and hearing, a last known position and a return to patrol. Demonstrate an unnoticed approach, a sound investigation and loss of contact behind a wall. | 3.1 | TODO |
| 3.3 | Implement pickup, drop, extraction, defeat and restart. Test simultaneous pickup, carrier disconnect and squad wipe. Four clients agree on a single result and restart with a fresh objective. | 3.2 | TODO |

### Phase 4 — Turn the encounter into a mission

| Task | Work and completion evidence | Needs | State |
| --- | --- | --- | --- |
| 4.1 | Join the ridge, stream and village in a playable terrain blockout. Run four players down each route. Record where they make different decisions and revise any route that offers no useful tradeoff. | 3.3 | TODO |
| 4.2 | Extend the reviewed art set across the terrain. Align cover, navigation, lighting and audio. Walk both paths at standing and crouched height and check that patrols respect the same solid cover as players. | 2.2, 4.1 | TODO |
| 4.3 | Add briefing, objective feedback, spectator view for eliminated players and debrief. A new group can join, finish and restart from the game UI without developer commands. | 4.2 | TODO |

### Phase 5 — Validate a full squad session

| Task | Work and completion evidence | Needs | State |
| --- | --- | --- | --- |
| 5.1 | Play full missions with four and six clients on a headless Linux server, then repeat under measured latency and loss. Save outcomes for victory, defeat, disconnect and restart. Reproduce and fix any state divergence. | 4.3 | TODO |
| 5.2 | Profile the forest, village and longest sightline on agreed hardware. Record frame times, memory, server tick time and network traffic. Tune foliage instancing, LOD and shadows against the same route and visual captures. | 5.1 | TODO |
| 5.3 | Rebuild from clean local Git, follow the recorded setup and run a complete session. Record remaining defects and ask playtesters which route they chose, what gave them away and whether they understood the result. | 5.2 | TODO |

## Engineering decisions and handoff

The server owns AI, hits, mission state and player life. Clients handle input, prediction, rendering, UI and sound. Share movement rules and protocol types. Load objectives, patrols and spawns from RON so mission edits can be tested without recompiling. Keep the server independent of rendering assets.

Use local main with one buildable commit per completed task. Keep the original clones under references/ for comparison. Record the chosen foundation after 1.2, the approved asset combination after 2.2 and target hardware before 5.2. The handoff for each task includes the commit, run command, observed result, known gaps and next task. Keep all work local until Sjuul authorizes publishing.
