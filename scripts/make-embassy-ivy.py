#!/usr/bin/env python3
"""Grows assets/embassy-ivy.glb: red Boston ivy on the gardens' back walls.

Pure Python; run it from the repository root. The model stands at the
Embassy's origin. Woody stems climb from the foot of the wall, and folded
three-lobed leaves hang shingled over them, every one real geometry. The
growth covers the perimeter wall behind the gardens and the side of the
sandwich shop east of it, and turns the corner onto the west block.
"""

import json
import math
import random
import struct
from pathlib import Path

OUT = Path(__file__).resolve().parents[1] / "assets" / "embassy-ivy.glb"
EDGE, BACK, FRONT = 18.5, -64.5, -57.5  # the blocks' sides, the wall, the west block's front
SHOP = -61.0  # Brew & Chew's front; the shop stands halfway through the wall
SIDE, REAR = FRONT - BACK, 2 * EDGE
TOTAL = SIDE + REAR + SHOP - BACK
CHUNK = TOTAL / 10
PILASTERS = (-11, -5.5, 0, 5.5, 11)
rng = random.Random(1909)


def smooth(a, b, x):
    t = min(1, max(0, (x - a) / (b - a)))
    return t * t * (3 - 2 * t)


class Noise:
    def __init__(self, seed):
        r = random.Random(seed)
        self.g = [[r.random() for _ in range(64)] for _ in range(64)]

    def __call__(self, x, y):
        i, j = math.floor(x), math.floor(y)
        u, v = x - i, y - j
        u, v = u * u * (3 - 2 * u), v * v * (3 - 2 * v)
        g = lambda a, b: self.g[b % 64][a % 64]
        a = g(i, j) + (g(i + 1, j) - g(i, j)) * u
        b = g(i, j + 1) + (g(i + 1, j + 1) - g(i, j + 1)) * u
        return a + (b - a) * v

    def fractal(self, x, y):
        return (self(x, y) + 0.5 * self(2.1 * x + 7, 2.1 * y) + 0.25 * self(4.3 * x, 4.3 * y + 3)) / 1.75


SHAPE, BULGE, TONE, EDGES = Noise(1), Noise(2), Noise(3), Noise(4)


def frame(s):
    """The wall's foot at `s` metres along it, its direction and its outward side."""
    if s < SIDE:
        return (-EDGE, FRONT - s), (0, -1), (1, 0)
    if s < SIDE + REAR:
        return (-EDGE + s - SIDE, BACK), (1, 0), (0, 1)
    return (EDGE, BACK + s - SIDE - REAR), (0, 1), (-1, 0)


def height(s):
    return 6.0 if SIDE < s < SIDE + REAR else 5.0


def proud(s, y):
    """How far the pilasters, their caps, the band and the vents stand out."""
    if not SIDE < s < SIDE + REAR:
        return 0.0
    x = s - SIDE - EDGE
    out = 0.09 if 3.06 < y < 3.22 else 0.0
    for p in PILASTERS:
        if abs(x - p) < 0.24:
            out = max(out, 0.21 if y > 3.05 and y < 3.24 or y < 0.36 else 0.16 if y < 3.1 else 0)
    if abs(abs(x) - 16) < 0.22 and y < 0.55:
        out = max(out, 0.13)
    return out


def cover(s, y):
    """0 on bare brick to 1 where the ivy is closed."""
    top = height(s) * (0.80 + 0.42 * SHAPE.fractal(s * 0.33, 5.5)) - 0.35
    if s > SIDE + REAR - 1.5:
        top += 0.7 * smooth(-1.5, 1.0, s - SIDE - REAR)
    if s < SIDE:
        top *= smooth(SIDE - 3.8, SIDE - 0.5, s + 1.1 * (EDGES(y * 1.1, 3) - 0.5))
    ragged = 0.9 * (EDGES.fractal(s * 1.7, y * 0.8) - 0.5)
    c = smooth(0.35, -0.35, y - top - ragged)
    # Windows of brick, more of them low down between the stems.
    gap = SHAPE.fractal(s * 0.62 + 20, y * 0.55 + 9)
    c *= smooth(0.27, 0.37, gap + 0.05 * smooth(0.5, 2.2, y))
    c *= smooth(TOTAL - 0.02, TOTAL - 0.35, s + 0.2 * (EDGES(y * 2, 8) - 0.5))
    return c


def depth(s, y):
    return 0.05 + 0.24 * smooth(0.3, 0.75, BULGE.fractal(s * 0.8, y * 0.8)) * smooth(0.0, 1.0, y)


def place(s, y, out):
    (x, z), _, n = frame(min(TOTAL - 1e-4, max(0, s)))
    return (x + n[0] * out, y, z + n[1] * out)


def linear(c):
    return tuple(((v + 0.055) / 1.055) ** 2.4 if v > 0.04045 else v / 12.92 for v in c)


def mix(a, b, t):
    return tuple(p + (q - p) * t for p, q in zip(a, b))


def norm(v):
    k = math.sqrt(sum(c * c for c in v)) or 1
    return tuple(c / k for c in v)


class Mesh:
    def __init__(self):
        self.pos, self.nrm, self.col, self.idx = [], [], [], []

    def vert(self, p, n, c):
        self.pos.append(p)
        self.nrm.append(norm(n))
        self.col.append([min(255, max(0, round(v * 255))) for v in linear([min(1, max(0, v)) for v in c])] + [255])
        return len(self.pos) - 1


# Across the leaf, along it from the stalk, and lift off its plane.
LEAF = [(0.0, 0.05, 0.0), (-0.27, -0.07, 0.07), (-0.53, 0.30, 0.13), (-0.26, 0.47, 0.03), (0.0, 1.0, -0.13),
        (0.26, 0.47, 0.03), (0.53, 0.30, 0.13), (0.27, -0.07, 0.07)]
SCARLET, CRIMSON, WINE, FLAME, LEAFY = (0.86, 0.10, 0.07), (0.70, 0.05, 0.08), (0.40, 0.03, 0.08), (0.95, 0.33, 0.07), (0.50, 0.46, 0.12)


def leaf(mesh, s, y, out, size, inner):
    _, t, n = frame(min(TOTAL - 1e-4, max(0, s)))
    roll, tip, yaw = rng.gauss(0, 0.42), rng.uniform(0.18, 0.75), rng.gauss(0, 0.30)
    # Down the wall, tipped outward, then rolled and yawed about.
    along = (math.sin(roll) * math.cos(tip), -math.cos(roll) * math.cos(tip), math.sin(tip))
    across = norm((math.cos(roll), math.sin(roll), yaw))
    up = norm((across[1] * along[2] - across[2] * along[1], across[2] * along[0] - across[0] * along[2], across[0] * along[1] - across[1] * along[0]))
    if up[2] < 0:
        up = tuple(-v for v in up)
    broad = TONE.fractal(s * 0.5, y * 0.5)
    k = broad + rng.gauss(0, 0.13)
    base = mix(CRIMSON, SCARLET, smooth(0.32, 0.58, k))
    base = mix(base, FLAME, 0.75 * smooth(0.60, 0.80, k))
    base = mix(base, WINE, 0.7 * smooth(0.36, 0.20, k))
    if rng.random() < 0.05:
        base = mix(base, LEAFY, rng.uniform(0.4, 0.9))
    base = tuple(v * (0.42 + 0.58 * inner) * rng.uniform(0.88, 1.1) for v in base)

    def world(a, b, c, wall):
        p = [across[i] * a + along[i] * b + up[i] * c for i in range(3)]
        q = max(p[2] + out, wall)
        x, yy, z = place(s, max(0.01, y + p[1]), q)
        return (x + t[0] * p[0], yy, z + t[1] * p[0])

    def way(a):
        v = norm([up[i] + across[i] * a * 0.7 for i in range(3)])
        v = (v[0], v[1] + 0.15, v[2] + 0.35)
        return (t[0] * v[0] + n[0] * v[2], v[1], t[1] * v[0] + n[1] * v[2])

    wall = proud(s, y) + 0.004
    first = mesh.vert(world(0, 0.36 * size, -0.05 * size, wall), way(0), mix(base, (0.98, 0.50, 0.22), 0.22))
    for a, b, c in LEAF:
        w = size * rng.uniform(0.93, 1.07)
        mesh.vert(world(a * w, b * w, c * w, wall), way(a * 1.4), tuple(v * (0.84 if abs(a) > 0.4 or b > 0.9 else 0.97) for v in base))
    m = len(LEAF)
    for i in range(m):
        a, b = first + 1 + i, first + 1 + (i + 1) % m
        p, q, r = (mesh.pos[v] for v in (first, a, b))
        e, f = [q[j] - p[j] for j in range(3)], [r[j] - p[j] for j in range(3)]
        g = (e[1] * f[2] - e[2] * f[1], e[2] * f[0] - e[0] * f[2], e[0] * f[1] - e[1] * f[0])
        mesh.idx += (first, a, b) if g[0] * n[0] + g[2] * n[1] >= 0 else (first, b, a)


def stem(mesh, path, r0, r1):
    rows = []
    for i, (s, y) in enumerate(path):
        a, b = path[max(0, i - 1)], path[min(len(path) - 1, i + 1)]
        ds, dy = b[0] - a[0], b[1] - a[1]
        k = math.hypot(ds, dy) or 1
        ds, dy = ds / k, dy / k
        r = r0 + (r1 - r0) * i / (len(path) - 1)
        _, t, n = frame(min(TOTAL - 1e-4, max(0, s)))
        c = place(s, y, proud(s, y) + r * 0.6)
        shade = rng.uniform(0.8, 1.15)
        row = []
        for j in range(5):
            q = math.tau * j / 5
            u, w = math.cos(q), math.sin(q)
            side = (t[0] * -dy * u + n[0] * w, ds * u, t[1] * -dy * u + n[1] * w)
            row.append(mesh.vert(tuple(c[e] + side[e] * r for e in range(3)), side, tuple(v * shade for v in (0.33, 0.23, 0.17))))
        rows.append(row)
    for p, q in zip(rows, rows[1:]):
        for j in range(5):
            k = (j + 1) % 5
            mesh.idx += (p[j], p[k], q[k], p[j], q[k], q[j])


def climb(s, y, lean, r, chunks, level=0):
    """A stem that wanders upward while the ivy covers it, and forks."""
    path = [(s, y)]
    for _ in range(int(40 / (1 + level))):
        lean = lean * 0.86 + rng.gauss(0, 0.20)
        s, y = s + 0.17 * math.sin(lean), y + 0.17 * math.cos(lean)
        if not 0.1 < s < TOTAL - 0.1 or y > height(s) - 0.1 or y > 1 and cover(s, y) < 0.08:
            break
        path.append((s, y))
        if level < 2 and y > 0.4 and rng.random() < 0.13:
            climb(s, y, lean + rng.choice((-1, 1)) * rng.uniform(0.5, 1.1), r * 0.55, chunks, level + 1)
    if len(path) > 2:
        stem(chunks[min(9, int(path[0][0] / CHUNK))], path, r, r * 0.35)


def grow():
    chunks = [Mesh() for _ in range(10)]
    s = SIDE - 2.0
    while s < TOTAL - 0.4:
        if cover(s, 0.6) > 0.05 or rng.random() < 0.5:
            climb(s, 0.0, rng.uniform(-0.3, 0.3), rng.uniform(0.012, 0.026), chunks)
        s += rng.uniform(0.35, 1.0)
    # Shingled rows keep the cover closed with few leaves.
    count, dy, ds = 0, 0.088, 0.112
    for row in range(int(6.3 / dy)):
        for k in range(int(TOTAL / ds)):
            s = (k + 0.5 * (row % 2) + rng.uniform(-0.45, 0.45)) * ds
            y = 0.10 + (row + rng.uniform(-0.6, 0.6)) * dy
            if not 0 < s < TOTAL or y > height(s) + 0.16:
                continue
            c = cover(s, y)
            if rng.random() > c ** 0.7:
                continue
            inner = rng.random() ** 0.6
            size = rng.uniform(0.125, 0.205) * (0.72 + 0.28 * c)
            leaf(chunks[min(9, int(s / CHUNK))], s, y, proud(s, y) + 0.02 + inner * depth(s, y) * (0.4 + 0.6 * c), size, inner)
            count += 1
    return chunks, count


def write(chunks):
    data, views, accessors, meshes, nodes = bytearray(), [], [], [], []

    def accessor(values, form, comp, kind, target, **extra):
        while len(data) % 4:
            data.append(0)
        raw = struct.pack(f"<{len(values)}{form}", *values)
        views.append({"buffer": 0, "byteOffset": len(data), "byteLength": len(raw), "target": target})
        data.extend(raw)
        width = {"SCALAR": 1, "VEC3": 3, "VEC4": 4}[kind]
        accessors.append({"bufferView": len(views) - 1, "componentType": comp, "count": len(values) // width, "type": kind, **extra})
        return len(accessors) - 1

    flat = lambda rows: [v for row in rows for v in row]
    for i, m in enumerate(c for c in chunks if c.idx):
        lo, hi = ([f(p[a] for p in m.pos) for a in range(3)] for f in (min, max))
        prim = {"attributes": {
            "POSITION": accessor(flat(m.pos), "f", 5126, "VEC3", 34962, min=lo, max=hi),
            "NORMAL": accessor(flat(m.nrm), "f", 5126, "VEC3", 34962),
            "COLOR_0": accessor(flat(m.col), "B", 5121, "VEC4", 34962, normalized=True),
        }, "indices": accessor(m.idx, "I", 5125, "SCALAR", 34963), "material": 0}
        meshes.append({"name": f"ivy {i}", "primitives": [prim]})
        nodes.append({"name": f"ivy {i}", "mesh": i})
    gltf = {"asset": {"version": "2.0", "generator": "scripts/make-embassy-ivy.py"}, "scene": 0,
            "scenes": [{"nodes": list(range(len(nodes)))}], "nodes": nodes, "meshes": meshes,
            "materials": [{"name": "Ivy leaf", "doubleSided": True, "pbrMetallicRoughness": {"metallicFactor": 0.0, "roughnessFactor": 0.88}}],
            "accessors": accessors, "bufferViews": views, "buffers": [{"byteLength": len(data)}]}
    js = json.dumps(gltf, separators=(",", ":")).encode()
    js += b" " * (-len(js) % 4)
    data.extend(b"\0" * (-len(data) % 4))
    OUT.write_bytes(struct.pack("<III", 0x46546C67, 2, 28 + len(js) + len(data)) + struct.pack("<II", len(js), 0x4E4F534A) + js
                    + struct.pack("<II", len(data), 0x004E4942) + bytes(data))


if __name__ == "__main__":
    grown, leaves = grow()
    write(grown)
    print(OUT.name, OUT.stat().st_size, "bytes,", leaves, "leaves,", sum(len(c.idx) for c in grown) // 3, "triangles")
