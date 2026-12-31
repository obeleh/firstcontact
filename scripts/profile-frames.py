#!/usr/bin/env python3
"""Find work associated with slow frames in an opt-in First Contact profile."""

import argparse
import bisect
import collections
import itertools
import json
import math
import statistics
from pathlib import Path


def percentile(values, fraction):
    return sorted(values)[math.ceil(len(values) * fraction) - 1]


def longest(misses):
    return max((sum(group) for _, group in itertools.groupby(misses)), default=0)


def frame_ms(frame):
    return (frame["end_ns"] - frame["start_ns"]) / 1e6


def cpu_times(profile, frames):
    """Clip spans to wall intervals, including work from pipelined updates."""
    ends = [f["end_ns"] for f in frames]
    rows = [collections.Counter() for _ in frames]
    for thread in profile["threads"]:
        for start, duration, name in thread["spans"]:
            end = start + duration
            index = bisect.bisect_right(ends, start)
            while index < len(frames) and frames[index]["start_ns"] < end:
                overlap = min(ends[index], end) - max(frames[index]["start_ns"], start)
                rows[index][profile["labels"][name]] += overlap / 1e6
                index += 1
    return rows


def gpu_times(frame):
    """Keep good labels. An incomplete group of repeated passes is unknown."""
    gpu = frame["gpu"]
    if not gpu or not gpu["supported"] or not gpu["passes"]:
        return None
    row = collections.Counter()
    for name, _, elapsed in gpu["passes"]:
        row[name] += elapsed
    for name in gpu["skipped"] + gpu["invalid"]:
        row[name] = None
    return row


def gpu_span(frame):
    """Milliseconds from the first GPU pass start to the last pass end."""
    gpu = frame["gpu"]
    if not gpu or not gpu["supported"] or not gpu["passes"]:
        return None
    return max(s + d for _, s, d in gpu["passes"]) - min(s for _, s, d in gpu["passes"])


def gpu_timeline(frame):
    """Split the GPU span at pass ends. Passes overlap on the GPU, so a
    pass's own duration also counts the time it waits behind others. Here
    each pass is charged only for the time by which it moved the last end
    later. Time in that stretch with no pass running is "(idle)". The rows
    sum to the span. Passes with incomplete timestamps are unknown, and
    their time goes to the next pass to end."""
    gpu = frame["gpu"]
    if not gpu or not gpu["supported"] or not gpu["passes"]:
        return None
    busy = []
    for _, start, elapsed in sorted(gpu["passes"], key=lambda p: p[1]):
        if busy and start <= busy[-1][1]:
            busy[-1][1] = max(busy[-1][1], start + elapsed)
        else:
            busy.append([start, start + elapsed])

    def covered(a, b):
        return sum(max(0, min(b, hi) - max(a, lo)) for lo, hi in busy)

    row = collections.Counter()
    reached = busy[0][0]
    for name, start, elapsed in sorted(gpu["passes"], key=lambda p: (p[1] + p[2], p[1])):
        end = start + elapsed
        if end <= reached:
            row[name] += 0
            continue
        work = covered(reached, end)
        row[name] += work
        if end - reached - work > 1e-9:
            row["(idle)"] += end - reached - work
        reached = end
    for name in gpu["skipped"] + gpu["invalid"]:
        row[name] = None
    return row


def queued_work(frames, gpu):
    # A queue marker identifies an earlier submission, even across a camera
    # cut. Markers from warm-up have no measured GPU data to attach.
    source = {f["frame"]: row for f, row in zip(frames, gpu)}
    return [source.get(f.get("waited_for")) for f in frames]


def rank(rows, misses, order="extra"):
    """Sparse passes count as zero on complete frames where they didn't run."""
    samples = [(row, miss) for row, miss in zip(rows, misses) if row is not None]
    names = {name for row, _ in samples for name, value in row.items() if value is not None}
    result = []
    for name in names:
        valid = [(row[name], miss) for row, miss in samples if row[name] is not None]
        if not valid:
            continue
        values = [value for value, _ in valid]
        slow = [value for value, miss in valid if miss]
        fast = [value for value, miss in valid if not miss]
        delta = statistics.fmean(slow) - statistics.fmean(fast) if slow and fast else None
        result.append((name, statistics.fmean(values), percentile(values, .99), max(values), delta, len(values)))
    # Never substitute a large mean for missing comparative evidence.
    column = {"mean": 1, "p99": 2, "extra": 4}[order]
    if column == 4 and not any(x[4] is not None for x in result):
        column = 1
    return sorted(result, key=lambda x: (x[column] is None, -(x[column] or 0), -x[1], x[0]))


def display(name):
    for prefix in ("system ", "system_commands "):
        if name.startswith(prefix):
            return ("commands " if "commands" in prefix else "") + name[len(prefix):]
    return name


def table(title, stats, limit):
    if not stats:
        return
    print(f"\n{title} (ms)")
    print("    mean     p99     max   extra   valid   name")
    for name, mean, p99, peak, delta, count in stats[:limit]:
        extra = f"{delta:+7.3f}" if delta is not None else "      —"
        print(f" {mean:7.3f} {p99:7.3f} {peak:7.3f} {extra}  {count:6}   {display(name)}")


def report(profile, frames, fps, limit, order):
    times = [frame_ms(f) for f in frames]
    misses = [t > 1000 / fps for t in times]
    print(f"First Contact {profile['version']}  |  {len(frames)} render intervals  |  "
          f"p50 {percentile(times, .5):.3f} ms  p99 {percentile(times, .99):.3f} ms  max {max(times):.3f} ms")
    for target in dict.fromkeys((fps, 150, 120, 100)):
        budget = 1000 / target
        over = [t > budget for t in times]
        extra = sum(max(0, t - budget) for t in times)
        print(f"Below {target:3} FPS   {sum(over):5} frames   longest streak {longest(over):4}   "
              f"{extra:.2f} ms over budget")

    cpu = cpu_times(profile, frames)
    gpu = [gpu_times(f) for f in frames]
    received = [f["gpu"] for f in frames if f["gpu"] is not None]
    print(f"\nGPU coverage   {len(frames) - gpu.count(None)}/{len(frames)} frames with readings   "
          f"{len(frames) - len(received)} missing   "
          f"{sum(not g['supported'] for g in received)} unsupported   "
          f"{sum(len(g['skipped']) for g in received)} skipped passes   "
          f"{sum(len(g['invalid']) for g in received)} invalid pairs")
    unknown = collections.Counter(name for g in received for name in g["skipped"] + g["invalid"])
    if unknown:
        print("Excluded incomplete GPU measurements   " +
              ", ".join(f"{name} ({n})" for name, n in unknown.most_common()))
    if all(row is None for row in gpu):
        print("No GPU timings. CPU scopes cannot measure GPU time.")
    if not any(cpu):
        print("No CPU spans. Check that RUST_LOG includes info.")
    print(f"Extra compares mean work below {fps} FPS against frames meeting the budget.")
    print(f"Sorted by {order}. A dash means there is no comparison group.")
    if order == "extra" and (all(misses) or not any(misses)):
        print("All intervals are on the same side of the budget. Ranking by mean work.")
    print("Use these associations to choose a matched A/B test. Do not sum rows as frame time.")
    cpu_stats = rank(cpu, misses, order)
    table("CPU stages and waits", [x for x in cpu_stats if x[0] in STAGES], limit)
    table("CPU systems across all threads", [x for x in cpu_stats if is_system(x[0])], limit)
    table("GPU passes by source frame", rank(gpu, misses, order), limit)
    spans = [gpu_span(f) for f in frames]
    spans = [x for x in spans if x is not None]
    if spans:
        print(f"\nGPU span   median {statistics.median(spans):.3f} ms   p99 {percentile(spans, .99):.3f} ms")
    table("GPU passes along the timeline (time each pass moved the last end later)",
          rank([gpu_timeline(f) for f in frames], misses, order), limit)
    queued = queued_work(frames, gpu)
    if any(f.get("waited_for") not in (None, f["frame"]) for f in frames):
        table("GPU passes on the older submissions waited for", rank(queued, misses, order), limit)
    print("\nSlowest intervals")
    for index in sorted(range(len(times)), key=times.__getitem__, reverse=True)[:limit]:
        f = frames[index]
        print(f"  Frame {f['frame']}  {times[index]:.3f} ms   fixed {f['fixed_ms']:.3f} ms   "
              f"{f['meshes']} visible meshes")
        groups = [("CPU", cpu[index]), ("GPU", gpu[index])]
        if f.get("waited_for") not in (None, f["frame"]):
            elapsed = cpu[index].get("offscreen_queue_wait")
            wait = f"{elapsed:.3f} ms" if elapsed is not None else "duration unavailable"
            print(f"    Queue wait {wait} for frame {f['waited_for']}")
            groups.append(("Earlier GPU", queued[index]))
        for kind, row in groups:
            if row:
                top = sorted(((name, value) for name, value in row.items()
                              if value is not None and (kind != "CPU" or is_system(name) or "wait" in name)),
                             key=lambda pair: -pair[1])
                print(f"    {kind}  " + "   ".join(f"{display(k)} {v:.3f}" for k, v in top[:3]))


# Keep broad engine wrappers in the timeline. They duplicate the schedules
# they run and otherwise hide the individual systems people can optimize.
STAGES = {
    "main app", "schedule PreUpdate", "schedule RunFixedMainLoop", "schedule Update",
    "schedule PostUpdate", "schedule ExtractSchedule", "schedule Render", "schedule RenderGraph",
    "wait_for_render_app", "offscreen_queue_wait", "finish_command_buffers", "queue_submit",
    "submit_command_buffers", "present_frames",
}
WRAPPERS = {
    "system bevy_render::run_render_schedule", "system bevy_render::renderer::render_system",
    "system bevy_core_pipeline::schedule::camera_driver",
    "system bevy_core_pipeline::schedule::submit_pending_command_buffers",
    "system bevy_time::fixed::run_fixed_main_schedule",
}


def is_system(name):
    return name.startswith(("system ", "system_commands ")) and name not in WRAPPERS


def trace_events(profile, frames):
    # Perfetto's Chrome JSON format uses microseconds. GPU counters have a
    # separate clock, so attach them to the source interval as metadata.
    def track(tid, name):
        return dict(ph="M", name="thread_name", pid=1, tid=tid, args={"name": name})

    yield track(1, "Rendered frames")
    for f in frames:
        details = dict(fixed_ms=f["fixed_ms"], meshes=f["meshes"], **(f["combat"] or {}))
        if f.get("waited_for") is not None:
            details["waited_for_frame"] = f["waited_for"]
        row = gpu_times(f)
        details.update({f"GPU ms {name}": value for name, value in (row or {}).items() if value is not None})
        yield dict(ph="X", name=f"Frame {f['frame']}", pid=1, tid=1, ts=f["start_ns"] / 1000,
                   dur=frame_ms(f) * 1000, args=details)
    for tid, thread in enumerate(profile["threads"], start=2):
        yield track(tid, thread["name"])
        for start, duration, label in thread["spans"]:
            if start < frames[-1]["end_ns"] and start + duration > frames[0]["start_ns"]:
                yield dict(ph="X", name=profile["labels"][label], pid=1, tid=tid,
                           ts=start / 1000, dur=duration / 1000)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profile", type=Path)
    parser.add_argument("--fps", type=int, default=150)
    parser.add_argument("--sort", choices=("extra", "mean", "p99"), default="extra")
    parser.add_argument("--top", type=int, default=5)
    parser.add_argument("--trace", type=Path, help="write a local Perfetto / Chrome trace")
    args = parser.parse_args()
    if args.fps < 1 or args.top < 1:
        parser.error("--fps and --top must be positive")
    with args.profile.open() as file:
        profile = json.load(file)
    frames = [f for f in profile["frames"] if f["start_ns"] is not None and frame_ms(f) > 0]
    if not frames:
        parser.error("no complete render intervals")
    if len(frames) < len(profile["frames"]):
        print(f"Excluded {len(profile['frames']) - len(frames)} intervals without two boundaries")
    report(profile, frames, args.fps, args.top, args.sort)
    if args.trace:
        with args.trace.open("x") as out:
            out.write('{"traceEvents":[')
            for i, event in enumerate(trace_events(profile, frames)):
                if i:
                    out.write(",\n")
                out.write(json.dumps(event, separators=(",", ":")))
            out.write("]}\n")


if __name__ == "__main__":
    main()
