"""Head-look events, yaw distribution, clavicle motion and breathing in idle clips."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *

N = ["Bip01 Pelvis", "Bip01 L Thigh", "Bip01 R Thigh", "Bip01 Spine2", "Bip01 L UpperArm", "Bip01 R UpperArm",
     "Bip01 L Clavicle", "Bip01 R Clavicle", "Bip01 Neck", "Bip01 Head", "Bip01 LEye", "Bip01 REye", "Bip01 L Foot", "Bip01 R Foot"]

for path in sys.argv[1:]:
    s, fr = sample(path, N)
    n = len(fr)
    P = lambda i, nm: pos(fr[i][nm])
    pel = unwrap([yaw_of(facing(P(i, "Bip01 L Thigh"), P(i, "Bip01 R Thigh"))) for i in range(n)])
    ch = unwrap([yaw_of(facing(P(i, "Bip01 L UpperArm"), P(i, "Bip01 R UpperArm"))) for i in range(n)])
    hd = unwrap([yaw_of(facing(P(i, "Bip01 LEye"), P(i, "Bip01 REye"))) for i in range(n)])
    # smooth head yaw velocity
    vel = [0] + [(hd[i] - hd[i - 1]) * FPS for i in range(1, n)]
    ev = []
    i = 0
    while i < n:
        if abs(vel[i]) > 15:
            j = i
            while j < n and abs(vel[j]) > 5:
                j += 1
            i0 = max(0, i - 1)
            while i0 > 0 and abs(vel[i0]) > 5:
                i0 -= 1
            amp = hd[j - 1] - hd[i0]
            if abs(amp) > 4:
                dp, dc = pel[j - 1] - pel[i0], ch[j - 1] - ch[i0]
                ev.append((i0 / FPS, (j - i0) / FPS, amp, max(abs(v) for v in vel[i0:j]), dp, dc - dp, amp - dc))
            i = j
        else:
            i += 1
    name = path.split("/")[-1].replace(".max.fbx", "")
    dur = (n - 1) / FPS
    print("=== %s %.1fs: %d head-yaw events (>4 deg)" % (name, dur, len(ev)))
    for e in ev:
        print("   t=%5.1f dur %.2fs head %+6.1f deg peak %3.0f deg/s | share pelvis %+5.1f chest %+5.1f neck/head %+5.1f" % e)
    if ev:
        gaps = [ev[k + 1][0] - (ev[k][0] + ev[k][1]) for k in range(len(ev) - 1)]
        if gaps:
            print("   hold between looks: mean %.1fs min %.1f max %.1f" % (sum(gaps) / len(gaps), min(gaps), max(gaps)))
        tot = sum(abs(e[2]) for e in ev)
        print("   yaw share (sum |.|): pelvis %.0f%% chest %.0f%% neck+head %.0f%%" % tuple(100 * sum(abs(e[k]) for e in ev) / sum(abs(e[4]) + abs(e[5]) + abs(e[6]) for e in ev) for k in (4, 5, 6)))
    # clavicle elevation: height of UpperArm relative to Neck
    for side in "LR":
        el = [P(i, "Bip01 %s UpperArm" % side)[1] - P(i, "Bip01 Neck")[1] for i in range(n)]
        pro = []
        for i in range(n):
            # protraction: upperarm forward of neck along chest forward
            f = facing(P(i, "Bip01 L UpperArm"), P(i, "Bip01 R UpperArm"))
            L = math.hypot(f[0], f[2])
            d = sub(P(i, "Bip01 %s UpperArm" % side), P(i, "Bip01 Neck"))
            pro.append((d[0] * f[0] + d[2] * f[2]) / L)
        print("   %s shoulder (upperarm head) elevation range %.1f cm, protraction range %.1f cm" % (side, max(el) - min(el), max(pro) - min(pro)))
    sp = [P(i, "Bip01 Neck")[1] - P(i, "Bip01 Pelvis")[1] for i in range(n)]
    print("   neck-over-pelvis height range %.2f cm; period %s" % (max(sp) - min(sp), dominant_period(sp, lo=1.5, hi=8)))
