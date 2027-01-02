"""Midline face profile from the head-material polygons of a Rocketbox avatar FBX (world Y-up, facing +Z, cm)."""
import os, sys, math
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fbxparse as F
from collections import defaultdict

path = sys.argv[1]
s = F.Scene(path)
mesh_model = next(m for m, o in s.models.items() if o.props[2] == "Mesh")
geo = next(o for o in s.objs.values() if o.name == "Geometry" and o.props[2] == "Mesh")
V = geo.find("Vertices").props[0]
verts = [(V[i], V[i + 2], -V[i + 1]) for i in range(0, len(V), 3)]
PVI = geo.find("PolygonVertexIndex").props[0]
polys, cur = [], []
for x in PVI:
    if x < 0:
        cur.append(~x); polys.append(cur); cur = []
    else:
        cur.append(x)
lem = geo.find("LayerElementMaterial")
mats_idx = lem.find("Materials").props[0]
mats = [s.name[a] for a, p in s.children.get(mesh_model, []) if a in s.objs and s.objs[a].name == "Material"]
print("materials:", mats)
# bones for orientation
bones = {}
for oid, o in s.objs.items():
    if o.name == "Deformer" and o.props[2] == "Cluster":
        b = next(a for a, p in s.children.get(oid, []) if a in s.models)
        TL = o.find("TransformLink").props[0]
        bones[s.name[b]] = (TL[12], TL[13], TL[14])
flip = bones["Bip01 MNose"][2] < bones["Bip01 Head"][2]
if flip:
    verts = [(-v[0], v[1], -v[2]) for v in verts]
    bones = {k: (-v[0], v[1], -v[2]) for k, v in bones.items()}
headmat = [i for i, m in enumerate(mats) if "head" in m.lower()]
print("head material idx", headmat)
hv = set()
for pi, p in enumerate(polys):
    mi = mats_idx[pi] if len(mats_idx) > 1 else mats_idx[0]
    if mi in headmat:
        hv.update(p)
eye = tuple((bones["Bip01 LEye"][k] + bones["Bip01 REye"][k]) / 2 for k in range(3))
mid = [verts[i] for i in hv if abs(verts[i][0]) < 0.7]
bands = defaultdict(list)
for v in mid:
    bands[round((v[1] - eye[1]) * 2) / 2].append(v[2] - eye[2])
prof = [(y, max(zs)) for y, zs in sorted(bands.items())]
print("eye centre", [round(x, 1) for x in eye], "IPD %.1f" % (bones["Bip01 LEye"][0] - bones["Bip01 REye"][0]))
for y, z in prof:
    if -16 <= y <= 12:
        print("  %+5.1f %+5.1f %s" % (y, z, "#" * max(0, int((z + 8) * 3))))
# landmarks
face = [(y, z) for y, z in prof if -16 <= y <= 6]
nose = max((p for p in face if -8 < p[0] < 0), key=lambda p: p[1])
chin = max((p for p in face if p[0] < nose[0] - 6), key=lambda p: p[1])
men = min(p[0] for p in face)
lips = max((p for p in face if nose[0] - 7 < p[0] < nose[0] - 2), key=lambda p: p[1])
# nasion: most posterior point between eye level +-3 above
nas = min((p for p in prof if -1 <= p[0] <= 3), key=lambda p: p[1])
brow = max((p for p in prof if 2 <= p[0] <= 7), key=lambda p: p[1])
print("landmarks (y rel eye, z rel eye):")
for k, p in (("brow/glabella", brow), ("nasion", nas), ("nose tip", nose), ("lips max", lips), ("chin (pogonion)", chin)):
    print("   %-16s y %+5.1f  z %+5.1f" % (k, p[0], p[1]))
print("   menton (lowest head-material midline) y %+5.1f" % men)
print("  chin behind nose tip: %.1f cm; chin behind lips: %.1f cm; chin vs brow: %+.1f cm; chin vs nasion %+.1f" % (
    nose[1] - chin[1], lips[1] - chin[1], chin[1] - brow[1], chin[1] - nas[1]))
print("  nasion->nose-tip depth %.1f; nose tip->menton height %.1f; nasion->menton %.1f; eye->menton %.1f" % (
    nose[1] - nas[1], nose[0] - men, nas[0] - men, -men))
# facial profile angle (glabella - subnasale - pogonion) approx using brow, nose-base, chin
sub_ = min((p for p in face if nose[0] - 3 < p[0] < nose[0] - 0.5), key=lambda p: p[1])
def ang(a, b, c):
    v1 = (a[0] - b[0], a[1] - b[1]); v2 = (c[0] - b[0], c[1] - b[1])
    return math.degrees(math.acos((v1[0] * v2[0] + v1[1] * v2[1]) / (math.hypot(*v1) * math.hypot(*v2))))
print("  subnasale y %+.1f z %+.1f; facial convexity angle glabella-subnasale-pogonion %.0f deg (straight=180, convex<180)" % (sub_[0], sub_[1], ang(brow, sub_, chin)))
