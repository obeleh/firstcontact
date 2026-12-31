#!/usr/bin/env python3
"""Makes the Grenadier's rocket launcher, its encased round and the rocket.

    pip install bpy numpy pillow
    python3 scripts/make-rocket-launcher.py [--preview DIR] [--threads N]

Run it from the repository root. It writes `assets/kit/rocket-launcher.glb`
with three scenes: the launcher, the round latched on its rear and the rocket
in flight. The bore is the z axis with the muzzle towards -z; the shoulder rest
is at the origin and the round meets the tube at `LATCH`. The grips and the
eyepiece stand where `src/rocket_launcher.rs` puts the hands and the eye.

Everything here is modelled and painted by this script. Wear follows the edges,
dirt gathers in the corners, and both are baked into one texture set per scene.
"""

import argparse
import json
import math
import struct
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import vehicle_kit as kit  # noqa: E402  (loads bpy, which brings mathutils)
import bmesh  # noqa: E402
import bpy  # noqa: E402
import numpy as np  # noqa: E402
from mathutils import Matrix, Vector  # noqa: E402
from PIL import Image, ImageDraw, ImageFont  # noqa: E402

OUT = Path("assets/kit/rocket-launcher.glb")
LATCH = 0.12
GRIP = Vector((0, -0.115, -0.2))
FORE = Vector((0, -0.115, -0.4))
EYE = Vector((-0.098, 0.062, -0.1))
TUBE = 0.0455
# Name: colour, metalness, roughness, edge wear, colour under the paint, its
# metalness, grain size per metre and grain depth.
FINISH = {
    "paint": (0x4B5138, 0.0, 0.68, 0.75, 0x8B8A72, 0.0, 900, 0.10),
    "case": (0x59603F, 0.0, 0.66, 0.6, 0x9A9878, 0.0, 700, 0.10),
    "alloy": (0x2C2E2D, 0.35, 0.52, 1.0, 0x9A9C9B, 0.9, 1500, 0.05),
    "steel": (0x3B3D3F, 0.85, 0.40, 0.9, 0xB2B4B4, 1.0, 1800, 0.03),
    "polymer": (0x24261F, 0.0, 0.74, 0.35, 0x4E5146, 0.0, 2600, 0.22),
    "rubber": (0x161716, 0.0, 0.88, 0.25, 0x34352F, 0.0, 1300, 0.10),
    "brass": (0x7D6430, 0.8, 0.42, 0.5, 0xC9A65A, 1.0, 1500, 0.02),
    "red": (0x7C231B, 0.0, 0.6, 0.6, 0x9A9C9B, 0.6, 900, 0.05),
}


def linear(rgb):
    return [((c / 255 + 0.055) / 1.055) ** 2.4 for c in ((rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255)]


# ---------------------------------------------------------------- shapes

MATS = {}


def tag(obj, detail=1.0):
    """Texture sharpness of a part compared with the rest."""
    obj["detail"] = detail
    return obj


def turned(profile, mat, at=(0, 0), axis="z", sides=48, closed=False, smooth=35, detail=1.0):
    """Turns (distance along the axis, radius) points about an axis at `at`."""
    place = {
        "z": lambda c, s, r, d: (at[0] + s * r, at[1] + c * r, d),
        "x": lambda c, s, r, d: (d, at[0] + c * r, at[1] + s * r),
        "y": lambda c, s, r, d: (at[0] + s * r, d, at[1] + c * r),
    }[axis]
    verts, faces = [], []
    for d, r in profile:
        for k in range(sides):
            t = math.tau * k / sides
            verts.append(place(math.cos(t), math.sin(t), r, d))
    n = len(profile)
    for i in range(n if closed else n - 1):
        j = (i + 1) % n
        for k in range(sides):
            m = (k + 1) % sides
            faces.append((i * sides + k, i * sides + m, j * sides + m, j * sides + k))
    if not closed:
        faces += [tuple(i * sides + k for k in range(sides)) for i in (0, n - 1) if profile[i][1] > 1e-5]
    return tag(kit.add("turned", verts, faces, MATS[mat], smooth), detail)


def pipe(outer, inner, mat, detail=1.0, **kw):
    """A hollow body: an outer profile and the bore behind it."""
    return turned(list(outer) + list(reversed(inner)), mat, closed=True, detail=detail, **kw)


def block(centre, size, mat, bevel=0.0015, turn=None, detail=1.0):
    c, h = Vector(centre), Vector(size) / 2
    return tag(kit.box(c - h, c + h, MATS[mat], bevel=bevel, turn=turn), detail)


def slab(outline, place, depth, mat, bevel=0.0012, detail=1.0):
    return tag(kit.prism(outline, place, depth, MATS[mat], bevel=bevel), detail)


def wire(points, radius, mat, sides=10, per=8, detail=1.0):
    path = kit.curve([Vector(p) for p in points], per=per) if len(points) > 2 else [Vector(p) for p in points]
    return tag(kit.tube(path, radius, MATS[mat], sides=sides), detail)


def screw(at, axis, radius=0.0032, mat="steel", lift=0.0014):
    """A socket-head screw; `axis` is the way it faces, like "+x"."""
    sign = 1 if axis[0] == "+" else -1
    i = "xyz".index(axis[1])
    d = at[i]
    other = {"x": (at[1], at[2]), "y": (at[0], at[2]), "z": (at[0], at[1])}[axis[1]]
    e = [(d - sign * 0.002, radius), (d + sign * lift * 0.7, radius), (d + sign * lift, radius * 0.86),
         (d + sign * lift, radius * 0.5), (d + sign * lift * 0.1, radius * 0.45)]
    return turned(e, mat, at=other, axis=axis[1], sides=14, detail=1.3)


def knurled(at, axis, d0, d1, radius, mat, teeth=20, detail=1.3):
    """A drum with a gripped rim, for turrets and thumb nuts."""
    verts, faces, ring = [], [], teeth * 4
    rows = [(d0, 0.93), (d0 + (d1 - d0) * 0.1, 1), (d0 + (d1 - d0) * 0.82, 1), (d1, 0.88)]
    for d, k in rows:
        for i in range(ring):
            t = math.tau * i / ring
            r = radius * k * (1 if i % 4 in (0, 1) else 0.93)
            c, s = math.cos(t) * r, math.sin(t) * r
            verts.append({"x": (d, at[0] + c, at[1] + s), "y": (at[0] + s, d, at[1] + c),
                          "z": (at[0] + s, at[1] + c, d)}[axis])
    for i in range(len(rows) - 1):
        for k in range(ring):
            m = (k + 1) % ring
            faces.append((i * ring + k, i * ring + m, (i + 1) * ring + m, (i + 1) * ring + k))
    faces += [tuple(range(ring)), tuple((len(rows) - 1) * ring + k for k in range(ring))]
    return tag(kit.add("knurled", verts, faces, MATS[mat], 25), detail)


def band(z, width, mat="steel", lug=None, radius=TUBE):
    """A clamp round the tube, bolted together at `lug` degrees from the top."""
    a, b, r = z - width / 2, z + width / 2, radius
    out = [pipe([(a, r + 0.0028), (a + 0.001, r + 0.0036), (b - 0.001, r + 0.0036), (b, r + 0.0028)],
                [(a, r - 0.001), (b, r - 0.001)], mat)]
    if lug is not None:
        t = math.radians(lug)
        turn = Matrix.Rotation(-t, 3, "Z")
        for side in (-1, 1):
            c = turn @ Vector((side * 0.0042, r + 0.0085, z))
            out.append(block(c, (0.0042, 0.013, width), mat, 0.0009, turn))
        ends = [turn @ Vector((x, r + 0.0095, z)) for x in (-0.0115, 0.0115)]
        out.append(wire(ends, 0.0024, "steel", 8))
        head = [turn @ Vector((x, r + 0.0095, z)) for x in (0.0062, 0.0102)]
        out.append(wire(head, 0.0042, "steel", 6))
    return out


# ---------------------------------------------------------------- launcher


def handle(centre, mat, top, bottom, ribs, back=0.0):
    """A hand grip: rounded sections swept down a slight rake."""
    rings, n = [], 28
    steps = 30
    for i in range(steps + 1):
        k = i / steps
        y = top + (bottom - top) * k
        swell = 1 + 0.10 * math.sin(math.pi * min(1, k * 1.15)) - 0.06 * k
        wide, deep = 0.0150 * swell, (0.0205 + back) * swell
        if ribs and 0.12 < k < 0.9:
            groove = 0.0010 * (0.5 + 0.5 * math.cos(k * ribs * math.tau))
            wide, deep = wide - groove, deep - groove
        if k > 0.97:
            wide, deep = wide * 0.86, deep * 0.9
        z = centre.z + (centre.y - y) * 0.16
        ring = []
        for j in range(n):
            t = math.tau * j / n
            c, s = math.cos(t), math.sin(t)
            p = 0.78  # between an ellipse and a rounded box
            ring.append((centre.x + math.copysign(abs(c) ** p, c) * wide, y,
                         z + math.copysign(abs(s) ** p, s) * deep))
        rings.append(ring)
    return tag(kit.loft(rings, MATS[mat], caps=True, smooth=40), 1.0)


def sight():
    """The optical sight: a prism housing with drums, lenses and eyecup."""
    x, y = EYE.x, EYE.y
    d = 1.9
    out = []
    # Prism housing, waisted at the front, with a raised cover plate each side.
    body = kit.rounded(x - 0.0175, y - 0.0225, x + 0.0175, y + 0.0215, 0.007, 5)
    out.append(slab(body, kit.front(0), (-0.252, -0.166), "alloy", 0.0014, d))
    neck = kit.rounded(x - 0.0145, y - 0.0155, x + 0.0145, y + 0.0155, 0.0065, 5)
    out.append(slab(neck, kit.front(0), (-0.166, -0.150), "alloy", 0.001, d))
    plate = kit.rounded(-0.243, y - 0.015, -0.176, y + 0.014, 0.004, 4)
    for side in (-1, 1):
        a = x + side * 0.0170
        out.append(slab(plate, kit.side(0), tuple(sorted((a, a + side * 0.0018))), "paint", 0.0006, d))
        for z in (-0.238, -0.181):
            for v in (-0.0105, 0.0095):
                out.append(screw((a + side * 0.0018, y + v, z), "+x" if side > 0 else "-x", 0.0019, lift=0.0009))
    # Objective bell with a rubber bumper; the lens sits well inside it.
    out.append(pipe([(-0.254, 0.0165), (-0.262, 0.0185), (-0.274, 0.0225), (-0.300, 0.0232), (-0.302, 0.0226)],
                    [(-0.254, 0.0120), (-0.284, 0.0185), (-0.302, 0.0195)], "alloy", d, at=(x, y)))
    out.append(pipe([(-0.291, 0.0236), (-0.2925, 0.0248), (-0.3035, 0.0248), (-0.3055, 0.0236)],
                    [(-0.291, 0.0215), (-0.3055, 0.0200)], "rubber", d, at=(x, y)))
    for z in (-0.279, -0.283, -0.287):
        out.append(pipe([(z - 0.0009, 0.0230), (z, 0.0238), (z + 0.0009, 0.0230)],
                        [(z - 0.0009, 0.0222), (z + 0.0009, 0.0222)], "alloy", d, at=(x, y)))
    # Eyepiece: a focus ring, then a folded rubber cup.
    out.append(pipe([(-0.152, 0.0148), (-0.150, 0.0155), (-0.143, 0.0155), (-0.142, 0.0146)],
                    [(-0.152, 0.0105), (-0.142, 0.0105)], "alloy", d, at=(x, y)))
    out.append(knurled((x, y), "z", -0.1425, -0.1315, 0.0168, "alloy", 28, d))
    cup, inside = [(-0.133, 0.0150)], [(-0.133, 0.0112)]
    for i in range(4):
        z = -0.130 + i * 0.0056
        cup += [(z, 0.0150 + i * 0.0003), (z + 0.0014, 0.0168 + i * 0.0005), (z + 0.0034, 0.0168 + i * 0.0005)]
    cup += [(-0.1062, 0.0166), (-0.1025, 0.0192), (-0.1002, 0.0194), (-0.0992, 0.0184)]
    inside += [(-0.118, 0.0118), (-0.106, 0.0135), (-0.0992, 0.0172)]
    out.append(pipe(cup, inside, "rubber", d, at=(x, y)))
    # Range drum on top and windage on the left, each with an index cap.
    out.append(turned([(y + 0.020, 0.0120), (y + 0.0245, 0.0120), (y + 0.0250, 0.0112)], "alloy", (x, -0.212), "y", detail=d))
    out.append(knurled((x, -0.212), "y", y + 0.0245, y + 0.0345, 0.0105, "alloy", 22, d))
    out.append(turned([(y + 0.034, 0.0078), (y + 0.0356, 0.0072)], "brass", (x, -0.212), "y", 24, detail=d))
    out.append(turned([(x - 0.0175, 0.0098), (x - 0.0225, 0.0098)], "alloy", (y + 0.002, -0.206), "x", detail=d))
    out.append(knurled((y + 0.002, -0.206), "x", x - 0.0220, x - 0.0300, 0.0086, "alloy", 20, d))
    # Battery cap for the lit reticle, low at the front.
    out.append(turned([(-0.250, 0.0070), (-0.262, 0.0070), (-0.2635, 0.0062)], "alloy", (x + 0.004, y - 0.0135), "z", 24, detail=d))
    # Bracket: a dovetail foot, an arm to the tube and a thumb screw.
    foot = kit.rounded(x - 0.012, y - 0.032, x + 0.012, y - 0.021, 0.0022, 3)
    out.append(slab(foot, kit.front(0), (-0.238, -0.178), "steel", 0.0008, d))
    arm = [(x - 0.013, y - 0.041), (x + 0.020, y - 0.047), (x + 0.066, y - 0.034), (x + 0.067, y - 0.024),
           (x + 0.058, y - 0.022), (x + 0.036, y - 0.032), (x + 0.0155, y - 0.031), (x - 0.013, y - 0.031)]
    out.append(slab(arm, kit.front(0), (-0.230, -0.186), "alloy", 0.0015, d))
    out.append(turned([(x - 0.012, 0.0032), (x - 0.021, 0.0032)], "steel", (y - 0.036, -0.208), "x", 16, detail=d))
    out.append(knurled((y - 0.036, -0.208), "x", x - 0.0165, x - 0.0245, 0.0082, "steel", 16, d))
    for z in (-0.222, -0.194):
        out.append(screw((x + 0.049, y - 0.0262, z), "+y", 0.003))
    return out


def spotting_rifle():
    """The small rifle on the right that shows where the rocket will go."""
    x, y = 0.0665, 0.006
    out = []
    shell = kit.rounded(x - 0.0135, y - 0.0165, x + 0.0135, y + 0.0165, 0.0055, 5)
    out.append(slab(shell, kit.front(0), (-0.312, -0.135), "alloy", 0.0012))
    out.append(turned([(-0.135, 0.0118), (-0.122, 0.0118), (-0.1195, 0.0100)], "alloy", (x, y), sides=28))
    out.append(pipe([(-0.1335, 0.0128), (-0.1285, 0.0128)], [(-0.1335, 0.0110), (-0.1285, 0.0110)], "steel", at=(x, y)))
    # Ejection port: a recess with the bolt showing, and the cocking handle.
    port = kit.rounded(-0.252, y - 0.0035, -0.208, y + 0.0095, 0.002, 3)
    out.append(slab(port, kit.side(0), (x + 0.0132, x + 0.0140), "steel", 0.0003, 1.4))
    out.append(slab(kit.rounded(-0.290, y + 0.0008, -0.160, y + 0.0034, 0.0012, 2), kit.side(0),
                    (x + 0.0130, x + 0.0137), "rubber", 0.0))
    out.append(turned([(x + 0.013, 0.0034), (x + 0.0215, 0.0030)], "steel", (y + 0.002, -0.262), "x", 14))
    out.append(turned([(x + 0.0205, 0.0050), (x + 0.0215, 0.0056), (x + 0.0270, 0.0056), (x + 0.0282, 0.0046)], "steel", (y + 0.002, -0.262), "x", 20))
    for z in (-0.302, -0.150):
        for v in (-0.010, 0.010):
            out.append(screw((x + 0.0135, y + v, z), "+x", 0.0026))
    for i in range(6):
        out.append(block((x, y + 0.0168, -0.196 - i * 0.0075), (0.0150, 0.0022, 0.0036), "alloy", 0.0005))
    # Short magazine raked forward under the receiver.
    turn = Matrix.Rotation(0.14, 3, "X")
    out.append(block((x, y - 0.034, -0.232), (0.0165, 0.044, 0.030), "steel", 0.0022, turn))
    out.append(block((x, y - 0.0575, -0.2285), (0.0195, 0.0055, 0.034), "polymer", 0.0015, turn))
    for side in (-1, 1):
        for z in (-0.2385, -0.2275):
            out.append(block((x + side * 0.0082, y - 0.037, z), (0.0016, 0.030, 0.0030), "steel", 0.0006, turn))
    # Barrel: stepped, with a slotted compensator and its two supports.
    out.append(turned([(-0.310, 0.0105), (-0.330, 0.0105), (-0.334, 0.0082), (-0.470, 0.0074), (-0.4705, 0.0074), (-0.566, 0.0068)],
                      "steel", (x, y), sides=28))
    out.append(pipe([(-0.560, 0.0078), (-0.562, 0.0092), (-0.592, 0.0092), (-0.5945, 0.0082)],
                    [(-0.560, 0.0038), (-0.5945, 0.0044)], "steel", 1.3, at=(x, y), sides=28))
    for z in (-0.570, -0.577, -0.584):
        out.append(pipe([(z - 0.0012, 0.0094), (z + 0.0012, 0.0094)], [(z - 0.0012, 0.0086), (z + 0.0012, 0.0086)],
                        "rubber", 1.3, at=(x, y), sides=28))
    for z in (-0.478, -0.335):
        out.append(pipe([(z - 0.010, 0.0128), (z - 0.009, 0.0136), (z + 0.009, 0.0136), (z + 0.010, 0.0128)],
                        [(z - 0.010, 0.0066), (z + 0.010, 0.0066)], "alloy", at=(x, y), sides=28))
        out.append(block((x - 0.0165, y, z), (0.0180, 0.0150, 0.0180), "alloy", 0.0015))
        out.append(screw((x, y + 0.0134, z), "+y", 0.0030))
    out.append(block((x - 0.0150, y, -0.165), (0.0180, 0.0200, 0.0260), "alloy", 0.0015))
    return out


def fire_control():
    """Trigger housing, both grips, safety and the firing cable."""
    out = []
    housing = [(-0.436, -0.046), (-0.436, -0.066), (-0.424, -0.075), (-0.376, -0.075), (-0.362, -0.0705),
               (-0.262, -0.0705), (-0.246, -0.077), (-0.166, -0.077), (-0.146, -0.064), (-0.146, -0.044)]
    out.append(slab(housing, kit.side(0), (-0.0165, 0.0165), "alloy", 0.0022))
    for side in (-1, 1):
        a = side * 0.0162
        cover = kit.rounded(-0.352, -0.066, -0.274, -0.051, 0.003, 4)
        out.append(slab(cover, kit.side(0), tuple(sorted((a, a + side * 0.0016))), "paint", 0.0006, 1.3))
        for z, v in ((-0.346, -0.0585), (-0.280, -0.0585), (-0.426, -0.058), (-0.390, -0.066), (-0.156, -0.056),
                     (-0.238, -0.068)):
            deep = 0.0016 if -0.352 < z < -0.274 else 0.0003
            out.append(screw((a + side * deep, v, z), "+x" if side > 0 else "-x", 0.0027, lift=0.0012))
    # Hand grips. The pistol grip is moulded; the fore grip is ringed.
    out.append(handle(GRIP, "polymer", -0.072, -0.166, 0, 0.0015))
    out.append(handle(FORE, "polymer", -0.070, -0.164, 8))
    for g in (GRIP, FORE):
        z = g.z + 0.051 * 0.16
        out.append(turned([(-0.1670, 0.0118), (-0.1640, 0.0124)], "rubber", (0, z), "y", 24))
    for i in range(5):  # moulded finger pads on the pistol grip
        yy = -0.092 - i * 0.0125
        for side in (-1, 1):
            pad = kit.rounded(-0.012, -0.0040, 0.012, 0.0040, 0.0018, 3)
            zc = GRIP.z + (GRIP.y - yy) * 0.16
            place = (lambda s, yy, zc: lambda u, v, d: (s * (0.0140 + d), yy + v, zc + u))(side, yy, zc)
            out.append(slab(pad, place, (0, 0.0022), "polymer", 0.0006, 1.2))
    # Guard, trigger and the arming lever that must be held as well.
    out.append(wire([(0, -0.074, -0.296), (0, -0.093, -0.293), (0, -0.1055, -0.279), (0, -0.1065, -0.250),
                     (0, -0.1045, -0.226), (0, -0.099, -0.219)], 0.0028, "alloy", 10))
    out.append(wire([(0, -0.072, -0.246), (0, -0.083, -0.2475), (0, -0.092, -0.2500), (0, -0.0985, -0.2560)], 0.0034, "steel", 10))
    out.append(turned([(-0.0165, 0.0060), (-0.0185, 0.0060), (-0.0190, 0.0052)], "steel", (-0.0665, -0.222), "x", 24, detail=1.3))
    out.append(block((-0.0200, -0.0635, -0.2140), (0.0030, 0.0062, 0.0230), "steel", 0.0010, Matrix.Rotation(0.35, 3, "X"), 1.3))
    out.append(turned([(-0.0162, 0.0016), (-0.0170, 0.0016)], "red", (-0.0590, -0.2370), "x", 12, detail=1.5))
    # Firing cable, clipped along the lower right to the breech contact.
    out.append(wire([(0.0150, -0.055, -0.152), (0.0240, -0.0495, -0.125), (0.0300, -0.0425, -0.090), (0.0315, -0.0415, -0.010),
                     (0.0315, -0.0415, 0.050), (0.0320, -0.0430, 0.080)], 0.0033, "rubber", 10))
    out.append(wire([(0.0135, -0.0560, -0.158), (0.0195, -0.0525, -0.138)], 0.0054, "steel", 12))
    for z in (-0.066, 0.030):
        out.append(block((0.0318, -0.0418, z), (0.0100, 0.0100, 0.0080), "steel", 0.0015, Matrix.Rotation(-0.65, 3, "Z")))
    return out


def tube():
    """The launch tube, its fittings, shoulder rest and rear connector."""
    r = TUBE
    out = []
    shell = pipe([(-0.566, r + 0.0010), (-0.563, r + 0.0028), (-0.522, r + 0.0028), (-0.514, r),
                  (-0.352, r), (-0.349, r + 0.0014), (-0.142, r + 0.0014), (-0.139, r), (0.050, r),
                  (0.058, r + 0.0022), (LATCH - 0.004, r + 0.0022)],
                 [(-0.566, 0.0418), (-0.556, 0.0408), (LATCH - 0.004, 0.0408)], "paint", sides=64)
    shell["wrap"] = 1
    out.append(shell)
    # Rubber muzzle bumper with three shed grooves.
    bumper = [(-0.578, 0.0480), (-0.5765, 0.0512)]
    for i in range(3):
        z = -0.572 + i * 0.0085
        bumper += [(z, 0.0522), (z + 0.0055, 0.0522), (z + 0.0062, 0.0506), (z + 0.0078, 0.0506)]
    bumper += [(-0.5460, 0.0520), (-0.5415, 0.0498)]
    out.append(pipe(bumper, [(-0.578, 0.0432), (-0.5665, 0.0420), (-0.5660, 0.0470), (-0.5415, 0.0470)], "rubber", sides=64))
    out += band(-0.440, 0.016, "alloy", 62) + band(-0.160, 0.016, "alloy", 62) + band(-0.108, 0.012, "steel", 150)
    # Rear connector: a knurled collar, bayonet sockets and the latch lever.
    a = LATCH
    out.append(pipe([(a - 0.050, 0.0482), (a - 0.048, 0.0512), (a - 0.040, 0.0512), (a - 0.0385, 0.0528),
                     (a - 0.0125, 0.0528), (a - 0.0110, 0.0540), (a - 0.0015, 0.0540), (a, 0.0530)],
                    [(a - 0.050, 0.0470), (a - 0.006, 0.0470), (a - 0.004, 0.0492), (a, 0.0498)], "steel", sides=64))
    for k in range(40):
        t = math.tau * k / 40
        turn = Matrix.Rotation(-t, 3, "Z")
        out.append(block(turn @ Vector((0, 0.0530, a - 0.0255)), (0.0040, 0.0022, 0.0210), "steel", 0.0007, turn))
    for t in (0, math.pi):
        turn = Matrix.Rotation(-t, 3, "Z")
        out.append(block(turn @ Vector((0, 0.0575, a - 0.0145)), (0.0230, 0.0105, 0.0270), "steel", 0.0020, turn, 1.3))
        out.append(block(turn @ Vector((0, 0.0632, a - 0.0145)), (0.0110, 0.0030, 0.0170), "red" if t == 0 else "steel", 0.0010, turn, 1.3))
    lever = Matrix.Rotation(math.radians(68), 3, "Z")
    out.append(block(lever @ Vector((0, 0.0590, a - 0.0360)), (0.0130, 0.0080, 0.0480), "steel", 0.0018, lever, 1.3))
    out.append(block(lever @ Vector((0, 0.0645, a - 0.0600)), (0.0160, 0.0052, 0.0130), "polymer", 0.0016, lever, 1.3))
    pin = [lever @ Vector((s, 0.0590, a - 0.0190)) for s in (-0.0095, 0.0095)]
    out.append(wire(pin, 0.0026, "steel", 12))
    # Shoulder rest: a saddle cut to the tube with a ribbed rubber pad.
    saddle = []
    for i in range(13):
        t = math.radians(-52 + 104 * i / 12)
        saddle.append((math.sin(t) * (r + 0.0005), -math.cos(t) * (r + 0.0005)))
    saddle += [(0.0375, -0.0480), (0.0330, -0.0610), (0.0, -0.0665), (-0.0330, -0.0610), (-0.0375, -0.0480)]
    out.append(slab(saddle, kit.front(0), (-0.068, 0.062), "alloy", 0.0016))
    pad = [(-0.0350, -0.0545), (0.0350, -0.0545), (0.0345, -0.0660), (0.0200, -0.0735), (0, -0.0755), (-0.0200, -0.0735), (-0.0345, -0.0660)]
    out.append(slab(pad, kit.front(0), (-0.060, 0.054), "rubber", 0.0030))
    for i in range(9):
        z = -0.050 + i * 0.0118
        rib = [(-0.0335, -0.0640), (0.0335, -0.0640), (0.0325, -0.0680), (0.0195, -0.0752), (0, -0.0772), (-0.0195, -0.0752), (-0.0325, -0.0680)]
        out.append(slab(rib, kit.front(0), (z, z + 0.0062), "rubber", 0.0010))
    hook = [(0.054, -0.055), (0.066, -0.057), (0.074, -0.074), (0.0745, -0.098), (0.0665, -0.101), (0.0635, -0.082), (0.054, -0.072)]
    out.append(slab(hook, kit.side(0), (-0.024, 0.024), "alloy", 0.0024))
    # Cheek pad on the left, where the face lies when aiming.
    n, rows = 12, []
    for z, h in ((-0.090, 0.0004), (-0.087, 0.0052), (0.012, 0.0052), (0.015, 0.0004)):
        row = []
        for i in range(n + 1):
            t = math.radians(-102 + 50 * i / n)
            e = 0.0004 if i in (0, n) else h
            row.append((math.sin(t) * (r + e), math.cos(t) * (r + e), z))
        rows.append(row)
    out.append(tag(kit.loft(rows, MATS["rubber"], closed=False, smooth=50)))
    # Folding iron sights on their own feet, left of the centre line.
    for z, front in ((-0.500, True), (-0.036, False)):
        t = Matrix.Rotation(math.radians(24), 3, "Z")
        out.append(block(t @ Vector((0, 0.0475, z)), (0.0170, 0.0070, 0.0280), "alloy", 0.0012, t, 1.3))
        for s in (-1, 1):
            out.append(block(t @ Vector((s * 0.0068, 0.0550, z)), (0.0026, 0.0130, 0.0130), "steel", 0.0008, t, 1.3))
        hinge = [t @ Vector((s, 0.0565, z)) for s in (-0.0100, 0.0100)]
        out.append(wire(hinge, 0.0022, "steel", 10))
        c = t @ Vector((0, 0.0560, z))
        if front:
            out.append(block(c + Vector((0, 0.0100, 0)), (0.0030, 0.0220, 0.0034), "steel", 0.0006, detail=1.3))
            hood = [c + Vector((0.0082 * math.sin(k), 0.0185 + 0.0082 * -math.cos(k), 0)) for k in np.linspace(0.35, math.tau - 0.35, 12)]
            out.append(wire(hood, 0.0014, "steel", 8, 3))
        else:
            out.append(block(c + Vector((0, 0.0060, 0)), (0.0090, 0.0140, 0.0030), "steel", 0.0006, detail=1.3))
            out.append(pipe([(z - 0.0017, 0.0072), (z + 0.0017, 0.0072)], [(z - 0.0017, 0.0024), (z + 0.0017, 0.0024)],
                            "steel", 1.3, at=(c.x, c.y + 0.0170), sides=24))
    # Sling loops, left front and rear.
    for z in (-0.440, -0.108):
        c = Vector((-r - 0.0035, -0.020, z))
        out.append(block(c, (0.0070, 0.0130, 0.0100), "steel", 0.0015))
        loop = [c + Vector(p) for p in ((-0.002, -0.004, -0.004), (-0.009, -0.012, -0.013), (-0.013, -0.027, -0.013),
                                        (-0.013, -0.027, 0.013), (-0.009, -0.012, 0.013), (-0.002, -0.004, 0.004))]
        out.append(wire(loop, 0.0017, "steel", 8, 5))
    return out


def launcher():
    return tube() + sight() + spotting_rifle() + fire_control()


# ---------------------------------------------------------------- ammunition


def round_():
    """The disposable case: ribbed ends, a flared venturi and a carry strap."""
    a, r = LATCH, 0.0492
    out = []
    shell = pipe([(a + 0.0010, 0.0484), (a + 0.0100, 0.0488), (a + 0.0110, 0.0524), (a + 0.0190, 0.0524), (a + 0.0205, r),
                  (0.196, r), (0.198, r + 0.0010), (0.238, r + 0.0010), (0.240, r), (0.560, r), (0.563, r + 0.0022),
                  (0.569, r + 0.0022), (0.572, r), (0.592, r), (0.612, 0.0505), (0.640, 0.0560), (0.668, 0.0632),
                  (0.690, 0.0682), (0.696, 0.0702), (0.7015, 0.0702)],
                 [(a + 0.0010, 0.0440), (0.590, 0.0440), (0.606, 0.0330), (0.622, 0.0330), (0.660, 0.0520), (0.690, 0.0638), (0.7015, 0.0662)],
                 "case", sides=64)
    shell["wrap"] = 1
    out.append(shell)
    # Steel latch ring, bayonet lugs and the ribs that stiffen the case.
    out.append(pipe([(a + 0.0015, 0.0486), (a + 0.0020, 0.0492), (a + 0.0088, 0.0492), (a + 0.0095, 0.0486)],
                    [(a + 0.0015, 0.0470), (a + 0.0095, 0.0470)], "steel", sides=64))
    for t in (0.5, 0.5 + math.pi):
        turn = Matrix.Rotation(-t, 3, "Z")
        out.append(block(turn @ Vector((0, 0.0540, a + 0.0165)), (0.0190, 0.0066, 0.0100), "steel", 0.0014, turn, 1.3))
    for z in (0.262, 0.274, 0.536, 0.548):
        out.append(pipe([(z - 0.0035, r - 0.0002), (z - 0.0022, r + 0.0016), (z + 0.0022, r + 0.0016), (z + 0.0035, r - 0.0002)],
                        [(z - 0.0035, r - 0.002), (z + 0.0035, r - 0.002)], "case", sides=64))
    # A rubber bumper round the bell and the blow-out seal inside it.
    out.append(pipe([(0.6900, 0.0690), (0.6910, 0.0722), (0.7030, 0.0722), (0.7045, 0.0705)],
                    [(0.6900, 0.0670), (0.7045, 0.0650)], "rubber", sides=64))
    out.append(turned([(0.640, 0.0425), (0.6435, 0.0425), (0.6440, 0.030), (0.6425, 0.028), (0.6425, 0.008), (0.6445, 0.006)], "rubber", sides=48))
    # Front seal: a pressed foil cap that the launcher's contact pierces.
    out.append(turned([(a + 0.0060, 0.0440), (a + 0.0035, 0.0436), (a + 0.0030, 0.0400), (a + 0.0045, 0.0385), (a + 0.0045, 0.0120), (a + 0.0032, 0.0105)],
                      "brass", sides=48))
    # Webbing strap along the top, held by two clamps.
    path = [(0.285, 0.0505), (0.300, 0.0540), (0.340, 0.0585), (0.410, 0.0605), (0.480, 0.0585), (0.520, 0.0540), (0.535, 0.0505)]
    pts = kit.curve([Vector((0, y, z)) for z, y in path], per=5)
    rows = []
    for p in pts:
        rows.append([(-0.0110, p.y, p.z), (0.0110, p.y, p.z), (0.0110, p.y + 0.0020, p.z), (-0.0110, p.y + 0.0020, p.z)])
    out.append(tag(kit.loft(rows, MATS["polymer"], caps=True, smooth=30)))
    for z in (0.292, 0.528):
        out += band(z, 0.013, "steel", 95, r)
        out.append(block((0, r + 0.0055, z), (0.0260, 0.0050, 0.0130), "steel", 0.0010))
    # Contact block that meets the firing cable.
    turn = Matrix.Rotation(math.radians(-143), 3, "Z")
    out.append(block(turn @ Vector((0, 0.0530, a + 0.0320)), (0.0130, 0.0090, 0.0240), "polymer", 0.0016, turn, 1.3))
    return out


def rocket():
    """The rocket out of its case, nose towards -z and fins sprung open."""
    out = [turned([(-0.372, 0.0045), (-0.370, 0.0075), (-0.340, 0.0085), (-0.336, 0.0125), (-0.325, 0.0140), (-0.300, 0.0215),
                   (-0.270, 0.0290), (-0.235, 0.0350), (-0.205, 0.0378)], "paint", sides=32, smooth=45)]
    body = turned([(-0.205, 0.0378), (-0.202, 0.0386), (-0.150, 0.0386), (-0.148, 0.0378), (0.020, 0.0378), (0.050, 0.0280)], "paint", sides=32)
    body["wrap"] = 1
    out.append(body)
    out.append(turned([(0.048, 0.0265), (0.255, 0.0265), (0.262, 0.0285), (0.285, 0.0285)], "steel", sides=32))
    out.append(pipe([(0.284, 0.0270), (0.310, 0.0300)], [(0.284, 0.0150), (0.310, 0.0262)], "steel", sides=32))
    for i in range(6):
        turn = Matrix.Rotation(math.tau * i / 6, 3, "Z")
        fin = [(0.195, 0.0260), (0.222, 0.0780), (0.262, 0.0780), (0.268, 0.0260)]
        place = (lambda turn: lambda u, v, d: tuple(turn @ Vector((d, v, u))))(turn)
        out.append(slab(fin, place, (-0.0011, 0.0011), "steel", 0.0))
        out.append(block(turn @ Vector((0, 0.0285, 0.231)), (0.0070, 0.0060, 0.0780), "steel", 0.0))
    return out


# ---------------------------------------------------------------- paintwork

PIXELS = 5200  # stencil pixels per metre


def font(size, bold=True):
    for name in ("arialbd.ttf" if bold else "arial.ttf", "DejaVuSans-Bold.ttf", "LiberationSans-Bold.ttf"):
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            pass
    return ImageFont.load_default(size)


class Wrap:
    """The markings of a round body, unrolled: z runs right, the angle up.

    Text on the left reads from muzzle to breech and on the right the other
    way, so both stand upright to someone at that side.
    """

    def __init__(self, z0, z1, radius):
        self.z0, self.z1, self.r = z0, z1, radius
        self.w, self.h = int((z1 - z0) * PIXELS), int(math.tau * radius * PIXELS)
        self.image = Image.new("RGBA", (self.w, self.h), (0, 0, 0, 0))

    def text(self, z, degrees, body, height, colour, stencil=True):
        f = font(int(height * PIXELS / 0.72))
        box = f.getbbox(body)
        tile = Image.new("RGBA", (box[2] + 8, int(height * PIXELS * 1.5)), (0, 0, 0, 0))
        draw = ImageDraw.Draw(tile)
        draw.text((4 - box[0], tile.height / 2), body, font=f, fill=colour, anchor="lm")
        if stencil:  # the bridges of a cut stencil
            for x in range(int(height * PIXELS * 0.42), tile.width, int(height * PIXELS * 0.74)):
                draw.rectangle((x, 0, x + max(1, int(height * PIXELS * 0.07)), tile.height), fill=(0, 0, 0, 0))
        if degrees > 0:
            tile = tile.rotate(180)
        x = int((z - self.z0) * PIXELS - tile.width / 2)
        y = int((0.5 - degrees / 360) * self.h - tile.height / 2)
        self.image.alpha_composite(tile, (max(0, x), max(0, y)))

    def ring(self, a, b, colour):
        self.image.paste(colour, (int((a - self.z0) * PIXELS), 0, int((b - self.z0) * PIXELS), self.h))

    def frame(self, a, b, low, high, colour, line=0.0009):
        box = [int((a - self.z0) * PIXELS), int((0.5 - high / 360) * self.h), int((b - self.z0) * PIXELS), int((0.5 - low / 360) * self.h)]
        ImageDraw.Draw(self.image).rectangle(box, outline=colour, width=max(1, int(line * PIXELS)))

    def uv(self, obj):
        layer = obj.data.uv_layers.new(name="wrap")
        for poly in obj.data.polygons:
            spots = [obj.data.vertices[v].co for v in poly.vertices]
            mid = sum(spots, Vector()) / len(spots)
            outward = poly.normal.x * mid.x + poly.normal.y * mid.y > 0 and math.hypot(mid.x, mid.y) > 0.036
            angles = [math.atan2(p.x, p.y) for p in spots]
            if max(angles) - min(angles) > math.pi:
                angles = [a + math.tau if a < 0 else a for a in angles]
            for loop, p, angle in zip(poly.loop_indices, spots, angles):
                layer.data[loop].uv = ((p.z - self.z0) / (self.z1 - self.z0), angle / math.tau + 0.5) if outward else (-1, -1)


CREAM, YELLOW, BLACK = (196, 190, 160, 255), (196, 152, 36, 255), (26, 27, 24, 255)


def markings():
    launcher = Wrap(-0.60, 0.14, TUBE)
    for side in (-1, 1):
        launcher.text(-0.020, 62 if side > 0 else -42, "DANGER  BACKBLAST AREA", 0.0072, YELLOW)
    launcher.text(-0.372, -66, "LAUNCHER, ROCKET  83 MM", 0.0062, CREAM)
    launcher.text(-0.372, -82, "SER  FC-0417   REV C", 0.0044, CREAM)
    launcher.text(-0.500, 28, "MUZZLE", 0.0058, CREAM)
    case = Wrap(0.10, 0.72, 0.0492)
    case.ring(0.2000, 0.2360, YELLOW)
    case.ring(0.5760, 0.5830, BLACK)
    for side in (-1, 1):
        case.text(0.218, side * 70, "HEDP", 0.0100, BLACK)
        case.text(0.405, side * 52, "ROCKET  83 MM  HEDP", 0.0105, CREAM)
        case.text(0.405, side * 71, "UNGUIDED   ARMS AT 17 M", 0.0062, CREAM)
        case.text(0.405, side * 85, "LOT FC82-12-031    4.4 KG", 0.0050, CREAM)
        case.text(0.628, side * 60, "KEEP CLEAR", 0.0066, YELLOW)
        case.frame(0.322, 0.488, *sorted((side * 40, side * 95)), CREAM)
    flight = Wrap(-0.22, 0.06, 0.038)
    flight.ring(-0.190, -0.160, YELLOW)
    flight.text(-0.070, -70, "HEDP 83 MM", 0.010, CREAM)
    flight.text(-0.070, 70, "HEDP 83 MM", 0.010, CREAM)
    return launcher, case, flight


class Graph:
    """Short names for the shader nodes the finishes are mixed from."""

    def __init__(self, mat):
        self.tree = mat.node_tree
        self.tree.nodes.clear()

    def node(self, kind, inputs=(), out=0, **settings):
        n = self.tree.nodes.new(kind)
        for key, value in settings.items():
            setattr(n, key, value)
        for key, value in dict(inputs).items():
            self.put(n.inputs[key], value)
        return n.outputs[out]

    def put(self, socket, value):
        if isinstance(value, bpy.types.NodeSocket):
            self.tree.links.new(value, socket)
        else:
            socket.default_value = value

    def math(self, op, a, b=0.0, clamp=False):
        return self.node("ShaderNodeMath", {0: a, 1: b}, operation=op, use_clamp=clamp)

    def ramp(self, x, a, b):
        return self.node("ShaderNodeMapRange", {"Value": x, "From Min": a, "From Max": b}, clamp=True)

    def noise(self, scale, detail=4.0, stretch=None):
        at = self.node("ShaderNodeTexCoord", out="Object")
        if stretch:
            at = self.node("ShaderNodeMapping", {"Vector": at, "Scale": stretch})
        return self.node("ShaderNodeTexNoise", {"Vector": at, "Scale": scale, "Detail": detail}, out=0)

    def mix(self, t, a, b):
        return self.node("ShaderNodeMix", {0: t, 6: a, 7: b}, out=2, data_type="RGBA")

    def blend(self, t, a, b):
        return self.node("ShaderNodeMix", {0: t, 2: a, 3: b}, out=0, data_type="FLOAT")


def paint(name, wrap):
    """Builds one finish. Its three results are kept for `bake`."""
    rgb, metal, rough, wear, under, under_metal, grain, depth = FINISH[name]
    mat = MATS[name]
    mat.use_nodes = True
    g = Graph(mat)
    colour, bare = (*linear(rgb), 1), (*linear(under), 1)
    # Edges: where a rounded normal leaves the true one.
    flat = g.node("ShaderNodeNewGeometry", out="Normal")
    soft = g.node("ShaderNodeBevel", {"Radius": 0.0016}, samples=8)
    dot = g.node("ShaderNodeVectorMath", {0: flat, 1: soft}, out="Value", operation="DOT_PRODUCT")
    edge = g.ramp(dot, 0.985, 0.80)
    patch = g.ramp(g.noise(55, 6), 0.40, 0.66)
    chips = g.math("MULTIPLY", edge, g.math("MULTIPLY", g.math("ADD", patch, 0.18), wear), True)
    # Rubs along the bore from slings, hands and racks.
    rubs = g.ramp(g.noise(230, 3, (1, 1, 0.045)), 0.665, 0.735)
    rubs = g.math("MULTIPLY", rubs, g.math("MULTIPLY", g.ramp(g.noise(16, 3), 0.50, 0.70), wear * 0.55))
    worn = g.math("MAXIMUM", chips, rubs)
    near = g.node("ShaderNodeAmbientOcclusion", {"Distance": 0.012}, out="AO", samples=8)
    wide = g.node("ShaderNodeAmbientOcclusion", {"Distance": 0.060}, out="AO", samples=8)
    dirt = g.math("MULTIPLY", g.ramp(near, 0.95, 0.35), g.ramp(g.noise(70, 5), 0.30, 0.62))
    dust = g.math("MULTIPLY", g.ramp(g.noise(22, 6), 0.46, 0.76), 0.22)
    # Broad fading, then stencils, dust, dirt and bare edges over it.
    tone = g.node("ShaderNodeHueSaturation", {"Value": g.math("ADD", 0.80, g.math("MULTIPLY", g.noise(9, 5), 0.42)), "Color": colour})
    metalness, roughness = metal, g.math("ADD", rough - 0.09, g.math("MULTIPLY", g.noise(38, 6), 0.18))
    if wrap:
        at = g.node("ShaderNodeUVMap", uv_map="wrap")
        pic = g.tree.nodes.new("ShaderNodeTexImage")
        pic.image, pic.extension = wrap, "CLIP"
        g.put(pic.inputs[0], at)
        ink = g.math("MULTIPLY", pic.outputs[1], g.math("SUBTRACT", 1, g.math("MULTIPLY", g.ramp(g.noise(160, 5), 0.54, 0.68), 0.7)))
        tone = g.mix(ink, tone, pic.outputs[0])
    tone = g.mix(dust, tone, (*linear(0x8A7F66), 1))
    tone = g.mix(g.math("MULTIPLY", dirt, 0.75), tone, (*linear(0x1E1A14), 1))
    tone = g.mix(worn, tone, bare)
    metalness = g.blend(worn, metalness, under_metal)
    roughness = g.blend(worn, roughness, 0.34 if under_metal else 0.6)
    roughness = g.math("ADD", roughness, g.math("MULTIPLY", g.math("ADD", dust, dirt), 0.22), True)
    height = g.math("SUBTRACT", g.math("MULTIPLY", g.noise(grain, 3), depth), g.math("MULTIPLY", worn, 0.10))
    if name in ("paint", "case"):  # the wound fibre shows faintly through
        weave = g.node("ShaderNodeTexWave", {"Vector": g.node("ShaderNodeTexCoord", out="Object"), "Scale": 95.0, "Distortion": 1.2, "Detail": 2.0},
                       out=1, bands_direction="Z")
        height = g.math("ADD", height, g.math("MULTIPLY", weave, 0.10))
    normal = g.node("ShaderNodeBump", {"Strength": 0.55, "Distance": 0.0011, "Height": height, "Normal": soft})
    surface = g.node("ShaderNodeBsdfPrincipled", {"Base Color": tone, "Metallic": metalness, "Roughness": roughness, "Normal": normal})
    orm = g.node("ShaderNodeCombineColor", {0: g.blend(0.35, wide, near), 1: roughness, 2: metalness})
    mat["results"] = 1
    end = g.tree.nodes.new("ShaderNodeOutputMaterial")
    return {"mat": mat, "end": end, "lit": surface,
            "colour": g.node("ShaderNodeEmission", {"Color": tone}), "orm": g.node("ShaderNodeEmission", {"Color": orm})}


def show(finishes, which):
    for f in finishes:
        f["mat"].node_tree.links.new(f[which], f["end"].inputs[0])


# ---------------------------------------------------------------- unwrap, bake, write


def unwrap(obj):
    """Packs one square; parts seen from close by get more of it."""
    mesh = obj.data
    layer = mesh.uv_layers.new(name="atlas")
    mesh.uv_layers.active = layer
    layer.active_render = True
    bpy.context.view_layer.objects.active = obj
    obj.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=math.radians(60), island_margin=0.0, correct_aspect=False, scale_to_bounds=False)
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.average_islands_scale()
    bpy.ops.object.mode_set(mode="OBJECT")
    detail = mesh.attributes["detail"].data
    for poly in mesh.polygons:
        k = detail[poly.index].value
        mid = poly.center
        if math.hypot(mid.x, mid.y) < 0.0455 and poly.normal.x * mid.x + poly.normal.y * mid.y < 0:
            k *= 0.35  # the inside of the bore
        for loop in poly.loop_indices:
            mesh.uv_layers["atlas"].data[loop].uv *= k
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.pack_islands(rotate=True, scale=True, margin_method="FRACTION", margin=0.0022)
    bpy.ops.object.mode_set(mode="OBJECT")


def gather(parts, name, wrap):
    for obj in parts:
        kit.shade(obj)
        if obj.get("wrap"):
            wrap.uv(obj)
        else:
            layer = obj.data.uv_layers.new(name="wrap")
            layer.data.foreach_set("uv", [-1.0] * (2 * len(obj.data.loops)))
        mark = obj.data.attributes.new("detail", "FLOAT", "FACE")
        mark.data.foreach_set("value", [obj.get("detail", 1.0)] * len(obj.data.polygons))
    bpy.ops.object.select_all(action="DESELECT")
    for obj in parts:
        obj.select_set(True)
    bpy.context.view_layer.objects.active = parts[0]
    bpy.ops.object.join()
    out = bpy.context.view_layer.objects.active
    out.name = name
    tri = bmesh.new()
    tri.from_mesh(out.data)
    bmesh.ops.triangulate(tri, faces=tri.faces)
    tri.to_mesh(out.data)
    tri.free()
    unwrap(out)
    return out


def bake(obj, finishes, size, samples, folder):
    scene = bpy.context.scene
    files = {}
    for kind in ("colour", "orm", "normal"):
        image = bpy.data.images.new(f"{obj.name}-{kind}", size, size, float_buffer=False)
        image.colorspace_settings.name = "sRGB" if kind == "colour" else "Non-Color"
        for slot in obj.data.materials:
            nodes = slot.node_tree.nodes
            target = nodes.get("target") or nodes.new("ShaderNodeTexImage")
            target.name, target.image = "target", image
            nodes.active = target
        show(finishes, "lit" if kind == "normal" else kind)
        scene.cycles.samples = samples
        obj.data.uv_layers.active = obj.data.uv_layers["atlas"]
        bpy.ops.object.bake(type="NORMAL" if kind == "normal" else "EMIT", margin=6)
        pixels = np.empty(size * size * 4, dtype=np.float32)
        image.pixels.foreach_get(pixels)
        rgb = (np.clip(pixels.reshape(size, size, 4)[::-1, :, :3], 0, 1) * 255 + 0.5).astype(np.uint8)
        path = Path(folder) / f"{obj.name}-{kind}.jpg"
        Image.fromarray(rgb).save(path, quality=91 if kind != "orm" else 86, subsampling=0, optimize=True)
        files[kind] = path.read_bytes()
    return files


class Glb:
    def __init__(self):
        self.bin = bytearray()
        self.doc = {"asset": {"version": "2.0", "generator": "First Contact scripts/make-rocket-launcher.py"}, "scene": 0,
                    "scenes": [], "nodes": [], "meshes": [], "materials": [], "textures": [], "images": [],
                    "samplers": [{"magFilter": 9729, "minFilter": 9987}], "accessors": [], "bufferViews": []}

    def view(self, data, target=None):
        while len(self.bin) % 4:
            self.bin.append(0)
        entry = {"buffer": 0, "byteOffset": len(self.bin), "byteLength": len(data)}
        if target:
            entry["target"] = target
        self.doc["bufferViews"].append(entry)
        self.bin.extend(data)
        return len(self.doc["bufferViews"]) - 1

    def array(self, a, kind, comp=5126, target=34962, **extra):
        self.doc["accessors"].append({"bufferView": self.view(a.tobytes(), target), "componentType": comp, "count": len(a), "type": kind, **extra})
        return len(self.doc["accessors"]) - 1

    def texture(self, data):
        self.doc["images"].append({"bufferView": self.view(data), "mimeType": "image/jpeg"})
        self.doc["textures"].append({"sampler": 0, "source": len(self.doc["images"]) - 1})
        return len(self.doc["textures"]) - 1

    def mesh(self, positions, normals, uvs, tangents, triangles, material):
        p = positions.astype(np.float32)
        attributes = {"POSITION": self.array(p, "VEC3", min=p.min(0).tolist(), max=p.max(0).tolist()),
                      "NORMAL": self.array(normals.astype(np.float32), "VEC3")}
        if uvs is not None:
            attributes["TEXCOORD_0"] = self.array(uvs.astype(np.float32), "VEC2")
            attributes["TANGENT"] = self.array(tangents.astype(np.float32), "VEC4")
        index = self.array(triangles.reshape(-1, 1).astype(np.uint32), "SCALAR", 5125, 34963)
        return {"attributes": attributes, "indices": index, "material": material}

    def write(self, path):
        while len(self.bin) % 4:
            self.bin.append(0)
        self.doc["buffers"] = [{"byteLength": len(self.bin)}]
        text = json.dumps(self.doc, separators=(",", ":")).encode()
        text += b" " * (-len(text) % 4)
        with open(path, "wb") as f:
            f.write(struct.pack("<III", 0x46546C67, 2, 28 + len(text) + len(self.bin)))
            f.write(struct.pack("<II", len(text), 0x4E4F534A) + text)
            f.write(struct.pack("<II", len(self.bin), 0x004E4942) + self.bin)


def corners(obj):
    mesh = obj.data
    mesh.calc_tangents(uvmap="atlas")
    n = len(mesh.loops)
    ids = np.empty(n, dtype=np.int64)
    mesh.loops.foreach_get("vertex_index", ids)
    spots = np.empty(len(mesh.vertices) * 3)
    mesh.vertices.foreach_get("co", spots)
    normals, tangents, signs, uvs = np.empty(n * 3), np.empty(n * 3), np.empty(n), np.empty(n * 2)
    mesh.loops.foreach_get("normal", normals)
    mesh.loops.foreach_get("tangent", tangents)
    mesh.loops.foreach_get("bitangent_sign", signs)
    mesh.uv_layers["atlas"].data.foreach_get("uv", uvs)
    uvs = uvs.reshape(-1, 2)
    uvs[:, 1] = 1 - uvs[:, 1]
    rows = np.hstack([spots.reshape(-1, 3)[ids], normals.reshape(-1, 3), uvs, tangents.reshape(-1, 3), signs[:, None]])
    _, first, index = np.unique(np.round(rows, 4), axis=0, return_index=True, return_inverse=True)
    rows = rows[first]
    index = index.reshape(-1, 3)
    p = rows[:, :3]
    area = np.linalg.norm(np.cross(p[index[:, 1]] - p[index[:, 0]], p[index[:, 2]] - p[index[:, 0]]), axis=1)
    return rows, index[area > 1e-10]


def lens(centre, radius, z, bulge, sides=32, rows=5):
    """A coated lens facing away from the sight's middle."""
    p, n, tri = [(centre.x, centre.y, z + bulge)], [(0, 0, math.copysign(1, bulge))], []
    for i in range(1, rows + 1):
        k = i / rows
        for j in range(sides):
            t = math.tau * j / sides
            p.append((centre.x + math.cos(t) * radius * k, centre.y + math.sin(t) * radius * k, z + bulge * (1 - k * k)))
            v = Vector((math.cos(t) * k * 0.45, math.sin(t) * k * 0.45, math.copysign(1, bulge))).normalized()
            n.append(tuple(v))
    ring = lambda i, j: 1 + (i - 1) * sides + j % sides  # noqa: E731
    for j in range(sides):
        tri.append((0, ring(1, j), ring(1, j + 1)))
        for i in range(1, rows):
            tri += [(ring(i, j), ring(i + 1, j), ring(i + 1, j + 1)), (ring(i, j), ring(i + 1, j + 1), ring(i, j + 1))]
    tri = np.array(tri)
    return np.array(p), np.array(n), tri if bulge > 0 else tri[:, ::-1]


def main():
    ask = argparse.ArgumentParser()
    ask.add_argument("--preview", help="only render the unbaked model into this folder")
    ask.add_argument("--threads", type=int, default=0)
    args = ask.parse_args()
    kit.reset()
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    if args.threads:
        scene.render.threads_mode, scene.render.threads = "FIXED", args.threads
    glb = Glb()
    folder = tempfile.mkdtemp()
    wraps = markings()
    jobs = [("launcher", launcher, 2048, 10), ("round", round_, 2048, 8), ("rocket", rocket, 512, 8)]
    for (name, make, size, samples), wrap in zip(jobs, wraps):
        for key in FINISH:
            MATS[key] = bpy.data.materials.new(f"{name} {key}")
        sheet = Path(folder) / f"{name}-wrap.png"
        wrap.image.save(sheet)
        picture = bpy.data.images.load(str(sheet))
        parts = make()
        finishes = [paint(key, picture if key in ("paint", "case") else None) for key in FINISH]
        obj = gather(parts, name, wrap)
        print(name, len(obj.data.polygons), "triangles", flush=True)
        if args.preview:
            show(finishes, "lit")
            continue
        files = bake(obj, finishes, size, samples, folder)
        glb.doc["materials"].append({
            "name": f"Rocket {name}",
            "pbrMetallicRoughness": {"baseColorTexture": {"index": glb.texture(files["colour"])},
                                     "metallicRoughnessTexture": {"index": glb.texture(files["orm"])}},
            "normalTexture": {"index": glb.texture(files["normal"])}})
        glb.doc["materials"][-1]["occlusionTexture"] = {"index": glb.doc["materials"][-1]["pbrMetallicRoughness"]["metallicRoughnessTexture"]["index"]}
        rows, index = corners(obj)
        prims = [glb.mesh(rows[:, :3], rows[:, 3:6], rows[:, 6:8], rows[:, 8:12], index, len(glb.doc["materials"]) - 1)]
        if name == "launcher":
            glb.doc["materials"].append({"name": "Coated rocket sight lens", "pbrMetallicRoughness": {
                "baseColorFactor": [0.012, 0.020, 0.034, 1], "metallicFactor": 0.25, "roughnessFactor": 0.05}})
            for z, radius, bulge in ((-0.284, 0.0190, -0.004), (-0.117, 0.0120, 0.0025)):
                p, n, tri = lens(EYE, radius, z, bulge)
                prims.append(glb.mesh(p, n, None, None, tri, len(glb.doc["materials"]) - 1))
        glb.doc["meshes"].append({"name": name, "primitives": prims})
        glb.doc["nodes"].append({"name": name, "mesh": len(glb.doc["meshes"]) - 1})
        glb.doc["scenes"].append({"name": name, "nodes": [len(glb.doc["nodes"]) - 1]})
        bpy.data.objects.remove(obj)
    if args.preview:
        Path(args.preview).mkdir(parents=True, exist_ok=True)
        bpy.data.objects["rocket"].hide_render = True
        for obj in bpy.data.objects:  # stand it well above the preview's floor
            obj.data.transform(Matrix.Translation((0, 1.2, 0)))
        c = Vector((0, 1.2, 0))
        kit.preview(str(Path(args.preview) / "model"),
                    [c + Vector(p) for p in ((-0.75, 0.32, 0.25), (0.62, 0.22, -0.75), (-0.32, 0.20, 0.10), (0.35, -0.10, 0.10), (-0.42, 0.18, 0.75))],
                    [c + Vector(p) for p in ((0, 0, 0.02), (0, -0.02, -0.15), (-0.04, 0.02, -0.18), (0, -0.05, -0.22), (0, 0, 0.35))],
                    lens=42, size=(1100, 640), samples=20)
        return
    glb.write(OUT)
    print(OUT, OUT.stat().st_size // 1024, "KB")


main()
