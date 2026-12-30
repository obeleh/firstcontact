#!/usr/bin/env python3
"""Makes the red-brick school across the lane from the Embassy.

    pip install bpy numpy
    python3 scripts/make-embassy-school.py [--solids FILE]

Run it from the repository root. The model's origin is on the ground at map
position (35, 0, -24.08), the middle of the carriage passage, with the front
towards -x. The brick walls are map solids, so rounds and grenades meet what
is drawn; --solids writes them in map coordinates.
"""

import json
import math
import random
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import vehicle_kit as kit  # noqa: E402  (loads bpy, which brings mathutils)
from mathutils import Vector  # noqa: E402
from vehicle_kit import add, ball, beam, box, lathe, prism, rod, tube  # noqa: E402

ORIGIN = (35.0, 0.0, -24.08)
HALF, DEEP = 14.08, 5.0  # half the length and half the depth of the main block
EAVE, BASE, STRING = 8.0, 0.9, 4.06
RECESS = 0.14
TOWER, FRONT, TOP = 2.4, 5.6, 12.4  # half width, front plane and brick top
DOOR, SPRING, TRANSOM = 1.7, 1.95, 2.35  # the entrance arch
CLEAR = 1.3  # half the clear way between the sidelights
GROUND, UPPER = (1.35, 2.15), (4.95, 2.2)  # sill height and window height
WIDE = 1.15
BRICK, STONE = 0xB8452C, 0xD6D0C2
rng = random.Random(1895)
SOLIDS = []


def solid(name, lo, hi, color, hidden=False):
    entry = {"name": name, "pos": [round((a + b) / 2 + o, 4) for a, b, o in zip(lo, hi, ORIGIN)], "rot": [0.0, 0.0, 0.0, 1.0],
             "size": [round(abs(b - a), 4) for a, b in zip(lo, hi)], "color": color}
    if hidden:
        entry["collision_only"] = True
    SOLIDS.append(entry)


class Face:
    """A wall: `u` runs along it, `y` up and `d` out of it."""

    def __init__(self, axis, plane, out):
        self.axis, self.plane, self.out = axis, plane, out

    def at(self, u, y, d=0.0):
        off = self.plane + self.out * d
        return Vector((off, y, u)) if self.axis == "x" else Vector((u, y, off))

    def corners(self, u0, u1, y0, y1, d0, d1):
        a, b = self.at(u0, y0, d0), self.at(u1, y1, d1)
        return [min(p, q) for p, q in zip(a, b)], [max(p, q) for p, q in zip(a, b)]

    def box(self, u0, u1, y0, y1, d0, d1, mat, bevel=0.0):
        return box(*self.corners(u0, u1, y0, y1, d0, d1), mat, bevel, 1)

    def solid(self, name, u0, u1, y0, y1, d0, d1, color, hidden=False):
        solid(name, *self.corners(u0, u1, y0, y1, d0, d1), color, hidden)

    def prism(self, outline, d0, d1, mat, smooth=35):
        return prism(outline, self.at, (d0, d1), mat, 0.0, smooth)


WEST, EAST = Face("x", -DEEP, -1), Face("x", DEEP, 1)
SOUTH, NORTH = Face("z", HALF, 1), Face("z", -HALF, -1)
PORCH = Face("x", -FRONT, -1)
ANNEX = Face("x", -4.6, -1)


def paints():
    m = kit.material
    return {
        "white": m("White paint", 0xE9E7E0, 0.0, 0.5),
        "shade": m("White paint in the reveals", 0xCFCDC6, 0.0, 0.55),
        "glass": m("Dark window glass", 0x27323A, 0.0, 0.07),
        "blind": m("Blinds behind glass", 0x9C9A90, 0.0, 0.16),
        "sill": m("Weathered sandstone", 0xB9AD94, 0.0, 0.88),
        "mortar": m("Lime mortar", 0xA58C78, 0.0, 0.95),
        "bricks": [m(f"Rubbed brick {i}", c, 0.0, 0.88) for i, c in enumerate((0xA8492F, 0x9A3F29, 0xB5553A, 0x8E3B28))],
        "slate": [m(f"Roof shingle {i}", c, 0.0, 0.92) for i, c in enumerate((0x4A4D52, 0x42454A, 0x53565A, 0x4C4B4E))],
        "ridge": m("Ridge shingle", 0x3B3D41, 0.0, 0.92),
        "iron": m("Black iron", 0x1D1F20, 0.5, 0.45),
        "steel": m("Brushed steel", 0xA9ADAE, 0.8, 0.35),
        "lamp": m("Lamp glass", 0xF4E6C4, 0.0, 0.3),
        "gold": m("Gilt ball", 0xC79A3C, 0.8, 0.3),
        "unit": m("Air conditioner", 0xC9C8C1, 0.1, 0.5),
        "clay": m("Terracotta", 0x9C5636, 0.0, 0.85),
        "leaf": m("Pot plant leaves", 0x3F5F2B, 0.0, 0.7),
        "yellow": m("Yellow flowers", 0xE3B62C, 0.0, 0.7),
    }


def arc(r, a0, a1, n, cu=0.0, cy=0.0):
    return [(cu + r * math.cos(a0 + (a1 - a0) * i / n), cy + r * math.sin(a0 + (a1 - a0) * i / n)) for i in range(n + 1)]


def ring(face, p, cu, cy, r0, r1, a0, a1, n, d0, d1, joint=0.012):
    """Radial bricks on a mortar bed."""
    m = max(n, 12)
    # A full circle in one outline would fill its middle, so it is laid in halves.
    parts = 2 if abs(a1 - a0) > math.pi * 1.5 else 1
    for k in range(parts):
        b0, b1 = a0 + (a1 - a0) * k / parts, a0 + (a1 - a0) * (k + 1) / parts
        face.prism(arc(r1 - 0.004, b0, b1, m, cu, cy) + arc(r0 + 0.004, b1, b0, m, cu, cy), d0, d1 - 0.012, p["mortar"])
    for i in range(n):
        b0, b1 = a0 + (a1 - a0) * i / n, a0 + (a1 - a0) * (i + 1) / n
        g0, g1 = math.copysign(joint / 2 / r0, a1 - a0), math.copysign(joint / 2 / r1, a1 - a0)
        outline = [(cu + r * math.cos(t), cy + r * math.sin(t)) for r, t in ((r0, b0 + g0), (r1, b0 + g1), (r1, b1 - g1), (r0, b1 - g0))]
        face.prism(outline, d0, d1, rng.choice(p["bricks"]))


# --- Walls -----------------------------------------------------------------
def skin(face, u0, u1, y0, y1, holes, depth=RECESS):
    """Fills a wall with boxes round its openings, (u0, u1, y0, y1) each."""
    y = y0
    for low, high in sorted({(h[2], h[3]) for h in holes}):
        if low > y:
            face.solid("facade", u0, u1, y, low, -depth, 0, BRICK)
        u = u0
        for a, b, *_ in sorted(h for h in holes if h[2:] == (low, high)):
            if a > u:
                face.solid("facade", u, a, low, high, -depth, 0, BRICK)
            u = b
        if u1 > u:
            face.solid("facade", u, u1, low, high, -depth, 0, BRICK)
        y = high
    if y1 > y:
        face.solid("facade", u0, u1, y, y1, -depth, 0, BRICK)


def banded(face, u0, u1, y0, y1, gaps, pitch=0.45, groove=0.085, proud=0.05):
    """Raised courses with grooves between; `gaps` are (u0, u1, y0, y1)."""
    n = max(1, round((y1 - y0) / pitch))
    step = (y1 - y0) / n
    for i in range(n):
        low, high = y0 + step * i, y0 + step * (i + 1) - groove
        u = u0
        for a, b, c, d in sorted(g for g in gaps if g[2] < high and g[3] > low) + [(u1, u1, 0, 0)]:
            if a - u > 0.05:
                face.solid("facade", u, a, low, high, 0, proud, BRICK)
            u = max(u, b)


def steps(face, r, spring, reach, top, depth, n=9):
    """Brick over an arch: boxes whose stepped edge hides behind the ring."""
    for i in range(n):
        a, b = r * i / n, r * (i + 1) / n
        low = spring + math.sqrt(max(0, r * r - a * a))
        for s in (-1, 1):
            u0, u1 = sorted((s * a, s * b))
            if top - low > 0.004:
                face.solid("facade", u0, u1, low, top, -depth, 0, BRICK)
    for s in (-1, 1):
        u0, u1 = sorted((s * r, s * reach))
        face.solid("facade", u0, u1, spring, top, -depth, 0, BRICK)


# --- Windows ---------------------------------------------------------------
def window(face, p, u, sill, h, w=WIDE, hood=False, unit=False):
    """A two-over-two sash under a segmental brick arch."""
    rise = 0.11
    top, r = sill + h, (w * w / 4 + rise * rise) / (2 * rise)
    cy, half = top - r, math.asin(w / 2 / r)
    a0, a1 = math.pi / 2 + half, math.pi / 2 - half
    ring(face, p, u, cy, r, r + 0.23, a0, a1, 13, -RECESS, 0.022)
    if hood:
        ring(face, p, u, cy, r + 0.235, r + 0.31, a0 + 0.02, a1 - 0.02, 9, -0.02, 0.055)
        for s in (-1, 1):
            face.box(u + s * (w / 2 + 0.03) - 0.06, u + s * (w / 2 + 0.03) + 0.06, top - 0.06, top + 0.15, -0.02, 0.06, p["bricks"][1])
        face.prism([(u - 0.06, top - 0.01), (u - 0.085, top + 0.34), (u + 0.085, top + 0.34), (u + 0.06, top - 0.01)], -0.05, 0.075, p["sill"])
    x0, x1 = u - w / 2, u + w / 2
    # The casing, its head cut to the arch.
    for a, b in ((x0, x0 + 0.075), (x1 - 0.075, x1)):
        face.box(a, b, sill, top - rise, -RECESS, -0.035, p["white"])
    face.box(x0, x1, sill, sill + 0.07, -RECESS, -0.02, p["white"])
    inner = [(u - w / 2 + w * i / 10, top - rise - 0.07) for i in range(11)]
    face.prism(arc(r, a0, a1, 10, u, cy) + inner[::-1], -RECESS, -0.035, p["white"])
    low, high = sill + 0.07, top - rise - 0.07
    mid = low + (high - low) * 0.5
    a, b = x0 + 0.075, x1 - 0.075
    # The top sash stands in front of the bottom one.
    for y0, y1, d in ((low, mid + 0.02, -0.085), (mid - 0.02, high, -0.06)):
        for c, e in ((a, a + 0.045), (b - 0.045, b), (u - 0.014, u + 0.014)):
            face.box(c, e, y0, y1, d - 0.04, d, p["white"])
        for c, e in ((y0, y0 + 0.05), (y1 - 0.045, y1)):
            face.box(a, b, c, e, d - 0.04, d + 0.001, p["white"])
    drop = rng.choice((0.0, 0.0, 0.32, 0.5, 0.5, 0.72))
    cut = high - (high - low) * drop
    if drop < 1:
        face.box(a, b, low, cut, -0.128, -0.112, p["glass"])
    if drop:
        face.box(a, b, cut, high, -0.128, -0.11, p["blind"])
    face.box(x0 - 0.1, x1 + 0.1, sill - 0.13, sill, -RECESS, 0.075, p["sill"], 0.012)
    if unit:
        face.box(u - 0.30, u + 0.30, low, low + 0.36, -0.1, 0.20, p["unit"], 0.015)
        for i in range(7):
            face.box(u - 0.26, u + 0.26, low + 0.05 + i * 0.04, low + 0.065 + i * 0.04, 0.19, 0.206, p["iron"])
        face.solid("metal", u - 0.30, u + 0.30, low, low + 0.36, -0.1, 0.20, 0x42484A, True)
    # The glass, which the walls leave open.
    face.solid("glass", x0, x1, sill, top, -RECESS, -0.11, 0x27323A, True)


def hole(u, sill, h, w=WIDE):
    return (u - w / 2, u + w / 2, sill, sill + h)


def gap(u, sill, h, w=WIDE):
    """Where raised courses stop for a window, its sill and its arch."""
    return (u - w / 2 - 0.10, u + w / 2 + 0.10, sill - 0.14, sill + h + 0.25)


# --- The entrance tower ----------------------------------------------------
def fan(face, p, r, spring, d, bars, hub, thick=0.05):
    """A half-round light with radiating glazing bars."""
    face.prism(arc(r, 0, math.pi, 28, 0, spring) + arc(r - 0.085, math.pi, 0, 28, 0, spring), d - 0.05, d + 0.03, p["white"], 40)
    face.prism(arc(r - 0.05, 0, math.pi, 28, 0, spring), d - 0.035, d - 0.02, p["glass"])
    face.prism(arc(hub + 0.02, 0, math.pi, 16, 0, spring) + arc(hub - 0.02, math.pi, 0, 16, 0, spring), d - 0.045, d + 0.012, p["white"], 40)
    for i in range(1, bars):
        t = math.pi * i / bars
        c, s = math.cos(t), math.sin(t)
        w = thick / 2 * 0.7
        face.prism([(hub * c - w * s, spring + hub * s + w * c), ((r - 0.06) * c - w * s, spring + (r - 0.06) * s + w * c),
                    ((r - 0.06) * c + w * s, spring + (r - 0.06) * s - w * c), (hub * c + w * s, spring + hub * s - w * c)],
                   d - 0.045, d + 0.012, p["white"])


def entrance(p):
    f = PORCH
    full = FRONT - DEEP + RECESS
    # Brick piers on stone bases, imposts and three rings of bricks.
    for s in (-1, 1):
        u0, u1 = sorted((s * DOOR, s * TOWER))
        f.solid("facade", u0, u1, 0, SPRING, -full, 0, BRICK)
        f.solid("stone", *sorted((s * DOOR, s * (TOWER + 0.06))), 0, BASE, -0.6, 0.06, STONE)
        f.box(*sorted((s * (DOOR - 0.03), s * (TOWER + 0.03))), SPRING - 0.10, SPRING + 0.10, -0.34, 0.07, p["sill"], 0.012)
    steps(f, DOOR, SPRING, TOWER, STRING, full)
    n = 37
    ring(f, p, 0, SPRING, DOOR, DOOR + 0.115, 0, math.pi, n, -0.42, 0.03)
    ring(f, p, 0, SPRING, DOOR + 0.12, DOOR + 0.235, 0, math.pi, n + 2, -0.1, 0.03)
    ring(f, p, 0, SPRING, DOOR + 0.24, DOOR + 0.36, 0, math.pi, n + 5, -0.1, 0.065)
    top = SPRING + DOOR
    f.prism([(-0.10, top - 0.03), (-0.15, top + 0.40), (0.15, top + 0.40), (0.10, top - 0.03)], -0.05, 0.12, p["sill"])
    banded(f, -TOWER, TOWER, BASE + 0.05, STRING, [(-DOOR - 0.40, DOOR + 0.40, 0, STRING)])
    for s, face in ((-1, Face("z", -TOWER, -1)), (1, Face("z", TOWER, 1))):
        banded(face, -FRONT, -DEEP, BASE + 0.05, STRING, [])
        face.solid("stone", -FRONT - 0.06, -DEEP, 0, BASE, 0, 0.06, STONE)

    # Double doors under a fanlight, held open against the passage.
    d = -0.46
    f.prism(arc(DOOR, 0, math.pi, 32, 0, SPRING) + arc(DOOR - 0.10, math.pi, 0, 32, 0, SPRING), d - 0.07, d + 0.05, p["white"], 40)
    half = math.sqrt(DOOR ** 2 - (TRANSOM - SPRING) ** 2)
    f.box(-half, half, TRANSOM - 0.02, TRANSOM + 0.13, d - 0.08, d + 0.07, p["white"], 0.012)
    base = TRANSOM + 0.12
    start = math.asin((base - SPRING) / (DOOR - 0.05))
    f.prism(arc(DOOR - 0.05, start, math.pi - start, 28, 0, SPRING), d - 0.015, d + 0.005, p["glass"])
    hub = 0.55
    f.prism(arc(hub + 0.025, 0, math.pi, 18, 0, base) + arc(hub - 0.025, math.pi, 0, 18, 0, base), d - 0.04, d + 0.03, p["white"], 40)
    for i in range(1, 8):
        t = math.pi * i / 8
        c, s = math.cos(t), math.sin(t)
        # Out to the arch, whose centre lies below the transom.
        drop = base - SPRING
        reach = -drop * s + math.sqrt((DOOR - 0.06) ** 2 - (drop * c) ** 2)
        w = 0.017
        f.prism([(hub * c - w * s, base + hub * s + w * c), (reach * c - w * s, base + reach * s + w * c),
                 (reach * c + w * s, base + reach * s - w * c), (hub * c + w * s, base + hub * s - w * c)], d - 0.04, d + 0.03, p["white"])
    f.solid("wood", -DOOR, DOOR, TRANSOM, top, d - 0.07, d + 0.05, 0x6A4A32, True)
    for s in (-1, 1):
        def side(a, b, y0, y1, e0, e1, mat, bevel=0.0):
            f.box(*sorted((s * a, s * b)), y0, y1, d + e0, d + e1, mat, bevel)

        side(DOOR - 0.09, DOOR, 0, SPRING, -0.07, 0.05, p["white"])
        side(CLEAR, CLEAR + 0.08, 0, TRANSOM, -0.08, 0.06, p["white"], 0.008)
        side(CLEAR + 0.08, DOOR - 0.09, 0, 0.62, -0.04, 0.03, p["white"])
        side(CLEAR + 0.12, DOOR - 0.13, 0.12, 0.52, -0.05, 0.042, p["shade"])
        side(CLEAR + 0.08, DOOR - 0.06, 0.62, TRANSOM, -0.012, 0.004, p["glass"])
        for y in (0.62, 1.05, 1.48, 1.91):
            side(CLEAR + 0.08, DOOR - 0.06, y - 0.018, y + 0.018, -0.035, 0.028, p["white"])
        f.solid("wood", *sorted((s * CLEAR, s * DOOR)), 0, TRANSOM, d - 0.07, d + 0.05, 0x6A4A32, True)
        door(p, s, -FRONT - d + 0.10)
    for x in (-0.55, 0.55):  # the lantern's stays
        rod(f.at(x * 0.2, STRING + 0.50, 0.0), f.at(0, STRING + 0.50, 0.24), 0.012, p["iron"], 6)
    lantern = f.at(0, STRING + 0.16, 0.24)
    lathe([(0.0, 0.0), (0.075, 0.0), (0.105, 0.24), (0.0, 0.24)], lantern, (0, 1, 0), p["lamp"], 8, 10)
    lathe([(0.0, 0.24), (0.13, 0.24), (0.05, 0.34), (0.0, 0.36)], lantern, (0, 1, 0), p["iron"], 8, 10)
    lathe([(0.0, -0.04), (0.08, -0.02), (0.08, 0.01), (0.0, 0.01)], lantern, (0, 1, 0), p["iron"], 8, 10)


def door(p, s, x):
    """One leaf, folded back into the passage from its hinge at `x`."""
    long, z0, z1 = CLEAR - 0.03, s * (CLEAR + 0.015), s * (CLEAR + 0.065)
    lo, hi = min(z0, z1), max(z0, z1)
    low, top = 0.02, TRANSOM - 0.03

    def part(a, b, y0, y1, mat, grow=0.0):
        box((x + a, y0, lo - grow), (x + b, y1, hi + grow), mat, 0.004 if grow else 0.0, 1)

    for a, b, y0, y1 in ((0, 0.14, low, top), (long - 0.14, long, low, top), (0.14, long - 0.14, low, low + 0.28),
                         (0.14, long - 0.14, top - 0.16, top), (0.14, long - 0.14, 0.92, 1.08)):
        part(a, b, y0, y1, p["white"])
    box((x + 0.13, low + 0.27, lo + 0.014), (x + long - 0.13, 0.93, hi - 0.014), p["shade"], 0)
    box((x + 0.13, 1.07, lo + 0.018), (x + long - 0.13, top - 0.15, hi - 0.018), p["glass"], 0)
    part(long * 0.5 - 0.012, long * 0.5 + 0.012, 1.07, top - 0.15, p["white"], -0.006)
    part(0.02, long - 0.02, low + 0.02, low + 0.22, p["steel"], 0.003)
    for z, out in ((lo, -1), (hi, 1)):
        rod((x + 0.12, 1.0, z + out * 0.05), (x + long - 0.12, 1.0, z + out * 0.05), 0.014, p["steel"], 8)
        for a in (0.13, long - 0.13):
            rod((x + a, 1.0, z), (x + a, 1.0, z + out * 0.05), 0.012, p["steel"], 6)
    solid("wood", (x, 0, lo), (x + long, top, hi), 0x6A4A32, True)


def passage_doors(p):
    """Shut double doors in both walls of the passage, into the two wings."""
    mid, half, top, head = 0.9, 0.86, 2.12, 2.62
    for z, out in ((-2.0, 1), (2.0, -1)):
        f = Face("z", z, out)
        # Stone jambs, a lintel and a worn step round a white frame.
        for s in (-1, 1):
            f.box(*sorted((mid + s * (half + 0.08), mid + s * (half + 0.26))), 0, head + 0.06, -0.02, 0.10, p["sill"], 0.012)
            f.box(*sorted((mid + s * half, mid + s * (half + 0.09))), 0, head + 0.02, -0.02, 0.075, p["white"], 0.006)
        f.box(mid - half - 0.32, mid + half + 0.32, head + 0.05, head + 0.27, -0.02, 0.13, p["sill"], 0.015)
        f.box(mid - half - 0.26, mid + half + 0.26, 0, 0.035, -0.02, 0.16, p["sill"], 0.01)
        # The light over the doors.
        f.box(mid - half, mid + half, top, top + 0.07, -0.02, 0.07, p["white"], 0.005)
        f.box(mid - half, mid + half, head - 0.05, head + 0.02, -0.02, 0.07, p["white"], 0.005)
        f.box(mid - half, mid + half, top + 0.07, head - 0.05, -0.02, 0.018, p["glass"])
        for u in (-0.43, 0.0, 0.43):
            f.box(mid + u - 0.014, mid + u + 0.014, top + 0.07, head - 0.05, 0.0, 0.035, p["white"])
        for s in (-1, 1):
            a, b = sorted((mid + s * 0.006, mid + s * (half - 0.006)))
            for u0, u1, y0, y1 in ((a, a + 0.12, 0.04, top), (b - 0.12, b, 0.04, top), (a + 0.12, b - 0.12, 0.04, 0.30),
                                   (a + 0.12, b - 0.12, top - 0.14, top), (a + 0.12, b - 0.12, 0.90, 1.06)):
                f.box(u0, u1, y0, y1, -0.02, 0.055, p["white"], 0.004)
            f.box(a + 0.11, b - 0.11, 0.29, 0.91, -0.02, 0.028, p["shade"])
            f.box(a + 0.17, b - 0.17, 0.35, 0.85, 0.0, 0.040, p["white"], 0.008)
            f.box(a + 0.11, b - 0.11, 1.05, top - 0.13, -0.02, 0.022, p["glass"])
            m = (a + b) / 2
            f.box(m - 0.011, m + 0.011, 1.06, top - 0.14, 0.0, 0.040, p["white"])
            f.box(a + 0.03, b - 0.03, 0.06, 0.24, 0.05, 0.058, p["steel"])
            # A pull handle and a lock on the meeting stiles.
            u = mid + s * 0.066
            rod(f.at(u, 0.96, 0.10), f.at(u, 1.30, 0.10), 0.012, p["steel"], 10)
            for y in (0.99, 1.27):
                rod(f.at(u, y, 0.05), f.at(u, y, 0.10), 0.009, p["steel"], 8)
            for y in (0.32, 1.10, 1.86):
                rod(f.at(mid + s * (half - 0.002), y - 0.05, 0.060), f.at(mid + s * (half - 0.002), y + 0.05, 0.060), 0.011, p["steel"], 8)
        f.box(mid + 0.045, mid + 0.087, 0.84, 0.92, 0.05, 0.062, p["steel"], 0.004)
        f.solid("wood", mid - half - 0.26, mid + half + 0.26, 0, head + 0.05, 0, 0.055, 0x6A4A32, True)


def tower(p):
    f = PORCH
    full = FRONT - DEEP + RECESS
    # The arched window on the upper floor.
    r, sill, spring = 0.75, 5.0, 6.62
    f.solid("facade", -TOWER, TOWER, STRING, EAVE, -full, -RECESS, BRICK)
    f.solid("facade", -TOWER, TOWER, STRING, sill, -RECESS, 0, BRICK)
    for s in (-1, 1):
        f.solid("facade", *sorted((s * r, s * TOWER)), sill, spring, -RECESS, 0, BRICK)
    steps(f, r, spring, TOWER, EAVE, RECESS)
    f.solid("glass", -r, r, sill, spring + r, -RECESS, -0.11, 0x27323A, True)
    ring(f, p, 0, spring, r, r + 0.115, 0, math.pi, 19, -RECESS, 0.025)
    ring(f, p, 0, spring, r + 0.12, r + 0.235, 0, math.pi, 21, -0.05, 0.025)
    ring(f, p, 0, spring, r + 0.24, r + 0.33, 0, math.pi, 15, -0.02, 0.07)
    for s in (-1, 1):
        f.box(*sorted((s * (r + 0.0), s * (r + 0.42))), spring - 0.09, spring + 0.01, -0.05, 0.085, p["sill"], 0.01)
    fan(f, p, r, spring, -0.07, 4, 0.0001 + 0.26)
    for a, b in ((-r, -r + 0.085), (r - 0.085, r)):
        f.box(a, b, sill, spring, -0.13, -0.04, p["white"])
    f.box(-r, r, spring - 0.05, spring + 0.045, -0.12, -0.035, p["white"])
    mid = (sill + spring) / 2
    for a, b, c, e in ((-0.018, 0.018, sill, spring), (-r + 0.08, r - 0.08, mid - 0.035, mid + 0.035), (-r + 0.08, r - 0.08, sill, sill + 0.08),
                       (-r + 0.08, -r + 0.13, sill, spring), (r - 0.13, r - 0.08, sill, spring)):
        f.box(a, b, c, e, -0.12, -0.055, p["white"])
    f.box(-r + 0.05, r - 0.05, sill, spring, -0.105, -0.09, p["glass"])
    f.box(-r - 0.12, r + 0.12, sill - 0.14, sill, -RECESS, 0.09, p["sill"], 0.014)

    # The shaft above the eaves, square in plan, with toothed brick corners.
    back = -FRONT + 2 * TOWER
    solid("facade", (-FRONT, EAVE, -TOWER), (back, TOP, TOWER), BRICK)
    sides = [f, Face("z", -TOWER, -1), Face("z", TOWER, 1)]
    for face in sides:
        a, b = (-TOWER, TOWER) if face is f else (-FRONT, back)
        n = 13
        y0, y1 = STRING + 0.3, 10.5
        for i in range(n):
            y = y0 + (y1 - y0) * i / n
            w = 0.46 if i % 2 else 0.34
            # Below the eaves only 0.6 m of the sides is clear of the wings.
            face.solid("facade", a, a + w, y, y + 0.36, 0, 0.03, BRICK)
            if face is f or y > EAVE + 0.3:
                face.solid("facade", b - w, b, y, y + 0.36, 0, 0.03, BRICK)
    # A round window in a brick ring with four stones.
    cy = 9.55
    ring(f, p, 0, cy, 0.50, 0.64, 0, math.tau, 26, -0.02, 0.05)
    ring(f, p, 0, cy, 0.645, 0.74, 0, math.tau, 24, -0.02, 0.085)
    lathe([(0.40, 0.0), (0.40, 0.045), (0.44, 0.075), (0.50, 0.075), (0.52, 0.0)], f.at(0, cy, 0), (-1, 0, 0), p["white"], 40, 35, True)
    lathe([(0.0, 0.0), (0.42, 0.0), (0.42, 0.02), (0.0, 0.02)], f.at(0, cy, 0), (-1, 0, 0), p["glass"], 36)
    for i in range(3):
        t = math.pi * i / 3 + math.pi / 6
        c, s = math.cos(t) * 0.42, math.sin(t) * 0.42
        beam(f.at(-c, cy - s, 0.03), f.at(c, cy + s, 0.03), 0.03, 0.03, p["white"], bevel=0, up=(1, 0, 0))
    for i in range(4):
        t = math.pi / 2 * i
        c, s = math.cos(t), math.sin(t)
        pts = [(0.52 * c - 0.055 * s, cy + 0.52 * s + 0.055 * c), (0.82 * c - 0.085 * s, cy + 0.82 * s + 0.085 * c),
               (0.82 * c + 0.085 * s, cy + 0.82 * s - 0.085 * c), (0.52 * c + 0.055 * s, cy + 0.52 * s - 0.055 * c)]
        f.prism(pts, -0.02, 0.105, p["sill"])

    # Corbels, a white cornice, the brick parapet and its coping.
    square = lambda grow: ((-FRONT - grow, -TOWER - grow), (back + grow, TOWER + grow))  # noqa: E731

    def course(y0, y1, grow, mat, bevel=0.0):
        (x0, z0), (x1, z1) = square(grow)
        box((x0, y0, z0), (x1, y1, z1), mat, bevel, 1)

    for i in range(9):
        u = -TOWER + 0.24 + (2 * TOWER - 0.48) * i / 8
        for face in sides:
            v = u if face is f else u + (back - FRONT) / 2
            face.box(v - 0.10, v + 0.10, 10.62, 10.78, 0, 0.07, p["bricks"][i % 4])
            face.box(v - 0.10, v + 0.10, 10.78, 10.92, 0, 0.12, p["bricks"][(i + 1) % 4])
    course(10.92, 11.02, 0.13, p["bricks"][0])
    course(11.02, 11.12, 0.17, p["white"], 0.01)
    course(11.12, 11.22, 0.25, p["white"], 0.02)
    course(11.22, 11.26, 0.20, p["ridge"])
    course(TOP - 0.02, TOP + 0.09, 0.09, p["white"], 0.012)
    course(TOP + 0.09, TOP + 0.20, 0.17, p["white"], 0.02)
    course(TOP + 0.20, TOP + 0.24, 0.11, p["ridge"])
    solid("wood", (-FRONT - 0.17, TOP, -TOWER - 0.17), (back + 0.17, TOP + 0.24, TOWER + 0.17), 0x6A4A32, True)


def belfry(p):
    """The open eight-sided lantern on the tower."""
    cx, y0 = -FRONT + TOWER, TOP + 0.24
    turn = [math.pi / 8 + math.pi / 4 * i for i in range(8)]

    def octagon(flat, y):
        r = flat / math.cos(math.pi / 8)
        return [Vector((cx + r * math.cos(t), y, r * math.sin(t))) for t in turn]

    def drum(flat, low, high, mat, top=None):
        a, b = octagon(flat, low), octagon(top or flat, high)
        return add("drum", a + b, [(i, (i + 1) % 8, 8 + (i + 1) % 8, 8 + i) for i in range(8)] + [tuple(range(8)), tuple(range(8, 16))], mat, 20)

    drum(2.12, y0, y0 + 0.14, p["white"])
    drum(2.0, y0 + 0.14, y0 + 0.88, p["white"])
    drum(2.10, y0 + 0.88, y0 + 0.98, p["white"])
    drum(1.7, y0 + 0.98, y0 + 1.0, p["ridge"])
    head = y0 + 2.35
    posts = octagon(1.95, 0)
    for i, q in enumerate(posts):
        out = (q - Vector((cx, 0, 0))).normalized()
        q = q - out * 0.02
        beam((q.x, y0 + 0.96, q.z), (q.x, head, q.z), 0.22, 0.20, p["white"], bevel=0.012, up=out)
        beam((q.x, head - 0.16, q.z), (q.x, head, q.z), 0.29, 0.27, p["white"], bevel=0.01, up=out)
        # Raised panels on the drum, a rail in each opening.
        r = octagon(2.0, 0)
        a, b = r[i], r[(i + 1) % 8]
        along, mid = (b - a).normalized(), (a + b) / 2
        face = (mid - Vector((cx, 0, 0))).normalized()
        w = (b - a).length / 2 - 0.16
        for y, z0, z1 in ((y0 + 0.24, -w, w), (y0 + 0.76, -w, w)):
            beam(mid + along * z0 + Vector((0, y, 0)), mid + along * z1 + Vector((0, y, 0)), 0.05, 0.05, p["white"], bevel=0, up=face)
        for z in (-w, w):
            beam(mid + along * z + Vector((0, y0 + 0.22, 0)), mid + along * z + Vector((0, y0 + 0.78, 0)), 0.05, 0.05, p["white"], bevel=0, up=face)
        inner = octagon(1.92, y0 + 1.42)
        beam(inner[i], inner[(i + 1) % 8], 0.05, 0.07, p["white"], bevel=0)
        # Dentils under the eaves.
        e0, e1 = octagon(2.17, head + 0.33), octagon(2.17, head + 0.33)
        for k in range(8):
            c = e0[i].lerp(e1[(i + 1) % 8], (k + 0.5) / 8)
            beam(c - along * 0.055, c + along * 0.055, 0.15, 0.12, p["white"], bevel=0, up=(0, 1, 0))
    drum(2.06, head, head + 0.27, p["white"])
    drum(1.75, head - 0.03, head + 0.01, p["shade"])
    drum(2.40, head + 0.39, head + 0.50, p["white"], 2.46)
    drum(2.20, head + 0.27, head + 0.40, p["white"])
    for k in range(9):  # shingle courses up to the finial
        t0, t1 = k / 9, (k + 1) / 9
        drum(2.50 * (1 - t0) + 0.03, head + 0.50 + 0.80 * t0, head + 0.515 + 0.80 * t1, p["slate"][k % 4], 2.50 * (1 - t1) + 0.02)
    lathe([(0.0, 0.0), (0.11, 0.0), (0.05, 0.10), (0.05, 0.22), (0.0, 0.22)], (cx, head + 1.28, 0), (0, 1, 0), p["white"], 14)
    ball((cx, head + 1.58, 0), 0.10, p["white"], sides=14)

    for r, low, high in ((2.0, y0, y0 + 0.98), (2.1, head, head + 0.5), (1.6, head + 0.5, head + 0.85), (0.8, head + 0.85, head + 1.25)):
        # A square and a turned square would double the count; two boxes do.
        c = r * 0.72
        solid("wood", (cx - r, low, -c), (cx + r, high, c), 0x6A4A32, True)
        solid("wood", (cx - c, low, -r), (cx + c, high, r), 0x6A4A32, True)
    for q in posts:
        solid("wood", (q.x - 0.1, y0 + 0.98, q.z - 0.1), (q.x + 0.1, head, q.z + 0.1), 0x6A4A32, True)


# --- Roof ------------------------------------------------------------------
OVER = 0.52
RIDGE, LOW = 11.1, 8.22


def height(x):
    return LOW + (RIDGE - LOW) * (1 - abs(x) / (DEEP + OVER))


def shingles(p):
    run = DEEP + OVER
    long = HALF + OVER
    courses = 36
    slopes = []
    for s in (-1, 1):
        slopes.append((lambda t, u, lift, s=s: (s * run * (1 - t), LOW + (RIDGE - LOW) * t + lift, u), lambda t: long - run * t))
        slopes.append((lambda t, u, lift, s=s: (u, LOW + (RIDGE - LOW) * t + lift, s * (long - run * t)), lambda t: run * (1 - t)))
    meshes = [([], []) for _ in p["slate"]]
    for place, half in slopes:
        for k in range(courses):
            t0, t1 = k / courses, (k + 1) / courses
            a, b = half(t0), half(t1)
            cuts = [-1.0]
            u = -a + rng.uniform(0.3, 1.0)
            while u < a - 0.25:
                if abs(u) < b - 0.1:
                    cuts.append(u)
                u += rng.uniform(0.55, 1.15)
            cuts.append(1.0)
            for i, (c, e) in enumerate(zip(cuts, cuts[1:])):
                c0, c1 = (-a, -b) if i == 0 else (c, c)
                e0, e1 = (a, b) if i == len(cuts) - 2 else (e, e)
                thick = 0.022 + rng.uniform(0, 0.007)
                verts, faces = meshes[rng.choice((0, 0, 1, 1, 2, 3))]
                n = len(verts)
                verts += [place(t0, c0, 0), place(t0, e0, 0), place(t1, e1, 0), place(t1, c1, 0),
                          place(t0, c0, thick), place(t0, e0, thick), place(t1, e1, 0.004), place(t1, c1, 0.004)]
                faces += [(n + 4, n + 5, n + 6, n + 7), (n, n + 1, n + 5, n + 4), (n, n + 3, n + 2, n + 1), (n + 1, n + 2, n + 6, n + 5),
                          (n + 2, n + 3, n + 7, n + 6), (n + 3, n, n + 4, n + 7)]
    for (verts, faces), mat in zip(meshes, p["slate"]):
        mesh = kit.bpy.data.meshes.new("shingles")
        mesh.from_pydata([tuple(v) for v in verts], [], faces)
        obj = kit.bpy.data.objects.new("shingles", mesh)
        kit.bpy.context.collection.objects.link(obj)
        mesh.materials.append(mat)
        obj["smooth"] = 10
        # Each piece is closed, so its faces can be turned outwards.
        bm = kit.bmesh.new()
        bm.from_mesh(mesh)
        kit.bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        bm.to_mesh(mesh)
        bm.free()
    end = long - run
    beam((0, RIDGE + 0.02, -end), (0, RIDGE + 0.02, end), 0.26, 0.05, p["ridge"], bevel=0.01)
    for sx in (-1, 1):
        for sz in (-1, 1):
            beam((sx * run, LOW + 0.03, sz * long), (0, RIDGE + 0.03, sz * end), 0.24, 0.045, p["ridge"], bevel=0.01)
    layers = 10
    for i in range(layers):
        t = (i + 0.35) / layers
        x = run * (1 - t)
        solid("roof", (-x, LOW + (RIDGE - LOW) * i / layers, -(long - run * t)),
              (x, LOW + (RIDGE - LOW) * (i + 1) / layers, long - run * t), 0x3D4248, True)


def eaves(p):
    """A white cornice with brackets and a gutter right round the block."""
    def around(grow, low, high, inner, mat, bevel=0.0):
        x, z = DEEP + grow, HALF + grow
        for s in (-1, 1):
            box((min(s * (DEEP + inner), s * x), low, -z), (max(s * (DEEP + inner), s * x), high, z), mat, bevel, 1)
            box((-DEEP - inner, low, min(s * (HALF + inner), s * z)), (DEEP + inner, high, max(s * (HALF + inner), s * z)), mat, bevel, 1)

    around(0.05, EAVE - 0.34, EAVE - 0.06, -0.02, p["white"])
    around(0.09, EAVE - 0.38, EAVE - 0.33, -0.02, p["white"])
    around(0.44, EAVE - 0.06, EAVE + 0.02, -0.02, p["white"])
    around(OVER - 0.01, EAVE + 0.02, EAVE + 0.09, 0.30, p["white"])
    around(OVER + 0.05, EAVE + 0.09, EAVE + 0.21, 0.30, p["white"], 0.02)
    for face, reach in ((WEST, HALF), (EAST, HALF), (SOUTH, DEEP), (NORTH, DEEP)):
        n = round(2 * reach / 0.62)
        for i in range(n + 1):
            u = -reach + 0.06 + (2 * reach - 0.12) * i / n
            if face is WEST and abs(u) < TOWER + 0.1:
                continue
            face.box(u - 0.05, u + 0.05, EAVE - 0.20, EAVE - 0.06, 0.04, 0.34, p["white"])
    grow = OVER + 0.05
    solid("wood", (-DEEP - grow, EAVE - 0.06, -HALF - grow), (DEEP + grow, EAVE + 0.21, HALF + grow), 0x6A4A32, True)
    # Downpipes in the corners by the tower and at the back.
    for s in (-1, 1):
        for x, z, q in ((-DEEP - 0.09, s * (TOWER + 0.16), -DEEP - 0.40), (DEEP + 0.09, s * (HALF - 0.25), DEEP + 0.40)):
            tube([(q, EAVE + 0.05, z), (q, EAVE - 0.12, z), (x, EAVE - 0.55, z), (x, 0.16, z)], 0.042, p["white"], 10)
            for y in (1.2, 3.0, 5.2, 7.0):
                rod((x, y, z), (x, y + 0.05, z), 0.056, p["shade"], 10)


def dormers(p):
    for z in (-8.0, 8.0):
        front, w, low, high = -4.55, 1.02, 8.5, 9.95
        back = -(DEEP + OVER) * (1 - (high - LOW) / (RIDGE - LOW))
        box((front, low, z - w), (back, high, z + w), p["shade"], 0)
        # Painted shingles round the window and down the cheeks.
        rows = 11
        for i in range(rows):
            y0, y1 = low + (high - low) * i / rows, low + (high - low) * (i + 1) / rows
            for a, b in ((z - w - 0.015, z - 0.66), (z + 0.66, z + w + 0.015)):
                box((front - 0.022 + (i % 2) * 0.004, y0, a), (front, y1 + 0.004, b), p["white"], 0)
            for s in (-1, 1):
                x1 = min(back, -(DEEP + OVER) * (1 - (y1 - LOW) / (RIDGE - LOW)) + 0.1)
                if x1 > front:
                    box((front - 0.02, y0, z + s * w - 0.02), (x1, y1 - 0.012, z + s * w + 0.022), p["white"], 0)
        f = Face("x", front, -1)
        for a, b, c, d in ((-0.66, 0.66, 8.88, 9.0), (-0.66, 0.66, 9.66, 9.76), (-0.66, -0.56, 9.0, 9.66), (0.56, 0.66, 9.0, 9.66)):
            f.box(z + a, z + b, c, d, -0.02, 0.07, p["white"], 0.006)
        f.box(z - 0.57, z + 0.57, 8.98, 9.68, 0.0, 0.02, p["glass"])
        f.box(z - 0.66, z + 0.66, 8.6, 8.88, 0.0, 0.024, p["white"])
        f.box(z - 0.76, z + 0.76, 8.82, 8.89, 0.0, 0.11, p["white"], 0.008)
        f.box(z - w, z + w, 9.76, high, 0.0, 0.028, p["white"])
        # Its own small hipped roof.
        o = 0.26
        box((front - o, high, z - w - o), (back + 0.3, high + 0.09, z + w + o), p["white"], 0.012, 1)
        y0, top = high + 0.09, 10.62
        deep = -(DEEP + OVER) * (1 - (top - LOW) / (RIDGE - LOW)) + 0.15
        x0, half = front - o - 0.03, w + o + 0.03
        n = 7
        for i in range(n):
            t0, t1 = i / n, (i + 1) / n
            ya, yb = y0 + (top - y0) * t0, y0 + (top - y0) * t1 + 0.012
            a0, a1 = half * (1 - t0) + 0.012, max(0.02, half * (1 - t1))
            xa, xb = x0 + half * 0.8 * t0, x0 + half * 0.8 * t1
            pts = [(xa, ya, z - a0), (deep, ya, z - a0), (deep, ya, z + a0), (xa, ya, z + a0),
                   (xb, yb, z - a1), (deep, yb, z - a1), (deep, yb, z + a1), (xb, yb, z + a1)]
            add("dormer roof", pts, [(0, 1, 2, 3), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)], p["slate"][i % 4], 10)
        solid("wood", (front - 0.05, low, z - w), (back, high, z + w), 0x6A4A32, True)
        solid("roof", (front - o, high, z - w - o), (-2.0, high + 0.35, z + w + o), 0x3D4248, True)


# --- The rest of the shell -------------------------------------------------
def shell(p):
    n = 4  # windows to a wing
    wing = [TOWER + (HALF - TOWER) * (i + 0.5) / n for i in range(n)]
    units = {(0, 2 * n - 1), (1, n - 2)}
    # The core behind the window reveals, open for the passage.
    x, z = DEEP - RECESS, HALF - RECESS
    for s in (-1, 1):
        solid("facade", (-x, 0, min(s * 2, s * z)), (x, EAVE, max(s * 2, s * z)), BRICK)
    solid("facade", (-x, 3.2, -2), (x, EAVE, 2), BRICK)
    for face in (WEST, EAST):
        rows = [GROUND, UPPER]
        for s in (-1, 1):
            spots = [s * u for u in wing]
            inner = TOWER if face is WEST else 2.0
            u0, u1 = sorted((s * inner, s * HALF))
            holes = [hole(u, *row) for u in spots for row in rows]
            skin(face, u0, u1, 0, EAVE, holes)
            face.solid("stone", u0 if s > 0 else u0 - 0.06, u1 + 0.06 if s > 0 else u1, 0, BASE, 0, 0.06, STONE)
            if face is WEST:
                banded(face, u0, u1, BASE + 0.05, STRING, [gap(u, *GROUND) for u in spots])
            for i, u in enumerate(spots):
                key = i + (n if s > 0 else 0)
                window(face, p, u, *GROUND, unit=face is WEST and (0, key) in units)
                window(face, p, u, *UPPER, hood=True, unit=face is WEST and (1, key) in units)
                # A basement light in the stone below.
                face.box(u - 0.40, u + 0.40, 0.30, 0.74, 0.055, 0.075, p["shade"])
                face.box(u - 0.35, u + 0.35, 0.34, 0.70, 0.07, 0.08, p["glass"])
                face.box(u - 0.015, u + 0.015, 0.34, 0.70, 0.07, 0.088, p["shade"])
    # Over the passage at the back: a stone lintel, brick and one window.
    EAST.solid("facade", -2, 2, 3.2, UPPER[0], -RECESS, 0, BRICK)
    skin(EAST, -2, 2, UPPER[0], EAVE, [hole(0, *UPPER)])
    window(EAST, p, 0, *UPPER, hood=True)
    EAST.box(-2.25, 2.25, 3.2, 3.52, -RECESS, 0.06, p["sill"], 0.015)
    for i in range(41):
        u = -2.2 + 4.4 * i / 40
        EAST.box(u - 0.048, u + 0.048, 3.53, 3.76, -0.02, 0.03, rng.choice(p["bricks"]))
    EAST.box(-2.26, 2.26, 3.52, 3.77, -0.02, 0.016, p["mortar"])

    # A boarded ceiling and a cove over the passage.
    box((-DEEP + 0.55, 3.165, -2.0), (DEEP - 0.02, 3.2, 2.0), p["shade"], 0)
    for s in (-1, 1):
        box((-DEEP + 0.55, 3.09, min(s * 1.94, s * 2.0)), (DEEP - 0.02, 3.166, max(s * 1.94, s * 2.0)), p["white"], 0)
    for i in range(1, 9):
        x = -DEEP + 0.55 + 9.4 * i / 9
        box((x - 0.03, 3.15, -1.94), (x + 0.03, 3.166, 1.94), p["white"], 0)

    bays = (-2.9, 0.0, 2.9)
    holes = [hole(u, *row) for u in bays for row in (GROUND, UPPER)]
    skin(SOUTH, -x, x, 0, EAVE, holes)
    banded(SOUTH, -DEEP, DEEP, BASE + 0.05, STRING, [gap(u, *GROUND) for u in bays])
    skin(NORTH, -x, x, 0, EAVE, [])
    SOUTH.solid("stone", -DEEP - 0.06, DEEP + 0.06, 0, BASE, 0, 0.06, STONE)
    for u in bays:
        window(SOUTH, p, u, *GROUND)
        window(SOUTH, p, u, *UPPER, hood=True)
    # The string course: a stone band under a white moulding, round the tower.
    lines = [(WEST, TOWER, HALF + 0.1), (WEST, -HALF - 0.1, -TOWER), (EAST, -HALF - 0.1, HALF + 0.1), (SOUTH, -DEEP, DEEP), (NORTH, -DEEP, DEEP),
             (PORCH, -TOWER - 0.1, TOWER + 0.1), (Face("z", -TOWER, -1), -FRONT, -DEEP - 0.1), (Face("z", TOWER, 1), -FRONT, -DEEP - 0.1)]
    for face, a, b in lines:
        face.box(a, b, STRING, STRING + 0.12, -0.02, 0.06, p["sill"])
        face.box(a, b, STRING + 0.12, STRING + 0.20, -0.02, 0.10, p["white"], 0.012)

    # The lower annex at the north end.
    x0, z0, top = 4.6, -HALF - 4.0, 5.1
    solid("facade", (-x0 + RECESS, 0, z0), (x0 - RECESS, top, -HALF), BRICK)
    for face in (ANNEX, Face("x", x0, 1)):
        skin(face, z0, -HALF, 0, top, [hole(-HALF - 2.0, *GROUND)])
        window(face, p, -HALF - 2.0, *GROUND)
        face.solid("stone", z0, -HALF, 0, BASE, 0, 0.06, STONE)
    Face("z", z0, -1).solid("stone", -x0 - 0.06, x0 + 0.06, 0, BASE, 0, 0.06, STONE)
    # The main block's plinth returns to the annex on both sides.
    NORTH.solid("stone", -DEEP, -x0 - 0.06, 0, BASE, 0, 0.06, STONE)
    NORTH.solid("stone", x0 + 0.06, DEEP, 0, BASE, 0, 0.06, STONE)
    box((-x0 - 0.1, top, z0 - 0.05), (x0 + 0.1, top + 0.14, -HALF), p["sill"], 0.02, 1)


def grounds(p):
    """Beds along the front and pots by the doors."""
    for s in (-1, 1):
        a, b = sorted((s * (TOWER + 0.35), s * (HALF - 0.1)))
        # Low enough to step over.
        WEST.solid("facade", a, b, 0, 0.2, 0.68, 0.80, BRICK)
        for u in (a, b - 0.12):
            WEST.solid("facade", u, u + 0.12, 0, 0.2, 0.06, 0.68, BRICK)
        WEST.solid("ground", a + 0.12, b - 0.12, 0, 0.13, 0.06, 0.68, 0x6B5136)
        z = s * 2.08
        x = -FRONT - 0.36
        lathe([(0.0, 0.0), (0.15, 0.0), (0.22, 0.36), (0.245, 0.36), (0.245, 0.42), (0.20, 0.42), (0.19, 0.37), (0.0, 0.37)], (x, 0, z), (0, 1, 0), p["clay"], 28)
        for _ in range(60):
            t, r = rng.uniform(0, math.tau), rng.uniform(0.02, 0.22)
            lean, h = Vector((math.cos(t) * r, 0, math.sin(t) * r)), rng.uniform(0.16, 0.42) * (1.2 - 2 * r)
            foot = Vector((x, 0.37, z)) + lean * 0.5
            tip = Vector((x, 0.37 + h, z)) + lean * 1.25
            side = Vector((-math.sin(t), 0, math.cos(t))) * 0.022
            mid = foot.lerp(tip, 0.55) + Vector((0, 0.02, 0))
            add("leaf", [foot, mid + side, tip, mid - side, mid + Vector((0, 0.006, 0)) + lean * 0.02],
                [(0, 1, 4), (1, 2, 4), (2, 3, 4), (3, 0, 4), (0, 3, 1), (1, 3, 2)], p["leaf"], 60)
        for _ in range(16):
            t, r = rng.uniform(0, math.tau), rng.uniform(0.0, 0.22)
            c = Vector((x + math.cos(t) * r, 0.37 + rng.uniform(0.30, 0.46) * (1.25 - 1.6 * r), z + math.sin(t) * r))
            ball(c, 0.034, p["yellow"], (1, 0.7, 1), 8)
        solid("wood", (x - 0.2, 0, z - 0.2), (x + 0.2, 0.42, z + 0.2), 0x6A4A32, True)


def main():
    kit.reset()
    p = paints()
    shell(p)
    entrance(p)
    passage_doors(p)
    tower(p)
    belfry(p)
    shingles(p)
    eaves(p)
    dormers(p)
    grounds(p)
    if "--solids" in sys.argv:
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(SOLIDS))
    kit.export(Path("assets/embassy-school.glb"), "embassy-school")


if __name__ == "__main__":
    main()
