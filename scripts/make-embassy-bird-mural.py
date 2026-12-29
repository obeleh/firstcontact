#!/usr/bin/env python3
"""Paints the bird mural on the side wall of Joe's Garage at the Embassy (#552).

    pip install numpy pillow
    python3 scripts/make-embassy-bird-mural.py

Run it from the repository root. Writes assets/embassy-bird-mural.jpg, the
picture on its brickwork, and assets/embassy-bird-mural-normal.png, the relief
of one metre of that brickwork. The brick faces and joints come from
assets/large_red_bricks.jpg and its depth map; the picture is drawn here.
Lengths are in metres from the wall's top left corner, y down.
"""

import math
import random

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

W, H = 15.98, 7.96
WIDE, HIGH = 4096, 2048
OVER = 2  # supersampling
SX, SY = WIDE * OVER / W, HIGH * OVER / H
rng = random.Random(552)


def rgb(h):
    return np.array([(h >> 16) & 255, (h >> 8) & 255, h & 255], dtype=np.float32)


WALL, SHADE, INK = rgb(0x41687A), rgb(0x25333F), rgb(0x17131A)
CREAM, LEMON, GOLD = rgb(0xF3EDB4), rgb(0xE9DB6C), rgb(0xEDB93A)
ORANGE, RUST, RED = rgb(0xE88A35), rgb(0xBF4A2A), rgb(0xB3242C)
MAROON, PLUM = rgb(0x5E1E2B), rgb(0x3A1A2A)
LIME, BLUE, PEACH = rgb(0xCBD36B), rgb(0x7D84AC), rgb(0xF2C08C)


def v(x, y):
    return np.array([x, y], dtype=float)


def turn(a):
    return v(math.cos(math.radians(a)), math.sin(math.radians(a)))


def mix(a, b, t):
    return a + (b - a) * t


def smooth(points, per=14, closed=False):
    """A Catmull-Rom curve through `points`."""
    p = [np.asarray(q, float) for q in points]
    n = len(p)
    out = []
    for i in range(n if closed else n - 1):
        if closed:
            a, b, c, d = p[i - 1], p[i], p[(i + 1) % n], p[(i + 2) % n]
        else:
            b, c = p[i], p[i + 1]
            a = p[i - 1] if i else 2 * b - c
            d = p[i + 2] if i + 2 < n else 2 * c - b
        for k in range(per):
            t = k / per
            out.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t ** 3))
    if not closed:
        out.append(p[-1])
    return np.array(out)


class Layer:
    """Colour and cover, painted from back to front."""

    def __init__(self):
        self.c = np.zeros((HIGH * OVER, WIDE * OVER, 3), np.uint8)
        self.a = np.zeros((HIGH * OVER, WIDE * OVER), np.uint8)

    def fill(self, outline, colour, clip=None):
        """`colour` is one colour, or a function of positions in metres."""
        q = np.asarray(outline) * (SX, SY)
        x0, y0 = np.maximum(np.floor(q.min(0)).astype(int) - 1, 0)
        x1 = min(WIDE * OVER, int(q[:, 0].max()) + 2)
        y1 = min(HIGH * OVER, int(q[:, 1].max()) + 2)
        if x1 <= x0 or y1 <= y0:
            return None
        m = Image.new("1", (int(x1 - x0), int(y1 - y0)))
        ImageDraw.Draw(m).polygon([tuple(r) for r in (q - (x0, y0))], fill=1)
        m = np.asarray(m)
        if clip is not None:
            m = m & clip[y0:y1, x0:x1]
        if callable(colour):
            yy, xx = np.nonzero(m)
            if len(yy):
                self.c[y0:y1, x0:x1][m] = np.clip(colour(np.stack([(xx + x0) / SX, (yy + y0) / SY], 1)), 0, 255)
        else:
            self.c[y0:y1, x0:x1][m] = colour
        self.a[y0:y1, x0:x1][m] = 255
        return (x0, y0, x1, y1), m

    def stroke(self, points, widths, colour, clip=None):
        """A brush line whose width swells and tapers along its length."""
        p = np.asarray(points)
        w = np.interp(np.linspace(0, 1, len(p)), np.linspace(0, 1, len(widths)), widths) / 2
        d = np.gradient(p, axis=0)
        n = np.stack([-d[:, 1], d[:, 0]], 1) / np.maximum(np.linalg.norm(d, axis=1, keepdims=True), 1e-9)
        self.fill(np.concatenate([p + n * w[:, None], (p - n * w[:, None])[::-1]]), colour, clip)

    def mask(self, outline):
        m = np.zeros(self.a.shape, bool)
        i = Image.new("1", (WIDE * OVER, HIGH * OVER))
        ImageDraw.Draw(i).polygon([tuple(r) for r in np.asarray(outline) * (SX, SY)], fill=1)
        m |= np.asarray(i)
        return m


def fade(a, b, stops):
    """Colours blending along the line from `a` to `b`."""
    d = b - a
    s = np.array(stops)
    at = np.linspace(0, 1, len(s))

    def paint(p):
        t = np.clip(((p - a) @ d) / (d @ d), 0, 1)
        return np.stack([np.interp(t, at, s[:, k]) for k in range(3)], 1)
    return paint


def feather(lay, base, direction, length, width, bend, stops, line=0.02, streaks=3, blunt=0.75, vein=INK):
    """One vane: outline, blended paint, a lit edge and brushed barbs."""
    f = turn(direction)
    s = v(-f[1], f[0])
    t = 1 - (1 - np.linspace(0, 1, 34)) ** 1.8  # closer together at the round tip
    spine = base + np.outer(t * length, f) + np.outer(bend * length * t ** 2, s)
    half = width / 2 * (0.34 + 0.66 * np.sin(np.pi / 2 * np.clip(t / blunt, 0, 1))) * np.sqrt(np.clip(1 - ((t - blunt) / (1.0001 - blunt)).clip(0) ** 2, 0, 1))
    d = np.gradient(spine, axis=0)
    n = np.stack([-d[:, 1], d[:, 0]], 1) / np.linalg.norm(d, axis=1, keepdims=True)
    rounded = np.sqrt(np.clip(1 - ((t - blunt) / (1.0001 - blunt)).clip(0) ** 2, 0, 1))[:, None]

    def shape(grow, lo=-1.0, hi=1.0):
        over = f * grow * (1 - rounded)
        a = spine + over + n * (half * hi)[:, None] + n * grow * rounded
        b = spine + over + n * (half * lo)[:, None] - n * grow * rounded
        return np.concatenate([a, b[::-1]])

    lay.fill(shape(line), INK)
    lay.fill(shape(0), fade(base, spine[-1], stops))
    light = [mix(c, CREAM, 0.45) for c in stops]
    edge = np.concatenate([spine + n * (half * 0.88)[:, None], (spine + n * (half * 0.42)[:, None])[::-1]])
    lay.fill(edge[4:-4], fade(base, spine[-1], light))
    dark = [mix(c, MAROON, 0.45) for c in stops]
    lay.fill(np.concatenate([spine + n * (half * -0.95)[:, None], (spine + n * (half * -0.6)[:, None])[::-1]])[3:-3], fade(base, spine[-1], dark))
    for k in range(streaks):
        u = -0.5 + (k + 0.5) / streaks * 1.0
        reach = rng.uniform(0.45, 0.8)
        m = int(len(t) * reach)
        lay.stroke(spine[:m] + n[:m] * (half[:m] * u)[:, None], [width * 0.10, width * 0.07, 0.0], vein)


def wing(lay, shoulder, arm, reach, first, last, long, short, rows, count=13, hand=1):
    """Flight feathers fanned from a bent arm, then rows of coverts over them.

    Angles are in degrees on the wall. `hand` is 1 when the feathers turn
    clockwise from the leading edge towards the body.
    """
    wrist = shoulder + turn(arm) * reach
    for r, (size, stops, inner, blunt, streaks) in enumerate(rows):
        n = max(5, round(count * (1 - 0.16 * r)))
        for i in range(n - 1, -1, -1):
            s = i / (n - 1)
            k = min(1, max(0, (s - 0.30) / 0.70))
            base = mix(wrist, shoulder, k * 0.92) + turn(first) * (-0.02 * long)
            a = first + (last - first) * s ** 0.85
            span = (long + (short - long) * (3 * s * s - 2 * s ** 3)) * size * rng.uniform(0.96, 1.04)
            wide = (long * 0.135 + 0.05) * (0.92 if r == 0 else 0.80)
            c = [mix(p, q, s) for p, q in zip(stops, inner)]
            feather(lay, base, a, span, wide, 0.10 * hand, c, 0.017 if r == 0 else 0.014, streaks, blunt)
    # The leading edge: a dark swelling arm with a light lick along it.
    out = wrist + turn(first) * long * 0.42
    bow = smooth([shoulder, mix(shoulder, wrist, 0.5) - turn(last) * 0.05 * long, wrist - turn(last) * 0.045 * long, out])
    lay.stroke(bow, [0.17 * reach + 0.08, 0.22 * reach + 0.05, 0.16 * reach + 0.03, 0.0], INK)
    lay.stroke(bow, [0.12 * reach + 0.05, 0.16 * reach + 0.03, 0.10 * reach + 0.01, 0.0], fade(shoulder, out, [RUST, MAROON, PLUM]))
    lay.stroke(bow[4:-8] - turn(last) * 0.022 * long, [0.0, 0.045 * reach + 0.012, 0.0], fade(shoulder, out, [PEACH, ORANGE, RUST]))


def leaf(lay, a, b, bow, width, colour, curl=0.0):
    """A blade with a drawn-out tip, a midrib and one shaded half."""
    a, b = np.asarray(a, float), np.asarray(b, float)
    d = b - a
    s = v(-d[1], d[0])
    spine = smooth([a, a + d * 0.35 + s * bow, a + d * 0.72 + s * bow * 0.8, b, b + d * curl * 0.5 - s * curl][: 5 if curl else 4])
    t = np.linspace(0, 1, len(spine))
    half = width / 2 * np.sin(np.pi * t ** 0.8) ** 1.3 + 0.007 * (1 - t)
    g = np.gradient(spine, axis=0)
    n = np.stack([-g[:, 1], g[:, 0]], 1) / np.maximum(np.linalg.norm(g, axis=1, keepdims=True), 1e-9)
    lay.fill(np.concatenate([spine + n * half[:, None], (spine - n * half[:, None])[::-1]]), fade(a, b, [mix(colour, INK, 0.25), colour, mix(colour, CREAM, 0.35)]))
    lay.fill(np.concatenate([spine, (spine - n * half[:, None])[::-1]]), fade(a, b, [mix(colour, INK, 0.5), mix(colour, INK, 0.22), colour]))
    lay.stroke(spine, [0.012, 0.010, 0.004], mix(colour, INK, 0.7))


def swirl(lay, points, width, colour):
    lay.stroke(smooth(points, 24), [0.0, width * 0.7, width, width * 0.6, 0.0], colour)


class Bird:
    """Body parts in a frame with the beak along +x, one unit long."""

    def __init__(self, at, heading, size, flip=1):
        self.at, self.size, self.flip, self.heading = v(*at), size, flip, heading
        self.f, self.s = turn(heading), turn(heading + 90) * flip

    def p(self, x, y):
        return self.at + (self.f * x + self.s * y) * self.size

    def ps(self, pts):
        return [self.p(*q) for q in pts]

    def angle(self, a):
        return self.heading + a * self.flip

    def wing(self, lay, root, arm, reach, first, last, long, short, rows, count=13):
        k = self.size
        wing(lay, self.p(*root), self.angle(arm), reach * k, self.angle(first), self.angle(last), long * k, short * k, rows, count,
             self.flip * (1 if last > first else -1))

    def fan(self, lay, root, first, last, long, mid, stops, count, width, blunt=0.8, line=0.016):
        """Tail feathers, the outer ones on top."""
        order = sorted(range(count), key=lambda i: abs(i - (count - 1) / 2))
        for i in order:
            s = i / (count - 1)
            edge = abs(2 * s - 1)
            feather(lay, self.p(*root), self.angle(first + (last - first) * s), (mid + (long - mid) * edge ** 1.5) * self.size,
                    width * self.size, 0.08 * (2 * s - 1) * self.flip, stops, line, 2, blunt)

    def body(self, lay, outline, stops, licks, line=0.022):
        curve = smooth(self.ps(outline), 16, True)
        grown = curve + (curve - curve.mean(0)) / np.linalg.norm(curve - curve.mean(0), axis=1, keepdims=True) * line
        lay.fill(grown, INK)
        lay.fill(curve, fade(self.p(-0.5, 0), self.p(0.42, 0), stops))
        clip = lay.mask(curve)
        for pts, widths, colour in licks:
            lay.stroke(smooth(self.ps(pts), 18), [w * self.size for w in widths], colour, clip)
        return clip

    def plumes(self, lay, clip_pts, colours, lengths=(0.13, 0.2), width=0.045):
        """Short overlapping body feathers, laid from the tail forward."""
        for i, (x, y, a) in enumerate(clip_pts):
            feather(lay, self.p(x, y), self.angle(a), rng.uniform(*lengths) * self.size, width * self.size * rng.uniform(0.9, 1.2),
                    rng.uniform(-0.12, 0.12), colours[i % len(colours)], 0.008, 1, 0.6)

    def head(self, lay, centre, r, cap, throat, beak, beak_bend=0.02):
        x, y = centre
        # Beak, in two halves with a glint.
        tip = (x + r * 0.7 + beak, y + beak_bend)
        lay.fill(smooth(self.ps([(x + r * 0.55, y - r * 0.42), (x + r + beak * 0.4, y - r * 0.16 + beak_bend * 0.2), tip,
                                 (x + r + beak * 0.35, y + r * 0.14 + beak_bend * 0.2), (x + r * 0.55, y + r * 0.36)]), 10, True), INK)
        lay.stroke(smooth(self.ps([(x + r * 0.9, y - r * 0.12), (x + r + beak * 0.4, y - r * 0.05 + beak_bend * 0.2), (tip[0] - beak * 0.12, tip[1])])),
                   [0.018 * self.size, 0.012 * self.size, 0], mix(CREAM, BLUE, 0.4))
        ring = smooth(self.ps([(x - r * 1.35, y - r * 0.55), (x - r * 0.3, y - r * 1.02), (x + r * 0.62, y - r * 0.72), (x + r * 1.05, y - r * 0.02),
                               (x + r * 0.6, y + r * 0.66), (x - r * 0.3, y + r * 0.98), (x - r * 1.3, y + r * 0.72)]), 14, True)
        lay.fill(ring + (ring - ring.mean(0)) * 0.05, INK)
        lay.fill(ring, fade(self.p(x - r, y), self.p(x + r, y), cap))
        clip = lay.mask(ring)
        lay.stroke(smooth(self.ps([(x - r * 1.5, y + r * 0.75), (x - r * 0.2, y + r * 0.72), (x + r * 0.95, y + r * 0.35)])),
                   [r * 0.7 * self.size, r * 0.85 * self.size, r * 0.35 * self.size], fade(self.p(x - r, y), self.p(x + r, y), throat), clip)
        for k in range(5):
            o = -0.75 + 0.32 * k
            lay.stroke(smooth(self.ps([(x - r * 1.4, y + r * (o + 0.06)), (x - r * 0.7, y + r * o), (x - r * 0.1, y + r * (o - 0.03))])),
                       [0.0, r * 0.10 * self.size, 0.0], mix(cap[0], INK, 0.55), clip)
        # Eye stripe, eye and catchlight.
        lay.stroke(smooth(self.ps([(x - r * 0.75, y - r * 0.02), (x + r * 0.2, y - r * 0.30), (x + r * 1.0, y - r * 0.12)])),
                   [0.0, r * 0.62 * self.size, r * 0.28 * self.size], INK, clip)
        e = self.p(x + r * 0.22, y - r * 0.26)
        k = r * self.size
        circle = np.stack([np.cos(np.linspace(0, math.tau, 40)), np.sin(np.linspace(0, math.tau, 40))], 1)
        lay.fill(e + circle * k * 0.27, GOLD)
        lay.fill(e + circle * k * 0.19, INK)
        lay.fill(e + v(-0.06, -0.08) * k + circle * k * 0.07, CREAM)


SUNNY = [(1.0, [GOLD, ORANGE, LEMON], [RUST, ORANGE, GOLD], 0.80, 3), (0.60, [RUST, ORANGE, GOLD], [MAROON, RUST, ORANGE], 0.72, 2),
         (0.34, [LEMON, CREAM, CREAM], [ORANGE, GOLD, LEMON], 0.62, 1)]
LEMONY = [(1.0, [GOLD, LEMON, CREAM], [GOLD, LEMON, LEMON], 0.82, 3), (0.62, [RUST, ORANGE, PEACH], [RUST, ORANGE, GOLD], 0.72, 2),
          (0.36, [MAROON, RUST, ORANGE], [MAROON, RUST, PEACH], 0.62, 1)]
LIMEY = [(1.0, [LIME, LEMON, CREAM], [LIME, LIME, LEMON], 0.82, 3), (0.60, [LIME, LEMON, CREAM], [GOLD, LIME, LEMON], 0.72, 2),
         (0.34, [ORANGE, GOLD, LEMON], [RUST, ORANGE, GOLD], 0.62, 1)]
EMBER = [(1.0, [MAROON, RUST, ORANGE], [RUST, ORANGE, GOLD], 0.82, 3), (0.60, [GOLD, ORANGE, RUST], [LEMON, GOLD, ORANGE], 0.72, 2),
         (0.34, [LEMON, CREAM, CREAM], [LIME, LEMON, CREAM], 0.62, 1)]


def hummingbird(lay):
    b = Bird((4.0, 2.95), -62, 2.15)
    b.fan(lay, (-0.40, 0.02), 128, 212, 0.72, 0.62, [RUST, ORANGE, LEMON], 9, 0.13)
    b.fan(lay, (-0.36, 0.02), 136, 206, 0.44, 0.40, [MAROON, ORANGE, CREAM], 7, 0.12)
    b.wing(lay, (0.12, -0.14), -112, 0.34, -78, -196, 1.16, 0.52, SUNNY, 13)
    b.body(lay, [(-0.52, 0.02), (-0.36, -0.15), (-0.08, -0.21), (0.20, -0.14), (0.42, -0.07), (0.46, 0.05), (0.30, 0.14), (0.0, 0.25), (-0.30, 0.20)],
           [ORANGE, GOLD, GOLD, LEMON, CREAM],
           [([(-0.50, 0.10), (-0.20, 0.24), (0.14, 0.19)], [0.02, 0.12, 0.0], ORANGE), ([(-0.55, -0.06), (-0.22, -0.02), (0.10, -0.12), (0.34, -0.06)], [0.10, 0.16, 0.08, 0], RUST),
            ([(-0.5, -0.12), (-0.2, -0.13), (0.12, -0.17)], [0.08, 0.10, 0.0], MAROON), ([(-0.42, 0.05), (-0.15, 0.10), (0.02, 0.05)], [0, 0.05, 0], LEMON),
            ([(-0.34, 0.16), (-0.12, 0.16), (0.08, 0.10)], [0, 0.035, 0], CREAM), ([(-0.30, 0.03), (-0.05, 0.03), (0.16, -0.05)], [0, 0.03, 0], RED)])
    for x, y in ((0.36, 0.07), (0.30, 0.03), (0.28, 0.10), (0.22, 0.06), (0.20, 0.13), (0.14, 0.09), (0.11, 0.16), (0.05, 0.13), (0.24, -0.01)):
        lay.stroke(smooth(b.ps([(x + 0.028, y - 0.004), (x, y), (x - 0.028, y + 0.008)])), [0, 0.032, 0], INK)
    b.plumes(lay, [(-0.18 + 0.06 * k, -0.15 + 0.012 * (k % 3), 168 + 7 * (k % 4)) for k in range(6)], [[MAROON, RUST, ORANGE], [PLUM, MAROON, RUST]])
    b.wing(lay, (0.06, -0.10), 192, 0.30, 206, 128, 0.98, 0.42, LEMONY, 11)
    b.head(lay, (0.50, -0.01), 0.115, [PLUM, INK, BLUE], [LEMON, CREAM, CREAM], 0.36, -0.03)


def swallow(lay):
    b = Bird((8.05, 4.1), 5, 2.3)
    # Forked tail: a lace of pale cells between two long streamers.
    for y, e in ((-1, -0.62), (1, 0.70)):
        lay.stroke(smooth(b.ps([(-0.36, y * 0.05), (-0.72, y * 0.24), (-1.12, e * 0.75), (-1.72, e * 0.92), (-2.2, e * 0.62)]), 24), [0.13, 0.16, 0.10, 0.045, 0.0], INK)
        lay.stroke(smooth(b.ps([(-0.44, y * 0.09), (-0.74, y * 0.265), (-1.08, e * 0.73), (-1.5, e * 0.86)]), 24), [0.0, 0.05, 0.03, 0.0], PEACH)
    b.fan(lay, (-0.38, 0.0), 146, 214, 0.62, 0.50, [INK, PLUM, PEACH], 11, 0.115, 0.86, 0.02)
    b.fan(lay, (-0.36, 0.0), 152, 208, 0.36, 0.33, [PLUM, MAROON, RUST], 7, 0.10, 0.7)
    b.wing(lay, (0.14, -0.11), -78, 0.42, -96, -186, 1.12, 0.52, LEMONY, 15)
    b.wing(lay, (0.14, 0.11), 82, 0.44, 84, 184, 1.12, 0.50, SUNNY, 15)
    b.body(lay, [(-0.50, 0.0), (-0.34, -0.10), (-0.05, -0.145), (0.22, -0.13), (0.42, -0.08), (0.44, 0.07), (0.22, 0.13), (-0.05, 0.145), (-0.34, 0.10)],
           [PLUM, MAROON, mix(MAROON, PEACH, 0.35), mix(RUST, CREAM, 0.45)],
           [([(-0.5, y), (-0.1, y * 1.5), (0.4, y)], [0.0, 0.035, 0.0], c) for y, c in ((-0.08, PEACH), (-0.045, INK), (-0.01, mix(MAROON, CREAM, 0.5)), (0.03, INK), (0.065, PEACH))])
    b.plumes(lay, [(-0.40 + 0.075 * (k // 3), (-0.075, 0.0, 0.075)[k % 3], 180 + (14, 0, -14)[k % 3]) for k in range(27)],
             [[INK, MAROON, mix(MAROON, PEACH, 0.6)], [PLUM, mix(MAROON, CREAM, 0.3), PEACH], [INK, PLUM, MAROON]], (0.14, 0.2), 0.055)
    b.head(lay, (0.50, 0.0), 0.12, [mix(MAROON, CREAM, 0.45), PEACH, GOLD], [MAROON, RED, RED], 0.10, 0.02)


def diver(lay):
    b = Bird((12.15, 3.05), 38, 1.98)
    for y, e in ((-1, -0.12), (1, 0.30)):
        lay.stroke(smooth(b.ps([(-0.36, y * 0.03), (-0.85, y * 0.10), (-1.30, e), (-1.72, e * 1.8)]), 24), [0.10, 0.09, 0.04, 0.0], INK)
        lay.stroke(smooth(b.ps([(-0.45, y * 0.035), (-0.85, y * 0.105), (-1.25, e * 0.96)]), 24), [0.0, 0.03, 0.0], CREAM)
    b.fan(lay, (-0.34, 0.0), 160, 200, 0.52, 0.42, [RUST, PEACH, CREAM], 7, 0.12)
    b.wing(lay, (0.12, -0.12), -106, 0.36, -112, -196, 1.10, 0.48, EMBER, 13)
    b.wing(lay, (0.10, 0.12), 118, 0.40, 142, 206, 1.24, 0.50, LIMEY, 13)
    b.body(lay, [(-0.48, 0.0), (-0.32, -0.12), (-0.02, -0.18), (0.24, -0.14), (0.42, -0.07), (0.43, 0.07), (0.24, 0.15), (-0.02, 0.18), (-0.32, 0.12)],
           [RUST, LIME, LEMON, LEMON, LIME],
           [([(-0.5, y), (-0.05, y * 1.7), (0.40, y * 0.8)], [0.0, 0.03, 0.0], c) for y, c in ((-0.09, CREAM), (-0.05, mix(LIME, INK, 0.45)), (0.0, CREAM), (0.05, mix(LIME, INK, 0.45)), (0.09, GOLD))])
    b.plumes(lay, [(-0.36 + 0.08 * (k // 3), (-0.09, 0.0, 0.09)[k % 3], 180 + (12, 0, -12)[k % 3]) for k in range(18)],
             [[LIME, LEMON, CREAM], [mix(LIME, INK, 0.3), LIME, LEMON], [RUST, GOLD, LEMON]], (0.15, 0.2), 0.06)
    b.head(lay, (0.50, 0.0), 0.115, [mix(INK, BLUE, 0.35), MAROON, RED], [RUST, RED, RED], 0.13, 0.0)


def finch(lay):
    b = Bird((13.45, 5.75), -146, 1.5, -1)
    for e in (-0.10, 0.16):
        lay.stroke(smooth(b.ps([(-0.38, e * 0.2), (-0.85, e), (-1.25, e * 2.6)]), 24), [0.10, 0.09, 0.0], INK)
    b.fan(lay, (-0.34, 0.0), 166, 196, 0.50, 0.42, [MAROON, LIME, LEMON], 6, 0.13)
    b.wing(lay, (0.10, -0.12), -112, 0.36, -128, -202, 1.05, 0.46, EMBER, 11)
    b.wing(lay, (0.10, 0.12), 84, 0.36, 78, 176, 1.12, 0.46, SUNNY, 12)
    b.body(lay, [(-0.48, 0.0), (-0.30, -0.13), (0.0, -0.18), (0.26, -0.14), (0.42, -0.07), (0.43, 0.07), (0.26, 0.15), (0.0, 0.18), (-0.30, 0.13)],
           [LIME, LEMON, LEMON, GOLD, RUST],
           [([(-0.46, y), (-0.05, y * 1.6), (0.36, y * 0.8)], [0.0, 0.035, 0.0], c) for y, c in ((-0.08, mix(LIME, INK, 0.4)), (-0.02, CREAM), (0.04, mix(LIME, INK, 0.4)), (0.09, GOLD))])
    b.plumes(lay, [(0.10 + 0.07 * (k // 3), (-0.08, 0.0, 0.08)[k % 3], 180 + (14, 0, -14)[k % 3]) for k in range(12)], [[MAROON, RED, ORANGE], [MAROON, RED, RED]], (0.12, 0.17), 0.06)
    b.head(lay, (0.50, 0.0), 0.13, [RED, RED, RUST], [MAROON, RED, ORANGE], 0.13, 0.0)


def flourishes(lay):
    """Leaves and tendrils that ride the air round the birds."""
    for pts, w, c in (
        ([(0.2, 6.25), (1.3, 6.75), (2.0, 6.0), (1.2, 5.35), (0.55, 5.75)], 0.05, INK),
        ([(8.7, 6.6), (9.5, 7.35), (10.7, 7.15), (11.2, 6.45), (10.6, 6.1)], 0.055, INK),
        ([(9.0, 0.45), (9.35, 1.3), (10.1, 1.75), (10.5, 1.4), (10.2, 1.05)], 0.045, CREAM),
        ([(14.6, 1.2), (15.25, 1.9), (15.2, 2.8), (14.7, 2.95), (14.65, 2.55)], 0.045, LEMON),
        ([(5.2, 0.5), (5.75, 1.0), (5.7, 1.6), (5.3, 1.6)], 0.035, LEMON), ([(14.3, 7.4), (15.0, 7.1), (15.45, 6.4), (15.2, 6.05)], 0.04, INK),
        ([(0.35, 3.3), (0.75, 3.95), (1.5, 4.0), (1.6, 3.55)], 0.035, LEMON)):
        swirl(lay, pts, w, c)
    for a, b, bow, w, c, curl in (
        ((0.35, 1.5), (1.15, 0.75), -0.22, 0.26, LIME, 0.15), ((0.95, 2.05), (0.3, 2.75), 0.25, 0.24, LEMON, 0.12), ((5.1, 0.35), (5.95, 0.85), 0.2, 0.26, BLUE, 0.1),
        ((5.35, 2.05), (5.05, 2.75), -0.25, 0.20, BLUE, 0.1), ((8.75, 1.0), (9.3, 1.75), 0.24, 0.26, BLUE, 0.12), ((9.55, 0.4), (10.35, 0.55), -0.25, 0.22, LEMON, 0.15),
        ((9.25, 3.9), (9.95, 3.55), 0.22, 0.24, BLUE, -0.12), ((9.55, 5.05), (9.2, 5.75), 0.25, 0.2, LIME, 0.12), ((10.3, 5.35), (10.85, 5.9), -0.22, 0.26, BLUE, 0.12),
        ((14.1, 0.55), (14.95, 0.7), -0.25, 0.26, ORANGE, 0.12), ((15.45, 1.1), (15.1, 1.75), 0.25, 0.22, LEMON, 0.1), ((14.75, 3.6), (15.5, 3.95), -0.24, 0.26, LIME, 0.12),
        ((15.35, 4.6), (14.95, 5.1), 0.22, 0.2, RED, 0.1), ((0.35, 4.7), (0.95, 4.35), 0.2, 0.22, BLUE, 0.1), ((0.75, 7.2), (1.55, 6.95), -0.2, 0.24, ORANGE, 0.1),
        ((4.1, 6.55), (4.85, 6.95), 0.22, 0.24, ORANGE, 0.1), ((4.35, 5.5), (4.95, 5.9), -0.2, 0.2, LEMON, 0.1), ((9.0, 7.0), (9.65, 6.65), 0.24, 0.24, LEMON, 0.1),
        ((11.55, 7.25), (12.2, 7.45), -0.24, 0.22, LIME, 0.1), ((10.85, 4.45), (11.35, 4.9), 0.22, 0.2, LEMON, 0.1), ((12.9, 7.45), (13.5, 7.15), 0.2, 0.2, RED, 0.1),
        ((13.6, 1.2), (13.95, 1.75), 0.25, 0.18, BLUE, 0.1), ((15.3, 7.0), (15.65, 7.5), -0.2, 0.18, PLUM, 0.05), ((5.75, 7.0), (6.3, 7.35), 0.2, 0.18, PLUM, 0.05)):
        leaf(lay, a, b, bow, w, c, curl)
    for _ in range(26):
        x, y, a = rng.uniform(0.3, 15.6), rng.uniform(0.4, 7.5), rng.uniform(0, 360)
        d = turn(a) * rng.uniform(0.12, 0.26)
        leaf(lay, (x, y), (x + d[0], y + d[1]), 0.18, 0.07, rng.choice((LEMON, LIME, PLUM, RED, BLUE)))


def noise(shape, cell, seed):
    g = np.random.default_rng(seed).random((int(shape[0] / cell) + 3, int(shape[1] / cell) + 3)).astype(np.float32)
    im = Image.fromarray(g).resize((shape[1], shape[0]), Image.BICUBIC)
    return np.asarray(im)


def main():
    back, birds = Layer(), Layer()
    flourishes(back)
    for draw in (hummingbird, diver, swallow, finch):
        draw(birds)

    def down(a):
        im = Image.fromarray(a)
        return np.asarray(im.resize((WIDE, HIGH), Image.LANCZOS)).astype(np.float32)

    def cover(lay):
        a = down(lay.a) / 255
        # Average only painted samples, so edges keep their colour.
        c = np.stack([down(np.where(lay.a > 0, lay.c[..., k], 0).astype(np.uint8)) for k in range(3)], 2)
        return a[..., None], c

    shape = (HIGH, WIDE)
    broad = noise(shape, 700, 1) * 0.6 + noise(shape, 220, 2) * 0.4
    art = WALL * (0.90 + 0.2 * broad[..., None])
    a0, c0 = cover(back)
    a1, c1 = cover(birds)

    def cast(a, dx, dy, blur):
        im = Image.fromarray((a[..., 0] * 255).astype(np.uint8))
        k = Image.new("L", im.size)
        k.paste(im, (int(dx * WIDE / W), int(dy * HIGH / H)))
        return np.asarray(k.filter(ImageFilter.GaussianBlur(blur))).astype(np.float32)[..., None] / 255

    art = art + (SHADE - art) * 0.62 * cast(a0, -0.10, 0.10, 2)
    art = art + (SHADE - art) * 0.90 * cast(a1, -0.36, 0.34, 2.5)
    art = art * (1 - a0) + c0
    art = art * (1 - a1) + c1

    # The brickwork: one metre repeats across the wall, as on the shops.
    brick = Image.open("assets/large_red_bricks.jpg").convert("RGB")
    deep = Image.open("assets/large_red_bricks-depth.png").convert("L")
    fine = np.asarray(brick.resize((1024, 1024), Image.LANCZOS)).astype(np.float32)
    depth = np.asarray(deep.resize((1024, 1024), Image.LANCZOS)).astype(np.float32) / 255
    lum = fine.mean(2)
    wrap = Image.fromarray(np.tile(lum, (3, 3)).astype(np.uint8)).filter(ImageFilter.GaussianBlur(26))
    rough = lum / np.maximum(np.asarray(wrap)[1024:2048, 1024:2048], 1) - 1

    xs = ((np.arange(WIDE) + 0.5) / WIDE * W * 1024).astype(int) % 1024
    ys = ((np.arange(HIGH) + 0.5) / HIGH * H * 1024).astype(int) % 1024

    def lay_bricks(tile):
        # Average each texel's footprint before sampling the repeat.
        t = np.stack([np.roll(tile, (j, i), (0, 1)) for j in (-1, 0, 1, 2) for i in (-1, 0, 1, 2)]).mean(0)
        return t[ys][:, xs]

    joint = np.clip((lay_bricks(depth) - 0.22) / 0.5, 0, 1)
    art *= (1 - 0.24 * joint + 0.24 * lay_bricks(rough) * (1 - joint))[..., None]
    # Each brick took the paint a little differently.
    per = np.random.default_rng(9).random((97, 97))
    row = (np.arange(HIGH) / HIGH * H * 12).astype(int)
    col = np.arange(WIDE) / WIDE * W * 4.5
    tone = np.stack([per[r][(col + 0.5 * (r % 2)).astype(int) % 97] for r in range(97)])[row % 97]
    art *= (0.975 + 0.05 * tone)[..., None]
    # Weather: paint worn off a few brick faces, and grime along the foot.
    raw = np.stack([lay_bricks(fine[..., k]) for k in range(3)], 2) * 0.8
    worn = noise(shape, 9, 4) * 0.5 + noise(shape, 34, 5) * 0.35 + noise(shape, 420, 6) * 0.35 + 0.10 * lay_bricks(rough)
    foot = np.clip((np.arange(HIGH) / HIGH * H - 6.9) / 1.06, 0, 1)[:, None]
    chip = np.clip((worn + 0.10 * foot - 0.985) / 0.025, 0, 1)[..., None]
    art = art * (1 - 0.85 * chip) + raw * 0.85 * chip
    streak = np.asarray(Image.fromarray(np.random.default_rng(8).random((6, WIDE // 14)).astype(np.float32)).resize((WIDE, HIGH), Image.BICUBIC))
    dirt = np.clip(foot ** 1.6 * (0.55 + 0.5 * broad) + 0.10 * np.clip(streak - 0.62, 0, 1), 0, 0.6)[..., None]
    art = art * (1 - dirt) + rgb(0x3E382F) * dirt
    Image.fromarray(np.clip(art, 0, 255).astype(np.uint8)).save("assets/embassy-bird-mural.jpg", quality=90, subsampling=0)

    # Relief of the same metre of bricks: 9 mm joints under a coat of paint.
    height = -depth * 0.009 + rough * 0.0012
    dx = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) * 512 * 1.15
    dy = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) * 512 * 1.15
    n = np.stack([-dx, dy, np.ones_like(dx)], 2)
    n /= np.linalg.norm(n, axis=2, keepdims=True)
    Image.fromarray(np.round((n * 0.5 + 0.5) * 255).astype(np.uint8)).save("assets/embassy-bird-mural-normal.png", optimize=True)


if __name__ == "__main__":
    main()
