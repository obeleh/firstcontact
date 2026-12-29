#!/usr/bin/env python3
"""Draws assets/embassy-distillery.glb: the whisky bond's still room (#837).

Pure Python (no numpy, no Pillow), so it runs anywhere: run it from the
repository root. The Embassy places the model at MODEL_POS with no rotation,
so local coordinates are the world's, shifted by MODEL_POS. It holds:

* the still room cut into the bond's north block: two copper pot stills with
  their lyne arms and condensers, two stainless spirit receivers, racked
  casks, pallets of bottle crates, pendant lamps, ceiling beams, a flagstone
  floor and the ledged double doors to the passage;
* a copper kiln pagoda on the roof;
* a faded ghost sign painted on the north wall, facing Main Street.

Each piece is a named node. The Embassy's collision boxes for them are
checked against these nodes' bounds in the map tests.
"""

import json
import math
import random
import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "assets" / "embassy-distillery.glb"
MODEL_POS = (-35.0, 0.0, -16.5)
rng = random.Random(837)

# The room's inside, in local metres: the brick walls stand outside it.
ROOM_X = (-4.6, 4.6)
ROOM_Z = (-6.1, 6.1)
CEILING = 7.0
# The doorway in the passage wall, local x, and its height.
DOOR_X = (1.7, 4.2)
DOOR_TOP = 2.8
PASSAGE_FACE = -6.5


# ---------------------------------------------------------------- vectors
def add(a, b):
    return (a[0] + b[0], a[1] + b[1], a[2] + b[2])


def sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def mul(a, s):
    return (a[0] * s, a[1] * s, a[2] * s)


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def norm(a):
    n = math.sqrt(dot(a, a)) or 1.0
    return (a[0] / n, a[1] / n, a[2] / n)


def lerp(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


IDENT = ((1, 0, 0), (0, 1, 0), (0, 0, 1))


def rot_x(a):
    c, s = math.cos(a), math.sin(a)
    return ((1, 0, 0), (0, c, -s), (0, s, c))


def rot_y(a):
    c, s = math.cos(a), math.sin(a)
    return ((c, 0, s), (0, 1, 0), (-s, 0, c))


def rot_z(a):
    c, s = math.cos(a), math.sin(a)
    return ((c, -s, 0), (s, c, 0), (0, 0, 1))


def mat_mul(a, b):
    return tuple(tuple(sum(a[i][k] * b[k][j] for k in range(3)) for j in range(3)) for i in range(3))


def apply(m, v):
    return (dot(m[0], v), dot(m[1], v), dot(m[2], v))


def basis_from_y(d):
    """A rotation taking +Y onto the unit vector d."""
    d = norm(d)
    up = (1, 0, 0) if abs(d[0]) < 0.9 else (0, 0, 1)
    x = norm(cross(up, d))
    z = cross(x, d)
    # Columns are the images of the local axes.
    return ((x[0], d[0], z[0]), (x[1], d[1], z[1]), (x[2], d[2], z[2]))


def linear(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


# ---------------------------------------------------------------- meshes
class Prim:
    def __init__(self, material):
        self.material = material
        self.pos, self.nrm, self.uv, self.col, self.idx = [], [], [], [], []

    def vert(self, p, n, uv, c):
        """`c` is an sRGB tint; glTF vertex colours are linear."""
        c = tuple(linear(x) for x in c)
        self.pos.append(p)
        self.nrm.append(norm(n))
        self.uv.append(uv)
        self.col.append(c)
        return len(self.pos) - 1

    def tri(self, a, b, c):
        pa, pb, pc = self.pos[a], self.pos[b], self.pos[c]
        if dot(cross(sub(pb, pa), sub(pc, pa)), cross(sub(pb, pa), sub(pc, pa))) < 1e-14:
            return
        self.idx += [a, b, c]


class Part:
    """One node's mesh: a primitive per material."""

    def __init__(self, name):
        self.name = name
        self.prims = {}

    def p(self, material):
        if material not in self.prims:
            self.prims[material] = Prim(material)
        return self.prims[material]

    def bounds(self):
        pts = [q for pr in self.prims.values() for q in pr.pos]
        return [min(q[i] for q in pts) for i in range(3)], [max(q[i] for q in pts) for i in range(3)]


WHITE = (1.0, 1.0, 1.0)


def const(c):
    return lambda *_: c


def lathe(part, mat, profile, seg=40, m=IDENT, t=(0, 0, 0), color=const(WHITE), u_wrap=1.0, v_scale=1.0, phase=0.0):
    """A surface of revolution about local +Y.

    `profile` is a list of (radius, height). Its normals lie on the right of
    its direction, so a profile rising at positive radius faces outward.
    `color(theta, i, y)` tints each vertex.
    """
    pr = part.p(mat)
    n = len(profile)
    length = [0.0]
    for i in range(1, n):
        length.append(length[-1] + math.dist(profile[i - 1], profile[i]))
    rings = []
    for i, (r, y) in enumerate(profile):
        a = profile[max(i - 1, 0)]
        b = profile[min(i + 1, n - 1)]
        tr, ty = b[0] - a[0], b[1] - a[1]
        nr, ny = ty, -tr
        ring = []
        for j in range(seg + 1):
            th = phase + 2 * math.pi * j / seg
            c, s = math.cos(th), -math.sin(th)
            p = apply(m, (r * c, y, r * s))
            nn = apply(m, (nr * c, ny, nr * s))
            ring.append(pr.vert(add(p, t), nn, (u_wrap * j / seg, length[i] * v_scale), color(th, i, y)))
        rings.append(ring)
    for i in range(n - 1):
        for j in range(seg):
            a, b = rings[i][j], rings[i][j + 1]
            c, d = rings[i + 1][j + 1], rings[i + 1][j]
            pr.tri(a, b, c)
            pr.tri(a, c, d)


def smooth(points, steps=4):
    """Catmull-Rom through the profile's points, for round shoulders."""
    out = []
    pts = [points[0]] + list(points) + [points[-1]]
    for i in range(1, len(pts) - 2):
        p0, p1, p2, p3 = pts[i - 1], pts[i], pts[i + 1], pts[i + 2]
        for k in range(steps):
            t = k / steps
            t2, t3 = t * t, t * t * t
            out.append(
                tuple(
                    0.5 * (2 * p1[d] + (-p0[d] + p2[d]) * t + (2 * p0[d] - 5 * p1[d] + 4 * p2[d] - p3[d]) * t2 + (-p0[d] + 3 * p1[d] - 3 * p2[d] + p3[d]) * t3)
                    for d in range(2)
                )
            )
    out.append(points[-1])
    return out


def cylinder(part, mat, r, y0, y1, seg=24, m=IDENT, t=(0, 0, 0), color=const(WHITE), caps=True):
    lathe(part, mat, [(r, y0), (r, y1)], seg, m, t, color)
    if caps:
        lathe(part, mat, [(0, y0), (r, y0)], seg, m, t, color)
        lathe(part, mat, [(r, y1), (0, y1)], seg, m, t, color)


def ring(part, mat, R, r, y, seg=40, tube_seg=8, m=IDENT, t=(0, 0, 0), color=const(WHITE)):
    """A torus round +Y: a band, hoop or flange."""
    prof = [(R + r * math.cos(a), y + r * math.sin(a)) for a in (2 * math.pi * k / tube_seg - math.pi / 2 for k in range(tube_seg + 1))]
    lathe(part, mat, prof, seg, m, t, color)


def box(part, mat, c, size, m=IDENT, color=const(WHITE), uv=1.0, faces="xXyYzZ"):
    """A box centred on c, rotated by m about its centre."""
    pr = part.p(mat)
    hx, hy, hz = size[0] / 2, size[1] / 2, size[2] / 2
    spec = {
        "X": ((1, 0, 0), (0, 0, -1), (0, 1, 0), hx, hz, hy, size[2], size[1]),
        "x": ((-1, 0, 0), (0, 0, 1), (0, 1, 0), hx, hz, hy, size[2], size[1]),
        "Y": ((0, 1, 0), (1, 0, 0), (0, 0, -1), hy, hx, hz, size[0], size[2]),
        "y": ((0, -1, 0), (1, 0, 0), (0, 0, 1), hy, hx, hz, size[0], size[2]),
        "Z": ((0, 0, 1), (1, 0, 0), (0, 1, 0), hz, hx, hy, size[0], size[1]),
        "z": ((0, 0, -1), (-1, 0, 0), (0, 1, 0), hz, hx, hy, size[0], size[1]),
    }
    for f in faces:
        n, u, v, dn, du, dv, su, sv = spec[f]
        corners = []
        for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
            p = add(add(mul(n, dn), mul(u, a * du)), mul(v, b * dv))
            q = add(c, apply(m, p))
            corners.append(pr.vert(q, apply(m, n), ((a + 1) / 2 * su * uv, (1 - b) / 2 * sv * uv), color(q)))
        pr.tri(corners[0], corners[1], corners[2])
        pr.tri(corners[0], corners[2], corners[3])


def tube(part, mat, path, radius, seg=16, color=const(WHITE), caps=False):
    """A pipe swept along a polyline with parallel-transported frames."""
    pr = part.p(mat)
    radii = radius if isinstance(radius, list) else [radius] * len(path)
    tangents = []
    for i in range(len(path)):
        a = path[max(i - 1, 0)]
        b = path[min(i + 1, len(path) - 1)]
        tangents.append(norm(sub(b, a)))
    up = (0, 1, 0) if abs(tangents[0][1]) < 0.9 else (1, 0, 0)
    nrm = norm(cross(tangents[0], up))
    rings = []
    length = 0.0
    for i, p in enumerate(path):
        if i:
            length += math.dist(path[i - 1], p)
            # Rotate the frame onto the new tangent.
            t0, t1 = tangents[i - 1], tangents[i]
            axis = cross(t0, t1)
            if dot(axis, axis) > 1e-12:
                nrm = norm(sub(nrm, mul(t1, dot(nrm, t1))))
        bi = cross(tangents[i], nrm)
        row = []
        for j in range(seg + 1):
            th = 2 * math.pi * j / seg
            d = add(mul(nrm, math.cos(th)), mul(bi, math.sin(th)))
            q = add(p, mul(d, radii[i]))
            row.append(pr.vert(q, d, (j / seg, length * 2), color(q)))
        rings.append(row)
    for i in range(len(path) - 1):
        for j in range(seg):
            a, b = rings[i][j], rings[i][j + 1]
            c, d = rings[i + 1][j + 1], rings[i + 1][j]
            pr.tri(a, b, c)
            pr.tri(a, c, d)
    if caps:
        for end, sign in ((0, -1), (len(path) - 1, 1)):
            centre = pr.vert(path[end], mul(tangents[end], sign), (0.5, 0.5), color(path[end]))
            row = rings[end]
            for j in range(seg):
                p0, p1 = pr.pos[row[j]], pr.pos[row[j + 1]]
                a = pr.vert(p0, mul(tangents[end], sign), (0, 0), color(p0))
                b = pr.vert(p1, mul(tangents[end], sign), (1, 0), color(p1))
                if sign > 0:
                    pr.tri(centre, a, b)
                else:
                    pr.tri(centre, b, a)


def arc(centre, r, a0, a1, steps, plane):
    """Points round an arc in a plane given by two unit axes."""
    u, v = plane
    return [add(centre, add(mul(u, r * math.cos(a)), mul(v, r * math.sin(a)))) for a in (a0 + (a1 - a0) * k / steps for k in range(steps + 1))]


def jitter(c, amount):
    k = 1 + rng.uniform(-amount, amount)
    return tuple(min(1.0, x * k) for x in c)


# ---------------------------------------------------------------- materials
MATERIALS = {
    # Worn copper on the stills and condensers. A polished finish picks up
    # a blue rim from the sky even inside the still room.
    "copper": dict(color=(0.80, 0.44, 0.27), metallic=0.55, roughness=0.78),
    "patina": dict(color=(0.42, 0.63, 0.56), metallic=0.1, roughness=0.7),
    "steel": dict(color=(0.66, 0.68, 0.70), metallic=0.85, roughness=0.26),
    "brass": dict(color=(0.86, 0.70, 0.38), metallic=0.75, roughness=0.32),
    "iron": dict(color=(0.20, 0.19, 0.18), metallic=0.5, roughness=0.55),
    "oak": dict(color=(1.0, 1.0, 1.0), metallic=0.0, roughness=0.72, texture="wood"),
    "paint": dict(color=(1.0, 1.0, 1.0), metallic=0.0, roughness=0.6),
    "glass": dict(color=(1.0, 1.0, 1.0), metallic=0.0, roughness=0.08),
    "stone": dict(color=(1.0, 1.0, 1.0), metallic=0.0, roughness=0.85),
    "lamp": dict(color=(1.0, 0.92, 0.75), metallic=0.0, roughness=0.4, emissive=(1.0, 0.78, 0.45)),
    "ghost": dict(color=(1.0, 1.0, 1.0), metallic=0.0, roughness=0.9, texture="ghost", blend=True),
}


# ---------------------------------------------------------------- textures
def png(width, height, rows, alpha=False):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))

    raw = b"".join(b"\0" + bytes(row) for row in rows)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6 if alpha else 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def value_noise(seed, cells):
    r = random.Random(seed)
    grid = [[r.random() for _ in range(cells)] for _ in range(cells)]

    def at(x, y):
        x, y = x * cells, y * cells
        x0, y0 = int(math.floor(x)), int(math.floor(y))
        fx, fy = x - x0, y - y0
        fx, fy = fx * fx * (3 - 2 * fx), fy * fy * (3 - 2 * fy)
        g = lambda i, j: grid[j % cells][i % cells]
        top = g(x0, y0) + (g(x0 + 1, y0) - g(x0, y0)) * fx
        bot = g(x0, y0 + 1) + (g(x0 + 1, y0 + 1) - g(x0, y0 + 1)) * fx
        return top + (bot - top) * fy

    return at


def wood_texture(size=512):
    """Tileable oak: grain running along v, with rays and darker latewood."""
    n1, n2, n3 = value_noise(1, 8), value_noise(2, 32), value_noise(3, 64)
    rows = []
    for y in range(size):
        v = y / size
        row = []
        for x in range(size):
            u = x / size
            warp = 0.9 * n1(u, v) + 0.25 * n2(u, v)
            g = 0.5 + 0.5 * math.sin(2 * math.pi * (22 * u + 3 * warp))
            late = g**6
            fleck = n3(u * 4 % 1, v) ** 8
            k = 0.78 + 0.16 * n2(u, v * 0.25) - 0.28 * late + 0.25 * fleck
            row += [int(max(0, min(255, c * k))) for c in (212, 178, 136)]
        rows.append(row)
    return png(size, size, rows)


def hershey(path):
    glyphs = []
    for line in path.read_text().splitlines():
        if len(line) < 10:
            continue
        left, right = ord(line[8]) - 82, ord(line[9]) - 82
        strokes, cur = [], []
        data = line[10:]
        for i in range(0, len(data) - 1, 2):
            pair = data[i : i + 2]
            if pair == " R":
                strokes.append(cur)
                cur = []
            else:
                cur.append((ord(pair[0]) - 82, ord(pair[1]) - 82))
        strokes.append(cur)
        glyphs.append((left, right, [s for s in strokes if len(s) > 1]))
    return glyphs


GHOST_SIZE = (2048, 640)
# Painted area on the wall, in metres.
GHOST_M = (8.6, 2.7)
GHOST_LINES = [
    ("DUNMORE", 0.3, 0.4, 13.0),
    ("FINE OLD HIGHLAND MALT WHISKY", 0.64, 0.16, 7.0),
    ("DISTILLED & BONDED HERE  EST. 1868", 0.85, 0.11, 6.0),
]


def ghost_texture():
    """A faded advert painted straight on the brick, a century of weather on it.

    Cream letters on a lost oxblood ground; the paint has gone from the mortar
    joints and flaked in patches, so the brick shows through.
    """
    w, h = GHOST_SIZE
    font = hershey(ROOT / "src" / "fonts" / "timesrb.jhf")
    ink = [[0.0] * w for _ in range(h)]
    for text, centre, height, pen in GHOST_LINES:
        glyphs = [font[ord(c) - 32] for c in text]
        advance = sum(right - left for left, right, _ in glyphs)
        # Capitals span 21 font units; keep a margin either side.
        scale = min(height * h / 21.0, 0.9 * w / advance)
        cx = (w - advance * scale) / 2
        top = centre * h - 10.5 * scale
        for left, right, strokes in glyphs:
            for stroke in strokes:
                pts = [(cx + (px - left) * scale, top + (py + 12) * scale) for px, py in stroke]
                for (ax, ay), (bx, by) in zip(pts, pts[1:]):
                    stamp_segment(ink, ax, ay, bx, by, pen * scale / 6.0)
            cx += (right - left) * scale
    flake, grain = value_noise(11, 24), value_noise(12, 160)
    weather = value_noise(13, 6)
    course = h / (GHOST_M[1] / 0.075)
    brick = w / (GHOST_M[0] / 0.225)
    rows = []
    for y in range(h):
        row = []
        fy = y / h
        joint_y = (y % course) < 1.6
        shift = (int(y // course) % 2) * brick / 2
        for x in range(w):
            fx = x / w
            joint = joint_y or ((x + shift) % brick) < 1.6
            border = min(fx, 1 - fx, fy, 1 - fy) * GHOST_M[0]
            ground = 1.0 if border > 0.12 else 0.0
            # Older paint near the base has weathered further.
            survive = 0.55 + 0.45 * weather(fx, fy) - 0.25 * fy
            loss = flake(fx, fy) * 0.7 + grain(fx, fy) * 0.5
            keep = max(0.0, min(1.0, (survive - loss + 0.35) * 3))
            a_ink = ink[y][x] * keep
            a_ground = ground * keep * 0.42
            if joint:
                a_ink *= 0.25
                a_ground *= 0.2
            if a_ink > 0.01:
                rgb = (226, 214, 186)
                a = 0.78 * a_ink + a_ground * (1 - a_ink)
                mix = a_ink / max(a, 1e-6) * 0.78
                rgb = tuple(int(c * mix + g * (1 - mix)) for c, g in zip(rgb, (86, 40, 32)))
            else:
                rgb, a = (86, 40, 32), a_ground
            row += [*rgb, int(255 * max(0.0, min(1.0, a)))]
        rows.append(row)
    return png(w, h, rows, alpha=True)


def stamp_segment(ink, ax, ay, bx, by, width):
    h, w = len(ink), len(ink[0])
    r = width / 2
    x0, x1 = int(max(0, min(ax, bx) - r - 2)), int(min(w - 1, max(ax, bx) + r + 2))
    y0, y1 = int(max(0, min(ay, by) - r - 2)), int(min(h - 1, max(ay, by) + r + 2))
    dx, dy = bx - ax, by - ay
    ll = dx * dx + dy * dy or 1e-9
    for y in range(y0, y1 + 1):
        row = ink[y]
        for x in range(x0, x1 + 1):
            t = max(0.0, min(1.0, ((x - ax) * dx + (y - ay) * dy) / ll))
            d = math.hypot(x - ax - t * dx, y - ay - t * dy)
            cover = r - d + 0.5
            if cover > row[x]:
                row[x] = min(1.0, cover)


# ---------------------------------------------------------------- pieces
COPPER = (1.0, 1.0, 1.0)


def copper_tint(th, i, y):
    # Heat-darkened near the base, brighter on the neck; a little mottling.
    k = 0.78 + 0.22 * min(1.0, y / 3.0) + 0.05 * math.sin(th * 7 + y * 5)
    return (min(1.0, k), min(1.0, k * 0.97), min(1.0, k * 0.94))


def pot_still(name, s, arm_to):
    """A copper pot still on a steel ring, with a boil ball, swan neck and a
    lyne arm falling to `arm_to` (local to the still)."""
    part = Part(name)
    body = [
        (0.0, 0.45), (0.85, 0.45), (1.18, 0.62), (1.34, 1.05), (1.38, 1.55), (1.30, 2.05),
        (1.06, 2.45), (0.72, 2.72), (0.50, 2.92), (0.56, 3.08), (0.64, 3.30), (0.60, 3.52),
        (0.44, 3.68), (0.36, 4.05), (0.29, 4.5), (0.24, 4.9), (0.22, 5.15),
    ]
    body = [(r * s, y * s) for r, y in body]
    lathe(part, "copper", smooth(body, 5), 64, color=copper_tint)
    top = body[-1]
    # The neck's top bend, closed by a dome.
    lathe(part, "copper", smooth([(top[0], top[1]), (top[0] * 0.95, top[1] + 0.08 * s), (top[0] * 0.6, top[1] + 0.16 * s), (0.0, top[1] + 0.19 * s)], 4), 48, color=copper_tint)
    # Riveted seams and the shoulder band.
    for y in (1.05, 1.55, 2.05, 2.92):
        r = next(rr for rr, yy in body if abs(yy - y * s) < 1e-6) if any(abs(yy - y * s) < 1e-6 for _, yy in body) else None
        if r:
            ring(part, "copper", r + 0.012 * s, 0.016 * s, y * s, 64, 6, color=const((0.8, 0.6, 0.5)))
    # A steel skirt it sits in, and a firebox door.
    cylinder(part, "iron", 0.95 * s, 0.0, 0.5 * s, 48)
    ring(part, "iron", 0.97 * s, 0.03 * s, 0.5 * s, 48, 6)
    box(part, "iron", (0.0, 0.24 * s, 0.96 * s), (0.42 * s, 0.3 * s, 0.04), color=const((0.6, 0.6, 0.6)))
    # A brass manway on the shoulder, facing the room, and two sight glasses.
    manway_m = rot_x(math.radians(-62))
    manway_t = (0.0, 2.38 * s, 0.98 * s)
    cylinder(part, "brass", 0.24 * s, -0.02, 0.06 * s, 32, manway_m, manway_t)
    for k in range(8):
        a = 2 * math.pi * k / 8
        cylinder(part, "brass", 0.022 * s, 0.05 * s, 0.1 * s, 8, manway_m, add(manway_t, apply(manway_m, (0.2 * s * math.cos(a), 0, 0.2 * s * math.sin(a)))))
    for a in (0.6, -0.6):
        m = mat_mul(rot_y(a), rot_x(math.pi / 2))
        p = apply(rot_y(a), (0.0, 3.3 * s, 0.6 * s))
        cylinder(part, "brass", 0.1 * s, 0.0, 0.05 * s, 24, m, p)
        cylinder(part, "glass", 0.075 * s, 0.05 * s, 0.06 * s, 24, m, p, color=const((0.25, 0.22, 0.18)))
    # The lyne arm: up out of the neck, over, and down to the condenser.
    neck = (0.0, top[1] + 0.1 * s, 0.0)
    dx, dz = arm_to[0], arm_to[2]
    flat = norm((dx, 0, dz))
    bend = add(neck, (0, 0.18 * s, 0))
    elbow = add(bend, mul(flat, 0.35 * s))
    path = [neck, add(neck, (0, 0.1 * s, 0))]
    path += arc(add(neck, add(mul(flat, 0.3 * s), (0, 0.12 * s, 0))), 0.3 * s, math.pi, math.pi / 2, 8, (flat, (0, 1, 0)))[1:]
    start = path[-1]
    path += [lerp(start, arm_to, k / 10) for k in range(1, 11)]
    tube(part, "copper", path, [0.13 * s] * 3 + [0.12 * s] * (len(path) - 3), 24, color=const((0.95, 0.9, 0.86)))
    _ = (bend, elbow)
    # Steel tie rods to the floor ring, as on the old stills.
    for k in range(4):
        a = math.pi / 4 + k * math.pi / 2
        foot = (0.88 * s * math.cos(a), 0.5 * s, -0.88 * s * math.sin(a))
        lug = (1.22 * s * math.cos(a), 0.62 * s, -1.22 * s * math.sin(a))
        tube(part, "iron", [foot, lug], 0.02, 8)
    return part


def condenser(name, h, r):
    part = Part(name)
    lathe(part, "copper", smooth([(0, 0.25), (r * 0.9, 0.25), (r, 0.4), (r, h - 0.3), (r * 0.85, h - 0.05), (r * 0.45, h + 0.08), (0, h + 0.1)], 4), 40, color=copper_tint)
    for y in (0.7, h * 0.5, h - 0.45):
        ring(part, "brass", r + 0.01, 0.022, y, 40, 6)
    for k in range(3):
        a = 2 * math.pi * k / 3 + 0.4
        tube(part, "iron", [(r * 0.8 * math.cos(a), 0.0, -r * 0.8 * math.sin(a)), (r * 0.8 * math.cos(a), 0.5, -r * 0.8 * math.sin(a))], 0.035, 8)
    # Cooling water in and out, and the low wines pipe to the spirit safe.
    tube(part, "copper", [(r * 0.9, 0.7, 0.0), (r + 0.25, 0.7, 0.0), (r + 0.3, 0.65, 0.0), (r + 0.3, 0.0, 0.0)], 0.035, 12)
    tube(part, "copper", [(-r * 0.9, h - 0.4, 0.0), (-r - 0.2, h - 0.4, 0.0), (-r - 0.25, h - 0.35, 0.0), (-r - 0.25, CEILING - 0.3, 0.0)], 0.04, 12)
    return part


def receiver(name, r, h):
    """A stainless spirit receiver on legs, with a gauge glass and manway."""
    part = Part(name)
    leg = 0.55
    steel = lambda th, i, y: jitter((0.96, 0.97, 1.0), 0.0) if i % 2 else (0.92, 0.93, 0.95)
    lathe(part, "steel", smooth([(0.0, leg), (r * 0.25, leg + 0.02), (r * 0.8, leg + 0.18), (r, leg + 0.3)], 4), 56)
    lathe(part, "steel", [(r, leg + 0.3), (r, leg + h)], 56, color=steel)
    lathe(part, "steel", smooth([(r, leg + h), (r * 0.94, leg + h + 0.12), (r * 0.6, leg + h + 0.26), (0.0, leg + h + 0.3)], 4), 56)
    # Weld seams round the shell.
    for k in range(1, 4):
        ring(part, "steel", r + 0.004, 0.008, leg + 0.3 + h * k / 4, 56, 4, color=const((0.75, 0.75, 0.76)))
    for k in range(4):
        a = math.pi / 4 + k * math.pi / 2
        x, z = (r - 0.12) * math.cos(a), -(r - 0.12) * math.sin(a)
        cylinder(part, "steel", 0.05, 0.0, leg + 0.25, 12, t=(x, 0, z))
        cylinder(part, "steel", 0.09, 0.0, 0.02, 16, t=(x, 0, z))
    # Top manway and vent.
    cylinder(part, "steel", 0.3, leg + h + 0.2, leg + h + 0.42, 32)
    ring(part, "steel", 0.3, 0.025, leg + h + 0.42, 32, 6)
    cylinder(part, "steel", 0.06, leg + h + 0.25, leg + h + 0.75, 12)
    tube(part, "steel", [(0.0, leg + h + 0.75, 0.0), (0.0, leg + h + 0.85, 0.0), (0.1, leg + h + 0.9, 0.0), (0.18, leg + h + 0.82, 0.0)], 0.06, 12)
    # A gauge glass up the side facing the room, with brass cocks.
    gx = r + 0.09
    for y in (leg + 0.5, leg + h - 0.2):
        tube(part, "brass", [(r - 0.02, y, 0.0), (gx, y, 0.0)], 0.025, 10)
        cylinder(part, "brass", 0.035, y - 0.05, y + 0.05, 12, t=(gx, 0, 0))
    cylinder(part, "glass", 0.018, leg + 0.55, leg + h - 0.25, 12, t=(gx, 0, 0), color=const((0.75, 0.55, 0.25)))
    # The outlet valve and a stencilled ID band.
    tube(part, "steel", [(0.0, leg + 0.05, 0.0), (0.0, 0.3, 0.0), (0.1, 0.22, 0.0), (0.45, 0.22, 0.0)], 0.045, 12)
    cylinder(part, "paint", 0.09, 0.15, 0.3, 16, rot_z(math.pi / 2), (0.32, 0.22, 0.0), color=const((0.55, 0.12, 0.1)))
    lathe(part, "paint", [(r + 0.003, leg + h * 0.62), (r + 0.003, leg + h * 0.72)], 56, color=lambda th, i, y: (0.12, 0.2, 0.15) if abs(th % (2 * math.pi)) < 1.2 or abs(th % (2 * math.pi)) > 5.1 else (0.92, 0.93, 0.95))
    return part


BARREL_LEN = 0.9
BARREL_HEAD = 0.29
BARREL_BILGE = 0.34


def barrel(name):
    """An oak cask lying with its axis on local +Y: staves, hoops, heads."""
    part = Part(name)
    half = BARREL_LEN / 2
    prof = [(BARREL_HEAD + (BARREL_BILGE - BARREL_HEAD) * (1 - (y / half) ** 2), y) for y in (half * (k / 10 - 1) * 2 / 2 * 2 for k in range(0, 11))]
    prof = [(BARREL_HEAD + (BARREL_BILGE - BARREL_HEAD) * (1 - (y / half) ** 2), y) for y in [-half + BARREL_LEN * k / 12 for k in range(13)]]
    staves = 28
    tones = [jitter((0.78, 0.6, 0.45), 0.12) for _ in range(staves)]

    def stave(th, i, y):
        return tones[int((th % (2 * math.pi)) / (2 * math.pi) * staves) % staves]

    lathe(part, "oak", prof, staves * 2, color=stave, u_wrap=3.0, v_scale=1.2)
    # Inside of the chime, then the recessed head with its boards.
    for sign in (-1, 1):
        y = sign * half
        inner = sign * (half - 0.035)
        if sign > 0:
            lathe(part, "oak", [(BARREL_HEAD, y), (BARREL_HEAD - 0.02, y), (BARREL_HEAD - 0.02, inner)], staves * 2, color=const((0.5, 0.38, 0.28)))
            head = [(BARREL_HEAD - 0.02, inner), (0.0, inner)]
        else:
            lathe(part, "oak", [(BARREL_HEAD - 0.02, inner), (BARREL_HEAD - 0.02, y), (BARREL_HEAD, y)], staves * 2, color=const((0.5, 0.38, 0.28)))
            head = [(0.0, inner), (BARREL_HEAD - 0.02, inner)]
        boards = [jitter((0.72, 0.55, 0.4), 0.1) for _ in range(5)]
        lathe(part, "oak", head, 48, color=lambda th, i, yy: boards[min(4, int((math.cos(th) * 0.5 + 0.5) * 5))])
        # Hoops: two at each end, iron, slightly proud of the staves.
        for off in (0.045, 0.17):
            yy = y - sign * off
            r = BARREL_HEAD + (BARREL_BILGE - BARREL_HEAD) * (1 - (yy / half) ** 2)
            lathe(part, "iron", [(r + 0.006, yy - 0.022), (r + 0.006, yy + 0.022)][:: 1], 56)
            lathe(part, "iron", [(r, yy - 0.022), (r + 0.006, yy - 0.022)], 56)
            lathe(part, "iron", [(r + 0.006, yy + 0.022), (r, yy + 0.022)], 56)
    # The bung, on the bilge.
    cylinder(part, "oak", 0.03, BARREL_BILGE - 0.01, BARREL_BILGE + 0.012, 12, rot_z(-math.pi / 2), color=const((0.4, 0.28, 0.2)))
    return part


def barrel_rack(name, n, tiers, pitch):
    """Oak dunnage: barrels lie head to the room on pairs of rails."""
    part = Part(name)
    span = n * pitch
    for t_i in range(tiers):
        y = 0.08 + t_i * (2 * BARREL_BILGE + 0.08)
        for x in (-0.25, 0.25):
            box(part, "oak", (x, y, 0.0), (0.12, 0.1, span + 0.2), color=const(jitter((0.55, 0.42, 0.3), 0.06)), uv=0.6)
            # Chocks between the casks.
            for k in range(n + 1):
                z = -span / 2 + k * pitch
                box(part, "oak", (x, y + 0.07, z), (0.1, 0.06, 0.12), color=const((0.5, 0.38, 0.28)), uv=0.6)
    return part


def bottle(part, t, tint):
    prof = smooth([(0.0, 0.0), (0.034, 0.0), (0.036, 0.01), (0.036, 0.19), (0.032, 0.215), (0.016, 0.24), (0.013, 0.262), (0.013, 0.282)], 2)
    label = lambda th, i, y: (0.92, 0.86, 0.68) if 0.06 < y < 0.15 else tint
    lathe(part, "glass", prof, 12, t=t, color=label)
    cylinder(part, "paint", 0.0145, 0.282, 0.3, 10, t=t, color=const((0.45, 0.12, 0.1)))


CRATE = (0.38, 0.33, 0.29)


def crate(name, tint):
    """A slatted wooden case of twelve bottles, three by four."""
    part = Part(name)
    w, h, d = CRATE
    wood = const(jitter((0.8, 0.66, 0.5), 0.06))
    box(part, "oak", (0, 0.006, 0), (w, 0.012, d), color=wood, uv=1.5)
    for sx in (-1, 1):
        for k, y in enumerate((0.06, 0.17, 0.28)):
            box(part, "oak", (sx * (w / 2 - 0.006), y, 0), (0.012, 0.08, d), color=const(jitter((0.8, 0.66, 0.5), 0.06)), uv=1.5)
    for sz in (-1, 1):
        for y in (0.06, 0.17, 0.28):
            box(part, "oak", (0, y, sz * (d / 2 - 0.006)), (w - 0.024, 0.08, 0.012), color=const(jitter((0.8, 0.66, 0.5), 0.06)), uv=1.5)
        for sx in (-1, 1):
            box(part, "oak", (sx * (w / 2 - 0.025), h / 2, sz * (d / 2 - 0.025)), (0.03, h, 0.03), color=const((0.6, 0.48, 0.36)), uv=1.5)
    # Rope handles on the ends.
    for sx in (-1, 1):
        tube(part, "paint", arc((sx * (w / 2 + 0.005), 0.25, 0.0), 0.05, 0.0, math.pi, 6, ((0, 0, 1), (sx * 0.4, 0.92, 0))), 0.008, 6, color=const((0.65, 0.55, 0.4)))
    for i in range(4):
        for j in range(3):
            bottle(part, (-w / 2 + 0.055 + i * 0.09, 0.012, -d / 2 + 0.055 + j * 0.09), tint)
    return part


def pallet(name):
    part = Part(name)
    for x in (-0.55, 0.0, 0.55):
        box(part, "oak", (x, 0.05, 0.0), (0.1, 0.1, 1.0), color=const(jitter((0.62, 0.5, 0.38), 0.08)), uv=1.2)
    for k in range(7):
        z = -0.45 + k * 0.15
        box(part, "oak", (0.0, 0.118, z), (1.2, 0.022, 0.1), color=const(jitter((0.75, 0.62, 0.46), 0.1)), uv=1.2)
    return part


def pendant(name, drop):
    part = Part(name)
    tube(part, "iron", [(0, 0, 0), (0, -drop, 0)], 0.006, 6)
    lathe(part, "paint", smooth([(0.03, -drop), (0.06, -drop - 0.06), (0.2, -drop - 0.2), (0.24, -drop - 0.24)], 3), 32, color=const((0.14, 0.27, 0.2)))
    lathe(part, "paint", smooth([(0.235, -drop - 0.235), (0.195, -drop - 0.195), (0.055, -drop - 0.055), (0.0, -drop - 0.05)], 3), 32, color=const((0.95, 0.93, 0.86)))
    lathe(part, "lamp", smooth([(0.0, -drop - 0.07), (0.05, -drop - 0.1), (0.055, -drop - 0.15), (0.03, -drop - 0.19), (0.0, -drop - 0.2)], 3), 20)
    return part


def ceiling(name):
    part = Part(name)
    beam = lambda q: jitter((0.45, 0.33, 0.24), 0.05)
    for k in range(6):
        z = ROOM_Z[0] + 1.1 + k * 2.0
        box(part, "oak", (0.0, CEILING - 0.18, z), (ROOM_X[1] - ROOM_X[0], 0.34, 0.24), color=beam, uv=0.7, faces="xXyzZ")
    # Boards over the beams, running north-south.
    n = 23
    for k in range(n):
        x = ROOM_X[0] + (k + 0.5) * (ROOM_X[1] - ROOM_X[0]) / n
        box(part, "oak", (x, CEILING - 0.012, 0.0), ((ROOM_X[1] - ROOM_X[0]) / n - 0.006, 0.024, ROOM_Z[1] - ROOM_Z[0]), color=const(jitter((0.55, 0.43, 0.32), 0.1)), uv=0.5, faces="y")
    return part


def floor(name):
    """Worn flagstones laid in courses, each its own colour."""
    part = Part(name)
    z = ROOM_Z[0]
    while z < ROOM_Z[1] - 0.01:
        d = min(rng.choice((0.5, 0.6, 0.7)), ROOM_Z[1] - z)
        x = ROOM_X[0] - rng.uniform(0, 0.4)
        while x < ROOM_X[1] - 0.01:
            w = rng.choice((0.6, 0.75, 0.9))
            x0, x1 = max(x, ROOM_X[0]), min(x + w, ROOM_X[1])
            if x1 - x0 > 0.05:
                g = rng.uniform(0.5, 0.66)
                tint = (g, g * 0.97, g * 0.9)
                box(part, "stone", ((x0 + x1) / 2, 0.006, z + d / 2), (x1 - x0 - 0.008, 0.012, d - 0.008), color=const(tint), faces="YxXzZ")
            x += w
        z += d
    # The doorway's stone sill, out to the passage face.
    box(part, "stone", ((DOOR_X[0] + DOOR_X[1]) / 2, 0.01, (ROOM_Z[0] + PASSAGE_FACE) / 2), (DOOR_X[1] - DOOR_X[0], 0.02, ROOM_Z[0] - PASSAGE_FACE), color=const((0.62, 0.6, 0.55)), faces="YxXzZ")
    # A gutter of dark grit under the flags' joints.
    box(part, "stone", (0.0, 0.001, 0.0), (ROOM_X[1] - ROOM_X[0], 0.002, ROOM_Z[1] - ROOM_Z[0]), color=const((0.16, 0.15, 0.14)), faces="Y")
    return part


def doors(name):
    """Ledged, braced and painted double doors, folded back into the room,
    and the timber frame round the doorway on the passage side."""
    part = Part(name)
    green = (0.16, 0.26, 0.2)
    leaf = (DOOR_X[1] - DOOR_X[0]) / 2 - 0.02
    for hinge_x, sign in ((DOOR_X[0], 1), (DOOR_X[1], -1)):
        x = hinge_x + sign * 0.05
        z0 = ROOM_Z[0] + 0.02
        # Vertical boards with V joints.
        n = 6
        for k in range(n):
            z = z0 + (k + 0.5) * leaf / n
            box(part, "paint", (x, DOOR_TOP / 2 - 0.02, z), (0.045, DOOR_TOP - 0.06, leaf / n - 0.008), color=const(jitter(green, 0.05)), uv=1.0)
        # Ledges and a brace on the face to the room.
        for y in (0.3, DOOR_TOP / 2, DOOR_TOP - 0.3):
            box(part, "paint", (x + sign * 0.04, y, z0 + leaf / 2), (0.035, 0.16, leaf - 0.06), color=const(green))
        brace_len = math.hypot(leaf - 0.12, DOOR_TOP / 2 - 0.3)
        ang = math.atan2(DOOR_TOP / 2 - 0.3, leaf - 0.12)
        for y_mid in (DOOR_TOP * 0.25 + 0.075, DOOR_TOP * 0.75 - 0.075):
            box(part, "paint", (x + sign * 0.04, y_mid, z0 + leaf / 2), (0.03, 0.13, brace_len), rot_x(ang), color=const(green))
        # Strap hinges.
        for y in (0.3, DOOR_TOP - 0.3):
            box(part, "iron", (x + sign * 0.064, y, z0 + 0.25), (0.008, 0.05, 0.5))
    # Frame on the passage face.
    frame = const((0.32, 0.24, 0.18))
    zf = PASSAGE_FACE - 0.04
    for x in (DOOR_X[0] - 0.08, DOOR_X[1] + 0.08):
        box(part, "oak", (x, DOOR_TOP / 2 + 0.06, zf), (0.16, DOOR_TOP + 0.12, 0.08), color=frame)
    box(part, "oak", ((DOOR_X[0] + DOOR_X[1]) / 2, DOOR_TOP + 0.1, zf), (DOOR_X[1] - DOOR_X[0] + 0.32, 0.2, 0.09), color=frame)
    # Reveals: lining the cut through the wall.
    for x, f in ((DOOR_X[0] + 0.01, "X"), (DOOR_X[1] - 0.01, "x")):
        box(part, "oak", (x, DOOR_TOP / 2, (ROOM_Z[0] + PASSAGE_FACE) / 2), (0.02, DOOR_TOP, ROOM_Z[0] - PASSAGE_FACE), color=const((0.42, 0.32, 0.24)), faces=f)
    box(part, "oak", ((DOOR_X[0] + DOOR_X[1]) / 2, DOOR_TOP - 0.01, (ROOM_Z[0] + PASSAGE_FACE) / 2), (DOOR_X[1] - DOOR_X[0], 0.02, ROOM_Z[0] - PASSAGE_FACE), color=const((0.42, 0.32, 0.24)), faces="y")
    return part


ROOF = 8.2


def pagoda(name):
    """The kiln's copper pagoda vent, the old maltings' sign on the skyline."""
    part = Part(name)
    base = 1.3
    white = const((0.9, 0.88, 0.82))
    # A louvred timber drum on a stone kerb.
    box(part, "stone", (0, 0.1, 0), (2.0, 0.2, 2.0), color=const((0.62, 0.58, 0.52)))
    box(part, "paint", (0, 0.2 + base / 2, 0), (1.8, base, 1.8), color=const((0.28, 0.27, 0.25)))
    for k in range(7):
        y = 0.35 + k * 0.16
        for face in range(4):
            m = rot_y(face * math.pi / 2)
            box(part, "paint", apply(m, (0, y, 0.93)), (1.6, 0.03, 0.14), mat_mul(m, rot_x(math.radians(40))), color=white)
    for face in range(4):
        m = rot_y(face * math.pi / 2)
        for sx in (-1, 1):
            box(part, "paint", apply(m, (sx * 0.86, 0.2 + base / 2, 0.92)), (0.08, base, 0.08), m, color=white)
    # The flared pyramid roof, copper gone green.
    y0 = 0.2 + base
    # Lathed with four sides, so each radius reaches a corner.
    c = math.sqrt(2)
    lathe(part, "patina", [(1.25 * c, y0 - 0.05), (1.25 * c, y0), (1.02 * c, y0 + 0.18), (0.6 * c, y0 + 0.62), (0.4 * c, y0 + 0.9)], 4, phase=math.pi / 4, color=lambda th, i, y: (1.0, 1.0, 1.0) if i % 2 else (0.9, 0.95, 0.92))
    lathe(part, "patina", [(0.0, y0 - 0.05), (1.25 * c, y0 - 0.05)], 4, phase=math.pi / 4)
    # Its lantern and cap.
    y1 = y0 + 0.9
    box(part, "paint", (0, y1 + 0.25, 0), (0.62, 0.5, 0.62), color=const((0.25, 0.25, 0.24)))
    for k in range(3):
        for face in range(4):
            m = rot_y(face * math.pi / 2)
            box(part, "paint", apply(m, (0, y1 + 0.1 + k * 0.15, 0.32)), (0.56, 0.025, 0.1), mat_mul(m, rot_x(math.radians(40))), color=white)
    lathe(part, "patina", [(0.45 * c, y1 + 0.5), (0.45 * c, y1 + 0.55), (0.25 * c, y1 + 0.78), (0.03 * c, y1 + 1.05)], 4, phase=math.pi / 4)
    lathe(part, "patina", [(0.0, y1 + 0.5), (0.45 * c, y1 + 0.5)], 4, phase=math.pi / 4)
    # A weathervane on the finial.
    cylinder(part, "iron", 0.015, y1 + 1.0, y1 + 1.7, 8)
    lathe(part, "brass", smooth([(0.0, y1 + 1.12), (0.06, y1 + 1.16), (0.06, y1 + 1.22), (0.0, y1 + 1.26)], 3), 16)
    box(part, "iron", (0.0, y1 + 1.5, 0.0), (0.02, 0.02, 0.6))
    box(part, "iron", (0.0, y1 + 1.5, 0.0), (0.6, 0.02, 0.02))
    box(part, "iron", (0.0, y1 + 1.62, 0.12), (0.01, 0.14, 0.36), color=const((0.7, 0.7, 0.7)))
    return part


def ghost_sign(name):
    part = Part(name)
    pr = part.p("ghost")
    w, h = GHOST_M
    # The north wall's face is world z = -10, local 6.5; just proud of it.
    z = 6.5 + 0.012
    y = 0.8 + h / 2
    n = (0, 0, 1)
    a = pr.vert((-w / 2, y - h / 2, z), n, (0, 1), WHITE)
    b = pr.vert((w / 2, y - h / 2, z), n, (1, 1), WHITE)
    c = pr.vert((w / 2, y + h / 2, z), n, (1, 0), WHITE)
    d = pr.vert((-w / 2, y + h / 2, z), n, (0, 0), WHITE)
    pr.tri(a, b, c)
    pr.tri(a, c, d)
    return part


# ---------------------------------------------------------------- layout
def build():
    """Pieces and where they stand, local to MODEL_POS."""
    nodes = []
    meshes = {}

    def place(part, t, r=(0, 0, 0, 1)):
        key = part.name.rstrip("0123456789 ")
        meshes.setdefault(part.name, part)
        nodes.append((part.name, part, t, r))

    still_1 = (-3.0, 0.0, 3.55)
    cond_1 = (-1.0, 0.0, 5.45)
    place(pot_still("wash still", 1.0, add(sub(cond_1, still_1), (0, 3.55, 0))), still_1)
    place(condenser("wash still condenser", 3.4, 0.32), cond_1)
    still_2 = (0.9, 0.0, 3.95)
    cond_2 = (2.6, 0.0, 5.5)
    place(pot_still("spirit still", 0.8, add(sub(cond_2, still_2), (0, 3.05, 0))), still_2)
    place(condenser("spirit still condenser", 2.9, 0.27), cond_2)
    for k, z in enumerate((-3.6, -1.05)):
        place(receiver(f"spirit receiver {k + 1}", 1.02, 3.9), (-3.4, 0.0, z))
    # Racked casks along the east wall, heads to the room.
    pitch = 0.74
    n, tiers = 9, 3
    rack_z = -0.35
    place(barrel_rack("cask rack", n, tiers, pitch), (3.95, 0.0, rack_z))
    cask = barrel("cask")
    lying = math.sqrt(0.5)
    for t_i in range(tiers):
        y = 0.08 + 0.05 + 0.06 + BARREL_BILGE + t_i * (2 * BARREL_BILGE + 0.08)
        for k in range(n):
            if t_i == tiers - 1 and k in (2, 7):
                continue
            z = rack_z - (n - 1) * pitch / 2 + k * pitch
            # Lying with the axis along x; each turned so the bungs vary.
            spin = rng.uniform(-0.5, 0.5)
            q = quat_mul((0, 0, -lying, lying), (0, math.sin(spin / 2), 0, math.cos(spin / 2)))
            place(cask, (3.95, y, z), q)
    # Two casks stood on end by the door, one with a crate on it.
    for x, z in ((0.05, -5.55), (0.85, -5.6)):
        place(cask, (x, BARREL_LEN / 2, z), (0, math.sin(rng.uniform(0, 3)), 0, 1.0))
    # Pallets of bottle crates against the passage wall.
    tints = [(0.42, 0.24, 0.1), (0.22, 0.32, 0.16)]
    crates = [crate(f"bottle crate {k + 1}", tints[k]) for k in range(2)]
    plt = pallet("pallet")
    stacks = []
    for px in (-2.55, -1.2):
        pz = -5.45
        place(plt, (px, 0.0, pz))
        for layer in range(4 if px < -2 else 3):
            for i in range(3):
                for j in range(3):
                    yaw = rng.uniform(-0.03, 0.03)
                    place(
                        crates[(i + j + layer) % 2],
                        (px - 0.4 + i * 0.4, 0.13 + layer * (CRATE[1] + 0.003), pz - 0.31 + j * 0.31),
                        (0, math.sin(yaw / 2), 0, math.cos(yaw / 2)),
                    )
        stacks.append(px)
    place(crates[0], (0.05, BARREL_LEN, -5.55), (0, math.sin(0.2), 0, math.cos(0.2)))
    lamp = pendant("pendant lamp", 2.1)
    for x in (-1.6, 1.4):
        for z in (-3.9, 0.1, 2.1):
            if (x, z) == (-1.6, 2.1):
                continue
            place(lamp, (x, CEILING - 0.34, z + 1.0 if z == 2.1 else z))
    place(ceiling("ceiling"), (0, 0, 0))
    place(floor("floor"), (0, 0, 0))
    place(doors("doors"), (0, 0, 0))
    place(pagoda("kiln pagoda"), (0.0, ROOF, 2.0))
    place(ghost_sign("ghost sign"), (0, 0, 0))
    return nodes


def quat_mul(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return (
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    )


# ---------------------------------------------------------------- glb
def write(nodes):
    bin_ = bytearray()
    views, accessors = [], []

    def view(data, target=None):
        while len(bin_) % 4:
            bin_.append(0)
        views.append({"buffer": 0, "byteOffset": len(bin_), "byteLength": len(data), **({"target": target} if target else {})})
        bin_.extend(data)
        return len(views) - 1

    def accessor(values, kind, comp=5126, target=34962, minmax=False):
        width = {"VEC2": 2, "VEC3": 3, "SCALAR": 1}[kind]
        if comp == 5125:
            data = struct.pack(f"<{len(values)}I", *values)
        else:
            flat = [c for v in values for c in v]
            data = struct.pack(f"<{len(flat)}f", *flat)
        acc = {"bufferView": view(data, target), "componentType": comp, "count": len(values), "type": kind}
        if minmax:
            acc["min"] = [min(v[i] for v in values) for i in range(width)]
            acc["max"] = [max(v[i] for v in values) for i in range(width)]
        accessors.append(acc)
        return len(accessors) - 1

    textures = {"wood": wood_texture(), "ghost": ghost_texture()}
    images, tex_index = [], {}
    for key, data in textures.items():
        images.append({"bufferView": view(data), "mimeType": "image/png", "name": key})
        tex_index[key] = len(images) - 1

    mat_index, materials = {}, []
    for key, m in MATERIALS.items():
        pbr = {"baseColorFactor": [*(linear(c) for c in m["color"]), 1.0], "metallicFactor": m["metallic"], "roughnessFactor": m["roughness"]}
        if "texture" in m:
            pbr["baseColorTexture"] = {"index": tex_index[m["texture"]]}
        entry = {"name": key, "pbrMetallicRoughness": pbr}
        if "emissive" in m:
            entry["emissiveFactor"] = list(m["emissive"])
        if m.get("blend"):
            entry["alphaMode"] = "BLEND"
        mat_index[key] = len(materials)
        materials.append(entry)

    mesh_index, meshes = {}, []
    out_nodes = []
    for name, part, t, r in nodes:
        if id(part) not in mesh_index:
            prims = []
            for key, pr in part.prims.items():
                if not pr.idx:
                    continue
                attrs = {
                    "POSITION": accessor(pr.pos, "VEC3", minmax=True),
                    "NORMAL": accessor(pr.nrm, "VEC3"),
                    "TEXCOORD_0": accessor(pr.uv, "VEC2"),
                    "COLOR_0": accessor(pr.col, "VEC3"),
                }
                prims.append({"attributes": attrs, "indices": accessor(pr.idx, "SCALAR", 5125, 34963), "material": mat_index[key]})
            meshes.append({"name": part.name, "primitives": prims})
            mesh_index[id(part)] = len(meshes) - 1
        node = {"name": name, "mesh": mesh_index[id(part)], "translation": list(t)}
        if tuple(r) != (0, 0, 0, 1):
            n = math.sqrt(sum(c * c for c in r))
            node["rotation"] = [c / n for c in r]
        out_nodes.append(node)

    gltf = {
        "asset": {"version": "2.0", "generator": "scripts/make-distillery.py"},
        "scene": 0,
        "scenes": [{"nodes": list(range(len(out_nodes)))}],
        "nodes": out_nodes,
        "meshes": meshes,
        "materials": materials,
        "textures": [{"source": i, "sampler": 0} for i in range(len(images))],
        "samplers": [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}],
        "images": images,
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": len(bin_)}],
    }
    js = json.dumps(gltf, separators=(",", ":")).encode()
    js += b" " * (-len(js) % 4)
    while len(bin_) % 4:
        bin_.append(0)
    glb = struct.pack("<III", 0x46546C67, 2, 12 + 8 + len(js) + 8 + len(bin_))
    glb += struct.pack("<II", len(js), 0x4E4F534A) + js
    glb += struct.pack("<II", len(bin_), 0x004E4942) + bytes(bin_)
    OUT.write_bytes(glb)
    tris = sum(len(p.idx) // 3 for part in {id(n[1]): n[1] for n in nodes}.values() for p in part.prims.values())
    print(OUT.relative_to(ROOT), len(glb), "bytes,", len(out_nodes), "nodes,", tris, "unique triangles")


if __name__ == "__main__":
    write(build())
