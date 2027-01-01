"""Frame-aligned diagnostics. Distances in mm, speeds in mm/s or degrees/s."""

import json
import math
from collections import defaultdict

from lids import aperture, calibration


def load(directory, shot, torso):
    tracks = defaultdict(list)
    model = None
    with (directory / "trace.jsonl").open() as source:
        for i, line in enumerate(source, 1):
            row = json.loads(line)
            if row["version"] != 1:
                raise ValueError(
                    f"line {i}: unsupported trace version {row['version']}"
                )
            if row["shot"] != shot:
                continue
            if row["weights"] and row["veteran"] is not None:
                if model is None:
                    model = calibration(torso)
                row["lids"] = aperture(model[row["veteran"]], row["weights"])
            tracks[row["actor"]].append(row)
    if not tracks:
        raise ValueError(f"No records for shot {shot}")
    reference = next(iter(tracks.values()))
    for actor, rows in tracks.items():
        rows.sort(key=lambda r: r["index"])
        if len(rows) != reference[0]["frames"]:
            raise ValueError(
                f"Actor {actor} has {len(rows)} of {reference[0]['frames']} frames"
            )
        for i, (row, ref) in enumerate(zip(rows, reference, strict=True)):
            frame = reference[0]["frame"] + i
            image = (
                f"shot-{shot}.png"
                if i == len(rows) - 1
                else f"shot-{shot}-{frame:04}.png"
            )
            if (
                row["index"] != i
                or row["frame"] != frame
                or row["image"] != image
                or row["frames"] != len(rows)
                or row["fps"] != reference[0]["fps"]
                or row["tick"] != ref["tick"]
                or row["fps"] <= 0
            ):
                raise ValueError(f"Broken frame sequence at actor {actor}, index {i}")
            if not (directory / image).is_file():
                raise FileNotFoundError(directory / image)
    return dict(tracks)


def angle(a, b, quaternion=False):
    cosine = sum(x * y for x, y in zip(a, b, strict=True)) / (
        math.hypot(*a) * math.hypot(*b)
    )
    cosine = min(1.0, max(-1.0, cosine))
    if quaternion:
        return 2 * math.degrees(math.acos(abs(cosine)))
    return math.degrees(math.acos(cosine))


def distances(a, b):
    if not a or not b:
        return {}
    return {k: 1000 * math.dist(a[k][0], b[k][0]) for k in a if k in b}


def contacts(row):
    # The parade stands on a level plane at the input foot height.
    result = {}
    for side, points in zip("LR", row["contacts"]["feet"], strict=True):
        if points:
            for name, point in zip(("heel", "ball", "toe"), points, strict=True):
                gap = 1000 * (point[1] - row["input"]["feet"][1])
                result[f"{name}.{side}"] = (point, gap, gap <= 5)
    res = row["contacts"]["residuals"]
    if res:
        rifle = "grip" in res
        for side, point, gap in zip(
            "LR", res["hands"], res["grip" if rifle else "barrel"], strict=True
        ):
            result[f"hand.{side}"] = (
                point,
                gap * 1000,
                gap <= (0.010 if rifle else 0.021),
            )
    return result


def events(rows):
    turning = raising = 0
    for i, row in enumerate(rows):
        if not i:
            continue
        prev = rows[i - 1]
        if not row["alive"]:
            if prev["alive"]:
                yield i, "death"
            continue
        new, old = row["input"], prev["input"]
        moving = lambda x: math.hypot(*x["speed"]) > 0.05
        if moving(new) != moving(old):
            yield i, "start" if moving(new) else "stop"
        yaw = math.remainder(new["yaw"] - old["yaw"], 2 * math.pi)
        spin = (1 if yaw > 0 else -1) if abs(yaw) * row["fps"] > math.radians(1) else 0
        if spin and spin != turning:
            yield i, "turn"
        turning = spin
        delta = row["ads"] - prev["ads"]
        if delta > 0.0001 and not raising:
            yield i, "raise"
        raising = delta > 0.0001


def analyze(rows):
    marks = defaultdict(list)
    for i, name in events(rows):
        marks[i].append(name)
    last = {}
    for i, row in enumerate(rows):
        prev = rows[i - 1] if i else None
        a, b = prev and prev["post"], row["post"]
        fps = row["fps"]
        step = distances(a, b)
        speed = {k: v * fps for k, v in step.items()}
        spin = {k: angle(a[k][1], b[k][1], True) * fps for k in step}
        # Isolated spikes stand out against linear interpolation. Also retain
        # actual steps: a lasting correction need never return to its start.
        nxt = rows[i + 1]["post"] if i + 1 < len(rows) else None
        spike = {}
        if nxt:
            for k in step.keys() & nxt.keys():
                mid = [(x + y) / 2 for x, y in zip(a[k][0], nxt[k][0], strict=True)]
                spike[k] = 1000 * math.dist(b[k][0], mid)
        stages = {}
        physics = row["physics"]
        if physics and physics["handoff"]:
            fit, projected = physics["handoff"]
            stages = {
                "fit": distances(a, fit),
                "project": distances(fit, projected),
                "impact": distances(projected, physics["pose"]),
            }
        current = contacts(row)
        slip = {}
        for k, (p, gap, down) in current.items():
            if k in last and last[k][2] and down:
                old = last[k][0]
                axes = [0, 1, 2] if k.startswith("hand") else [0, 2]
                slip[k] = 1000 * math.hypot(*(p[j] - old[j] for j in axes))
        last = current
        eyes = row["eyes"] or [None, None]
        row["metrics"] = {
            "events": marks[i],
            "step": step,
            "speed": speed,
            "spin": spin,
            "spike": spike,
            "ik": distances(row["pre"], b),
            "rewind": distances(row["rewind"], b),
            "stages": stages,
            "slip": slip,
            "contacts": {k: x[1:] for k, x in current.items()},
            "gaze": [angle(e["target"], e["direction"]) if e else None for e in eyes],
        }
