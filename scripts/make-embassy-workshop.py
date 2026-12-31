#!/usr/bin/env python3
"""The inside of Joe's Garage: assets/embassy-workshop.glb.

    python3 scripts/make-embassy-workshop.py INTER.ttf SLAB.ttf [--solids FILE]   (numpy and pillow; from the repository root)

White painted brick over a grey dado, blue steel columns and beams with strip
lights between them, tool cabinets down both sides, a lift, wheels on the back
wall and the clutter of a shop that works on old cars. Map coordinates. The
bronze strips at the doors of Joe's and of Luigi's next door are here too.
"""

import importlib.util
import json
import math
import random
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, HERE / file)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


kit = load("bookstore", "make-embassy-bookstore.py")
turned = load("classic", "make-embassy-classic-car.py").turned
V, Y, rot, shade = kit.V, kit.Y, kit.rot, kit.shade
kit.OUT = HERE.parent / "assets" / "embassy-workshop.glb"
kit.ORIGIN = np.array([-26.7, 0.0, 17.0])
kit.MATERIALS = {
    "wall": ("wall", 0, 0.75, None), "floor": ("floor", 0, 0.42, None), "oak": ("oak", 0, 0.6, None), "print": ("print", 0, 0.6, None),
    "paint": (None, 0.1, 0.38, None), "plain": (None, 0, 0.8, None), "steel": (None, 0.8, 0.35, None), "rubber": (None, 0, 0.85, None),
    "lamp": (None, 0, 0.5, (1.0, 0.97, 0.90)), "bronze": (None, 0.8, 0.4, None), "gloss": (None, 0.0, 0.15, None),
}
X0, X1, Z0, Z1, F, CEIL = -30.8, -22.6, 9.4, 24.6, 0.032, 5.0
BLUE, NAVY, RED, GREEN = (0.10, 0.27, 0.50), (0.07, 0.15, 0.28), (0.62, 0.07, 0.06), (0.10, 0.36, 0.24)
GREY, PALE, DARK, STEEL, YELLOW = (0.45, 0.47, 0.49), (0.88, 0.88, 0.86), (0.05, 0.052, 0.056), (0.72, 0.73, 0.74), (0.90, 0.68, 0.08)
BAYS = (10.6, 13.8, 17.0, 20.2, 23.4)  # the steel frames
rng = random.Random(552)
EAST, WEST, NORTH = rot(math.pi / 2), rot(-math.pi / 2), rot(math.pi)  # local z into the room from the west, east and south walls


# ---------------------------------------------------------------- pictures
def wall_picture(n=1024):
    """Two metres of brick under many coats of white paint."""
    rows, across = 24, 8
    y, x = np.mgrid[0:n, 0:n] / n
    r = (y * rows).astype(int)
    u = x * across + 0.5 * (r % 2)
    fx, fy = np.minimum(u % 1, 1 - u % 1) * 0.25, np.minimum(y * rows % 1, 1 - y * rows % 1) * 0.0833
    wob = 0.0035 * (kit.noise(n, n, 60, 60, 3) - 0.5)
    d = np.minimum(fx, fy) + wob
    joint = np.clip(1 - d / 0.0075, 0, 1)
    tone = np.random.default_rng(5).uniform(-0.018, 0.018, (rows, across + 1))[r, u.astype(int) % across]
    img = 0.86 + tone + 0.05 * (kit.noise(n, n, 5, 5, 1) - 0.5) + 0.04 * (kit.noise(n, n, 140, 140, 2) - 0.5) - 0.17 * joint
    img += 0.05 * np.clip(1 - np.abs(y * rows % 1 - 0.13) / 0.05, 0, 1) * (1 - joint)  # light on each upper edge
    return Image.fromarray((np.clip(img[..., None] * np.array([1.0, 0.99, 0.965]), 0, 1) * 255).astype("u1"))


def floor_picture(w=1104, h=2048):
    """The whole floor, 8.2 by 15.2 m: grey coating with wear, tyre marks and old oil."""
    ppm = w / 8.2
    g = 0.50 + 0.07 * (kit.noise(w, h, 5, 9, 1) - 0.5) + 0.05 * (kit.noise(w, h, 40, 74, 2) - 0.5) + 0.035 * (np.random.default_rng(1).random((h, w)) - 0.5)
    yy, xx = np.mgrid[0:h, 0:w] / ppm
    for c in (4.1 - 0.68, 4.1 + 0.68):  # where the wheels run
        g -= 0.07 * np.exp(-((xx - c + 0.05 * np.sin(yy * 0.7)) / 0.13) ** 2) * np.clip(kit.noise(w, h, 9, 60, 3) * 1.5, 0, 1) * (yy < 10)
    scuff = np.clip(kit.noise(w, h, 70, 20, 7) * kit.noise(w, h, 9, 14, 8) - 0.42, 0, 1) * 3
    img = np.repeat((g + 0.08 * scuff)[..., None], 3, 2) * np.array([0.98, 1.0, 1.02])
    r = random.Random(8)
    blot = kit.noise(w, h, 30, 56, 9) - 0.5
    for cx, cy, s in ((4.1, 7.6, 0.45), (4.4, 8.3, 0.22), (3.5, 3.2, 0.16), (1.2, 10.2, 0.28), (7.0, 9.1, 0.25), (2.2, 13.4, 0.3), (6.3, 13.0, 0.18), *((r.uniform(0.6, 7.6), r.uniform(0.6, 14.6), r.uniform(0.02, 0.07)) for _ in range(34))):
        q = np.hypot(xx - cx, (yy - cy) * 1.15) / s + blot * 1.3
        img *= (1 - 0.52 * np.clip(1.25 - q, 0, 1) ** 0.8)[..., None]
    lines = Image.new("L", (w, h), 0)
    d = ImageDraw.Draw(lines)
    m = lambda *v: tuple(int(q * ppm) for q in v)  # noqa: E731
    for a in (m(1.72, 0.0, 1.80, 11.6), m(6.40, 0.0, 6.48, 11.6), m(1.72, 11.6, 6.48, 11.68)):  # the walkway's yellow edge
        d.rectangle(a, fill=255)
    worn = np.asarray(lines, float) / 255 * np.clip(1.5 - 1.5 * kit.noise(w, h, 60, 110, 12) * kit.noise(w, h, 7, 12, 13) * 2, 0.15, 0.9)
    img = img * (1 - worn[..., None]) + np.array([0.80, 0.60, 0.10]) * worn[..., None]
    return Image.fromarray((np.clip(img, 0, 1) * 255).astype("u1"))


CELLS = {"calendar": (0, 0, 400, 620), "tyres": (400, 0, 800, 560), "race": (800, 0, 1200, 560), "safety": (1200, 0, 1536, 440), "photo1": (0, 640, 320, 860), "photo2": (330, 640, 650, 860), "photo3": (660, 640, 980, 860),
         "clock": (1000, 600, 1300, 900), "label1": (1310, 600, 1530, 700), "label2": (1310, 710, 1530, 810), "label3": (1310, 820, 1530, 920), "danger": (1200, 450, 1536, 590), "gauge": (0, 880, 200, 1080), "plate": (210, 880, 960, 1060)}


def print_picture(sans, slab):
    img = Image.new("RGB", (1536, 1088), (240, 238, 230))
    d = ImageDraw.Draw(img)
    F = lambda s, f=sans: ImageFont.truetype(f, s)  # noqa: E731

    def car(cx, cy, w, body, ground=None):
        h = w * 0.24
        d.polygon([(cx - w * .5, cy), (cx - w * .49, cy - h * .5), (cx - w * .30, cy - h * .72), (cx - w * .12, cy - h * .78), (cx - w * .02, cy - h * 1.25), (cx + w * .14, cy - h * 1.32), (cx + w * .32, cy - h * .82), (cx + w * .48, cy - h * .62), (cx + w * .5, cy)], fill=body)
        d.polygon([(cx - w * .07, cy - h * .80), (cx + w * .0, cy - h * 1.17), (cx + w * .13, cy - h * 1.21), (cx + w * .25, cy - h * .82)], fill=(40, 48, 56))
        for q in (-.31, .30):
            r = w * .083
            d.ellipse((cx + q * w - r, cy - r * .85, cx + q * w + r, cy + r * 1.15), fill=(22, 22, 24))
            d.ellipse((cx + q * w - r * .55, cy - r * .40, cx + q * w + r * .55, cy + r * .70), fill=(190, 192, 195))

    x0, y0, x1, y1 = CELLS["calendar"]
    d.rectangle((x0, y0, x1, y0 + 300), fill=(231, 182, 92))
    d.ellipse((250, 40, 350, 140), fill=(246, 226, 170))
    d.rectangle((x0, 215, x1, 300), fill=(128, 92, 62))
    car(195, 245, 300, (150, 34, 30))
    d.text((200, 340), "JOE'S GARAGE", font=F(40, slab), fill=(30, 40, 60), anchor="mm")
    for k in range(35):
        a, b = 38 + (k % 7) * 54, 395 + (k // 7) * 44
        if 2 <= k < 33:
            d.text((a, b), str(k - 1), font=F(24), fill=(170, 30, 30) if k % 7 > 4 else (40, 40, 44), anchor="mm")
    d.rectangle((x0, y0, x1 - 1, y1 - 1), outline=(120, 118, 110), width=3)
    x0, y0, x1, y1 = CELLS["tyres"]
    d.rectangle((x0, y0, x1, y1), fill=(24, 58, 96))
    d.ellipse((490, 150, 710, 370), fill=(18, 18, 20)); d.ellipse((540, 200, 660, 320), fill=(206, 208, 210)); d.ellipse((585, 245, 615, 275), fill=(60, 60, 64))
    d.text((600, 80), "NEW TYRES", font=F(58, slab), fill=(245, 214, 90), anchor="mm")
    d.text((600, 440), "FITTED WHILE", font=F(44, slab), fill=(240, 238, 230), anchor="mm"); d.text((600, 495), "YOU WAIT", font=F(44, slab), fill=(240, 238, 230), anchor="mm")
    x0, y0, x1, y1 = CELLS["race"]
    d.rectangle((x0, y0, x1, y1), fill=(188, 52, 38))
    for k in range(12):
        for j in range(2):
            if (k + j) % 2:
                d.rectangle((800 + k * 34, 470 + j * 34, 834 + k * 34, 504 + j * 34), fill=(240, 236, 226))
    d.polygon([(800, 380), (1200, 300), (1200, 420), (800, 440)], fill=(70, 66, 64))
    car(1000, 372, 310, (238, 232, 216))
    d.text((1000, 80), "HILL CLIMB", font=F(62, slab), fill=(246, 238, 216), anchor="mm"); d.text((1000, 145), "SUNDAY 9 JUNE", font=F(36), fill=(246, 238, 216), anchor="mm")
    x0, y0, x1, y1 = CELLS["safety"]
    d.rectangle((x0, y0, x1, y1), fill=(22, 92, 160))
    d.ellipse((1300, 40, 1436, 176), fill=(245, 245, 245)); d.ellipse((1328, 82, 1364, 118), outline=(22, 92, 160), width=9); d.ellipse((1372, 82, 1408, 118), outline=(22, 92, 160), width=9); d.line((1362, 98, 1374, 98), fill=(22, 92, 160), width=8)
    for k, t in enumerate(("WEAR EYE", "PROTECTION")):
        d.text((1368, 260 + k * 60), t, font=F(46), fill=(245, 245, 245), anchor="mm", stroke_width=1, stroke_fill=(245, 245, 245))
    x0, y0, x1, y1 = CELLS["danger"]
    d.rectangle((x0, y0, x1, y1), fill=(246, 200, 20)); d.polygon([(1230, 570), (1290, 465), (1350, 570)], fill=(20, 20, 20)); d.polygon([(1296, 484), (1272, 528), (1290, 528), (1280, 562), (1310, 514), (1292, 514)], fill=(246, 200, 20))
    d.text((1440, 500), "400 V", font=F(50), fill=(20, 20, 20), anchor="mm"); d.text((1440, 550), "DANGER", font=F(34), fill=(20, 20, 20), anchor="mm")
    for n, (sky, land, c) in {"photo1": ((206, 200, 186), (150, 142, 128), (72, 70, 68)), "photo2": ((214, 206, 190), (120, 114, 104), (225, 220, 210)), "photo3": ((190, 184, 172), (138, 130, 118), (44, 42, 40))}.items():
        a, b, q, r = CELLS[n]
        d.rectangle((a, b, q, r), fill=sky); d.rectangle((a, b + 150, q, r), fill=land); car((a + q) / 2, b + 172, 230, c)
        d.rectangle((a, b, q - 1, r - 1), outline=(250, 249, 244), width=16)
    d.rectangle((1000, 600, 1300, 900), fill=(246, 245, 238))
    for k in range(60):
        a = math.tau * k / 60
        r = 112 if k % 5 == 0 else 128
        d.line((1150 + 136 * math.sin(a), 750 - 136 * math.cos(a), 1150 + r * math.sin(a), 750 - r * math.cos(a)), fill=(20, 20, 22), width=8 if k % 5 == 0 else 3)
    for a, r, w in ((math.tau * 10.47 / 12, 74, 12), (math.tau * 28 / 60, 112, 8)):
        d.line((1150, 750, 1150 + r * math.sin(a), 750 - r * math.cos(a)), fill=(20, 20, 22), width=w)
    for n, t, c in (("label1", "OIL 20W-50", (176, 40, 30)), ("label2", "BRAKE CLEANER", (28, 84, 150)), ("label3", "SPARK PLUGS", (222, 160, 30))):
        a, b, q, r = CELLS[n]
        d.rectangle((a, b, q, r), fill=c); s = 40
        while F(s).getlength(t) > 200:
            s -= 1
        d.text(((a + q) / 2, (b + r) / 2), t, font=F(s), fill=(250, 248, 240), anchor="mm")
    d.rectangle((0, 880, 200, 1080), fill=(20, 20, 22)); d.ellipse((4, 884, 196, 1076), fill=(244, 243, 236)); d.arc((30, 910, 170, 1050), 130, 330, fill=(40, 130, 60), width=10); d.arc((30, 910, 170, 1050), 330, 410, fill=(190, 30, 24), width=10); d.line((100, 980, 60, 930), fill=(20, 20, 22), width=7)
    a, b, q, r = CELLS["plate"]
    d.rectangle((a, b, q, r), fill=(16, 38, 78)); d.rectangle((a + 10, b + 10, q - 10, r - 10), outline=(240, 214, 130), width=6)
    d.text(((a + q) / 2, b + 74), "JOE'S GARAGE", font=F(82, slab), fill=(244, 236, 214), anchor="mm"); d.text(((a + q) / 2, b + 142), "REPAIRS  -  RESTORATION  -  SINCE 1958", font=F(27), fill=(240, 214, 130), anchor="mm")
    return img


# ------------------------------------------------------------------ helpers
class At:
    """A local frame: x to the right when facing the piece, y up, z towards the room."""

    def __init__(self, zone, c, R):
        self.z, self.c, self.R = zone, np.asarray(c, float), R

    def p(self, x, y, d):
        return self.c + self.R @ V(x, y, d)

    def box(self, mat, x, y, d, w, h, t, col, **kw):
        self.z.box(mat, self.p(x, y, d), (w, h, t), col, self.R, **kw)

    def tube(self, mat, pts, r, col, sides=8):
        self.z.tube(mat, [self.p(*q) for q in pts], r, col, sides)

    def turn(self, mat, prof, x, y, d, col, sides=20, R=None):
        turned(self.z, mat, prof, self.p(x, y, d), self.R if R is None else self.R @ R, col, sides)

    def picture(self, name, x, y, d, w, h):
        a, b, q, r = CELLS[name]
        W, H = 1536, 1088
        self.z.quad("print", [self.p(x - w / 2, y - h / 2, d), self.p(x + w / 2, y - h / 2, d), self.p(x + w / 2, y + h / 2, d), self.p(x - w / 2, y + h / 2, d)],
                    [(a / W, r / H), (q / W, r / H), (q / W, b / H), (a / W, b / H)], (1, 1, 1), self.R @ V(0, 0, 1))

    def solid(self, w, h, t, name="metal", x=0.0, y=0.0):
        """What stops a round: from the wall (local z 0) out to `t`."""
        a, b = self.p(x - w / 2, y, 0), self.p(x + w / 2, y + h, t)
        kit.solid(np.minimum(a, b), np.maximum(a, b), name)


UP = rot(0, -math.pi / 2)  # turns a lathe about local z upright


def can(q, x, y, d, r, h, col, label=None):
    q.turn("paint", [(0.0, 0.0), (r, 0.0), (r, h), (r * 0.92, h + 0.004), (r * 0.5, h + 0.010), (0.0, h + 0.010)], x, y, d, col, 16, UP)
    q.turn("paint", [(r * 0.35, h + 0.008), (r * 0.35, h + 0.045), (0.0, h + 0.048)], x, y, d, DARK, 10, UP)


def drawers(q, x, w, h, t, rows, col, face=None, base=0.0, castors=True):
    """A steel tool cabinet: `rows` gives the height of each drawer, a None a door."""
    face = face or col
    y = base + (0.13 if castors else 0.05)
    q.box("paint", x, (y + h) / 2, t / 2, w, h - y, t - 0.02, col)
    q.box("rubber", x, h + 0.012, t / 2, w + 0.01, 0.024, t, DARK)
    if castors:
        for a in (-1, 1):
            for d in (0.10, t - 0.12):
                q.turn("rubber", [(0.0, -0.018), (0.05, -0.018), (0.055, 0.0), (0.05, 0.018), (0.0, 0.018)], x + a * (w / 2 - 0.08), base + 0.055, d, DARK, 16, rot(math.pi / 2))
                q.box("steel", x + a * (w / 2 - 0.08), base + 0.105, d, 0.05, 0.05, 0.06, STEEL)
    else:
        q.box("plain", x, base + 0.025, t / 2 - 0.02, w - 0.04, 0.05, t - 0.06, DARK)
    total, room, at = sum(rows), h - y - 0.03, h - 0.015
    for k, r in enumerate(rows):
        dh = room * r / total
        q.box("paint", x, at - dh / 2, t - 0.004, w - 0.04, dh - 0.012, 0.022, shade(face, 0.96 + 0.08 * (k % 2)))
        q.box("steel", x, at - 0.022, t + 0.014, w - 0.10, 0.012, 0.016, STEEL)
        q.box("plain", x, at - 0.034, t + 0.0085, w - 0.10, 0.012, 0.003, DARK)
        at -= dh


def tyre(z, c, R, r=0.31, w=0.19, wheel=None):
    a = w / 2
    turned(z, "rubber", [(r * 0.66, -a * 0.7), (r * 0.72, -a), (r * 0.90, -a), (r * 0.98, -a * 0.8), (r, -a * 0.4), (r, a * 0.4), (r * 0.98, a * 0.8), (r * 0.90, a), (r * 0.72, a), (r * 0.66, a * 0.7), (r * 0.66, -a * 0.7)][::-1], c, R, (0.045, 0.045, 0.048), 32)
    for t in (-0.045, 0.0, 0.045):
        turned(z, "plain", [(r + 0.001, t + 0.004), (r + 0.001, t - 0.004)], c, R, (0.012, 0.012, 0.013), 32)
    if wheel:
        turned(z, "steel", [(r * 0.70, a * 0.95), (r * 0.67, a * 0.80), (r * 0.60, a * 0.45), (r * 0.60, -a * 0.6)], c, R, STEEL, 32)
        turned(z, "plain", [(r * 0.60, -a * 0.3), (0.0, -a * 0.3)][::-1], c, R, DARK, 24)
        turned(z, "steel", [(r * 0.20, 0.0), (r * 0.20, a * 0.62), (r * 0.14, a * 0.74), (0.0, a * 0.76)][::-1], c, R, STEEL, 20)
        for k in range(wheel):
            b = math.tau * k / wheel
            d = V(math.cos(b), math.sin(b), 0)
            z.tube("steel", [c + R @ (d * r * 0.16 + V(0, 0, a * 0.55)), c + R @ (d * r * 0.42 + V(0, 0, a * 0.66)), c + R @ (d * r * 0.64 + V(0, 0, a * 0.62))], [0.022, 0.017, 0.022], STEEL, 8)


def sagging(a, b, drop, n=14):
    a, b = np.asarray(a, float), np.asarray(b, float)
    return [a + (b - a) * t - Y * drop * 4 * t * (1 - t) for t in np.linspace(0, 1, n)]


def coil(c, axis, r, turns, pitch, n=16):
    """A hose wound round an axis."""
    axis = np.asarray(axis, float)
    s = np.cross(axis, Y if abs(axis[1]) < 0.9 else V(1, 0, 0)); s /= np.linalg.norm(s)
    u = np.cross(axis, s)
    return [np.asarray(c, float) + (s * math.cos(a) + u * math.sin(a)) * r + axis * pitch * a / math.tau for a in np.linspace(0, math.tau * turns, int(n * turns) + 1)]


# ----------------------------------------------------------------- the room
def lining(z, walls, low_col, band_col):
    """Painted brick on walls given as (start, end, normal, gap), over a dado with a band of colour."""
    dado = 1.16
    for a, b, n, gap in walls:
        L = np.linalg.norm(b - a)
        d = (b - a) / L
        spans = [(0, L, 0.0)] if not gap else [(0, gap[0], 0.0), (gap[1], L, 0.0), (gap[0], gap[1], gap[2])]
        for s0, s1, low in spans:
            for y0, y1, col in ((F, dado, low_col), (dado, dado + 0.07, band_col), (dado + 0.07, CEIL, (1, 1, 1))):
                y0 = max(y0, low)
                if y1 <= y0:
                    continue
                m = max(1, round((s1 - s0) / 1.0))
                for i in range(m):  # soot gathers near the floor, the ceiling and the corners
                    p, q = s0 + (s1 - s0) * i / m, s0 + (s1 - s0) * (i + 1) / m
                    dim = lambda s, y: shade(col, (0.90 + 0.10 * min(1, s / 0.8, (L - s) / 0.8)) * (0.94 + 0.06 * min(1, (CEIL - y) / 0.8)) * (0.80 + 0.20 * min(1, (y - F) / 0.6)))  # noqa: E731
                    pts = [a + d * p + Y * y0 + n * 0.012, a + d * q + Y * y0 + n * 0.012, a + d * q + Y * y1 + n * 0.012, a + d * p + Y * y1 + n * 0.012]
                    z.quad("wall", pts, [(p / 2, -y0 / 2), (q / 2, -y0 / 2), (q / 2, -y1 / 2), (p / 2, -y1 / 2)], [dim(p, y0), dim(q, y0), dim(q, y1), dim(p, y1)], n)
        if gap:  # the edges of the lining round the door
            for s in gap[:2]:
                z.box("plain", a + d * s + Y * (gap[2] / 2) + n * 0.008, np.abs(d) * 0.05 + Y * gap[2] + np.abs(n) * 0.02, band_col)
            z.box("plain", a + d * (gap[0] + gap[1]) / 2 + Y * gap[2] + n * 0.008, np.abs(d) * (gap[1] - gap[0] + 0.05) + Y * 0.05 + np.abs(n) * 0.02, band_col)


def shell():
    z = kit.Zone("workshop shell")
    walls = ((V(X0, 0, Z1), V(X0, 0, Z0), V(1, 0, 0), (Z1 - 12.47, Z1 - 11.53, 2.12)), (V(X1, 0, Z0), V(X1, 0, Z1), V(-1, 0, 0), None),
             (V(X1, 0, Z1), V(X0, 0, Z1), V(0, 0, -1), None), (V(X0, 0, Z0), V(X1, 0, Z0), V(0, 0, 1), (2.28, 5.92, 3.10)))
    lining(z, walls, (0.40, 0.45, 0.50), BLUE)
    z.quad("floor", [V(X0, F, Z1), V(X1, F, Z1), V(X1, F, Z0), V(X0, F, Z0)], [(0, 1), (1, 1), (1, 0), (0, 0)], (1, 1, 1), Y)
    # Ribbed white sheets under the roof.
    z.quad("paint", [V(X0, CEIL - 0.012, Z0), V(X1, CEIL - 0.012, Z0), V(X1, CEIL - 0.012, Z1), V(X0, CEIL - 0.012, Z1)], [(0, 0)] * 4, shade(PALE, 0.92), -Y)
    x = X0 + 0.14
    while x < X1:
        z.box("paint", (x, CEIL - 0.03, (Z0 + Z1) / 2), (0.10, 0.036, Z1 - Z0), PALE, faces="xXy")
        x += 0.273
    # A drain across the way in.
    z.box("plain", (-26.7, F + 0.002, 9.75), (3.5, 0.004, 0.16), DARK, faces="Y")
    for k in range(70):
        z.box("steel", (-28.42 + k * 0.05, F + 0.006, 9.75), (0.012, 0.008, 0.16), GREY, faces="xXzZY")


def frame():
    z = kit.Zone("workshop steel")

    def beam(a, b, h=0.24, w=0.16):
        a, b = V(*a), V(*b)
        d, L = np.abs(b - a) / np.linalg.norm(b - a), np.linalg.norm(b - a)
        side, c = V(d[2], 0, d[0]), (a + b) / 2
        z.box("paint", c, d * L + Y * h + side * 0.014, BLUE)
        for s in (-1, 1):
            z.box("paint", c + Y * s * (h / 2 - 0.008), d * L + Y * 0.016 + side * w, BLUE)

    top = CEIL - 0.06
    for zz in BAYS:
        beam((X0 + 0.02, top - 0.13, zz), (X1 - 0.02, top - 0.13, zz), 0.26, 0.18)
        for x, s in ((X0 + 0.13, 1), (X1 - 0.13, -1)):
            for a in (-1, 1):  # an H column
                z.box("paint", (x + a * 0.082, (F + top - 0.26) / 2, zz), (0.016, top - 0.26 - F, 0.18), BLUE)
            z.box("paint", (x, (F + top - 0.26) / 2, zz), (0.15, top - 0.26 - F, 0.012), BLUE)
            z.box("paint", (x, F + 0.012, zz), (0.24, 0.024, 0.27), NAVY)
            for a in (-1, 1):
                for b in (-1, 1):
                    z.lathe("steel", [(0.0, 0.028), (0.013, 0.028), (0.013, 0.0)][::-1], (x + a * 0.095, F + 0.022, zz + b * 0.11), STEEL, 6)
            for k in range(8):  # yellow and black to knee height
                z.box("plain", (x + s * 0.0915, F + 0.20 + k * 0.10, zz), (0.003, 0.10, 0.182), YELLOW if k % 2 else DARK, faces="xXzZ")
            kit.solid((x - 0.09, 0, zz - 0.09), (x + 0.09, top, zz + 0.09), "metal")
            # A knee brace under the beam.
            z.tube("paint", [V(x + s * 0.09, top - 0.85, zz), V(x + s * 0.62, top - 0.28, zz)], 0.032, BLUE, 8)
    for x in (X0 + 1.9, X1 - 1.9):
        beam((x, top - 0.33, Z0 + 0.02), (x, top - 0.33, Z1 - 0.02), 0.14, 0.10)
    # Strip lights hang between the frames.
    for x in (X0 + 2.35, X1 - 2.35, X0 + 0.95, X1 - 0.95):
        for a, b in zip(BAYS, BAYS[1:]):
            c = V(x, 4.18, (a + b) / 2)
            z.box("paint", c + Y * 0.035, (0.15, 0.05, 1.56), PALE)
            for s in (-1, 1):
                z.box("paint", c + V(s * 0.085, 0.012, 0), (0.03, 0.012, 1.56), PALE, rot(0, 0, s * 0.6))
                z.tube("lamp", [c + V(s * 0.035, -0.005, -0.74), c + V(s * 0.035, -0.005, 0.74)], 0.014, (1, 1, 1), 8)
                z.tube("steel", [c + V(0, 0.06, s * 0.6), V(x, top, c[2] + s * 0.6)], 0.003, GREY, 4, False)
    # A silver duct with its joints along the east wall, and the cable tray opposite.
    y, x = 3.72, X1 - 0.42
    z.tube("steel", [V(x, y, Z0 + 0.02), V(x, y, Z1 - 0.02)], 0.17, (0.70, 0.71, 0.72), 24)
    q = Z0 + 0.6
    while q < Z1:
        z.tube("steel", [V(x, y, q - 0.012), V(x, y, q + 0.012)], 0.178, (0.62, 0.63, 0.64), 24)
        q += 0.9
    for q in (12.2, 15.4, 18.6, 21.8):  # grilles in it
        z.box("plain", (x - 0.13, y - 0.13, q), (0.02, 0.12, 0.46), DARK, rot(0, 0, 0.785))
        for k in range(5):
            z.box("steel", V(x - 0.138, y - 0.138, q) + rot(0, 0, 0.785) @ V(0, -0.045 + k * 0.022, 0), (0.012, 0.005, 0.46), STEEL, rot(0, 0, 0.785))
    for s in (-0.10, 0.10):
        z.box("steel", (X0 + 0.32 + s, 3.95, (Z0 + Z1) / 2), (0.012, 0.06, Z1 - Z0 - 0.1), STEEL)
    for k in range(48):
        z.box("steel", (X0 + 0.32, 3.93, Z0 + 0.3 + k * 0.31), (0.20, 0.008, 0.03), STEEL)
    for s, col in ((-0.06, DARK), (-0.02, DARK), (0.03, (0.35, 0.08, 0.06)), (0.065, (0.55, 0.56, 0.52))):
        z.tube("rubber", [V(X0 + 0.32 + s + rng.uniform(-0.008, 0.008), 3.95, q) for q in np.linspace(Z0 + 0.1, Z1 - 0.1, 24)], 0.014, col, 6)


def hung():
    """The exhaust extractor over the car, and hoses and cables that hang."""
    z = kit.Zone("workshop extractor")
    c = V(-26.7, 3.55, 11.9)
    z.soft("paint", c, (0.62, 0.36, 0.52), 0.03, (0.62, 0.64, 0.65), n=4)
    z.box("plain", c + V(0, -0.02, -0.263), (0.44, 0.20, 0.006), DARK)
    for k in range(7):
        z.box("paint", c + V(0, -0.10 + k * 0.028, -0.268), (0.44, 0.008, 0.014), GREY, rot(0, 0.5))
    z.box("plain", c + V(0.20, 0.13, -0.264), (0.10, 0.04, 0.004), RED)
    z.tube("steel", [c + Y * 0.17, V(c[0], CEIL - 0.03, c[2])], 0.095, (0.72, 0.73, 0.74), 20)
    for y in (3.80, 4.15, 4.5, 4.85):
        z.tube("steel", [V(c[0], y - 0.012, c[2]), V(c[0], y + 0.012, c[2])], 0.103, (0.6, 0.61, 0.62), 20)
    z.tube("rubber", [c + V(0.10, -0.17, 0.05), c + V(0.11, -0.42, 0.05), c + V(0.10, -0.62, 0.03)], [0.05, 0.045, 0.045], DARK, 12)
    for k in range(9):
        z.tube("rubber", [c + V(0.105, -0.20 - k * 0.045, 0.05), c + V(0.105, -0.212 - k * 0.045, 0.05)], 0.055, (0.09, 0.09, 0.095), 12)
    turned(z, "steel", [(0.045, 0.0), (0.075, 0.13), (0.068, 0.13), (0.040, 0.0)], c + V(0.10, -0.60, 0.03), rot(0, math.pi / 2), STEEL, 18)
    # Black exhaust hose slung in loops on the first column to the west, as thick as an arm.
    for k in range(4):
        p = V(X0 + 0.30, 3.62, 13.8 + (k - 1.5) * 0.105)
        loop = [p + V(0.05 * math.sin(a * 2 + k), -0.62 + 0.62 * math.cos(a), 0.20 * math.sin(a) * (1 + 0.1 * k)) for a in np.linspace(0, math.tau, 40)]
        z.tube("rubber", loop, 0.036, (0.055, 0.055, 0.06), 10, False)
    z.tube("steel", [V(X0 + 0.22, 3.60, 13.5), V(X0 + 0.42, 3.56, 13.5), V(X0 + 0.42, 3.56, 14.1), V(X0 + 0.22, 3.60, 14.1)], 0.018, STEEL, 8)
    # A yellow spiral air line and its reel on the east side.
    reel = V(X1 - 0.34, 3.05, 13.8)
    turned(z, "paint", [(0.0, -0.09), (0.21, -0.09), (0.215, -0.07), (0.13, -0.065), (0.13, 0.065), (0.215, 0.07), (0.21, 0.09), (0.0, 0.09)][::-1], reel, rot(0), RED, 28)
    z.tube("rubber", coil(reel - V(0, 0, 0.055), (0, 0, 1), 0.15, 5, 0.022, 20), 0.011, YELLOW, 6)
    z.tube("rubber", [reel + V(-0.15, 0, 0), reel + V(-0.16, -0.5, 0.0), reel + V(-0.17, -1.0, 0.01)], 0.011, YELLOW, 6)
    z.tube("rubber", coil(reel + V(-0.17, -1.72, 0.01), (0, 1, 0), 0.045, 18, 0.040, 12), 0.007, YELLOW, 5)
    z.tube("steel", [reel + V(-0.17, -1.72, 0.055), reel + V(-0.17, -1.86, 0.055)], 0.013, STEEL, 8)


def lift():
    """A two-post lift under the red car, its arms on the sills."""
    z = kit.Zone("workshop lift")
    for x, s in ((-28.3, 1), (-25.1, -1)):
        # A channel open towards the car, on a wide foot.
        z.box("paint", (x - s * 0.13, 1.95, 17.0), (0.04, 3.86, 0.36), BLUE)
        for a in (-1, 1):
            z.box("paint", (x, 1.95, 17.0 + a * 0.165), (0.30, 3.86, 0.03), BLUE)
            z.box("paint", (x + s * 0.14, 1.95, 17.0 + a * 0.125), (0.02, 3.86, 0.05), shade(BLUE, 0.9))
            for k in range(6):
                z.box("plain", (x, F + 0.09 + k * 0.12, 17.0 + a * 0.1812), (0.30, 0.12, 0.002), YELLOW if k % 2 else DARK, faces="zZ")
        z.box("paint", (x, F + 0.014, 17.0), (0.62, 0.028, 0.66), NAVY)
        for a in (-1, 1):
            for b in (-1, 1):
                z.lathe("steel", [(0.0, 0.034), (0.017, 0.034), (0.017, 0.0)][::-1], (x + a * 0.25, F + 0.026, 17.0 + b * 0.27), STEEL, 6)
        z.tube("steel", [V(x + s * 0.02, 0.1, 17.0), V(x + s * 0.02, 3.8, 17.0)], 0.026, (0.45, 0.45, 0.44), 12)  # the screw
        for k in range(60):
            z.tube("steel", [V(x + s * 0.02, 0.14 + k * 0.06, 17.0), V(x + s * 0.02, 0.15 + k * 0.06, 17.0)], 0.032, (0.35, 0.35, 0.34), 10, False)
        z.box("paint", (x + s * 0.10, 1.62, 17.0), (0.18, 0.62, 0.24), YELLOW)  # the carriage
        z.box("paint", (x + s * 0.20, 1.47, 17.0), (0.10, 0.14, 0.52), YELLOW)
        for a in (-1, 1):  # telescopic arms to the jacking points
            p, q = V(x + s * 0.22, 1.47, 17.0 + a * 0.20), V(-26.7 - s * 0.56, 1.47, 17.0 + (0.72 if a > 0 else -0.52))
            d = (q - p) / np.linalg.norm(q - p)
            R = rot(math.atan2(-d[0], -d[2]))
            L = np.linalg.norm(q - p)
            z.box("paint", p + d * L * 0.32, (0.13, 0.10, L * 0.70), YELLOW, R)
            z.box("steel", p + d * L * 0.72, (0.09, 0.07, L * 0.62), STEEL, R)
            z.lathe("steel", [(0.0, 0.0), (0.045, 0.0), (0.045, 0.10), (0.03, 0.11), (0.03, 0.17), (0.07, 0.175)], q - Y * 0.05, STEEL, 16)
            z.lathe("rubber", [(0.07, 0.175), (0.072, 0.20), (0.0, 0.205)], q - Y * 0.05, DARK, 16)
        kit.solid((x - 0.15, 0, 16.82), (x + 0.15, 3.88, 17.18), "metal")
    z.box("paint", (-26.7, 3.90, 17.0), (3.56, 0.16, 0.32), BLUE)
    z.box("plain", (-26.7, 3.90, 16.838), (1.5, 0.11, 0.004), PALE)
    At(z, V(-26.7, 3.90, 16.834), NORTH).picture("plate", 0, 0, 0.0, 0.62, 0.14)
    z.soft("paint", (-28.3, 2.15, 16.70), (0.24, 0.42, 0.18), 0.02, GREY, n=3)  # the motor's box with its buttons
    for k, col in enumerate((GREEN, YELLOW, RED)):
        turned(z, "gloss", [(0.022, 0.0), (0.022, 0.012), (0.0, 0.016)], V(-28.3, 2.24 - k * 0.075, 16.61), NORTH, col, 14)
    z.tube("rubber", [V(-28.3, 2.36, 16.72), V(-28.3, 3.0, 16.76), V(-28.3, 3.84, 16.80)], 0.012, DARK, 6)


def west_side():
    """Cabinets and the bench with its tool board, then shelves and tyres."""
    z = kit.Zone("workshop west side")
    q = At(z, V(X0 + 0.02, F, 14.85), EAST)  # local x runs along z towards the doors (−z)
    drawers(q, 0.72, 0.66, 0.86, 0.62, (1, 3), BLUE)
    drawers(q, 0.02, 0.72, 0.86, 0.62, (1, 1, 1, 1.5, 1.5), GREEN)
    drawers(q, -0.72, 0.74, 0.86, 0.62, (1, 1, 1, 1.4, 1.8), GREEN, shade(GREEN, 0.9))
    q.box("oak", -0.02, 0.905, 0.33, 2.30, 0.045, 0.70, (0.80, 0.66, 0.50))
    q.solid(2.30, 0.95, 0.68, "wood", -0.02)
    # The vise.
    q.box("paint", 0.86, 0.955, 0.50, 0.15, 0.06, 0.16, BLUE); q.box("paint", 0.86, 1.03, 0.44, 0.13, 0.10, 0.09, BLUE); q.box("paint", 0.86, 1.03, 0.60, 0.13, 0.10, 0.06, BLUE)
    q.box("steel", 0.86, 1.075, 0.495, 0.14, 0.03, 0.02, STEEL); q.box("steel", 0.86, 1.075, 0.56, 0.14, 0.03, 0.02, STEEL)
    q.tube("steel", [(0.86, 1.0, 0.40), (0.86, 1.0, 0.76)], 0.014, STEEL, 10); q.tube("steel", [(0.78, 1.0, 0.75), (0.94, 1.0, 0.75)], 0.007, STEEL, 8)
    # A yellow basket of rags, cans, a parts tray with nuts and a carburettor.
    for k in range(5):
        h = 0.94 + k * 0.045
        q.tube("paint", [(0.18, h, 0.18), (0.50, h, 0.18), (0.50, h, 0.44), (0.18, h, 0.44), (0.18, h, 0.18)], 0.005, YELLOW, 6)
    for a in np.linspace(0.18, 0.50, 9):
        for d in (0.18, 0.44):
            q.tube("paint", [(a, 0.93, d), (a, 1.12, d)], 0.004, YELLOW, 5)
    for k in range(7):
        z.soft("plain", q.p(rng.uniform(0.25, 0.43), 1.0 + k * 0.018, rng.uniform(0.25, 0.37)), (0.16, 0.06, 0.13), 0.025, rng.choice(((0.62, 0.12, 0.10), (0.75, 0.73, 0.68), (0.25, 0.34, 0.48))), q.R @ rot(rng.uniform(0, 3), rng.uniform(-0.3, 0.3)), 4)
    for k, col in enumerate((RED, (0.10, 0.30, 0.55), YELLOW, (0.85, 0.85, 0.83), RED)):
        can(q, 0.04 - k * 0.085, 0.93, 0.14 + 0.02 * (k % 2), 0.033, 0.18, col)
    q.box("steel", -0.42, 0.935, 0.42, 0.42, 0.012, 0.28, (0.6, 0.61, 0.62))
    for a in (-1, 1):
        q.box("steel", -0.42, 0.95, 0.42 + a * 0.135, 0.42, 0.035, 0.008, STEEL); q.box("steel", -0.42 + a * 0.205, 0.95, 0.42, 0.008, 0.035, 0.28, STEEL)
    for k in range(26):
        q.turn("steel", [(0.004, 0.0), (0.010, 0.0), (0.010, 0.008), (0.004, 0.008)], -0.42 + rng.uniform(-0.18, 0.18), 0.942, 0.42 + rng.uniform(-0.11, 0.11), shade(STEEL, rng.uniform(0.6, 1.0)), 6, UP)
    q.turn("steel", [(0.0, 0.0), (0.055, 0.0), (0.055, 0.02), (0.035, 0.03), (0.035, 0.10), (0.052, 0.11), (0.052, 0.14), (0.028, 0.145)], -0.88, 0.93, 0.36, (0.55, 0.55, 0.52), 20, UP)
    q.box("steel", -0.80, 0.985, 0.36, 0.08, 0.07, 0.06, (0.5, 0.5, 0.48)); q.tube("steel", [(-0.93, 1.03, 0.36), (-0.99, 1.03, 0.38)], 0.012, STEEL, 8)
    # The board with tools over it, each outlined in its place.
    q.box("plain", -0.02, 1.74, 0.020, 2.16, 0.98, 0.022, (0.16, 0.25, 0.36))
    for i in range(27):
        for j in range(12):
            q.box("plain", -1.04 + i * 0.0785, 1.30 + j * 0.08, 0.0320, 0.008, 0.008, 0.0012, DARK, faces="Z")
    for k in range(9):  # spanners, small to large
        a, L = 0.98 - k * 0.072, 0.14 + k * 0.018
        q.tube("steel", [(a, 2.10, 0.045), (a, 2.10 - L, 0.045)], 0.006 + k * 0.0004, STEEL, 6)
        for y, r in ((2.10, 0.014 + k * 0.001), (2.10 - L, 0.012 + k * 0.001)):
            q.turn("steel", [(r * 0.55, -0.005), (r, -0.005), (r, 0.005), (r * 0.55, 0.005), (r * 0.55, -0.005)], a, y, 0.045, STEEL, 12)
    for k in range(7):  # screwdrivers
        a, col = 0.24 - k * 0.055, (RED, YELLOW, BLUE)[k % 3]
        q.turn("gloss", [(0.0, 0.0), (0.013, 0.004), (0.015, 0.05), (0.010, 0.095), (0.0, 0.10)], a, 2.03, 0.055, col, 10, UP)
        q.tube("steel", [(a, 2.03, 0.055), (a, 1.90 - 0.015 * k, 0.055)], 0.004, STEEL, 6)
    for k in range(3):  # hammers
        a = -0.28 - k * 0.15
        q.tube("oak", [(a, 2.05, 0.05), (a, 1.72, 0.05)], [0.011, 0.014], (0.75, 0.58, 0.40), 8)
        q.tube("steel", [(a - 0.055, 2.06, 0.05), (a + 0.055, 2.06, 0.05)], 0.018 + 0.003 * k, (0.42, 0.42, 0.43), 10)
    for k in range(3):  # pliers
        a = -0.76 - k * 0.12
        for s in (-1, 1):
            q.tube("gloss", [(a, 1.98, 0.045), (a + s * 0.022, 1.90, 0.045), (a + s * 0.014, 1.82, 0.045)], 0.008, (RED, BLUE, YELLOW)[k], 6)
            q.tube("steel", [(a, 1.98, 0.045), (a + s * 0.006, 2.05, 0.045)], 0.007, GREY, 6)
    for k, r in enumerate((0.10, 0.075, 0.055)):  # pulleys and a belt
        q.turn("steel", [(r * 0.25, 0.0), (r, 0.0), (r * 0.9, 0.012), (r, 0.024), (r * 0.25, 0.024)], 0.86 - k * 0.24, 1.50, 0.035, shade(STEEL, 0.8), 24)
    q.tube("rubber", [(-0.10 + 0.10 * math.cos(a), 1.50 + 0.16 * math.sin(a), 0.045) for a in np.linspace(0, math.tau, 30)], 0.007, DARK, 6)
    q.box("steel", -0.55, 1.50, 0.05, 0.42, 0.02, 0.006, YELLOW); q.box("steel", -0.55, 1.42, 0.05, 0.34, 0.03, 0.004, STEEL)
    # Extinguisher on the first column, posters and the switch box.
    e = At(z, V(X0 + 0.235, 0, 13.8), EAST)
    e.turn("gloss", [(0.0, 0.0), (0.066, 0.004), (0.072, 0.03), (0.072, 0.38), (0.055, 0.44), (0.022, 0.47), (0.022, 0.50), (0.0, 0.50)], 0, 1.15, 0.085, RED, 24, UP)
    e.box("print", 0, 1.38, 0.158, 0.07, 0.11, 0.003, PALE); e.box("plain", 0, 1.67, 0.085, 0.03, 0.045, 0.11, DARK)
    e.tube("rubber", [(0.02, 1.66, 0.10), (0.09, 1.60, 0.12), (0.095, 1.40, 0.13), (0.085, 1.24, 0.13)], 0.011, DARK, 8)
    w = At(z, V(X0 + 0.014, 0, 17.0), EAST)
    w.picture("calendar", 5.95, 1.95, 0.006, 0.50, 0.775)
    w.picture("safety", 4.06, 2.32, 0.006, 0.30, 0.39)
    w.box("paint", 4.05, 1.42, 0.05, 0.22, 0.30, 0.10, GREY); w.box("plain", 4.05, 1.42, 0.102, 0.05, 0.09, 0.012, RED)
    # The rack: boxes, cans and odd parts on four shelves.
    r = At(z, V(X0 + 0.02, F, 18.60), EAST)
    for a in (-1.12, 0.0, 1.12):
        for d in (0.03, 0.47):
            r.box("steel", a, 1.15, d, 0.04, 2.30, 0.04, (0.42, 0.45, 0.48))
    r.solid(2.30, 2.35, 0.50, "metal")
    for k, y in enumerate((0.18, 0.72, 1.26, 1.80, 2.30)):
        r.box("paint", 0, y, 0.25, 2.28, 0.03, 0.48, (0.52, 0.55, 0.58))
        if k == 4:
            for a in (-0.7, 0.05, 0.75):
                r.box("plain", a, y + 0.15, 0.25, 0.52, 0.27, 0.36, (0.56, 0.43, 0.29)); r.box("plain", a, y + 0.286, 0.25, 0.06, 0.003, 0.36, (0.72, 0.62, 0.45))
            continue
        a = -1.05
        while a < 0.98:
            kind = rng.choice("bbclo")
            if abs(a) < 0.03:
                a = 0.05
            if kind == "b":  # a plastic bin with parts in it
                col = rng.choice((BLUE, RED, YELLOW, GREY))
                wd = min(0.21, 1.08 - a)
                r.box("gloss", a + wd / 2, y + 0.085, 0.27, wd - 0.01, 0.14, 0.34, col); r.box("plain", a + wd / 2, y + 0.156, 0.27, wd - 0.03, 0.002, 0.31, DARK)
                r.picture(rng.choice(("label1", "label2", "label3")), a + wd / 2, y + 0.085, 0.4415, 0.11, 0.05)
                for _ in range(4):
                    r.turn("steel", [(0.0, 0.0), (0.022, 0.0), (0.022, 0.05), (0.0, 0.05)], a + rng.uniform(0.05, wd - 0.05), y + 0.13, rng.uniform(0.18, 0.38), shade(STEEL, rng.uniform(0.5, 0.9)), 10, UP @ rot(rng.uniform(-0.5, 0.5), rng.uniform(-0.6, 0.6)))
                a += wd + 0.02
            elif kind == "c":
                for d in (0.36, 0.24):
                    can(r, a + 0.045, y + 0.015, d, 0.038, 0.20, rng.choice((RED, BLUE, PALE, YELLOW)))
                a += 0.095
            elif kind == "l":  # a flat oil can
                col = rng.choice((GREEN, RED, (0.15, 0.17, 0.2), YELLOW))
                r.box("paint", a + 0.10, y + 0.145, 0.32, 0.17, 0.26, 0.09, col); r.picture("label1", a + 0.10, y + 0.14, 0.367, 0.14, 0.07)
                r.turn("plain", [(0.018, 0.0), (0.018, 0.03), (0.0, 0.03)], a + 0.05, y + 0.275, 0.32, DARK, 10, UP)
                a += 0.20
            else:
                r.box("plain", a + 0.14, y + 0.11, 0.26, 0.25, 0.19, 0.30, (0.60, 0.47, 0.32)); r.picture("label3", a + 0.14, y + 0.11, 0.412, 0.15, 0.07)
                a += 0.29
    # Tyres in a steel rack, two rows of five.
    t = At(z, V(X0 + 0.02, F, 21.80), EAST)
    for a in (-1.08, 1.08):
        for d in (0.06, 0.56):
            t.box("paint", a, 0.95, d, 0.04, 1.90, 0.04, BLUE)
    for y in (0.16, 1.06):
        for d in (0.16, 0.46):
            t.tube("steel", [(-1.08, y, d), (1.08, y, d)], 0.017, STEEL, 8)
        for k in range(9):
            if (k, y) != (6, 1.06):
                tyre(z, t.p(-0.93 + k * 0.232, y + 0.28, 0.31), EAST @ rot(math.pi / 2), 0.305 + 0.012 * (k % 3), 0.195)
    t.solid(2.2, 1.85, 0.62, "wood")


def east_side():
    z = kit.Zone("workshop east side")
    q = At(z, V(X1 - 0.02, F, 12.35), WEST)  # local x runs along +z
    drawers(q, 0.0, 0.70, 0.98, 0.50, (1, 1, 1, 1, 1.6, 2), BLUE)
    q.box("paint", 0, 1.17, 0.21, 0.68, 0.32, 0.38, BLUE); q.box("paint", 0, 1.335, 0.21, 0.70, 0.02, 0.40, NAVY)
    for k in range(3):
        q.box("paint", 0, 1.07 + k * 0.095, 0.405, 0.62, 0.082, 0.016, shade(BLUE, 1.1)); q.box("steel", 0, 1.10 + k * 0.095, 0.418, 0.54, 0.010, 0.014, STEEL)
    q.solid(0.70, 1.35, 0.50)
    q.tube("steel", [(0.37, 0.80, 0.10), (0.42, 0.82, 0.10), (0.42, 0.82, 0.40), (0.37, 0.80, 0.40)], 0.011, STEEL, 8)
    # The big one: red drawers and a blue body under a black hood, as wide as a car.
    b = At(z, V(X1 - 0.02, F, 15.35), WEST)
    drawers(b, -0.62, 0.86, 1.05, 0.66, (1, 1, 1, 1, 1.5, 1.8), RED)
    drawers(b, 0.27, 0.86, 1.05, 0.66, (1, 1, 1, 1.4, 1.4, 1.4), RED)
    b.box("paint", 0.93, 0.98, 0.33, 0.42, 1.90, 0.64, BLUE)
    for k in range(5):
        b.box("plain", 0.93, 1.62 + k * 0.035, 0.652, 0.24, 0.012, 0.004, DARK)
    b.box("steel", 0.78, 1.02, 0.662, 0.02, 0.20, 0.02, STEEL); b.box("paint", 0.93, 0.98, 0.651, 0.38, 1.82, 0.006, shade(BLUE, 1.12))
    b.box("paint", -0.18, 1.42, 0.035, 1.76, 0.66, 0.05, RED)
    b.box("paint", -0.18, 1.80, 0.27, 1.80, 0.14, 0.52, (0.10, 0.10, 0.11)); b.box("lamp", -0.18, 1.728, 0.36, 1.40, 0.006, 0.05, (1, 1, 1))
    b.solid(2.3, 1.10, 0.68, x=-0.05); b.solid(0.44, 1.95, 0.66, x=0.93)
    b.box("rubber", -0.18, 1.08, 0.34, 1.60, 0.006, 0.54, (0.14, 0.15, 0.16))
    for k in range(12):  # sockets on a rail
        b.turn("steel", [(0.0, 0.0), (0.009 + k * 0.0012, 0.0), (0.009 + k * 0.0012, 0.05), (0.006, 0.05), (0.0, 0.03)], -0.90 + k * 0.055, 1.30, 0.075, STEEL, 12)
    for k in range(5):
        b.tube("steel", [(-0.10 + k * 0.10, 1.62, 0.075), (-0.10 + k * 0.10, 1.40 - 0.02 * k, 0.075)], 0.007, STEEL, 6); b.turn("gloss", [(0.013, 0.0), (0.015, 0.10), (0.0, 0.104)], -0.10 + k * 0.10, 1.30 - 0.02 * k, 0.075, (RED, DARK)[k % 2], 10, UP)
    b.box("gloss", -0.75, 1.14, 0.34, 0.34, 0.11, 0.20, YELLOW); b.box("plain", -0.75, 1.21, 0.34, 0.14, 0.03, 0.03, DARK)  # a drill's case
    b.turn("steel", [(0.0, 0.0), (0.11, 0.0), (0.115, 0.012), (0.045, 0.02), (0.045, 0.045), (0.0, 0.045)], 0.28, 1.085, 0.36, shade(STEEL, 0.75), 28, UP)  # a brake disc
    for k in range(3):  # papers and a mug
        b.box("print", -0.22 + 0.012 * k, 1.086 + k * 0.0012, 0.38 - 0.01 * k, 0.21, 0.001, 0.297, (0.95, 0.94, 0.90))
    b.turn("gloss", [(0.030, 0.004), (0.036, 0.0), (0.040, 0.095), (0.036, 0.095), (0.033, 0.01)], 0.02, 1.083, 0.24, PALE, 18, UP)
    for k in range(4):  # folded blankets on the hood
        z.soft("plain", b.p(-0.55, 1.90 + k * 0.045, 0.27), (0.62, 0.05, 0.40), 0.022, ((0.32, 0.33, 0.36), (0.45, 0.40, 0.34), (0.24, 0.27, 0.32))[k % 3], WEST @ rot(0.03 * k), 4)
    # Switchgear with its cables.
    w = At(z, V(X1 - 0.014, 0, 17.95), WEST)
    w.box("paint", 0, 1.90, 0.10, 0.46, 0.62, 0.20, (0.36, 0.38, 0.40)); w.box("paint", 0, 1.90, 0.203, 0.42, 0.58, 0.008, (0.42, 0.44, 0.46)); w.picture("danger", 0, 2.04, 0.2085, 0.24, 0.10)
    w.box("steel", 0.16, 1.80, 0.212, 0.02, 0.07, 0.012, STEEL)
    w.box("paint", 0.46, 1.98, 0.07, 0.26, 0.36, 0.14, PALE); w.box("plain", 0.46, 1.90, 0.142, 0.18, 0.05, 0.004, DARK)
    for k in range(4):
        w.tube("rubber", [(-0.15 + k * 0.10, 2.20, 0.08), (-0.15 + k * 0.10, 2.8, 0.05), (-0.10 + k * 0.08, 3.5, 0.06)], 0.012, DARK, 6)
    w.tube("rubber", [(0.10, 1.60, 0.10), (0.12, 1.38, 0.12), (0.34, 1.26, 0.14), (0.52, 1.40, 0.10), (0.50, 1.80, 0.08)], 0.010, DARK, 6)
    for k, col in enumerate((RED, (0.08, 0.2, 0.5))):  # jump leads on a hook
        w.tube("rubber", [(-0.42 + 0.11 * math.sin(a), 1.62 + 0.28 * math.cos(a) - 0.28, 0.05 + 0.02 * k + 0.01 * math.sin(3 * a)) for a in np.linspace(0, math.tau * 2, 50)], 0.008, col, 6)
    # The second bench: a wooden top on a steel frame, grinder, radio and a gearbox in pieces.
    c = At(z, V(X1 - 0.02, F, 20.15), WEST)
    c.box("oak", 0, 0.885, 0.36, 2.70, 0.07, 0.72, (0.62, 0.48, 0.34)); c.box("paint", 0, 0.22, 0.34, 2.56, 0.03, 0.60, GREY)
    for a in (-1.28, 0.0, 1.28):
        for d in (0.05, 0.66):
            c.box("paint", a, 0.43, d, 0.06, 0.85, 0.06, NAVY)
    c.solid(2.70, 0.92, 0.72, "wood")
    drawers(c, 0.62, 0.60, 0.80, 0.60, (1, 1.4), NAVY, castors=False, base=0.235)
    c.box("paint", -0.95, 0.97, 0.40, 0.16, 0.10, 0.18, GREEN)
    c.tube("paint", [(-1.05, 1.09, 0.40), (-0.85, 1.09, 0.40)], 0.065, GREEN, 18)
    for s in (-1, 1):
        c.turn("plain", [(0.0, -0.013), (0.085, -0.013), (0.085, 0.013), (0.0, 0.013)], -0.95 + s * 0.16, 1.09, 0.40, (0.42, 0.40, 0.37), 28, rot(math.pi / 2)); c.box("paint", -0.95 + s * 0.16, 1.16, 0.35, 0.045, 0.05, 0.14, GREEN)
    z.soft("paint", c.p(-0.28, 1.06, 0.34), (0.40, 0.26, 0.28), 0.05, (0.56, 0.57, 0.56), WEST, 5)  # the gearbox
    c.turn("steel", [(0.0, 0.0), (0.15, 0.0), (0.16, 0.02), (0.13, 0.03), (0.11, 0.10), (0.0, 0.10)], -0.50, 1.06, 0.34, (0.55, 0.55, 0.54), 28, rot(-math.pi / 2))
    c.tube("steel", [(-0.08, 1.06, 0.34), (0.16, 1.06, 0.34)], 0.022, STEEL, 12)
    for k in range(5):
        r = 0.075 - 0.008 * k
        c.turn("steel", [(0.018, 0.0), (r, 0.0), (r, 0.022), (0.018, 0.022)], 0.30 + (k % 3) * 0.14, 0.921 + 0.0225 * (k // 3), 0.44 + 0.05 * (k % 2), shade(STEEL, 0.8), 22, UP)
    c.box("plain", 0.98, 1.03, 0.20, 0.36, 0.20, 0.13, (0.18, 0.17, 0.16)); c.box("steel", 1.05, 1.05, 0.267, 0.18, 0.12, 0.004, GREY); c.tube("steel", [(0.84, 1.13, 0.18), (0.72, 1.45, 0.14)], 0.003, STEEL, 5)
    for k in range(2):
        c.turn("steel", [(0.018, 0.0), (0.018, 0.016), (0.0, 0.018)], 0.88, 0.99 + 0.07 * k, 0.265, STEEL, 14)
    c.box("plain", -0.6, 0.38, 0.32, 0.5, 0.28, 0.36, (0.58, 0.45, 0.31)); c.box("gloss", -0.02, 0.35, 0.32, 0.40, 0.22, 0.32, RED)
    w = At(z, V(X1 - 0.014, 0, 20.15), WEST)
    w.picture("race", -0.55, 1.95, 0.006, 0.62, 0.868); w.picture("tyres", 0.42, 1.95, 0.006, 0.56, 0.784)
    # The compressor stands in the back corner.
    k = V(X1 - 0.42, F, 22.55)
    z.tube("paint", [k + V(0, 0.40, -0.52), k + V(0, 0.40, -0.48), k + V(0, 0.40, 0.48), k + V(0, 0.40, 0.52)], [0.12, 0.215, 0.215, 0.12], RED, 26)
    for s in (-1, 1):
        z.box("plain", k + V(0, 0.10, s * 0.36), (0.30, 0.20, 0.05), DARK)
    z.box("plain", k + V(0, 0.63, 0), (0.30, 0.03, 0.80), DARK)
    z.soft("paint", k + V(0, 0.80, 0.18), (0.24, 0.30, 0.24), 0.03, GREY, n=4)
    for j in range(7):
        z.box("steel", k + V(0, 0.72 + j * 0.032, 0.18), (0.28, 0.010, 0.28), STEEL)
    z.tube("paint", [k + V(0, 0.78, -0.42), k + V(0, 0.78, -0.10)], 0.11, BLUE, 20)
    turned(z, "plain", [(0.0, -0.02), (0.17, -0.02), (0.17, 0.02), (0.0, 0.02)], k + V(-0.17, 0.82, 0.18), rot(math.pi / 2), DARK, 26)
    At(z, k + V(-0.02, 0.56, -0.30), WEST).picture("gauge", 0, 0.12, 0.10, 0.09, 0.09)
    kit.solid(k - V(0.24, 0, 0.55), k + V(0.24, 1.0, 0.55), "metal")
    # A crate of old timber by the door, bolted at the corners.
    c = V(-23.20, F, 10.25)
    for x in (-1, 1):
        for q in (-1, 1):
            z.box("oak", c + V(x * 0.36, 0.30, q * 0.48), (0.09, 0.60, 0.09), (0.34, 0.27, 0.21), grain="y")
    for y in (0.12, 0.34, 0.54):
        for q in (-1, 1):
            z.box("oak", c + V(0, y, q * 0.535), (0.86, 0.13, 0.028), shade((0.42, 0.33, 0.25), rng.uniform(0.8, 1.1)), grain="x"); z.box("oak", c + V(q * 0.415, y, 0), (0.028, 0.13, 1.06), shade((0.42, 0.33, 0.25), rng.uniform(0.8, 1.1)), grain="z")
    z.box("oak", c + V(0, 0.09, 0), (0.78, 0.03, 1.0), (0.32, 0.25, 0.19), grain="z")
    for j in range(3):  # exhausts and a bumper in it
        z.tube("steel", [c + V(-0.2 + 0.17 * j, 0.20, -0.38), c + V(-0.2 + 0.18 * j, 0.42, 0.1), c + V(-0.18 + 0.18 * j, 0.95 - 0.1 * j, 0.42)], 0.028 + 0.012 * (j == 1), shade(STEEL, 0.55 + 0.15 * j), 12)
    kit.solid(c - V(0.44, 0, 0.55), c + V(0.44, 0.62, 0.55), "wood")


def back_wall():
    """Wheels, photographs and the clock on the wall opposite the doors."""
    z = kit.Zone("workshop back wall")
    w = At(z, V(-26.7, 0, Z1 - 0.014), NORTH)  # local x runs towards −x
    for a, n in ((-0.62, 5), (0.28, 8)):
        tyre(z, w.p(a, 3.05, 0.11), NORTH, 0.36, 0.17, n)
        w.tube("steel", [(a, 3.05, 0.0), (a, 3.05, 0.10)], 0.03, DARK, 8)
    for k in range(3):
        a = -1.05 + k * 0.62
        w.box("paint", a, 2.28, 0.012, 0.50, 0.36, 0.024, DARK); w.picture(f"photo{k + 1}", a, 2.28, 0.0255, 0.45, 0.31)
    w.turn("steel", [(0.21, 0.0), (0.21, 0.045), (0.195, 0.05), (0.19, 0.03)], 1.62, 3.05, 0.0, STEEL, 40); w.turn("gloss", [(0.195, 0.020), (0.0, 0.020)], 1.62, 3.05, 0.0, (0.965, 0.961, 0.933), 40); w.picture("clock", 1.62, 3.05, 0.0225, 0.272, 0.272)
    z.quad("print", [w.p(-3.35, 3.42, 0.03), w.p(-1.55, 3.42, 0.03), w.p(-1.55, 3.85, 0.03), w.p(-3.35, 3.85, 0.03)], [(210 / 1536, 1060 / 1088), (960 / 1536, 1060 / 1088), (960 / 1536, 880 / 1088), (210 / 1536, 880 / 1088)], (1, 1, 1), NORTH @ V(0, 0, 1))
    w.box("paint", -2.45, 3.635, 0.014, 1.84, 0.47, 0.028, NAVY)
    # Low cabinets with a sink between, blue lockers, and drums in the corner.
    q = At(z, V(-26.7, F, Z1 - 0.02), NORTH)
    for a, col in ((-1.30, BLUE), (-0.52, BLUE), (1.06, RED)):
        drawers(q, a, 0.76, 0.88, 0.55, (1, 1, 2.2), col, castors=False)
    q.box("oak", -0.12, 0.925, 0.30, 3.16, 0.045, 0.62, (0.74, 0.60, 0.45)); q.solid(3.16, 0.95, 0.60, "wood", -0.12)
    q.box("steel", 0.27, 0.70, 0.30, 0.66, 0.40, 0.50, GREY); q.box("steel", 0.27, 0.952, 0.31, 0.52, 0.012, 0.40, STEEL); q.box("plain", 0.27, 0.959, 0.31, 0.44, 0.002, 0.32, (0.24, 0.25, 0.26))
    q.tube("steel", [(0.27, 0.95, 0.08), (0.27, 1.22, 0.08), (0.27, 1.27, 0.14), (0.27, 1.24, 0.24), (0.27, 1.20, 0.25)], 0.012, STEEL, 10)
    for k in range(3):
        q.turn("gloss", [(0.0, 0.0), (0.034, 0.0), (0.036, 0.12), (0.012, 0.15), (0.012, 0.18), (0.0, 0.18)], 0.66 + k * 0.10, 0.948, 0.16, ((0.85, 0.45, 0.1), PALE, GREEN)[k], 14, UP)
    tyre(z, q.p(-0.95, 0.948 + 0.10, 0.31), rot(0, -math.pi / 2), 0.29, 0.19, 5)
    for k in range(3):
        a = -2.02 - k * 0.42
        q.box("paint", a, 0.96, 0.24, 0.41, 1.90, 0.46, BLUE); q.box("paint", a, 0.96, 0.474, 0.37, 1.84, 0.010, shade(BLUE, 1.0 + 0.12 * k)); q.box("steel", a + 0.13, 1.02, 0.484, 0.02, 0.10, 0.014, STEEL)
        for j in range(4):
            q.box("plain", a, 1.60 + j * 0.05, 0.4795, 0.18, 0.012, 0.002, DARK)
    q.solid(1.26, 1.92, 0.48, x=-2.44)
    for a, d, col in ((2.35, 0.36, BLUE), (3.02, 0.42, (0.20, 0.36, 0.24)), (2.70, 0.95, RED)):
        c = q.p(a, 0, d)
        z.lathe("paint", [(0.0, 0.01), (0.285, 0.01), (0.292, 0.02), (0.285, 0.03), (0.285, 0.28), (0.294, 0.295), (0.285, 0.31), (0.285, 0.57), (0.294, 0.585), (0.285, 0.60), (0.285, 0.86), (0.293, 0.875), (0.280, 0.88), (0.275, 0.865), (0.0, 0.865)], c, col, 32)
        z.lathe("steel", [(0.03, 0.865), (0.03, 0.885), (0.0, 0.887)], c + V(0.17, 0, 0.05), STEEL, 12)
        kit.solid(c - V(0.26, 0, 0.26), c + V(0.26, 0.88, 0.26), "metal")


def loose():
    """What stands about: jack, stool, creeper, drain pan, stands and an air line."""
    z = kit.Zone("workshop floor things")
    c, R = V(-28.95, F, 16.0), rot(0.5)  # the trolley jack
    q = At(z, c, R)
    for s in (-1, 1):
        q.box("paint", s * 0.13, 0.09, 0.0, 0.025, 0.09, 0.62, RED)
        for d in (-0.27, 0.27):
            q.turn("steel", [(0.0, -0.02), (0.05, -0.02), (0.05, 0.02), (0.0, 0.02)], s * 0.165, 0.05, d, GREY, 18, rot(math.pi / 2))
    q.box("paint", 0, 0.09, -0.10, 0.24, 0.05, 0.22, RED); q.tube("paint", [(0, 0.11, -0.12), (0, 0.17, 0.22)], 0.035, RED, 10); q.turn("steel", [(0.0, 0.0), (0.05, 0.0), (0.055, 0.02), (0.0, 0.02)], 0, 0.18, 0.24, STEEL, 18, UP)
    q.tube("steel", [(0, 0.12, -0.26), (0, 0.55, -0.62), (0, 0.92, -0.92)], 0.016, STEEL, 10); q.tube("rubber", [(0, 0.80, -0.82), (0, 0.93, -0.93)], 0.021, DARK, 10)
    s = V(-24.05, F, 17.95)  # a round stool
    z.lathe("gloss", [(0.0, 0.44), (0.15, 0.44), (0.17, 0.46), (0.17, 0.485), (0.15, 0.505), (0.0, 0.51)], s, RED, 28); z.lathe("steel", [(0.171, 0.455), (0.176, 0.465), (0.171, 0.475)], s, STEEL, 28)
    z.tube("steel", [s + Y * 0.10, s + Y * 0.44], 0.024, STEEL, 12)
    for k in range(5):
        d = V(math.cos(math.tau * k / 5), 0, math.sin(math.tau * k / 5))
        z.tube("steel", [s + Y * 0.12, s + d * 0.21 + Y * 0.075], 0.013, STEEL, 8); z.soft("rubber", s + d * 0.215 + Y * 0.030, (0.05, 0.055, 0.05), 0.02, DARK, n=3)
    b = V(-25.55, F, 19.75)  # the creeper, under the red car's nose
    z.soft("gloss", b + Y * 0.085, (0.46, 0.035, 1.05), 0.014, (0.14, 0.15, 0.17), rot(0.25), 4); z.soft("gloss", b + rot(0.25) @ V(0, 0.125, -0.44), (0.36, 0.05, 0.15), 0.022, RED, rot(0.25), 4)
    for i in (-1, 1):
        for j in (-1, 0, 1):
            z.soft("rubber", b + rot(0.25) @ V(i * 0.19, 0.033, j * 0.44), (0.05, 0.062, 0.05), 0.02, DARK, n=3)
    p = V(-26.65, F, 15.95)  # the drain pan on its stand, under the engine
    z.lathe("paint", [(0.05, 1.02), (0.25, 1.10), (0.262, 1.10), (0.26, 1.085), (0.06, 1.0)], p, YELLOW, 30); z.lathe("gloss", [(0.16, 1.063), (0.0, 1.063)], p, (0.05, 0.035, 0.02), 24)
    z.tube("steel", [p + Y * 0.42, p + Y * 1.02], 0.025, STEEL, 12); z.lathe("paint", [(0.0, 0.08), (0.17, 0.08), (0.18, 0.10), (0.18, 0.40), (0.16, 0.44), (0.0, 0.45)], p, BLUE, 26)
    for k in range(4):
        d = V(math.cos(0.785 + math.pi / 2 * k), 0, math.sin(0.785 + math.pi / 2 * k))
        z.tube("steel", [p + d * 0.12 + Y * 0.075, p + d * 0.24 + Y * 0.06], 0.014, DARK, 8); z.soft("rubber", p + d * 0.24 + Y * 0.030, (0.05, 0.058, 0.05), 0.02, DARK, n=3)
    kit.solid(p - V(0.17, 0, 0.17), p + V(0.17, 1.08, 0.17), "metal")
    for x, q in ((-28.95, 18.35), (-28.70, 18.50)):  # axle stands
        for k in range(4):
            d = V(1 if k % 2 else -1, 0, 1 if k < 2 else -1)
            z.tube("paint", [V(x, F + 0.27, q) + d * 0.02, V(x, F + 0.008, q) + d * 0.10], 0.011, YELLOW, 6)
        z.tube("steel", [V(x, F + 0.22, q), V(x, F + 0.40, q)], 0.016, STEEL, 10); z.box("steel", (x, F + 0.41, q), (0.09, 0.025, 0.04), STEEL)
    # The air line snakes from the reel's column to a wrench beside the lift.
    path = [V(-23.05, F + 0.55, 13.95), V(-23.12, F + 0.10, 13.95), V(-23.4, F + 0.012, 13.9), V(-24.0, F + 0.012, 13.5), V(-24.3, F + 0.012, 14.1), V(-24.05, F + 0.012, 14.6), V(-24.5, F + 0.012, 15.0), V(-24.35, F + 0.012, 15.5)]
    smooth = []
    for i in range(len(path) - 1):
        a, b, c, d = path[max(i - 1, 0)], path[i], path[i + 1], path[min(i + 2, len(path) - 1)]
        for t in np.linspace(0, 1, 9)[:-1]:
            smooth.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t ** 3))
    z.tube("rubber", [V(q[0], max(q[1], F + 0.011), q[2]) for q in smooth], 0.010, DARK, 7)
    e = V(-24.45, F, 15.62)
    z.tube("paint", [e + V(0, 0.045, 0.0), e + V(0.02, 0.045, -0.20)], 0.036, RED, 14); z.tube("steel", [e + V(0.02, 0.045, -0.20), e + V(0.026, 0.045, -0.26)], 0.018, STEEL, 12); z.tube("rubber", [e + V(0.0, 0.04, -0.03), e + V(-0.14, 0.022, -0.01)], 0.019, DARK, 10)


def main():
    shell()
    frame()
    hung()
    lift()
    west_side()
    east_side()
    back_wall()
    loose()
    strips = kit.Zone("thresholds")
    kit.threshold(strips, -28.5, -24.9, 9.268, F)
    kit.threshold(strips, -19.9, -8.0, 9.090, 0.020)  # Luigi's next door
    small = kit.oak(1024, 7)
    kit.write({"wall": kit.jpeg(wall_picture(), 90), "floor": kit.jpeg(floor_picture(), 90), "oak": kit.jpeg(small, 88), "print": kit.jpeg(print_picture(*sys.argv[1:3]), 92)}, "scripts/make-embassy-workshop.py")
    if "--solids" in sys.argv:
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(kit.solids), encoding="utf-8")


if __name__ == "__main__":
    main()
