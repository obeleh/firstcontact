#!/usr/bin/env python3
"""Both mouths of the distillery's passage: assets/embassy-distillery-thresholds.glb.

    python3 scripts/make-embassy-distillery-thresholds.py   (numpy and pillow; from the repository root)

In map coordinates. The tiled floor ends at a worn doorstep of stone slabs.
Beyond it rows of granite setts run to the kerb of the street on one side; on
the other they sink into the cobbles, with grit that thins out over them. It shares the mesh
and glTF helpers of make-embassy-bookstore.py.
"""

import importlib.util
import math
import random
import io
from pathlib import Path

import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("bookstore", HERE / "make-embassy-bookstore.py")
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)
V, Y, Zone, shade, WHITE = kit.V, kit.Y, kit.Zone, kit.shade, kit.WHITE
kit.ORIGIN = np.zeros(3)
kit.OUT = HERE.parent / "assets" / "embassy-distillery-thresholds.glb"
kit.MATERIALS = {"stone": ("stone", 0, 0.86, None), "grit": ("grit", 0, 0.96, None, True)}
rng = random.Random(1868)
Z0, Z1 = -27.0, -23.0
TILE = 0.015  # the hall's floor
REACH = 1.7   # metres of grit


def grain():
    n = kit.noise
    t = 0.4 * n(512, 512, 8, 8, 1) + 0.3 * n(512, 512, 50, 50, 2) + 0.3 * n(512, 512, 210, 210, 3)
    img = 0.84 + 0.42 * (t - 0.5) - np.clip(n(512, 512, 140, 140, 4) - 0.8, 0, 1) * 1.2
    return Image.fromarray((np.clip(img[..., None] * np.array([1.0, 0.985, 0.96]), 0, 1) * 255).astype("u1"))


def grit(seed):
    """Sandy dirt, solid under the setts and breaking up into crumbs outwards.
    Left to right is from the doorstep out; top to bottom is along the mouth."""
    w, h = 512, 1024
    n = kit.noise
    broad = n(w, h, 5, 12, seed) * 0.55 + n(w, h, 16, 40, seed + 1) * 0.45
    fine = n(w, h, 128, 256, seed + 2) * 0.5 + n(w, h, 250, 500, seed + 3) * 0.5
    x = np.linspace(0, REACH, w)[None, :]
    y = np.linspace(0, 1, h)[:, None]
    cover = 1 - np.clip((x - 0.62) / 0.95, 0, 1)          # out over the road
    cover = cover * np.clip(x / 0.30, 0, 1)                 # thin over the slabs
    cover = cover * np.clip(np.minimum(y, 1 - y) / 0.10, 0, 1) ** 0.5
    a = np.clip((cover * 1.5 + broad * 0.9 + fine * 0.55 - 1.32) * 2.4, 0, 1) * np.clip(cover * 3, 0, 1)
    solid = np.clip((x - 0.36) / 0.06, 0, 1) * np.clip((0.86 - x) / 0.10, 0, 1) * np.clip(np.minimum(y, 1 - y) / 0.012, 0, 1)
    a = np.maximum(a * 0.86, solid * 0.96)
    c = np.array([0.33, 0.29, 0.235]) * (0.62 + 0.62 * fine + 0.18 * broad)[..., None]
    rgba = np.concatenate([np.clip(c, 0, 1), a[..., None]], 2)
    return Image.fromarray((rgba * 255).astype("u1"), "RGBA")


def slab(z, x0, z0, x1, z1, top, col, bevel=0.007, wear=0.0, turn=0.0):
    """A stone with a softened edge; `wear` dishes its middle, as feet do."""
    c, h = V((x0 + x1) / 2, 0, (z0 + z1) / 2), V((x1 - x0) / 2, 0, (z1 - z0) / 2)
    R = kit.rot(turn)
    s = (rng.random(), rng.random())
    n = 5 if wear else 2
    pts, uv, cols = {}, {}, {}
    ticks = [-1, -1, *np.linspace(-1, 1, n)[1:-1], 1, 1]
    m = len(ticks)
    for i, u in enumerate(ticks):
        for j, v in enumerate(ticks):
            edge = i in (0, m - 1) or j in (0, m - 1)
            px = u * (h[0] - (0 if i in (0, m - 1) else bevel))
            pz = v * (h[2] - (0 if j in (0, m - 1) else bevel))
            y = top - bevel if edge else top - wear * (1 - u * u) * (1 - v ** 4)
            pts[i, j] = c + R @ V(px, y, pz)
            uv[i, j] = ((px + c[0]) * 1.5 + s[0], (pz + c[2]) * 1.5 + s[1])
            cols[i, j] = shade(col, 0.72 if edge else 1.0)
    for i in range(m - 1):
        for j in range(m - 1):
            q = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)]
            z.quad("stone", [pts[k] for k in q], [uv[k] for k in q], [cols[k] for k in q], Y)
    ring = [(i, 0) for i in range(m)] + [(m - 1, j) for j in range(1, m)] + [(i, m - 1) for i in range(m - 2, -1, -1)] + [(0, j) for j in range(m - 2, 0, -1)]
    for a, b in zip(ring, ring[1:] + ring[:1]):
        p, q = pts[a], pts[b]
        if np.linalg.norm(p - q) > 1e-6:
            down = V(0, -0.03, 0)
            z.quad("stone", [p, q, q + down, p + down], [uv[a], uv[b], uv[b], uv[a]], shade(col, 0.5), (p + q) / 2 - c)


def mouth(name, tile_edge, out, rows, reach):
    """`out` is the way outside along x. A kerb ends the west mouth after three
    `rows` of setts, so its grit has a shorter `reach`."""
    road = 0.0
    z = Zone(name)
    x = lambda d: tile_edge + out * d
    span = lambda a, b: (min(x(a), x(b)), max(x(a), x(b)))
    # Doorstep: four long slabs, the middle ones hollowed by barrels and boots.
    cuts = [Z0 + 0.004, -25.98, -24.90, -23.94, Z1 - 0.004]
    for k, (a, b) in enumerate(zip(cuts, cuts[1:])):
        lo, hi = span(0.002, 0.372)
        slab(z, lo, a + 0.003, hi, b - 0.003, TILE + 0.010, shade((0.50, 0.485, 0.45), rng.uniform(0.94, 1.06)), 0.008, 0.007 if k in (1, 2) else 0.003)
    # Setts: tight and level by the step, then smaller, looser and sunk.
    d = 0.385
    for row, (deep, gap, top) in enumerate(((0.135, 0.010, 0.020), (0.125, 0.013, 0.016), (0.115, 0.018, 0.012), (0.105, 0.026, 0.008))[:rows]):
        v = Z0 + 0.004 + rng.uniform(-0.04, 0)
        while v < Z1 - 0.03:
            w = rng.uniform(0.10, 0.19)
            a, b = max(v, Z0 + 0.004), min(v + w, Z1 - 0.004)
            v += w + gap
            if b - a < 0.05 or (row == 3 and rng.random() < 0.42) or (row == 2 and rng.random() < 0.08):
                continue
            j = 0.004 + 0.007 * row
            lo, hi = span(d + rng.uniform(0, j), d + deep + rng.uniform(-j, j))
            tone = rng.choice(((0.42, 0.40, 0.375), (0.47, 0.435, 0.385), (0.37, 0.36, 0.35), (0.45, 0.40, 0.35)))
            slab(z, lo, a, hi, b, road + top + rng.uniform(-0.002, 0.002), shade(tone, rng.uniform(0.9, 1.1)), 0.013, 0.0, rng.uniform(-0.03, 0.03) * row)
        d += deep + gap
    # Grit over the tiles' edge and the step, then out over the road.
    z = Zone(name + " grit")
    a0, a1 = Z0 - 0.0, Z1 + 0.0
    pad = 0.30
    inside = 0.38
    s = 0.0 if out < 0 else 0.5
    for d0, d1, y, e0, e1 in ((0.38, reach, road + 0.0045, a0, a1),):
        n = 8
        for i in range(n):
            p, q = d0 + (d1 - d0) * i / n, d0 + (d1 - d0) * (i + 1) / n
            f = lambda t: (t / REACH / 2 * 0.996 + s + 0.001)
            z.quad("grit", [V(x(p), y, e0), V(x(q), y, e0), V(x(q), y, e1), V(x(p), y, e1)], [(f(p), 0.002), (f(q), 0.002), (f(q), 0.998), (f(p), 0.998)], WHITE, Y)


def main():
    mouth("west mouth", -39.6, -1, 3, 0.82)
    mouth("east mouth", -30.4, 1, 4, REACH)
    both = Image.new("RGBA", (1024, 1024))
    both.paste(grit(60), (0, 0))
    both.paste(grit(80), (512, 0))
    raw = io.BytesIO()
    both.save(raw, "PNG", optimize=True)
    kit.write({"stone": kit.jpeg(grain()), "grit": raw.getvalue()}, "scripts/make-embassy-distillery-thresholds.py")


if __name__ == "__main__":
    main()
