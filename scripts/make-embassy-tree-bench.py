#!/usr/bin/env python3
"""The round bench on the station square: assets/embassy-tree-bench.glb.

    python3 scripts/make-embassy-tree-bench.py [--solids FILE]   (numpy and pillow; from the repository root)

The seat of the long bench beside the school (make-embassy-long-bench.py), its
slats, ribs and slanted feet, bent into a ring round a steel planter. The map
plants a linden in the middle. The planter's centre stands at the origin.
--solids writes the collision boxes.
"""

import importlib.util
import json
import math
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("longbench", HERE / "make-embassy-long-bench.py")
lb = importlib.util.module_from_spec(spec)
spec.loader.exec_module(lb)
kit, V, Y, shade, rng, IRON, np = lb.kit, lb.V, lb.Y, lb.shade, lb.rng, lb.IRON, lb.np
kit.OUT = HERE.parent / "assets" / "embassy-tree-bench.glb"

RADIUS = 1.72                               # the middle of the seat
LENGTHS, RIBS = 6, 3                        # lengths of slats round the ring, ribs under each
WALL, SOIL = RADIUS - 0.22, 0.335           # the planter's steel wall and its earth
lb.MODULE = math.tau * RADIUS / LENGTHS


class Ring(kit.Zone):
    """A zone whose z runs round the circle and whose x points outwards."""

    def mesh(self, mat, pts, nrm, uv, col, tris):
        p, n = [], []
        for q, m in zip(pts, nrm):
            a = q[2] / RADIUS
            c, s = math.cos(a), math.sin(a)
            r = RADIUS + q[0]
            p.append(V(r * c, q[1], r * s))
            n.append(V(m[0] * c - m[2] * s, m[1], m[0] * s + m[2] * c))
        super().mesh(mat, p, n, uv, col, tris)

    def quad(self, mat, pts, uv, col, out=None):
        pts = [np.asarray(p, float) for p in pts]
        run = pts[2][2] - pts[1][2]
        n = round(abs(run) / 0.15)
        if n < 2 or abs(pts[0][2] - pts[1][2]) > 1e-6:
            return super().quad(mat, pts, uv, col, out)
        uv = [np.asarray(u, float) for u in uv]
        for k in range(n):  # a straight slat follows the ring in short steps
            f, g = k / n, (k + 1) / n
            mix = lambda q, i, j, t: q[i] * (1 - t) + q[j] * t
            super().quad(mat, [mix(pts, 0, 3, f), mix(pts, 1, 2, f), mix(pts, 1, 2, g), mix(pts, 0, 3, g)],
                         [tuple(mix(uv, 0, 3, f)), tuple(mix(uv, 1, 2, f)), tuple(mix(uv, 1, 2, g)), tuple(mix(uv, 0, 3, g))], col, out)


def round_wall(z, mat, r0, y0, r1, y1, tone, out, n=72):
    """A band of a cone between two rings."""
    for i in range(n):
        a, b = math.tau * i / n, math.tau * (i + 1) / n
        at = lambda r, y, t: V(r * math.cos(t), y, r * math.sin(t))
        nrm = lambda t: V(out[0] * math.cos(t), out[1], out[0] * math.sin(t))
        pts, nn = [at(r0, y0, a), at(r0, y0, b), at(r1, y1, b), at(r1, y1, a)], [nrm(a), nrm(b), nrm(b), nrm(a)]
        tri = [(0, 1, 2), (0, 2, 3)]
        if np.cross(pts[1] - pts[0], pts[2] - pts[0]) @ nn[0] < 0:
            tri = [(p, r, q) for p, q, r in tri]
        z.mesh(mat, pts, nn, [(0, 0)] * 4, [tone] * 4, tri)


def planter(z):
    """A drum of brown steel, filled with earth that rises to the tree."""
    round_wall(z, "steel", WALL, 0.03, WALL, 0.405, IRON, (1, 0))
    round_wall(z, "steel", WALL + 0.018, 0.0, WALL + 0.018, 0.03, shade(IRON, 0.75), (1, 0))
    round_wall(z, "steel", WALL, 0.03, WALL + 0.018, 0.03, shade(IRON, 0.9), (0, 1))
    round_wall(z, "steel", WALL - 0.012, 0.405, WALL, 0.405, shade(IRON, 1.1), (0, 1))
    round_wall(z, "steel", WALL - 0.012, 0.25, WALL - 0.012, 0.405, shade(IRON, 0.7), (-1, 0))
    n, rows = 60, 14
    ground = [[V(math.cos(math.tau * i / n) * WALL * j / rows, SOIL + 0.085 * (1 - j / rows) ** 1.5 + (0.018 * rng.random() if 0 < j < rows else 0),
                 math.sin(math.tau * i / n) * WALL * j / rows) for i in range(n)] for j in range(rows + 1)]
    tone = [[shade((0.17, 0.115, 0.08), rng.uniform(0.7, 1.25)) for _ in range(n)] for _ in range(rows + 1)]
    for j in range(rows):
        for i in range(n):
            k = (i + 1) % n
            z.quad("soil", [ground[j][i], ground[j][k], ground[j + 1][k], ground[j + 1][i]] if j else [ground[1][i], ground[0][0], ground[0][0] + V(1e-6, 0, 0), ground[1][k]],
                   [(0, 0)] * 4, [tone[j][i], tone[j][k], tone[j + 1][k], tone[j + 1][i]], Y)
    for _ in range(260):  # crumbs and a few pebbles
        a, r = rng.random() * math.tau, WALL * 0.92 * math.sqrt(rng.random())
        s = rng.uniform(0.006, 0.02)
        z.box("soil", (r * math.cos(a), SOIL + 0.085 * (1 - r / WALL) ** 1.5 + 0.012, r * math.sin(a)), (s, s * 0.7, s * 1.2),
              shade((0.34, 0.29, 0.24) if rng.random() < 0.2 else (0.15, 0.10, 0.07), rng.uniform(0.7, 1.2)), kit.rot(rng.random() * math.tau))


def solids():
    """Hidden boxes: centre, size, yaw and kind."""
    out = []
    for k in range(16):
        a = math.tau * k / 16
        out.append(((RADIUS * math.cos(a), 0.343, RADIUS * math.sin(a)), (0.69, 0.242, 2 * (RADIUS + 0.34) * math.tan(math.pi / 16)), -a, "wood"))
    for k in range(6):
        out.append(((0, 0.19, 0), (2 * WALL, 0.38, 2 * WALL * math.tan(math.pi / 12)), math.pi * k / 6, "metal"))
    return out


def main():
    for half in range(2):  # two zones, so each side is culled on its own
        z = Ring(f"ring {half}")
        for k in range(LENGTHS // 2):
            start = lb.MODULE * (k + half * LENGTHS // 2)
            lb.slats(z, start)
            for j in range(RIBS):
                lb.rib(z, start + 0.14 + (lb.MODULE - 0.28) * j / (RIBS - 1))
    planter(kit.Zone("planter"))
    if "--solids" in sys.argv:
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(solids()))
    kit.write({"timber": kit.jpeg(lb.timber())}, "scripts/make-embassy-tree-bench.py")


if __name__ == "__main__":
    main()
