#!/usr/bin/env python3
"""The slim spruce in the planter by Joe's garage: assets/embassy-conifer.glb.

    python3 scripts/make-embassy-conifer.py   (numpy and pillow; from the repository root)

It stands at its own origin, on the soil. Every branch, twig and needle is
modelled. The tree grows close to a wall, so nothing reaches further than
RADIUS from the trunk. It shares the glTF helpers of make-embassy-bookstore.py.
"""

import importlib.util
import math
import random
from pathlib import Path

import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("bookstore", HERE / "make-embassy-bookstore.py")
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)
V, Y, Zone, shade = kit.V, kit.Y, kit.Zone, kit.shade
kit.ORIGIN = np.zeros(3)
kit.OUT = HERE.parent / "assets" / "embassy-conifer.glb"
kit.MATERIALS = {"bark": ("bark", 0, 0.93, None), "leaf": ("leaf", 0, 0.82, None)}
rng = random.Random(1887)
HEIGHT, RADIUS = 3.9, 0.57
LOW = 0.16  # the lowest branches, above the soil


def unit(v):
    return v / (np.linalg.norm(v) or 1)


def reach(y):
    """How far the branches spread at a height: a narrow, slightly full cone."""
    t = (y - LOW) / (HEIGHT - LOW)
    return (RADIUS - 0.05) * (1 - t) ** 0.82 * min(1, 0.80 + t * 2.2) + 0.03


class Needles:
    def __init__(self):
        self.pts, self.nrm, self.uv, self.col = [], [], [], []

    def spray(self, a, b, size, tone):
        """Needles all round a twig from a to b, leaning towards its tip."""
        axis = b - a
        length = np.linalg.norm(axis)
        axis = axis / length
        side = unit(np.cross(axis, V(0.3, 1, 0.2)))
        up = np.cross(side, axis)
        n = max(5, int(length / 0.0075))
        turn = rng.random() * 6.28
        for i in range(n + 3):
            f = min(1.0, (i + 0.5) / n)
            turn += 2.4
            out = side * math.cos(turn) + up * math.sin(turn) * 0.85
            tip = i >= n
            way = unit(axis * (1.6 if tip else 0.75) + out * (0.5 if tip else 1.0) + V(0, 0.12, 0))
            root = a + axis * length * f
            s = size * rng.uniform(0.8, 1.15) * (1 - 0.25 * f)
            wide = unit(np.cross(way, out if not tip else side)) * s * 0.21
            end = root + way * s
            r = math.hypot(end[0], end[2])
            if r > RADIUS:
                end[0] *= RADIUS / r
                end[2] *= RADIUS / r
            # Shaded as one full tree rather than as thousands of blades.
            round_ = unit(V(root[0], 0.22, root[2]) * 1.0 + out * 0.10 + way * 0.10)
            depth = min(1.0, math.hypot(root[0], root[2]) / max(reach(root[1]), 0.05))
            k = tone * (0.55 + 0.45 * depth ** 1.3)
            low = shade((0.25, 0.36, 0.17), k)
            high = shade((0.44, 0.57, 0.27), k * rng.uniform(0.92, 1.1))
            u = rng.random()
            self.pts += [root - wide, root + wide, end]
            self.nrm += [round_] * 3
            self.uv += [(u, 0), (u + 0.02, 0), (u + 0.01, 0.1)]
            self.col += [low, low, high]


def branch(wood, green, y, yaw, size):
    out = V(math.cos(yaw), 0, math.sin(yaw))
    across = V(-out[2], 0, out[0])
    t = (y - LOW) / (HEIGHT - LOW)
    length = reach(y) * size
    # Low boughs sag and lift again at the tip; high ones point upwards.
    rise = -0.30 + 1.15 * t
    at = lambda f: V(0, y, 0) + out * length * f + Y * length * (rise * f + 0.24 * f * f) + across * length * 0.05 * math.sin(3 * f + yaw)
    wood.tube("bark", [at(f) for f in (0, 0.35, 0.7, 0.95)], [0.012 * (1 - 0.5 * t), 0.008, 0.005, 0.002], (0.27, 0.21, 0.16), 4, False)
    tone = rng.uniform(0.88, 1.12)
    green.spray(at(0.40), at(1.0), 0.050, tone)
    n = max(2, int(length / 0.050))
    for i in range(n):
        f = 0.24 + 0.68 * (i + 0.5) / n
        for s in (-1, 1):
            root = at(f + rng.uniform(-0.02, 0.02))
            span = length * (0.50 - 0.34 * f) * rng.uniform(0.85, 1.15) + 0.022
            way = unit(out * 0.82 + across * s * 0.85 + Y * rng.uniform(-0.12, 0.16))
            green.spray(root, root + way * span, 0.047, tone * rng.uniform(0.92, 1.08))


def bark():
    n = kit.noise
    t = 0.55 * n(256, 256, 24, 6, 1) + 0.45 * n(256, 256, 90, 40, 2)
    return Image.fromarray((np.clip((0.62 + 0.62 * (t - 0.4))[..., None] * np.array([1, 0.96, 0.9]), 0, 1) * 255).astype("u1"))


def leaf():
    t = kit.noise(128, 128, 30, 30, 5)
    return Image.fromarray((np.clip((0.90 + 0.2 * (t - 0.5))[..., None] * np.ones(3), 0, 1) * 255).astype("u1"))


def main():
    z = Zone("spruce")
    lean = lambda y: V(0.012 * math.sin(y * 1.3), y, 0.010 * math.sin(y * 1.7 + 1))
    ys = np.linspace(-0.05, HEIGHT - 0.12, 14)
    z.tube("bark", [lean(y) for y in ys], [0.052 * (1 - (y / HEIGHT)) ** 0.9 + 0.004 + 0.02 * max(0, 0.08 - y) for y in ys], (0.36, 0.29, 0.225), 9)
    green = Needles()
    y, yaw = LOW, 0.0
    while y < HEIGHT - 0.16:
        t = (y - LOW) / (HEIGHT - LOW)
        yaw += 2.39996 + rng.uniform(-0.2, 0.2)
        branch(z, green, y + rng.uniform(-0.012, 0.012), yaw, rng.uniform(0.86, 1.04))
        y += 0.0165 + 0.012 * t
    top = lean(HEIGHT - 0.2)
    green.spray(top, V(top[0], HEIGHT - 0.03, top[2]), 0.034, 1.08)
    count = len(green.pts)
    z.mesh("leaf", green.pts, green.nrm, green.uv, green.col, [(i, i + 1, i + 2) for i in range(0, count, 3)])
    far = max(math.hypot(p[0], p[2]) for p in green.pts)
    assert far <= RADIUS + 1e-6, far
    print("needles", count // 3, "reach", round(far, 3), "top", round(max(p[1] for p in green.pts), 2))
    kit.write({"bark": kit.jpeg(bark()), "leaf": kit.jpeg(leaf())}, "scripts/make-embassy-conifer.py")


if __name__ == "__main__":
    main()
