#!/usr/bin/env python3
"""The long street bench beside the school: assets/embassy-long-bench.glb.

    python3 scripts/make-embassy-long-bench.py [--solids FILE]   (numpy and pillow; from the repository root)

Two straight halves of hardwood slats that roll over at both edges, on slanted
steel feet, with a square flower box between them. West 8's street benches
were a visual reference only. The bench runs along z; its middle stands at the
origin and +x is the alley. It shares the mesh and glTF helpers of
make-embassy-bookstore.py. --solids writes the collision boxes.
"""

import importlib.util
import json
import math
import random
import sys
from pathlib import Path

import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("bookstore", HERE / "make-embassy-bookstore.py")
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)
V, Y, Zone, noise, shade = kit.V, kit.Y, kit.Zone, kit.noise, kit.shade
kit.OUT = HERE.parent / "assets" / "embassy-long-bench.glb"
kit.ORIGIN = np.zeros(3)
kit.MATERIALS = {"timber": ("timber", 0, 0.58, None), "steel": (None, 0.55, 0.62, None), "soil": (None, 0, 0.95, None),
                 "leaf": (None, 0, 0.60, None), "petal": (None, 0, 0.62, None)}
rng = random.Random(1914)

HALF, GAP, BOX = 4.50, 0.12, 0.60
MODULE = HALF / 2                       # each half is two lengths of slats
IRON = (0.235, 0.165, 0.125)            # brown paint, as on the feet of the reference
# The seat's section from the alley side over to the wall side.
SECTION = [(0.300, 0.262), (0.343, 0.318), (0.340, 0.385), (0.292, 0.432), (0.215, 0.450), (0.080, 0.447), (-0.080, 0.447),
           (-0.215, 0.452), (-0.290, 0.436), (-0.338, 0.388), (-0.342, 0.322), (-0.305, 0.258), (-0.250, 0.222)]
SLAT, THICK, PITCH = 0.047, 0.026, 0.0565


def timber(w=512, h=1024):
    """Oiled hardwood, 0.5 m across and 1 m along: dark straight grain, pores and sun-bleached streaks."""
    r = np.random.default_rng(8)
    fine = 0.6 * noise(w, h, 150, 7, 1) + 0.4 * noise(w, h, 64, 4, 2)
    broad, pale = noise(w, h, 14, 3, 3), noise(w, h, 40, 5, 4)
    t = np.clip(0.55 * fine + 0.45 * broad, 0, 1)[..., None]
    c = np.array([0.80, 0.585, 0.385]) * (1 - t) + np.array([0.47, 0.305, 0.180]) * t
    c = c * (1 - 0.22 * pale[..., None]) + np.array([0.70, 0.61, 0.51]) * 0.22 * pale[..., None]
    pores = noise(w, h, 230, 34, 5)
    c *= (1 - 0.45 * np.clip((pores - 0.70) * 4, 0, 1))[..., None] * (0.97 + 0.06 * r.random((h, w)))[..., None]
    return Image.fromarray((np.clip(c, 0, 1) * 255).astype("u1"), "RGB")


def spline(points, step):
    """Points at even distances along a smooth curve, with its direction."""
    p = [np.array(q, float) for q in points]
    p = [2 * p[0] - p[1]] + p + [2 * p[-1] - p[-2]]
    fine = []
    for a, b, c, d in zip(p, p[1:], p[2:], p[3:]):
        for k in range(24):
            t = k / 24
            fine.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t ** 3))
    fine = np.array(fine + [p[-2]])
    run = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(fine, axis=0), axis=1))])
    n = round(run[-1] / step)
    at = [run[-1] * (k + 0.5) / n for k in range(n)]
    out = []
    for s in at:
        q, a, b = (np.array([np.interp(s + e, run, fine[:, i]) for i in (0, 1)]) for e in (0, -0.004, 0.004))
        out.append((q, (b - a) / np.linalg.norm(b - a)))
    return out


def extrude(z, mat, ring, z0, z1, tone, end=0.62, grain=True):
    """A closed (x, y) section, clockwise or not, run along z with caps."""
    ring = [np.asarray(q, float) for q in ring]
    centre = sum(ring) / len(ring)
    shift = (rng.random(), rng.random())
    run = 0
    for a, b in zip(ring, ring[1:] + ring[:1]):
        l = np.linalg.norm(b - a)
        out = np.array([(b - a)[1], -(b - a)[0]])
        if out @ ((a + b) / 2 - centre) < 0:
            out = -out
        u0, u1 = shift[0] + run * 2, shift[0] + (run + l) * 2
        k = 1.0 if out[1] > -0.5 * l else 0.72
        z.quad(mat, [V(*a, z0), V(*b, z0), V(*b, z1), V(*a, z1)], [(u0, shift[1] + z0), (u1, shift[1] + z0), (u1, shift[1] + z1), (u0, shift[1] + z1)], shade(tone, k), V(*out, 0))
        run += l
    for at, n in ((z0, -1), (z1, 1)):
        pts = [V(*q, at) for q in ring]
        tris = [(0, i, i + 1) if n > 0 else (0, i + 1, i) for i in range(1, len(ring) - 1)]
        area = sum(a[0] * b[1] - a[1] * b[0] for a, b in zip(ring, ring[1:] + ring[:1]))
        if area < 0:
            tris = [(a, c, b) for a, b, c in tris]
        z.mesh(mat, pts, [V(0, 0, n)] * len(pts), [(q[0] * 2 + shift[0], q[1] * 0.2 + shift[1]) for q in ring], [shade(tone, end)] * len(pts), tris)


def slats(z, start):
    """One length of the seat."""
    for (q, d) in spline(SECTION, PITCH):
        up = np.array([d[1], -d[0]])
        if up @ (q - np.array([0, 0.30])) < 0:
            up = -up
        w, t, c = SLAT / 2, THICK / 2, 0.0045
        ring = [q + d * a + up * b for a, b in ((-w, -t + c), (-w, t - c), (-w + c, t), (w - c, t), (w, t - c), (w, -t + c), (w - c, -t), (-w + c, -t))]
        # Hands and weather: no two slats took the same.
        tone = shade((1.0, 0.985, 0.96), rng.uniform(0.80, 1.06))
        e0, e1 = 0.004 + rng.uniform(0, 0.0015), 0.004 + rng.uniform(0, 0.0015)
        extrude(z, "timber", ring, start + e0, start + MODULE - e1, tone)
        for k in range(3):  # a sunk screw over each rib
            at = start + 0.14 + (MODULE - 0.28) * k / 2
            c = q + up * (t + 0.0006)
            pts = [V(*c, at)] + [V(*(c + d * 0.0062 * math.cos(a)), at + 0.0062 * math.sin(a)) for a in [math.tau * i / 8 for i in range(8)]]
            tri = [(0, i + 1, (i + 1) % 8 + 1) for i in range(8)]
            n = V(*up, 0)
            if np.cross(pts[1] - pts[0], pts[2] - pts[0]) @ n < 0:
                tri = [(a, c_, b) for a, b, c_ in tri]
            z.mesh("steel", pts, [n] * 9, [(0, 0)] * 9, [(0.16, 0.12, 0.10)] * 9, tri)


def rib(z, at):
    """A steel rib under the slats on a slanted, tapering foot."""
    path = spline(SECTION, 0.045)
    outer, inner = [], []
    for q, d in path:
        up = np.array([d[1], -d[0]])
        if up @ (q - np.array([0, 0.30])) < 0:
            up = -up
        outer.append(q - up * (THICK / 2 + 0.0005))
        inner.append(q - up * (THICK / 2 + 0.034))
    w = 0.006
    for a, b, c, d in zip(outer, outer[1:], inner[1:], inner):
        for s in (-1, 1):
            z.quad("steel", [V(*p, at + s * w) for p in (a, b, c, d)], [(0, 0)] * 4, IRON, V(0, 0, s))
        z.quad("steel", [V(*d, at - w), V(*c, at - w), V(*c, at + w), V(*d, at + w)], [(0, 0)] * 4, shade(IRON, 0.7), V(*((c + d) / 2 - (a + b) / 2), 0))
    for a, b in ((outer[0], inner[0]), (outer[-1], inner[-1])):
        z.quad("steel", [V(*a, at - w), V(*b, at - w), V(*b, at + w), V(*a, at + w)], [(0, 0)] * 4, IRON, V(0, -1, 0))
    # The foot leans out to the alley, and stands on a bolted plate.
    foot = [(0.070, 0.408), (-0.120, 0.408), (-0.055, 0.250), (0.045, 0.014), (0.185, 0.014), (0.120, 0.150)]
    b, t = 0.006, 0.027
    centre = np.mean(foot, axis=0)
    face = [centre + (np.array(p) - centre) * 0.93 for p in foot]
    for s in (-1, 1):
        pts = [V(*p, at + s * t) for p in face]
        tri = [(0, i, i + 1) for i in range(1, 5)]
        if np.cross(pts[1] - pts[0], pts[2] - pts[0])[2] * s < 0:
            tri = [(a, c, b_) for a, b_, c in tri]
        # The outline is not convex everywhere: fan from the waist.
        order = [2, 3, 4, 5, 0, 1]
        pts = [pts[i] for i in order]
        z.mesh("steel", pts, [V(0, 0, s)] * 6, [(0, 0)] * 6, [IRON] * 6, tri)
        for i in range(6):
            j = (i + 1) % 6
            out = np.array([foot[j][1] - foot[i][1], foot[i][0] - foot[j][0]])
            mid = (np.array(foot[i]) + np.array(foot[j])) / 2 - centre
            out = V(*(out if out @ mid > 0 else -out), 0)
            z.quad("steel", [V(*face[i], at + s * t), V(*face[j], at + s * t), V(*foot[j], at + s * (t - b)), V(*foot[i], at + s * (t - b))], [(0, 0)] * 4, shade(IRON, 1.25), out / np.linalg.norm(out) + V(0, 0, s))
            if s > 0:
                z.quad("steel", [V(*foot[i], at - t + b), V(*foot[j], at - t + b), V(*foot[j], at + t - b), V(*foot[i], at + t - b)], [(0, 0)] * 4, shade(IRON, 0.92), out)
    z.box("steel", (0.115, 0.007, at), (0.210, 0.014, 0.100), IRON)
    for x in (0.030, 0.200):
        for e in (-0.034, 0.034):
            z.tube("steel", [(x, 0.013, at + e), (x, 0.024, at + e)], 0.008, shade(IRON, 1.5), 6)


def planter(z, plants):
    """The flower box: slats in an angle-iron frame, soil and geraniums."""
    r, h = BOX / 2, 0.545
    n = 9
    pitch = (h - 0.075) / n
    for k in range(n):
        y = 0.050 + pitch * (k + 0.5)
        for side in range(4):
            a = math.pi / 2 * side
            R = np.array([[math.cos(a), 0, math.sin(a)], [0, 1, 0], [-math.sin(a), 0, math.cos(a)]])
            tone = shade((1.0, 0.985, 0.96), rng.uniform(0.80, 1.05))
            z.box("timber", R @ V(r - 0.018, y, 0), (0.024, pitch - 0.009, 2 * r - 0.075), tone, R, grain="z", scale=1.0)
    for sx in (-1, 1):
        for sz in (-1, 1):
            z.box("steel", (sx * (r - 0.003), h / 2, sz * (r - 0.022)), (0.006, h, 0.044), IRON)
            z.box("steel", (sx * (r - 0.022), h / 2, sz * (r - 0.003)), (0.044, h, 0.006), IRON)
            z.box("steel", (sx * (r - 0.03), 0.012, sz * (r - 0.03)), (0.05, 0.024, 0.05), shade(IRON, 0.8))
    # Dark liner behind the slats, a flat rim and the soil.
    for s in (-1, 1):
        z.quad("soil", [V(s * (r - 0.034), 0.04, -r + 0.034), V(s * (r - 0.034), 0.04, r - 0.034), V(s * (r - 0.034), h, r - 0.034), V(s * (r - 0.034), h, -r + 0.034)], [(0, 0)] * 4, (0.05, 0.045, 0.04), V(s, 0, 0))
        z.quad("soil", [V(-r + 0.034, 0.04, s * (r - 0.034)), V(r - 0.034, 0.04, s * (r - 0.034)), V(r - 0.034, h, s * (r - 0.034)), V(-r + 0.034, h, s * (r - 0.034))], [(0, 0)] * 4, (0.05, 0.045, 0.04), V(0, 0, s))
        z.box("steel", (s * (r - 0.022), h - 0.004, 0), (0.044, 0.008, 2 * r), shade(IRON, 1.1))
        z.box("steel", (0, h - 0.004, s * (r - 0.022)), (2 * r - 0.088, 0.008, 0.044), shade(IRON, 1.1))
        z.box("steel", (s * (r - 0.046), h - 0.03, 0), (0.004, 0.06, 2 * r - 0.09), shade(IRON, 0.6))
        z.box("steel", (0, h - 0.03, s * (r - 0.046)), (2 * r - 0.09, 0.06, 0.004), shade(IRON, 0.6))
    n, half = 12, r - 0.045
    grid = [[V(-half + 2 * half * i / n, h - 0.045 + 0.012 * rng.random(), -half + 2 * half * j / n) for i in range(n + 1)] for j in range(n + 1)]
    for j in range(n):
        for i in range(n):
            z.quad("soil", [grid[j][i], grid[j][i + 1], grid[j + 1][i + 1], grid[j + 1][i]], [(0, 0)] * 4, shade((0.17, 0.115, 0.08), rng.uniform(0.75, 1.2)), Y)

    def leaf(base, way, size, tone):
        """A round, cupped geranium leaf with a scalloped edge, thick enough to see from below."""
        way = way / np.linalg.norm(way)
        across = np.cross(way, Y)
        across /= np.linalg.norm(across)
        up = np.cross(across, way)
        m = 11
        rim_ = []
        for k in range(m):
            a = -2.75 + 5.5 * k / (m - 1)
            q = size * (0.94 + 0.08 * (k % 2))
            rim_.append(base + way * (math.cos(a) * q + 0.35 * size) + across * (math.sin(a) * q) + up * (0.20 * size * math.cos(2 * a) + 0.16 * size))
        heart = base + way * 0.22 * size
        for s, lift, k_ in ((1, 0.0012, 1.0), (-1, -0.0004, 0.70)):
            pts = [heart + up * lift] + [q + up * lift for q in rim_]
            tri = [(0, k + 1, k + 2) for k in range(m - 1)]
            if (np.cross(pts[2] - pts[0], pts[3] - pts[0]) @ up) * s < 0:
                tri = [(a, c, b) for a, b, c in tri]
            nrm = [(up * s + (q - heart) / size * 0.25) / np.linalg.norm(up * s + (q - heart) / size * 0.25) for q in pts]
            plants.mesh("leaf", pts, nrm, [(0, 0)] * len(pts), [shade(tone, 0.72 * k_)] + [shade(tone, k_ * (0.92 + 0.16 * (k % 2))) for k in range(m)], tri)

    def head(c, size, tone):
        """A ball of small five-petalled flowers."""
        count = 15
        for k in range(count):
            up = 1 - 1.45 * (k + 0.5) / count
            a = k * 2.39996 + rng.random() * 0.3
            f = math.sqrt(max(0, 1 - up * up))
            n = V(math.cos(a) * f, up, math.sin(a) * f)
            o = c + n * size * rng.uniform(0.86, 1.05)
            u = np.cross(n, V(0.31, 0.77, 0.55))
            u /= np.linalg.norm(u)
            v = np.cross(n, u)
            w = size * 0.52
            turn, own = rng.random() * math.tau, shade(tone, rng.uniform(0.82, 1.12))
            for p in range(5):
                b = turn + math.tau * p / 5
                d, e = u * math.cos(b) + v * math.sin(b), -u * math.sin(b) + v * math.cos(b)
                pts = [o - n * 0.10 * w, o + d * 0.55 * w + e * 0.33 * w + n * 0.10 * w, o + d * w + e * 0.20 * w, o + d * w - e * 0.20 * w, o + d * 0.55 * w - e * 0.33 * w + n * 0.10 * w]
                tri = [(0, 1, 2), (0, 2, 3), (0, 3, 4)]
                if np.cross(pts[1] - pts[0], pts[2] - pts[0]) @ n < 0:
                    tri = [(q, s, r_) for q, r_, s in tri]
                plants.mesh("petal", pts, [n] * 5, [(0, 0)] * 5, [shade(own, 0.62)] + [own] * 4, tri)

    soil = h - 0.040
    stems = []
    tries = 0
    while len(stems) < 21 and tries < 5000:
        tries += 1
        x, y = rng.uniform(-0.225, 0.225), rng.uniform(-0.225, 0.225)
        if all(math.hypot(x - a, y - b) > 0.082 for a, b in stems):
            stems.append((x, y))
    greens = [(0.25, 0.40, 0.16), (0.30, 0.46, 0.18), (0.21, 0.35, 0.15), (0.34, 0.49, 0.22)]
    for i, (x, y) in enumerate(stems):
        edge = max(abs(x), abs(y)) / 0.225
        lean = V(x, 0, y) * 0.55
        tall = rng.uniform(0.19, 0.25) * (1 - 0.35 * edge)
        base = V(x, soil, y)
        top = base + lean + Y * tall
        mid = base + lean * 0.35 + Y * tall * 0.55
        plants.tube("leaf", [base, mid, top], [0.0045, 0.0035, 0.0028], (0.33, 0.44, 0.20), 5)
        for k in range(11):
            a = k * 2.39996 + rng.random()
            t = 0.12 + 0.62 * k / 10
            o = base + (top - base) * t
            way = V(math.cos(a), rng.uniform(0.15, 0.65), math.sin(a))
            reach = rng.uniform(0.035, 0.070)
            tip = o + way / np.linalg.norm(way) * reach
            plants.tube("leaf", [o, tip], 0.0016, (0.36, 0.46, 0.22), 4, caps=False)
            leaf(tip, V(way[0], way[1] * 0.4 - 0.10, way[2]), rng.uniform(0.027, 0.041), shade(rng.choice(greens), rng.uniform(0.85, 1.12)))
        tone = [(0.80, 0.075, 0.085), (0.93, 0.90, 0.88), (0.86, 0.20, 0.33)][(0, 1, 0, 2, 1, 0)[i % 6]]
        bloom = top + Y * rng.uniform(0.045, 0.085) + lean * 0.15
        plants.tube("leaf", [top - Y * 0.01, bloom], 0.0022, (0.36, 0.47, 0.22), 5)
        head(bloom, rng.uniform(0.032, 0.041), tone)


def solids():
    """Hidden boxes: centre, size and kind."""
    out = [((0, BOX * 0.45, 0), (BOX, BOX * 0.9, BOX), "wood")]
    for s in (-1, 1):
        mid = s * (BOX / 2 + GAP + HALF / 2)
        out.append(((0, 0.343, mid), (0.70, 0.242, HALF), "wood"))
        for k in range(4):
            out.append(((0.05, 0.111, mid - HALF / 2 + 0.14 + (HALF - 0.28) * k / 3), (0.17, 0.222, 0.055), "metal"))
    return out


def main():
    for name, s in (("bench north", -1), ("bench south", 1)):
        z = Zone(name)
        first = s * (BOX / 2 + GAP) - (HALF if s < 0 else 0)
        for k in range(2):
            slats(z, first + MODULE * k)
            for j in range(3):
                rib(z, first + MODULE * k + 0.14 + (MODULE - 0.28) * j / 2)
    planter(Zone("flower box"), Zone("geraniums"))
    if "--solids" in sys.argv:
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(solids()))
    kit.write({"timber": kit.jpeg(timber())}, "scripts/make-embassy-long-bench.py")


if __name__ == "__main__":
    main()
