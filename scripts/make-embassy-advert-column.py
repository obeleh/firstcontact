#!/usr/bin/env python3
"""Draws the poster column in the West Alley: assets/embassy-advert-column.glb.

    python3 scripts/make-embassy-advert-column.py SANS SERIF SLAB SCRIPT

Needs numpy and pillow; run it from the repository root. The bundled column
used Inter, Playfair Display SC Bold, Alfa Slab One and Lobster (all SIL Open
Font License). It shares the mesh and glTF helpers of make-embassy-bookstore.py.
A cast-iron foot and crown hold a drum pasted with years of old paper, and
nine posters, all drawn here, hang over that with their corners lifting. The
model stands at (-25.15, 0, -44.3).
"""

import importlib.util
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
V, Y, Zone, shade = kit.V, kit.Y, kit.Zone, kit.shade
kit.OUT = HERE.parent / "assets" / "embassy-advert-column.glb"
kit.ORIGIN = np.zeros(3)
kit.MATERIALS = {"posters": ("posters", 0, 0.72, None), "drum": ("drum", 0, 0.85, None), "iron": (None, 0.35, 0.5, None), "gold": (None, 0.7, 0.42, None), "stone": (None, 0, 0.85, None)}
rng = random.Random(1855)
IRON, GOLD = (0.075, 0.17, 0.135), (0.66, 0.50, 0.22)
R, LOW, HIGH = 0.48, 0.47, 2.46
W, H, S = 520, 760, 3  # a poster's pixels, and how much larger it is drawn
CREAM, INK = (240, 230, 206), (30, 30, 34)
FACES = {}


def text(d, s, x, y, size, ink, face="slab", fit=None, anchor="mm", spacing=0):
    """Poster lettering, shrunk to fit a width."""
    size *= S
    font = ImageFont.truetype(FACES[face], int(size))
    if face == "sans":
        font.set_variation_by_axes([32, 800])
    while fit and font.getlength(s) > fit * S:
        size *= 0.97
        font = ImageFont.truetype(FACES[face], int(size))
        if face == "sans":
            font.set_variation_by_axes([32, 800])
    d.text((x * S, y * S), s, font=font, fill=ink, anchor=anchor)


def sheet(paper):
    img = Image.new("RGB", (W * S, H * S), paper)
    return img, ImageDraw.Draw(img)


def at(*v):
    return [q * S for q in v]


def poly(d, pts, ink):
    d.polygon([(x * S, y * S) for x, y in pts], fill=ink)


def exit_sale():
    red = (178, 44, 36)
    img, d = sheet(red)
    d.rectangle(at(22, 22, W - 22, H - 22), outline=CREAM, width=5 * S)
    text(d, "FOR SALE", W / 2, 80, 88, CREAM, fit=410)
    # A door with a sticker still on it.
    poly(d, [(150, 160), (370, 160), (370, 505), (150, 505)], CREAM)
    poly(d, [(168, 178), (352, 178), (352, 505), (168, 505)], (35, 84, 62))
    poly(d, [(168, 178), (300, 212), (300, 540), (168, 505)], (54, 122, 90))
    d.ellipse(at(276, 356, 292, 372), fill=(232, 190, 90))
    d.rounded_rectangle(at(190, 134, 330, 180), 6 * S, fill=(40, 140, 84), outline=CREAM, width=3 * S)
    text(d, "EXIT", 260, 157, 34, CREAM, "sans")
    text(d, "USED EXIT", W / 2, 592, 88, CREAM, fit=430)
    text(d, "ONE CAREFUL OWNER  ·  LEFT IN A HURRY", W / 2, 652, 22, CREAM, "sans", fit=420)
    text(d, "NO RETURNS", W / 2, 700, 30, (244, 200, 90), "sans")
    return img


def free_air():
    blue = (72, 140, 180)
    img, d = sheet(blue)
    for k in range(9):
        d.rectangle(at(0, k * 90, W, k * 90 + 90), fill=tuple(int(c + (238 - c) * k / 14) for c in blue))
    for x, y, k in ((90, 270, 1.0), (430, 220, 1.2), (400, 420, 0.8), (70, 470, 0.7)):
        for a, b, r in ((-40, 6, 26), (0, -10, 38), (42, 4, 28), (18, 12, 30), (-20, 12, 28)):
            d.ellipse(at(x + (a - r) * k, y + (b - r) * k, x + (a + r) * k, y + (b + r) * k), fill=(246, 246, 240))
    text(d, "FREE AIR", W / 2, 98, 110, (22, 48, 92), "script", fit=440)
    # An open paper bag, full of nothing.
    poly(d, [(150, 300), (372, 300), (392, 600), (130, 600)], (196, 146, 92))
    poly(d, [(372, 300), (400, 322), (420, 585), (392, 600)], (150, 104, 60))
    n = 15
    top = [(150 + 222 * i / n, 300 - (12 if i % 2 else 0)) for i in range(n + 1)]
    poly(d, top + [(372, 330), (150, 330)], (212, 164, 110))
    d.ellipse(at(162, 292, 362, 326), fill=(92, 62, 36))
    for k in range(3):
        x = 200 + k * 60
        d.line([(q[0] * S, q[1] * S) for q in ((x + 12 * math.sin(i / 3 + k), 285 - i * 5) for i in range(24))], fill=(250, 250, 246), width=5 * S)
    text(d, "100%", 262, 440, 74, (250, 244, 230))
    text(d, "NATURAL", 262, 500, 40, (250, 244, 230), "sans")
    text(d, "BRING BAG", W / 2, 672, 88, (22, 48, 92), fit=430)
    text(d, "ONE BAG PER PERSON  ·  WHILE STOCKS LAST", W / 2, 728, 20, (22, 48, 92), "sans", fit=440)
    return img


def queue():
    paper = (226, 170, 52)
    img, d = sheet(paper)
    d.rectangle(at(0, 0, W, 210), fill=INK)
    text(d, "QUEUE", W / 2, 74, 120, paper, fit=440)
    text(d, "HERE TO", W / 2, 166, 52, CREAM, "sans")
    # People in a line that joins its own tail.
    cx, cy, rx, ry = 260, 420, 176, 128
    d.ellipse(at(cx - rx + 34, cy - ry + 46, cx + rx - 34, cy + ry - 6), outline=(160, 110, 26), width=4 * S)
    people = sorted(range(14), key=lambda k: math.sin(math.tau * k / 14))
    tones = [INK, (150, 38, 32), (38, 78, 112), (244, 236, 214), (48, 104, 74)]
    for k in people:
        a = math.tau * k / 14
        x, y = cx + math.cos(a) * rx, cy + 44 + math.sin(a) * (ry - 30)
        q = 0.82 + 0.22 * math.sin(a)
        c = tones[k % 5]
        d.rounded_rectangle(at(x - 15 * q, y - 62 * q, x + 15 * q, y - 14 * q), 10 * S, fill=c)
        for s in (-1, 1):
            d.rounded_rectangle(at(x + s * 7 * q - 6 * q, y - 24 * q, x + s * 7 * q + 6 * q, y + 14 * q), 4 * S, fill=tuple(int(v * 0.8) for v in c))
        d.ellipse(at(x - 11 * q, y - 88 * q, x + 11 * q, y - 64 * q), fill=(206, 152, 112))
        d.pieslice(at(x - 12 * q, y - 90 * q, x + 12 * q, y - 64 * q), 180, 360, fill=(60, 38, 26))
    text(d, "QUEUE", W / 2, 650, 120, INK, fit=440)
    text(d, "THE QUEUE FOR THIS POSTER STARTS BEHIND YOU", W / 2, 724, 20, INK, "sans", fit=450)
    return img


def no_signs():
    img, d = sheet((236, 232, 220))
    red = (196, 30, 34)
    # A sign that shows a sign, struck out.
    for x, y, k in ((260, 262, 1.0),):
        d.rectangle(at(x - 8, y - 20, x + 8, y + 150), fill=(110, 84, 58))
        d.rounded_rectangle(at(x - 96, y - 104, x + 96, y + 20), 8 * S, fill=(52, 108, 74), outline=INK, width=5 * S)
        d.rectangle(at(x - 5, y - 34, x + 5, y + 14), fill=CREAM)
        d.rounded_rectangle(at(x - 44, y - 82, x + 44, y - 30), 5 * S, fill=CREAM)
        for q in range(3):
            d.rectangle(at(x - 32, y - 74 + q * 13, x + 32 - q * 8, y - 68 + q * 13), fill=(52, 108, 74))
    d.ellipse(at(74, 76, 446, 448), outline=red, width=34 * S)
    a = math.pi / 4
    c, s = math.cos(a), math.sin(a)
    p = lambda u, v: (260 + u * c - v * s, 262 + u * s + v * c)
    poly(d, [p(-172, -17), p(172, -17), p(172, 17), p(-172, 17)], red)
    text(d, "NO SIGNS", W / 2, 532, 100, INK, fit=440)
    text(d, "ALLOWED", W / 2, 622, 100, INK, fit=440)
    d.rectangle(at(0, 688, W, H), fill=red)
    text(d, "BY ORDER OF THE SIGN DEPARTMENT", W / 2, 724, 24, CREAM, "sans", fit=440)
    return img


def lost_camo():
    img, d = sheet((244, 240, 230))
    text(d, "LOST", W / 2, 84, 140, INK, fit=420)
    box = (70, 164, 450, 452)
    tones = [(92, 98, 62), (58, 66, 44), (128, 112, 76), (38, 38, 30)]
    d.rectangle(at(*box), fill=tones[0])
    blob = random.Random(4)
    for k in range(120):
        x, y, r = blob.uniform(70, 450), blob.uniform(164, 452), blob.uniform(12, 34)
        pts = [(min(450, max(70, x + math.cos(a) * r * blob.uniform(0.6, 1.7))), min(452, max(164, y + math.sin(a) * r * blob.uniform(0.4, 0.9)))) for a in (math.tau * i / 11 for i in range(11))]
        poly(d, pts, tones[k % 4])
    d.rectangle(at(*box), outline=INK, width=4 * S)
    text(d, "CAMO", W / 2, 510, 92, (70, 82, 48), fit=400)
    text(d, "STILL LOOKING", W / 2, 578, 46, INK, "sans", fit=400)
    text(d, "LAST SEEN: IT WAS NOT", W / 2, 620, 24, INK, "sans")
    # Tear-off strips, some already taken.
    for k in range(10):
        x0 = k * W / 10
        if k in (2, 3, 7):
            d.rectangle(at(x0, 652 + (k * 13) % 22, x0 + W / 10, H), fill=(168, 160, 144))
            continue
        d.line(at(x0, 648, x0, H), fill=(150, 146, 136), width=2 * S)
        strip = Image.new("RGB", (104 * S, int(W / 10 * S) - 4 * S), (244, 240, 230))
        q = ImageDraw.Draw(strip)
        font = ImageFont.truetype(FACES["sans"], 17 * S)
        q.text((52 * S, strip.height / 2), "555 0142", font=font, fill=INK, anchor="mm")
        img.paste(strip.rotate(90, expand=True), (int(x0 * S) + 3 * S, 653 * S))
    return img


def ducks():
    img, d = sheet((206, 92, 40))
    d.pieslice(at(-160, 180, 680, 1020), 180, 360, fill=(226, 122, 56))
    for k in range(9):
        a0 = 180 + k * 20
        d.pieslice(at(-160, 180, 680, 1020), a0, a0 + 10, fill=(214, 104, 46))
    text(d, "DUCKS", W / 2, 88, 126, CREAM, fit=440)

    def duck(x, y, k, body, head):
        p = lambda u, v: (x + u * k, y + v * k)
        e = lambda a, b, c, e_, f: d.ellipse(at(*p(a, b), *p(c, e_)), fill=f)
        d.rectangle(at(*p(62, -190), *p(72, 24)), fill=(120, 84, 50))
        d.rounded_rectangle(at(*p(4, -262), *p(130, -180)), 5 * S, fill=CREAM, outline=INK, width=3 * S)
        text(d, "QUACK", *p(67, -238), 27 * k, INK, "slab", fit=112 * k)
        text(d, "OFF", *p(67, -206), 27 * k, (178, 44, 36), "slab")
        poly(d, [p(-108, -34), p(-60, -10), p(-70, 30)], body)
        e(-90, -42, 74, 72, body)
        poly(d, [p(22, -86), p(66, -86), p(60, 8), p(8, 8)], body)
        e(12, -122, 78, -58, head)
        d.rectangle(at(*p(20, -66), *p(66, -57)), fill=CREAM)
        poly(d, [p(74, -102), p(118, -88), p(74, -78)], (244, 184, 48))
        e(50, -104, 60, -94, CREAM)
        e(53, -101, 58, -96, INK)
        e(-56, -22, 34, 42, tuple(int(c * 0.82) for c in body))
        for u in (-22, 14):
            d.rectangle(at(*p(u, 68), *p(u + 7, 98)), fill=(244, 184, 48))
            poly(d, [p(u - 2, 96), p(u + 30, 104), p(u - 6, 106)], (244, 184, 48))

    duck(370, 420, 0.72, (150, 130, 104), (118, 92, 64))
    duck(180, 470, 1.0, (232, 226, 210), (34, 96, 70))
    d.rectangle(at(0, 590, W, H), fill=INK)
    text(d, "ON STRIKE", W / 2, 652, 92, CREAM, fit=450)
    text(d, "NO BREAD, NO POND", W / 2, 722, 28, (244, 184, 48), "sans")
    return img


def quiet_drums():
    paper, brown = (224, 200, 152), (76, 46, 26)
    img, d = sheet(paper)
    d.rectangle(at(20, 20, W - 20, H - 20), outline=brown, width=4 * S)
    d.rectangle(at(30, 30, W - 30, H - 30), outline=brown, width=2 * S)
    text(d, "WANTED", W / 2, 104, 120, brown, fit=430)
    d.line(at(60, 166, W - 60, 166), fill=brown, width=3 * S)
    # A snare drum wrapped in a scarf, and a finger to the lips.
    d.ellipse(at(110, 400, 410, 500), fill=(120, 34, 30))
    d.rectangle(at(110, 290, 410, 450), fill=(150, 44, 38))
    for k in range(8):
        x = 110 + k * 300 / 7.5
        d.line(at(x, 306, x + 20, 470), fill=(228, 196, 130), width=4 * S)
        d.line(at(x + 40, 306, x + 20, 470), fill=(228, 196, 130), width=4 * S)
    d.ellipse(at(104, 396 + 34, 416, 396 + 114), outline=(210, 170, 92), width=8 * S)
    d.ellipse(at(104, 238, 416, 342), fill=(210, 170, 92))
    d.ellipse(at(114, 244, 406, 332), fill=(244, 236, 214))
    for s in (-1, 1):
        d.line(at(260 + s * 170, 200, 260 - s * 10, 296), fill=(150, 100, 56), width=10 * S)
        d.ellipse(at(260 - s * 10 - 16, 282, 260 - s * 10 + 16, 312), fill=(236, 232, 224))
    text(d, "z z z", 260, 212, 48, brown, "script")
    text(d, "QUIET", W / 2, 562, 84, brown, fit=400)
    text(d, "DRUMS", W / 2, 642, 84, brown, fit=400)
    text(d, "REWARD: PEACE", W / 2, 704, 28, (150, 44, 38), "sans")
    return img


def bread():
    img, d = sheet((30, 70, 74))
    text(d, "Fresh Bread", W / 2, 96, 104, (246, 222, 170), "script", fit=450)
    d.ellipse(at(60, 180, 460, 580), fill=(232, 176, 84))
    d.ellipse(at(86, 206, 434, 554), fill=(242, 200, 116))
    # A loaf with a cobweb.
    d.rounded_rectangle(at(110, 330, 410, 480), 66 * S, fill=(146, 82, 34))
    d.rounded_rectangle(at(118, 326, 402, 460), 60 * S, fill=(188, 116, 52))
    for k in range(4):
        x = 160 + k * 58
        poly(d, [(x, 344), (x + 34, 336), (x + 22, 440), (x - 6, 446)], (238, 196, 128))
    web = (250, 246, 236)
    ox, oy = 402, 326
    rays = [math.radians(a) for a in (100, 122, 146, 170)]
    for a in rays:
        d.line(at(ox, oy, ox + math.cos(a) * 100, oy + math.sin(a) * 100), fill=web, width=2 * S)
    for r in (26, 50, 76):
        d.line([q for a in rays for q in ((ox + math.cos(a) * r) * S, (oy + math.sin(a) * r) * S)], fill=web, width=2 * S)
    d.rectangle(at(0, 604, W, 700), fill=(178, 44, 36))
    text(d, "YESTERDAY", W / 2, 652, 84, CREAM, fit=440)
    text(d, "HALF PRICE TOMORROW", W / 2, 730, 26, (246, 222, 170), "sans")
    return img


def meeting():
    img, d = sheet((228, 220, 198))
    green, red = (58, 92, 56), (186, 50, 38)
    poly(d, [(0, 0), (W, 0), (W, 190), (0, 330)], green)
    text(d, "MEETING", W / 2, 84, 104, CREAM, fit=440)
    text(d, "TO PLAN", 170, 180, 54, CREAM, "sans", fit=230)
    # A table seen from above, with an agenda that is another agenda.
    d.ellipse(at(120, 268, 400, 548), fill=(150, 104, 62))
    d.ellipse(at(132, 280, 388, 536), fill=(178, 128, 80))
    for k in range(10):
        a = math.tau * k / 10
        x, y = 260 + math.cos(a) * 172, 408 + math.sin(a) * 172
        d.ellipse(at(x - 23, y - 23, x + 23, y + 23), fill=red if k == 3 else INK)
        x, y = 260 + math.cos(a) * 104, 408 + math.sin(a) * 104
        d.rectangle(at(x - 13, y - 16, x + 13, y + 16), fill=CREAM)
    d.rectangle(at(216, 356, 304, 462), fill=CREAM)
    for k in range(6):
        d.rectangle(at(228, 370 + k * 14, 292 - (k * 17) % 26, 375 + k * 14), fill=green)
    text(d, "MEETINGS", W / 2, 634, 100, green, fit=450)
    text(d, "MON  TUE  WED  THU  FRI", W / 2, 694, 28, red, "sans", fit=420)
    text(d, "MINUTES OF THE LAST MINUTES WILL BE READ", W / 2, 730, 18, INK, "sans", fit=440)
    return img


def worn(img, seed, fade=0.12):
    """Print, folds, rain and sun."""
    img = img.resize((W, H), Image.LANCZOS)
    a = np.asarray(img, float) / 255
    r = np.random.default_rng(seed)
    grain = r.normal(0, 0.018, (H, W))[..., None]
    broad = kit.noise(W, H, 5, 7, seed)[..., None]
    a = a * (1 - fade * broad) + np.array([0.84, 0.80, 0.70]) * fade * broad + grain
    # Wrinkles from the paste brush, lit from one side.
    n = kit.noise(W, H, 9, 5, seed + 1) + 0.5 * kit.noise(W, H, 26, 11, seed + 2)
    ridge = np.exp(-((n % 0.5) - 0.25) ** 2 / 0.0007)
    lit = ridge - np.roll(ridge, (2, 2), (0, 1))
    a = a * (1 + 0.16 * lit[..., None])
    for x in (W // 2,):
        a[:, x - 1:x + 1] *= 0.90
        a[:, x + 1:x + 3] = a[:, x + 1:x + 3] * 0.92 + 0.08
    for y in (H // 3, 2 * H // 3):
        a[y - 1:y + 1] *= 0.90
        a[y + 1:y + 3] = a[y + 1:y + 3] * 0.92 + 0.08
    # Runs of dirt from the cornice.
    for _ in range(7):
        x, w, l = r.integers(10, W - 10), r.integers(3, 14), r.integers(120, H)
        run = np.exp(-((np.arange(W) - x) / w) ** 2)[None, :] * np.linspace(1, 0, l)[:, None]
        a[:l] *= (1 - 0.13 * run)[..., None]
    edge = np.minimum.reduce([np.arange(W)[None, :].repeat(H, 0), np.arange(W)[::-1][None, :].repeat(H, 0), np.arange(H)[:, None].repeat(W, 1), np.arange(H)[::-1][:, None].repeat(W, 1)])
    a = a * (1 - 0.22 * np.exp(-edge / 5.0))[..., None]
    return Image.fromarray((np.clip(a, 0, 1) * 255).astype(np.uint8))


def drum_paper(arts):
    """What was pasted before: scraps of old bills under grey size."""
    w, h = 2048, 1344
    img = Image.new("RGB", (w, h), (186, 176, 154))
    r = random.Random(31)
    old = [a.resize((300, 438), Image.LANCZOS) for a in arts]
    for k in range(64):
        x, y = r.randrange(-100, w), r.randrange(-200, h)
        if r.random() < 0.55:
            art = old[r.randrange(len(old))]
            pale = Image.blend(art, Image.new("RGB", art.size, (194, 184, 160)), r.uniform(0.45, 0.8))
        else:
            tone = tuple(int(v * r.uniform(0.82, 1.08)) for v in (198, 186, 160))
            pale = Image.new("RGB", (r.randrange(140, 420), r.randrange(120, 420)), tone)
            q = ImageDraw.Draw(pale)
            for i in range(r.randrange(3, 14)):
                q.rectangle((20, 20 + i * 24, r.randrange(60, max(61, pale.width - 10)), 26 + i * 24), fill=tuple(int(v * 0.62) for v in tone))
        # Torn outline: a ragged mask, with a pale lip where the paper split.
        mask = Image.new("L", pale.size, 0)
        pw, ph = pale.size
        ragged = []
        for (x0, y0), (x1, y1) in (((0, 0), (pw, 0)), ((pw, 0), (pw, ph)), ((pw, ph), (0, ph)), ((0, ph), (0, 0))):
            bite = r.choice((6, 14, 60))
            for i in range(16):
                t = i / 16
                nx, ny = -(y1 - y0), x1 - x0
                L = math.hypot(nx, ny)
                b = r.uniform(2, bite)
                ragged.append((x0 + (x1 - x0) * t + nx / L * b, y0 + (y1 - y0) * t + ny / L * b))
        ImageDraw.Draw(mask).polygon(ragged, fill=255)
        for wrap in (0, -w, w):
            img.paste((222, 214, 196), (x + wrap, y), mask)
            inner = mask.filter(ImageFilter.MinFilter(5))
            img.paste(pale, (x + wrap, y), inner)
    a = np.asarray(img, float) / 255
    n = kit.noise(w, h, 24, 16, 3) * 0.6 + kit.noise(w, h, 130, 90, 4) * 0.4
    a = a * (0.74 + 0.36 * n)[..., None]
    y = np.linspace(0, 1, h)[:, None, None]
    a = a * (1 - 0.35 * np.exp(-y * 14)) * (1 - 0.45 * np.exp(-(1 - y) * 9))
    return Image.fromarray((np.clip(a, 0, 1) * 255).astype(np.uint8))


# ------------------------------------------------------------------ the column
def poster(z, index, angle, middle, w, tilt, lifts):
    """Paper bent round the drum; `lifts` curls its corners off the wall."""
    h = w * H / W
    nx, ny = 16, 18
    u0, v0 = (index % 3) / 3, (index // 3) / 3
    du, dv = 1 / 3, 1 / 3
    grid = []
    for j in range(ny + 1):
        for i in range(nx + 1):
            s, t = i / nx, j / ny
            x, y = (s - 0.5) * w, (0.5 - t) * h
            out = 0.0045 + 0.0012 * math.sin(s * 19 + index) * math.sin(t * 13)
            for (cs, ct), size in lifts.items():
                reach = max(0.0, 1 - (abs(s - cs) * w + abs(t - ct) * h) / 0.17)
                out += size * reach ** 2
            x, y = x * math.cos(tilt) - y * math.sin(tilt), x * math.sin(tilt) + y * math.cos(tilt)
            a = angle + x / R
            grid.append(V(math.sin(a) * (R + out), middle + y, math.cos(a) * (R + out)))
    m = nx + 1
    nrm = []
    for j in range(ny + 1):
        for i in range(nx + 1):
            e = grid[j * m + min(i + 1, nx)] - grid[j * m + max(i - 1, 0)]
            f = grid[min(j + 1, ny) * m + i] - grid[max(j - 1, 0) * m + i]
            n = np.cross(f, e)
            n /= np.linalg.norm(n)
            p = grid[j * m + i]
            nrm.append(n if n @ V(p[0], 0, p[2]) > 0 else -n)
    inset = 0.002
    uv = [(u0 + inset + (du - 2 * inset) * i / nx, v0 + inset + (dv - 2 * inset) * j / ny) for j in range(ny + 1) for i in range(nx + 1)]
    tris = [t for j in range(ny) for i in range(nx) for t in ((j * m + i, j * m + i + 1, (j + 1) * m + i + 1), (j * m + i, (j + 1) * m + i + 1, (j + 1) * m + i))]

    def face(sign):
        out = []
        for a, b, c in tris:
            q = np.cross(grid[b] - grid[a], grid[c] - grid[a]) @ nrm[a]
            out.append((a, b, c) if q * sign > 0 else (a, c, b))
        return out

    z.mesh("posters", grid, nrm, uv, [(1, 1, 1)] * len(grid), face(1))
    # The bare back shows where a corner lifts.
    back = [p - n * 0.0012 for p, n in zip(grid, nrm)]
    z.mesh("stone", back, [-n for n in nrm], uv, [(0.80, 0.77, 0.68)] * len(grid), face(-1))


def ribs(z, profile, count, depth, sides=8):
    """A lathed shell pressed into flutes."""
    n = count * sides
    pts, tris = [], []
    for r, y, f in profile:
        for k in range(n):
            a = math.tau * k / n
            q = r - depth * f * (0.5 - 0.5 * math.cos(a * count)) ** 2
            pts.append(V(math.sin(a) * q, y, -math.cos(a) * q))
    for i in range(len(profile) - 1):
        for k in range(n):
            a, b = i * n + k, i * n + (k + 1) % n
            tris += [(a, b, b + n), (a, b + n, a + n)]
    nrm = [np.zeros(3) for _ in pts]
    for t in tris:
        c = np.cross(pts[t[1]] - pts[t[0]], pts[t[2]] - pts[t[0]])
        o = V(pts[t[0]][0], 0.3, pts[t[0]][2])
        c = c if c @ o > 0 else -c
        for i in t:
            nrm[i] = nrm[i] + c
    nrm = [v / (np.linalg.norm(v) or 1) for v in nrm]
    col = [shade(IRON, 0.75 + 0.5 * min(1, np.hypot(p[0], p[2]) / 0.5)) for p in pts]
    fixed = [(a, b, c) if np.cross(pts[b] - pts[a], pts[c] - pts[a]) @ nrm[a] > 0 else (a, c, b) for a, b, c in tris]
    z.mesh("iron", pts, nrm, [(0, 0)] * len(pts), col, fixed)


def build():
    z = Zone("advert column")
    o = (0, 0, 0)
    # A worn stone kerb and the iron foot: plinth, fluted dado, torus rings.
    z.lathe("stone", [(0.64, 0.0), (0.64, 0.055), (0.62, 0.075), (0.55, 0.08)], o, (0.52, 0.50, 0.46), 56)
    z.lathe("iron", [(0.585, 0.075), (0.585, 0.12), (0.57, 0.14), (0.555, 0.145)], o, IRON, 64)
    ribs(z, [(0.545, 0.145, 0), (0.545, 0.16, 1), (0.535, 0.33, 1), (0.535, 0.345, 0)], 28, 0.022)

    def torus(mat, r, y, t, col):
        z.lathe(mat, [(r + t * math.cos(a), y + t * math.sin(a)) for a in (-math.pi / 2 + math.pi * i / 8 for i in range(9))], o, col, 64)

    torus("iron", 0.535, 0.365, 0.022, shade(IRON, 1.15))
    z.lathe("iron", [(0.545, 0.385), (0.53, 0.40), (0.505, 0.425), (0.50, 0.45), (R, 0.47)], o, IRON, 64)
    torus("gold", 0.498, 0.455, 0.010, GOLD)
    z.lathe("drum", [(R, LOW), (R, HIGH)], o, (1, 1, 1), 72)
    # The lathe's texture runs up the profile; rewrap it as one picture.
    uv = z.parts["drum"][2]
    pos = z.parts["drum"][0]
    for i in range(len(uv)):
        uv[i] = (1 - (i // 2) / 72, 1 - (pos[i][1] - LOW) / (HIGH - LOW))
    # Crown: necking, dentils, a wide cornice and a ribbed dome.
    torus("gold", 0.492, HIGH - 0.004, 0.010, GOLD)
    z.lathe("iron", [(0.492, HIGH), (0.492, 2.50), (0.515, 2.515), (0.515, 2.585), (0.54, 2.60), (0.60, 2.63), (0.625, 2.65), (0.63, 2.69), (0.605, 2.70), (0.56, 2.715), (0.53, 2.72)], o, IRON, 64)
    for k in range(40):
        a = math.tau * k / 40
        z.box("iron", (math.sin(a) * 0.533, 2.557, -math.cos(a) * 0.533), (0.045, 0.05, 0.05), shade(IRON, 1.12), kit.rot(-a))
    for k in range(20):
        a = math.tau * (k + 0.5) / 20
        z.lathe("gold", [(0.022, 0), (0.030, 0.012), (0.018, 0.05), (0, 0.075)], (math.sin(a) * 0.598, 2.695, -math.cos(a) * 0.598), GOLD, 8)
    dome = [(0.53 * math.cos(t) ** 0.8, 2.72 + 0.30 * math.sin(t), min(1, 3 * math.cos(t)) if t else 0) for t in (math.pi / 2 * i / 12 for i in range(12))]
    ribs(z, dome, 16, 0.030)
    z.lathe("iron", [(0.125, 3.00), (0.13, 3.02), (0.09, 3.04), (0.045, 3.06), (0.035, 3.09)], o, IRON, 28)
    z.lathe("gold", [(0.035, 3.085), (0.06, 3.11), (0.066, 3.14), (0.05, 3.175), (0.022, 3.20), (0.012, 3.26), (0, 3.31)], o, GOLD, 24)
    # Posters: five above, four larger ones below, none quite straight.
    upper = [2, 1, 3, 0, 5]  # queue, air, signs, exit, ducks
    lower = [7, 8, 4, 6]
    face = 1.696181  # the queue poster keeps looking where it did
    for k, i in enumerate(upper):
        lifts = {(c, t): rng.uniform(0.02, 0.05) for c in (0, 1) for t in (0, 1) if rng.random() < 0.45}
        poster(z, i, face + math.tau * k / 5, 1.965 + rng.uniform(-0.03, 0.03), 0.535, rng.uniform(-0.03, 0.03), lifts)
    for k, i in enumerate(lower):
        lifts = {(c, 1): rng.uniform(0.02, 0.055) for c in (0, 1) if rng.random() < 0.6}
        poster(z, i, face + 0.5 + math.tau * k / 4, 1.035 + rng.uniform(-0.03, 0.03), 0.60, rng.uniform(-0.03, 0.03), lifts)


def main():
    FACES.update(zip(("sans", "serif", "slab", "script"), sys.argv[1:5]))
    arts = [f() for f in (exit_sale, free_air, queue, no_signs, lost_camo, ducks, quiet_drums, bread, meeting)]
    arts = [worn(a, 40 + 7 * i) for i, a in enumerate(arts)]
    atlas = Image.new("RGB", (W * 3, H * 3))
    for i, a in enumerate(arts):
        atlas.paste(a, (i % 3 * W, i // 3 * H))
    build()
    kit.write({"posters": kit.jpeg(atlas, 90), "drum": kit.jpeg(drum_paper(arts), 86)}, "scripts/make-embassy-advert-column.py")
    if "--preview" in sys.argv:
        atlas.save(sys.argv[sys.argv.index("--preview") + 1])


if __name__ == "__main__":
    main()
