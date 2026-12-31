#!/usr/bin/env python3
"""The dropped kerb of the firehouse yard, the pavement's corner at the tunnel and the
floor of the station square, and the gravel on three flat roofs beside it:
assets/embassy-street-stone.glb.

    python3 scripts/make-embassy-street-stone.py   (numpy and pillow; from the repository root)

Wide kerb stones in line with the street's kerb. Five slope down to the
road for cars; the stone at either end twists from the full height to the slope.
make-embassy-railway.py leaves the pavement open for them and writes their
collision, so both use the measures below. The origin is at AT on the map. The
model carries no texture: the client gives its "Street Kerb", "Street
Paving", "Street Bricks" and "Roof Gravel" materials those of the street they continue (`scene::share_street_stone`).
"""

import importlib.util
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("bookstore", HERE / "make-embassy-bookstore.py")
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)
V, Y, rng = kit.V, kit.Y, kit.rng
kit.OUT = HERE.parent / "assets" / "embassy-street-stone.glb"
AT = V(46, 0, 5.3)
kit.ORIGIN = AT
kit.MATERIALS = {"street kerb": (None, 0, 0.92, None), "street paving": (None, 0, 0.92, None), "street bricks": (None, 0, 0.92, None),
                 "roof gravel": (None, 0, 0.95, None), "roof edge": (None, 0.6, 0.45, None), "joint": (None, 0, 0.98, None)}

near = lambda x: 6.585 + (x - 41.5) * (4.27 - 6.585) / (49.47 - 41.5)  # the kerb line
WEST, DOWN_W, FLAT_W, FLAT_E, DOWN_E, EAST = 42.5, 43.2, 43.8, 48.2, 48.8, 49.5
INNER, SLOPE, OUTER = 0.4165, 0.26, -0.0885  # from the kerb line: pavement edge, start of the slope, road edge
TOP, LIP, ROAD = 0.021, -0.062, -0.093
GAP, ARRIS = 0.003, 0.013
PERIOD = 3.2  # metres per repeat, as scene::embassy_texture_period has it
ALONG = float(np.hypot(1, (4.27 - 6.585) / (49.47 - 41.5)))  # kerb length per metre of x


def stone(z, x0, x1, end0, end1):
    """One stone; `end0` and `end1` are the height of its road edge at either end."""
    a, b = x0 + GAP, x1 - GAP
    tone = rng.uniform(0.94, 1.0)
    n = 6
    p = lambda x, q, y: V(x, y, near(x) + q)
    edge = lambda x: end0 + (end1 - end0) * (x - a) / (b - a)

    def face(pts, out, dark=(1, 1, 1, 1)):
        uv = [((v[0] - WEST) * ALONG / PERIOD, (v[2] - near(v[0]) - v[1]) / PERIOD) for v in pts]
        z.quad("street kerb", pts, uv, [(tone * d,) * 3 for d in dark], out)

    arris = OUTER + ARRIS
    for i in range(n):
        u, v = a + (b - a) * i / n, a + (b - a) * (i + 1) / n
        face([p(u, INNER, TOP), p(v, INNER, TOP), p(v, SLOPE, TOP), p(u, SLOPE, TOP)], Y, (0.95, 0.95, 1, 1))
        if end0 == end1:
            face([p(u, SLOPE, TOP), p(v, SLOPE, TOP), p(v, arris, edge(v)), p(u, arris, edge(u))], Y, (1, 1, 0.9, 0.9))
        e, f = edge(u), edge(v)
        face([p(u, arris, e), p(v, arris, f), p(v, OUTER, f - ARRIS), p(u, OUTER, e - ARRIS)], V(0, 1, -1), (0.98,) * 4)
        face([p(u, OUTER, e - ARRIS), p(v, OUTER, f - ARRIS), p(v, OUTER, ROAD - 0.05), p(u, OUTER, ROAD - 0.05)], V(0, 0, -1), (0.8, 0.8, 0.45, 0.45))
    if end0 != end1:  # the twist: a flat and a sloping triangle meet in a crease
        high, low = (a, b) if end0 > end1 else (b, a)
        top, foot = p(high, arris, TOP), p(low, arris, min(end0, end1))
        flat = [p(high, SLOPE, TOP), p(low, SLOPE, TOP), top, top + V(1e-6, 0, 0)]
        face(flat, Y)
        face([top, p(low, SLOPE, TOP), foot, foot + V(1e-6, 0, 0)], Y, (0.95, 1, 0.9, 0.9))
    # The ends, down into the joint.
    for x, e, s in ((a, end0, -1), (b, end1, 1)):
        face([p(x, SLOPE, TOP), p(x, arris, e), p(x, arris, -0.14), p(x, SLOPE, -0.14)], V(s, 0, 0), (0.6,) * 4)
        face([p(x, INNER, TOP), p(x, SLOPE, TOP), p(x, SLOPE, -0.14), p(x, INNER, -0.14)], V(s, 0, 0), (0.6,) * 4)
    # Sand in the joint to the next stone.
    if x1 < EAST - 0.01:
        c, d = x1 - GAP * 2, x1 + GAP * 2
        for q0, y0, q1, y1 in ((INNER, TOP, SLOPE, TOP), (SLOPE, TOP, arris, end1)):
            z.quad("joint", [p(c, q0, y0 - 0.006), p(d, q0, y0 - 0.006), p(d, q1, y1 - 0.006), p(c, q1, y1 - 0.006)], [(0, 0)] * 4, (0.20, 0.18, 0.15), Y)


def corner(z):
    """The school's pavement runs on into the tunnel, with a straight kerb."""
    a, e, z0, z1 = 41.9, 50.22, -5.75, -3.2  # the road edge of the kerb
    edge = lambda x: z0 + (x - a) * (z1 - z0) / (e - a)
    run = float(np.hypot(1, (z1 - z0) / (e - a)))
    wide = 0.16 * run
    ramp = lambda x: 0.007 - 0.1276 * (x - 49.5)  # the pavement beside the tunnel's road
    high = lambda x: min(0.008, ramp(x))
    top = lambda x: min(0.016, ramp(x) + 0.01)
    # Slabs in step with the school's pavement, whose corner is at (40.42, -10).
    slabs = lambda pts: z.quad("street paving", pts, [((p[0] - 40.42) / 3, (p[2] + 10) / 3) for p in pts], (1.0, 1.0, 1.0), Y)
    xs = [a + (49.42 - a) * i / 8 for i in range(9)]
    for x, w in zip(xs, xs[1:]):
        slabs([V(x, 0.008, -5.91), V(w, 0.008, -5.91), V(w, 0.008, edge(w) - wide + 0.005), V(x, 0.008, edge(x) - wide + 0.005)])
    slabs([V(49.42, 0.008, -10), V(49.58, 0.008, -10), V(49.58, 0.008, -5), V(49.42, 0.008, -5)])
    turns = [49.42, 49.492, 49.86, e]
    for x, w in zip(turns, turns[1:]):
        slabs([V(x, high(x), -5), V(w, high(w), -5), V(w, high(w), edge(w) - wide + 0.005), V(x, high(x), edge(x) - wide + 0.005)])
    for x, w in zip(xs + turns[1:], xs[1:] + turns[1:]):
        for (q, y, r, v), out in (((-wide, 0, -0.012, 0), Y), ((-0.012, 0, 0, -0.012), V(0, 1, 1)), ((0, -0.012, 0, -0.3), V(0, 0, 1)), ((-wide, -0.05, -wide, 0), V(0, 0, -1))):
            pts = [V(x, top(x) + y, edge(x) + q), V(w, top(w) + y, edge(w) + q), V(w, top(w) + v, edge(w) + r), V(x, top(x) + v, edge(x) + r)]
            uv = [((p[0] - a) * run / PERIOD, (p[2] - edge(p[0]) - p[1]) / PERIOD) for p in pts]
            z.quad("street kerb", pts, uv, (1.0, 1.0, 1.0), out)


def square(z):
    """One brick floor from the shops to the school and from the garden to the bank, and on
    between the school and the bank to Main Street's pavement, in a stone edge."""
    west, north, south, bank = 27.47, -64.5, -42.12, 50.9  # the edge runs into the school's wall
    cut = (west, -49.0), (west + south + 49.0, south)  # the corner, cut at 45 degrees
    lay = lambda *pts: z.quad("street bricks", [V(x, 0.012, y) for x, y in pts], [((x - 31.8) / 1.8, (y + 64.5) / 1.8) for x, y in pts], (1.0, 1.0, 1.0), Y)
    # The bricks stop at the inner face of the edge, a hair under it.
    under = 0.095
    x0, z1 = west + under, south - under
    turn = cut[0][1] - cut[0][0] - under * 2 ** 0.5
    z0, x1 = x0 + turn, z1 - turn
    lay((x0, north), (x1, north), (x1, z1), (x0, z0))
    lay((x1, north), (50.2, north), (50.2, -60.9), (x1, -60.9))
    lay((x1, -60.9), (bank, -60.9), (bank, z1), (x1, z1))
    lay((46.6, z1), (bank, z1), (bank, -38.2), (46.6, -38.2))
    lay((46.9, -38.2), (bank, -38.2), (bank, -10.105), (46.9, -10.105))
    door = [(46.96, -26.08), (46.96, -22.08)]  # the school's passage: a sill 1 cm above the bricks
    for path, half, top in (([(west, north), *cut, (37.34, south)], 0.1, 0.017), ([(47.0, -10.1), (bank, -10.1)], 0.1, 0.017), (door, 0.09, 0.022)):
        p = [np.array(q) for q in path]
        way = [(b - a) / np.linalg.norm(b - a) for a, b in zip(p, p[1:])]
        side = [np.array([-d[1], d[0]]) for d in way]
        rail, at = [], [0.0]
        for i, q in enumerate(p):  # mitred where two runs meet
            a, b = side[max(i - 1, 0)], side[min(i, len(way) - 1)]
            rail.append((a + b) / (1 + a @ b) * half)
        for a, b in zip(p, p[1:]):
            at.append(at[-1] + float(np.linalg.norm(b - a)))
        for i in range(len(way)):
            put = lambda k, s, y: V(p[k][0] + s * rail[k][0], y, p[k][1] + s * rail[k][1])
            for (s, y, r, v), up in (((-1, top, 1, top), Y), ((-1, top, -1, -0.05), None), ((1, top, 1, -0.05), None)):
                pts = [put(i, s, y), put(i + 1, s, y), put(i + 1, r, v), put(i, r, v)]
                uv = [((at[j] + (q @ V(way[i][0], 0, way[i][1]) - put(j, 0, 0) @ V(way[i][0], 0, way[i][1]))) / PERIOD, e / PERIOD) for q, j, e in zip(pts, (i, i + 1, i + 1, i), (s * half, s * half, r * half + y - v, r * half + y - v))]
                z.quad("street kerb", pts, uv, (1.0, 1.0, 1.0), up if up is not None else V(s * side[i][0], 0, s * side[i][1]))


# Flat roofs, clockwise from above: the corners of the stone slab and its top.
ROOFS = {
    "school annex roof": (5.24, [(37.3, -38.16), (37.3, -42.21), (46.7, -42.21), (46.7, -38.16)]),
    "Brew & Chew roof": (5.1, [(18.42, -60.92), (18.42, -68.08), (27.58, -68.08), (27.58, -60.92)]),
    "Scoop & Swirl roof": (5.1, [(27.607, -61.313), (27.585, -68.08), (36.58, -68.08), (36.595, -64.481)]),
}


def inset(corners, by):
    """The corners of a convex roof, moved in from every edge."""
    p = [np.array(c, float) for c in corners]
    lines = []
    for a, b in zip(p, p[1:] + p[:1]):
        d = (b - a) / np.linalg.norm(b - a)
        n = np.array([-d[1], d[0]])
        n = n if n @ (sum(p) / len(p) - a) > 0 else -n
        lines.append((a + n * by, d))
    found = []
    for (a, d), (b, e) in zip(lines[-1:] + lines[:-1], lines):
        t = np.linalg.solve(np.array([d, -e]).T, b - a)
        found.append(a + d * t[0])
    return found


def gravel_roof(z, y, corners):
    """The distillery's ballast inside a folded metal edge."""
    outer, inner = inset(corners, 0.07), inset(corners, 0.19)
    lay, top = y + 0.035, y + 0.13
    at = lambda q, h: V(q[0], h, q[1])
    z.quad("roof gravel", [at(q, lay) for q in inner], [(q[0] / 1.3, q[1] / 1.3) for q in inner], (1.0, 1.0, 1.0), Y)
    metal = (0.302, 0.318, 0.329)
    mid = sum(outer) / 4
    for i in range(4):
        a, b, c, d = outer[i], outer[(i + 1) % 4], inner[(i + 1) % 4], inner[i]
        away = at((a + b) / 2 - mid, 0)
        for pts, face in (([at(a, top), at(b, top), at(c, top), at(d, top)], Y), ([at(a, y), at(b, y), at(b, top), at(a, top)], away), ([at(d, y), at(c, y), at(c, top), at(d, top)], -away)):
            z.quad("roof edge", pts, [(0, 0)] * 4, metal, face)


def main():
    z = kit.Zone("entrance kerb")
    stone(z, WEST, DOWN_W, TOP, TOP)
    stone(z, DOWN_W, FLAT_W, TOP, LIP)
    for k in range(5):
        wide = (FLAT_E - FLAT_W) / 5
        stone(z, FLAT_W + wide * k, FLAT_W + wide * (k + 1), LIP, LIP)
    stone(z, FLAT_E, DOWN_E, LIP, TOP)
    stone(z, DOWN_E, EAST, TOP, TOP)
    corner(kit.Zone("tunnel corner"))
    square(kit.Zone("station square"))
    for name, (y, corners) in ROOFS.items():
        gravel_roof(kit.Zone(name), y, corners)
    kit.write({}, "scripts/make-embassy-street-stone.py")


if __name__ == "__main__":
    main()
