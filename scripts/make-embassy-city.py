#!/usr/bin/env python3
"""Generate assets/embassy-city.glb: the city beyond the Embassy's walls.

Run from the repository root: python3 scripts/make-embassy-city.py

Row houses with pale flat roofs stand in long blocks, with trees along the
streets and in the yards. The avenue continues the map's Main Street (along
x) and ends in a downtown skyline to the west (-x). It is scenery only: it
stands outside the perimeter walls, casts no shadows and has no collision.

Detail falls with distance from the map. The mesh is split into tiles, so
the game can cull what is out of view, and colour lives in COLOR_0, so one
material draws nearly everything. Origin: the map's world origin, in metres.
Pure Python with a fixed seed, so the model regenerates byte for byte.
"""

import json
import math
import random
import struct
from collections import defaultdict
from pathlib import Path

OUT = Path("assets/embassy-city.glb")
rng = random.Random(814)

# The map's own ground: nothing of the city may stand inside it.
X0, X1, Z0, Z1 = -55.0, 55.0, -70.0, 47.0
AVENUE, PITCH_Z = 0.5, 52.0  # Main Street's centre line and the next avenues
BOULEVARD = 2.0  # how much wider the street west of the map is (embassy_houses.py marks its lanes)
CROSS, PITCH_X = 62.0, 124.0  # the first cross street and the next ones
HALF_STREET, DEPTH = 7.0, 12.0
NEAR, MID, HOUSES, EDGE = 62.0, 150.0, 260.0, 600.0
DOWNTOWN = (-500.0, 0.0)
# The railway (make-embassy-railway.py) runs down the first street to the east:
# its bank from BANK, the street beside it up to KERB, and the hospital across.
BANK, KERB = 50.0, 78.0
TUNNEL = (55.0, 69.5, -5.2, 6.2)  # the road dips here, so the ground is open
INNER = (102.0, -17.0, 18.0)  # the rows on either side of Main Street start later
# The hospital's block (embassy_hospital.py) up to the lane behind it. What would
# stand there is still drawn from the seed and then dropped, so the rest of the
# city keeps its shape.
HOSPITAL = (KERB, 148.0, -44.5, 45.5)
# The offices (embassy_office.py) take the front row to the south and its street.
OFFICES = (-55.0, 50.0, 56.0, 82.9)
# The garage (embassy_garage.py) takes the yards behind the row to the north.
GARAGE = (-58.0, -16.0, -82.0, -64.0)
# and the five houses there, with their trees; the sixth gives up a strip.
GARAGE_BACK = (-58.0, -19.4, -95.9, -82.0)
# The streets one sees from the west end of Main Street (embassy_avenue.py):
# the ends of the blocks on the boulevard, and both sides of Main Street.
TERRACES = (-80.1, -69.0, -96.0, 97.0)
MAIN_N, MAIN_S = (-130.0, -69.0, -21.5, -3.0), (-120.3, -69.0, 4.0, 22.5)
DRIVE = (107.0, 121.0, -48.0, -44.0)  # its ambulances need the kerb
STATION = (34.0, -84.0)  # no trees from here to the bank
TILE = 200.0


def lin(rgb, shade=1.0):
    def one(v):
        v /= 255
        v = v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
        return min(255, max(0, round(255 * v * shade)))

    return (one(rgb >> 16 & 255), one(rgb >> 8 & 255), one(rgb & 255), 255)


BRICK = [0x70483B, 0x614136, 0x7A5144, 0x69493D, 0x523C34, 0x82675A, 0x8F7D68,
         0xA0937D, 0xABA391, 0x7F7B73, 0x625F5A, 0x845547, 0x6E6155]
ROOF = [0xC9C5BA, 0xD6D3C9, 0xB5B1A6, 0xA39E92, 0xBDB4A2, 0x8D8880, 0x6B6762, 0xCFC9BA]
TRIM = [0xD2C7B0, 0xBDB19A, 0x5B4A40, 0x3F4A46, 0xA89C86]
GLASS = [0x2B353C, 0x35424A, 0x232B31, 0x46545C, 0x59666B]
LEAF = [0x40542C, 0x4A5E31, 0x394D29, 0x526535, 0x435830, 0x334726]
CARS = [0x24272B, 0xC9CBCC, 0x8C9094, 0x6E1F1E, 0x25405F, 0xE3E3DF, 0x3D4A40]
TOWER_GLASS = [0x44627A, 0x3B566B, 0x557489, 0x35495B, 0x6A8596]
TOWER_STONE = [0xA59A8B, 0x8E6F5C, 0xB7AFA2, 0x7D6A5E, 0x9AA0A3]
STREET, WALK, YARD = 0x46484A, 0x9B968B, 0x5D6340

MATTE, SHINE = 0, 1


class Part:
    def __init__(self):
        self.pos, self.norm, self.tint, self.index = [], [], [], []

    def quad(self, points, normal, colors):
        base = len(self.pos)
        self.pos += points
        self.norm += [normal] * 4
        self.tint += colors
        self.index += [base, base + 1, base + 2, base, base + 2, base + 3]


tiles = defaultdict(Part)


def cleared(x, z):
    return any(a < x < b and c < z < e for a, b, c, e in (HOSPITAL, DRIVE, OFFICES, GARAGE, GARAGE_BACK, TERRACES, MAIN_N, MAIN_S))


def part(x, z, material=MATTE):
    return Part() if cleared(x, z) else tile(x, z, material)


def tile(x, z, material=MATTE):
    return tiles[(math.floor(x / TILE), math.floor(z / TILE), material)]


def wall_z(p, x0, x1, y0, y1, z, side, rgb, foot=1.0, shade=1.0):
    """A wall facing along z, darker at its foot by `foot`."""
    if side < 0:
        x0, x1 = x1, x0
    low, high = lin(rgb, shade * foot), lin(rgb, shade)
    p.quad([(x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z)],
           (0, 0, side), [low, low, high, high])


def wall_x(p, z0, z1, y0, y1, x, side, rgb, foot=1.0, shade=1.0):
    if side > 0:
        z0, z1 = z1, z0
    low, high = lin(rgb, shade * foot), lin(rgb, shade)
    p.quad([(x, y0, z0), (x, y0, z1), (x, y1, z1), (x, y1, z0)],
           (side, 0, 0), [low, low, high, high])


def mottled(p, along_x, a0, a1, y0, y1, at, side, rgb, foot=1.0):
    """A nearby wall in soft patches of weathered masonry: courses darken at
    the foot and streak a little below the cornice."""
    if (side < 0) == along_x:
        a0, a1 = a1, a0
    n, m = max(2, round(abs(a1 - a0) / 2)), max(2, round((y1 - y0) / 2))
    tone = [[rng.uniform(0.84, 1.1) for _ in range(m + 1)] for _ in range(n + 1)]
    for i in range(n + 1):
        tone[i][0] *= foot
        tone[i][m] *= 0.85

    def corner(i, j):
        a, y = a0 + (a1 - a0) * i / n, y0 + (y1 - y0) * j / m
        return ((a, y, at) if along_x else (at, y, a)), lin(rgb, tone[i][j])

    base = len(p.pos)
    for i in range(n + 1):
        for j in range(m + 1):
            point, tint = corner(i, j)
            p.pos.append(point)
            p.norm.append((0, 0, side) if along_x else (side, 0, 0))
            p.tint.append(tint)
    for i in range(n):
        for j in range(m):
            a = base + i * (m + 1) + j
            b = a + m + 1
            p.index += [a, b, b + 1, a, b + 1, a + 1]


def flat(p, x0, x1, z0, z1, y, rgb, shade=1.0):
    p.quad([(x0, y, z1), (x1, y, z1), (x1, y, z0), (x0, y, z0)],
           (0, 1, 0), [lin(rgb, shade)] * 4)


def box(p, x0, x1, y0, y1, z0, z1, rgb, top=None, foot=1.0):
    wall_z(p, x0, x1, y0, y1, z1, 1, rgb, foot)
    wall_z(p, x0, x1, y0, y1, z0, -1, rgb, foot)
    wall_x(p, z0, z1, y0, y1, x1, 1, rgb, foot)
    wall_x(p, z0, z1, y0, y1, x0, -1, rgb, foot)
    flat(p, x0, x1, z0, z1, y1, rgb if top is None else top)


def icosphere(level):
    t = (1 + 5**0.5) / 2
    v = [(-1, t, 0), (1, t, 0), (-1, -t, 0), (1, -t, 0), (0, -1, t), (0, 1, t),
         (0, -1, -t), (0, 1, -t), (t, 0, -1), (t, 0, 1), (-t, 0, -1), (-t, 0, 1)]
    f = [(0, 11, 5), (0, 5, 1), (0, 1, 7), (0, 7, 10), (0, 10, 11), (1, 5, 9), (5, 11, 4),
         (11, 10, 2), (10, 7, 6), (7, 1, 8), (3, 9, 4), (3, 4, 2), (3, 2, 6), (3, 6, 8),
         (3, 8, 9), (4, 9, 5), (2, 4, 11), (6, 2, 10), (8, 6, 7), (9, 8, 1)]

    def unit(p):
        n = math.sqrt(sum(c * c for c in p))
        return tuple(c / n for c in p)

    v = [unit(p) for p in v]
    for _ in range(level):
        seen, faces = {}, []

        def middle(a, b, seen=seen):
            key = (min(a, b), max(a, b))
            if key not in seen:
                v.append(unit(tuple((s + t) / 2 for s, t in zip(v[a], v[b]))))
                seen[key] = len(v) - 1
            return seen[key]

        for a, b, c in f:
            d, e, g = middle(a, b), middle(b, c), middle(c, a)
            faces += [(a, d, g), (b, e, d), (c, g, e), (d, e, g)]
        f = faces
    return v, f


BALL = [icosphere(0), icosphere(1)]


def blob(p, x, y, z, r, tall, rgb, level):
    """A clump of leaves: a lumpy ball, dark below and sunlit on top."""
    points, faces = BALL[level]
    base = len(p.pos)
    for n in points:
        k = r * rng.uniform(0.80, 1.16)
        p.pos.append((x + n[0] * k, y + n[1] * k * tall, z + n[2] * k))
        p.norm.append(n)
        p.tint.append(lin(rgb, (0.62 + 0.42 * (n[1] * 0.5 + 0.5)) * rng.uniform(0.78, 1.16)))
    p.index += [base + i for face in faces for i in face]


def leaves(p, x, y, z, r, tall, rgb, count, size):
    """Loose sprays of leaves that break up a crown's outline."""
    for _ in range(count):
        n = (rng.gauss(0, 1), rng.gauss(0, 1), rng.gauss(0, 1))
        k = math.sqrt(sum(c * c for c in n)) or 1
        n = tuple(c / k for c in n)
        q = r * rng.uniform(0.86, 1.2)
        c = (x + n[0] * q, y + n[1] * q * tall, z + n[2] * q)
        # Any two directions across a jittered outward normal.
        m = [n[i] + rng.uniform(-0.5, 0.5) for i in range(3)]
        k = math.sqrt(sum(v * v for v in m)) or 1
        m = [v / k for v in m]
        u = (m[2], 0, -m[0]) if abs(m[1]) < 0.9 else (1, 0, 0)
        k = math.sqrt(sum(v * v for v in u))
        u = [v / k for v in u]
        w = (m[1] * u[2] - m[2] * u[1], m[2] * u[0] - m[0] * u[2], m[0] * u[1] - m[1] * u[0])
        base, turn = len(p.pos), rng.uniform(0, math.tau)
        shade = (0.55 + 0.6 * (n[1] * 0.5 + 0.5)) * rng.uniform(0.6, 1.35)
        for i in range(3):
            a, l = turn + i * math.tau / 3, size * rng.uniform(0.6, 1.3)
            p.pos.append(tuple(c[j] + l * (math.cos(a) * u[j] + math.sin(a) * w[j]) for j in range(3)))
            p.norm.append(tuple(m))
            p.tint.append(lin(rgb, shade))
        a, b, c = (p.pos[base + i] for i in range(3))
        cross = [(b[i - 2] - a[i - 2]) * (c[i - 1] - a[i - 1]) - (b[i - 1] - a[i - 1]) * (c[i - 2] - a[i - 2])
                 for i in range(3)]
        out = sum(cross[i] * m[i] for i in range(3)) > 0
        p.index += [base, base + 1, base + 2] if out else [base, base + 2, base + 1]


def tree(x, z, size=1.0):
    if inside(x, z, 3.5):
        return
    p, d = part(x, z), away(x, z)
    h = rng.uniform(7.0, 11.0) * size
    r = h * rng.uniform(0.27, 0.34)
    rgb = rng.choice(LEAF)
    if d > MID:
        blob(p, x, h - r, z, r * 1.1, 0.95, rgb, 0)
        return
    box(p, x - 0.14, x + 0.14, 0, h - 1.4 * r, z - 0.14, z + 0.14, 0x4B4036)
    if d > NEAR:
        blob(p, x, h - r, z, r * 0.95, 0.95, rgb, 1)
        leaves(p, x, h - r, z, r, 0.95, rgb, 22, 0.8)
        return
    blob(p, x, h - r, z, r * 0.7, 1.0, rgb, 1)
    leaves(p, x, h - r, z, r * 0.85, 1.0, rgb, 70, 0.42)
    turn = rng.uniform(0, math.tau)
    for i in range(6):
        a = turn + i * math.tau / 6
        c = (x + math.cos(a) * r * 0.62, h - r * rng.uniform(0.8, 1.5), z + math.sin(a) * r * 0.62)
        size = r * rng.uniform(0.38, 0.56)
        blob(p, *c, size * 0.85, 0.85, rgb, 0)
        leaves(p, *c, size, 0.9, rgb, 30, 0.42)


def inside(x, z, margin=0.0):
    return X0 - margin < x < X1 + margin and Z0 - margin < z < Z1 + margin


def away(x, z):
    """Distance from the map's edge."""
    return math.hypot(max(X0 - x, 0, x - X1), max(Z0 - z, 0, z - Z1))


def windows_z(p, x0, x1, z, side, floors, rgb_trim, detail, ground=0.0):
    """Rows of windows on a facade: with sills and heads when `detail`."""
    n = max(2, round((x1 - x0) / 2.4))
    step = (x1 - x0) / n
    for floor in range(floors):
        y = ground + floor * 3.2 + 1.0
        for i in range(n):
            c = x0 + (i + 0.5) * step
            if detail:
                wall_z(p, c - 0.68, c + 0.68, y - 0.16, y + 1.94, z + side * 0.04, side, rgb_trim, 0.9)
            wall_z(p, c - 0.5, c + 0.5, y, y + 1.7, z + side * 0.09, side, rng.choice(GLASS))
            if detail:
                wall_z(p, c - 0.5, c + 0.5, y + 0.8, y + 0.9, z + side * 0.13, side, rgb_trim, 0.8)


def windows_x(p, z0, z1, x, side, floors, detail):
    n = max(2, round((z1 - z0) / 4.0))
    step = (z1 - z0) / n
    for floor in range(floors):
        y = floor * 3.2 + 1.0
        for i in range(n):
            c = z0 + (i + 0.5) * step
            if detail:
                wall_x(p, c - 0.66, c + 0.66, y - 0.16, y + 1.9, x + side * 0.04, side, 0xA89C86, 0.9)
            wall_x(p, c - 0.48, c + 0.48, y, y + 1.7, x + side * 0.09, side, rng.choice(GLASS))
            if detail:
                wall_x(p, c - 0.48, c + 0.48, y + 0.8, y + 0.9, x + side * 0.13, side, 0xA89C86, 0.8)


def water_tank(p, x, y, z):
    r, n = 1.35, 8
    for sx in (-0.8, 0.8):
        for sz in (-0.8, 0.8):
            box(p, x + sx - 0.08, x + sx + 0.08, y, y + 2.2, z + sz - 0.08, z + sz + 0.08, 0x3A3632)
    ring = [(x + r * math.cos(math.tau * i / n), z - r * math.sin(math.tau * i / n)) for i in range(n)]
    for i in range(n):
        (ax, az), (bx, bz) = ring[i], ring[(i + 1) % n]
        a = math.tau * (i + 0.5) / n
        side = (math.cos(a), 0, -math.sin(a))
        p.quad([(ax, y + 2.2, az), (bx, y + 2.2, bz), (bx, y + 4.8, bz), (ax, y + 4.8, az)],
               side, [lin(0x6B5442, 0.8)] * 2 + [lin(0x6B5442)] * 2)
        base = len(p.pos)
        p.pos += [(ax, y + 4.8, az), (bx, y + 4.8, bz), (x, y + 5.9, z)]
        p.norm += [(side[0] * 0.63, 0.777, side[2] * 0.63)] * 3
        p.tint += [lin(0x4A413A)] * 3
        p.index += [base, base + 1, base + 2]


def house(x0, x1, z0, z1, side, height, left, right, d):
    """One row house. `left` and `right` are the neighbours' heights."""
    p = part((x0 + x1) / 2, (z0 + z1) / 2)
    rgb, roof, trim = rng.choice(BRICK), rng.choice(ROOF), rng.choice(TRIM)
    floors = round((height - 0.9) / 3.2)
    front, back = (z1, z0) if side > 0 else (z0, z1)
    if d < 85:
        mottled(p, True, x0, x1, 0, height, front, side, rgb, 0.62)
    else:
        wall_z(p, x0, x1, 0, height, front, side, rgb, 0.62)
    rear = rgb if rng.random() < 0.6 else 0x8E867A
    if d < 85:
        mottled(p, True, x0, x1, 0, height, back, -side, rear, 0.62)
    else:
        wall_z(p, x0, x1, 0, height, back, -side, rear, 0.62)
    for x, s, other in ((x0, -1, left), (x1, 1, right)):
        if other < height - 0.05:
            if d < 85:
                mottled(p, False, z0, z1, other, height, x, s, rgb, 0.8 if other else 0.62)
            else:
                wall_x(p, z0, z1, other, height, x, s, rgb, 0.8 if other else 0.62)
            if other == 0 and d < MID:
                windows_x(p, z0, z1, x, s, floors, d < NEAR)
    if d > MID:
        flat(p, x0, x1, z0, z1, height, roof)
        if (AVENUE - front) * side < 0:
            return
        for floor in range(floors):  # one dark band stands for a storey's windows
            y = floor * 3.2 + 1.1
            wall_z(p, x0 + 0.7, x1 - 0.7, y, y + 1.5, front + side * 0.2, side, rgb, 1, 0.42)
        return
    detail = d < NEAR
    if (AVENUE - front) * side > 0 or detail:
        windows_z(p, x0, x1, front, side, floors, trim, detail)
    # Only backs that look towards the map show their windows.
    if (AVENUE - back) * -side > 0:
        windows_z(p, x0, x1, back, -side, floors, trim, detail)
    # The cornice over the street.
    a, b = sorted((front, front + side * 0.45))
    wall_z(p, x0, x1, height - 0.75, height + 0.12, front + side * 0.45, side, trim, 0.7)
    flat(p, x0, x1, a, b, height + 0.12, trim)
    if not detail:
        flat(p, x0, x1, z0, z1, height, roof)
    else:
        # A parapet round a sunken roof.
        t, y = 0.25, height - 0.5
        flat(p, x0 + t, x1 - t, z0 + t, z1 - t, y, roof)
        wall_z(p, x0 + t, x1 - t, y, height, z0 + t, 1, rgb, 0.8)
        wall_z(p, x0 + t, x1 - t, y, height, z1 - t, -1, rgb, 0.8)
        wall_x(p, z0 + t, z1 - t, y, height, x0 + t, 1, rgb, 0.8)
        wall_x(p, z0 + t, z1 - t, y, height, x1 - t, -1, rgb, 0.8)
        cap = 0xB3AA98
        flat(p, x0, x1, z0, z0 + t, height, cap)
        flat(p, x0, x1, z1 - t, z1, height, cap)
        flat(p, x0, x0 + t, z0 + t, z1 - t, height, cap)
        flat(p, x1 - t, x1, z0 + t, z1 - t, height, cap)
    base = height - (0.5 if detail else 0)
    if rng.random() < 0.55:  # the stair's bulkhead
        x, z = rng.uniform(x0 + 0.8, x1 - 3.0), (z0 + z1) / 2 + rng.uniform(-3, 1)
        box(p, x, x + 2.0, base, base + 2.4, z, z + 2.8, rgb, roof, 0.8)
    if rng.random() < 0.6:
        z = rng.uniform(z0 + 1, z1 - 2)
        box(p, x0 + 0.3, x0 + 0.9, base, height + 1.2, z, z + 1.2, 0x6E4A3C, 0x3A3431)
    if detail:
        for _ in range(rng.randrange(3)):
            x, z = rng.uniform(x0 + 1, x1 - 2), rng.uniform(z0 + 1, z1 - 2)
            box(p, x, x + rng.uniform(0.7, 1.2), base, base + rng.uniform(0.5, 1), z, z + 0.9, 0xA6A8A6)


def tower(x, z, w, deep, height, glassy, d):
    """A tall building: stacked floors, or curtain wall with dark bands."""
    p = part(x, z)
    x0, x1, z0, z1 = x - w / 2, x + w / 2, z - deep / 2, z + deep / 2
    rgb = rng.choice(TOWER_GLASS if glassy else TOWER_STONE)
    skin = part(x, z, SHINE) if glassy else p
    steps = [(0, height, 0)]
    if height > 60 and rng.random() < 0.5:
        cut = height * rng.uniform(0.7, 0.88)
        steps = [(0, cut, 0), (cut, height, rng.uniform(2, 4))]
    for y0, y1, inset in steps:
        a, b, c, e = x0 + inset, x1 - inset, z0 + inset, z1 - inset
        box(skin, a, b, y0, y1, c, e, rgb, 0x8E8E88, 0.8)
        pitch = 3.3 if d < 150 else 7.0
        band = pitch * (0.3 if glassy else 0.45)
        off = 0.12 if d < 150 else 0.3
        y = y0 + 1.6
        while y + band < y1 - 1:
            shade = rng.uniform(0.4, 0.62)
            for side, zz in ((1, e), (-1, c)):
                wall_z(skin, a + 1, b - 1, y, y + band, zz + side * off, side, rgb, 1, shade)
            for side, xx in ((1, b), (-1, a)):
                wall_x(skin, c + 1, e - 1, y, y + band, xx + side * off, side, rgb, 1, shade)
            y += pitch
    top = steps[-1][2]
    box(p, x - w * 0.22, x + w * 0.22, height, height + 4, z - deep * 0.2, z + deep * 0.2, 0x7D7E7C)
    if height > 105:
        box(p, x - 0.5, x + 0.5, height + 4, height + 4 + rng.uniform(12, 24), z - 0.5, z + 0.5, 0x5C6062)
    elif not glassy and height < 50 and top == 0:
        water_tank(p, x + w * 0.33, height, z + deep * 0.3)


def car(x, z, along_x):
    if inside(x, z, 3):
        return
    p, rgb = part(x, z), rng.choice(CARS)
    a, b = (2.2, 0.9) if along_x else (0.9, 2.2)
    box(p, x - a, x + a, 0.25, 0.95, z - b, z + b, rgb, None, 0.6)
    a, b = (1.2, 0.78) if along_x else (0.78, 1.2)
    box(p, x - a, x + a, 0.95, 1.5, z - b, z + b, 0x2A3238, rgb)


def row(x0, x1, z0, z1, side):
    """A terrace of houses facing `side`, now and then a taller block."""
    plots, x = [], x0
    storeys = rng.choice([3, 3, 3, 4])
    while x < x1 - 4:
        d = away(x, (z0 + z1) / 2)
        w = rng.uniform(5.6, 7.6) if d < HOUSES else rng.uniform(18, 30)
        if x1 - x - w < 5:
            w = x1 - x
        kind = rng.random()
        if kind < 0.05 and w < 9 and d < HOUSES:
            plots.append((x, x + w, 0))  # a gap with trees
        else:
            n = storeys if kind < 0.7 else rng.choice([2, 3, 4, 5])
            plots.append((x, x + w, n * 3.2 + 0.9 + rng.uniform(0, 0.5)))
        x += w
    for i, (a, b, h) in enumerate(plots):
        x, z = (a + b) / 2, (z0 + z1) / 2
        d = away(x, z)
        if h == 0:
            tree(x, z, 0.9)
            continue
        left = plots[i - 1][2] if i else 0
        right = plots[i + 1][2] if i + 1 < len(plots) else 0
        if d < HOUSES:
            if i and cleared((plots[i - 1][0] + a) / 2, z) and not cleared(x, z):
                # The first house after the hospital shows its side wall. Draw it as
                # it stood in the terrace, take that back, and draw it again.
                p, state = part(x, z), rng.getstate()
                lists = (p.pos, p.norm, p.tint, p.index)
                sizes = [len(v) for v in lists]
                house(a, b, z0, z1, side, h, left, right, d)
                after = rng.getstate()
                for v, n in zip(lists, sizes):
                    del v[n:]
                rng.setstate(state)
                beside = GARAGE_BACK[2] < z < GARAGE_BACK[3] and a < GARAGE_BACK[1] < b
                house(GARAGE_BACK[1] if beside else a, b, z0, z1, side, h, 0, right, d)
                rng.setstate(after)
            else:
                house(a, b, z0, z1, side, h, left, right, d)
        else:
            box(part(x, z), a + 0.1, b - 0.1, 0, h, z0, z1, rng.choice(BRICK), rng.choice(ROOF), 0.7)


def ground():
    p = part(1, 1)
    far = EDGE
    a, b, c, e = TUNNEL
    for x0, x1, z0, z1 in ((-far, far, -far, Z0), (-far, far, Z1, far), (-far, X0, Z0, Z1),
                           (X1, b, Z0, c), (X1, b, e, Z1), (b, far, Z0, Z1)):
        # Split long quads, so tiles stay cullable and fog shades evenly.
        nx, nz = max(1, round((x1 - x0) / TILE)), max(1, round((z1 - z0) / TILE))
        for i in range(nx):
            for j in range(nz):
                a, b = x0 + (x1 - x0) * i / nx, x0 + (x1 - x0) * (i + 1) / nx
                c, e = z0 + (z1 - z0) * j / nz, z0 + (z1 - z0) * (j + 1) / nz
                p = part((a + b) / 2, (c + e) / 2)
                flat(p, a, b, c, e, -0.05, STREET)


def city():
    ground()
    for i in range(-5, 5):
        # Blocks run between cross streets at x = -62, 62, 186, ...
        bx0 = -CROSS + PITCH_X * i + HALF_STREET
        bx1 = bx0 + PITCH_X - 2 * HALF_STREET
        if i == 0:
            bx1 = BANK
        if i == 1:
            bx0 = KERB
        for k in range(-12, 12):
            bz0 = AVENUE + PITCH_Z * k + HALF_STREET
            bz1 = bz0 + PITCH_Z - 2 * HALF_STREET
            cx, cz = (bx0 + bx1) / 2, (bz0 + bz1) / 2
            if math.hypot(cx, cz) > EDGE - 70:
                continue
            middle = bx0 < X1 and bx1 > X0
            rows = [(bz0 + 2.5, bz0 + 2.5 + DEPTH, -1), (bz1 - 2.5 - DEPTH, bz1 - 2.5, 1)]
            if middle:
                rows = [r for r in rows if r[1] < Z0 - 3 or r[0] > Z1 + 3]
                if not rows:
                    continue
                if bz0 < Z1 and bz1 > Z1:
                    bz0 = Z1 + 0.3
                if bz0 < Z0 < bz1:
                    bz1 = Z0 - 0.3
            p, d = tile(cx, cz), away(cx, cz)
            downtown = math.hypot((cx - DOWNTOWN[0]) / 1.0, (cz - DOWNTOWN[1]) / 2.0) < 105
            edge = bx0
            if i == 1 and HOSPITAL[2] < cz < HOSPITAL[3]:
                edge = HOSPITAL[1]
                p = part((edge + bx1) / 2, cz)
            flat(p, edge, bx1, bz0, bz1, 0.05, WALK)
            if downtown:
                continue
            flat(p, edge + 2.5, bx1 - 2.5, bz0 + 4, bz1 - 4, 0.12, YARD)
            for z0, z1, side in rows:
                inner = i == 1 and z0 < INNER[2] and z1 > INNER[1]
                start = INNER[0] if inner else bx0 + 2.5
                row(start, bx1 - 2.5, z0, z1, side)
                # Trees and parked cars along the street, out to where they show.
                z = (z1 + 1.6) if side > 0 else (z0 - 1.6)
                x = start + rng.uniform(1, 6)
                while x < bx1 - 3:
                    if away(x, z) < HOUSES + 60 and rng.random() < 0.72:
                        tree(x, z, 0.85)
                    x += rng.uniform(8, 13) * (1 if away(x, z) < MID else 1.7)
                x = start + 1.5
                while x < bx1 - 4:
                    if away(x, z) < NEAR + 40 and rng.random() < 0.7:
                        car(x, z + side * 2.2, True)
                    x += 5.6
            # Yards between the terraces.
            yard0, yard1 = bz0 + 5 + DEPTH, bz1 - 5 - DEPTH
            if middle and bz1 == Z0 - 0.3:
                yard0, yard1 = rows[0][1] + 3, Z0 - 4
            count = 11 if d < MID else 6 if d < HOUSES + 60 else 0
            for _ in range(count):
                if yard1 > yard0:
                    x, z = rng.uniform(bx0 + 6, bx1 - 6), rng.uniform(yard0, yard1)
                    if not (middle and x > STATION[0] and STATION[1] < z < 0):
                        tree(x, z, rng.uniform(0.8, 1.15))
    # Apartment blocks stand above the terraces here and there.
    for x, z, w, deep, h, glassy in (
        (-150, -128, 26, 14, 34, False), (-262, 78, 30, 15, 42, False), (-248, -178, 22, 15, 30, False),
        (134, 130, 28, 15, 31, False), (262, -128, 24, 15, 38, False), (30, 234, 30, 15, 36, False),
        (-100, 236, 24, 15, 29, False), (250, 78, 26, 15, 27, True), (20, -232, 28, 15, 33, False),
        (-330, -76, 26, 15, 52, True), (-340, 130, 28, 15, 48, False), (150, -284, 24, 15, 46, True),
        (350, 26, 24, 15, 41, False), (130, 336, 26, 15, 44, True),
    ):
        tower(x, z, w, deep, h, glassy, away(x, z))
    # Downtown closes the avenue in the west, tallest near the middle.
    for a in range(-1, 4):
        for b in range(-7, 8):
            x = DOWNTOWN[0] - 30 + a * 27 + rng.uniform(-5, 5)
            z = b * 27 + 13 + rng.uniform(-5, 5)
            if abs(z - AVENUE) < 21 or math.hypot(x, z) > EDGE - 20 or rng.random() < 0.2:
                continue
            peak = math.exp(-((abs(z) - 45) / 85) ** 2)
            h = 26 + peak * rng.uniform(25, 105) + rng.uniform(0, 18)
            tower(x, z, rng.uniform(15, 22), rng.uniform(15, 22), h, rng.random() < 0.62, 400)
    # A smaller centre to the north-east, so other views have a skyline too.
    for _ in range(12):
        a, r = rng.uniform(0, math.tau), rng.uniform(0, 75)
        x, z = 375 + math.cos(a) * r, -345 + math.sin(a) * r
        tower(x, z, rng.uniform(14, 20), rng.uniform(14, 20), rng.uniform(32, 82), rng.random() < 0.5, 400)


def write():
    blob_, views, accessors, meshes, nodes = bytearray(), [], [], [], []

    def accessor(data, kind, component, normalized=False, target=34962, bounds=None):
        blob_.extend(bytes(-len(blob_) % 4))
        views.append({"buffer": 0, "byteOffset": len(blob_), "byteLength": len(data), "target": target})
        blob_.extend(data)
        width = {"SCALAR": 1, "VEC3": 3, "VEC4": 4}[kind] * {5126: 4, 5125: 4, 5121: 1}[component]
        acc = {"bufferView": len(views) - 1, "componentType": component, "count": len(data) // width, "type": kind}
        if normalized:
            acc["normalized"] = True
        if bounds:
            acc["min"], acc["max"] = bounds
        accessors.append(acc)
        return len(accessors) - 1

    triangles = 0
    for key in sorted(tiles):
        t = tiles[key]
        pos = struct.pack(f"<{3 * len(t.pos)}f", *(c for v in t.pos for c in v))
        flat32 = struct.unpack(f"<{3 * len(t.pos)}f", pos)
        bounds = ([min(flat32[i::3]) for i in range(3)], [max(flat32[i::3]) for i in range(3)])
        attributes = {
            "POSITION": accessor(pos, "VEC3", 5126, bounds=bounds),
            "NORMAL": accessor(struct.pack(f"<{3 * len(t.norm)}f", *(c for v in t.norm for c in v)), "VEC3", 5126),
            "COLOR_0": accessor(bytes(c for v in t.tint for c in v), "VEC4", 5121, True),
        }
        indices = accessor(struct.pack(f"<{len(t.index)}I", *t.index), "SCALAR", 5125, target=34963)
        name = f"City {key[0]} {key[1]}" + (" glass" if key[2] else "")
        meshes.append({"name": name, "primitives": [{"attributes": attributes, "indices": indices, "material": key[2]}]})
        nodes.append({"name": name, "mesh": len(meshes) - 1})
        triangles += len(t.index) // 3
    blob_.extend(bytes(-len(blob_) % 4))
    doc = json.dumps({
        "asset": {"version": "2.0", "generator": "scripts/make-embassy-city.py"},
        "scene": 0, "scenes": [{"nodes": list(range(len(nodes)))}], "nodes": nodes, "meshes": meshes,
        "materials": [
            {"name": "Brick, roofs and leaves", "pbrMetallicRoughness": {"metallicFactor": 0, "roughnessFactor": 0.95}},
            {"name": "Curtain wall", "pbrMetallicRoughness": {"metallicFactor": 0, "roughnessFactor": 0.45}},
        ],
        "accessors": accessors, "bufferViews": views, "buffers": [{"byteLength": len(blob_)}],
    }, separators=(",", ":")).encode()
    doc += b" " * (-len(doc) % 4)
    OUT.write_bytes(
        struct.pack("<4sIII4s", b"glTF", 2, 28 + len(doc) + len(blob_), len(doc), b"JSON") + doc
        + struct.pack("<I4s", len(blob_), b"BIN\0") + blob_)
    print(f"{OUT}: {len(nodes)} meshes, {triangles} triangles, {OUT.stat().st_size / 1e6:.1f} MB")



def widen():
    """The boulevard behind West Road's houses is wider than the other streets:
    everything on its far side stands back."""
    for t in tiles.values():
        t.pos[:] = [(x - BOULEVARD if x < -CROSS - 0.5 else x, y, z) for x, y, z in t.pos]


city()
widen()
write()
