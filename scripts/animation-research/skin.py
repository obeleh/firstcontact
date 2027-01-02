"""Skin-weight conventions of a Rocketbox avatar: influences, falloff lengths at hip/seat, knee, shoulder, wrist; face profile."""
import os, sys, math
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fbxparse as F
from collections import Counter, defaultdict

path = sys.argv[1]
s = F.Scene(path)
geo = next(o for o in s.objs.values() if o.name == "Geometry" and o.props[2] == "Mesh")
V = geo.find("Vertices").props[0]
verts = [(V[i], V[i + 2], -V[i + 1]) for i in range(0, len(V), 3)]  # mesh PreRotation -90X -> world Y-up
nv = len(verts)


def m16(a):  # FBX column-major 16 -> row-major 4x4
    return [[a[c * 4 + r] for c in range(4)] for r in range(4)]


W = defaultdict(dict)  # vert -> {bone: w}
bone_bind = {}
mesh_inv = None
for oid, o in s.objs.items():
    if o.name == "Deformer" and o.props[2] == "Cluster":
        # bone connected to cluster
        bone = next((a for a, p in s.children.get(oid, []) if a in s.models), None)
        bn = s.name[bone]
        idx = o.find("Indexes")
        wts = o.find("Weights")
        T = m16(o.find("Transform").props[0])
        TL = m16(o.find("TransformLink").props[0])
        # bone pose in mesh space: T * TL   (T = inverse mesh global * ...), FBX: Transform = mesh global^-1? use TL and mesh global
        bone_bind[bn] = TL
        if idx:
            for vi, w in zip(idx.props[0], wts.props[0]):
                if w > 1e-4:
                    W[vi][bn] = w

inf = Counter(len(W[v]) for v in range(nv))
print("vertices", nv, "influence count histogram", sorted(inf.items()))
used = Counter(b for v in W.values() for b in v)
print("bones with weights:", len(used), "; bones without:", sorted(set(s.name[m] for m in s.models if s.models[m].props[2] == "LimbNode") - set(used))[:40])
bp = {b: (m[0][3], m[1][3], m[2][3]) for b, m in bone_bind.items()}
if bp["Bip01 MNose"][2] < bp["Bip01 Head"][2]:
    print("(flipping so the avatar faces +Z)")
    verts = [(-v[0], v[1], -v[2]) for v in verts]
    bp = {b: (-p_[0], p_[1], -p_[2]) for b, p_ in bp.items()}
ys = [v[1] for v in verts]
print("mesh extent y %.1f..%.1f (height %.1f)  x %.1f..%.1f z %.1f..%.1f" % (min(ys), max(ys), max(ys) - min(ys), min(v[0] for v in verts), max(v[0] for v in verts), min(v[2] for v in verts), max(v[2] for v in verts)))
for b in ("Bip01 Pelvis", "Bip01 Spine", "Bip01 L Thigh", "Bip01 L Calf", "Bip01 L Foot", "Bip01 L Clavicle", "Bip01 L UpperArm", "Bip01 L Forearm", "Bip01 L Hand", "Bip01 Neck", "Bip01 Head", "Bip01 MJaw", "Bip01 MNose", "Bip01 LEye"):
    if b in bp:
        print("  bind %-18s %6.1f %6.1f %6.1f" % ((b,) + bp[b]))


def sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def norm(a):
    l = math.sqrt(dot(a, a)); return (a[0] / l, a[1] / l, a[2] / l)


def profile(joint, child, parent_set, child_set, label, radius=20.0, lo=-16, hi=16, step=2, sectors=True):
    """Mean child-side weight vs signed distance along the bone axis from the joint, per angular sector."""
    j = bp[joint]; c = bp[child]
    ax = norm(sub(c, j))
    # sector reference: body forward = +Z
    fwd = (0, 0, 1)
    ref = norm(sub(fwd, tuple(dot(fwd, ax) * a for a in ax)))
    side = (ax[1] * ref[2] - ax[2] * ref[1], ax[2] * ref[0] - ax[0] * ref[2], ax[0] * ref[1] - ax[1] * ref[0])
    bins = defaultdict(lambda: defaultdict(list))
    for vi, v in enumerate(verts):
        w = W.get(vi)
        if not w:
            continue
        tot_rel = sum(x for b, x in w.items() if b in parent_set or b in child_set)
        if tot_rel < 0.9:
            continue
        d = sub(v, j)
        t = dot(d, ax)
        r = sub(d, tuple(t * a for a in ax))
        if math.sqrt(dot(r, r)) > radius or not (lo <= t <= hi):
            continue
        ang = math.degrees(math.atan2(dot(r, side), dot(r, ref)))
        sec = "front" if abs(ang) < 45 else ("back" if abs(ang) > 135 else ("sideA" if ang > 0 else "sideB"))
        cw = sum(x for b, x in w.items() if b in child_set)
        bins[sec][int(math.floor(t / step))].append(cw)
    print("\n%s: mean weight of %s vs distance along %s->%s (cm; + toward child)" % (label, "/".join(sorted(child_set)), joint, child))
    keys = sorted(set(k for s_ in bins.values() for k in s_))
    print("   dist " + " ".join("%5d" % (k * step) for k in keys))
    for sec in ("front", "sideA", "sideB", "back"):
        row = bins.get(sec, {})
        print("  %-6s" % sec + " ".join(("%5.2f" % (sum(row[k]) / len(row[k]))) if row.get(k) else "    ." for k in keys))
    # 10-90% transition width per sector
    for sec in ("front", "back", "sideA", "sideB"):
        row = bins.get(sec, {})
        pts = [(k * step + step / 2, sum(row[k]) / len(row[k])) for k in sorted(row)]
        def cross(th):
            for (a, wa), (b, wb) in zip(pts, pts[1:]):
                if (wa - th) * (wb - th) <= 0 and wa != wb:
                    return a + (th - wa) / (wb - wa) * (b - a)
            return None
        c10, c50, c90 = cross(0.1), cross(0.5), cross(0.9)
        if c10 is not None and c90 is not None:
            print("   %-6s 10%%@%+.1f 50%%@%+.1f 90%%@%+.1f -> blend width %.1f cm" % (sec, c10, c50 if c50 is not None else float('nan'), c90, c90 - c10))


L = lambda *n: set("Bip01 " + x for x in n)
profile("Bip01 L Thigh", "Bip01 L Calf", L("Pelvis", "Spine", "Spine1"), L("L Thigh", "L Calf"), "HIP/SEAT (L)", radius=22, lo=-20, hi=24)
profile("Bip01 L Calf", "Bip01 L Foot", L("L Thigh"), L("L Calf", "L Foot"), "KNEE (L)", radius=12, lo=-16, hi=16)
profile("Bip01 L UpperArm", "Bip01 L Forearm", L("L Clavicle", "Spine2", "Spine1", "Neck"), L("L UpperArm", "L Forearm"), "SHOULDER (L)", radius=14, lo=-14, hi=16)
profile("Bip01 L Forearm", "Bip01 L Hand", L("L UpperArm"), L("L Forearm", "L Hand"), "ELBOW (L)", radius=10, lo=-12, hi=12)
profile("Bip01 L Hand", "Bip01 L Finger2", L("L Forearm", "L UpperArm"), L("L Hand") | set(b for b in used if "L Finger" in b), "WRIST (L)", radius=8, lo=-20, hi=8)
# Forearm twist distribution: how far up the forearm does Hand weight reach
fa, hd = bp["Bip01 L Forearm"], bp["Bip01 L Hand"]
ax = norm(sub(hd, fa)); ln = math.sqrt(dot(sub(hd, fa), sub(hd, fa)))
rows = defaultdict(list)
for vi, v in enumerate(verts):
    w = W.get(vi, {})
    if "Bip01 L Forearm" in w or "Bip01 L Hand" in w:
        t = dot(sub(v, fa), ax) / ln
        if -0.1 <= t <= 1.1:
            rows[int(t * 10)].append(w.get("Bip01 L Hand", 0))
print("\nForearm: mean Hand weight by fraction along forearm (0=elbow,1=wrist):", " ".join("%.1f:%.2f" % (k / 10, sum(v) / len(v)) for k, v in sorted(rows.items())))

# Which bones share the buttock/seat region: vertices behind the thigh joints, between hip and 15 cm below
print("\nSeat region (behind hip joints, y in [hip-15, hip+8]) bone weight shares:")
hipy = bp["Bip01 L Thigh"][1]; hipz = bp["Bip01 L Thigh"][2]
acc = Counter(); cnt = 0
for vi, v in enumerate(verts):
    if hipy - 15 <= v[1] <= hipy + 8 and v[2] < hipz - 3:
        for b, w in W.get(vi, {}).items():
            acc[b] += w
        cnt += 1
print("  %d verts:" % cnt, ", ".join("%s %.2f" % (b.replace("Bip01 ", ""), w / cnt) for b, w in acc.most_common(6)))
acc = Counter(); cnt = 0
for vi, v in enumerate(verts):
    if hipy - 12 <= v[1] <= hipy + 5 and abs(v[0]) < 6 and v[2] > hipz:
        for b, w in W.get(vi, {}).items():
            acc[b] += w
        cnt += 1
print("Groin/front crotch (|x|<6, in front of hip, y in [hip-12, hip+5]): %d verts:" % cnt, ", ".join("%s %.2f" % (b.replace("Bip01 ", ""), w / cnt) for b, w in acc.most_common(6)))

# Face profile: head vertices (weight on Head/face bones >= .5), near midline
face_bones = set(b for b in used if b.startswith("Bip01 ") and not any(k in b for k in (" L ", " R ", "Spine", "Pelvis", "Neck", "Clavicle")))
head = [v for vi, v in enumerate(verts) if sum(w for b, w in W.get(vi, {}).items() if b in face_bones) >= 0.5]
mid = [v for v in head if abs(v[0]) < 0.6]
print("\nhead verts %d, midline %d" % (len(head), len(mid)))
if mid:
    # profile: for each 1 cm height band, max z (most anterior)
    bands = defaultdict(list)
    for v in mid:
        bands[int(math.floor(v[1]))].append(v[2])
    hy = sorted(bands)
    eye = bp.get("Bip01 LEye")
    print("  height(cm rel eye)  most-anterior z (cm rel eye centre z)")
    prof = []
    for y in hy:
        z = max(bands[y])
        prof.append((y, z))
    for y, z in prof:
        print("   %+6.1f  %+6.1f %s" % (y - eye[1], z - eye[2], "#" * max(0, int((z - eye[2] + 6) * 2))))
