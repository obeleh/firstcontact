import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fbxparse as F

s = F.Scene(sys.argv[1])
print("version", s.root.props[0])
print("global", {k: v for k, v in s.global_settings.items() if k in ("UpAxis", "UpAxisSign", "FrontAxis", "FrontAxisSign", "CoordAxis", "UnitScaleFactor", "TimeMode", "CustomFrameRate")})
from collections import Counter
print(Counter(o.name for o in s.objs.values()))
print("time", s.time_range())
def walk(mid, d=0):
    m = s.models[mid]
    p = F.props70(m)
    extra = []
    for k in ("PreRotation", "PostRotation", "RotationOrder", "Lcl Translation"):
        if k in p:
            extra.append("%s=%s" % (k, [round(x, 2) for x in p[k]] if isinstance(p[k], list) else p[k]))
    anim = list(s.anim.get(mid, {}).keys())
    print("  " * d + s.name[mid], m.props[2], " ".join(extra), anim if anim else "")
    for c in sorted(s.models):
        if s.model_parent.get(c) == mid:
            walk(c, d + 1)
for mid in s.models:
    if mid not in s.model_parent:
        walk(mid)
