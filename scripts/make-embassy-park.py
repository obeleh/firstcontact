#!/usr/bin/env python3
"""Makes what the Embassy's larger park adds to its playground (#814).

    pip install bpy numpy
    python3 scripts/make-embassy-park.py

Run it from the repository root. The model is in map coordinates, so it stands
at the origin. SOLIDS holds the matching collision boxes.
"""

import json
import math
import random
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import vehicle_kit as kit  # noqa: E402  (loads bpy, which brings mathutils)
from mathutils import Matrix, Vector  # noqa: E402
from vehicle_kit import beam, box, curve, lathe, lettering, prism, rod, rounded, tube  # noqa: E402

LAWN = (-18.0, 18.0, -64.5, -49.0)
SOLIDS = []


def solid(name, lo, hi, turn=0.0):
    c = [round((a + b) / 2, 4) for a, b in zip(lo, hi)]
    s = [round(abs(b - a), 4) for a, b in zip(lo, hi)]
    SOLIDS.append({"name": name, "pos": c, "size": s, "rot": [0.0, round(math.sin(turn / 2), 6), 0.0,
                                                              round(math.cos(turn / 2), 6)]})


def shade(rgb, k):
    return sum(round((rgb >> s & 255) * k) << s for s in (16, 8, 0))


def paints():
    m = kit.material
    return {
        "wood": m("Quarter sawn oak", 0x9A6238, 0, 0.56),
        "end": m("End grain", 0xC39A66, 0, 0.7),
        "bark": m("Peeled larch", 0x7C5231, 0, 0.72),
        "teal": m("Teal enamel", 0x1F6F73, 0.39, 0.22),
        "red": m("Red enamel", 0xB43426, 0.39, 0.22),
        "gold": m("Yellow polyethylene", 0xE0A526, 0.08, 0.32),
        "blue": m("Blue polyethylene", 0x2468AE, 0.08, 0.32),
        "steel": m("Brushed alloy and brightwork", 0x8E9394, 0.62, 0.29),
        "dark": m("Cast iron", 0x24302D, 0.5, 0.45),
        "white": m("White polyethylene", 0xECE9E0, 0.08, 0.32),
        "iron": m("Worn manhole iron", 0x3B3A38, 0.55, 0.5),
        "slot": m("Iron in shadow", 0x100F0E, 0.2, 0.85),
        "mortar": m("Sewer mortar", 0x4A463F, 0, 0.88),
        "water": m("Standing water", 0x0B0D0C, 0, 0.45),
# Daylight fails with depth, and the lower courses are wet and black.
        "bricks": [[m(f"Sewer brick {b}.{i}", shade(c, 0.80 ** b), 0, 0.88) for i, c in enumerate((0x6E3F31, 0x5C3328, 0x7B4A39, 0x4F2F27))]
                   for b in range(8)],
        "stone": m("Granite edging", 0x8B867C, 0.03, 0.82),
    }


def edging(p):
    """Granite setts laid flush round the lawn."""
    x0, x1, z0, z1 = LAWN
    for z in (z1,):
        n = 60
        for k in range(n):
            a, b = x0 + (x1 - x0) * k / n, x0 + (x1 - x0) * (k + 1) / n
            box((a + 0.006, -0.06, z - 0.01), (b - 0.006, 0.022 + 0.003 * math.sin(k * 2.3), z + 0.13), p["stone"], 0.008, 1)
    for x, s in ((x0, -1), (x1, 1)):
        n = 26
        for k in range(n):
            a, b = z0 + (z1 - z0) * k / n, z0 + (z1 - z0) * (k + 1) / n
            box((x - s * 0.01, -0.06, a + 0.006), (x + s * 0.13, 0.022 + 0.003 * math.sin(k * 1.7), b - 0.006), p["stone"], 0.008, 1)


def picnic(p, x, z):
    for k in range(5):
        u = x - 0.32 + 0.16 * k
        box((u - 0.072, 0.715, z - 0.95), (u + 0.072, 0.757, z + 0.95), p["wood"], 0.008)
    for s in (1, -1):
        for k in range(2):
            u = x + s * (0.66 + 0.15 * k)
            box((u - 0.068, 0.425, z - 0.95), (u + 0.068, 0.465, z + 0.95), p["wood"], 0.008)
    for e in (-0.62, 0.62):
        for s in (1, -1):
            beam((x + s * 0.60, 0.0, z + e), (x + s * 0.20, 0.715, z + e), 0.045, 0.095, p["wood"], up=(0, 0, 1))
        box((x - 0.86, 0.33, z + e + 0.024), (x + 0.86, 0.425, z + e + 0.066), p["wood"], 0.006)
        box((x - 0.36, 0.63, z + e + 0.024), (x + 0.36, 0.715, z + e + 0.066), p["wood"], 0.006)
        beam((x, 0.38, z + e), (x, 0.70, z), 0.045, 0.08, p["wood"], up=(1, 0, 0))
        for u in (-0.37, 0.37):
            rod((x + u, 0.378, z + e + 0.06), (x + u, 0.378, z + e + 0.074), 0.014, p["steel"], 10)
    solid("wood", (x - 0.40, 0.63, z - 0.95), (x + 0.40, 0.757, z + 0.95))
    for s in (1, -1):
        solid("wood", (x + s * 0.592, 0.40, z - 0.95), (x + s * 0.878, 0.465, z + 0.95))
    for e in (-0.62, 0.62):
        solid("wood", (x - 0.45, 0.0, z + e - 0.03), (x + 0.45, 0.63, z + e + 0.06))


def monkey_bars(p, x, z):
    w, long, high = 0.46, 1.75, 2.18
    for e in (-long, long):
        for s in (1, -1):
            box((x + s * w - 0.05, -0.05, z + e - 0.05), (x + s * w + 0.05, high + 0.10, z + e + 0.05), p["wood"], 0.012)
            lathe([(0.0, 0.05), (0.035, 0.045), (0.06, 0.02), (0.062, 0.0)], (x + s * w, high + 0.10, z + e), (0, 1, 0),
                  p["red"], 16, 60)
            box((x + s * w - 0.06, 0.0, z + e - 0.06), (x + s * w + 0.06, 0.09, z + e + 0.06), p["steel"], 0.004)
            solid("wood", (x + s * w - 0.05, 0.0, z + e - 0.05), (x + s * w + 0.05, high + 0.14, z + e + 0.05))
        for k in range(4):
            y = 0.38 + 0.38 * k
            rod((x - w, y, z + e), (x + w, y, z + e), 0.019, p["gold"], 12)
            solid("metal", (x - w, y - 0.019, z + e - 0.019), (x + w, y + 0.019, z + e + 0.019))
    for s in (1, -1):
        rod((x + s * w, high, z - long), (x + s * w, high, z + long), 0.03, p["teal"], 14)
        solid("metal", (x + s * w - 0.03, high - 0.03, z - long), (x + s * w + 0.03, high + 0.03, z + long))
    for k in range(9):
        v = z - long + 2 * long * (k + 1) / 10
        rod((x - w, high, v), (x + w, high, v), 0.017, p["red"] if k % 2 else p["gold"], 12)
        solid("metal", (x - w, high - 0.017, v - 0.017), (x + w, high + 0.017, v + 0.017))


def log_trail(p):
    """Stepping logs that lead to a low balance beam."""
    for k, (x, z, r, h) in enumerate(((-14.1, -49.75, 0.17, 0.22), (-14.75, -50.2, 0.19, 0.32), (-15.35, -49.75, 0.16, 0.42),
                                      (-16.05, -50.15, 0.19, 0.36), (-16.75, -50.6, 0.17, 0.28), (-16.4, -51.3, 0.18, 0.36))):
        rough = [(r * (1 + 0.03 * math.sin(k + i * 2.1)), h * i / 4) for i in range(5)]
        # The bark turns in under the sawn face: a lid at the same height would
        # flicker through it.
        lathe([(r * 1.02, -0.05), *rough[:-1], (r, h - 0.012), (r - 0.012, h), (r - 0.02, h - 0.03)], (x, 0, z), (0, 1, 0), p["bark"], 22)
        lathe([(0.0, h - 0.02), (r - 0.012, h - 0.02), (r - 0.012, h), (0.0, h)], (x, 0, z), (0, 1, 0), p["end"], 22)
        for u in (0.30, 0.52, 0.74):
            lathe([(r * u, h - 0.01), (r * u, h + 0.003), (r * u + 0.005, h + 0.003), (r * u + 0.005, h - 0.01)], (x, 0, z),
                  (0, 1, 0), p["bark"], 20, closed=True)
        solid("wood", (x - r * 0.88, 0.0, z - r * 0.88), (x + r * 0.88, h, z + r * 0.88), 0.4 * k)
    a, b, x = -55.6, -52.1, -16.55
    lathe([(0.0, 0.0), (0.10, 0.0), (0.115, 0.014), (0.115, b - a - 0.014), (0.10, b - a), (0.0, b - a)], (x, 0.34, a), (0, 0, 1),
          p["bark"], 20)
    for z, d in ((a, -1), (b, 1)):
        lathe([(0.10, 0.001), (0.05, 0.003), (0.0, 0.002)], (x, 0.34, z), (0, 0, d), p["end"], 20)
    for z in (a + 0.45, b - 0.45):
        for s in (1, -1):
            beam((x + s * 0.24, 0.0, z), (x - s * 0.10, 0.40, z), 0.09, 0.08, p["wood"], up=(0, 0, 1))
        solid("wood", (x - 0.2, 0.0, z - 0.05), (x + 0.2, 0.26, z + 0.05))
    solid("wood", (x - 0.085, 0.245, a), (x + 0.085, 0.45, b))


PONY = [(-0.36, 0.46), (-0.30, 0.62), (-0.20, 0.66), (0.02, 0.61), (0.16, 0.66), (0.24, 0.84), (0.30, 0.95), (0.33, 1.02), (0.37, 0.95),
        (0.47, 0.88), (0.555, 0.79), (0.545, 0.74), (0.48, 0.725), (0.40, 0.75), (0.37, 0.70), (0.365, 0.58), (0.34, 0.45),
        (0.26, 0.37), (0.10, 0.345), (-0.10, 0.345), (-0.24, 0.36), (-0.32, 0.40)]


def rider(p, x, z, turn, shell, mane):
    """A pony on a coil spring."""
    spin = Matrix.Rotation(turn, 3, "Y")
    at = Vector((x, 0, z))

    def put(u, v, w):
        return at + spin @ Vector((w, v, u))

    lathe([(0.0, 0.03), (0.13, 0.03), (0.14, 0.022), (0.14, -0.03)], at, (0, 1, 0), p["steel"], 24)
    turns = 5
    tube([at + Vector((0.075 * math.cos(math.tau * t), 0.045 + 0.26 * t / turns, 0.075 * math.sin(math.tau * t)))
          for t in [k / 14 for k in range(14 * turns + 1)]], 0.013, p["dark"], 8)
    prism(rounded(-0.15, -0.11, 0.15, 0.11, 0.03, 4), lambda u, v, d: at + spin @ Vector((v, 0.305 + d, u)), (0, 0.02), p["steel"], 0.003)
    body = [(q.x, q.y) for q in curve([(u, v, 0) for u, v in PONY], 3, closed=True)]
    for s in (1, -1):
        prism(body, lambda u, v, d, s=s: put(u, v, s * 0.10 + d), (-0.013, 0.013), shell, 0.005)
        ridge = [(0.10, 0.665), (0.17, 0.80), (0.25, 0.94), (0.31, 1.0), (0.275, 0.86), (0.22, 0.73), (0.18, 0.655)]
        prism(ridge, lambda u, v, d, s=s: put(u, v, s * 0.10 + d * s), (0.010, 0.026), mane, 0.004)
        q = put(0.42, 0.875, s * 0.114)
        lathe([(0.026, 0.0), (0.024, 0.006), (0.0, 0.007)], q, spin @ Vector((s, 0, 0)), p["white"], 16)
        lathe([(0.013, 0.006), (0.011, 0.010), (0.0, 0.011)], q, spin @ Vector((s, 0, 0)), p["dark"], 12)
        rod(put(0.22, 0.735, s * 0.09), put(0.20, 0.735, s * 0.27), 0.015, p["dark"], 12)
        rod(put(0.09, 0.40, s * 0.09), put(0.09, 0.40, s * 0.26), 0.017, p["dark"], 12)
        for u, v in ((-0.22, 0.42), (0.27, 0.45)):
            lathe([(0.016, 0.0), (0.014, 0.006), (0.0, 0.007)], put(u, v, s * 0.113), spin @ Vector((s, 0, 0)), p["steel"], 10)
    prism(rounded(-0.23, -0.15, 0.07, 0.15, 0.05, 5), lambda u, v, d: at + spin @ Vector((v, 0.618 + d + 0.35 * (u + 0.08) ** 2, u)),
          (0, 0.028), mane, 0.008)
    prism([(-0.40, 0.50), (-0.52, 0.40), (-0.50, 0.33), (-0.42, 0.40), (-0.34, 0.47)], lambda u, v, d: put(u, v, d),
          (-0.10, 0.10), mane, 0.006)
    box(at + Vector((-0.085, 0.32, -0.085)), at + Vector((0.085, 0.42, 0.085)), shell, 0.01, 2, spin)
    solid("metal", (x - 0.08, 0.0, z - 0.08), (x + 0.08, 0.34, z + 0.08), turn)
    c = put(-0.02, 0.5, 0)
    solid("board", (c.x - 0.115, 0.34, c.z - 0.33), (c.x + 0.115, 0.645, c.z + 0.33), turn)
    c = put(0.36, 0.8, 0)
    solid("board", (c.x - 0.115, 0.60, c.z - 0.15), (c.x + 0.115, 0.95, c.z + 0.15), turn)


def bin_(p, x, z):
    for k in range(20):
        t = math.tau * k / 20
        c = Vector((x + math.cos(t) * 0.215, 0.46, z + math.sin(t) * 0.215))
        box(c - Vector((0.028, 0.36, 0.011)), c + Vector((0.028, 0.36, 0.011)), p["wood"], 0.005, 1,
            Matrix.Rotation(math.pi / 2 - t, 3, "Y"))
    lathe([(0.0, 0.09), (0.20, 0.09), (0.20, 0.80), (0.185, 0.80), (0.18, 0.14), (0.0, 0.13)], (x, 0, z), (0, 1, 0), p["dark"], 28)
    for y in (0.17, 0.72):
        lathe([(0.226, -0.018), (0.232, -0.018), (0.232, 0.018), (0.226, 0.018)], (x, y, z), (0, 1, 0), p["dark"], 28, closed=True)
    lathe([(0.19, 0.815), (0.24, 0.815), (0.243, 0.825), (0.24, 0.84), (0.19, 0.84)], (x, 0, z), (0, 1, 0), p["teal"], 28, closed=True)
    for k in range(3):
        t = math.tau * (k + 0.3) / 3
        rod((x + math.cos(t) * 0.17, 0.0, z + math.sin(t) * 0.17), (x + math.cos(t) * 0.17, 0.1, z + math.sin(t) * 0.17), 0.02,
            p["dark"], 10)
    solid("metal", (x - 0.21, 0.0, z - 0.21), (x + 0.21, 0.84, z + 0.21))


DEPTH = 4.9  # Road to the foot of the open manhole.


def manhole(p, x, z, lid):
    """The roadworks' open manhole: an iron frame, a brick shaft and its cover."""
    up = (0, 1, 0)
    # Frame, with the recessed seat the cover drops into.
    lathe([(0.372, -0.09), (0.372, -0.032), (0.405, -0.032), (0.405, 0.016), (0.412, 0.020), (0.482, 0.020), (0.490, 0.012), (0.490, -0.04)],
          (x, 0, z), up, p["iron"], 72, 30, closed=True)
    lathe([(0.424, 0.018), (0.424, 0.0225), (0.434, 0.0225), (0.434, 0.018)], (x, 0, z), up, p["iron"], 72, closed=True)
    lathe([(0.462, 0.018), (0.462, 0.0225), (0.472, 0.0225), (0.472, 0.018)], (x, 0, z), up, p["iron"], 72, closed=True)
    # Shaft: mortar behind curved courses of brick, laid to a broken bond.
    n = 60
    ring = [(x + math.cos(math.tau * k / n), z + math.sin(math.tau * k / n)) for k in range(n)]
    wall = [(x + (a - x) * 0.386, y, z + (b - z) * 0.386) for y in (-0.03, -DEPTH - 0.02) for a, b in ring]
    kit.add("shaft", wall, [(k, k + n, (k + 1) % n + n, (k + 1) % n) for k in range(n)], p["mortar"], 60)
    shaft = kit.bpy.context.scene.objects[-1]
    q = shaft.data.polygons[0]
    if q.normal.x * (q.center.x - x) + q.normal.z * (q.center.z - z) > 0:
        shaft.data.flip_normals()
    rng = random.Random(836)
    courses, count = math.ceil((DEPTH - 0.092) / 0.071), 13
    for c in range(courses):
        top = -0.092 - 0.071 * c
        band = p["bricks"][min(7, int(-top / DEPTH * 8))]
        for k in range(count):
            a0 = math.tau * (k + 0.5 * (c % 2)) / count + 0.014
            a1 = a0 + math.tau / count - 0.028
            inner = 0.374 + rng.uniform(-0.003, 0.003)
            turn = [a0 + (a1 - a0) * i / 4 for i in range(5)]
            plan = [(math.cos(t) * inner, math.sin(t) * inner) for t in turn]
            plan += [(math.cos(t) * 0.392, math.sin(t) * 0.392) for t in reversed(turn)]
            mat, tint = p["bricks"][0][0], band[rng.choice((0, 0, 1, 2, 3))].name
            if c < 14:
                prism(plan, lambda u, v, d: (x + u, d, z + v), (top - 0.061, top), mat, 0.004)
                kit.bpy.context.scene.objects[-1]["tint"] = tint
                continue
            # Too deep to see an arris: plain faces, with nothing at the back.
            verts = [(x + u, d, z + v) for d in (top, top - 0.061) for u, v in plan]
            faces = [(i, i + 1, i + 11, i + 10) for i in range(4)] + [(9, 0, 10, 19), (4, 5, 15, 14)]
            faces += [(i, 9 - i, 8 - i, i + 1) for i in range(4)] + [(i + 10, i + 11, 18 - i, 19 - i) for i in range(4)]
            kit.add("brick", verts, faces, mat, 40)
            brick = kit.bpy.context.scene.objects[-1]
            brick["tint"] = tint
            mid = sum((Vector(v) for v in verts), Vector()) / 20
            if sum((q.center - mid).dot(q.normal) * q.area for q in brick.data.polygons) < 0:
                brick.data.flip_normals()
    # The foot: a mortar bench round a pool of standing water, and the sewer.
    foot = -DEPTH
    lathe([(0.386, foot - 0.02), (0.386, foot + 0.05), (0.30, foot + 0.035), (0.27, foot), (0.0, foot - 0.004)], (x, 0, z), up, p["mortar"], 48)
    lathe([(0.285, foot + 0.010), (0.284, foot + 0.012), (0.0, foot + 0.012)], (x, 0, z), up, p["water"], 48)
    for s in (1, -1):
        lathe([(0.17, 0.340), (0.17, 0.375), (0.125, 0.375), (0.125, 0.340)], (x, foot + 0.19, z), (s, 0, 0), p["mortar"], 32, closed=True)
        lathe([(0.126, 0.362), (0.0, 0.362)], (x, foot + 0.19, z), (s, 0, 0), p["slot"], 32)
    # Cover, lying flat on the road: raised studs, a rim and two key slots.
    lx, lz = lid
    y = 0.008
    lathe([(0.0, 0.0), (0.392, 0.0), (0.400, 0.008), (0.400, 0.040), (0.396, 0.045), (0.362, 0.045), (0.358, 0.038), (0.0, 0.038)],
          (lx, y, lz), up, p["iron"], 72, 30)
    slots = [(lx + s * 0.27, lz) for s in (1, -1)]
    pitch = 0.058
    for i in range(-7, 8):
        for j in range(-7, 8):
            a, b = i * pitch, j * pitch
            if math.hypot(a, b) > 0.325 or math.hypot(a, b) < 0.105:
                continue
            if any(abs(lx + a - u) < 0.055 and abs(lz + b - v) < 0.04 for u, v in slots):
                continue
            w, d = (0.021, 0.012) if (i + j) % 2 else (0.012, 0.021)
            box((lx + a - w, y + 0.036, lz + b - d), (lx + a + w, y + 0.0445, lz + b + d), p["iron"], 0.003)
    lathe([(0.078, 0.036), (0.078, 0.045), (0.092, 0.045), (0.092, 0.036)], (lx, y, lz), up, p["iron"], 40, closed=True)
    for u, v in slots:
        box((u - 0.034, y + 0.030, v - 0.011), (u + 0.034, y + 0.0385, v + 0.011), p["slot"], 0.002)
    lettering("SEWER", 0.052, lambda u, v, d: (lx + u, y + 0.038 + d, lz - v), p["iron"], bold=0.001, fit=0.13, depth=0.005, back=0.0)


def main():
    kit.reset()
    p = paints()
    edging(p)
    picnic(p, -15.6, -57.2)
    monkey_bars(p, 15.8, -56.6)
    log_trail(p)
    rider(p, 6.7, -52.9, 2.7, p["gold"], p["blue"])
    rider(p, 8.5, -53.6, -2.5, p["blue"], p["gold"])
    bin_(p, -2.5, -49.55)
    manhole(p, -21.0, 3.4, (-20.05, 4.0))
    if "--preview" in sys.argv:
        kit.preview(Path(sys.argv[sys.argv.index("--preview") + 1]).resolve(),
                    [(-20.3, 1.5, 2.6), (-12.2, 1.7, -54.3), (12.0, 1.9, -53.2), (8.4, 1.3, -50.6), (-11.5, 1.8, -47.6)],
                    [(-20.7, 0, 3.6), (-15.6, 0.4, -57.2), (15.8, 1.1, -56.6), (7.6, 0.5, -53.2), (-16, 0.2, -51.8)])
    else:
        kit.export(Path("assets/embassy-park.glb"), "embassy-park")
        if "--solids" in sys.argv:
            Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(SOLIDS))


if __name__ == "__main__":
    main()
