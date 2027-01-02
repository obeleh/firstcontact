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


# Combine related cases into continuous takes. The first run reuses a single
# movement history through braking, restarting, cornering and reversing.
ADVERSARIAL = {
    "movement": {
        "frames": 136,
        "plan": (
            "0.25:0:0;0.0625:3.23:0;0.3125:0:0;"
            "0.75:3.23:0;0.1875:0:0;0.5:3.23:0;"
            "1:3.23:85;0.875:-3.23:0;0.625:0:0"
        ),
        "track": {},
        "steps": {
            "start-cancel": 0,
            "stop-restart": 19,
            "curved-run": 62,
            "reversal": 92,
        },
        "marks": {"cancel": 10, "restart": 48, "reverse": 96},
    },
    "weapon": {
        "frames": 294,
        "plan": "10:0:0",
        "track": {
            "aim": [5, 132],
            "pitch": [[10, 0], [30, 58], [39, 58], [68, -50], [78, -50], [98, 0]],
            "fire": [110, 126],
            "reload": 146,
            "binoculars": [165, 190],
        },
        "steps": {"vertical-aim": 0, "recoil": 110, "interruption": 146, "death": 208},
        "marks": {
            "aim high": 30,
            "aim low": 68,
            "reload": 146,
            "switch": 165,
            "return": 190,
        },
        "death": 208,
    },
    "crawl": {
        "frames": 93,
        "track": {"flinch": 31},
        "steps": {"wounded-crawl": 0},
        "marks": {"hit": 31, "recovery": 44, "pull": 70},
    },
}


# Row 4.4. A partial magazine and an empty one go through the same
# authored exchange. Start the second take with the last round in the gun.
ACTIONS = {
    name: {
        "frames": 103,
        "track": {"action": name, "fire": [8, 9], "reload": 22},
        "steps": {name: 0},
    }
    for name in ("reload", "magazine")
}
ACTIONS["bolt"] = {
    "frames": 67,
    "track": {"action": "bolt", "fire": [10, 11]},
    "steps": {"bolt": 0},
}
ACTIONS["throw"] = {
    "frames": 205,
    "track": {"action": "throw", "grenade": [8, 45, 99]},
    "steps": {"throw": 0},
}


# Row 2.12. Face across the grade, walk through several changes of
# support, stop and pivot. No sequence track, so this also exercises
# FC_PARADE_GROUND without the optional action plan.
TERRAIN = {
    "stairs": ("waldau", -38.95, 56.9, 60, 154, 3.25, -25),
    "bank": ("range", 8.3, -25.3, 300, 180, 0.6, -8),
}


def terrain_case(name):
    return {
        "terrain": name,
        "frames": 124,
        "plan": "0.375:0:0;2.5:1.4:0;0.3125:0:0;0.625:0:96;0.5:0:0",
        "track": {},
        "steps": {
            name + "-" + k: i
            for k, i in (("rest", 0), ("walk", 12), ("stop", 87), ("turn", 96))
        },
    }


def inputs(case, actor, view):
    if "terrain" in case:
        _, x, z, heading, yaw, height, pitch = TERRAIN[case["terrain"]]
        a = math.radians(yaw)
        d = 5.4 if case["terrain"] == "stairs" else 4.5
        shift = -1.2
        x -= shift * math.cos(a)
        z += shift * math.sin(a)
        env = controls(
            str(heading - yaw),
            d,
            pitch,
            case["frames"],
            ACTORS[actor],
            FC_PARADE_GROUND="1",
            FC_PARADE_TRACK="1",
            FC_PARADE_X=str(shift),
            FC_PARADE_PLAN=case["plan"],
            FC_SHOT_WEATHER="day,clear,sun50",
        )
        env["FC_SHOT"] = (
            f"{x + d * math.sin(a)},{height},{z + d * math.cos(a)},{yaw},{pitch}"
        )
        return env

    if "action" in case["track"]:
        # Look into the working hand. The bolt and throwing arm are on
        # the right, the pouch and magazine on the left.
        right = case["track"]["action"] in ("bolt", "throw")
        turn, distance, pitch = {
            "close": (230 if right else 130, 1.8, -8),
            "side": (270 if right else 90, 3.2, -10),
            "gameplay": (215 if right else 145, 11, -3),
        }[view]
        # Keep the 10 m target and the observer's rifle off the silhouette.
        shift = {"close": -0.42, "side": -0.7, "gameplay": -1.6}[view]
        env = controls(
            str(turn),
            distance,
            pitch,
            case["frames"],
            ACTORS[actor],
            FC_PARADE_X=str(shift),
            FC_SHOT_WEATHER="day,clear,sun50",
            FC_PARADE_SEQUENCE=json.dumps(case["track"], separators=(",", ":")),
        )
        env["FC_SHOT"] = f"{-1.9 - shift},0,0,0,{pitch}"
        return env

    # Hold the subject's world path constant when changing the camera.
    if case is JUDGE:
        yaw, distance, height, pitch = VIEWS[view]
        shift = {"side": -0.8, "close": -0.25, "gameplay": -1.1}[view]
        origin = 8.5, -26.5
    else:
        # Flat lane clear of boards. Difficult view looks up from ground
        # level behind the support arm. Lower the lens for the prone sweep.
        crawl = "flinch" in case["track"]
        yaw, distance, height, pitch, shift = {
            "gameplay": (
                90,
                14 if "plan" in case and "death" not in case else 9,
                0,
                -6,
                -1.2,
            ),
            "close": (130, 2.85, 0, -23 if crawl else -12, -0.45),
            "difficult": (220, 3.2, -1.16, -2 if crawl else 8, -0.75),
        }[view]
        origin = -4.0, 2.0
    a = math.radians(yaw)
    x = origin[0] + math.sin(a) * distance - shift * math.cos(a)
    z = origin[1] + math.cos(a) * distance + shift * math.sin(a)
    env = controls(
        str(270 - yaw),
        distance,
        pitch,
        case["frames"],
        ACTORS[actor],
        FC_PARADE_X=str(shift),
        FC_PARADE_GROUND="1",
        FC_SHOT_WEATHER="day,clear,sun50",
        FC_PARADE_SEQUENCE=json.dumps(case["track"], separators=(",", ":")),
    )
    env["FC_SHOT"] = f"{x},{height},{z},{yaw},{pitch}"
    if "plan" in case:
        env["FC_PARADE_PLAN"] = case["plan"]
    else:
        # FC_PARADE_MOVE reaches the origin on the final still. The
        # flinch bearing is relative to the *untracked* observer position.
        speed = 0.55
        hit = case["track"]["flinch"]
        dx = origin[0] + (hit + 1 - case["frames"]) / 30 * speed - x
        dz = origin[1] - z
        bearing = math.degrees(math.atan2(dz, dx)) + 180
        env.update(
            FC_SHOT_GAIT=f"{speed},0.68,0,{distance}",
            FC_PARADE_MOVE="1",
            FC_PARADE_LIMP="left",
            FC_PARADE_FLINCH=f"leg,{bearing}",
        )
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
        for key in ("step", "spike", "bend_rate", "bend", "skate"):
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


def action_marks(rows, track):
    """Mark the actual drawn stroke. An input alone cannot pass the review."""
    phases = [r["handling"] for r in rows]

    def first(key, threshold):
        for i, stage in enumerate(phases):
            if stage[key] >= threshold:
                return i
        raise ValueError(f"Missing drawn {key} at {threshold}")

    marks = {"ready": len(rows) - 4}
    if "fire" in track:
        i = marks["fire"] = track["fire"][0]
        if not (
            rows[i]["input"]["shot"]
            and rows[i]["input"]["ammo"] == rows[i - 1]["input"]["ammo"] - 1
        ):
            raise ValueError("Missing action shot")
    if "reload" in track:
        i = marks["reload"] = track["reload"]
        if not (
            (rows[i]["input"]["ammo"] == 0) == (track["action"] == "magazine")
            and rows[i]["input"]["reload"] > 1.4
            and rows[-1]["input"]["reload"] == 0
            and rows[-1]["input"]["ammo"] > rows[i]["input"]["ammo"]
        ):
            raise ValueError("Incomplete magazine exchange")
        # kit_actions.rs drop, take, clear and seat thresholds.
        marks.update(
            drop=first("reload", 0.32),
            draw=first("reload", 0.45),
            clear=first("reload", 0.565),
            seat=first("reload", 0.77),
        )
    elif track["action"] == "bolt":
        marks.update(
            lift=first("bolt", 0.17),
            back=first("bolt", 0.30),
            home=first("bolt", 0.58),
            lock=first("bolt", 0.70),
        )
    else:
        draw, wind, trigger = track["grenade"]
        reach = first("through", 0.34)
        if reach <= trigger or not all(h["held"] for h in phases[trigger - 1 : reach]):
            raise ValueError("Missing grenade before forward reach")
        if any(h["held"] for h in phases[reach:]):
            raise ValueError("Grenade still held after forward reach")
        marks.update(
            draw=draw,
            wind=wind,
            cocked=first("charge", 0.95),
            trigger=trigger,
            release=reach,
            reach=reach,
            recover=first("through", 0.59),
        )
    if any(phases[-1].values()):
        raise ValueError("Unfinished weapon action")
    return marks


def verify(rows, case):
    if len(rows) != case["frames"] or any(
        not r["post"] or r["fps"] != 30 or r["frame"] != r["pose_frame"] for r in rows
    ):
        raise ValueError("Missing or mistimed skeletal sample")
    if any(b["tick"] - a["tick"] not in (2, 3) for a, b in itertools.pairwise(rows)):
        raise ValueError("Discontinuous fixed clock")
    if "terrain" in case:
        x, y, z = zip(*(r["input"]["feet"] for r in rows), strict=True)
        if min(max(x) - min(x), max(z) - min(z)) < 1 or max(y) - min(y) < 0.25:
            raise ValueError("Missing diagonal traverse or ground height change")
        if (
            case["terrain"] == "stairs"
            and max(b - a for a, b in itertools.pairwise(y)) < 0.1
        ):
            raise ValueError("No stair riser crossed")
    if "death" in case:
        i = case["death"]
        if not (
            rows[i - 1]["alive"]
            and rows[i]["metrics"]["stages"]
            and all(not r["alive"] for r in rows[i:])
        ):
            raise ValueError("Missing live-to-physics handoff")
    if "action" in case["track"]:
        return action_marks(rows, case["track"])
    elif "fire" in case["track"]:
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

    if case is ADVERSARIAL["movement"]:

        def speed(i):
            return math.hypot(*rows[i]["input"]["speed"])

        if not (
            speed(9) > 0
            and speed(14) < 0.05
            and speed(41) > 3
            and speed(46) < 0.05
            and speed(55) > 3
            and speed(85) > 3
            and rows[90]["input"]["yaw"] - rows[61]["input"]["yaw"] > 1.3
            and rows[90]["input"]["speed"][2] < -2
            and rows[110]["input"]["speed"][2] > 2
        ):
            raise ValueError("Movement did not cancel, restart, curve and reverse")
    if case is ADVERSARIAL["weapon"] and not (
        rows[30]["input"]["pitch"] > 0.95
        and rows[68]["input"]["pitch"] < -0.85
        and sum(r["input"]["shot"] for r in rows) >= 5
        and rows[164]["input"]["reload"] > 0
        and rows[165]["input"]["reload"] == 0
        and rows[165]["input"]["glasses"]
        and not rows[190]["input"]["glasses"]
    ):
        raise ValueError("Missing vertical sweep, burst or interrupted reload")
    if case is ADVERSARIAL["crawl"]:
        hits = [r for r in rows if r["input"]["flinch"] is not None]
        if not (
            hits
            and abs(hits[0]["index"] - 31) <= 1
            and all(r["input"]["limp"] and r["input"]["height"] < 0.7 for r in rows)
            and rows[-1]["input"]["feet"][0] - rows[0]["input"]["feet"][0] > 1.6
        ):
            raise ValueError("Missing wound or crawl")


def export(raw, case, actor, folder):
    tracks = load(raw, 0, ROOT / "assets/kit/torso.glb")
    [key] = tracks
    if key != ACTORS[actor] + 1:
        raise ValueError(f"Unexpected actor {key}")
    rows = tracks[key]
    analyze(rows)
    drawn = verify(rows, case)
    steps = case["steps"]
    marks = {**steps, **case.get("marks", {}), **(drawn or {})}
    # Case windows include the lead-in. Label the actual input edges.
    if case is ADVERSARIAL["movement"]:
        marks.update({"start-cancel": 8, "stop-restart": 42})
    if case is ADVERSARIAL["weapon"]:
        marks.update({"vertical-aim": 10, "interruption": 165})
        del marks["switch"]
    if case is ADVERSARIAL["crawl"]:
        marks["hit"] = next(
            r["index"] for r in rows if r["input"]["flinch"] is not None
        )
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
    report = {"events": marks, "windows": steps, "worst": peaks(rows), "steps": {}}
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


def compare_variants(folder):
    """Align the three variants by index only after checking their inputs."""
    inputs = json.loads((folder / "manifest.json").read_text())["inputs"]
    sets = {}
    for name in inputs:
        *prefix, actor, view = name.split("-")
        group = "-".join([*prefix, view])
        sets.setdefault(group, {})[actor] = name

    page = [
        """<!doctype html><meta charset="utf-8"><title>First Contact · Motion review</title>
<style>body{background:#121820;color:#f4f4f4;font:16px system-ui;margin:3vw}
h2{margin-top:2em}a{color:#8edfc7}video{width:100%}nav{display:flex;gap:12px}
section{display:grid;grid-template-columns:repeat(3,1fr);margin:1em 0;gap:8px}
small{display:block;color:#b1bfce;margin:5px 0}</style><h1>Motion review</h1>
<p>Camera and controls match within each row. Peak measurements link to a take and frame in
<a href="worst.json">worst.json</a>. See <a href="manifest.json">capture inputs</a>.</p>"""
    ]
    for group, names in sets.items():
        page.append(f"<h2>{group.replace('-', ' · ').title()}</h2>")
        page.append("<section>")
        for actor in ACTORS:
            if actor in names:
                name = names[actor]
                page.append(
                    f"<div><strong>{actor.title()}</strong><small>30 fps · 1440p</small>"
                    f'<a href="{name}/take.mp4">Take</a> · <a href="{name}/events.jpg">Events</a> · '
                    f'<a href="{name}/trace.jsonl">Trace</a> · <a href="{name}/measurements.json">Peaks</a></div>'
                )
        page.append("</section>")
        if names.keys() != ACTORS.keys():
            continue
        tracks = []
        cmd = ["ffmpeg", "-v", "error", "-nostdin"]
        for actor in ACTORS:
            take = folder / names[actor]
            cmd.extend(["-threads", "2", "-i", take / "take.mp4"])
            with (take / "trace.jsonl").open() as source:
                tracks.append(
                    [
                        (r["frame"], r["tick"], r["camera"], r["input"])
                        for r in map(json.loads, source)
                    ]
                )
        if not tracks[0] == tracks[1] == tracks[2]:
            raise ValueError(f"Unmatched clock, camera or controls for {group}")
        movie = f"{group}.mp4"
        filters = ";".join(f"[{i}:v]scale=768:432[v{i}]" for i in range(3))
        sp.run(
            [
                *cmd,
                "-filter_complex",
                filters + ";[v0][v1][v2]hstack=inputs=3",
                "-an",
                "-c:v",
                "libx264",
                "-threads",
                "6",
                "-crf",
                "17",
                "-preset",
                "veryfast",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
                folder / movie,
            ],
            check=True,
        )
        page.append(
            f'<video src="{movie}" controls muted playsinline preload="metadata"></video>'
        )
    (folder / "index.html").write_text("\n".join(page))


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
    parser.add_argument(
        "--adversarial",
        action="store_true",
        help="Row 8.13 grouped movement, weapon and crawl cases",
    )
    parser.add_argument(
        "--actions", action="store_true", help="Row 4.4 remote weapon actions"
    )
    parser.add_argument("--action", choices=ACTIONS, action="append")
    parser.add_argument("--group", choices=ADVERSARIAL, action="append")
    parser.add_argument("--view", choices=[*VIEWS, "difficult"], action="append")
    parser.add_argument(
        "--agreement",
        action="store_true",
        help="Include skin, capsules and solve stages",
    )
    parser.add_argument(
        "--terrain", action="store_true", help="Diagonal bank and stair reviews"
    )
    args = parser.parse_args()
    groups = {"": JUDGE}
    views = list(VIEWS)
    if args.actions or args.action:
        if args.adversarial or args.group or args.terrain:
            parser.error("Choose actions, terrain or adversarial")
        groups = {k: ACTIONS[k] for k in args.action or ACTIONS}
    elif args.terrain:
        if args.adversarial or args.group:
            parser.error("Choose terrain or adversarial")
        groups = {name: terrain_case(name) for name in TERRAIN}
        views = ["side"]
    elif args.adversarial:
        groups = {k: ADVERSARIAL[k] for k in args.group or ADVERSARIAL}
        views = ["gameplay", "close", "difficult"]
    elif args.group:
        parser.error("--group requires --adversarial")
    if args.view and set(args.view) - set(views):
        parser.error(f"Choose from {views} for this set")
    settings()
    binary = ROOT / "target/release/first-contact"
    game = sp.check_output(["scripts/background-app.sh", binary], text=True).strip()
    record(
        args.out, game, groups, args.actor or ACTORS, args.view or views, args.agreement
    )


def record(out, game, groups, actors, views, agreement=False):
    """Reuse the same app bundle for every take in a judge set."""
    cfg = settings()
    with Path(game).open("rb") as f:
        digest = hashlib.file_digest(f, "sha256").hexdigest()
    out.mkdir(parents=True)
    manifest = {"commit": revision("HEAD"), "binary": digest, "inputs": {}}
    # One GPU slot at a time. Overlap encoding with the next capture,
    # keeping at most two sets of raw images on disk.
    with ThreadPoolExecutor(max_workers=1) as pool:
        pending = None
        for (prefix, case), actor, view in itertools.product(
            groups.items(), actors, views
        ):
            name = "-".join(filter(None, [prefix, actor, view]))
            folder = out / name
            folder.mkdir()
            env = inputs(case, actor, view)
            if agreement:
                env["FC_TRACE_AGREEMENT"] = "1"
            map_slug = TERRAIN[prefix][0] if "terrain" in case else "range"
            manifest.setdefault("maps", {})[name] = map_slug
            manifest["inputs"][name] = env
            (out / "manifest.json").write_text(json.dumps(manifest, indent=2))
            print(f"Recording {name}", flush=True)
            scratch = tempfile.TemporaryDirectory(dir=ROOT / "tmp")
            raw = Path(scratch.name) / name
            try:
                capture(raw, ROOT, game, cfg, env, map_slug)
                (raw / "game.log").replace(folder / "game.log")
                if pending:
                    pending.result()
                pending = pool.submit(finish, scratch, raw, case, actor, folder)
            except BaseException:
                scratch.cleanup()
                raise
        if pending:
            pending.result()
    summarize(out)
    compare_variants(out)


if __name__ == "__main__":
    main()
