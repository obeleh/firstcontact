# Measuring frame stalls

Set `FC_FRAME_LOG` to a file path to time frames (#157):

```sh
FC_FRAME_LOG=frames.txt ./first-contact
```

The game skips the first 180 frames while assets load, then records 720 frames and writes the report. `FC_FRAME_WARMUP` and `FC_FRAME_COUNT` change these numbers. The summary is printed as well:

- frame time p50 / p95 / p99 / max, and the sample count;
- the 1% low, the mean of the slowest 1% of frames, as FPS against the 80 FPS target, and the median FPS against 120;
- the number of frames and longest consecutive run below 150, 120, 110 and 100 FPS (using the full 1,000 / FPS budget in milliseconds), plus the 14–29 FPS band from the original report;
- the fixed simulation time per frame, which covers every fixed step in that frame.

Add `FC_FRAME_PASSES=1` for Bevy's render diagnostics per pass below the summary: `elapsed_cpu` always, and `elapsed_gpu` where the graphics backend supports timestamp queries. Without GPU timestamps, the report says so. They are off by default because the timestamp queries and their read-back add work to every frame. The raw frame times come last, so two runs can be compared afterwards.

To compare conditions, play the same route each time, for example with and without a background build, or Embassy at 2560×1410 on High. Use a release build, because debug builds are several times slower. Leave `FC_FRAME_LOG` unset when you are not measuring.

The combat section gives the state at sample zero and whenever it changes. The sample number is the zero-based index into the raw frame times. Each row gives local HP, killcam playback (0 or 1), local muzzle light (0 or 1), the number of active remote muzzle lights and the number of fog volumes. Each interval uses the state at the end of the preceding update, including the last warm-up frame. Rendering can run several frames behind, so use these markers to locate a stall and run a matched comparison to test its cause. Use `FC_SHOT_FIXED_VIEW=0` to include killcam playback.

For scripted offline or local practice runs set `FC_SHOT_1440P=1` and
`FC_FRAME_QUEUE=3` on **both** builds. With
`FC_FRAME_LOG`, `FC_SHOT_TIMING_ONLY` and `FC_SHOT_OFFSCREEN=1`, this limits
outstanding GPU frames to three. Image targets can queue over 100 frames
on Metal, enough to charge slow frames to the next view or test block.
The limit uses an extra empty submission per frame and waits only for the
oldest marker. Leave it unset or zero for historical uncapped runs. Compare
only runs using the same queue policy and allow several frames after a cut.

## Find the work behind a slow frame

For an FPS investigation, build a separate profiler binary. The normal client and headless server omit the deep recorder. Even the profiling binary needs both `FC_FRAME_PROFILE=1` and a nonempty `FC_FRAME_LOG` path to start recording. Its Bevy tracing hooks can affect frame times even when idle. Use the ordinary release build to verify an FPS gain.

```sh
cargo build --locked --release --bin first-contact --features fps-profile \
    --target-dir target/fps-profile
game="$PWD/target/fps-profile/release/first-contact"
# For a hidden test on macOS, wrap this binary before launching it.
if [ "$(uname)" = Darwin ]; then game="$(sh scripts/background-app.sh "$game")"; fi
FC_FRAME_PROFILE=1 FC_FRAME_LOG=street.txt RUST_LOG=info \
    FC_FRAME_WARMUP=180 FC_FRAME_COUNT=360 FC_FRAME_QUEUE=3 \
    FC_SHOT_1440P=1 FC_SHOT_OFFSCREEN=1 FC_SHOT_FIXED_VIEW=1 \
    FC_SHOT_TIMING_ONLY=1 FC_SHOT_SETTLE=540 FC_SHOT='-26,0,6.8,-61.9,-8' \
    "$game" --map embassy --bots 3,3,3,3,3,3

python3 scripts/profile-frames.py street.txt.profile.json --fps 150
python3 scripts/profile-frames.py street.txt.profile.json --fps 120 --sort p99 \
    --trace street-trace.json
```

Choose High and the same lighting, dynamic resolution and AA settings as the comparison run. For The Country, use `--map the-country` with the same map revision and a pose from the table below. To record normal play, omit the shot and queue variables. Wait for both files before closing the client. A scripted run should allow a few frames after the capture for reporting.

Read the tables in this order.

1. Check the sample count, p99, longest streak and total milliseconds over budget. The deep report measures time between render completions on the CPU. The original text log uses Bevy's main-world clock. Pipelining can shift those intervals. Match GPU samples by their source frame in the JSON file.
2. Look at CPU stages and waits. The renderer handoff, queue submission, presentation and optional offscreen queue wait can all take time. An offscreen queue wait names the actual earlier submission and reports its GPU timings separately when available. That submission may precede the capture window. The CPU systems table clips named system spans to the time window across all worker threads, which may include the following main update.
3. Inspect the GPU pass labels and coverage. Repeated passes are grouped by label per source frame. Missing readbacks, skipped queries and invalid timestamps are reported separately. An incomplete group is excluded for that frame. Other valid groups still count. On devices without timestamp queries, use the CPU report.
4. Sort by `extra` (default) to see which work grows most on frames below the selected FPS. This is the difference in mean milliseconds between missed and met frames. Use `--sort mean` for sustained costs or `--sort p99` for spikes. Passes that did not run contribute zero on measured frames. A missing measurement never counts as zero.
5. For a timeline, open the optional trace file in Perfetto. Each render interval carries its frame number, combat state, visible mesh count and GPU timings. GPU offsets in the raw JSON use the first valid GPU timestamp in that frame. The GPU and CPU clocks have separate origins.

CPU scopes nest and worker threads run in parallel. On Metal, one pass can begin vertex processing while another is still shading fragments. Adding durations overstates total cost. Treat the rankings as hypotheses. Test one change at a time on the same route with the ordinary binary, compare the slow intervals and check matched screenshots before keeping it.

## Compare direct output on Embassy

The client opts its two dedicated cameras into the pinned [Bevy fork](https://github.com/obeleh/bevy/tree/first-contact-0.20).
On compatible views, opaque geometry, the sky and transparent objects share
one render pass. It resolves four samples directly into the world image.
The HUD can also draw straight to a compatible output. The stock path still
handles incompatible formats and views that need their intermediate buffers,
including TAA, depth prepasses, transmission and volumetric fog. When adding
a post-process or a camera that shares a target, remove the direct output
marker from the affected camera until the new pass is supported.

Build with `cargo build --locked --release --bin first-contact`. Select High,
MSAA, unlimited FPS and dynamic resolution off. Run both paths from the
same binary. This measures rendering independently of display pacing. It
still runs the local server, six bots, player simulation and HUD. The bots
can take different routes between runs.

```sh
game=target/release/first-contact
if [ "$(uname -s)" = Darwin ]; then game="$(scripts/background-app.sh "$game")"; fi
lap='-27,0,-13,36,-11;6,0,7,0,-12;-25,0,-63.3,64,-6'
for run in stock1 direct1 direct2 stock2; do
    case "$run" in stock*) stock=1 ;; *) stock=0 ;; esac
    FC_STOCK_RENDERER="$stock" FC_FRAME_LOG="$run.txt" \
    FC_SHOT_1440P=1 FC_SHOT_OFFSCREEN=1 FC_SHOT_FIXED_VIEW=1 \
    FC_SHOT_TIMING_ONLY=1 FC_FRAME_QUEUE=3 FC_SHOT_SETTLE=672 FC_SHOT="$lap;$lap" \
    FC_FRAME_WARMUP=2016 FC_FRAME_COUNT=2016 \
    "$game" --map embassy --bots 3,3,3,3,3,3
done
```

Discard the first lap as warm-up. Check that the log reports 2,016 measured
frames at 2560×1440 for both the window and world. Pool the raw intervals
by path and compare median FPS, p99 and max. The fork cleared the original
10% adoption threshold. Look for individual gains over 1%. Compare how
often frames exceed the 120 FPS budget (8.33 ms) and the longest streak
in each run.
Use the 110 and 100 FPS counts to distinguish narrow misses from deeper
drops. Steady 200 FPS requires a 5 ms frame budget.

Omit `FC_SHOT_TIMING_ONLY` and set `FC_SHOT_DIR` to capture a separate
visual pass. Omit `FC_SHOT_OFFSCREEN` to check window presentation.
Offscreen capture requires scripted 1440p offline or practice mode.
The fixed standing viewpoint applies only to local bot practice.

Set `FC_HEARTBEAT` to a file path for unattended runs. The client writes its
frame number there about twice a second. A watchdog can kill the process when
the number stops changing, before a GPU hang locks up the machine.

## Check High frame times on Embassy and The Country

For a comparison across revisions, run each release binary twice in
baseline, candidate, candidate, baseline order. Leave `FC_STOCK_RENDERER`
unset in both. On Apple silicon that switch also changes the draw path.
Use Classic lighting, Auto ambient occlusion and Auto light shafts. With
the MSAA setting, Auto ambient occlusion uses SMAA on High. To measure
actual 4× MSAA, repeat both builds with ambient occlusion Off.

Use the command above with the matching `--map` and `lap` for each row.
The first Embassy view is the room reported in #969. Run The Country
with the same layout and scene in both builds. Confirm the local server
logs a join and the same map revision. A disconnected camera run has a
different workload.

| Map | Views | `lap` |
|---|---|---|
| `embassy` | Room, doorway, window | `-35.55,0.02,-37.57,1.5,3.7;-35.55,0.02,-37.57,175,3.7;-35.55,0.02,-37.57,90,25` |
| `embassy` | Main street, gate, taxi | `-26,0,6.8,-61.9,-8;-16,0,-10,8,2;6,0,7,0,-12` |
| `the-country` | Valley, creek, cabin | `-50,10.53,0,-90,-7;0,0.04,32,1,-1;30,4.42,20,78,-2` |
| `the-country` | West spawn, east spawn, shed | `-82,10.36,-32,-132,-6;82,10.39,32,49,-6;-25,3.64,-32,-57,-3` |

Keep camera cuts in the route totals and report the worst view separately.
Calculate streaks within each run. For a smoke comparison, use the valley
pose for all three views with `FC_SHOT_SMOKE=-41,9.52,0`. Confirm the
combat log shows one cloud. Inspect the cloud against the same background
in both builds, including its center and edges.

## Map texture budget

The client targets 96 MiB of RGBA8 colour mip data for large square power-of-two
map palette textures. Set `FC_TEXTURE_MIB=0` for the synchronous full-resolution
control. Every managed image gets a 128 px startup preview, then at least a
filtered 512 px chain even if the configured budget is smaller. Visible mesh
bounds closest to the camera get priority for full detail. The client reassesses
visibility every four frames and changes at most one prepared texture per frame.
It keeps both chains in CPU memory to avoid decoding on camera turns.

Use `FC_TEXTURE_LOG=1` to see the full and selected payload bytes on each change.
These measure image data submitted to the renderer, excluding temporary upload
copies, driver allocations, normals, roughness, embedded GLB art and other textures.
They do not measure total GPU or process memory.

Parallax depth maps sit outside this budget. On High and Native each relief
texture on the map adds one 1024 px single-channel chain, 1.33 MiB; a map
with every one of the 13 depth maps would hold about 17 MiB. `FC_TEXTURE_LOG=1` logs each one as it is prepared.
Set `FC_PARALLAX=0` to turn parallax mapping off on every preset for a
matched comparison.

Replay the same route with each budget in a fresh process. The first 40 frames
include startup. The final two poses repeat the close wall and oblique views
after a rapid reversal. Omit FC_SHOT_TIMING_ONLY for a separate visual pass
because saving PNGs distorts frame times.

```sh
FC_TEXTURE_MIB=96 FC_TEXTURE_LOG=1 FC_FRAME_LOG=embassy.txt \
FC_FRAME_WARMUP=1 FC_FRAME_COUNT=232 FC_SHOT_SETTLE=40 FC_SHOT_TIMING_ONLY=1 \
FC_SHOT='-26,0,6.8,-62,-6;-25,0,-63.3,0,-4;-25,0,-63.3,64,-6;-25,0,-63.3,-116,-6;-25,0,-63.3,0,-4;-25,0,-63.3,64,-6' \
./first-contact --map embassy
```

## GPU occlusion on Apple silicon (#169)

Keep occlusion culling opt-in. The depth test saves geometry on the software
renderer, but the additional passes cost more than they saved on this Mac.
Retest after changes to the prepass, batching or scene density.

Measured on an Apple M5 Pro, Metal, debug client at 2f1c4ed. Each row uses
the same FC_SHOT pose twice, with occlusion_culling in settings.cfg set to
false and true. Each cell gives median / maximum GPU milliseconds.

| Scene | Pose | Off | On |
| --- | --- | --- | --- |
| Embassy alley | -27,0,-13,36,-11 | 14.11 / 15.85 | 22.56 / 23.28 |
| Embassy courtyard | 6,0,7,0,-12 | 8.62 / 16.54 | 15.18 / 19.08 |
| Range wooded slope | -8,0,-14,40,4 | 53.36 / 54.71 | 65.20 / 76.58 |

Bevy reported no GPU pass timestamps here. Use the [Metal performance HUD](https://developer.apple.com/documentation/xcode/monitoring-your-metal-apps-graphics-performance/)
with MTL_HUD_ENABLED=1, MTL_HUD_LOG_ENABLED=1 and FC_SHOT_SETTLE=200.
Read the second value of each interval/GPU pair, starting at each log
record's first frame index. Use the first report per index for frames
90–179 (90 samples per cell). These are whole-frame GPU estimates from
one run per setting. They do not predict release FPS on other machines.

For the doorway check alternate the Embassy camera between
-28,0,-23,86,-4 and -28,0,-25,86,-4. After 25 warm-up frames, the
six consecutive captured frames (FC_SHOT_SETTLE=1) showed the expected
alternating wall edge and passage without missing surfaces. Capture
readback stalls mean this checks frame order, not real-time pacing.

## Embassy frame stalls on Apple silicon (#157)

The optimized client at 2692b9d did not reproduce the 14–29 FPS dips on
an M5 Pro with Metal. Both runs missed the proposed 120 FPS median and
80 FPS 1% low. The background build increased simulation and extraction
time slightly, but the frame intervals stayed near 16.7 ms.

Each row covers one launch of the background-only app, High, 2560×1410
physical pixels in a borderless window, 180 warmup frames and 720 samples.
The build was a cold eight-job headless release build with a separate
target directory, active throughout sampling. No launches failed.

| Condition | Frame ms p50 / p95 / p99 / max | 1% low FPS | Frames at 14–29 FPS | Wait + extraction ms p99 / max | Fixed simulation ms p99 / max |
|---|---|---:|---:|---|---|
| Idle | 16.65 / 18.64 / 20.23 / 27.89 | 46.02 | 0 | 0.38 / 0.61 | 0.05 / 0.07 |
| Build | 16.62 / 18.95 / 20.50 / 25.83 | 45.83 | 0 | 0.55 / 1.01 | 0.09 / 0.26 |
| Idle without pass diagnostics | 16.69 / 19.17 / 20.07 / 22.33 | 48.08 | 0 | 0.43 / 0.76 | 0.05 / 0.06 |

The temporary camera probe replayed the earlier debug route. For sample
i from 0 to 719, let t = i / 720 and a = 2πt. In metres the eye was
(-23 + 46t, 1.65, 8 + 3 sin(a)), facing (eye.x + 7 cos(a), 1.5, -12).
The 1% low is 1000 divided by the mean of the eight slowest intervals in ms.
The extraction measurement includes the wait for the renderer. Fixed
simulation covers all fixed ticks in each frame.

Pass diagnostics changed median frame time by -0.04 ms and p99 by
+0.16 ms versus the idle control. Single sequential runs cannot isolate
that small an overhead. The probe itself was enabled in every run.
A separate Metal HUD pass on the same route measured whole-frame GPU
time of 8.17 / 14.35 / 14.65 ms (median / p99 / max, 720 samples).
The last directional shadow cascade took 0.41 ms CPU at p99 idle
and 0.76 ms during the build.

Measure again with a focused foreground window and check display pacing
before attributing the near-60 FPS median to a simulation limit. A frame
interval over 16 ms is a warning for the latency target. Measuring time
from physical input to first visible response still requires synchronized
input and display capture.

## Motion comparison for MSAA and TAA (#171)

Use a release client on Range with High graphics, fixed resolution and the
same window size for both runs. Set `anti_aliasing = msaa` in settings.cfg,
then repeat with `anti_aliasing = taa` after restarting. Keep the HUD on.
On macOS use the background wrapper below. On Windows set `game` to the
release executable in Git Bash and omit the Metal variables.

The first 90 poses hold still. The next 240 strafe 1.8 m while panning
14 degrees across the Range. The final hold lets GPU reporting catch up.
Use a separate output directory for each mode.

```sh
game="$(scripts/background-app.sh tmp/target/release/first-contact)"
mode=msaa
mkdir -p "tmp/$mode"
route=$(python3 -c 'print(";".join(f"{-9.9+1.8*t:.5f},0,-7,{7-14*t:.5f},-7" for i in range(390) for t in [min(1,max(0,(i-90)/239))]))')
FC_SHOT="$route" FC_SHOT_SETTLE=1 FC_SHOT_TIMING_ONLY=1 \
FC_FRAME_WARMUP=90 FC_FRAME_COUNT=240 FC_FRAME_LOG="$PWD/tmp/$mode/report" \
MTL_HUD_ENABLED=1 MTL_HUD_LOG_ENABLED=1 "$game" --map range >"tmp/$mode/hud" 2>&1
```

For Metal use the GPU interval method above for indices 90–329. On Windows
use a GPU profiler with the same route. Frame intervals include waiting
and simulation. Report them separately from GPU time.

Capture the centre of the sweep separately so image readback cannot
affect the timing sample. Compare consecutive frames at native scale.
Inspect the front post against the bright background, leaves against the
sky and the edges of small HUD text. Repeat without FC_SHOT_ADS to see
the wider field of view. Use a fresh directory for each capture.

```sh
mkdir -p "tmp/$mode/ads"
route=$(python3 -c 'print(";".join(f"{-9.12+i*.02:.4f},0,-7,{1-i*.15:.3f},-7" for i in range(14)))')
FC_SHOT="$route" FC_SHOT_SETTLE=3 FC_SHOT_ADS=1 \
FC_SHOT_DIR="$PWD/tmp/$mode/ads" "$game" --map range
```

For moving silhouettes, repeat the visual check during a practice match
with `--bots 2,3,4,1,1,3`. Use the overhead pose `0,10,9,0,-46` repeated
40 times at FC_SHOT_SETTLE=8, without FC_SHOT_ADS. Bot positions vary,
so compare trails behind moving figures within each sequence. Keep those
runs out of the timing comparison.

### Apple M5 Pro, Metal, 2560×1440, High

Release client based on a786bd1. Each row is one launch with 240 samples
after warm-up and no missing GPU indices. Times are milliseconds.

| Mode | Frame p50 / p99 / max | GPU p50 / p99 / max |
|---|---|---|
| MSAA 4× | 19.45 / 37.47 / 40.53 | 26.23 / 48.19 / 48.34 |
| TAA | 19.37 / 21.12 / 21.30 | 29.31 / 31.48 / 31.88 |

TAA softened fine leaf edges and the sight ring. The reticle stayed sharp.
Frames 6–8 showed no distinct second outline on the front post. In overhead
frames 26–28 the moving bot was softer under TAA, especially its legs and
rifle, without a separate trailing silhouette. HUD text stayed crisp. The higher
median GPU cost and lower worst frame came from single sequential runs.
Keep MSAA as the default pending a Windows comparison and repeat runs.

## Embassy scenery detail (#170)

On b7399ee, map decorations already share primitive meshes, material
handles and vegetation scenes. The foliage changes from #139 also keep
low ground cover out of the shadow passes. One exception to instancing
was the 80 tiled box decorations. They use just 17 distinct UV repeat
triples, so the client now shares the mesh for each triple. Materials
still determine which instances Bevy can draw together.

The new levels use the projected diameter of curved pieces on buildings
and props. They change tessellation without removing any pieces. Zoom
also affects the existing skinned sleeves and trousers, which keep the
same bones and animations. Collision geometry stays unchanged.

For the comparison, use Embassy on High at 2560×1440. Use the pan
procedure above with 120 warm-up frames, 240 samples, 60 final frames
and this route.

```sh
route=$(python3 -c 'print(";".join(f"{-23+46*t:.4f},0,8,{25-50*t:.4f},-5" for i in range(420) for t in [min(1,max(0,(i-120)/239))]))')
```

A windowless check on the 240 eye positions at 1.65 m, vertical FOV
1.05 radians, counted the triangles in the selected round decoration
meshes before visibility culling. Their combined count fell from
262,008 at full detail to 113,020–120,572 (median sample 115,024).
These counts describe geometry, not frame rate.

### Experiment with combined walls

I also tried merging trimmed walls by material in 16 m cells alongside
the detail changes. This reduced the median visible mesh count from
8,458 to 8,318. Counting the queued Bevy batch sets in a separate run
showed the same median 305 opaque and 1,557 shadow submissions on both
builds. These are CPU-side groups, not individual GPU draw commands
inside a multi-draw. Alley, taxi and archway captures preserved the
visible edges of buildings and cover.

Two runs of each release build on M5 Pro Metal, in the order below,
gave the following milliseconds. Each row has 240 samples, none missing.
Another game process was active on this machine, so treat these as
shared-machine measurements.

| Build | Frame p50 / p99 / max | GPU p50 / p99 / max |
|---|---|---|
| b7399ee | 16.73 / 23.88 / 29.14 | 19.24 / 28.64 / 32.99 |
| Detail and combined walls | 16.83 / 23.94 / 30.95 | 19.33 / 34.86 / 37.05 |
| Detail and combined walls | 16.73 / 21.61 / 30.40 | 19.47 / 35.40 / 36.11 |
| b7399ee | 16.73 / 25.83 / 28.98 | 19.72 / 28.23 / 30.18 |

GPU p99 was worse on the combined variant. I dropped the wall merge
to keep per-wall culling. Repeat the GPU runs on an idle machine with
the remaining changes before drawing conclusions about frame pacing.

## Embassy rendering and GPU occlusion retest (#574)

Release client on Apple M5 Pro, Metal, High, windowed 2560×1440.
Use FC_FRAME_WARMUP=100, FC_FRAME_COUNT=845, FC_SHOT_SETTLE=120,
FC_SHOT_TIMING_ONLY=1 and the Metal HUD logging above. The route was

```
FC_SHOT='-27,0,-13,36,-11;6,0,7,0,-12;-26,0,6.8,-62,-6;-25,0,-63.3,0,-4;-25,0,-63.3,64,-6;-25,0,-63.3,-116,-6;-25,0,-63.3,0,-4;-25,0,-63.3,64,-6'
```

All seven runs completed with 845 frames each. Times are milliseconds.
GPU samples cover 845 indices per run except occlusion, which reported 843.

| Run in order | Frame p50 / p99 / max | GPU p50 / p99 / max |
|---|---|---|
| Baseline 84e93ff | 16.66 / 20.78 / 237.50 | 5.79 / 10.18 / 11.59 |
| Combined | 16.59 / 21.28 / 237.45 | 5.61 / 10.49 / 11.58 |
| Combined with GPU occlusion | 16.66 / 20.16 / 367.72 | 6.89 / 12.96 / 13.94 |
| Combined with dynamic target 144 | 16.65 / 21.51 / 33.84 | 5.05 / 9.19 / 9.69 |
| Batching alone | 16.54 / 40.49 / 75.83 | 5.85 / 10.40 / 11.07 |
| Baseline repeat | 16.66 / 21.69 / 30.77 | 5.96 / 10.18 / 11.22 |
| Combined repeat | 16.67 / 23.06 / 46.31 | 6.11 / 10.30 / 11.29 |

Batching reduced median visible meshes from 6,007 to 5,281. The combined
build included the intervening HUD, scope and frame cap merges through
8d1abc8 with no cap selected. The median stayed near 60 FPS and frame p99
was slightly worse in both pairs. These runs show less submission work,
with no demonstrated improvement in frame pacing. Dynamic resolution
and shadow changes share a target so the GPU reduction cannot be
attributed to shadows alone. GPU occlusion increased both median and p99
GPU time. Keep it opt-in on this machine.

## Nearby fir shadows on Range (#751)

Each close fir has 3,730 flat pieces of geometry carrying needle textures.
Many pixels in their rectangular corners are transparent. The sun still
had to sample and discard those pixels in the shadow maps. Trimming these
corners reduced the total surface area from 2,532 to 2,156 m² per tree.
Every new edge stays at least five source texels from the nearest texel
centre with nonzero opacity. The needle clusters, UV scale, textures,
normals, tree distances and shadow settings are unchanged.
The close tree now uses 19,890 of its 20,000 triangles. The distant tree
still uses 3,573.

Strafe 1.8 m to the right as yaw goes from +7° to −7°. Use the same
High settings, physical window size and frame cap on both builds. Set
`game` to the release executable, using the background wrapper on macOS.
Run each build four times in mixed order.

```sh
route=$(python3 -c 'print(";".join(f"{-9.9+1.8*t:.4f},0,-7,{7-14*t:.4f},-7" for i in range(815) for t in [min(1,max(0,(i-180)/600))]))')
FC_FRAME_LOG=range.txt FC_FRAME_WARMUP=180 FC_FRAME_COUNT=600 \
FC_SHOT_SETTLE=1 FC_SHOT_TIMING_ONLY=1 FC_SHOT="$route" \
MTL_HUD_ENABLED=1 MTL_HUD_LOG_ENABLED=1 "$game" --map range
```

Record whether the window has focus. Bevy's default game loop uses a
60 Hz timer in unfocused windows. A background run can therefore stay
near 60 FPS even when the GPU has headroom. To compare the active game
loop without taking focus, the local measurement builds inserted
`app.insert_resource(bevy::winit::WinitSettings::continuous())` before
`app.run()` in `client::run`. Both builds had the same temporary phase
timestamps and fixed window placement. These changes were for measurement
only. The shipping client keeps the default focus behaviour.

Apple M5 Pro, Metal, High, 2560×1442, uncapped. Each row pools 2,400
frames from the same four-run comparison, with 2,400 GPU samples.

| Version | Median FPS | 1% low FPS | Frame p99 / max ms | GPU p50 / p99 / max ms |
|---|---:|---:|---:|---:|
| 7ab2737 | 56.15 | 50.18 | 19.16 / 23.04 | 24.42 / 25.60 / 25.91 |
| Trimmed needle planes | 57.96 | 52.07 | 18.77 / 20.26 | 23.31 / 24.72 / 25.74 |

One earlier 480-frame trial of the same mesh alternated short and long
frames and recorded a 37.4 FPS low. The GPU gain repeated more reliably
than the improvement in frame pacing. For a new comparison, keep the
long frames in the results and compare several launches. GPU and CPU
work can overlap. Do not add their durations.

A second comparison covered six routes with 960 frames and matching GPU
samples per build on each route. In the dense woods, median GPU time fell
from 27.91 to 26.43 ms and the 1% low rose from 44.11 to 47.05 FPS.
Through the M24 on Range, median GPU time fell from 15.33 to 14.11 ms,
but the 1% low stayed near 37 FPS. On Embassy the scope view dropped
from 97.14 to 94.64 FPS at the 1% low. The longest frame in the eight-bot
match rose from 26.51 to 33.75 ms, even as p99 fell from 11.09 to 10.22 ms.
These results support reducing GPU work in dense woods. They do not
establish a consistent improvement in frame pacing across maps.

## Classic indirect lighting on Embassy

Classic High samples the eight surrounding probes at the camera and uses
the result for scene-wide fill. Native samples the volume per pixel and
reserves 15% ambient fill beyond the grid. Both can use [packaged static
lightmaps](map-format.md#precomputed-lighting) without HDR or bloom.
Performance skips both. Set `FC_BOUNCE=0` to compare Classic with sky alone.

An offline 1440p timing run on the Mac used packaged Embassy, High, three
fixed views, no bots and a three-frame queue. Each run warmed up for 1,080
frames and measured 1,080 more. Order was off, on, on, off.

| Classic High | Run medians (FPS) | Pooled median (FPS) | p99 / max (ms) | Frames over 10 ms | Longest streak |
| --- | --- | --- | --- | --- | --- |
| Sky alone | 130.8, 135.6 | 132.9 | 15.61 / 27.15 | 124 / 2160 | 3 |
| Grid and lightmaps | 140.6, 123.4 | 128.4 | 11.07 / 19.43 | 73 / 2160 | 7 |

The pooled median fell 3.4%. Other jobs ran during the test and the spread
between runs exceeded the difference. This measures steady state before
the asynchronous decode change. It does not establish a bound for Native,
multiplayer or the initial bake. The older Enhanced test used a different view.

## Enhanced lighting on Embassy

`lighting = enhanced` adds HDR with bloom, sky reflections and an irradiance
volume baked in the background after the map loads. Set `FC_LIGHTING=enhanced`
or `FC_LIGHTING=classic` to override the setting for one run.

Apple M5 Pro, Metal, 2560×1440, stationary camera. One binary, run in
the order classic, enhanced, enhanced, classic.

| Lighting | Frame p50 ms | Frame p99 ms | Median FPS | 1% low FPS |
|---|---:|---:|---:|---:|
| Classic | 5.58 / 5.59 | about 7.3 | 179 | 119–131 |
| Enhanced | 7.69 / 7.73 | about 9.5 | 130 | 99 |

Enhanced costs about 2.1 ms a frame and misses the FPS-18 floor of
110 FPS, so classic stays the default. The machine had other work running.
Motion, multiplayer, other graphics cards and frame stalls while the bake
runs have not been measured.

Bakes took 1.4 to 1.9 seconds on Embassy, Waldau, Temple and Castle, and
3.2 seconds on Oasis.

The volume needs obeleh/bevy de98411f. Earlier revisions give clustered light
probes the wrong GPU index, which shows up as black screen tiles.
