import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
src = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "skin.py")).read().split("L = lambda")[0]
import io, contextlib
with contextlib.redirect_stdout(io.StringIO()):
    exec(src)
from collections import Counter
hip = bp["Bip01 L Thigh"]
def region(name, pred):
    acc = Counter(); cnt = 0
    for vi, v in enumerate(verts):
        if pred(v):
            for b, w in W.get(vi, {}).items(): acc[b] += w
            cnt += 1
    print("%-40s %3d verts: %s" % (name, cnt, ", ".join("%s %.2f" % (b.replace("Bip01 ", ""), w / cnt) for b, w in acc.most_common(5))))
for dy in (8, 0, -8, -16):
    region("L buttock y=hip%+d (x>3, behind)" % dy, lambda v, dy=dy: v[0] > 3 and abs(v[1] - (hip[1] + dy)) < 4 and v[2] < hip[2] - 4)
    region("L hip front crease y=hip%+d (x 4..14, front)" % dy, lambda v, dy=dy: 4 < v[0] < 14 and abs(v[1] - (hip[1] + dy)) < 4 and v[2] > hip[2] + 4)
    region("L outer hip y=hip%+d (x>14)" % dy, lambda v, dy=dy: v[0] > 14 and abs(v[1] - (hip[1] + dy)) < 4)
kn = bp["Bip01 L Calf"]
for dy in (6, 2, -2, -6):
    region("L knee front y=knee%+d" % dy, lambda v, dy=dy: v[0] > 3 and abs(v[1] - (kn[1] + dy)) < 2 and v[2] > kn[2] + 2)
    region("L knee back y=knee%+d" % dy, lambda v, dy=dy: v[0] > 3 and abs(v[1] - (kn[1] + dy)) < 2 and v[2] < kn[2] - 2)
