#!/usr/bin/env python3
"""Dresses the Embassy's outside walls and the distillery's gateway:
assets/embassy-stonework.glb.

    python3 scripts/make-embassy-stonework.py [--solids FILE]   (numpy and pillow; from the repository root)

In map coordinates. Quoins turn all four corners from a stepped base to the
cornice; one string course, one cornice and one coping run round the building
and meet in mitres, so no moulding stops short of a corner. Both mouths of the
passage through the distillery get a rusticated arch with a keystone; --solids
writes the hidden boxes that stop shots there. The model stands at the origin. It shares the mesh and glTF helpers of make-embassy-bookstore.py;
the limestone is drawn here.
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
V, Y, Zone, noise, shade = kit.V, kit.Y, kit.Zone, kit.noise, kit.shade
kit.OUT = HERE.parent / "assets" / "embassy-stonework.glb"
kit.ORIGIN = np.zeros(3)
kit.MATERIALS = {"limestone": ("limestone", 0, 0.86, None)}
rng = random.Random(1911)

X, FRONT, BACK = 13.2, -17.8, -40.2     # the walls' outer faces
PARAPET = 0.05                          # the parapet stands back this far
STONE, TRIM = (0.93, 0.90, 0.83), (0.92, 0.86, 0.73)


def limestone(n=512):
    """A metre of sawn limestone: soft clouds, fine grain, pits and shell grit."""
    r = np.random.default_rng(5)
    t = 0.45 * noise(n, n, 5, 5, 1) + 0.30 * noise(n, n, 17, 17, 2) + 0.25 * noise(n, n, 140, 140, 3)
    pits = noise(n, n, 60, 90, 4) * noise(n, n, 23, 31, 6)
    grain = r.random((n, n))
    v = 0.80 + 0.17 * t + 0.045 * (grain - 0.5) - 0.20 * np.clip((pits - 0.60) * 5, 0, 1)
    warm = noise(n, n, 4, 3, 7)[..., None]
    c = v[..., None] * (np.array([1.0, 0.975, 0.92]) * (1 - 0.35 * warm) + np.array([1.0, 0.94, 0.83]) * 0.35 * warm)
    return Image.fromarray((np.clip(c, 0, 1) * 255).astype("u1"), "RGB")


def course(z, corner, sx, sz, y0, y1, legs, proud, bevel, tone):
    """One stone round a corner. `legs` run back along the front and the side."""
    cx, cz = corner
    # Each face: the way along the wall away from the corner, and outwards.
    faces = ((V(-sx, 0, 0), V(0, 0, sz), legs[0]), (V(0, 0, -sz), V(sx, 0, 0), legs[1]))
    shift = (rng.random(), rng.random())
    low, full = shade(tone, 0.62), tone
    for along, out, leg in faces:
        p = lambda s, d, y: V(cx, y, cz) + along * s + out * d
        uv = lambda s, y: (s + shift[0], y + shift[1])
        a, b = -proud + bevel, leg - bevel
        lo, hi = y0 + bevel, y1 - bevel
        z.quad("limestone", [p(a, proud, lo), p(b, proud, lo), p(b, proud, hi), p(a, proud, hi)], [uv(a, lo), uv(b, lo), uv(b, hi), uv(a, hi)], full, out)
        deep = proud - bevel
        for y, inner, n in ((y0, lo, -Y), (y1, hi, Y)):
            c = [low, low, full, full]
            z.quad("limestone", [p(a, deep, y), p(leg, deep, y), p(b, proud, inner), p(a, proud, inner)], [uv(a, y), uv(leg, y), uv(b, inner), uv(a, inner)], c, out + n)
            z.quad("limestone", [p(-deep, deep, y), p(leg, deep, y), p(leg, 0, y), p(0, 0, y)], [uv(0, y), uv(leg, y), uv(leg, y + proud), uv(0, y + proud)], shade(tone, 0.9 if y == y1 else 0.55), n)
        z.quad("limestone", [p(b, proud, lo), p(b, proud, hi), p(leg, deep, y1), p(leg, deep, y0)], [uv(b, lo), uv(b, hi), uv(leg, y1), uv(leg, y0)], shade(tone, 0.92), out + along)
        z.quad("limestone", [p(leg, deep, y0), p(leg, deep, y1), p(leg, 0, y1), p(leg, 0, y0)], [uv(leg, y0), uv(leg, y1), uv(leg + proud, y1), uv(leg + proud, y0)], shade(tone, 0.80), along)
    # The arris is worn off where both faces meet.
    q = lambda d, e, y: V(cx + sx * d, y, cz + sz * e)
    i, o = proud - bevel, proud
    rows = [(y0, i, i, low), (y0 + bevel, o, i, full), (y1 - bevel, o, i, full), (y1, i, i, low)]
    for (ya, oa, ia, ca), (yb, ob, ib, cb) in zip(rows, rows[1:]):
        pts = [q(ia, oa, ya), q(oa, ia, ya), q(ob, ib, yb), q(ib, ob, yb)]
        uv = [(shift[0], ya + shift[1]), (shift[0] + bevel, ya + shift[1]), (shift[0] + bevel, yb + shift[1]), (shift[0], yb + shift[1])]
        if ya == y0 or yb == y1:  # a corner of the block: one triangle
            t = [q(i, i, y0)] if ya == y0 else [q(i, i, y1)]
            top = pts[2:] if ya == y0 else pts[:2]
            n = V(sx, -1 if ya == y0 else 1, sz)
            n = n / np.linalg.norm(n)
            tri = [t[0], *top]
            m = np.cross(tri[1] - tri[0], tri[2] - tri[0])
            z.mesh("limestone", tri, [n] * 3, uv[:3], [low, full, full], [(0, 1, 2) if m @ n > 0 else (0, 2, 1)])
        else:
            z.quad("limestone", pts, uv, full, V(sx, 0, sz))


def quoins():
    z = Zone("quoins")
    for sx in (-1, 1):
        for sz, wall in ((1, FRONT), (-1, BACK)):
            at = (sx * X, wall)
            course(z, at, sx, sz, -0.03, 0.62, (0.74, 0.74), 0.085, 0.012, shade(STONE, 0.93))
            course(z, at, sx, sz, 0.62, 0.72, (0.77, 0.77), 0.115, 0.022, STONE)
            k = 0
            for y0, y1, n in ((0.72, 3.37, 7), (3.58, 5.98, 6)):
                h = (y1 - y0) / n
                for i in range(n):
                    legs = (0.64, 0.40) if k % 2 else (0.40, 0.64)
                    course(z, at, sx, sz, y0 + i * h, y0 + (i + 1) * h, legs, 0.045, 0.014, shade(STONE, rng.uniform(0.92, 1.04)))
                    k += 1


def ring(name, profile, back=0.0, tone=TRIM):
    """A moulding round the building. The profile runs upwards as
    (out from the wall, height, light); corners are mitred."""
    z = Zone(name)
    run = [0.0]
    for (d0, y0, _), (d1, y1, _) in zip(profile, profile[1:]):
        run.append(run[-1] + float(np.hypot(d1 - d0, y1 - y0)))
    corner = lambda k, d: ((-1, 1, 1, -1)[k % 4] * (X - back + d), (FRONT - back + d) if k % 4 < 2 else (BACK + back - d))
    for k in range(4):
        out = (V(0, 0, 1), V(1, 0, 0), V(0, 0, -1), V(-1, 0, 0))[k]
        axis = 0 if k % 2 == 0 else 2
        length = abs(corner(k + 1, 0)[axis // 2] - corner(k, 0)[axis // 2])
        parts = max(1, round(length / 1.6))
        for (d0, y0, l0), (d1, y1, l1), u0, u1 in zip(profile, profile[1:], run, run[1:]):
            a, b = (np.array(corner(k, d)) for d in (d0, d1))
            c, e = (np.array(corner(k + 1, d)) for d in (d0, d1))
            n = out * (y1 - y0) - Y * (d1 - d0)
            for i in range(parts):
                f, g = i / parts, (i + 1) / parts
                pts = [(a + (c - a) * f, y0), (a + (c - a) * g, y0), (b + (e - b) * g, y1), (b + (e - b) * f, y1)]
                z.quad("limestone", [V(p[0], y, p[1]) for p, y in pts], [(p[axis // 2] + k * 0.37, u) for (p, _), u in zip(pts, (u0, u0, u1, u1))],
                       [shade(tone, l0)] * 2 + [shade(tone, l1)] * 2, n)


def curve(d0, y0, d1, y1, l0, l1, hollow, n=5):
    """A quarter round (or hollow) between two arrises, without its start."""
    pts = []
    for i in range(1, n + 1):
        t = np.pi / 2 * i / n
        a, b = (1 - np.cos(t), np.sin(t)) if hollow else (np.sin(t), 1 - np.cos(t))
        pts.append((d0 + (d1 - d0) * a, y0 + (y1 - y0) * b, l0 + (l1 - l0) * i / n))
    return pts


# --- The distillery's gateway ----------------------------------------------
# Drawn in (u, y, d): along the wall from the middle of the passage, up, and
# out of the wall. The passage is 4 m wide and 3.2 m high.
JAMB, SIDE, SPRING, CROWN = 1.97, 2.42, 2.72, 3.20
RADIUS = (2.0 ** 2 + (CROWN - SPRING) ** 2) / (2 * (CROWN - SPRING))
CENTRE, DEEP, PROUD = CROWN - RADIUS, -0.39, 0.16  # the front wall is 0.4 m thick
RING = RADIUS + 0.54


def inset(outline, by):
    """The outline moved inwards, corner by corner."""
    n, out = len(outline), []
    area = sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(outline, outline[1:] + outline[:1]))
    for i in range(n):
        a, b, c = (np.array(outline[k % n], float) for k in (i - 1, i, i + 1))
        n0, n1 = ((q[1], -q[0]) / np.linalg.norm(q) * np.sign(area) for q in (b - a, c - b))
        m = np.asarray(n0) + n1
        out.append(tuple(b - m * by * 2 / (m @ m)))
    return out, np.sign(area)


def stone(z, at, low, high, d0, d1, bevel, tone):
    """A dressed block between two edges, `low` and `high`, with as many
    points each. Its face is chamfered, so joints read as grooves."""
    way = lambda u, y, d=0.0: at(u, y, d) - at(0, 0, 0)
    n = len(low)
    outline = list(low) + list(high)[::-1]
    face, turn = inset(outline, bevel)
    shift = (rng.random(), rng.random())
    uv = lambda q: (q[0] + shift[0], q[1] + shift[1])
    for i in range(n - 1):
        a, b, c, e = face[i], face[i + 1], face[2 * n - 2 - i], face[2 * n - 1 - i]
        z.quad("limestone", [at(*q, d1) for q in (a, b, c, e)], [uv(q) for q in (a, b, c, e)], tone, way(0, 0, 1))
    for i in range(2 * n):
        j = (i + 1) % (2 * n)
        a, b, fa, fb = outline[i], outline[j], face[i], face[j]
        edge = np.array([b[1] - a[1], a[0] - b[0]], float) * turn
        edge /= np.linalg.norm(edge)
        dark = 0.66 if edge[1] < -0.5 else 0.88
        z.quad("limestone", [at(*a, d1 - bevel), at(*b, d1 - bevel), at(*fb, d1), at(*fa, d1)], [uv(a), uv(b), uv(fb), uv(fa)],
               [shade(tone, 0.62)] * 2 + [tone] * 2, way(*edge, 1))
        run = float(np.hypot(b[0] - a[0], b[1] - a[1]))
        t = a[0] + a[1] + shift[1]
        z.quad("limestone", [at(*a, d0), at(*b, d0), at(*b, d1 - bevel), at(*a, d1 - bevel)],
               [(shift[0], t), (shift[0], t + run), (shift[0] + d1 - d0, t + run), (shift[0] + d1 - d0, t)], shade(tone, dark), way(*edge))
    for i in range(n - 1):  # the back, seen from inside the passage
        q = (outline[i], outline[i + 1], outline[2 * n - 2 - i], outline[2 * n - 1 - i])
        z.quad("limestone", [at(*c, d0) for c in q], [uv(c) for c in q], shade(tone, 0.8), way(0, 0, -1))


def sweep(z, path, profile, tone):
    """A moulding along a path of (point, outwards, up, length so far)."""
    run = [0.0]
    for (d0, y0, _), (d1, y1, _) in zip(profile, profile[1:]):
        run.append(run[-1] + math.hypot(d1 - d0, y1 - y0))
    for (p0, o0, u0, s0), (p1, o1, u1, s1) in zip(path, path[1:]):
        for (d0, y0, l0), (d1, y1, l1), v0, v1 in zip(profile, profile[1:], run, run[1:]):
            pts = [p0 + o0 * d0 + u0 * y0, p1 + o1 * d0 + u1 * y0, p1 + o1 * d1 + u1 * y1, p0 + o0 * d1 + u0 * y1]
            mid = (o0 + o1) * (y1 - y0) - (u0 + u1) * (d1 - d0)
            z.quad("limestone", pts, [(s0, v0), (s1, v0), (s1, v1), (s0, v1)], [shade(tone, l0)] * 2 + [shade(tone, l1)] * 2, mid)


def gateway(name, at, solids):
    z = Zone(name)
    way = lambda u, y, d=0.0: at(u, y, d) - at(0, 0, 0)
    tone = lambda: shade(TRIM, rng.uniform(0.93, 1.05))
    span = lambda a, b, y: [(a, y), (b, y)]
    for s in (-1, 1):
        stone(z, at, span(s * (JAMB - 0.03), s * (SIDE + 0.03), -0.04), span(s * (JAMB - 0.03), s * (SIDE + 0.03), 0.70), DEEP, PROUD + 0.04, 0.02, shade(TRIM, 0.94))
        for i in range(4):
            y = 0.70 + 0.465 * i
            stone(z, at, span(s * JAMB, s * SIDE, y), span(s * JAMB, s * SIDE, y + 0.465), DEEP, PROUD, 0.016, tone())
        # The impost turns round the pier: along the jamb, the front and the side.
        corners = [((JAMB, DEEP), (-1, 0)), ((JAMB, PROUD), (-1, 1)), ((SIDE, PROUD), (1, 1)), ((SIDE, -0.02), (1, 0))]
        path, length = [], 0.0
        for i, ((u, d), (ou, od)) in enumerate(corners):
            if i:
                (pu, pd), _ = corners[i - 1]
                length += abs(u - pu) + abs(d - pd)
            path.append((at(s * u, 2.56, d), way(s * ou, 0, od), Y, length))
        sweep(z, path, [(-0.02, 0, 0.5), (0.014, 0, 0.55), (0.014, 0.034, 0.95), (0.022, 0.040, 0.7), *curve(0.022, 0.040, 0.050, 0.082, 0.7, 0.85, False),
                        (0.062, 0.086, 0.6), (0.062, 0.150, 1.0), (0.052, 0.160, 1.05), (-0.45, 0.160, 1.0)], TRIM)
    # The arch: a wedge either side at the springing, five more and the keystone.
    on = lambda r, a: (r * math.sin(a), CENTRE + r * math.cos(a))
    half = math.asin(2.0 / RADIUS)
    key = 0.043
    joints = [key + (half * 0.90 - key) * i / 6 for i in range(7)]
    fine = lambda r, a, b, n=5: [on(r, a + (b - a) * i / (n - 1)) for i in range(n)]
    for s in (-1, 1):
        for i, (a, b) in enumerate(zip(joints, joints[1:])):
            stone(z, at, fine(RADIUS, s * a, s * b), fine(RING, s * a, s * b), DEEP, PROUD + (0.022 if i % 2 else 0), 0.016, tone())
        a = joints[-1]
        low = fine(RADIUS, s * a, s * half, 4) + [(s * SIDE, SPRING)]
        end = math.asin(SIDE / RING)
        stone(z, at, low, fine(RING, s * a, s * end, 5), DEEP, PROUD, 0.016, tone())
    # The keystone breaks through the moulding and the ledge above.
    wide = lambda y: 0.196 + (y - 3.15) * 0.075
    edge = lambda y, by=0.0: [(-wide(y) + by, y), (0.0, y), (wide(y) - by, y)]
    stone(z, at, edge(3.15), edge(4.12), DEEP, 0.25, 0.020, shade(TRIM, 1.05))
    stone(z, at, edge(3.27, 0.050), edge(3.98, 0.050), 0.24, 0.285, 0.026, shade(TRIM, 1.0))
    cap = [(at(-wide(4.12), 4.12, -0.02), way(-1, 0, 0), Y, 0.0), (at(-wide(4.12), 4.12, 0.25), way(-1, 0, 1), Y, 0.27),
           (at(wide(4.12), 4.12, 0.25), way(1, 0, 1), Y, 0.75), (at(wide(4.12), 4.12, -0.02), way(1, 0, 0), Y, 1.02)]
    sweep(z, cap, [(-0.02, -0.004, 0.5), (0.010, 0, 0.6), *curve(0.010, 0, 0.040, 0.040, 0.6, 0.8, True), (0.040, 0.075, 1.0), (0.030, 0.085, 1.05), (-0.16, 0.110, 1.05)], TRIM)
    # A hood moulding follows the back of the arch down to the piers' sides.
    end, path = math.asin(SIDE / RING), []
    for i in range(41):
        a = -end + 2 * end * i / 40
        up = way(math.sin(a), math.cos(a))
        path.append((at(*on(RING, a), 0), way(0, 0, 1), up, RING * (a + end)))
    hood = [(PROUD - 0.03, -0.004, 0.5), (PROUD + 0.030, -0.004, 0.55), (PROUD + 0.030, 0.020, 0.9), *curve(PROUD + 0.030, 0.020, PROUD + 0.062, 0.050, 0.7, 0.9, False),
            (PROUD + 0.062, 0.078, 1.0), (PROUD + 0.052, 0.088, 1.05), (-0.02, 0.094, 1.0)]
    sweep(z, path, hood, TRIM)
    for p, out, up, _ in (path[0], path[-1]):  # its cut ends
        side = up * 0 + (p - at(0, p[1], 0)) / SIDE
        for (d0, y0, l0), (d1, y1, l1) in zip(hood, hood[1:]):
            z.quad("limestone", [p + up * y0, p + out * d0 + up * y0, p + out * d1 + up * y1, p + up * y1], [(0, y0), (d0, y0), (d1, y1), (0, y1)], shade(TRIM, 0.8), side)
    # What stops players and shots.
    def solid(u0, u1, y0, y1, d1=PROUD):
        a, b = at(u0, y0, DEEP), at(u1, y1, d1)
        solids.append({"name": "stone", "pos": [round(float(v), 4) for v in (a + b) / 2], "rot": [0.0, 0.0, 0.0, 1.0],
                       "size": [round(abs(float(v)), 4) for v in b - a], "color": 0xCBB591, "collision_only": True})
    for s in (-1, 1):
        solid(s * JAMB, s * SIDE, 0.0, SPRING)
        for i in range(8):
            a, b = SIDE * i / 8, SIDE * (i + 1) / 8
            m = (a + b) / 2
            under = CENTRE + math.sqrt(RADIUS ** 2 - m * m) if b <= 2.0 else SPRING
            solid(s * a, s * b, under, CENTRE + math.sqrt((RING + 0.09) ** 2 - m * m))
    solid(-0.2, 0.2, 3.15, 4.2, 0.27)


def main():
    solids = []
    gateway("gateway east", lambda u, y, d: V(-30.0 + d, y, -25.0 - u), solids)
    gateway("gateway west", lambda u, y, d: V(-40.0 - d, y, -25.0 + u), solids)
    if "--solids" in sys.argv:
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(solids))
    quoins()
    # Level with the gallery's floor on all four sides.
    ring("string course", [(0, 3.355, 0.5), (0.062, 3.355, 0.55), (0.062, 3.445, 0.92), (0.072, 3.455, 0.72), *curve(0.072, 3.455, 0.122, 3.500, 0.72, 0.85, True),
                           (0.135, 3.505, 0.6), (0.135, 3.550, 1.0), (0.122, 3.563, 1.05), (0, 3.600, 1.02)])
    ring("cornice", [(0, 5.965, 0.45), (0.055, 5.965, 0.5), (0.055, 6.020, 0.82), (0.070, 6.030, 0.6), *curve(0.070, 6.030, 0.135, 6.095, 0.6, 0.8, False),
                     (0.150, 6.100, 0.55), (0.215, 6.100, 0.55), (0.215, 6.190, 1.0), *curve(0.215, 6.190, 0.262, 6.262, 0.86, 0.98, True),
                     (0.270, 6.264, 0.95), (0.270, 6.284, 1.05), (-0.10, 6.330, 1.0)])
    ring("coping", [(-0.33, 7.075, 0.5), (-0.36, 7.075, 0.5), (-0.36, 7.150, 0.9), (-0.15, 7.215, 1.02), (0.085, 7.170, 1.05), (0.100, 7.158, 1.0), (0.100, 7.088, 0.9), (0.085, 7.075, 0.6),
                    (0.050, 7.075, 0.5), (0.050, 7.085, 0.45), (-0.02, 7.085, 0.45)][::-1], PARAPET)
    kit.write({"limestone": kit.jpeg(limestone())}, "scripts/make-embassy-stonework.py")


if __name__ == "__main__":
    main()
