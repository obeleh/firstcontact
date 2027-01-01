#!/usr/bin/env python3
"""Draws assets/embassy-distillery-hall.glb: the bond's fermenting hall.

    python3 scripts/make-distillery-hall.py [--solids FILE]

Needs numpy and Pillow; run it from the repository root. It shares its casks,
crates and materials with scripts/make-distillery.py, and the copper still and
its finishes are in scripts/distillery_still.py. Two oak washbacks stand beside the
east wall. The steel gantry their lids are worked from is reached by a stair
by the doors, and passes the open loading gate over the alley. Casks lie
racked along the west wall with a copper pot still between them, and the
filling corner is at the far end.
From the gantry the store loft runs on to the back wall: malt, casks and
cases come in by the hoist outside the gate and are trolleyed along to it.
`--solids` writes the collision boxes in map coordinates.
"""

import importlib.util
import json
import math
import random
import sys
from pathlib import Path

spec = importlib.util.spec_from_file_location("distillery", Path(__file__).with_name("make-distillery.py"))
d = importlib.util.module_from_spec(spec)
spec.loader.exec_module(d)
sys.path.insert(0, str(Path(__file__).parent))
import distillery_still as copper  # noqa: E402

ORIGIN = (-35.0, 0.0, -37.5)
FLOOR = 0.02
WALL_E, WALL_W, WALL_N, WALL_S = -30.4, -39.6, -47.6, -27.4
DECK = 4.18  # the open gate's sill is at 4.8, so a standing player shows from the thigh up
DECK_X = (-32.4, WALL_E)
DECK_Z = (-41.3, -34.1)
STAIR_X = (-31.75, -30.46)
RISERS, GOING = 22, 0.26
RISE = DECK / RISERS
WASHBACKS = (-36.15, -39.35)
VAT_X, VAT_R, VAT_TOP = -33.77, 1.2, 4.25
IRON = (0.95, 1.0, 1.0)
STILL = 0.8  # the pot still's scale
rng = random.Random(4807)
solids, nodes = [], []


def W(x, y, z):
    return (x - ORIGIN[0], y - ORIGIN[1], z - ORIGIN[2])


def place(part, at, r=(0, 0, 0, 1)):
    nodes.append((part.name, part, W(*at), r))


def turn(a):
    return (0, math.sin(a / 2), 0, math.cos(a / 2))


def solid(lo, hi, name, rot=(0, 0, 0, 1)):
    solids.append({"pos": [round((a + b) / 2, 4) for a, b in zip(lo, hi)], "size": [round(b - a, 4) for a, b in zip(lo, hi)],
                   "rot": [round(v, 6) for v in rot], "name": name})


def drum(x, z, r, y0, y1, name):
    """A round shell as three crossed boxes."""
    h = 0.735 * r
    for a in (0, math.pi / 6, math.pi / 3):
        solid((x - h, y0, z - h), (x + h, y1, z + h), name, turn(a))


def bar(part, mat, a, b, w, h, color=IRON, up=(0, 1, 0), uv=0.7, chamfer=0.0):
    """A straight member from a to b in map coordinates; its grain runs along it."""
    a, b = W(*a), W(*b)
    y = d.norm(d.sub(b, a))
    x = d.norm(d.cross(y, up)) if abs(d.dot(y, up)) < 0.99 else (1, 0, 0)
    z = d.cross(x, y)
    m = tuple((x[i], y[i], z[i]) for i in range(3))
    if d.apply(m, (0, 1, 0)) != y:
        m = (x, y, z)
    d.box(part, mat, d.mul(d.add(a, b), 0.5), (w, math.dist(a, b), h), m, d.const(color), uv)


def channel(part, a, b, depth, width, up=(0, 1, 0)):
    """An I-section: two flanges and a web."""
    n = d.norm(d.sub(b, a))
    side = d.norm(d.cross(n, up))
    top = d.cross(side, n)
    bar(part, "iron", a, b, 0.012, depth - 0.016, up=up)
    for s in (-1, 1):
        o = d.mul(top, s * (depth / 2 - 0.006))
        bar(part, "iron", d.add(a, o), d.add(b, o), width, 0.012, up=up)


def bolts(part, at, axis, spread, r=0.014):
    for u, v in spread:
        c = d.add(W(*at), (u, 0, v) if axis == "y" else (0, u, v) if axis == "x" else (u, v, 0))
        m = d.IDENT if axis == "y" else d.rot_z(-math.pi / 2) if axis == "x" else d.rot_x(math.pi / 2)
        d.cylinder(part, "iron", r, -0.002, 0.012, 6, m, c, color=d.const((0.8, 0.8, 0.8)))


def washback(name):
    """A fermenting vat of upright staves, drawn in by iron hoops."""
    part = d.Part(name)
    y0, y1, staves = 0.30, VAT_TOP - 0.05, 52
    pr = part.p("oak")

    def radius(y):
        return VAT_R - 0.09 * (y - y0) / (y1 - y0)

    for k in range(staves):
        a0, a1 = (2 * math.pi * (k + e) / staves for e in (0.0, 1.0))
        g = 0.006 / VAT_R
        tone = d.jitter((0.74, 0.55, 0.38), 0.16)
        wet = tuple(c * 0.62 for c in tone)
        u0 = rng.random()
        ys = [y0, y0 + 0.5, 1.6, 3.0, y1]
        cols = [wet, tuple(c * 0.86 for c in tone), tone, tone, tuple(c * 0.8 for c in tone)]
        # The stave's face, then the dark joint beside it.
        for b0, b1, inset, dark in ((a0 + g, a1 - g, 0.0, 1.0), (a1 - 3 * g, a1 + 3 * g, 0.004, 0.3)):
            rows = []
            for y, c in zip(ys, cols):
                r = radius(y) - inset
                c = tuple(q * dark for q in c)
                rows.append([pr.vert((r * math.cos(t), y, -r * math.sin(t)), (math.cos(t), 0.02, -math.sin(t)),
                                     (u0 + (t - b0) * r * 1.1, y * 0.55), c) for t in (b0, b1)])
            for lo, hi in zip(rows, rows[1:]):
                pr.tri(lo[0], lo[1], hi[1])
                pr.tri(lo[0], hi[1], hi[0])
    # Hoops, closer together where the weight is.
    for y in (0.42, 0.74, 1.12, 1.62, 2.24, 2.96, 3.74):
        r = radius(y) + 0.001
        d.lathe(part, "iron", [(r, y - 0.034), (r + 0.007, y - 0.034), (r + 0.007, y + 0.034), (r, y + 0.034)], 80)
        a = 0.4 + y * 0.35
        m = d.rot_y(a)
        d.box(part, "iron", d.apply(m, (r + 0.02, y, 0)), (0.036, 0.05, 0.12), m)
        d.tube(part, "iron", [d.apply(m, (r + 0.022, y, s * 0.16)) for s in (-1, 1)], 0.011, 8)
    # Lid boards with a hinged hatch over the gantry side.
    rt = radius(y1) + 0.03
    n = 15
    for k in range(n):
        x0, x1 = (-rt + 2 * rt * (k + e) / n for e in (0.0, 1.0))
        x = (x0 + x1) / 2
        half = math.sqrt(max(0.02, rt * rt - x * x))
        d.box(part, "oak", (x, VAT_TOP - 0.025, 0), (x1 - x0 - 0.006, 0.05, 2 * half), color=d.const(d.jitter((0.7, 0.54, 0.39), 0.12)), uv=0.7)
    d.box(part, "oak", (0.62, VAT_TOP + 0.02, 0), (0.62, 0.04, 0.66), color=d.const((0.56, 0.42, 0.3)), uv=0.8)
    for z in (-0.22, 0.22):
        d.box(part, "iron", (0.55, VAT_TOP + 0.045, z), (0.62, 0.008, 0.045))
    d.tube(part, "iron", d.arc((0.84, VAT_TOP + 0.04, 0), 0.06, 0, math.pi, 8, ((0, 0, 1), (0, 1, 0))), 0.009, 8)
    for s in (-1, 1):
        d.box(part, "oak", (0, VAT_TOP + 0.03, s * 0.62), (1.7, 0.06, 0.09), color=d.const((0.5, 0.37, 0.26)), uv=0.7)
    # Bearers on brick-sized stone pads, then the outlet cock and thermometer.
    for x in (-0.75, 0.0, 0.75):
        L = 2 * math.sqrt(VAT_R ** 2 - x * x) - 0.1
        d.box(part, "oak", (x, 0.21, 0), (0.18, 0.2, L), color=d.const((0.42, 0.31, 0.22)), uv=0.6)
        for z in (-L / 2 + 0.2, L / 2 - 0.2):
            d.box(part, "stone", (x, 0.06, z), (0.32, 0.1, 0.32), color=d.const((0.55, 0.53, 0.49)))
    r = radius(0.62)
    d.tube(part, "brass", [(-r + 0.03, 0.58, 0), (-r - 0.16, 0.58, 0), (-r - 0.2, 0.54, 0), (-r - 0.2, 0.42, 0)], 0.036, 14)
    d.cylinder(part, "brass", 0.06, 0.04, 0.07, 18, d.rot_z(math.pi / 2), (-r + 0.04, 0.58, 0))
    d.cylinder(part, "brass", 0.018, 0.6, 0.7, 10, t=(-r - 0.12, 0, 0))
    d.box(part, "brass", (-r - 0.12, 0.7, 0), (0.024, 0.018, 0.17))
    r = radius(1.9)
    d.box(part, "brass", (-r - 0.012, 1.9, 0), (0.024, 0.34, 0.07))
    d.box(part, "paint", (-r - 0.026, 1.92, 0), (0.004, 0.25, 0.042), color=d.const((0.93, 0.92, 0.86)))
    d.box(part, "paint", (-r - 0.029, 1.88, 0), (0.004, 0.15, 0.007), color=d.const((0.6, 0.1, 0.08)))
    return part


def gantry(name):
    part = d.Part(name)
    x0, x1 = DECK_X
    z0, z1 = DECK_Z
    under = DECK - 0.045
    # Boards across the joists, worn paler down the middle.
    z = z1
    while z > z0 + 0.01:
        w = min(rng.choice((0.16, 0.18, 0.2)), z - z0)
        c = d.jitter((0.66, 0.52, 0.38), 0.13)
        bar(part, "oak", (x0 + rng.uniform(0, 0.012), DECK - 0.0225, z - w / 2), (x1, DECK - 0.0225, z - w / 2), w - 0.006, 0.045, c)
        z -= w
    solid((x0, DECK - 0.17, z0), (x1, DECK, z1), "wood")
    # Edge beams, joists, posts on base plates, brackets on the wall.
    for x in (x0 + 0.05, x1 - 0.07):
        channel(part, (x, under - 0.08, z0), (x, under - 0.08, z1), 0.16, 0.08)
    posts = (z1 - 0.06, (z0 + z1) / 2, z0 + 0.06)
    for k in range(9):
        z = z1 - 0.06 + (z0 - z1 + 0.12) * k / 8
        channel(part, (x0 + 0.05, under - 0.065, z), (x1 - 0.07, under - 0.065, z), 0.12, 0.06)
    for z in posts:
        x = x0 + 0.05
        bar(part, "iron", (x, FLOOR, z), (x, under - 0.16, z), 0.09, 0.09)
        bar(part, "iron", (x, FLOOR, z), (x, FLOOR + 0.014, z), 0.2, 0.2)
        bolts(part, (x, FLOOR + 0.014, z), "y", [(u, v) for u in (-0.075, 0.075) for v in (-0.075, 0.075)])
        solid((x - 0.05, 0, z - 0.05), (x + 0.05, under - 0.16, z + 0.05), "metal")
        bar(part, "iron", (x, under - 0.72, z), (x + 0.55, under - 0.15, z), 0.05, 0.05)
        bar(part, "iron", (x1 - 0.008, under - 0.42, z), (x1 - 0.008, under - 0.1, z), 0.16, 0.014, up=(1, 0, 0))
        bar(part, "iron", (x1 - 0.02, under - 0.40, z), (x1 - 0.42, under - 0.14, z), 0.04, 0.04)

    def rail(a, b, posts_at, drop=0.0):
        """Handrail, knee rail, toe board and stanchions along a deck edge."""
        for y, r in ((1.02, 0.024), (0.55, 0.017)):
            d.tube(part, "iron", [W(a[0], DECK + y, a[1]), W(b[0], DECK + y, b[1])], r, 12, color=d.const((1.25, 1.2, 1.1)) if r > 0.02 else d.const(IRON), caps=True)
            lo = [min(a[i], b[i]) - r for i in (0, 1)]
            hi = [max(a[i], b[i]) + r for i in (0, 1)]
            solid((lo[0], DECK + y - r, lo[1]), (hi[0], DECK + y + r, hi[1]), "metal")
        bar(part, "iron", (a[0], DECK + 0.06, a[1]), (b[0], DECK + 0.06, b[1]), 0.008, 0.12)
        for t in posts_at:
            x, z = a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t
            bar(part, "iron", (x, DECK - 0.12, z), (x, DECK + 1.02, z), 0.04, 0.04)
            solid((x - 0.02, DECK, z - 0.02), (x + 0.02, DECK + 1.02, z + 0.02), "metal")

    e = 0.03
    rail((x0 + e, z1 - e), (x0 + e, z0 + e), [k / 6 for k in range(7)])
    rail((x0 + e, z1 - e), (STAIR_X[0] - 0.02, z1 - e), [1.0])
    return part


def loft(name):
    """The store loft: boards on joists and I-beams, from wall to wall."""
    part = d.Part(name)
    x0, x1, z0, z1 = WALL_W, WALL_E, WALL_N, DECK_Z[0]
    under = DECK - 0.045
    z = z1
    while z > z0 + 0.01:
        w = min(rng.choice((0.16, 0.18, 0.2)), z - z0)
        cut = rng.choice((-36.6, -35.0, -33.4))
        for a, b in ((x0, cut - 0.003), (cut + 0.003, x1)):
            bar(part, "oak", (a, DECK - 0.0225, z - w / 2), (b, DECK - 0.0225, z - w / 2), w - 0.006, 0.045, d.jitter((0.64, 0.50, 0.36), 0.13))
        z -= w
    solid((x0, DECK - 0.17, z0), (x1, DECK, z1), "wood")
    lines = (z1 - 0.10, -44.45, z0 + 0.10)
    for z in lines:
        channel(part, (x0, under - 0.24, z), (x1, under - 0.24, z), 0.24, 0.12)
        for x in (x0 + 0.02, x1 - 0.02):
            bar(part, "stone", (x, under - 0.47, z), (x, under - 0.36, z), 0.30, 0.10, (0.62, 0.59, 0.53))
    for k in range(13):
        x = x0 + 0.25 + (x1 - x0 - 0.5) * k / 12
        bar(part, "oak", (x, under - 0.06, z0), (x, under - 0.06, z1), 0.07, 0.12, d.jitter((0.50, 0.38, 0.27), 0.1))
    for z in lines[:2]:
        for x in (-36.25, -32.62):
            bar(part, "iron", (x, FLOOR, z), (x, under - 0.36, z), 0.11, 0.11)
            bar(part, "iron", (x, FLOOR, z), (x, FLOOR + 0.014, z), 0.24, 0.24)
            bolts(part, (x, FLOOR + 0.014, z), "y", [(u, v) for u in (-0.09, 0.09) for v in (-0.09, 0.09)])
            for s in (-1, 1):
                bar(part, "iron", (x, under - 0.86, z), (x + s * 0.48, under - 0.37, z), 0.05, 0.05)
            solid((x - 0.06, 0, z - 0.06), (x + 0.06, under - 0.36, z + 0.06), "metal")
    # The edge over the hall is railed as far as the gantry.
    a, b, z = x0 + 0.03, DECK_X[0] + 0.03, z1 - 0.03
    for y, r in ((1.02, 0.024), (0.55, 0.017)):
        d.tube(part, "iron", [W(a, DECK + y, z), W(b, DECK + y, z)], r, 12, color=d.const((1.25, 1.2, 1.1)) if r > 0.02 else d.const(IRON), caps=True)
        solid((a, DECK + y - r, z - r), (b, DECK + y + r, z + r), "metal")
    bar(part, "iron", (a, DECK + 0.06, z), (b, DECK + 0.06, z), 0.008, 0.12)
    for k in range(6):
        x = a + (b - a) * k / 6
        bar(part, "iron", (x, DECK - 0.12, z), (x, DECK + 1.02, z), 0.04, 0.04)
        solid((x - 0.02, DECK, z - 0.02), (x + 0.02, DECK + 1.02, z + 0.02), "metal")
    return part


def sack(name, tint, mark):
    """A full malt sack lying on its side, its ears tied."""
    part = d.Part(name)
    pr = part.p("cloth")
    n, m = 22, 14
    rows = []
    for i in range(m + 1):
        t = -1 + 2 * i / m
        fat = (1 - abs(t) ** 3.4) ** 0.5 if abs(t) < 1 else 0.0
        fat = max(fat, 0.10)
        row = []
        for k in range(n + 1):
            a = 2 * math.pi * k / n
            c, q = math.cos(a), math.sin(a)
            g = (abs(c) ** 2.7 + abs(q) ** 2.7) ** (-1 / 2.7)
            fold = 1 + 0.022 * math.sin(5 * a + t * 7) + 0.018 * math.sin(3 * a - t * 11)
            x, y = 0.215 * g * c * (0.55 + 0.45 * fat) * fold, 0.105 * g * q * fat * fold
            tone = 0.80 + 0.14 * q + 0.05 * math.sin(k * 2.3 + i * 1.7)
            row.append(pr.vert((x, 0.10 + y, t * 0.36), (c * 0.5, q, t ** 5 * 1.4), (x * 4, t * 2), tuple(v * tone for v in tint)))
        rows.append(row)
    for lo, hi in zip(rows, rows[1:]):
        for k in range(n):
            pr.tri(lo[k], lo[k + 1], hi[k + 1])
            pr.tri(lo[k], hi[k + 1], hi[k])
    for s in (-1, 1):
        d.box(part, "cloth", (0, 0.10, s * 0.372), (0.25, 0.014, 0.05), color=d.const(tuple(v * 0.7 for v in tint)))
    # A stencilled band across the top.
    for z, w in ((-0.05, 0.17), (0.0, 0.12), (0.05, 0.15)):
        d.box(part, "cloth", (0, 0.2035, z), (w, 0.004, 0.022), color=d.const(mark))
    return part


def trolley(name):
    """A flat warehouse truck with a push rail."""
    part = d.Part(name)
    for k in range(5):
        d.box(part, "oak", (-0.26 + k * 0.13, 0.215, 0), (0.122, 0.035, 1.15), color=d.const(d.jitter((0.60, 0.46, 0.33), 0.1)), uv=0.9)
    for x in (-0.25, 0.25):
        d.box(part, "iron", (x, 0.18, 0), (0.05, 0.035, 1.12))
    m = d.rot_z(math.pi / 2)
    for x in (-0.24, 0.24):
        for z in (-0.42, 0.42):
            d.cylinder(part, "iron", 0.08, -0.022, 0.022, 20, m, (x, 0.08, z))
            d.box(part, "iron", (x, 0.145, z), (0.06, 0.05, 0.07))
    d.tube(part, "iron", [(-0.27, 0.2, 0.55), (-0.27, 0.95, 0.60), (0.27, 0.95, 0.60), (0.27, 0.2, 0.55)], 0.016, 10, caps=True)
    d.tube(part, "iron", [(-0.27, 0.58, 0.575), (0.27, 0.58, 0.575)], 0.011, 8)
    return part


def store():
    """What the loft holds, along the walls; the way in stays clear."""
    malt = sack("malt sack", (0.80, 0.70, 0.52), (0.20, 0.28, 0.22))
    barley = sack("barley sack", (0.72, 0.60, 0.43), (0.45, 0.14, 0.11))
    pallet = d.pallet("loft pallet")
    for px, pz, kind, layers in ((-38.85, -46.95, malt, 5), (-37.35, -46.95, barley, 4), (-38.9, -44.9, malt, 3)):
        place(pallet, (px, DECK, pz))
        for t in range(layers):
            for i in range(3 if t < layers - 1 else 2):
                place(kind, (px - 0.40 + i * 0.40 + rng.uniform(-0.02, 0.02), DECK + 0.125 + t * 0.178, pz + rng.uniform(-0.03, 0.03)), turn(rng.uniform(-0.07, 0.07) + (math.pi if t % 2 else 0)))
        solid((px - 0.61, DECK, pz - 0.42), (px + 0.61, DECK + 0.13 + (layers - 1) * 0.178 + 0.02, pz + 0.42), "wood")
    # Casks two high against the back wall.
    pitch, n, mid = 0.74, 4, -34.75
    z = WALL_N + 0.52
    side = turn(math.pi / 2)
    place(d.barrel_rack("loft rack", n, 2, pitch), (mid, DECK, z), side)
    cask, lying = d.barrel("loft cask"), math.sqrt(0.5)
    for t in range(2):
        y = DECK + 0.19 + d.BARREL_BILGE + t * (2 * d.BARREL_BILGE + 0.08)
        for k in range(n):
            if (t, k) != (1, 3):
                place(cask, (mid - (n - 1) * pitch / 2 + k * pitch, y, z), d.quat_mul(side, d.quat_mul((0, 0, -lying, lying), turn(rng.uniform(-0.5, 0.5)))))
        w = n * pitch / 2 - (0.0 if t == 0 else pitch / 2)
        c = mid - (0.0 if t == 0 else pitch / 2)
        solid((c - w, y - 0.4, z - 0.44), (c + w, y + 0.32, z + 0.44), "wood")
    # Cases by the west wall and a loaded truck on its way from the hoist.
    crates = [d.crate(f"loft crate {k + 1}", c) for k, c in enumerate(((0.42, 0.24, 0.1), (0.22, 0.32, 0.16)))]
    px, pz = -38.9, -42.75
    place(pallet, (px, DECK, pz))
    for t in range(3):
        for i in range(3):
            for j in range(3):
                if t < 2 or i < 2:
                    place(crates[(i + j + t) % 2], (px - 0.4 + i * 0.4, DECK + 0.13 + t * (d.CRATE[1] + 0.003), pz - 0.31 + j * 0.31), turn(rng.uniform(-0.03, 0.03)))
    solid((px - 0.6, DECK, pz - 0.5), (px + 0.6, DECK + 0.13 + 2 * 0.333, pz + 0.5), "wood")
    solid((px - 0.6, DECK + 0.79, pz - 0.5), (px + 0.2, DECK + 0.13 + 3 * 0.333, pz + 0.5), "wood")
    tx, tz, a = -33.6, -43.0, 0.35
    place(trolley("loft trolley"), (tx, DECK, tz), turn(a))
    for i, (dx, dz) in enumerate(((-0.0, -0.28), (0.0, 0.18))):
        place(malt, (tx + dz * math.sin(a), DECK + 0.232, tz + dz * math.cos(a)), turn(a + math.pi / 2 + rng.uniform(-0.05, 0.05)))
    place(barley, (tx - 0.02, DECK + 0.41, tz - 0.05), turn(a + math.pi / 2 + 0.08))
    solid((tx - 0.36, DECK, tz - 0.58), (tx + 0.36, DECK + 0.45, tz + 0.58), "wood", turn(a))
    for x, z in ((-30.86, -47.1), (-31.55, -47.15)):
        place(cask, (x, DECK + d.BARREL_LEN / 2, z), turn(rng.uniform(0, 3)))
        solid((x - 0.27, DECK, z - 0.27), (x + 0.27, DECK + d.BARREL_LEN, z + 0.27), "wood")


def stair(name):
    part = d.Part(name)
    x0, x1 = STAIR_X
    foot = DECK_Z[1] + (RISERS - 1) * GOING
    slope = math.atan2(RISE, GOING)
    for k in range(1, RISERS):
        y, z = k * RISE, foot - (k - 1) * GOING
        for j in range(2):
            zc = z - 0.07 - j * 0.145
            bar(part, "oak", (x0 + 0.03, y - 0.021, zc), (x1 - 0.03, y - 0.021, zc), 0.14, 0.042, d.jitter((0.62, 0.48, 0.35), 0.12))
        bar(part, "iron", (x0 + 0.03, y - 0.021, z + 0.004), (x1 - 0.03, y - 0.021, z + 0.004), 0.008, 0.046, (1.5, 1.45, 1.35))
        solid((x0, y - 0.1, z - GOING - 0.03), (x1, y, z), "wood")
        for x in (x0 + 0.045, x1 - 0.045):
            bar(part, "iron", (x, y - 0.05, z - 0.02), (x, y - 0.05, z - 0.26), 0.05, 0.012)
    # Plate stringers, sloped with the flight and cut level at the floor.
    a, b = (foot + 0.10, 0.06), (DECK_Z[1] + 0.02, DECK - 0.13)
    for x in (x0 + 0.01, x1 - 0.01):
        bar(part, "iron", (x, a[1], a[0]), (x, b[1], b[0]), 0.012, 0.26)
        bar(part, "iron", (x, FLOOR, foot + 0.04), (x, FLOOR + 0.012, foot + 0.04), 0.16, 0.26)
        bolts(part, (x, FLOOR + 0.012, foot + 0.04), "y", [(0.05, 0.09), (0.05, -0.09), (-0.05, 0.09), (-0.05, -0.09)])
    # The open side's handrail and knee rail follow the nosings.
    def nose(z):
        return RISE + (foot - z) * RISE / GOING

    za, zb = foot - 0.04, DECK_Z[1] + 0.03
    x = x0 + 0.005
    for h, r in ((0.98, 0.024), (0.52, 0.017)):
        pts = [(x, nose(za) + h, za), (x, nose(zb) + h, zb)]
        d.tube(part, "iron", [W(*q) for q in pts], r, 12, color=d.const((1.25, 1.2, 1.1)) if r > 0.02 else d.const(IRON), caps=True)
        L = math.dist(*pts)
        c = [(p + q) / 2 for p, q in zip(*pts)]
        solid((x - r, c[1] - r, c[2] - L / 2), (x + r, c[1] + r, c[2] + L / 2), "metal", (math.sin(slope / 2), 0, 0, math.cos(slope / 2)))
    for k in range(6):
        z = za + (zb - za) * k / 5
        bar(part, "iron", (x, nose(z) - 0.28, z), (x, nose(z) + 0.98, z), 0.036, 0.036)
        solid((x - 0.018, nose(z) - 0.1, z - 0.018), (x + 0.018, nose(z) + 0.98, z + 0.018), "metal")
    # A wall rail on brackets.
    wx = WALL_E - 0.075
    d.tube(part, "oak", [W(wx, nose(z) + 0.9, z) for z in (za, zb)], 0.024, 12, color=d.const((0.6, 0.44, 0.3)), caps=True)
    for k in range(4):
        z = za + (zb - za) * (k + 0.5) / 4
        d.tube(part, "iron", [W(wx, nose(z) + 0.88, z), W(wx, nose(z) + 0.82, z), W(WALL_E, nose(z) + 0.8, z)], 0.008, 8)
    return part


def wash_line(name):
    """Copper pipe from the washbacks through the south wall to the stills."""
    part = d.Part(name)
    y, x = 6.55, VAT_X - 0.35
    shade = d.const((0.95, 0.9, 0.86))
    far = WASHBACKS[-1]
    elbow = d.arc(W(x, y - 0.2, far + 0.2), 0.2, math.pi, math.pi / 2, 8, ((0, 0, 1), (0, 1, 0)))
    d.tube(part, "sheet", [W(x, VAT_TOP - 0.02, far), *elbow, W(x, y, WALL_S + 0.02)], 0.06, 20, color=shade)
    d.tube(part, "sheet", [W(x, VAT_TOP - 0.02, WASHBACKS[0]), W(x, y, WASHBACKS[0])], 0.06, 20, color=shade)
    for z in WASHBACKS:
        for h in (VAT_TOP, VAT_TOP + 0.9):
            d.cylinder(part, "brass", 0.105, 0.0, 0.028, 24, t=W(x, h, z))
        d.cylinder(part, "brass", 0.085, 0.42, 0.62, 20, t=W(x, VAT_TOP, z))
        d.tube(part, "brass", [W(x, VAT_TOP + 0.52, z), W(x + 0.17, VAT_TOP + 0.52, z)], 0.017, 10)
        m = d.rot_z(-math.pi / 2)
        d.ring(part, "paint", 0.1, 0.011, 0.17, 28, 8, m, W(x, VAT_TOP + 0.52, z), d.const((0.55, 0.12, 0.1)))
        for a in (0, math.pi / 2):
            u = (0, 0.1 * math.cos(a), 0.1 * math.sin(a))
            c = W(x + 0.17, VAT_TOP + 0.52, z)
            d.tube(part, "paint", [d.sub(c, u), d.add(c, u)], 0.007, 6, color=d.const((0.55, 0.12, 0.1)))
    south = d.rot_x(math.pi / 2)
    for z in (-37.6, -32.35):
        d.ring(part, "iron", 0.066, 0.01, 0.0, 24, 6, south, W(x, y, z))
        d.tube(part, "iron", [W(x, y + 0.07, z), W(x, 7.22, z)], 0.008, 8)
    for z in (-34.9, -30.0):
        d.cylinder(part, "brass", 0.1, -0.03, 0.03, 24, south, W(x, y, z))
    d.cylinder(part, "brass", 0.13, 0.0, 0.02, 28, south, W(x, y, WALL_S - 0.02))
    return part


def build(length):
    vat = washback("washback")
    for z in WASHBACKS:
        place(vat, (VAT_X, 0, z))
        drum(VAT_X, z, VAT_R + 0.01, 0, VAT_TOP, "wood")
    for part in (gantry("gantry"), loft("store loft"), stair("gantry stair"), wash_line("wash line")):
        nodes.append((part.name, part, (0, 0, 0), (0, 0, 0, 1)))
    cask = d.barrel("cask")
    lying = math.sqrt(0.5)
    pitch = 0.74
    for mid, n, tiers, gaps in ((-31.35, 5, 2, {(1, 4)}), (-38.7, 6, 3, {(2, 0), (2, 5), (2, 4)})):
        x = WALL_W + 0.52
        place(d.barrel_rack(f"cask rack {n}", n, tiers, pitch), (x, FLOOR, mid))
        for t in range(tiers):
            y = FLOOR + 0.19 + d.BARREL_BILGE + t * (2 * d.BARREL_BILGE + 0.08)
            row = []
            for k in range(n):
                if (t, k) in gaps:
                    continue
                z = mid - (n - 1) * pitch / 2 + k * pitch
                row.append(z)
                s = rng.uniform(-0.5, 0.5)
                place(cask, (x, y, z), d.quat_mul((0, 0, -lying, lying), (0, math.sin(s / 2), 0, math.cos(s / 2))))
            solid((x - 0.44, y - 0.4, min(row) - 0.32), (x + 0.44, y + 0.32, max(row) + 0.32), "wood")

    def stand(x, z, y=FLOOR):
        place(cask, (x, y + d.BARREL_LEN / 2, z), turn(rng.uniform(0, 3)))
        solid((x - 0.27, y, z - 0.27), (x + 0.27, y + d.BARREL_LEN, z + 0.27), "wood")

    # Under the gantry, on it past the gate, and waiting to be filled.
    for at in ((-30.85, -40.6), (-31.58, -40.75), (-30.9, -39.85), (-33.75, -46.95), (-34.5, -46.75)):
        stand(*at)
    x, z = -32.0, -46.15
    vat = d.receiver("filling vat", 0.95, 2.3)
    copper.dress_receiver(d, vat, 0.95, 2.3, 1.5)
    place(vat, (x, FLOOR, z), turn(math.pi * 0.75))
    drum(x, z, 0.96, 0, 3.15, "metal")
    # Cases of bottles by the west wall.
    crates = [d.crate(f"bottle crate {k + 1}", c) for k, c in enumerate(((0.42, 0.24, 0.1), (0.22, 0.32, 0.16)))]
    pallet = d.pallet("pallet")
    for px, layers in ((-38.85, 3), (-37.45, 2)):
        pz = -46.95
        place(pallet, (px, FLOOR, pz))
        for t in range(layers):
            for i in range(3):
                for j in range(3):
                    place(crates[(i + j + t) % 2], (px - 0.4 + i * 0.4, FLOOR + 0.13 + t * (d.CRATE[1] + 0.003), pz - 0.31 + j * 0.31),
                          turn(rng.uniform(-0.03, 0.03)))
        solid((px - 0.6, 0, pz - 0.5), (px + 0.6, FLOOR + 0.13 + layers * 0.333, pz + 0.5), "wood")
    store()
    lamp = d.pendant("pendant lamp", 2.0)
    for z in (-32.35, -37.6):
        place(lamp, (-36.6, 7.21, z))
    place(d.pendant("loft lamp", 0.55), (-36.0, 7.21, -42.85))
    # The pot still and its condenser stand in line between the cask racks, the
    # manway to the aisle and the lyne arm along the wall.
    s, still, cond = STILL, (-38.35, -35.27), (-38.8, -33.72)
    dx, dz = cond[0] - still[0], cond[1] - still[1]
    aside = (0, math.sqrt(0.5), 0, math.sqrt(0.5))
    place(copper.pot_still(d, "pot still", s, (-dz, 2.99, dx), length), (still[0], FLOOR, still[1]), aside)
    place(copper.condenser(d, "condenser", 2.9, 0.27), (cond[0], FLOOR, cond[1]), aside)
    drum(*still, 1.38 * s, 0, 2.1, "metal")
    solid((still[0] - 0.25, 2.1, still[1] - 0.25), (still[0] + 0.25, 4.3, still[1] + 0.25), "metal")
    solid((cond[0] - 0.23, 0, cond[1] - 0.23), (cond[0] + 0.23, 3.0, cond[1] + 0.23), "metal")
    return nodes


if __name__ == "__main__":
    d.OUT = d.ROOT / "assets" / "embassy-distillery-hall.glb"
    d.MATERIALS["oak"]["roughness"] = 0.95  # dry timber: no sheen along the vats
    d.MATERIALS.pop("ghost")
    d.MATERIALS["cloth"] = dict(color=(1.0, 1.0, 1.0), metallic=0.0, roughness=0.95)
    d.ghost_texture = lambda: d.png(1, 1, [[255, 255, 255]])
    materials, images, length = copper.finishes(d, STILL)
    d.MATERIALS.update(materials)
    d.IMAGES.update(images)
    d.write(build(length))
    if "--solids" in sys.argv:
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(solids))
