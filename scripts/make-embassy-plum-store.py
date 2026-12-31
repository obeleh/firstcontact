#!/usr/bin/env python3
"""The Plum store on the corner of the old whisky bond: assets/embassy-plum-store.glb.

    python3 scripts/make-embassy-plum-store.py INTER.ttf [--parts FILE]   (numpy and pillow; from the repository root)

A made-up brand of phones, laptops and headphones: its name, its mark, the
devices and the pictures on them are all drawn here. Two black steel shop
fronts of breakable glass stand in the brick, with an open way in and a pair of
anti-theft posts in each. Inside are a vaulted white ceiling with round
lights, oak tables, lit display walls, a picture wall and a long bar. A shut
steel staff door leads to the passage.
--parts writes the collision boxes, the panes and the gates in map coordinates.
"""

import importlib.util
import json
import math
import random
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("bookstore", HERE / "make-embassy-bookstore.py")
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)
V, Y, shade, rot = kit.V, kit.Y, kit.shade, kit.rot
kit.OUT = HERE.parent / "assets" / "embassy-plum-store.glb"
kit.ORIGIN = np.array([-28.0, 0.0, -16.5])
kit.MATERIALS = {
    "ceiling": (None, 0, 1.0, None),
    "lamp": (None, 0, 0.5, (1.0, 0.98, 0.93)),
    "oak": ("oak", 0, 0.55, None), "floor": ("floor", 0, 0.30, None), "plain": (None, 0, 0.7, None), "satin": (None, 0, 0.35, None),
    "wall": (None, 0, 0.88, None), "frame": (None, 0.4, 0.45, None), "metal": (None, 0.85, 0.32, None), "glass black": (None, 0, 0.08, None),
    "screens": ("screens", 0, 0.12, (0.85, 0.85, 0.85)), "picture": ("picture", 0, 0.35, (0.9, 0.9, 0.9)), "panels": ("panels", 0, 0.4, (0.75, 0.75, 0.75)),
    "keys": ("screens", 0.2, 0.5, None), "glow": (None, 0, 0.5, (1.0, 0.98, 0.94)), "leaf": (None, 0, 0.5, None), "bark": (None, 0, 0.85, None),
}
kit.UNLIT = {"ceiling"}
X0, X1, Z0, Z1 = -32.6, -23.4, -22.6, -10.4  # the room
CEIL, VAULT, FLOOR = 4.25, 0.26, 0.014
TOP, HEAD = 3.60, 2.50  # the openings' and the ways in
SOUTH, EAST = (-32.0, -24.0), (-18.3, -10.9)  # openings along x and along z
DOOR = 1.2  # half the way in
BACK = (-25.55, -24.55, 2.12)  # the staff door to the passage
STEEL, OAK, BLACK = (0.045, 0.047, 0.05), (1.0, 0.97, 0.92), (0.03, 0.03, 0.034)
SILVER, PALE = (0.80, 0.81, 0.83), (0.93, 0.925, 0.91)
rng = random.Random(71)
panes, gates = [], []


# ------------------------------------------------------------------ shapes
def outline(w, h, r, n=5):
    """A rounded rectangle, counter-clockwise, and its outward directions."""
    pts, out = [], []
    for k, (sx, sy) in enumerate(((1, 1), (-1, 1), (-1, -1), (1, -1))):
        for i in range(n + 1):
            a = math.pi / 2 * (k + i / n)
            d = (math.cos(a), math.sin(a))
            pts.append((sx * (w / 2 - r) + r * d[0], sy * (h / 2 - r) + r * d[1]))
            out.append(d)
    return pts, out


def plate(z, mat, pts, c, R, col, uv=None, back=False):
    """A flat convex outline in local x and y, facing local z."""
    n = R @ V(0, 0, -1 if back else 1)
    w = [c + R @ V(x, y, 0) for x, y in pts]
    z._flat = [(0, k, k + 1) if not back else (0, k + 1, k) for k in range(1, len(pts) - 1)]
    z.mesh(mat, w, [n] * len(w), uv or [(p[0], p[1]) for p in w], [col] * len(w), z._flat)


def slab(z, mat, size, r, c, R, col, bevel=0.0012):
    """A device's body: rounded corners and a thin bright bevel."""
    w, h, d = size
    c = np.asarray(c, float)
    bevel = min(bevel, d * 0.4)
    pts, out = outline(w, h, r)
    small = [(x - bevel * o[0], y - bevel * o[1]) for (x, y), o in zip(pts, out)]
    n = len(pts)
    rows = [(small, d / 2, 0.7), (pts, d / 2 - bevel, 0.35), (pts, -d / 2 + bevel, -0.35), (small, -d / 2, -0.7)]
    P = [c + R @ V(x, y, t) for row, t, _ in rows for x, y in row]
    N = [R @ V(o[0] * math.sqrt(1 - s * s), o[1] * math.sqrt(1 - s * s), s) for _, _, s in rows for o in out]
    T = [t for i in range(3) for k in range(n) for t in ((i * n + k, i * n + (k + 1) % n, (i + 1) * n + k), (i * n + (k + 1) % n, (i + 1) * n + (k + 1) % n, (i + 1) * n + k))]
    z._closed(mat, P, N, col, T)
    plate(z, mat, small, c + R @ V(0, 0, d / 2), R, col)
    plate(z, mat, small, c - R @ V(0, 0, d / 2), R, col, back=True)


def shown(z, w, h, r, c, R, cell, mat="screens", size=2048):
    """A lit screen cut from the picture sheet; `cell` is in its pixels."""
    pts, _ = outline(w, h, r)
    x0, y0, x1, y1 = cell
    uv = [((x0 + (x / w + 0.5) * (x1 - x0)) / size, (y1 - (y / h + 0.5) * (y1 - y0)) / size) for x, y in pts]
    plate(z, mat, pts, np.asarray(c, float), R, (1, 1, 1), uv)


def turned(z, mat, prof, c, R, col, sides=20):
    """A lathe about local z."""
    c, P, N, T = np.asarray(c, float), [], [], []
    for i, (r, t) in enumerate(prof):
        a, b = prof[max(i - 1, 0)], prof[min(i + 1, len(prof) - 1)]
        dr, dt = b[0] - a[0], b[1] - a[1]
        L = math.hypot(dr, dt) or 1
        for k in range(sides):
            q = math.tau * k / sides
            P.append(c + R @ V(r * math.cos(q), r * math.sin(q), t))
            N.append(R @ V(dt / L * math.cos(q), dt / L * math.sin(q), -dr / L))
    for i in range(len(prof) - 1):
        for k in range(sides):
            a, b = i * sides + k, i * sides + (k + 1) % sides
            for t in ((a, b, a + sides), (b, b + sides, a + sides)):
                if np.linalg.norm(np.cross(P[t[1]] - P[t[0]], P[t[2]] - P[t[0]])) > 1e-10:
                    T.append(t)
    z._closed(mat, P, N, col, T)


def mark_shapes():
    """The Plum mark: a round fruit in two parts along its seam, and a leaf."""
    def edge(a):
        r = 0.40 - 0.055 * math.exp(-((a - math.pi / 2) / 0.30) ** 2) - 0.02 * math.exp(-((a - 3 * math.pi / 2) / 0.3) ** 2)
        return (1.02 * r * math.cos(a), r * math.sin(a) - 0.07)

    def seam(t):
        return 0.05 + 0.17 * math.sin(math.pi * t) ** 0.9, 0.275 - 0.725 * t

    n, right, left = 28, [], []
    for i in range(n + 1):
        t = i / n
        sx, sy = seam(t)
        right.append((edge(math.pi / 2 - math.pi * t), (sx + 0.022, sy)))
        left.append(((sx - 0.022, sy), edge(math.pi / 2 + math.pi * t)))
    right = [(o, s) for o, s in right if o[0] > s[0]]
    leaf = []
    for i in range(13):
        t = i / 12
        w = 0.075 * math.sin(math.pi * t)
        x, y = 0.05 + 0.23 * t, 0.33 + 0.16 * t
        leaf.append(((x + 0.57 * w, y - 0.82 * w), (x - 0.57 * w, y + 0.82 * w)))
    return right, left, leaf


def mark(z, mat, size, c, R, col, deep=0.0):
    c = np.asarray(c, float)
    for strip in mark_shapes():
        P = [c + R @ V(p[0] * size, p[1] * size, deep / 2) for pair in strip for p in pair]
        T = [t for i in range(len(strip) - 1) for t in ((2 * i, 2 * i + 1, 2 * i + 2), (2 * i + 1, 2 * i + 3, 2 * i + 2))]
        z._closed(mat, P, [R @ V(0, 0, 1)] * len(P), col, T)
        if not deep:
            continue
        z._closed(mat, [p - R @ V(0, 0, deep) for p in P], [R @ V(0, 0, -1)] * len(P), col, T)
        ring = [P[2 * i] for i in range(len(strip))] + [P[2 * i + 1] for i in reversed(range(len(strip)))]
        mid = sum(ring) / len(ring)
        for a, b in zip(ring, ring[1:] + ring[:1]):
            if np.linalg.norm(a - b) > 1e-6:
                back = R @ V(0, 0, -deep)
                z.quad(mat, [a, b, b + back, a + back], [(0, 0)] * 4, col, (a + b) / 2 - mid)


# ------------------------------------------------------------------ devices
PHONES = [(k * 256, 0, k * 256 + 236, 512) for k in range(8)]
LAPTOPS = [(k * 512, 512, k * 512 + 512, 832) for k in range(4)]
KEYS, CARD, NOTICE = (0, 1024, 1024, 1536), (1024, 1024, 1280, 1344), (1290, 1024, 2046, 1524)
BODY = [(0.10, 0.10, 0.11), (0.86, 0.86, 0.85), (0.36, 0.42, 0.52), (0.72, 0.42, 0.44), (0.42, 0.50, 0.42), (0.55, 0.47, 0.62)]


def phone(z, c, yaw, k):
    """Leaning on a small stand, its lead running to the slot in the table."""
    R = rot(yaw, -0.62)
    F = rot(yaw)
    at = np.asarray(c, float) + F @ V(0, 0.105, 0)
    slab(z, "metal", (0.0745, 0.156, 0.0085), 0.0115, at, R, BODY[k % 6])
    slab(z, "glass black", (0.0715, 0.153, 0.0012), 0.0105, at + R @ V(0, 0, 0.0044), R, BLACK, 0.0003)
    shown(z, 0.0675, 0.1488, 0.0092, at + R @ V(0, 0, 0.0052), R, PHONES[k % 8])
    slab(z, "glass black", (0.030, 0.030, 0.003), 0.008, at + R @ V(0.016, 0.054, -0.0052), R, (0.12, 0.12, 0.13), 0.0006)
    slab(z, "satin", (0.075, 0.075, 0.008), 0.012, np.asarray(c, float) + V(0, 0.004, 0) + F @ V(0, 0, -0.03), F @ rot(0, -math.pi / 2), (0.93, 0.93, 0.93))
    z.tube("satin", [np.asarray(c, float) + F @ V(0, 0.006, -0.045), at + R @ V(0, -0.005, -0.006)], 0.008, (0.93, 0.93, 0.93), 10)
    z.tube("plain", [at + R @ V(0, -0.078, 0), at + R @ V(0, -0.09, 0), np.asarray(c, float) + F @ V(0.02, 0.003, 0.0), np.asarray(c, float) + F @ V(0.05, 0.003, -0.10), np.asarray(c, float) + F @ V(0.02, 0.003, -0.22)], 0.0016, (0.92, 0.92, 0.92), 5)


def laptop(z, c, yaw, k):
    F, c = rot(yaw), np.asarray(c, float)
    tone = SILVER if k % 3 else (0.30, 0.31, 0.33)
    flat = F @ rot(0, -math.pi / 2)
    slab(z, "metal", (0.312, 0.221, 0.012), 0.011, c + V(0, 0.0085, 0), flat, tone)
    shown(z, 0.272, 0.108, 0.004, c + V(0, 0.0149, 0) + F @ V(0, 0, -0.042), flat, KEYS, "keys")
    slab(z, "metal", (0.13, 0.078, 0.0006), 0.005, c + V(0, 0.0146, 0) + F @ V(0, 0, 0.062), flat, shade(tone, 0.93), 0.0002)
    lid = rot(yaw, -0.36)
    hinge = c + V(0, 0.016, 0) + F @ V(0, 0, -0.106)
    at = hinge + lid @ V(0, 0.108, 0)
    slab(z, "metal", (0.312, 0.215, 0.0055), 0.011, at, lid, tone)
    slab(z, "glass black", (0.306, 0.209, 0.001), 0.009, at + lid @ V(0, 0, 0.0029), lid, BLACK, 0.0003)
    shown(z, 0.294, 0.190, 0.004, at + lid @ V(0, 0.002, 0.0036), lid, LAPTOPS[k % 4])
    mark(z, "glow" if k % 3 else "satin", 0.055, at + lid @ V(0, 0, -0.0030), lid @ rot(math.pi), (0.95, 0.95, 0.95))
    z.tube("metal", [hinge + F @ V(-0.12, -0.002, 0.002), hinge + F @ V(0.12, -0.002, 0.002)], 0.005, shade(tone, 0.6), 8)


CANS = [(0.05, 0.05, 0.055), (0.88, 0.88, 0.87), (0.70, 0.07, 0.09), (0.10, 0.18, 0.42), (0.36, 0.52, 0.42), (0.86, 0.60, 0.56)]


def headphones(z, c, yaw, k):
    """On a clear-white stand: a padded band, forks and round cups."""
    F, c = rot(yaw), np.asarray(c, float)
    tone = CANS[k % 6]
    dark = shade(tone, 0.55) if k % 6 != 1 else (0.70, 0.70, 0.70)
    turned(z, "satin", [(0, 0.012), (0.056, 0.012), (0.060, 0.009), (0.060, 0.0), (0, 0.0)][::-1], c, F @ rot(0, -math.pi / 2), (0.92, 0.92, 0.92), 28)
    z.tube("satin", [c + V(0, 0.01, 0), c + V(0, 0.252, 0)], 0.007, (0.92, 0.92, 0.92), 12)
    top = c + V(0, 0.170, 0)
    band = [top + F @ V(0.078 * math.cos(a), 0.092 * math.sin(a), 0) for a in np.linspace(-0.12, math.pi + 0.12, 25)]
    z.tube("satin", band, [0.0045 + 0.004 * math.sin(math.pi * i / 24) ** 0.5 for i in range(25)], tone, 10)
    pad = [top + F @ V(0.070 * math.cos(a), 0.084 * math.sin(a), 0) for a in np.linspace(0.75, math.pi - 0.75, 15)]
    z.tube("plain", pad, 0.0085, dark, 10)
    for s in (-1, 1):
        at = top + F @ V(s * 0.078, -0.042, 0)
        side = F @ rot(s * math.pi / 2, 0) @ rot(0, 0.06)
        z.tube("metal", [top + F @ V(s * 0.079, -0.005, 0), at + F @ V(s * 0.010, 0.030, 0)], 0.0035, SILVER, 8)
        turned(z, "satin", [(0.036, -0.004), (0.041, 0.0), (0.041, 0.010), (0.036, 0.017), (0.026, 0.0195), (0, 0.0200)], at, side, tone, 28)
        turned(z, "metal", [(0.0365, 0.0166), (0.0385, 0.0155)][::-1], at, side, SILVER, 28)
        mark(z, "metal", 0.030, at + side @ V(0, 0, 0.0204), side, SILVER)
        turned(z, "plain", [(0.018, -0.006), (0.020, -0.018), (0.030, -0.021), (0.039, -0.015), (0.040, -0.004)], at, side, dark, 28)
        turned(z, "plain", [(0, -0.008), (0.020, -0.008)], at, side, (0.05, 0.05, 0.05), 20)


def tablet(z, c, yaw, k):
    R, c = rot(yaw, -0.95), np.asarray(c, float)
    at = c + rot(yaw) @ V(0, 0.078, 0)
    slab(z, "metal", (0.248, 0.178, 0.006), 0.012, at, R, SILVER)
    slab(z, "glass black", (0.244, 0.174, 0.001), 0.011, at + R @ V(0, 0, 0.0032), R, BLACK, 0.0003)
    shown(z, 0.230, 0.160, 0.005, at + R @ V(0, 0, 0.0040), R, LAPTOPS[k % 4])
    z.tube("satin", [c + rot(yaw) @ V(0, 0.004, -0.09), at + R @ V(0, 0.03, -0.004)], 0.010, (0.92, 0.92, 0.92), 10)


def card(z, c, yaw):
    """A small price card in a clear foot."""
    R, c = rot(yaw, -0.30), np.asarray(c, float)
    slab(z, "satin", (0.075, 0.098, 0.004), 0.004, c + V(0, 0.050, 0), R, (0.95, 0.95, 0.95), 0.0006)
    shown(z, 0.070, 0.092, 0.003, c + V(0, 0.050, 0) + R @ V(0, 0, 0.0024), R, CARD, "keys")


# ------------------------------------------------------------------ furniture
def table(name, cx, cz, length, wide=1.10, along="z", high=0.90):
    z = kit.Zone(name)
    F = rot(math.pi / 2) if along == "x" else rot(0)
    c = V(cx, 0, cz)
    size = lambda a, b, d: (a, b, d) if along == "z" else (d, b, a)
    put = lambda x, y, w: c + F @ V(x, y, w)
    g = "z" if along == "z" else "x"
    # Two boards either side of the cable slot, on thick square legs.
    for s in (-1, 1):
        z.box("oak", put(s * (wide / 4 + 0.012), high - 0.045, 0), size(wide / 2 - 0.024, 0.09, length), OAK, grain=g, under=0.6)
    for s in (-1, 1):
        z.box("oak", put(0, high - 0.045, s * (length / 2 - 0.07)), size(0.05, 0.0898, 0.14), OAK, grain=g, under=0.6)
    z.box("plain", put(0, high - 0.05, 0), size(0.05, 0.06, length - 0.28), BLACK, under=0.8)
    for sx in (-1, 1):
        for sz in (-1, 1):
            p = put(sx * (wide / 2 - 0.08), (high - 0.09) / 2, sz * (length / 2 - 0.08))
            z.box("oak", p, (0.14, high - 0.09, 0.14), OAK, grain="y", faces="xXzZ")
            kit.solid(p - V(0.07, (high - 0.09) / 2, 0.07), p + V(0.07, (high - 0.09) / 2, 0.07), "wood")
    for sx in (-1, 1):
        z.box("oak", put(sx * (wide / 2 - 0.08), high - 0.135, 0), size(0.04, 0.09, length - 0.3), shade(OAK, 0.8), grain=g)
    h = V(*size(wide / 2, 0, length / 2))
    kit.solid(c - h + Y * (high - 0.18), c + h + Y * high, "wood")
    return z, put


def tables():
    out = math.pi / 2
    for name, x, zc, length, thing, n in (("phones", -30.25, -12.45, 2.5, phone, 4), ("headphones", -25.95, -12.45, 2.5, headphones, 5),
                                          ("laptops west", -30.25, -17.05, 2.6, laptop, 4), ("phones middle", -28.10, -17.05, 2.6, phone, 5), ("laptops east", -25.95, -17.05, 2.6, laptop, 4)):
        z, put = table(name, x, zc, length)
        k = len(name)
        for s in (-1, 1):
            for i in range(n):
                w = (i - (n - 1) / 2) * (length - 0.40) / (n - 1) * 0.98
                thing(z, put(s * 0.33, 0.90, w), s * out + rng.uniform(-0.05, 0.05), k + i * 5 + (s > 0) * 3)
                if thing is not laptop and i < n - 1 and i % 2 == 0:
                    card(z, put(s * 0.40, 0.90, w + (length - 0.4) / (n - 1) / 2), s * out)
    # The long bar before the picture wall, with stools.
    z, put = table("bar", -30.05, -20.35, 3.9, 1.0, "x", 0.98)
    for i in range(5):
        x = -31.55 + i * 0.75
        (tablet if i % 2 else laptop)(z, (x, 0.98, -20.10), 0, i + 1)
    for i in range(5):
        stool(z, (-31.55 + i * 0.75, FLOOR, -19.52))


def stool(z, c):
    c = np.asarray(c, float)
    z.lathe("satin", [(0.0, 0.625), (0.150, 0.625), (0.165, 0.635), (0.168, 0.65), (0.160, 0.662), (0.10, 0.657), (0.0, 0.655)], c, BLACK, 28)
    for k in range(4):
        a = math.pi / 4 + k * math.pi / 2
        d = V(math.cos(a), 0, math.sin(a))
        z.tube("frame", [c + d * 0.185, c + d * 0.115 + Y * 0.63], 0.011, BLACK, 10)
    z.tube("frame", [c + V(0.157 * math.cos(a), 0.25, 0.157 * math.sin(a)) for a in np.linspace(0, math.tau, 25)], 0.007, BLACK, 8, False)
    kit.solid(c - V(0.15, 0, 0.15), c + V(0.15, 0.66, 0.15), "metal")


# ------------------------------------------------------------------ the room
def panelled(z, a, b, y0, y1, u, v, face, mat="wall"):
    """Pale wall panels with fine joints between two corners of a wall."""
    a, b = np.asarray(a, float), np.asarray(b, float)
    L = np.linalg.norm(b - a)
    d = (b - a) / L
    n = max(1, round(L / u))
    rows = [y0] + [y for y in v if y0 + 0.1 < y < y1 - 0.1] + [y1]
    face = np.asarray(face, float)
    z.quad("plain", [a + Y * y0 + face * 0.004, b + Y * y0 + face * 0.004, b + Y * y1 + face * 0.004, a + Y * y1 + face * 0.004], [(0, 0)] * 4, (0.45, 0.45, 0.44), face)
    for i in range(n):
        for y, w in zip(rows, rows[1:]):
            c = a + d * L * (i + 0.5) / n + Y * (y + w) / 2 + face * 0.013
            size = np.abs(d) * (L / n - 0.006) + Y * (w - y - 0.006) + np.abs(face) * 0.018
            z.box(mat, c, size, shade(PALE, rng.uniform(0.975, 1.015)))


def shell():
    z = kit.Zone("floor")
    uv = lambda q: [(p[0] / 2.4, p[2] / 2.4) for p in q]
    for x0, x1, z0, z1 in ((X0, X1, Z0, Z1), (*SOUTH, Z1, -10.0), (X1, -23.0, *EAST), (BACK[0], BACK[1], -22.99, Z0)):
        q = [V(x0, FLOOR, z0), V(x1, FLOOR, z0), V(x1, FLOOR, z1), V(x0, FLOOR, z1)]
        z.quad("floor", q, uv(q), (1, 1, 1), Y)
    for q, n in (((V(SOUTH[0], 0, -10.0), V(SOUTH[1], 0, -10.0)), V(0, 0, 1)), ((V(-23.0, 0, EAST[0]), V(-23.0, 0, EAST[1])), V(1, 0, 0))):
        z.quad("frame", [q[0] - Y * 0.02, q[1] - Y * 0.02, q[1] + Y * FLOOR, q[0] + Y * FLOOR], [(0, 0)] * 4, STEEL, n)
    z = kit.Zone("walls")
    rows = (1.06, 2.12, 3.18)
    panelled(z, (X0, 0, Z0), (X0, 0, Z1), 0, CEIL, 1.53, rows, (1, 0, 0))
    panelled(z, (X0, 0, Z0), (BACK[0], 0, Z0), 0, CEIL, 1.53, rows, (0, 0, 1))
    panelled(z, (BACK[0], 0, Z0), (BACK[1], 0, Z0), BACK[2], CEIL, 1.25, (3.18,), (0, 0, 1))
    panelled(z, (BACK[1], 0, Z0), (X1, 0, Z0), 0, CEIL, 1.0, rows, (0, 0, 1))
    panelled(z, (X1, 0, Z0), (X1, 0, EAST[0]), 0, CEIL, 1.43, rows, (-1, 0, 0))
    panelled(z, (X1, 0, EAST[1]), (X1, 0, Z1), 0, CEIL, 1.0, rows, (-1, 0, 0))
    panelled(z, (X1, 0, EAST[0]), (X1, 0, EAST[1]), TOP, CEIL, 1.48, (), (-1, 0, 0))
    panelled(z, (X0, 0, Z1), (SOUTH[0], 0, Z1), 0, CEIL, 1.0, rows, (0, 0, -1))
    panelled(z, (SOUTH[1], 0, Z1), (X1, 0, Z1), 0, CEIL, 1.0, rows, (0, 0, -1))
    panelled(z, (SOUTH[0], 0, Z1), (SOUTH[1], 0, Z1), TOP, CEIL, 1.6, (), (0, 0, -1))
    ceiling()
    staff_door()


def staff_door():
    """One shut steel leaf in the thickness of the wall, seen from both sides."""
    z = kit.Zone("staff door")
    mid, grey, dark = (BACK[0] + BACK[1]) / 2, (0.40, 0.43, 0.45), (0.27, 0.29, 0.31)
    for x in BACK[:2]:
        s = 1 if x == BACK[0] else -1
        z.box("frame", (x + s * 0.022, BACK[2] / 2, -22.8), (0.044, BACK[2], 0.44), dark)
    z.box("frame", (mid, BACK[2] - 0.022, -22.8), (BACK[1] - BACK[0] - 0.088, 0.044, 0.44), dark)
    w, h = BACK[1] - BACK[0] - 0.10, BACK[2] - 0.044 - FLOOR - 0.010
    c = V(mid, FLOOR + 0.006 + h / 2, -22.8)
    z.box("satin", c, (w, h, 0.05), grey)
    for s in (-1, 1):  # +1 faces the shop, -1 the passage
        R = rot(0 if s > 0 else math.pi)
        at = lambda x, y, d: c + R @ V(x, y - h / 2, 0.025 + d)
        slab(z, "metal", (w - 0.05, 0.24, 0.002), 0.004, at(0, 0.15, 0.001), R, (0.66, 0.67, 0.68), 0.0005)
        hand = 0.37 * s
        slab(z, "metal", (0.045, 0.19, 0.008), 0.008, at(hand, 1.02, 0.004), R, SILVER)
        z.tube("metal", [at(hand, 1.05, 0.0), at(hand, 1.05, 0.050), at(hand - s * 0.012, 1.05, 0.058), at(hand - s * 0.13, 1.05, 0.058)], 0.0095, SILVER, 12)
        turned(z, "metal", [(0.011, 0), (0.011, 0.006), (0.0, 0.006)], at(hand, 0.965, 0.008), R, (0.55, 0.50, 0.38), 16)
        slab(z, "satin", (0.46, 0.307, 0.003), 0.012, at(0, 1.56, 0.0015), R, (0.95, 0.95, 0.95), 0.0008)
        shown(z, 0.452, 0.299, 0.010, at(0, 1.56, 0.0034), R, NOTICE, "keys")
    for y in (0.25, 1.05, 1.85):
        z.tube("metal", [V(BACK[0] + 0.049, y, -22.77), V(BACK[0] + 0.049, y + 0.10, -22.77)], 0.008, SILVER, 10)
    z.box("satin", (mid - 0.22, BACK[2] - 0.115, -22.745), (0.24, 0.06, 0.055), (0.55, 0.56, 0.57))
    z.tube("metal", [V(mid - 0.14, BACK[2] - 0.08, -22.74), V(mid + 0.12, BACK[2] - 0.075, -22.60), V(mid + 0.02, BACK[2] - 0.05, -22.76)], 0.007, SILVER, 8)
    kit.solid((BACK[0], 0, -22.86), (BACK[1], BACK[2], -22.74), "metal")


def ceiling():
    """Shallow vaults, each rising from its own rectangle to a round light."""
    z = kit.Zone("ceiling")
    nx, nz, R, m, steps = 3, 4, 0.40, 12, 14
    hx, hz = (X1 - X0) / nx / 2, (Z1 - Z0) / nz / 2
    # Points along the rectangle, its corners among them: neighbours share every one.
    e = [2 * k / m - 1 for k in range(m)]
    edge = [(hx, hz * q) for q in e] + [(-hx * q, hz) for q in e] + [(-hx, -hz * q) for q in e] + [(hx * q, -hz) for q in e]
    n = len(edge)
    for i in range(nx):
        for j in range(nz):
            c = V(X0 + (2 * i + 1) * hx, CEIL, Z0 + (2 * j + 1) * hz)
            P, T = [], []
            for s in range(steps + 1):
                t = s / steps
                rise = VAULT * (t * t * (3 - 2 * t) * 0.75 + 0.25 * t * t)
                for a, b in edge:
                    far = math.hypot(a, b)
                    P.append(c + V(a, 0, b) * (1 + (R / far - 1) * t) + Y * rise)
            for s in range(steps):
                for k in range(n):
                    a, b = s * n + k, s * n + (k + 1) % n
                    T += [(a, b, a + n), (b, b + n, a + n)]
            # Smooth over the whole vault, and level where two vaults meet.
            N = [np.zeros(3) for _ in P]
            for a, b, d in T:
                w = np.cross(P[b] - P[a], P[d] - P[a])
                w = -w if w[1] > 0 else w
                for q in (a, b, d):
                    N[q] = N[q] + w
            N = [-Y if q < n else v / np.linalg.norm(v) for q, v in enumerate(N)]
            # Its light is painted on: the lamps at this flat angle would streak it.
            # Brightest round each lamp, softer in the folds and towards the walls.
            for q, (p, v) in enumerate(zip(P, N)):
                t = (q // n) / steps
                wall = min(p[0] - X0, X1 - p[0], p[2] - Z0, Z1 - p[2])
                tone = (0.80 + 0.10 * t * t + 0.06 * (v @ V(0.35, 0, 0.6))) * (0.90 + 0.10 * min(1.0, wall / 0.9))
                P[q] = (p, shade((1.0, 0.988, 0.965), tone))
            z._closed("ceiling", [p for p, _ in P], N, [c for _, c in P], T)
            # A white rim that laps over the plaster, and the lamp set back in it.
            z.lathe("satin", [(R + 0.045, VAULT + 0.004), (R + 0.045, VAULT - 0.026), (R + 0.038, VAULT - 0.032), (R - 0.022, VAULT - 0.032), (R - 0.030, VAULT - 0.024), (R - 0.030, VAULT + 0.012)][::-1], c, (0.93, 0.93, 0.92), 56)
            z.lathe("lamp", [(0.0, VAULT + 0.006), (R - 0.030, VAULT + 0.006)], c, (1, 1, 1), 56)
    kit.solid((X0, CEIL + VAULT + 0.01, Z0), (X1, CEIL + VAULT + 0.12, Z1), "stone")


def displays():
    """The long wall: oak bays with lit shelves and lit pictures in turn."""
    z = kit.Zone("display wall")
    z0, z1, high, deep = -21.6, -11.2, 2.70, 0.40
    n = 4
    w = (z1 - z0) / n
    x = X0 + 0.022
    for i in range(n + 1):
        z.box("oak", (x + deep / 2, high / 2, z0 + i * w), (deep, high, 0.06), OAK, grain="y")
    z.box("oak", (x + deep / 2, high + 0.03, (z0 + z1) / 2), (deep, 0.06, z1 - z0 + 0.06), OAK, grain="z", under=0.8)
    kit.solid((X0, 0, z0 - 0.03), (x + deep, high + 0.06, z1 + 0.03), "wood")
    for i in range(n):
        a, b = z0 + i * w + 0.03, z0 + (i + 1) * w - 0.03
        mid = (a + b) / 2
        z.box("oak", (x + deep / 2, 0.36, mid), (deep - 0.03, 0.72, b - a), OAK, grain="z")
        for k in (1, 2):
            z.box("plain", (x + deep - 0.0135, 0.72 * k / 3 + 0.0, mid), (0.004, 0.006, b - a), (0.2, 0.15, 0.1))
        if i % 2:
            # A lit picture over the drawers.
            z.box("frame", (x + 0.10, 1.71, mid), (0.05, 1.90, b - a - 0.06), BLACK)
            cell = 0 if i == 1 else 1
            q = [V(x + 0.128, 0.79, b - 0.06), V(x + 0.128, 0.79, a + 0.06), V(x + 0.128, 2.63, a + 0.06), V(x + 0.128, 2.63, b - 0.06)]
            u0, u1 = cell * 0.5, cell * 0.5 + 0.5
            z.quad("panels", q, [(u0, 1), (u1, 1), (u1, 0), (u0, 0)], (1, 1, 1), V(1, 0, 0))
            continue
        z.box("oak", (x + 0.02, 1.71, mid), (0.03, 1.98, b - a), shade(OAK, 0.92), grain="z")
        for s in range(4):
            y = 0.72 + s * 0.49
            if s:
                z.box("oak", (x + 0.17, y, mid), (0.30, 0.03, b - a), OAK, grain="z", under=0.8)
            z.box("glow", (x + 0.05, y + (0.475 if s < 3 else 0.48), mid), (0.02, 0.010, b - a - 0.1), (1, 1, 1))
            t = a + 0.13
            while t < b - 0.10:
                kind = (s + i) % 4
                base = y + (0.015 if s else 0.0)
                if kind == 1:
                    headphones(z, (x + 0.20, base, t + 0.03), math.pi / 2, rng.randrange(6))
                    t += 0.30
                    continue
                bw, bh, bd = ((0.095, 0.175, 0.05), (0, 0, 0), (0.20, 0.22, 0.10), (0.12, 0.12, 0.12))[kind]
                tone = rng.choice(((0.94, 0.94, 0.94), (0.94, 0.94, 0.94), (0.12, 0.12, 0.13), BODY[2], BODY[3], BODY[4]))
                for d in range(2):
                    z.box("satin", (x + 0.24 - d * (bd + 0.01), base + bh / 2, t), (bd, bh, bw), tone)
                mark(z, "metal", min(bw, bh) * 0.45, (x + 0.24 + bd / 2 + 0.001, base + bh * 0.55, t), rot(math.pi / 2), (0.55, 0.55, 0.56) if tone[0] > 0.5 else SILVER)
                t += bw + 0.045
    # The picture wall behind the bar.
    z = kit.Zone("picture wall")
    x0, x1, y0, y1 = -32.15, -26.75, 0.85, 3.55
    z.box("frame", ((x0 + x1) / 2, (y0 + y1) / 2, Z0 + 0.06), (x1 - x0 + 0.06, y1 - y0 + 0.06, 0.08), BLACK)
    f = Z0 + 0.103
    z.quad("picture", [V(x0, y0, f), V(x1, y0, f), V(x1, y1, f), V(x0, y1, f)], [(0, 1), (1, 1), (1, 0), (0, 0)], (1, 1, 1), V(0, 0, 1))
    kit.solid((x0 - 0.03, y0 - 0.03, Z0), (x1 + 0.03, y1 + 0.03, Z0 + 0.10), "metal")
    # A lit picture on the east wall.
    a, b = -21.9, -19.0
    z.box("frame", (X1 - 0.05, 1.95, (a + b) / 2), (0.05, 2.0, b - a), BLACK)
    f = X1 - 0.078
    z.quad("panels", [V(f, 0.98, a + 0.03), V(f, 0.98, b - 0.03), V(f, 2.92, b - 0.03), V(f, 2.92, a + 0.03)], [(0.5, 1), (1, 1), (1, 0), (0.5, 0)], (1, 1, 1), V(-1, 0, 0))


def tree(z, c, high, seed):
    """An indoor fig in a round white pot, every leaf a folded blade."""
    r = random.Random(seed)
    c = np.asarray(c, float)
    z.lathe("satin", [(0.0, 0.0), (0.24, 0.0), (0.27, 0.02), (0.31, 0.50), (0.305, 0.52), (0.285, 0.52), (0.28, 0.47)], c, (0.90, 0.90, 0.88), 40)
    # Soil up to just below the rim, under loose stones.
    z.lathe("bark", [(0.286, 0.445), (0.20, 0.455), (0.0, 0.47)], c, (0.13, 0.095, 0.07), 32)
    for _ in range(150):
        a, q, w = r.uniform(0, math.tau), 0.265 * math.sqrt(r.uniform(0.02, 1)), r.uniform(0.018, 0.042)
        tone = shade(r.choice(((0.42, 0.38, 0.33), (0.30, 0.25, 0.20), (0.52, 0.49, 0.44), (0.22, 0.17, 0.13))), r.uniform(0.8, 1.15))
        z.soft("bark", c + V(math.cos(a) * q, 0.452 + w * 0.18, math.sin(a) * q), (w, w * 0.6, w * r.uniform(0.6, 0.95)), w * 0.3, tone, rot(r.uniform(0, math.tau)), 3)
    kit.solid(c - V(0.27, 0, 0.27), c + V(0.27, 0.52, 0.27), "stone")
    kit.solid(c - V(0.035, -0.5, 0.035), c + V(0.035, 1.6, 0.035), "wood")
    tips = []

    def grow(p, d, length, wide, left):
        q = p + d * length
        z.tube("bark", [p, p + d * length * 0.5 + V(r.uniform(-1, 1), 0, r.uniform(-1, 1)) * 0.02, q], [wide, wide * 0.85, wide * 0.7], (0.42, 0.36, 0.29), 7)
        if left <= 1:
            tips.extend((p + d * length * t, d) for t in (0.35, 0.65, 1.0))
        if left:
            for k in range(3):
                a = math.tau * (k / 3 + r.random() * 0.2) + left
                e = d * 0.75 + V(math.cos(a), 0.25, math.sin(a)) * 0.62
                grow(q, e / np.linalg.norm(e), length * r.uniform(0.58, 0.74), wide * 0.6, left - 1)

    grow(c + Y * 0.44, V(0.02, 1, 0.01), high * 0.42, 0.028, 4)
    for p, d in tips:
        for _ in range(17):
            a, tilt = r.uniform(0, math.tau), r.uniform(-0.5, 0.7)
            u = V(math.cos(a) * math.cos(tilt), -math.sin(tilt), math.sin(a) * math.cos(tilt))
            s = np.cross(u, Y)
            s /= np.linalg.norm(s)
            n = np.cross(s, u)
            L = r.uniform(0.075, 0.12)
            o = p + V(r.uniform(-1, 1), r.uniform(-1, 1), r.uniform(-1, 1)) * 0.075
            pts = [o, o + u * L * 0.45 + s * L * 0.26 + n * L * 0.07, o + u * L - n * L * 0.12, o + u * L * 0.45 - s * L * 0.26 + n * L * 0.07, o + u * L * 0.5]
            if not all(X0 + 0.03 < q[0] < X1 - 0.03 and Z0 < q[2] < Z1 - 0.03 for q in pts):
                continue
            g = r.uniform(0.75, 1.15)
            z.mesh("leaf", pts, [n + s * 0.3, n + s * 0.3, n, n - s * 0.3, n], [(0, 0)] * 5, [shade((0.22, 0.42, 0.15), g)] * 5, [(0, 1, 4), (1, 2, 4), (2, 3, 4), (3, 0, 4)])


def front(name, at, face, half):
    """One shop front. `at(s, y, d)` gives a point `s` along the opening from
    its middle, and `d` out from the glass towards the street."""
    z = kit.Zone(name)
    along = np.abs(at(1, 0, 0) - at(0, 0, 0))
    thick = np.abs(face)
    bars = []

    def bar(s0, s1, y0, y1, deep=0.10, solid=True):
        size = along * (s1 - s0) + Y * (y1 - y0) + thick * deep
        c = at((s0 + s1) / 2, (y0 + y1) / 2, 0)
        z.box("frame", c, size, STEEL)
        if solid:
            kit.solid(c - size / 2, c + size / 2, "metal")

    def pane(s0, s1, y0, y1):
        c = at((s0 + s1) / 2, (y0 + y1) / 2, 0)
        turn = 0.0 if along[0] > 0.5 else math.pi / 2
        panes.append({"pos": [round(float(v), 4) for v in c], "rot": [0, round(math.sin(turn / 2), 6), 0, round(math.cos(turn / 2), 6)],
                      "size": [round(s1 - s0, 4), round(y1 - y0, 4), 0.014], "color": 0x5C7074})

    b = 0.055
    for s in (-half + b / 2, half - b / 2):
        bar(s - b / 2, s + b / 2, FLOOR, TOP)
    for s in (-DOOR - b / 2, DOOR + b / 2):
        bar(s - b / 2, s + b / 2, FLOOR, TOP, 0.14)
    bar(-half + b, half - b, TOP - 0.07, TOP - 0.002)
    bar(-half + b, half - b, HEAD, HEAD + 0.07, 0.12)
    for sign in (-1, 1):
        lo, hi = sorted((sign * (DOOR + b), sign * (half - b)))
        mid = (lo + hi) / 2
        bar(lo, hi, FLOOR, 0.13)
        bar(mid - b / 2, mid + b / 2, 0.13, HEAD)
        bar(mid - b / 2, mid + b / 2, HEAD + 0.07, TOP - 0.07)
        for a, c in ((lo, mid - b / 2), (mid + b / 2, hi)):
            pane(a, c, 0.13, HEAD)
            pane(a, c, HEAD + 0.07, TOP - 0.07)
    pane(-DOOR, DOOR, HEAD + 0.07, TOP - 0.07)
    # A steel plate under the brick, and pale lining behind the frame.
    span = along * (2 * half)
    z.box("frame", at(0, TOP + 0.004, 0.09), span + Y * 0.008 + thick * 0.20, STEEL)
    z.box("wall", at(0, TOP - 0.004, -0.125), span + Y * 0.010 + thick * 0.15, PALE)
    for s in (-half, half):
        z.box("wall", at(s - math.copysign(0.006, s), TOP / 2, -0.125), along * 0.012 + Y * TOP + thick * 0.15, PALE)
    # The mark hangs lit in the glass over the way in.
    yaw = math.atan2(face[0], face[2])
    mark(z, "glow", 0.82, at(0, HEAD + 0.55, -0.12), rot(yaw), (1, 1, 1), 0.05)
    for s in (-0.2, 0.2):
        z.tube("metal", [at(s, HEAD + 0.75, -0.12), at(s, TOP, -0.12)], 0.002, SILVER, 6)
    gate(z, at(0, 0, -0.80), yaw)
    z.box("plain", at(0, FLOOR + 0.006, -1.75), along * 2.2 + Y * 0.012 + thick * 1.1, (0.16, 0.16, 0.17))


def gate(z, c, yaw, wide=2.24):
    """Two anti-theft posts: a brushed loop round a pale panel, on a foot."""
    F = rot(yaw)
    c = np.asarray(c, float)
    for s in (-1, 1):
        at = c + F @ V(s * wide / 2, 0, 0)
        S = F @ rot(math.pi / 2)
        z.box("satin", at + Y * (FLOOR + 0.03), np.abs(F @ V(0.09, 0, 0.46)) + Y * 0.06, (0.88, 0.88, 0.88))
        loop, _ = outline(0.38, 1.46, 0.12, 6)
        z.tube("metal", [at + S @ V(x, y + 0.82, 0) for x, y in loop + loop[:1]], 0.016, SILVER, 10, False)
        slab(z, "satin", (0.33, 1.40, 0.012), 0.10, at + Y * 0.82, S, (0.90, 0.92, 0.93), 0.003)
        for t in (-1, 1):
            mark(z, "metal", 0.12, at + Y * 1.28 + S @ V(0, 0, t * 0.0068), S if t > 0 else S @ rot(math.pi), (0.5, 0.5, 0.52))
        half = np.abs(F @ V(0.02, 0, 0.21))
        kit.solid(at - half + Y * FLOOR, at + half + Y * 1.56, "metal")
    gates.append({"pos": [round(float(c[0]), 4), 0.0, round(float(c[2]), 4)], "yaw": round(yaw, 6), "width": wide})


def blade(z, root, out):
    """A black hanging sign with the lit mark on both sides."""
    root, out = np.asarray(root, float), np.asarray(out, float)
    c = root + out * 0.42 - Y * 0.42
    z.tube("frame", [root, root + out * 0.74], 0.014, STEEL, 10)
    z.box("frame", root + out * 0.006, np.abs(out) * 0.012 + (V(1, 1, 1) - np.abs(out)) * V(0.10, 0.16, 0.10), STEEL)
    for t in (0.18, 0.66):
        z.tube("frame", [root + out * t, root + out * t - Y * 0.10], 0.005, STEEL, 8)
    side = np.cross(out, Y)
    z.box("frame", c, np.abs(out) * 0.56 + Y * 0.64 + np.abs(side) * 0.05, BLACK)
    for s in (-1, 1):
        n = side * s
        mark(z, "glow", 0.42, c + n * 0.0265, rot(math.atan2(n[0], n[2])), (1, 1, 1))


# ------------------------------------------------------------------ pictures
def ribbons(w, h, seed, dark=True, n=9):
    """Smooth folds of colour, as on a launch poster."""
    r = np.random.default_rng(seed)
    x, y = np.meshgrid(np.linspace(0, w / h, w), np.linspace(0, 1, h))
    img = np.full((h, w, 3), 0.03 if dark else 0.96)
    hue = r.random()
    for k in range(n):
        t = k / n
        mid = 0.12 + 0.8 * t + 0.16 * np.sin(1.7 * x + 3 * t + r.random() * 0.5 + seed) + 0.07 * np.sin(4.1 * x + 7 * t)
        wide = 0.10 + 0.06 * np.sin(2.3 * x + 5 * t + seed)
        d = (y - mid) / wide
        fold = np.clip(1 - np.abs(d), 0, 1)
        tone = np.array([0.5 + 0.5 * math.cos(math.tau * (hue + 0.55 * t + o)) for o in (0.0, 0.33, 0.67)]) * 0.9 + 0.08
        lit = (0.35 + 0.75 * np.clip(0.5 - 0.5 * d, 0, 1) ** 1.6)[..., None]
        a = np.clip(fold * 9, 0, 1)[..., None]
        img = img * (1 - a) + np.clip(tone * lit, 0, 1) * a
    return Image.fromarray((np.clip(img, 0, 1) * 255).astype("u1"))


def draw_mark(d, cx, cy, size, fill):
    for strip in mark_shapes():
        ring = [p for p, _ in strip] + [q for _, q in reversed(strip)]
        d.polygon([(cx + x * size, cy - y * size) for x, y in ring], fill=fill)


def screens(font):
    img = Image.new("RGB", (2048, 2048), (20, 20, 22))
    F = lambda s: ImageFont.truetype(font, s)
    for k, (x0, y0, x1, y1) in enumerate(PHONES):
        w, h = x1 - x0, y1 - y0
        s = ribbons(w * 2, h * 2, 20 + k, k % 3 != 1, 7)
        d = ImageDraw.Draw(s)
        ink = (255, 255, 255) if k % 3 != 1 else (25, 25, 30)
        d.rounded_rectangle((w - 62, 18, w + 62, 50), 16, fill=(0, 0, 0))
        if k % 2:
            d.text((w, 180), "10:28", font=F(132), fill=ink, anchor="mm")
            d.text((w, 92), "Thursday 31 December", font=F(28), fill=ink, anchor="mm")
        else:
            for i in range(16):
                cx, cy = 74 + i % 4 * 108, 150 + i // 4 * 132
                tone = tuple(int(255 * (0.5 + 0.45 * math.cos(math.tau * (i * 0.17 + o)))) for o in (0, 0.33, 0.67))
                d.rounded_rectangle((cx - 38, cy - 38, cx + 38, cy + 38), 19, fill=tone)
                d.ellipse((cx - 16, cy - 16, cx + 16, cy + 16), outline=(255, 255, 255), width=5)
            d.rounded_rectangle((26, 880, 2 * w - 26, 1000), 40, fill=(235, 235, 240))
            for i in range(4):
                cx = 82 + i * 103
                d.rounded_rectangle((cx - 38, 902, cx + 38, 978), 19, fill=((60, 190, 90), (40, 120, 240), (240, 170, 40), (210, 60, 80))[i])
        img.paste(s.resize((w, h), Image.LANCZOS), (x0, y0))
    for k, (x0, y0, x1, y1) in enumerate(LAPTOPS):
        s = ribbons(1024, 640, 50 + k, k % 2 == 0, 8)
        d = ImageDraw.Draw(s)
        d.rectangle((0, 0, 1024, 26), fill=(240, 240, 242))
        d.text((44, 13), "Plum   File   Edit   View   Window", font=F(16), fill=(20, 20, 20), anchor="lm")
        if k % 2:
            d.rounded_rectangle((150, 90, 780, 500), 14, fill=(250, 250, 250))
            d.rounded_rectangle((150, 90, 780, 128), 14, fill=(225, 225, 228))
            for i, c in enumerate(((240, 95, 90), (240, 190, 70), (90, 200, 90))):
                d.ellipse((168 + i * 24, 101, 184 + i * 24, 117), fill=c)
            d.text((190, 170), "Winter plans", font=F(36), fill=(20, 20, 20), anchor="lm")
            for i in range(9):
                d.rectangle((190, 210 + i * 28, 190 + 300 + (i * 97) % 230, 220 + i * 28), fill=(170, 172, 178))
        d.rounded_rectangle((262, 566, 762, 628), 18, fill=(232, 232, 238))
        for i in range(9):
            tone = tuple(int(255 * (0.5 + 0.45 * math.cos(math.tau * (i * 0.13 + 0.1 + o)))) for o in (0, 0.33, 0.67))
            d.rounded_rectangle((280 + i * 53, 576, 322 + i * 53, 618), 11, fill=tone)
        img.paste(s.resize((512, 320), Image.LANCZOS), (x0, y0))
    # The keyboard.
    d = ImageDraw.Draw(img)
    d.rectangle(KEYS, fill=(46, 47, 50))
    rows = ["~1234567890-=<", ">QWERTYUIOP[]|", "^ASDFGHJKL;'  ", "  ZXCVBNM,./  "]
    d.rectangle((0, 1024, 1024, 1536), fill=(60, 61, 64))
    for r in range(6):
        y = 1034 + r * 83
        if r == 5:
            edges = [8, 82, 156, 230, 318, 690, 778, 852, 926, 1016]
        else:
            edges = [8 + round(i * 1008 / 14) for i in range(15)]
        for i, (a, b) in enumerate(zip(edges, edges[1:])):
            d.rounded_rectangle((a + 4, y + 4, b - 4, y + 77), 9, fill=(17, 17, 19))
            if 1 <= r <= 4:
                d.text(((a + b) / 2, y + 40), rows[r - 1][i], font=F(28), fill=(210, 210, 214), anchor="mm")
    d.rectangle(CARD, fill=(252, 252, 252))
    draw_mark(d, 1152, 1088, 66, (30, 30, 34))
    d.text((1152, 1156), "Plum 9", font=F(40), fill=(20, 20, 22), anchor="mm")
    for i in range(4):
        d.rectangle((1062, 1196 + i * 18, 1242 - i * 22 % 60, 1201 + i * 18), fill=(150, 150, 156))
    x0, y0, x1, y1 = NOTICE
    d.rectangle(NOTICE, fill=(250, 250, 248))
    d.rounded_rectangle((x0 + 12, y0 + 12, x1 - 12, y1 - 12), 26, outline=(176, 24, 28), width=10)
    d.rounded_rectangle((x0 + 34, y0 + 34, x1 - 34, y0 + 196), 14, fill=(176, 24, 28))
    for y, text, tone in ((y0 + 117, "AUTHORIZED", (255, 255, 255)), (y0 + 276, "PERSONNEL", (24, 24, 26)), (y0 + 402, "ONLY", (24, 24, 26))):
        size = 130
        while F(size).getlength(text) > 640:
            size -= 2
        d.text(((x0 + x1) / 2, y), text, font=F(size), fill=tone, anchor="mm", stroke_width=4, stroke_fill=tone)
    d.text((1152, 1306), "From 899", font=F(30), fill=(20, 20, 22), anchor="mm")
    return img


def picture(font):
    img = ribbons(2048, 1024, 5, True, 13)
    d = ImageDraw.Draw(img)
    draw_mark(d, 330, 170, 150, (255, 255, 255))
    d.text((330, 300), "Plum 9", font=ImageFont.truetype(font, 92), fill=(255, 255, 255), anchor="mm")
    d.text((330, 378), "Ripe for anything.", font=ImageFont.truetype(font, 44), fill=(225, 225, 232), anchor="mm")
    return img


def panels(font, sheet):
    """Two lit pictures: a line of phones, and headphones by colour."""
    img = Image.new("RGB", (2048, 1024), (247, 247, 248))
    d = ImageDraw.Draw(img)
    F = lambda s: ImageFont.truetype(font, s)
    for i in range(8):
        cx, cy = 150 + i % 4 * 242, 330 + i // 4 * 420
        body = Image.new("RGBA", (420, 420), (0, 0, 0, 0))
        b = ImageDraw.Draw(body)
        b.rounded_rectangle((126, 30, 294, 390), 28, fill=tuple(int(255 * v) for v in BODY[i % 6]) + (255,))
        b.rounded_rectangle((131, 35, 289, 385), 24, fill=(8, 8, 10, 255))
        s = sheet.crop(PHONES[i]).resize((150, 342), Image.LANCZOS)
        m = Image.new("L", s.size, 0)
        ImageDraw.Draw(m).rounded_rectangle((0, 0, 149, 341), 20, fill=255)
        body.paste(s, (135, 39), m)
        body = body.rotate(-9 if i // 4 else 9, Image.BICUBIC)
        sh = Image.new("RGBA", body.size, (120, 120, 130, 0))
        sh.putalpha(body.getchannel("A").filter(ImageFilter.GaussianBlur(14)).point(lambda v: v // 3))
        img.paste(sh, (cx - 200, cy - 190), sh)
        img.paste(body, (cx - 210, cy - 210), body)
    d.text((512, 74), "Every colour. One Plum.", font=F(52), fill=(24, 24, 28), anchor="mm")
    d.text((1536, 74), "Hear the quiet.", font=F(52), fill=(24, 24, 28), anchor="mm")
    big = Image.new("RGB", (2048, 1800), (247, 247, 248))
    b = ImageDraw.Draw(big)
    for i in range(6):
        cx, cy = 350 + i % 3 * 670, 480 + i // 3 * 860
        tone = tuple(int(255 * v) for v in CANS[i])
        dark = tuple(int(v * 0.6) for v in tone)
        b.arc((cx - 210, cy - 280, cx + 210, cy + 190), 180, 360, fill=tone, width=46)
        b.arc((cx - 180, cy - 246, cx + 180, cy + 160), 208, 332, fill=dark, width=26)
        for s in (-1, 1):
            b.line((cx + s * 188, cy - 60, cx + s * 188, cy + 60), fill=(170, 172, 178), width=18)
            b.rounded_rectangle((cx + s * 165 - 52, cy + 0, cx + s * 165 + 52, cy + 250), 52, fill=dark)
            b.rounded_rectangle((cx + s * 212 - 42, cy + 8, cx + s * 212 + 42, cy + 242), 42, fill=tone)
    img.paste(big.resize((1000, 880), Image.LANCZOS), (1036, 130))
    return img


def terrazzo(n=1024):
    """Pale polished tiles, 1.2 m wide, with fine chips and hairline joints."""
    r = np.random.default_rng(4)
    base = 0.80 + 0.03 * (kit.noise(n, n, 6, 6, 1) - 0.5) + 0.02 * (r.random((n, n)) - 0.5)
    chips = kit.noise(n, n, 190, 190, 2) * kit.noise(n, n, 97, 97, 3)
    base = base - 0.10 * np.clip(chips - 0.52, 0, 1) / 0.48 + 0.05 * np.clip(0.06 - chips, 0, 1) / 0.06
    half = n // 2
    for i in range(2):
        for j in range(2):
            base[i * half:(i + 1) * half, j * half:(j + 1) * half] *= (0.99, 1.01, 1.005, 0.985)[2 * i + j]
    for k in (0, half):
        base[k:k + 2] *= 0.80
        base[:, k:k + 2] *= 0.80
    return Image.fromarray((np.clip(base[..., None] * np.array([1.0, 0.995, 0.98]), 0, 1) * 255).astype("u1"))


def main():
    font = sys.argv[1]
    shell()
    displays()
    tables()
    z = kit.Zone("trees")
    tree(z, (-24.30, FLOOR, -18.95), 2.2, 3)
    tree(z, (-31.80, FLOOR, -11.20), 2.2, 8)
    mid = (SOUTH[0] + SOUTH[1]) / 2
    front("front to Main Street", lambda s, y, d: V(mid + s, y, -10.2 + d), V(0, 0, 1), (SOUTH[1] - SOUTH[0]) / 2)
    half = (EAST[1] - EAST[0]) / 2
    cz = (EAST[0] + EAST[1]) / 2
    front("front to the alley", lambda s, y, d: V(-23.2 + d, y, cz + s), V(1, 0, 0), half)
    z = kit.Zone("signs")
    blade(z, (-32.3, 3.45, -10.0), (0, 0, 1))
    blade(z, (-23.0, 3.45, -10.45), (1, 0, 0))
    sheet = screens(font)
    small = kit.oak(1024, 31).point(lambda v: min(255, int(v * 1.12)))
    kit.write({"oak": kit.jpeg(small, 90), "floor": kit.jpeg(terrazzo(), 90), "screens": kit.jpeg(sheet, 90), "picture": kit.jpeg(picture(font), 90), "panels": kit.jpeg(panels(font, sheet), 90)},
              "scripts/make-embassy-plum-store.py")
    if "--parts" in sys.argv:
        fix = lambda o: {k: ([float(v) for v in w] if isinstance(w, list) else w) for k, w in o.items()}
        Path(sys.argv[sys.argv.index("--parts") + 1]).write_text(json.dumps({"solids": [fix(s) for s in kit.solids], "windows": panes, "gates": gates}))


if __name__ == "__main__":
    main()
