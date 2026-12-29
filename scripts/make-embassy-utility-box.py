#!/usr/bin/env python3
"""Draws the traffic-signal cabinet on Main Street: assets/embassy-utility-box.glb.

    python3 scripts/make-embassy-utility-box.py [--solids FILE]

Needs numpy and pillow; run it from the repository root. It shares the mesh and
glTF helpers of make-embassy-bookstore.py. A brushed stainless cabinet with a
drip roof, louvred door and police panel stands on a cast concrete plinth. The
metal's grain, tape marks and rain streaks are drawn here. The front faces +z,
and the model stands at (32, 0, -7.15). `--solids` writes its collision boxes.
"""

import importlib.util
import json
import math
import random
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("bookstore", HERE / "make-embassy-bookstore.py")
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)
V, Y, Zone, shade, noise = kit.V, kit.Y, kit.Zone, kit.shade, kit.noise
kit.OUT = HERE.parent / "assets" / "embassy-utility-box.glb"
kit.ORIGIN = np.zeros(3)
kit.MATERIALS = {"door": ("door", 0.62, 0.34, None), "side": ("side", 0.62, 0.36, None), "concrete": ("concrete", 0, 0.9, None),
                 "steel": (None, 0.6, 0.36, None), "dark": (None, 0.2, 0.6, None), "brass": (None, 0.7, 0.4, None)}
rng = random.Random(38585)
PLINTH, HALF, DEEP, TOP = 0.56, 0.60, 0.42, 2.06  # heights, and half the cabinet's width and depth
STEEL = (0.60, 0.575, 0.535)


def metal(w, h, seed, marks):
    """Stainless sheet brushed up and down, weathered; `marks` leaves tape."""
    r = np.random.default_rng(seed)
    grain = noise(w, h, 256, 5, seed) * 0.6 + noise(w, h, 120, 9, seed + 1) * 0.4
    cloud = noise(w, h, 4, 5, seed + 2) * 0.6 + noise(w, h, 11, 9, seed + 3) * 0.4
    # Broad soft bands, as brushed steel smears whatever stands before it.
    xx = np.linspace(0, 1, w)[None, :]
    sheen = 0.10 * np.exp(-((xx - 0.22) / 0.13) ** 2) + 0.07 * np.exp(-((xx - 0.74) / 0.10) ** 2) - 0.08 * np.exp(-((xx - 0.50) / 0.12) ** 2)
    t = 0.545 + 0.12 * (grain - 0.5) + 0.24 * (cloud - 0.5) + sheen
    img = t[..., None] * np.array([1.0, 0.955, 0.885])
    # Rain carries dirt down from the roof and off every fitting.
    yy = np.linspace(0, 1, h)[:, None]
    for _ in range(26):
        x, s, top, l = r.uniform(0, w), r.uniform(2, 16), r.uniform(0, 0.25), r.uniform(0.2, 0.9)
        run = np.exp(-((np.arange(w)[None, :] - x - 3 * np.sin(yy * 9 + x)) / s) ** 2) * np.clip((yy - top) * 14, 0, 1) * np.clip(1 - (yy - top) / l, 0, 1)
        img *= (1 + r.choice([-0.20, -0.14, 0.09]) * run)[..., None]
    img *= (1 - 0.30 * np.exp(-(1 - yy) * 15) - 0.16 * np.exp(-yy * 24))[..., None]
    out = Image.fromarray((np.clip(img, 0, 1) * 255).astype(np.uint8))
    layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    q = random.Random(seed)
    for x0, y0, x1, y1 in marks:
        # Where a bill hung: the ghost of its paper and shreds of tape.
        d.rectangle((x0, y0, x1, y1), fill=(222, 218, 206, 26), outline=(92, 86, 76, 70), width=2)
        for a, b, c, e in ((x0, y0, x1, y0), (x1, y0, x1, y1), (x1, y1, x0, y1), (x0, y1, x0, y0)):
            for k in range(9):
                if q.random() < 0.55:
                    s, l = k / 9, q.uniform(0.03, 0.11)
                    p = [(a + (c - a) * u + q.uniform(-4, 4), b + (e - b) * u + q.uniform(-4, 4)) for u in (s, s + l)]
                    d.line(p, fill=(228, 224, 212, q.randrange(90, 210)), width=q.randrange(3, 13))
    for _ in range(70):
        x, y, a, l = q.uniform(0, w), q.uniform(0, h), q.gauss(1.5, 0.5), q.uniform(6, 60)
        d.line((x, y, x + math.cos(a) * l, y + math.sin(a) * l), fill=q.choice(((236, 234, 226, 90), (70, 66, 60, 80))), width=1)
    for _ in range(26):
        x, y, s = q.uniform(0, w), q.uniform(0, h), q.uniform(1, 4)
        d.ellipse((x - s, y - s, x + s, y + s), fill=(70, 64, 56, 130))
    out.paste(layer, (0, 0), layer.filter(ImageFilter.GaussianBlur(0.6)))
    return out


def concrete(w, h):
    """Board-marked concrete, stained below and chalky at the rim."""
    fine = noise(w, h, 256, 128, 1) * 0.5 + noise(w, h, 90, 40, 2) * 0.5
    slow = noise(w, h, 9, 4, 3)
    board = noise(w, h, 64, 1, 4)
    yy = np.linspace(0, 1, h)[:, None]
    t = 0.43 + 0.12 * (fine - 0.5) + 0.16 * (slow - 0.5) + 0.12 * (board - 0.5)
    t = t * (1 - 0.30 * np.exp(-(1 - yy) * 7)) + 0.12 * np.exp(-yy * 26)
    img = Image.fromarray((np.clip(t[..., None] * np.array([1.0, 0.985, 0.94]), 0, 1) * 255).astype(np.uint8))
    d = ImageDraw.Draw(img)
    r = random.Random(8)
    for _ in range(170):  # blow holes
        x, y, s = r.uniform(0, w), r.uniform(0, h), r.uniform(0.6, 2.8)
        d.ellipse((x - s, y - s, x + s, y + s), fill=(74, 72, 68))
    return img


def panel(z, mat, pts, out, col=(1, 1, 1), uv=((0, 1), (1, 1), (1, 0), (0, 0))):
    z.quad(mat, pts, list(uv), col, out)


def build():
    z = Zone("utility box")
    # The plinth, its top edge chamfered.
    w, d, c = HALF + 0.05, DEEP + 0.05, 0.022
    for a, b, out in (((-w, d), (w, d), (0, 0, 1)), ((w, d), (w, -d), (1, 0, 0)), ((w, -d), (-w, -d), (0, 0, -1)), ((-w, -d), (-w, d), (-1, 0, 0))):
        o, k = V(*out), abs(b[0] - a[0]) + abs(b[1] - a[1])
        s = rng.random()
        p = lambda q, y, i=0.0: V(q[0] - math.copysign(i, q[0]), y, q[1] - math.copysign(i, q[1]))
        uv = lambda v0, v1: ((s, v1), (s + k / 1.3, v1), (s + k / 1.3, v0), (s, v0))
        panel(z, "concrete", [p(a, 0), p(b, 0), p(b, PLINTH - c), p(a, PLINTH - c)], o, uv=uv(0.04, 1))
        panel(z, "concrete", [p(a, PLINTH - c), p(b, PLINTH - c), p(b, PLINTH, c), p(a, PLINTH, c)], o + Y, (1.12,) * 3, uv(0, 0.04))
    panel(z, "concrete", [V(-w + c, PLINTH, d - c), V(w - c, PLINTH, d - c), V(w - c, PLINTH, -d + c), V(-w + c, PLINTH, -d + c)], Y, uv=((0, 0.5), (0.9, 0.5), (0.9, 0), (0, 0)))
    # A bead of grey sealant and the cabinet's recessed skirt.
    z.box("dark", (0, PLINTH + 0.006, 0), (2 * HALF - 0.03, 0.012, 2 * DEEP - 0.03), (0.30, 0.29, 0.28))
    z.box("steel", (0, PLINTH + 0.05, 0), (2 * HALF - 0.05, 0.09, 2 * DEEP - 0.05), shade(STEEL, 0.62))
    y0, y1 = PLINTH + 0.085, TOP - 0.10
    x, q = HALF, DEEP
    panel(z, "side", [V(-x, y0, -q), V(-x, y0, q), V(-x, y1, q), V(-x, y1, -q)], (-1, 0, 0))
    panel(z, "side", [V(x, y0, q), V(x, y0, -q), V(x, y1, -q), V(x, y1, q)], (1, 0, 0), uv=((1, 1), (0, 1), (0, 0), (1, 0)))
    panel(z, "side", [V(x, y0, -q), V(-x, y0, -q), V(-x, y1, -q), V(x, y1, -q)], (0, 0, -1))
    panel(z, "steel", [V(-x, y0, q), V(x, y0, q), V(x, y1, q), V(-x, y1, q)], (0, 0, 1), shade(STEEL, 0.45))
    panel(z, "steel", [V(-x, y0, q), V(x, y0, q), V(x, y0, -q), V(-x, y0, -q)], -Y, shade(STEEL, 0.4))
    # Folded corner seams.
    for sx in (-1, 1):
        for sz in (-1, 1):
            z.tube("steel", [(sx * x, y0, sz * q), (sx * x, y1, sz * q)], 0.006, shade(STEEL, 1.08), 8)
    # The door stands proud with a turned edge, a dark gap round it.
    dx, a, b, f = x - 0.012, y0 + 0.035, y1 - 0.045, q + 0.030
    panel(z, "door", [V(-dx, a, f), V(dx, a, f), V(dx, b, f), V(-dx, b, f)], (0, 0, 1))
    for pts, o in (([V(-dx, a, q), V(-dx, a, f), V(-dx, b, f), V(-dx, b, q)], (-1, 0, 0)), ([V(dx, a, q), V(dx, a, f), V(dx, b, f), V(dx, b, q)], (1, 0, 0)),
                   ([V(-dx, b, q), V(dx, b, q), V(dx, b, f), V(-dx, b, f)], (0, 1, 0)), ([V(-dx, a, q), V(dx, a, q), V(dx, a, f), V(-dx, a, f)], (0, -1, 0))):
        panel(z, "steel", pts, o, shade(STEEL, 0.85))
    for pts in ([(-dx, a, f), (dx, a, f)], [(dx, a, f), (dx, b, f)], [(dx, b, f), (-dx, b, f)], [(-dx, b, f), (-dx, a, f)]):
        z.tube("steel", [V(*p) - V(0, 0, 0.004) for p in pts], 0.0052, shade(STEEL, 1.15), 8)
    for y in (a + 0.14, (a + b) / 2, b - 0.14):  # hinges
        z.tube("steel", [(dx + 0.010, y - 0.055, f - 0.010), (dx + 0.010, y + 0.055, f - 0.010)], 0.010, shade(STEEL, 1.05), 10)
    # The roof: a folded cap sloping to the front, with a drip edge.
    ox, of, ob = x + 0.03, q + 0.085, q + 0.03
    lo, front, back = y1 - 0.005, TOP - 0.015, TOP + 0.035
    P = {k: V(*p) for k, p in dict(a=(-ox, lo, of), b=(ox, lo, of), c=(ox, lo, -ob), d=(-ox, lo, -ob), e=(-ox, front, of - 0.03), f=(ox, front, of - 0.03), g=(ox, back, -ob), h=(-ox, back, -ob)).items()}
    for k, o, t in (("abfe", (0, 0, 1), 1.0), ("bcgf", (1, 0, 0), 0.92), ("cdhg", (0, 0, -1), 0.9), ("daeh", (-1, 0, 0), 0.92), ("efgh", (0, 1, 0.1), 1.06), ("abcd", (0, -1, 0), 0.4)):
        panel(z, "side", [P[i] for i in k], o, (t,) * 3, ((0, 0.40), (1, 0.40), (1, 0.32), (0, 0.32)) if k != "efgh" else ((0, 0.8), (1, 0.8), (1, 0.3), (0, 0.3)))
    for k in ("ab", "ef", "ae", "bf", "fg", "eh", "gh"):
        z.tube("steel", [P[k[0]], P[k[1]]], 0.005, shade(STEEL, 1.12), 8)
    # The police panel: a small raised door of its own, with a lock.
    px, py = 0.10, b - 0.27
    z.box("dark", (px, py, f + 0.004), (0.39, 0.215, 0.012), (0.10, 0.10, 0.10))
    z.soft("steel", (px, py, f + 0.017), (0.372, 0.198, 0.024), 0.007, shade(STEEL, 1.02), n=3)
    z.tube("steel", [(px - 0.196, py - 0.09, f + 0.016), (px - 0.196, py + 0.09, f + 0.016)], 0.008, STEEL, 10)
    z.tube("steel", [(px - 0.11, py, f + 0.028), (px - 0.11, py, f + 0.034)], 0.016, shade(STEEL, 0.8), 16)
    z.box("dark", (px - 0.11, py, f + 0.0345), (0.004, 0.014, 0.001), (0.05, 0.05, 0.05))
    # Handle on its plate, the main lock and four screws.
    hx, hy = -0.46, (a + b) / 2 - 0.02
    z.soft("steel", (hx, hy + 0.06, f + 0.005), (0.045, 0.16, 0.012), 0.004, shade(STEEL, 0.92), n=3)
    z.tube("steel", [(hx, hy + 0.09, f), (hx, hy + 0.09, f + 0.045), (hx + 0.006, hy + 0.085, f + 0.062), (hx + 0.03, hy + 0.075, f + 0.066), (hx + 0.045, hy + 0.05, f + 0.066), (hx + 0.045, hy - 0.20, f + 0.066)], 0.0115, shade(STEEL, 1.1), 12)
    z.tube("brass", [(hx + 0.095, hy + 0.06, f), (hx + 0.095, hy + 0.06, f + 0.010)], 0.014, (0.70, 0.56, 0.28), 16)
    for ux, uy in ((0.075, 0.13), (0.115, 0.13), (0.075, -0.02), (0.115, -0.02)):
        z.tube("dark", [(hx + ux, hy + uy, f), (hx + ux, hy + uy, f + 0.004)], 0.005, (0.25, 0.24, 0.23), 8)
    # Five banks of pressed louvres, open at the foot of each.
    for i in range(5):
        lx = -0.17 + i * 0.137
        for k in range(14):
            ly = a + 0.21 + k * 0.0345
            z.box("dark", (lx, ly - 0.011, f + 0.001), (0.080, 0.007, 0.003), (0.03, 0.03, 0.03), faces="Z")
            n = 10
            rows = []
            for s in range(n + 1):
                u = -1 + 2 * s / n
                g = max(0.0, 1 - abs(u) ** 5)
                rows.append([V(lx + u * 0.044, ly - 0.009 + t * 0.021 * (0.35 + 0.65 * g), f + 0.0135 * g * o) for t, o in ((0, 1.0), (0.35, 0.95), (0.7, 0.6), (1.0, 0.0))])
            pts = [p for r in rows for p in r]
            nrm = []
            for s in range(n + 1):
                for t in range(4):
                    e = rows[min(s + 1, n)][t] - rows[max(s - 1, 0)][t]
                    g = rows[s][min(t + 1, 3)] - rows[s][max(t - 1, 0)]
                    m = np.cross(e, g)
                    m = m / (np.linalg.norm(m) or 1)
                    nrm.append(m if m[2] >= 0 else -m)
            tris = [t for s in range(n) for q_ in range(3) for t in ((s * 4 + q_, s * 4 + 4 + q_, s * 4 + 5 + q_), (s * 4 + q_, s * 4 + 5 + q_, s * 4 + 1 + q_))]
            z._closed("steel", pts, nrm, shade(STEEL, 1.18), tris)
    # Lifting eyes on the roof, and a conduit up the back.
    for sx in (-1, 1):
        y = back - 0.02
        z.tube("steel", [(sx * 0.42 + 0.028 * math.cos(t), y + 0.028 * math.sin(t), -0.12) for t in (math.pi * i / 10 for i in range(11))], 0.007, STEEL, 8)
    z.tube("steel", [(0.32, 0, -d - 0.045), (0.32, 1.15, -d - 0.045), (0.32, 1.22, -d - 0.02), (0.32, 1.24, -q)], 0.028, (0.55, 0.56, 0.56), 14)
    for y in (0.30, 0.95):
        z.box("steel", (0.32, y, -d - 0.036), (0.10, 0.03, 0.045 if y < 0.5 else 0.09), (0.50, 0.51, 0.51))


def main():
    build()
    marks = [(150, 170, 380, 480), (90, 420, 250, 700)]
    kit.write({"door": kit.jpeg(metal(1024, 1200, 5, []), 90), "side": kit.jpeg(metal(768, 1200, 15, marks), 90), "concrete": kit.jpeg(concrete(1024, 512), 88)}, "scripts/make-embassy-utility-box.py")
    if "--solids" in sys.argv:
        at = V(32, 0, -7.15)
        rows = [("stone", (-HALF - 0.05, 0, -DEEP - 0.05), (HALF + 0.05, PLINTH, DEEP + 0.05)), ("metal", (-HALF, PLINTH, -DEEP), (HALF, TOP - 0.1, DEEP + 0.03)),
                ("metal", (-HALF - 0.03, TOP - 0.1, -DEEP - 0.03), (HALF + 0.03, TOP + 0.01, DEEP + 0.085))]
        out = [{"name": n, "pos": [round(float((p + q) / 2 + o), 4) for p, q, o in zip(a, b, at)], "size": [round(q - p, 4) for p, q in zip(a, b)]} for n, a, b in rows]
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(out))


if __name__ == "__main__":
    main()
