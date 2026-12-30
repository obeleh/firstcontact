#!/usr/bin/env python3
"""Where the Embassy's forecourt ends: assets/embassy-lawn-edge.glb.

    python3 scripts/make-embassy-lawn-edge.py   (numpy and pillow; from the repository root)

In map coordinates. A flush limestone threshold, 10 cm wide and 1 cm proud of
the ground, runs along both sides of the cobbles and parts them cleanly from
the grass. Another lies between the gate's pillars, where the pavement starts. Shares the stone and the helpers of make-embassy-stonework.py.
"""

import importlib.util
import random
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("stonework", HERE / "make-embassy-stonework.py")
stonework = importlib.util.module_from_spec(spec)
spec.loader.exec_module(stonework)
kit, V, Y, shade = stonework.kit, stonework.V, stonework.Y, stonework.shade
kit.OUT = HERE.parent / "assets" / "embassy-lawn-edge.glb"
kit.ORIGIN = np.zeros(3)
kit.MATERIALS = {"limestone": ("limestone", 0, 0.86, None)}

EDGE, Z0, Z1 = 8.2, -17.80, -10.19      # the paving's sides, back and front
GATE, PIER = -10.0, 1.99                # the pavement's edge and the pillars' feet
GROUND, HIGH, WIDE = 0.006, 0.010, 0.10
JOINT, ARRIS = 0.004, 0.003
STONE = (0.90, 0.87, 0.80)
rng = random.Random(411)


def strip(z, place, t0, t1, count, ground):
    """A row of slabs from t0 to t1. `place` turns (across, height, along) into
    map coordinates."""
    top, low, half = ground + HIGH, ground - 0.008, WIDE / 2
    # Mortar shows in the joints, just below the stones.
    e = half - 0.004
    z.quad("limestone", [place(a, top - 0.004, t) for a, t in ((-e, t0), (e, t0), (e, t1), (-e, t1))], [(0, 0), (0.1, 0), (0.1, 1), (0, 1)], shade(STONE, 0.42), Y)
    cuts = [t0 + (t1 - t0) * (k + (rng.uniform(-0.10, 0.10) if 0 < k < count else 0)) / count for k in range(count + 1)]
    for c0, c1 in zip(cuts, cuts[1:]):
        # One length of the threshold, its arrises worn off.
        tone = shade(STONE, rng.uniform(0.90, 1.04))
        shift = (rng.random(), rng.random())
        a, b = c0 + JOINT / 2, c1 - JOINT / 2
        inner = [(-half + ARRIS, a + ARRIS), (half - ARRIS, a + ARRIS), (half - ARRIS, b - ARRIS), (-half + ARRIS, b - ARRIS)]
        outer = [(-half, a), (half, a), (half, b), (-half, b)]
        uv = lambda p, y=0.0: (p[0] + shift[0] + y, p[1] + shift[1] + y)
        z.quad("limestone", [place(p[0], top, p[1]) for p in inner], [uv(p) for p in inner], tone, Y)
        for i in range(4):
            j = (i + 1) % 4
            out = place((outer[i][0] + outer[j][0]) / 2, 0, (outer[i][1] + outer[j][1]) / 2) - place(0, 0, (a + b) / 2)
            out = out / np.linalg.norm(out)
            z.quad("limestone", [place(outer[i][0], top - ARRIS, outer[i][1]), place(outer[j][0], top - ARRIS, outer[j][1]), place(inner[j][0], top, inner[j][1]), place(inner[i][0], top, inner[i][1])],
                   [uv(outer[i]), uv(outer[j]), uv(inner[j]), uv(inner[i])], shade(tone, 0.95), out + Y)
            z.quad("limestone", [place(outer[i][0], low, outer[i][1]), place(outer[j][0], low, outer[j][1]), place(outer[j][0], top - ARRIS, outer[j][1]), place(outer[i][0], top - ARRIS, outer[i][1])],
                   [uv(outer[i]), uv(outer[j]), uv(outer[j], 0.02), uv(outer[i], 0.02)], shade(tone, 0.70), out)


def main():
    for side, name in ((-1, "west"), (1, "east")):
        strip(kit.Zone(name), lambda a, y, t, x=side * EDGE: V(x + a, y, t), Z0, Z1, 8, GROUND)
    # Between the feet of the gate's pillars, on the pavement's level.
    strip(kit.Zone("gate"), lambda a, y, t: V(t, y, GATE - a), -PIER, PIER, 4, 0.008)
    kit.write({"limestone": kit.jpeg(stonework.limestone())}, "scripts/make-embassy-lawn-edge.py")


if __name__ == "__main__":
    main()
