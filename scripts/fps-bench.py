#!/usr/bin/env python3
"""Benchmark First Contact builds against each other on this Mac.

    scripts/fps-bench.py package NAME [--binary target/release/first-contact]
    scripts/fps-bench.py run LABEL NAME [NAME ...] [--rounds 3] [--profile] [--probe SPEC]
    scripts/fps-bench.py summary LOG [LOG ...]
    scripts/fps-bench.py compare LABEL

`package` copies a built game into tmp/bench/builds/NAME, notes the commit it
was built from, and wraps it in a background-only app so a run never takes
focus. Build with `--features fps-profile --target-dir target/prof` for a
profile build.

`run` plays the scripted lap of views offline with six bots, once per build
per round, alternating the builds: A B A B. Each view settles for `--frames`
frames during a warm-up lap and is then measured for as many frames again.
The results go to tmp/bench/runs/LABEL/<round>-<NAME>.txt. Before and after
each run the script records the machine state in a `.machine.json` file
beside the log. This includes the GPU use with the game closed (other apps),
the thermal and performance warnings, and the busiest processes. With
`--profile`, a profile build also writes the per-frame CPU and GPU profile.
`--probe` passes `FC_PROBE` to builds that have it.

`summary` prints frame rate, GPU span, main-app and render-thread time and
the GPU timeline for each view of the given logs.

`compare` pairs the builds round by round. Background load moves every
build's frame rate by 5 to 10%, so single runs say little. The difference
within a round, measured minutes apart, is much steadier.
"""

import argparse
import json
import os
import runpy
import shutil
import statistics
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BENCH = ROOT / "tmp" / "bench"
PROFILE = runpy.run_path(str(Path(__file__).with_name("profile-frames.py")))
# The embassy views the 150 FPS work was measured on. A pose is x,y,z,yaw,pitch.
LAP = "-26,0,6.8,-61.9,-8;-16,0,-10,8,2;6,0,7,0,-12"
VIEWS = "street,gate,taxi"
TIMEOUT = 240


def game_path(name):
    return BENCH / "builds" / name / "FirstContactTest.app" / "Contents" / "MacOS" / "first-contact"


def package(args):
    binary = Path(args.binary)
    if not binary.is_file():
        sys.exit(f"no binary at {binary}")
    folder = BENCH / "builds" / args.name
    if folder.exists():
        shutil.rmtree(folder)
    folder.mkdir(parents=True)
    shutil.copy2(binary, folder / "first-contact")

    def git(*cmd):
        return subprocess.run(["git", *cmd], cwd=ROOT, capture_output=True, text=True).stdout.strip()

    commit = git("rev-parse", "HEAD")
    dirty = bool(git("status", "--porcelain", "--untracked-files=no"))
    info = dict(binary=str(binary), commit=commit, dirty=dirty,
                packaged=time.strftime("%Y-%m-%dT%H:%M:%S"))
    (folder / "build.json").write_text(json.dumps(info, indent=1) + "\n")
    subprocess.run([ROOT / "scripts" / "background-app.sh", folder / "first-contact"],
                   check=True, stdout=subprocess.DEVNULL)
    print(f"packaged {args.name}: {commit[:10]}{' (dirty)' if dirty else ''}")


def gpu_utilisation():
    """The GPU's device utilisation in percent, or None off Apple GPUs."""
    out = subprocess.run(["ioreg", "-r", "-d", "1", "-c", "IOAccelerator", "-w0"],
                         capture_output=True, text=True).stdout
    key = '"Device Utilization %"='
    if key not in out:
        return None
    return int(out.split(key, 1)[1].split(",", 1)[0].split("}", 1)[0])


def machine_state(samples=4):
    readings = []
    for i in range(samples):
        readings.append(gpu_utilisation())
        if i + 1 < samples:
            time.sleep(0.5)
    readings = [r for r in readings if r is not None]
    therm = subprocess.run(["pmset", "-g", "therm"], capture_output=True, text=True).stdout
    therm = [line.strip() for line in therm.splitlines() if line.strip()]
    ps = subprocess.run(["ps", "-A", "-r", "-o", "%cpu=,comm="], capture_output=True, text=True).stdout
    busy = []
    for line in ps.splitlines()[:5]:
        cpu, _, command = line.strip().partition(" ")
        busy.append([Path(command.strip()).name, float(cpu)])
    return dict(gpu_percent=statistics.median(readings) if readings else None,
                gpu_samples=readings,
                warnings=[line for line in therm if not line.startswith("Note: No ")],
                busy=busy)


def other_games():
    out = subprocess.run(["pgrep", "-ix", "(first-contact|First Contact)"],
                         capture_output=True, text=True).stdout
    return [int(pid) for pid in out.split()]


def launch(game, log, env, map_name):
    """Run one capture; return None on success or the reason it failed."""
    out = log.with_suffix(".out")
    with out.open("wb") as sink:
        process = subprocess.Popen([game, "--map", map_name, "--bots", "3,3,3,3,3,3"],
                                   env=env, cwd=ROOT, stdout=sink, stderr=subprocess.STDOUT)
        try:
            process.wait(timeout=TIMEOUT)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            return "timeout"
    text = out.read_text(errors="replace")
    for problem in ("invalid or stalled connection", "Shader processing error", "failed to build"):
        if problem in text:
            return problem
    if process.returncode:
        return f"exit code {process.returncode}"
    if "join 1 " not in text:
        return "the bots never joined"
    if not log.exists():
        return "no frame log"
    if "window 2560x1440" not in log.read_text():
        return "the window is not 2560x1440"
    return None


def run(args):
    views = args.views.split(",")
    lap = args.lap.split(";")
    if len(lap) != len(views):
        sys.exit(f"{len(lap)} poses but {len(views)} view names")
    for name in args.builds:
        if not game_path(name).is_file():
            sys.exit(f"build {name} is not packaged; run: scripts/fps-bench.py package {name}")
    folder = BENCH / "runs" / args.label
    folder.mkdir(parents=True, exist_ok=True)
    # compare takes the first build as the baseline.
    (folder / "builds.json").write_text(json.dumps(args.builds) + "\n")
    count = len(lap) * args.frames
    base = dict(os.environ, FC_SHOT_1440P="1", FC_SHOT_OFFSCREEN="1", FC_SHOT_FIXED_VIEW="1",
                FC_SHOT_TIMING_ONLY="1", FC_SHOT_SETTLE=str(args.frames),
                FC_SHOT=";".join(lap + lap), FC_FRAME_WARMUP=str(count),
                FC_FRAME_COUNT=str(count), FC_FRAME_QUEUE="3")
    if args.profile:
        base.update(FC_FRAME_PROFILE="1", FC_FRAME_PASSES="1")
    if args.probe:
        base["FC_PROBE"] = args.probe
    for item in args.set:
        key, _, value = item.partition("=")
        base[key] = value
    for round_ in range(1, args.rounds + 1):
        for name in args.builds:
            log = folder / f"{round_}-{name}.txt"
            if log.exists():
                print(f"{log.name} exists, skipping")
                continue
            if other_games():
                sys.exit("another First Contact client is running")
            state = dict(before=machine_state())
            env = dict(base, FC_FRAME_LOG=str(log))
            failure = None
            # A freshly packaged app sometimes fails its first launch.
            for attempt in range(2):
                failure = launch(game_path(name), log, env, args.map)
                if failure is None:
                    break
                print(f"{log.name}: {failure}{', retrying' if attempt == 0 else ''}")
                for stale in folder.glob(f"{round_}-{name}.txt*"):
                    stale.unlink()
            state["after"] = machine_state(samples=1)
            log.with_suffix(".machine.json").write_text(json.dumps(state, indent=1) + "\n")
            if failure is None:
                summary_line(log, views)
    print(f"\nscripts/fps-bench.py compare {args.label}")


def read_log(path):
    """Frame times and pose changes from a frame log."""
    text = Path(path).read_text()
    times = [float(x) for x in text.split("frame times, ms:\n")[1].split()]
    poses = []
    marker = "pose changes (sample pose):\n"
    if marker in text:
        block = text.split(marker, 1)[1].split("\n\n", 1)[0]
        poses = [tuple(int(x) for x in line.split()) for line in block.splitlines() if line.strip()]
    return times, poses


def split_views(times, poses, views):
    """Frame times by view. Logs from before poses were recorded split into
    equal parts in view order."""
    out = {view: [] for view in views}
    if not poses:
        n = len(times) // len(views)
        for i, view in enumerate(views):
            out[view] = times[i * n:(i + 1) * n]
        return out
    ends = [start for start, _ in poses[1:]] + [len(times)]
    for (start, pose), end in zip(poses, ends):
        out[views[pose % len(views)]].extend(times[start:end])
    return out


def fps(times):
    return 1000 / statistics.median(times) if times else None


def profile_views(path, views):
    """Per-view medians from a frame profile: GPU span, main-app and
    render-thread schedule time, and the GPU timeline."""
    profile = json.loads(Path(path).read_text())
    frames = [f for f in profile["frames"] if f["start_ns"] is not None and f["end_ns"] > f["start_ns"]]
    if not frames:
        return {}
    cpu = PROFILE["cpu_times"](profile, frames)
    if all(f.get("pose") is None for f in frames):
        n = len(frames) // len(views)
        names = [views[min(i // n, len(views) - 1)] for i in range(len(frames))]
    else:
        names = [views[f["pose"] % len(views)] if f.get("pose") is not None else None for f in frames]
    out = {}
    for view in views:
        chosen = [i for i, name in enumerate(names) if name == view]
        if not chosen:
            continue
        spans = [s for s in (PROFILE["gpu_span"](frames[i]) for i in chosen) if s is not None]
        passes = {}
        for i in chosen:
            for name, ms in (PROFILE["gpu_timeline"](frames[i]) or {}).items():
                if ms is not None:
                    passes.setdefault(name, []).append(ms)
        # A pass missing from a frame cost nothing in that frame.
        timeline = {name: sum(v) / len(chosen) for name, v in passes.items()}
        out[view] = dict(
            gpu=statistics.median(spans) if spans else None,
            main=statistics.median(cpu[i].get("schedule Main", 0) for i in chosen),
            render=statistics.median(cpu[i].get("schedule Render", 0) for i in chosen),
            timeline=sorted(timeline.items(), key=lambda kv: -kv[1]))
    return out


def number(value, fmt):
    if value is not None:
        return format(value, fmt)
    width = "".join(c for c in fmt.split(".")[0] if c.isdigit())
    return "—".rjust(int(width or 0))


def summary_line(log, views):
    by_view = split_views(*read_log(log), views)
    print(f"{log.name}  " + "  ".join(f"{v} {number(fps(by_view[v]), '.1f')}" for v in views), flush=True)


def summary(args):
    views = args.views.split(",")
    for log in args.logs:
        log = Path(log)
        by_view = split_views(*read_log(log), views)
        machine = log.with_suffix(".machine.json")
        state = json.loads(machine.read_text())["before"] if machine.exists() else None
        print(f"\n{log}")
        if state:
            print(f"  GPU busy before the run {number(state['gpu_percent'], '.0f')}%"
                  + (f"   warnings: {'; '.join(state['warnings'])}" if state["warnings"] else ""))
        profile = Path(str(log) + ".profile.json")
        prof = profile_views(profile, views) if profile.exists() else {}
        print(f"  {'view':8} {'fps':>6} {'p99 ms':>7} {'gpu ms':>7} {'main ms':>8} {'render ms':>10}")
        for view in views:
            times = sorted(by_view[view])
            p99 = times[max(0, -(-len(times) * 99 // 100) - 1)] if times else None
            p = prof.get(view, {})
            print(f"  {view:8} {number(fps(times), '6.1f')} {number(p99, '7.2f')} "
                  f"{number(p.get('gpu'), '7.2f')} {number(p.get('main'), '8.2f')} "
                  f"{number(p.get('render'), '10.2f')}")
        for view in views:
            if prof.get(view, {}).get("timeline"):
                top = prof[view]["timeline"][:args.top]
                print(f"  {view} GPU timeline: " + ", ".join(f"{n} {ms:.2f}" for n, ms in top))


def paired(rows):
    """rows: {round: {build: value}}. Per build, the value in each round, and
    each build's difference from the first build within the same round."""
    builds = []
    for values in rows.values():
        builds += [b for b in values if b not in builds]
    rounds = sorted(rows)
    table = {b: [rows[r].get(b) for r in rounds] for b in builds}
    base = builds[0] if builds else None
    deltas = {}
    for b in builds[1:]:
        deltas[b] = [x - y if x is not None and y is not None else None
                     for x, y in zip(table[b], table[base])]
    return rounds, table, deltas


def compare(args):
    views = args.views.split(",")
    folder = BENCH / "runs" / args.label
    logs = sorted(folder.glob("*-*.txt"))
    if not logs:
        sys.exit(f"no runs in {folder}")
    saved = folder / "builds.json"
    order = json.loads(saved.read_text()) if saved.exists() else []
    fps_rows, gpu_rows, load = {}, {}, {}
    for log in logs:
        round_, _, build = log.stem.partition("-")
        if build not in order:
            order.append(build)
        round_ = int(round_)
        by_view = split_views(*read_log(log), views)
        profile = Path(str(log) + ".profile.json")
        prof = profile_views(profile, views) if profile.exists() else {}
        for view in views:
            fps_rows.setdefault(view, {}).setdefault(round_, {})[build] = fps(by_view[view])
            gpu_rows.setdefault(view, {}).setdefault(round_, {})[build] = prof.get(view, {}).get("gpu")
        machine = log.with_suffix(".machine.json")
        if machine.exists():
            state = json.loads(machine.read_text())
            load.setdefault(round_, []).append(state["before"])
    # Keep the build order of the run, so the first build is the baseline.
    for rows in (fps_rows, gpu_rows):
        for view in rows:
            for r in rows[view]:
                rows[view][r] = {b: rows[view][r][b] for b in order if b in rows[view][r]}
    rounds = sorted(load or {int(log.stem.partition("-")[0]) for log in logs})
    print(f"{args.label}: {len(logs)} runs, baseline {order[0]}")
    if load:
        print("GPU busy before each run (%): " + "   ".join(
            f"r{r} " + "/".join(number(s["gpu_percent"], ".0f") for s in load[r]) for r in rounds))
        warned = {w for states in load.values() for s in states for w in s["warnings"]}
        if warned:
            print("Thermal or performance warnings: " + "; ".join(sorted(warned)))
    for title, rows, fmt in (("fps", fps_rows, ".1f"), ("GPU span ms", gpu_rows, ".2f")):
        for view in views:
            rounds, table, deltas = paired(rows[view])
            if all(v is None for values in table.values() for v in values):
                continue
            print(f"\n{view + ' ' + title:16}" + "".join(f"{'r' + str(r):>8}" for r in rounds)
                  + f"{'median':>9}")
            for build, values in table.items():
                present = [v for v in values if v is not None]
                if not present:
                    continue
                print(f"  {build:14}" + "".join(f"{number(v, '8' + fmt)}" for v in values)
                      + f"{number(statistics.median(present) if present else None, '9' + fmt)}")
            for build, values in deltas.items():
                present = [v for v in values if v is not None]
                if not present:
                    continue
                spread = f"  range {min(present):+{fmt}}..{max(present):+{fmt}}" if present else ""
                print(f"  {build + ' - ' + order[0]:14}"
                      + "".join(f"{number(v, '+8' + fmt)}" for v in values)
                      + f"{number(statistics.median(present) if present else None, '+9' + fmt)}{spread}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--views", default=VIEWS, help="names for the poses in --lap, in order")
    commands = parser.add_subparsers(dest="command", required=True)
    p = commands.add_parser("package", help="copy a build for benchmarking")
    p.add_argument("name")
    p.add_argument("--binary", default="target/release/first-contact")
    p.set_defaults(func=package)
    p = commands.add_parser("run", help="run builds in interleaved rounds")
    p.add_argument("label")
    p.add_argument("builds", nargs="+")
    p.add_argument("--rounds", type=int, default=3)
    p.add_argument("--frames", type=int, default=600, help="frames measured per view")
    p.add_argument("--map", default="embassy")
    p.add_argument("--lap", default=LAP, help="poses separated by ;")
    p.add_argument("--profile", action="store_true", help="record the CPU and GPU profile")
    p.add_argument("--probe", help="FC_PROBE switches, as in noshadow,hidepath:fir")
    p.add_argument("--set", action="append", default=[], metavar="KEY=VALUE",
                   help="another environment variable for the game")
    p.set_defaults(func=run)
    p = commands.add_parser("summary", help="per-view results of frame logs")
    p.add_argument("logs", nargs="+")
    p.add_argument("--top", type=int, default=6, help="GPU timeline passes listed per view")
    p.set_defaults(func=summary)
    p = commands.add_parser("compare", help="pair the builds of a run label by round")
    p.add_argument("label")
    p.set_defaults(func=compare)
    args = parser.parse_args()
    if getattr(args, "rounds", 1) < 1 or getattr(args, "frames", 1) < 1:
        parser.error("--rounds and --frames must be positive")
    args.func(args)


if __name__ == "__main__":
    main()
