"""The offices and their car park behind the Embassy's Back Street wall.

make-embassy-railway.py builds them with `make(env, p)`, where `env` is that
script's own namespace. Four blocks of different height and depth stand in one
row: dark brick with wrap-round corner windows, a pleated glass link, a
concrete frame with the entrance, and red brick below a flat roof that sails
out. Dark steel windows and concrete edges tie them together. The north side
faces the Embassy and carries the detail.
"""

import math
import random
from types import SimpleNamespace

from embassy_hospital import Lot

UMBER, RED, ORANGE = 0x2F5663, 0xA04A34, 0xC9683C  # brick
FIRST, STOREY, TALL = 5.2, 3.7, 2.35  # first sill, floor to floor, window height
PAVED = 0.14


class Side:
    """An upright side from `a` to `b`, left to right as seen from outside."""

    def __init__(self, lot, a, b):
        self.lot, self.a = lot, a
        self.long = math.hypot(b[0] - a[0], b[1] - a[1])
        self.dir = ((b[0] - a[0]) / self.long, (b[1] - a[1]) / self.long)

    def at(self, u, y, d=0.0):
        dx, dz = self.dir
        return (self.a[0] + dx * u - dz * d, y, self.a[1] + dz * u + dx * d)

    def pane(self, u0, u1, y0, y1, d, mat):
        self.lot.faces(mat, [self.at(u0, y0, d), self.at(u1, y0, d), self.at(u1, y1, d), self.at(u0, y1, d)], [(0, 1, 2, 3)])

    def box(self, u0, u1, y0, y1, d0, d1, mat):
        v = [self.at(u, y, d) for d in (d0, d1) for y in (y0, y1) for u in (u0, u1)]
        self.lot.faces(mat, v, [(4, 5, 7, 6), (0, 4, 6, 2), (5, 1, 3, 7), (6, 7, 3, 2), (0, 1, 5, 4)])

    def brick(self, e, u0, u1, y0, y1, d0, d1, color):
        """A map solid, so it wears the game's own brick."""
        p, q = self.at(u0, y0, d0), self.at(u1, y1, d1)
        if max(abs(v) for v in self.dir) > 0.999:
            e.solid("facade", [min(a, b) for a, b in zip(p, q)], [max(a, b) for a, b in zip(p, q)], color)
            return
        turn = math.atan2(-self.dir[1], self.dir[0]) / 2
        e.SOLIDS.append({"name": "facade", "pos": [round((a + b) / 2, 4) for a, b in zip(p, q)], "rot": [0.0, round(math.sin(turn), 7), 0.0, round(math.cos(turn), 7)],
                         "size": [round(u1 - u0, 4), round(y1 - y0, 4), round(d1 - d0, 4)], "color": color})


def make(env, p):
    e = SimpleNamespace(**env)
    import bpy

    rng = random.Random(1907)
    m = e.kit.material
    p.update(
        frame=m("Office steel", 0x1E2225, 0.4, 0.45), night=m("Office glass", 0x3E5A67, 0.25, 0.06),
        panes=[m(f"Office glass {i}", c, 0.25, 0.06) for i, c in enumerate((0x5B7F93, 0x4E7084, 0x6A8EA1, 0x43616F))],
        drape=m("Office blinds", 0xB9BCB6, 0.0, 0.4), lit=m("Offices with a lamp on", 0x4E4234, 0.0, 0.3, glow=(0.05, 0.034, 0.018)),
        tube=m("Office lamps", 0xF0E6CC, 0.0, 0.4, glow=(0.6, 0.52, 0.38)), cast=m("Office concrete", 0xB9B8B2, 0.0, 0.88),
        cast2=m("Office concrete joints", 0x7C7C78, 0.0, 0.9), sill=m("Umber sills", 0x4A3C36, 0.0, 0.85),
        warm=m("Office walls", 0xC79E78, 0.0, 0.8, glow=(0.1, 0.064, 0.036)), plain=m("Office ceilings", 0xDAD6CC, 0.0, 0.8, glow=(0.07, 0.062, 0.05)),
        gravel=m("Office roof", 0x7F7B73, 0.0, 0.95), plant=m("Office roof plant", 0x8F9498, 0.3, 0.55),
        letter=m("Office sign", 0xF1F0EC, 0.0, 0.5, glow=(0.24, 0.24, 0.23)), gold=m("Office emblem", 0xC49A4A, 0.6, 0.35),
        tar=m("Bay paint", 0xC9C5B6, 0.0, 0.8), tyre=m("Parked tyres", 0x17181A, 0.0, 0.9), screen=m("Parked car glass", 0x1B2429, 0.1, 0.08),
        cars=[m(f"Parked car {i}", c, 0.25, 0.35) for i, c in enumerate((0x24272B, 0xC9CBCC, 0x8C9094, 0x6E1F1E, 0x25405F, 0xE3E3DF, 0x3D4A40))],
    )
    lot = Lot(bpy)
    signs(e, p)
    umber(e, p, lot, rng)
    pleats(e, p, lot, rng)
    entrance(e, p, lot, rng)
    red(e, p, lot, rng)
    forecourt(e, p, lot, rng)
    parking(e, p, lot, rng)
    lot.flush()


def signs(e, p):
    north = lambda x, y, z: lambda u, v, d: (x - u, y + v, z - d)  # noqa: E731
    text = e.kit.lettering
    text("NORTHGATE", 1.25, north(-1.5, 24.1, 64.0), p["letter"], bold=0.02, spacing=1.15, depth=0.16, back=0.03)
    text("NORTHGATE", 0.5, north(5.0, 2.35, 63.68), p["gold"], bold=0.008, spacing=1.1, depth=0.05, back=0.0)
    text("OFFICES", 0.26, north(5.0, 1.85, 63.68), p["frame"], bold=0.004, spacing=1.3, depth=0.03, back=0.0)


def lights(side, p, rng, u0, u1, y0, y1, nx, ny, d, bar=0.035, middle=None):
    """A steel window: panes of slightly different glass behind its bars."""
    w, h = (u1 - u0) / nx, (y1 - y0) / ny
    roll = rng.random() if ny > 1 else 1.0  # the shop windows stay clear
    side.pane(u0, u1, y0, y1, d, p["night"])
    for i in range(nx):
        for k in range(ny):
            side.pane(u0 + i * w, u0 + (i + 1) * w, y0 + k * h, y0 + (k + 1) * h, d + 0.012, rng.choice(p["panes"]))
    if roll < 0.2:
        side.pane(u0, u1, y0, y1, d + 0.024, p["lit"])
        for i in range(max(1, nx // 2)):
            a = u0 + (i + 0.5) * (u1 - u0) / max(1, nx // 2)
            side.pane(a - w * 0.6, a + w * 0.6, y1 - 0.42, y1 - 0.34, d + 0.036, p["tube"])
        for i in range(nx):  # desks, cupboards and people's coats against the light
            side.pane(u0 + i * w, u0 + (i + 1) * w, y0, y0 + (y1 - y0) * rng.uniform(0.1, 0.42), d + 0.036, p["night"])
    elif roll < 0.5:
        for i in range(nx):  # blinds, let down bay by bay
            if rng.random() < 0.7:
                side.pane(u0 + i * w, u0 + (i + 1) * w, y1 - (y1 - y0) * rng.uniform(0.15, 0.65), y1, d + 0.024, p["drape"])
    for i in range(nx + 1):
        c = u0 + i * w
        t = bar if 0 < i < nx else bar * 1.6
        side.box(max(u0, c - t), min(u1, c + t), y0, y1, d, d + 0.09, p["frame"])
    for k in range(ny + 1):
        c = y0 + k * h
        t = bar if 0 < k < ny else bar * 1.6
        side.box(u0, u1, max(y0, c - t), min(y1, c + t), d, d + 0.075, p["frame"])
    if middle:
        side.box(u0, u1, middle - 0.3, middle + 0.3, d, d + 0.11, p["frame"])


def simple(side, p, rng, floors, count, first=FIRST):
    """Windows on the sides that hardly show."""
    step = side.long / count
    for k in range(floors):
        for i in range(count):
            a = (i + 0.5) * step
            y = first + k * STOREY
            side.pane(a - step * 0.3, a + step * 0.3, y, y + 2.1, 0.03, rng.choice(p["panes"]))
            side.box(a - step * 0.3, a + step * 0.3, y + 1.0, y + 1.06, 0.03, 0.06, p["frame"])


def coping(lot, points, y, mat, thick=0.14, out=0.08, wide=0.6):
    """A flat edge round the top of a wall through `points`, seen left to right."""
    for a, b in zip(points, points[1:]):
        s = Side(lot, a, b)
        s.box(-out, s.long + out, y, y + thick, -wide, out, mat)


def umber(e, p, lot, rng):
    x0, x1, z0, z1, top = -51.0, -21.0, 62.0, 81.0, 21.2
    north, west = Side(lot, (x1, z0), (x0, z0)), Side(lot, (x0, z0), (x0, z1))
    lot.box((x0 + 0.56, 0, z0 + 0.56), (x1 - 0.06, top - 1.0, z1 - 0.06), p["gravel"], ("-y",))
    crown = FIRST + 3 * STOREY + TALL + 0.35
    for s, piers, nx in ((north, (0.65, 6.6, 12.5, 18.4, 24.3), 5), (west, (5.4, 10.0, 14.6, 18.35), 4)):
        corner = s is north
        start, end = (0.0, s.long) if corner else (0.5, s.long)
        for c in piers:  # broad piers stand proud from the ground to the crown
            s.brick(e, c - 0.65, c + 0.65, 0.0, crown, -0.5, 0.0, UMBER)
        s.brick(e, start, end, crown, top, -0.5, 0.0, UMBER)
        for y in (top - 0.75, top - 1.15):  # fine lines cut in the crown
            s.box(start, end, y, y + 0.05, -0.02, 0.012, p["sill"])
        edges = list(piers) + [s.long] if corner else [0.0, *piers]
        for a, b in zip(edges, edges[1:]):
            wrap = b == s.long if corner else a == 0.0
            u0, u1 = a + (0.65 if corner or a else 0.0), b - (0.0 if corner and wrap else 0.65)
            # Brick between the floors lies back from the piers.
            q0, q1 = (u0, u1 - 0.22) if corner and wrap else (0.72, u1) if wrap else (u0, u1)
            g0, g1 = (u0, u1 - 0.42) if corner and wrap else (0.42, u1) if wrap else (u0, u1)
            s.brick(e, q0, q1, 3.7, FIRST, -0.72, -0.22, UMBER)
            for k in range(1, 4):
                s.brick(e, q0, q1, FIRST + (k - 1) * STOREY + TALL, FIRST + k * STOREY, -0.72, -0.22, UMBER)
            s.brick(e, q0, q1, crown - 0.35, crown, -0.72, -0.22, UMBER)
            for k in range(4):
                y = FIRST + k * STOREY
                lights(s, p, rng, g0, g1, y, y + TALL, nx if b - a > 5 else 4, 3, -0.42)
                s.box(q0, q1, y - 0.1, y, -0.42, -0.14, p["sill"])
            lights(s, p, rng, g0, g1, 0.35, 3.7, 3, 1, -0.42, 0.05)
            s.box(q0, q1, 0.0, 0.35, -0.5, -0.3, p["sill"])
            s.box(q0 - 0.1, q1 + 0.1, 3.55, 3.75, -0.42, 0.9, p["frame"])  # a steel canopy
        for c in piers[:4]:  # small lamps on the piers
            s.box(c - 0.09, c + 0.09, crown + 0.25, crown + 0.42, 0.0, 0.22, p["frame"])
    east, south = Side(lot, (x1, z1), (x1, z0)), Side(lot, (x0, z1), (x1, z1))
    east.brick(e, 0.0, east.long - 0.5, 0.0, top, -0.5, 0.0, UMBER)
    south.brick(e, 0.5, south.long - 0.5, 0.0, top, -0.5, 0.0, UMBER)
    simple(south, p, rng, 4, 8)
    coping(lot, [(x1, z0), (x0, z0), (x0, z1), (x1, z1), (x1, z0)], top, p["frame"])
    boxes(lot, p, ((-44.0, 73.0, 6.0, 5.0, 2.8), (-32.0, 70.0, 3.0, 3.0, 1.5), (-28.0, 76.0, 4.0, 2.4, 1.8)), top - 1.0)


def boxes(lot, p, spots, y):
    """Machines on a roof, with dark slats towards the Embassy."""
    for x, z, w, t, h in spots:
        lot.box((x - w / 2, y, z - t / 2), (x + w / 2, y + h, z + t / 2), p["plant"], ("-y",))
        for k in range(int(h / 0.3) - 1):
            lot.box((x - w / 2 + 0.2, y + 0.3 + k * 0.3, z - t / 2 - 0.03), (x + w / 2 - 0.2, y + 0.42 + k * 0.3, z - t / 2), p["frame"], ("+z",))


def pleats(e, p, lot, rng):
    """The glass link, folded like a screen."""
    x0, x1, z, top, folds = -21.0, -12.0, 67.2, 17.0, 4
    lot.box((x0 + 0.01, 0, z + 0.1), (x1 - 0.01, top - 0.2, 80.0), p["gravel"], ("-y",))
    step = (x1 - x0) / folds
    edge = [(x1, z)]
    for i in range(folds):
        a = x1 - i * step
        edge += [(a - step * 0.72, z - 1.5), (a - step, z)]
    for a, b in zip(edge, edge[1:]):
        s = Side(lot, a, b)
        for k in range(4):
            y0, y1 = 0.3 + k * 4.0, 0.3 + (k + 1) * 4.0
            half = s.long / 2 if s.long > 1.8 else s.long
            for u in (0.0, half)[:1 if half == s.long else 2]:
                roll = rng.random()
                s.pane(u, u + half, y0, y1, 0.0, p["lit"] if roll < 0.16 else rng.choice(p["panes"]))
                if roll < 0.16:
                    s.pane(u + 0.15, u + half - 0.15, y1 - 0.6, y1 - 0.52, 0.02, p["tube"])
            s.box(0.0, s.long, y0 - 0.09, y0 + 0.09, 0.0, 0.05, p["frame"])
            if half < s.long:
                s.box(half - 0.025, half + 0.025, y0, y1, 0.0, 0.045, p["frame"])
        for u in (0.0, s.long):
            s.box(u - 0.045, u + 0.045, 0.0, top, -0.03, 0.07, p["frame"])
        s.box(0.0, s.long, top - 0.7, top + 0.12, -0.1, 0.09, p["frame"])
        s.box(0.0, s.long, 0.0, 0.3, -0.1, 0.07, p["cast"])
    n = len(edge)  # the lid over the folds
    v = [(x, top + 0.1, q) for x, q in edge] + [(x0, top + 0.1, 80.0), (x1, top + 0.1, 80.0)]
    lot.faces(p["frame"], v, [(i, n + 1, i + 1) for i in range(0, n - 1)] + [(n + 1, n, n - 1)])
    lot.faces(p["frame"], v, [(i + 1, n + 1, i) for i in range(0, n - 1)] + [(n - 1, n, n + 1)])
    e.solid("glass", (x0 + 0.02, 0, z), (x1 - 0.02, top, 79.9), 0x27323A, True)


def entrance(e, p, lot, rng):
    """The concrete frame: whole floors behind glass, and the way in."""
    x0, x1, z0, z1, top = -12.0, 9.0, 64.0, 82.0, 25.3
    s = Side(lot, (x1, z0), (x0, z0))
    deep, floors = 5.6, 6
    levels = [0.14] + [4.4 + k * STOREY for k in range(floors)]
    lot.box((x0, 0, z0 + deep), (x1, top - 0.9, z1), p["cast"], ("-y",))
    for a, b in ((x0, x0 + 0.5), (x1 - 0.5, x1)):  # the flanks, with joints
        lot.box((a, 0, z0), (b, top, z0 + deep), p["cast"], ("-y", "+z"))
    for y in range(4, 25, 4):
        for x, d in ((x0 - 0.012, 0), (x1, 0)):
            lot.box((x, y, z0 + 0.02), (x + 0.012, y + 0.04, z1 - 0.02), p["cast2"])
    lot.box((x0 + 0.5, levels[-1], z0), (x1 - 0.5, top, z0 + 0.6), p["cast"])
    lot.box((x0, top - 0.9, z1 - 0.4), (x1, top, z1), p["cast"])
    for a, b in ((x0, x0 + 0.4), (x1 - 0.4, x1)):
        lot.box((a, top - 0.9, z0 + deep), (b, top, z1 - 0.4), p["cast"])
    bays = [0.5, 7.0, 14.0, 20.5]
    for u in bays[1:3]:
        s.box(u - 0.3, u + 0.3, 0.0, levels[-1], -0.7, 0.0, p["cast"])
    for y in (levels[-1] + 0.08, top - 0.62):
        s.box(0.0, s.long, y, y + 0.04, -0.01, 0.012, p["cast2"])
    for k in range(floors):
        y0, y1 = levels[k], levels[k + 1]
        s.box(0.5, 20.5, y1 - 0.4, y1, -deep, -0.62, p["plain"])
        s.box(0.5, 20.5, y0 - 0.001, y0 + 0.02, -deep, -0.62, p["cast2"])
        for i, (u0, u1) in enumerate(zip(bays, bays[1:])):
            u0, u1 = u0 + (0.3 if i else 0.0), u1 - (0.3 if i < 2 else 0.0)
            back = p["warm"] if (i + k) % 3 else p["plain"]
            s.pane(u0 - 0.3, u1 + 0.3, y0, y1 - 0.4, -deep + 0.03, back)
            for q in range(3):  # lamps, in rows across the ceiling
                for r in range(2):
                    c = u0 + (q + 0.5) * (u1 - u0) / 3
                    s.box(c - 0.08, c + 0.08, y1 - 0.5, y1 - 0.44, -2.4 - r * 2.3, -1.0 - r * 2.3, p["tube"])
            if not k:
                continue
            furnish(s, p, rng, u0, u1, y0)
            low = y0 + 0.75
            n = 6
            w = (u1 - u0) / n
            s.pane(u0, u1, y0 - 0.4, low, -0.5, p["night"])  # a dark band hides each floor
            s.pane(u0, u1, low, y1 - 0.4, -0.5, p["clear"])
            for j in range(n + 1):
                c = u0 + j * w
                s.box(max(u0, c - 0.035), min(u1, c + 0.035), y0 - 0.4, y1 - 0.4, -0.5, -0.36, p["frame"])
            for c in (y0 - 0.36, low, y1 - 0.44):
                s.box(u0, u1, c - 0.04, c + 0.04, -0.5, -0.38, p["frame"])
            if rng.random() < 0.6:
                a = rng.randrange(n - 1)
                s.pane(u0 + a * w, u0 + (a + 2) * w, y1 - rng.uniform(0.9, 1.9), y1 - 0.4, -0.54, p["drape"])
        if k == floors - 1:
            s.box(0.5, 20.5, y1 - 0.45, y1 + 0.02, -0.62, -0.4, p["frame"])
    # Ground floor: a pale wall with the name, the doors, and a lobby window.
    s.box(0.5, 6.7, 0.0, 4.0, -0.6, -0.32, p["drape"])
    ring = [(s.at(0.95 + 0.42 * math.cos(math.tau * k / 6), 2.15 + 0.42 * math.sin(math.tau * k / 6), -0.28)) for k in range(7)]
    for a, b in zip(ring, ring[1:]):
        e.beam(a, b, 0.05, 0.05, p["gold"], bevel=0.0)
    for u0, u1, n in ((7.3, 13.7, 6), (14.3, 20.5, 4)):
        s.pane(u0, u1, 0.14, 4.0, -0.5, p["clear"])
        for j in range(n + 1):
            c = u0 + j * (u1 - u0) / n
            s.box(max(u0, c - 0.04), min(u1, c + 0.04), 0.14, 4.0, -0.5, -0.36, p["frame"])
        for y in (0.2, 2.85, 3.94):
            s.box(u0, u1, y - 0.06, y + 0.06, -0.5, -0.38, p["frame"])
    s.box(7.0, 14.0, 3.0, 3.2, -0.5, 1.8, p["frame"])
    for u in (9.45, 10.55, 11.55):
        s.box(u - 0.02, u + 0.02, 0.9, 2.0, -0.36, -0.28, p["steel"])
    e.glow("box", s.at(10.5, 2.98, 0.7), (5.4, 0.03, 0.14), (1.0, 0.93, 0.8), 2.0)
    lot.box(s.at(8.8, 0.14, -4.4), s.at(12.6, 1.25, -3.5), p["oak"])
    for u in (7.0, 14.0):  # potted trees beside the doors
        c = s.at(u, 0.14, 0.75)
        e.lathe([(0.0, 0.0), (0.34, 0.0), (0.46, 0.75), (0.4, 0.75), (0.38, 0.66), (0.0, 0.66)], c, (0, 1, 0), p["oak"], 18)
        e.PLANTS.append({"name": "privet", "pos": [round(c[0], 3), 0.76, round(c[2], 3)], "scale": 0.95, "yaw": rng.uniform(0, math.tau)})
    simple(Side(lot, (x0, z1), (x1, z1)), p, rng, 5, 6)
    coping(lot, [(x1, z0), (x0, z0), (x0, z1), (x1, z1), (x1, z0)], top, p["frame"], 0.1, 0.05)
    boxes(lot, p, ((-6.0, 76.0, 8.0, 5.0, 3.0), (4.5, 74.0, 3.0, 4.0, 1.8)), top - 0.9)
    lot.box((-3.0, top, 78.0), (-2.92, top + 7.0, 78.08), p["steel"])
    e.solid("concrete", (x0, 0, z0 + 0.5), (x1, top, z1), 0xA3A39F, True)


def furnish(s, p, rng, u0, u1, y):
    """Desks with screens, a cupboard, now and then a plant."""
    u = u0 + 0.8
    while u < u1 - 1.4:
        d = -rng.uniform(1.6, 2.4)
        s.box(u, u + 1.5, y + 0.7, y + 0.75, d - 0.75, d, p["oak"])
        for q in (u + 0.05, u + 1.4):
            s.box(q, q + 0.05, y, y + 0.7, d - 0.7, d - 0.05, p["frame"])
        s.box(u + 0.45, u + 1.05, y + 0.92, y + 1.3, d - 0.3, d - 0.26, p["frame"])
        s.box(u + 0.5, u + 0.95, y + 0.45, y + 1.05, d - 1.35, d - 1.27, p[rng.choice(("blue", "iron", "green"))])
        u += rng.uniform(1.9, 2.8)
    a = rng.uniform(u0, u1 - 1.6)
    s.box(a, a + 1.6, y, y + rng.uniform(1.2, 2.1), -5.5, -5.05, p[rng.choice(("oak", "shade", "white"))])


def red(e, p, lot, rng):
    # The tall block, its corner towards the railway cut off.
    x0, x1, z0, z1, cut, top = 19.0, 47.0, 62.0, 82.0, 4.0, 20.3
    line = [(x1, z1), (x1, z0 + cut), (x1 - cut, z0), (x0, z0), (x0, z1), (x1, z1)]
    pairs = [(FIRST, FIRST + 6.3), (FIRST + 2 * STOREY, FIRST + 2 * STOREY + 6.3)]
    sides = [Side(lot, a, b) for a, b in zip(line, line[1:])]
    core = [(x1 - 0.62, z1 - 0.62), (x1 - 0.62, z0 + cut + 0.26), (x1 - cut - 0.26, z0 + 0.62), (x0 + 0.1, z0 + 0.62), (x0 + 0.1, z1 - 0.62)]
    prism(lot, core, 0.0, top - 0.6, p["gravel"])
    for s, bays in ((sides[0], 3), (sides[1], 1), (sides[2], 4)):
        step = s.long / bays
        wide = 0.6
        for i in range(bays + 1):
            u0, u1 = max(0.0, i * step - wide), min(s.long, i * step + wide)
            if s is sides[1]:  # slim edges, so the corner is mostly glass
                u0, u1 = (0.0, 0.5) if not i else (s.long - 0.5, s.long)
            s.brick(e, u0, u1, 0.0, 4.4, -0.5, 0.03, ORANGE)
            s.brick(e, u0, u1, 4.4, top, -0.5, 0.0, RED)
        for i in range(bays):
            u0, u1 = i * step + wide, (i + 1) * step - wide
            if s is sides[1]:
                u0, u1 = 0.5, s.long - 0.5
            for y0, y1 in ((4.0, FIRST), (pairs[0][1], pairs[1][0]), (pairs[1][1], top)):
                s.brick(e, u0, u1, y0, y1, -0.5, -0.1, RED)
            for y0, y1 in pairs:
                lights(s, p, rng, u0, u1, y0, y1, 4, 6, -0.4, middle=(y0 + y1) / 2)
                s.box(u0, u1, y0 - 0.09, y0, -0.4, -0.02, p["cast"])
                s.box(u0, u1, y1, y1 + 0.18, -0.4, -0.06, p["cast"])
            lights(s, p, rng, u0, u1, 0.4, 4.0, 3, 1, -0.4, 0.055, middle=3.0)
            s.box(u0, u1, 0.0, 0.4, -0.45, -0.2, p["frame"])
    sides[3].brick(e, 0.5, sides[3].long, 0.0, top, -0.5, 0.0, RED)
    sides[4].brick(e, 0.5, sides[4].long - 0.5, 0.0, top, -0.5, 0.0, RED)
    simple(sides[4], p, rng, 4, 8)
    for s in sides:
        s.box(-0.02, s.long + 0.02, top, top + 0.14, -0.6, 0.06, p["cast"])
    # The top floor lies back, all glass, below a roof that sails out over it.
    b = 1.9
    inner = [(x1 - b, z1 - b), (x1 - b, z0 + cut + b * 0.42), (x1 - cut - b * 0.42, z0 + b), (x0 + b, z0 + b), (x0 + b, z1 - b), (x1 - b, z1 - b)]
    y0, y1 = top - 0.6, 24.1
    prism(lot, inner[:-1], y0, y1, p["night"])
    for a, c in zip(inner, inner[1:]):
        s = Side(lot, a, c)
        n = max(2, round(s.long / 1.5))
        for i in range(n):
            u = s.long * i / n
            bright = i % 7 in (2, 3, 4) and s.long > 12
            s.pane(u, u + s.long / n, y0 + 0.6, y1, 0.015, p["lit"] if bright else rng.choice(p["panes"]))
            if bright:
                s.pane(u + 0.2, u + s.long / n - 0.2, y1 - 0.75, y1 - 0.67, 0.03, p["tube"])
                s.pane(u, u + s.long / n, y0 + 0.6, y0 + 1.5, 0.03, p["night"])
            s.box(u - 0.04, u + 0.04, y0, y1, 0.0, 0.1, p["frame"])
        s.box(0.0, s.long, y0, y0 + 0.7, 0.0, 0.05, p["frame"])
        s.box(0.0, s.long, y1 - 0.35, y1, 0.0, 0.12, p["frame"])
    o = 0.9
    roof = [(x1 + o, z1 + o), (x1 + o, z0 + cut - o * 0.42), (x1 - cut + o * 0.42, z0 - o), (x0 - o, z0 - o), (x0 - o, z1 + o)]
    prism(lot, roof, y1, y1 + 0.16, p["frame"], True)
    small = [(x + (0.35 if x < 33 else -0.35), z + (0.35 if z < 72 else -0.35)) for x, z in roof]
    prism(lot, small, y1 + 0.16, y1 + 0.42, p["frame"])
    boxes(lot, p, ((28.0, 74.0, 7.0, 4.0, 2.2), (39.0, 72.0, 4.0, 3.0, 1.6)), y1 + 0.42)
    # A lower wing between the tall blocks, with a terrace on its roof.
    x0, x1, z0, z1, top = 9.0, 19.0, 66.0, 80.0, 16.0
    lot.box((x0 + 0.01, 0, z0 + 0.56), (x1 - 0.01, top - 0.8, z1 - 0.06), p["cast"], ("-y",))
    s = Side(lot, (x1, z0), (x0, z0))
    for c in (0.4, 5.0, 9.6):
        s.brick(e, c - 0.4, c + 0.4, 0.0, top - 0.8, -0.5, 0.0, RED)
    s.brick(e, 0.0, s.long, top - 0.8, top, -0.5, 0.0, RED)
    for u0, u1 in ((0.8, 4.6), (5.4, 9.2)):
        for k in range(4):
            a, b = (FIRST + (k - 1) * STOREY + TALL, min(top - 0.8, FIRST + k * STOREY)) if k else (3.9, FIRST)
            s.brick(e, u0, u1, a, b, -0.5, -0.1, RED)
            if k < 3:
                y = FIRST + k * STOREY
                lights(s, p, rng, u0, u1, y, y + TALL, 4, 3, -0.4)
                s.box(u0, u1, y - 0.09, y, -0.4, -0.02, p["cast"])
        lights(s, p, rng, u0, u1, 0.4, 3.9, 3, 1, -0.4, 0.055, middle=2.9)
        s.box(u0, u1, 0.0, 0.4, -0.45, -0.2, p["frame"])
    s.box(0.0, s.long, top, top + 0.12, -0.6, 0.06, p["cast"])
    for i in range(9):
        s.box(i * 1.25 - 0.02 if i else 0.0, i * 1.25 + 0.02, top + 0.12, top + 0.95, -0.32, -0.28, p["frame"])
    s.box(0.0, s.long, top + 0.92, top + 0.97, -0.33, -0.27, p["frame"])
    for i in range(7):
        e.PLANTS.append({"name": "privet", "pos": [round(x0 + 1.1 + i * 1.3, 3), round(top - 0.5, 3), z0 + 1.2], "scale": round(rng.uniform(0.75, 0.95), 3), "yaw": rng.uniform(0, math.tau)})
    lot.box((x0 + 0.4, top - 0.8, z0 + 0.7), (x1 - 0.4, top - 0.4, z0 + 1.7), p["oak"])
    back = Side(lot, (x0, z1), (x1, z1))
    back.brick(e, 0.0, back.long, 0.0, top, -0.5, 0.0, RED)
    simple(back, p, rng, 3, 3)
    # What rounds meet behind the glass.
    e.solid("glass", (19.6, 0, 66.2), (46.5, 24.1, 81.4), 0x27323A, True)
    e.solid("glass", (9.02, 0, 66.45), (18.98, 15.2, 79.4), 0x27323A, True)
    e.solid("glass", (-50.5, 0, 62.45), (-21.6, 20.2, 80.4), 0x27323A, True)


def prism(lot, points, y0, y1, mat, under=False):
    """An upright block over `points`, which run left to right seen from outside."""
    n = len(points)
    v = [(x, y0, z) for x, z in points] + [(x, y1, z) for x, z in points]
    f = [(i, (i + 1) % n, (i + 1) % n + n, i + n) for i in range(n)] + [tuple(range(n, 2 * n))]
    lot.faces(mat, v, f + ([tuple(reversed(range(n)))] if under else []))


def forecourt(e, p, lot, rng):
    e.solid("platform", (-54.6, -0.3, 59.3), (49.6, PAVED, 67.0), e.PAVING)
    lot.box((-54.6, -0.1, 59.14), (49.6, PAVED + 0.02, 59.3), p["concrete"])
    for i, x in enumerate((-46.5, -34.7, -16.5, 14.5, 25.0, 37.0)):
        yaw = rng.uniform(0, math.tau)
        z = 64.2 if x in (-16.5, 14.5) else 60.3
        e.TREES.append({"name": "linden", "pos": [x, 0.05, z], "rot": [0.0, round(math.sin(yaw / 2), 6), 0.0, round(math.cos(yaw / 2), 6)], "scale": [round(rng.uniform(0.85, 1.0), 3)] * 3})
        lot.box((x - 0.7, 0.1, z - 0.7), (x + 0.7, PAVED + 0.02, z + 0.7), p["earth"])
    for x0, x1 in ((-20.0, -13.0), (10.5, 18.0)):  # planted beds in the corners
        lot.box((x0, 0.1, 65.0), (x1, 0.5, 65.5), p["cast"])
        for i in range(int((x1 - x0) / 1.1)):
            e.PLANTS.append({"name": "privet", "pos": [round(x0 + 0.6 + i * 1.1, 3), 0.44, 65.25], "scale": round(rng.uniform(0.5, 0.65), 3), "yaw": rng.uniform(0, math.tau)})


def parking(e, p, lot, rng):
    """Three rows of bays along two lanes, reached from the street to the west."""
    x0, x1, z0, z1, y = -54.6, 49.6, 32.05, 59.14, 0.03
    e.GLOW.append({"material": {"color": 0xFFFFFF, "roughness": 0.8, "metallic": 0, "texture": "asphalt"}, "texture_repeats": [round((x1 - x0) / 6, 4), 0.1, round((z1 - z0) / 6, 4)],
                   "pos": [round((x0 + x1) / 2, 4), y - 0.1, round((z0 + z1) / 2, 4)], "rot": [0.0, 0.0, 0.0, 1.0], "shape": "box", "size": [round(x1 - x0, 4), 0.2, round(z1 - z0, 4)]})
    paint = lambda a, b, c, d: lot.box((a, y, c), (b, y + 0.012, d), p["tar"], ("-y",))  # noqa: E731
    wide, deep = 2.6, 5.0
    # (first z, last z, which way a car noses in, first and last bay)
    rows = [(32.5, 37.5, -1, -51.0, 48.0), (43.4, 48.4, 1, -45.0, 42.0), (48.4, 53.4, -1, -45.0, 42.0)]
    for a, b, nose, left, right in rows:
        n = int((right - left) / wide)
        for i in range(n + 1):
            x = left + i * wide
            paint(x - 0.05, x + 0.05, a, b)
            if i < n and rng.random() < 0.42 and not (nose < 0 and a > 40 and i % 11 == 5):
                car(lot, p, rng, x + wide / 2 + rng.uniform(-0.12, 0.12), (a + b) / 2 + rng.uniform(-0.2, 0.2), nose)
        if a > 40 and nose > 0:
            paint(left, left + n * wide, b - 0.05, b + 0.05)
    # Kerbed ends to the middle rows, with a shrub or two.
    for x in (-46.4, 42.0):
        lot.box((x - 0.6, 0.0, 43.6), (x + 0.8, 0.17, 53.2), p["concrete"], ("-y",))
        lot.box((x - 0.45, 0.17, 43.8), (x + 0.65, 0.19, 53.0), p["earth"], ("-y",))
        for i in range(6):
            e.PLANTS.append({"name": "privet", "pos": [x + 0.1, 0.12, round(44.6 + i * 1.5, 3)], "scale": round(rng.uniform(0.6, 0.8), 3), "yaw": rng.uniform(0, math.tau)})
    # Arrows down the lanes: east along the wall, back west by the offices.
    for z, way in ((40.45, 1), (56.3, -1)):
        for x in range(-40, 41, 16):
            paint(*sorted((x - way * 1.2, x + way * 0.4)), z - 0.07, z + 0.07)
            tip = [(x + way * 1.3, y + 0.012, z), (x + way * 0.4, y + 0.012, z - 0.42), (x + way * 0.4, y + 0.012, z + 0.42)]
            lot.faces(p["tar"], tip, [(0, 1, 2) if way > 0 else (0, 2, 1)])
    # The way in and out, with a stop line for those who leave.
    paint(-53.9, -53.6, 53.6, 58.9)
    for x0_, x1_, c, d in ((x0, x0 + 0.16, 32.05, 37.3), (x0, x0 + 0.16, 43.6, 53.2), (x1 - 0.16, x1, 32.05, 59.14)):
        lot.box((x0_, -0.05, c), (x1_, 0.15, d), p["concrete"], ("-y",))
    for x in (-32.0, -2.0, 28.0):
        e.lathe([(0.0, 0.0), (0.11, 0.0), (0.07, 6.4), (0.0, 6.4)], (x + 1.3, y, 48.4), (0, 1, 0), p["frame"], 10)
        for s in (-1, 1):
            lot.box((x + 1.2, 6.35, 48.4 + min(0, s * 1.3)), (x + 1.4, 6.45, 48.4 + max(0, s * 1.3)), p["frame"])
            e.glow("box", (x + 1.3, 6.33, 48.4 + s * 1.0), (0.16, 0.03, 0.5), (1.0, 0.94, 0.82), 2.0)


def car(lot, p, rng, x, z, nose):
    """A plain parked car: a lofted body, a glazed cabin and four wheels."""
    mat = rng.choice(p["cars"])
    k = rng.uniform(0.94, 1.06)
    at = lambda u, y, w: (x + w, 0.03 + y, z + nose * u * k)  # noqa: E731

    def hull(rings, skin):
        v = [at(u, y, w) for u, low, high, half, shoulder in rings for y, w in ((low, -half), (low + (high - low) * 0.55, -half - 0.03), (high, -shoulder), (high, shoulder), (low + (high - low) * 0.55, half + 0.03), (low, half))]
        f = []
        for i in range(len(rings) - 1):
            for j in range(5):
                a = i * 6 + j
                f.append((a, a + 1, a + 7, a + 6))
        f += [(5, 4, 3, 2, 1, 0), tuple(len(v) - 6 + j for j in range(6))]
        if nose > 0:
            f = [tuple(reversed(q)) for q in f]
        lot.faces(skin, v, f)

    hull([(-2.15, 0.36, 0.74, 0.74, 0.66), (-2.0, 0.26, 0.90, 0.83, 0.74), (-1.2, 0.22, 0.96, 0.87, 0.78), (0.9, 0.22, 0.92, 0.87, 0.78), (1.9, 0.26, 0.76, 0.82, 0.72), (2.12, 0.36, 0.60, 0.72, 0.64)], mat)
    hull([(-1.75, 0.86, 0.92, 0.70, 0.68), (-1.05, 0.86, 1.40, 0.72, 0.56), (0.2, 0.86, 1.42, 0.72, 0.56), (1.0, 0.86, 0.94, 0.70, 0.66)], p["screen"])
    hull([(-1.0, 1.36, 1.425, 0.57, 0.52), (0.18, 1.38, 1.445, 0.57, 0.52)], mat)
    for u in (-1.32, 1.32):
        for s in (-1, 1):
            c = [(u + 0.31 * math.cos(math.tau * i / 10), 0.31 + 0.31 * math.sin(math.tau * i / 10)) for i in range(10)]
            v = [at(a, b, s * w) for w in (0.7, 0.905) for a, b in c]
            f = [(i, (i + 1) % 10, (i + 1) % 10 + 10, i + 10) for i in range(10)] + [tuple(range(10, 20))]
            if s * nose > 0:
                f = [tuple(reversed(q)) for q in f]
            lot.faces(p["tyre"], v, f)
    for s in (-1, 1):
        lot.box(at(2.02, 0.56, s * 0.42), at(2.135, 0.66, s * 0.66), p["white"])
        lot.box(at(-2.16, 0.62, s * 0.42), at(-2.05, 0.74, s * 0.66), p["red"])
