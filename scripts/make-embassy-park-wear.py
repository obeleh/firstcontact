#!/usr/bin/env python3
"""Wears the playground's lawn: assets/embassy-park-wear.glb.

    python3 scripts/make-embassy-park-wear.py   (numpy and pillow; from the repository root)

Bare earth where feet land and scuff: off the slide, under the swings, at the
benches, the picnic table and the balance log, round the carousel, the sandpit
and the trees, and the trails children run between them and in from the lane. Flat patches with ragged, see-through edges lie just over the lawn,
in map coordinates. The model stands at the origin. It shares the mesh and
glTF helpers of make-embassy-bookstore.py; the earth is drawn here.
"""

import importlib.util
import io
import math
import random
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("bookstore", HERE / "make-embassy-bookstore.py")
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)
V, Y, Zone, noise = kit.V, kit.Y, kit.Zone, kit.noise
kit.OUT = HERE.parent / "assets" / "embassy-park-wear.glb"
kit.ORIGIN = np.zeros(3)
kit.MATERIALS = {"patches": ("patches", 0, 0.97, None, True), "trail": ("trail", 0, 0.97, None, True)}
LAWN = 0.0125
N = 512
rng = random.Random(77)


def step(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def ground(w, h, bare, seed):
    """Earth, straw and tufts for a field `bare`: 1 trodden to dust, 0 lawn."""
    fine = noise(w, h, 150 * w // N, 150 * h // N, seed)
    mid = noise(w, h, 38 * w // N, 38 * h // N, seed + 1)
    slow = noise(w, h, 7 * w // N, 7 * h // N, seed + 2)
    # Blades: short strokes at all angles, combed over the edge.
    strokes = Image.new("L", (w, h), 0)
    d = ImageDraw.Draw(strokes)
    r = random.Random(seed)
    for _ in range(w * h // 95):
        x, y, a, l = r.uniform(0, w), r.uniform(0, h), r.uniform(0, math.tau), r.uniform(7, 20)
        for ox in (-w, 0, w):
            d.line((x + ox, y, x + ox + math.cos(a) * l, y + math.sin(a) * l), fill=r.randrange(90, 255), width=r.choice((1, 1, 2)))
    blades = np.asarray(strokes.filter(ImageFilter.GaussianBlur(0.5)), float) / 255
    field = bare + (slow - 0.5) * 0.38 + (mid - 0.5) * 0.30
    earth = step(0.34, 0.62, field - blades * 0.20)
    thin = step(0.12, 0.42, field) * (0.35 + 0.65 * blades)
    soil = np.array([0.36, 0.27, 0.185]) + (np.array([0.50, 0.40, 0.29]) - np.array([0.36, 0.27, 0.185])) * step(0.55, 1.0, field)[..., None]
    soil = soil * (0.72 + 0.34 * fine + 0.24 * mid)[..., None]
    # Grit and little stones, each with its shadow.
    grit = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(grit)
    for _ in range(w * h // 1100):
        x, y, q = r.uniform(4, w - 4), r.uniform(4, h - 4), r.uniform(0.8, 2.6)
        t = r.randrange(105, 168)
        d.ellipse((x - q + 1, y - q + 1.4, x + q + 1, y + q + 1.4), fill=(40, 30, 22, 150))
        d.ellipse((x - q, y - q * 0.8, x + q, y + q * 0.8), fill=(t, t - 10, t - 24, 230))
    g = np.asarray(grit, float) / 255
    soil = soil * (1 - g[..., 3:]) + g[..., :3] * g[..., 3:]
    straw = np.array([0.42, 0.39, 0.17]) * (0.65 + 0.55 * blades)[..., None]
    colour = straw * (1 - earth)[..., None] + soil * earth[..., None]
    alpha = np.clip(np.maximum(earth * 0.96, thin * 0.72), 0, 1)
    return np.concatenate([colour, alpha[..., None]], 2)


def picture(a):
    return Image.fromarray((np.clip(a, 0, 1) * 255).astype(np.uint8), "RGBA")


def patches():
    """Four patches: a slide's landing, a scuffed hollow, a pair of feet's
    width along a bench, and a ring."""
    y, x = np.mgrid[0:N, 0:N] / (N - 1) * 2 - 1
    r = np.hypot(x, y)
    rim = 1 - step(0.72, 0.97, np.maximum(abs(x), abs(y)))
    fields = [
        1.20 * (1 - step(0.14, 0.94, np.hypot(x * 1.15, (y + 0.15) * np.where(y > -0.15, 0.82, 1.35)))),
        1.22 * (1 - step(0.12, 0.95, np.hypot(x * (1.05 + 0.5 * abs(y)), y * 0.95))),
        0.98 * (1 - step(0.25, 0.92, (abs(x) ** 3.2 + abs(y * 1.02) ** 2.2) ** 0.42)) * (0.80 + 0.28 * np.cos(x * 9.4)),
        0.95 * np.exp(-((r - 0.735) / 0.135) ** 2),
    ]
    sheet = Image.new("RGBA", (2 * N, 2 * N))
    for i, f in enumerate(fields):
        a = ground(N, N, f * rim, 100 + 17 * i)
        a[..., 3] *= 1 - step(0.90, 0.985, np.maximum(abs(x), abs(y)))
        sheet.paste(picture(a), (i % 2 * N, i // 2 * N))
    return sheet


def trail():
    """A length of trodden path that repeats along its run."""
    y = (np.mgrid[0:N // 2, 0:2 * N][0] / (N // 2 - 1)) * 2 - 1
    wander = (noise(2 * N, N // 2, 6, 1, 9) - 0.5) * 0.35
    f = 0.60 * (1 - step(0.0, 0.85, abs(y + wander)))
    a = ground(2 * N, N // 2, f, 300)
    a[..., 3] *= (1 - step(0.72, 0.97, abs(y))) * 0.9
    return picture(a)


def png(img):
    out = io.BytesIO()
    img.save(out, "PNG", optimize=True)
    return out.getvalue()


def patch(z, kind, x, zz, w, l, yaw=0.0, tone=1.0):
    """Lays a patch `w` across and `l` along; its foot points to +z at yaw 0."""
    u, v = kind % 2 / 2, kind // 2 / 2
    y = LAWN + rng.uniform(0.0, 0.0015)
    c, s = math.cos(yaw), math.sin(yaw)
    p = lambda a, b: V(x + a * c + b * s, y, zz - a * s + b * c)
    pts = [p(-w / 2, l / 2), p(w / 2, l / 2), p(w / 2, -l / 2), p(-w / 2, -l / 2)]
    e = 0.002
    z.quad("patches", pts, [(u + e, v + 0.5 - e), (u + 0.5 - e, v + 0.5 - e), (u + 0.5 - e, v + e), (u + e, v + e)], (tone,) * 3, Y)


def path(z, knots, wide):
    """A smooth ribbon through the knots; it thins out at both ends."""
    pts = []
    k = [knots[0], *knots, knots[-1]]
    for a, b, c, d in zip(k, k[1:], k[2:], k[3:]):
        for i in range(8):
            t = i / 8
            pts.append(tuple(0.5 * (2 * b[q] + (c[q] - a[q]) * t + (2 * a[q] - 5 * b[q] + 4 * c[q] - d[q]) * t * t + (3 * b[q] - a[q] - 3 * c[q] + d[q]) * t ** 3) for q in (0, 1)))
    pts.append(knots[-1])
    run, rows, y, start = 0.0, [], LAWN - rng.uniform(0.0006, 0.0028), rng.random()  # crossings stay apart
    for i, p in enumerate(pts):
        a, b = pts[max(i - 1, 0)], pts[min(i + 1, len(pts) - 1)]
        dx, dz = b[0] - a[0], b[1] - a[1]
        L = math.hypot(dx, dz)
        run += math.dist(p, pts[i - 1]) if i else 0
        w = wide * min(1, 0.35 + 0.65 * min(i, len(pts) - 1 - i) / 4) / 2
        rows.append((V(p[0] - dz / L * w, y, p[1] + dx / L * w), V(p[0] + dz / L * w, y, p[1] - dx / L * w), start + run / 2.6))
    for a, b in zip(rows, rows[1:]):
        z.quad("trail", [a[0], a[1], b[1], b[0]], [(a[2], 0.01), (a[2], 0.99), (b[2], 0.99), (b[2], 0.01)], (1, 1, 1), Y)


def main():
    z = Zone("park wear")
    path(z, [(2.7, -50.2), (1.55, -51.6), (1.25, -54.5), (1.45, -57.8), (2.75, -59.6)], 0.95)
    path(z, [(0.2, -49.1), (-0.9, -51.5), (-2.0, -54.6), (-2.1, -56.0)], 0.85)
    path(z, [(3.3, -49.2), (3.1, -50.2)], 1.2)
    # In from the lane, and the short cuts between one thing and the next.
    path(z, [(-5.7, -49.1), (-6.3, -51.0), (-7.4, -52.9)], 0.85)
    path(z, [(-10.5, -56.9), (-12.3, -57.9), (-14.1, -58.2)], 0.75)
    path(z, [(-12.9, -49.1), (-13.6, -51.6), (-13.9, -54.0), (-14.7, -55.9)], 0.75)
    path(z, [(-6.6, -56.9), (-5.2, -57.4), (-3.9, -57.2)], 0.80)
    path(z, [(7.9, -56.6), (9.0, -56.9), (10.1, -56.7)], 0.90)
    path(z, [(13.5, -56.4), (14.5, -56.3), (15.3, -56.6)], 0.80)
    path(z, [(8.6, -49.1), (7.9, -50.7), (7.6, -52.2)], 0.80)
    path(z, [(15.6, -49.1), (14.9, -51.2), (13.5, -53.3), (12.6, -54.9)], 0.95)
    patch(z, 0, 2.85, -50.05, 2.1, 2.7)  # off the slide
    patch(z, 0, 2.85, -59.75, 1.5, 1.5, math.pi)  # the foot of the steps
    for x in (-3.07, -1.17):  # under each swing
        patch(z, 1, x, -56.94, 1.35, 2.9, rng.uniform(-0.06, 0.06))
    for x in (-12.1, -8.8):  # the seesaw's ends
        for s in (-1, 1):
            patch(z, 1, x, -59.99 + s * 0.42, 0.85, 0.85, rng.random() * 3, 0.95)
    # Feet rest half a metre before each bench; the way it faces is its yaw.
    for x, zz, yaw in BENCHES:
        patch(z, 2, x + math.sin(yaw) * 0.52, zz + math.cos(yaw) * 0.52, 2.15, 0.95, yaw)
    patch(z, 3, 11.824, -56.56, 4.0, 4.0)  # pushed round and round
    patch(z, 2, -3.95, -50.9, 1.7, 1.0, math.pi / 2)  # players at the board
    for x, zz in ((6.60, -53.6), (8.62, -52.75)):  # the spring riders
        patch(z, 1, x, zz, 1.35, 1.35, rng.random() * 3)
    for zz in (-58.75, -54.45):  # the ladders of the monkey bars
        patch(z, 1, 15.8, zz, 1.3, 1.1)
    patch(z, 1, 15.8, -56.6, 1.1, 3.0)
    patch(z, 2, -8.4, -53.55, 2.6, 0.75)  # over the sandpit's edge
    patch(z, 2, -8.3, -57.05, 2.3, 0.80, math.pi)
    for s in (-1, 1):  # under both benches of the picnic table
        patch(z, 2, -15.6, -57.2 + s * 1.02, 2.3, 0.95, 0 if s > 0 else math.pi)
    patch(z, 2, -16.25, -53.4, 3.2, 0.90, math.pi / 2)  # along the balance log
    patch(z, 1, -15.0, -50.2, 2.5, 1.9, 1.3)  # hopping between the stumps
    patch(z, 0, -2.5, -49.95, 1.3, 1.2)  # at the litter bin
    for x, zz in TREES:  # roots and shade keep the grass thin round the trunks
        patch(z, 1, x + rng.uniform(-0.15, 0.15), zz + rng.uniform(-0.15, 0.15), rng.uniform(1.5, 1.9), rng.uniform(1.5, 1.9), rng.random() * 3, 0.92)
        if (x, zz) == (13.8, -61.1):
            for _ in range(6):  # a tree felled by the swings; the patches after it stay as they were
                rng.random()
    for x, zz, w in ((5.0, -51.5, 1.3), (-10.9, -51.0, 1.1), (10.2, -58.9, 1.4), (-4.6, -60.7, 1.2), (3.9, -60.9, 1.5), (0.9, -52.9, 0.9)):  # ball games
        patch(z, 1, x, zz, w, w * rng.uniform(0.7, 1.2), rng.random() * 3)
    kit.write({"patches": png(patches()), "trail": png(trail())}, "scripts/make-embassy-park-wear.py")


# Position and facing of the slatted benches, as the playground model has them.
BENCHES = [(-11.97, -55.83, 1.5708), (11.69, -50.38, 3.1416), (-2.87, -61.54, -0.0000), (8.12, -60.35, -0.0000)]

# The trunks of the trees on the lawn.
TREES = [(-12.9, -52.5), (12.5, -52.2), (-13.9, -61.6), (13.8, -61.1), (1.4, -62.1)]

if __name__ == "__main__":
    main()
