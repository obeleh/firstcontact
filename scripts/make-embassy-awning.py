#!/usr/bin/env python3
"""The canvas awning over Folio's windows: assets/embassy-folio-awning.glb.

    python3 scripts/make-embassy-awning.py   (numpy and pillow; from the repository root)

Ten lengths of mustard canvas hang between iron ribs. The cloth sags, creases
where it is laced to the ribs, rolls over the front bar and ends in a loose
scalloped valance. It shares the mesh and glTF helpers of
make-embassy-bookstore.py; the model's origin is AT on the map.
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
V, noise, shade = kit.V, kit.noise, kit.shade
AT = (21.0, 0.0, 8.0)
kit.OUT = HERE.parent / "assets" / "embassy-folio-awning.glb"
kit.ORIGIN = np.array(AT)
kit.MATERIALS = {"canvas": ("canvas", 0, 0.94, None), "iron": (None, 0.5, 0.5, None)}
rng = random.Random(1871)

X0, X1, PANELS = 12.5, 29.5, 10
WALL, BAR = (3.04, 8.715), (2.63, 6.98)  # (y, z) of the rail on the wall and of the front bar
SCALLOP, DROP = 0.34, 0.17
WIDE = (X1 - X0) / PANELS
DYE, IRON = (0.78, 0.585, 0.20), (0.115, 0.12, 0.125)
CLOTH = 0.45  # metres of cloth in one repeat of the texture


def canvas(n=1024):
    """Plain-woven cotton duck: threads over and under, slubs, and dye that took unevenly."""
    y, x = np.mgrid[0:n, 0:n]
    k = 128  # threads each way
    a, b = x * k / n, y * k / n
    over = (np.floor(a) + np.floor(b)) % 2
    warp, weft = np.sin(np.pi * (a % 1)) ** 0.6, np.sin(np.pi * (b % 1)) ** 0.6
    yarn = np.where(over > 0, warp, weft)
    r = np.random.default_rng(4)
    lines, rows = r.normal(0, 1, k)[np.floor(a).astype(int)], r.normal(0, 1, k)[np.floor(b).astype(int)]
    slub = np.where(over > 0, lines * noise(n, n, 6, 40, 1), rows * noise(n, n, 40, 6, 2))
    c = 0.70 + 0.24 * yarn + 0.075 * slub + 0.08 * (noise(n, n, 7, 7, 3) - 0.5)
    c = np.clip(c, 0, 1)[..., None] * np.array([1.0, 0.985, 0.955])
    return Image.fromarray((np.clip(c, 0, 1) * 255).astype("u1"), "RGB")


WAVES = [[(rng.uniform(9, 17), rng.uniform(0, 6.3), rng.uniform(0.6, 1.1)) for _ in range(3)] for _ in range(PANELS + 1)]
DEEP = [rng.uniform(0.042, 0.066) for _ in range(PANELS)]


def top(x, v):
    """A point of the cloth: v runs from the wall (0) to the bar (1)."""
    f = min(max((x - X0) / WIDE, 0), PANELS)
    i = min(int(f), PANELS - 1)
    s = f - i
    y, z = WALL[0] + (BAR[0] - WALL[0]) * v, WALL[1] + (BAR[1] - WALL[1]) * v
    y -= DEEP[i] * math.sin(math.pi * v ** 0.85) * (4 * s * (1 - s)) ** 0.8
    for rib, d in ((i, s * WIDE), (i + 1, (1 - s) * WIDE)):  # creases run out from the lacing
        for n, p, h in WAVES[rib]:
            y += 0.0042 * h * math.exp(-d / 0.24) * min(1, d / 0.03) * math.sin(n * (v + 0.35 * d) * 2 + p) * math.sin(math.pi * v)
    y -= 0.004 * math.sin(x * 21 + 2 * math.sin(v * 5 + i)) * v * v * min(1, 9 * s, 9 * (1 - s))  # and up from the bar
    return V(x, y, z)


def valance(x, t):
    """The hanging edge: t runs from the bar (0) to the scallops (1)."""
    long = DROP + 0.055 * abs(math.sin(math.pi * (x - X0) / SCALLOP))
    a = min(1.0, t / 0.18) * math.pi / 2  # over the bar first
    y, z = BAR[0] - 0.024 * (1 - math.cos(a)), BAR[1] - 0.026 * math.sin(a)
    hang = max(0.0, t - 0.18) / 0.82
    z += hang * (0.016 * math.sin(math.tau * (x - X0) / SCALLOP * 0.5 + 1.1 * math.sin(x * 1.3)) + 0.007 * math.sin(x * 23.0 + 2 * hang)) - 0.006 * hang
    return V(x, y - long * hang, z)


def tone(x, v, hang):
    """Bleached where the sun falls, darker with rain and dust at the seams and the bar."""
    f = (x - X0) / WIDE
    seam = min(f % 1, 1 - f % 1)
    streak = 0.5 + 0.5 * math.sin(x * 5.3 + 1.7 * math.sin(x * 2.1))
    c = 1.03 - 0.10 * math.exp(-seam / 0.05) - 0.07 * v ** 6 - 0.05 * streak * v - (0.10 * hang if hang else 0)
    pale = 0.16 * math.sin(math.pi * v) * (0.6 + 0.4 * streak)
    return tuple(min(1, (a * (1 - pale) + b * pale) * c) for a, b in zip(DYE, (0.93, 0.84, 0.60)))


def sheet(z, x0, x1):
    across = round((x1 - x0) / WIDE * 40)
    vs = [k / 18 for k in range(19)]
    ts = [0.06, 0.12, 0.18, 0.32, 0.5, 0.7, 0.86, 1.0]
    rows = [(lambda x, v=v: top(x, v), v, 0) for v in vs] + [(lambda x, t=t: valance(x, t), 1, t) for t in ts]
    long = np.cumsum([0] + [np.linalg.norm(b[0](x0) - a[0](x0)) for a, b in zip(rows, rows[1:])])
    xs = [x0 + (x1 - x0) * i / across for i in range(across + 1)]
    grid = np.array([[f(x) for x in xs] for f, _, _ in rows])
    e = 1e-3
    side = np.array([[f(min(x + e, X1)) - f(max(x - e, X0)) for x in xs] for f, _, _ in rows])
    down = np.gradient(grid, axis=0)
    nrm = np.cross(side, down)
    nrm /= np.linalg.norm(nrm, axis=2, keepdims=True)
    if nrm[4, 4][1] < 0:
        nrm = -nrm
    n = across + 1
    uv = [(x / CLOTH, d / CLOTH) for d in long for x in xs]
    col = [tone(x, v, h) for _, v, h in rows for x in xs]
    tris = []
    for j in range(len(rows) - 1):
        for i in range(across):
            a, b, c, d = j * n + i, j * n + i + 1, (j + 1) * n + i + 1, (j + 1) * n + i
            tris += [(a, b, c), (a, c, d)]
    p, m = grid.reshape(-1, 3), nrm.reshape(-1, 3)
    a, b, c = tris[0]
    if np.cross(p[b] - p[a], p[c] - p[a]) @ m[a] < 0:
        tris = [(a, c, b) for a, b, c in tris]
    z.mesh("canvas", p, m, uv, col, tris)
    # Underneath the light comes through the cloth, warm and even.
    under = [tuple(min(1, q * 1.04) for q in c) for c in col]
    z.mesh("canvas", p - m * 0.003, -m, uv, under, [(a, c, b) for a, b, c in tris])
    # Tape sewn round the scallops.
    edge = [valance(x, 1.0) for x in xs]
    z.tube("canvas", edge, 0.0065, shade(DYE, 0.62), 6)


def seam(z, x):
    """The hem where two lengths meet: a doubled strip and two rows of stitches."""
    x = min(max(x, X0 + 0.02), X1 - 0.02)
    vs = [k / 24 for k in range(25)]
    up = V(0, 0.0045, -0.001)
    for a, b in zip(vs, vs[1:]):
        q = [top(x + s * 0.02, v) + up for s, v in ((-1, a), (1, a), (1, b), (-1, b))]
        z.quad("canvas", q, [(0, a * 4), (0.09, a * 4), (0.09, b * 4), (0, b * 4)], shade(DYE, 0.86), V(0, 1, 0))
    long = 1.78
    for s in (-1, 1):
        for k in range(int(long / 0.022)):
            v = (k + 0.5) * 0.022 / long
            c = top(x + s * 0.015, v) + up + V(0, 0.0008, 0)
            d = (top(x, min(1, v + 0.003)) - top(x, v)) / 0.003 * 0.006 / long
            z.quad("canvas", [c - d + V(-0.0011, 0, 0), c - d + V(0.0011, 0, 0), c + d + V(0.0011, 0, 0), c + d + V(-0.0011, 0, 0)], [(0, 0)] * 4, (0.93, 0.86, 0.66), V(0, 1, 0))


def frame(z, x0, x1, ribs):
    z.tube("iron", [V(x0, BAR[0] - 0.026, BAR[1]), V(x1, BAR[0] - 0.026, BAR[1])], 0.019, IRON, 12)
    z.box("iron", ((x0 + x1) / 2, WALL[0] - 0.005, WALL[1] + 0.006), (x1 - x0, 0.055, 0.03), IRON)
    for k in ribs:
        x = min(max(X0 + k * WIDE, X0 + 0.03), X1 - 0.03)
        line = lambda v: V(x, WALL[0] + (BAR[0] - WALL[0]) * v - 0.022, WALL[1] + (BAR[1] - WALL[1]) * v)  # noqa: B023,E731
        z.tube("iron", [line(0), line(1)], 0.0115, IRON, 8)
        if k % 2 == 0:  # a stay down to a plate on the wall
            foot = V(x, 2.50, 8.785)
            z.tube("iron", [foot, line(0.62)], 0.0085, IRON, 8)
            z.box("iron", (x, 2.50, 8.793), (0.05, 0.12, 0.012), IRON)


def main():
    half = PANELS // 2
    for k in range(2):
        z = kit.Zone(f"awning {k}")
        a, b = X0 + k * half * WIDE, X0 + (k + 1) * half * WIDE
        sheet(z, a, b)
        ribs = range(k * half + k, (k + 1) * half + 1)
        for i in ribs:
            seam(z, X0 + i * WIDE)
        frame(z, a, b, ribs)
    kit.write({"canvas": kit.jpeg(canvas(), 90)}, "scripts/make-embassy-awning.py")


if __name__ == "__main__":
    main()
