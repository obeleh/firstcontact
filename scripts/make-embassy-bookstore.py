#!/usr/bin/env python3
"""Fits out Folio, the Embassy's bookstore: assets/embassy-folio.glb.

    pip install numpy pillow
    python3 scripts/make-embassy-bookstore.py [SANS.ttf SERIF.ttf SLAB.ttf] [--solids FILE]

Run it from the repository root. The bundled shop used Inter, Playfair Display
SC Bold and Alfa Slab One (all SIL Open Font License); without fonts the
lettering is taken from the current model. The model stands at
(21, 0, 17) before Main Street's moves; coordinates here are metres from the
shop's own corner frame: x east, y up, z south, as the map had them with the
shop front at z 9. The 24 covers are read from the current model and kept; the
25th, "Recon", is painted by recon_cover.py.
`--solids` writes the collision boxes in the same frame. Every book leans back
against something, and `check()` stops the build when a book, a board or a
leaf runs into another.
"""

import io
import json
import math
import random
import struct
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

import recon_cover

OUT = Path(__file__).resolve().parents[1] / "assets" / "embassy-folio.glb"
ORIGIN = np.array([21.0, 0.0, 17.0])
X0, X1, Z0, Z1 = 12.2, 29.8, 9.2, 24.8
CENTRE = (21.5, 15.2)  # straight in from the door
SLATS, FLOOR = 3.30, 0.016
DUNE, RECON = 14, 24  # Recon has a picture of its own
rng = random.Random(451)
solids = []
taken = []  # (kind, centre, axes, half size) of everything a book or leaf could hit
later = []  # plants grow last, into the room that is left
fixed = []  # `taken` as arrays, once plants start to grow
Y = np.array([0.0, 1.0, 0.0])
OAK, INK, WHITE = (0.95, 0.93, 0.90), (0.055, 0.056, 0.06), (1, 1, 1)
PAGES = (0.93, 0.90, 0.82)


def lin(c):
    return tuple(v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in c)


def shade(c, k):
    return tuple(min(1.0, v * k) for v in c)


def V(*p):
    return np.array(p, float)


def rot(yaw=0.0, pitch=0.0, roll=0.0):
    """Yaw turns -z towards -x; pitch leans the top back; roll tips sideways."""
    c, s = math.cos(yaw), math.sin(yaw)
    a = np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]])
    c, s = math.cos(pitch), math.sin(pitch)
    b = np.array([[1, 0, 0], [0, c, -s], [0, s, c]])
    c, s = math.cos(roll), math.sin(roll)
    return a @ b @ np.array([[c, -s, 0], [s, c, 0], [0, 0, 1]])


def solid(lo, hi, name="wood", yaw=0.0):
    solids.append({"pos": [round((a + b) / 2, 4) for a, b in zip(lo, hi)], "size": [round(b - a, 4) for a, b in zip(lo, hi)],
                   "rot": [0, round(math.sin(yaw / 2), 6), 0, round(math.cos(yaw / 2), 6)], "name": name})


def take(kind, c, size, R=None):
    taken.append((kind, np.asarray(c, float), np.eye(3) if R is None else R, np.asarray(size, float) / 2))


def overlap(a, b):
    """How deep two turned boxes run into each other; 0 or less when apart."""
    _, ca, ra, ha = a
    _, cb, rb, hb = b
    t = cb - ca
    if np.linalg.norm(t) > np.linalg.norm(ha) + np.linalg.norm(hb):
        return -1.0
    axes = [*ra.T, *rb.T]
    for u in ra.T:
        for v in rb.T:
            w = np.cross(u, v)
            if np.linalg.norm(w) > 1e-4:
                axes.append(w / np.linalg.norm(w))
    return min(np.abs(ra.T @ n) @ ha + np.abs(rb.T @ n) @ hb - abs(t @ n) for n in axes)


def check():
    """No book may stand in a board, a sign or another book."""
    bad = 0
    centres = np.array([t[1] for t in taken])
    reach = np.array([np.abs(t[2]) @ t[3] for t in taken])
    for i, a in enumerate(taken):
        near = (np.abs(centres[i + 1:] - centres[i]) < reach[i + 1:] + reach[i] - 0.001).all(1)
        for j in np.flatnonzero(near) + i + 1:
            b = taken[j]
            if "book" not in (a[0], b[0]):
                continue
            deep = overlap(a, b)
            if deep > 0.0015:
                bad += 1
                if bad <= 20:
                    print(f"{a[0]} at {a[1].round(3)} runs {deep * 1000:.1f} mm into {b[0]} at {b[1].round(3)}")
    print(sum(t[0] == "book" for t in taken), "books and piles,", bad, "clashes")
    assert not bad, "books run into something"


class Zone:
    """Part of the shop, culled on its own; one primitive per material."""

    all = []

    def __init__(self, name):
        self.name, self.parts = name, {}
        Zone.all.append(self)

    def mesh(self, mat, pts, nrm, uv, col, tris):
        p = self.parts.setdefault(mat, ([], [], [], [], []))
        base = len(p[0])
        p[0].extend(np.asarray(pts, float) - ORIGIN)
        p[1].extend(nrm)
        p[2].extend(uv)
        p[3].extend(lin(c) for c in col)
        p[4].extend(base + i for t in tris for i in t)

    def quad(self, mat, pts, uv, col, out=None):
        """Four corners round a face; `col` is one colour or four."""
        pts = [np.asarray(p, float) for p in pts]
        n = np.cross(pts[1] - pts[0], pts[2] - pts[0])
        n = n / (np.linalg.norm(n) or 1)
        order = (0, 1, 2, 3)
        if out is not None and n @ np.asarray(out) < 0:
            order, n = (3, 2, 1, 0), -n
        col = col if isinstance(col[0], (tuple, list)) else [col] * 4
        self.mesh(mat, [pts[i] for i in order], [n] * 4, [uv[i] for i in order], [col[i] for i in order], [(0, 1, 2), (0, 2, 3)])

    def box(self, mat, c, size, col=WHITE, R=None, grain="x", faces="xXyYzZ", under=1.0, scale=1.0):
        """A box whose texture's grain runs along one of its axes."""
        c, h = np.asarray(c, float), np.asarray(size, float) / 2
        R = np.eye(3) if R is None else R
        take("board", c, size, R)
        g = "xyz".index(grain)
        shift = (rng.random(), rng.random())
        for f in faces:
            k = "xyz".index(f.lower())
            s = 1 if f.isupper() else -1
            a, b = [i for i in range(3) if i != k]
            pts, uv = [], []
            for sa, sb in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
                p = np.zeros(3)
                p[k], p[a], p[b] = s * h[k], sa * h[a], sb * h[b]
                pts.append(c + R @ p)
                along, over = (p[a], p[b]) if g == a else (p[b], p[a])
                uv.append((over * scale + shift[0], along * scale + shift[1]))
            n = np.zeros(3)
            n[k] = s
            self.quad(mat, pts, uv, shade(col, under if f == "y" else 1.0), R @ n)

    def tube(self, mat, path, r, col, sides=8, caps=True):
        path = [np.asarray(p, float) for p in path]
        rings, side = [], None
        for i, p in enumerate(path):
            t = path[min(i + 1, len(path) - 1)] - path[max(i - 1, 0)]
            t = t / np.linalg.norm(t)
            if side is None:
                side = np.cross(t, Y if abs(t[1]) < 0.9 else V(1, 0, 0))
            side = side - t * (side @ t)
            side /= np.linalg.norm(side)
            up = np.cross(t, side)
            q = r[i] if isinstance(r, (list, tuple)) else r
            dirs = [side * math.cos(a) + up * math.sin(a) for a in (math.tau * k / sides for k in range(sides))]
            rings.append(([p + d * q for d in dirs], dirs, t))
        pts = [q for ring in rings for q in ring[0]]
        nrm = [q for ring in rings for q in ring[1]]
        tris = []
        for i in range(len(path) - 1):
            for k in range(sides):
                a, b = i * sides + k, i * sides + (k + 1) % sides
                tris += [(a, b, b + sides), (a, b + sides, a + sides)]
        self._closed(mat, pts, nrm, col, tris)
        if caps:
            for ring, s in ((rings[0], -1), (rings[-1], 1)):
                n = ring[2] * s
                self._closed(mat, ring[0], [n] * sides, col, [(0, k, k + 1) for k in range(1, sides - 1)])

    def _closed(self, mat, pts, nrm, col, tris):
        fixed = []
        for a, b, c in tris:
            n = np.cross(pts[b] - pts[a], pts[c] - pts[a])
            fixed.append((a, b, c) if n @ (nrm[a] + nrm[b] + nrm[c]) >= 0 else (a, c, b))
        self.mesh(mat, pts, nrm, [(p[0] + p[2], p[1]) for p in pts], col if isinstance(col, list) else [col] * len(pts), fixed)

    def lathe(self, mat, prof, c, col, sides=32, a0=0.0, a1=math.tau, grain=1.0):
        """Turns (radius, y) points; the profile keeps its outside on the right."""
        n, c = len(prof), np.asarray(c, float)
        full = abs(a1 - a0 - math.tau) < 1e-6
        for i in range(n - 1):
            (r0, y0), (r1, y1) = prof[i], prof[i + 1]
            L = math.hypot(r1 - r0, y1 - y0)
            if L < 1e-6:
                continue
            nr, ny = (y1 - y0) / L, -(r1 - r0) / L
            pts, nrm, uv = [], [], []
            for k in range(sides + 1):
                a = a0 + (a1 - a0) * k / sides
                d = V(math.sin(a), 0, -math.cos(a))
                pts += [c + d * r0 + Y * y0, c + d * r1 + Y * y1]
                nrm += [d * nr + Y * ny] * 2
                w = max(r0, r1) * a * grain
                uv += [(y0 if abs(nr) > 0.5 else r0, w), (y1 if abs(nr) > 0.5 else r1, w)]
            tris = [t for k in range(sides) for t in ((2 * k, 2 * k + 1, 2 * k + 3), (2 * k, 2 * k + 3, 2 * k + 2))]
            fixed = []
            for t in tris:
                m = np.cross(pts[t[1]] - pts[t[0]], pts[t[2]] - pts[t[0]])
                if np.linalg.norm(m) > 1e-9:
                    fixed.append(t if m @ nrm[t[0]] >= 0 else (t[0], t[2], t[1]))
            self.mesh(mat, pts, nrm, uv, [col] * len(pts), fixed)
        return full

    def soft(self, mat, c, size, r, col, R=None, n=5, bend=None):
        """A box with generously rounded edges: cushions and carved stone."""
        c, h = np.asarray(c, float), np.asarray(size, float) / 2
        R = np.eye(3) if R is None else R
        r = min(r, *h)
        steps = [-1 + 2 * i / n for i in range(n + 1)]
        for k in range(3):
            a, b = (k + 1) % 3, (k + 2) % 3
            for s in (-1, 1):
                pts, nrm = [], []
                for u in steps:
                    for v in steps:
                        q = np.zeros(3)
                        q[k], q[a], q[b] = s * h[k], math.copysign(abs(u) ** 0.6, u) * h[a], math.copysign(abs(v) ** 0.6, v) * h[b]
                        inner = np.clip(q, -(h - r), h - r)
                        d = q - inner
                        d = d / (np.linalg.norm(d) or 1)
                        p = inner + d * r
                        if bend:
                            p = bend(p)
                        pts.append(c + R @ p)
                        nrm.append(R @ d)
                m = n + 1
                tris = [t for i in range(n) for j in range(n) for t in ((i * m + j, (i + 1) * m + j, (i + 1) * m + j + 1), (i * m + j, (i + 1) * m + j + 1, i * m + j + 1))]
                self._closed(mat, pts, nrm, col, tris)


# ------------------------------------------------------------------ pictures
def noise(w, h, fx, fy, seed):
    """Tileable smooth noise, 0 to 1."""
    r = np.random.default_rng(seed)
    g = r.random((fy, fx))
    x, y = np.meshgrid(np.arange(w) * fx / w, np.arange(h) * fy / h)
    i, j = x.astype(int), y.astype(int)
    u, v = x - i, y - j
    u, v = u * u * (3 - 2 * u), v * v * (3 - 2 * v)
    at = lambda a, b: g[b % fy, a % fx]
    return (at(i, j) * (1 - u) + at(i + 1, j) * u) * (1 - v) + (at(i, j + 1) * (1 - u) + at(i + 1, j + 1) * u) * v


def oak(size, seed, planks=0):
    """Pale lacquered oak with straight grain down the picture, 1 m or 2.4 m."""
    r = np.random.default_rng(seed)
    f = 2 if planks else 1
    fine = noise(size, size, 170 * f, 6 * f, seed) * 0.6 + noise(size, size, 60 * f, 3 * f, seed + 1) * 0.4
    broad = noise(size, size, 9 * f, 2, seed + 2)
    ray = noise(size, size, 250, 40 * f, seed + 3)
    t = 0.55 * fine + 0.30 * broad + 0.15 * ray
    a, b = np.array([0.80, 0.63, 0.44]), np.array([0.62, 0.45, 0.28])
    img = a + (b - a) * np.clip((t - 0.25) * 1.5, 0, 1)[..., None]
    if planks:
        w = size // planks
        for k in range(planks):
            cut = int(r.integers(0, size))
            for m in range(2):
                rows = (np.arange(size // 2) + cut + m * size // 2) % size
                block = np.ix_(rows, range(k * w, (k + 1) * w))
                img[block] = np.roll(img[block], int(r.integers(0, size)), 0) * (0.86 + 0.22 * r.random())
                img[rows[:2], k * w:(k + 1) * w] *= 0.45
            img[:, k * w:k * w + 2] *= 0.5
    return Image.fromarray((np.clip(img, 0, 1) * 255).astype(np.uint8))


FIRST = "The Quiet|A Brief|Northern|Paper|The Last|Slow|Hidden|Seven|After the|Bright|The Glass|City of|Small|Salt &|Open|The Long|Blue|How to|Beyond|Wild|Common|Winter|The Art of|Modern".split("|")
LAST = "Harbour|Orchard|Signal|Kitchen|Winter|Machines|Garden|Islands|Atlas|Letters|Summer|Rooms|Bridge|Silence|Weather|Gravity|Stories|Bread|Horizon|Cities|Light|Swim|Forest|Tomorrow".split("|")
NAMES = "M. Verhoeven|J. Okafor|L. Brandt|S. Marino|T. Lindqvist|A. Castell|R. Hale|N. Fujii|E. Novak|C. Duarte|P. Whitlock|I. Rahal".split("|")
COLOURS = ["F4F1EA", "E94F37", "F6C445", "1F6F8B", "20395B", "F2A7A0", "2E8B6F", "FFFFFF", "16181D", "F07F2E", "7FB7D6", "D9D2C3", "B4305A", "88B04B", "5B4B9A", "F9E3B4"]


def spines(sans, serif, slab):
    """64 bright paperback and hardback spines, 32 by 2."""
    img = Image.new("RGB", (2048, 1024))
    r = random.Random(7)
    for k in range(64):
        rgb = tuple(int(COLOURS[k % 16][i:i + 2], 16) for i in (0, 2, 4))
        light = sum(rgb) > 400
        ink = (24, 26, 32) if light else (250, 246, 236)
        accent = tuple(int(COLOURS[(k * 5 + 3) % 16][i:i + 2], 16) for i in (0, 2, 4))
        cell = Image.new("RGB", (512, 64), rgb)
        d = ImageDraw.Draw(cell)
        style = r.randrange(5)
        if style == 0:
            d.rectangle((0, 0, 70, 64), fill=accent)
        elif style == 1:
            d.rectangle((430, 0, 512, 64), fill=accent)
        elif style == 2:
            d.rectangle((0, 0, 14, 64), fill=accent)
            d.rectangle((498, 0, 512, 64), fill=accent)
        elif style == 3:
            d.ellipse((462, 18, 490, 46), fill=accent)
        face = (sans, serif, slab, sans)[r.randrange(4)]
        title = f"{FIRST[r.randrange(24)]} {LAST[(k * 7 + 5) % 24]}"
        title = title.upper() if r.random() < 0.5 else title
        size = 38
        while ImageFont.truetype(face, size).getlength(title) > 262:
            size -= 1
        d.text((84, 32), title, font=ImageFont.truetype(face, size), fill=ink, anchor="lm")
        d.text((424, 32), NAMES[r.randrange(12)], font=ImageFont.truetype(sans, 14), fill=ink, anchor="rm")
        img.paste(cell.rotate(-90, expand=True), (k % 32 * 64, k // 32 * 512))
    return img


LABELS = ["FICTION", "CRIME", "FANTASY", "SCI-FI", "HISTORY", "BIOGRAPHY", "TRAVEL", "NATURE", "SCIENCE", "ART", "DESIGN", "COOKING", "CHILDREN", "COMICS",
          "POETRY", "BUSINESS", "PHOTOGRAPHY", "LANGUAGES", "MUSIC", "SPORT", "NEW IN", "BESTSELLERS", "READING CORNER", "PAY HERE"]


def signs(sans):
    img = Image.new("RGB", (1024, 1024), (24, 25, 27))
    d = ImageDraw.Draw(img)
    for i, text in enumerate(LABELS):
        d.text((i % 2 * 512 + 256, i // 2 * 56 + 28), " ".join(text) if len(text) < 9 else text, font=ImageFont.truetype(sans, 34), fill=(244, 238, 226), anchor="mm")
    d.text((512, 762), "F O L I O", font=ImageFont.truetype(sans, 118), fill=(250, 244, 232), anchor="mm")
    d.text((512, 860), "BOOKS  ·  COFFEE  ·  EVENTS", font=ImageFont.truetype(sans, 38), fill=(226, 196, 150), anchor="mm")
    d.text((512, 966), "BOOK OF THE MONTH", font=ImageFont.truetype(sans, 64), fill=(250, 244, 232), anchor="mm")
    return img


def label_uv(text):
    i = LABELS.index(text)
    return (i % 2 / 2, i // 2 * 56 / 1024, (i % 2 + 1) / 2, (i // 2 + 1) * 56 / 1024)


BRAND, MONTH = (0, 690 / 1024, 1, 895 / 1024), (0.1, 920 / 1024, 0.9, 1012 / 1024)


def rect(uv):
    """Corners of a picture as bottom left, bottom right, top right, top left."""
    u0, v0, u1, v1 = uv
    return [(u0, v1), (u1, v1), (u1, v0), (u0, v0)]


# --------------------------------------------------------------------- books
def cover_uv(i):
    if i == RECON:
        return (0.0, 0.0, 1.0, 1.0)
    return ((i % 6) / 6 + 0.004, (i // 6) / 4 + 0.004, (i % 6 + 1) / 6 - 0.004, (i // 6 + 1) / 4 - 0.004)


BACKS = [(0.80, 0.30, 0.20), (0.28, 0.27, 0.55), (0.92, 0.89, 0.80), (0.05, 0.05, 0.06), (0.10, 0.25, 0.17), (0.16, 0.36, 0.52), (0.24, 0.15, 0.36), (0.13, 0.27, 0.62),
         (0.65, 0.13, 0.12), (0.06, 0.45, 0.46), (0.95, 0.76, 0.12), (0.07, 0.07, 0.08), (0.90, 0.87, 0.78), (0.06, 0.24, 0.24), (0.80, 0.40, 0.14), (0.72, 0.66, 0.58),
         (0.70, 0.18, 0.14), (0.08, 0.11, 0.28), (0.78, 0.15, 0.12), (0.30, 0.42, 0.40), (0.09, 0.09, 0.10), (0.84, 0.22, 0.13), (0.08, 0.24, 0.17), (0.22, 0.42, 0.72),
         (0.075, 0.068, 0.055)]


def footprint(copies, lean, thick=0.024):
    """How much of a shelf leaning copies take, front to back."""
    return copies * thick / math.cos(lean)


def standing(z, at, yaw, i, k=1.0, copies=1, lean=0.2, dim=1.0, easel=False, thick=0.024):
    """Copies shown cover out, facing -z at yaw 0. They lean back: `at` is where
    the last one's back edge rests, and its top is `h * sin(lean)` behind that.
    What they lean against is up to the caller, or `easel` puts up a strut."""
    w, h = 0.150 * k, 0.225 * k
    R, turn = rot(yaw, lean), rot(yaw)
    at = np.asarray(at, float)
    c = shade(BACKS[i], dim)
    none = [(0, 0)] * 4
    for n in range(copies):
        foot = at + turn @ V(0, 0, -footprint(n, lean, thick))
        p = lambda x, y, d: foot + R @ V(x, y, d)
        f = [p(w / 2, 0, -thick), p(-w / 2, 0, -thick), p(-w / 2, h, -thick), p(w / 2, h, -thick)]
        b = [p(w / 2, 0, 0), p(-w / 2, 0, 0), p(-w / 2, h, 0), p(w / 2, h, 0)]
        if n == copies - 1:
            z.quad("recon" if i == RECON else "covers", f, rect(cover_uv(i)), shade(WHITE, dim), R @ V(0, 0, -1))
        # Boards with the pages set in between them, as in a pile.
        e = 0.0022
        rim = lambda q, s: [q[0], q[1], q[1] + R @ V(0, 0, s * e), q[0] + R @ V(0, 0, s * e)]
        for (a0, a1), (b0, b1), tone, out in (((f[3], f[2]), (b[3], b[2]), PAGES, V(0, 1, 0)), ((f[1], f[2]), (b[1], b[2]), PAGES, V(-1, 0, 0)), ((f[0], f[3]), (b[0], b[3]), None, V(1, 0, 0))):
            if tone is None:
                z.quad("plain", [a0, a1, b1, b0], none, shade(c, 0.94), R @ out)
                continue
            z.quad("plain", rim((a0, a1), 1), none, c, R @ out)
            z.quad("plain", rim((b0, b1), -1), none, c, R @ out)
            s = R @ V(0, 0, e)
            z.quad("plain", [a0 + s, a1 + s, b1 - s, b0 - s], none, shade(tone, dim * (1 if out[1] else 0.95)), R @ out)
        z.quad("plain", [f[0], f[1], b[1], b[0]], none, shade(c, 0.5), R @ V(0, -1, 0))
        if n == 0:
            z.quad("plain", b, none, shade(c, 0.8), R @ V(0, 0, 1))
        take("book", p(0, h / 2, -thick / 2), (w, h, thick), R)
    if easel:
        top, foot = at + R @ V(0, 0.62 * h, 0.004), at + turn @ V(0, 0.003, 0.62 * h * math.sin(lean) + 0.05)
        z.tube("steel", [top, foot], 0.003, INK, 5, False)
        z.tube("steel", [at + R @ V(-0.3 * w, 0.62 * h, 0.004), at + R @ V(0.3 * w, 0.62 * h, 0.004)], 0.003, INK, 5, False)


def pile(z, at, yaw, i, count, k=1.0, thick=0.024):
    """Copies of one title lying flat, a little askew."""
    w, h = 0.150 * k, 0.225 * k
    y = at[1]
    none = [(0, 0)] * 4
    for n in range(count):
        R = rot(yaw + rng.uniform(-0.05, 0.05))
        c = V(at[0] + rng.uniform(-0.004, 0.004), y, at[2] + rng.uniform(-0.004, 0.004))
        ring = [c + R @ V(x * w / 2, 0, d * h / 2) for x, d in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
        for j in range(4):
            a, b = ring[j], ring[(j + 1) % 4]
            out = (a + b) / 2 - c
            tone = BACKS[i] if j == 3 else PAGES
            z.quad("plain", [a + Y * 0.0025, b + Y * 0.0025, b + Y * (thick - 0.0025), a + Y * (thick - 0.0025)], none, shade(tone, 0.92), out)
            for lo in (0, thick - 0.0025):
                z.quad("plain", [a + Y * lo, b + Y * lo, b + Y * (lo + 0.0025), a + Y * (lo + 0.0025)], none, BACKS[i], out)
        y += thick
    take("book", V(at[0], (at[1] + y) / 2, at[2]), (w, y - at[1], h), rot(yaw))
    z.quad("recon" if i == RECON else "covers", [ring[3] + Y * thick, ring[2] + Y * thick, ring[1] + Y * thick, ring[0] + Y * thick], rect(cover_uv(i)), WHITE, Y)


TONES = []


def up_side(up, out):
    return np.cross(up, out)


def row(z, start, along, out, length, room, dim=1.0):
    """Spines out along a shelf: runs of one series, gaps and leaning ends."""
    start, along, out = (np.asarray(v, float) for v in (start, along, out))
    x = rng.uniform(0.0, 0.03)
    none = [(0, 0)] * 4
    while x < length - 0.05:
        if rng.random() < 0.05:
            x += rng.uniform(0.05, 0.14)
            continue
        series = rng.randrange(64)
        run = rng.choice((1, 1, 1, 1, 2, 3, 5))
        h0, d0, t0 = rng.uniform(0.66, 0.92) * room, rng.uniform(0.14, 0.19), rng.uniform(0.018, 0.042)
        for _ in range(run):
            if x + t0 > length:
                break
            h = min(h0, 0.29)
            lean = rng.uniform(0.06, 0.16) if run == 1 and rng.random() < 0.04 else 0.0
            up = Y * math.cos(lean) - along * math.sin(lean)
            a = start + along * (x + h * math.sin(lean)) + out * (d0 - 0.17 + rng.uniform(-0.004, 0.004))
            b = a + along * t0
            u, v = (series % 32) / 32, (series // 32) / 2
            uv = [(u + 0.002, v + 0.498), (u + 0.0292, v + 0.498), (u + 0.0292, v + 0.002), (u + 0.002, v + 0.002)]
            right = np.cross(Y, out) @ along  # keep titles readable from the front
            f = [a, b, b + up * h, a + up * h] if right > 0 else [b, a, a + up * h, b + up * h]
            low, high = shade(WHITE, dim), shade(WHITE, dim * 0.80)
            z.quad("spines", f, uv, [low, low, high, high], out)
            deep = -out * (d0 - 0.01)
            tone = TONES[series]
            z.quad("plain", [a + up * h, b + up * h, b + up * h + deep, a + up * h + deep], none, shade(PAGES, dim * 0.8), Y)
            cut = t0 * math.sin(lean)  # its foot is cut level with the shelf
            take("book", (a + b + up * (h + cut) + deep) / 2, (t0, h - cut, d0 - 0.01), np.stack([up_side(up, out), up, out], 1))
            for p, s in ((a, -1), (b, 1)):
                z.quad("plain", [p, p + up * h, p + up * h + deep, p + deep], none, shade(tone, dim * 0.62), along * s)
            x += t0 + 0.0008 + h * math.sin(lean)
            series = series if rng.random() < 0.6 else (series + 16) % 64


def plate(z, text, centre, along, out, w, h, tilt=0.0):
    """A black sign with cream capitals."""
    centre, along, out = (np.asarray(v, float) for v in (centre, along, out))
    uv = BRAND if text == "BRAND" else MONTH if text == "MONTH" else label_uv(text)
    up = Y * math.cos(tilt) - out * math.sin(tilt)
    right = np.cross(Y, out)
    front = [centre + right * sx * w / 2 + up * sy * h / 2 for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    n = np.cross(right, up)
    z.quad("signs", [p + n * 0.007 for p in front], rect(uv), WHITE, n)
    R = np.stack([right, up, n], 1)
    z.box("steel", centre, (w + 0.012, h + 0.012, 0.012), INK, R)


# ------------------------------------------------------------------ fittings
LEVELS = (0.12, 0.48, 0.84, 1.20, 1.56, 1.94, 2.29, 2.64)


def wall_shelves(name, start, along, out, bays, width, labels):
    """Black steel ladders carrying oak boards from floor to ceiling."""
    start, along, out = (np.asarray(v, float) for v in (start, along, out))
    R = np.stack([along, Y, np.cross(along, Y)], 1)
    top, depth = 3.0, 0.30
    for part in range(0, bays, 4):
        z = Zone(f"{name} {part // 4}")
        for b in range(part, min(part + 4, bays)):
            left = start + along * width * b
            mid = left + along * width / 2
            for e in ([0, 1] if b == bays - 1 else [0]):
                p = left + along * width * e
                for d in (0.015, depth):
                    z.box("steel", p + out * d + Y * top / 2, (0.028, top, 0.028), INK, R)
                for y in (0.06, 1.5, top - 0.02):
                    z.box("steel", p + out * depth / 2 + Y * y, (0.02, 0.02, depth), INK, R)
            for j, y in enumerate(LEVELS + (top - 0.03,)):
                z.box("oak", mid + out * (depth / 2 + 0.004) + Y * (y - 0.015), (width - 0.028, 0.030, depth), OAK, R, "x", under=0.55)
                if j == len(LEVELS):
                    break
                room = (LEVELS + (top - 0.03,))[j + 1] - y - 0.03
                at = left + along * 0.03 + Y * y + out * 0.20
                dim = 1.0 if y > 0.4 else 0.86
                if j == 4 or (b + j) % 5 == 2 and j in (3, 5):
                    n = int((width - 0.08) / 0.185)
                    for k in range(n):
                        copies = rng.choice((1, 2, 3))
                        c = left + along * (0.04 + (k + 0.5) * (width - 0.08) / n) + Y * y + out * (0.262 - footprint(copies, 0.16))
                        standing(z, c, math.atan2(-out[0], -out[2]), rng.randrange(24), rng.uniform(1.0, 1.10), copies, 0.16, easel=True)
                else:
                    split = rng.uniform(0.55, 0.8) * width if rng.random() < 0.28 else width - 0.05
                    row(z, at, along, out, split, room, dim)
                    if split < width - 0.3:
                        c = left + along * (split + (width - split) / 2) + Y * y + out * 0.16
                        pile(z, c, math.atan2(-out[0], -out[2]) + math.pi, rng.randrange(24), rng.randint(3, 6))
            plate(z, labels[b % len(labels)], mid + out * (depth + 0.014) + Y * (LEVELS[4] - 0.045), along, out, min(0.72, width - 0.2), 0.082)
            if b % 3 == 1:
                small_plant(z, mid + along * rng.uniform(-0.3, 0.3) + out * 0.16 + Y * (top - 0.015), 0.24, 60)
        a, b = start + along * width * part, start + along * width * min(part + 4, bays) + out * 0.33
        solid([min(a[0], b[0]), 0, min(a[2], b[2])], [max(a[0], b[0]), top, max(a[2], b[2])])


def free(pts, gap=0.004):
    """Whether points stay in the room and out of books, boards and glass."""
    pts = np.array(pts)
    if (pts < V(X0 + 0.03, 0, Z0 + 0.05)).any() or (pts > V(X1 - 0.03, SLATS - 0.02, Z1 - 0.03)).any():
        return False
    if len(fixed) != 4 or len(fixed[0]) != len(taken):
        fixed[:] = [np.array([t[i] for t in taken]) for i in (1, 2, 3)]
        fixed.append(np.linalg.norm(fixed[2], axis=1))
    mid = pts.mean(0)
    reach = np.linalg.norm(pts - mid, axis=1).max() + gap
    c, R, h, size = fixed
    return not any((np.abs((pts - c[k]) @ R[k]) < h[k] + gap).all(1).any() for k in np.flatnonzero(np.linalg.norm(c - mid, axis=1) < reach + size))


def leaf(z, at, d, size, tone):
    """A folded, pointed leaf, solid from every side; nothing where it has no room."""
    d = d / np.linalg.norm(d)
    side = np.cross(d, Y)
    side = side / (np.linalg.norm(side) or 1)
    up = np.cross(side, d)
    p = lambda a, b, c: at + d * a * size + side * b * size + up * c * size
    pts = [p(0, 0, 0), p(0.38, 0.23, 0.08), p(0.38, 0, 0), p(0.38, -0.23, 0.08), p(1, 0, -0.16)]
    if not free(pts + [(pts[a] + pts[b]) / 2 for a, b in ((0, 1), (0, 3), (1, 4), (3, 4), (2, 4))]):
        return False
    nrm = [up, up + side * 0.5, up, up - side * 0.5, up]
    nrm = [n / np.linalg.norm(n) for n in nrm]
    z.mesh("leaf", pts, nrm, [(0, 0)] * 5, [shade(tone, k) for k in (0.7, 1.0, 1.15, 1.0, 0.95)], [(0, 1, 2), (0, 2, 3), (1, 4, 2), (2, 4, 3)])
    return True


GREENS = [(0.16, 0.36, 0.15), (0.21, 0.43, 0.17), (0.12, 0.30, 0.14), (0.30, 0.50, 0.20)]


def small_plant(z, at, height, count, pot=(0.86, 0.84, 0.80)):
    r = height * 0.30
    take("pot", V(*at) + Y * height * 0.21, (r * 1.7, height * 0.42, r * 1.7))
    later.append(lambda: grow(z, at, height, count, pot))


def grow(z, at, height, count, pot):
    at = np.asarray(at, float)
    r = height * 0.30
    z.lathe("plain", [(0, 0), (r * 0.75, 0), (r, height * 0.42), (r * 0.9, height * 0.42), (r * 0.86, height * 0.36), (0, height * 0.36)], at, pot, 18)
    heart = at + Y * height * 0.36
    for _ in range(count):
        # A leaf that would touch a neighbour turns up towards the light.
        for turn in range(40):
            a, e = rng.uniform(0, math.tau), rng.uniform(0.1 + 0.02 * turn, 1.45)
            d = V(math.cos(a) * math.cos(e), math.sin(e), math.sin(a) * math.cos(e))
            foot = heart + d * height * rng.uniform(0.05, 0.55)
            if leaf(z, foot, d + V(0, -0.35 + 0.01 * turn, 0), height * rng.uniform(0.28, 0.42) * (1 - 0.008 * turn), rng.choice(GREENS)):
                if turn % 3 == 0:
                    z.tube("leaf", [heart - Y * 0.01, (heart + foot) / 2 + Y * 0.008, foot], 0.0012, GREENS[0], 3, False)
                break


def tree(z, foot):
    """An indoor fig rising from the middle of the round display."""
    foot = np.asarray(foot, float)

    def branch(p, d, length, r, level):
        path = [p]
        for _ in range(5):
            d = d + V(rng.gauss(0, 0.09), 0.02, rng.gauss(0, 0.09))
            d = d / np.linalg.norm(d)
            path.append(path[-1] + d * length / 5)
        z.tube("bark", path, [r * (1 - 0.09 * i) for i in range(6)], (0.36, 0.28, 0.21), 7, False)
        if level < 2:
            for q in range(8 if level == 0 else 5):
                a = q * 2.4 + rng.uniform(-0.4, 0.4)
                e = rng.uniform(0.25, 0.75)
                branch(path[5 - q % 4], V(math.cos(a) * math.cos(e), math.sin(e), math.sin(a) * math.cos(e)), length * (0.66 if level == 0 else 0.72), r * 0.5, level + 1)
        if level:
            for q in path[1:]:
                for _ in range(5 if level == 1 else 9):
                    a = rng.uniform(0, math.tau)
                    out = d * 0.5 + V(math.cos(a), rng.uniform(-0.55, 0.35), math.sin(a))
                    leaf(z, q, out, rng.uniform(0.10, 0.17), rng.choice(GREENS))

    branch(foot, V(0.02, 1, 0.01), 0.80, 0.036, 0)


def round_display():
    """Curved, lit tiers round a planter. Recon, with Dune beside it, faces the door."""
    z = Zone("round display")
    x, c = CENTRE[0], V(CENTRE[0], 0, CENTRE[1])
    tiers = [(0.10, 1.62), (0.44, 1.52), (0.76, 1.42)]
    top, rt = 1.06, 1.34
    z.lathe("steel", [(1.52, 0.0), (1.52, 0.055)], c, INK, 64)
    for i, (y, r) in enumerate(tiers):
        z.lathe("oak", [(r - 0.34, y - 0.045), (r, y - 0.045), (r, y), (r - 0.34, y)], c, OAK, 72)
        back = r - 0.33
        ceil = (tiers[i + 1][0] if i < 2 else top) - 0.045
        z.lathe("oak", [(back, y), (back, ceil)], c, shade(OAK, 0.72), 72)
        z.lathe("glow", [(back + 0.03, ceil - 0.012), (back + 0.055, ceil - 0.012)], c, WHITE, 72)
        # Books fill the bays between the uprights and lean on the back panel.
        lean, n = 0.17, (6, 5, 5)[i]
        rest = back + 0.225 * math.sin(lean) + 0.004
        side = (0.075 + 0.011 + 0.014) / rest
        for k in range(8 * n):
            a = math.tau * (k // n - 0.5) / 8 + side + (k % n) * (math.tau / 8 - 2 * side) / (n - 1)
            d = V(math.sin(a), 0, -math.cos(a))
            standing(z, c + d * rest + Y * y, -a, rng.randrange(24) if rng.random() < 0.75 else (k // 2) % 24, 1.0, rng.choice((3, 4, 5, 6)), lean)
        for k in range(8):
            a = math.tau * (k + 0.5) / 8
            d = V(math.sin(a), 0, -math.cos(a))
            z.box("oak", c + d * (r - 0.19) + Y * (y + ceil) / 2, (0.022, ceil - y, 0.28), OAK, rot(-a), "y")
    z.lathe("oak", [(0.0, top - 0.045), (rt, top - 0.045), (rt, top), (0.0, top)], c, OAK, 72)
    # The planter and its tree.
    z.lathe("stone", [(0.40, top), (0.46, top + 0.30), (0.42, top + 0.30), (0.40, top + 0.25), (0, top + 0.25)], c, (0.78, 0.76, 0.72), 40)
    z.lathe("plain", [(0.40, top + 0.255), (0, top + 0.27)], c, (0.16, 0.11, 0.08), 24)
    take("pot", c + Y * (top + 0.15), (0.90, 0.30, 0.90))
    later.append(lambda: tree(z, c + Y * (top + 0.25)))
    # The book of the month on a raised block straight ahead of the door, with
    # Dune on both sides and a stack of each.
    z.box("oak", (x, top + 0.05, c[2] - 0.98), (0.98, 0.10, 0.36), OAK)
    standing(z, (x, top + 0.10, c[2] - 1.06), 0, RECON, 2.15, 2, 0.16, easel=True)
    for s, book in ((-1, DUNE), (1, RECON)):
        standing(z, (x + s * 0.315, top + 0.10, c[2] - 1.075), s * -0.14, DUNE, 1.45, 2, 0.17, easel=True)
        pile(z, (x + s * 0.62, top, c[2] - 0.98), s * -0.35 + math.pi, book, 7, 1.08)
    plate(z, "MONTH", (x, top + 0.05, c[2] - 1.168), V(1, 0, 0), V(0, 0, -1), 0.62, 0.072)
    # The rest of the top: face-out books, piles and small plants.
    for k in range(24):
        a = math.tau * k / 24
        if math.cos(a) > 0.62:
            continue
        d = V(math.sin(a), 0, -math.cos(a))
        if k % 6 == 3:
            small_plant(z, c + d * 1.10 + Y * top, 0.30, 70)
        elif k % 2:
            pile(z, c + d * 1.13 + Y * top, -a + math.pi, rng.randrange(24), rng.randint(3, 8))
        else:
            standing(z, c + d * 1.10 + Y * top, -a, rng.randrange(24), 1.15, 2, 0.2, easel=True)
    for a in (0, math.pi / 6, math.pi / 3):
        h = 0.735 * 1.58
        solid((x - h, 0, c[2] - h), (x + h, 0.76, c[2] + h), yaw=a)
        h = 0.735 * 1.36
        solid((x - h, 0.76, c[2] - h), (x + h, top, c[2] + h), yaw=a)
    solid((x - 0.36, top, c[2] - 0.36), (x + 0.36, top + 0.30, c[2] + 0.36), "stone")
    solid((x - 0.17, top, c[2] - 1.10), (x + 0.17, top + 0.56, c[2] - 0.96))


def long_table(name, x, z0, z1):
    """An oak slab on two slab legs, books flat round a ridge of open covers."""
    z = Zone(name)
    w, top, mid = 1.30, 0.84, (z0 + z1) / 2
    z.box("oak", (x, top - 0.03, mid), (w, 0.06, z1 - z0), OAK, grain="z", under=0.6)
    for zz in (z0 + 0.45, z1 - 0.45):
        z.box("oak", (x, (top - 0.06) / 2 + 0.008, zz), (w - 0.34, top - 0.076, 0.07), OAK, grain="y")
    z.box("oak", (x, 0.30, mid), (w - 0.44, 0.035, z1 - z0 - 0.97), OAK, grain="z", under=0.5)
    for k in range(9):
        for s in (-1, 1):
            pile(z, (x + s * 0.22, 0.318, z0 + 0.72 + k * (z1 - z0 - 1.44) / 8), s * math.pi / 2, rng.randrange(24), rng.randint(3, 8))
    # The ridge: a tent of oak with covers leaning on both sides.
    ridge = z1 - z0 - 0.5
    for s in (-1, 1):
        z.box("oak", (x + s * 0.055, top + 0.115, mid), (0.018, 0.25, ridge), OAK, rot(0, 0, s * 0.32), "z")
        n = int(ridge / 0.185)
        for k in range(n):
            zz = mid - ridge / 2 + (k + 0.5) * ridge / n
            standing(z, (x + s * 0.106, top, zz), -s * math.pi / 2, rng.randrange(24), 1.1, rng.choice((1, 2)), 0.32)
        n = int((z1 - z0 - 0.1) / 0.20)
        for k in range(n):
            zz = z0 + 0.13 + k * (z1 - z0 - 0.26) / (n - 1)
            pile(z, (x + s * 0.49, top, zz), s * math.pi / 2, (k * 5 + (s > 0) * 7 + int(x)) % 24 if k % 3 else rng.randrange(24), rng.randint(2, 7))
    solid((x - w / 2, top - 0.06, z0), (x + w / 2, top + 0.09, z1))
    solid((x - 0.12, top + 0.09, mid - ridge / 2), (x + 0.12, top + 0.23, mid + ridge / 2))
    solid((x - w / 2 + 0.17, 0, z0 + 0.41), (x + w / 2 - 0.17, top - 0.06, z1 - 0.41))


def island(x0, x1, zc, label):
    """A low double-sided case, so the eye passes over it to the back wall."""
    z = Zone("island")
    h, d = 1.22, 0.62
    for x in (x0, (x0 + x1) / 2, x1):
        z.box("oak", (x, h / 2, zc), (0.04, h, d), OAK, grain="y")
    z.box("oak", (0.5 * (x0 + x1), h + 0.015, zc), (x1 - x0 + 0.08, 0.03, d + 0.04), OAK, under=0.6)
    z.box("oak", (0.5 * (x0 + x1), h / 2, zc), (x1 - x0, h, 0.02), shade(OAK, 0.7))
    z.box("steel", (0.5 * (x0 + x1), 0.04, zc), (x1 - x0 - 0.04, 0.08, d - 0.06), INK)
    half = (x1 - x0) / 2
    for y in (0.10, 0.48, 0.86):
        z.box("oak", (0.5 * (x0 + x1), y - 0.014, zc), (x1 - x0 - 0.04, 0.028, d - 0.01), OAK, under=0.5)
        for s in (-1, 1):
            for b in (0, 1):
                left = x0 + b * half + 0.025
                if y > 0.8:
                    n = int((half - 0.06) / 0.185)
                    for k in range(n):
                        copies = rng.choice((2, 3))
                        standing(z, (left + (k + 0.5) * (half - 0.05) / n, y, zc + s * (0.285 - footprint(copies, 0.17))), 0 if s < 0 else math.pi, rng.randrange(24), 1.1, copies, 0.17, easel=True)
                else:
                    row(z, (left, y, zc + s * 0.24), V(1, 0, 0), V(0, 0, s), half - 0.05, 0.33, 0.95)
    for k in range(11):
        pile(z, (x0 + 0.16 + k * (x1 - x0 - 0.32) / 10, h + 0.03, zc + rng.choice((-0.14, 0.14))), rng.choice((0, math.pi)), rng.randrange(24), rng.randint(1, 4))
    for s in (-1, 1):
        plate(z, label[(s + 1) // 2], (0.5 * (x0 + x1), h - 0.035 + 0.11, zc + s * (d / 2 + 0.03)), V(1, 0, 0), V(0, 0, s), 0.9, 0.10)
    solid((x0 - 0.02, 0, zc - d / 2), (x1 + 0.02, h + 0.03, zc + d / 2))


def back_wall():
    """Oak veneer with ledges of covers over a long concrete plinth."""
    z = Zone("back wall")
    a, b, face = 16.35, 26.65, Z1 - 0.07
    n = 14
    for k in range(n):
        w = (b - a) / n
        z.box("oak", (a + (k + 0.5) * w, 1.60, face + 0.03), (w - 0.004, 3.2, 0.05), shade(OAK, rng.uniform(0.93, 1.04)), grain="y", faces="xXYz")
    z.box("stone", ((a + b) / 2, 0.23, face - 0.23), (b - a, 0.46, 0.46), (0.66, 0.65, 0.63), faces="xXYz")
    for k in range(27):
        if k % 7 == 5:
            continue
        pile(z, (a + 0.25 + k * (b - a - 0.5) / 26, 0.46, face - 0.24), 0, rng.randrange(24), rng.randint(2, 7), 1.1)
    for y in (0.98, 1.42, 1.86):
        z.box("oak", ((a + b) / 2, y - 0.012, face - 0.075), (b - a - 0.24, 0.024, 0.15), OAK, under=0.5)
        z.box("oak", ((a + b) / 2, y + 0.012, face - 0.143), (b - a - 0.24, 0.024, 0.012), OAK)
        z.box("glow", ((a + b) / 2, y - 0.028, face - 0.02), (b - a - 0.4, 0.006, 0.012), WHITE)
        x = a + 0.28
        while x < b - 0.36:
            k = rng.choice((1.0, 1.1, 1.22, 1.35))
            standing(z, (x + 0.075 * k, y, face - 0.004 - 0.225 * k * math.sin(0.13)), 0, rng.randrange(24), k, 1, 0.13)
            x += 0.15 * k + rng.uniform(0.03, 0.09)
    plate(z, "BRAND", ((a + b) / 2, 2.72, face - 0.02), V(1, 0, 0), V(0, 0, -1), 3.5, 0.70)
    solid((a, 0, face - 0.46), (b, 0.46, Z1), "stone")
    solid((a, 0.46, face - 0.15), (b, 2.2, Z1))


def counter():
    """Fluted oak and pale stone: the till at one end, coffee at the other."""
    z = Zone("counter")
    x0, x1, z0, z1, h = 14.0, 18.0, 12.4, 13.6, 1.06
    z.box("steel", (16, 0.05, 13), (3.9, 0.10, 1.1), INK)
    z.box("oak", (16, 0.58, 13), (3.94, 0.96, 1.14), shade(OAK, 0.62), grain="y")
    for k in range(80):
        for zz in (z0 + 0.012, z1 - 0.012):
            z.box("oak", (x0 + 0.04 + k * 3.92 / 79, 0.58, zz), (0.028, 0.96, 0.028), shade(OAK, rng.uniform(0.92, 1.05)), grain="y", faces="xXzZ")
    for k in range(23):
        for xx in (x0 + 0.012, x1 - 0.012):
            z.box("oak", (xx, 0.58, z0 + 0.06 + k * 1.08 / 22), (0.028, 0.96, 0.028), shade(OAK, rng.uniform(0.92, 1.05)), grain="y", faces="xXzZ")
    z.box("stone", (16, h + 0.03, 13), (4.08, 0.06, 1.28), (0.88, 0.87, 0.85))
    t = h + 0.06
    plate(z, "PAY HERE", (17.3, 0.62, z1 + 0.014), V(1, 0, 0), V(0, 0, 1), 0.78, 0.12)
    # Till, card reader, bags and a pile at the pay end.
    z.box("steel", (17.35, t + 0.01, 12.95), (0.20, 0.02, 0.20), INK)
    z.box("steel", (17.35, t + 0.11, 12.95), (0.03, 0.20, 0.03), INK)
    z.box("steel", (17.35, t + 0.25, 12.93), (0.36, 0.25, 0.022), INK, rot(0, -0.25))
    z.box("screen", (17.35, t + 0.25, 12.917), (0.33, 0.22, 0.002), (0.75, 0.86, 0.95), rot(0, -0.25))
    z.box("steel", (17.02, t + 0.035, 13.35), (0.085, 0.03, 0.16), INK, rot(0.2, 0.25))
    for k, c in enumerate(((0.92, 0.90, 0.85), (0.80, 0.62, 0.42))):
        x = 16.45 - k * 0.30
        z.box("plain", (x, t + 0.16, 13.2), (0.24, 0.32, 0.10), c)
        for s in (-1, 1):
            z.tube("plain", [(x + 0.06 * math.cos(a), t + 0.32 + 0.08 * math.sin(a), 13.2 + s * 0.045) for a in (math.pi * i / 8 for i in range(9))], 0.004, INK, 5)
    for k, i in enumerate((17, 5, 10)):
        pile(z, (15.62 - k * 0.21, t, 13.36), 0, i, 4 + k)
    # Espresso machine: steel body, two groups, cups warming on top.
    m = V(14.75, t, 12.8)
    z.soft("chrome", m + V(0, 0.27, 0), (0.78, 0.30, 0.44), 0.04, (0.80, 0.81, 0.82))
    z.box("steel", m + V(0, 0.05, 0.02), (0.74, 0.08, 0.46), INK)
    z.box("chrome", m + V(0, 0.095, 0.05), (0.66, 0.01, 0.36), (0.55, 0.56, 0.57))
    for s in (-1, 1):
        g = m + V(s * 0.17, 0.17, -0.25)
        z.tube("chrome", [g + Y * 0.05, g - Y * 0.02], 0.034, (0.7, 0.7, 0.71), 14)
        z.tube("steel", [g, g + V(0, -0.012, -0.14)], [0.012, 0.016], INK, 8)
        z.tube("chrome", [m + V(s * 0.36, 0.2, -0.23), m + V(s * 0.37, 0.12, -0.27), m + V(s * 0.35, 0.04, -0.26)], 0.006, (0.8, 0.8, 0.8), 6)
    cup = [(0, 0), (0.024, 0), (0.038, 0.055), (0.034, 0.055), (0.022, 0.008), (0, 0.008)]
    for k in range(10):
        z.lathe("plain", cup, m + V(-0.30 + (k % 5) * 0.15, 0.42, -0.08 + (k // 5) * 0.16), (0.95, 0.94, 0.91), 12)
    for k in range(3):
        for j in range(4 - k):
            z.lathe("plain", [(r, y + j * 0.028) for r, y in cup], V(15.35 + k * 0.1, t, 12.62), (0.90, 0.45, 0.30) if k == 1 else (0.95, 0.94, 0.91), 12)
    small_plant(z, (17.78, t, 12.62), 0.28, 60)
    for x in (14.9, 16.0, 17.1):
        pendant(z, x, 13.0, 2.25)
    solid((x0, 0, z0), (x1, h + 0.06, z1))
    solid((14.36, t, 12.58), (15.14, t + 0.43, 13.02), "metal")


def pendant(z, x, zz, y):
    z.tube("steel", [(x, SLATS + 0.05, zz), (x, y + 0.20, zz)], 0.005, INK, 5, False)
    z.lathe("steel", [(0.02, 0.22), (0.045, 0.19), (0.06, 0.12), (0.17, 0.0)][::-1], (x, y, zz), INK, 28)
    z.lathe("plain", [(0.165, 0.002), (0.055, 0.118), (0.0, 0.12)][::-1], (x, y, zz), (0.93, 0.80, 0.55), 28)
    z.lathe("glow", [(0, 0.03), (0.035, 0.045), (0.04, 0.075), (0.0, 0.11)], (x, y, zz), WHITE, 14)


def chair(z, x, zz, yaw):
    """A bent oak chair with a leather pad; it faces -z at yaw 0."""
    R, c = rot(yaw), V(x, FLOOR, zz)
    p = lambda a, b, d: c + R @ V(a, b, d)
    wood = (0.80, 0.62, 0.42)
    for sx in (-1, 1):
        z.tube("lacquer", [p(sx * 0.205, 0, -0.20), p(sx * 0.18, 0.44, -0.17)], [0.013, 0.018], wood)
        z.tube("lacquer", [p(sx * 0.21, 0, 0.23), p(sx * 0.185, 0.44, 0.17), p(sx * 0.20, 0.74, 0.235)], [0.013, 0.018, 0.014], wood)
        z.tube("lacquer", [p(sx * 0.19, 0.22, -0.185), p(sx * 0.196, 0.22, 0.20)], 0.009, wood, 6)
    z.soft("lacquer", p(0, 0.445, 0), (0.43, 0.03, 0.42), 0.012, wood, R, 3)
    z.soft("leather", p(0, 0.472, 0), (0.40, 0.04, 0.39), 0.02, (0.14, 0.13, 0.13), R, 4)
    arc = [p(0.235 * math.sin(a), 0.74, 0.02 + 0.235 * math.cos(a)) for a in (math.radians(-82 + 164 * i / 14) for i in range(15))]
    for lift in (0, 0.03, 0.06):
        z.tube("lacquer", [q + Y * lift for q in arc], 0.0175, wood, 8)
    solid((x - 0.21, 0, zz - 0.21), (x + 0.21, 0.49, zz + 0.21))
    b = c + R @ V(0, 0, 0.23)
    wide, deep = (0.23, 0.03) if abs(math.cos(yaw)) > 0.7 else (0.03, 0.23)
    solid((b[0] - wide, 0.70, b[2] - deep), (b[0] + wide, 0.82, b[2] + deep))


def table(z, x, zz):
    z.soft("oak", (x, 0.735, zz), (0.80, 0.035, 0.80), 0.014, OAK, n=3)
    z.tube("steel", [(x, 0.02, zz), (x, 0.72, zz)], 0.035, INK, 14)
    for a in (math.pi / 4, 3 * math.pi / 4):
        z.box("steel", (x, 0.035, zz), (0.72, 0.03, 0.06), INK, rot(a))
    # An open book, a cup and saucer.
    o = V(x - 0.10, 0.754, zz - 0.08)
    for s in (-1, 1):
        R = rot(0.3, 0, s * 0.10)
        z.box("plain", o + rot(0.3) @ V(s * 0.072, 0.012, 0), (0.142, 0.014, 0.21), PAGES, R)
    c = V(x + 0.22, 0.753, zz + 0.14)
    z.lathe("plain", [(0, 0), (0.05, 0), (0.075, 0.012), (0.072, 0.015), (0.0, 0.006)], c, (0.95, 0.94, 0.91), 20)
    z.lathe("plain", [(0.024, 0.008), (0.040, 0.062), (0.036, 0.062), (0.030, 0.045), (0, 0.045)], c, (0.95, 0.94, 0.91), 16)
    z.lathe("plain", [(0.033, 0.052), (0, 0.052)], c, (0.25, 0.14, 0.08), 16)
    solid((x - 0.40, 0.70, zz - 0.40), (x + 0.40, 0.755, zz + 0.40))
    solid((x - 0.05, 0, zz - 0.05), (x + 0.05, 0.70, zz + 0.05), "metal")


def armchair(z, x, zz, yaw):
    R, c = rot(yaw), V(x, FLOOR, zz)
    p = lambda a, b, d: c + R @ V(a, b, d)
    tan = (0.60, 0.31, 0.15)
    z.soft("leather", p(0, 0.27, 0), (0.62, 0.18, 0.66), 0.05, shade(tan, 0.85), R)
    z.soft("leather", p(0, 0.41, -0.03), (0.52, 0.15, 0.58), 0.06, tan, R)
    z.soft("leather", p(0, 0.62, 0.30), (0.74, 0.56, 0.16), 0.075, tan, R @ rot(0, 0.16))
    for s in (-1, 1):
        z.soft("leather", p(s * 0.34, 0.43, 0.0), (0.14, 0.36, 0.68), 0.065, tan, R)
        for d in (-0.26, 0.26):
            z.tube("lacquer", [p(s * 0.29, 0, d * 1.08), p(s * 0.27, 0.20, d)], [0.012, 0.02], (0.30, 0.20, 0.13))
    solid((x - 0.38, 0, zz - 0.38), (x + 0.38, 0.48, zz + 0.38))
    b = c + R @ V(0, 0, 0.30)
    solid((b[0] - (0.09 if abs(math.sin(yaw)) > 0.7 else 0.37), 0.48, b[2] - (0.37 if abs(math.sin(yaw)) > 0.7 else 0.09)),
          (b[0] + (0.09 if abs(math.sin(yaw)) > 0.7 else 0.37), 0.90, b[2] + (0.37 if abs(math.sin(yaw)) > 0.7 else 0.09)))


def reading_corner():
    """Coffee tables by the east window and two armchairs by the wall."""
    z = Zone("reading corner")
    for x in (25.75, 27.75):
        table(z, x, 11.75)
        chair(z, x, 11.10, math.pi)
        chair(z, x, 12.42, 0)
        pendant(z, x, 11.75, 1.95)
    armchair(z, 29.10, 13.95, math.pi / 2)
    armchair(z, 29.10, 12.35, math.pi / 2)
    z.lathe("oak", [(0, 0.48), (0.22, 0.48), (0.22, 0.51), (0, 0.51)], (29.2, 0, 13.15), OAK, 32)
    z.tube("steel", [(29.2, 0.01, 13.15), (29.2, 0.48, 13.15)], 0.018, INK, 10)
    z.lathe("steel", [(0.16, 0.016), (0.16, 0.03), (0, 0.035)], (29.2, 0, 13.15), INK, 28)
    pile(z, (29.17, 0.51, 13.15), 1.2, 15, 3)
    solid((29.03, 0, 12.98), (29.37, 0.51, 13.32))
    # Oak rail and framed prints on the plaster.
    z.box("oak", (X1 - 0.025, 0.55, 12.55), (0.03, 1.10, 3.9), OAK, grain="y")
    z.box("oak", (X1 - 0.035, 1.115, 12.55), (0.05, 0.03, 3.9), OAK, grain="z")
    for zz, i in ((11.35, 2), (12.55, 3), (13.75, 21)):
        z.box("steel", (X1 - 0.025, 1.95, zz), (0.03, 1.04, 0.74), INK)
        z.box("plain", (X1 - 0.042, 1.95, zz), (0.004, 1.00, 0.70), (0.96, 0.95, 0.92))
        h, w = 0.40, 0.267
        z.quad("covers", [V(X1 - 0.046, 1.95 - h, zz - w), V(X1 - 0.046, 1.95 - h, zz + w), V(X1 - 0.046, 1.95 + h, zz + w), V(X1 - 0.046, 1.95 + h, zz - w)],
               rect(cover_uv(i)), WHITE, (-1, 0, 0))
    plate(z, "READING CORNER", (X1 - 0.03, 2.72, 12.55), V(0, 0, 1), V(-1, 0, 0), 1.7, 0.16)


def window_benches():
    for k, x in enumerate((16.5, 26.5)):
        z = Zone(f"window {k}")
        z.box("oak", (x, 0.35, 9.46), (3.2, 0.70, 0.5), OAK)
        z.box("oak", (x, 0.79, 9.55), (3.0, 0.18, 0.26), shade(OAK, 0.95))
        n = 15
        for j in range(n):
            xx = x - 1.36 + j * 2.72 / (n - 1)
            if j in (0, n - 1):  # a plant at both ends, clear of the books
                small_plant(z, (xx, 0.88, 9.55), 0.32, 80)
                continue
            # Two rows lean back to back: one for the street, one for the room.
            standing(z, (xx, 0.88, 9.505), 0, (j * 7 + k * 5 + 3) % 24, 1.12, 2, 0.2)
            standing(z, (xx, 0.88, 9.609), math.pi, (j * 5 + k * 3 + 1) % 24, 1.05, 1, 0.2)
        solid((x - 1.6, 0, 9.21), (x + 1.6, 0.88, 9.71))


def sculpture(x, zz):
    """An abstract column of cut sandstone blocks, each turned on the last."""
    z = Zone("sculpture")
    c = V(x, 0, zz)
    tone = (0.76, 0.72, 0.65)
    z.box("stone", (x, 0.05, zz), (0.78, 0.10, 0.78), (0.36, 0.35, 0.34))
    y = 0.10
    for w, h, d, a, dx, tilt in ((0.58, 0.46, 0.50, 0.2, 0.0, 0.0), (0.44, 0.62, 0.40, 0.75, 0.04, 0.05), (0.62, 0.30, 0.42, 0.1, -0.03, -0.06), (0.36, 0.50, 0.34, 1.1, 0.02, 0.04)):
        def carve(p, w=w, h=h):
            k = 1 - 0.16 * (p[1] / h + 0.5) ** 2 + 0.03 * math.sin(p[1] * 17 + p[0] * 9)
            return V(p[0] * k, p[1], p[2] * (2 - k) * 0.92)
        z.soft("stone", c + V(dx, y + h / 2, 0), (w, h, d), 0.05, shade(tone, rng.uniform(0.94, 1.05)), rot(a, tilt), 7, carve)
        y += h - 0.012
    solid((x - 0.27, 0, zz - 0.27), (x + 0.27, y, zz + 0.27), "stone")


# Where feet go, as (points, width, strength): round the display from the
# door, past the till, along the shelves and between the tables.
WALKS = [
    ([(21.0, 8.8), (21.0, 11.4)], 1.7, 1.0),
    ([(20.8, 11.2), (19.7, 13.2), (19.1, 15.6), (19.2, 19.0), (18.9, 21.4), (19.4, 23.5)], 1.1, 0.85),
    ([(21.3, 11.2), (23.0, 12.9), (23.9, 15.2), (23.8, 19.0), (23.9, 21.4), (23.5, 23.5)], 1.1, 0.85),
    ([(20.4, 11.8), (18.9, 14.0), (17.2, 14.4)], 1.0, 0.9),
    ([(17.2, 14.6), (14.6, 14.9), (13.5, 15.6)], 0.9, 0.6),
    ([(13.4, 10.4), (13.4, 15.6), (13.6, 19.5), (13.6, 23.4)], 0.9, 0.75),
    ([(13.6, 21.4), (16.5, 21.5), (18.9, 21.4)], 0.9, 0.6),
    ([(19.3, 23.4), (23.6, 23.4)], 0.9, 0.7),
    ([(23.9, 21.3), (26.5, 21.3), (28.5, 21.6)], 0.9, 0.6),
    ([(23.7, 14.3), (26.2, 14.7), (28.3, 15.5), (28.5, 19.0), (28.5, 23.4)], 0.9, 0.7),
    ([(22.6, 12.3), (24.6, 12.9), (27.9, 13.2)], 0.8, 0.55),
    # Behind the counter: to and fro, and standing at the till and the coffee.
    ([(19.2, 11.5), (17.4, 11.5), (14.7, 11.5)], 1.15, 1.15),
    ([(17.1, 11.9), (17.6, 11.9)], 0.95, 1.0),
    ([(14.5, 11.9), (15.1, 11.9)], 0.95, 1.0),
    ([(17.1, 14.15), (17.5, 14.15)], 0.8, 0.6),
]
WEAR = (X0, 8.8, X1, Z1)                # the floor the picture of the wear covers


def worn(ppm=64):
    """Boards dulled by shoes: faint grey lanes and scuffs, clear elsewhere."""
    x0, z0, x1, z1 = WEAR
    w, h = round((x1 - x0) * ppm), round((z1 - z0) * ppm)
    x, z = np.meshgrid(x0 + (np.arange(w) + 0.5) / ppm, z0 + (np.arange(h) + 0.5) / ppm)
    # Nobody keeps to a line: the edges wander.
    x = x + 0.35 * (noise(w, h, 9, 8, 71) - 0.5)
    z = z + 0.35 * (noise(w, h, 9, 8, 72) - 0.5)
    trod = np.zeros((h, w))
    for path, width, strength in WALKS:
        near = np.full((h, w), 9.0)
        for (ax, az), (bx, bz) in zip(path, path[1:]):
            dx, dz = bx - ax, bz - az
            t = np.clip(((x - ax) * dx + (z - az) * dz) / (dx * dx + dz * dz), 0, 1)
            near = np.minimum(near, np.hypot(x - ax - t * dx, z - az - t * dz))
        t = np.clip(1 - near / (width * 0.75), 0, 1)
        trod = 1 - (1 - trod) * (1 - np.clip(strength * 0.62 * t * t * (3 - 2 * t), 0, 1))
    # Scuffs run mostly the way people walk past, never in one direction only.
    marks = Image.new("L", (w, h), 0)
    d, r = ImageDraw.Draw(marks), random.Random(73)
    for _ in range(int((x1 - x0) * (z1 - z0) * 34)):
        a, b, turn, l = r.uniform(0, w), r.uniform(0, h), r.uniform(0, math.pi), r.uniform(3, 15)
        d.line((a, b, a + math.cos(turn) * l, b + math.sin(turn) * l), fill=r.randrange(60, 230))
    marks = np.asarray(marks, float) / 255
    grain = noise(w, h, w // 5, h // 60, 74)
    patchy = noise(w, h, 40, 36, 75)
    # Shoes grind grey dirt into the grain and leave a few pale scuffs on top.
    dirt = np.clip(trod * (0.52 + 0.34 * (grain - 0.5) + 0.44 * (patchy - 0.5)), 0, 1)
    scuff = 0.55 * marks * trod
    alpha = dirt + scuff * (1 - dirt)
    part = (scuff / np.maximum(alpha, 1e-6))[..., None]
    colour = np.array([0.245, 0.205, 0.175]) * (1 - part) + np.array([0.72, 0.65, 0.56]) * part
    out = np.concatenate([colour, np.clip(alpha, 0, 0.70)[..., None]], 2)
    raw = io.BytesIO()
    Image.fromarray((out * 255).round().astype("u1"), "RGBA").save(raw, "PNG", optimize=True)
    return raw.getvalue()


def threshold(z, x0, x1, front, floor):
    """A grooved bronze strip a centimetre high where a shop's floor meets the pavement."""
    top = floor + 0.010
    ramp = [(0.0, 0.008), (0.018, top - 0.002), (0.022, top)]
    for k in range(4):  # fine grooves underfoot
        g = 0.038 + k * 0.016
        ramp += [(g, top), (g + 0.002, top - 0.0025), (g + 0.005, top - 0.0025), (g + 0.007, top)]
    ramp += [(0.108, top), (0.112, top - 0.002), (0.132, floor)]
    for (za, ya), (zb, yb) in zip(ramp, ramp[1:]):
        tone = 0.55 if max(ya, yb) < top - 0.0005 and 0.03 < za < 0.10 else 1.0
        a, b = front + za, front + zb
        z.quad("bronze", [(x0, ya, a), (x1, ya, a), (x1, yb, b), (x0, yb, b)], [(0, 0)] * 4, shade((0.60, 0.49, 0.34), tone), V(0, zb - za, ya - yb))


def shell():
    """Floor, plaster, black slatted ceiling and its lights."""
    z = Zone("shell")
    f = 1 / 2.4
    for x0, x1, z0, z1 in ((X0, X1, Z0, Z1), (19.0, 24.0, 8.8, Z0)):
        z.quad("floor", [(x0, FLOOR, z0), (x1, FLOOR, z0), (x1, FLOOR, z1), (x0, FLOOR, z1)], [(x0 * f, z0 * f), (x1 * f, z0 * f), (x1 * f, z1 * f), (x0 * f, z1 * f)], WHITE, Y)
    x0, z0, x1, z1 = WEAR
    y = FLOOR + 0.0015
    z.quad("wear", [(x0, y, z0), (x1, y, z0), (x1, y, z1), (x0, y, z1)], [(0, 0), (1, 0), (1, 1), (0, 1)], WHITE, Y)
    threshold(z, 19.0, 24.0, 8.700, FLOOR)
    paint, top = (0.90, 0.885, 0.855), 3.64
    none = [(0, 0)] * 4
    e = 0.012
    z.quad("plaster", [(X0 + e, 0, Z0), (X0 + e, 0, Z1), (X0 + e, top, Z1), (X0 + e, top, Z0)], none, paint, (1, 0, 0))
    z.quad("plaster", [(X1 - e, 0, Z0), (X1 - e, 0, Z1), (X1 - e, top, Z1), (X1 - e, top, Z0)], none, paint, (-1, 0, 0))
    z.quad("plaster", [(X0, 0, Z1 - e), (X1, 0, Z1 - e), (X1, top, Z1 - e), (X0, top, Z1 - e)], none, paint, (0, 0, -1))
    front = Z0 + e
    for x0, x1, y0, y1 in ((X0, X1, 2.40, top), (X0, 14.0, 0, 2.4), (29.0, X1, 0, 2.4), *((a, b, c, d) for m in (16.5, 26.5) for a, b, c, d in
                           ((m - 2.5, m - 1.625, 0, 2.4), (m + 1.625, m + 2.5, 0, 2.4), (m - 1.625, m + 1.625, 0, 0.84), (m - 1.625, m + 1.625, 2.14, 2.4)))):
        z.quad("plaster", [(x0, y0, front), (x1, y0, front), (x1, y1, front), (x0, y1, front)], none, paint, (0, 0, 1))
    z.quad("steel", [(X0, top, Z0), (X1, top, Z0), (X1, top, Z1), (X0, top, Z1)], none, (0.05, 0.05, 0.055), -Y)
    lines = (14.72, 18.72, 24.28, 28.28)
    n = 110
    for k in range(n):
        x = X0 + 0.08 + k * (X1 - X0 - 0.16) / (n - 1)
        z.box("steel", (x, SLATS + 0.055, (Z0 + Z1) / 2), (0.045, 0.11, Z1 - Z0 - 0.02), (0.15, 0.152, 0.16), faces="xXy", grain="z")
    for x in lines:
        for k in range(5):
            zz = 10.75 + k * 2.95
            z.box("steel", (x, SLATS - 0.010, zz), (0.075, 0.03, 1.75), INK, faces="xXyzZ")
            z.box("glow", (x, SLATS - 0.027, zz), (0.05, 0.006, 1.70), WHITE, faces="y")
            if k < 4:
                s = zz + 1.47
                side = 0.5 if x > 21.5 else -0.5
                side = side if x in (lines[0], lines[3]) else -side
                z.tube("steel", [(x, SLATS, s), (x, SLATS - 0.10, s)], 0.012, INK, 8)
                d = V(side, -0.85, 0)
                d /= np.linalg.norm(d)
                a = V(x, SLATS - 0.11, s)
                z.tube("steel", [a - d * 0.05, a + d * 0.11], 0.036, INK, 16)
                z.tube("glow", [a + d * 0.108, a + d * 0.112], 0.029, WHITE, 14)


UNLIT = set()  # materials that carry their own light in their colours
MATERIALS = {  # base texture, metal, roughness, glow
    "oak": ("oak", 0, 0.62, None), "floor": ("floor", 0, 0.55, None), "wear": ("wear", 0, 0.80, None, True), "covers": ("covers", 0, 0.50, None), "recon": ("recon", 0, 0.50, None), "spines": ("spines", 0, 0.52, None),
    "signs": ("signs", 0, 0.6, None), "plain": (None, 0, 0.72, None), "steel": (None, 0.25, 0.55, None), "chrome": (None, 0.8, 0.3, None), "bronze": (None, 0.55, 0.42, None),
    "plaster": (None, 0, 0.92, None), "stone": (None, 0, 0.85, None), "leaf": (None, 0, 0.55, None), "bark": (None, 0, 0.85, None),
    "leather": (None, 0, 0.45, None), "lacquer": (None, 0, 0.5, None), "glow": (None, 0, 0.5, (1.0, 0.86, 0.66)), "screen": (None, 0, 0.3, (0.30, 0.38, 0.45)),
}


def write(pictures, script="scripts/make-embassy-bookstore.py"):
    data, views, acc, meshes, nodes = bytearray(), [], [], [], []

    def view(raw, **kw):
        data.extend(b"\0" * (-len(data) % 4))
        views.append({"buffer": 0, "byteOffset": len(data), "byteLength": len(raw), **kw})
        data.extend(raw)
        return len(views) - 1

    def accessor(a, comp, kind, target, **kw):
        acc.append({"bufferView": view(a.tobytes(), target=target), "componentType": comp, "count": len(a), "type": kind, **kw})
        return len(acc) - 1

    names, mats = list(MATERIALS), []
    images = [{"bufferView": view(raw), "mimeType": "image/png" if raw[:4] == b"\x89PNG" else "image/jpeg", "name": n} for n, raw in pictures.items()]
    order = list(pictures)
    for n, (tex, metal, rough, glow, *blend) in MATERIALS.items():
        m = {"name": n.title(), "pbrMetallicRoughness": {"metallicFactor": metal, "roughnessFactor": rough}}
        if tex:
            m["pbrMetallicRoughness"]["baseColorTexture"] = {"index": order.index(tex)}
        if glow:
            m["emissiveFactor"] = glow
            if tex:  # a lit picture, such as a menu board
                m["emissiveTexture"] = {"index": order.index(tex)}
        if blend:
            m["alphaMode"] = "BLEND"
        if n == "leaf":
            m["doubleSided"] = True
        if n in UNLIT:
            m["extensions"] = {"KHR_materials_unlit": {}}
        mats.append(m)
    count = 0
    for z in Zone.all:
        prims = []
        for mat, (pos, nrm, uv, col, idx) in z.parts.items():
            p = np.array(pos, "<f4")
            c = np.clip(np.round(np.array(col) * 255), 0, 255).astype("u1")
            c = np.concatenate([c, np.full((len(c), 1), 255, "u1")], 1)
            prims.append({"attributes": {
                "POSITION": accessor(p, 5126, "VEC3", 34962, min=p.min(0).tolist(), max=p.max(0).tolist()),
                "NORMAL": accessor(np.array(nrm, "<f4"), 5126, "VEC3", 34962), "TEXCOORD_0": accessor(np.array(uv, "<f4"), 5126, "VEC2", 34962),
                "COLOR_0": accessor(c, 5121, "VEC4", 34962, normalized=True)},
                "indices": accessor(np.array(idx, "<u4"), 5125, "SCALAR", 34963), "material": names.index(mat)})
            count += len(idx) // 3
        meshes.append({"name": z.name, "primitives": prims})
        nodes.append({"name": z.name, "mesh": len(meshes) - 1})
    g = {"asset": {"version": "2.0", "generator": script}, "scene": 0, "scenes": [{"nodes": list(range(len(nodes)))}],
         "nodes": nodes, "meshes": meshes, "materials": mats, **({"extensionsUsed": ["KHR_materials_unlit"]} if UNLIT else {}), "images": images, "textures": [{"source": i, "sampler": 0} for i in range(len(images))],
         "samplers": [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}], "accessors": acc, "bufferViews": views, "buffers": [{"byteLength": len(data)}]}
    js = json.dumps(g, separators=(",", ":")).encode()
    js += b" " * (-len(js) % 4)
    data.extend(b"\0" * (-len(data) % 4))
    OUT.write_bytes(struct.pack("<III", 0x46546C67, 2, 28 + len(js) + len(data)) + struct.pack("<II", len(js), 0x4E4F534A) + js + struct.pack("<II", len(data), 0x4E4942) + bytes(data))
    print(OUT.name, OUT.stat().st_size, "bytes,", count, "triangles,", len(nodes), "zones,", len(solids), "solids")


def current(*names):
    """A picture taken byte for byte from the current model."""
    raw = OUT.read_bytes()
    n = struct.unpack("<I", raw[12:16])[0]
    g = json.loads(raw[20:20 + n])
    i = next(i for i in g["images"] if i.get("name") in names)
    v = g["bufferViews"][i["bufferView"]]
    at = 28 + n + v.get("byteOffset", 0)
    return raw[at:at + v["byteLength"]]


def jpeg(img, q=88):
    out = io.BytesIO()
    img.save(out, "JPEG", quality=q, subsampling=0)
    return out.getvalue()


def main():
    fonts = [a for a in sys.argv[1:4] if a.lower().endswith((".ttf", ".otf"))]
    TONES.extend(tuple(int(COLOURS[k % 16][i:i + 2], 16) / 255 for i in (0, 2, 4)) for k in range(64))
    if len(fonts) == 3:
        art = io.BytesIO()
        recon_cover.cover(fonts[0]).save(art, "JPEG", quality=91, subsampling=0)
        lettering = {"recon": art.getvalue(), "spines": jpeg(spines(*fonts)), "signs": jpeg(signs(fonts[0]))}
    else:
        lettering = {n: current(n) for n in ("recon", "spines", "signs")}
    pictures = {"covers": current("covers", "Folio art editions"), **lettering, "oak": jpeg(oak(512, 3)), "floor": jpeg(oak(1024, 11, 12)), "wear": worn()}
    shell()
    wall_shelves("west shelves", (X0 + 0.012, 0, 10.0), (0, 0, 1), (1, 0, 0), 12, 1.19, ["FICTION", "CRIME", "FANTASY", "SCI-FI", "HISTORY", "BIOGRAPHY", "TRAVEL", "NATURE", "SCIENCE", "MUSIC", "POETRY", "SPORT"])
    wall_shelves("east shelves", (X1 - 0.012, 0, 14.76), (0, 0, 1), (-1, 0, 0), 8, 1.19, ["ART", "DESIGN", "PHOTOGRAPHY", "COOKING", "CHILDREN", "COMICS", "LANGUAGES", "BUSINESS"])
    wall_shelves("back shelves west", (12.62, 0, Z1 - 0.012), (1, 0, 0), (0, 0, -1), 3, 1.22, ["BESTSELLERS", "NEW IN", "FICTION"])
    wall_shelves("back shelves east", (26.72, 0, Z1 - 0.012), (1, 0, 0), (0, 0, -1), 2, 1.35, ["CHILDREN", "COMICS"])
    round_display()
    long_table("west table", 17.16, 16.3, 20.3)
    long_table("east table", 25.84, 16.3, 20.3)
    island(20.1, 22.9, 20.4, ("FANTASY", "BESTSELLERS"))
    back_wall()
    counter()
    reading_corner()
    window_benches()
    sculpture(25.1, 22.55)
    check()
    for plant in later:
        plant()
    write(pictures)
    if "--solids" in sys.argv:
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(solids))


if __name__ == "__main__":
    main()
