# Measuring frame stalls

Set `FC_FRAME_LOG` to a file path to time frames (#157):

```sh
FC_FRAME_LOG=frames.txt ./first-contact
```

The game skips the first 180 frames while assets load, then records 720 frames and writes the report. `FC_FRAME_WARMUP` and `FC_FRAME_COUNT` change these numbers. The summary is printed as well:

- frame time p50 / p95 / p99 / max, and the sample count;
- the 1% low, the mean of the slowest 1% of frames, as FPS against the 80 FPS target, and the median FPS against 120;
- how many frames ran at 14–29 FPS, the band from the original report;
- the fixed simulation time per frame, which covers every fixed step in that frame.

Add `FC_FRAME_PASSES=1` for Bevy's render diagnostics per pass below the summary: `elapsed_cpu` always, and `elapsed_gpu` where the graphics backend supports timestamp queries. Without GPU timestamps, the report says so. They are off by default because the timestamp queries and their read-back add work to every frame. The raw frame times come last, so two runs can be compared afterwards.

To compare conditions, play the same route each time, for example with and without a background build, or Embassy at 2560×1410 on High. Use a release build, because debug builds are several times slower. Leave `FC_FRAME_LOG` unset when you are not measuring.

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
