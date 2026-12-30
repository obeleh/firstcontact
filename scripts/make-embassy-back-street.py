#!/usr/bin/env python3
"""Makes the Back Street behind Main Street's shops look neglected: assets/embassy-back-street.glb.

    pip install bpy numpy
    python3 scripts/make-embassy-back-street.py SCRIPT.ttf [--parts FILE]

Run it from the repository root. The bundled model used Lobster (SIL Open Font
License) for the paint on the wall. Coordinates are the map's: a gutter of
granite setts runs down the middle, with potholes, weeds, litter and things
nobody came back for. `--parts` writes the collision boxes and the dirt the
map puts on the cobbles and the walls.
"""

import json
import math
import random
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import vehicle_kit as kit  # noqa: E402  (loads bpy, which brings mathutils)
from mathutils import Matrix, Vector, noise  # noqa: E402

rng = random.Random(1888)
MID, NORTH, SOUTH = 28.1, 25.2, 30.98  # the gutter, the shops' backs and the perimeter wall
X0, X1 = -40.3, 40.3
BINS = ((-22.4, -16.4), (-14.2, -8.0), (-5.6, 5.6), (21.8, 27.8))  # where the dumpsters stand
# Where setts are gone: x, z, width, depth and whether water stands in it.
HOLES = ((-31.0, 26.9, 1.3, 0.8, True), (-15.4, 29.3, 0.9, 0.8, False), (-3.4, 26.8, 1.4, 0.9, True), (9.0, 27.0, 1.5, 0.9, True), (17.6, 29.4, 0.9, 0.7, False), (23.0, 26.7, 1.2, 0.7, False), (34.6, 27.0, 1.2, 0.9, True))
SOLIDS, STAINS = [], []


def linear(rgb):
    return Vector([((c / 255 + 0.055) / 1.055) ** 2.4 if c > 10 else c / 255 / 12.92 for c in ((rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255)])


def paint(obj, colour):
    layer = obj.data.attributes.new("paint", "FLOAT_VECTOR", "POINT")
    for v, d in zip(obj.data.vertices, layer.data):
        d.vector = colour(v.co)
    return obj


def solid(lo, hi, name="wood", yaw=0.0):
    SOLIDS.append({"name": name, "pos": [round((a + b) / 2, 4) for a, b in zip(lo, hi)], "size": [round(b - a, 4) for a, b in zip(lo, hi)],
                   "rot": [0.0, round(math.sin(yaw / 2), 6), 0.0, round(math.cos(yaw / 2), 6)], "color": 0x6A4A32 if name == "wood" else 0x42484A, "collision_only": True})


def turn(yaw):
    return Matrix.Rotation(yaw, 3, "Y")


def sett(p, x, z, length, wide, top, tilt=0.0, yaw=0.0, low=-0.05):
    """One granite sett with worn edges; its colour drifts from stone to moss."""
    tone = linear(rng.choice((0x77736B, 0x6A675F, 0x827C70, 0x5F5C56, 0x73695C)))
    tone = tone * rng.uniform(0.75, 1.1)
    moss, wet = linear(0x4A5230), linear(0x24241F)
    R = turn(yaw) @ Matrix.Rotation(tilt, 3, "X")
    c = Vector((x, (top + low) / 2, z))
    h = Vector((length / 2, (top - low) / 2, wide / 2))
    obj = kit.box(c - h, c + h, p["stone"], 0.014, 1, turn=R)

    def colour(v):
        n = noise.fractal(Vector(v) * 2.2, 0.9, 2.0, 3)
        c = tone * (1 + 0.25 * noise.noise(Vector(v) * 31))
        return c.lerp(moss, min(0.75, max(0.0, 1.5 * n - 0.1))).lerp(wet, 0.55 if v.y < top - 0.010 else 0.0)

    return paint(obj, colour)


def gutter(p):
    """Three rows of setts laid as a shallow channel, broken by iron drains."""
    drains = (-29.0, -9.5, 12.5, 32.5)
    for row, (dz, wide, top, tilt) in enumerate(((-0.185, 0.17, 0.020, 0.07), (0.0, 0.18, 0.007, 0.0), (0.185, 0.17, 0.020, -0.07))):
        x = X0
        while x < X1:
            long = rng.uniform(0.20, 0.33)
            mid = x + long / 2
            if min(abs(mid - d) for d in drains) > 0.26 + long / 2 and rng.random() > 0.012:
                sett(p, mid, MID + dz + rng.uniform(-0.006, 0.006), long - 0.012, wide, top + rng.uniform(-0.004, 0.005), tilt + rng.uniform(-0.02, 0.02), rng.uniform(-0.015, 0.015))
            x += long
    for d in drains:
        for s in (-1, 1):
            kit.box((d - 0.25, -0.04, MID + s * 0.25 - 0.02), (d + 0.25, 0.022, MID + s * 0.25 + 0.02), p["iron"], 0.005, 1)
            kit.box((d + s * 0.24 - 0.02, -0.04, MID - 0.25), (d + s * 0.24 + 0.02, 0.022, MID + 0.25), p["iron"], 0.005, 1)
        kit.box((d - 0.23, 0.001, MID - 0.23), (d + 0.23, 0.003, MID + 0.23), p["pit"], 0.0)
        for k in range(9):
            kit.box((d - 0.21 + k * 0.0525 - 0.011, 0.004, MID - 0.23), (d - 0.21 + k * 0.0525 + 0.011, 0.019, MID + 0.23), p["iron"], 0.003, 1)
        STAINS.append({"on": "ground", "at": [d, MID], "size": [rng.uniform(1.6, 2.4), rng.uniform(1.2, 1.7)], "color": 0x1E1B16, "opacity": 0.8})
    x = X0
    while x < X1 - 1:  # standing water and silt along the channel
        long = rng.uniform(0.8, 3.2)
        blot(p["water"] if rng.random() < 0.6 else p["silt"], x + long / 2, MID, long, rng.uniform(0.10, 0.17), 0.0105, 0.25)
        x += long + rng.uniform(0.6, 3.6)


def blot(mat, x, z, w, d, y, jag=0.3, n=26):
    """An irregular flat patch."""
    phase = rng.uniform(0, 50)
    ring = []
    for k in range(n):
        t = math.tau * k / n
        r = 1 - jag * (0.5 + 0.5 * noise.noise(Vector((math.cos(t) * 1.6 + phase, math.sin(t) * 1.6, phase))))
        ring.append((x + math.cos(t) * w / 2 * r, y, z + math.sin(t) * d / 2 * r))
    obj = kit.add("blot", ring, [tuple(range(n))], mat, 60)
    if obj.data.polygons and obj.data.polygons[0].normal.y < 0:
        obj.data.flip_normals()
    return obj


def clear(x, z, room=0.4):
    """Away from the dumpsters and the potholes."""
    if any(math.hypot(x - a, z - b) < 1.35 for a, b, *_ in HOLES):
        return False
    return z < 29.1 or all(not a - room < x < b + room for a, b in BINS)


def potholes(p):
    """Places where setts have worked loose: bare earth, a puddle and the stones beside it."""
    for x, z, w, d, wet in HOLES:
        blot(p["earth"], x, z, w, d, 0.005, 0.4)
        if wet:
            blot(p["water"], x + 0.05, z, w * 0.72, d * 0.66, 0.008, 0.4)
        for k in range(rng.randint(6, 9)):
            t = rng.uniform(0, math.tau)
            sett(p, x + math.cos(t) * w * rng.uniform(0.42, 0.66), z + math.sin(t) * d * rng.uniform(0.5, 0.85), rng.uniform(0.13, 0.20), rng.uniform(0.10, 0.14), rng.uniform(0.045, 0.085),
                 rng.uniform(-0.25, 0.25), rng.uniform(0, 3), 0.0)
        STAINS.append({"on": "ground", "at": [x, z], "size": [w * 1.9, d * 2.0], "color": 0x2B2419, "opacity": 0.75})


def weeds(p):
    """Grass and plantain in the joints, thickest where no one walks."""
    def tuft(x, z, tall, count):
        verts, faces = [], []
        for _ in range(count):
            t, lean = rng.uniform(0, math.tau), rng.uniform(0.15, 0.75)
            side = Vector((-math.sin(t), 0, math.cos(t)))
            out = Vector((math.cos(t), 0, math.sin(t)))
            h, w = tall * rng.uniform(0.6, 1.15), rng.uniform(0.004, 0.009)
            foot = Vector((x + rng.uniform(-0.035, 0.035), 0.0, z + rng.uniform(-0.035, 0.035)))
            a = len(verts)
            for k, (f, b) in enumerate(((0, 1.0), (0.5, 0.85), (1.0, 0.0))):
                c = foot + out * lean * h * f * f + Vector((0, h * (f - 0.18 * lean * f * f), 0))
                verts += [c - side * w * b, c + side * w * b] if b else [c]
            faces += [(a, a + 1, a + 3, a + 2), (a + 2, a + 3, a + 4)]
        lush, dry = linear(0x57752F), linear(0x8C8246)
        mix = rng.random() ** 2
        tone = lush.lerp(dry, mix) * rng.uniform(0.75, 1.15)
        paint(kit.add("tuft", verts, faces, p["blade"], 60), lambda v: tone * (0.55 + 3.0 * min(0.2, v.y)))

    for wall, sign, count in ((NORTH + 0.05, 1, 120), (SOUTH - 0.05, -1, 150)):
        for _ in range(count):
            x = rng.uniform(X0, X1)
            if abs(noise.noise(Vector((x * 0.25, wall, 0)))) > 0.08:
                tuft(x, wall + sign * abs(rng.gauss(0, 0.07)), rng.uniform(0.07, 0.26), rng.randint(4, 9))
    for _ in range(150):
        s = rng.choice((-1, 1))
        tuft(rng.uniform(X0, X1), MID + s * rng.uniform(0.27, 0.33), rng.uniform(0.03, 0.10), rng.randint(3, 6))
    for _ in range(90):
        tuft(rng.uniform(X0, X1), rng.uniform(NORTH + 0.3, SOUTH - 0.3), rng.uniform(0.02, 0.07), rng.randint(3, 5))


def litter(p):
    for _ in range(26):  # cans, some of them trodden flat
        x, z = spot()
        flat = rng.random() < 0.35
        r, h = 0.033, 0.030 if flat else 0.115
        axis = Vector((0, 1, 0)) if flat else Vector((math.cos(q := rng.uniform(0, 6.28)), 0, math.sin(q)))
        at = Vector((x, 0.004 if flat else r + 0.004, z))
        kit.lathe([(0, 0), (r * 0.8, 0), (r, h * 0.06), (r, h * 0.92), (r * 0.82, h), (0, h * 0.98)], at, axis, p[rng.choice(("can1", "can2", "can3"))], 14)
    for _ in range(13):  # bottles
        x, z = spot()
        q = rng.uniform(0, 6.28)
        kit.lathe([(0, 0), (0.034, 0.002), (0.036, 0.02), (0.036, 0.14), (0.015, 0.19), (0.013, 0.235), (0, 0.235)], (x, 0.040, z), (math.cos(q), 0, math.sin(q)), p[rng.choice(("bottle", "brown"))], 14)
    for _ in range(46):  # paper and wrappers
        x, z = spot()
        w, d, R = rng.uniform(0.06, 0.24), rng.uniform(0.05, 0.17), turn(rng.uniform(0, 6))
        n, seed = 5, rng.uniform(0, 90)
        verts = []
        for j in range(n + 1):
            for i in range(n + 1):
                a, b = i / n - 0.5, j / n - 0.5
                lift = 0.006 + 0.05 * w / 0.2 * max(0, noise.noise(Vector((a * 3 + seed, b * 3, seed))) + 0.25)
                verts.append(Vector((x, lift, z)) + R @ Vector((a * w, 0, b * d)))
        obj = kit.add("paper", verts, [(j * (n + 1) + i, (j + 1) * (n + 1) + i, (j + 1) * (n + 1) + i + 1, j * (n + 1) + i + 1) for j in range(n) for i in range(n)], p["paper"], 60)
        if sum(f.normal.y * f.area for f in obj.data.polygons) < 0:
            obj.data.flip_normals()
        tone = linear(rng.choice((0xC9C4B4, 0xB7AF9B, 0xA9B4BC, 0xC07A5E, 0xCFC6A2))) * rng.uniform(0.6, 1.0)
        paint(obj, lambda v, tone=tone: tone * (0.8 + 0.4 * noise.noise(Vector(v) * 14)))
    for _ in range(11):  # sodden cardboard
        x, z = spot()
        w, d, R = rng.uniform(0.4, 0.95), rng.uniform(0.3, 0.7), turn(rng.uniform(0, 6))
        c = Vector((x, 0.010, z))
        obj = kit.box(c - Vector((w / 2, 0.005, d / 2)), c + Vector((w / 2, 0.005, d / 2)), p["card"], 0.0, turn=R)
        kit.box(c + Vector((-0.002, 0.0045, -d / 2)), c + Vector((0.002, 0.0062, d / 2)), p["crease"], 0.0, turn=R)
        del obj


def spot():
    """Rubbish gathers along the walls and in the channel."""
    while True:
        x = rng.uniform(X0 + 0.5, X1 - 0.5)
        z = rng.choice((NORTH + 0.12 + abs(rng.gauss(0, 0.45)), SOUTH - 0.15 - abs(rng.gauss(0, 0.45)), rng.gauss(MID, 0.5), rng.uniform(NORTH + 0.3, SOUTH - 0.4)))
        if NORTH + 0.1 < z < SOUTH - 0.1 and clear(x, z):
            return x, z


def pallet(p, x, y, z, yaw, lean=0.0, broken=()):
    R = turn(yaw) @ Matrix.Rotation(lean, 3, "X")
    c = Vector((x, y, z))

    def board(lo, hi):
        lo, hi = Vector(lo), Vector(hi)
        mid = c + R @ ((lo + hi) / 2)
        h = (hi - lo) / 2
        tone = linear(rng.choice((0x9A7B54, 0x84694A, 0x8E7A60, 0x75624B))) * rng.uniform(0.7, 1.05)
        grain = rng.uniform(0, 90)
        paint(kit.box(mid - h, mid + h, p["wood"], 0.004, 1, turn=R), lambda v: tone * (1 + 0.3 * noise.noise(Vector((v.x * 7 + grain, v.y * 9, v.z * 7)))))

    for k in range(7):
        if k not in broken:
            u = -0.55 + k * 1.1 / 6
            board((-0.6, 0.122, u - 0.048), (0.6 if k != 5 or not broken else 0.12, 0.144, u + 0.048))
    for u in (-0.55, 0, 0.55):
        board((u - 0.05, 0.022, -0.6), (u + 0.05, 0.122, 0.6))
        board((u - 0.05, 0.0, -0.6), (u + 0.05, 0.022, 0.6))


def tyre(p, c, axis, r=0.32):
    w, bore = 0.19, r * 0.60
    prof = [(bore, -w * 0.36), (bore + 0.02, -w * 0.5), (r * 0.88, -w * 0.5), (r * 0.97, -w * 0.42), (r, -w * 0.30), (r, w * 0.30), (r * 0.97, w * 0.42), (r * 0.88, w * 0.5), (bore + 0.02, w * 0.5), (bore, w * 0.36), (bore + 0.03, w * 0.2), (bore + 0.03, -w * 0.2)]
    kit.lathe(prof, c, axis, p["rubber"], 40, closed=True)
    for k in range(-1, 2):
        kit.lathe([(r + 0.001, k * 0.045 - 0.005), (r + 0.001, k * 0.045 + 0.005)], c, axis, p["pit"], 40)


def junk(p):
    # Pallets: a stack by the bookshop's back, one leaning on the perimeter wall.
    for k in range(4):
        pallet(p, 14.2 + 0.03 * (k % 2), k * 0.146, 26.05, 0.03 * (-1) ** k, broken=(5, 2) if k == 3 else ())
    solid((13.58, 0, 25.43), (14.85, 0.585, 26.67))
    pallet(p, -25.0, 0.62, 30.62, 0.0, -1.27, (4,))
    solid((-25.62, 0, 30.40), (-24.38, 1.18, 30.98))
    # Worn tyres.
    for k in range(3):
        tyre(p, (30.9 + 0.03 * k, 0.10 + k * 0.192, 30.45 - 0.02 * k), (0.02, 1, 0.01))
    tyre(p, (31.62, 0.31, 30.62), (0.10, 0.25, 0.96))
    tyre(p, (-7.7, 0.10, 25.75), (0, 1, 0))
    solid((30.60, 0, 30.13), (31.25, 0.59, 30.77), "metal")
    solid((31.30, 0, 30.48), (31.94, 0.63, 30.86), "metal")
    solid((-7.99, 0, 25.46), (-7.41, 0.20, 26.04), "metal")
    # A mattress someone could not take along.
    R = turn(0.05) @ Matrix.Rotation(-0.16, 3, "X")
    c, h = Vector((-34.2, 0.70, 30.66)), Vector((0.95, 0.69, 0.095))
    n, k = 96, 40
    verts, faces = [], []
    for side in (-1, 1):
        for j in range(k + 1):
            for i in range(n + 1):
                u, v = 2 * i / n - 1, 2 * j / k - 1
                edge = min(1, (1 - abs(u)) * 9) ** 0.5 * min(1, (1 - abs(v)) * 7) ** 0.5
                quilt = 0.62 + 0.38 * abs(math.sin(u * 8.6) * math.sin(v * 6.3)) ** 0.5
                sag = 0.05 * (1 - v) * (1 - u * u) * 0.5
                verts.append(c + R @ Vector((u * h.x, v * h.y, side * h.z * (0.45 + 0.55 * edge * quilt) - sag)))
        o = 0 if side < 0 else (n + 1) * (k + 1)
        faces += [(o + j * (n + 1) + i, o + j * (n + 1) + i + 1, o + (j + 1) * (n + 1) + i + 1, o + (j + 1) * (n + 1) + i) for j in range(k) for i in range(n)]
    ring = [i for i in range(n)] + [j * (n + 1) + n for j in range(k)] + [k * (n + 1) + i for i in range(n, 0, -1)] + [j * (n + 1) for j in range(k, 0, -1)]
    o = (n + 1) * (k + 1)
    faces += [(a, b, o + b, o + a) for a, b in zip(ring, ring[1:] + ring[:1])]
    ticking, stripe, brown = linear(0xB9B3A2), linear(0x6E7C8C), linear(0x6B5232)

    def cloth(v):
        u = (Vector(v) - c).x
        t = ticking.lerp(stripe, 0.8 if math.sin(u * 42) > 0.5 else 0.0)
        return t.lerp(brown, min(0.8, max(0, 1.6 * noise.fractal(Vector(v) * 1.7 + Vector((3, 0, 0)), 0.9, 2.0, 3) + 0.5 * (0.45 - v.y))))

    paint(kit.add("mattress", verts, faces, p["cloth"], 60), cloth)
    solid((-35.15, 0, 30.40), (-33.25, 1.38, 30.90))
    # A traffic cone on its side and a bucket.
    kit.lathe([(0.0, 0.0), (0.18, 0.0), (0.18, 0.02), (0.13, 0.03), (0.03, 0.50), (0.0, 0.50)], (18.2, 0.145, 28.9), Vector((0.8, -0.22, 0.5)).normalized(), p["orange"], 28)
    kit.lathe([(0.094, 0.20), (0.066, 0.33)], (18.2, 0.146, 28.9), Vector((0.8, -0.22, 0.5)).normalized(), p["band"], 28)
    kit.lathe([(0.0, 0.0), (0.11, 0.0), (0.14, 0.27), (0.15, 0.27), (0.12, 0.012), (0.0, 0.012)], (-20.4, 0.0, 25.55), (0, 1, 0), p["bucket"], 24)


def tags(p, font):
    """Paint on the perimeter wall, over the band of grime."""
    wall = SOUTH + 0.018
    for text, size, x, y, ink, edge in (("tidy who?", 0.85, 8.3, 1.25, "spray1", "spray2"), ("NO FUTURE", 0.55, -30.2, 1.95, "spray3", None), ("BLEK", 1.05, 19.2, 1.30, "spray2", "spray4"), ("out back", 0.5, -7.1, 1.75, "spray4", None)):
        place = lambda u, v, d, x=x, y=y: (x - u, y + v + 0.05 * u, wall - d)  # noqa: E731
        if edge:
            kit.lettering(text, size, lambda u, v, d, q=place: q(u, v, d * 0.5), p[edge], font, bold=0.05, depth=0.004)
        kit.lettering(text, size, lambda u, v, d, q=place: q(u, v, 0.004 + d), p[ink], font, bold=0.006, depth=0.003)
        for _ in range(9):  # runs of paint
            u = rng.uniform(-0.4, 0.4) * len(text) * size * 0.42
            h = rng.uniform(0.12, 0.5)
            kit.box((x - u - 0.006, y - size * 0.22 - h, wall - 0.005), (x - u + 0.006, y - size * 0.12, wall + 0.002), p[ink], 0.0)


def dirt():
    """Grime for the map to lay over the cobbles and up the walls."""
    add = lambda on, at, size, color, opacity: STAINS.append({"on": on, "at": [round(v, 3) for v in at], "size": [round(v, 3) for v in size], "color": color, "opacity": round(opacity, 2)})  # noqa: E731
    x = X0 + 1.5
    while x < X1 - 1:
        add("ground", (x, MID), (rng.uniform(3.4, 4.6), rng.uniform(1.4, 2.2)), 0x1C1A12, rng.uniform(0.85, 1.0))
        add("ground", (x + rng.uniform(-1, 1), NORTH + 0.35), (rng.uniform(3.2, 4.6), rng.uniform(0.9, 1.4)), 0x33371F, rng.uniform(0.65, 0.9))
        add("ground", (x + rng.uniform(-1, 1), SOUTH - 0.35), (rng.uniform(3.2, 4.6), rng.uniform(1.0, 1.6)), 0x2C3019, rng.uniform(0.7, 0.95))
        x += 3.1
    for _ in range(120):
        w = rng.uniform(0.7, 3.0)
        add("ground", (rng.uniform(X0 + 1.5, X1 - 1.5), rng.uniform(NORTH + 0.9, SOUTH - 0.9)), (w, w * rng.uniform(0.5, 0.9)), rng.choice((0x1B1A17, 0x1B1A17, 0x2E2617, 0x23260F)), rng.uniform(0.75, 1.0))
    for on, a, b, wide in (("shops", X0 + 1, X1 - 1, 3.4), ("wall", X0 + 1, X1 - 1, 3.0)):
        x = a
        while x < b:
            add(on, (x, 0.55 + rng.uniform(-0.1, 0.15)), (rng.uniform(3.0, 4.4), rng.uniform(1.0, 1.7)), rng.choice((0x20230F, 0x1E1912, 0x2A2814)), rng.uniform(0.85, 1.0))
            if rng.random() < 0.6:
                add(on, (x + rng.uniform(-1, 1), rng.uniform(1.8, 2.9)), (rng.uniform(1.0, 2.4), rng.uniform(1.4, 2.4)), 0x1E1912, rng.uniform(0.6, 0.85))
            x += wide


def main():
    kit.reset()
    font = Path(sys.argv[1]).resolve()
    m = kit.material
    p = {"stone": m("Gutter setts", 0x77736B, 0.0, 0.85), "iron": m("Drain iron", 0x35322E, 0.6, 0.6), "pit": m("Dark of the drain", 0x0B0A09, 0.0, 0.95),
         "water": m("Standing water", 0x1E201C, 0.0, 0.05, 0.72), "silt": m("Silt", 0x3A3226, 0.0, 0.9), "earth": m("Bare earth", 0x241D13, 0.0, 0.95), "blade": m("Weeds", 0x57752F, 0.0, 0.8),
         "can1": m("Can red", 0x9B2A22, 0.5, 0.4), "can2": m("Can silver", 0x9A9C9B, 0.7, 0.4), "can3": m("Can green", 0x2F6B45, 0.5, 0.4), "bottle": m("Green bottle", 0x24452A, 0.0, 0.12), "brown": m("Brown bottle", 0x4A2A12, 0.0, 0.12),
         "paper": m("Waste paper", 0xC9C4B4, 0.0, 0.9), "card": m("Wet carton", 0x7D6040, 0.0, 0.92), "crease": m("Wet carton crease", 0x503B26, 0.0, 0.92), "wood": m("Pallet wood", 0x8E7A60, 0.0, 0.9), "rubber": m("Old tyre", 0x1D1D1C, 0.0, 0.88),
         "cloth": m("Mattress ticking", 0xB9B3A2, 0.0, 0.95), "orange": m("Cone orange", 0xC4501E, 0.0, 0.6), "band": m("Cone band", 0xC9C6BC, 0.0, 0.5), "bucket": m("Builder's bucket", 0x23262A, 0.0, 0.7),
         "spray1": m("Spray white", 0xCFCBC0, 0.0, 0.7), "spray2": m("Spray blue", 0x23538C, 0.0, 0.7), "spray3": m("Spray black", 0x18181A, 0.0, 0.7), "spray4": m("Spray orange", 0xC2602A, 0.0, 0.7)}
    gutter(p)
    potholes(p)
    weeds(p)
    litter(p)
    junk(p)
    tags(p, font)
    dirt()
    if "--parts" in sys.argv:
        Path(sys.argv[sys.argv.index("--parts") + 1]).write_text(json.dumps({"solids": SOLIDS, "stains": STAINS}))
    kit.export(Path("assets/embassy-back-street.glb"), "embassy-back-street")


if __name__ == "__main__":
    main()
