#!/usr/bin/env python3
"""Paints the cover of "Recon", the made-up novel in the Embassy's bookstore.

    python3 scripts/recon_cover.py SANS.ttf OUT.png

make-embassy-bookstore.py imports `cover`. A forest at sunrise with a soldier
seen from behind, drawn from shapes: every part is a mask, puffed up into a
relief and lit by the low sun on the left.
"""

import math
import random
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

W, H, S = 800, 1200, 2  # drawn at twice the size
SUN = (285, 470)


def noise(w, h, cell, seed):
    g = np.random.default_rng(seed).random((h // cell + 3, w // cell + 3))
    im = Image.fromarray((g * 255).astype("u1")).resize(((w // cell + 3) * cell, (h // cell + 3) * cell), Image.BICUBIC)
    return np.asarray(im, float)[:h, :w] / 255


def fractal(w, h, cell, seed):
    return sum(noise(w, h, max(2, cell >> i), seed + i) * 0.5 ** (i + 1) for i in range(4)) / 0.9375


def curve(pts, n=10):
    """A smooth closed outline through the points."""
    p, out = np.array(pts, float), []
    for i in range(len(p)):
        a, b, c, d = p[i - 1], p[i], p[(i + 1) % len(p)], p[(i + 2) % len(p)]
        for t in np.arange(n) / n:
            out.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t ** 3))
    return out


def mask(pts, smooth=True, soft=0.8):
    im = Image.new("L", (W * S, H * S))
    ImageDraw.Draw(im).polygon([(x * S, y * S) for x, y in (curve(pts) if smooth else pts)], fill=255)
    return np.asarray(im.filter(ImageFilter.GaussianBlur(soft * S)), float) / 255


def blur(a, r):
    return np.asarray(Image.fromarray((np.clip(a, 0, 1) * 255).astype("u1")).filter(ImageFilter.GaussianBlur(r * S)), float) / 255


class Painting:
    def __init__(self):
        self.a = np.zeros((H * S, W * S, 3))
        # Long soft folds that hang across the cloth, with a little crumple.
        yy, xx = np.mgrid[0:H * S, 0:W * S] / S
        warp = fractal(W * S, H * S, 180, 5)
        self.cloth = 0.5 + 0.36 * np.sin((yy * 0.8 + xx * 0.35) / 17 + warp * 15) * noise(W * S, H * S, 150, 6) + 0.10 * (fractal(W * S, H * S, 32, 7) - 0.5)
        self.weave = noise(W * S, H * S, 3, 9)

    def lay(self, m, col):
        m = m[..., None] if m.ndim == 2 else m
        self.a = self.a * (1 - m) + np.asarray(col, float) * m

    def part(self, m, col, puff=22, rough=0.25, rim=1.0, shine=0.0, shadow=0.5):
        """Lays a lit, rounded part, with a soft shadow on what is under it."""
        if shadow:
            under = np.zeros_like(m)
            under[6 * S:, 7 * S:] = blur(m, 9)[:-6 * S, :-7 * S]
            self.a *= 1 - shadow * under[..., None] * (1 - m[..., None])
        inside = blur(m, puff) * 0.6 + blur(m, puff / 3) * 0.4
        relief = inside * puff * 2.2 + (self.cloth - 0.5) * 26 * rough
        gy, gx = np.gradient(relief)
        n = np.sqrt(gx * gx + gy * gy + 0.22)
        nx, ny, nz = -gx / n, -gy / n, 0.47 / n
        sun = np.clip(-0.86 * nx - 0.42 * ny + 0.14 * nz, 0, 1)
        sky = np.clip(0.5 - 0.6 * ny, 0, 1)
        col = np.asarray(col, float) * (0.86 + 0.28 * self.weave[..., None])
        lit = col * (0.34 + 0.55 * sky[..., None] * np.array([0.92, 1.0, 1.04])) * 0.86
        lit = lit + (col * 1.5 + 0.10) * np.array([1.0, 0.66, 0.34]) * (sun ** 1.8)[..., None] * rim * 1.25
        if shine:
            lit = lit + shine * (sun ** 9)[..., None] * np.array([1.0, 0.8, 0.56])
        self.lay(m, np.clip(lit, 0, 1))

    def line(self, pts, width, col, **kw):
        im = Image.new("L", (W * S, H * S))
        ImageDraw.Draw(im).line([(x * S, y * S) for x, y in pts], fill=255, width=int(width * S), joint="curve")
        self.part(np.asarray(im.filter(ImageFilter.GaussianBlur(0.7 * S)), float) / 255, col, **{"puff": width / 2.4, "rough": 0.05, "shadow": 0.35, **kw})


def fir(d, r, x, foot, h, fill):
    """A spruce outline: drooping boughs, ragged at the tips."""
    s = S
    d.line([(x * s, foot * s), (x * s, (foot - h) * s)], fill=fill, width=max(2, int(h * 0.018 * s)))
    y = foot - h
    while y < foot - h * 0.06:
        t = (y - foot + h) / h
        reach = h * (0.02 + 0.21 * max(0, t) ** 0.85)
        for side in (-1, 1):
            q = reach * r.uniform(0.6, 1.12)
            drop = q * r.uniform(0.30, 0.55)
            tip = (x + side * q, y + drop)
            d.polygon([(x * s, (y - h * 0.012) * s), (tip[0] * s, tip[1] * s), ((x + side * q * 0.55) * s, (y + drop * 0.95 + h * 0.018) * s), (x * s, (y + h * 0.035) * s)], fill=fill)
            for k in range(3):
                u = r.uniform(0.35, 0.95)
                bx, by = x + side * q * u, y + drop * u
                d.line([(bx * s, by * s), ((bx + side * h * 0.012) * s, (by + h * r.uniform(0.02, 0.04)) * s)], fill=fill, width=max(1, int(h * 0.006 * s)))
        y += h * r.uniform(0.022, 0.036)


def background(p, r):
    yy, xx = np.mgrid[0:H * S, 0:W * S] / S
    t = np.clip(yy / 760, 0, 1)[..., None]
    sky = np.array([0.30, 0.31, 0.32]) * (1 - t) + np.array([0.74, 0.50, 0.30]) * t
    far = np.hypot(xx - SUN[0], (yy - SUN[1]) * 1.15)
    glow = np.exp(-far / 150)[..., None]
    p.a = sky + glow * np.array([0.62, 0.36, 0.13]) + (fractal(W * S, H * S, 256, 40)[..., None] - 0.5) * 0.14
    p.lay(np.clip((29 - far) * 1.2, 0, 1), (1.0, 0.93, 0.74))

    def layer(draw, col, mist=0.0, soft=0.0):
        im = Image.new("L", (W * S, H * S))
        draw(ImageDraw.Draw(im))
        m = np.asarray(im.filter(ImageFilter.GaussianBlur(max(0.6, soft) * S)), float) / 255
        near_sun = np.exp(-far / 170)[..., None]
        c = np.asarray(col) * (1 - near_sun * 0.55) + np.array([0.95, 0.58, 0.27]) * near_sun * 0.55
        p.lay(m, c)
        if mist:
            fog = np.clip((yy - 560) / 260, 0, 1) * np.clip((960 - yy) / 200, 0, 1) * (0.55 + 0.75 * fractal(W * S, H * S, 200, r.randrange(999)))
            p.lay(np.clip(fog * mist, 0, 1), np.array([0.60, 0.46, 0.33]) * (1 - near_sun * 0.6) + np.array([1.0, 0.68, 0.36]) * near_sun * 0.6)

    ridge = lambda base, rise, seed: [(x, base - rise * max(0, x / W) ** 1.3 - 16 * math.sin(x / 61 + seed) - 9 * math.sin(x / 23 + seed * 2)) for x in range(-20, W + 21, 8)]

    def hill(base, rise, seed, size, step):
        def draw(d):
            top = ridge(base, rise, seed)
            d.polygon([(x * S, y * S) for x, y in top + [(W + 20, H), (-20, H)]], fill=255)
            for x, y in top[:: step]:
                fir(d, r, x + r.uniform(-4, 4), y + 10, size * r.uniform(0.6, 1.25), 255)
        return draw

    layer(hill(560, 190, 1, 46, 1), (0.52, 0.42, 0.34), 0.35, 1.6)
    layer(hill(640, 150, 4, 100, 3), (0.36, 0.31, 0.26), 0.5, 1.1)
    layer(lambda d: [fir(d, r, x, 810 + r.uniform(-8, 18), h, 255) for x, h in ((-10, 420), (62, 300), (150, 365), (215, 230), (372, 250), (430, 350), (520, 420), (618, 380), (712, 470), (790, 400))], (0.19, 0.18, 0.155), 0.62, 0.6)
    # Sun shafts fan out through the mist.
    ang = np.arctan2(yy - SUN[1], xx - SUN[0])
    shafts = np.zeros_like(ang)
    for k in range(17):
        a, w = r.uniform(0.05, math.pi - 0.05), r.uniform(0.012, 0.05)
        shafts += np.exp(-((ang - a) / w) ** 2) * r.uniform(0.35, 1.0)
    shafts *= np.exp(-far / 330) * np.clip((far - 34) / 60, 0, 1)
    p.a += np.clip(shafts, 0, 1.3)[..., None] * np.array([0.40, 0.25, 0.10])
    # Meadow, lit along the grass tops.
    ground = np.clip((yy - 800 - 10 * np.sin(xx / 70)) / 26, 0, 1)
    p.lay(ground * 0.97, (0.11, 0.105, 0.07))
    im = Image.new("RGB", (W * S, H * S))
    g = Image.new("L", (W * S, H * S))
    di, dg = ImageDraw.Draw(im), ImageDraw.Draw(g)
    for k in range(9000):
        y = 806 + (H - 806) * (k / 9000) ** 0.9
        z = (y - 790) / (H - 790)
        x, h = r.uniform(-10, W + 10), (9 + 60 * z) * r.uniform(0.5, 1.3)
        lit = math.exp(-abs(x - SUN[0]) / 210) * (1 - z) ** 1.1 * r.uniform(0.3, 1.25)
        c = tuple(int(255 * min(1, v)) for v in (0.07 + 0.86 * lit, 0.075 + 0.50 * lit, 0.045 + 0.17 * lit))
        line = [(x * S, y * S), ((x + h * r.uniform(-0.15, 0.15)) * S, (y - h * 0.6) * S), ((x + h * r.uniform(-0.45, 0.45)) * S, (y - h) * S)]
        wd = max(1, int((0.8 + 1.7 * z) * S))
        di.line(line, fill=c, width=wd)
        dg.line(line, fill=235, width=wd)
    p.lay(np.asarray(g, float) / 255, np.asarray(im, float) / 255)
    # A second soldier, far off in the mist.
    fig = [(240, 829), (243, 800), (238, 782), (240, 764), (247, 757), (246, 749), (251, 743), (258, 745), (260, 752), (257, 758), (266, 764), (292, 762), (292, 766), (270, 772), (264, 783), (263, 800), (267, 829), (259, 829), (254, 803), (249, 829)]
    p.lay(mask(fig, False, 0.6) * 0.86, (0.15, 0.12, 0.09))
    grass = p.a.copy(), np.asarray(g, float) / 255
    # Great trunks and boughs close by on the left.
    for x, w, seed in ((38, 92, 1), (168, 44, 2)):
        m = mask([(x - w * .5, -20), (x + w * .42, -20), (x + w * .5, 700), (x + w * .72, 905), (x - w * .75, 905), (x - w * .55, 700)], False)
        p.part(m, (0.10, 0.085, 0.065), puff=w / 4, rough=0.35, rim=0.0, shadow=0)
        edge = np.clip(m - np.roll(m, -int(5 * S), 1), 0, 1) * np.exp(-np.abs(yy - 500) / 260)
        p.lay(edge * 0.75, (0.86, 0.47, 0.20))

    foot = np.clip((yy - 868 - 22 * noise(W * S, H * S, 14, 77)) / 16, 0, 1)
    p.lay(foot * np.clip(0.55 + grass[1] * 0.45, 0, 1), grass[0] * 0.8)

    def boughs(d):
        for x, y, q in ((60, 250, 230), (50, 330, 170), (60, 395, 250), (170, 300, 190), (165, 455, 120), (50, 520, 165), (30, 610, 130)):
            for k in range(46):
                u = k / 46
                bx, by = x + q * u, y + q * 0.30 * u ** 1.5
                ln = (1 - u * 0.75) * q * 0.17
                for _ in range(3):
                    d.line([(bx * S, by * S), ((bx + ln * r.uniform(0.1, 0.8)) * S, (by + ln * r.uniform(0.1, 0.9)) * S)], fill=255, width=int(2.2 * S))
    layer(boughs, (0.055, 0.055, 0.045))


def soldier(p):
    green, dark, web, metal = (0.27, 0.27, 0.19), (0.085, 0.085, 0.075), (0.22, 0.215, 0.15), (0.075, 0.078, 0.08)
    # The rifle, held low across the body: `at` runs along it from the muzzle.
    m0, d = np.array([62.0, 1108.0]), np.array([0.945, -0.326])
    up = np.array([d[1], -d[0]])
    at = lambda s, h: tuple(m0 + d * s + up * h)
    bar = lambda a, b, lo, hi, col=metal, **kw: p.part(mask([at(a, lo), at(b, lo), at(b, hi), at(a, hi)], False), col, **{"puff": 6, "rough": 0.04, "shine": 0.5, "shadow": 0.3, **kw})
    # Body and pack.
    p.part(mask([(452, 760), (560, 700), (690, 690), (830, 740), (840, 1230), (400, 1230), (408, 1000)]), green, puff=40, rough=0.9)
    bar(0, 132, -14, 14)
    bar(126, 170, -7, 7)
    bar(160, 392, -20, 19)
    for k in range(9):
        bar(174 + k * 23, 188 + k * 23, -6, 5, (0.02, 0.02, 0.02), puff=2, shine=0, shadow=0)
    for k in range(22):
        bar(164 + k * 13, 171 + k * 13, 19, 25, puff=2, shadow=0)
    bar(384, 540, -34, 22)
    p.part(mask([at(408, -30), at(452, -30), at(440, -120), at(392, -112)]), metal, puff=7, rough=0.05, shine=0.4)
    # Optic on its mount.
    bar(330, 392, 24, 40)
    bar(292, 424, 38, 70, puff=9)
    bar(284, 312, 33, 75, puff=9)
    bar(404, 430, 34, 74, puff=9)
    bar(345, 370, 66, 84, puff=6)
    bar(186, 208, 24, 48)
    # Pack behind the shoulder.
    p.part(mask([(664, 800), (720, 756), (830, 752), (840, 1230), (668, 1230), (650, 1000)]), (0.20, 0.195, 0.135), puff=26, rough=0.5)
    for k in range(6):
        y = 850 + k * 62
        p.line([(668, y + 6), (820, y - 6)], 21, web)
        for x in (702, 748, 794):
            p.line([(x, y - 9), (x, y + 13)], 3, dark, rim=0.3, shadow=0)
    # Sleeve, elbow and forearm to the glove on the handguard.
    p.part(mask([(462, 775), (540, 742), (618, 800), (634, 930), (596, 1068), (520, 1162), (420, 1176), (376, 1120), (398, 960), (424, 850)]), green, puff=34, rough=1.1)
    p.part(mask([(536, 1086), (492, 1186), (384, 1202), (300, 1150), (276, 1096), (318, 1064), (400, 1082), (468, 1062)]), green, puff=24, rough=1.0)
    p.part(mask([(316, 1062), (298, 1140), (252, 1126), (222, 1086), (214, 1046), (240, 1022), (282, 1024)]), (0.16, 0.145, 0.105), puff=15, rough=0.4)
    for k in range(4):
        x, y = 222 + k * 21, 1032 - k * 6
        p.part(mask([(x, y - 16), (x + 15, y - 19), (x + 21, y + 22), (x + 12, y + 42), (x - 1, y + 30)]), (0.17, 0.155, 0.11), puff=6, rough=0.2, shadow=0.4)
    p.line([(309, 1058), (293, 1140)], 13, dark, rim=0.6)
    # Patch and pocket seam on the arm.
    p.part(mask([(438, 938), (542, 912), (566, 1010), (552, 1050), (446, 1062), (424, 1010)], False, 1.6), (0.215, 0.21, 0.145), puff=7, rough=0.5)
    p.part(mask([(432, 926), (546, 898), (552, 932), (434, 962)], False, 1.6), (0.25, 0.245, 0.17), puff=6, rough=0.4)
    # Hood, neck and shoulder strap.
    p.part(mask([(470, 540), (560, 500), (700, 560), (700, 690), (684, 750), (600, 770), (486, 750)]), (0.07, 0.066, 0.056), puff=20, rough=0.5, rim=0.7)
    p.part(mask([(446, 758), (500, 716), (600, 706), (690, 660), (742, 690), (760, 760), (650, 806), (520, 818)]), (0.25, 0.25, 0.175), puff=20, rough=1.2)
    p.part(mask([(500, 742), (600, 730), (716, 700), (735, 738), (620, 782), (512, 786)]), (0.21, 0.21, 0.145), puff=12, rough=1.0)
    p.part(mask([(612, 778), (694, 744), (716, 800), (680, 900), (664, 1060), (606, 1070), (614, 920), (634, 840)]), web, puff=13, rough=0.3)
    for y in (850, 905, 960):
        p.line([(622, y + 6), (690, y - 12)], 15, (0.17, 0.165, 0.115))
    p.line([(612, 1010), (668, 1002), (664, 1046), (608, 1052), (612, 1010)], 8, metal, shine=0.6)
    # Face covering and cheek, turned to the left.
    p.part(mask([(424, 560), (500, 540), (560, 640), (520, 722), (462, 716), (436, 672), (428, 620)]), (0.10, 0.09, 0.07), puff=20, rough=0.5)
    # Helmet.
    p.part(mask([(404, 566), (398, 500), (420, 430), (474, 374), (556, 346), (640, 358), (704, 404), (738, 476), (742, 556), (722, 600), (676, 604), (628, 574), (572, 528), (500, 524), (458, 560)]), (0.30, 0.29, 0.205), puff=46, rough=0.5, shine=0.12)
    p.line([(404, 562), (458, 556), (500, 521), (572, 525), (628, 571), (676, 601), (722, 597)], 9, dark)
    p.part(mask([(560, 366), (640, 376), (690, 420), (660, 446), (574, 420)]), (0.235, 0.23, 0.155), puff=6, rough=0.7, shadow=0.35)
    p.part(mask([(438, 452), (478, 402), (520, 384), (526, 414), (478, 448), (456, 484)]), (0.235, 0.23, 0.155), puff=6, rough=0.7, shadow=0.35)
    # Side rail, front mount, ear cup and boom.
    p.line([(438, 520), (470, 482), (540, 466), (610, 480), (662, 532)], 25, (0.12, 0.12, 0.10), shine=0.3)
    for x, y in ((472, 484), (506, 473), (540, 467), (575, 472), (609, 482), (636, 505)):
        p.line([(x - 5, y), (x + 5, y)], 9, (0.02, 0.02, 0.02), rim=0.1, shadow=0)
    p.part(mask([(386, 470), (412, 462), (420, 520), (408, 548), (384, 536)], False, 1.4), metal, puff=7, rough=0.05, shine=0.5)
    p.part(mask([(482, 556), (520, 538), (566, 550), (584, 600), (572, 660), (530, 684), (490, 664), (474, 610)]), (0.15, 0.148, 0.115), puff=16, rough=0.15, shine=0.35)
    p.part(mask([(502, 578), (530, 566), (558, 580), (564, 620), (546, 652), (516, 654), (498, 624)]), (0.115, 0.113, 0.09), puff=8, rough=0.1, shine=0.3, shadow=0.2)
    p.line([(600, 566), (596, 640), (560, 706), (520, 734)], 9, (0.13, 0.125, 0.09))
    p.line([(492, 652), (462, 690), (438, 694)], 5, dark, shine=0.4)
    p.part(mask([(424, 684), (444, 682), (446, 702), (426, 704)]), dark, puff=5, rough=0, shine=0.4)


def cover(font):
    p, r = Painting(), random.Random(2031)
    background(p, r)
    soldier(p)
    yy, xx = np.mgrid[0:H * S, 0:W * S] / S
    p.a *= (1 - 0.40 * np.clip((230 - yy) / 230, 0, 1) - 0.32 * np.clip((yy - 1080) / 160, 0, 1))[..., None]
    p.a += (np.random.default_rng(3).random(p.a.shape[:2])[..., None] - 0.5) * 0.035
    im = Image.fromarray((np.clip(p.a * 1.28, 0, 1) ** 0.78 * 255).astype("u1")).resize((W, H), Image.LANCZOS)
    d = ImageDraw.Draw(im)

    def face(size, weight):
        f = ImageFont.truetype(font, size)
        try:
            axes = f.get_variation_axes()
            f.set_variation_by_axes([weight if a["maximum"] > 100 else a["maximum"] for a in axes])
        except OSError:
            pass
        return f

    size = 260
    while d.textlength("RECON", face(size, 800)) > W - 96:
        size -= 2
    d.text((W / 2, 172), "RECON", font=face(size, 800), fill=(246, 238, 218), anchor="mm")
    return im


if __name__ == "__main__":
    cover(sys.argv[1]).save(sys.argv[2])
