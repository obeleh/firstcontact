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
