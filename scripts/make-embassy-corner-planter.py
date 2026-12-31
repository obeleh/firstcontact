#!/usr/bin/env python3
"""The stone planter at the corner of Outdoor Life: assets/embassy-corner-planter.glb.

    python3 scripts/make-embassy-corner-planter.py [--solids FILE]   (numpy; from the repository root)

It stands against the shop's side wall with its front in line with the shop's,
and its two free corners are round. Two courses of blocks under a coping,
filled with earth; the map plants the fir. The origin is the shop's corner at
the pavement: x runs from there along the front (negative), z along the side
wall (negative). The stone wears the "Street Paving" of the client
(`scene::share_street_stone`). --solids writes the collision boxes.
"""

import importlib.util
import json
import math
import sys
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("bookstore", HERE / "make-embassy-bookstore.py")
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)
V, Y, rng, shade = kit.V, kit.Y, kit.rng, kit.shade
kit.OUT = HERE.parent / "assets" / "embassy-corner-planter.glb"
kit.ORIGIN = V(0, 0, 0)
kit.MATERIALS = {"street paving": (None, 0, 0.92, None), "soil": (None, 0, 1.0, None)}

LONG, DEEP, ROUND, HIGH = 4.0, 2.4, 0.85, 0.92
COPING, SET, WIDE = 0.12, 0.025, 0.27  # height, how far the blocks stand back, width of the coping
SOIL, PERIOD = 0.83, 3.0
ARC = ROUND * math.pi / 2
TOTAL = 2 * (LONG - ROUND) + 2 * ARC + DEEP - 2 * ROUND


def at(s):
    """Point and outward normal at `s` metres along the outer edge."""
    run = LONG - ROUND
    if s <= run:
        return V(-s, 0, 0), V(0, 0, 1)
    s -= run
    if s <= ARC:
        a = s / ROUND
        n = V(-math.sin(a), 0, math.cos(a))
        return V(-run, 0, -ROUND) + n * ROUND, n
    s -= ARC
    if s <= DEEP - 2 * ROUND:
        return V(-LONG, 0, -ROUND - s), V(-1, 0, 0)
    s -= DEEP - 2 * ROUND
    if s <= ARC:
        a = s / ROUND
        n = V(-math.cos(a), 0, -math.sin(a))
        return V(-run, 0, -DEEP + ROUND) + n * ROUND, n
    return V(-run + s - ARC, 0, -DEEP), V(0, 0, -1)


def strip(z, s0, s1, profile, tone):
    """Sweeps `profile`, (inset, height) pairs from low outside to high inside, from s0 to s1."""
    n = max(1, round((s1 - s0) / 0.07))
    for i in range(n):
        a, b = s0 + (s1 - s0) * i / n, s0 + (s1 - s0) * (i + 1) / n
        (p, m), (q, k) = at(a), at(b)
        far = 0.0
        for (d0, y0), (d1, y1) in zip(profile, profile[1:]):
            step = math.hypot(d1 - d0, y1 - y0)
            nrm = lambda o: (o * (y1 - y0) + Y * (d1 - d0)) / step
            pts = [p - m * d0 + Y * y0, q - k * d0 + Y * y0, q - k * d1 + Y * y1, p - m * d1 + Y * y1]
            nn = [nrm(m), nrm(k), nrm(k), nrm(m)]
            uv = [(a / PERIOD, -far / PERIOD), (b / PERIOD, -far / PERIOD), (b / PERIOD, -(far + step) / PERIOD), (a / PERIOD, -(far + step) / PERIOD)]
            tri = [(0, 1, 2), (0, 2, 3)]
            if np.cross(pts[1] - pts[0], pts[2] - pts[0]) @ nn[0] < 0:
                tri = [(u, w, v) for u, v, w in tri]
            low = 0.80 if y0 < 0.02 else 1.0  # damp at the foot
            z.mesh("street paving", pts, nn, uv, [(tone * low,) * 3] * 2 + [(tone,) * 3] * 2, tri)
            far += step


def end(z, s, way, profile, tone):
    """Closes a stone at a joint."""
    p, m = at(s)
    t = V(m[2], 0, -m[0]) * way
    pts = [p - m * d + Y * y for d, y in profile]
    c = sum(pts) / len(pts)
    for a, b in zip(pts, pts[1:] + pts[:1]):
        tri = [(0, 1, 2)] if np.cross(a - c, b - c) @ t > 0 else [(0, 2, 1)]
        z.mesh("street paving", [c, a, b], [t] * 3, [(0, 0)] * 3, [(tone * 0.6,) * 3] * 3, tri)


def course(z, y0, y1, count, shift, gap=0.004, cut=0.007):
    """Blocks with a small arris round each, a dark joint between."""
    edge = TOTAL / count
    marks = [0.0] + [edge * (k + shift) for k in range(count + 1) if 0.05 < edge * (k + shift) < TOTAL - 0.05] + [TOTAL]
    strip(z, 0, TOTAL, [(SET + 0.014, y0), (SET + 0.014, y1)], 0.42)
    for a, b in zip(marks, marks[1:]):
        tone = rng.uniform(0.86, 1.02)
        a, b = a + gap, b - gap
        profile = [(SET + cut, y0 + gap), (SET, y0 + gap + cut), (SET, y1 - gap - cut), (SET + cut, y1 - gap)]
        strip(z, a, b, profile, tone)
        for s, way in ((a, 1), (b, -1)):
            end(z, s, way, [(SET + 0.016, y0 + gap)] + profile + [(SET + 0.016, y1 - gap)], tone)


def main():
    z = kit.Zone("planter")
    base = HIGH - COPING
    course(z, 0.0, base / 2, 14, 0.0)
    course(z, base / 2, base, 14, 0.5)
    marks = [TOTAL * k / 11 for k in range(12)]
    strip(z, 0, TOTAL, [(0.012, base + 0.01), (0.012, HIGH - 0.012), (WIDE, HIGH - 0.012)], 0.42)
    for a, b in zip(marks, marks[1:]):
        tone, a, b = rng.uniform(0.94, 1.05), a + 0.003, b - 0.003
        profile = [(SET + 0.02, base), (0.004, base), (0, base + 0.004), (0, HIGH - 0.02), (0.006, HIGH - 0.006), (0.02, HIGH), (WIDE - 0.01, HIGH),
                   (WIDE, HIGH - 0.01), (WIDE, SOIL - 0.03)]
        strip(z, a, b, profile, tone)
        for s, way in ((a, 1), (b, -1)):
            end(z, s, way, profile, tone)
    # Earth, a little higher round the tree, and crumbs of it.
    x0, x1, z0, z1, r = -LONG + WIDE - 0.02, 0.0, -DEEP + WIDE - 0.02, -WIDE + 0.02, ROUND - WIDE + 0.02
    lift = lambda x, w: SOIL + 0.06 * math.exp(-((x + 2.2) ** 2 + (w + 1.2) ** 2) / 0.5) + 0.02 * math.sin(3.1 * x + 1) * math.sin(4.3 * w)
    nx, nz = 48, 26

    def spot(i, j):
        x = x0 + (x1 - x0) * i / nx
        cut = r - math.sqrt(max(0.0, r * r - max(0.0, x0 + r - x) ** 2))
        w = z0 + cut + (z1 - z0 - 2 * cut) * j / nz
        return V(x, lift(x, w) + 0.012 * noise[i][j], w)

    noise = [[rng.random() for _ in range(nz + 1)] for _ in range(nx + 1)]
    tone = [[shade((0.17, 0.115, 0.08), rng.uniform(0.7, 1.25)) for _ in range(nz + 1)] for _ in range(nx + 1)]
    for i in range(nx):
        for j in range(nz):
            c = [(i, j), (i, j + 1), (i + 1, j + 1), (i + 1, j)]
            z.quad("soil", [spot(*q) for q in c], [(0, 0)] * 4, [tone[a][b] for a, b in c], Y)
    for _ in range(260):
        x, w, s = rng.uniform(x0 + 0.35, x1 - 0.05), rng.uniform(z0 + 0.25, z1 - 0.25), rng.uniform(0.006, 0.022)
        z.box("soil", (x, lift(x, w) + 0.012, w), (s, s * 0.7, s * 1.2), shade((0.34, 0.29, 0.24) if rng.random() < 0.2 else (0.15, 0.10, 0.07), rng.uniform(0.7, 1.2)),
              kit.rot(rng.random() * math.tau))
    if "--solids" in sys.argv:  # one long box, then slices that follow the round corners
        out, n = [[-(LONG - ROUND) / 2, -DEEP / 2, LONG - ROUND, DEEP]], 7
        for k in range(n):
            a, b = math.sin(math.pi / 2 * k / n) * ROUND, math.sin(math.pi / 2 * (k + 1) / n) * ROUND
            d = ROUND - math.sqrt(max(0, ROUND ** 2 - ((a + b) / 2) ** 2))
            out.append([-(LONG - ROUND) - (a + b) / 2, -DEEP / 2, b - a, DEEP - 2 * d])
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps([[round(v, 4) for v in o] for o in out]))
    kit.write({}, "scripts/make-embassy-corner-planter.py")


if __name__ == "__main__":
    main()
