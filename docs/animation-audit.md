# Animation audit

Use a fixed-clock offline parade to inspect the exact frame where a hand leaves a grip, a boot starts sliding or a soldier falls. This is diagnostic instrumentation. It never writes poses back into the game.

## Record and inspect

Build and run with `FC_ANIMATION_TRACE=1`. The two opt-ins keep the hot hooks out of a normal release and leave tracing inactive outside a recording. The example uses the shared Mac capture helpers from the character worktree. Run it at the repo root with a fresh output name. The shared recorder replaces its output directory.

```bash
export PATH="$HOME/.rustup/toolchains/1.97.1-aarch64-apple-darwin/bin:$PATH"
FC_ANIMATION_TRACE=1 cargo build --locked --release --bin first-contact
scripts="$HOME/sjuul/fc-characters/tmp/scripts"
grep -Fx 'volume = 0' settings.cfg &&
  GPU_SLOTS=4 FC_ANIMATION_TRACE=1 PX=-0.9 PITCH=-12 \
  "$scripts/gpu-slot.sh" bash "$scripts/record.sh" tmp/drop 0 150 3.2 1 36 \
  FC_PARADE_DEATH=24 FC_PARADE_FALL=chest,0
uv run -q tools/animation-audit/audit.py tmp/drop tmp/drop-review --actor 1
```

Open `tmp/drop-review/index.html` locally. Pick an actor, jump to an event or peak, and click a joint to plot it. The arrow keys step individual images. Space plays at the selected speed. Each frame has its own compressed image in the HTML, so a seek cannot land on a neighbouring video keyframe. The separate `actor-<id>.jsonl` files include the computed metrics and lid measurements. Once the review is verified the original PNGs can be discarded.

Use `--shot N` to select a camera, `--width 2560` for full-width frames and `--torso PATH` for the **captured build's** torso.glb. A different mesh invalidates lid measurements even when its morph count agrees. For a walking start use the same commands with the recording arguments below.

```bash
tmp/walk 0 270 3.5 1 48 'FC_PARADE_PLAN=0.4:0:0;0.7:1.4:0;0.5:0:0'
```

## JSON Lines v1

The game writes `FC_SHOT_DIR/trace.jsonl`, one object per paraded remote and captured frame. Requires `FC_SHOT`, `FC_SHOT_GAIT` and positive `FC_SHOT_FRAMES`. Allow a warm-up for spawning and streaming. Timing-only mode is excluded. Rows are keyed by (shot, actor, index), never by GPU readback order. The reader rejects other versions, partial sequences, duplicate frames and missing images.

| Field | Meaning |
|---|---|
| version, actor, shot | 1, numeric remote ID (starts at 1 + FC_PARADE_FIRST), zero-based camera |
| index, frames, fps | Zero-based sample, count, 30 Hz. Time in seconds is index / fps |
| frame, image | Screenshot request counter and literal filename. The last sample is shot-N.png. With the shared helper the first counter is 151 |
| pose_frame, tick | Counter read by kit when creating the pose, and cumulative completed Bevy fixed steps. A pose may read the clock before the capture system increments it |
| intent, input, ads | Script parameters, actual parade input (world feet and speed, height, yaw, pitch, stride, aim, binoculars, reload) and eased raise fraction |
| root, camera | Drawn root and camera pose, perspective field of view in radians |
| pre, post, solved | Inputs to the final skin solve after kit posing, resulting joint transforms and whether the skin updated this frame. A skipped LOD solve carries the last local pose with the current root |
| rewind | Live pose reconstructed using the server rewind figure, before cosmetic adjustments. No network history or capsule intersection is sampled |
| agreement | With `FC_TRACE_AGREEMENT=1`, live world capsules as [region, right, start, end, radius], three staged poses, respiratory wave and effort, and local final bones, head and root scale |
| physics | Null while alive. Otherwise solver elapsed seconds and world pose including the free rifle. On takeover, handoff holds two more poses in order, just after joint fitting and after overlap projection, before timed physics |
| contacts | Feet ordered left, right, each heel, ball, flexed toe in world space. Boot transforms in actor space with morph weights. Prop transform and hand centres in prop space, grip or barrel distances and stock and cheek aim residuals |
| eyes, weights, veteran | Per-eye origin, target and actual unit directions in head space, applied face morph vector and mesh selector. Missing observations are null |

Transforms use `[position, rotation]` with XYZ metres, Y up, and XYZW quaternions. Pre-solve position targets have null rotation. Joint centres are in world space. Rigid links and skin bones have different rest axes. Compare positions across layers and angular changes within a layer. L/R follows the driver convention (negative / positive local X). The drawn and rewind neck positions use the chest-side NECK01 origin. Older traces used the head frame for the driver and rewind neck positions. Simulation origin motion is already applied.

## Interpreting a spike

- **Step** is the actual post-IK distance from the preceding sample. **Spike** is the distance to the midpoint of the two neighbours. It highlights a single-frame excursion but also responds to acceleration. The rotation plot uses the shorter quaternion arc. Angular speeds include parent motion.
- **Flexion** for a selected knee or elbow uses three post-IK joint centres. A straight limb reads 0°. The unsigned angle and its absolute change per second exclude rigid turns. They do not distinguish hyperextension or measure twist. Use the images alongside these values.
- On the first dead frame, **fit** measures previous drawn pose to initial rigid pose and **project** measures overlap removal. **Net** is the direct distance from the last drawn pose to the projected pose before timed simulation. **Impact** measures the subsequent simulation step and **skin** measures the distance from that result to the drawn pose. These lengths can point in different directions. Their sum need not equal the visible step.
- Contact is a geometric estimate on the flat parade plane. A sole probe is down within 5 mm of the input foot plane or below. Grip uses a 10 mm palm socket tolerance. Binoculars use a 21 mm barrel clearance threshold. Slip measures horizontal travel for each continuously grounded probe and prop-local travel for a continuously held hand. Airborne and released samples are omitted.
- Stock measures the rifle origin's offset from its nominal raised position in the chest frame. Cheek measures the aiming eye's offset from the sight line at the intended 78–98 mm relief. Both are aim alignment proxies. Expect large distances when lowered or released. Neither measures mesh penetration.
- Lid gap tracks signed vertical separation of two rest-margin vertices near each iris centre, deformed by every final morph weight. It samples a single column and cannot measure visible area. Gaze error compares the actual target direction before smoothing with the drawn eyeball direction. The trace preserves the node direction, any extra child rotation, and the composed direction used by the inspector.
- The plots are review aids. Check adjacent pictures for anatomical plausibility before drawing conclusions. A gap between 30 Hz samples remains unobserved.

## Focused checks

```bash
mkdir -p tmp
FC_ANIMATION_TRACE=1 cargo test -q --locked --release -p fc-client --lib -- client::trace::tests
uv run -q --no-project python -B tools/animation-audit/test_audit.py
```

## Whole-build A/B (8.12)

On the capture Mac, set `volume = 0` in settings.cfg. Give two trusted local
Git revisions in baseline, candidate order and a fresh output directory.
Use the same command for lane merges and judge rounds.

```bash
uv run -q scripts/animation-audit/compare.py BASE_SHA integrate/r23 tmp/ab
```

Open `tmp/ab/index.html` locally. The baseline is left in films and above in
sheets. The outline marks only the rows where the trace detected that transition. The clock labels show
seconds from the start of the source take and the original frame counter.
Open a speed to loop the silent side-by-side film and view its sheet.
The inspector links jump to the same counter on each build.

| Review | Film | Sheet |
|---|---|---|
| Real time | 30 fps, up to 1.2 s each side | Every 12th frame |
| Quarter speed | Same frames at 7.5 fps | Every third frame |
| Consecutive | One frame per second | Every frame from −3 to +3 |

The first two sheets sample every 0.4 s of playback. Take boundaries shorten
the windows. Each sheet uses a single crop around both skeletons. If a
release moves, both original event times get reviews. The tool never slides
the takes to align the poses.

### Choosing takes

By default the command uses the candidate's sequence definitions for both
games. Repeat `--case` to select individual takes. The sequence cases accept
`--actor rifleman|veteran|ghillie` and `--view side|gameplay|close`. Rifleman
and side are the defaults. Side uses the low difficult angle for the
adversarial takes. Stairs always uses the Waldau side camera.

| Case | Recorded transition |
|---|---|
| sequence | Unbroken judge take including stop, turn, voluntary aim raise, interrupted reload and death |
| movement | Start, cancel, restart, curve and actual horizontal velocity reversal |
| stairs | Each upward step of at least 0.1 m under the actor |
| crawl | First observed flinch on the wounded crawl |
| throw | Charged throw, centred on the transition from holding the grenade to releasing it |
| start-turn-stop, death-front, death-back, death-side | The judge set's motion sheets, in their original rifleman views |

`--judge-set` selects the judge set's A/B: those four sheets, the aim raise
and the faces. `--candidate-maps` renders the baseline on the candidate's map
data when the two differ, and records the baseline's map digest.

A throw requires row 4.4 on both builds. A default run lists an unsupported
throw as unavailable. An explicit `--case throw` requires it. A baseline
predating traces needs `--judge-set` or explicit sheet cases, because scripted
controls alone drive those takes. With only one trace the tool can
check the scripted requests and image counters, and uses the traced side's
events. The manifest reports **zero runtime-matched frames** in this case.
The historical poses and actual camera cannot be verified from that trace.

The shorter `--case walk`, `death`, `turn` (start-turn-stop), `raise`
(held-aim respawn) and `faces` (twelve veteran views) remain available.
The face sheet works without either trace.

### What matches

Each source tree comes from its own git archive. Traced release builds use
separate `target/animation-audit/{baseline,candidate}` directories. Reuse
requires both the full commit and the executable SHA-256 to match the
record from a successful build. Delete the relevant directory to force a
clean build after a toolchain change. Only game processes hold a shared GPU
slot. The command discards raw PNGs after each take and removes the archived
trees on exit.

The manifest records both builds, muted settings, the common weather and
controls, map name and map file hash. Motion takes reject differing map files.
For the five sequence cases both traces are required. The exporter checks
the recording length, 30 Hz pose clock, simulation tick progression, requested
intent and required transitions on each side. It compares every image key,
frame, pose frame, actor, tick, rate, camera pose and field of view, intent
and full simulation input including speed. The two
`CASE/{baseline,candidate}/actor-ID.jsonl` files retain the samples.
Weather is a common launch setting. The trace does not measure rendered light.
A comparison can disagree visually even when all inputs match.

For two already recorded 1440p parades, keep their raw directories until the following export finishes. Supply each build's torso with `--torsos BASE_GLB CANDIDATE_GLB` if they differ. Use `--actor` and `--shot` to choose a track. The export writes an inspector for each side, paired strips and clips, and `events.json`.

```bash
uv run -q tools/animation-audit/review.py tmp/before tmp/after tmp/events --actor 1 --shot 0
uv run -q --no-project --with pillow python -B tools/animation-audit/test_review.py
```

## Unbroken judge take (0.9)

Run from the evidence worktree on the capture Mac. Keep `volume = 0` in
settings.cfg. Give each run a fresh directory under tmp. The wrapper builds
with tracing enabled and uses the shared four-slot helper for game runs only.

```bash
scripts/animation-audit/sequence.sh tmp/seq
scripts/animation-audit/sequence.sh tmp/close-check --actor veteran --view close
```

The default records rifleman, veteran and ghillie, each at gameplay distance,
in profile and from a close three-quarter angle. The gameplay observer stands
still. The other cameras track the advance along the range bank. Each folder
has one continuous silent 2560×1440 30 fps take.mp4, an events.jpg with seven
adjacent frames per event (clipped at the ends), an enriched v1 trace.jsonl,
measurements.json and game.log. The run manifest records inputs and the binary
hash. worst.json links per-step maxima across views to their take, zero-based
video index and game frame number. Decode time is index / 30 seconds.

### Remote weapon actions (4.4)

```bash
scripts/animation-audit/sequence.sh tmp/actions --actions --actor rifleman
scripts/animation-audit/sequence.sh tmp/bolt --action bolt --view side --actor veteran
scripts/animation-audit/judge-set.sh tmp/row44 --actions-only
```

Choose one or more `--action` values (`reload`, `magazine`, `bolt`, `throw`) or
`--actions` for all four. The judge set includes the rifleman from the close
(1.8 m), side (3.2 m) and gameplay (11 m) cameras under `actions/`. These are
forward distances. Each camera is offset to keep the observer's weapon clear.
The first two takes fire one round from a full and a last-round magazine,
respectively. The third fires an M24. The fourth selects the last frag, holds
the trigger and releases it. The offline parade serializes and decodes each
simulated pose before feeding the normal remote renderer. No projectile
flight or network delay is staged. The `handling` trace records the drawn
reload, bolt, charge and follow-through phases and whether a grenade is held.
For throws, `trigger` marks the input edge. The drawn `release` must coincide
with `reach` at phase 0.34. Watch the fingers open and stay open until the
arm starts to recover.

### Continuous take controls

The motion plan uses the existing parade movement legs, ground ray, ADS easing,
fatal hit and ragdoll. The extra `FC_PARADE_SEQUENCE` JSON is for one traced
soldier. Intervals are zero-based, end exclusive. Head and eye keyframes are
degree offsets toward the soldier's left. The eye driver still smooths the
target. Outside each track the game supplies the idle motion. These are staged
attention inputs. The pause after lowering shows the normal breathing loop.
The service rifle fires through Player::tick with the remote muzzle flash and
normal aim climb. Recoil in the trace is the simulation magnitude, in radians,
not a measurement of visible barrel rotation. A reload interrupted by the fatal
hit hands the last drawn pose to physics.

Ground-aware samples include contacts.ground in the same order as the sole
probes. Each height comes from a vertical map ray. A missing hit is excluded.
A probe below the terrain also counts as down, so inspect slip alongside sink.
Skate reports the largest horizontal step among heel, ball and toe per side
when both samples have a lowest gap below 40 mm and a gap spread below
15 mm, and that minimum rises less than 2 mm. This catches hovering slides
missed by slip. Missing probes exclude the side. Both take and window peaks
include the side and frame when eligible.
Step, spike, slip, skate, sink, stock, cheek and handoff are millimetres. Handoff
compares the final live pose with the projected pose before timed simulation.
Bend and gaze error are degrees, bend_rate is degrees per second, and the
summary converts recoil to degrees. A large step during a fall includes world
travel. A peak identifies a frame to inspect, not a quality score.

For round 24, score the unbroken action separately. Compare the braking plant,
weight transfer and turn with the local GASP pivot reference. Judge military
posture and intent separately from smoothness. Watch for an upright chest,
deliberate low-ready footfalls, a decisive brake and turn, then a loss of
support on impact. Record obscured details as unseen and keep the weakest
view in the review.

## Adversarial review (8.13)

```bash
scripts/animation-audit/sequence.sh tmp/adversarial --adversarial
scripts/animation-audit/sequence.sh tmp/burst --adversarial --group weapon --view difficult
uv run -q --no-project --with pillow python -B scripts/animation-audit/test_sequence.py
```

Open index.html in either set. Each full trio gets a silent side-by-side
stream, ordered rifleman, veteran, ghillie. The exporter checks the frame,
simulation tick, camera and inputs before stacking. Use the individual takes
for full resolution. A subset still gets links to its evidence.

The adversarial command records 27 takes. Nine cases share three timelines
at gameplay distance, close up and from low behind the soldier. The first
two cameras see the approach and the third challenges limb occlusion.
Case windows in measurements.json include the lead-in. Event sheets centre
on the input changes and observed transitions.

| Group | Cases and controls |
|---|---|
| movement | Cancel a start after four simulation ticks, brake to rest and restart, run an 85° curve at 3.23 m/s, reverse from forward to backward without waiting for a stop |
| weapon | Aim up 58° and down 50°, fire a burst, interrupt a reload by switching to binoculars, return to rifle, take a fatal hit |
| crawl | Move prone at 0.55 m/s with left-leg limp set, take one leg hit and continue through recovery |

Pitch keys use the same frame and degree convention as head keys. The
binocular interval invokes Player::switch_weapon, which cancels reload.
The optional flinch index triggers the existing parade wound once. The
trace reports the limp bits and elapsed wound time at the end of the frame.
The prone gait does not use the standing limp offsets. The timed leg hit
makes the reaction observable independently of the limp flag. The cases
exercise the rendered response to scripted inputs. They do not model an
opponent, test bullet damage or certify prop collisions.

## Drawn pose and rewind (2.12)

Use a fresh destination in the muted checkout. The first command includes
all 27 adversarial takes. The second runs diagonal traversals of the range
bank and the Waldau stone stairs, then brakes and pivots. The third includes
the held rest, single shot and fatal interruption. Use the same GLBs for the
offline pass, or give it the capture build's `--kit PATH/TO/assets/kit`.

```bash
scripts/animation-audit/sequence.sh tmp/adv --agreement --adversarial
scripts/animation-audit/sequence.sh tmp/grade --agreement --terrain --actor rifleman
scripts/animation-audit/sequence.sh tmp/rest --agreement --actor rifleman
for set in tmp/adv tmp/grade tmp/rest; do
  uv run -q tools/animation-audit/agreement.py "$set"
done
uv run -q --no-project --with numpy --with opencv-python-headless --with pillow python -B tools/animation-audit/test_agreement.py
```

Open `<window>-agreement.jpg` for the worst leg, arm and two silhouette
frames. The outlined picture shows the measured sample. Dots use the
recorded perspective camera. Orange is rewind, turquoise is drawn. The
right panel uses the same camera axes with orthographic projection and
marks shared area in grey. `agreement.json` counts passes over live samples
including repeat views. Each take's `agreement.jsonl` follows the complete
video clock. A dead actor has a null residual because server rewind excludes
the dead. Use the handoff measurements for the first dead frame.

- **Joints.** World distance in mm from the damage figure to the final bone
  after grip IK and sleeve shaping. The 3.4 test
  `the_skinned_skeleton_matches_the_damage_volumes_in_every_stance` requires
  both hips, knees, ankles, shoulders, elbows and wrists strictly under 10 mm.
  Use the wrist pivot derived from hand position and rotation. Anatomical
  anchors differ from intentionally fitted capsule tips. The extra chest,
  pelvis and neck measurements are diagnostic. The static test uses
  `skeleton::solve` before the client's sleeve correction.
- **Stages.** `aim` compares the server aim flag to an otherwise equivalent
  eased-sights reconstruction. `presentation` measures from there to the actual
  pre-wound figure, including action blends, planted feet, idle and respiration.
  `kit` includes wound response and driver fitting. `solve` measures the
  final grip solve and `sleeve` the last change to the skin. These are
  unsigned distances. Inspect the vectors before assigning a cause.
  A held skin sample may also include motion since the last update.
- **Silhouette.** On a 2 mm grid compare the union of 18 projected damage
  capsules with the projected body. `outside` is the maximum distance from a
  body pixel to the nearest hit pixel. `excess` is the reverse, including
  gaps between limbs. `iou` is intersection over union. The part names label
  a surface covering each peak. Raster rounding can move boundaries by a few
  mm. The static test defines no silhouette tolerance.
- **Scope.** The offline reconstruction skins the jacket, trousers, gloves and
  neck from `soldier.glb`, including fold and shoulder corrections. It adds
  the two flexed boot shells and the rigid head scan's convex outline. It
  excludes expression, weapons, gear, hair, foliage, ground occlusion and
  shadows. The fixed-clock parade samples terrain under an open-ground walk
  path. It does not test stair collision, network timing or bullet flight.
  The comparison calls the server pose constructor on the shown input and
  uses the terrain-aware `Body::on` on builds that apply it to shots.

## Judge set and blind review (0.6, 0.7, 0.9 and 8.14)

Run in a clean checkout of the commit to review, on the capture Mac. Keep
`volume = 0` in settings.cfg. Supply a fresh local folder under ignored
scratch. Each game runs under the GPU slot helper in `FC_GPU_SLOT`, or
`tmp/scripts/gpu-slot.sh` in the checkout. The reference directory,
`tmp/gasp-ref/` unless `--refs` says otherwise, must contain gasp.mp4 and
pivot.png, coat.png and traverse.png. Keep all reference media and derived
packets out of Git and releases. The capture never launches a judge.

```bash
scripts/animation-audit/judge-set.sh tmp/judgeNN --baseline BASE_SHA \
  --previous tmp/judgeMM/out.json --changes tmp/judgeNN-changes.md
uv run -q scripts/animation-audit/judge.py tmp/judgeNN
uv run -q --no-project --with pillow python -B -m unittest discover -s scripts/animation-audit -p 'test_*.py'
```

The capture builds the current checkout once with trace support and runs
the normal background client on the offline range. The A/B, sequence,
action, sheet and supplementary groups run at the same time, each game in
one of the shared slots. The 30 Hz manual clock applies even to stills. The
root manifest records the commit, executable digest, evidence groups,
timings including slot waits, crops, sampling strides and inputs. Treat a
set as incomplete until the command succeeds and writes prompt.md. It
rejects existing destinations and uncommitted changes, checks that every
image is present, non-blank and in the prompt's inventory, and cleans
temporary frames. `--only GROUP` captures part of a set for a check; a
partial set is marked so and the runner refuses it.

The supplementary takes in supplement/ use the normal parade inputs. The
prone return uses `FC_PARADE_STANCE`, a `seconds:stance` list
(`stand`, `kneel` or `prone`) run at game speed, with the last stance held.
The GASP side-by-sides pair these takes with the reference footage.

The named prompt is judge.md filled in by the tool: the commit, the previous
overall score and defects (`--previous`, copied to previous-out.json), the
changes to verify (`--changes`), the accepted limits
(scripts/animation-audit/accepted-limits.txt, or `--limits` and `--limit`),
groups to score as separate rows (`--new-evidence`), the A/B against
`--baseline`, the rubric and the image inventory. `--prompt-only` rewrites
the prompt of a finished set.

1. The blind packet is blind/ with blind/prompt.md. Its key is beside the
   set, in `tmp/judgeNN-blind-key.json`, never inside it. The named packet
   check fails if a key or a blind answer is inside the set. The packet
   hides labels, audio, metadata and source captions. Characters, props,
   debug trails and scenery can remain recognizable.
2. judge.py runs the blind pass in blind/ and the named pass in the set at
   the same time, read-only and without web search, always with
   `-c model_reasoning_effort=high`. It writes the logs and last messages
   beside the set for the blind pass and inside it for the named pass, and
   records the model, effort, commit and prompt digest in judge.json.
3. results.py (run by judge.py, or alone) takes the last JSON object of
   each answer. It writes out.json and `tmp/judgeNN-blind.json`, which maps
   the blind pairs to FC and GASP with the key. It prints the score table
   row and the mean and minimum for each blind dimension. To place a blind
   violation in its source, add the key's start time to the local
   timestamp. A failed gate takes precedence over scores. Missing evidence
   stays unresolved. The blind scores are never revised.

The pivot and start/stop pairs use portions of the same running reversal.
A braking plant and reacceleration can be compared even where a complete
rest interval is absent. The coat pair compares follow-through through a
turn. The traverse pair compares approach and terrain contact. Only the
reference tackles the box. Never credit an unseen vault. The clips share
duration, speed of playback and output format. They differ in route, load,
camera and action. For synchronized build comparisons use the existing
two-revision workflow instead.

To randomize another packet without recapturing, use a fresh name. The
matching key is written beside the set, as `tmp/judgeNN-second-key.json`.

```bash
uv run -q scripts/animation-audit/blind.py tmp/judgeNN --name second
```

