#!/usr/bin/env python3
"""Makes the oil drums behind Joe's Garage.

    pip install bpy numpy
    python3 scripts/make-embassy-oil-drums.py [--solids FILE]

Run it from the repository root. The model's origin is on the ground at the
garage's back wall, (-37, 0, 25) of the Embassy, with the back street along
+z. `--solids` writes the collision boxes in map coordinates.
"""

import json
import math
import random
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import vehicle_kit as kit  # noqa: E402  (loads bpy, which brings mathutils)
from mathutils import Matrix, Vector, noise  # noqa: E402

ORIGIN = Vector((-37, 0, 25.0))
R, H = 0.286, 0.88
BLUE, RED, BLACK, GREEN = 0x24507A, 0x8E3226, 0x2B2D2E, 0x3E5B3F
PALLET = 0.144
# Where each stands, its turn, paint, rust and brand.
DRUMS = [
    ((-1.52, PALLET, 0.42), 200, BLUE, 0.0, "GEAR OIL"),
    ((-0.90, PALLET, 0.41), 172, BLUE, 0.12, "GEAR OIL"),
    ((-1.50, PALLET, 1.03), 185, BLACK, 0.05, "MOTOR OIL"),
    ((-0.88, PALLET, 1.02), 160, BLUE, 0.2, "GEAR OIL"),
    ((0.12, 0, 0.40), 205, RED, 0.3, "WASTE OIL"),
    ((0.80, 0, 0.37), 170, GREEN, 0.1, "COOLANT"),
]
solids = []


def linear(rgb):
    return Vector([((c / 255 + 0.055) / 1.055) ** 2.4 if c > 10 else c / 255 / 12.92
                   for c in ((rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255)])


RUST, DEEP, GRIME = linear(0x7E4423), linear(0x4A2817), linear(0x25211C)


def step(a, b, x):
    t = min(1, max(0, (x - a) / (b - a)))
    return t * t * (3 - 2 * t)


def solid(lo, hi, turn=0.0, name="metal"):
    lo, hi = Vector(lo), Vector(hi)
    c = ORIGIN + (lo + hi) / 2
    solids.append({"pos": [round(v, 4) for v in c], "size": [round(v, 4) for v in hi - lo],
                   "rot": [0, round(math.sin(turn / 2), 6), 0, round(math.cos(turn / 2), 6)], "name": name})


class Drum:
    """A 200 litre tight-head drum, built upright and then posed."""

    def __init__(self, at, spin, paint, rust, seed, m, lie=None):
        self.pose = Matrix.Translation(Vector(at)) @ (lie or Matrix()) @ Matrix.Rotation(math.radians(spin), 4, "Y")
        self.base, self.rust, self.m = linear(paint), rust, m
        self.seed = Vector((seed * 7.7, seed * 3.3, seed * 5.1))
        self.rng = random.Random(seed)

    def radius(self, y):
        """The shell: two rolling hoops and fine corrugations between."""
        r = R
        for hoop in (H / 3, 2 * H / 3):
            r += 0.011 * math.exp(-((y - hoop) / 0.011) ** 2)
        for lo, hi in ((0.06, 0.24), (0.64, 0.82)):
            if lo < y < hi:
                r += 0.0022 * math.sin((y - lo) / (hi - lo) * math.pi * 5) ** 2
        return r

    def knock(self, a, y):
        d = Vector((math.cos(a), y * 2.2, math.sin(a)))
        n = noise.fractal(d * 1.4 + self.seed, 1.0, 2.0, 2)
        return 0.030 * max(0, n - 0.18) * step(0, 0.08, y) * step(H, H - 0.08, y)

    def wear(self, p):
        q = p + self.seed
        broad = noise.fractal(q * 3.2, 0.9, 2.0, 4)
        fine = noise.fractal(q * 15, 0.8, 2.1, 4)
        run = noise.fractal(Vector((q.x * 22, q.y * 1.3, q.z * 22)), 0.9, 2.0, 3)
        c = self.base * (1 + 0.2 * broad + 0.1 * fine)
        c = c.lerp(Vector((0.40, 0.41, 0.38)), 0.10 + 0.10 * max(0, broad))
        c = c.lerp(GRIME, 0.65 * step(0.0, 0.5, run + 0.1) * step(0.2, 0.86, p.y))
        c = c.lerp(GRIME, 0.7 * step(0.22, 0.0, p.y + 0.1 * broad))
        edge = max(math.exp(-((p.y - h) / 0.016) ** 2) for h in (0.0, H / 3, 2 * H / 3, H))
        k = step(0.34, 0.62, 0.55 * fine + 0.45 * broad + 0.34 * edge + self.rust + 0.2 * step(0.2, 0.6, run))
        return c.lerp(RUST.lerp(DEEP, step(-0.2, 0.5, fine)), k)

    def finish(self, obj, wear=False):
        if wear:
            layer = obj.data.attributes.new("paint", "FLOAT_VECTOR", "POINT")
            for v, d in zip(obj.data.vertices, layer.data):
                d.vector = self.wear(v.co.copy())
        for v in obj.data.vertices:
            v.co = self.pose @ v.co
        return obj

    def body(self):
        n = 72
        ys = sorted({0.012 + (H - 0.024) * k / 34 for k in range(35)}
                    | {h + e for h in (H / 3, 2 * H / 3) for e in (-0.02, -0.013, -0.007, 0, 0.007, 0.013, 0.02)})
        ring = lambda r, y: [Vector((math.cos(math.tau * k / n) * r, y, math.sin(math.tau * k / n) * r)) for k in range(n)]
        skin = []
        for y in ys:
            skin.append([Vector((math.cos(a), 0, math.sin(a))) * (self.radius(y) - self.knock(a, y)) + Vector((0, y, 0))
                         for a in (math.tau * k / n for k in range(n))])
        # Rolled chimes, then the heads set down inside them.
        def chime(y, s):
            return [ring(R + 0.007, y - s * 0.010), ring(R + 0.0085, y - s * 0.002), ring(R + 0.004, y + s * 0.004),
                    ring(R - 0.004, y + s * 0.003), ring(R - 0.007, y - s * 0.004), ring(R - 0.008, y - s * 0.018)]
        head = [ring(R * f, H - 0.018 + lift) for f, lift in ((0.9, 0), (0.86, 0.004), *((0.86 - 0.075 * i, 0.005) for i in range(1, 11)), (0.04, 0.006))]
        base = [ring(R * f, 0.018) for f in (0.04, 0.5, 0.9)]
        rings = base + chime(0.0, -1)[::-1] + skin + chime(H, 1) + head
        self.finish(kit.loft(rings, self.m["steel"], caps=True, smooth=50), True)
        for x, r in ((0.205, 0.036), (-0.205, 0.019)):
            y = H - 0.017
            self.finish(kit.lathe([(r + 0.012, 0), (r + 0.010, 0.007), (r, 0.009), (r, 0.013), (r * 0.6, 0.013), (r * 0.55, 0.006), (0, 0.006)],
                                  (x, y, 0), (0, 1, 0), self.m["bare"], 24))

    def wrap(self, y, turn=0.0):
        """Places flat art on the shell, centred on local -z."""
        def place(u, v, d):
            a = -math.pi / 2 - u / R + math.radians(turn)
            return Vector((math.cos(a) * (R + 0.0035 + d), y + v, math.sin(a) * (R + 0.0035 + d)))
        return place

    def patch(self, place, w, h, mat, nu=14):
        """A sheet that follows the shell's curve."""
        pts = [place(-w / 2 + w * i / nu, v, 0) for v in (-h / 2, h / 2) for i in range(nu + 1)]
        faces = [(i, i + 1, i + nu + 2, i + nu + 1) for i in range(nu)]
        obj = kit.add("patch", pts, faces, self.m[mat], 60)
        f = obj.data.polygons[nu // 2]
        if f.normal.dot(Vector((f.center.x, 0, f.center.z))) < 0:
            obj.data.flip_normals()
        self.finish(obj)

    def art(self, brand):
        lift = lambda p, e: (lambda u, v, d: p(u, v, d + e))
        text = lambda s, size, p, mat, fit, **k: self.finish(kit.lettering(s, size, p, self.m[mat], fit=fit, depth=0.0008, **k))
        mid = self.wrap(0.44)
        text(brand, 0.085, mid, "stencil", 0.36, bold=0.0022, spacing=1.06)
        text("200 L", 0.042, self.wrap(0.375), "stencil", 0.2, bold=0.001)
        low = self.wrap(0.155, self.rng.uniform(-6, 6))
        self.patch(low, 0.21, 0.11, "paper")
        for s, size, v, ink in (("KEEP FROM FLAME", 0.021, 0.034, "red"), ("CLOSE BUNG AFTER USE", 0.014, 0.006, "ink"),
                                ("RETURN EMPTY DRUMS", 0.014, -0.014, "ink"), (f"BATCH {self.rng.randint(1000, 9999)}", 0.014, -0.036, "ink")):
            text(s, size, (lambda u, w, d, v=v: low(u, w + v, d + 0.0008)), ink, 0.19)

    def drips(self, count=5):
        """Oil that ran down from the bung."""
        for _ in range(count):
            a = self.rng.uniform(-0.35, 0.35)
            w, L = self.rng.uniform(0.006, 0.016), self.rng.uniform(0.12, 0.5)
            pts, k = [], 14
            for i in range(k + 1):
                y = H - 0.012 - L * i / k
                half = w * (0.7 + 0.3 * math.cos(i * 1.7)) * (1 if i < k else 0.3) / R / 2
                r = self.radius(y) + 0.002
                pts += [Vector((math.cos(a + s * half) * r, y, math.sin(a + s * half) * r)) for s in (-1, 1)]
            obj = kit.add("drip", pts, [(2 * i, 2 * i + 1, 2 * i + 3, 2 * i + 2) for i in range(k)], self.m["oil"], 60)
            if obj.data.polygons[0].normal.x < 0:
                obj.data.flip_normals()
            self.finish(obj)


def pump(at, turn, m):
    """A rotary hand pump screwed into the bung, with a hose hung on it."""
    pose = Matrix.Translation(Vector(at)) @ Matrix.Rotation(math.radians(turn), 4, "Y")
    out = lambda o: [setattr(v, "co", pose @ v.co) for v in o.data.vertices]
    out(kit.rod((0, 0, 0), (0, 0.24, 0), 0.02, m["bare"]))
    out(kit.lathe([(0, 0), (0.034, 0), (0.034, 0.03), (0, 0.03)], (0, 0, 0), (0, 1, 0), m["bare"], 6))
    out(kit.lathe([(0, -0.045), (0.066, -0.045), (0.074, -0.036), (0.074, 0.036), (0.066, 0.045), (0, 0.045)], (0, 0.30, 0), (0, 0, 1), m["cast"], 32))
    for k in range(6):
        a = math.tau * k / 6
        out(kit.rod((math.cos(a) * 0.058, 0.30 + math.sin(a) * 0.058, -0.05), (math.cos(a) * 0.058, 0.30 + math.sin(a) * 0.058, 0.05), 0.006, m["bare"], 6))
    out(kit.rod((0, 0.30, -0.045), (0, 0.30, -0.085), 0.012, m["bare"]))
    out(kit.beam((0, 0.30, -0.08), (-0.11, 0.42, -0.08), 0.022, 0.010, m["bare"], bevel=0.002))
    out(kit.rod((-0.11, 0.42, -0.08), (-0.11, 0.42, -0.18), 0.014, m["rubber"]))
    out(kit.rod((0.06, 0.30, 0), (0.13, 0.30, 0), 0.018, m["bare"]))
    out(kit.tube(kit.curve([(0.12, 0.30, 0), (0.20, 0.29, 0), (0.29, 0.16, -0.01), (0.335, -0.10, -0.03), (0.34, -0.36, -0.02),
                            (0.335, -0.55, 0.02)], 8), 0.014, m["rubber"], 12))
    out(kit.rod((0.335, -0.55, 0.02), (0.333, -0.64, 0.035), 0.010, m["bare"]))


def stain(at, size, seed, m):
    """Old oil soaked into the setts."""
    s = Vector((seed * 3.1, 0, 0))
    ring = []
    for k in range(72):
        a = math.tau * k / 72
        r = size * (0.8 + 0.55 * noise.noise(Vector((math.cos(a) * 0.9, math.sin(a) * 0.9, 0)) + s))
        ring.append(Vector((at[0] + math.cos(a) * r * 1.25, 0.013, max(0.012, at[1] + math.sin(a) * r))))
    obj = kit.add("stain", ring + [Vector((at[0], 0.013, at[1]))], [(k, 72, (k + 1) % 72) for k in range(72)], m["soak"], 60)
    if obj.data.polygons[0].normal.y < 0:
        obj.data.flip_normals()


def main():
    kit.reset()
    k = kit.material
    m = {
        "steel": k("Drum steel", 0xFFFFFF, 0.25, 0.55),
        "bare": k("Bare metal", 0x8C8B86, 0.8, 0.45),
        "cast": k("Pump casting", 0x9C2F24, 0.2, 0.5),
        "rubber": k("Rubber", 0x1B1B1C, 0.0, 0.7),
        "stencil": k("Stencil white", 0xD6D5CA, 0.0, 0.7),
        "paper": k("Drum label", 0xDDD9C8, 0.0, 0.65),
        "red": k("Label red", 0xB02A22, 0.0, 0.6),
        "ink": k("Label ink", 0x22211F, 0.0, 0.6),
        "oil": k("Oil film", 0x0E0C0A, 0.0, 0.16),
        "soak": k("Oil stain", 0x1D1A17, 0.0, 0.42),
        "wood": k("Pallet wood", 0x8F7759, 0.0, 0.88),
        "grey": k("Weathered wood", 0x77695A, 0.0, 0.9),
    }
    for i, (at, spin, paint, rust, brand) in enumerate(DRUMS):
        d = Drum(at, spin, paint, rust, i + 2, m)
        d.body()
        d.art(brand)
        if i in (2, 4):
            d.drips(7 if i == 4 else 4)
        x, y, z = at
        h = 0.735 * R
        for a in (0, math.pi / 4):
            solid((x - h, y, z - h), (x + h, y + H, z + h), a)
    # The working drum carries the pump; its bung is on local +x.
    at, spin = DRUMS[4][0], DRUMS[4][1]
    bung = Matrix.Translation(Vector(at)) @ Matrix.Rotation(math.radians(spin), 4, "Y") @ Vector((0.205, H - 0.005, 0))
    pump(bung, 150, m)
    # An empty lies on its side between chocks.
    lie = Matrix.Rotation(math.radians(8), 4, "Y") @ Matrix.Rotation(math.pi / 2, 4, "Z")
    x, z = 2.45, 0.42
    d = Drum((x, R + 0.012, z), 262, RED, 0.34, 23, m, lie)
    d.body()
    d.art("MOTOR OIL")
    solid((x - H, 0, z - 0.25), (x, 2 * R, z + 0.25), -math.radians(-8))
    for s in (-1, 1):
        for cx in (x - 0.18, x - 0.70):
            zc = z + s * 0.235 + (x - cx) * math.sin(math.radians(8))
            tri = [(0, 0), (0.15, 0), (0.15, 0.1)]
            kit.prism(tri, lambda u, v, e, cx=cx, zc=zc, s=s: (cx + e, 0.006 + v, zc - s * 0.05 + s * u), (-0.045, 0.045), m["wood"], 0.003)
    # The pallet: three runners and seven deck boards, with nails.
    rng = random.Random(5)
    px, pz = -1.2, 0.73
    for zc in (pz - 0.55, pz, pz + 0.55):
        for cx in (px - 0.56, px, px + 0.56):
            kit.box((cx - 0.06, 0.022, zc - 0.05), (cx + 0.06, 0.1, zc + 0.05), m["grey"], 0.004)
        kit.box((px - 0.63, 0.0, zc - 0.05), (px + 0.63, 0.022, zc + 0.05), m["wood"], 0.003)
        kit.box((px - 0.63, 0.1, zc - 0.05), (px + 0.63, 0.122, zc + 0.05), m["grey"], 0.003)
    for i in range(7):
        cx = px - 0.57 + i * 0.19
        t = Matrix.Rotation(rng.uniform(-0.008, 0.008), 3, "Y")
        kit.box((cx - 0.07, 0.122, pz - 0.62), (cx + 0.07, PALLET, pz + 0.62), m[rng.choice(("wood", "grey"))], 0.003, turn=t)
        for zc in (pz - 0.55, pz, pz + 0.55):
            for e in (-0.035, 0.035):
                kit.rod((cx + e, PALLET - 0.001, zc), (cx + e, PALLET + 0.0015, zc), 0.004, m["bare"], 6)
    solid((px - 0.63, 0, pz - 0.62), (px + 0.63, PALLET, pz + 0.62), 0, "wood")
    # A galvanised drip tray and bucket under the pump's hose.
    end = Matrix.Translation(bung) @ Matrix.Rotation(math.radians(150), 4, "Y") @ Vector((0.333, 0, 0.035))
    bx, bz = end.x, end.z
    kit.lathe([(0, 0.012), (0.105, 0.012), (0.112, 0.016), (0.145, 0.25), (0.152, 0.254), (0.150, 0.246), (0.140, 0.24), (0.108, 0.03), (0, 0.028)],
              (bx, 0, bz), (0, 1, 0), m["bare"], 36)
    kit.lathe([(0, 0.11), (0.122, 0.11)], (bx, 0, bz), (0, 1, 0), m["oil"], 36)
    kit.tube(kit.curve([(bx - 0.15, 0.235, bz), (bx - 0.13, 0.19, bz + 0.12), (bx, 0.165, bz + 0.165), (bx + 0.13, 0.19, bz + 0.12), (bx + 0.15, 0.235, bz)], 6),
             0.004, m["bare"], 8)
    solid((bx - 0.12, 0, bz - 0.12), (bx + 0.12, 0.25, bz + 0.12))
    for at, size, seed in (((0.2, 0.72), 0.42, 3), ((-0.75, 1.35), 0.2, 8), ((1.5, 0.75), 0.24, 14)):
        stain(at, size, seed, m)
    if "--solids" in sys.argv:
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(solids))
    if "--preview" in sys.argv:
        kit.preview(Path(sys.argv[sys.argv.index("--preview") + 1]).resolve(), [(0.3, 1.6, 4.2), (1.2, 1.3, 2.0), (-2.6, 1.5, 2.2)],
                    [(0.4, 0.4, 0.4), (0.0, 0.6, 0.4), (-1.0, 0.6, 0.6)], sun=(0.4, 0.8, 0.7))
        return
    kit.export(Path("assets/embassy-oil-drums.glb"), "embassy-oil-drums")


if __name__ == "__main__":
    main()
