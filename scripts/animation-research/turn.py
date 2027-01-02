"""Analyse a Rocketbox turn-in-place clip: steps, foot timing, lift, pivot, segment lead."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *

N = ["Bip01", "Bip01 Pelvis", "Bip01 L Thigh", "Bip01 R Thigh", "Bip01 Spine2", "Bip01 L UpperArm", "Bip01 R UpperArm",
     "Bip01 L Clavicle", "Bip01 R Clavicle", "Bip01 Neck",
     "Bip01 Head", "Bip01 LEye", "Bip01 REye", "Bip01 L Foot", "Bip01 R Foot", "Bip01 L Toe0", "Bip01 R Toe0",
     "Bip01 L Toe0Nub", "Bip01 R Toe0Nub", "Bip01 L Hand", "Bip01 R Hand"]

path = sys.argv[1]
s, fr = sample(path, N)
n = len(fr)
P = lambda i, nm: pos(fr[i][nm])

pel = unwrap([yaw_of(facing(P(i, "Bip01 L Thigh"), P(i, "Bip01 R Thigh"))) for i in range(n)])
chest = unwrap([yaw_of(facing(P(i, "Bip01 L UpperArm"), P(i, "Bip01 R UpperArm"))) for i in range(n)])
head = unwrap([yaw_of(facing(P(i, "Bip01 LEye"), P(i, "Bip01 REye"))) for i in range(n)])
feet = {}
for side in "LR":
    feet[side] = unwrap([yaw_of(sub(P(i, "Bip01 %s Toe0" % side), P(i, "Bip01 %s Foot" % side))) for i in range(n)])
z0 = [pel[0], chest[0], head[0], feet["L"][0], feet["R"][0]]
print("file", path.split("/")[-1], "frames", n, "dur %.2fs" % ((n - 1) / FPS))
print("start yaw pel/chest/head/Lf/Rf", [round(x, 1) for x in z0])

# ground level = min of toe/foot heights over clip
ground = min(min(P(i, "Bip01 %s Toe0" % s_)[1], P(i, "Bip01 %s Foot" % s_)[1]) for i in range(n) for s_ in "LR")

print("\n t    pel   chest  head   Lfoot  Rfoot | pelY  | L heel/toe h  R heel/toe h (cm above min)")
for i in range(0, n, 2):
    print("%.2f %6.1f %6.1f %6.1f %6.1f %6.1f | %5.1f | %4.1f %4.1f   %4.1f %4.1f" % (
        i / FPS, pel[i] - pel[0], chest[i] - chest[0], head[i] - head[0], feet["L"][i] - feet["L"][0], feet["R"][i] - feet["R"][0],
        P(i, "Bip01 Pelvis")[1],
        P(i, "Bip01 L Foot")[1] - ground, P(i, "Bip01 L Toe0")[1] - ground,
        P(i, "Bip01 R Foot")[1] - ground, P(i, "Bip01 R Toe0")[1] - ground))

# swing phases: foot (ankle) horizontal speed > thresh or lifted
print("\nSwing phases (ankle horizontal speed > 10 cm/s):")
for side in "LR":
    nm = "Bip01 %s Foot" % side
    moving = []
    for i in range(1, n):
        a, b = P(i - 1, nm), P(i, nm)
        sp = math.hypot(b[0] - a[0], b[2] - a[2]) * FPS
        yr = abs(feet[side][i] - feet[side][i - 1]) * FPS
        moving.append(sp > 10 or yr > 20)
    i = 0
    while i < len(moving):
        if moving[i]:
            j = i
            while j < len(moving) and moving[j]:
                j += 1
            a0, a1 = P(i, nm), P(j, nm)
            lift = max(P(k, nm)[1] for k in range(i, j + 1)) - P(i, nm)[1]
            tlift = max(P(k, "Bip01 %s Toe0" % side)[1] for k in range(i, j + 1)) - P(i, "Bip01 %s Toe0" % side)[1]
            # displacement in the pelvis's initial frame
            yaw0 = math.radians(pel[0])
            fwd = (math.sin(yaw0), math.cos(yaw0))
            left = (fwd[1], -fwd[0])
            left = (-left[0], -left[1]) if False else left
            dx, dz = a1[0] - a0[0], a1[2] - a0[2]
            print("  %s swing %.2f-%.2fs (%.2fs) ankle lift %.1fcm toe lift %.1fcm dist %.1fcm fwd %.1f lat %.1f footyaw %+.1f->%+.1f" % (
                side, i / FPS, j / FPS, (j - i) / FPS, lift, tlift, math.hypot(dx, dz), dx * fwd[0] + dz * fwd[1],
                dx * left[0] + dz * left[1], feet[side][i] - feet[side][0], feet[side][j] - feet[side][0]))
            i = j
        else:
            i += 1

# pivot: during early turn, which foot part stays put: heel (Foot) or ball (Toe0)
print("\nPer-foot horizontal travel of heel(ankle) vs ball(Toe0) over clip:")
for side in "LR":
    for part in ("Foot", "Toe0"):
        nm = "Bip01 %s %s" % (side, part)
        d = sum(math.hypot(P(i, nm)[0] - P(i - 1, nm)[0], P(i, nm)[2] - P(i - 1, nm)[2]) for i in range(1, n))
        print("  %s %s path %.1f cm" % (side, part, d))

py = [P(i, "Bip01 Pelvis")[1] for i in range(n)]
print("\npelvis height min %.1f max %.1f range %.1f cm" % (min(py), max(py), max(py) - min(py)))
# lead: time when each segment reaches 50% of final yaw
for lab, arr in (("head", head), ("chest", chest), ("pelvis", pel), ("Lfoot", feet["L"]), ("Rfoot", feet["R"])):
    tot = arr[-1] - arr[0]
    def t_at(fr_):
        for i in range(n):
            if abs(arr[i] - arr[0]) >= abs(tot) * fr_:
                return i / FPS
        return None
    print("  %-6s total %+6.1f deg  t10 %.2f t50 %.2f t90 %.2f" % (lab, tot, t_at(0.1), t_at(0.5), t_at(0.9)))
mx = max(range(n), key=lambda i: abs((head[i] - head[0]) - (pel[i] - pel[0])))
print("  max head-pelvis lead %.1f deg at %.2fs; max chest-pelvis %.1f deg" % (
    (head[mx] - head[0]) - (pel[mx] - pel[0]), mx / FPS, max(((chest[i] - chest[0]) - (pel[i] - pel[0]) for i in range(n)), key=abs)))
mx2 = max(range(n), key=lambda i: abs((pel[i] - pel[0]) - 0.5 * ((feet["L"][i] - feet["L"][0]) + (feet["R"][i] - feet["R"][0]))))
print("  max pelvis-vs-mean-feet lead %.1f deg at %.2fs" % ((pel[mx2] - pel[0]) - 0.5 * ((feet["L"][mx2] - feet["L"][0]) + (feet["R"][mx2] - feet["R"][0])), mx2 / FPS))
# stance width
def width(i):
    a, b = P(i, "Bip01 L Foot"), P(i, "Bip01 R Foot")
    return math.hypot(a[0] - b[0], a[2] - b[2])
print("  ankle spacing start %.1f end %.1f min %.1f max %.1f cm" % (width(0), width(n - 1), min(width(i) for i in range(n)), max(width(i) for i in range(n))))

# rotation centre (2D rigid fit) of each real swing, in foot-local coords
print("\nSwing rotation centres (foot-local: +along = toward ball from ankle, +side = foot's left):")
for side in "LR":
    A, B = "Bip01 %s Foot" % side, "Bip01 %s Toe0" % side
    ys = feet[side]
    # pick frames where yaw changes by > 20 deg overall: start/end of biggest change window
    i0 = next(i for i in range(n) if abs(ys[i] - ys[0]) > 1.0) - 1
    i1 = next(i for i in range(n) if abs(ys[i] - ys[-1]) < 1.0)
    th = math.radians(ys[i1] - ys[i0])
    p, q = P(i0, A), P(i1, A)
    # yaw_of uses atan2(x, z): rotation by +th about Y maps heading h to h+th:  x' = x cos + z sin? derive via complex in (z + i x)
    zc = complex(p[2], p[0]); zq = complex(q[2], q[0])
    w = complex(math.cos(th), math.sin(th))
    c = (zq - w * zc) / (1 - w)
    b0 = P(i0, B); zb = complex(b0[2], b0[0])
    axis = (zb - zc); L = abs(axis); u = axis / L
    rel = (c - zc) / u
    bq = P(i1, B)
    print("  %s frames %d-%d turn %+.1f deg: centre %.1f cm along (ankle->ball len %.1f), %.1f cm side; ankle moved %.1f, ball moved %.1f cm" % (
        side, i0, i1, math.degrees(th), rel.real, L, rel.imag, abs(zq - zc), math.hypot(bq[0] - b0[0], bq[2] - b0[2])))
