#!/usr/bin/env python3
"""Fits out Brew & Chew, the sandwich and coffee shop: assets/embassy-brew-shop.glb.

    python3 scripts/make-embassy-brew-shop.py [SANS.ttf SLAB.ttf SCRIPT.ttf] [--solids FILE]

Needs numpy and pillow; run it from the repository root. The bundled shop used
Inter, Alfa Slab One and Lobster (all SIL Open Font License); without fonts the
menus and posters are taken from the current model. It shares the
mesh, glTF and pastry helpers of make-embassy-bakery.py. The shop fills the
garage block east of the playground: an open front with its shutter rolled up,
a counter, a banquette and a terrace. Coordinates are the map's; the model
stands at (23, 0, -61). The menus, posters and floor are drawn here, and
`--solids` writes the collision boxes.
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
spec = importlib.util.spec_from_file_location("bakery", HERE / "make-embassy-bakery.py")
bk = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bk)
kit = bk.kit
V, Y, Zone, shade, rot, rect, solid, ball = kit.V, kit.Y, kit.Zone, kit.shade, kit.rot, kit.rect, kit.solid, bk.ball
kit.OUT = HERE.parent / "assets" / "embassy-brew-shop.glb"
AT = V(23, 0, -61)
rng = random.Random(2412)
kit.FLOOR = 0.014
kit.MATERIALS = {
    "floor": ("floor", 0, 0.5, None), "wood": ("wood", 0, 0.58, None), "print": ("print", 0, 0.55, None), "menu": ("print", 0, 0.5, (0.75, 0.75, 0.75)),
    "crust": (None, 0, 0.62, None), "sugar": (None, 0, 0.35, None), "plain": (None, 0, 0.75, None), "fruit": (None, 0, 0.25, None),
    "paint": (None, 0.05, 0.38, None), "steel": (None, 0.75, 0.32, None), "leather": (None, 0, 0.45, None), "lacquer": (None, 0, 0.5, None),
    "ceramic": (None, 0, 0.25, None), "cloth": (None, 0, 0.9, None), "wicker": (None, 0, 0.85, None), "leaf": (None, 0, 0.55, None),
    "glow": (None, 0, 0.5, (1.0, 0.88, 0.70)), "neon": (None, 0, 0.5, (1.0, 0.10, 0.06)), "neong": (None, 0, 0.5, (0.08, 0.95, 0.35)),
}
BLACK, GREEN, DEEP, GOLD, CREAM = (0.045, 0.048, 0.050), (0.047, 0.353, 0.204), (0.03, 0.20, 0.12), (0.85, 0.65, 0.24), (0.96, 0.93, 0.85)
STEEL, OAK = (0.74, 0.75, 0.75), (0.92, 0.84, 0.72)
X0, X1, Z0, Z1 = 18.76, 27.24, -64.24, -57.5  # inside faces of the room, and the front
CEIL, OPEN = 3.34, 3.05  # the ceiling and the head of the opening
LEFT, RIGHT = 19.3, 26.7  # the opening's jambs


# ---------------------------------------------------------------- pictures
def bun(d, x, y, w, k=1.0):
    """A filled sub, `w` wide, its foot at y."""
    h = w * 0.13 * k
    d.rounded_rectangle((x, y - h, x + w, y), h * 0.45, fill=(196, 126, 58))
    d.rounded_rectangle((x + 3, y - h * 0.95, x + w - 3, y - h * 0.62), h * 0.15, fill=(240, 205, 142))
    y -= h
    layers = [((232, 170, 150), 0.05), ((250, 200, 60), 0.035), ((206, 54, 40), 0.05), ((120, 178, 62), 0.05)]
    for i, (c, t) in enumerate(layers):
        t *= w * k * 0.8
        if i == 2:
            for q in range(7):
                a = x + w * (0.02 + q * 0.14)
                d.rounded_rectangle((a, y - t, a + w * 0.12, y), t * 0.4, fill=c)
        elif i == 3:
            for q in range(18):
                a = x - w * 0.02 + q * w * 0.058
                d.ellipse((a, y - t * (1.2 + 0.5 * (q % 2)), a + w * 0.085, y + t * 0.4), fill=(108 + q % 3 * 14, 170 + q % 2 * 16, 58))
        else:
            d.rounded_rectangle((x - w * 0.01, y - t, x + w * 1.01, y), t * 0.4, fill=c)
        y -= t * 0.9
    d.pieslice((x, y - h * 2.1, x + w, y + h * 2.1), 180, 360, fill=(206, 136, 62))
    d.pieslice((x + w * 0.05, y - h * 1.9, x + w * 0.95, y + h * 1.0), 200, 335, fill=(224, 160, 84))
    r = random.Random(int(x + y))
    for _ in range(26):
        a, b = x + w * r.uniform(0.12, 0.88), y - h * r.uniform(0.5, 1.7)
        if ((a - x - w / 2) / (w * 0.46)) ** 2 + ((y - b) / (h * 2.0)) ** 2 < 0.9:
            d.ellipse((a, b, a + w * 0.018, b + w * 0.010), fill=(250, 232, 190))


def cup(d, x, y, h, band=(12, 90, 52)):
    """A paper cup, middle x, foot y."""
    a, b = h * 0.27, h * 0.38
    d.polygon([(x - a, y), (x + a, y), (x + b, y - h * 0.86), (x - b, y - h * 0.86)], fill=(250, 248, 242))
    p, q = a + (b - a) * 0.28, a + (b - a) * 0.74
    d.polygon([(x - p, y - h * 0.24), (x + p, y - h * 0.24), (x + q, y - h * 0.64), (x - q, y - h * 0.64)], fill=band)
    d.ellipse((x - h * 0.10, y - h * 0.54, x + h * 0.10, y - h * 0.34), fill=(242, 190, 34))
    d.rounded_rectangle((x - b * 1.10, y - h * 0.95, x + b * 1.10, y - h * 0.85), h * 0.03, fill=(52, 34, 24))
    d.rounded_rectangle((x - b * 0.9, y - h, x + b * 0.9, y - h * 0.93), h * 0.03, fill=(66, 44, 32))


def cookie(d, x, y, r):
    d.ellipse((x - r, y - r, x + r, y + r), fill=(204, 144, 76))
    q = random.Random(int(x))
    for _ in range(11):
        a, s = q.random() * math.tau, r * math.sqrt(q.random()) * 0.8
        d.ellipse((x + math.cos(a) * s - r * 0.11, y + math.sin(a) * s - r * 0.11, x + math.cos(a) * s + r * 0.11, y + math.sin(a) * s + r * 0.11), fill=(62, 34, 22))


MENU = [
    ("CLASSIC SUBS", (("Ham & Cheese", "5.20"), ("Turkey Breast", "5.60"), ("Tuna Melt", "5.90"), ("Veggie Garden", "4.80"), ("Spicy Italian", "6.10")), "sub"),
    ("HOT & TOASTED", (("Meatball Marinara", "6.40"), ("Chicken Teriyaki", "6.60"), ("Steak & Onion", "7.20"), ("Bacon & Egg", "5.40"), ("Three Cheese", "4.90")), "sub"),
    ("COFFEE", (("Espresso", "2.20"), ("Cappuccino", "3.10"), ("Flat White", "3.20"), ("Caffe Latte", "3.40"), ("Mocha", "3.70")), "cup"),
    ("MAKE IT A MEAL", (("Drink & Crisps", "+2.50"), ("Soup of the Day", "3.90"), ("Side Salad", "2.90"), ("Iced Tea", "2.60"), ("Fresh Juice", "3.30")), "both"),
    ("SWEET THINGS", (("Choc Chip Cookie", "1.40"), ("Blueberry Muffin", "2.40"), ("Croissant", "1.90"), ("Doughnut", "1.80"), ("Three Cookies", "3.60")), "cookie"),
]


def cell(i):
    """Where picture `i` lies on the sheet, 4 across and 2 down, 512 by 1024 for tall ones."""
    return (i % 4 * 512, i // 4 * 512)


def prints(sans, slab, script):
    """2048 square: five menus (512 x 512), then posters, chalkboard, blade sign."""
    img = Image.new("RGB", (2048, 2048), (12, 90, 52))
    d = ImageDraw.Draw(img)
    f = lambda face, s: ImageFont.truetype(face, s)
    green, dark, mustard, cream = (12, 90, 52), (8, 50, 30), (242, 190, 34), (250, 246, 234)

    def fitted(text, face, size, room):
        while f(face, size).getlength(text) > room:
            size -= 1
        return f(face, size)

    for i, (title, rows, art) in enumerate(MENU):
        x, y = cell(i)
        d.rectangle((x, y, x + 511, y + 511), fill=cream if i % 2 == 0 else (253, 236, 178))
        d.rectangle((x, y, x + 511, y + 92), fill=green)
        d.rectangle((x, y + 92, x + 511, y + 99), fill=mustard)
        d.text((x + 256, y + 46), title, font=fitted(title, slab, 54, 460), fill=cream, anchor="mm")
        if art == "sub":
            bun(d, x + 96, y + 236, 320, 0.95)
        elif art == "cup":
            for q, h in ((-120, 100), (0, 126), (120, 108)):
                cup(d, x + 256 + q, y + 238, h)
        elif art == "both":
            bun(d, x + 50, y + 236, 250, 1.0)
            cup(d, x + 392, y + 238, 126)
        else:
            for q in range(4):
                cookie(d, x + 100 + q * 104, y + 172 + q % 2 * 16, 46)
        for k, (a, b) in enumerate(rows):
            yy = y + 280 + k * 46
            d.text((x + 34, yy), a, font=f(sans, 30), fill=(36, 34, 30), anchor="lm")
            d.text((x + 478, yy), b, font=f(sans, 30), fill=green, anchor="rm")
            d.line((x + 34, yy + 21, x + 478, yy + 21), fill=(206, 196, 170), width=1)
    # Tile 5: the blade sign; 6: the round house mark on green; 7: price strip.
    x, y = cell(5)
    d.rectangle((x, y, x + 511, y + 511), fill=green)
    d.rectangle((x + 14, y + 14, x + 497, y + 497), outline=mustard, width=8)
    for t, yy, c, s, face in (("BREW", 120, cream, 124, slab), ("&", 238, mustard, 130, script), ("CHEW", 358, mustard, 124, slab)):
        d.text((x + 256, y + yy), t, font=fitted(t, face, s, 420), fill=c, anchor="mm")
    d.text((x + 256, y + 446), "SUBS + COFFEE", font=f(sans, 36), fill=cream, anchor="mm")
    x, y = cell(6)
    d.rectangle((x, y, x + 511, y + 511), fill=(200, 184, 120))
    d.ellipse((x + 26, y + 26, x + 486, y + 486), fill=green, outline=mustard, width=12)
    bun(d, x + 126, y + 400, 260, 1.0)
    cup(d, x + 256, y + 296, 190, (120, 66, 34))
    x, y = cell(7)
    d.rectangle((x, y, x + 511, y + 511), fill=dark)
    d.text((x + 256, y + 70), "ORDER HERE", font=fitted("ORDER HERE", slab, 74, 470), fill=cream, anchor="mm")
    d.rectangle((x, y + 140, x + 511, y + 300), fill=mustard)
    d.text((x + 256, y + 220), "FRESHLY FILLED", font=fitted("FRESHLY FILLED", slab, 74, 470), fill=dark, anchor="mm")
    d.rectangle((x, y + 300, x + 511, y + 511), fill=green)
    d.text((x + 256, y + 400), "Brew & Chew", font=fitted("Brew & Chew", script, 96, 460), fill=cream, anchor="mm")
    # Four tall posters below, 512 by 1024.
    x, y = 0, 1024
    d.rectangle((x, y, x + 511, y + 1023), fill=(20, 22, 21))
    d.rectangle((x + 22, y + 22, x + 489, y + 1001), outline=mustard, width=4)
    for t, yy, s, c, face in (("TOASTED", 130, 108, cream, slab), ("to perfection", 226, 72, mustard, script), ("MEATBALL", 800, 92, cream, slab), ("MARINARA", 880, 76, cream, slab)):
        d.text((x + 256, y + yy), t, font=fitted(t, face, s, 430), fill=c, anchor="mm")
    d.ellipse((x + 40, y + 330, x + 472, y + 720), fill=(92, 40, 24))
    bun(d, x + 66, y + 630, 380, 1.5)
    d.rounded_rectangle((x + 160, y + 926, x + 352, y + 984), 29, fill=mustard)
    d.text((x + 256, y + 955), "ONLY 6.40", font=f(sans, 32), fill=(20, 22, 21), anchor="mm")
    x = 512
    d.rectangle((x, y, x + 511, y + 1023), fill=green)
    for t, yy, s, c, face in (("CALLING ALL", 100, 72, cream, sans), ("COFFEE", 190, 110, cream, slab), ("LOVERS!", 290, 110, mustard, slab)):
        d.text((x + 256, y + yy), t, font=fitted(t, face, s, 430), fill=c, anchor="mm")
    cup(d, x + 180, y + 800, 360, (120, 66, 34))
    cup(d, x + 350, y + 850, 380, (120, 66, 34))
    d.ellipse((x + 30, y + 330, x + 210, y + 510), fill=mustard)
    d.text((x + 120, y + 396), "ONLY", font=f(sans, 32), fill=dark, anchor="mm")
    d.text((x + 120, y + 446), "2.20", font=f(slab, 60), fill=dark, anchor="mm")
    d.text((x + 256, y + 940), "Any small cup before 11", font=fitted("Any small cup before 11", sans, 40, 450), fill=cream, anchor="mm")
    x = 1024
    d.rectangle((x, y, x + 511, y + 1023), fill=mustard)
    for t, yy, s, c, face in (("EAT YOUR", 110, 96, dark, slab), ("GREENS", 220, 120, green, slab), ("(we'll hide them in bread)", 310, 40, dark, sans)):
        d.text((x + 256, y + yy), t, font=fitted(t, face, s, 440), fill=c, anchor="mm")
    for q in range(3):
        bun(d, x + 66, y + 540 + q * 160, 380, 1.0)
    d.text((x + 256, y + 950), "Brew & Chew", font=f(script, 74), fill=green, anchor="mm")
    x = 1536
    chalk = kit.noise(512, 1024, 12, 24, 3)[..., None] * 16 + np.array([34, 37, 36])
    img.paste(Image.fromarray(chalk.astype(np.uint8)), (x, y))
    for t, yy, s, c, face in (("Today", 120, 130, cream, script), ("SOUP + HALF SUB", 260, 54, mustard, sans), ("6.90", 340, 92, cream, slab), ("COFFEE + COOKIE", 480, 54, mustard, sans),
                              ("3.20", 560, 92, cream, slab), ("Sit down.", 860, 74, cream, script), ("Take cover. Take away.", 940, 40, cream, sans)):
        d.text((x + 256, y + yy), t, font=fitted(t, face, s, 440), fill=c, anchor="mm")
    cup(d, x + 256, y + 790, 150)
    for k in range(3):
        d.line([(x + 226 + k * 30 + 7 * math.sin(q * 0.9), y + 632 - q * 4 + 4) for q in range(8)], fill=cream, width=4)
    return img


def cell_uv(i, trim=0.002, part=(0, 0, 1, 1)):
    x, y = cell(i)
    a, b, c, e = part
    return ((x + a * 512) / 2048 + trim, (y + b * 512) / 2048 + trim, (x + c * 512) / 2048 - trim, (y + e * 512) / 2048 - trim)


def poster_uv(i):
    return (i / 4 + 0.001, 0.501, i / 4 + 0.249, 0.999)


def floor_tiles():
    """Four by four matt stoneware tiles of 45 cm, sand and taupe, thin joints."""
    n = 1024
    r = np.random.default_rng(5)
    img = np.zeros((n, n, 3))
    grain = kit.noise(n, n, 200, 200, 1) * 0.5 + kit.noise(n, n, 28, 40, 2) * 0.5
    for i in range(4):
        for j in range(4):
            c = np.array([0.60, 0.545, 0.47]) * (0.92 + 0.13 * r.random())
            img[i * 256:(i + 1) * 256, j * 256:(j + 1) * 256] = c
    img *= (0.88 + 0.22 * grain)[..., None]
    q = np.minimum(np.arange(n) % 256, 255 - np.arange(n) % 256)
    joint = np.minimum(q[:, None], q[None, :])
    img = np.where((joint < 3)[..., None], np.array([0.36, 0.33, 0.29]) * (0.9 + 0.2 * grain)[..., None], img)
    img = np.where(((joint >= 3) & (joint < 5))[..., None], img * 0.86, img)
    return Image.fromarray((np.clip(img, 0, 1) * 255).astype(np.uint8))


# ------------------------------------------------------------------- front
def picture(z, mat, uv, centre, right, up, w, h):
    c, a, b = V(*centre), V(*right) * w / 2, V(*up) * h / 2
    z.quad(mat, [c - a - b, c + a - b, c + a + b, c - a + b], rect(uv), (1, 1, 1), np.cross(V(*right), V(*up)))


def front():
    z = Zone("shopfront")
    f = Z1
    # Black timber pilasters either side, panelled, on plinth blocks.
    for x in (18.9, 27.1):
        z.box("paint", (x, 2.19, f + 0.035), (0.80, 4.38, 0.07), BLACK)
        z.box("paint", (x, 0.14, f + 0.055), (0.84, 0.28, 0.11), BLACK)
        z.box("paint", (x, 0.295, f + 0.045), (0.82, 0.03, 0.09), shade(BLACK, 1.6))
        for y0, y1 in ((0.42, 1.55), (1.70, 3.05)):
            for a, b, w, h in ((x, y0, 0.54, 0.028), (x, y1, 0.54, 0.028), (x - 0.27, (y0 + y1) / 2, 0.028, y1 - y0), (x + 0.27, (y0 + y1) / 2, 0.028, y1 - y0)):
                z.box("paint", (a, b, f + 0.077), (w, h, 0.016), shade(BLACK, 1.7))
            z.box("paint", (x, (y0 + y1) / 2, f + 0.0735), (0.40, y1 - y0 - 0.14, 0.009), shade(BLACK, 1.3))
        z.box("paint", (x, 3.22, f + 0.06), (0.86, 0.07, 0.12), shade(BLACK, 1.4))
    # Head of the opening, and the cornice over the sign with a strip of light.
    z.box("paint", (23, 3.15, f + 0.03), (7.4, 0.20, 0.06), BLACK)
    for y, h, d in ((4.36, 0.05, 0.14), (4.42, 0.07, 0.22), (4.475, 0.04, 0.28)):
        z.box("paint", (23, y, f + d / 2), (9.0 + d, h, d), shade(BLACK, 1.2))
    z.box("glow", (23, 4.325, f + 0.10), (7.2, 0.014, 0.05), (1, 1, 1))
    # The rolled shutter: its last laths and bottom rail hang below the head.
    s = f - 0.13
    for k in range(5):
        y = 3.035 - k * 0.055
        z.tube("steel", [(LEFT + 0.03, y, s), (RIGHT - 0.03, y, s)], 0.026, shade(STEEL, 0.62), 10, False)
    z.box("steel", (23, 2.765, s), (RIGHT - LEFT - 0.06, 0.085, 0.05), shade(STEEL, 0.5))
    z.box("plain", (23, 2.715, s), (RIGHT - LEFT - 0.08, 0.018, 0.035), BLACK)
    for x in (20.6, 25.4):
        z.tube("steel", [(x - 0.09, 2.77, s + 0.025), (x - 0.09, 2.77, s + 0.055), (x + 0.09, 2.77, s + 0.055), (x + 0.09, 2.77, s + 0.025)], 0.008, STEEL, 8)
    for x, k in ((LEFT, 1), (RIGHT, -1)):
        for dz in (-0.045, 0.045):
            z.box("steel", (x + k * 0.03, OPEN / 2, s + dz), (0.06, OPEN, 0.012), shade(STEEL, 0.55))
        z.box("steel", (x + k * 0.004, OPEN / 2, s), (0.008, OPEN, 0.10), shade(STEEL, 0.4))
        z.box("paint", (x + k * 0.004, OPEN / 2, f - 0.035), (0.010, OPEN, 0.07), BLACK)
    # The box the curtain rolls up in, behind the head.
    z.box("paint", (23, 3.20, f - 0.43), (RIGHT - LEFT + 0.5, 0.30, 0.42), (0.80, 0.78, 0.72))
    # A brass strip at the threshold.
    z.box("steel", (23, 0.012, f - 0.02), (RIGHT - LEFT, 0.014, 0.07), (0.66, 0.54, 0.30))
    # The blade sign.
    x, y = 27.1, 3.80
    z.box("steel", (x, y + 0.44, f + 0.33), (0.03, 0.03, 0.66), BLACK)
    z.box("paint", (x, y, f + 0.38), (0.09, 0.66, 0.60), BLACK)
    for k in (-1, 1):
        picture(z, "print", cell_uv(5), (x + k * 0.047, y, f + 0.38), (0, 0, -k), (0, 1, 0), 0.56, 0.60)
        z.tube("steel", [(x, y + 0.33, f + 0.38 + k * 0.2), (x, y + 0.44, f + 0.38 + k * 0.2)], 0.008, BLACK, 6)
    for x in (18.9, 27.1):
        solid((x - 0.4, 0, f), (x + 0.4, 4.35, f + 0.08))


def open_sign():
    """The neon in the window of every sandwich shop."""
    z = Zone("open sign")
    c, w, h = V(20.55, 2.33, Z1 - 0.32), 0.42, 0.20
    oval = lambda k: [c + V(math.cos(math.tau * i / 36) * w * k, math.sin(math.tau * i / 36) * h * k, 0) for i in range(37)]
    z.tube("neong", oval(1.0), 0.011, (1, 1, 1), 8, False)
    z.tube("neong", oval(0.90), 0.006, (1, 1, 1), 6, False)
    strokes = {"O": [[(0.5 + 0.42 * math.cos(math.tau * i / 14), 0.5 + 0.5 * math.sin(math.tau * i / 14)) for i in range(15)]],
               "P": [[(0.12, 0), (0.12, 1), (0.6, 1), (0.85, 0.88), (0.85, 0.6), (0.6, 0.48), (0.14, 0.48)]],
               "E": [[(0.85, 1), (0.14, 1), (0.14, 0), (0.85, 0)], [(0.16, 0.5), (0.72, 0.5)]], "N": [[(0.12, 0), (0.12, 1), (0.85, 0), (0.85, 1)]]}
    for i, ch in enumerate("OPEN"):
        for path in strokes[ch]:
            z.tube("neon", [c + V(-0.27 + i * 0.138 + a * 0.115 + (b - 0.5) * 0.02, (b - 0.5) * 0.17, 0.004) for a, b in path], 0.0085, (1, 1, 1), 7)
    z.box("paint", c - V(0, 0, 0.03), (0.70, 0.02, 0.012), BLACK)
    z.box("paint", c + V(0, 0.12, -0.03), (0.60, 0.015, 0.012), BLACK)
    for k in (-1, 1):
        z.tube("steel", [c + V(k * 0.26, 0.12, -0.03), c + V(k * 0.26, 0.95, -0.03)], 0.003, STEEL, 5)


# -------------------------------------------------------------------- room
def room():
    z = Zone("room")
    k = 1 / 1.8
    p = [(X0, Z1), (X1, Z1), (X1, Z0), (X0, Z0)]
    z.quad("floor", [V(a, kit.FLOOR, b) for a, b in p], [(a * k, b * k) for a, b in p], (1, 1, 1), Y)
    z.quad("plain", [V(a, CEIL, b) for a, b in p], [(0, 0)] * 4, (0.93, 0.92, 0.88), -Y)
    for a, b, w, d in (((X0 + X1) / 2, Z0 + 0.008, X1 - X0, 0.016), (X0 + 0.008, (Z0 + Z1) / 2, 0.016, Z1 - Z0 - 0.25), (X1 - 0.008, (Z0 + Z1) / 2, 0.016, Z1 - Z0 - 0.25)):
        z.box("paint", (a, 0.06, b), (w, 0.12, d), BLACK)
    # Walls in the warm olive yellow of the old sandwich bars.
    for a, b, n in (((X0, Z0), (X0, Z1 - 0.26), (1, 0, 0)), ((X1, Z0), (X1, Z1 - 0.26), (-1, 0, 0)), ((X0, Z0), (X1, Z0), (0, 0, 1))):
        z.quad("plain", [V(a[0], 0, a[1]), V(b[0], 0, b[1]), V(b[0], CEIL, b[1]), V(a[0], CEIL, a[1])], [(0, 0)] * 4, (0.80, 0.74, 0.44), n)
    # Recessed lamps.
    for x in (19.9, 21.9, 23.9, 25.9):
        for zz in (-59.2, -61.0):
            z.lathe("plain", [(0.055, -0.012), (0.085, -0.008), (0.09, 0.0)], (x, CEIL, zz), (0.98, 0.98, 0.96), 20)
            z.lathe("glow", [(0, -0.006), (0.056, -0.006)], (x, CEIL, zz), (1, 1, 1), 16)
    # Slatted timber up the west wall behind the banquette.
    for i in range(62):
        zz = -64.16 + i * 0.09
        z.box("wood", (X0 + 0.016, 1.72, zz), (0.030, 1.30, 0.052), shade((0.80, 0.62, 0.44), rng.uniform(0.88, 1.06)), grain="y", faces="XzZYy")
    z.box("wood", (X0 + 0.02, 2.39, -61.42), (0.05, 0.04, 5.60), (0.72, 0.55, 0.38), grain="z")
    for i, zz in ((0, -62.9), (2, -60.4)):
        frame(z, i, (X0 + 0.05, 1.78, zz), (0, 0, -1), 0.52)
    frame(z, 1, (X1 - 0.02, 1.75, -58.75), (0, 0, 1), 0.68)
    picture(z, "print", cell_uv(6), (X1 - 0.02, 2.62, -60.45), (0, 0, 1), (0, 1, 0), 0.62, 0.62)


def frame(z, i, c, right, w):
    """A framed poster, twice as tall as wide."""
    c, r = V(*c), V(*right)
    n = np.cross(r, Y)
    picture(z, "print", poster_uv(i), c + n * 0.012, r, Y, w, w * 2)
    side = lambda q: V(*(abs(r) * q[0] + V(0, q[1], 0) + abs(n) * 0.03))
    for s in (-1, 1):
        z.box("paint", c + r * s * (w / 2 + 0.012) + n * 0.01, side((0.024, w * 2 + 0.048)), BLACK)
        z.box("paint", c + Y * s * (w + 0.012) + n * 0.01, side((w + 0.048, 0.024)), BLACK)


def pendant(z, x, zz, y):
    z.tube("steel", [(x, CEIL, zz), (x, y + 0.2, zz)], 0.004, BLACK, 5, False)
    z.lathe("paint", [(0.165, 0.0), (0.150, 0.06), (0.09, 0.13), (0.035, 0.17), (0.0, 0.21)], (x, y, zz), GREEN, 28)
    z.lathe("plain", [(0.0, 0.16), (0.085, 0.125), (0.145, 0.058), (0.160, 0.002)], (x, y, zz), (0.95, 0.90, 0.76), 28)
    z.lathe("glow", [(0, 0.03), (0.035, 0.045), (0.04, 0.075), (0, 0.11)], (x, y, zz), (1, 1, 1), 12)


def meal(z, x, y, zz, yaw=0.0, full=True):
    """A paper-lined basket with a sub, and a paper cup."""
    R = rot(yaw)
    c = V(x, y, zz)
    if full:
        z.soft("fruit", c + V(0, 0.018, 0), (0.27, 0.036, 0.17), 0.015, (0.62, 0.10, 0.07), R, 3)
        z.box("plain", c + V(0, 0.038, 0), (0.235, 0.004, 0.135), CREAM, R)
        SUB.put(z, x, y + 0.038, zz, yaw + math.pi / 2, 0.92)
    CUP.put(z, *(c + R @ V(0.20, 0, 0.06)))


def paper_cup(z):
    z.lathe("plain", [(0, 0), (0.028, 0), (0.040, 0.105)], (0, 0, 0), CREAM, 18)
    z.lathe("plain", [(0.0322, 0.030), (0.0395, 0.082)], (0, 0, 0), (0.42, 0.23, 0.12), 18)
    z.lathe("plain", [(0.043, 0.103), (0.043, 0.112), (0.037, 0.116), (0.036, 0.122), (0, 0.121)], (0, 0, 0), (0.10, 0.07, 0.055), 18)


def sub(z):
    """A filled sub, 23 cm, along z: bread, ham, cheese, tomato, lettuce."""
    at = bk.mark(z)
    z.soft("crust", (0, 0.016, 0), (0.070, 0.030, 0.235), 0.014, bk.GOLD, n=4)
    z.soft("crust", (0, 0.066, 0), (0.078, 0.040, 0.240), 0.020, bk.GOLD, n=5, bend=lambda p: V(p[0], p[1] - 3.0 * p[0] ** 2, p[2]))
    bk.bake(z, at, bk.GOLD, bk.BROWN, 3)
    z.box("fruit", (0, 0.033, 0), (0.078, 0.006, 0.225), (0.86, 0.52, 0.47))
    z.box("fruit", (0, 0.0375, 0), (0.082, 0.004, 0.215), (0.96, 0.72, 0.20), rot(0.05))
    for i in range(5):
        z.lathe("fruit", [(0, 0), (0.024, 0), (0.024, 0.005), (0, 0.005)], (0.018 * (-1) ** i, 0.039, -0.088 + i * 0.044), (0.78, 0.16, 0.10), 12)
    for s in (-1, 1):
        z.tube("leaf", [V(s * (0.038 + 0.005 * math.sin(i * 1.9)), 0.046 + 0.005 * math.sin(i * 2.7), -0.112 + i * 0.0094) for i in range(25)], 0.0062, (0.42, 0.66, 0.20), 5)


def roll(z):
    at = bk.mark(z)
    z.soft("crust", (0, 0.030, 0), (0.075, 0.058, 0.25), 0.028, bk.GOLD, n=5)
    bk.bake(z, at, bk.GOLD, bk.BROWN, 5)
    for k in range(4):
        z.tube("plain", [V(-0.02, 0.0575, -0.075 + k * 0.05 - 0.012), V(0, 0.0605, -0.075 + k * 0.05), V(0.02, 0.0575, -0.075 + k * 0.05 + 0.012)], [0.001, 0.004, 0.001], (0.94, 0.80, 0.55), 5)


def cookies(z):
    z.lathe("crust", [(0, 0), (0.040, 0), (0.044, 0.006), (0.036, 0.013), (0, 0.015)], (0, 0, 0), (0.78, 0.53, 0.27), 18)
    r = random.Random(3)
    for _ in range(11):
        a, q = r.random() * math.tau, 0.034 * math.sqrt(r.random())
        ball(z, "fruit", (math.cos(a) * q, 0.0135, math.sin(a) * q), 0.0046, bk.CHOC, 0.7, 6)


# ----------------------------------------------------------------- counter
FILLINGS = [((0.42, 0.66, 0.22), "shred"), ((0.80, 0.14, 0.09), "slice"), ((0.55, 0.74, 0.36), "slice"), ((0.74, 0.42, 0.62), "ring"), ((0.16, 0.14, 0.13), "ring"), ((0.40, 0.62, 0.16), "ring"),
            ((0.95, 0.72, 0.18), "shred"), ((0.88, 0.55, 0.50), "fold"), ((0.93, 0.80, 0.70), "fold"), ((0.50, 0.13, 0.08), "ball"), ((0.90, 0.74, 0.52), "ball"), ((0.96, 0.90, 0.62), "fold")]


def tub(z, x, y, zz, w, d, colour, kind):
    """A steel gastro pan and what is in it."""
    for s in (-1, 1):
        z.box("steel", (x + s * (w / 2 - 0.006), y, zz), (0.012, 0.018, d), STEEL)
        z.box("steel", (x, y, zz + s * (d / 2 - 0.006)), (w, 0.018, 0.012), STEEL)
    z.box("fruit", (x, y - 0.035, zz), (w - 0.02, 0.01, d - 0.02), shade(colour, 0.45), faces="Y")
    for i in range({"shred": 46, "slice": 26, "ring": 30, "fold": 16, "ball": 22}[kind]):
        px, pz = x + rng.uniform(-0.5, 0.5) * (w - 0.07), zz + rng.uniform(-0.5, 0.5) * (d - 0.07)
        heap = 0.030 * (1 - ((px - x) / w * 2) ** 2) * (1 - ((pz - zz) / d * 2) ** 2)
        c, h = shade(colour, rng.uniform(0.78, 1.18)), y - 0.030 + heap + rng.uniform(0, 0.012)
        R = rot(rng.random() * 6, rng.uniform(-0.4, 0.4), rng.uniform(-0.4, 0.4))
        if kind == "shred":
            z.tube("fruit", [V(px, h, pz) + R @ V(q * 0.022, 0.006 * (q == 0), 0) for q in (-1, 0, 1)], 0.0042, c, 4)
        elif kind == "ball":
            ball(z, "fruit", (px, h + 0.012, pz), 0.017, c, 0.9, 8)
        elif kind == "fold":
            z.soft("fruit", (px, h + 0.006, pz), (0.075, 0.012, 0.055), 0.006, c, R, 2)
        else:
            r = 0.024 if kind == "slice" else 0.013
            ring = [V(px, h + 0.006, pz) + R @ V(math.cos(math.tau * q / 9) * r, 0, math.sin(math.tau * q / 9) * r) for q in range(10)]
            if kind == "ring":
                z.tube("fruit", ring, 0.0035, c, 4, False)
            else:
                up = R @ Y
                z.mesh("fruit", ring[:9], [up] * 9, [(0, 0)] * 9, [shade(c, 1.1 if q % 2 else 0.95) for q in range(9)], [(0, q + 1, q) for q in range(1, 8)])


CX0, CX1, CF, CB = 21.45, 27.22, -61.72, -62.50  # the counter's ends, face and back


def counter():
    z = Zone("counter")
    mid, wide = (CX0 + CX1) / 2, CX1 - CX0
    z.box("paint", (mid, 0.436, (CF + CB) / 2 - 0.02), (wide - 0.04, 0.83, CF - CB - 0.06), DEEP)
    z.box("paint", (mid, 0.05, CF - 0.03), (wide, 0.10, 0.02), BLACK)
    for i in range(int(wide / 0.075)):
        z.box("wood", (CX0 + 0.04 + i * 0.075, 0.45, CF - 0.028), (0.048, 0.66, 0.030), shade((0.80, 0.62, 0.44), rng.uniform(0.88, 1.08)), grain="y", faces="xXZ")
    z.box("paint", (mid, 0.805, CF - 0.02), (wide, 0.05, 0.045), GREEN)
    # Worktop: a tray rail before the guard, and the cold well behind it.
    g0, g1 = CX0 + 0.10, 25.55
    top = (0.88, 0.87, 0.83)
    # The pieces of the top meet edge to edge; the cabinet stands back under them.
    inner, deep = (CF - 0.06 + CB + 0.12) / 2, CF - 0.06 - CB - 0.12
    z.box("ceramic", (mid, 0.875, CF + 0.04), (wide, 0.045, 0.20), top)
    z.box("ceramic", (mid, 0.875, CB + 0.05), (wide, 0.045, 0.14), top)
    z.box("ceramic", ((g1 + CX1) / 2 + 0.02, 0.875, inner), (CX1 - g1 - 0.04, 0.045, deep), top)
    z.box("ceramic", (CX0 + 0.04, 0.875, inner), (0.08, 0.045, deep), top)
    z.box("steel", ((g0 + g1) / 2, 0.80, (CF + CB) / 2), (g1 - g0 + 0.1, 0.02, 0.60), shade(STEEL, 0.7))
    n = 12
    w = (g1 - g0) / n
    for i in range(n):
        tub(z, g0 + (i + 0.5) * w, 0.885, CF - 0.215, w - 0.01, 0.235, *FILLINGS[i])
        tub(z, g0 + (i + 0.5) * w, 0.885, CF - 0.465, w - 0.01, 0.235, *FILLINGS[(i * 5 + 3) % 12])
    # The guard's steel posts and glass shelf rail; the panes are map windows.
    for x in (g0 - 0.02, (g0 + g1) / 2, g1 + 0.02):
        z.tube("steel", [(x, 0.89, CF - 0.075), (x, 1.36, CF - 0.075), (x, 1.36, CF - 0.42)], 0.012, STEEL, 10)
    z.box("steel", ((g0 + g1) / 2, 1.374, CF - 0.25), (g1 - g0 + 0.08, 0.014, 0.36), shade(STEEL, 1.05))
    for i in range(5):
        BAGS[i % 2].put(z, g0 + 0.25 + i * 0.20, 1.381, CF - 0.25, 0.1 * math.sin(i * 3), 0.62)
    for i in range(9):
        CUP.put(z, g1 - 0.15 - i % 5 * 0.10, 1.381 + i // 5 * 0.115, CF - 0.25, 0, 1.0)
    z.box("glow", ((g0 + g1) / 2, 1.362, CF - 0.13), (g1 - g0 - 0.1, 0.008, 0.02), (1, 1, 1))
    picture(z, "print", cell_uv(7, part=(0, 0.28, 1, 0.58)), (g0 + 0.36, 0.63, CF - 0.008), (1, 0, 0), Y, 0.62, 0.19)
    picture(z, "print", cell_uv(7, part=(0, 0, 1, 0.27)), (26.4, 0.63, CF - 0.008), (1, 0, 0), Y, 0.70, 0.19)
    # The till, a card reader and the case of sweet things.
    R = rot(math.pi, -0.35)
    z.box("plain", (26.05, 0.92, -62.12), (0.20, 0.05, 0.20), BLACK)
    z.soft("plain", (26.05, 1.09, -62.12), (0.36, 0.26, 0.03), 0.012, (0.07, 0.07, 0.075), R, 2)
    z.soft("plain", (25.80, 0.92, -61.83), (0.08, 0.04, 0.15), 0.012, (0.10, 0.10, 0.11), rot(0.1, 0.3), 2)
    c, y = V(26.80, 0.90, -62.06), 0.90
    z.box("steel", c + V(0, 0.01, 0), (0.70, 0.02, 0.46), STEEL)
    for h in (0.19, 0.38):
        z.box("steel", c + V(0, h, 0), (0.68, 0.010, 0.42), STEEL)
    z.box("wood", c + V(0, 0.55, 0), (0.72, 0.025, 0.48), OAK)
    for sx in (-1, 1):
        for sz in (-1, 1):
            z.tube("steel", [c + V(sx * 0.345, 0, sz * 0.225), c + V(sx * 0.345, 0.54, sz * 0.225)], 0.007, STEEL, 6)
    for row_, goods, nx, nz in ((0.021, [COOKIE], 6, 4), (0.196, MUFFINS, 6, 4), (0.386, [CROISSANT], 4, 2)):
        for a in range(nx):
            for b in range(nz):
                rng.choice(goods).put(z, c[0] + (a - (nx - 1) / 2) * 0.64 / nx, y + row_, c[2] + (b - (nz - 1) / 2) * 0.40 / nz, rng.uniform(-0.3, 0.3), 0.95, 0, rng.uniform(0.9, 1.1))
    solid((CX0, 0, CB), (CX1, 0.90, CF + 0.12))
    solid((g0, 1.35, CF - 0.45), (g1, 1.50, CF - 0.07), "metal")
    solid((26.44, 0.90, -62.30), (27.16, 1.47, -61.82))


def espresso(z, x, y, zz):
    """A two-group machine; the barista stands on +z."""
    red = (0.60, 0.07, 0.05)
    z.soft("paint", (x, y + 0.31, zz), (0.78, 0.30, 0.44), 0.04, red, n=5)
    z.box("steel", (x, y + 0.06, zz + 0.04), (0.76, 0.07, 0.50), STEEL)
    z.box("steel", (x, y + 0.13, zz - 0.13), (0.72, 0.16, 0.16), shade(STEEL, 0.8))
    for i in range(12):
        z.box("plain", (x - 0.33 + i * 0.06, y + 0.097, zz + 0.16), (0.03, 0.004, 0.20), BLACK)
    for s in (-1, 1):
        for q in (-0.12, 0.12):
            z.tube("steel", [(x + s * 0.34, y, zz + q), (x + s * 0.34, y + 0.03, zz + q)], 0.02, BLACK, 8)
        g = V(x + s * 0.17, y + 0.20, zz + 0.20)
        z.lathe("steel", [(0.030, -0.03), (0.036, -0.025), (0.036, 0.0), (0.045, 0.0), (0.045, 0.05), (0, 0.05)], g, STEEL, 18)
        z.tube("lacquer", [g + V(0, -0.012, 0.03), g + V(0, -0.022, 0.17)], [0.010, 0.014], BLACK, 8)
        z.tube("steel", [(x + s * 0.36, y + 0.34, zz + 0.23), (x + s * 0.37, y + 0.28, zz + 0.29), (x + s * 0.355, y + 0.12, zz + 0.28)], 0.006, STEEL, 6)
        z.tube("lacquer", [(x + s * 0.31, y + 0.38, zz + 0.21), (x + s * 0.31, y + 0.38, zz + 0.25)], 0.022, BLACK, 12)
        z.lathe("ceramic", [(0, 0), (0.024, 0), (0.036, 0.05), (0.033, 0.05), (0, 0.012)], (g[0], y + 0.10, g[2]), CREAM, 14)
    z.lathe("ceramic", [(0, 0), (0.045, 0), (0.045, 0.012), (0, 0.012)], (x, y + 0.30, zz + 0.215), CREAM, 4)
    for a in range(7):
        for b in range(3):
            z.lathe("ceramic", [(0.026, 0), (0.038, 0.055), (0.035, 0.055), (0.020, 0.006), (0, 0.006)], (x - 0.30 + a * 0.10, y + 0.46, zz - 0.12 + b * 0.11), CREAM, 12)
    # The grinder beside it.
    gx = x + 0.56
    z.soft("paint", (gx, y + 0.17, zz), (0.17, 0.34, 0.24), 0.03, BLACK, n=4)
    z.lathe("fruit", [(0.045, 0.34), (0.085, 0.46), (0.085, 0.52)], (gx, y, zz), (0.24, 0.13, 0.08), 18)
    z.lathe("plain", [(0.088, 0.52), (0.088, 0.535), (0, 0.545)], (gx, y, zz), BLACK, 18)


def back_bar():
    z = Zone("back bar")
    z.box("paint", (24.3, 0.44, -63.93), (5.84, 0.88, 0.58), (0.86, 0.85, 0.80))
    z.box("steel", (24.3, 0.895, -63.93), (5.88, 0.03, 0.62), STEEL)
    for i in range(8):
        z.box("steel", (21.76 + i * 0.73, 0.48, -63.632), (0.70, 0.72, 0.012), shade(STEEL, 0.92))
        z.tube("steel", [(21.52 + i * 0.73, 0.76, -63.605), (22.00 + i * 0.73, 0.76, -63.605)], 0.008, STEEL, 6)
    # White metro tiles up to the boards.
    for r in range(11):
        for c in range(30):
            a, b = 21.42 + c * 0.20 - (r % 2) * 0.10, 21.42 + (c + 1) * 0.20 - (r % 2) * 0.10
            a, b = max(a, 21.40), min(b, X1)
            if b - a > 0.02:
                z.box("ceramic", ((a + b) / 2, 0.96 + r * 0.10, Z0 + 0.008), (b - a - 0.006, 0.094, 0.016), shade((0.93, 0.93, 0.90), rng.uniform(0.95, 1.03)), faces="Zy")
    z.box("plain", (24.32, 1.46, Z0 + 0.003), (X1 - 21.4, 1.12, 0.006), (0.62, 0.61, 0.58), faces="Z")
    y = 0.91
    espresso(z, 22.35, y, -63.92)
    # The toaster oven, bread racks and the fridge of milk below.
    z.soft("steel", (23.95, y + 0.24, -63.93), (0.72, 0.46, 0.52), 0.02, STEEL, n=3)
    z.box("plain", (23.89, y + 0.24, -63.665), (0.52, 0.30, 0.008), (0.05, 0.05, 0.055))
    z.tube("steel", [(23.65, y + 0.40, -63.635), (24.13, y + 0.40, -63.635)], 0.010, STEEL, 8)
    for k in range(3):
        z.tube("lacquer", [(24.24, y + 0.12 + k * 0.11, -63.67), (24.24, y + 0.12 + k * 0.11, -63.645)], 0.018, BLACK, 12)
    z.box("wood", (25.75, y + 0.35, -64.10), (1.90, 0.70, 0.02), OAK)
    for s in (24.80, 25.75, 26.70):
        z.box("wood", (s, y + 0.35, -63.95), (0.025, 0.70, 0.32), OAK, grain="y")
    for q in range(3):
        z.box("wood", (25.75, y + 0.04 + q * 0.24, -63.95), (1.90, 0.02, 0.32), OAK)
        for a in range(18):
            ROLL.put(z, 24.87 + a * 0.103, y + 0.05 + q * 0.24, -63.94, rng.uniform(-0.05, 0.05), 1.0, 0, rng.uniform(0.86, 1.14))
            if a % 3 and q < 2:
                ROLL.put(z, 24.92 + a * 0.10, y + 0.10 + q * 0.24, -63.94, rng.uniform(-0.05, 0.05), 0.95, 0, rng.uniform(0.86, 1.14))
    # The lit boards hang from the ceiling and lean to the queue.
    for i in range(5):
        c = V(21.98 + i * 1.10, 2.62, -63.30)
        R = rot(0, 0.16)
        z.box("paint", c, (1.07, 0.98, 0.05), BLACK, R)
        picture(z, "menu", cell_uv(i), c + R @ V(0, 0, 0.027), (1, 0, 0), R @ Y, 1.01, 0.92)
        for s in (-1, 1):
            z.tube("steel", [c + V(s * 0.4, 0.46, 0), V(c[0] + s * 0.4, CEIL, c[2])], 0.006, BLACK, 5)
    solid((21.38, 0, Z0), (27.24, 0.91, -63.62))
    solid((21.95, 0.91, -64.15), (23.0, 1.45, -63.65), "metal")
    solid((23.59, 0.91, -64.19), (24.31, 1.38, -63.67), "metal")
    solid((24.79, 0.91, -64.12), (26.72, 1.62, -63.79))
    solid((21.44, 2.15, -63.42), (26.94, 3.10, -63.18), "metal")


def fridge():
    """Cold drinks by the east wall, open to the west."""
    z = Zone("drinks")
    x0, x1, a, b, h = 26.56, 27.22, -61.32, -60.02, 2.02
    c = (a + b) / 2
    z.box("paint", (x1 - 0.02, h / 2, c), (0.04, h, b - a), GREEN)
    for q in (a + 0.025, b - 0.025):
        z.box("paint", ((x0 + x1) / 2, h / 2, q), (x1 - x0, h, 0.05), GREEN)
    # The kick sits between the sides, a little behind their edges.
    z.box("paint", ((x0 + x1) / 2 + 0.01, 0.10, c), (x1 - x0 - 0.06, 0.20, b - a - 0.10), BLACK)
    z.box("paint", ((x0 + x1) / 2 - 0.001, h - 0.109, c), (x1 - x0 + 0.004, 0.22, b - a + 0.004), GREEN)
    picture(z, "print", cell_uv(7, part=(0, 0.60, 1, 1)), (x0 - 0.005, h - 0.11, c), (0, 0, 1), Y, 0.55, 0.20)
    z.box("glow", (x0 + 0.05, h - 0.225, c), (0.03, 0.012, b - a - 0.14), (1, 1, 1))
    z.box("plain", (x1 - 0.045, 1.0, c), (0.01, 1.6, b - a - 0.1), (0.90, 0.92, 0.92))
    drinks = [(0.80, 0.10, 0.07), (0.95, 0.55, 0.08), (0.20, 0.55, 0.24), (0.86, 0.90, 0.92), (0.95, 0.80, 0.18), (0.30, 0.16, 0.10), (0.16, 0.40, 0.70)]
    for r in range(4):
        y = 0.22 + r * 0.40
        z.box("steel", ((x0 + x1) / 2 + 0.02, y, c), (0.52, 0.014, b - a - 0.10), STEEL)
        z.box("plain", (x0 + 0.055, y + 0.005, c), (0.008, 0.035, b - a - 0.10), CREAM)
        for i in range(14):
            for d in range(2):
                p = V(x0 + 0.12 + d * 0.10, y + 0.007, a + 0.10 + i * 0.0846)
                t = drinks[(i // 2 + r * 3) % 7]
                if r % 2:
                    z.lathe("fruit", [(0, 0), (0.026, 0), (0.031, 0.008), (0.031, 0.105), (0.025, 0.116), (0, 0.113)], p, t, 12)
                else:
                    z.lathe("fruit", [(0, 0), (0.031, 0), (0.032, 0.13), (0.014, 0.19), (0.013, 0.21)], p, t, 12)
                    z.lathe("plain", [(0.0325, 0.05), (0.0325, 0.11)], p, CREAM, 12)
                    z.lathe("plain", [(0.0155, 0.205), (0.0155, 0.228), (0, 0.228)], p, shade(t, 0.6), 10)
    solid((x0, 0, a), (x1, h, b), "metal")


def seats():
    z = Zone("banquette")
    a, b = -64.0, -58.75
    c, n = (a + b) / 2, 5
    z.box("wood", (X0 + 0.27, 0.17, c), (0.52, 0.34, b - a), (0.62, 0.46, 0.32), grain="z")
    z.box("paint", (X0 + 0.27, 0.03, c), (0.47, 0.06, b - a - 0.02), BLACK)
    w = (b - a) / n
    for i in range(n):
        q = a + (i + 0.5) * w
        z.soft("leather", (X0 + 0.32, 0.405, q), (0.50, 0.13, w - 0.012), 0.045, shade(GREEN, 0.95), n=4)
        z.soft("leather", (X0 + 0.115, 0.74, q), (0.13, 0.56, w - 0.012), 0.05, shade(GREEN, 0.95), rot(0, 0, 0.09), 4)
        for k in range(1, 6):  # upright channels of the back
            z.tube("leather", [(X0 + 0.187, 0.53, q - w / 2 + k * w / 6), (X0 + 0.145, 0.96, q - w / 2 + k * w / 6)], 0.007, shade(GREEN, 0.6), 5)
    z.box("wood", (X0 + 0.06, 1.045, c), (0.12, 0.035, b - a + 0.03), (0.72, 0.55, 0.38), grain="z")
    solid((X0, 0, a), (X0 + 0.56, 0.46, b))
    solid((X0, 0.46, a), (X0 + 0.16, 1.06, b))
    for i, q in enumerate((-63.2, -61.4, -59.6)):
        x = X0 + 0.94
        top(z, x, q, 0.62, 0.68)
        meal(z, x - 0.06, 0.755, q + 0.10, 1.4, i != 1)
        kit.chair(z, x + 0.60, q, math.pi / 2)
        pendant(z, x, q, 1.98)
    top(z, 25.95, -58.75, 0.62, 0.62)
    meal(z, 25.90, 0.755, -58.80, 0.3)
    kit.chair(z, 25.35, -58.75, -math.pi / 2)
    kit.chair(z, 26.55, -58.75, math.pi / 2)


def top(z, x, zz, w, d):
    z.soft("wood", (x, 0.737, zz), (w, 0.034, d), 0.013, OAK, n=3)
    z.tube("steel", [(x, 0.03, zz), (x, 0.72, zz)], 0.032, BLACK, 14)
    z.lathe("steel", [(0.21, 0.0), (0.21, 0.012), (0.05, 0.03), (0, 0.03)], (x, kit.FLOOR, zz), BLACK, 28)
    solid((x - w / 2, 0.70, zz - d / 2), (x + w / 2, 0.755, zz + d / 2))
    solid((x - 0.05, 0, zz - 0.05), (x + 0.05, 0.70, zz + 0.05), "metal")
    NAPKIN.put(z, x + w * 0.34, 0.754, zz - d * 0.32)


def napkins(z):
    z.box("steel", (0, 0.05, 0), (0.09, 0.10, 0.07), shade(STEEL, 0.9))
    z.box("plain", (0, 0.055, 0.036), (0.055, 0.06, 0.004), CREAM)


# ----------------------------------------------------------------- terrace
def bistro_chair(z, x, zz, yaw):
    """A slatted folding chair in the shop's green; it faces -z at yaw 0."""
    R, c = rot(yaw), V(x, 0, zz)
    p = lambda a, b, d: c + R @ V(a, b, d)
    for s in (-1, 1):
        z.tube("paint", [p(s * 0.19, 0, -0.21), p(s * 0.19, 0.44, 0.13), p(s * 0.19, 0.84, 0.23)], 0.011, BLACK, 8)
        z.tube("paint", [p(s * 0.165, 0, 0.23), p(s * 0.165, 0.44, -0.17)], 0.011, BLACK, 8)
    for h, d in ((0.12, -0.117), (0.12, 0.12)):
        z.tube("paint", [p(-0.19 if d < 0 else -0.165, h, d), p(0.19 if d < 0 else 0.165, h, d)], 0.007, BLACK, 6)
    for i in range(6):
        z.soft("paint", p(0, 0.452, -0.175 + i * 0.066), (0.40, 0.018, 0.052), 0.006, GREEN, R, 2)
    for h, d in ((0.62, 0.166), (0.71, 0.19), (0.80, 0.212)):
        z.soft("paint", p(0, h, d), (0.40, 0.062, 0.016), 0.006, GREEN, R @ rot(0, 0.24), 2)
    solid((x - 0.20, 0, zz - 0.20), (x + 0.20, 0.462, zz + 0.20), "metal")
    b = c + R @ V(0, 0, 0.19)
    wide, deep = (0.20, 0.04) if abs(math.cos(yaw)) > 0.7 else (0.04, 0.20)
    solid((b[0] - wide, 0.58, b[2] - deep), (b[0] + wide, 0.84, b[2] + deep), "metal")


def parasol(z, x, zz):
    """An eight-sided green parasol with a scalloped cream valance."""
    z.lathe("paint", [(0.24, 0), (0.24, 0.05), (0.06, 0.075), (0.035, 0.20), (0, 0.20)], (x, 0, zz), (0.20, 0.21, 0.21), 28)
    z.tube("wood", [(x, 0.1, zz), (x, 2.62, zz)], 0.021, (0.80, 0.62, 0.44), 12)
    ball(z, "lacquer", (x, 2.67, zz), 0.035, (0.60, 0.42, 0.26), 1, 12)
    n, r, y0, y1 = 8, 1.12, 2.14, 2.58
    rib = lambda a, t: V(x + math.cos(a) * r * t, y1 - (y1 - y0) * (0.80 * t + 0.20 * t * t), zz + math.sin(a) * r * t)
    for i in range(n):
        a0, a1 = math.tau * i / n, math.tau * (i + 1) / n
        c = GREEN if i % 2 == 0 else CREAM
        for k in range(6):
            t0, t1 = k / 6, (k + 1) / 6
            for q in range(4):
                u0, u1 = q / 4, (q + 1) / 4
                # Cloth sags a little between its ribs.
                P = lambda u, t: rib(a0, t) * (1 - u) + rib(a1, t) * u - Y * 0.10 * t * t * u * (1 - u)
                pts = [P(u0, t0), P(u1, t0), P(u1, t1), P(u0, t1)]
                if k == 0:
                    pts[1] = pts[0] + (pts[1] - pts[0]) + V(1e-5, 0, 0)
                z.quad("cloth", pts, [(0, 0)] * 4, c, V(0, 1, 0))
                z.quad("cloth", [w - Y * 0.004 for w in pts], [(0, 0)] * 4, shade(c, 0.62), V(0, -1, 0))
                if k == 5:
                    drop = lambda u: 0.12 + 0.035 * abs(math.sin(math.pi * u * 2))
                    e, f = P(u0, 1), P(u1, 1)
                    m = V(math.cos((a0 + a1) / 2), 0, math.sin((a0 + a1) / 2))
                    val = [e, f, f - Y * drop(u1 + 0.125), e - Y * drop(u0 + 0.125)]
                    z.quad("cloth", val, [(0, 0)] * 4, CREAM if i % 2 == 0 else GREEN, m)
                    z.quad("cloth", [w - m * 0.004 for w in val], [(0, 0)] * 4, shade(CREAM if i % 2 == 0 else GREEN, 0.6), -m)
        z.tube("wood", [rib(a0, 0.03) - Y * 0.012, rib(a0, 0.5) - Y * 0.012, rib(a0, 0.99) - Y * 0.012], 0.008, (0.72, 0.55, 0.38), 5)
        z.tube("wood", [(x, 1.98, zz), rib(a0, 0.52) - Y * 0.015], 0.006, (0.72, 0.55, 0.38), 5)
    z.lathe("lacquer", [(0.021, 1.94), (0.045, 1.95), (0.045, 2.01), (0.021, 2.02)], (x, 0, zz), (0.60, 0.42, 0.26), 16)
    solid((x - 0.03, 0, zz - 0.03), (x + 0.03, 2.62, zz + 0.03))


TABLES = ((20.35, -55.35), (26.40, -53.10), (25.75, -55.35))
TROUGHS = (18.95, 27.47)  # the second on the line where the cobbles meet the bricks


def terrace():
    z = Zone("terrace")
    for i, (x, zz) in enumerate(TABLES):
        z.lathe("paint", [(0.35, 0.722), (0.362, 0.728), (0.362, 0.746), (0.35, 0.752), (0, 0.752)], (x, 0, zz), (0.10, 0.105, 0.105), 40)
        z.lathe("paint", [(0, 0.721), (0.35, 0.722)], (x, 0, zz), BLACK, 40)
        z.lathe("steel", [(0.330, 0.7525), (0.342, 0.7535), (0.350, 0.7525)], (x, 0, zz), (0.70, 0.56, 0.28), 40)
        for k in range(3):
            a = math.tau * k / 3 + 0.5
            d = V(math.cos(a), 0, math.sin(a))
            z.tube("paint", [V(x, 0.70, zz) + d * 0.22, V(x, 0.38, zz) + d * 0.055, V(x, 0.14, zz) + d * 0.12, V(x, 0.012, zz) + d * 0.33], 0.012, BLACK, 8)
        z.tube("paint", [(x, 0.36, zz), (x, 0.40, zz)], 0.062, BLACK, 16)
        for k in (-1, 1):
            bistro_chair(z, x + k * 0.62, zz + 0.04 * k, k * math.pi / 2)
        solid((x - 0.33, 0.70, zz - 0.33), (x + 0.33, 0.752, zz + 0.33), "metal")
        solid((x - 0.05, 0, zz - 0.05), (x + 0.05, 0.70, zz + 0.05), "metal")
        if i != 1:
            parasol(z, x, zz)
        meal(z, x - 0.17, 0.753, zz + 0.12, 0.6 + i, i != 2)
        NAPKIN.put(z, x + 0.12, 0.753, zz - 0.17, 0.4)
    # Timber troughs at both ends; the map plants them with privet.
    for x in TROUGHS:
        c = -55.45
        for k in range(4):
            y = 0.085 + k * 0.105
            for s in (-1, 1):
                z.box("wood", (x + s * 0.20, y + 0.03, c), (0.024, 0.098, 2.40), shade((0.70, 0.53, 0.37), rng.uniform(0.86, 1.08)), grain="z")
                z.box("wood", (x, y + 0.03, c + s * 1.19), (0.40, 0.098, 0.024), shade((0.70, 0.53, 0.37), rng.uniform(0.86, 1.08)))
        for sx in (-1, 1):
            for sz in (-1, 0, 1):
                z.box("paint", (x + sx * 0.217, 0.245, c + sz * 1.14), (0.012, 0.47, 0.05), BLACK)
        z.box("plain", (x, 0.40, c), (0.38, 0.02, 2.36), (0.13, 0.09, 0.06), faces="Y")
        solid((x - 0.215, 0, c - 1.2), (x + 0.215, 0.48, c + 1.2))
    # The chalkboard by the way in.
    x, zz = 21.55, -56.75
    for s in (-1, 1):
        # Both boards lean in and meet under the hinges at the top.
        R = rot(0 if s > 0 else math.pi, -0.17)
        c = V(x, 0.506, zz + s * 0.099)
        z.box("wood", c, (0.60, 1.02, 0.022), (0.52, 0.35, 0.22), R, grain="y")
        picture(z, "print", (0.751, 0.501 + 0.02, 0.999, 0.999 - 0.02), c + R @ V(0, 0, 0.0125), R @ V(1, 0, 0), R @ Y, 0.47, 0.90)
    for q in (-0.21, 0.21):
        z.box("steel", (x + q, 1.010, zz), (0.05, 0.006, 0.042), STEEL)
        z.tube("steel", [(x + q - 0.027, 1.012, zz), (x + q + 0.027, 1.012, zz)], 0.006, STEEL, 8)
        z.tube("steel", [(x + q * 1.3, 0.36, zz - 0.112), (x + q * 1.3, 0.36, zz + 0.112)], 0.004, STEEL, 6)
    solid((x - 0.30, 0, zz - 0.20), (x + 0.30, 1.02, zz + 0.20))


def main():
    fonts = [a for a in sys.argv[1:4] if a.lower().endswith((".ttf", ".otf"))]
    sheet = kit.jpeg(prints(*fonts), 92) if len(fonts) == 3 else kit.current("print")
    globals().update(
        SUB=bk.Item(sub), CUP=bk.Item(paper_cup), ROLL=bk.Item(roll), COOKIE=bk.Item(cookies), CROISSANT=bk.Item(bk.croissant), NAPKIN=bk.Item(napkins),
        MUFFINS=[bk.Item(bk.muffin, (0.86, 0.60, 0.30), (0.14, 0.13, 0.36)), bk.Item(bk.muffin, (0.36, 0.20, 0.11), bk.CHOC)],
        BAGS=[bk.Item(bk.bag, (0.30, 0.18, 0.11)), bk.Item(bk.bag, (0.08, 0.34, 0.20))])
    kit.solids.clear()
    kit.ORIGIN = bk.ORIGIN = AT
    for part in (front, open_sign, room, counter, back_bar, fridge, seats, terrace):
        part()
    kit.write({"floor": kit.jpeg(floor_tiles(), 90), "wood": kit.jpeg(kit.oak(1024, 21), 88), "print": sheet}, "scripts/make-embassy-brew-shop.py")
    if "--preview" in sys.argv:
        prints(*fonts).save(sys.argv[sys.argv.index("--preview") + 1])
    if "--solids" in sys.argv:
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(kit.solids))


if __name__ == "__main__":
    main()
