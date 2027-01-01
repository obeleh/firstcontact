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
| physics | Null while alive. Otherwise solver elapsed seconds and world pose including the free rifle. On takeover, handoff holds two more poses in order, just after joint fitting and after overlap projection, before timed physics |
| contacts | Feet ordered left, right, each heel, ball, flexed toe in world space. Prop transform and hand centres in prop space, grip or barrel distances and stock and cheek aim residuals |
| eyes, weights, veteran | Per-eye origin, target and actual unit directions in head space, applied face morph vector and mesh selector. Missing observations are null |

Transforms use `[position, rotation]` with XYZ metres, Y up, and XYZW quaternions. Pre-solve position targets have null rotation. Joint centres are in world space. Rigid links and skin bones have different rest axes. Compare positions across layers and angular changes within a layer. L/R follows the driver convention (negative / positive local X). The neck is the skull link pivot. Simulation origin motion is already applied.

## Interpreting a spike

- **Step** is the actual post-IK distance from the preceding sample. **Spike** is the distance to the midpoint of the two neighbours. It highlights a single-frame excursion but also responds to acceleration. The rotation plot uses the shorter quaternion arc. Angular speeds include parent motion.
- On the first dead frame, **fit** measures previous drawn pose to initial rigid pose, **project** measures overlap removal, and **impact** measures the subsequent simulation step. These lengths can point in different directions. Their sum need not equal the visible step.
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
