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
