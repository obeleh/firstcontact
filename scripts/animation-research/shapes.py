"""Blend-shape displacement stats around the eyes / mouth of a Rocketbox facial FBX."""
import os, sys, math
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fbxparse as F
s = F.Scene(sys.argv[1])
geo = next(o for o in s.objs.values() if o.name == "Geometry" and o.props[2] == "Mesh")
V = geo.find("Vertices").props[0]
conv = lambda x, y, z: (x, z, -y)   # mesh Z-up -> world Y-up
verts = [conv(V[i], V[i + 1], V[i + 2]) for i in range(0, len(V), 3)]
bones = {}
for oid, o in s.objs.items():
    if o.name == "Deformer" and o.props[2] == "Cluster":
        b = next(a for a, p in s.children.get(oid, []) if a in s.models)
        TL = o.find("TransformLink").props[0]; bones[s.name[b]] = (TL[12], TL[13], TL[14])
if bones["Bip01 MNose"][2] < bones["Bip01 Head"][2]:
    c0 = conv; conv = lambda x, y, z: (lambda q: (-q[0], q[1], -q[2]))(c0(x, y, z))
    verts = [(-v[0], v[1], -v[2]) for v in verts]; bones = {k: (-v[0], v[1], -v[2]) for k, v in bones.items()}
le = bones["Bip01 LEye"]
print("L eye centre", [round(x, 1) for x in le])
shapes = {o.props[1].split("\x00")[0]: o for o in s.objs.values() if o.name == "Geometry" and o.props[2] == "Shape"}
want = sys.argv[2:] or ["AK_09_EyeBlinkLeft", "AU_45_Blink", "AU_43_L_EyeClosed", "AU_41_LidDroop", "AU_07_LidTightener", "AU_05_L_UpperLidRaiser",
        "AK_11_EyeLookDownLeft", "AK_17_EyeLookUpLeft", "AK_19_EyeSquintLeft", "AK_21_EyeWideLeft", "AK_25_JawOpen", "AK_23_JawForward", "HB_02_JawIn"]
for nm in want:
    g = shapes.get(nm)
    if not g:
        print(nm, "missing"); continue
    idx = g.find("Indexes").props[0]; D = g.find("Vertices").props[0]
    up_lid, low_lid, mx, moved = [], [], 0, 0
    fw = []
    for k, vi in enumerate(idx):
        d = conv(D[3 * k], D[3 * k + 1], D[3 * k + 2])
        m = math.sqrt(sum(x * x for x in d))
        if m < 0.02: continue
        moved += 1; mx = max(mx, m)
        v = verts[vi]
        fw.append(d[2])
        if abs(v[0] - le[0]) < 2.0 and 0 < v[2] - le[2] < 2.5:
            (up_lid if v[1] > le[1] else low_lid).append(d[1])
    f = lambda a: ("%+.2f (n%d)" % (min(a, key=abs) if False else (max(a, key=abs)), len(a))) if a else "-"
    print("%-26s moved %4d verts, max %.2f cm; L upper-lid max dy %s, lower-lid max dy %s; max fwd dz %+.2f back %+.2f" % (nm, moved, mx, f(up_lid), f(low_lid), max(fw or [0]), min(fw or [0])))
