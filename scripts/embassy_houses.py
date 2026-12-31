"""The row of houses between West Road and the street behind it.

make-embassy-railway.py builds them with `make(env, p)`, where `env` is that
script's own namespace. Eight joined houses of different width, height and
finish face the distillery and the Embassy to the east. That side carries the
detail, and so does the end wall on Main Street; the back is plain. Three more
stand across Main Street, at the open end of the map (NORTH).
"""

import math
import random
from types import SimpleNamespace

from embassy_hospital import Lot
from embassy_office import Side

FRONT, BACK, SOUTH = -46.0, -54.9, -7.9
NORTH, YARD_WALL = 9.5, 31.0  # the row across Main Street, up to the wall of the Back Street
WALL = 0.35  # the front wall's thickness, and so the depth of a window
RED, UMBER, ORANGE, PLUM = 0xA04A34, 0x2F5663, 0xB9694A, 0x7A4A44  # brick
STONE = 0xD6D0C2

# From south to north. `wall` is a brick colour or the name of a paint.
HOUSES = [
    dict(wide=8.6, wall=RED, floors=3, storey=3.35, bays=3, door=2, head="keystone", trim="lime", paint="navy", bay=0, roof="flat", cornice="dentils", quoins=True),
    dict(wide=6.4, wall="cream", floors=3, storey=3.2, bays=3, door=0, head="hood", trim="white", paint="moss", balcony=True, roof="flat", cornice="brackets", shutters="moss", rustic=True),
    dict(wide=6.8, wall=UMBER, floors=2, storey=3.4, bays=3, door=2, head="arch", trim="lime", paint="oxide", roof="mansard", cornice="dentils", boxes=True),
    dict(wide=7.4, wall=ORANGE, floors=4, storey=3.3, bays=3, door=0, head="hood", trim="brown", paint="oak", roof="flat", cornice="brackets", stoop=True),
    dict(wide=6.2, wall="sage", floors=2, storey=3.25, bays=3, door=1, head="flat", trim="white", paint="plum", roof="mansard", cornice="brackets", boxes=True, rustic=True),
    dict(wide=7.2, wall=RED, floors=3, storey=3.4, bays=3, door=2, head="arch", trim="lime", paint="teal", bay=0, roof="flat", cornice="dentils", bands=True),
    dict(wide=6.6, wall="mist", floors=3, storey=3.15, bays=3, door=0, head="flat", trim="white", paint="mustard", roof="flat", cornice="dentils", shutters="slateblue", balcony=True),
    dict(wide=7.4, wall=PLUM, floors=2, storey=3.4, bays=3, door=1, head="keystone", trim="lime", paint="navy", roof="gable", cornice="none", boxes=True),
]

# Across Main Street, again from south to north.
ACROSS = [
    dict(wide=6.9, wall=ORANGE, floors=2, storey=3.25, bays=3, door=0, head="flat", trim="lime", paint="moss", roof="mansard", cornice="dentils"),
    dict(wide=7.0, wall="cream", floors=2, storey=3.3, bays=3, door=2, head="hood", trim="white", paint="teal", roof="flat", cornice="brackets", shutters="slateblue", boxes=True, rustic=True),
    dict(wide=7.6, wall=UMBER, floors=3, storey=3.35, bays=3, door=0, head="keystone", trim="lime", paint="oxide", bay=2, roof="flat", cornice="brackets", quoins=True),
]


DEFAULTS = dict(bay=None, balcony=False, shutters=None, boxes=False, stoop=False, rustic=False, bands=False, quoins=False)


def materials(e, p):
    m = e.kit.material
    p.update(
        cream=m("Cream house paint", 0xE4D8BC, 0.0, 0.85), sage=m("Sage house paint", 0xA9B79C, 0.0, 0.85), mist=m("Pale blue house paint", 0xB9C6CC, 0.0, 0.85),
        lime=m("House limestone", 0xCFC3A8, 0.0, 0.88), brown=m("House brownstone", 0x7C5746, 0.0, 0.88), groove=m("House joints", 0x8C8371, 0.0, 0.95),
        sashwork=m("House window frames", 0xEDE9DE, 0.0, 0.5), darkwork=m("Dark house frames", 0x2B2E2D, 0.0, 0.5),
        room=m("House rooms", 0x1F1D1B, 0.0, 0.9), lamplit=m("House rooms with a lamp on", 0x8A6A42, 0.0, 0.8, glow=(0.13, 0.08, 0.035)),
        drapes=[m(f"House curtains {i}", c, 0.0, 0.85) for i, c in enumerate((0xE6DFCF, 0xB7583F, 0x6F8272, 0xC9A45C))],
        blind=m("House blinds", 0xD9D2BF, 0.0, 0.8), panes=m("House glass", 0x9FB6BE, 0.0, 0.04, 0.2),
        navy=m("Navy door", 0x1E2F4A, 0.0, 0.35), moss=m("Moss green paint", 0x34503C, 0.0, 0.4), oxide=m("Oxide red door", 0x7C2A22, 0.0, 0.38),
        oak=m("Oak door", 0x7A4E2A, 0.0, 0.5), plum=m("Plum door", 0x54283C, 0.0, 0.38), teal=m("Teal door", 0x1F5A5C, 0.0, 0.38),
        mustard=m("Mustard door", 0xB98524, 0.0, 0.4), slateblue=m("Slate blue shutters", 0x3F5468, 0.0, 0.45),
        brass=m("House brass", 0xC49A4A, 0.7, 0.3), lead=m("House lead", 0x5B6064, 0.2, 0.7), roofing=m("House roofing", 0x55534F, 0.0, 0.95),
        pot=m("Chimney pots", 0xA65F3C, 0.0, 0.9), stack=m("House chimney brick", 0x6E4334, 0.0, 0.95), clay=m("House side brick", 0x744637, 0.0, 0.95),
        lamp_on=m("House lanterns", 0xFFE3AE, 0.0, 0.4, glow=(0.8, 0.55, 0.26)), loam=m("Window box soil", 0x3A2C20, 0.0, 0.95),
        mark=m("Boulevard paint", 0xCFCBBE, 0.0, 0.85),
        bloom=[m(f"Window box flowers {i}", c, 0.0, 0.7) for i, c in enumerate((0xC23B4A, 0xE7D9E6, 0xD98A2B))], sprig=m("Window box leaves", 0x3F6B2C, 0.0, 0.8),
    )


def make(env, p):
    e = SimpleNamespace(**env)
    import bpy

    materials(e, p)
    lot = Lot(bpy)
    rows = [(HOUSES, SOUTH, 2, "house"), (ACROSS, YARD_WALL, 1, "house across")]
    for i, spec, z, number, seed in ((i, s, z - sum(q["wide"] for q in row[:i]), n + 2 * i, f"{name} {i}") for row, z, n, name in rows for i, s in enumerate(row)):
        h = dict(DEFAULTS, **spec)
        h.update(z1=round(z, 3), z0=round(z - h["wide"], 3), number=number, corner=seed == "house 0", north=seed == f"house across {len(ACROSS) - 1}")
        house(e, p, lot, SimpleNamespace(**h), random.Random(seed))
    boulevard(p, lot)
    lot.flush()


# --- Walls -----------------------------------------------------------------
def wall(e, p, side, finish, y0, y1, holes, thick=WALL):
    """A wall round its openings, each (u0, u1, y0, y1)."""
    ys = sorted({y0, y1, *(y for h in holes for y in h[2:] if y0 < y < y1)})
    rows = []
    for a, b in zip(ys, ys[1:]):
        cuts = sorted((h[0], h[1]) for h in holes if h[2] < b - 1e-6 and h[3] > a + 1e-6)
        spans, u = [], 0.0
        for c, d in cuts:
            if c > u + 1e-6:
                spans.append((u, c))
            u = max(u, d)
        if u < side.long - 1e-6:
            spans.append((u, side.long))
        if rows and rows[-1][2] == spans:
            rows[-1][1] = b
        else:
            rows.append([a, b, spans])
    for a, b, spans in rows:
        for c, d in spans:
            if isinstance(finish, int):
                side.brick(e, c, d, a, b, -thick, 0.0, finish)
            else:
                side.box(c, d, a, b, -thick, 0.0, p[finish])


def curtain(side, p, rng, u0, u1, y0, y1, d, cloth):
    """Cloth hanging in folds."""
    n = max(3, int((u1 - u0) / 0.07))
    pts = [(u0 + (u1 - u0) * i / n, d + (0.022 if i % 2 else -0.022) + rng.uniform(-0.006, 0.006)) for i in range(n + 1)]
    v = [side.at(u, y, q) for y in (y0, y1) for u, q in pts]
    side.lot.faces(cloth, v, [(i, i + 1, n + 2 + i, n + 1 + i) for i in range(n)])


def window(side, p, rng, u0, u1, y0, y1, frame, lights=(2, 2), sill=None, out=0.0):
    """A sash window: room, curtains, glass and two sashes, set in the wall."""
    w, h = u1 - u0, y1 - y0
    back = out - WALL + 0.012
    lit = rng.random() < 0.22
    side.pane(u0, u1, y0, y1, back, p["lamplit" if lit else "room"])
    roll, cloth = rng.random(), rng.choice(p["drapes"])
    if roll < 0.62:
        part = rng.uniform(0.2, 0.34) * w
        curtain(side, p, rng, u0 + 0.03, u0 + part, y0 + 0.03, y1 - 0.03, back + 0.07, cloth)
        curtain(side, p, rng, u1 - part, u1 - 0.03, y0 + 0.03, y1 - 0.03, back + 0.07, cloth)
    elif roll < 0.85:
        drop = y1 - h * rng.uniform(0.25, 0.6)
        side.box(u0 + 0.05, u1 - 0.05, drop, y1 - 0.04, back + 0.05, back + 0.06, p["blind"])
        side.box(u0 + 0.05, u1 - 0.05, drop - 0.03, drop, back + 0.045, back + 0.07, frame)
    front = out - 0.12  # the outer face of the frame
    for a, b, c, e in ((u0, u0 + 0.055, y0, y1), (u1 - 0.055, u1, y0, y1), (u0 + 0.055, u1 - 0.055, y1 - 0.055, y1), (u0 + 0.055, u1 - 0.055, y0, y0 + 0.07)):
        side.box(a, b, c, e, front - 0.12, front, frame)
    mid = y0 + h * 0.52
    a, b = u0 + 0.055, u1 - 0.055
    for c, t, d in ((y0 + 0.07, mid + 0.02, front - 0.075), (mid - 0.02, y1 - 0.055, front - 0.03)):  # lower sash behind the upper
        for q0, q1, r0, r1 in ((a, a + 0.045, c, t), (b - 0.045, b, c, t), (a + 0.045, b - 0.045, c, c + 0.045), (a + 0.045, b - 0.045, t - 0.045, t)):
            side.box(q0, q1, r0, r1, d - 0.03, d, frame)
        nx, ny = lights
        for i in range(1, nx):
            q = a + (b - a) * i / nx
            side.box(q - 0.012, q + 0.012, c + 0.045, t - 0.045, d - 0.025, d - 0.004, frame)
        for k in range(1, ny):
            q = c + (t - c) * k / ny
            side.box(a + 0.045, b - 0.045, q - 0.012, q + 0.012, d - 0.024, d - 0.005, frame)
        side.pane(a + 0.045, b - 0.045, c + 0.045, t - 0.045, d - 0.015, p["panes"])
    if sill:
        side.box(u0 - 0.1, u1 + 0.1, y0 - 0.13, y0 + 0.012, out - 0.14, out + 0.1, sill)  # just over the brick
        side.box(u0 - 0.06, u1 + 0.06, y0 - 0.17, y0 - 0.13, out - 0.01, out + 0.06, sill)


def arched(side, u0, u1, y, rise, height, d0, d1, mat, n=11):
    """A slightly curved head of cut stones over an opening."""
    c, half = (u0 + u1) / 2, (u1 - u0) / 2
    low = lambda u: y + rise * (1 - ((u - c) / half) ** 2)  # noqa: E731
    for i in range(n):
        a, b = u0 + (u1 - u0) * i / n, u0 + (u1 - u0) * (i + 1) / n
        lean = 0.06
        ua, ub = a + (a - c) / half * lean, b + (b - c) / half * lean
        grow = 0.05 if i == n // 2 else 0.0
        q = [(a, low(a)), (b, low(b)), (ub, low(b) + height + grow), (ua, low(a) + height + grow)]
        inset = 0.004
        q = [(q[0][0] + inset, q[0][1]), (q[1][0] - inset, q[1][1]), (q[2][0] - inset, q[2][1]), (q[3][0] + inset, q[3][1])]
        v = [side.at(u, w, d) for d in (d0, d1 + (0.03 if i == n // 2 else 0.0)) for u, w in q]
        side.lot.faces(mat, v, [(4, 5, 6, 7), (0, 1, 5, 4), (2, 3, 7, 6), (1, 2, 6, 5), (3, 0, 4, 7)])


def head(side, p, kind, u0, u1, y, mat):
    """The stone over a window."""
    if kind == "arch":
        side.box(u0, u1, y - 0.012, y + 0.012, -0.2, 0.012, mat)
        arched(side, u0 - 0.08, u1 + 0.08, y - 0.02, 0.09, 0.24, -0.02, 0.035, mat)
    elif kind == "keystone":
        side.box(u0 - 0.14, u1 + 0.14, y - 0.012, y + 0.24, -0.2, 0.03, mat)
        c = (u0 + u1) / 2
        side.box(c - 0.1, c + 0.1, y - 0.03, y + 0.3, 0.0, 0.075, mat)
    elif kind == "hood":
        side.box(u0 - 0.1, u1 + 0.1, y - 0.012, y + 0.2, -0.2, 0.04, mat)
        side.box(u0 - 0.2, u1 + 0.2, y + 0.24, y + 0.32, 0.0, 0.2, mat)
        side.box(u0 - 0.16, u1 + 0.16, y + 0.2, y + 0.24, 0.0, 0.14, mat)
        for a in (u0 - 0.15, u1 + 0.05):
            side.box(a, a + 0.1, y + 0.02, y + 0.2, 0.0, 0.13, mat)
            side.box(a + 0.015, a + 0.085, y - 0.06, y + 0.02, 0.0, 0.08, mat)
    else:
        side.box(u0 - 0.12, u1 + 0.12, y - 0.012, y + 0.2, -0.2, 0.035, mat)


def shutters(side, p, u0, u1, y0, y1, mat):
    w = 0.29
    for a, b in ((u0 - w - 0.03, u0 - 0.03), (u1 + 0.03, u1 + w + 0.03)):
        for q0, q1, r0, r1 in ((a, a + 0.05, y0, y1), (b - 0.05, b, y0, y1), (a + 0.05, b - 0.05, y0, y0 + 0.07), (a + 0.05, b - 0.05, y1 - 0.07, y1), (a + 0.05, b - 0.05, (y0 + y1) / 2 - 0.035, (y0 + y1) / 2 + 0.035)):
            side.box(q0, q1, r0, r1, 0.01, 0.055, mat)
        n = int((y1 - y0) / 0.075)
        for k in range(1, n):  # slats, each leaning out at its foot
            y = y0 + (y1 - y0) * k / n
            v = [side.at(a + 0.05, y - 0.03, 0.05), side.at(b - 0.05, y - 0.03, 0.05), side.at(b - 0.05, y + 0.035, 0.018), side.at(a + 0.05, y + 0.035, 0.018)]
            side.lot.faces(mat, v, [(0, 1, 2, 3)])
        for y in (y0 + 0.25, y1 - 0.25):
            side.box(a if a > u0 else b - 0.05, a + 0.05 if a > u0 else b, y - 0.02, y + 0.02, 0.055, 0.065, p["iron"])


def flowers(side, p, rng, u0, u1, y):
    """A window box, planted full."""
    side.box(u0, u1, y - 0.2, y, 0.1, 0.32, p["darkwork"])
    side.box(u0 + 0.02, u1 - 0.02, y - 0.002, y + 0.014, 0.12, 0.3, p["loam"])
    for a in (u0 + 0.15, u1 - 0.2):
        side.box(a, a + 0.04, y - 0.32, y - 0.2, 0.0, 0.24, p["iron"])
    bloom = rng.choice(p["bloom"])
    for _ in range(int((u1 - u0) * 95)):  # leaves and petals, each a small folded blade
        u, d, up = rng.uniform(u0 + 0.03, u1 - 0.03), rng.uniform(0.11, 0.34), abs(rng.gauss(0.06, 0.08))
        r, t, flower = rng.uniform(0.022, 0.045), rng.uniform(0, math.tau), rng.random() < 0.3
        a, b = math.cos(t) * r, math.sin(t) * r
        base = (u, y + up - (0.12 if d > 0.31 else 0.0) + (0.05 if flower else 0.0), d)
        v = [side.at(base[0] - a, base[1], base[2] - b), side.at(base[0] + b * 0.6, base[1] + r * 0.5, base[2] - a * 0.6), side.at(base[0] + a, base[1] + r * 0.9, base[2] + b), side.at(base[0] - b * 0.6, base[1] + r * 0.5, base[2] + a * 0.6)]
        side.lot.faces(bloom if flower else p["sprig"], v, [(0, 1, 2, 3), (3, 2, 1, 0)])


# --- The parts of a front ---------------------------------------------------
def door(e, p, side, h, rng, c, y0, y1):
    """A panelled door under a fanlight, with its surround and steps."""
    u0, u1 = c - 0.56, c + 0.56
    trim, paint = p[h.trim], p[h.paint]
    back = -WALL + 0.012
    side.pane(u0, u1, y0, y1, back, p["room"])
    top = y0 + 2.2
    for a, b, q0, q1 in ((u0, u0 + 0.07, y0, y1), (u1 - 0.07, u1, y0, y1), (u0 + 0.07, u1 - 0.07, y1 - 0.07, y1), (u0 + 0.07, u1 - 0.07, top, top + 0.08)):
        side.box(a, b, q0, q1, back, -0.14, p["sashwork"])
    a, b = u0 + 0.07, u1 - 0.07
    side.box(a, b, y0, top, back + 0.02, -0.22, paint)
    mid = (a + b) / 2
    for q0, q1 in ((a + 0.1, mid - 0.05), (mid + 0.05, b - 0.1)):
        for r0, r1 in ((y0 + 0.2, y0 + 0.78), (y0 + 1.0, top - 0.14)):  # raised mouldings round the panels
            for s0, s1, t0, t1 in ((q0, q0 + 0.03, r0, r1), (q1 - 0.03, q1, r0, r1), (q0 + 0.03, q1 - 0.03, r0, r0 + 0.03), (q0 + 0.03, q1 - 0.03, r1 - 0.03, r1)):
                side.box(s0, s1, t0, t1, -0.22, -0.195, paint)
            side.box(q0 + 0.06, q1 - 0.06, r0 + 0.06, r1 - 0.06, -0.22, -0.205, paint)
    side.box(mid - 0.13, mid + 0.13, y0 + 0.86, y0 + 0.92, -0.22, -0.2, p["brass"])
    side.box(b - 0.085, b - 0.035, y0 + 0.93, y0 + 1.07, -0.22, -0.21, p["brass"])
    e.kit.ball(side.at(b - 0.06, y0 + 1.0, -0.17), 0.032, p["brass"], sides=10)
    side.box(a, b, y0, y0 + 0.16, -0.22, -0.208, p["brass"])
    side.box(u0, u1, y0 - 0.12, y0 + 0.012, -0.24, 0.02, trim)  # the threshold
    # The fanlight, with a lamp in the hall behind it.
    side.pane(a, b, top + 0.08, y1 - 0.07, -0.26, p["lamplit"])
    side.pane(a, b, top + 0.08, y1 - 0.07, -0.2, p["panes"])
    for i in range(1, 4):
        q = a + (b - a) * i / 4
        side.box(q - 0.012, q + 0.012, top + 0.08, y1 - 0.07, -0.215, -0.18, p["sashwork"])
    # Pilasters, an entablature and a small hood on brackets.
    for q in (u0 - 0.26, u1 + 0.04):
        side.box(q, q + 0.22, 0.0, y1, -0.05, 0.09, trim)
        side.box(q - 0.03, q + 0.25, 0.0, y0 + 0.2, 0.0, 0.13, trim)
        side.box(q - 0.025, q + 0.245, y1 - 0.12, y1 - 0.03, 0.0, 0.125, trim)
        side.box(q + 0.05, q + 0.17, y0 + 0.32, y1 - 0.24, 0.09, 0.105, trim)
        side.box(q + 0.04, q + 0.18, y1 + 0.05, y1 + 0.3, 0.1, 0.26, trim)
        side.box(q + 0.06, q + 0.16, y1 - 0.02, y1 + 0.05, 0.1, 0.18, trim)
    side.box(u0 - 0.3, u1 + 0.3, y1 - 0.012, y1 + 0.3, -0.2, 0.1, trim)
    side.box(u0 - 0.38, u1 + 0.38, y1 + 0.3, y1 + 0.37, 0.0, 0.36, trim)
    side.box(u0 - 0.43, u1 + 0.43, y1 + 0.37, y1 + 0.43, 0.0, 0.42, trim)
    e.kit.lettering(str(h.number), 0.17, lambda u, v, d: side.at(c + u, y1 + 0.075 + v, 0.101 + d), p["brass" if h.trim != "lime" else "iron"], bold=0.004, depth=0.012, back=0.0)
    # Steps, up to the sill.
    n = max(1, round(y0 / 0.17))
    for k in range(n):
        deep = 0.14 + 0.3 * (n - k)
        w = 0.72 + 0.04 * (n - k)
        a, b = side.at(c - w, 0.0, 0.0), side.at(c + w, y0 * (k + 1) / n, deep)
        e.solid("stone", [min(q) for q in zip(a, b)], [max(q) for q in zip(a, b)], STONE if h.trim != "brown" else 0x8A6A58)
    if n > 2:  # iron rails beside a stoop
        for q in (c - 0.74, c + 0.74):
            foot, high = side.at(q, 0.95, 0.12 + 0.3 * n), side.at(q, y0 + 0.95, 0.1)
            e.kit.rod(foot, high, 0.022, p["iron"], 8)
            for t in range(6):
                d = 0.2 + (0.3 * n - 0.1) * t / 5
                y = 0.95 + (y0) * (1 - (d - 0.1) / (0.3 * n + 0.02))
                e.kit.rod(side.at(q, max(0.0, y - 0.95), d), side.at(q, y, d), 0.012, p["iron"], 6)
            for t in range(n):  # stops players along the slope; shots pass between the bars
                near, far = 0.12 + 0.3 * t if t else 0.0, 0.12 + 0.3 * (t + 1) + (0.03 if t == n - 1 else 0.0)
                lo, hi = side.at(q - 0.03, 0.0, near), side.at(q + 0.03, 0.95 + y0 * (n - t) / n, far)
                e.wall([min(v) for v in zip(lo, hi)], [max(v) for v in zip(lo, hi)])
    lantern(e, p, side, u1 + 0.62 if c < side.long - 1.7 else u0 - 0.62, y0 + 1.85)


def lantern(e, p, side, u, y):
    side.box(u - 0.05, u + 0.05, y + 0.02, y + 0.2, 0.0, 0.02, p["iron"])
    side.box(u - 0.015, u + 0.015, y + 0.24, y + 0.27, 0.0, 0.2, p["iron"])
    side.box(u - 0.09, u + 0.09, y + 0.17, y + 0.2, 0.08, 0.26, p["iron"])
    side.box(u - 0.05, u + 0.05, y + 0.2, y + 0.24, 0.12, 0.22, p["iron"])
    side.box(u - 0.055, u + 0.055, y - 0.08, y + 0.17, 0.115, 0.225, p["lamp_on"])
    for a in (u - 0.075, u + 0.06):
        for d in (0.095, 0.23):
            side.box(a, a + 0.015, y - 0.1, y + 0.17, d, d + 0.015, p["iron"])
    side.box(u - 0.08, u + 0.08, y - 0.12, y - 0.08, 0.09, 0.25, p["iron"])


def cornice(side, p, kind, y, mat, u0=0.0, u1=None):
    u1 = side.long if u1 is None else u1
    side.box(u0, u1, y - 0.5, y - 0.42, 0.0, 0.05, mat)
    side.box(u0, u1, y - 0.12, y - 0.04, 0.0, 0.34, mat)
    side.box(u0, u1, y - 0.04, y + 0.03, 0.0, 0.42, mat)
    side.box(u0, u1, y - 0.42, y - 0.12, 0.0, 0.03, mat)
    if kind == "brackets":
        n = max(3, round((u1 - u0) / 0.9))
        for i in range(n + 1):
            c = min(max(u0 + (u1 - u0) * i / n, u0 + 0.08), u1 - 0.08)
            side.box(c - 0.07, c + 0.07, y - 0.3, y - 0.12, 0.03, 0.29, mat)
            side.box(c - 0.055, c + 0.055, y - 0.46, y - 0.3, 0.03, 0.17, mat)
        for i in range(n):
            a, b = u0 + (u1 - u0) * i / n + 0.16, u0 + (u1 - u0) * (i + 1) / n - 0.16
            side.box(a, b, y - 0.37, y - 0.17, 0.03, 0.05, mat)
    else:
        side.box(u0, u1, y - 0.2, y - 0.12, 0.0, 0.2, mat)
        n = round((u1 - u0) / 0.21)
        for i in range(n):
            c = u0 + (i + 0.5) * (u1 - u0) / n
            side.box(c - 0.055, c + 0.055, y - 0.31, y - 0.2, 0.03, 0.14, mat)


def bay_window(e, p, lot, h, rng, side, c, floors):
    """A canted bay in painted wood over two floors."""
    wide, deep, cant = 2.5, 0.72, 0.62
    a, b = c - wide / 2, c + wide / 2
    pts = [side.at(a, 0, 0.0), side.at(a + cant, 0, deep), side.at(b - cant, 0, deep), side.at(b, 0, 0.0)]
    flat = [(q[0], q[2]) for q in pts]
    mat, frame = p["sashwork"], p["sashwork"]
    tops = [1.15 + k * h.storey for k in range(floors)]
    end = tops[-1] + 1.95 + 0.42
    for q0, q1 in zip(flat, flat[1:]):
        s = Side(lot, q0, q1)
        s.box(0.0, s.long, 0.0, 0.32, -0.1, 0.05, p[h.trim])
        low = 0.32
        for sill in tops:
            s.box(0.0, s.long, low, sill, -0.12, 0.0, mat)
            s.box(0.12, s.long - 0.12, low + 0.14, sill - 0.2, 0.0, 0.014, mat)
            s.box(0.17, s.long - 0.17, low + 0.19, sill - 0.25, 0.014, 0.024, mat)
            for u in (0.0, s.long - 0.09):
                s.box(u, u + 0.09, sill, sill + 1.95, -0.12, 0.02, mat)
            window(s, p, rng, 0.09, s.long - 0.09, sill, sill + 1.95, frame, (2 if s.long > 1 else 1, 1), None, 0.06)
            s.box(-0.02, s.long + 0.02, sill - 0.07, sill, -0.05, 0.07, mat)
            low = sill + 1.95
        s.box(0.0, s.long, low, end, -0.12, 0.0, mat)
        s.box(-0.05, s.long + 0.05, end - 0.1, end, -0.1, 0.12, mat)
        s.box(-0.08, s.long + 0.08, end, end + 0.06, -0.1, 0.18, p["lead"])
    # A lead roof that slopes back to the wall, and a body that stops rounds.
    ring = [(q[0], end + 0.05, q[2]) for q in pts]
    up = [side.at(a + 0.35, end + 0.42, 0.0), side.at(b - 0.35, end + 0.42, 0.0)]
    lot.faces(p["lead"], ring + up, [(0, 1, 4), (1, 2, 5, 4), (2, 3, 5)])
    lo, hi = side.at(a + 0.3, 0.0, 0.0), side.at(b - 0.3, end, deep)
    e.solid("wood", [min(q) for q in zip(lo, hi)], [max(q) for q in zip(lo, hi)], 0xEDE9DE, True)


def balcony(e, p, side, u0, u1, y):
    side.box(u0, u1, y - 0.14, y, 0.0, 0.75, p["lime"])
    side.box(u0 - 0.04, u1 + 0.04, y - 0.05, y + 0.012, 0.0, 0.8, p["lime"])
    for u in (u0 + 0.25, (u0 + u1) / 2, u1 - 0.35):
        side.box(u, u + 0.12, y - 0.32, y - 0.14, 0.0, 0.5, p["lime"])
        side.box(u + 0.01, u + 0.11, y - 0.5, y - 0.32, 0.0, 0.24, p["lime"])
    iron, top = p["iron"], y + 0.92
    for d0, d1, a, b in ((0.7, 0.735, u0, u1), (0.0, 0.7, u0, u0 + 0.035), (0.0, 0.7, u1 - 0.035, u1)):
        side.box(a, b, top, top + 0.035, d0, d1, iron)
        side.box(a, b, y + 0.09, y + 0.115, d0, d1, iron)
        side.box(a, b, top - 0.16, top - 0.14, d0, d1, iron)
    n = round((u1 - u0) / 0.12)
    for i in range(n + 1):
        u = u0 + (u1 - u0 - 0.018) * i / n
        side.box(u, u + 0.018, y, top, 0.708, 0.726, iron)
        if i < n and i % 2:  # rings between the bars
            c = u + (u1 - u0) / n
            side.box(u + 0.018, c, top - 0.09, top - 0.075, 0.71, 0.724, iron)
    for k in range(1, 6):
        for u in (u0 + 0.008, u1 - 0.026):
            side.box(u, u + 0.018, y, top, k * 0.117, k * 0.117 + 0.018, iron)
    lo, hi = side.at(u0, y - 0.14, 0.0), side.at(u1, y, 0.75)
    e.solid("stone", [min(q) for q in zip(lo, hi)], [max(q) for q in zip(lo, hi)], STONE, True)


# --- Roofs -----------------------------------------------------------------
def slates(lot, p, rng, a, b, c, d, rows):
    """Slates on the slope from the foot a-b to the head d-c."""
    mix = lambda q, r, t: tuple(x + (y - x) * t for x, y in zip(q, r))  # noqa: E731
    u = [b[i] - a[i] for i in range(3)]
    v = [d[i] - a[i] for i in range(3)]
    n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
    long = math.sqrt(sum(q * q for q in n))
    n = [q / long for q in n]
    lift = lambda q, t: tuple(q[i] + n[i] * t for i in range(3))  # noqa: E731
    count = max(2, round(math.dist(a, b) / 0.27))
    for r in range(rows):
        l0, l1, r0, r1 = mix(a, d, r / rows), mix(a, d, (r + 1) / rows), mix(b, c, r / rows), mix(b, c, (r + 1) / rows)
        edges = [0.0, *((i + (0.5 if r % 2 else 0.0)) / count for i in range(0 if r % 2 else 1, count)), 1.0]
        for s, t in zip(edges, edges[1:]):
            low = 0.028 + rng.uniform(0, 0.008)
            q = [lift(mix(l0, r0, s), low), lift(mix(l0, r0, t - 0.006 / count), low), lift(mix(l1, r1, t - 0.006 / count), 0.006), lift(mix(l1, r1, s), 0.006), mix(l0, r0, s), mix(l0, r0, t)]
            lot.faces(rng.choice(p["slate"]), q, [(0, 1, 2, 3), (4, 5, 1, 0)])


def mansard(e, p, lot, h, rng, y):
    high, run = 2.5, 0.95
    z0, z1 = h.z0, h.z1
    foot, head_ = FRONT + 0.05, FRONT + 0.05 - run
    # On a street corner the slope turns with the wall.
    s0, s1 = run if h.north else 0.0, run if h.corner else 0.0
    e0, e1 = 0.05 if h.north else 0.0, 0.05 if h.corner else 0.0
    slates(lot, p, rng, (foot, y, z1 - e1), (foot, y, z0 + e0), (head_, y + high, z0 + e0 + s0), (head_, y + high, z1 - e1 - s1), 11)
    if h.corner:
        slates(lot, p, rng, (BACK, y, z1 - e1), (foot, y, z1 - e1), (head_, y + high, z1 - e1 - s1), (BACK, y + high, z1 - e1 - s1), 11)
    if h.north:
        slates(lot, p, rng, (foot, y, z0 + e0), (BACK, y, z0 + e0), (BACK, y + high, z0 + e0 + s0), (head_, y + high, z0 + e0 + s0), 11)
    lot.box((BACK, y, z0 + 0.02 + s0), (head_, y + high - 0.02, z1 - 0.02 - s1), p["clay"], ("-y",))
    lot.box((BACK - 0.05, y + high - 0.02, z0 + 0.01 + s0), (head_ + 0.06, y + high + 0.06, z1 - 0.01 - s1), p["lead"])
    for z, turn, tip in ((z0 + e0, 1, h.north), (z1 - e1, -1, h.corner)):
        if tip:  # lead along the hip, and brick at the back where the slope ends
            e.kit.rod((foot, y + 0.03, z), (head_, y + high + 0.03, z + turn * run), 0.05, p["lead"], 8)
            gable_end = [(BACK, y, z), (BACK, y, z + turn * run), (BACK, y + high, z + turn * run)]
            lot.faces(p["clay"], gable_end, [(0, 1, 2), (2, 1, 0)])
    for z, s in ((z0, 1), (z1, -1)):  # brick between the roofs, up to a coping
        if h.north if s > 0 else h.corner:
            continue
        w = 0.24 * s
        for t in range(8):
            a = t / 8
            lot.box((head_ - 0.02, y + high * a, z), (foot - run * a + 0.1, y + high * (a + 1 / 8), z + w), p["clay"], ("-x",))
        lot.box((BACK, y + high, z), (head_ + 0.12, y + high + 0.3, z + w), p["clay"])
        lot.box((BACK, y + high + 0.3, z - 0.02 * s), (head_ + 0.16, y + high + 0.37, z + w * 1.15), p["lime"])
    e.solid("roof", (BACK, y, z0), (head_ + 0.4, y + high, z1), 0x3D4149, True)
    at = [(Side(lot, (FRONT - 0.22, z1), (FRONT - 0.22, z0)), h.wide * t) for t in (0.27, 0.73)]
    if h.corner:
        at += [(Side(lot, (BACK, z1 - 0.22), (FRONT, z1 - 0.22)), FRONT - BACK - t) for t in (6.5, 2.4)]
    if h.north:
        at += [(Side(lot, (FRONT, z0 + 0.22), (BACK, z0 + 0.22)), t) for t in (2.4, 6.5)]
    for s, c in at:  # dormers
        a, b, q0, q1 = c - 0.55, c + 0.55, y + 0.5, y + 1.9
        mat = p["sashwork"]
        for u0, u1 in ((a - 0.12, a), (b, b + 0.12)):
            s.box(u0, u1, q0 - 0.1, q1 + 0.08, -1.0, 0.02, mat)
        s.box(a, b, q1, q1 + 0.08, -1.0, 0.02, mat)
        window(s, p, rng, a, b, q0, q1, mat, (2, 1), mat, 0.1)
        peak = q1 + 0.62
        lot.faces(mat, [s.at(a - 0.12, q1 + 0.08, 0.02), s.at(b + 0.12, q1 + 0.08, 0.02), s.at(c, peak - 0.06, 0.02)], [(0, 1, 2)])
        for u, v in ((a - 0.24, c), (b + 0.24, c)):  # its small roof and the edge boards
            f0, f1 = s.at(u, q1 + 0.04, 0.14), s.at(v, peak, 0.14)
            g0, g1 = s.at(u, q1 + 0.04, -1.1), s.at(v, peak, -1.1)
            under = lambda q: (q[0], q[1] - 0.07, q[2])  # noqa: E731
            quad = (0, 1, 3, 2) if u < v else (1, 0, 2, 3)
            lot.faces(p["lead"], [f0, f1, g0, g1], [quad, quad[::-1]])
            lot.faces(mat, [f0, f1, under(f1), under(f0)], [(0, 1, 2, 3), (3, 2, 1, 0)])


def gable(e, p, lot, h, side, y, color):
    """A stepped gable with a pitched roof behind it."""
    steps, rise = 5, 0.72
    for k in range(steps):
        a = 0.45 + k * (h.wide / 2 - 0.95) / (steps - 1) if k else 0.0
        side.brick(e, a, h.wide - a, y + k * rise, y + (k + 1) * rise, -WALL, 0.0, color)
        nxt = 0.45 + (k + 1) * (h.wide / 2 - 0.95) / (steps - 1) if k < steps - 1 else None
        spans = ((a, nxt), (h.wide - nxt, h.wide - a)) if nxt is not None else ((a, h.wide - a),)
        for q0, q1 in spans:
            side.box(q0 - 0.04, q1 + 0.04, y + (k + 1) * rise, y + (k + 1) * rise + 0.09, -WALL - 0.04, 0.07, p["lime"])
    c = h.wide / 2
    side.box(c - 0.28, c + 0.28, y + steps * rise + 0.09, y + steps * rise + 0.3, -WALL + 0.02, 0.02, p["lime"])
    e.kit.ball(side.at(c, y + steps * rise + 0.45, -WALL / 2), 0.17, p["lime"], sides=14)
    peak = y + steps * rise - 0.55
    zc = (h.z0 + h.z1) / 2
    x = FRONT - WALL
    rng = random.Random("gable roof")
    slates(lot, p, rng, (x, y + 0.02, h.z0 + 0.1), (BACK, y + 0.02, h.z0 + 0.1), (BACK, peak, zc), (x, peak, zc), 14)
    slates(lot, p, rng, (BACK, y + 0.02, h.z1 - 0.1), (x, y + 0.02, h.z1 - 0.1), (x, peak, zc), (BACK, peak, zc), 14)
    lot.faces(p["clay"], [(BACK, y, h.z0 + 0.1), (BACK, y, h.z1 - 0.1), (BACK, peak, zc)], [(0, 1, 2)])
    lot.box((BACK - 0.03, peak - 0.03, zc - 0.09), (x, peak + 0.07, zc + 0.09), p["lead"])


def chimney(e, p, lot, x, z, y0, y1, pots=3):
    long = 0.32 * pots + 0.2
    lot.box((x - 0.3, y0, z - long / 2), (x + 0.3, y1, z + long / 2), p["stack"], ("-y",))
    lot.box((x - 0.36, y1 - 0.34, z - long / 2 - 0.06), (x + 0.36, y1 - 0.24, z + long / 2 + 0.06), p["stack"])
    lot.box((x - 0.38, y1, z - long / 2 - 0.08), (x + 0.38, y1 + 0.09, z + long / 2 + 0.08), p["lime"])
    for i in range(pots):
        q = z + (i - (pots - 1) / 2) * 0.33
        e.kit.lathe([(0.12, 0.0), (0.1, 0.08), (0.095, 0.38), (0.125, 0.42), (0.125, 0.46), (0.08, 0.46), (0.07, 0.2)], (x, y1 + 0.09, q), (0, 1, 0), p["pot"], sides=12)


# --- A house ---------------------------------------------------------------
def house(e, p, lot, h, rng):
    brick = h.wall if isinstance(h.wall, int) else PLUM
    side = Side(lot, (FRONT, h.z1), (FRONT, h.z0))
    trim, frame = p[h.trim], p["darkwork" if h.trim == "brown" else "sashwork"]
    entry = 1.02 if h.stoop else 0.34
    eave = 1.15 + (h.floors - 1) * h.storey + 1.85 + 1.0  # the top of the front wall
    ys = [1.15 + k * h.storey + (0.35 if h.stoop and not k else 0.0) for k in range(h.floors)]
    margin = 0.95 if h.shutters else 0.62
    step = (h.wide - 2 * margin) / h.bays
    centres = [margin + (i + 0.5) * step for i in range(h.bays)]
    if h.bay is not None:
        centres[h.bay] += 0.22 if h.bay == 0 else -0.22
    half = 0.48 if not h.shutters else 0.43
    holes, windows = [], []
    for k, y in enumerate(ys):
        for i, c in enumerate(centres):
            if h.bay == i and k < 2:
                continue
            if k == 0 and i == h.door:
                holes.append((c - 0.56, c + 0.56, entry, entry + 2.72))
                continue
            tall = 1.95 if k == 0 else 1.85 if k < h.floors - 1 or h.floors < 3 else 1.6
            y0 = y - 0.62 if h.balcony and k == 1 and i == 1 else y
            holes.append((c - half, c + half, y0, y + tall))
            windows.append((k, i, c, y0, y + tall))
    # The house itself: its top is the roof, its sides stand over lower neighbours.
    base = eave - 0.35 if h.roof == "flat" else eave
    corner = WALL if h.corner else 0.0
    e.solid("facade", (BACK, 0.0, h.z0 + (WALL if h.north else 0.0)), (FRONT - WALL, base, h.z1 - corner), brick)
    wall(e, p, side, h.wall, 0.0, eave, holes)
    if not isinstance(h.wall, int):
        e.solid("stucco", (FRONT - WALL, 0.0, h.z0), (FRONT, eave, h.z1), 0xE4E0D6, True)
    edges = sorted([(c - 0.82, c + 0.82) for c in (centres[h.door],)] + ([(centres[h.bay] - 1.25, centres[h.bay] + 1.25)] if h.bay is not None else []))
    u = 0.0
    for a, b in (*edges, (h.wide, h.wide)):  # the stone foot of the wall
        if a > u:
            side.box(u, a, 0.0, 0.5, 0.0, 0.06, trim)
            side.box(u, a, 0.5, 0.55, 0.0, 0.035, trim)
        u = b
    band = 1.15 + h.storey - 0.55
    if h.rustic:  # a ground floor of cut blocks
        for k in range(1, 8):
            y = 0.55 + (band - 0.55) * k / 8
            cuts = sorted((q[0], q[1]) for q in holes if q[2] < y < q[3])
            u = 0.0
            for a, b in (*cuts, (h.wide, h.wide)):
                if a > u:
                    side.box(u, a, y - 0.012, y + 0.012, 0.0, 0.012, p["groove"])
                u = b
    if not h.stoop:
        a = centres[h.bay] + 1.25 if h.bay is not None and h.bay == 0 else 0.0
        b = centres[h.bay] - 1.25 if h.bay else h.wide
        for a, b in ((a, b), (centres[h.bay] + 1.25, h.wide)) if h.bay else ((a, b),):
            side.box(a, b, band, band + 0.16, 0.0, 0.06, trim)
            side.box(a, b, band + 0.16, band + 0.2, 0.0, 0.1, trim)
    if h.bands:
        for y in (ys[1] + 0.9, ys[2] - 0.35, ys[2] + 0.85):
            cuts = sorted([(q[0] - 0.02, q[1] + 0.02) for q in holes if q[2] - 0.2 < y < q[3] + 0.3] + ([(centres[h.bay] - 1.3, centres[h.bay] + 1.3)] if y < ys[1] + 2.6 else []))
            u = 0.0
            for a, b in (*cuts, (h.wide, h.wide)):
                if a > u:
                    side.box(u, a, y, y + 0.12, 0.0, 0.02, trim)
                u = b
    if h.quoins:
        quoins(side, h.wide if h.north else 0.0, eave - 0.55, trim, h.north)
    for k, i, c, y0, y1 in windows:
        window(side, p, rng, c - half, c + half, y0, y1, frame, (2, 1) if k else (2, 2), trim)
        head(side, p, h.head, c - half, c + half, y1, trim)
        if h.shutters and k and not (h.balcony and k == 1 and i == 1):
            shutters(side, p, c - half, c + half, y0, y1, p[h.shutters])
        if h.boxes and k == 1:
            flowers(side, p, rng, c - half - 0.02, c + half + 0.02, y0)
    door(e, p, side, h, rng, centres[h.door], entry, entry + 2.72)
    if h.bay is not None:
        bay_window(e, p, lot, h, rng, side, centres[h.bay], 2)
    if h.balcony:
        balcony(e, p, side, centres[1] - 1.15, centres[1] + 1.15, ys[1] - 0.62)
    if h.corner or h.north:
        end_wall(e, p, lot, h, rng, eave, trim, frame)
    # Rainwater, down one edge of the front.
    if not h.corner:
        x = FRONT + 0.1
        e.kit.rod((x, 0.12, h.z1 - 0.12), (x, eave - 0.45, h.z1 - 0.12), 0.04, p["iron"], 8)
        lot.box((x - 0.1, eave - 0.6, h.z1 - 0.21), (x + 0.09, eave - 0.36, h.z1 - 0.03), p["iron"])
        for y in (1.2, 3.6, 6.0, 8.4, 10.8):
            if y < eave - 0.8:
                lot.box((x - 0.1, y, h.z1 - 0.175), (x + 0.05, y + 0.05, h.z1 - 0.065), p["iron"])
    if h.cornice != "none":
        cornice(side, p, h.cornice, eave, trim, -0.42 if h.corner else 0.0, h.wide + 0.42 if h.north else None)
    if h.roof == "mansard":
        mansard(e, p, lot, h, rng, eave + 0.03)
    elif h.roof == "gable":
        gable(e, p, lot, h, side, eave, h.wall)
    else:
        flat_roof(e, p, lot, h, rng, base, eave)
    top = {"flat": eave + 1.0, "mansard": eave + 3.5, "gable": eave + 4.2}[h.roof]
    chimney(e, p, lot, -50.4 if h.roof != "gable" else -52.6, h.z0 + 0.62, base - 0.2, top, 3 + h.number % 2)
    rear(p, lot, h, rng, brick)


def quoins(side, at, top, mat, flip=False):
    y, k = 0.56, 0
    while y + 0.3 < top:
        w = 0.42 if k % 2 else 0.27
        a, b = (at - w, at) if flip else (at, at + w)
        side.box(a, b, y, y + 0.29, 0.0, 0.03, mat)
        y, k = y + 0.31, k + 1


def end_wall(e, p, lot, h, rng, eave, trim, frame):
    """A corner house's side on Main Street."""
    a, b = ((FRONT, h.z0), (BACK, h.z0)) if h.north else ((BACK, h.z1), (FRONT, h.z1))
    side = Side(lot, a, b)
    long = side.long
    at = (lambda u0, u1: (long - u1, long - u0)) if h.north else (lambda u0, u1: (u0, u1))  # from the back corner
    holes = [(*at(c - 0.48, c + 0.48), 1.15 + k * h.storey, 1.15 + k * h.storey + (1.95, 1.85, 1.6, 1.6)[k]) for k in range(h.floors) for c in (long - 6.85, long - 4.3, long - 1.75)]
    # The front wall takes the corner itself.
    skip = WALL if h.north else 0.0
    bare = Side(lot, (a[0] - skip, a[1]), b if h.north else (b[0] - WALL, b[1]))
    wall(e, p, bare, h.wall, 0.0, eave, [(q[0] - skip, q[1] - skip, *q[2:]) for q in holes])
    band = 1.15 + h.storey - 0.55
    for out, y0, y1 in ((0.06, 0.0, 0.5), (0.035, 0.5, 0.55), (0.06, band, band + 0.16), (0.1, band + 0.16, band + 0.2)):
        side.box(*at(0.0, long + out), y0, y1, 0.0, out, trim)
    for u0, u1, y0, y1 in holes:
        window(side, p, rng, u0, u1, y0, y1, frame, (2, 1) if y0 > 2 else (2, 2), trim)
        head(side, p, h.head, u0, u1, y1, trim)
    for u, flip in ((0.0, False), (long, True)):
        quoins(side, u, eave - 0.55, trim, flip)
    cornice(side, p, h.cornice, eave, trim, 0.0, long)
    lantern(e, p, side, at(long - 3.025, long - 3.025)[0], 2.55)


def flat_roof(e, p, lot, h, rng, y, top):
    lot.box((BACK + 0.2, y, h.z0 + 0.2), (FRONT - WALL, y + 0.03, h.z1 - 0.2), p["roofing"], ("-y",))
    for lo, hi in (((BACK, y, h.z0), (FRONT - WALL, top + 0.12, h.z0 + 0.2)), ((BACK, y, h.z1 - 0.2), (FRONT - WALL, top + 0.12, h.z1)), ((BACK, y, h.z0 + 0.2), (BACK + 0.2, top + 0.12, h.z1 - 0.2))):
        lot.box(lo, hi, p["clay"], ("-y",))
        lot.box((lo[0] - 0.03, hi[1], lo[2] - 0.01), (hi[0] + 0.0, hi[1] + 0.07, hi[2] + 0.01), p["lime"])
    x, z = -51.8, (h.z0 + h.z1) / 2 + 0.8  # the stair's hatch
    lot.box((x - 0.8, y, z - 0.9), (x + 0.8, y + 1.0, z + 0.9), p["lead"], ("-y",))
    lot.box((x - 0.86, y + 1.0, z - 0.96), (x + 0.86, y + 1.07, z + 0.96), p["iron"])


def rear(p, lot, h, rng, brick):
    """Plain windows towards the street behind."""
    side = Side(lot, (BACK, h.z0), (BACK, h.z1))
    for k in range(h.floors):
        for i in range(h.bays):
            c, y = h.wide * (i + 0.5) / h.bays, 1.15 + k * h.storey
            side.box(c - 0.58, c + 0.58, y - 0.12, y + 1.95, 0.0, 0.05, p["lime"])
            side.pane(c - 0.48, c + 0.48, y, y + 1.8, 0.075, p["lamplit" if rng.random() < 0.15 else "room"])
            side.box(c - 0.48, c + 0.48, y + 0.88, y + 0.94, 0.075, 0.095, p["sashwork"])
    side.box(0.0, h.wide, h.floors * h.storey + 0.35, h.floors * h.storey + 0.6, 0.0, 0.16, p["lime"])


# --- The street behind -------------------------------------------------------
def boulevard(p, lot):
    """Two lanes each way between kerbs at x -71 and -56.9, up to the junction."""
    y = -0.03  # on the map's asphalt
    for x in (-64.07, -63.83):
        for a, b in ((-230.0, -10.6), (11.65, 230.0)):
            lot.box((x - 0.05, y, a), (x + 0.05, y + 0.012, b), p["mark"], ("-y",))
    for x in (-67.48, -60.43):
        for k in range(58):
            z = -230.0 + k * 8
            if -14.0 < z < 12.0:
                continue
            lot.box((x - 0.05, y, z), (x + 0.05, y + 0.012, z + 3.0), p["mark"], ("-y",))
