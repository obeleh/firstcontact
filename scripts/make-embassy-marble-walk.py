#!/usr/bin/env python3
"""The marble floor from the Embassy's gate to its door: assets/embassy-marble-walk.glb.

    python3 scripts/make-embassy-marble-walk.py BLACK.jpg WHITE.jpg   (numpy and pillow; from the repository root)

BLACK and WHITE are the 2K colour pictures of ambientCG's Marble016 and
Marble012. In coordinates round the Embassy's centre line, which the map puts at
x 7. Polished black slabs lie in a white border with a thin black line in it,
12 mm proud of the cobbles and level with the gate's threshold.
"""

import importlib.util
import random
import sys
from pathlib import Path

import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("bookstore", HERE / "make-embassy-bookstore.py")
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)
V, Y, shade = kit.V, kit.Y, kit.shade
kit.OUT = HERE.parent / "assets" / "embassy-marble-walk.glb"
kit.ORIGIN = np.zeros(3)
kit.MATERIALS = {"black marble": ("black", 0, 0.13, None), "white marble": ("white", 0, 0.17, None), "joint": (None, 0, 0.8, None)}

HALF, BACK, GATE = 2.2, -17.79, -10.05  # the sides, the door's sill and the gate's threshold
TOP, LOW = 0.018, 0.0
BORDER, LINE = 0.55, (0.40, 0.44)  # how far the white reaches in, and where its black line lies
JOINT, ARRIS, PERIOD = 0.002, 0.0025, 1.6
rng = random.Random(1789)


def slab(zone, mat, x0, z0, x1, z1):
    """One polished slab with eased edges; each is cut from its own part of the stone."""
    g = JOINT / 2
    x0, z0, x1, z1 = x0 + g, z0 + g, x1 - g, z1 - g
    du, dv, turn = rng.random(), rng.random(), rng.randrange(4)
    tone = (rng.uniform(0.92, 1.0),) * 3

    def uv(x, z):
        for _ in range(turn):
            x, z = -z, x
        return x / PERIOD + du, z / PERIOD + dv

    outer = [(x0, z0), (x1, z0), (x1, z1), (x0, z1)]
    a = ARRIS
    inner = [(x0 + a, z0 + a), (x1 - a, z0 + a), (x1 - a, z1 - a), (x0 + a, z1 - a)]
    zone.quad(mat, [V(x, TOP, z) for x, z in inner], [uv(*p) for p in inner], tone, Y)
    for i in range(4):
        j = (i + 1) % 4
        p, q, r, s = outer[i], outer[j], inner[j], inner[i]
        out = V((p[0] + q[0] - x0 - x1) / 2, 0, (p[1] + q[1] - z0 - z1) / 2)
        out = out / np.linalg.norm(out)
        zone.quad(mat, [V(p[0], TOP - a, p[1]), V(q[0], TOP - a, q[1]), V(r[0], TOP, r[1]), V(s[0], TOP, s[1])], [uv(*k) for k in (p, q, r, s)], tone, out + Y)
        zone.quad(mat, [V(p[0], LOW, p[1]), V(q[0], LOW, q[1]), V(q[0], TOP - a, q[1]), V(p[0], TOP - a, p[1])], [uv(*k) for k in (p, q, q, p)], shade(tone, 0.8), out)


def cuts(a, b, n):
    return [a + (b - a) * i / n for i in range(n + 1)]


def frame(zone, mat, d0, d1, along, across):
    """A band round the floor between `d0` and `d1` from its edge."""
    x0, x1, z0, z1 = -HALF, HALF, BACK, GATE
    rows = [z0 + d0, *cuts(z0 + BORDER, z1 - BORDER, along), z1 - d0]
    for a, b in zip(rows, rows[1:]):
        slab(zone, mat, x0 + d0, a, x0 + d1, b)
        slab(zone, mat, x1 - d1, a, x1 - d0, b)
    columns = [x0 + d1, *cuts(x0 + BORDER, x1 - BORDER, across)[1:-1], x1 - d1]
    for a, b in zip(columns, columns[1:]):
        slab(zone, mat, a, z0 + d0, b, z0 + d1)
        slab(zone, mat, a, z1 - d1, b, z1 - d0)


def stone(path, black):
    """Deep black with near white veins, or white with grey ones."""
    a = np.asarray(Image.open(path).convert("RGB").resize((1024, 1024), Image.LANCZOS), float) / 255
    grey = a.mean(2, keepdims=True)
    a = grey + (a - grey) * 0.25
    if black:
        a = 0.045 + 0.95 * np.clip((a - 0.20) / 0.62, 0, 1) ** 1.35
    else:
        a = 1 - np.clip((0.76 - a) * 1.05, 0, 1) ** 1.12
        a = a * np.array((0.93, 0.92, 0.90))
    return Image.fromarray((np.clip(a, 0, 1) * 255).round().astype("u1"))


def main():
    zone = kit.Zone("marble walk")
    e = 0.004
    zone.quad("joint", [V(x, TOP - 0.004, z) for x, z in ((-HALF + e, BACK + e), (HALF - e, BACK + e), (HALF - e, GATE - e), (-HALF + e, GATE - e))],
              [(0, 0), (1, 0), (1, 1), (0, 1)], (0.20, 0.19, 0.18), Y)
    xs, zs = cuts(-HALF + BORDER, HALF - BORDER, 3), cuts(BACK + BORDER, GATE - BORDER, 6)
    for a, b in zip(zs, zs[1:]):
        for c, d in zip(xs, xs[1:]):
            slab(zone, "black marble", c, a, d, b)
    frame(zone, "white marble", 0.0, LINE[0], 6, 3)
    frame(zone, "black marble", *LINE, 6, 3)
    frame(zone, "white marble", LINE[1], BORDER, 6, 3)
    kit.write({"black": kit.jpeg(stone(sys.argv[1], True), 91), "white": kit.jpeg(stone(sys.argv[2], False), 91)}, "scripts/make-embassy-marble-walk.py")


if __name__ == "__main__":
    main()
