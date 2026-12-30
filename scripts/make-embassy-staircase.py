#!/usr/bin/env python3
"""The Embassy's sweeping staircase: assets/embassy-staircase.glb.

    python3 scripts/make-embassy-staircase.py [--solids OUT.json]   (numpy and pillow; from the repository root)

In map coordinates. It leaves the hall floor heading west and turns a quarter
to the right on its way up to the gallery: dark treads on white risers and
strings, slender iron balusters that end in a button and a drop below each
tread, and a handrail that curls in on itself at the foot. --solids writes the
ramp, foot blocks and handrails that players and bullets meet. It shares the
mesh and glTF helpers of make-embassy-bookstore.py.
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
V, Y, Zone, shade = kit.V, kit.Y, kit.Zone, kit.shade
kit.ORIGIN = np.zeros(3)
kit.OUT = HERE.parent / "assets" / "embassy-staircase.glb"
kit.MATERIALS = {"wood": ("wood", 0, 0.42, None), "paint": ("paint", 0, 0.5, None), "iron": (None, 0.55, 0.46, None)}
rng = random.Random(1907)

CX, CZ = -7.63, -26.1           # the turn's centre, level with the gallery's edge
INNER, OUTER, WALK = 3.0, 4.8, 3.9
TOP, TREADS = 3.4, 18
RISE = TOP / (TREADS + 1)
GOING = math.pi / 2 / TREADS
THICK, NOSE, LIP = 0.036, 0.028, 0.075
WHITE, WOOD, IRON = (0.925, 0.918, 0.895), (0.150, 0.098, 0.070), (0.055, 0.052, 0.05)
FINE = 4                         # facets to a tread


def way(a):
    """Outwards, and uphill, at an angle round the turn."""
    return V(-math.sin(a), 0, math.cos(a)), V(-math.cos(a), 0, -math.sin(a))


def at(r, a, y=0.0):
    return V(CX - r * math.sin(a), y, CZ + r * math.cos(a))


def flare(a):
    """The lowest steps open out towards the hall."""
    t = max(0.0, 1 - a / math.radians(32))
    return t * t * (3 - 2 * t)


def edge(side, a):
    return OUTER + 0.34 * flare(a) if side > 0 else INNER - 0.12 * flare(a)


def nosing(a):
    return RISE * (a / GOING + 1)


def under(a):
    return max(0.0, nosing(a) - RISE - 0.27)


def wood():
    n = kit.noise
    t = 0.45 * n(512, 512, 90, 3, 1) + 0.3 * n(512, 512, 210, 5, 2) + 0.25 * n(512, 512, 12, 2, 3)
    img = 0.80 + 0.42 * (t - 0.45)
    return Image.fromarray((np.clip(img[..., None] * np.array([1.0, 0.97, 0.93]), 0, 1) * 255).astype("u1"))


def paint():
    n = kit.noise
    t = 0.5 * n(256, 256, 6, 6, 4) + 0.5 * n(256, 256, 60, 90, 5)
    return Image.fromarray((np.clip((0.975 + 0.05 * (t - 0.5))[..., None] * np.ones(3), 0, 1) * 255).astype("u1"))


def sweep(z, mat, path, profile, col, caps=True, frames=None):
    """Runs a closed profile of (sideways, up) points along a path."""
    path = [np.asarray(p, float) for p in path]
    rings = []
    for i, p in enumerate(path):
        t = path[min(i + 1, len(path) - 1)] - path[max(i - 1, 0)]
        t = t / np.linalg.norm(t)
        s = np.cross(t, Y)
        s = s / np.linalg.norm(s)
        u = np.cross(s, t)
        rings.append((p, s, u, t))
    n = len(profile)
    mid = np.mean(profile, 0)
    slope = []
    for k in range(n):
        d = np.array(profile[(k + 1) % n]) - np.array(profile[k - 1])
        m = np.array([d[1], -d[0]])
        m = m / (np.linalg.norm(m) or 1)
        slope.append(m if m @ (np.array(profile[k]) - mid) > 0 else -m)
    pts, nrm, uv, cols, run = [], [], [], [], 0.0
    for i, (p, s, u, t) in enumerate(rings):
        run += np.linalg.norm(p - rings[i - 1][0]) if i else 0
        for k, (a, b) in enumerate(profile):
            pts.append(p + s * a + u * b)
            nrm.append(s * slope[k][0] + u * slope[k][1])
            uv.append((k / n * 0.2, run * 0.5))
            cols.append(shade(col, 0.72 if slope[k][1] < -0.5 else 1.0))
    tris = []
    for i in range(len(rings) - 1):
        for k in range(n):
            a, b = i * n + k, i * n + (k + 1) % n
            c, d = a + n, b + n
            for tri in ((a, b, d), (a, d, c)):
                f = np.cross(pts[tri[1]] - pts[tri[0]], pts[tri[2]] - pts[tri[0]])
                tris.append(tri if f @ (nrm[tri[0]] + nrm[tri[1]] + nrm[tri[2]]) > 0 else tri[::-1])
    if caps:
        for i, s in ((0, -1), (len(rings) - 1, 1)):
            base = len(pts)
            for k in range(n):
                pts.append(pts[i * n + k])
                nrm.append(rings[i][3] * s)
                uv.append((0, 0))
                cols.append(col)
            for k in range(1, n - 1):
                tri = (base, base + k, base + k + 1)
                f = np.cross(pts[tri[1]] - pts[tri[0]], pts[tri[2]] - pts[tri[0]])
                tris.append(tri if f @ nrm[base] > 0 else tri[::-1])
    z.mesh(mat, pts, nrm, uv, cols, tris)


def turned(z, mat, c, profile, col, sides=10):
    """A lathe shape: (height, radius) points about a vertical axis."""
    pts, nrm, uv, cols, tris = [], [], [], [], []
    for i, (y, r) in enumerate(profile):
        a, b = profile[max(i - 1, 0)], profile[min(i + 1, len(profile) - 1)]
        d = np.array([b[0] - a[0], b[1] - a[1]])
        d = d / (np.linalg.norm(d) or 1)
        for k in range(sides):
            q = math.tau * k / sides
            out = V(math.cos(q), 0, math.sin(q))
            pts.append(np.asarray(c, float) + out * r + Y * y)
            nrm.append(out * d[0] - Y * d[1])
            uv.append((k / sides * 0.3, y))
            cols.append(col)
    for i in range(len(profile) - 1):
        for k in range(sides):
            a, b = i * sides + k, i * sides + (k + 1) % sides
            for tri in ((a, b, b + sides), (a, b + sides, a + sides)):
                f = np.cross(pts[tri[1]] - pts[tri[0]], pts[tri[2]] - pts[tri[0]])
                if np.linalg.norm(f) > 1e-12:
                    tris.append(tri if f @ (nrm[tri[0]] + nrm[tri[1]] + nrm[tri[2]]) > 0 else tri[::-1])
    z.mesh(mat, pts, nrm, uv, cols, tris)


def tread(z, k):
    """One board: rounded nosing in front and rounded returns at both ends."""
    top = (k + 1) * RISE
    a0, a1 = k * GOING, (k + 1) * GOING
    shift = rng.random()
    tone = rng.uniform(0.92, 1.08)
    # From the front edge to the back, then rounded off downwards.
    lines = [(a0 - NOSE / WALK, 0.012, 0.0)] + [(a0 - (NOSE - 0.008) / WALK + (a1 - a0 + (NOSE - 0.008) / WALK) * i / FINE, 0.0, 1.0) for i in range(FINE + 1)]
    across = [(0, 0.012), (0.009, 0.0), (0.25, 0.0), (0.5, 0.0), (0.75, 0.0), (0.991, 0.0), (1, 0.012)]
    grid = []
    for a, low, _ in lines:
        lo, hi = edge(-1, max(a, 0)) - LIP, edge(1, max(a, 0)) + LIP
        row = []
        for f, drop in across:
            r = lo + (hi - lo) * f
            row.append(at(r, a, top - max(low, drop)))
        grid.append(row)
    for i in range(len(grid) - 1):
        for j in range(len(across) - 1):
            q = [grid[i][j], grid[i + 1][j], grid[i + 1][j + 1], grid[i][j + 1]]
            # Shoes have worn the middle of the boards a shade paler.
            cs = [shade(WOOD, tone * (1.0 + 0.10 * max(0, 1 - abs(across[jj][0] - 0.5) * 3.2) * (1 if ii else 1.35))) for ii, jj in ((i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1))]
            uv = [((lines[ii][0]) * WALK * 0.9 + shift, across[jj][0] * 0.9 + shift) for ii, jj in ((i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1))]
            z.quad("wood", q, uv, cs, Y)
    n = len(across)
    front, _ = way(a0)
    down = V(0, 0, 0)
    for j in range(n - 1):
        p, q = grid[0][j], grid[0][j + 1]
        p2, q2 = p.copy(), q.copy()
        p2[1] = q2[1] = top - THICK
        z.quad("wood", [p, q, q2, p2], [(shift, across[j][0]), (shift, across[j + 1][0]), (shift + 0.03, across[j + 1][0]), (shift + 0.03, across[j][0])], shade(WOOD, 0.86 * tone), -way(a0)[1])
    for j, s in ((0, -1), (n - 1, 1)):
        for i in range(len(grid) - 1):
            p, q = grid[i][j], grid[i + 1][j]
            p2, q2 = p.copy(), q.copy()
            p2[1] = q2[1] = top - THICK
            z.quad("wood", [p, q, q2, p2], [(shift, 0), (shift, 0.1), (shift + 0.03, 0.1), (shift + 0.03, 0)], shade(WOOD, 0.8 * tone), way(a0)[0] * s)
            # The underside that shows past the string and the riser.
            r0 = edge(s, max(lines[i][0], 0))
            r1 = edge(s, max(lines[i + 1][0], 0))
            z.quad("wood", [p2, q2, at(r1, lines[i + 1][0], top - THICK), at(r0, lines[i][0], top - THICK)], [(0, 0), (0, 0.1), (0.05, 0.1), (0.05, 0)], shade(WOOD, 0.45), -Y)
        z.quad("wood", [*([grid[-1][j] * V(1, 0, 1) + Y * (top - THICK), grid[-1][j], at(edge(s, a1), a1, top), at(edge(s, a1), a1, top - THICK)])], [(0, 0), (0.03, 0), (0.03, 0.05), (0, 0.05)], shade(WOOD, 0.7), way(a1)[1])
    lo, hi = edge(-1, a0) - LIP, edge(1, a0) + LIP
    b = a0 - NOSE / WALK
    z.quad("wood", [at(lo, b, top - THICK), at(hi, b, top - THICK), at(hi, a0, top - THICK), at(lo, a0, top - THICK)], [(0, 0), (0, 1), (0.03, 1), (0.03, 0)], shade(WOOD, 0.45), -Y)


def riser(z, k, last=False):
    y0, y1 = k * RISE, (k + 1) * RISE - (0.0 if last else THICK)
    a = k * GOING
    lo, hi = edge(-1, a), edge(1, a)
    for i in range(6):
        p, q = lo + (hi - lo) * i / 6, lo + (hi - lo) * (i + 1) / 6
        mid = y1 - 0.03
        for b, t, cb, ct in ((y0, mid, 0.93, 0.97), (mid, y1, 0.97, 0.74)):
            z.quad("paint", [at(p, a, b), at(q, a, b), at(q, a, t), at(p, a, t)], [(p, b), (q, b), (q, t), (p, t)], [shade(WHITE, cb)] * 2 + [shade(WHITE, ct)] * 2, -way(a)[1])


def carcase(z):
    """The cut strings under the tread ends and the plastered underside."""
    for k in range(TREADS):
        for i in range(FINE):
            a, b = (k + i / FINE) * GOING, (k + (i + 1) / FINE) * GOING
            top = (k + 1) * RISE - THICK
            for s in (-1, 1):
                ra, rb = edge(s, a), edge(s, b)
                rows = [(under(a), under(b)), (under(a) + 0.05, under(b) + 0.05), (top - 0.035, top - 0.035), (top, top)]
                tone = [0.90, 0.98, 0.98, 0.78]
                for j in range(3):
                    (p0, p1), (q0, q1) = rows[j], rows[j + 1]
                    p0, p1, q0, q1 = min(p0, top), min(p1, top), min(max(q0, p0), top), min(max(q1, p1), top)
                    if q0 - p0 < 1e-6 and q1 - p1 < 1e-6:
                        continue
                    z.quad("paint", [at(ra, a, p0), at(rb, b, p1), at(rb, b, q1), at(ra, a, q0)],
                           [(a * ra, p0), (b * rb, p1), (b * rb, q1), (a * ra, q0)],
                           [shade(WHITE, tone[j])] * 2 + [shade(WHITE, tone[j + 1])] * 2, way((a + b) / 2)[0] * s)
            if max(under(a), under(b)) > 0:
                n = 5
                for j in range(n):
                    f, g = j / n, (j + 1) / n
                    r = lambda t, c: edge(-1, c) + (edge(1, c) - edge(-1, c)) * t
                    # Less light reaches the low end.
                    c = [shade(WHITE, 0.62 + 0.30 * min(1, under(x) / 1.6)) for x in (a, b, b, a)]
                    z.quad("paint", [at(r(f, a), a, under(a)), at(r(f, b), b, under(b)), at(r(g, b), b, under(b)), at(r(g, a), a, under(a))],
                           [(a * 3.9, f), (b * 3.9, f), (b * 3.9, g), (a * 3.9, g)], c, -Y)
    # Where it lands: closed against the gallery's edge.
    e = math.pi / 2
    z.quad("paint", [at(INNER, e, under(e)), at(OUTER, e, under(e)), at(OUTER, e, TOP), at(INNER, e, TOP)], [(0, 0), (1.8, 0), (1.8, 0.5), (0, 0.5)], shade(WHITE, 0.85), way(e)[1])
    # A bead along the foot of both strings.
    lo = next(a for a in np.linspace(0, e, 400) if under(a) > 0.004)
    bead = [(math.cos(q) * 0.011, math.sin(q) * 0.017) for q in (math.tau * i / 8 for i in range(8))]
    for s in (-1, 1):
        for up in (0.022, 0.088):
            sweep(z, "paint", [at(edge(s, a) + s * 0.004, a, under(a) + up) for a in np.linspace(lo, e, 74)], bead if up < 0.05 else [(x * 0.6, y * 0.5) for x, y in bead], shade(WHITE, 0.98))


RAIL = [(-0.026, -0.022), (0.026, -0.022), (0.033, -0.006), (0.032, 0.010), (0.022, 0.023), (0.0, 0.029), (-0.022, 0.023), (-0.032, 0.010), (-0.033, -0.006)]
HEIGHT = 0.83                    # the rail's middle above the nosings
OFF = 0.040                      # balusters stand this far outside the string
CURL = GOING * 0.62              # where the rail leaves the flight to curl in
R0 = 0.165


def rail_y(a):
    ease = max(0.0, 1 - a / (GOING * 3.2))
    return nosing(a) + HEIGHT + 0.055 * ease * ease


def baluster(z, p, foot, head, hang=True):
    z.tube("iron", [V(p[0], foot, p[2]), V(p[0], head, p[2])], 0.0078, IRON, 7, False)
    turned(z, "iron", V(p[0], foot, p[2]), [(0.0, 0.0145), (0.012, 0.0145), (0.02, 0.009)], IRON, 8)
    if hang:
        b = V(p[0], foot - THICK, p[2])
        z.tube("iron", [b, b - Y * 0.150], 0.0072, IRON, 7, False)
        button = [(-0.034, 0.004), (-0.030, 0.016), (-0.018, 0.028), (0.0, 0.0325), (0.018, 0.028), (0.030, 0.016), (0.034, 0.004)]
        turned(z, "iron", b - Y * 0.073, button, IRON, 12)
        turned(z, "iron", b - Y * 0.156, [(-0.026, 0.0), (-0.018, 0.0075), (-0.006, 0.0125), (0.006, 0.0125), (0.016, 0.0072)], IRON, 9)


def balustrade(z, s):
    run = lambda a: edge(s, a) + s * OFF
    e = math.pi / 2
    out, up = way(CURL)
    heart = at(run(CURL) + s * R0, CURL)
    level = rail_y(CURL) - 0.012
    # The curl: one and a half turns, closing on the newel.
    turns = 1.45
    curl = []
    for i in range(64):
        f = i / 63
        r = R0 - (R0 - 0.045) * f ** 0.9
        q = math.tau * turns * f
        curl.append(heart + (-s * out * math.cos(q) - up * math.sin(q)) * r + Y * (level - 0.004 * f))
    climb = [at(run(a), a, rail_y(a)) for a in np.linspace(CURL, e, 96)][1:]
    # At the top it meets the end post of the gallery's railing.
    post = V(-12.55 if s > 0 else -10.51, 4.22, -26.29)
    p = climb[-1]
    end = [p + (post - p) * V(1, 0, 1) * f + V(-s * 0.02 * math.sin(math.pi * f), (4.22 - p[1]) * f, 0) for f in (0.25, 0.5, 0.75, 1.0)]
    sweep(z, "wood", curl[::-1] + climb + end, RAIL, shade(WOOD, 0.82))
    turned(z, "wood", heart + Y * level, [(-0.022, 0.050), (-0.006, 0.058), (0.012, 0.056), (0.026, 0.040), (0.030, 0.0)], shade(WOOD, 0.86), 18)
    # The curtail step's rounded end, under the curl.
    turned(z, "paint", heart, [(0.0, 0.225), (0.10, 0.225), (RISE - THICK, 0.225)], shade(WHITE, 0.95), 28)
    turned(z, "wood", heart, [(RISE - THICK, 0.20), (RISE - THICK, 0.262), (RISE - 0.012, 0.262), (RISE + 0.0004, 0.250), (RISE + 0.0004, 0.0)], WOOD, 32)
    # A stouter newel in the middle and a cage of balusters round it.
    turned(z, "iron", heart, [(RISE, 0.036), (RISE + 0.02, 0.036), (RISE + 0.035, 0.022), (RISE + 0.10, 0.017), (RISE + 0.42, 0.017), (RISE + 0.45, 0.027), (RISE + 0.48, 0.017), (level - 0.02, 0.017)], IRON, 14)
    for i in range(7):
        q = math.tau * (0.04 + i * 0.125)
        r = R0 - (R0 - 0.045) * (q / math.tau / turns) ** 0.9
        p = heart + (-s * out * math.cos(q) - up * math.sin(q)) * r
        baluster(z, p, RISE, level - 0.016, False)
    # Two balusters to every tread.
    for k in range(1, TREADS):
        for f in (0.22, 0.72):
            a = (k + f) * GOING
            baluster(z, at(run(a), a), (k + 1) * RISE, rail_y(a) - 0.018)


def solids():
    """A ramp of short tilted boards, both foot blocks and both handrails."""
    def quat(x, y, z):
        m = np.array([x, y, z]).T
        w = math.sqrt(max(0, 1 + m[0, 0] + m[1, 1] + m[2, 2])) / 2
        if w > 1e-3:
            return [(m[2, 1] - m[1, 2]) / 4 / w, (m[0, 2] - m[2, 0]) / 4 / w, (m[1, 0] - m[0, 1]) / 4 / w, w]
        return [0, 1, 0, 0]

    out = []

    def add(name, c, size, axes):
        q = quat(*axes)
        out.append({"name": name, "pos": [round(float(v), 4) for v in c], "size": [round(float(v), 4) for v in size],
                    "rot": [round(float(v), 6) for v in q], "color": 0x6A4A32, "collision_only": True})

    # The walking surface ends flush with the gallery's floor.
    climb = TOP / (TREADS + 0.35)
    n = TREADS * 2
    for j in range(n):
        a = (j + 0.5) * GOING / 2
        o, u = way(a)
        slope = climb / GOING / WALK
        t = (u + Y * slope) / math.hypot(1, slope)
        side = -o
        up = np.cross(-t, side)
        up, side = (up, side) if up[1] > 0 else (-up, side)
        zc = np.cross(side, up)
        lo, hi = edge(-1, a), edge(1, a)
        length = hi * GOING / 2 * math.hypot(1, slope) + 0.004
        y = climb * (a / GOING + 0.35)
        r = (lo + hi) / 2
        c = at(r, a, y) - up * 0.11
        add("wood", c, (hi - lo, 0.22, length), (side, up, zc))
    add("wood", (CX - WALK, TOP - 0.05, CZ - 0.05), (OUTER - INNER, 0.1, 0.12), (V(1, 0, 0), Y, V(0, 0, 1)))
    for s in (-1, 1):
        run = lambda a: edge(s, a) + s * OFF
        h = at(run(CURL) + s * R0, CURL)
        add("wood", h + Y * RISE / 2, (0.40, RISE, 0.40), (V(1, 0, 0), Y, V(0, 0, 1)))
        add("metal", h + Y * (RISE + 0.42), (0.10, 0.84, 0.10), (V(1, 0, 0), Y, V(0, 0, 1)))
        for k in range(TREADS):
            a, b = max(CURL, k * GOING), (k + 1) * GOING
            p, q = at(run(a), a, rail_y(a)), at(run(b), b, rail_y(b))
            t = (q - p) / np.linalg.norm(q - p)
            side = np.cross(t, Y)
            side /= np.linalg.norm(side)
            up = np.cross(side, t)
            add("wood", (p + q) / 2, (0.06, 0.05, np.linalg.norm(q - p)), (side, up, np.cross(side, up)))
    return out


def main():
    z = Zone("staircase")
    for k in range(TREADS):
        riser(z, k)
        tread(z, k)
    riser(z, TREADS, True)
    carcase(z)
    for s in (-1, 1):
        balustrade(Zone("rail out" if s > 0 else "rail in"), s)
    kit.write({"wood": kit.jpeg(wood()), "paint": kit.jpeg(paint())}, "scripts/make-embassy-staircase.py")
    if "--solids" in sys.argv:
        out = solids()
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(out))
        print(len(out), "solids")


if __name__ == "__main__":
    main()
