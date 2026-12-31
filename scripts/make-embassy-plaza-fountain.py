#!/usr/bin/env python3
"""The floor of the fountain on the station square: assets/embassy-plaza-fountain.glb.

    python3 scripts/make-embassy-plaza-fountain.py [--parts FILE]   (numpy and pillow; from the repository root)

A disc of honed grey stone, level enough to walk over: a wet floor with steel
nozzles, a ring-shaped drain and a dry rim of eight slabs. The game draws the
water. --parts writes the collision boxes, the jets and the film of water,
round the model's own origin on the paving.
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
V, Y, shade, noise = kit.V, kit.Y, kit.shade, kit.noise
kit.OUT = HERE.parent / "assets" / "embassy-plaza-fountain.glb"
kit.ORIGIN = np.zeros(3)
kit.MATERIALS = {"honed stone": ("stone", 0, 0.72, None), "wet stone": ("stone", 0, 0.16, None), "nozzle steel": (None, 0.85, 0.32, None), "dark": (None, 0, 0.85, None)}

RIM, DRAIN, INNER, HUB = 2.25, (1.64, 1.72), 1.64, 0.62
TOP, FLOOR, WATER = 0.022, 0.006, 0.019
N = 192  # steps round the disc
rng = random.Random(289)

JETS = [(0.0, 0.0, 2.3), (0.36, 0.42, 1.35)]
JETS += [(0.86 * math.cos(a), 0.86 * math.sin(a), h) for a, h in zip((0.15, 1.75, 2.75, 3.95, 5.15), (0.62, 0.52, 0.78, 0.66, 0.84))]
JETS += [(1.36 * math.cos(a), 1.36 * math.sin(a), h) for a, h in ((math.tau * k / 9 + 0.35 + 0.09 * math.sin(5 * k), 0.24 + 0.09 * (k * 5 % 4) / 1.5) for k in range(9))]


def at(r, a, y):
    return V(r * math.cos(a), y, r * math.sin(a))


def cell(z, mat, r0, r1, a0, a1, y0, y1, tones, off, out=Y):
    pts = [at(r0, a0, y0), at(r1, a0, y1), at(r1, a1, y1), at(r0, a1, y0)]
    uv = [(p[0] / 1.1 + off[0], p[2] / 1.1 + off[1]) for p in pts]
    z.quad(mat, pts, uv, tones, out)


def edge(a):
    """How far the splashes keep the rim wet."""
    return 1.93 + 0.07 * math.sin(3 * a + 1) + 0.05 * math.sin(7 * a + 2) + 0.03 * math.sin(13 * a) + 0.018 * math.sin(29 * a + 1)


def disc(z, r_in, r_out, slabs, turn, y, rim):
    """A ring of slabs with thin dark joints; `rim` dries out towards its edge."""
    per = N // slabs
    joint = 0.0025
    for s in range(slabs):
        off, tone = (rng.random(), rng.random()), rng.uniform(0.93, 1.05)
        a0 = turn + math.tau * s / slabs
        for k in range(per):
            b0, b1 = a0 + math.tau / N * k, a0 + math.tau / N * (k + 1)

            def ang(b, r):
                lo, hi = a0 + joint / max(r, 0.05), a0 + math.tau / slabs - joint / max(r, 0.05)
                return min(hi, max(lo, b))

            def strip(mat, r0, r1, t0, t1):
                pts = [at(r0, ang(b0, r0), y), at(r1[0], ang(b0, r1[0]), y), at(r1[1], ang(b1, r1[1]), y), at(r0 if not isinstance(r0, tuple) else r0[1], ang(b1, r0), y)]
                uv = [(p[0] / 1.1 + off[0], p[2] / 1.1 + off[1]) for p in pts]
                z.quad(mat, pts, uv, [(t0 * tone,) * 3, (t1 * tone,) * 3, (t1 * tone,) * 3, (t0 * tone,) * 3], Y)

            if not rim:
                strip("wet stone", max(r_in, 0.001), (r_out, r_out), 0.56, 0.60)
                continue
            e0, e1 = edge(b0), edge(b1)
            strip("wet stone", r_in, (e0, e1), 0.56, 0.66)
            pts = [at(e0, ang(b0, e0), y), at(r_out, ang(b0, r_out), y), at(r_out, ang(b1, r_out), y), at(e1, ang(b1, e1), y)]
            uv = [(p[0] / 1.1 + off[0], p[2] / 1.1 + off[1]) for p in pts]
            z.quad("honed stone", pts, uv, [(0.90 * tone,) * 3, (tone,) * 3, (tone,) * 3, (0.90 * tone,) * 3], Y)


def build():
    z = kit.Zone("plaza fountain")
    # Bed under the joints and the drain.
    for k in range(N // 4):
        a, b = math.tau * 4 * k / N, math.tau * 4 * (k + 1) / N
        cell(z, "dark", 0.0005, RIM - 0.01, a, b, FLOOR - 0.004, FLOOR - 0.004, (0.10, 0.10, 0.10), (0, 0))
    disc(z, 0.0, HUB, 4, 0.4, FLOOR, False)
    disc(z, HUB + 0.004, INNER, 8, 0.2, FLOOR, False)
    disc(z, DRAIN[1], RIM - 0.006, 8, 0.6, TOP, True)
    for k in range(N):
        a, b = math.tau * k / N, math.tau * (k + 1) / N
        # The rim's eased edge down to the paving, and its step to the drain.
        for r0, y0, r1, y1, t in ((RIM - 0.006, TOP, RIM, TOP - 0.006, 1.0), (RIM, TOP - 0.006, RIM + 0.0005, -0.01, 0.8)):
            cell(z, "honed stone", r0, r1, a, b, y0, y1, (t,) * 3, (0, 0), at(1, (a + b) / 2, 0) + Y * 0.5)
        cell(z, "wet stone", DRAIN[1] - 0.001, DRAIN[1], a, b, FLOOR - 0.004, TOP, (0.4,) * 3, (0, 0), -at(1, (a + b) / 2, 0) + Y * 0.1)
    # The grate: steel bars across the slot between two flat hoops.
    y = TOP - 0.004
    for k in range(N):
        a, b = math.tau * k / N, math.tau * (k + 1) / N
        for r0, r1 in ((DRAIN[0], DRAIN[0] + 0.007), (DRAIN[1] - 0.009, DRAIN[1] - 0.002)):
            cell(z, "nozzle steel", r0, r1, a, b, y, y, (0.50, 0.50, 0.49), (0, 0))
        m = (b - a) * 0.52
        cell(z, "nozzle steel", DRAIN[0] + 0.007, DRAIN[1] - 0.009, a, a + m, y, y, (0.46, 0.46, 0.45), (0, 0))
        cell(z, "wet stone", DRAIN[0] - 0.0005, DRAIN[0], a, b, FLOOR, y, (0.45,) * 3, (0, 0), -at(1, a, 0) + Y * 0.1)
    for x, w, h in JETS:
        r = 0.030 + 0.012 * min(1, h)
        z.lathe("nozzle steel", [(r + 0.022, FLOOR), (r + 0.022, FLOOR + 0.007), (r + 0.018, FLOOR + 0.010), (r, FLOOR + 0.010), (r, FLOOR)], V(x, 0, w), (0.55, 0.55, 0.54), 28)
        z.lathe("dark", [(r, FLOOR + 0.002), (0.0, FLOOR + 0.002)], V(x, 0, w), (0.05, 0.05, 0.05), 20)


def stone(n=1024):
    """Honed basalt: even grey, fine crystals, faint clouds and a few pores."""
    r = np.random.default_rng(12)
    cloud = 0.5 * noise(n, n, 4, 4, 1) + 0.3 * noise(n, n, 13, 13, 2) + 0.2 * noise(n, n, 41, 41, 3)
    grain = 0.6 * noise(n, n, 330, 330, 4) + 0.4 * r.random((n, n))
    pore = np.clip(noise(n, n, 120, 120, 5) * noise(n, n, 47, 47, 6) - 0.62, 0, 1)
    v = 0.475 + 0.075 * (cloud - 0.5) + 0.12 * (grain - 0.5) - 0.8 * pore
    c = v[..., None] * np.array([0.965, 1.0, 1.0])
    return Image.fromarray((np.clip(c, 0, 1) * 255).astype("u1"), "RGB")


def parts():
    boxes = []
    for r, y, n in ((RIM, TOP, 6),):
        for k in range(n):
            a = math.pi * k / n
            boxes.append({"name": "stone", "pos": [0, y / 2, 0], "size": [round(2 * r * math.cos(math.pi / 2 / n) ** 0.5, 4), y, round(2 * r * math.tan(math.pi / 2 / n), 4)],
                          "rot": [0.0, round(math.sin(a / 2), 6), 0.0, round(math.cos(a / 2), 6)], "color": 0x767B7B, "collision_only": True})
    return {"solids": boxes, "surface": [0, WATER, 0], "size": [2 * INNER - 0.01] * 2,
            "plumes": [{"pos": [round(x, 3), WATER, round(z, 3)], "height": round(h, 2)} for x, z, h in JETS]}


def main():
    build()
    kit.write({"stone": kit.jpeg(stone(), 90)}, "scripts/make-embassy-plaza-fountain.py")
    if "--parts" in sys.argv:
        Path(sys.argv[sys.argv.index("--parts") + 1]).write_text(json.dumps(parts()))


if __name__ == "__main__":
    main()
