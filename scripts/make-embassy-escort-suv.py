#!/usr/bin/env python3
"""Makes the Embassy's armoured SUV, a long black American flagship (#814).

    pip install bpy numpy
    python3 scripts/make-embassy-escort-suv.py

Run it from the repository root. Photographs of an armoured 2025 full-size SUV
were a visual reference only; the car wears a crest of its own and no maker's
name. x points to the car's left, y up and z ahead, in metres. `--solids FILE`
writes the collision boxes in the car's frame.
"""

import json
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import vehicle_kit as kit  # noqa: E402  (loads bpy, which brings the next two)
import bmesh  # noqa: E402
from mathutils import Matrix, Vector  # noqa: E402
from vehicle_kit import (Surface, beam, box, copy, curve, front, lathe, lettering, loft,  # noqa: E402
                         prism, rod, rounded, side, tube, tyre)

AXLES = (1.93, -1.475)
WHEEL, RIM, TRACK = 0.42, 0.318, 0.866
SILL = 0.34


def V(*a):
    return Vector(a)


def paints():
    m = kit.material
    return {
        # A black mirror: the clear coat shows the sky and little else.
        "body": m("Black clearcoat", 0x505257, 1.0, 0.07),
        "gloss": m("Piano black trim", 0x2C2D30, 1.0, 0.13),
        "satin": m("Satin black trim", 0x1C1D1F, 0.15, 0.48),
        "frame": m("Suspension and chassis", 0x121314, 0.1, 0.8),
        "mesh": m("Dark chrome mesh", 0x54575C, 1.0, 0.24),
        "chrome": m("Chrome", 0xD9DDE0, 0.97, 0.09),
        "smoke": m("Smoked chrome", 0x6D7075, 1.0, 0.16),
        "alloy": m("Satin black alloy", 0x3E4044, 0.95, 0.31),
        "steel": m("Brake steel", 0x8D9093, 0.8, 0.38),
        "red": m("Red calliper", 0xB01418, 0.1, 0.3),
        "rubber": m("Road rubber", 0x17181A, 0.01, 0.83),
        "seal": m("Window gaskets", 0x08090A, 0.0, 0.8),
        "gap": m("Panel gaps", 0x030303, 1.0, 0.9),
        "privacy": m("Privacy glass", 0x25282C, 1.0, 0.045),
        "screen": m("Ballistic windscreen", 0x10181A, 0.3, 0.04, 0.42),
        "cover": m("Lamp cover", 0xC9D2D6, 0.2, 0.05, 0.16),
        "lens": m("Lamp lenses", 0xE6ECEF, 0.27, 0.15, glow=(0.2, 0.19, 0.16)),
        "glow": m("Daytime running lamp", 0xF6F9FC, 0.0, 0.25, glow=(0.95, 0.97, 1.0)),
        "amber": m("Amber lens", 0xE8790C, 0.1, 0.22, glow=(0.20, 0.062, 0.003)),
        "ruby": m("Ruby lens", 0x7A0A0C, 0.35, 0.08, glow=(0.030, 0.0005, 0.0005)),
        "ember": m("Tail lamp core", 0xB01412, 0.1, 0.25, glow=(0.16, 0.004, 0.003)),
        "leather": m("Grey leather", 0x8C8880, 0.0, 0.6),
        "lining": m("Cabin lining", 0x1D1D1F, 0.0, 0.82),
        "dash": m("Dashboard display", 0x0A0D12, 0.4, 0.1),
        "tag": m("Number plate", 0xE8EAEA, 0.05, 0.45),
        "blue": m("Plate lettering", 0x1B2F63, 0.05, 0.45),
        "plum": m("Crest enamel", 0x6E1226, 0.3, 0.2),
    }


# ------------------------------------------------------------------ surfaces

def table(*points):
    """A smooth curve through (input, value) points, flat beyond its ends."""
    xs, ys = [p[0] for p in points], [p[1] for p in points]
    slope = [(b - a) / (d - c) for a, b, c, d in zip(ys, ys[1:], xs, xs[1:])]
    # Limited slopes, so the curve never overshoots its points.
    tangent = [slope[0]] + [0 if a * b <= 0 else 2 * a * b / (a + b) for a, b in zip(slope, slope[1:])] + [slope[-1]]

    def value(x):
        if x <= xs[0]:
            return ys[0]
        if x >= xs[-1]:
            return ys[-1]
        i = max(k for k in range(len(xs) - 1) if xs[k] <= x)
        h = xs[i + 1] - xs[i]
        t = (x - xs[i]) / h
        return ((2 * t ** 3 - 3 * t * t + 1) * ys[i] + (t ** 3 - 2 * t * t + t) * h * tangent[i]
                + (3 * t * t - 2 * t ** 3) * ys[i + 1] + (t ** 3 - t * t) * h * tangent[i + 1])
    return value


def ease(a, b, x):
    t = min(1, max(0, (x - a) / (b - a)))
    return t * t * (3 - 2 * t)


# Half the car seen from above, from the middle of the nose round to the tail.
PLAN = [(0, 2.880), (0.30, 2.873), (0.55, 2.850), (0.76, 2.812), (0.885, 2.752), (0.958, 2.650), (0.988, 2.48), (1.004, 2.12),
        (1.015, 1.55), (1.018, 0.95), (1.018, 0.30), (1.018, -0.40), (1.018, -1.05), (1.015, -1.60), (1.004, -2.15), (0.982, -2.46),
        (0.935, -2.68), (0.83, -2.81), (0.62, -2.862), (0.32, -2.876), (0, -2.880)]
# Height of the shoulder, and of the bonnet along its middle.
SHOULDER = table((-2.9, 1.300), (-1.5, 1.302), (0.0, 1.288), (1.0, 1.262), (1.6, 1.225), (2.2, 1.178), (2.6, 1.135), (2.8, 1.108))
RIDGE = table((1.0, 1.300), (1.6, 1.282), (2.2, 1.245), (2.6, 1.200), (2.75, 1.166), (2.88, 1.120))
# How far each height sits inside the plan: sides, nose and tail.
FLANK = table((0, 0.055), (0.03, 0.030), (0.07, 0.020), (0.165, 0.016), (0.19, 0.003), (0.45, 0.0), (0.72, 0.003), (0.815, 0.0),
              (0.845, 0.005), (0.90, 0.011), (0.955, 0.020), (0.985, 0.035), (1.0, 0.060))
NOSE = table((0, 0.07), (0.05, 0.022), (0.10, 0.004), (0.30, 0.0), (0.335, 0.016), (0.40, 0.030), (0.90, 0.050), (0.955, 0.056),
             (0.985, 0.068), (1.0, 0.094))
TAIL = table((0, 0.10), (0.06, 0.03), (0.12, 0.004), (0.39, 0.0), (0.415, 0.012), (0.43, 0.052), (0.8, 0.056), (0.955, 0.058), (0.985, 0.070), (1.0, 0.104))
ROWS = (0, 0.03, 0.07, 0.12, 0.165, 0.19, 0.24, 0.30, 0.335, 0.37, 0.40, 0.415, 0.43, 0.50, 0.58, 0.66, 0.74, 0.79, 0.815, 0.845, 0.875,
        0.90, 0.93, 0.955, 0.972, 0.985, 0.994, 1.0)


def outline(points, per):
    """Evenly turning points round a half plan, each with its way out."""
    pts = curve([(x, 0, z) for x, z in points], per)
    out = []
    for i, q in enumerate(pts):
        a, b = pts[max(0, i - 1)], pts[min(len(pts) - 1, i + 1)]
        n = V(a.z - b.z, 0, b.x - a.x).normalized()
        if i in (0, len(pts) - 1):
            n = V(0, 0, 1 if i == 0 else -1)
        out.append((q.x, q.z, n.x, n.z))
    return out


def whole(half):
    """Joins a half ring to its mirror image."""
    return half + [V(-q.x, q.y, q.z) for q in reversed(half[1:-1])]


def bonnet(x, z, edge, wide, behind):
    f = abs(x) / wide if wide > 1e-6 else 0
    # It rolls up from the nose over the first 30 cm.
    y = edge + (RIDGE(z) - edge) * (1 - f ** 2.6) * (1 - (1 - min(1, max(0, behind) / 0.26)) ** 3.0)
    # Two creases run back from the grille to the foot of the screen.
    crease = 0.50
    y += 0.017 * (ease(crease + 0.10, crease, f) - 0.35 * ease(crease, crease - 0.22, f)) * ease(0.03, 0.40, behind)
    return y


def make_body(p):
    half = outline(PLAN, 4)

    def at(o, t):
        x, z, nx, nz = o
        d = nx * nx * FLANK(t) + nz * nz * (NOSE if nz > 0 else TAIL)(t)
        return V(max(0, x - nx * d), SILL + (SHOULDER(z) - SILL) * t, z - nz * d)

    rings = [whole([at(o, t) for o in half]) for t in ROWS]
    top = [at(o, 1) for o in half]
    lip = sorted({round(q.x, 5): q.z for q in top if q.z > 2.0}.items())
    lip = table(*lip)
    # Over the top: the bonnet ahead of the screen, a well for the cabin behind.
    for f in (0.985, 0.96, 0.93, 0.89, 0.84, 0.78, 0.72, 0.66, 0.61, 0.57, 0.53, 0.50, 0.46, 0.40, 0.32, 0.22, 0.11, 0.0):
        ring = []
        for q in top:
            z = q.z
            well = ease(1.02, 0.94, z) * ease(-0.75, -0.60, z) * ease(0.965, 0.90, f)
            y = bonnet(q.x * f, z, q.y, q.x, lip(q.x * f) - z)
            ring.append(V(q.x * f, y + (0.90 - y) * well, z))
        rings.append(whole(ring))
    body = loft(rings, p["body"], smooth=30, name="body")
    # Close the floor.
    n = len(rings[0])
    kit.bpy.data.objects.remove(body)
    verts = [q for r in rings for q in r]
    faces = [(i * n + k, i * n + (k + 1) % n, (i + 1) * n + (k + 1) % n, (i + 1) * n + k) for i in range(len(rings) - 1) for k in range(n)]
    faces.append(tuple(range(n))[::-1])
    return kit.add("body", verts, faces, p["body"], 30)


# The cabin at the shoulder and at the edge of the roof, point for point.
CABIN_LOW = [(0, 1.250), (0.34, 1.228), (0.62, 1.158), (0.80, 1.050), (0.885, 0.935), (0.930, 0.760), (0.948, 0.40), (0.952, -0.20),
             (0.952, -1.20), (0.944, -2.00), (0.922, -2.43), (0.866, -2.640), (0.755, -2.738), (0.475, -2.776), (0, -2.786)]
CABIN_TOP = [(0, 0.500), (0.30, 0.486), (0.54, 0.436), (0.675, 0.350), (0.728, 0.255), (0.757, 0.110), (0.775, -0.10), (0.785, -0.50),
             (0.785, -1.28), (0.774, -1.96), (0.756, -2.32), (0.712, -2.490), (0.62, -2.568), (0.40, -2.603), (0, -2.612)]
EAVES = table((-2.62, 1.792), (-2.0, 1.812), (-0.8, 1.822), (0.0, 1.816), (0.5, 1.800))


def make_cabin(p, inner=0.0):
    """The cabin, or the room `inner` metres inside its skin."""
    low, top = outline(CABIN_LOW, 4), outline(CABIN_TOP, 4)
    rings = []
    foot = 1.0 if inner else 1.15
    for k in range(-2, 13):
        t = k / 12
        ring = []
        for (x0, z0, ax, az), (x1, z1, bx, bz) in zip(low, top):
            y0 = SHOULDER(z0) - 0.012
            swell = (0.022 * 4 * t * (1 - t) if t > 0 else 0) - inner
            nx, nz = ax + (bx - ax) * t, az + (bz - az) * t
            y = y0 + (EAVES(z1) - inner - y0) * t
            ring.append(V(max(0, x0 + (x1 - x0) * t + nx * swell), y if k > -2 else foot, z0 + (z1 - z0) * t + nz * swell))
        rings.append(whole(ring))
    edge = None
    for k in range(1, 8):  # round into the roof
        a = math.pi / 2 * k / 7
        edge = [V(max(0, x - nx * (inner + 0.085 * (1 - math.cos(a)))), EAVES(z) - inner + 0.050 * math.sin(a), z - nz * (inner + 0.085 * (1 - math.cos(a)))) for x, z, nx, nz in top]
        rings.append(whole(edge))
    for f in (0.94, 0.86, 0.74, 0.60, 0.44, 0.24, 0.0):
        rings.append(whole([V(q.x * f, q.y + 0.026 * (1 - f ** 2.2), q.z) for q in edge]))
    n = len(rings[0])
    verts = [q for r in rings for q in r]
    faces = [(i * n + k, i * n + (k + 1) % n, (i + 1) * n + (k + 1) % n, (i + 1) * n + k) for i in range(len(rings) - 1) for k in range(n)]
    faces.append(tuple(range(n))[::-1])
    return kit.add("cabin", verts, faces, p["body"], 35)


def volume(obj):
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    size, sound = abs(bm.calc_volume(signed=True)), all(len(e.link_faces) == 2 for e in bm.edges)
    bm.free()
    return size, sound


def cut(obj, tool, kind="DIFFERENCE"):
    """Cuts a solid and proves it: a failed cut is tried again a hair away."""
    before, size = volume(obj)[0], volume(tool)[0]
    for nudge in range(8):
        trial, blade = copy(obj), copy(tool)
        for v in blade.data.vertices:
            v.co += V(0.00013, 0.00017, 0.00011) * nudge
        kit.boolean(trial, [blade], kind)
        after, sound = volume(trial)
        lost = before - after
        if sound and (0 < lost < size * 1.02 if kind == "DIFFERENCE" else 0 < after < size * 1.02):
            obj.data = trial.data
            kit.bpy.data.objects.remove(trial)
            kit.bpy.data.objects.remove(tool)
            return
        kit.bpy.data.objects.remove(trial)
    raise SystemExit(f"cut failed: {obj.name}, {size:.4f} m3")


class Skin(Surface):
    """A finished panel, seen along a direction from a stand outside it."""

    def view(self, direction, origin=(0, 0, 0), across=None):
        d = V(*direction).normalized()
        u = V(*across).normalized() if across else V(0, 1, 0).cross(-d).normalized()
        origin = V(*origin)

        def place(a, b, lift=0.0):
            start = origin + u * a + V(0, b, 0) - d * 4
            hit, n, _, _ = self.tree.ray_cast(start, d)
            if hit is None:
                return None
            if lift < -0.001:  # straight in, so that recesses never fold
                return hit - d * lift
            return hit + (n if n.dot(d) < 0 else -n) * lift
        place.d = d
        place.tree = self.tree
        return place


def fine(shape, step=0.03, closed=True):
    out = []
    for i in range(len(shape) if closed else len(shape) - 1):
        a, b = shape[i], shape[(i + 1) % len(shape)]
        n = max(1, math.ceil(math.dist(a, b) / step))
        out += [(a[0] + (b[0] - a[0]) * k / n, a[1] + (b[1] - a[1]) * k / n) for k in range(n)]
    return out if closed else out + [shape[-1]]


def soften(shape, radius, steps=5):
    """Rounds the corners of a flat outline. `radius` may be one per corner."""
    out = []
    n = len(shape)
    for i, q in enumerate(shape):
        r = radius[i] if isinstance(radius, (list, tuple)) else radius
        a, b, c = V(*shape[i - 1], 0), V(*q, 0), V(*shape[(i + 1) % n], 0)
        u, v = a - b, c - b
        cut = min(r, u.length * 0.45, v.length * 0.45)
        u, v = b + u.normalized() * cut, b + v.normalized() * cut
        if cut < 1e-4:
            out.append(tuple(q))
            continue
        for k in range(steps + 1):
            t = k / steps
            w = u * (1 - t) ** 2 + b * (2 * t * (1 - t)) + v * t * t
            out.append((w.x, w.y))
    return out


def face(obj, out):
    """Winds a thin sheet to face `out`."""
    total = sum((q.normal * q.area for q in obj.data.polygons), Vector())
    if total.dot(out) < 0:
        obj.data.flip_normals()
    return obj


def sheet(place, shape, mat, lift, step=0.035, rings=4, name="panel"):
    """A panel of the skin inside an outline, moved out by `lift`."""
    loop = fine(shape, step)
    cu, cv = (sum(q[i] for q in loop) / len(loop) for i in (0, 1))
    rows = []
    for k in range(rings + 1):
        t = k / rings
        row = [place(u + (cu - u) * t, v + (cv - v) * t, lift) for u, v in loop]
        rows.append(row)
    if any(q is None for row in rows for q in row):
        raise SystemExit(f"{name}: off the panel")
    return face(loft(rows, mat, smooth=60, name=name), -place.d)


def pocket(obj, place, shape, depth, step=0.035, rings=4):
    """Sinks an outline into a solid by an even depth."""
    loop = fine(shape, step)
    cu, cv = (sum(q[i] for q in loop) / len(loop) for i in (0, 1))
    rows = [[place(u + (cu - u) * k / rings, v + (cv - v) * k / rings, -depth) for u, v in loop] for k in range(rings, -1, -1)]
    if any(q is None for row in rows for q in row):
        raise SystemExit("pocket: off the panel")
    rows.append([q - place.d * (depth + 0.12) for q in rows[-1]])
    c = sum(rows[-1], Vector()) / len(loop)
    rows.append([c] * len(loop))
    cut(obj, loft(rows, None))


def rim(place, shape, radius, mat, lift=0.0, step=0.02, sides=8):
    return tube([place(u, v, lift) for u, v in fine(shape, step)], radius, mat, sides, closed=True)


def seam(place, path, mat, width=0.0055, closed=False, lift=0.0012):
    """A panel gap: a dark ribbon that lies on the skin."""
    pts = fine(path, 0.025, closed)
    rows = []
    n = len(pts)
    for i, (u, v) in enumerate(pts):
        a = pts[i - 1] if i or closed else pts[i]
        b = pts[(i + 1) % n] if i + 1 < n or closed else pts[i]
        l = math.dist(a, b)
        du, dv = -(b[1] - a[1]) / l * width / 2, (b[0] - a[0]) / l * width / 2
        rows.append([place(u + du, v + dv, lift), place(u - du, v - dv, lift)])
    rows = [r for r in rows if None not in r]
    if closed:
        rows.append(rows[0])
    return face(loft(rows, mat, closed=False, smooth=60, name="seam"), -place.d)


# --------------------------------------------------------------------- shell

DIAGONAL = 0.62  # how far the lamps look out to the side


def lamp_view(skin, s):
    d = V(-s * DIAGONAL, 0, -math.sqrt(1 - DIAGONAL ** 2))
    return skin.view(d, (s * 0.900, 0, 2.70), (s * -d.z * 1.0, 0, -DIAGONAL))


GRILLE = soften([(-0.605, 1.050), (0.605, 1.050), (0.585, 0.90), (0.505, 0.605), (-0.505, 0.605), (-0.585, 0.90)],
                [0.03, 0.03, 0.12, 0.075, 0.075, 0.12])
INTAKE = soften([(-0.475, 0.520), (0.475, 0.520), (0.445, 0.385), (-0.445, 0.385)], 0.02)
DUCT = soften([(0.545, 0.505), (0.775, 0.535), (0.815, 0.500), (0.790, 0.400), (0.560, 0.390)], 0.022)
LAMP = soften([(-0.070, 0.580), (0.040, 0.556), (0.088, 1.000), (0.030, 1.012), (-0.035, 0.930)], [0.02, 0.02, 0.012, 0.012, 0.03])
LOUVRE = soften([(-0.185, 0.660), (-0.088, 0.585), (-0.052, 0.925), (-0.125, 0.880)], 0.02)
SCREEN = soften([(-0.815, 1.318), (0.815, 1.318), (0.640, 1.768), (-0.640, 1.768)], [0.05, 0.05, 0.06, 0.06])
PANES = [soften([(0.800, 1.322), (0.200, 1.725), (0.095, 1.752), (0.095, 1.322)], [0.02, 0.12, 0.02, 0.02]),
         soften([(-0.010, 1.322), (-0.010, 1.757), (-0.840, 1.757), (-0.900, 1.322)], 0.022),
         soften([(-1.215, 1.328), (-1.015, 1.755), (-2.180, 1.738), (-2.420, 1.328)], [0.03, 0.02, 0.09, 0.05])]
BACKLIGHT = soften([(-0.745, 1.345), (0.745, 1.345), (0.655, 1.715), (-0.655, 1.715)], 0.05)
CUP = [(0.105 * math.copysign(abs(math.cos(a)) ** 0.7, math.cos(a)), 0.030 * math.copysign(abs(math.sin(a)) ** 0.7, math.sin(a)))
       for a in [math.tau * k / 28 for k in range(28)]]
HANDLES = (0.215, -0.735)


def arch(z, r, low=0.20, steps=36):
    """The wheel opening as a (z, y) outline, up one side and down the other."""
    a0 = math.asin((WHEEL - low) / r) if WHEEL - low < r else 0
    pts = [(z + math.cos(a) * r, WHEEL + math.sin(a) * r) for a in [-a0 + (math.pi + 2 * a0) * k / steps for k in range(steps + 1)]]
    return pts


def shell(p):
    """The painted body and cabin with every opening cut."""
    body, cabin = make_body(p), make_cabin(p)
    skins = Skin(body), Skin(cabin), Skin(body, cabin)
    ahead, behind = skins[0].view((0, 0, -1)), skins[0].view((0, 0, 1))
    for z in AXLES:
        for s in (1, -1):
            cut(body, prism(arch(z, 0.478), lambda u, v, d, s=s: (s * (0.60 + d), v, u), (0, 0.6), None))
    pocket(body, ahead, GRILLE, 0.050)
    pocket(body, ahead, INTAKE, 0.045)
    for s in (1, -1):
        pocket(body, ahead, [(s * u, v) for u, v in DUCT], 0.045)
        look = lamp_view(skins[0], s)
        pocket(body, look, LAMP, 0.050, 0.02)
        pocket(body, look, LOUVRE, 0.022, 0.02)
        flank = skins[0].view((-s, 0, 0), across=(0, 0, 1))
        for z in HANDLES:
            pocket(body, flank, [(z + u, 1.100 + v) for u, v in CUP], 0.013, 0.02, 3)
    pocket(body, behind, soften([(-0.27, 1.030), (0.27, 1.030), (0.25, 0.835), (-0.25, 0.835)], 0.02), 0.026)

    # A recess under the rear bumper for the tailpipes.
    cut(body, prism(soften([(-0.80, 0.20), (0.80, 0.20), (0.755, 0.445), (-0.755, 0.445)], [0.001, 0.001, 0.03, 0.03]), front(-3.0), (0, 0.27), None))

    # Hollow out the front of the cabin, then open the windows.
    room = make_cabin(p, 0.045)
    cut(room, box((-2, 0, -0.52), (2, 3, 3), None, 0), "INTERSECT")
    cut(cabin, room)
    screen, back = skins[1].view((0, 0, -1)), skins[1].view((0, 0, 1))
    pocket(cabin, screen, SCREEN, 0.075, 0.04)
    pocket(cabin, back, BACKLIGHT, 0.012, 0.04)
    for s in (1, -1):
        flank = skins[1].view((-s, 0, 0), across=(0, 0, 1))
        pocket(cabin, flank, PANES[0], 0.075, 0.04)
        for pane in PANES[1:]:
            pocket(cabin, flank, pane, 0.012, 0.04)
    # Whatever lies below the skin is lining, not paint.
    for obj, skin, depth in ((cabin, skins[1], 0.02), (body, skins[0], 0.02)):
        obj.data.materials.append(p["lining"] if obj is cabin else p["satin"])
        for poly in obj.data.polygons:
            near = skin.tree.find_nearest(poly.center)
            if near[3] > depth and not (obj is body and poly.center.y < SILL + 0.002):
                poly.material_index = 1
    return skins


def glazing(p, skins):
    """Flush glass in thin gaskets, with a cabin to see through the screen."""
    over = skins[1]
    screen, back = over.view((0, 0, -1)), over.view((0, 0, 1))
    sheet(screen, SCREEN, p["screen"], -0.004, 0.05, 5)
    rim(screen, SCREEN, 0.006, p["seal"], -0.002)
    # The black band printed round the inside of the screen.
    loop = fine(SCREEN, 0.04)
    c = (0, 1.545)
    for a, b in ((1.0, 0.94),):
        band = [[screen(c[0] + (u - c[0]) * k, c[1] + (v - c[1]) * (k if k == 1 else 0.88), -0.007) for u, v in loop] for k in (a, b)]
        face(loft([r + r[:1] for r in band], p["seal"], closed=False, smooth=60), V(0, 0, 1))
    box(screen(-0.13, 1.700, -0.02) - V(0, 0.028, 0.03), screen(0.13, 1.700, -0.02) + V(0, 0.030, -0.004), p["lining"], 0.01)
    sheet(back, BACKLIGHT, p["privacy"], -0.005, 0.05, 5)
    rim(back, BACKLIGHT, 0.006, p["seal"], -0.003)
    for s in (1, -1):
        flank = over.view((-s, 0, 0), across=(0, 0, 1))
        for k, pane in enumerate(PANES):
            sheet(flank, pane, p["screen"] if k == 0 else p["privacy"], -0.004, 0.05, 5)
            rim(flank, pane, 0.0055, p["seal"], -0.002)
        # Gloss pillars, the quarter light's bar and the sill below the glass.
        sheet(flank, [(0.078, 1.332), (0.078, 1.745), (0.008, 1.750), (0.008, 1.332)], p["gloss"], 0.002, 0.04, 2)
        seam(flank, [(-0.7185, 1.328), (-0.7035, 1.752)], p["gloss"], 0.036, lift=0.001)
        sheet(flank, [(-0.918, 1.330), (-0.858, 1.750), (-0.998, 1.750), (-1.198, 1.335)], p["gloss"], 0.002, 0.04, 3)
        seam(flank, [(0.045, 1.300), (0.045, 1.775)], p["gap"], lift=0.0028)
        seam(flank, [(-0.965, 1.300), (-0.905, 1.775)], p["gap"], lift=0.0028)
        waist = [(0.850, 1.303), (0.20, 1.306), (-0.60, 1.309), (-1.20, 1.313), (-2.10, 1.314), (-2.440, 1.313)]
        tube([flank(u, v, 0.001) for u, v in fine(waist, 0.05, False)], 0.0065, p["gloss"], 8)
        # The mirror's sail.
        sheet(flank, soften([(0.900, 1.318), (0.690, 1.320), (0.690, 1.402)], 0.012), p["gloss"], 0.003, 0.03, 3)

    # Inside: dashboard, wheel, seats and the armoured bulkhead.
    lining, dark = p["lining"], p["seal"]
    dash = []
    for x in [-0.80 + 1.6 * k / 16 for k in range(17)]:
        far = 1.10 - 0.42 * abs(x / 0.80) ** 2.4
        dash.append([(x, 0.98, 0.56), (x, 1.215, 0.55), (x, 1.262, 0.585), (x, 1.278, 0.66), (x, 1.272, max(0.70, far - 0.05)),
                     (x, 1.255, max(0.72, far)), (x, 0.98, max(0.72, far))])
    loft(dash, lining, caps=True, smooth=50, name="dash")
    glassy = [[(x, y, 0.655 - 0.05 * (x - 0.16) ** 2 - 0.12 * (y - 1.27)) for y in (1.268, 1.385)] for x in [0.74 - 0.92 * k / 12 for k in range(13)]]
    for lift, mat in ((0.0, p["dash"]), (0.014, dark)):
        loft([[V(*a) + V(0, 0, lift), V(*b) + V(0, 0, lift)] for a, b in glassy], mat, closed=False, smooth=60)
    c, tilt = V(0.40, 1.285, 0.42), Matrix.Rotation(math.radians(-24), 3, "X")
    tube([c + tilt @ V(math.cos(a) * 0.185, math.sin(a) * 0.180, 0) for a in [math.tau * k / 36 for k in range(36)]], 0.016, dark, 10, closed=True)
    for a in (-0.15, math.pi + 0.15, -math.pi / 2):
        beam(c, c + tilt @ V(math.cos(a) * 0.18, math.sin(a) * 0.176, 0), 0.05, 0.02, dark, (0.032, 0.018), 0.004, up=(0, 0.3, 1))
    lathe([(0.0, -0.03), (0.058, -0.03), (0.055, 0.02), (0.0, 0.03)], c, tilt @ V(0, 0, -1), dark, 20)
    for x in (0.40, -0.40):
        def cushion(low, high, wide, thick, z0, z1, mat, x=x):
            rings = []
            for k in range(9):
                t = k / 8
                r = max(0.02, math.sin(math.pi * min(max(t, 0.02), 0.98)) ** 0.30)
                y, z = low + (high - low) * t, z0 + (z1 - z0) * t
                rings.append([(x + u * r, y, z + v * r) for u, v in rounded(-wide / 2, -thick / 2, wide / 2, thick / 2, thick * 0.42, 4)])
            loft(rings, mat, caps=True, smooth=60)
        cushion(0.96, 1.525, 0.50, 0.15, 0.02, -0.13, p["leather"])
        cushion(0.98, 1.490, 0.33, 0.19, 0.02, -0.12, p["leather"])
        cushion(1.545, 1.735, 0.27, 0.11, -0.145, -0.150, p["leather"])
        for u in (-0.06, 0.06):
            rod((x + u, 1.49, -0.13), (x + u, 1.57, -0.145), 0.007, p["steel"], 8)
    prism([(-0.88, 0.95), (0.88, 0.95), (0.86, 1.30), (0.71, 1.76), (-0.71, 1.76), (-0.86, 1.30)], front(-0.50), (0, 0.03), lining)

    # Wipers park along the black cowl.
    for x0, x1, foot in ((0.70, 0.02, 0.60), (-0.02, -0.66, -0.12)):
        blade = [screen(x0 + (x1 - x0) * k / 10, 1.338 + 0.030 * k / 10, 0.010) for k in range(11)]
        tube(blade, 0.006, p["seal"], 6)
        rod(screen(foot, 1.310, 0.012), blade[6] + V(0, 0.003, 0.008), 0.008, p["seal"], 8, 0.005)


def nose(p, skins):
    skin = skins[0]
    ahead = skin.view((0, 0, -1))
    gloss, satin = p["gloss"], p["satin"]

    def inside(shape, y):
        """Where a level line enters and leaves an outline."""
        xs = []
        for a, b in zip(shape, shape[1:] + shape[:1]):
            if (a[1] - y) * (b[1] - y) < 0:
                xs.append(a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]))
        return (min(xs), max(xs)) if len(xs) > 1 else None

    def lattice(shape, pitch, cell, bar, lift, thick):
        """Woven rows of flattened hexagons."""
        low, high = min(v for _, v in shape), max(v for _, v in shape)
        half = pitch / 2
        for row in range(int((high - low) / half) + 1):
            y = low + half * 0.5 + row * half
            span = inside(shape, min(max(y, low + 0.002), high - 0.002))
            if not span:
                continue
            path = []
            k = math.floor(span[0] / cell) - 1
            while k * cell < span[1] + cell:
                up = 1 if (k + row) % 2 == 0 else -1
                a = half * 0.5 * up
                path += [(k * cell + cell * 0.18, y + a), (k * cell + cell * 0.82, y + a)]
                k += 1
            # Clip to the outline.
            line = []
            for a, b in zip(path, path[1:]):
                x0, x1 = max(a[0], span[0]), min(b[0], span[1])
                if x1 - x0 < 1e-4:
                    continue
                f = lambda x, a=a, b=b: a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0])
                if not line:
                    line.append((x0, f(x0)))
                line.append((x1, f(x1)))
            rows = []
            for i, (u, v) in enumerate(line):
                q = ahead(u, min(max(v, low), high), lift)
                rows.append([q + V(0, bar / 2, -0.004), q + V(0, bar * 0.28, 0), q - V(0, bar * 0.28, 0), q - V(0, bar / 2, 0.004),
                             q - V(0, bar / 2, thick), q - V(0, -bar / 2, thick)])
            if len(rows) > 1:
                loft(rows, p["mesh"], smooth=25, name="mesh")

    # The grille: a dark core, the mesh and a smoked chrome frame.
    sheet(ahead, GRILLE, p["frame"], -0.047, 0.06, 4)
    lattice(GRILLE, 0.052, 0.062, 0.0085, -0.014, 0.018)
    rim(ahead, GRILLE, 0.0095, p["smoke"], 0.001)
    rim(ahead, [(u * 0.978, 0.8275 + (v - 0.8275) * 0.955) for u, v in GRILLE], 0.007, gloss, -0.010)
    sheet(ahead, INTAKE, p["frame"], -0.042, 0.06, 4)
    lattice(INTAKE, 0.052, 0.062, 0.0085, -0.014, 0.018)
    rim(ahead, INTAKE, 0.007, gloss, 0.0)
    crest(p, ahead(0, 0.960, 0.006), V(0, 0, 1), 1.0)
    # The camera under the crest.
    lathe([(0.0, 0.012), (0.009, 0.010), (0.013, 0.004), (0.013, -0.02)], ahead(0, 0.868, -0.004), (0, 0, 1), p["dash"], 16)

    for s in (1, -1):
        duct = [(s * u, v) for u, v in DUCT]
        sheet(ahead, duct, p["frame"], -0.042, 0.04, 3)
        rim(ahead, duct, 0.0085, gloss, 0.001)
        for y in (0.425, 0.455, 0.485):
            span = inside(DUCT, y)
            tube([ahead(s * (span[0] + (span[1] - span[0]) * k / 6), y, -0.016) for k in range(7)], 0.0055, gloss, 6)
        for x, y in ((0.36, 0.565), (0.80, 0.585)):  # parking sensors
            lathe([(0.0, 0.0012), (0.010, 0.0012), (0.0115, 0.0)], ahead(s * x, y), (0, 0, 1), p["satin"], 16)

        look = lamp_view(skin, s)
        out = -look.d
        # The tall lamp: two bright blades and a stack of lenses under glass.
        sheet(look, LAMP, p["gloss"], -0.046, 0.03, 4)
        rim(look, LAMP, 0.0045, p["smoke"], 0.0)
        for u0, u1, r in ((0.034, 0.072, 0.0070), (0.012, 0.044, 0.0050)):
            tube([look(u0 + (u1 - u0) * k / 14, 0.590 + 0.385 * k / 14, -0.018) for k in range(15)], r, p["glow"], 8)
            tube([look(u0 + (u1 - u0) * k / 14 - 0.011, 0.590 + 0.385 * k / 14, -0.024) for k in range(15)], 0.004, p["chrome"], 6)
        turn = Matrix((look(0.02, 0.8) - look(-0.02, 0.8), V(0, 0.04, 0), out * 0.04)).transposed()
        turn = Matrix([[turn[i][0] / turn.col[0].length, turn[i][1] / 0.04, turn[i][2] / 0.04] for i in range(3)])
        for k in range(5):
            y = 0.632 + 0.062 * k
            c = look(-0.034 + 0.030 * k / 4 + 0.004, y, -0.030)
            box(c - V(0.0215, 0.024, 0.012), c + V(0.0215, 0.024, 0.008), p["chrome"], 0.004, 2, turn)
            box(c - V(0.0165, 0.019, 0.012) + out * 0.004, c + V(0.0165, 0.019, 0.008) + out * 0.004, p["lens"], 0.004, 2, turn)
        sheet(look, LAMP, p["cover"], -0.0015, 0.03, 5)
        # Louvres beside it.
        sheet(look, LOUVRE, satin, -0.019, 0.03, 3)
        for k in range(8):
            y = 0.640 + 0.034 * k
            span = inside(LOUVRE, y)
            if span and span[1] - span[0] > 0.03:
                a, b = look(span[0] + 0.004, y - 0.006, -0.010), look(span[1] - 0.004, y + 0.006, -0.010)
                beam(a, b, 0.010, 0.018, gloss, None, 0.002)
        # The slim upper lamp runs from the grille out round the corner.
        strip = [(-0.335, 1.050), (-0.12, 1.053), (0.060, 1.058), (0.135, 1.066), (0.115, 1.050), (0.050, 1.040), (-0.12, 1.036), (-0.330, 1.036)]
        sheet(look, strip, gloss, 0.0015, 0.025, 2)
        tube([look(u, v, 0.002) for u, v in fine([(-0.325, 1.0435), (-0.12, 1.0450), (0.055, 1.0495), (0.112, 1.0560)], 0.03, False)], 0.0042, p["glow"], 6)

        # Splitter: a thin blade under the bumper that kicks up at its ends.
    half = [o for o in outline(PLAN, 5) if o[1] > 2.36]
    rows = []
    ends = [(x, z, nx, nz) for x, z, nx, nz in half]
    for x, z, nx, nz in [(-x, z, -nx, nz) for x, z, nx, nz in reversed(ends[1:])] + ends:
        kick = 0.065 * ease(2.62, 2.40, z)
        rows.append([(x + nx * d, y + kick, z + nz * d) for d, y in ((-0.075, 0.352), (0.012, 0.338), (0.034, 0.330), (0.038, 0.320), (0.030, 0.311), (-0.075, 0.300))])
    loft(rows, gloss, caps=True, smooth=32, name="splitter")
    rows = [[V(*r[2]) + V(0, 0.003, 0), V(*r[3]) + V(0, 0.001, 0)] for r in rows]
    box((-0.50, 0.265, 2.62), (0.50, 0.305, 2.80), satin, 0.01)

    box((-0.175, 0.385, 2.862), (0.175, 0.565, 2.886), satin, 0.008)
    number_plate(p, (0, 0.475, 2.886), 1)

    # Gaps: the bonnet's edge, the bumper and the corners.
    dark = p["gap"]

    def top(path):
        """A gap on the upper side, given as (x, z)."""
        pts = fine(path, 0.03, False)
        rows = []
        for i, (x, z) in enumerate(pts):
            a, b = pts[max(0, i - 1)], pts[min(len(pts) - 1, i + 1)]
            l = math.dist(a, b)
            dx, dz = -(b[1] - a[1]) / l * 0.003, (b[0] - a[0]) / l * 0.003
            row = [skin.hit((x + e * dx, 3, z + e * dz), (0, -1, 0), 0.0008) for e in (1, -1)]
            rows.append(row)
        face(loft(rows, dark, closed=False, smooth=60, name="seam"), V(0, 1, 0))
    for s in (1, -1):
        top([(s * x, z) for x, z in ((0.800, 2.700), (0.868, 2.52), (0.905, 2.20), (0.918, 1.70), (0.905, 1.30), (0.880, 1.06))])
        flank = skin.view((-s, 0, 0), across=(0, 0, 1))
        seam(flank, [(2.405, 0.985), (2.440, 0.90), (2.425, 0.640), (2.390, 0.545)], dark)
        # Side marker, just ahead of the wheel.
        mark = soften([(2.505, 0.900), (2.470, 0.890), (2.455, 0.665), (2.488, 0.655)], 0.008)
        sheet(flank, mark, p["amber"], 0.003, 0.02, 3)
        rim(flank, mark, 0.003, gloss, 0.001)
    seam(ahead, [(-0.80, 1.074), (0.80, 1.074)], dark, 0.007)
    seam(ahead, [(-0.70, 0.590), (-0.505, 0.575), (0.505, 0.575), (0.70, 0.590)], dark, 0.004)


def crest(p, c, out, size):
    """The car's own crest: a wide shield with a chevron, in a bright frame."""
    f = 1 if out.z > 0 else -1

    def place(u, v, d):
        return c + V(f * u * size, v * size, f * d)
    shield = soften([(-0.086, 0.036), (0.086, 0.036), (0.074, -0.012), (0.040, -0.040), (0, -0.052), (-0.040, -0.040), (-0.074, -0.012)],
                    [0.006, 0.006, 0.02, 0.02, 0.01, 0.02, 0.02], 3)
    prism(shield, place, (-0.012, 0.010), p["chrome"], 0.003)
    small = [(u * 0.90, -0.004 + (v + 0.004) * 0.84) for u, v in shield]
    prism(small, place, (0.004, 0.0108), p["gloss"])
    for x0, x1, mat in ((-0.062, -0.026, "plum"), (0.026, 0.062, "plum")):
        prism([(x0, 0.024), (x1, 0.024), (x1, -0.012 if x0 > 0 else -0.026), (x0, -0.026 if x0 > 0 else -0.012)], place, (0.008, 0.0122), p[mat])
    for lift in (0.0, -0.022):
        chevron = [(-0.024, 0.004 + lift), (0, 0.022 + lift), (0.024, 0.004 + lift), (0.024, -0.007 + lift), (0, 0.011 + lift), (-0.024, -0.007 + lift)]
        prism(chevron, place, (0.008, 0.0128), p["chrome"])


def number_plate(p, c, facing):
    x, y, z = c
    f = facing
    box((x - 0.158, y - 0.082, z), (x + 0.158, y + 0.082, z + f * 0.008), p["chrome"], 0.004)
    box((x - 0.150, y - 0.074, z + f * 0.006), (x + 0.150, y + 0.074, z + f * 0.011), p["tag"], 0.002)
    lettering("DPL 0814", 0.082, lambda u, v, d: (x + f * u, y - 0.008 + v, z + f * (0.0115 + d)), p["blue"], bold=0.002, fit=0.27)
    lettering("DIPLOMAT", 0.022, lambda u, v, d: (x + f * u, y + 0.057 + v, z + f * (0.0115 + d)), p["ruby"], spacing=1.2)


def tail(p, skins):
    body, _, every = skins
    behind = body.view((0, 0, 1))
    dark, gloss = p["gap"], p["gloss"]
    for s in (1, -1):
        d = V(-s * 0.58, 0, math.sqrt(1 - 0.58 ** 2))
        across = V(s * d.z, 0, 0.58)

        def corner(u, v, lift, s=s, d=d, across=across):
            """`u` runs round the corner toward the car's side."""
            t = max(0.0, (v - 1.285) / 0.51)
            foot = V(s * (0.905 - 0.165 * t), v, -2.690 + 0.150 * t)
            hit, n, _, _ = every.tree.ray_cast(foot + across * u - d * 3, d)
            return hit + (n if n.dot(d) < 0 else -n) * lift

        low, high, n = 0.700, 1.742, 44
        rows = [low + (high - low) * k / n for k in range(n + 1)]
        wide = [0.042 * min(1, (k + 1.5) / 4) * min(1, (n - k + 1.5) / 4) for k in range(n + 1)]
        lens = [[corner(-w + 2 * w * i / 6, v, 0.007) for i in range(7)] for v, w in zip(rows, wide)]
        face(loft(lens, p["ruby"], closed=False, smooth=60, name="lamp"), -d)
        edge = [r[0] for r in lens] + [r[-1] for r in reversed(lens)]
        tube(edge, 0.0055, p["smoke"], 8, closed=True)
        for u in (-0.014, 0.014):
            tube([corner(u, v, 0.0075) for v in rows[2:-2]], 0.0042, p["ember"], 6)
        # Reflectors and a pair of tailpipes each side.
        mark = soften([(-s * 0.775, 0.598), (-s * 0.565, 0.590), (-s * 0.565, 0.570), (-s * 0.775, 0.576)], 0.006)
        sheet(behind, mark, p["ruby"], 0.0035, 0.02, 1)
        for x in (0.520, 0.655):
            ring = rounded(-0.058, -0.036, 0.058, 0.036, 0.026, 5)
            back, front_ = -2.862, -2.62
            loft([[(s * x + u * k, 0.372 + v * k, z) for u, v in ring] for k, z in ((1, front_), (1, back + 0.004), (0.97, back), (0.90, back + 0.004), (0.88, back + 0.14))],
                 p["smoke"], smooth=50)
            prism([(s * x + u * 0.88, 0.372 + v * 0.88) for u, v in ring], front(back + 0.13), (0, 0.01), p["frame"])
        flank = body.view((-s, 0, 0), across=(0, 0, 1))
        seam(flank, [(-1.905, 0.735), (-2.30, 0.742), (-2.62, 0.745)], dark)
    seam(behind, [(0.80, 1.275), (0.80, 0.800), (0.77, 0.765), (-0.77, 0.765), (-0.80, 0.800), (-0.80, 1.275)], dark, 0.007)
    plate = soften([(-0.27, 1.030), (0.27, 1.030), (0.25, 0.835), (-0.25, 0.835)], 0.02)
    sheet(behind, plate, p["satin"], -0.022, 0.05, 3)
    z = behind(0, 0.93, 0).z
    number_plate(p, (0, 0.930, z + 0.020), -1)
    box((-0.30, 1.040, z - 0.020), (0.30, 1.062, z + 0.010), gloss, 0.006)
    crest(p, V(0, 1.150, behind(0, 1.150, 0).z), V(0, 0, -1), 0.85)
    # Diffuser between the pipes, and a step pad on the bumper.
    prism([(-0.765, 0.300), (0.765, 0.300), (0.745, 0.450), (-0.745, 0.450)], front(-2.745), (0, 0.02), p["satin"])
    for x in (-0.36, -0.18, 0.0, 0.18, 0.36):
        prism([(-2.845, 0.452), (-2.735, 0.452), (-2.735, 0.300), (-2.805, 0.300)], side(x - 0.007), (0, 0.014), gloss, 0.002)
    box((-0.765, 0.288, -2.835), (0.765, 0.304, -2.60), p["satin"], 0.005)
    prism(rounded(-0.62, -2.852, 0.62, -2.822, 0.01, 3), lambda u, v, d: (u, 0.7265 + 0.012 + d, v), (0, 0.004), p["satin"])
    # Spoiler over the glass, with the high brake lamp; the wiper hides under it.
    rows = []
    for k in range(25):
        x = -0.735 + 1.47 * k / 24
        e = abs(x) / 0.735
        drop, reach = 0.050 * e ** 5, 0.030 * e ** 4
        rows.append([(x, 1.858 - drop - 0.022 * e ** 2, -2.42), (x, 1.862 - drop - 0.018 * e ** 2, -2.58), (x, 1.850 - drop - 0.014 * e ** 2, -2.735 + reach),
                     (x, 1.836 - drop - 0.014 * e ** 2, -2.752 + reach), (x, 1.822 - drop - 0.012 * e ** 2, -2.738 + reach), (x, 1.800 - drop, -2.60), (x, 1.79 - drop, -2.45)])
    loft(rows, p["body"], caps=True, smooth=40, name="spoiler")
    box((-0.19, 1.8275, -2.7565), (0.19, 1.8395, -2.74), p["ember"], 0.002)
    box((-0.20, 1.8255, -2.7535), (0.20, 1.8415, -2.74), p["ruby"], 0.002)


def flanks(p, skins):
    body, over, _ = skins
    dark, gloss, satin = p["gap"], p["gloss"], p["satin"]
    for s in (1, -1):
        flank = body.view((-s, 0, 0), across=(0, 0, 1))
        for line in ([(1.215, 1.236), (1.222, 1.00), (1.215, 0.70), (1.190, 0.405)], [(0.045, 1.268), (0.045, 0.405)],
                     [(-0.965, 1.272), (-0.965, 0.80), (-0.930, 0.62), (-0.905, 0.405)], [(1.190, 0.405), (-0.905, 0.405)]):
            seam(flank, line, dark, 0.006)
        # Lower doors: a gloss strip along the crease.
        for ends in ((1.150, 0.060), (0.030, -0.885)):
            seam(flank, [(ends[0], 0.461), (ends[1], 0.461)], gloss, 0.018, lift=0.003)
        for z in HANDLES:
            cup = [(z + u, 1.100 + v) for u, v in CUP]
            sheet(flank, [(z + u * 0.97, 1.100 + v * 0.95) for u, v in CUP], gloss, -0.011, 0.02, 3)
            # A full bar over the cup, ends let into the door.
            rows = []
            for k in range(15):
                t = -1 + 2 * k / 14
                lift = 0.024 * (1 - abs(t) ** 4) - 0.004
                q = flank(z + t * 0.118, 1.102)
                h = 0.0135 * (1 - 0.35 * abs(t) ** 3)
                rows.append([q + V(s * (lift + a), b, 0) for a, b in ((0.0, h), (0.008, h * 0.8), (0.011, 0), (0.008, -h * 0.8), (0.0, -h), (-0.009, -h * 0.6), (-0.009, h * 0.6))])
            loft(rows, p["body"], caps=True, smooth=50, name="handle")
            del cup
        if s < 0:
            seam(flank, soften([(-1.985, 1.115), (-2.160, 1.115), (-2.160, 0.945), (-1.985, 0.945)], 0.03), dark, 0.005, True)
        # Chevrons low on the front door.
        for k, mat in enumerate(("chrome", "plum", "smoke")):
            z = 1.095 - 0.034 * k
            sheet(flank, [(z, 0.665), (z - 0.022, 0.665), (z - 0.036, 0.640), (z - 0.022, 0.615), (z, 0.615), (z - 0.014, 0.640)], p[mat], 0.004, 0.02, 1)

        # Wheel arches: a rolled lip and the liner behind it.
        for z in AXLES:
            rows = []
            low = 0.36
            for q0, q1, q2, q3 in zip(arch(z, 0.476, low), arch(z, 0.484, low), arch(z, 0.520, low), arch(z, 0.535, low)):
                pts = [flank(*q0) or flank(*q1), flank(*q1), flank(*q2), flank(*q3)]
                if None in pts:
                    raise SystemExit("arch: off the panel")
                lip = V(q0[0], q0[1])
                rows.append([V(pts[0].x - s * 0.035, lip.y, lip.x), V(pts[1].x + s * 0.010, lip.y, lip.x), pts[1] + V(s * 0.0155, 0, 0), pts[2] + V(s * 0.0125, 0, 0), pts[3] - V(s * 0.001, 0, 0)])
            face(loft(rows, p["body"], closed=False, smooth=38, name="lip"), V(s, 0, 0))
            tunnel = arch(z, 0.477, 0.28)
            loft([[(s * 0.99, v, u), (s * 0.60, v, u)] for u, v in tunnel], p["frame"], closed=False, smooth=60)
            loft([[(s * 0.602, v, u), (s * 0.601, 0.30, z)] for u, v in tunnel], p["frame"], closed=False)
        # Rocker and the powered running board tucked under it.
        rows = []
        for z in (1.395, 1.38, 1.0, 0.0, -0.93, -0.945):
            e = 0.02 if z in (1.395, -0.945) else 0
            rows.append([(s * x, y, z) for x, y in ((0.90, 0.375), (1.000 - e, 0.372), (1.010 - e, 0.352), (1.004 - e, 0.300 + e), (0.985 - e, 0.288 + e), (0.88, 0.285 + e))])
        loft(rows, gloss, caps=True, smooth=30, name="rocker")
        box((s * 0.80, 0.232, -0.90), (s * 1.045, 0.262, 1.33), satin, 0.012, 3)
        box((s * 1.040, 0.238, -0.88), (s * 1.050, 0.256, 1.31), p["smoke"], 0.003)
        for k in range(6):
            box((s * (0.935 + 0.017 * k), 0.261, -0.86), (s * (0.942 + 0.017 * k), 0.2645, 1.29), p["frame"], 0.001, 1)
        for z in (-0.70, 0.22, 1.12):
            box((s * 0.62, 0.225, z - 0.03), (s * 0.90, 0.250, z + 0.03), p["frame"], 0.004)

        # Mirrors on flat arms from the door.
        c = V(s * 1.150, 1.352, 0.830)
        shape = []
        for k in range(15):
            t = k / 14
            # Rounded nose, flat glass side.
            z = 0.098 - 0.180 * t
            r = (1 - (1 - min(1, t / 0.62)) ** 2.6) ** 0.5 if t < 0.62 else 1 - 0.05 * ((t - 0.62) / 0.38) ** 2
            r = max(r, 0.03)
            ring = rounded(-0.128, -0.088, 0.132, 0.092, (0.05, 0.062, 0.05, 0.045), 5)
            shape.append([(c.x + s * (x * r - 0.014 * (1 - r)), c.y + y * r - 0.012 * (1 - r), c.z + z) for x, y in ring])
        loft(shape, p["body"], caps=True, smooth=55, name="mirror")
        ring = rounded(-0.112, -0.072, 0.116, 0.076, (0.04, 0.05, 0.04, 0.036), 5)
        prism([(c.x + s * x, c.y + y) for x, y in ring], front(c.z - 0.0835), (-0.0015, 0.004), p["chrome"])
        # Dark lower shell with the indicator blade in it.
        under = [[(c.x + s * x, c.y + y, c.z + z) for z, y in ((0.066, -0.040), (0.082, -0.052), (0.064, -0.082), (-0.05, -0.094), (-0.05, -0.080))]
                 for x in (-0.085, -0.06, 0.0, 0.06, 0.092)]
        loft(under, gloss, caps=True, smooth=40)
        tube([(c.x + s * x, c.y - 0.046, c.z + z) for x, z in ((-0.02, 0.0835), (0.04, 0.0835), (0.085, 0.074), (0.112, 0.050))], 0.0045, p["amber"], 8)
        arm = curve([(s * 0.930, 1.318, 0.800), (s * 0.985, 1.316, 0.805), (s * 1.055, 1.312, 0.818), (s * 1.130, 1.300, 0.828)], 4)
        rows = [[q + V(0, b, a) for a, b in rounded(-0.055, -0.014, 0.055, 0.014, 0.013, 3)] for q in arm]
        loft(rows, gloss, caps=True, smooth=50, name="arm")

        # Roof rails: a blade that rises from the roof and runs clear of it.
        crown = lambda x, z: over.hit((x, 3, z), (0, -1, 0))
        stations = [(0.140, -0.006), (0.09, 0.008), (0.02, 0.026), (-0.08, 0.042), (-0.22, 0.050), (-0.7, 0.052), (-1.3, 0.052), (-1.9, 0.050),
                    (-2.12, 0.044), (-2.24, 0.030), (-2.33, 0.010), (-2.38, -0.006)]
        rows = []
        for z, h in stations:
            q = crown(s * 0.690, z)
            rows.append([q + V(a * s, h + b, 0) for a, b in rounded(-0.018, -0.011, 0.018, 0.013, 0.009, 3)])
        loft(rows, gloss, caps=True, smooth=50, name="rail")
        for z0, z1 in ((0.06, -0.16), (-0.70, -0.80), (-1.42, -1.52), (-2.08, -2.31)):
            rows = []
            for k in range(7):
                z = z0 + (z1 - z0) * k / 6
                q = crown(s * 0.690, z)
                h = 0.040 if -2.08 < z < -0.16 else 0.034 * (ease(0.10, -0.16, z) if z > -0.5 else ease(-2.36, -2.08, z)) + 0.002
                rows.append([q + V(-0.010, -0.01, 0), q + V(0.010, -0.01, 0), q + V(0.010, h, 0), q + V(-0.010, h, 0)])
            loft(rows, gloss, caps=True, smooth=30, name="foot")
    # Glass roof, aerial fin and the chassis.

    def roof(x0, z0, x1, z1, mat):
        shape = fine(rounded(x0, z0, x1, z1, 0.05, 4), 0.06)
        cu, cv = (x0 + x1) / 2, (z0 + z1) / 2
        rows = [[over.hit((u + (cu - u) * k / 5, 3, v + (cv - v) * k / 5), (0, -1, 0), 0.0015) for u, v in shape] for k in range(6)]
        face(loft(rows, mat, smooth=60, name="sunroof"), V(0, 1, 0))
        tube([q + V(0, 0.0005, 0) for q in rows[0]], 0.0035, dark, 6, closed=True)
    roof(-0.46, -0.62, 0.46, 0.18, p["privacy"])
    roof(-0.46, -1.62, 0.46, -0.78, p["privacy"])
    y = over.hit((0, 3, -2.10), (0, -1, 0)).y
    fin = []
    for k in range(9):
        t = k / 8
        w = 0.034 * (1 - t) ** 0.6 + 0.004
        fin.append([(x * w / 0.034, y - 0.006 + 0.066 * t, -2.03 - 0.085 * t + z * (1 - 0.62 * t)) for x, z in
                    [(0.034 * math.sin(a), 0.105 * math.cos(a) - 0.05) for a in [math.tau * i / 16 for i in range(16)]]])
    loft(fin, p["body"], caps=True, smooth=60, name="fin")
    box((-0.58, 0.245, -2.62), (0.58, 0.345, 2.62), p["frame"], 0.02)
    for s in (1, -1):
        box((s * 0.55, 0.262, -0.90), (s * 0.90, 0.342, 1.36), p["frame"], 0.01)
        box((s * 0.55, 0.300, -2.60), (s * 0.84, 0.345, -2.02), p["frame"], 0.01)


def wheels(p):
    alloy = p["alloy"]
    for s in (1, -1):
        for z in AXLES:
            c, a = V(s * TRACK, WHEEL, z), V(s, 0, 0)
            tyre(c, WHEEL, 0.285, RIM, p["rubber"], 0, 3, 48).name = "tyre"

            def polar(r, t, w, d):
                """Radius, angle, offset across the spoke and depth outward."""
                return c + V(s * d, math.cos(t) * r - math.sin(t) * w, math.sin(t) * r + math.cos(t) * w)
            lathe([(RIM - 0.012, -0.126), (RIM + 0.005, -0.130), (RIM + 0.005, 0.120), (RIM + 0.012, 0.132), (RIM + 0.004, 0.139), (RIM - 0.010, 0.137),
                   (RIM - 0.018, 0.124), (RIM - 0.026, 0.070), (RIM - 0.030, -0.100)], c, a, alloy, 72, closed=True)
            lathe([(0.0, -0.110), (RIM - 0.02, -0.110), (RIM - 0.02, -0.090), (0.0, -0.090)], c, a, p["frame"], 40)
            # Vented disc, bell and a six-pot calliper.
            lathe([(0.0, -0.020), (0.208, -0.020), (0.208, 0.012), (0.120, 0.013), (0.112, 0.040), (0.0, 0.042)], c, a, p["steel"], 56)
            lathe([(0.2085, -0.008), (0.2095, -0.004), (0.2085, 0.002)], c, a, p["frame"], 56)
            mid = -0.35 if z > 0 else math.pi + 0.35  # behind the front axle, ahead of the rear one
            mid = math.pi / 2 * (-1 if z > 0 else 1)
            rows = []
            for k in range(13):
                t = mid - 0.52 + 1.04 * k / 12
                pinch = 0.012 if k in (0, 12) else 0
                rows.append([polar(r, t, 0, d) for r, d in ((0.128 + pinch, 0.016), (0.128 + pinch, 0.052 - pinch), (0.142 + pinch, 0.062 - pinch), (0.205 - pinch, 0.062 - pinch),
                                                            (0.226 - pinch, 0.050 - pinch), (0.226 - pinch, -0.050), (0.212, -0.050), (0.212, 0.016))])
            loft(rows, p["red"], caps=True, smooth=35, name="calliper")
            # Twelve broad spokes, each split by a groove that opens to the rim.
            n = 12
            for k in range(n):
                t = math.tau * k / n + 0.09
                stations = [(0.050, 0.0125, 0.0010, 0.094), (0.085, 0.0145, 0.0014, 0.101), (0.130, 0.0175, 0.0030, 0.107), (0.190, 0.0225, 0.0055, 0.114),
                            (0.250, 0.0290, 0.0085, 0.121), (0.290, 0.0350, 0.0110, 0.126), (RIM - 0.010, 0.0400, 0.0125, 0.129)]
                for e in (1, -1):
                    rows = [[polar(r, t, e * w, d) for w, d in ((g, f - 0.004), (g + 0.0018, f), (o - 0.0030, f - 0.0015), (o, f - 0.0060), (o * 0.90, f - 0.042), (g, f - 0.042))]
                            for r, o, g, f in stations]
                    loft(rows, alloy, smooth=28, name="spoke")
                face(loft([[polar(r, t, g + 0.001, f - 0.014), polar(r, t, -g - 0.001, f - 0.014)] for r, _, g, f in stations], p["frame"], closed=False, smooth=60), a)
            # Hub, cap and six nuts in their wells.
            lathe([(0.0, 0.060), (0.078, 0.060), (0.080, 0.090), (0.074, 0.098), (0.040, 0.100), (0.037, 0.110), (0.031, 0.114), (0.0, 0.115)], c, a, alloy, 40)
            lathe([(0.024, 0.1142), (0.026, 0.1158), (0.028, 0.1142)], c, a, p["chrome"], 28)
            for k in range(6):
                q = polar(0.058, math.tau * k / 6, 0, 0.0975)
                lathe([(0.0125, 0.0), (0.0125, 0.0010), (0.0098, 0.0012)], q, a, p["frame"], 12)
                lathe([(0.0088, 0.0), (0.0088, 0.012), (0.006, 0.0145), (0.0, 0.0145)], q, a, p["chrome"], 6, 20)
            rod(polar(RIM - 0.020, 1.25, 0, 0.128), polar(RIM - 0.050, 1.25, 0, 0.140), 0.0035, p["seal"], 6)
    for z in AXLES:
        rod((-0.72, WHEEL, z), (0.72, WHEEL, z), 0.045, p["frame"], 12)


def flags(p, skins):
    """Motorcade flags on the front wings: the Stars and Stripes to the car's
    right and an embassy standard to its left, streaming back off chrome staffs."""
    m = kit.material
    red, white = m("Flag red", 0xA81C2B, 0.0, 0.62), m("Flag white", 0xEFEDE6, 0.0, 0.62)
    navy, gold = m("Flag blue", 0x1B2A5C, 0.0, 0.62), m("Gold fringe", 0xD0A03A, 0.35, 0.42)
    long, high = 0.44, 0.285
    for s in (1, -1):  # +x is the car's left
        foot = skins[0].hit(Vector((s * 0.80, 3, 2.20)), (0, -1, 0))
        up = Vector((s * 0.07, 1, 0.05)).normalized()
        lathe([(0.0, 0.0), (0.034, 0.0), (0.034, 0.008), (0.020, 0.018), (0.013, 0.05), (0.0, 0.05)], foot - up * 0.004, up, p["chrome"], 24)
        top = foot + up * 0.56
        rod(foot, top, 0.0065, p["chrome"], 12)
        lathe([(0.0, 0.0), (0.012, 0.0), (0.014, 0.008), (0.006, 0.014), (0.013, 0.028), (0.009, 0.045), (0.0, 0.066)], top, up, gold, 16)

        def cloth(u, v, lift=0.0, s=s, top=top, up=up):
            """`u` runs back from the staff and `v` down from its top."""
            t = u / long
            sway = 0.030 * max(t, 0.0) ** 0.7 * math.sin(t * 8.2 + v * 3.5 + s) + 0.012 * t
            sag = 0.050 * t * t + 0.008 * math.sin(t * 7 + 1)
            return top - up * (0.022 + v) + Vector((s * sway + lift, -sag, -0.007 - u))

        def field(u0, u1, v0, v1, mat, lift, cloth=cloth):
            n, rows = max(2, round((u1 - u0) / long * 26)), max(1, round((v1 - v0) / 0.022))
            for way in (1, -1):
                verts = [cloth(u0 + (u1 - u0) * i / n, v0 + (v1 - v0) * j / rows, way * lift) for j in range(rows + 1)
                         for i in range(n + 1)]
                faces = [(o + i, o + i + 1, o + i + n + 2, o + i + n + 1) for o in range(0, rows * (n + 1), n + 1) for i in range(n)]
                obj = kit.add("flag", verts, faces, mat, 80)
                face(obj, Vector((way, 0, 0)))

        def badge(u, v, size, mat, lift, points=5, cloth=cloth):
            # Rings of small faces, so an emblem follows the folds.
            n, rings = points * 2, max(1, round(size / 0.008))
            for way in (1, -1):
                verts = [cloth(u, v, way * lift)]
                for ring in range(1, rings + 1):
                    for k in range(n):
                        q = size * (1 if k % 2 == 0 else 0.40) * ring / rings
                        a = math.tau * k / n
                        verts.append(cloth(u + math.sin(a) * q, v - math.cos(a) * q, way * lift))
                faces = [(0, k + 1, (k + 1) % n + 1) for k in range(n)]
                for ring in range(rings - 1):
                    o = 1 + ring * n
                    faces += [(o + k, o + k + n, o + (k + 1) % n + n, o + (k + 1) % n) for k in range(n)]
                face(kit.add("star", verts, faces, mat, 80), Vector((way, 0, 0)))

        if s < 0:
            for k in range(13):
                field(0.0, long, high * k / 13, high * (k + 1) / 13, white if k % 2 else red, 0.0008)
            w, h = long * 0.40, high * 7 / 13
            field(0.0, w, 0.0, h, navy, 0.0018)
            for row in range(9):
                for col in range(6 if row % 2 == 0 else 5):
                    badge(w * (2 * col + (1 if row % 2 == 0 else 2)) / 12, h * (row + 1) / 10, 0.0068, white, 0.0036)
        else:
            field(0.0, long, 0.0, high, navy, 0.0008)
            c = (long * 0.5, high * 0.5)
            badge(*c, 0.062, gold, 0.0030, 8)
            for k in range(12):
                a = math.tau * k / 12
                badge(c[0] + math.sin(a) * 0.096, c[1] - math.cos(a) * 0.096, 0.0115, white, 0.0030)
        # Bullion fringe on the three free edges.
        rim = [(long * i / 20, -0.002) for i in range(21)] + [(long + 0.003, high * i / 10) for i in range(11)]
        rim += [(long * (1 - i / 20), high + 0.002) for i in range(21)]
        tube([cloth(u, v) for u, v in rim], 0.0055, gold, 6)
        for v in (0.012, high - 0.012):
            tube([cloth(-0.007 + 0.011 * math.cos(a), v) + Vector((0.011 * math.sin(a), 0, 0)) for a in
                  [math.tau * k / 10 for k in range(10)]], 0.0022, gold, 5, closed=True)


def solids():
    """Collision boxes: centre, size, tilt about x or z in degrees, and kind."""
    out = [("metal", (0, 0.72, -0.02), (2.03, 0.86, 5.30), None), ("metal", (0, 0.68, 2.70), (1.72, 0.76, 0.32), None),
           ("metal", (0, 0.62, -2.76), (1.80, 0.60, 0.22), None), ("metal", (0, 1.185, 1.75), (1.72, 0.12, 1.30), None),
           ("metal", (0, 1.225, -0.85), (1.90, 0.16, 3.80), None), ("metal", (0, 1.42, -1.12), (1.80, 0.24, 3.08), None),
           ("metal", (0, 1.63, -1.16), (1.68, 0.20, 2.84), None), ("metal", (0, 1.80, -1.14), (1.56, 0.15, 2.80), None),
           ("glass", (0, 1.545, 0.83), (1.46, 0.03, 0.86), ("x", 36.0)), ("glass", (0, 1.535, -2.72), (1.46, 0.42, 0.03), ("x", 20.0))]
    for s in (1, -1):
        out += [("glass", (s * 0.880, 1.54, -1.16), (0.03, 0.42, 2.50), ("z", s * 17.5)), ("glass", (s * 0.885, 1.48, 0.38), (0.03, 0.34, 0.60), ("z", s * 17.5)),
                ("metal", (s * 0.93, 0.29, 0.22), (0.22, 0.16, 2.26), None), ("metal", (s * 1.150, 1.352, 0.83), (0.24, 0.17, 0.17), None)]
        out += [("metal", (s * TRACK, WHEEL, z), (0.285, 0.80, 0.76), None) for z in AXLES]
    return out


def main():
    kit.reset()
    p = paints()
    skins = shell(p)
    glazing(p, skins)
    nose(p, skins)
    tail(p, skins)
    flanks(p, skins)
    wheels(p)
    flags(p, skins)
    if "--solids" in sys.argv:
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(solids()))
    kit.export(Path("assets") / "embassy-escort-suv.glb", "embassy-escort-suv", ("tyre",))


if __name__ == "__main__":
    main()
