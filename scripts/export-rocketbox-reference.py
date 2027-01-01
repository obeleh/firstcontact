"""Export Microsoft Rocketbox (MIT) motion as First Contact reference fixtures.

Reads the upstream `.max.fbx` clips with our own FBX reader (scripts/rocketbox_fbx.py,
no Blender) and writes, into tests/fixtures/rocketbox/:

- curves.json: measured curves and events for the turn, walk and idle fits;
- trajectories.json: joint paths for the stick-figure ghost of FC_PARADE_REFERENCE.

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
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "tests", "fixtures", "rocketbox")

TURNS = [f"m_turn_{side}_{angle}" for angle in (60, 90, 180) for side in ("left", "right")]
# m_walk_neutral_03 is a copy of m_walk_neutral.
WALKS = ["m_walk_neutral", "m_walk_neutral_01", "m_walk_neutral_02"]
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
                    "foot": side,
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
    taken = steps(clip)
    for step in taken:
        i, j = step.pop("_span")
        support = "right" if step["foot"] == "left" else "left"
        ankle = clip.at(i, f"{support}_ankle")
        toward = (ankle[0] - pel[i][0], ankle[2] - pel[i][2])
        length = math.hypot(*toward) or 1.0
        toward = (toward[0] / length, toward[1] / length)
        step["pelvis_shift_m"] = r3(max((pel[k][0] - pel[i][0]) * toward[0] + (pel[k][2] - pel[i][2]) * toward[1]
                                        for k in range(i, j + 1)))
        step["pelvis_dip_m"] = r3(pel[i][1] - min(pel[k][1] for k in range(i, j + 1)))
    lead = [(h - h0) - (p - p0) for h, h0, p, p0 in zip(head, [head[0]] * clip.n, pelvis, [pelvis[0]] * clip.n)]
    peak = max(lead, key=abs)
    return {
        "clip": name,
        "angle_deg": r1(pelvis[-1] - pelvis[0]),
        "duration_s": r3(clip.duration()),
        "steps": taken,
        "t50_s": {k: r3(t_at(v, 0.5)) for k, v in (("head", head), ("chest", chest), ("pelvis", pelvis),
                                                     ("left_foot", feet["left"]), ("right_foot", feet["right"]))},
        "peak_head_lead_deg": r1(peak),
        "curves": {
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
        },
    }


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
    return {
        "clip": name,
        "duration_s": r3(clip.duration()),
        "speed_m_s": r3(dist / clip.duration()),
        "pelvis_roll_range_deg": r1(max(roll) - min(roll)),
        "pelvis_shift_range_m": r3(max(shift) - min(shift)),
        "pelvis_bob_m": r3(max(p[1] for p in pel) - min(p[1] for p in pel)),
        "curves": {
            "pelvis_roll_deg": [r1(r) for r in roll],
            "pelvis_shift_m": [r3(s - shift[0]) for s in shift],
            "pelvis_height_m": [r3(p[1]) for p in pel],
            "left_ankle_lift_m": lift(clip, "left_ankle"),
            "right_ankle_lift_m": lift(clip, "right_ankle"),
        },
    }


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
    return {
        "clip": name,
        "class": kind,
        "duration_s": r3(clip.duration()),
        "weight_shift_range_m": r3(max(shift) - min(shift)),
        "head_yaw_range_deg": r1(max(head) - min(head)),
        "pelvis_yaw_range_deg": r1(max(pelvis) - min(pelvis)),
        "glances": events,
        "curves_fps": 10,
        "curves": {
            "pelvis_shift_m": [r3(shift[i]) for i in keep],
            "pelvis_height_m": [r3(pel[i][1]) for i in keep],
            "pelvis_yaw_deg": [r1(pelvis[i] - pelvis[0]) for i in keep],
            "head_yaw_deg": [r1(head[i] - head[0]) for i in keep],
        },
    }


def find(dirs, name):
    for d in dirs:
        p = os.path.join(d, name + ".max.fbx")
        if os.path.exists(p):
            return p
    raise SystemExit(f"missing {name}.max.fbx in {dirs}")


def main():
    dirs = sys.argv[1:]
    cache = {}

    def clip(name):
        if name not in cache:
            cache[name] = Clip(find(dirs, name))
        return cache[name]

    curves = {
        "source": "Microsoft Rocketbox animations (MIT), see LICENSE-ROCKETBOX.md",
        "frame": "metres, degrees, seconds; Y up; the figure faces -Z at the start with its left at -X; "
                 "yaw, pelvis_shift and pelvis_roll (left hip up) are positive to the left",
        "fps": FPS,
        "definitions": {
            "steps": "swing phases: the ankle moves over 0.1 m/s or the foot turns over 20 deg/s; "
                     "shuffles under 3 cm and 15 deg are left out",
            "ankle_lift_m, ball_lift_m": "highest point in the swing above where the swing started",
            "pelvis_shift_m": "furthest the pelvis moves toward the support ankle during the swing",
            "pelvis_dip_m": "lowest the pelvis drops during the swing, from where it was at the swing start",
            "t50_s": "time each segment reaches half its total yaw",
            "head yaw": "the line from the head joint to the nose bone; chest yaw: across the shoulders; "
                        "pelvis yaw: across the hips; foot yaw: ankle to ball",
            "peak_head_lead_deg": "largest head yaw ahead of the pelvis yaw, both from the start",
            "walks": "each clip is one gait cycle; root-motion export stripped most lateral pelvis sway",
            "glances": "head-yaw events: start above 15 deg/s, last while over 5 deg/s, at least 4 deg",
            "idle classes": "from tmp/rocketbox-techniques.md (calm, scanning, fidget, restless)",
        },
        "turns": [turn(t, clip(t)) for t in TURNS],
        "walks": [walk(w, clip(w)) for w in WALKS],
        "idles": [idle(i, k, clip(i)) for i, k in IDLES.items()],
    }
    names = [n for n, _ in JOINTS]
    index = {n: k for k, n in enumerate(names)}
    ghosts = []
    for name, fps in GHOST.items():
        c = clip(name)
        every = int(round(FPS / fps))
        frames = []
        for i in range(0, c.n, every):
            frames.append([round(v * 1000) for n in names for v in c.at(i, n)])
        ghosts.append({"clip": name, "fps": fps, "frames": frames})
    trajectories = {
        "source": "Microsoft Rocketbox animations (MIT), see LICENSE-ROCKETBOX.md",
        "frame": "millimetres; Y up; the figure faces -Z at the start with its left at -X; "
                 "each frame lists every joint's x, y, z in joint order",
        "joints": names,
        "bones": [[index[a], index[b]] for a, b in BONES],
        "clips": ghosts,
    }
    os.makedirs(OUT, exist_ok=True)
    with open(os.path.join(OUT, "curves.json"), "w") as f:
        json.dump(curves, f, separators=(",", ":"))
        f.write("\n")
    with open(os.path.join(OUT, "trajectories.json"), "w") as f:
        json.dump(trajectories, f, separators=(",", ":"))
        f.write("\n")


if __name__ == "__main__":
    main()
