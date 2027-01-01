# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10.1"]
# ///
"""Render continuous parade takes, one uncut stream per actor and view."""

import argparse
import hashlib
import itertools
import json
import math
import subprocess as sp
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.dont_write_bytecode = True

from compare import ROOT, capture, controls, revision, settings
from metrics import analyze, load
from review import contact_sheet

ACTORS = {"rifleman": 0, "veteran": 2, "ghillie": 1}
# Camera yaw, distance, height above zero, pitch. The bank under the
# soldier is 0.57 m high. Keep the standing gameplay observer stationary.
VIEWS = {
    "gameplay": (90, 11, 0, -2),
    "side": (180, 4.7, 1.65, -20),
    "close": (105, 2.65, 0.86, -21),
}
JUDGE = {
    "frames": 339,
    "plan": "2.125:1.4:0;0.3125:0:0;0.625:0:96;8.5:0:0",
    "track": {
        "aim": [105, 145],
        "fire": [129, 130],
        "reload": 224,
        "head": [[0, 0], [32, 0], [42, 12], [46, 12], [59, 22], [72, 22], [82, 16]],
        "eyes": [
            [0, 0],
            [28, 0],
            [30, 9],
            [42, 2],
            [44, 2],
            [46, 11],
            [60, 4],
            [76, 4],
            [84, 0],
            [241, 0],
        ],
    },
    "steps": {
        "advance": 0,
        "notice": 29,
        "gaze": 45,
        "brake": 64,
        "turn": 74,
        "raise": 105,
        "fire": 129,
        "lower": 145,
        "breath": 161,
        "reload": 224,
        "hit": 242,
        "fall": 243,
    },
    "death": 242,
}


def inputs(case, actor, view):
    yaw, distance, height, pitch = VIEWS[view]
    a = math.radians(yaw)
    # Start on the range bank and walk across its contour in world +X.
    shift = {"side": -0.8, "close": -0.25, "gameplay": -1.1}[view]
    x = 8.5 + math.sin(a) * distance - shift * math.cos(a)
    z = -26.5 + math.cos(a) * distance + shift * math.sin(a)
    env = controls(
        str(270 - yaw),
        distance,
        pitch,
        case["frames"],
        ACTORS[actor],
        FC_PARADE_X=str(shift),
        FC_PARADE_PLAN=case["plan"],
        FC_PARADE_GROUND="1",
        FC_SHOT_WEATHER="day,clear,sun50",
        FC_PARADE_SEQUENCE=json.dumps(case["track"], separators=(",", ":")),
    )
    env["FC_SHOT"] = f"{x},{height},{z},{yaw},{pitch}"
    if view != "gameplay":
        env["FC_PARADE_TRACK"] = "1"
    if "death" in case:
        env.update(
            FC_PARADE_DEATH=str(case["frames"] - 1 - case["death"]),
            FC_PARADE_FALL="chest,0",
        )
    return env


def encode(directory, rows, movie):
    # The last still has no counter. Alias it inside disposable scratch only.
    last = rows[-1]
    (directory / f"shot-0-{last['frame']:04}.png").hardlink_to(
        directory / last["image"]
    )
    sp.run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-nostdin",
            "-framerate",
            "30",
            "-start_number",
            str(rows[0]["frame"]),
            "-i",
            directory / "shot-0-%04d.png",
            "-an",
            "-c:v",
            "libx264",
            "-threads",
            "6",
            "-preset",
            "veryfast",
            "-crf",
            "16",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
            movie,
        ],
        check=True,
    )
    streams = json.loads(
        sp.check_output(
            [
                "ffprobe",
                "-v",
                "error",
                "-count_frames",
                "-show_streams",
                "-of",
                "json",
                movie,
            ]
        )
    )["streams"]
    [stream] = streams
    if (
        stream["codec_type"],
        stream["width"],
        stream["height"],
        stream["avg_frame_rate"],
        int(stream["nb_read_frames"]),
    ) != ("video", 2560, 1440, "30/1", len(rows)):
        raise ValueError(f"Bad video stream for {movie}")


def peaks(rows):
    result = {}

    def add(key, values):
        for joint, v in values.items():
            if v is not None and (key not in result or result[key]["value"] < v):
                result[key] = {
                    "value": v,
                    "joint": joint,
                    "frame": r["frame"],
                    "index": r["index"],
                }

    for r in rows:
        m = r["metrics"]
        for key in ("step", "spike", "bend_rate", "bend"):
            add(key, m[key])
        add("handoff", m["stages"].get("net", {}))
        add("gaze", dict(zip("LR", m["gaze"], strict=True)))
        add("slip", {k: v for k, v in m["slip"].items() if not k.startswith("hand")})
        add(
            "sink",
            {
                k: max(0, -v[0])
                for k, v in m["contacts"].items()
                if not k.startswith("hand")
            },
        )
        add("recoil", {"rifle": math.degrees(r["input"]["recoil"])})
        residuals = r["contacts"]["residuals"]
        if residuals and r["alive"] and r["ads"] >= 0.99:
            add("cheek", {"eye": 1000 * residuals["cheek"]})
            add("stock", {"shoulder": 1000 * residuals["stock"]})
    return result


def verify(rows, case):
    if len(rows) != case["frames"] or any(
        not r["post"] or r["fps"] != 30 or r["frame"] != r["pose_frame"] for r in rows
    ):
        raise ValueError("Missing or mistimed skeletal sample")
    if any(b["tick"] - a["tick"] not in (2, 3) for a, b in itertools.pairwise(rows)):
        raise ValueError("Discontinuous fixed clock")
    if "death" in case:
        i = case["death"]
        if not (
            rows[i - 1]["alive"]
            and rows[i]["metrics"]["stages"]
            and all(not r["alive"] for r in rows[i:])
        ):
            raise ValueError("Missing live-to-physics handoff")
    if "fire" in case["track"]:
        i = case["track"]["fire"][0]
        if not (
            rows[i]["input"]["shot"]
            and rows[i]["ads"] >= 0.99
            and rows[i]["input"]["ammo"] < rows[i - 1]["input"]["ammo"]
        ):
            raise ValueError("No aimed shot at trigger edge")
    if case is JUDGE:
        if not (
            rows[241]["input"]["reload"] > 0
            and rows[160]["ads"] == 0
            and rows[30]["eyes"]
            and rows[46]["eyes"]
        ):
            raise ValueError("Missing gaze, lower or reload")
        floor = [p for f in rows[65]["contacts"]["ground"] for p in f]
        if max(floor) - min(floor) < 0.02:
            raise ValueError("Expected uneven ground")


def export(raw, case, actor, folder):
    tracks = load(raw, 0, ROOT / "assets/kit/torso.glb")
    [key] = tracks
    if key != ACTORS[actor] + 1:
        raise ValueError(f"Unexpected actor {key}")
    rows = tracks[key]
    analyze(rows)
    verify(rows, case)
    steps = case["steps"]
    marks = steps.copy()
    for r in rows:
        for event in r["metrics"]["events"]:
            if event not in ("death", "turn", "raise"):
                marks.setdefault(event, r["index"])
    if "death" in case:
        marks["landing"] = max(
            rows[case["death"] + 4 :],
            key=lambda r: r["metrics"]["spike"].get("chest", 0),
        )["index"]
    marks = dict(sorted(marks.items(), key=lambda m: m[1]))
    report = {"events": marks, "worst": peaks(rows), "steps": {}}
    for (name, start), end in zip(
        steps.items(), [*list(steps.values())[1:], len(rows)], strict=True
    ):
        report["steps"][name] = peaks(rows[start:end])
    contact_sheet(raw, rows, marks, folder / "events.jpg")
    encode(raw, rows, folder / "take.mp4")
    with (folder / "trace.jsonl").open("w") as f:
        for r in rows:
            print(json.dumps(r, separators=(",", ":"), allow_nan=False), file=f)
    (folder / "measurements.json").write_text(json.dumps(report, indent=2))
    return report


def summarize(folder):
    """Keep the original counter and the actor/view responsible for each peak."""
    summary = {}
    for path in sorted(folder.glob("*/measurements.json")):
        report = json.loads(path.read_text())
        for step, metrics in report["steps"].items():
            worst = summary.setdefault(step, {})
            for key, peak in metrics.items():
                if key not in worst or peak["value"] > worst[key]["value"]:
                    worst[key] = {**peak, "take": path.parent.name}
    (folder / "worst.json").write_text(json.dumps(summary, indent=2))


def finish(scratch, raw, case, actor, folder):
    try:
        export(raw, case, actor, folder)
        print(folder / "take.mp4", flush=True)
    finally:
        scratch.cleanup()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--actor", choices=ACTORS, action="append")
    parser.add_argument("--view", choices=VIEWS, action="append")
    args = parser.parse_args()
    settings()
    binary = ROOT / "target/release/first-contact"
    game = sp.check_output(["scripts/background-app.sh", binary], text=True).strip()
    with binary.open("rb") as f:
        digest = hashlib.file_digest(f, "sha256").hexdigest()
    args.out.mkdir(parents=True)
    manifest = {"commit": revision("HEAD"), "binary": digest, "inputs": {}}
    # One GPU slot at a time. Overlap encoding with the next capture,
    # keeping at most two sets of raw images on disk.
    with ThreadPoolExecutor(max_workers=1) as pool:
        pending = None
        for actor in args.actor or ACTORS:
            for view in args.view or VIEWS:
                case = JUDGE
                name = f"{actor}-{view}"
                folder = args.out / name
                folder.mkdir()
                env = inputs(case, actor, view)
                manifest["inputs"][name] = env
                (args.out / "manifest.json").write_text(json.dumps(manifest, indent=2))
                print(f"Recording {name}", flush=True)
                scratch = tempfile.TemporaryDirectory(dir=ROOT / "tmp")
                raw = Path(scratch.name) / name
                try:
                    capture(raw, ROOT, game, settings(), env)
                    (raw / "game.log").replace(folder / "game.log")
                    if pending:
                        pending.result()
                    pending = pool.submit(finish, scratch, raw, case, actor, folder)
                except BaseException:
                    scratch.cleanup()
                    raise
        if pending:
            pending.result()
    summarize(args.out)


if __name__ == "__main__":
    main()
