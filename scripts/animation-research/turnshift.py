import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import *
for path in sys.argv[1:]:
    s, fr = sample(path, ["Bip01 Pelvis", "Bip01 L Foot", "Bip01 R Foot", "Bip01 Head"])
    n = len(fr); P = lambda i, nm: pos(fr[i][nm])
    p0 = P(0, "Bip01 Pelvis")
    out = []
    for i in range(0, n, 3):
        p = P(i, "Bip01 Pelvis"); l = P(i, "Bip01 L Foot"); r = P(i, "Bip01 R Foot")
        # pelvis position between feet: 0 = over R ankle, 1 = over L ankle (projected on R->L line)
        d = sub(l, r); t = ((p[0] - r[0]) * d[0] + (p[2] - r[2]) * d[2]) / (d[0] ** 2 + d[2] ** 2)
        out.append("%.1f:%.2f" % (i / FPS, t))
    print(path.split("/")[-1], "pelvis share toward L foot (0=R,1=L):", " ".join(out))
