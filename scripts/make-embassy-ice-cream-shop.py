#!/usr/bin/env python3
"""Fits out Scoop & Swirl, the ice-cream shop: assets/embassy-ice-cream-shop.glb.

    python3 scripts/make-embassy-ice-cream-shop.py [SANS.ttf SLAB.ttf SCRIPT.ttf] [--solids FILE]

Needs numpy and pillow; run it from the repository root. The bundled shop used
Inter, Alfa Slab One and Lobster (all SIL Open Font License); without fonts the
menus and posters are taken from the current model. It borrows the furniture of
make-embassy-brew-shop.py, its neighbour. The shop stands between Brew & Chew
and the station; its front runs slantwise from one to the other. Coordinates
are the map's; the model stands at (32, 0, -65). `--solids` writes the shell,
the collision boxes, the panes and the lamps for the map.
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
spec = importlib.util.spec_from_file_location("brew", HERE / "make-embassy-brew-shop.py")
brew = importlib.util.module_from_spec(spec)
spec.loader.exec_module(brew)
bk, kit = brew.bk, brew.kit
V, Y, Zone, shade, rot, rect, solid, ball = kit.V, kit.Y, kit.Zone, kit.shade, kit.rot, kit.rect, kit.solid, bk.ball
picture, cell, cell_uv, poster_uv = brew.picture, brew.cell, brew.cell_uv, brew.poster_uv
kit.OUT = HERE.parent / "assets" / "embassy-ice-cream-shop.glb"
AT = V(32, 0, -65)
rng = random.Random(1904)
kit.FLOOR = 0.02
kit.MATERIALS = {
    "floor": ("floor", 0, 0.38, None), "wood": ("wood", 0, 0.58, None), "print": ("print", 0, 0.55, None), "menu": ("print", 0, 0.5, (0.75, 0.75, 0.75)),
    "ice": (None, 0, 0.42, None), "wafer": (None, 0, 0.7, None), "sugar": (None, 0, 0.35, None), "plain": (None, 0, 0.75, None), "fruit": (None, 0, 0.25, None),
    "paint": (None, 0.05, 0.38, None), "steel": (None, 0.75, 0.32, None), "leather": (None, 0, 0.6, None), "lacquer": (None, 0, 0.5, None),
    "ceramic": (None, 0, 0.22, None), "cloth": (None, 0, 0.9, None), "leaf": (None, 0, 0.55, None),
    "glow": (None, 0, 0.5, (1.0, 0.88, 0.72)), "neon": (None, 0, 0.5, (1.0, 0.12, 0.30)), "neony": (None, 0, 0.5, (1.0, 0.55, 0.12)),
}
IVORY, BERRY, WINE, MINT, CREAM = (0.86, 0.80, 0.68), (0.70, 0.16, 0.32), (0.40, 0.06, 0.16), (0.50, 0.74, 0.66), (0.96, 0.93, 0.85)
BLUSH, BLACK, STEEL, OAK, BRASS, WAFER = (0.93, 0.76, 0.73), (0.045, 0.048, 0.050), (0.74, 0.75, 0.75), (0.92, 0.84, 0.72), (0.70, 0.56, 0.28), (0.80, 0.54, 0.27)
brew.GREEN, brew.CREAM = BERRY, CREAM  # the borrowed chairs and parasols
X0, X1, Z0 = 27.61, 36.39, -67.84  # inside faces of the room
CEIL, OPEN = 3.34, 3.05  # as next door, so the two fronts line up
A, B = V(27.5, 0, -61.36), V(36.55, 0, -64.55)  # the ends of the front
LONG = float(np.linalg.norm(B - A))
ALONG = (B - A) / LONG
YAW = math.atan2(-ALONG[2], ALONG[0])
R = rot(YAW)
OUTWARD = R @ V(0, 0, 1)
LEFT, RIGHT = 0.82, LONG - 0.82
SHELL, PANES, LAMPS = [], [], []


def at(u, y, d=0.0):
    """A point `u` along the front, `y` up and `d` out from it."""
    return A + ALONG * u + Y * y + OUTWARD * d


def front_z(x):
    return A[2] + (x - A[0]) * (B[2] - A[2]) / (B[0] - A[0])


# ---------------------------------------------------------------- pictures
FLAVOURS = [("Vanilla", (250, 236, 200)), ("Strawberry", (240, 130, 146)), ("Pistachio", (168, 190, 108)), ("Chocolate", (92, 54, 36)), ("Mango", (250, 178, 54)), ("Mint Chip", (166, 222, 196)),
            ("Blueberry", (122, 100, 170)), ("Hazelnut", (180, 134, 90)), ("Raspberry", (206, 40, 78)), ("Stracciatella", (246, 240, 226)), ("Lemon", (250, 232, 120)), ("Caramel", (214, 148, 70)),
            ("Coconut", (252, 250, 244)), ("Coffee", (150, 106, 74)), ("Cherry", (170, 26, 50)), ("Bubblegum", (150, 200, 236)), ("Peach", (250, 184, 138)), ("Cookies", (222, 214, 204))]
TONE = {n: tuple(c) for n, c in FLAVOURS}


def scoop(d, x, y, r, c):
    """One scoop, middle x, its foot at y."""
    dark, light = tuple(int(v * 0.84) for v in c), tuple(min(255, int(v * 1.08 + 10)) for v in c)
    d.ellipse((x - r, y - r * 1.75, x + r, y + r * 0.25), fill=c)
    for i in range(7):
        a = x - r * 1.08 + i * r * 0.31
        d.ellipse((a, y - r * 0.42 + (i % 2) * r * 0.10, a + r * 0.42, y + r * 0.10 + (i % 3) * r * 0.10), fill=c if i % 2 else dark)
    d.ellipse((x - r * 0.58, y - r * 1.48, x - r * 0.02, y - r * 1.02), fill=light)
    q = random.Random(int(x * 7 + y))
    for _ in range(12):
        a, b = x + q.uniform(-0.7, 0.7) * r, y - r * q.uniform(0.3, 1.3)
        d.arc((a, b, a + r * 0.3, b + r * 0.13), 0, 160, fill=dark, width=max(1, int(r * 0.035)))


def cornet(d, x, y, w, names):
    """A cone standing on its tip at y, `w` wide, with scoops piled up."""
    h = w * 1.75
    d.polygon([(x - w / 2, y - h), (x + w / 2, y - h), (x, y)], fill=(222, 158, 84))
    n = 5
    for i in range(1, n):
        t = i / n
        d.line((x - w / 2 + w * t, y - h, x + w / 2 * t, y - h * t), fill=(180, 114, 50), width=max(2, int(w * 0.02)))
        d.line((x + w / 2 - w * t, y - h, x - w / 2 * t, y - h * t), fill=(180, 114, 50), width=max(2, int(w * 0.02)))
    if len(names) == 3:
        scoop(d, x, y - h - w * 0.62, w * 0.42, TONE[names[2]])
    r = w * (0.36 if len(names) > 1 else 0.52)
    for k, n in enumerate(names[:2]):
        scoop(d, x + ((k - 0.5) * w * 0.56 if len(names) > 1 else 0), y - h + w * 0.05, r, TONE[n])
    d.rounded_rectangle((x - w * 0.55, y - h - w * 0.02, x + w * 0.55, y - h + w * 0.10), w * 0.04, fill=(206, 140, 68))


def sundae(d, x, y, h, names=("Vanilla", "Strawberry", "Chocolate")):
    """A footed glass, middle x, foot y."""
    w = h * 0.36
    d.ellipse((x - w * 0.62, y - h * 0.06, x + w * 0.62, y), fill=(206, 222, 226))
    d.rectangle((x - w * 0.09, y - h * 0.24, x + w * 0.09, y - h * 0.03), fill=(206, 222, 226))
    for k, dx in ((0, -0.42), (1, 0.42), (2, 0.0)):
        scoop(d, x + dx * w, y - h * (0.56 if k < 2 else 0.68), w * 0.52, TONE[names[k]])
    d.polygon([(x - w, y - h * 0.62), (x + w, y - h * 0.62), (x + w * 0.42, y - h * 0.22), (x - w * 0.42, y - h * 0.22)], fill=(222, 236, 238))
    d.polygon([(x - w * 0.86, y - h * 0.58), (x + w * 0.86, y - h * 0.58), (x + w * 0.36, y - h * 0.25), (x - w * 0.36, y - h * 0.25)], fill=TONE[names[1]])
    d.polygon([(x - w * 0.70, y - h * 0.46), (x + w * 0.70, y - h * 0.46), (x + w * 0.36, y - h * 0.25), (x - w * 0.36, y - h * 0.25)], fill=(150, 30, 50))
    d.polygon([(x + w * 0.30, y - h * 0.80), (x + w * 0.62, y - h * 1.08), (x + w * 0.86, y - h * 1.00), (x + w * 0.62, y - h * 0.70)], fill=(222, 158, 84))
    d.ellipse((x - w * 0.18, y - h * 1.06, x + w * 0.18, y - h * 0.93), fill=(196, 16, 36))


def shake(d, x, y, h, c):
    w = h * 0.23
    d.line((x + w * 0.2, y - h * 0.7, x + w * 0.9, y - h * 1.12), fill=(206, 40, 78), width=max(3, int(h * 0.035)))
    d.polygon([(x - w, y - h * 0.82), (x + w, y - h * 0.82), (x + w * 0.66, y), (x - w * 0.66, y)], fill=(226, 238, 240))
    d.polygon([(x - w * 0.86, y - h * 0.80), (x + w * 0.86, y - h * 0.80), (x + w * 0.56, y - h * 0.05), (x - w * 0.56, y - h * 0.05)], fill=c)
    for k in range(3):
        r = w * (0.95 - k * 0.27)
        d.ellipse((x - r, y - h * (0.90 + k * 0.07), x + r, y - h * (0.76 + k * 0.07)), fill=(252, 248, 238))


MENU = [
    ("GELATO", (("One Scoop", "2.20"), ("Two Scoops", "3.80"), ("Three Scoops", "5.20"), ("Waffle Cone", "+0.80"), ("Tub to Go", "9.50")), "cones"),
    ("SUNDAES", (("Classic Fudge", "6.40"), ("Cherry Bomb", "6.80"), ("Banana Split", "7.20"), ("Berry Garden", "6.90"), ("Nutty Brownie", "7.50")), "sundae"),
    ("SHAKES", (("Vanilla Malt", "4.60"), ("Strawberry", "4.60"), ("Double Choc", "4.90"), ("Salted Caramel", "5.10"), ("Iced Coffee", "3.90")), "shake"),
    ("ON TOP", (("Sprinkles", "0.40"), ("Hot Fudge", "0.80"), ("Whipped Cream", "0.60"), ("Hazelnuts", "0.70"), ("Fresh Berries", "1.10")), "single"),
]


def prints(sans, slab, script):
    """2048 square: four menus, the flavour tags, the blade sign, the mark and strips, then posters."""
    berry, wine, cream, mint, gold, ink = (176, 44, 84), (108, 20, 46), (252, 246, 232), (150, 204, 186), (242, 190, 74), (58, 34, 36)
    img = Image.new("RGB", (2048, 2048), berry)
    d = ImageDraw.Draw(img)
    f = lambda face, s: ImageFont.truetype(face, s)

    def fitted(text, face, size, room):
        while f(face, size).getlength(text) > room:
            size -= 1
        return f(face, size)

    for i, (title, rows, art) in enumerate(MENU):
        x, y = cell(i)
        d.rectangle((x, y, x + 511, y + 511), fill=cream if i % 2 == 0 else (250, 226, 224))
        d.rectangle((x, y, x + 511, y + 92), fill=berry)
        d.rectangle((x, y + 92, x + 511, y + 99), fill=mint)
        d.text((x + 256, y + 46), title, font=fitted(title, slab, 56, 440), fill=cream, anchor="mm")
        if art == "cones":
            for q, n in ((-130, ("Pistachio",)), (0, ("Vanilla", "Strawberry")), (130, ("Mango",))):
                cornet(d, x + 256 + q, y + 252, 56, n)
        elif art == "sundae":
            for q, n in ((-110, ("Vanilla", "Cherry", "Chocolate")), (0, ("Vanilla", "Strawberry", "Pistachio")), (110, ("Caramel", "Raspberry", "Vanilla"))):
                sundae(d, x + 256 + q, y + 252, 118, n)
        elif art == "shake":
            for q, n in ((-110, "Vanilla"), (0, "Strawberry"), (110, "Chocolate")):
                shake(d, x + 256 + q, y + 252, 112, TONE[n])
        else:
            for q in range(5):
                scoop(d, x + 72 + q * 92, y + 214, 40, FLAVOURS[(q * 5 + 1) % 18][1])
                for k in range(16):
                    r = random.Random(q * 40 + k)
                    a, b = x + 72 + q * 92 + r.uniform(-28, 28), y + 186 + r.uniform(-34, 4)
                    d.line((a, b, a + r.uniform(-7, 7), b + r.uniform(-5, 5)), fill=[(206, 40, 78), (250, 190, 50), (90, 160, 220), (90, 180, 110)][k % 4], width=4)
        for k, (a, b) in enumerate(rows):
            yy = y + 286 + k * 45
            d.text((x + 34, yy), a, font=f(sans, 30), fill=ink, anchor="lm")
            d.text((x + 478, yy), b, font=f(sans, 30), fill=berry, anchor="rm")
            d.line((x + 34, yy + 21, x + 478, yy + 21), fill=(226, 206, 196), width=1)
    # Tile 4: a tag for every flavour, 3 across and 6 down.
    x, y = cell(4)
    for i, (n, c) in enumerate(FLAVOURS):
        a, b = x + i % 3 * 170, y + i // 3 * 85
        d.rectangle((a, b, a + 169, b + 84), fill=cream)
        d.rectangle((a, b, a + 169, b + 15), fill=c)
        d.text((a + 85, b + 50), n, font=fitted(n, script, 38, 154), fill=wine, anchor="mm")
    x, y = cell(5)
    d.rectangle((x, y, x + 511, y + 511), fill=berry)
    d.rectangle((x + 14, y + 14, x + 497, y + 497), outline=gold, width=8)
    cornet(d, x + 256, y + 330, 118, ("Vanilla", "Pistachio"))
    for t, yy, c, s, face in (("SCOOP", 382, cream, 84, slab), ("& Swirl", 450, gold, 66, script)):
        d.text((x + 256, y + yy), t, font=fitted(t, face, s, 420), fill=c, anchor="mm")
    x, y = cell(6)
    d.rectangle((x, y, x + 511, y + 511), fill=(238, 196, 188))
    d.ellipse((x + 26, y + 26, x + 486, y + 486), fill=berry, outline=gold, width=12)
    cornet(d, x + 256, y + 436, 116, ("Strawberry", "Pistachio", "Vanilla"))
    x, y = cell(7)
    d.rectangle((x, y, x + 511, y + 511), fill=wine)
    d.text((x + 256, y + 70), "ORDER HERE", font=fitted("ORDER HERE", slab, 74, 470), fill=cream, anchor="mm")
    d.rectangle((x, y + 140, x + 511, y + 300), fill=mint)
    d.text((x + 256, y + 220), "CHURNED DAILY", font=fitted("CHURNED DAILY", slab, 74, 470), fill=wine, anchor="mm")
    d.rectangle((x, y + 300, x + 511, y + 511), fill=berry)
    d.text((x + 256, y + 400), "Scoop & Swirl", font=fitted("Scoop & Swirl", script, 92, 460), fill=cream, anchor="mm")
    # Posters, 512 by 1024.
    x, y = 0, 1024
    d.rectangle((x, y, x + 511, y + 1023), fill=mint)
    for t, yy, s, c, face in (("THREE", 110, 120, wine, slab), ("is the magic number", 214, 56, berry, script)):
        d.text((x + 256, y + yy), t, font=fitted(t, face, s, 440), fill=c, anchor="mm")
    cornet(d, x + 256, y + 930, 186, ("Strawberry", "Mango", "Vanilla"))
    x = 512
    d.rectangle((x, y, x + 511, y + 1023), fill=wine)
    d.rectangle((x + 22, y + 22, x + 489, y + 1001), outline=gold, width=4)
    for t, yy, s, c, face in (("THE", 100, 60, cream, sans), ("CHERRY", 180, 110, cream, slab), ("BOMB", 290, 120, gold, slab)):
        d.text((x + 256, y + yy), t, font=fitted(t, face, s, 420), fill=c, anchor="mm")
    sundae(d, x + 256, y + 860, 440, ("Vanilla", "Cherry", "Chocolate"))
    d.text((x + 256, y + 940), "ONLY 6.80", font=f(sans, 44), fill=cream, anchor="mm")
    x = 1024
    d.rectangle((x, y, x + 511, y + 1023), fill=(250, 214, 206))
    for t, yy, s, c, face in (("SHAKE", 110, 120, berry, slab), ("it like you mean it", 214, 56, wine, script)):
        d.text((x + 256, y + yy), t, font=fitted(t, face, s, 440), fill=c, anchor="mm")
    for q, h, n in ((-140, 470, "Strawberry"), (140, 470, "Pistachio"), (0, 540, "Chocolate")):
        shake(d, x + 256 + q, y + 920, h, TONE[n])
    x = 1536
    chalk = kit.noise(512, 1024, 12, 24, 3)[..., None] * 16 + np.array([34, 37, 36])
    img.paste(Image.fromarray(chalk.astype(np.uint8)), (x, y))
    for t, yy, s, c, face in (("Today", 120, 130, cream, script), ("FLAVOUR OF THE DAY", 250, 50, gold, sans), ("CHERRY", 335, 92, (244, 150, 170), slab), ("TWO SCOOPS", 460, 54, gold, sans),
                              ("3.80", 540, 92, cream, slab), ("Melts faster", 850, 72, cream, script), ("than you can reload.", 930, 46, cream, sans)):
        d.text((x + 256, y + yy), t, font=fitted(t, face, s, 440), fill=c, anchor="mm")
    cornet(d, x + 256, y + 800, 80, ("Vanilla", "Strawberry"))
    return img


def checker():
    """Four by four glazed tiles of 30 cm, cream and rose, with worn joints."""
    n = 1024
    r = np.random.default_rng(8)
    img = np.zeros((n, n, 3))
    grain = kit.noise(n, n, 160, 160, 1) * 0.5 + kit.noise(n, n, 22, 30, 2) * 0.5
    for i in range(4):
        for j in range(4):
            c = np.array([0.86, 0.80, 0.70] if (i + j) % 2 == 0 else [0.66, 0.40, 0.39]) * (0.94 + 0.10 * r.random())
            img[i * 256:(i + 1) * 256, j * 256:(j + 1) * 256] = c
    img *= (0.90 + 0.18 * grain)[..., None]
    q = np.minimum(np.arange(n) % 256, 255 - np.arange(n) % 256)
    joint = np.minimum(q[:, None], q[None, :])
    img = np.where((joint < 3)[..., None], np.array([0.46, 0.41, 0.36]) * (0.9 + 0.2 * grain)[..., None], img)
    img = np.where(((joint >= 3) & (joint < 6))[..., None], img * 0.88, img)
    return Image.fromarray((np.clip(img, 0, 1) * 255).astype(np.uint8))


# ------------------------------------------------------------------- shell
def shell(name, lo, hi, color, r=None, hidden=False):
    """Part of the building the map draws; `r` lies along the slanted front."""
    lo, hi = V(*lo), V(*hi)
    c = (lo + hi) / 2
    q = [0.0, 0.0, 0.0, 1.0]
    if r is not None:
        c, q = at(*c), [0.0, round(math.sin(YAW / 2), 7), 0.0, round(math.cos(YAW / 2), 7)]
    entry = {"name": name, "pos": [round(float(v), 4) for v in c], "rot": q, "size": [round(float(v), 4) for v in hi - lo], "color": color}
    if hidden:
        entry["collision_only"] = True
    SHELL.append(entry)


def building():
    wall, inner = 0xD8B79F, 0xF0DDD0
    shell("brick", (27.5, 0, -68.0), (36.55, 5, -67.85), wall)
    shell("brick", (36.4, 0, -67.85), (36.55, 5, -64.72), wall)
    shell("stucco", (27.5, 0, -67.85), (27.6, 3.35, -61.62), inner)
    for a, b, y in ((0, LEFT, 0), (RIGHT, LONG, 0), (LEFT, RIGHT, OPEN)):
        shell("brick", (a, y, -0.15), (b, 5, 0), wall, R)
    # The roof fills the slanted plan in strips, drawn by the mesh.
    shell("brick", (27.5, CEIL + 0.02, -67.85), (36.4, 4.98, -64.8), wall, hidden=True)
    n = 16
    for i in range(n):
        a, b = 27.5 + 8.9 * i / n, 27.5 + 8.9 * (i + 1) / n
        if front_z(b) - 0.17 > -64.75:
            shell("brick", (a, CEIL + 0.02, -64.8), (b, 4.98, front_z(b) - 0.17), wall, hidden=True)
    z = Zone("roof")
    stone, over = (0.72, 0.64, 0.52), 0.08
    p = [at(0.085, 0, over), at(LONG + 0.02, 0, over), V(36.58, 0, -68.08), V(27.585, 0, -68.08)]
    z.quad("plain", [q + Y * 5.1 for q in p], [(0, 0)] * 4, stone, Y)
    z.quad("plain", [q + Y * 5.0 for q in p], [(0, 0)] * 4, shade(stone, 0.8), -Y)
    mid = sum(p) / 4
    for a, b in zip(p, p[1:] + p[:1]):
        z.quad("plain", [a + Y * 5.0, b + Y * 5.0, b + Y * 5.1, a + Y * 5.1], [(0, 0)] * 4, stone, (a + b) / 2 - mid)


def front():
    z = Zone("shopfront")
    put = lambda mat, u, y, d, size, c: z.box(mat, at(u, y, d), size, c, R)  # noqa: E731
    line = shade(IVORY, 0.80)
    for u in (0.42, LONG - 0.42):
        put("paint", u, 2.19, 0.035, (0.80, 4.38, 0.07), IVORY)
        put("paint", u, 0.14, 0.055, (0.83, 0.28, 0.11), WINE)
        put("paint", u, 0.295, 0.045, (0.82, 0.03, 0.09), line)
        for y0, y1 in ((0.42, 1.55), (1.70, 3.05)):
            for a, b, w, h in ((u, y0, 0.54, 0.028), (u, y1, 0.54, 0.028), (u - 0.27, (y0 + y1) / 2, 0.028, y1 - y0), (u + 0.27, (y0 + y1) / 2, 0.028, y1 - y0)):
                put("paint", a, b, 0.077, (w, h, 0.016), line)
            put("paint", u, (y0 + y1) / 2, 0.0735, (0.40, y1 - y0 - 0.14, 0.009), shade(IVORY, 0.92))
        put("paint", u, 3.22, 0.06, (0.83, 0.07, 0.12), line)
    mid = LONG / 2
    put("paint", mid, 3.15, 0.03, (LONG - 1.6, 0.20, 0.06), IVORY)
    for y, h, d in ((4.36, 0.05, 0.14), (4.42, 0.07, 0.22), (4.475, 0.04, 0.28)):
        put("paint", mid, y, d / 2, (LONG - 0.06, h, d), shade(IVORY, 0.95))
    put("glow", mid, 4.325, 0.10, (7.2, 0.014, 0.05), (1, 1, 1))
    # The rolled shutter, its guides and the box it rolls up in.
    s = -0.13
    for k in range(5):
        z.tube("steel", [at(LEFT + 0.03, 3.035 - k * 0.055, s), at(RIGHT - 0.03, 3.035 - k * 0.055, s)], 0.026, shade(STEEL, 0.62), 10, False)
    put("steel", mid, 2.765, s, (RIGHT - LEFT - 0.06, 0.085, 0.05), shade(STEEL, 0.5))
    put("plain", mid, 2.715, s, (RIGHT - LEFT - 0.08, 0.018, 0.035), BLACK)
    for u, k in ((LEFT, 1), (RIGHT, -1)):
        for dz in (-0.045, 0.045):
            put("steel", u + k * 0.03, OPEN / 2, s + dz, (0.06, OPEN, 0.012), shade(STEEL, 0.55))
        put("steel", u + k * 0.004, OPEN / 2, s, (0.008, OPEN, 0.10), shade(STEEL, 0.4))
        put("paint", u + k * 0.004, OPEN / 2, -0.035, (0.010, OPEN, 0.07), IVORY)
    put("paint", mid, 3.20, -0.40, (RIGHT - LEFT + 0.2, 0.30, 0.42), (0.80, 0.78, 0.72))
    put("steel", mid, 0.018, -0.02, (RIGHT - LEFT, 0.014, 0.07), BRASS)
    # Inside of the front wall, beside and over the opening.
    for a, b in ((0.10, LEFT), (RIGHT, LONG - 0.12)):
        z.quad("plain", [at(a, 0, -0.155), at(b, 0, -0.155), at(b, CEIL, -0.155), at(a, CEIL, -0.155)], [(0, 0)] * 4, BLUSH, -OUTWARD)
    # The blade sign.
    u, y = LONG - 0.42, 3.80
    put("steel", u, y + 0.44, 0.33, (0.03, 0.03, 0.66), BLACK)
    put("paint", u, y, 0.38, (0.09, 0.66, 0.60), WINE)
    for k in (-1, 1):
        picture(z, "print", cell_uv(5), at(u + k * 0.047, y, 0.38), -k * OUTWARD, (0, 1, 0), 0.56, 0.60)
        z.tube("steel", [at(u, y + 0.33, 0.38 + k * 0.2), at(u, y + 0.44, 0.38 + k * 0.2)], 0.008, BLACK, 6)
    for u in (0.42, LONG - 0.42):
        shell("wood", (u - 0.4, 0, 0), (u + 0.4, 4.35, 0.08), 0x6A4A32, R, True)


def neon_cone(z, c, right, k=1.0):
    """A cornet in glass tube, 1.1 m tall, on a dark board."""
    c, r = V(*c), V(*right)
    n = np.cross(r, Y)
    p = lambda a, b, d=0.03: c + r * a * k + Y * b * k + n * d  # noqa: E731
    z.tube("neony", [p(-0.24, 0.02), p(0, -0.56), p(0.24, 0.02), p(-0.24, 0.02)], 0.011, (1, 1, 1), 8)
    for a in (-0.08, 0.08):
        z.tube("neony", [p(a, 0.0), p(a * 1.7 + (0.09 if a < 0 else -0.09), -0.30)], 0.006, (1, 1, 1), 6)
    for x, y, q in ((-0.13, 0.14, 0.15), (0.13, 0.14, 0.15), (0, 0.36, 0.16)):
        z.tube("neon", [p(x + math.cos(math.radians(t)) * q, y + math.sin(math.radians(t)) * q) for t in range(-30, 211, 15)], 0.011, (1, 1, 1), 8)
    for x, y in ((-0.2, -0.05), (0.2, -0.05), (0, 0.45)):
        z.tube("steel", [p(x, y, 0.0), p(x, y, 0.03)], 0.008, STEEL, 6)


# -------------------------------------------------------------------- room
def room():
    z = Zone("room")
    k = 1 / 1.2
    p = [(X0, front_z(X0)), (X1, front_z(X1)), (X1, Z0), (X0, Z0)]
    z.quad("floor", [V(a, kit.FLOOR, b) for a, b in p], [(a * k, b * k) for a, b in p], (1, 1, 1), Y)
    z.quad("plain", [V(a, CEIL, b) for a, b in p], [(0, 0)] * 4, (0.94, 0.92, 0.88), -Y)
    west, east = front_z(X0) - 0.17, front_z(X1) - 0.17
    for a, b, n in (((X0, Z0), (X0, west), (1, 0, 0)), ((X1, Z0), (X1, east), (-1, 0, 0)), ((X0, Z0), (X1, Z0), (0, 0, 1))):
        z.quad("plain", [V(a[0], 0, a[1]), V(b[0], 0, b[1]), V(b[0], CEIL, b[1]), V(a[0], CEIL, a[1])], [(0, 0)] * 4, BLUSH, n)
    z.box("paint", ((X0 + X1) / 2, 0.06, Z0 + 0.008), (X1 - X0, 0.12, 0.016), WINE)
    z.box("paint", (X1 - 0.008, 0.06, (Z0 + east) / 2), (0.016, 0.12, east - Z0), WINE)
    # Boards striped like an awning up the west wall, under a rail.
    n = int((west - Z0) / 0.14)
    w = (west - Z0) / n
    for i in range(n):
        z.box("paint", (X0 + 0.012, 0.86, Z0 + (i + 0.5) * w), (0.024, 1.72, w - 0.005), BERRY if i % 2 else CREAM, faces="XzZYy")
    z.box("paint", (X0 + 0.03, 1.74, (Z0 + west) / 2), (0.06, 0.05, west - Z0), CREAM)
    for x in (28.9, 31.0, 33.1, 35.2):
        for q in (-66.6, -64.6):
            if q < front_z(x) - 0.6:
                z.lathe("plain", [(0.055, -0.012), (0.085, -0.008), (0.09, 0.0)], (x, CEIL, q), (0.98, 0.98, 0.96), 20)
                z.lathe("glow", [(0, -0.006), (0.056, -0.006)], (x, CEIL, q), (1, 1, 1), 16)
    for i, q in ((0, -66.9), (2, -63.0)):
        poster(z, i, (X0 + 0.02, 2.42, q), (0, 0, -1), 0.52)
    neon_cone(z, (X0 + 0.02, 2.46, -64.95), (0, 0, -1), 1.05)
    poster(z, 1, (28.75, 2.0, Z0 + 0.01), (1, 0, 0), 0.66)
    picture(z, "print", cell_uv(6), (X1 - 0.01, 2.35, -65.3), (0, 0, 1), (0, 1, 0), 0.72, 0.72)
    LAMPS.extend([{"pos": [30.2, 2.9, -64.2], "intensity": 650000.0, "range": 8.0, "radius": 0.35}, {"pos": [34.0, 2.9, -65.2], "intensity": 650000.0, "range": 8.0, "radius": 0.35}])


def poster(z, i, c, right, w):
    c, r = V(*c), V(*right)
    n = np.cross(r, Y)
    picture(z, "print", poster_uv(i), c + n * 0.012, r, Y, w, w * 2)
    side = lambda q: V(*(abs(r) * q[0] + V(0, q[1], 0) + abs(n) * 0.03))  # noqa: E731
    for s in (-1, 1):
        z.box("paint", c + r * s * (w / 2 + 0.012) + n * 0.01, side((0.024, w * 2 + 0.048)), WINE)
        z.box("paint", c + Y * s * (w + 0.012) + n * 0.01, side((w + 0.048, 0.024)), WINE)


def tone(name):
    return tuple(v / 255 for v in TONE[name])


def scoop3(z, c, r, col, seed=0):
    """A scooped ball with its ragged skirt."""
    c, q = V(*c), random.Random(seed)
    phase = q.uniform(0, 6)
    prof = [(0.0, -0.35), (0.80, -0.42), (1.10, -0.30), (1.06, -0.16), (0.94, -0.06), (0.99, 0.12), (0.92, 0.40), (0.74, 0.68), (0.42, 0.90), (0.0, 1.0)]
    n = 18
    pts, nrm, cols, tris = [], [], [], []
    for i, (a, b) in enumerate(prof):
        for k in range(n):
            t = math.tau * k / n
            ragged = 1 + (0.10 * math.sin(t * 5 + phase) + 0.05 * math.sin(t * 9 + phase * 2)) * (1.0 if 1 <= i <= 3 else 0.12)
            pts.append(c + V(math.cos(t) * a * ragged, b + (0.05 * math.sin(t * 4 + phase) if 1 <= i <= 3 else 0), math.sin(t) * a * ragged) * r)
            nrm.append(V(math.cos(t) * a, b * 0.9 + 0.05, math.sin(t) * a) / math.sqrt(a * a + (b * 0.9 + 0.05) ** 2 + 1e-6))
            cols.append(shade(col, (0.86 if i in (1, 4) else 1.0) * q.uniform(0.94, 1.06)))
    for i in range(len(prof) - 1):
        for k in range(n):
            a, b = i * n + k, i * n + (k + 1) % n
            tris += [(a, a + n, b + n), (a, b + n, b)]
    z.mesh("ice", pts, nrm, [(0, 0)] * len(pts), cols, tris)


def gelato(z, x, y, zz, w, d, name, seed):
    """A steel pan heaped with gelato, worked into ridges with the spatula."""
    col = tone(name)
    for s in (-1, 1):
        z.box("steel", (x + s * (w / 2 - 0.005), y, zz), (0.010, 0.03, d), STEEL)
        z.box("steel", (x, y, zz + s * (d / 2 - 0.005)), (w, 0.03, 0.010), STEEL)
    q = random.Random(seed)
    phase, lean, nx, nz = q.uniform(0, 6), q.choice((-1, 1)), 26, 16
    iw, idp = w - 0.02, d - 0.02

    def height(a, b):
        dome = max(0.0, (1 - a ** 4) * (1 - b ** 4)) ** 0.6
        wave = math.sin((a * 5.2 + lean * b * 1.6) * math.pi / 1.6 + phase + 0.8 * math.sin(b * 2.2))
        return -0.02 + dome * (0.085 + 0.030 * wave + 0.012 * math.sin(a * 17 + b * 6 + phase))

    ripple = {"Vanilla": None, "Stracciatella": (0.20, 0.11, 0.07), "Mint Chip": (0.20, 0.11, 0.07), "Cherry": (0.42, 0.02, 0.07), "Caramel": (0.52, 0.26, 0.07), "Cookies": (0.16, 0.12, 0.11), "Hazelnut": (0.36, 0.20, 0.10)}.get(name)
    pts, nrm, cols, tris = [], [], [], []
    for j in range(nz + 1):
        for i in range(nx + 1):
            a, b = 2 * i / nx - 1, 2 * j / nz - 1
            h, e = height(a, b), 0.02
            pts.append(V(x + a * iw / 2, y + h, zz + b * idp / 2))
            v = V(-(height(a + e, b) - height(a - e, b)) / (e * iw), 1, -(height(a, b + e) - height(a, b - e)) / (e * idp))
            nrm.append(v / np.linalg.norm(v))
            c = shade(col, 0.80 + 2.2 * max(0, h) + q.uniform(-0.02, 0.02))
            if ripple and math.sin(a * 9 + b * 4 + phase * 3) > 0.86:
                c = ripple
            cols.append(c)
    for j in range(nz):
        for i in range(nx):
            a = j * (nx + 1) + i
            tris += [(a, a + nx + 1, a + nx + 2), (a, a + nx + 2, a + 1)]
    z.mesh("ice", pts, nrm, [(0, 0)] * len(pts), cols, tris)
    bits = {"Stracciatella": (0.16, 0.08, 0.05), "Mint Chip": (0.16, 0.08, 0.05), "Pistachio": (0.42, 0.52, 0.18), "Hazelnut": (0.50, 0.30, 0.14), "Cookies": (0.12, 0.09, 0.08), "Strawberry": (0.72, 0.06, 0.10),
            "Raspberry": (0.60, 0.03, 0.12), "Blueberry": (0.16, 0.12, 0.34), "Cherry": (0.45, 0.02, 0.06), "Coconut": (0.98, 0.96, 0.90)}.get(name)
    if bits:
        for _ in range(16):
            a, b = q.uniform(-0.8, 0.8), q.uniform(-0.7, 0.7)
            c = V(x + a * iw / 2, y + height(a, b) + 0.004, zz + b * idp / 2)
            if name in ("Strawberry", "Raspberry", "Blueberry", "Cherry"):
                ball(z, "fruit", c, q.uniform(0.008, 0.013), bits, 0.85, 7)
            else:
                z.box("wafer", c, (q.uniform(0.012, 0.03), 0.004, q.uniform(0.008, 0.016)), bits, rot(q.random() * 6, q.uniform(-0.5, 0.5), q.uniform(-0.5, 0.5)))


def waffle_cone(z):
    """An empty cone, 15 cm, standing on its rim."""
    z.lathe("wafer", [(0.036, 0.0), (0.034, 0.02), (0.004, 0.15), (0, 0.152)], (0, 0, 0), WAFER, 16)
    for s in (-1, 1):
        for k in range(5):
            t0 = math.tau * k / 5
            z.tube("wafer", [V(math.cos(t0 + s * q * 0.35) * (0.0365 - q * 0.0066), 0.004 + q * 0.030, math.sin(t0 + s * q * 0.35) * (0.0365 - q * 0.0066)) for q in range(5)], 0.0012, shade(WAFER, 0.74), 4, False)


def tub(z):
    """A striped paper tub, nested stacks of which stand on the shelf."""
    z.lathe("plain", [(0, 0), (0.034, 0), (0.046, 0.055), (0.048, 0.056), (0.046, 0.058)], (0, 0, 0), CREAM, 18)
    z.lathe("plain", [(0.0375, 0.014), (0.0445, 0.046)], (0, 0, 0), BERRY, 18)


def coupe(z, flavours, seed):
    """A footed glass dish with three scoops, sauce, a wafer and a cherry."""
    z.lathe("ceramic", [(0, 0), (0.042, 0), (0.042, 0.005), (0.010, 0.014), (0.009, 0.05), (0.040, 0.066), (0.064, 0.105), (0.066, 0.106), (0.060, 0.104), (0, 0.078)], (0, 0, 0), (0.86, 0.93, 0.93), 24)
    for i, n in enumerate(flavours):
        a = math.tau * i / 3 + seed
        scoop3(z, (math.cos(a) * 0.026, 0.105 + (0.030 if i == 2 else 0), math.sin(a) * 0.026), 0.030, tone(n), seed * 10 + i)
    z.lathe("fruit", [(0.026, -0.012), (0.020, 0.002), (0, 0.008)], (0, 0.160, 0), (0.24, 0.11, 0.06), 12)
    ball(z, "fruit", (0, 0.176, 0), 0.010, (0.70, 0.02, 0.06), 1, 10)
    z.box("wafer", (0.030, 0.175, -0.02), (0.022, 0.085, 0.004), WAFER, rot(0.5, 0.2, -0.35))
    z.tube("steel", [V(-0.02, 0.10, 0.03), V(-0.07, 0.18, 0.06)], 0.0025, STEEL, 5)


def spoons(z):
    z.lathe("ceramic", [(0, 0), (0.036, 0), (0.040, 0.10), (0.037, 0.10), (0.034, 0.01), (0, 0.01)], (0, 0, 0), MINT, 18)
    for k in range(9):
        a = math.tau * k / 9
        z.box("lacquer", (math.cos(a) * 0.022, 0.12, math.sin(a) * 0.022), (0.008, 0.11, 0.003), [BERRY, CREAM, MINT][k % 3], rot(a, 0.10 * math.cos(a), 0.10 * math.sin(a)))


def jar(z, fill, seed):
    """A sweet jar seen through to what fills it."""
    q = random.Random(seed)
    z.lathe("fruit", [(0, 0), (0.050, 0), (0.056, 0.010), (0.056, 0.125), (0.046, 0.142)], (0, 0, 0), shade(fill, 0.9), 20)
    for _ in range(46):
        a, h = q.random() * math.tau, q.uniform(0.012, 0.122)
        ball(z, "fruit", (math.cos(a) * 0.0545, h, math.sin(a) * 0.0545), 0.0065, shade(fill, q.uniform(0.7, 1.35)), 0.9, 6)
    z.lathe("steel", [(0.049, 0.140), (0.049, 0.162), (0, 0.166)], (0, 0, 0), STEEL, 20)


def bottle(z, col):
    z.lathe("fruit", [(0, 0), (0.030, 0), (0.032, 0.008), (0.032, 0.15), (0.013, 0.195), (0.012, 0.215)], (0, 0, 0), col, 16)
    z.lathe("plain", [(0.0325, 0.045), (0.0325, 0.12)], (0, 0, 0), CREAM, 16)
    z.lathe("steel", [(0.015, 0.212), (0.015, 0.232), (0.004, 0.24), (0.004, 0.275)], (0, 0, 0), STEEL, 10)


# ----------------------------------------------------------------- counter
CX0, CX1, CF, CB = 30.6, X1 - 0.02, -65.25, -66.05  # the counter's ends, face and back
G0, G1 = CX0 + 0.10, 34.70  # the cold display


def counter():
    z = Zone("counter")
    mid, wide = (CX0 + CX1) / 2, CX1 - CX0
    z.box("paint", (mid, 0.436, (CF + CB) / 2 - 0.02), (wide - 0.04, 0.83, CF - CB - 0.06), WINE)
    z.box("steel", (mid, 0.05, CF - 0.03), (wide, 0.10, 0.02), BRASS)
    # Upright glazed tiles with a rounded face, mint with a cream band.
    n = int(wide / 0.075)
    for i in range(n):
        u = CX0 + 0.04 + i * wide / n
        for y0, y1, c in ((0.12, 0.60, MINT), (0.605, 0.775, CREAM)):
            z.soft("ceramic", (u, (y0 + y1) / 2, CF - 0.026), (wide / n - 0.005, y1 - y0, 0.036), 0.014, shade(c, rng.uniform(0.90, 1.06)), n=2)
    z.box("steel", (mid, 0.805, CF - 0.02), (wide, 0.045, 0.045), BRASS)
    top = (0.90, 0.88, 0.85)
    # The pieces of the top meet edge to edge; the cabinet stands back under them.
    inner, deep = (CF - 0.06 + CB + 0.10) / 2, CF - 0.06 - CB - 0.10
    z.box("ceramic", (mid, 0.875, CF + 0.04), (wide, 0.045, 0.20), top)
    z.box("ceramic", (mid, 0.875, CB + 0.04), (wide, 0.045, 0.12), top)
    z.box("ceramic", ((G1 + CX1) / 2 + 0.02, 0.875, inner), (CX1 - G1 - 0.04, 0.045, deep), top)
    z.box("ceramic", (CX0 + 0.04, 0.875, inner), (0.08, 0.045, deep), top)
    z.box("steel", ((G0 + G1) / 2, 0.80, (CF + CB) / 2), (G1 - G0 + 0.1, 0.02, 0.62), shade(STEEL, 0.7))
    n = 9
    w = (G1 - G0) / n
    for i in range(n):
        for r, (y, q) in enumerate(((0.905, CF - 0.225), (0.955, CF - 0.51))):
            k = i + r * n
            x = G0 + (i + 0.5) * w
            gelato(z, x, y, q, w - 0.014, 0.265, FLAVOURS[k][0], k)
            # Its name on a card at the front of the pan.
            c = V(x, y + 0.045, q + 0.128)
            u0, v0, u1, v1 = cell_uv(4, 0.0, (k % 3 / 3 + 0.004, k // 3 * 85 / 512 + 0.002, (k % 3 + 1) / 3 - 0.006, (k // 3 + 1) * 85 / 512 - 0.004))
            P = rot(0, -0.25)
            z.box("plain", c - P @ V(0, 0, 0.003), (0.17, 0.082, 0.004), CREAM, P)
            picture(z, "print", (u0, v0, u1, v1), c, (1, 0, 0), P @ Y, 0.165, 0.078)
        z.box("steel", (G0 + i * w, 0.90, (CF + CB) / 2 - 0.0), (0.012, 0.03, 0.56), STEEL)
    for i in (1, 4, 6):  # spades left standing in the pans
        x = G0 + (i + 0.62) * w
        z.tube("lacquer", [(x, 1.06, CF - 0.52), (x + 0.03, 1.22, CF - 0.60)], [0.008, 0.012], BLACK, 8)
        z.box("steel", (x - 0.008, 1.02, CF - 0.505), (0.05, 0.09, 0.004), STEEL, rot(0.2, 0.35))
    # The guard's posts and its shelf; the panes are map windows.
    for x in (G0 - 0.02, (G0 + G1) / 2, G1 + 0.02):
        z.tube("steel", [(x, 0.89, CF - 0.075), (x, 1.36, CF - 0.075), (x, 1.36, CF - 0.42)], 0.012, BRASS, 10)
    z.box("steel", ((G0 + G1) / 2, 1.374, CF - 0.25), (G1 - G0 + 0.08, 0.014, 0.36), shade(STEEL, 1.05))
    z.box("glow", ((G0 + G1) / 2, 1.362, CF - 0.13), (G1 - G0 - 0.1, 0.008, 0.02), (1, 1, 1))
    PANES.append({"pos": [round((G0 + G1) / 2, 4), 1.13, CF - 0.075], "size": [round(G1 - G0 - 0.03, 4), 0.42, 0.006]})  # one: the map holds 64 panes
    # Cones wait upside down in rows, tubs in towers.
    for i in range(16):
        for k in range(2):
            CONE.put(z, G0 + 0.30 + i * 0.085, 1.381, CF - 0.18 - k * 0.10, i * 0.7 + k)
    for i in range(9):
        for k in range(3 + (i * 5) % 4):
            TUB.put(z, G1 - 0.22 - i * 0.115, 1.381 + k * 0.022, CF - 0.24, i)
    picture(z, "print", cell_uv(7, part=(0, 0.28, 1, 0.58)), (G0 + 0.45, 0.69, CF + 0.0), (1, 0, 0), Y, 0.56, 0.15)
    picture(z, "print", cell_uv(7, part=(0, 0, 1, 0.27)), (35.5, 0.69, CF + 0.0), (1, 0, 0), Y, 0.60, 0.15)
    # The till, spoons, napkins and jars of things to sprinkle.
    T = rot(math.pi, -0.35)
    z.box("plain", (35.15, 0.92, CF - 0.42), (0.20, 0.05, 0.20), BLACK)
    z.soft("plain", (35.15, 1.09, CF - 0.42), (0.36, 0.26, 0.03), 0.012, (0.07, 0.07, 0.075), T, 2)
    z.soft("plain", (34.93, 0.92, CF - 0.12), (0.08, 0.04, 0.15), 0.012, (0.10, 0.10, 0.11), rot(0.1, 0.3), 2)
    SPOONS.put(z, 35.42, 0.898, CF - 0.10)
    brew.NAPKIN.put(z, 35.62, 0.898, CF - 0.12)
    for i in range(6):
        JARS[i].put(z, 35.72 + i % 3 * 0.22, 0.898 + 0.0, CF - 0.30 - i // 3 * 0.20, i)
    solid((CX0, 0, CB), (CX1, 0.90, CF + 0.12))
    solid((G0, 1.35, CF - 0.45), (G1, 1.46, CF - 0.07), "metal")


def soft_serve(z, x, y, zz):
    """A floor-standing machine's little sister: three levers over a tray."""
    z.soft("steel", (x, y + 0.42, zz - 0.02), (0.56, 0.82, 0.54), 0.025, STEEL, n=3)
    z.box("paint", (x, y + 0.70, zz + 0.254), (0.50, 0.20, 0.012), BERRY)
    z.box("steel", (x, y + 0.50, zz + 0.29), (0.46, 0.13, 0.08), shade(STEEL, 0.85))
    for k, c in ((-1, CREAM), (0, BERRY), (1, (0.30, 0.17, 0.10))):
        z.lathe("steel", [(0.012, -0.06), (0.022, -0.04), (0.022, 0.0)], (x + k * 0.14, y + 0.435, zz + 0.30), STEEL, 14)
        z.tube("steel", [(x + k * 0.14, y + 0.55, zz + 0.32), (x + k * 0.14, y + 0.58, zz + 0.40)], 0.007, STEEL, 6)
        ball(z, "lacquer", (x + k * 0.14, y + 0.585, zz + 0.41), 0.018, c, 1, 10)
    z.box("steel", (x, y + 0.035, zz + 0.36), (0.46, 0.03, 0.18), shade(STEEL, 0.9))
    for i in range(11):
        z.box("plain", (x - 0.2 + i * 0.04, y + 0.052, zz + 0.36), (0.014, 0.004, 0.15), BLACK)


def back_bar():
    z = Zone("back bar")
    a, b, back = CX0 + 0.2, X1, Z0 + 0.02
    mid, wide = (a + b) / 2, b - a
    z.box("paint", (mid, 0.44, Z0 + 0.30), (wide, 0.88, 0.56), IVORY)
    z.box("steel", (mid, 0.895, Z0 + 0.31), (wide, 0.03, 0.60), STEEL)
    n = 8
    for i in range(n):
        u, w = a + (i + 0.5) * wide / n, wide / n
        z.box("paint", (u, 0.48, Z0 + 0.586), (w - 0.03, 0.70, 0.014), shade(IVORY, 0.94))
        z.tube("steel", [(u - 0.12, 0.76, Z0 + 0.62), (u + 0.12, 0.76, Z0 + 0.62)], 0.008, BRASS, 6)
    # Square tiles in blush and cream, stacked straight.
    cols = int(wide / 0.125)
    w = wide / cols
    z.box("plain", (mid, 1.50, Z0 + 0.004), (wide, 1.20, 0.008), (0.70, 0.62, 0.58), faces="Z")
    for r in range(9):
        for c in range(cols):
            col = (0.94, 0.92, 0.88) if (r * 7 + c * 3) % 5 else (0.86, 0.60, 0.60)
            z.box("ceramic", (a + (c + 0.5) * w, 0.98 + r * 0.128, Z0 + 0.012), (w - 0.006, 0.122, 0.016), shade(col, rng.uniform(0.94, 1.04)), faces="Z")
    y = 0.91
    soft_serve(z, 31.35, y, Z0 + 0.32)
    # Two waffle irons, one of them open over a fresh sheet.
    for x, lift in ((32.15, 0.0), (32.58, 1.15)):
        z.lathe("steel", [(0, 0), (0.15, 0), (0.17, 0.02), (0.17, 0.07), (0.155, 0.085), (0, 0.085)], (x, y, Z0 + 0.32), shade(STEEL, 0.85), 26)
        L = rot(0, -lift)
        c = V(x, y + 0.09, Z0 + 0.16)
        ring = lambda r, h, L=L, c=c: [c + L @ V(math.cos(math.tau * k / 24) * r, h, 0.16 + math.sin(math.tau * k / 24) * r) for k in range(25)]  # noqa: E731
        for r, h in ((0.155, 0.012), (0.14, 0.03)):
            z.tube("steel", ring(r, h), 0.014, shade(STEEL, 0.9), 8, False)
        z.box("steel", c + L @ V(0, 0.022, 0.16), (0.22, 0.03, 0.22), shade(STEEL, 0.75), L)
        z.tube("lacquer", [c + L @ V(0, 0.022, 0.31), c + L @ V(0, 0.022, 0.43)], 0.012, BLACK, 8)
        if lift:
            z.lathe("wafer", [(0, 0.004), (0.135, 0.004), (0.135, 0)], (x, y + 0.086, Z0 + 0.32), WAFER, 24)
            for k in range(-4, 5):
                q = math.sqrt(max(0, 0.128 ** 2 - (k * 0.028) ** 2))
                z.box("wafer", (x + k * 0.028, y + 0.092, Z0 + 0.32), (0.005, 0.005, q * 2), shade(WAFER, 0.8), faces="xXY")
                z.box("wafer", (x, y + 0.092, Z0 + 0.32 + k * 0.028), (q * 2, 0.005, 0.005), shade(WAFER, 0.8), faces="zZY")
    # A shake mixer with three cups under its spindles.
    x = 33.15
    z.soft("paint", (x, y + 0.02, Z0 + 0.30), (0.52, 0.04, 0.24), 0.012, MINT, n=2)
    z.soft("paint", (x, y + 0.25, Z0 + 0.20), (0.46, 0.46, 0.05), 0.02, MINT, n=2)
    for k in (-1, 0, 1):
        z.soft("paint", (x + k * 0.16, y + 0.47, Z0 + 0.28), (0.11, 0.13, 0.19), 0.04, MINT, n=4)
        z.tube("steel", [(x + k * 0.16, y + 0.42, Z0 + 0.32), (x + k * 0.16, y + 0.15, Z0 + 0.32)], 0.005, STEEL, 6)
        z.lathe("steel", [(0, 0), (0.036, 0), (0.046, 0.17), (0.043, 0.17), (0.034, 0.006)], (x + k * 0.16, y + 0.045, Z0 + 0.32), STEEL, 18)
    # Open oak shelves of syrups, jars, tubs and cones.
    s0, s1 = 33.65, X1 - 0.06
    z.box("wood", ((s0 + s1) / 2, y + 0.36, Z0 + 0.03), (s1 - s0, 0.72, 0.02), OAK)
    for x in (s0, (s0 + s1) / 2, s1):
        z.box("wood", (x, y + 0.36, Z0 + 0.17), (0.025, 0.72, 0.28), OAK, grain="y")
    for q in range(3):
        z.box("wood", ((s0 + s1) / 2, y + 0.02 + q * 0.34, Z0 + 0.17), (s1 - s0, 0.022, 0.28), OAK)
    m = int((s1 - s0 - 0.1) / 0.135)
    for i in range(m):
        x = s0 + 0.10 + i * 0.135
        if abs(x - (s0 + s1) / 2) < 0.07:
            continue
        JARS[(i * 5) % 6].put(z, x, y + 0.031, Z0 + 0.19, i)
        if i < m // 2:
            BOTTLES[i % 5].put(z, x, y + 0.371, Z0 + 0.19, i)
        else:
            for k in range(8 + i % 4):
                TUB.put(z, x, y + 0.371 + k * 0.018, Z0 + 0.19, i)
        for k in range(2):
            CONE.put(z, x, y + 0.711, Z0 + 0.13 + k * 0.10, i + k)
    for i, (title, _, _) in enumerate(MENU):
        c = V(31.55 + i * 1.32, 2.62, Z0 + 0.94)
        P = rot(0, 0.16)
        z.box("paint", c, (1.28, 1.02, 0.05), WINE, P)
        picture(z, "menu", cell_uv(i), c + P @ V(0, 0, 0.027), (1, 0, 0), P @ Y, 1.21, 0.95)
        for s in (-1, 1):
            z.tube("steel", [c + V(s * 0.5, 0.48, 0), V(c[0] + s * 0.5, CEIL, c[2])], 0.006, BRASS, 5)
    solid((a, 0, Z0), (b, 0.91, Z0 + 0.60))
    solid((31.07, 0.91, Z0 + 0.03), (31.63, 1.74, Z0 + 0.57), "metal")
    solid((32.90, 0.91, Z0 + 0.17), (33.40, 1.44, Z0 + 0.40), "metal")
    solid((s0, 0.91, Z0 + 0.02), (s1, 1.63, Z0 + 0.31))
    solid((30.92, 2.13, Z0 + 0.82), (36.14, 3.12, Z0 + 1.06), "metal")


def seats():
    z = Zone("banquette")
    a, b = Z0 + 0.05, -62.45
    c, n = (a + b) / 2, 7
    x0 = X0 + 0.024
    z.box("paint", (x0 + 0.26, 0.17, c), (0.50, 0.34, b - a), CREAM)
    z.box("paint", (x0 + 0.26, 0.04, c), (0.51, 0.08, b - a + 0.01), WINE)
    w = (b - a) / n
    for i in range(n):  # a scalloped shell of velvet behind every seat
        q = a + (i + 0.5) * w
        z.soft("leather", (x0 + 0.31, 0.405, q), (0.50, 0.13, w - 0.012), 0.045, MINT, n=4)
        lean = rot(0, 0, 0.09)
        base = V(x0 + 0.11, 0.62, q)
        z.soft("leather", base, (0.13, 0.36, w - 0.012), 0.05, MINT, lean, 4)
        r = (w - 0.012) / 2
        ring = 14
        pts = [base + lean @ V(0.0, 0.16, 0)] + [base + lean @ V(0.0, 0.16 + math.sin(math.pi * k / ring) * r * 0.95, -math.cos(math.pi * k / ring) * r) for k in range(ring + 1)]
        for side in (-1, 1):
            face = [p + lean @ V(side * 0.06, 0, 0) for p in pts]
            z._closed("leather", face, [lean @ V(side, 0, 0)] * len(face), MINT, [(0, k, k + 1) for k in range(1, ring + 1)])
        z.tube("leather", pts[1:], 0.062, MINT, 10)
        for k in range(1, 6):
            t = math.pi * k / 6
            end = base + lean @ V(0.066, 0.16 + math.sin(t) * r * 0.88, -math.cos(t) * r * 0.9)
            z.tube("leather", [base + lean @ V(0.062, -0.15, -math.cos(t) * r * 0.25), end], 0.007, shade(MINT, 0.62), 5)
    solid((x0, 0, a), (x0 + 0.56, 0.46, b))
    solid((x0, 0.46, a), (x0 + 0.17, 1.05, b))
    for i, q in enumerate((-67.0, -65.2, -63.4)):
        x = x0 + 0.92
        z.lathe("ceramic", [(0, 0.722), (0.32, 0.722), (0.33, 0.732), (0.33, 0.746), (0.32, 0.752), (0, 0.752)], (x, 0, q), (0.90, 0.88, 0.85), 36)
        z.lathe("steel", [(0.331, 0.730), (0.336, 0.733), (0.336, 0.745), (0.331, 0.748)], (x, 0, q), BRASS, 36)
        z.tube("steel", [(x, 0.03, q), (x, 0.722, q)], 0.028, BRASS, 14)
        z.lathe("steel", [(0.21, 0.0), (0.21, 0.012), (0.05, 0.03), (0, 0.03)], (x, kit.FLOOR, q), BRASS, 28)
        solid((x - 0.30, 0.70, q - 0.30), (x + 0.30, 0.755, q + 0.30))
        solid((x - 0.05, 0, q - 0.05), (x + 0.05, 0.70, q + 0.05), "metal")
        DISHES[i].put(z, x - 0.10, 0.753, q + 0.08, i)
        if i != 1:
            DISHES[(i + 1) % 3].put(z, x + 0.13, 0.753, q - 0.09, i + 2)
        kit.chair(z, x + 0.60, q, math.pi / 2)
        # Pendants like upturned cones.
        z.tube("steel", [(x, CEIL, q), (x, 2.42, q)], 0.004, BLACK, 5, False)
        z.lathe("wafer", [(0.0, 0.42), (0.018, 0.42), (0.115, 0.06), (0.110, 0.05), (0.0, 0.05)], (x, 2.02, q), WAFER, 24)
        z.lathe("glow", [(0, -0.10), (0.06, -0.085), (0.10, -0.03), (0.105, 0.03), (0.09, 0.055), (0, 0.055)], (x, 2.02, q), (1, 1, 1), 20)


# ----------------------------------------------------------------- terrace
def giant(z, p):
    """The cone that stands outside every ice-cream shop, in painted fibreglass."""
    x, zz = p[0], p[2]
    z.lathe("paint", [(0, 0), (0.30, 0), (0.30, 0.06), (0.22, 0.10), (0.12, 0.13), (0, 0.13)], (x, 0, zz), WINE, 28)
    z.lathe("lacquer", [(0.055, 0.10), (0.27, 1.02), (0.30, 1.03), (0.31, 1.12), (0.27, 1.14), (0, 1.14)], (x, 0, zz), WAFER, 32)
    for s in (-1, 1):
        for k in range(9):
            t0 = math.tau * k / 9
            path = [V(x + math.cos(t0 + s * q * 0.16) * (0.060 + q * 0.0265), 0.12 + q * 0.1125, zz + math.sin(t0 + s * q * 0.16) * (0.060 + q * 0.0265)) for q in range(9)]
            z.tube("lacquer", path, 0.009, shade(WAFER, 0.70), 5, False)
    scoop3(z, (x - 0.02, 1.26, zz), 0.30, tone("Strawberry"), 5)
    scoop3(z, (x + 0.02, 1.60, zz), 0.255, tone("Vanilla"), 9)
    z.lathe("fruit", [(0.225, -0.05), (0.20, 0.06), (0.12, 0.13), (0, 0.155)], (x + 0.02, 1.71, zz), (0.24, 0.10, 0.06), 24)
    for k in range(7):
        a = math.tau * k / 7 + 0.3
        z.tube("fruit", [V(x + 0.02 + math.cos(a) * 0.215, 1.67, zz + math.sin(a) * 0.215), V(x + 0.02 + math.cos(a) * 0.245, 1.60 - k % 3 * 0.035, zz + math.sin(a) * 0.245)], [0.030, 0.022], (0.24, 0.10, 0.06), 8)
    ball(z, "fruit", (x + 0.02, 1.90, zz), 0.062, (0.72, 0.02, 0.07), 1, 16)
    z.tube("leaf", [(x + 0.02, 1.95, zz), (x + 0.05, 2.03, zz + 0.01), (x + 0.10, 2.08, zz)], 0.008, (0.20, 0.34, 0.12), 6)
    q = random.Random(4)
    for k in range(34):  # sprinkles
        a, h = q.random() * math.tau, q.uniform(0.1, 0.8)
        d = V(math.cos(a) * math.sqrt(1 - h * h), h, math.sin(a) * math.sqrt(1 - h * h))
        c = V(x - 0.02, 1.26, zz) + d * 0.292
        t = np.cross(d, V(q.random(), q.random(), q.random()))
        t = t / np.linalg.norm(t) * 0.022
        z.tube("fruit", [c - t, c + t], 0.007, [(0.95, 0.75, 0.15), (0.20, 0.50, 0.85), CREAM, (0.25, 0.65, 0.35)][k % 4], 5)
    solid((x - 0.20, 0, zz - 0.20), (x + 0.20, 1.02, zz + 0.20))
    solid((x - 0.27, 1.02, zz - 0.27), (x + 0.27, 1.90, zz + 0.27))


def terrace():
    z = Zone("terrace")
    for i, (u, d) in enumerate(((2.0, 1.45), (4.75, 1.60))):
        x, _, zz = at(u, 0, d)
        z.lathe("paint", [(0.35, 0.722), (0.362, 0.728), (0.362, 0.746), (0.35, 0.752), (0, 0.752)], (x, 0, zz), CREAM, 40)
        z.lathe("paint", [(0, 0.721), (0.35, 0.722)], (x, 0, zz), BLACK, 40)
        for k in range(3):
            a = math.tau * k / 3 + 0.5
            q = V(math.cos(a), 0, math.sin(a))
            z.tube("paint", [V(x, 0.70, zz) + q * 0.22, V(x, 0.38, zz) + q * 0.055, V(x, 0.14, zz) + q * 0.12, V(x, 0.022, zz) + q * 0.33], 0.012, BLACK, 8)
        z.tube("paint", [(x, 0.36, zz), (x, 0.40, zz)], 0.062, BLACK, 16)
        for k in (-1, 1):
            brew.bistro_chair(z, x + k * 0.62, zz + 0.04 * k, k * math.pi / 2)
        solid((x - 0.33, 0.70, zz - 0.33), (x + 0.33, 0.752, zz + 0.33), "metal")
        solid((x - 0.05, 0, zz - 0.05), (x + 0.05, 0.70, zz + 0.05), "metal")
        brew.parasol(z, x, zz)
        DISHES[i].put(z, x - 0.17, 0.753, zz + 0.10, i)
        DISHES[(i + 2) % 3].put(z, x + 0.18, 0.753, zz - 0.06, i + 4)
        brew.NAPKIN.put(z, x + 0.05, 0.753, zz - 0.20, 0.4)
    giant(z, at(LONG - 0.50, 0, 0.62))
    # The chalkboard by the way in.
    c0 = at(6.35, 0, 1.0)
    for s in (-1, 1):
        P = rot(YAW + (0 if s > 0 else math.pi), -0.17)
        c = c0 + OUTWARD * s * 0.099 + Y * 0.516
        z.box("wood", c, (0.60, 1.02, 0.022), (0.62, 0.45, 0.30), P, grain="y")
        picture(z, "print", (0.751, 0.521, 0.999, 0.979), c + P @ V(0, 0, 0.0125), P @ V(1, 0, 0), P @ Y, 0.47, 0.90)
    for q in (-0.21, 0.21):
        z.box("steel", c0 + ALONG * q + Y * 1.020, (0.05, 0.006, 0.042), STEEL, R)
        z.tube("steel", [c0 + ALONG * q * 1.3 + Y * 0.37 - OUTWARD * 0.112, c0 + ALONG * q * 1.3 + Y * 0.37 + OUTWARD * 0.112], 0.004, STEEL, 6)
    solid(tuple(c0 - V(0.30, 0, 0.18)), tuple(c0 + V(0.30, 1.02, 0.18)), yaw=YAW)


def main():
    fonts = [a for a in sys.argv[1:4] if a.lower().endswith((".ttf", ".otf"))]
    sheet = kit.jpeg(prints(*fonts), 92) if len(fonts) == 3 else kit.current("print")
    brew.NAPKIN = bk.Item(brew.napkins)
    globals().update(
        CONE=bk.Item(waffle_cone), TUB=bk.Item(tub), SPOONS=bk.Item(spoons),
        JARS=[bk.Item(jar, c, i) for i, c in enumerate(((0.80, 0.12, 0.25), (0.94, 0.72, 0.16), (0.28, 0.15, 0.09), (0.30, 0.56, 0.78), (0.62, 0.40, 0.20), (0.94, 0.90, 0.82)))],
        BOTTLES=[bk.Item(bottle, c) for c in ((0.60, 0.05, 0.12), (0.24, 0.11, 0.06), (0.74, 0.42, 0.10), (0.30, 0.20, 0.50), (0.34, 0.50, 0.18))],
        DISHES=[bk.Item(coupe, n, i + 1) for i, n in enumerate((("Vanilla", "Cherry", "Chocolate"), ("Pistachio", "Strawberry", "Vanilla"), ("Mango", "Raspberry", "Coconut")))])
    kit.solids.clear()
    Zone.all.clear()
    kit.ORIGIN = bk.ORIGIN = AT
    for part in (building, front, room, counter, back_bar, seats, terrace):
        part()
    kit.write({"floor": kit.jpeg(checker(), 90), "wood": kit.jpeg(kit.oak(1024, 21), 88), "print": sheet}, "scripts/make-embassy-ice-cream-shop.py")
    if "--preview" in sys.argv:
        prints(*fonts).save(sys.argv[sys.argv.index("--preview") + 1])
    if "--solids" in sys.argv:
        tint = {"wood": 0x6A4A32, "metal": 0x8A8D90}
        hidden = [{"name": s["name"], "pos": [float(v) for v in s["pos"]], "rot": s["rot"], "size": [float(v) for v in s["size"]], "color": tint[s["name"]], "collision_only": True} for s in kit.solids]
        out = {"solids": SHELL + hidden, "windows": PANES, "lights": LAMPS, "at": AT.tolist(), "sign": {"pos": at(LONG / 2, 0).tolist(), "yaw": YAW}}
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(out))


if __name__ == "__main__":
    main()
