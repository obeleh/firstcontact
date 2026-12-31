#!/usr/bin/env python3
"""Dresses the Back Street behind Main Street's shops: assets/embassy-back-street.glb.

    pip install bpy numpy
    python3 scripts/make-embassy-back-street.py [--parts FILE]

Run it from the repository root. Coordinates are the map's: a gutter of granite
setts runs down the middle, with a few weeds, some litter and what the shops
keep behind their doors. `--parts` writes the collision boxes and the light
wear the map puts on the cobbles and the walls.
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
        STAINS.append({"on": "ground", "at": [d, MID], "size": [rng.uniform(1.6, 2.4), rng.uniform(1.2, 1.7)], "color": 0x3A362C, "opacity": 0.35})


def clear(x, z, room=0.4):
    """Away from the dumpsters."""
    return z < 29.1 or all(not a - room < x < b + room for a, b in BINS)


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

    for wall, sign, count in ((NORTH + 0.05, 1, 60), (SOUTH - 0.05, -1, 75)):
        for _ in range(count):
            x = rng.uniform(X0, X1)
            if abs(noise.noise(Vector((x * 0.25, wall, 0)))) > 0.08:
                tuft(x, wall + sign * abs(rng.gauss(0, 0.07)), rng.uniform(0.07, 0.26), rng.randint(4, 9))
    for _ in range(60):
        s = rng.choice((-1, 1))
        tuft(rng.uniform(X0, X1), MID + s * rng.uniform(0.27, 0.33), rng.uniform(0.03, 0.10), rng.randint(3, 6))
    for _ in range(30):
        tuft(rng.uniform(X0, X1), rng.uniform(NORTH + 0.3, SOUTH - 0.3), rng.uniform(0.02, 0.07), rng.randint(3, 5))


def litter(p):
    for _ in range(7):  # paper and wrappers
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


def junk(p):
    # Pallets: a stack by the bookshop's back, one leaning on the perimeter wall.
    for k in range(4):
        pallet(p, 14.2 + 0.03 * (k % 2), k * 0.146, 26.05, 0.03 * (-1) ** k, broken=(5, 2) if k == 3 else ())
    solid((13.58, 0, 25.43), (14.85, 0.585, 26.67))
    pallet(p, -25.0, 0.62, 30.62, 0.0, -1.27, (4,))
    solid((-25.62, 0, 30.40), (-24.38, 1.18, 30.98))


def dirt():
    """Light wear for the map to lay over the cobbles and up the walls."""
    add = lambda on, at, size, color, opacity: STAINS.append({"on": on, "at": [round(v, 3) for v in at], "size": [round(v, 3) for v in size], "color": color, "opacity": round(opacity, 2)})  # noqa: E731
    x = X0 + 1.5
    while x < X1 - 1:
        add("ground", (x, MID), (rng.uniform(3.4, 4.6), rng.uniform(1.4, 2.2)), 0x3A372B, rng.uniform(0.25, 0.4))
        add("ground", (x + rng.uniform(-1, 1), NORTH + 0.35), (rng.uniform(3.2, 4.6), rng.uniform(0.9, 1.4)), 0x3F432B, rng.uniform(0.25, 0.4))
        add("ground", (x + rng.uniform(-1, 1), SOUTH - 0.35), (rng.uniform(3.2, 4.6), rng.uniform(1.0, 1.6)), 0x3F432B, rng.uniform(0.25, 0.4))
        x += 3.1
    for _ in range(12):  # dust
        w = rng.uniform(0.7, 3.0)
        add("ground", (rng.uniform(X0 + 1.5, X1 - 1.5), rng.uniform(NORTH + 0.9, SOUTH - 0.9)), (w, w * rng.uniform(0.5, 0.9)), 0x5A5040, rng.uniform(0.2, 0.35))
    for on, a, b, wide in (("shops", X0 + 1, X1 - 1, 3.4), ("wall", X0 + 1, X1 - 1, 3.0)):
        x = a
        while x < b:
            add(on, (x, 0.55 + rng.uniform(-0.1, 0.15)), (rng.uniform(3.0, 4.4), rng.uniform(1.0, 1.7)), rng.choice((0x34372A, 0x38322A)), rng.uniform(0.25, 0.4))
            x += wide


def main():
    kit.reset()
    m = kit.material
    p = {"stone": m("Gutter setts", 0x77736B, 0.0, 0.85), "iron": m("Drain iron", 0x35322E, 0.6, 0.6), "pit": m("Dark of the drain", 0x0B0A09, 0.0, 0.95),
         "water": m("Standing water", 0x1E201C, 0.0, 0.05, 0.72), "silt": m("Silt", 0x3A3226, 0.0, 0.9), "earth": m("Bare earth", 0x241D13, 0.0, 0.95), "blade": m("Weeds", 0x57752F, 0.0, 0.8),
         "paper": m("Waste paper", 0xC9C4B4, 0.0, 0.9), "card": m("Wet carton", 0x7D6040, 0.0, 0.92), "crease": m("Wet carton crease", 0x503B26, 0.0, 0.92), "wood": m("Pallet wood", 0x8E7A60, 0.0, 0.9)}
    gutter(p)
    weeds(p)
    litter(p)
    junk(p)
    dirt()
    if "--parts" in sys.argv:
        Path(sys.argv[sys.argv.index("--parts") + 1]).write_text(json.dumps({"solids": SOLIDS, "stains": STAINS}))
    kit.export(Path("assets/embassy-back-street.glb"), "embassy-back-street")


if __name__ == "__main__":
    main()
