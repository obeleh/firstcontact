#!/usr/bin/env python3
"""The fire station's port: assets/embassy-fire-arch.glb and embassy-fire-door.glb.

    python3 scripts/make-embassy-fire-port.py   (numpy and pillow; from the repository root)

The arch is in map coordinates and faces -z: limestone and gauged brick round
a sunburst fanlight. The door is one leaf in its own frame, as the client
draws it: hinge at x -0.9, meeting edge at x 0.9, both faces alike. It shares
the mesh and glTF helpers of make-embassy-bookstore.py. The enamel is a little
worn: dust at the foot, small chips on the edges and rubbed paint by the pull.
"""

import importlib.util
import math
import random
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("bookstore", HERE / "make-embassy-bookstore.py")
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)
V, Y, Zone, shade, WHITE = kit.V, kit.Y, kit.Zone, kit.shade, kit.WHITE
kit.ORIGIN = np.zeros(3)
rng = random.Random(1887)
kit.MATERIALS = {
    "leaf": ("leaf", 0, 0.42, None), "enamel": ("enamel", 0, 0.42, None), "stone": ("stone", 0, 0.88, None), "brick": ("stone", 0, 0.9, None),
    "glass": ("panes", 0.1, 0.08, None), "iron": (None, 0.5, 0.6, None), "brass": (None, 0.9, 0.34, None), "rubber": (None, 0, 0.9, None),
}
RED = (0.655, 0.135, 0.11)
IRON, BRASS = (0.10, 0.10, 0.105), (0.80, 0.62, 0.30)
LIME, BRICKS = (0.80, 0.745, 0.63), [(0.50, 0.235, 0.175), (0.44, 0.20, 0.155), (0.55, 0.265, 0.19), (0.47, 0.225, 0.18)]
MORTAR = (0.60, 0.56, 0.49)
CX, SPRING, FRONT = 37.0, 2.80, 9.0


def strip(z, mat, low, high, back, face, bevel, col, uv, ends=True, tone=None, cols=None):
    """A bar whose outline runs along `low` and back along `high`, standing
    from depth `back` out to `face`, with a bevel all round its face."""
    low, high = [np.array(p, float) for p in low], [np.array(p, float) for p in high]
    ring = low + high[::-1]
    n = len(ring)
    area = sum(ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1] for i in range(n))
    inner = []
    for i in range(n):
        a, b, c = ring[i - 1], ring[i], ring[(i + 1) % n]
        e, f = (b - a) / np.linalg.norm(b - a), (c - b) / np.linalg.norm(c - b)
        s = 1 if area > 0 else -1
        p, q = np.array([-e[1], e[0]]) * s, np.array([-f[1], f[0]]) * s
        inner.append(b + (p + q) * bevel / max(0.3, 1 + p @ q))
    out = 1 if face > back else -1
    at = lambda p, d: V(p[0], p[1], d)
    m = len(low)
    top, bottom = inner[:m], inner[m:][::-1]
    c = lambda p: shade(col, tone(p) if tone else 1.0)
    for i in range(m - 1):
        q = [top[i], top[i + 1], bottom[i + 1], bottom[i]]
        z.quad(mat, [at(p, face) for p in q], [uv(p) for p in q], [c(p) for p in q], (0, 0, out))
    for i in range(n):
        j = (i + 1) % n
        a, b, a1, b1 = ring[i], ring[j], inner[i], inner[j]
        mid = (a + b) / 2 - (a1 + b1) / 2
        away = V(mid[0], mid[1], 0)
        if np.linalg.norm(b - a) < 1e-6:
            continue
        lip = face - out * bevel
        z.quad(mat, [at(a, lip), at(b, lip), at(b1, face), at(a1, face)], [uv(a), uv(b), uv(b1), uv(a1)], [c(a), c(b), c(b1), c(a1)], away + V(0, 0, out * bevel))
        if abs(lip - back) > 1e-6:
            e = b - a
            flat = V(e[1], -e[0], 0)
            flat = flat if flat @ away > 0 else -flat
            k = abs(lip - back)
            shift = lambda p, d: (uv(p)[0] + d * abs(e[1]) / (np.linalg.norm(e) or 1), uv(p)[1] + d * abs(e[0]) / (np.linalg.norm(e) or 1))
            dark = lambda p: shade(c(p), 0.86)
            z.quad(mat, [at(a, back), at(b, back), at(b, lip), at(a, lip)], [shift(a, k), shift(b, k), uv(a) if False else uv(b), uv(a)], [dark(a), dark(b), c(b), c(a)], flat)


def rect(x0, y0, x1, y1):
    return [(x0, y0), (x1, y0)], [(x0, y1), (x1, y1)]


def arc(r, a0, a1, n):
    return [(CX + r * math.cos(a), SPRING + r * math.sin(a)) for a in np.linspace(a0, a1, n + 1)]


# ---------------------------------------------------------------- pictures
def stone_grain():
    n = kit.noise
    t = 0.45 * n(512, 512, 9, 9, 1) + 0.3 * n(512, 512, 40, 40, 2) + 0.25 * n(512, 512, 200, 200, 3)
    img = 0.80 + 0.30 * (t - 0.5)
    pits = n(512, 512, 120, 120, 4)
    img -= np.clip(pits - 0.80, 0, 1) * 1.3
    img = np.clip(img, 0, 1)[..., None] * np.array([1.0, 0.985, 0.955])
    return Image.fromarray((np.clip(img, 0, 1) * 255).astype("u1"))


def enamel(w, h, seed):
    """Brushed oil enamel, a touch chalky in places."""
    n = kit.noise
    t = n(w, h, max(2, w // 5), max(2, h // 90), seed) * 0.5 + n(w, h, 7, 9, seed + 1) * 0.5
    return np.array(RED) * (0.93 + 0.13 * t)[..., None] + 0.018 * n(w, h, 5, 6, seed + 2)[..., None]


W, H = 1.8, 2.78
STILE, TOP, FOOT, MID, LOCK, POST = 0.15, 0.14, 0.27, 0.13, 0.13, 0.12
GLASS0, GLASS1 = H - TOP - 0.66, H - TOP
LOW0, LOW1 = FOOT, GLASS0 - MID
SPLIT = LOW0 + (LOW1 - LOW0) * 0.46


def panels():
    xs = ((STILE, (W - POST) / 2), ((W + POST) / 2, W - STILE))
    return [(a, y0, b, y1) for a, b in xs for y0, y1 in ((LOW0, SPLIT - LOCK / 2), (SPLIT + LOCK / 2, LOW1))]


def lights():
    inner, bar = W - 2 * STILE, 0.045
    w = (inner - 2 * bar) / 3
    return [(STILE + k * (w + bar), GLASS0, STILE + k * (w + bar) + w, GLASS1) for k in range(3)]


def leaf_paint():
    """The leaf's own picture, laid flat on its face, so wear sits where hands,
    boots and weather reach."""
    k = 560
    w, h = int(W * k), int(H * k)
    img = enamel(w, h, 20)
    yy, xx = np.mgrid[0:h, 0:w]
    up, across = (h - yy) / k, xx / k
    # Soft dirt in the corners where a panel meets its frame.
    line = Image.new("L", (w, h))
    d = ImageDraw.Draw(line)
    for x0, y0, x1, y1 in panels() + lights():
        d.rectangle([x0 * k, h - y1 * k, x1 * k, h - y0 * k], outline=255, width=5)
    for off in (STILE, W - STILE):  # the joints of rails and stiles
        for y in (FOOT / 2, GLASS0 - MID / 2, H - TOP / 2, SPLIT):
            d.line([(off * k, h - (y + 0.05) * k), (off * k, h - (y - 0.05) * k)], fill=120, width=2)
    dirt = np.asarray(line.filter(ImageFilter.GaussianBlur(5)), float) / 255 + 0.5 * np.asarray(line.filter(ImageFilter.GaussianBlur(1)), float) / 255
    blot = kit.noise(w, h, 14, 20, 31) * 0.6 + kit.noise(w, h, 70, 100, 32) * 0.4
    img *= (1 - 0.55 * np.clip(dirt, 0, 1) * (0.5 + 0.7 * blot))[..., None]
    # Road dust splashed up the foot, and faint runs below the glazing.
    foot = np.clip(1 - up / 0.42, 0, 1) ** 1.7 * (0.35 + 0.8 * blot)
    runs = kit.noise(w, h, 150, 3, 33) ** 3 * np.clip(1 - np.abs(up - 1.55) / 0.35, 0, 1) * 0.35
    for m, c in ((foot * 0.50, (0.42, 0.33, 0.26)), (runs, (0.30, 0.13, 0.10))):
        img = img * (1 - m[..., None]) + np.array(c) * m[..., None]
    # Rubbed thin by the pull.
    rub = np.exp(-((across - (W - 0.10)) / 0.07) ** 2 - ((up - 1.22) / 0.26) ** 2) * (0.3 + 0.7 * kit.noise(w, h, 90, 130, 34))
    img = img * (1 - 0.22 * rub[..., None]) + np.array([0.70, 0.42, 0.34]) * 0.22 * rub[..., None]
    # Small chips to the grey primer, along edges and low down.
    chips = Image.new("L", (w, h))
    d = ImageDraw.Draw(chips)
    r = random.Random(77)
    edges = [(x, None) for x in (0.004, W - 0.004, STILE, W - STILE)] + [(None, y) for y in (0.006, FOOT, SPLIT - LOCK / 2)]
    for _ in range(95):
        x, y = r.choice(edges)
        x = r.uniform(0, W) if x is None else x + r.gauss(0, 0.004)
        y = (r.random() ** 1.9 * 1.9) if y is None else y + r.gauss(0, 0.004)
        s = r.uniform(0.6, 2.4) * (1.5 if y < 0.35 else 1)
        d.polygon([(x * k + math.cos(a) * s * r.uniform(0.5, 1.5), h - y * k + math.sin(a) * s * r.uniform(0.5, 1.8)) for a in np.linspace(0, 6.28, 7)[:-1]], fill=255)
    for _ in range(9):  # scuffs from boots and hose couplings
        x, y, q = r.uniform(0.2, 1.6), r.uniform(0.08, 0.5), r.uniform(0.03, 0.10)
        d.line([(x * k, h - y * k), ((x + q) * k, h - (y + r.uniform(-0.02, 0.02)) * k)], fill=70, width=1)
    m = np.asarray(chips.filter(ImageFilter.GaussianBlur(0.6)), float)[..., None] / 255
    img = img * (1 - m) + np.array([0.52, 0.47, 0.43]) * m
    return Image.fromarray((np.clip(img, 0, 1) * 255).astype("u1"))


def panes():
    """Old glass: dark inside, a pale sky across the top and a film of dust."""
    n = kit.noise
    yy, xx = np.mgrid[0:256, 0:256] / 256
    base = np.array([0.10, 0.125, 0.14]) + np.clip(0.75 - yy, 0, 1)[..., None] * np.array([0.12, 0.15, 0.17])
    base = base + np.exp(-((xx * 0.8 + yy * 0.6 - 0.62) / 0.09) ** 2)[..., None] * 0.05
    edge = np.minimum(np.minimum(xx, 1 - xx), np.minimum(yy, 1 - yy))
    film = np.clip(1 - edge / 0.07, 0, 1) ** 2 * (0.4 + 0.6 * n(256, 256, 24, 24, 8)) + 0.12 * n(256, 256, 6, 6, 9)
    img = base * (1 - 0.45 * film[..., None]) + np.array([0.42, 0.39, 0.34]) * 0.45 * film[..., None]
    return Image.fromarray((np.clip(img, 0, 1) * 255).astype("u1"))


# -------------------------------------------------------------------- door
def leaf():
    z = Zone("fire door")
    uv = lambda p: ((p[0] + W / 2) / W, 1 - (p[1] + H / 2) / H)
    o = lambda x, y: (x - W / 2, y - H / 2)

    def bar(x0, y0, x1, y1, back, face, bevel=0.006):
        (a, b), (c, d) = o(x0, y0), o(x1, y1)
        for s in (-1, 1):
            strip(z, "leaf", *rect(a, b, c, d), s * back, s * face, bevel, WHITE, uv)

    face, field = 0.040, 0.014
    bar(0, 0, STILE, H, 0, face)
    bar(W - STILE, 0, W, H, 0, face)
    for y0, y1 in ((0, FOOT), (GLASS0 - MID, GLASS0), (GLASS1, H)):
        bar(STILE, y0, W - STILE, y1, 0, face - 0.0012)
    bar((W - POST) / 2, LOW0, (W + POST) / 2, LOW1, 0, face - 0.0018)
    for x0, x1 in ((STILE, (W - POST) / 2), ((W + POST) / 2, W - STILE)):
        bar(x0, SPLIT - LOCK / 2, x1, SPLIT + LOCK / 2, 0, face - 0.0012)
    none = lambda p: uv(p)
    for x0, y0, x1, y1 in panels():
        a, b, c, d = *o(x0, y0), *o(x1, y1)
        for s in (-1, 1):
            q = [(a, b), (c, b), (c, d), (a, d)]
            z.quad("leaf", [V(x, y, s * field) for x, y in q], [uv(p) for p in q], shade(WHITE, 0.92), (0, 0, s))
            # Bolection moulding, then the raised field on its long slope.
            for t, (lo, hi) in enumerate((((a, b, c, b + 0.022), 0), ((a, d - 0.022, c, d), 0), ((a, b + 0.022, a + 0.022, d - 0.022), 0), ((c - 0.022, b + 0.022, c, d - 0.022), 0))):
                strip(z, "leaf", *rect(*lo), s * field, s * (field + 0.017), 0.0085, WHITE, uv)
            strip(z, "leaf", *rect(a + 0.062, b + 0.062, c - 0.062, d - 0.062), s * field, s * (field + 0.016), 0.0155, WHITE, uv)
            strip(z, "leaf", *rect(a + 0.115, b + 0.115, c - 0.115, d - 0.115), s * (field + 0.0155), s * (field + 0.020), 0.004, WHITE, uv)
    for k, (x0, y0, x1, y1) in enumerate(lights()):
        a, b, c, d = *o(x0, y0), *o(x1, y1)
        for s in (-1, 1):
            q = [(a, b), (c, b), (c, d), (a, d)]
            z.quad("glass", [V(x, y, s * 0.010) for x, y in q], [(0, 1), (1, 1), (1, 0), (0, 0)], WHITE, (0, 0, s))
            for lo in ((a, b, c, b + 0.014), (a, d - 0.014, c, d), (a, b + 0.014, a + 0.014, d - 0.014), (c - 0.014, b + 0.014, c, d - 0.014)):
                strip(z, "leaf", *rect(*lo), s * 0.010, s * 0.027, 0.009, shade(WHITE, 0.95), uv)
            mid = (b + d) / 2  # a slim glazing bar across each light
            strip(z, "leaf", *rect(a + 0.014, mid - 0.011, c - 0.014, mid + 0.011), s * 0.010, s * 0.026, 0.008, WHITE, uv)
        if k < 2:
            bar(x1, y0, x1 + 0.045, y1, 0, face - 0.004, 0.012)
    plain = lambda p: (0, 0)
    for s in (-1, 1):
        # Forged straps: tapered, spear-ended, bolted, on a round knuckle.
        for y in (FOOT / 2 + 0.02, GLASS0 - MID / 2):
            _, v = o(0, y)
            x = -W / 2
            xs = [0.02, 0.10, 0.55, 0.63, 0.66, 0.70, 0.735]
            hw = [0.034, 0.034, 0.020, 0.018, 0.033, 0.026, 0.002]
            strip(z, "iron", [(x + q, v - w) for q, w in zip(xs, hw)], [(x + q, v + w) for q, w in zip(xs, hw)], s * (face - 0.002), s * (face + 0.009), 0.003, IRON, plain)
            z.tube("iron", [(x + 0.016, v - 0.062, s * (face + 0.004)), (x + 0.016, v + 0.062, s * (face + 0.004))], 0.0125, shade(IRON, 1.15), 12)
            for q in (0.075, 0.22, 0.38, 0.53):
                z.tube("iron", [(x + q, v, s * (face + 0.006)), (x + q, v, s * (face + 0.0125)), (x + q, v, s * (face + 0.0155))], [0.0105, 0.0095, 0.004], shade(IRON, 1.35), 8)
        # Brass pull on a back plate, and a kick plate along the foot.
        px, py = W / 2 - 0.085, 1.22 - H / 2
        strip(z, "brass", *rect(px - 0.030, py - 0.24, px + 0.030, py + 0.24), s * (face - 0.002), s * (face + 0.004), 0.002, shade(BRASS, 0.82), plain)
        bow = [(px, py - 0.18, s * (face + 0.003)), (px, py - 0.18, s * (face + 0.030)), (px, py - 0.165, s * (face + 0.046)), (px, py - 0.10, s * (face + 0.052)),
               (px, py + 0.10, s * (face + 0.052)), (px, py + 0.165, s * (face + 0.046)), (px, py + 0.18, s * (face + 0.030)), (px, py + 0.18, s * (face + 0.003))]
        z.tube("brass", bow, [0.013, 0.011, 0.0115, 0.0125, 0.0125, 0.0115, 0.011, 0.013], BRASS, 10)
        for u in (-0.018, 0.018):
            for w in (-0.222, 0.222):
                z.tube("brass", [(px + u, py + w, s * (face + 0.003)), (px + u, py + w, s * (face + 0.0065))], 0.0045, shade(BRASS, 0.6), 6)


# -------------------------------------------------------------------- arch
def arch():
    suv = lambda p: (p[0] * 1.3, -p[1] * 1.3)
    z = Zone("arch stones")
    r0, r1 = 1.80, 2.29
    soot = lambda p: 0.90 + 0.10 * min(1, max(0, (p[1] - 0.05) / 0.7))
    # Mortar behind everything, set back from the faces.
    k = 24
    for a in range(k):
        strip(z, "stone", arc(r0 + 0.006, math.pi * a / k, math.pi * (a + 1) / k, 1), arc(r1 - 0.006, math.pi * a / k, math.pi * (a + 1) / k, 1), FRONT + 0.02, FRONT - 0.078, 0.0005, MORTAR, suv)
    # Limestone voussoirs with three gauged brick courses between each pair.
    joint = 0.0042
    key = math.radians(7.4)
    side = (math.pi / 2 - key)
    units = [("s", 1.0), *[u for _ in range(4) for u in (("b", 0.92), ("s", 1.0))]]
    total = sum(w for _, w in units)
    for flip in (0, 1):
        a = 0.0
        for i, (kind, w) in enumerate(units):
            b = a + side * w / total
            lo, hi = (a, b) if not flip else (math.pi - b, math.pi - a)
            if kind == "s":
                col = shade(LIME, rng.uniform(0.93, 1.05))
                g0, g1 = joint / r0, joint / r1
                n = 5
                strip(z, "stone", arc(r0, lo + g0, hi - g0, n), arc(r1 + 0.03, lo + g1, hi - g1, n), FRONT, FRONT - 0.112, 0.013, col, lambda p, s=rng.random(): (p[0] * 1.3 + s, -p[1] * 1.3 + s))
            else:
                for c in range(3):
                    p, q = lo + (hi - lo) * c / 3, lo + (hi - lo) * (c + 1) / 3
                    cut = r0 + (r1 - r0) * (0.34 if c % 2 else 0.66)
                    for u, v in ((r0, cut - 0.004), (cut + 0.004, r1)):
                        g0, g1 = joint / u, joint / v
                        strip(z, "brick", arc(u, p + g0, q - g0, 1), arc(v, p + g1, q - g1, 1), FRONT, FRONT - 0.088 - rng.uniform(0, 0.003), 0.004, shade(rng.choice(BRICKS), rng.uniform(0.9, 1.1)), suv)
            a = b
    # The keystone: a tall wedge with a raised, bevelled panel and a cap.
    ray = lambda r, t: (CX + r * math.sin(t), SPRING + r * math.cos(t))
    kw = lambda r, t: (CX + math.tan(t) * r, SPRING + r)
    top = r1 + 0.10
    strip(z, "stone", [kw(r0 - 0.035, -key * 0.93), kw(r0 - 0.035, key * 0.93)], [kw(top, -key * 0.97), kw(top, key * 0.97)], FRONT, FRONT - 0.165, 0.016, shade(LIME, 1.05), suv)
    strip(z, "stone", [kw(r0 + 0.045, -key * 0.62), kw(r0 + 0.045, key * 0.62)], [kw(top - 0.075, -key * 0.70), kw(top - 0.075, key * 0.70)], FRONT - 0.164, FRONT - 0.182, 0.012, shade(LIME, 1.0), suv)
    w = math.tan(key) * top
    strip(z, "stone", *rect(CX - w - 0.030, SPRING + top, CX + w + 0.030, SPRING + top + 0.045), FRONT, FRONT - 0.190, 0.012, LIME, suv)
    strip(z, "stone", *rect(CX - w - 0.052, SPRING + top + 0.045, CX + w + 0.052, SPRING + top + 0.085), FRONT, FRONT - 0.215, 0.010, shade(LIME, 1.04), suv)
    # A hood moulding throws the rain clear.
    for lo, hi in ((0.0, math.pi / 2 - key * 0.97), (math.pi / 2 + key * 0.97, math.pi)):
        strip(z, "stone", arc(r1 + 0.034, lo, hi, 26), arc(r1 + 0.082, lo, hi, 26), FRONT, FRONT - 0.140, 0.016, shade(LIME, 0.94), suv)
    # Imposts and jambs down to a plinth.
    z = Zone("jambs")
    for s in (-1, 1):
        x0, x1 = CX + s * 1.80, CX + s * 2.29
        a, b = min(x0, x1), max(x0, x1)
        wide = lambda d: (a - (d if s < 0 else 0.0), b + (d if s > 0 else 0.0))
        for y0, y1, d, f in ((SPRING - 0.205, SPRING - 0.165, 0.018, 0.128), (SPRING - 0.165, SPRING - 0.060, 0.040, 0.142), (SPRING - 0.060, SPRING - 0.004, 0.082, 0.172)):
            l, r = wide(d)
            strip(z, "stone", *rect(l, y0, r, y1), FRONT, FRONT - f, 0.012, shade(LIME, 1.02), suv)
        l, r = wide(0.03)
        strip(z, "stone", *rect(l, 0.0, r, 0.36), FRONT, FRONT - 0.135, 0.016, shade(LIME, 0.90), suv, tone=soot)
        strip(z, "stone", *rect(a + 0.004, 0.36, b - 0.004, SPRING - 0.205), FRONT + 0.02, FRONT - 0.078, 0.0005, MORTAR, suv)
        y, end = 0.364, SPRING - 0.209
        rows = 7
        step = (end - y) / rows
        for k in range(rows):
            y0, y1 = y + k * step + 0.004, y + (k + 1) * step - 0.004
            if k % 2 == 0:
                strip(z, "stone", *rect(a, y0, b, y1), FRONT, FRONT - 0.112, 0.013, shade(LIME, rng.uniform(0.93, 1.05)), lambda p, q=rng.random(): (p[0] * 1.3 + q, -p[1] * 1.3), tone=soot)
            else:
                h = (y1 - y0) / 4
                for c in range(4):
                    cut = a + (b - a) * (0.36 if c % 2 else 0.64)
                    for u, v in ((a, cut - 0.004), (cut + 0.004, b)):
                        strip(z, "brick", *rect(u, y0 + c * h + 0.004 * (c > 0), v, y0 + (c + 1) * h - 0.004 * (c < 3)), FRONT, FRONT - 0.088 - rng.uniform(0, 0.003), 0.004, shade(rng.choice(BRICKS), rng.uniform(0.9, 1.1)), suv)


def fanlight():
    """Red joinery like a rising sun over the leaves, glazed between its rays."""
    z = Zone("fanlight")
    uv = lambda p: (p[0] * 0.8, -p[1] * 0.8)
    r, hub, base = 1.80, 0.50, SPRING + 0.13
    back = FRONT - 0.004
    # Moulded transom across the port.
    strip(z, "enamel", *rect(CX - 1.80, SPRING - 0.010, CX + 1.80, SPRING + 0.075), FRONT + 0.01, FRONT - 0.052, 0.012, WHITE, uv)
    strip(z, "enamel", *rect(CX - 1.80, SPRING + 0.075, CX + 1.80, SPRING + 0.135), FRONT + 0.01, FRONT - 0.034, 0.012, WHITE, uv)
    centre = V(CX, SPRING, 0)
    p = lambda q, a, d: V(CX + q * math.cos(a), SPRING + q * math.sin(a), d)
    low = math.asin(0.130 / 0.62)
    n = 7
    cuts = np.linspace(0, math.pi, n + 1)
    for i in range(n):  # glass, one curved light at a time
        a0, a1 = cuts[i], cuts[i + 1]
        m = 8
        for j in range(m):
            t0, t1 = a0 + (a1 - a0) * j / m, a0 + (a1 - a0) * (j + 1) / m
            q = [(hub, t0), (r - 0.02, t0), (r - 0.02, t1), (hub, t1)]
            z.quad("glass", [p(d, t, back) for d, t in q], [((t - a0) / (a1 - a0), 1 - (d - hub) / (r - hub)) for d, t in q], WHITE, (0, 0, -1))
    for i in range(18):  # the hub: a plain half round with a raised rim
        t0, t1 = math.pi * i / 18, math.pi * (i + 1) / 18
        strip(z, "enamel", arc(0.02, t0, t1, 1), arc(hub - 0.05, t0, t1, 1), back, FRONT - 0.016, 0.0002, shade(WHITE, 0.95), uv)
    strip(z, "enamel", arc(hub - 0.06, 0, math.pi, 30), arc(hub + 0.03, 0, math.pi, 30), back, FRONT - 0.040, 0.012, WHITE, uv)
    strip(z, "enamel", arc(0.20, 0, math.pi, 20), arc(0.25, 0, math.pi, 20), back, FRONT - 0.030, 0.010, WHITE, uv)
    strip(z, "enamel", arc(r - 0.095, 0, math.pi, 44), arc(r + 0.004, 0, math.pi, 44), FRONT + 0.01, FRONT - 0.050, 0.014, WHITE, uv)
    mid = (hub + r) / 2 + 0.12
    for i in range(n):  # a ring of glazing bars between the rays
        a0, a1 = cuts[i] + 0.020, cuts[i + 1] - 0.020
        strip(z, "enamel", arc(mid - 0.013, a0, a1, 6), arc(mid + 0.013, a0, a1, 6), back, FRONT - 0.026, 0.008, WHITE, uv)
    for t in cuts[1:-1]:
        u, v = np.array([math.cos(t), math.sin(t)]), np.array([-math.sin(t), math.cos(t)])
        c = np.array([CX, SPRING])
        w0, w1 = 0.017, 0.026
        strip(z, "enamel", [c + u * (hub + 0.02) - v * w0, c + u * (r - 0.085) - v * w1], [c + u * (hub + 0.02) + v * w0, c + u * (r - 0.085) + v * w1], back, FRONT - 0.036, 0.011, WHITE, uv)


def main():
    assets = HERE.parent / "assets"
    name = "scripts/make-embassy-fire-port.py"
    red = np.clip(enamel(512, 512, 50), 0, 1)
    pics = {"enamel": kit.jpeg(Image.fromarray((red * 255).astype("u1"))), "stone": kit.jpeg(stone_grain()), "panes": kit.jpeg(panes())}
    arch()
    fanlight()
    used = dict(kit.MATERIALS)
    kit.MATERIALS = {k: used[k] for k in ("enamel", "stone", "brick", "glass")}
    kit.OUT = assets / "embassy-fire-arch.glb"
    kit.write(pics, name)
    Zone.all.clear()
    leaf()
    kit.MATERIALS = {k: used[k] for k in ("leaf", "glass", "iron", "brass")}
    kit.OUT = assets / "embassy-fire-door.glb"
    kit.write({"leaf": kit.jpeg(leaf_paint(), 92), "panes": pics["panes"]}, name)


if __name__ == "__main__":
    main()
