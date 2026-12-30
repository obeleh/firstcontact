#!/usr/bin/env python3
"""Makes the row of dumpsters in the back street behind Main Street's shops.

    pip install bpy numpy
    python3 scripts/make-embassy-dumpsters.py [--pair] [--solids FILE]

Run it from the repository root. The model's origin is on the ground at
(0, 0, 30.01) of the Embassy; the fronts face the shops along -z and the lids
hinge along the perimeter wall. `--solids` writes the collision boxes in map
coordinates. `--pair` makes `embassy-dumpster-pair.glb` instead: two older bins
that the map repeats along the street, with their boxes around the model's own
origin.
"""

import json
import math
import random
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import vehicle_kit as kit  # noqa: E402  (loads bpy, which brings mathutils)
from mathutils import Matrix, Vector, noise  # noqa: E402

ORIGIN = Vector((0, 0, 30.01))
HALF = 0.92  # half the width of a body
LOW, FRONT, BACK = 0.19, 1.12, 1.42  # floor, front rim and back rim heights
Z0, Z1, ZB = -0.52, -0.64, 0.60  # front wall at the floor and rim, back wall
SLOPE = math.atan2(BACK - FRONT, ZB - Z1)
LID = math.hypot(BACK - FRONT, ZB - Z1) + 0.05

# Middle, turn in degrees, paint, lid angles in degrees above closed, number.
ROW = [
    (-4.02, 1.5, 0x2F5D43, (0, 0), "17"),
    (-1.72, -1.0, 0x2F5D43, (0, 118), "18"),
    (1.92, 2.0, 0x2C4F74, (13, 0), "42"),
    (4.20, -1.5, 0x3C5E4B, (0, 0), "23"),
]
# The two that stand elsewhere in the street.
PAIR = [(-1.12, -4.0, 0x5B3A2C, (0, 9), "31"), (1.16, 3.0, 0x2F5D43, (104, 0), "36")]
solids = []


def linear(rgb):
    return Vector([((c / 255 + 0.055) / 1.055) ** 2.4 if c > 10 else c / 255 / 12.92
                   for c in ((rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255)])


RUST, DEEP, GRIME = linear(0x7E4423), linear(0x4A2817), linear(0x2C2720)


def step(a, b, x):
    t = min(1, max(0, (x - a) / (b - a)))
    return t * t * (3 - 2 * t)


class Dumpster:
    """Parts are placed in the body's own frame, then turned into the row."""

    def __init__(self, x, turn, paint, seed, m):
        self.spin = Matrix.Rotation(math.radians(turn), 3, "Y")
        self.at = Vector((x, 0, 0))
        self.turn = turn
        self.base = linear(paint)
        self.seed = Vector((seed * 7.3, seed * 3.1, seed * 5.7))
        self.rng = random.Random(seed)
        self.m = m

    def world(self, p):
        return self.at + self.spin @ Vector(p)

    def wear(self, p):
        """Sun-faded paint, streaks from the rim, grime and rust low down."""
        p = Vector(p)
        q = p + self.seed
        broad = noise.fractal(q * 1.7, 0.9, 2.0, 4)
        fine = noise.fractal(q * 9.0, 0.8, 2.1, 4)
        streak = noise.fractal(Vector((q.x * 13, q.y * 0.9, q.z * 13)), 0.9, 2.0, 3)
        c = self.base * (1.0 + 0.22 * broad + 0.10 * fine)
        fade = 0.16 * step(0.5, 1.4, p.y) + 0.12 * max(0, broad)
        c = c.lerp(Vector((0.42, 0.45, 0.42)), min(0.3, fade))
        c = c.lerp(GRIME, 0.75 * step(0.05, 0.55, streak + 0.18) * step(0.15, 0.95, p.y) * 0.6)
        c = c.lerp(GRIME, 0.8 * step(0.62, 0.16, p.y + 0.16 * broad + 0.08 * fine))
        rust = step(0.30, 0.62, 0.55 * fine + 0.5 * broad + 0.55 * step(0.45, 0.17, p.y)
                    + 0.25 * step(0.25, 0.7, streak))
        return c.lerp(RUST.lerp(DEEP, step(-0.2, 0.5, fine)), rust)

    def finish(self, obj, wear=True, colour=None):
        """Turns a part made in the body's frame and paints its vertices."""
        mesh = obj.data
        if wear or colour:
            layer = mesh.attributes.new("paint", "FLOAT_VECTOR", "POINT")
            for v, d in zip(mesh.vertices, layer.data):
                d.vector = (colour or self.wear)(v.co.copy())
        for v in mesh.vertices:
            v.co = self.world(v.co)
        return obj

    def box(self, lo, hi, mat="steel", bevel=0.006, turn=None, wear=None):
        return self.finish(kit.box(lo, hi, self.m[mat], bevel, turn=turn), mat == "steel" if wear is None else wear)

    def sheet(self, corners, nu, nv, out, dents=0.0, mat="steel", colour=None):
        """A steel skin seen from `out`, knocked about by the lorry."""
        a, b, c, d = map(Vector, corners)
        out = Vector(out)
        verts, faces = [], []
        for j in range(nv + 1):
            for i in range(nu + 1):
                s, t = i / nu, j / nv
                p = a.lerp(b, s).lerp(d.lerp(c, s), t)
                hold = min(1, 8 * s, 8 * (1 - s)) * min(1, 6 * t, 6 * (1 - t))
                knock = noise.fractal(p * 3.1 + self.seed, 1.0, 2.0, 2)
                verts.append(p - out * dents * hold * (max(0, knock) + 0.25 * abs(knock)))
        for j in range(nv):
            for i in range(nu):
                k = j * (nu + 1) + i
                faces.append((k, k + 1, k + nu + 2, k + nu + 1))
        obj = kit.add("sheet", verts, faces, self.m[mat], 60)
        if sum((f.normal * f.area for f in obj.data.polygons), Vector()).dot(out) < 0:
            obj.data.flip_normals()
        return self.finish(obj, mat == "steel", colour)

    def flake(self, at, u, v, out, w, h, mat, jag=0.35, points=11):
        """An irregular chip, scrape or drip lying on a skin."""
        ring = []
        for k in range(points):
            t = math.tau * k / points
            r = 1 - jag * self.rng.random()
            ring.append(Vector(at) + Vector(u) * math.cos(t) * r * w / 2 + Vector(v) * math.sin(t) * r * h / 2 + Vector(out) * 0.0022)
        obj = kit.add("flake", ring, [tuple(range(points))], self.m[mat], 60)
        if obj.data.polygons and obj.data.polygons[0].normal.dot(Vector(out)) < 0:
            obj.data.flip_normals()
        self.finish(obj, False)

    def solid(self, lo, hi, name="metal"):
        lo, hi = Vector(lo), Vector(hi)
        p = ORIGIN + self.world((lo + hi) / 2)
        half = math.radians(self.turn) / 2
        solids.append({"name": name, "pos": [round(c, 3) for c in p], "size": [round(c, 3) for c in hi - lo],
                       "rot": [0.0, round(math.sin(half), 6), 0.0, round(math.cos(half), 6)],
                       "color": 0x42484A, "collision_only": True})

    # The front leans out: its point at height `y`, `d` proud of the skin.
    def front(self, x, y, d=0.0):
        t = (y - LOW) / (FRONT - LOW)
        return Vector((x, y, Z0 + (Z1 - Z0) * t - d))

    def body(self, number):
        w, rng = HALF, self.rng
        up = Vector((0, FRONT - LOW, Z1 - Z0)).normalized()
        self.sheet([(-w, LOW, Z0), (w, LOW, Z0), (w, FRONT, Z1), (-w, FRONT, Z1)], 56, 30, (0, 0, -1), 0.035)
        for s in (-1, 1):
            x = s * w
            self.sheet([(x, LOW, Z0), (x, LOW, ZB), (x, BACK, ZB), (x, FRONT, Z1)], 38, 34, (s, 0, 0), 0.028)
            i = s * (w - 0.012)
            self.sheet([(i, LOW, Z0), (i, LOW, ZB), (i, BACK, ZB), (i, FRONT, Z1)], 10, 10, (-s, 0, 0))
        self.sheet([(-w, LOW, ZB), (w, LOW, ZB), (w, BACK, ZB), (-w, BACK, ZB)], 24, 16, (0, 0, 1), 0.02)
        i = 0.012
        self.sheet([(-w, LOW, ZB - i), (w, LOW, ZB - i), (w, BACK, ZB - i), (-w, BACK, ZB - i)], 14, 10, (0, 0, -1))
        self.sheet([(-w, LOW, Z0 + i), (w, LOW, Z0 + i), (w, FRONT, Z1 + i), (-w, FRONT, Z1 + i)], 14, 8, (0, 0, 1))
        self.box((-w, LOW - 0.02, Z0), (w, LOW + 0.004, ZB))

        # Folded rim: a square tube round the mouth.
        self.box((-w - 0.03, FRONT - 0.06, Z1 - 0.035), (w + 0.03, FRONT + 0.004, Z1 + 0.025), bevel=0.01)
        self.box((-w - 0.03, BACK - 0.06, ZB - 0.025), (w + 0.03, BACK + 0.004, ZB + 0.03), bevel=0.01)
        tilt = Matrix.Rotation(-SLOPE, 3, "X")
        mid, run = Vector((0, (FRONT + BACK) / 2 - 0.028, (Z1 + ZB) / 2)), LID - 0.06
        for s in (-1, 1):
            for k in range(6):  # short lengths, so rust can come and go
                c = mid + tilt @ Vector((s * (w + 0.002), 0, run * ((k + 0.5) / 6 - 0.5)))
                h = Vector((0.03, 0.03, run / 12 + 0.001))
                self.box(c - h, c + h, bevel=0.0, turn=tilt)
        # Pressed channels stiffen the front; angles close its corners.
        for x in (-0.62, 0.0, 0.62):
            n = 7
            for k in range(n):
                lo, hi = (LOW + 0.02 + (FRONT - 0.09 - LOW) * q / n for q in (k, k + 1))
                pts = [self.front(x + u, y, d) for y in (lo, hi) for u, d in ((-0.05, 0), (-0.032, 0.034), (0.032, 0.034), (0.05, 0))]
                self.finish(kit.add("rib", pts, [(0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (0, 3, 2, 1), (4, 5, 6, 7)], self.m["steel"], 20))
        for s in (-1, 1):
            n = 6
            for k in range(n):
                lo, hi = (LOW + (FRONT - 0.06 - LOW) * q / n for q in (k, k + 1))
                pts = [self.front(s * x, y, d) for y in (lo, hi)
                       for x, d in ((w - 0.05, 0.0), (w - 0.05, 0.006), (w + 0.007, 0.006), (w + 0.007, -0.05), (w, -0.05))]
                self.finish(kit.add("angle", pts, [(a, a + 1, a + 6, a + 5) for a in range(4)] + [(0, 1, 2, 3, 4), (5, 6, 7, 8, 9)],
                                    self.m["steel"], 20))
        # Skid rails, wheels and the sleeves the lorry's forks slide into.
        for z in (-0.40, 0.46):
            self.box((-w, LOW - 0.055, z - 0.03), (w, LOW - 0.018, z + 0.03))
        for s in (-1, 1):
            for z in (-0.38, 0.44):
                self.caster(s * (w - 0.13), z, rng.uniform(-70, 70))
            x0, x1, y0, y1, t = s * w, s * (w + 0.115), 0.66, 0.83, 0.008
            for k in range(6):
                za, zb = (-0.50 + 1.02 * q / 6 for q in (k, k + 1))
                lo, hi = min(x0, x1), max(x0, x1)
                self.box((lo, y1 - t, za), (hi, y1, zb), bevel=0)
                self.box((lo, y0, za), (hi, y0 + t, zb), bevel=0)
                self.box((min(x1, x1 - s * t), y0, za), (max(x1, x1 - s * t), y1, zb), bevel=0)
            for z in (-0.5, 0.52):  # thicker lips, worn bare by the forks
                for lo, hi in (((x0, y1 - 0.004, z - 0.02), (x1 + s * 0.006, y1 + 0.012, z + 0.02)),
                               ((x0, y0 - 0.012, z - 0.02), (x1 + s * 0.006, y0 + 0.004, z + 0.02)),
                               ((x1 - s * 0.006, y0 - 0.012, z - 0.02), (x1 + s * 0.01, y1 + 0.012, z + 0.02))):
                    self.box([min(a, b) for a, b in zip(lo, hi)], [max(a, b) for a, b in zip(lo, hi)], "bare", 0.002)
            # Weld gussets above and below the sleeve.
            for z in (-0.28, 0.02, 0.32):
                for y, f in ((y1, 1), (y0, -1)):
                    pts = [(x0 + s * a, y + f * b, z + e) for e in (-0.005, 0.005) for a, b in ((0, 0), (0.09, 0), (0, 0.09))]
                    self.finish(kit.add("gusset", pts, [(0, 1, 2), (3, 4, 5), (0, 1, 4, 3), (1, 2, 5, 4), (2, 0, 3, 5)],
                                        self.m["steel"], 20))
        self.scars(up)
        self.stickers(number)

        self.solid((-w - 0.02, 0, Z1), (w + 0.02, FRONT + 0.02, Z1 + 0.10))
        self.solid((-w - 0.02, 0, ZB - 0.08), (w + 0.02, BACK + 0.03, ZB + 0.03))
        for s in (-1, 1):
            a, b = sorted((s * (w - 0.06), s * (w + 0.115)))
            self.solid((a, 0, Z1 + 0.10), (b, 1.24, ZB - 0.08))

    def caster(self, x, z, yaw):
        turn = Matrix.Rotation(math.radians(yaw), 3, "Y")
        hub = Vector((x, 0.066, z))

        def at(p):
            return hub + turn @ Vector(p)

        axle = turn @ Vector((1, 0, 0))
        back = Vector((0, 0, 0.03))
        for profile, mat in (([(0.0, -0.021), (0.052, -0.021), (0.062, -0.015), (0.064, 0), (0.062, 0.015), (0.052, 0.021), (0.0, 0.021)], "rubber"),
                             ([(0.0, -0.025), (0.036, -0.025), (0.04, -0.02), (0.04, 0.02), (0.036, 0.025), (0.0, 0.025)], "bare")):
            self.finish(kit.lathe(profile, at(back), axle, self.m[mat], 24), False)
        self.finish(kit.rod(at(back + Vector((-0.042, 0, 0))), at(back + Vector((0.042, 0, 0))), 0.008, self.m["bare"], 8), False)
        for s in (-1, 1):
            pts = [at((s * 0.033 + e, y, q)) for e in (-0.002, 0.002) for y, q in ((-0.012, 0.018), (-0.012, 0.042), (0.066, 0.03), (0.066, -0.03))]
            self.finish(kit.add("fork", pts, [(0, 1, 2, 3), (4, 5, 6, 7)] + [(k, (k + 1) % 4, 4 + (k + 1) % 4, 4 + k) for k in range(4)],
                                self.m["bare"], 20), False)
        c = at((0, 0.066, 0))
        self.finish(kit.lathe([(0, 0), (0.048, 0), (0.048, 0.012), (0.03, 0.02), (0, 0.02)], c, (0, -1, 0), self.m["bare"], 16), False)

    def scars(self, up):
        """Chips along the edges, fork scrapes and rust running from them."""
        rng = self.rng
        out = Vector((0, -(Z0 - Z1), -(FRONT - LOW))).normalized()
        for _ in range(26):
            x = rng.uniform(-0.88, 0.88)
            if min(abs(x - r) for r in (-0.62, 0, 0.62)) < 0.075:
                continue
            y = rng.choice((rng.uniform(0.24, 0.42), rng.uniform(0.24, 1.0), rng.uniform(0.9, 1.03)))
            size = rng.uniform(0.012, 0.045)
            at = self.front(x, y, 0.004)
            self.flake(at, (1, 0, 0), up, out, size * rng.uniform(1, 2.4), size, "rust")
            if rng.random() < 0.45:
                drop = min(rng.uniform(0.05, 0.2), y - 0.22)
                self.flake(self.front(x, y - drop / 2, 0.003), (1, 0, 0), up, out, size * 0.5, drop, "stain", 0.25)
        for x in (-0.62, 0.0, 0.62):
            for _ in range(5):
                y = rng.uniform(0.28, 1.0)
                self.flake(self.front(x + rng.uniform(-0.012, 0.012), y, 0.0345), (1, 0, 0), up, out, rng.uniform(0.012, 0.036),
                           rng.uniform(0.02, 0.09), "rust")
        for s in (-1, 1):
            for _ in range(9):
                y, z = rng.uniform(0.86, 1.08), rng.uniform(-0.45, 0.5)
                self.flake((s * (HALF + 0.003), y, z), (0, 0, 1), (0, 1, 0), (s, 0, 0), rng.uniform(0.05, 0.32), rng.uniform(0.004, 0.012), "bare", 0.5)
            for _ in range(14):
                y, z = rng.choice((rng.uniform(0.24, 0.6), rng.uniform(0.9, 1.08))), rng.uniform(-0.48, 0.54)
                size = rng.uniform(0.012, 0.05)
                self.flake((s * (HALF + 0.003), y, z), (0, 0, 1), (0, 1, 0), (s, 0, 0), size * rng.uniform(1, 2), size, "rust")
            for _ in range(8):
                self.flake((s * (HALF + 0.1155), rng.uniform(0.69, 0.80), rng.uniform(-0.44, 0.46)), (0, 0, 1), (0, 1, 0), (s, 0, 0),
                           rng.uniform(0.04, 0.2), rng.uniform(0.01, 0.05), rng.choice(("rust", "bare")), 0.5)
        for _ in range(20):
            x = rng.uniform(-0.9, 0.9)
            self.flake((x, rng.uniform(1.075, 1.11), Z1 - 0.0355), (1, 0, 0), (0, 1, 0), (0, 0, -1), rng.uniform(0.02, 0.16), rng.uniform(0.01, 0.03),
                       rng.choice(("rust", "rust", "bare")), 0.5)

    def stickers(self, number):
        up = Vector((0, FRONT - LOW, Z1 - Z0)).normalized()
        out = Vector((0, -(Z0 - Z1), -(FRONT - LOW))).normalized()

        def on(x, y, turn=0.0):
            a = math.radians(turn)

            def place(u, v, d):
                u, v = u * math.cos(a) - v * math.sin(a), u * math.sin(a) + v * math.cos(a)
                return self.front(x, y, 0.004) + Vector((-u, 0, 0)) + up * v + out * d
            return place

        def label(place, w, h, mat, lines):
            self.finish(kit.prism(kit.rounded(-w / 2, -h / 2, w / 2, h / 2, 0.012, 3), place, (0, 0.0024), self.m[mat]), False)
            for text, size, v, ink in lines:
                self.finish(kit.lettering(text, size, lambda a, b, d, v=v: place(a, b + v, 0.0026 + d), self.m[ink], fit=w * 0.88,
                                          bold=0.002, depth=0.0012), False)

        rng = self.rng
        # Stencilled straight onto the paint, between the ribs.
        name = on(0.31, 0.88)
        for text, size, v in (("TIDY BROS.", 0.085, 0.045), ("WASTE & RECYCLING", 0.044, -0.03)):
            self.finish(kit.lettering(text, size, lambda a, b, d, v=v: name(a, b + v, 0.001 + d), self.m["stencil"], fit=0.46, bold=0.003,
                                      spacing=1.08, depth=0.0012), False)
        self.finish(kit.lettering(number, 0.17, on(0.76, 0.86), self.m["stencil"], fit=0.16, bold=0.005, depth=0.0014), False)
        label(on(-0.32, 0.86, rng.uniform(-3, 3)), 0.30, 0.20, "paper",
              [("NO PARKING", 0.05, 0.058, "red"), ("BLOCKED BINS ARE", 0.026, 0.008, "ink"), ("NOT EMPTIED", 0.026, -0.024, "ink"), ("TOW AWAY ZONE", 0.03, -0.068, "red")])
        label(on(-0.77, 0.90, rng.uniform(-4, 4)), 0.15, 0.15, "yellow",
              [("CAUTION", 0.03, 0.045, "ink"), ("KEEP LID", 0.024, 0.004, "ink"), ("CLOSED", 0.024, -0.028, "ink")])

    def lids(self, angles):
        """Two rotomoulded lids on one hinge rod."""
        hinge = Vector((0, BACK + 0.022, ZB + 0.012))
        self.finish(kit.rod(hinge + Vector((-HALF, 0, 0)), hinge + Vector((HALF, 0, 0)), 0.011, self.m["bare"], 10), False)
        for x in (-0.84, -0.12, 0.12, 0.84):
            self.box((x - 0.012, BACK - 0.01, ZB - 0.012), (x + 0.012, BACK + 0.042, ZB + 0.035), "bare", 0.003)
        for s, angle in zip((-1, 1), angles):
            tip = Matrix.Rotation(-SLOPE + math.radians(angle), 3, "X")
            mid, wide = s * (HALF + 0.035) / 2, (HALF + 0.035) / 2 - 0.006
            long = LID + 0.045
            nu, nv = 24, 26

            def top(u, v, mid=mid, wide=wide, angle=angle):
                """Height over the hinge plane: domed, with pressed ribs."""
                edge = min(1, (1 - abs(u)) * 14, v * 22, (1 - v) * 22)
                rib = max(0, math.cos(u * math.pi * 3)) ** 0.5 if 0.1 < v < 0.9 else 0
                rib *= step(0.1, 0.15, v) * step(0.9, 0.85, v)
                sag = -0.018 * math.sin(math.pi * v) * (1 - u * u) if angle < 90 else 0.0
                warp = 0.010 * noise.noise(Vector((u * 1.3 + mid * 9, v * 2.1, 0)) + self.seed)
                return 0.012 * step(0, 1, edge) + 0.017 * rib + sag + warp

            grid = [[hinge + tip @ Vector((mid + u * wide, h, -v * long)) for u in [2 * i / nu - 1 for i in range(nu + 1)]
                     for h in [top(u, v)]] for v in [j / nv for j in range(nv + 1)]]
            down = tip @ Vector((0, -0.007, 0))
            verts = [p for row in grid for p in row] + [p + down for row in grid for p in row]
            n, row = (nu + 1) * (nv + 1), nu + 1
            faces = []
            for j in range(nv):
                for i in range(nu):
                    k = j * row + i
                    faces += [(k, k + 1, k + row + 1, k + row), (n + k, n + k + row, n + k + row + 1, n + k + 1)]
            ring = [i for i in range(nu)] + [j * row + nu for j in range(nv)] + [nv * row + i for i in range(nu, 0, -1)] + [j * row for j in range(nv, 0, -1)]
            faces += [(a, b, n + b, n + a) for a, b in zip(ring, ring[1:] + ring[:1])]

            def colour(p):
                q = p + self.seed
                dust = 0.5 + 0.5 * noise.fractal(q * 3.0, 0.9, 2.0, 4)
                return linear(0x24272A).lerp(linear(0x6A6860), 0.12 + 0.40 * step(0.25, 0.95, dust))

            self.finish(kit.add("lid", verts, faces, self.m["plastic"], 50), colour=colour)
            # Turned-down front lip with a grip, and side lips.
            for lo, hi in (((mid - wide, -0.055, -long - 0.004), (mid + wide, 0.012, -long + 0.008)),
                           ((mid - 0.13, -0.050, -long - 0.030), (mid + 0.13, -0.036, -long)),
                           ((mid - wide - 0.002, -0.036, -long), (mid - wide + 0.007, 0.01, -0.06)),
                           ((mid + wide - 0.007, -0.036, -long), (mid + wide + 0.002, 0.01, -0.06))):
                lo, hi = Vector(lo), Vector(hi)
                c = hinge + tip @ ((lo + hi) / 2)
                h = (hi - lo) / 2
                self.finish(kit.box(c - h, c + h, self.m["plastic"], 0.003, turn=tip), colour=colour)
            if angle < 90:
                # Steps follow the slope of the closed lid.
                a, b = sorted((s * 0.0, s * HALF))
                lift = 0.10 if angle else 0.0
                for k in range(4):
                    za, zb = (Z1 + 0.10 + (ZB - 0.18 - Z1) * q / 4 for q in (k, k + 1))
                    y = FRONT + (BACK - FRONT) * (za - Z1) / (ZB - Z1) + 0.05 + lift * (1 - k / 4)
                    self.solid((a, 0.2, za), (b, y, zb))
            else:
                a, b = sorted((0.0, s * HALF))
                self.solid((a, 0, Z1 + 0.10), (b, 0.86, ZB - 0.08))

    def bag(self, at, size, squash=0.8, seed=0, lean=0.0, mat="bag", held=True):
        """A tied refuse sack: taut over its load, creased towards the knot."""
        rng = random.Random(seed)
        shift = Vector((rng.uniform(0, 50), rng.uniform(0, 50), rng.uniform(0, 50)))
        turn = Matrix.Rotation(rng.uniform(0, math.tau), 3, "Y") @ Matrix.Rotation(math.radians(lean), 3, "X")

        def inside(p):
            """Sacks in a bin press flat against its walls."""
            if held:
                p.x = min(HALF - 0.035, max(0.035 - HALF, p.x))
                p.z = min(ZB - 0.035, max(self.front(0, min(p.y, FRONT)).z + 0.055, p.z))
                p.y = max(LOW + 0.01, p.y)
            return p

        n, m = 56, 30
        verts, faces = [], []
        for j in range(m + 1):
            t = j / m
            pol = math.pi * (1 - t)  # from the ground up
            r, y = math.sin(pol) ** 0.8, math.cos(pol)
            neck = step(0.70, 0.97, t)
            r = r * (1 - 0.75 * neck) + 0.10 * neck * (1 - step(0.985, 1, t))
            y = y * 0.86 + 0.34 * neck
            for k in range(n):
                a = math.tau * k / n
                d = Vector((math.cos(a), y, math.sin(a)))
                lump = noise.fractal(d * 1.5 + shift, 1.0, 2.0, 3)
                pleat = noise.noise(Vector((math.cos(a) * 5, t * 1.2, math.sin(a) * 5)) + shift)
                crease = 1 - abs(noise.noise(Vector((math.cos(a) * 2.6, y * 2.6, math.sin(a) * 2.6)) + shift * 2)) * 2
                q = r * (1 + 0.17 * lump + (0.05 + 0.32 * neck) * pleat + 0.035 * max(0, crease) ** 3)
                v = Vector((math.cos(a) * q, max(y * (1 + 0.08 * lump), -0.70), math.sin(a) * q))
                verts.append(inside(Vector(at) + turn @ Vector((v.x * size, (v.y + 0.70) * size * squash, v.z * size))))
        for j in range(m):
            for k in range(n):
                i = (k + 1) % n
                faces.append((j * n + k, j * n + i, (j + 1) * n + i, (j + 1) * n + k))
        self.finish(kit.add("bag", verts, faces, self.m[mat], 75), False)
        # The knot and its two ears.
        top = Vector((0, (0.86 + 0.34 + 0.70) * size * squash, 0))
        self.finish(kit.ball(Vector(at) + turn @ (top - Vector((0, 0.02, 0))), 0.028, self.m[mat], (1.2, 0.8, 1.0), 12), False)
        for s in (-1, 1):
            tip = Vector((s * 0.075, 0.055 + 0.02 * s, 0.02 * s))
            pts, spread = [], (0.012, 0.03, 0.038, 0.02)
            for i, w in enumerate(spread):
                c = top + tip * (i / 3) + Vector((0, 0.012 * math.sin(i * 2.0), 0))
                pts += [Vector(at) + turn @ (c + Vector((e, h, z))) for z in (-w, w) for e, h in ((0, -0.002), (0, 0.002))]
            f = []
            for i in range(3):
                q = i * 4
                f += [(q, q + 2, q + 6, q + 4), (q + 1, q + 5, q + 7, q + 3), (q, q + 4, q + 5, q + 1), (q + 2, q + 3, q + 7, q + 6)]
            f += [(0, 1, 3, 2), (12, 14, 15, 13)]
            self.finish(kit.add("ear", pts, f, self.m[mat], 50), False)

    def carton(self, at, size, turn):
        """A flattened box with its flaps, leaning or lying."""
        w, h = size
        at, t = Vector(at), 0.007
        self.finish(kit.box(at - Vector((w / 2, h / 2, t / 2)), at + Vector((w / 2, h / 2, t / 2)), self.m["card"], 0.001, turn=turn), False)
        for x in (-w / 6, w / 5):
            c = at + turn @ Vector((x, 0, 0))
            self.finish(kit.box(c - Vector((0.0015, h / 2, t / 2 + 0.0012)), c + Vector((0.0015, h / 2, t / 2 + 0.0012)), self.m["crease"], 0, turn=turn), False)
        for y in (-h / 2 + 0.11, h / 2 - 0.11):
            c = at + turn @ Vector((0, y, 0))
            self.finish(kit.box(c - Vector((w / 2, 0.0015, t / 2 + 0.0012)), c + Vector((w / 2, 0.0015, t / 2 + 0.0012)), self.m["crease"], 0, turn=turn), False)


def pair(m):
    """Two neglected bins with sacks spilling out and round them."""
    global ORIGIN
    ORIGIN = Vector((0, 0, 0))
    row = []
    for i, (x, turn, paint, lids, number) in enumerate(PAIR):
        d = Dumpster(x, turn, paint, i + 21, m)
        d.body(number)
        d.lids(lids)
        row.append(d)
    for j, (x, y, z, s, mat) in enumerate(((0.28, 0.66, -0.33, 0.30, "bag"), (0.68, 0.66, -0.32, 0.29, "clear"), (0.46, 0.72, 0.04, 0.31, "bag"))):
        row[0].bag((x, y, z), s, 0.95, 80 + j, 6, mat)
    for j, (x, y, z, s, mat) in enumerate(((-0.66, 0.62, -0.28, 0.33, "bag"), (-0.26, 0.60, -0.24, 0.32, "bag"), (-0.62, 0.66, 0.24, 0.33, "clear"), (-0.24, 0.70, 0.20, 0.31, "bag"))):
        row[1].bag((x, y, z), s, 0.95, 90 + j, 9 * (-1) ** j, mat)
    row[1].carton((-0.42, 1.24, 0.10), (0.50, 0.66), Matrix.Rotation(-0.4, 3, "Z") @ Matrix.Rotation(0.45, 3, "X"))
    d = Dumpster(0, 0, 0x2F5D43, 31, m)
    for j, (x, z, s, mat) in enumerate(((-1.75, -0.92, 0.33, "bag"), (-1.18, -1.02, 0.30, "clear"), (0.05, -0.90, 0.31, "bag"), (2.42, -0.10, 0.34, "bag"), (2.48, 0.42, 0.30, "bag"))):
        d.bag((x, 0, z), s, 0.85, 100 + j, 0, mat, held=False)
        d.solid((x - s * 0.8, 0, z - s * 0.8), (x + s * 0.8, s * 1.3, z + s * 0.8), "wood")
    if "--solids" in sys.argv:
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(solids))
    kit.export(Path("assets/embassy-dumpster-pair.glb"), "embassy-dumpster-pair")


def main():
    kit.reset()
    k = kit.material
    m = {
        "steel": k("Painted steel", 0x2F5D43, 0.22, 0.56),
        "bare": k("Worn steel", 0x6E6C67, 0.7, 0.46),
        "rust": k("Rust", 0x6B3A20, 0.05, 0.9),
        "stain": k("Rust stain", 0x57432F, 0.05, 0.8),
        "plastic": k("Black polyethylene", 0x2A2D30, 0.0, 0.55),
        "rubber": k("Caster tyre", 0x1C1C1C, 0.0, 0.85),
        "bag": k("Refuse sack", 0x15171A, 0.0, 0.32),
        "clear": k("White sack", 0xC9CCC8, 0.0, 0.40),
        "card": k("Flattened carton", 0xB98A55, 0.0, 0.9),
        "crease": k("Carton crease", 0x8A6238, 0.0, 0.9),
        "stencil": k("Stencil white", 0xD3D3C8, 0.0, 0.7),
        "paper": k("Vinyl label", 0xE4E2D8, 0.0, 0.5),
        "yellow": k("Caution yellow", 0xE0B32A, 0.0, 0.5),
        "red": k("Label red", 0xB02A22, 0.0, 0.5),
        "ink": k("Label ink", 0x22211F, 0.0, 0.6),
    }
    if "--pair" in sys.argv:
        pair(m)
        return
    row = []
    for i, (x, turn, paint, lids, number) in enumerate(ROW):
        d = Dumpster(x, turn, paint, i + 3, m)
        d.body(number)
        d.lids(lids)
        row.append(d)
    # Sacks heaped in the open bin, seen from the street and from above.
    d = row[1]
    for j, (x, y, z, s, mat) in enumerate(((0.26, 0.50, -0.30, 0.33, "bag"), (0.68, 0.46, -0.26, 0.31, "clear"), (0.34, 0.48, 0.24, 0.34, "bag"),
                                           (0.70, 0.52, 0.28, 0.30, "bag"), (-0.10, 0.45, 0.0, 0.33, "bag"))):
        d.bag((x, y, z), s, 0.95, 20 + j, 8 * (-1) ** j, mat)
    d.carton((0.50, 1.10, 0.05), (0.55, 0.62), Matrix.Rotation(0.35, 3, "Z") @ Matrix.Rotation(0.5, 3, "X"))
    # Overfilled: sacks hold this lid up.
    d = row[2]
    for j, (x, y, z, s) in enumerate(((-0.68, 0.66, -0.33, 0.29), (-0.28, 0.67, -0.34, 0.30), (-0.45, 0.72, 0.05, 0.31))):
        d.bag((x, y, z), s, 0.95, 40 + j, 6)
    # Left beside the bins for collection.
    d = Dumpster(0, 0, 0x2F5D43, 11, m)
    for j, (x, z, s, mat) in enumerate(((-0.28, -0.12, 0.33, "bag"), (0.36, 0.02, 0.35, "bag"), (0.10, -0.52, 0.29, "clear"))):
        d.bag((x, 0, z), s, 0.85, 60 + j, 0, mat, held=False)
        d.solid((x - s * 0.8, 0, z - s * 0.8), (x + s * 0.8, s * 1.3, z + s * 0.8), "wood")
    lean = Matrix.Rotation(0.20, 3, "X")
    d.carton((-0.05, 0.50, 0.62), (0.80, 1.0), lean)
    d.carton((0.20, 0.42, 0.575), (0.62, 0.84), Matrix.Rotation(0.05, 3, "Z") @ lean)

    if "--solids" in sys.argv:
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(solids))
    kit.export(Path("assets/embassy-dumpsters.glb"), "embassy-dumpsters")


if __name__ == "__main__":
    main()
