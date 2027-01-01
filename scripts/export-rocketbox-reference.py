"""Export Microsoft Rocketbox (MIT) motion into First Contact's reference motion fixtures.

Reads the upstream `.max.fbx` clips with our own FBX reader (scripts/rocketbox_fbx.py,
no Blender), maps the Biped bones to our joint names once (JOINTS) and writes, into
tests/fixtures/motion/:

- reference.json: measured curves, scalars and events for the turn, walk and idle fits;
- paths.json: joint paths for the stick-figure ghost of FC_PARADE_REFERENCE.

Neither file is Rocketbox-specific: each lists its sources, and each clip names its source and the
body it was measured on. This script replaces only the Rocketbox clips, so other sources can
be added by their own exporters.

Only numbers and motion leave the clips, never meshes or textures. Everything is in
First Contact's frame: metres, degrees and seconds, Y up, the figure facing -Z at the
start of the clip, its left at -X. Yaw is positive to the left, as `Player::yaw`.

The clips are untrusted input; run with `python3 -I`:

    python3 -I scripts/export-rocketbox-reference.py <dir with the .max.fbx clips>...
"""
import json
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import rocketbox_fbx as F  # noqa: E402

FPS = 30.0
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "tests", "fixtures", "motion")
SCHEMA = 1
SOURCE = {
    "name": "rocketbox",
    "title": "Microsoft Rocketbox animations",
    "licence": "MIT",
    "notice": "LICENSE-ROCKETBOX.md",
    "url": "https://github.com/microsoft/Microsoft-Rocketbox",
    "skeleton": "3ds Max Biped (80 bones), male animation rig",
    "units": "centimetres, converted to metres",
    "fps": FPS,
}
FRAME = ("metres, seconds and degrees (keys end in _m, _s, _deg); Y up; the figure faces -Z at the start "
         "with its left at -X; yaw, sideways shifts and pelvis roll (left hip up) are positive to the left")

TURNS = [f"m_turn_{side}_{angle}" for angle in (60, 90, 180) for side in ("left", "right")]
# m_walk_neutral_03 is a copy of m_walk_neutral.
WALKS = ["m_walk_neutral", "m_walk_neutral_01", "m_walk_neutral_02"]
# A walk from standing and back to standing.
TRANSITIONS = {"m_walk_start": "start", "m_walk_stop": "stop"}
# Classes from tmp/rocketbox-techniques.md (head looks, weight shift, re-steps).
IDLES = {
    "m_idle_neutral_01": "calm",
    "m_idle_neutral_02": "calm",
    "m_idle_neutral_03": "scanning",
    "m_idle_neutral_04": "scanning",
    "m_idle_neutral_05": "scanning",
    "m_idle_neutral_06": "restless",
    "m_idle_neutral_07": "fidget",
    "m_idle_neutral_08": "restless",
    "m_idle_neutral_09": "calm",
}
# Ghost clips and the rate their joint paths are kept at.
BODY = None
GHOST = {**{t: 30 for t in TURNS}, "m_walk_neutral": 30, "m_walk_start": 30, "m_walk_stop": 30,
         "m_idle_neutral_01": 10, "m_idle_neutral_06": 10}

JOINTS = [
    ("pelvis", "Bip01 Pelvis"), ("spine", "Bip01 Spine1"), ("chest", "Bip01 Spine2"), ("neck", "Bip01 Neck"),
    ("head", "Bip01 Head"), ("head_top", "Bip01 HeadNub"), ("nose", "Bip01 MNose"),
]
for _s, _b in (("left", "L"), ("right", "R")):
    JOINTS += [
        (f"{_s}_clavicle", f"Bip01 {_b} Clavicle"), (f"{_s}_shoulder", f"Bip01 {_b} UpperArm"),
        (f"{_s}_elbow", f"Bip01 {_b} Forearm"), (f"{_s}_wrist", f"Bip01 {_b} Hand"),
        (f"{_s}_knuckles", f"Bip01 {_b} Finger2"), (f"{_s}_hip", f"Bip01 {_b} Thigh"),
        (f"{_s}_knee", f"Bip01 {_b} Calf"), (f"{_s}_ankle", f"Bip01 {_b} Foot"),
        (f"{_s}_ball", f"Bip01 {_b} Toe0"), (f"{_s}_toe", f"Bip01 {_b} Toe0Nub"),
    ]
BONES = [("pelvis", "spine"), ("spine", "chest"), ("chest", "neck"), ("neck", "head"), ("head", "head_top"),
         ("head", "nose"), ("left_hip", "right_hip"), ("pelvis", "left_hip"), ("pelvis", "right_hip")]
for _s in ("left", "right"):
    BONES += [("neck", f"{_s}_clavicle"), (f"{_s}_clavicle", f"{_s}_shoulder"), (f"{_s}_shoulder", f"{_s}_elbow"),
              (f"{_s}_elbow", f"{_s}_wrist"), (f"{_s}_wrist", f"{_s}_knuckles"), (f"{_s}_hip", f"{_s}_knee"),
              (f"{_s}_knee", f"{_s}_ankle"), (f"{_s}_ankle", f"{_s}_ball"), (f"{_s}_ball", f"{_s}_toe")]
NAMES = dict(JOINTS)


class Clip:
    """A clip sampled at 30 fps in First Contact's start frame."""

    def __init__(self, path):
        scene = F.Scene(path)
        lo, hi = scene.time_range()
        self.n = int(round((hi - lo) * FPS)) + 1
        ids = {name: scene.by_name[bone] for name, bone in JOINTS}
        raw = []
        for i in range(self.n):
            cache = {}
            raw.append({name: self._pos(scene.world(mid, lo + i / FPS, cache)) for name, mid in ids.items()})
        # Start frame: the ankles' midpoint on the ground, facing the way the hips face.
        first = raw[0]
        mid = [(first["left_ankle"][k] + first["right_ankle"][k]) / 2 for k in range(3)]
        yaw0 = _yaw_rb(_facing_rb(first["left_hip"], first["right_hip"]))
        fwd, left = (math.sin(yaw0), math.cos(yaw0)), (math.cos(yaw0), -math.sin(yaw0))
        ground = min(min(f[f"{s}_{p}"][1] for s in ("left", "right") for p in ("ball", "toe")) for f in raw)

        def fc(p):
            d = (p[0] - mid[0], p[2] - mid[2])
            along, aside = d[0] * fwd[0] + d[1] * fwd[1], d[0] * left[0] + d[1] * left[1]
            return (-aside / 100, (p[1] - ground) / 100, -along / 100)

        self.frames = [{name: fc(p) for name, p in f.items()} for f in raw]

    @staticmethod
    def _pos(w):
        return (w[0][3], w[1][3], w[2][3])

    def at(self, i, name):
        return self.frames[i][name]

    def yaw(self, a, b):
        """Yaw in degrees (left positive, unwrapped) of the line from joint `a` to joint `b`."""
        return _unwrap([_yaw_fc(_sub(self.at(i, b), self.at(i, a))) for i in range(self.n)])

    def facing(self, left, right):
        return _unwrap([_yaw_fc(_facing_fc(self.at(i, left), self.at(i, right))) for i in range(self.n)])

    def duration(self):
        return (self.n - 1) / FPS


def _sub(a, b):
    return tuple(x - y for x, y in zip(a, b))


def _facing_rb(left, right):
    # Rocketbox: Y up, facing +Z with the figure's left at +X.
    lr = _sub(left, right)
    return (-lr[2], 0.0, lr[0])


def _yaw_rb(v):
    return math.atan2(v[0], v[2])


def _facing_fc(left, right):
    # Forward is the left-to-right line turned a quarter to the front, in either frame.
    lr = _sub(left, right)
    return (-lr[2], 0.0, lr[0])


def _yaw_fc(v):
    # Player::yaw: rotation about +Y that carries -Z onto v; positive turns to the left (-X).
    return math.degrees(math.atan2(-v[0], -v[2]))


def _unwrap(seq):
    out, off, prev = [], 0.0, None
    for a in seq:
        if prev is not None:
            d = a + off - prev
            if d > 180:
                off -= 360
            elif d < -180:
                off += 360
        out.append(a + off)
        prev = out[-1]
    return out


def r1(x):
    return round(x, 1)


def r3(x):
    return round(x, 3)


def rel(xs):
    return [r1(x - xs[0]) for x in xs]


def steps(clip):
    """Swing phases per foot: the ankle moves over 10 cm/s or the foot turns over 20 deg/s.
    Shuffles under 3 cm and 15 deg are dropped."""
    out = []
    for side in ("left", "right"):
        yaw = clip.yaw(f"{side}_ankle", f"{side}_ball")
        ankle = [clip.at(i, f"{side}_ankle") for i in range(clip.n)]
        ball = [clip.at(i, f"{side}_ball") for i in range(clip.n)]
        moving = []
        for i in range(1, clip.n):
            speed = math.hypot(ankle[i][0] - ankle[i - 1][0], ankle[i][2] - ankle[i - 1][2]) * FPS
            moving.append(speed > 0.1 or abs(yaw[i] - yaw[i - 1]) * FPS > 20)
        i = 0
        while i < len(moving):
            if not moving[i]:
                i += 1
                continue
            j = i
            while j < len(moving) and moving[j]:
                j += 1
            dist = math.hypot(ankle[j][0] - ankle[i][0], ankle[j][2] - ankle[i][2])
            turn = yaw[j] - yaw[i]
            if dist >= 0.03 or abs(turn) >= 15:
                out.append({
                    "side": side,
                    "start_s": r3(i / FPS),
                    "end_s": r3(j / FPS),
                    "ankle_lift_m": r3(max(a[1] for a in ankle[i:j + 1]) - ankle[i][1]),
                    "ball_lift_m": r3(max(b[1] for b in ball[i:j + 1]) - ball[i][1]),
                    "travel_m": r3(dist),
                    "yaw_deg": r1(turn),
                    "_span": (i, j),
                })
            i = j
    out.sort(key=lambda s: s["start_s"])
    return out


def supported(clip, taken):
    """The steps with the pelvis' shift toward the support ankle and its dip through each swing."""
    pel = [clip.at(i, "pelvis") for i in range(clip.n)]
    for step in taken:
        i, j = step.pop("_span")
        support = "right" if step["side"] == "left" else "left"
        ankle = clip.at(i, f"{support}_ankle")
        toward = (ankle[0] - pel[i][0], ankle[2] - pel[i][2])
        length = math.hypot(*toward) or 1.0
        toward = (toward[0] / length, toward[1] / length)
        step["pelvis_shift_m"] = r3(max((pel[k][0] - pel[i][0]) * toward[0] + (pel[k][2] - pel[i][2]) * toward[1]
                                        for k in range(i, j + 1)))
        step["pelvis_dip_m"] = r3(pel[i][1] - min(pel[k][1] for k in range(i, j + 1)))
    return taken


def t_at(curve, share):
    total = curve[-1] - curve[0]
    for i, v in enumerate(curve):
        if abs(v - curve[0]) >= abs(total) * share:
            return i / FPS
    return None


def turn(name, clip):
    pelvis = clip.facing("left_hip", "right_hip")
    chest = clip.facing("left_shoulder", "right_shoulder")
    head = clip.yaw("head", "nose")
    head = [h - head[0] + pelvis[0] for h in head]
    feet = {s: clip.yaw(f"{s}_ankle", f"{s}_ball") for s in ("left", "right")}
    pel = [clip.at(i, "pelvis") for i in range(clip.n)]
    taken = supported(clip, steps(clip))
    lead = [(h - h0) - (p - p0) for h, h0, p, p0 in zip(head, [head[0]] * clip.n, pelvis, [pelvis[0]] * clip.n)]
    peak = max(lead, key=abs)
    t50 = (("head", head), ("chest", chest), ("pelvis", pelvis), ("left_foot", feet["left"]), ("right_foot", feet["right"]))
    return record(name, "turn", clip, FPS, {
        "angle_deg": r1(pelvis[-1] - pelvis[0]),
        "peak_head_lead_deg": r1(peak),
        **{f"{k}_t50_s": r3(t_at(v, 0.5)) for k, v in t50},
    }, {
        "pelvis_yaw_deg": rel(pelvis),
        "chest_yaw_deg": rel(chest),
        "head_yaw_deg": rel(head),
        "left_foot_yaw_deg": rel(feet["left"]),
        "right_foot_yaw_deg": rel(feet["right"]),
        "left_ankle_lift_m": lift(clip, "left_ankle"),
        "right_ankle_lift_m": lift(clip, "right_ankle"),
        "pelvis_height_m": [r3(p[1] - pel[0][1]) for p in pel],
        "pelvis_x_m": [r3(p[0] - pel[0][0]) for p in pel],
        "pelvis_z_m": [r3(p[2] - pel[0][2]) for p in pel],
    }, steps=taken)


def record(name, kind, clip, fps, scalars, curves, style=None, steps=(), glances=()):
    out = {"source": SOURCE["name"], "clip": name, "kind": kind}
    if style:
        out["style"] = style
    out.update({"body": BODY, "duration_s": r3(clip.duration()), "curve_fps": fps, "scalars": scalars})
    if steps:
        out["steps"] = list(steps)
    if glances:
        out["glances"] = list(glances)
    out["curves"] = curves
    return out


def lift(clip, joint):
    ys = [clip.at(i, joint)[1] for i in range(clip.n)]
    low = min(ys)
    return [r3(y - low) for y in ys]


def walk(name, clip):
    pel = [clip.at(i, "pelvis") for i in range(clip.n)]
    dx, dz = pel[-1][0] - pel[0][0], pel[-1][2] - pel[0][2]
    dist = math.hypot(dx, dz)
    fwd = (dx / dist, dz / dist)
    roll, shift = [], []
    for i in range(clip.n):
        d = _sub(clip.at(i, "left_hip"), clip.at(i, "right_hip"))
        roll.append(math.degrees(math.atan2(d[1], math.hypot(d[0], d[2]))))
        # Offset from the straight line of travel, toward the walker's left (fz, -fx).
        off = (pel[i][0] - pel[0][0], pel[i][2] - pel[0][2])
        shift.append(off[0] * fwd[1] - off[1] * fwd[0])
    return record(name, "walk", clip, FPS, {
        "speed_m_s": r3(dist / clip.duration()),
        "pelvis_roll_range_deg": r1(max(roll) - min(roll)),
        "pelvis_shift_range_m": r3(max(shift) - min(shift)),
        "pelvis_bob_m": r3(max(p[1] for p in pel) - min(p[1] for p in pel)),
    }, {
        "pelvis_roll_deg": [r1(r) for r in roll],
        "pelvis_shift_m": [r3(x - shift[0]) for x in shift],
        "pelvis_height_m": [r3(p[1]) for p in pel],
        "left_ankle_lift_m": lift(clip, "left_ankle"),
        "right_ankle_lift_m": lift(clip, "right_ankle"),
    })


def transition(name, kind, clip):
    """A start from standing into a walk, or a stop from a walk to standing."""
    pel = [clip.at(i, "pelvis") for i in range(clip.n)]
    dx, dz = pel[-1][0] - pel[0][0], pel[-1][2] - pel[0][2]
    dist = math.hypot(dx, dz)
    fwd = (dx / dist, dz / dist)
    along = [(p[0] - pel[0][0]) * fwd[0] + (p[2] - pel[0][2]) * fwd[1] for p in pel]
    speed = [0.0] + [(along[i + 1] - along[i - 1]) * FPS / 2 for i in range(1, clip.n - 1)] + [0.0]
    speed[0], speed[-1] = speed[1], speed[-2]
    lean = []
    for i in range(clip.n):
        t = _sub(clip.at(i, "neck"), pel[i])
        lean.append(math.degrees(math.atan2(t[0] * fwd[0] + t[2] * fwd[1], t[1])))
    height = [p[1] for p in pel]
    taken = supported(clip, steps(clip))
    if kind == "start":
        peak = max(range(clip.n), key=lambda i: lean[i])
        reach = next((i for i in range(clip.n) if speed[i] >= 1.2), None)
        scalars = {
            "lean_start_deg": r1(lean[0]),
            "lean_peak_deg": r1(lean[peak]),
            "lean_peak_s": r3(peak / FPS),
            "first_step_m": taken[0]["travel_m"],
            "reach_1_2_m_s_s": r3(reach / FPS) if reach is not None else None,
            "pelvis_dip_m": r3(height[0] - min(height)),
            "pelvis_dip_s": r3(min(range(clip.n), key=lambda i: height[i]) / FPS),
        }
    else:
        braking = int(round(taken[-2]["end_s"] * FPS))
        closing = int(round(taken[-1]["end_s"] * FPS))
        still = next(i for i in range(braking, clip.n) if abs(speed[i]) < 0.05)
        low = min(range(clip.n), key=lambda i: height[i])
        settle = lean[-1]
        settled = next(i for i in range(braking, clip.n) if all(abs(v - settle) < 0.5 for v in lean[i:]))
        scalars = {
            "lean_peak_deg": r1(max(lean[:braking])),
            "braking_plant_s": r3(braking / FPS),
            "closing_plant_s": r3(closing / FPS),
            "lean_low_deg": r1(min(lean)),
            "lean_low_s": r3(min(range(clip.n), key=lambda i: lean[i]) / FPS),
            "lean_settled_deg": r1(settle),
            "lean_settled_s": r3(settled / FPS),
            "still_s": r3(still / FPS),
            "pelvis_dip_m": r3(height[-1] - height[low]),
            "pelvis_dip_s": r3(low / FPS),
        }
    return record(name, kind, clip, FPS, scalars, {
        "trunk_lean_deg": [r1(v) for v in lean],
        "pelvis_forward_m": [r3(v) for v in along],
        "pelvis_speed_m_s": [r3(v) for v in speed],
        "pelvis_height_m": [r3(v) for v in height],
        "left_ankle_lift_m": lift(clip, "left_ankle"),
        "right_ankle_lift_m": lift(clip, "right_ankle"),
    }, steps=taken)


def glances(head, rate=FPS):
    """Head-yaw events: a shift starts above 15 deg/s, runs while over 5 deg/s and counts over 4 deg."""
    n = len(head)
    vel = [0.0] + [(head[i] - head[i - 1]) * rate for i in range(1, n)]
    out = []
    i = 0
    while i < n:
        if abs(vel[i]) <= 15:
            i += 1
            continue
        j = i
        while j < n and abs(vel[j]) > 5:
            j += 1
        i0 = max(0, i - 1)
        while i0 > 0 and abs(vel[i0]) > 5:
            i0 -= 1
        amp = head[j - 1] - head[i0]
        if abs(amp) > 4:
            out.append({"start_s": r3(i0 / rate), "duration_s": r3((j - i0) / rate), "yaw_deg": r1(amp),
                        "peak_deg_s": r1(max(abs(v) for v in vel[i0:j]))})
        i = j
    return out


def idle(name, kind, clip):
    pelvis = clip.facing("left_hip", "right_hip")
    head = clip.yaw("head", "nose")
    head = [h - head[0] + pelvis[0] for h in head]
    pel = [clip.at(i, "pelvis") for i in range(clip.n)]
    shift = [pel[0][0] - p[0] for p in pel]
    events = glances(head)
    keep = range(0, clip.n, 3)
    return record(name, "idle", clip, 10, {
        "weight_shift_range_m": r3(max(shift) - min(shift)),
        "head_yaw_range_deg": r1(max(head) - min(head)),
        "pelvis_yaw_range_deg": r1(max(pelvis) - min(pelvis)),
    }, {
        "pelvis_shift_m": [r3(shift[i]) for i in keep],
        "pelvis_height_m": [r3(pel[i][1]) for i in keep],
        "pelvis_yaw_deg": [r1(pelvis[i] - pelvis[0]) for i in keep],
        "head_yaw_deg": [r1(head[i] - head[0]) for i in keep],
    }, style=kind, glances=events)


def find(dirs, name):
    for d in dirs:
        p = os.path.join(d, name + ".max.fbx")
        if os.path.exists(p):
            return p
    raise SystemExit(f"missing {name}.max.fbx in {dirs}")


def body(clip):
    """Proportions at the first frame of a standing clip, for scaling to another body."""
    at = lambda name: clip.at(0, name)
    span = lambda a, b: math.dist(at(a), at(b))
    return {
        "height_m": r3(at("head_top")[1]),
        "leg_length_m": r3((at("left_hip")[1] + at("right_hip")[1]) / 2),
        "hip_width_m": r3(span("left_hip", "right_hip")),
        "shoulder_width_m": r3(span("left_shoulder", "right_shoulder")),
    }


def merge(path, key, ours):
    """The file at `path` with this source's entries under `key` replaced by `ours`."""
    old = {}
    if os.path.exists(path):
        with open(path) as f:
            old = json.load(f)
    sources = [x for x in old.get("sources", []) if x["name"] != SOURCE["name"]] + [SOURCE]
    kept = [x for x in old.get(key, []) if x["source"] != SOURCE["name"]]
    return {"schema": SCHEMA, "frame": FRAME, "sources": sorted(sources, key=lambda x: x["name"])}, kept + ours


def pretty(value, depth=0):
    """JSON with one key per line, but number lists and small records on one line."""
    pad, inner = "  " * depth, "  " * (depth + 1)
    if isinstance(value, list) and all(isinstance(x, (int, float)) for x in value):
        return json.dumps(value, separators=(",", ":"))
    flat = json.dumps(value, separators=(", ", ": "))
    if not isinstance(value, (dict, list)) or len(flat) <= 100 or (
            isinstance(value, list) and all(not isinstance(x, (dict, list)) for x in value)):
        return flat
    if isinstance(value, list):
        return "[\n" + ",\n".join(inner + pretty(x, depth + 1) for x in value) + "\n" + pad + "]"
    return "{\n" + ",\n".join(f"{inner}{json.dumps(k)}: {pretty(v, depth + 1)}" for k, v in value.items()) + "\n" + pad + "}"


def write(path, data):
    with open(path, "w") as f:
        f.write(pretty(data) + "\n")


def main():
    global BODY
    dirs = sys.argv[1:]
    cache = {}

    def clip(name):
        if name not in cache:
            cache[name] = Clip(find(dirs, name))
        return cache[name]

    # Every Rocketbox animation drives the same male rig.
    BODY = body(clip("m_idle_neutral_01"))
    os.makedirs(OUT, exist_ok=True)
    path = os.path.join(OUT, "reference.json")
    head, clips = merge(path, "clips", [turn(t, clip(t)) for t in TURNS] + [walk(w, clip(w)) for w in WALKS]
                        + [transition(t, k, clip(t)) for t, k in TRANSITIONS.items()]
                        + [idle(i, k, clip(i)) for i, k in IDLES.items()])
    write(path, {**head, "definitions": {
        "steps": "swing phases: the ankle moves over 0.1 m/s or the foot turns over 20 deg/s; "
                 "shuffles under 3 cm and 15 deg are left out",
        "ankle_lift_m, ball_lift_m": "highest point in the swing above where the swing started",
        "pelvis_shift_m": "furthest the pelvis moves toward the support ankle during the swing",
        "pelvis_dip_m": "lowest the pelvis drops during the swing, from where it was at the swing start",
        "*_t50_s": "time the segment reaches half its total yaw",
        "yaw": "head: head joint to nose; chest: across the shoulders; pelvis: across the hips; foot: ankle to ball",
        "peak_head_lead_deg": "largest head yaw ahead of the pelvis yaw, both from the start",
        "walk": "each clip is one gait cycle; Rocketbox's root-motion export stripped most sideways pelvis sway",
        "start, stop": "a walk from standing, or to standing, along the line from the first to the last pelvis",
        "trunk_lean_deg": "the pelvis-to-neck line's tilt from vertical along the line of travel, forward positive",
        "pelvis_speed_m_s": "the pelvis' speed along the line of travel",
        "reach_1_2_m_s_s": "first time the pelvis moves at 1.2 m/s",
        "braking_plant_s, closing_plant_s": "a stop's last two steps land: the braking step, then the one closing up",
        "lean_settled_s": "from when the lean stays within 0.5 deg of its last value",
        "pelvis_dip_m (start, stop)": "the pelvis' lowest below its standing height, at the start or the end",
        "glances": "head-yaw events: start above 15 deg/s, last while over 5 deg/s, at least 4 deg",
        "style": "idle class from tmp/rocketbox-techniques.md: calm, scanning, fidget or restless",
        "body": "height is the top of the head; leg length the hip joints' height, standing",
    }, "clips": clips})

    names = [n for n, _ in JOINTS]
    index = {n: k for k, n in enumerate(names)}
    ghosts = []
    for name, fps in GHOST.items():
        c = clip(name)
        every = int(round(FPS / fps))
        frames = [[round(v * 1000) for n in names for v in c.at(i, n)] for i in range(0, c.n, every)]
        ghosts.append({"source": SOURCE["name"], "clip": name, "body": BODY, "fps": fps, "frames": frames})
    path = os.path.join(OUT, "paths.json")
    head, clips = merge(path, "clips", ghosts)
    head["frame"] = "millimetres, Y up, the figure facing -Z at the start with its left at -X; each frame " \
                    "lists every joint's x, y and z in joint order"
    write(path, {**head, "joints": names, "bones": [[index[a], index[b]] for a, b in BONES], "clips": clips})


if __name__ == "__main__":
    main()
