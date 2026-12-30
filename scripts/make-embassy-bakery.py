#!/usr/bin/env python3
"""Tiles the bakery's floor and stocks it: assets/embassy-bakery.glb.

    python3 scripts/make-embassy-bakery.py   (numpy and pillow; from the repository root)

It shares the mesh and glTF helpers of make-embassy-bookstore.py. The model
stands at (5.45, 0, 12) and holds the patterned cement tiles, the goods on the
three shelves behind the counter, those in the glass case, and the bronze strips
in its doorway and that of the law office next door. All of it is
drawn here; the tile is a common historic pattern of stars in scalloped rounds.
"""

import importlib.util
import math
import random
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("bookstore", HERE / "make-embassy-bookstore.py")
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)
V, Y, Zone, shade = kit.V, kit.Y, kit.Zone, kit.shade

kit.OUT = HERE.parent / "assets" / "embassy-bakery.glb"
kit.ORIGIN = np.zeros(3)
ORIGIN = V(5.45, 0, 12)
rng = random.Random(1911)
kit.MATERIALS = {
    "bronze": (None, 0.55, 0.42, None),
    "tiles": ("tiles", 0, 0.42, None), "border": ("border", 0, 0.42, None), "crust": (None, 0, 0.62, None), "sugar": (None, 0, 0.35, None),
    "plain": (None, 0, 0.75, None), "wicker": (None, 0, 0.85, None), "fruit": (None, 0, 0.22, None), "steel": (None, 0.7, 0.35, None),
    "leaf": (None, 0, 0.55, None), "ceramic": (None, 0, 0.25, None),
}
GOLD, BROWN, DARK, PALE = (0.86, 0.56, 0.24), (0.64, 0.34, 0.12), (0.36, 0.17, 0.07), (0.94, 0.78, 0.50)
CREAM, CHOC, PINK, RED = (0.97, 0.94, 0.87), (0.20, 0.10, 0.06), (0.95, 0.62, 0.68), (0.75, 0.07, 0.10)


# ------------------------------------------------------------------- tiles
def aged(img, seed):
    """Slight wear and mottling, as pressed cement has."""
    a = np.asarray(img, float) / 255
    h, w = a.shape[:2]
    n = kit.noise(w, h, 12, max(2, 12 * h // w), seed) * 0.6 + kit.noise(w, h, 90, max(2, 90 * h // w), seed + 1) * 0.4
    a = a * (0.90 + 0.14 * n)[..., None]
    return Image.fromarray((np.clip(a, 0, 1) * 255).astype(np.uint8))


INKS = {"cream": (232, 223, 196), "grey": (150, 146, 142), "black": (38, 37, 38), "red": (142, 40, 34), "joint": (120, 114, 104)}


def tiles():
    """Two by two 20 cm tiles: a star on one corner, a black square on the next."""
    k, n = 4, 256  # supersampling and pixels a tile
    s = n * k
    img = Image.new("RGB", (2 * s, 2 * s), INKS["grey"])
    d = ImageDraw.Draw(img)

    def disc(x, y, r, ink):
        d.ellipse((x - r, y - r, x + r, y + r), fill=INKS[ink])

    for i in range(-1, 4):
        for j in range(-1, 4):
            x, y = i * s, j * s
            if (i + j) % 2:
                r = 0.27 * s
                d.polygon([(x - r, y), (x, y - r), (x + r, y), (x, y + r)], fill=INKS["black"])
                continue
            disc(x, y, 0.52 * s, "cream")
            for q in range(8):
                a = q * math.pi / 4
                reach, r = (0.37, 0.32) if q % 2 == 0 else (0.43, 0.20)
                disc(x + math.cos(a) * reach * s, y + math.sin(a) * reach * s, r * s, "cream")
            for q in range(8):
                a = q * math.pi / 4
                b = a + math.pi / 4
                p, w = 0.225 * s, 0.225 * s
                one, two = (math.cos(a) * p, math.sin(a) * p), (math.cos(b) * w, math.sin(b) * w)
                d.polygon([(x, y), (x + one[0], y + one[1]), (x + one[0] + two[0], y + one[1] + two[1]), (x + two[0], y + two[1])],
                          fill=INKS["black" if q % 2 == 0 else "grey"])
    for i in range(3):
        for a in ((i * s - 5, 0, i * s + 5, 2 * s), (0, i * s - 5, 2 * s, i * s + 5)):
            d.rectangle(a, fill=INKS["joint"])
    return aged(img.resize((2 * n, 2 * n), Image.LANCZOS), 5)


def border():
    """A 20 cm length of edging, its outer edge at the top."""
    k, w, h = 4, 256, 256
    img = Image.new("RGB", (w * k, h * k), INKS["cream"])
    d = ImageDraw.Draw(img)
    W, H = w * k, h * k
    top, low = 0.27, 0.77
    # Grey ribbons lean across the band; black lozenges sit between them.
    p = W / 4
    slant = (low - top) * H * 0.75
    for i in range(-4, 9):
        x = i * p
        d.polygon([(x, top * H), (x + p * 0.42, top * H), (x + p * 0.42 + slant, low * H), (x + slant, low * H)], fill=INKS["grey"])
        for q in (0.17, 0.5, 0.83):
            cx, cy = x + p * 0.71 + slant * q, (top + (low - top) * q) * H
            r = p * 0.30
            d.polygon([(cx - r * 0.25, cy - r), (cx + r * 0.85, cy - r * 0.1), (cx + r * 0.25, cy + r), (cx - r * 0.85, cy + r * 0.1)], fill=INKS["black"])
    for a, b, ink in ((0, 0.10, "black"), (0.10, 0.15, "grey"), (0.15, 0.20, "red"), (0.20, 0.27, "cream"), (low, 0.84, "cream"), (0.84, 0.89, "red"), (0.89, 0.92, "cream"), (0.92, 1, "black")):
        d.rectangle((0, a * H, W, b * H), fill=INKS[ink])
    d.rectangle((0, 0, 5, H), fill=INKS["joint"])
    return aged(img.resize((w, h), Image.LANCZOS), 9)


def floor(z):
    x0, x1, z0, z1, wide, y = 1.105, 9.80, 9.20, 14.18, 0.22, 0.014
    cx0, cx1, cz0, cz1 = 3.99, 8.61, 11.84, 12.56  # the counter's foot
    rep = 0.4

    def field(a, b, c, d):
        q = lambda x, zz: ((x - x0 - wide) / rep, (zz - z0 - wide) / rep)
        z.quad("tiles", [(a, y, c), (b, y, c), (b, y, d), (a, y, d)], [q(a, c), q(b, c), q(b, d), q(a, d)], (1, 1, 1), Y)

    def frame(a, b, c, d, inward):
        """A mitred border round a rectangle, growing in or out of it."""
        s = wide * inward
        outer = [V(a, y, c), V(b, y, c), V(b, y, d), V(a, y, d)]
        inner = [V(a + s, y, c + s), V(b - s, y, c + s), V(b - s, y, d - s), V(a + s, y, d - s)]
        for i in range(4):
            j = (i + 1) % 4
            along = (outer[j] - outer[i]) / np.linalg.norm(outer[j] - outer[i])
            u = lambda p: float((p - outer[i]) @ along) / 0.2
            z.quad("border", [outer[i], outer[j], inner[j], inner[i]], [(u(outer[i]), 0), (u(outer[j]), 0), (u(inner[j]), 1), (u(inner[i]), 1)], (1, 1, 1), Y)

    frame(x0, x1, z0, z1, 1)
    frame(cx0, cx1, cz0, cz1, -1)
    a, b, c, d = x0 + wide, x1 - wide, z0 + wide, z1 - wide
    e, f, g, h = cx0 - wide, cx1 + wide, cz0 - wide, cz1 + wide
    for r in ((a, b, c, g), (a, b, h, d), (a, e, g, h), (f, b, g, h)):
        field(*r)
    # The doorstep, through the thickness of the wall.
    field(1.105, 2.995, 8.80, z0)


# ------------------------------------------------------------------- goods
class Item:
    """Built round the origin, then stamped on a shelf as often as needed."""

    def __init__(self, build, *args):
        keep = Zone.all
        Zone.all = []
        z = Zone("item")
        build(z, *args)
        Zone.all = keep
        self.parts = {m: tuple(np.array(a) for a in p) for m, p in z.parts.items()}

    def put(self, z, x, y, zz, yaw=0.0, k=1.0, tilt=0.0, tone=1.0):
        R = kit.rot(yaw, tilt)
        for m, (pos, nrm, uv, col, idx) in self.parts.items():
            p = z.parts.setdefault(m, ([], [], [], [], []))
            base = len(p[0])
            p[0].extend(pos * k @ R.T + V(x, y, zz) - ORIGIN)
            p[1].extend(nrm @ R.T)
            p[2].extend(uv)
            p[3].extend(np.clip(col * tone, 0, 1))
            p[4].extend((idx + base).tolist())


def bake(z, start, top=GOLD, side=BROWN, seed=0.0, flour=0.0):
    """Colours dough added since `start`: dark where it rose, pale below."""
    for m, p in z.parts.items():
        for i in range(start.get(m, 0), len(p[0])):
            q, n = np.asarray(p[0][i]), np.asarray(p[1][i])
            w = 0.5 + 0.5 * math.sin(q[0] * 61 + seed) * math.sin(q[2] * 53 + seed * 2) * math.cos(q[1] * 47)
            up = max(0.0, float(n[1]))
            c = np.array(PALE) * (1 - up * 0.75 - 0.25 * w) + np.array(side if w > 0.6 else top) * (up * 0.75 + 0.25 * w)
            c = c * (1 - flour * up * w) + np.array(CREAM) * flour * up * w
            p[3][i] = kit.lin(tuple(np.clip(c, 0, 1)))


def mark(z):
    return {m: len(p[0]) for m, p in z.parts.items()}


def ball(z, mat, c, r, col, flat=1.0, sides=12):
    n = max(4, sides // 2)
    z.lathe(mat, [(r * math.sin(math.pi * i / n), r * flat * (1 - math.cos(math.pi * i / n))) for i in range(n + 1)], V(*c) - Y * r * flat, col, sides)


def croissant(z):
    at = mark(z)
    n = 35
    path, radii = [], []
    for i in range(n + 1):
        t = -1 + 2 * i / n
        a = t * 1.75
        fat = 0.031 * (1 - abs(t) ** 1.25) + 0.006
        ridge = 0.86 + 0.30 * (1 - (abs(t) * 3.5 % 1.0))
        radii.append(fat * ridge)
        path.append(V(math.sin(a) * 0.056, fat * 0.92, -math.cos(a) * 0.066 + 0.03))
    z.tube("crust", path, radii, GOLD, 9)
    bake(z, at, (0.80, 0.47, 0.17), (0.50, 0.24, 0.08), 1)
    # Each turn of the roll bakes dark on its crest and stays pale in the fold.
    col = z.parts["crust"][3]
    for i in range(n + 1):
        crest = 1 - (abs(-1 + 2 * i / n) * 3.5 % 1.0)
        for k in range(9):
            j = at.get("crust", 0) + i * 9 + k
            col[j] = tuple(c * (1.45 - 0.95 * crest) for c in col[j])


def baguette(z):
    at = mark(z)
    n = 22
    path = [V(0, 0.034, -0.29 + 0.58 * i / n) for i in range(n + 1)]
    z.tube("crust", path, [0.036 * (1 - abs(2 * i / n - 1) ** 5) ** 0.5 * (1 + 0.05 * math.sin(i * 2.3)) + 0.003 for i in range(n + 1)], GOLD, 9)
    bake(z, at, GOLD, BROWN, 2, 0.25)
    for i in range(5):
        c = -0.21 + i * 0.105
        z.tube("plain", [V(-0.013 + 0.026 * q / 6, 0.0665 + 0.004 * math.sin(math.pi * q / 6), c - 0.035 + 0.07 * q / 6) for q in (0, 2, 4, 6)], [0.001, 0.007, 0.007, 0.001], (0.95, 0.80, 0.55), 5)


def pretzel(z):
    at = mark(z)
    pts = []
    for i in range(61):
        t = -1 + 2 * i / 60
        a = t * math.pi * 1.32
        r = 0.075 - 0.028 * max(0, abs(t) - 0.62) / 0.38
        x = math.sin(a) * r * (1.05 if abs(t) < 0.62 else 1.0)
        zz = math.cos(a) * r - 0.05 * max(0, abs(t) - 0.62)
        pts.append(V(x, 0.014 + (0.012 if t > 0.66 else 0.004 if t < -0.66 else 0), zz))
    z.tube("crust", pts[::2], [0.0135 - 0.005 * (abs(-1 + 2 * i / 60)) ** 2 for i in range(0, 61, 2)], BROWN, 7)
    bake(z, at, BROWN, DARK, 3)
    for i in range(12):
        p = pts[8 + (i * 7) % 45]
        z.box("sugar", p + V(rng.uniform(-0.007, 0.007), 0.0125, rng.uniform(-0.007, 0.007)), (0.0035, 0.003, 0.0035), CREAM, kit.rot(rng.random() * 3))


def swirl(z):
    """A cinnamon roll with a glaze."""
    at = mark(z)
    pts = [V(math.cos(a) * (0.008 + 0.0068 * a), 0.026 - 0.0003 * a, math.sin(a) * (0.008 + 0.0068 * a)) for a in (i * 0.28 for i in range(24 + 5))]
    z.tube("crust", pts, [0.0245 - 0.0002 * i for i in range(len(pts))], GOLD, 9)
    bake(z, at, GOLD, BROWN, 4)
    z.tube("sugar", [p * V(0.93, 1, 0.93) + Y * 0.0205 for p in pts[2:-4]], [0.008 + 0.002 * math.sin(i * 1.9) for i in range(len(pts) - 6)], CREAM, 7)


def doughnut(z, glaze, dots):
    at = mark(z)
    ring = lambda r, y, n=18: [V(math.cos(math.tau * i / n) * r, y, math.sin(math.tau * i / n) * r) for i in range(n + 1)]
    z.tube("crust", ring(0.034, 0.02), 0.0205, GOLD, 8, False)
    bake(z, at, GOLD, BROWN, 5)
    z.tube("sugar", ring(0.034, 0.0245), [0.0188 + 0.0012 * math.sin(i * 1.7) for i in range(19)], glaze, 8, False)
    for i in range(12 if dots else 0):
        a, r = rng.random() * math.tau, 0.034 + rng.uniform(-0.010, 0.010)
        z.box("sugar", (math.cos(a) * r, 0.0425 - abs(r - 0.034) * 0.35, math.sin(a) * r), (0.007, 0.0022, 0.0022), rng.choice(((0.95, 0.80, 0.2), (0.3, 0.65, 0.85), CREAM, RED)), kit.rot(rng.random() * 3))


def muffin(z, dome, dots):
    n = 12
    for i in range(n):
        a, b = math.tau * i / n, math.tau * (i + 1) / n
        p = lambda t, r, y: V(math.cos(t) * r, y, math.sin(t) * r)
        m = (a + b) / 2
        for u, v in ((a, m), (m, b)):
            r = (0.026, 0.035) if u == a else (0.024, 0.033)
            s = (0.024, 0.033) if u == a else (0.026, 0.035)
            z.quad("plain", [p(u, r[0], 0), p(v, s[0], 0), p(v, s[1], 0.042), p(u, r[1], 0.042)], [(0, 0)] * 4, (0.90, 0.86, 0.78), p(m, 1, 0))
    at = mark(z)
    z.lathe("crust", [(0.030, 0.036), (0.044, 0.044), (0.043, 0.056), (0.030, 0.071), (0.014, 0.077), (0, 0.078)], (0, 0, 0), dome, 14)
    bake(z, at, dome, shade(dome, 0.7), 6)
    for i in range(7):
        a, r = i * 2.4, 0.009 * math.sqrt(i + 0.3)
        ball(z, "fruit", (math.cos(a) * r, 0.077 - r * r * 13, math.sin(a) * r), 0.0058, dots, 0.8, 5)


def tart(z, fruit, count, size):
    at = mark(z)
    z.lathe("crust", [(0, 0), (0.040, 0), (0.050, 0.022), (0.046, 0.024), (0.041, 0.017)], (0, 0, 0), GOLD, 18)
    bake(z, at, GOLD, BROWN, 7)
    z.lathe("sugar", [(0.0425, 0.018), (0.02, 0.020), (0, 0.020)], (0, 0, 0), (0.97, 0.88, 0.58), 20)
    for i in range(count):
        a, r = i * 2.399, 0.037 * math.sqrt((i + 0.4) / count)
        ball(z, "fruit", (math.cos(a) * r, 0.021 + size * 0.7, math.sin(a) * r), size, shade(fruit, rng.uniform(0.8, 1.2)), 1, 6)


def eclair(z):
    at = mark(z)
    path = [V(0, 0.018, -0.062 + 0.124 * i / 14) for i in range(15)]
    r = [0.019 * max(0.25, 1 - abs(i / 7 - 1) ** 4) ** 0.5 for i in range(15)]
    z.tube("crust", path, r, GOLD, 12)
    bake(z, at, GOLD, BROWN, 8)
    z.tube("sugar", [p + Y * 0.006 for p in path[1:-1]], [q * 0.86 for q in r[1:-1]], CHOC, 12)
    z.tube("sugar", [V(0.006 * math.sin(i * 1.6), 0.0405, -0.045 + i * 0.0045) for i in range(21)], 0.0014, CREAM, 3)


def macaron(z, col):
    for y0, s in ((0.0, 1), (0.016, 1)):
        z.lathe("plain", [(0, y0), (0.019, y0), (0.0215, y0 + 0.004), (0.020, y0 + 0.009), (0.010, y0 + 0.0125), (0, y0 + 0.013)], (0, 0, 0), col, 11)
    z.lathe("sugar", [(0.0185, 0.0115), (0.0195, 0.014), (0.0185, 0.0165)], (0, 0, 0), CREAM, 11)


def round_loaf(z, flour, spiral):
    at = mark(z)
    n, m = 32, 9
    pts, nrm, tris = [], [], []
    for i in range(m + 1):
        a = math.pi / 2 * i / m
        for k in range(n):
            t = math.tau * k / n
            cut = max(0, 1 - abs(math.sin(t * 2 + (a * 2.0 if spiral else 0))) * 7) * math.sin(a * 2) if i else 0
            r = 0.115 * math.cos(a) ** 0.72 * (1 + 0.025 * math.sin(3 * t + 1))
            y = 0.085 * math.sin(a) - 0.010 * cut
            pts.append(V(math.cos(t) * r, y, math.sin(t) * r))
            d = V(math.cos(t) * math.cos(a), math.sin(a) + 0.05, math.sin(t) * math.cos(a))
            nrm.append(d / np.linalg.norm(d))
    for i in range(m):
        for k in range(n):
            a, b = i * n + k, i * n + (k + 1) % n
            tris += [(a, b, b + n), (a, b + n, a + n)]
    z._closed("crust", pts, nrm, GOLD, tris)
    bake(z, at, BROWN if not flour else GOLD, DARK if not flour else BROWN, 9, flour)


def tin_loaf(z, top, seeds):
    at = mark(z)

    def rise(p):
        t = max(0.0, p[1] / 0.06)
        return V(p[0] * (1 + 0.10 * t), p[1] + 0.012 * t * math.cos(p[2] * 13), p[2] * (1 + 0.03 * t))

    z.soft("crust", (0, 0.06, 0), (0.105, 0.115, 0.24), 0.035, top, n=9, bend=rise)
    bake(z, at, top, shade(top, 0.65), 10)
    for _ in range(40 if seeds else 0):
        x, q = rng.uniform(-0.04, 0.04), rng.uniform(-0.10, 0.10)
        z.box("plain", (x, 0.127 + 0.012 * math.cos(q * 13) - abs(x) * 0.16, q), (0.004, 0.003, 0.007), (0.93, 0.86, 0.66), kit.rot(rng.random() * 3), faces="xXYzZ")


def basket(z, w, d, h):
    """Woven willow: ropes round stakes, a liner of linen inside."""
    n = 28

    def rim(k, y):
        out = []
        for i in range(n + 1):
            a = math.tau * i / n
            c, s = math.cos(a), math.sin(a)
            q = (abs(c) ** 4 + abs(s) ** 4) ** -0.25
            g = 0.86 + 0.14 * y / h
            wave = 0.004 * (1 if (i + k) % 2 else -1)
            out.append(V(c * q * (w / 2 * g + wave), y, s * q * (d / 2 * g + wave)))
        return out

    rows = int(h / 0.013)
    for k in range(rows):
        z.tube("wicker", rim(k, 0.007 + k * 0.013), 0.0072, shade((0.66, 0.46, 0.25), rng.uniform(0.82, 1.12)), 5, False)
    z.tube("wicker", rim(0, h + 0.004), 0.011, (0.58, 0.38, 0.19), 7, False)
    z.box("plain", (0, h * 0.45, 0), (w * 0.80, 0.006, d * 0.80), CREAM)


def stand(z, r, h):
    z.lathe("ceramic", [(0, 0), (0.06, 0), (0.055, 0.008), (0.014, 0.022), (0.012, h - 0.02), (0.05, h - 0.008), (r, h - 0.006), (r + 0.006, h + 0.004), (r, h + 0.003), (0, h)], (0, 0, 0), (0.95, 0.94, 0.91), 40)


def cake(z, ice, top):
    """An iced layer cake on a stand, one slice taken out."""
    stand(z, 0.135, 0.075)
    r, y0, y1 = 0.105, 0.078, 0.188
    a0, a1 = 0.55, math.tau
    z.lathe("sugar", [(r, y0), (r + 0.002, y0 + 0.01), (r, y1 - 0.008), (r - 0.008, y1), (0, y1)], (0, 0, 0), ice, 44, a0, a1)
    for a in (a0, a1):
        d = V(math.sin(a), 0, -math.cos(a))
        out = V(-d[2], 0, d[0]) * (1 if a == a0 else -1)
        for q in range(7):
            lo, hi = y0 + (y1 - y0) * q / 7, y0 + (y1 - y0) * (q + 1) / 7
            c = ice if q in (2, 4, 6) else (0.90, 0.70, 0.42) if top != CHOC else (0.30, 0.16, 0.09)
            z.quad("plain", [Y * lo, d * r + Y * lo, d * r + Y * hi, Y * hi], [(0, 0)] * 4, c, -out)
    for i in range(12):
        a = a0 + (a1 - a0) * (i + 0.5) / 12
        c = V(math.sin(a) * 0.085, y1, -math.cos(a) * 0.085)
        z.lathe("sugar", [(0.015, 0), (0.016, 0.006), (0.010, 0.013), (0.005, 0.021), (0, 0.024)], c, CREAM, 10)
        ball(z, "fruit", c + Y * 0.026, 0.0085, top, 1, 9)
    for i in range(30):
        a = a0 + (a1 - a0) * (i + 0.5) / 30
        ball(z, "sugar", (math.sin(a) * (r + 0.002), y0 + 0.006, -math.cos(a) * (r + 0.002)), 0.0085, CREAM, 1, 7)


def bag(z, tone):
    """A folded kraft bag with a paper label."""
    z.soft("plain", (0, 0.10, 0), (0.13, 0.20, 0.075), 0.012, tone, n=4, bend=lambda p: V(p[0], p[1], p[2] * (1.0 - 0.75 * max(0, p[1] / 0.10) ** 2)))
    z.box("plain", (0, 0.212, 0), (0.128, 0.026, 0.016), shade(tone, 0.88))
    z.box("plain", (0, 0.095, -0.0378), (0.075, 0.075, 0.0012), CREAM)
    z.lathe("plain", [(0.018, 0), (0.018, 0.001), (0, 0.001)], (0, 0, 0), RED, 4)
    z.box("plain", (0, 0.108, -0.0386), (0.05, 0.010, 0.0006), (0.36, 0.12, 0.13))
    z.box("plain", (0, 0.088, -0.0386), (0.04, 0.004, 0.0006), (0.45, 0.40, 0.35))


def jar(z, fill, lid):
    z.lathe("fruit", [(0, 0), (0.034, 0), (0.038, 0.006), (0.038, 0.072), (0.031, 0.083), (0.031, 0.088)], (0, 0, 0), fill, 16)
    z.lathe("plain", [(0.0385, 0.022), (0.0385, 0.058)], (0, 0, 0), CREAM, 16)
    z.lathe("plain", [(0.035, 0.084), (0.035, 0.102), (0.032, 0.105), (0, 0.105)], (0, 0, 0), lid, 16)


def tray(z, w, d):
    z.box("plain", (0, 0.006, 0), (w, 0.012, d), (0.50, 0.34, 0.19))
    for s in (-1, 1):
        z.box("plain", (s * (w / 2 - 0.006), 0.016, 0), (0.012, 0.022, d), (0.45, 0.30, 0.16))
        z.box("plain", (0, 0.016, s * (d / 2 - 0.006)), (w, 0.022, 0.012), (0.45, 0.30, 0.16))


def card(z):
    """A little slate price card."""
    R = kit.rot(0, -0.25)
    z.box("plain", (0, 0.022, 0), (0.07, 0.042, 0.004), (0.08, 0.085, 0.09), R)
    for y, w in ((0.030, 0.045), (0.018, 0.03)):
        z.box("plain", V(0, 0.0, 0) + R @ V(0, y - 0.0, -0.0024) + V(0, 0, 0), (w, 0.004, 0.0006), CREAM, R)


def stock():
    I = Item
    croissants, baguettes, pretzels, rolls = I(croissant), I(baguette), I(pretzel), I(swirl)
    rings = [I(doughnut, PINK, True), I(doughnut, CHOC, True), I(doughnut, CREAM, False)]
    muffins = [I(muffin, (0.86, 0.60, 0.30), (0.14, 0.13, 0.36)), I(muffin, (0.36, 0.20, 0.11), CHOC)]
    tarts = [I(tart, RED, 17, 0.0088), I(tart, (0.16, 0.14, 0.38), 26, 0.0066), I(tart, (0.95, 0.55, 0.10), 12, 0.0100)]
    eclairs = I(eclair)
    sweets = [I(macaron, c) for c in (PINK, (0.70, 0.80, 0.50), (0.93, 0.80, 0.45), (0.55, 0.35, 0.25), (0.72, 0.60, 0.82))]
    loaves = [I(round_loaf, 0.75, False), I(round_loaf, 0.0, True), I(round_loaf, 0.35, True)]
    tins = [I(tin_loaf, GOLD, False), I(tin_loaf, (0.42, 0.24, 0.12), True)]
    bags = [I(bag, (0.72, 0.53, 0.34)), I(bag, (0.88, 0.84, 0.76))]
    jars = [I(jar, RED, (0.85, 0.80, 0.68)), I(jar, (0.90, 0.48, 0.08), (0.25, 0.35, 0.28)), I(jar, (0.25, 0.10, 0.28), (0.85, 0.80, 0.68)), I(jar, (0.88, 0.66, 0.18), (0.55, 0.12, 0.12))]
    cakes = [I(cake, CREAM, RED), I(cake, (0.30, 0.16, 0.10), CHOC), I(cake, PINK, (0.16, 0.14, 0.38))]
    wide, tall, flat, cards = I(basket, 0.62, 0.30, 0.10), I(basket, 0.27, 0.27, 0.20), I(tray, 0.60, 0.31), I(card)
    j = lambda a: rng.uniform(-a, a)

    def grid(z, items, x, y, nx, nz, sx, sz, k=1.0, yaw=0.0, wobble=0.15, back=14.0):
        for a in range(nx):
            for b in range(nz):
                rng.choice(items).put(z, x + (a - (nx - 1) / 2) * sx + j(0.004), y, back + (b - (nz - 1) / 2) * sz + j(0.004), yaw + j(wobble), k * (1 + j(0.05)), 0, 1 + j(0.10))

    def heap(z, item, x, y, w, d, layers, k, yaw=None):
        for q in range(layers):
            for a in range(4 - q % 2):
                for b in range(2):
                    item.put(z, x + (a - (3 - q % 2) / 2) * w / 4, y + q * 0.045, 14.0 + (b - 0.5) * d / 2, rng.random() * 6.28 if yaw is None else yaw + j(0.2), k, j(0.15), 1 + j(0.12))

    high, middle, low = 1.745, 1.245, 0.745
    xs = [9.2 - 0.36 - i * 0.725 for i in range(8)]  # from the viewer's left
    z = Zone("top shelf")
    tall.put(z, xs[0], high, 14.0)
    for q in range(9):
        baguettes.put(z, xs[0] + (q % 3 - 1) * 0.062, high + 0.27, 14.0 + (q // 3 - 1) * 0.062, j(0.5), 0.86, math.pi / 2 + j(0.12), 1 + j(0.1))
    cakes[0].put(z, xs[1], high, 14.0, 2.7)
    for a in range(3):
        loaves[a % 2 * 2].put(z, xs[2] - 0.22 + a * 0.22, high, 14.0, j(1), 0.92)
    grid(z, bags, xs[3], high, 4, 1, 0.16, 0.1, 1.15, 0, 0.08)
    cakes[1].put(z, xs[4], high, 14.0, 3.5)
    grid(z, tins, xs[5], high, 4, 1, 0.155, 0.1, 1.1, 0, 0.03)
    cakes[2].put(z, xs[6], high, 14.0, 2.5)
    wide.put(z, xs[7], high, 14.0)
    heap(z, croissants, xs[7], high + 0.055, 0.50, 0.24, 3, 1.15)

    z = Zone("middle shelf")
    wide.put(z, xs[0], middle, 14.0)
    heap(z, pretzels, xs[0], middle + 0.055, 0.50, 0.24, 3, 1.25)
    for i, (goods, nx, nz, k) in ((1, (rings, 6, 3, 1.05)), (3, (muffins, 6, 3, 1.05)), (5, ([rolls], 4, 2, 0.95)), (7, (tarts, 5, 3, 1.05))):
        flat.put(z, xs[i], middle, 14.0)
        grid(z, goods, xs[i], middle + 0.012, nx, nz, 0.56 / nx, 0.28 / nz, k)
        cards.put(z, xs[i], middle + 0.005, 13.835)
    for a in range(3):
        loaves[1].put(z, xs[2] - 0.22 + a * 0.22, middle, 14.0, j(2), 0.95)
    loaves[0].put(z, xs[2] - 0.11, middle + 0.075, 14.0, 0.4, 0.9)
    loaves[2].put(z, xs[2] + 0.11, middle + 0.075, 14.0, 1.4, 0.9)
    for q in range(3):
        for a in range(7 - q % 2):
            baguettes.put(z, xs[4] + (a - (6 - q % 2) / 2) * 0.078, middle + q * 0.055, 14.0, j(0.03), 0.62, 0, 1 + j(0.1))
    for q in range(2):
        for a in range(6):
            for b in range(3 if q == 0 else 1):
                jars[(a // 2 + q) % 4].put(z, xs[6] - 0.25 + a * 0.10, middle + q * 0.106, 13.90 + (b if q == 0 else 0.5) * 0.09, j(1))

    z = Zone("low shelf")
    for i, goods in enumerate((tins, loaves, bags, None, loaves, jars, tins, loaves)):
        if goods is None:
            wide.put(z, xs[i], low, 14.0)
            heap(z, croissants, xs[i], low + 0.055, 0.5, 0.24, 2, 1.15)
        elif goods is jars:
            for a in range(6):
                for b in range(1):
                    jars[a // 2].put(z, xs[i] - 0.25 + a * 0.10, low, 13.90 + b * 0.09, j(1))
        elif goods is loaves:
            for a in range(3):
                loaves[(a + i) % 3].put(z, xs[i] - 0.22 + a * 0.22, low, 14.0, j(2), 0.92)
        else:
            grid(z, goods, xs[i], low, 4, 1, 0.155, 0.1, 1.1, 0, 0.05)

    # The glass case, seen from both sides: one platter for each kind.
    z = Zone("glass case")
    y, c = 1.079, 12.15
    for x, goods, nx, nz, k in ((4.62, [croissants], 3, 2, 1.0), (5.18, tarts, 5, 4, 1.0), (5.74, [eclairs], 7, 2, 1.0), (6.24, rings, 4, 4, 0.98), (6.66, sweets, 5, 7, 1.0)):
        w = 0.52 if x < 6 else 0.42 if x < 6.5 else 0.30
        z.soft("ceramic", V(x, 1.073, c) - ORIGIN, (w, 0.012, 0.46), 0.005, (0.95, 0.94, 0.91), n=2)
        grid(z, goods, x, y, nx, nz, (w - 0.04) / nx, 0.44 / nz, k, 0.0, 0.12, c)
        cards.put(z, x, 1.052, 11.905)
    # Second tier of croissants, leaning on the first.
    for a in range(3):
        croissants.put(z, 4.62 + (a - 1) * 0.15, y + 0.058, c, j(0.3), 0.95)


def main():
    kit.ORIGIN = ORIGIN
    floor(Zone("floor"))
    strips = Zone("thresholds")
    kit.threshold(strips, 1.10, 3.00, 8.700, 0.014)
    kit.threshold(strips, -1.00, 0.90, 9.090, 0.012)  # the law office next door
    kit.ORIGIN = np.zeros(3)
    stock()
    kit.write({"tiles": kit.jpeg(tiles(), 92), "border": kit.jpeg(border(), 92)}, "scripts/make-embassy-bakery.py")


if __name__ == "__main__":
    main()
