"""Summarise Rocketbox idle clips: weight shift, sway, head motion, arm rest, stance."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *

N = ["Bip01", "Bip01 Pelvis", "Bip01 L Thigh", "Bip01 R Thigh", "Bip01 Spine2", "Bip01 L UpperArm", "Bip01 R UpperArm",
     "Bip01 L Clavicle", "Bip01 R Clavicle", "Bip01 Neck", "Bip01 Head", "Bip01 HeadNub", "Bip01 LEye", "Bip01 REye",
     "Bip01 L Foot", "Bip01 R Foot", "Bip01 L Toe0", "Bip01 R Toe0", "Bip01 L Hand", "Bip01 R Hand",
     "Bip01 L Forearm", "Bip01 R Forearm", "Bip01 L Calf", "Bip01 R Calf"]


def ang(v, w):
    d = sum(a * b for a, b in zip(v, w)) / (math.sqrt(sum(a * a for a in v)) * math.sqrt(sum(b * b for b in w)))
    return math.degrees(math.acos(max(-1, min(1, d))))


for path in sys.argv[1:]:
    s, fr = sample(path, N)
    n = len(fr)
    P = lambda i, nm: pos(fr[i][nm])
    # reference frame: mean stance (feet midpoint) and mean pelvis facing
    pel_yaw = unwrap([yaw_of(facing(P(i, "Bip01 L Thigh"), P(i, "Bip01 R Thigh"))) for i in range(n)])
    y0 = math.radians(sum(pel_yaw) / n)
    fwd = (math.sin(y0), math.cos(y0)); left = (math.cos(y0), -math.sin(y0))
    mid = [tuple((P(i, "Bip01 L Foot")[k] + P(i, "Bip01 R Foot")[k]) / 2 for k in range(3)) for i in range(n)]
    loc = lambda i, nm: (lambda d: (d[0] * left[0] + d[2] * left[1], d[1], d[0] * fwd[0] + d[2] * fwd[1]))(sub(P(i, nm), mid[0]))
    pl = [loc(i, "Bip01 Pelvis") for i in range(n)]
    hd = [loc(i, "Bip01 Head") for i in range(n)]
    ch = [loc(i, "Bip01 Neck") for i in range(n)]
    head_yaw = unwrap([yaw_of(facing(P(i, "Bip01 LEye"), P(i, "Bip01 REye"))) for i in range(n)])
    chest_yaw = unwrap([yaw_of(facing(P(i, "Bip01 L UpperArm"), P(i, "Bip01 R UpperArm"))) for i in range(n)])
    def pitch_roll(i):
        up = sub(P(i, "Bip01 HeadNub"), P(i, "Bip01 Head"))
        u = (up[0] * left[0] + up[2] * left[1], up[1], up[0] * fwd[0] + up[2] * fwd[1])
        return math.degrees(math.atan2(u[2], u[1])), math.degrees(math.atan2(u[0], u[1]))
    hp = [pitch_roll(i) for i in range(n)]
    pel_roll = []
    for i in range(n):
        d = sub(P(i, "Bip01 L Thigh"), P(i, "Bip01 R Thigh"))
        pel_roll.append(math.degrees(math.atan2(d[1], math.hypot(d[0], d[2]))))
    # foot steps in idle
    steps = 0
    for side in "LR":
        mv = False
        for i in range(1, n):
            a, b = P(i - 1, "Bip01 %s Foot" % side), P(i, "Bip01 %s Foot" % side)
            sp = math.hypot(b[0] - a[0], b[2] - a[2]) * FPS
            if sp > 15 and not mv:
                steps += 1
            mv = sp > 15
    # weight share proxy: pelvis lateral relative to feet midpoint, normalised by half stance width
    w = [math.hypot(P(i, "Bip01 L Foot")[0] - P(i, "Bip01 R Foot")[0], P(i, "Bip01 L Foot")[2] - P(i, "Bip01 R Foot")[2]) for i in range(n)]
    lat = [pl[i][0] - (lambda m: (m[0] - mid[0][0]) * left[0] + (m[2] - mid[0][2]) * left[1])(mid[i]) for i in range(n)]
    def arm(side):
        h = [loc(i, "Bip01 %s Hand" % side) for i in range(n)]
        # hand relative to pelvis
        r = [(h[i][0] - pl[i][0], h[i][1] - pl[i][1], h[i][2] - pl[i][2]) for i in range(n)]
        m = tuple(sum(x[k] for x in r) / n for k in range(3))
        rng = max(math.dist(x, m) for x in r)
        # elbow flexion
        el = [180 - ang(sub(P(i, "Bip01 %s UpperArm" % side), P(i, "Bip01 %s Forearm" % side)),
                        sub(P(i, "Bip01 %s Hand" % side), P(i, "Bip01 %s Forearm" % side))) for i in range(n)]
        return m, rng, sum(el) / n, max(el) - min(el)
    knee = {}
    for side in "LR":
        kk = [180 - ang(sub(P(i, "Bip01 %s Thigh" % side), P(i, "Bip01 %s Calf" % side)), sub(P(i, "Bip01 %s Foot" % side), P(i, "Bip01 %s Calf" % side))) for i in range(n)]
        knee[side] = (min(kk), max(kk))
    toe = {}
    for side in "LR":
        toe[side] = yaw_of(sub(P(0, "Bip01 %s Toe0" % side), P(0, "Bip01 %s Foot" % side))) - math.degrees(y0)
    name = path.split("/")[-1].replace(".max.fbx", "")
    print("=== %s  %.1fs (%d fr)  foot steps %d" % (name, (n - 1) / FPS, n, steps))
    print("  stance width %.1f-%.1f cm; toe-out L %+.0f R %+.0f deg; knee flex L %.0f-%.0f R %.0f-%.0f" % (
        min(w), max(w), toe["L"], toe["R"], knee["L"][0], knee["L"][1], knee["R"][0], knee["R"][1]))
    for lab, arr in (("pelvis lat (weight shift)", [p[0] for p in pl]), ("pelvis lat vs feet mid", lat), ("pelvis fwd", [p[2] for p in pl]),
                     ("pelvis height", [p[1] for p in pl]), ("pelvis roll deg", pel_roll), ("pelvis yaw deg", pel_yaw),
                     ("neck lat", [p[0] for p in ch]), ("neck fwd", [p[2] for p in ch]), ("chest yaw-pelvis", [chest_yaw[i] - pel_yaw[i] for i in range(n)]),
                     ("head lat", [p[0] for p in hd]), ("head fwd", [p[2] for p in hd]),
                     ("head yaw-chest", [head_yaw[i] - chest_yaw[i] for i in range(n)]), ("head pitch", [x[0] for x in hp]), ("head roll", [x[1] for x in hp])):
        mn, mx, m, r = stats(arr)
        per = dominant_period(arr)
        print("  %-26s mean %+7.1f range %5.1f [%+.1f..%+.1f] period %s" % (lab, m, r, mn, mx, ", ".join("%.1fs(%.2f)" % p for p in per[:2]) or "-"))
    for side in "LR":
        m, rng, el, elr = arm(side)
        print("  %s hand rel pelvis (lat,up,fwd) %+.0f %+.0f %+.0f cm, wander %.1f cm, elbow flex %.0f deg (+-%.0f)" % (side, m[0], m[1], m[2], rng, el, elr / 2))
