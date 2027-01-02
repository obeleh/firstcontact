"""Walk cycle metrics: pelvis roll/yaw/tilt, lateral shift, bob, knee flex, clearance, arm swing."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *

N = ["Bip01", "Bip01 Pelvis", "Bip01 Spine", "Bip01 L Thigh", "Bip01 R Thigh", "Bip01 L Calf", "Bip01 R Calf", "Bip01 L Foot", "Bip01 R Foot",
     "Bip01 L Toe0", "Bip01 R Toe0", "Bip01 L Toe0Nub", "Bip01 R Toe0Nub", "Bip01 Spine2", "Bip01 Neck", "Bip01 Head", "Bip01 LEye", "Bip01 REye",
     "Bip01 L UpperArm", "Bip01 R UpperArm", "Bip01 L Forearm", "Bip01 R Forearm", "Bip01 L Hand", "Bip01 R Hand", "Bip01 L Clavicle", "Bip01 R Clavicle"]


def ang(v, w):
    d = sum(a * b for a, b in zip(v, w)) / (math.sqrt(sum(a * a for a in v)) * math.sqrt(sum(b * b for b in w)))
    return math.degrees(math.acos(max(-1, min(1, d))))


path = sys.argv[1]
s, fr = sample(path, N)
n = len(fr)
P = lambda i, nm: pos(fr[i][nm])
# travel direction
a, b = P(0, "Bip01 Pelvis"), P(n - 1, "Bip01 Pelvis")
dx, dz = b[0] - a[0], b[2] - a[2]
dist = math.hypot(dx, dz)
fwd = (dx / dist, dz / dist); left = (fwd[1], -fwd[0])
dur = (n - 1) / FPS
speed = dist / dur
print("%s: %.2fs, %d frames, travel %.1f cm, speed %.2f m/s" % (path.split("/")[-1], dur, n, dist, speed / 100))
# the Bip01 root carries the xy travel?  pelvis relative to straight-line progression
def lat(p):
    return (p[0] - a[0]) * left[0] + (p[2] - a[2]) * left[1]
def fw(p):
    return (p[0] - a[0]) * fwd[0] + (p[2] - a[2]) * fwd[1]
ground = min(min(P(i, "Bip01 L Toe0")[1], P(i, "Bip01 R Toe0")[1]) for i in range(n))
pl = [lat(P(i, "Bip01 Pelvis")) for i in range(n)]
ph = [P(i, "Bip01 Pelvis")[1] for i in range(n)]
prog = [fw(P(i, "Bip01 Pelvis")) - speed * i / FPS for i in range(n)]
roll, yaw, tilt = [], [], []
for i in range(n):
    d = sub(P(i, "Bip01 L Thigh"), P(i, "Bip01 R Thigh"))
    roll.append(math.degrees(math.atan2(d[1], math.hypot(d[0], d[2]))))
    yaw.append(yaw_of(facing(P(i, "Bip01 L Thigh"), P(i, "Bip01 R Thigh"))) - yaw_of((fwd[0], 0, fwd[1])))
    sp = sub(P(i, "Bip01 Spine"), P(i, "Bip01 Pelvis"))
chy = [yaw_of(facing(P(i, "Bip01 L UpperArm"), P(i, "Bip01 R UpperArm"))) - yaw_of((fwd[0], 0, fwd[1])) for i in range(n)]
hy = [yaw_of(facing(P(i, "Bip01 LEye"), P(i, "Bip01 REye"))) - yaw_of((fwd[0], 0, fwd[1])) for i in range(n)]
shr = []
for i in range(n):
    d = sub(P(i, "Bip01 L UpperArm"), P(i, "Bip01 R UpperArm"))
    shr.append(math.degrees(math.atan2(d[1], math.hypot(d[0], d[2]))))
hh = [P(i, "Bip01 Head")[1] for i in range(n)]
hl = [lat(P(i, "Bip01 Head")) for i in range(n)]
for lab, arr in (("pelvis lateral shift cm", pl), ("pelvis height cm", ph), ("pelvis fore-aft surge cm", prog),
                 ("pelvis roll (obliquity) deg", roll), ("pelvis yaw deg", yaw), ("chest yaw deg", chy), ("shoulder roll deg", shr),
                 ("head yaw deg", hy), ("head height cm", hh), ("head lateral cm", hl)):
    mn, mx, m, r = stats(arr)
    print("  %-28s range %5.1f (%+.1f..%+.1f) per %s" % (lab, r, mn, mx, ["%.2fs" % p[0] for p in dominant_period(arr, lo=0.3, hi=3)][:2]))
# foot contacts
print("  foot events:")
for side in "LR":
    hs = []
    for i in range(1, n - 1):
        v = [math.hypot(P(k, "Bip01 %s Foot" % side)[0] - P(k - 1, "Bip01 %s Foot" % side)[0], P(k, "Bip01 %s Foot" % side)[2] - P(k - 1, "Bip01 %s Foot" % side)[2]) * FPS for k in (i, i + 1)]
    ah = [P(i, "Bip01 %s Foot" % side)[1] - ground for i in range(n)]
    th = [P(i, "Bip01 %s Toe0Nub" % side)[1] - ground for i in range(n)]
    tb = [P(i, "Bip01 %s Toe0" % side)[1] - ground for i in range(n)]
    kn = [180 - ang(sub(P(i, "Bip01 %s Thigh" % side), P(i, "Bip01 %s Calf" % side)), sub(P(i, "Bip01 %s Foot" % side), P(i, "Bip01 %s Calf" % side))) for i in range(n)]
    hipf = []
    for i in range(n):
        th_ = sub(P(i, "Bip01 %s Calf" % side), P(i, "Bip01 %s Thigh" % side))
        hipf.append(math.degrees(math.atan2(th_[0] * fwd[0] + th_[2] * fwd[1], -th_[1])))
    flat = [lat(P(i, "Bip01 %s Foot" % side)) for i in range(n)]
    print("   %s ankle height %.1f..%.1f, ball(Toe0) lift max %.1f, toe tip min/max %.1f/%.1f cm; knee flex %.0f..%.0f deg; hip flex %+.0f..%+.0f; foot lateral %.1f..%.1f" % (
        side, min(ah), max(ah), max(tb) - min(tb), min(th), max(th), min(kn), max(kn), min(hipf), max(hipf), min(flat), max(flat)))
    # knee flex at the frame of peak ankle height (swing) and min toe clearance during mid-swing
    i_sw = max(range(n), key=lambda i: kn[i])
    print("     peak knee flex %.0f at t=%.2f; ankle height there %.1f cm" % (kn[i_sw], i_sw / FPS, ah[i_sw]))
# arm swing
for side in "LR":
    hf = [fw(P(i, "Bip01 %s Hand" % side)) - fw(P(i, "Bip01 Pelvis")) for i in range(n)]
    hlat = [lat(P(i, "Bip01 %s Hand" % side)) - lat(P(i, "Bip01 Pelvis")) for i in range(n)]
    ua = []
    el = []
    for i in range(n):
        u = sub(P(i, "Bip01 %s Forearm" % side), P(i, "Bip01 %s UpperArm" % side))
        ua.append(math.degrees(math.atan2(u[0] * fwd[0] + u[2] * fwd[1], -u[1])))
        el.append(180 - ang(sub(P(i, "Bip01 %s UpperArm" % side), P(i, "Bip01 %s Forearm" % side)), sub(P(i, "Bip01 %s Hand" % side), P(i, "Bip01 %s Forearm" % side))))
    print("  %s hand fore-aft rel pelvis %.1f..%.1f (%.1f cm); upper-arm swing %+.0f..%+.0f deg; elbow flex %.0f..%.0f deg; hand lateral %.1f..%.1f" % (
        side, min(hf), max(hf), max(hf) - min(hf), min(ua), max(ua), min(el), max(el), min(hlat), max(hlat)))
# phase: pelvis roll / lateral vs left foot contact
lh = [P(i, "Bip01 L Foot")[1] for i in range(n)]
print("  t   Lank Rank  pelLat pelH  roll   yaw  chestyaw")
for i in range(0, n, 2):
    print("  %.2f %4.1f %4.1f %6.1f %5.1f %5.1f %5.1f %5.1f" % (i / FPS, P(i, "Bip01 L Foot")[1] - ground, P(i, "Bip01 R Foot")[1] - ground, pl[i], ph[i], roll[i], yaw[i], chy[i]))
