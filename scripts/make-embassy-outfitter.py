#!/usr/bin/env python3
"""Fits out Ghillie & Grill, the outdoor store: assets/embassy-outfitter.glb.

    python3 scripts/make-embassy-outfitter.py SANS.ttf SLAB.ttf SCRIPT.ttf [--solids FILE]

Needs numpy and pillow; run it from the repository root. The bundled shop used
Inter, Alfa Slab One and Lobster (all SIL Open Font License). It shares the
mesh and glTF helpers of make-embassy-bakery.py. Coordinates are metres with
the shop front at z 9, as the map has them; the model stands at (-27, 0, 17).
Everything on show is drawn here. `--solids` writes the collision boxes.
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
V, Y, Zone, shade, rot, rect, solid, ball, Item = kit.V, kit.Y, kit.Zone, kit.shade, kit.rot, kit.rect, kit.solid, bk.ball, bk.Item
kit.OUT = HERE.parent / "assets" / "embassy-outfitter.glb"
AT = V(-27, 0, 17)
rng = random.Random(1887)
kit.MATERIALS = {
    "floor": ("floor", 0, 0.5, None), "wood": ("wood", 0, 0.7, None), "slat": ("slat", 0, 0.6, None), "brick": ("brick", 0, 0.9, None),
    "print": ("print", 0, 0.6, None), "cloth": (None, 0, 0.88, None), "shell": (None, 0, 0.55, None), "plain": (None, 0, 0.75, None),
    "paint": (None, 0.1, 0.42, None), "steel": (None, 0.75, 0.35, None), "enamel": (None, 0.1, 0.18, None), "leather": (None, 0, 0.55, None),
    "turf": (None, 0, 0.95, None), "leaf": (None, 0, 0.9, None), "glow": (None, 0, 0.5, (1.0, 0.86, 0.62)),
}
X0, X1, Z0, Z1, CEIL, FLOOR = -31.8, -22.2, 9.2, 24.8, 3.34, 0.014
BLACK, STEEL, CREAM = (0.05, 0.05, 0.052), (0.70, 0.71, 0.72), (0.94, 0.91, 0.84)
PINE, OLD, HONEY = (0.92, 0.80, 0.62), (0.44, 0.33, 0.25), (0.86, 0.64, 0.42)
LIME, GREY, ORANGE = (0.45, 0.68, 0.12), (0.52, 0.54, 0.54), (0.91, 0.28, 0.08)
HUES = [(0.10, 0.17, 0.28), (0.86, 0.66, 0.08), (0.17, 0.42, 0.50), (0.72, 0.20, 0.12), (0.33, 0.38, 0.22), (0.80, 0.74, 0.62), (0.12, 0.12, 0.13), (0.88, 0.45, 0.33), (0.36, 0.22, 0.13), (0.42, 0.52, 0.62)]
FULL = [(0, 0)] * 4


def quat(M):
    """The quaternion x, y, z, w of a rotation matrix."""
    w = math.sqrt(max(0, 1 + M[0, 0] + M[1, 1] + M[2, 2])) / 2
    x = math.copysign(math.sqrt(max(0, 1 + M[0, 0] - M[1, 1] - M[2, 2])) / 2, M[2, 1] - M[1, 2])
    y = math.copysign(math.sqrt(max(0, 1 - M[0, 0] + M[1, 1] - M[2, 2])) / 2, M[0, 2] - M[2, 0])
    z = math.copysign(math.sqrt(max(0, 1 - M[0, 0] - M[1, 1] + M[2, 2])) / 2, M[1, 0] - M[0, 1])
    return [round(float(v), 6) for v in (x, y, z, w)]


def plate(centre, size, M, name="partition"):
    kit.solids.append({"pos": [round(float(v), 4) for v in centre], "size": [round(float(v), 4) for v in size], "rot": quat(M), "name": name})


# ---------------------------------------------------------------- pictures
def slatwall():
    """Slotted board: honey timber with a groove every 8 cm, 64 cm square."""
    n = 512
    img = np.asarray(kit.oak(n, 31).rotate(90), float) / 255
    y = np.arange(n) % 64
    k = np.where(y < 7, 0.22, np.where(y < 9, 1.16, np.where(y > 61, 0.80, 1.0)))
    return Image.fromarray((np.clip(img * k[:, None, None], 0, 1) * 255).astype(np.uint8))


def bricks():
    """Old brick under cream paint, 1.76 m by 1.2 m."""
    w, h = 1024, 704
    r = np.random.default_rng(8)
    img = np.zeros((h, w))
    rough = kit.noise(w, h, 128, 88, 1) * 0.5 + kit.noise(w, h, 40, 28, 2) * 0.5
    for row in range(16):
        for col in range(9):
            x = int((col - (row % 2) / 2) * 128)
            t = 0.83 + 0.10 * r.random()
            y0, y1 = row * 44 + 3, row * 44 + 41
            for a in range(max(0, x + 3), min(w, x + 125)):
                img[y0:y1, a] = t
    edge = np.roll(img, 2, 0) - np.roll(img, -2, 0) + 0.7 * (np.roll(img, 2, 1) - np.roll(img, -2, 1))
    out = np.where(img > 0, img, 0.66) - 0.16 * np.clip(edge, -1, 1) + 0.16 * (rough - 0.5)
    rgb = out[..., None] * np.array([1.0, 0.955, 0.86])
    worn = kit.noise(w, h, 24, 18, 5) * 0.7 + kit.noise(w, h, 90, 60, 6) * 0.3
    rgb = np.where((worn > 0.80)[..., None] & (img > 0)[..., None], np.array([0.60, 0.36, 0.27]) * (0.8 + 0.4 * rough)[..., None], rgb)
    return Image.fromarray((np.clip(rgb, 0, 1) * 255).astype(np.uint8))


GOODS = [("TRAIL STOVE", "Boils in 3 minutes", (190, 52, 34)), ("HEAD LAMP 400", "See. Be seen.", (32, 40, 48)), ("SUMMIT SOCKS", "Two pairs", (62, 108, 78)), ("FIRE STARTER", "48 cubes", (222, 120, 30)),
         ("WATER FILTER", "Drink the lake", (40, 110, 160)), ("COOK SET", "Pot, pan, lid", (92, 96, 98)), ("FIRST AID", "For heroes", (206, 40, 44)), ("RAIN PONCHO", "One size fits all", (214, 172, 38))]
SIGNS = ["FOOTWEAR", "PACKS & BAGS", "JACKETS", "CAMP KITCHEN", "GRILLS", "PAY HERE", "BASE CAMP 2 KM", "SNACKS", "BEARS (MAYBE)", "LOST & FOUND"]


def prints(sans, slab, script):
    """1024 wide, 1536 tall: goods, signs, two posters, the wall sign."""
    img = Image.new("RGB", (1024, 1536), (66, 46, 32))
    d = ImageDraw.Draw(img)
    f = lambda p, s: ImageFont.truetype(p, s)

    def fit(t, p, s, room):
        while f(p, s).getlength(t) > room:
            s -= 1
        return f(p, s)

    for i, (a, b, c) in enumerate(GOODS):
        x, y = i % 4 * 256, i // 4 * 256
        d.rectangle((x, y, x + 255, y + 255), fill=c)
        d.rectangle((x, y + 176, x + 255, y + 255), fill=(246, 242, 232))
        d.polygon([(x, y + 176), (x + 62, y + 96), (x + 108, y + 142), (x + 168, y + 62), (x + 255, y + 176)], fill=tuple(int(v * 0.62) for v in c))
        d.polygon([(x + 146, y + 91), (x + 168, y + 62), (x + 192, y + 95), (x + 172, y + 88)], fill=(246, 242, 232))
        d.text((x + 128, y + 30), a, font=fit(a, slab, 36, 226), fill=(250, 246, 236), anchor="mm")
        d.text((x + 128, y + 202), b, font=fit(b, sans, 26, 226), fill=(40, 40, 40), anchor="mm")
        d.text((x + 128, y + 236), "FIELD TESTED", font=f(sans, 16), fill=c, anchor="mm")
    grain = np.asarray(kit.oak(512, 77).rotate(90).resize((512, 64)), float)
    for i, t in enumerate(SIGNS):
        x, y = i % 2 * 512, 512 + i // 2 * 64
        img.paste(Image.fromarray((np.roll(grain, i * 90, 1) * np.array([0.62, 0.50, 0.40])).astype(np.uint8)), (x, y))
        d.text((x + 256, y + 33), t, font=fit(t, slab, 42, 430), fill=(248, 238, 214), anchor="mm")
    y = 832  # the wall sign
    img.paste(Image.fromarray((np.asarray(kit.oak(1024, 78).rotate(90).resize((1024, 192)), float) * np.array([0.42, 0.33, 0.27])).astype(np.uint8)), (0, y))
    d.text((330, y + 80), "GHILLIE", font=fit("GHILLIE", slab, 130, 500), fill=(120, 158, 72), anchor="mm")
    d.text((610, y + 84), "&", font=f(script, 120), fill=(236, 190, 80), anchor="mm")
    d.text((826, y + 80), "GRILL", font=fit("GRILL", slab, 130, 340), fill=(216, 74, 40), anchor="mm")
    d.text((512, y + 166), "HIDE WELL.  EAT WELL.", font=f(sans, 32), fill=(246, 236, 214), anchor="mm")
    y = 1024  # posters
    for x, sky, lands, t, u in ((0, (238, 186, 108), ((196, 106, 60), (132, 62, 44), (64, 40, 38)), "SLEEP", "under more stars"), (512, (164, 200, 206), ((96, 146, 140), (52, 100, 88), (26, 58, 48)), "WANDER", "they will not see you")):
        d.rectangle((x, y, x + 511, y + 511), fill=sky)
        d.ellipse((x + 320, y + 90, x + 420, y + 190), fill=(252, 240, 206))
        r = random.Random(x)
        for k, c in enumerate(lands):
            base = y + 250 + k * 70
            pts = [(x, y + 511)] + [(x + q * 32, base + r.uniform(-46, 30) * (1 - k * 0.2)) for q in range(17)] + [(x + 511, y + 511)]
            d.polygon([(min(x + 511, a), b) for a, b in pts], fill=c)
        for k in range(9):
            a, h = x + 24 + k * 58 + r.uniform(-10, 10), r.uniform(60, 120)
            for q in range(4):
                d.polygon([(a, y + 500 - h + q * h * 0.2), (a - 10 - q * 6, y + 500 - h + (q + 1.6) * h * 0.24), (a + 10 + q * 6, y + 500 - h + (q + 1.6) * h * 0.24)], fill=(18, 34, 30))
        d.text((x + 256, y + 70), t, font=f(slab, 84), fill=(250, 246, 232), anchor="mm", stroke_width=2, stroke_fill=(40, 34, 30))
        d.text((x + 200, y + 136), u, font=fit(u, script, 46, 300), fill=(40, 34, 30), anchor="mm")
    return img


def goods_uv(i):
    return (i % 4 / 4 + 0.002, i // 4 / 6 + 0.001, i % 4 / 4 + 0.248, i // 4 / 6 + 0.1655)


def sign_uv(i, wide=1.0):
    m = (1 - wide) / 2
    return ((i % 2 + m) / 2, (512 + i // 2 * 64 + 1) / 1536, (i % 2 + 1 - m) / 2, (512 + i // 2 * 64 + 63) / 1536)


WALLSIGN, POSTERS = (0, 834 / 1536, 1, 1022 / 1536), [(0.001, 0.6675, 0.499, 0.999), (0.501, 0.6675, 0.999, 0.999)]


def picture(z, uv, centre, right, up, w, h, mat="print"):
    c, a, b = V(*centre), V(*right) * w / 2, V(*up) * h / 2
    z.quad(mat, [c - a - b, c + a - b, c + a + b, c - a + b], rect(uv), (1, 1, 1), np.cross(V(*right), V(*up)))


# --------------------------------------------------------- things for sale
def garment(z, colour, trim, style, rings=9, sides=11):
    """A jacket on a hanger, 72 cm long; its front faces -z, its collar at y 0."""
    prof = [(0.00, 0.070, 0.055), (-0.035, 0.115, 0.066), (-0.07, 0.205, 0.075), (-0.14, 0.232, 0.092), (-0.26, 0.226, 0.100), (-0.40, 0.222, 0.098), (-0.54, 0.232, 0.102), (-0.66, 0.240, 0.104), (-0.71, 0.236, 0.100)]
    if style == "shirt":
        prof = [(y * 0.92, a * 0.95, b * 0.7) for y, a, b in prof]
    r = random.Random(int(colour[0] * 991 + colour[2] * 77))
    seed = r.random() * 9
    pts, nrm, col = [], [], []
    for i, (y, a, b) in enumerate(prof):
        for k in range(sides):
            t = math.tau * k / sides
            fold = 1 + 0.06 * math.sin(t * 5 + seed + i * 0.5) * min(1, i / 4)
            pts.append(V(math.cos(t) * a, y + (0.02 * math.cos(t) ** 2 if i < 2 else 0), math.sin(t) * b * fold))
            n = V(math.cos(t) / a, 0.5 if i < 3 else 0, math.sin(t) / b)
            nrm.append(n / np.linalg.norm(n))
            yoke = style == "yoke" and i < 4 or style == "band" and i in (4, 5)
            col.append(shade(trim if yoke else colour, 0.90 + 0.12 * math.sin(t * 5 + seed + i * 0.5)))
    tris = []
    for i in range(len(prof) - 1):
        for k in range(sides):
            a, b = i * sides + k, i * sides + (k + 1) % sides
            for t in ((a, b, b + sides), (a, b + sides, a + sides)):
                m = np.cross(pts[t[1]] - pts[t[0]], pts[t[2]] - pts[t[0]])
                tris.append(t if m @ (nrm[t[0]] + nrm[t[1]] + nrm[t[2]]) >= 0 else (t[0], t[2], t[1]))
    mat = "cloth" if style == "shirt" else "shell"
    z.mesh(mat, pts, nrm, [(0, 0)] * len(pts), col, tris)
    end = prof[-1][0]
    z.lathe("plain", [(0, 0), (0.09, 0)], (0, end + 0.03, 0), shade(colour, 0.25), 10)
    long = 0.34 if style == "shirt" else 0.60
    for s in (-1, 1):
        arm = [V(s * 0.185, -0.085, 0), V(s * 0.262, -0.16, 0.0), V(s * 0.292, -0.085 - long * 0.55, -0.012), V(s * 0.285, -0.085 - long, -0.03)]
        z.tube(mat, arm, [0.066, 0.064, 0.056, 0.047], shade(colour, 0.95), 6)
        if style != "shirt":
            z.tube(mat, [arm[-1] + Y * 0.015, arm[-1] - Y * 0.012], 0.049, trim, 6)
    if style == "shirt":
        z.box("cloth", (0, -0.24, -0.077), (0.17, 0.13, 0.004), trim, faces="zxXyY")
    else:
        z.tube("plain", [V(0, -0.02, -0.062), V(0, -0.14, -0.096), V(0, -0.40, -0.103), V(0, end + 0.02, -0.105)], 0.0055, shade(trim, 0.8), 4)
        z.tube(mat, [V(math.cos(a) * 0.082, 0.02, math.sin(a) * 0.066) for a in (math.tau * k / 9 for k in range(10))], 0.026, shade(colour, 0.92), 5, False)
        for s in (-1, 1):
            z.box("plain", (s * 0.12, -0.50, -0.099), (0.10, 0.008, 0.006), shade(trim, 0.7), rot(0, 0, s * 0.5))
        z.box("plain", (0.12, -0.21, -0.094), (0.045, 0.028, 0.004), CREAM)
    z.tube("steel", [V(0, 0.0, 0), V(0, 0.075, 0), V(0.018, 0.10, 0), V(0.0, 0.118, 0), V(-0.018, 0.10, 0)], 0.003, STEEL, 3)


def boot(z, colour, sole, high):
    """A left or right boot, toe to -z, 29 cm long."""
    out = lambda k, y: [V(k * (0.047 + 0.006 * math.sin(3 * t)) * math.sin(t) * (1.0 if math.cos(t) > 0 else 0.86), y, -0.145 * math.cos(t)) for t in (math.tau * i / 12 for i in range(13))]
    a, b = out(1.08, 0.0), out(1.10, 0.030)
    for i in range(12):
        m = a[i] + a[i + 1]
        z.quad("plain", [a[i], a[i + 1], b[i + 1], b[i]], FULL, sole, V(m[0], 0, m[2]))
        z.quad("plain", [V(0, 0.030, 0), b[i], b[i + 1], V(0, 0.0301, 0.0)], FULL, sole, Y)
    rows = [(0.028, 1.00, 0.0, 1.0), (0.060, 1.00, 0.003, 0.97), (0.088, 0.86, 0.022, 0.80), (0.110, 0.78, 0.050, 0.56)]
    rows += [(0.150, 0.80, 0.066, 0.44), (0.190, 0.86, 0.070, 0.44)] if high else [(0.122, 0.78, 0.056, 0.50)]
    pts, nrm = [], []
    for y, kx, dz, kz in rows:
        ring = out(kx, y)[:12]
        pts += [V(p[0], y + (0.012 * math.cos(math.tau * i / 12) if y > 0.09 else 0), p[2] * kz + dz) for i, p in enumerate(ring)]
        for i in range(12):
            t = math.tau * i / 12
            n = V(math.sin(t), 0.45 if y < 0.12 else 0.05, -math.cos(t))
            nrm.append(n / np.linalg.norm(n))
    tris = [t for i in range(len(rows) - 1) for k in range(12) for t in ((i * 12 + k, i * 12 + (k + 1) % 12, i * 12 + 12 + (k + 1) % 12), (i * 12 + k, i * 12 + 12 + (k + 1) % 12, i * 12 + 12 + k))]
    z._closed("leather", pts, nrm, colour, tris)
    y, _, dz, kz = rows[-1]
    z.tube("cloth", [V(math.sin(t) * 0.038, y, -math.cos(t) * 0.145 * kz + dz) for t in (math.tau * i / 8 for i in range(9))], 0.009, shade(colour, 0.6), 6, False)
    for k in range(4 if high else 3):
        h = 0.092 + k * 0.024
        z.tube("cloth", [V(-0.024, h, -0.052 + k * 0.022), V(0, h + 0.008, -0.062 + k * 0.022), V(0.024, h, -0.052 + k * 0.022)], 0.0032, CREAM if colour[0] < 0.5 else BLACK, 4)


def pack(z, colour, trim, big):
    """A rucksack standing on its foot, its front to -z."""
    h = 0.62 if big else 0.42
    z.soft("shell", (0, h * 0.44, 0), (0.30, h * 0.86, 0.19), 0.07, colour, n=4, bend=lambda p: V(p[0] * (1.05 - 0.25 * max(0, p[1] / h)), p[1], p[2]))
    z.soft("shell", (0, h * 0.90, -0.01), (0.27, 0.10, 0.21), 0.045, trim, n=3)
    z.soft("shell", (0, h * 0.30, -0.105), (0.21, h * 0.42, 0.07), 0.03, shade(colour, 0.88), n=3)
    z.tube("plain", [V(-0.09, h * 0.47, -0.139), V(0.09, h * 0.47, -0.139)], 0.004, trim, 4)
    for s in (-1, 1):
        z.soft("shell", (s * 0.165, h * 0.26, 0), (0.06, h * 0.34, 0.12), 0.025, shade(colour, 0.8), n=2)
        z.box("plain", (s * 0.075, h * 0.70, -0.103), (0.018, h * 0.46, 0.006), BLACK, rot(0, 0.10))
        z.box("plain", (s * 0.075, h * 0.62, -0.112), (0.03, 0.022, 0.012), (0.15, 0.15, 0.15))
        z.tube("cloth", [V(s * 0.08, h * 0.86, 0.09), V(s * 0.10, h * 0.72, 0.145), V(s * 0.115, h * 0.36, 0.135), V(s * 0.12, h * 0.12, 0.09)], 0.017, BLACK, 6)
    z.tube("plain", [V(-0.03, h * 0.93, 0.08), V(-0.022, h * 1.02, 0.08), V(0.022, h * 1.02, 0.08), V(0.03, h * 0.93, 0.08)], 0.006, BLACK, 5)
    if big:
        z.tube("cloth", [V(-0.21, 0.02, -0.04), V(0.21, 0.02, -0.04)], 0.062, trim, 12)


def carton(z, i, w, h, d):
    c = tuple(v / 255 * 0.85 for v in GOODS[i][2])
    z.box("plain", (0, h / 2, 0), (w, h, d), c, faces="xXyYZ")
    picture(z, goods_uv(i), (0, h / 2, -d / 2 - 0.0005), (-1, 0, 0), Y, w, h)


def flask(z, colour):
    z.lathe("enamel", [(0, 0), (0.034, 0), (0.037, 0.006), (0.037, 0.175), (0.024, 0.205), (0.024, 0.212)], (0, 0, 0), colour, 10)
    z.lathe("plain", [(0.027, 0.210), (0.027, 0.245), (0.022, 0.250), (0, 0.250)], (0, 0, 0), BLACK, 8)
    z.tube("plain", [V(-0.02, 0.247, 0), V(-0.016, 0.272, 0), V(0.016, 0.272, 0), V(0.02, 0.247, 0)], 0.004, BLACK, 3)


def lantern(z, colour):
    z.lathe("enamel", [(0, 0), (0.07, 0), (0.075, 0.03), (0.05, 0.055), (0.045, 0.06)], (0, 0, 0), colour, 12)
    z.lathe("glow", [(0.040, 0.06), (0.052, 0.11), (0.040, 0.165)], (0, 0, 0), (1, 1, 1), 10)
    z.lathe("enamel", [(0.055, 0.165), (0.062, 0.175), (0.040, 0.200), (0.03, 0.225), (0, 0.23)], (0, 0, 0), colour, 12)
    for k in range(4):
        a = math.tau * k / 4
        z.tube("steel", [V(math.cos(a) * 0.055, 0.05, math.sin(a) * 0.055), V(math.cos(a) * 0.064, 0.11, math.sin(a) * 0.064), V(math.cos(a) * 0.055, 0.17, math.sin(a) * 0.055)], 0.003, STEEL, 3)
    z.tube("steel", [V(math.cos(a) * 0.078, 0.17 + math.sin(a) * 0.115, 0) for a in (math.pi * i / 6 for i in range(7))], 0.003, STEEL, 3)


def mat_roll(z, colour):
    z.tube("cloth", [V(-0.28, 0.075, 0), V(0.28, 0.075, 0)], 0.075, colour, 14)
    for s in (-1, 1):
        z.tube("cloth", [V(s * 0.282, 0.075 + math.sin(a) * a * 0.0042, math.cos(a) * a * 0.0042) for a in (i * 0.55 for i in range(5, 30, 2))], 0.003, shade(colour, 0.5), 3)
        z.tube("plain", [V(s * 0.14, 0.075 + math.sin(a) * 0.077, math.cos(a) * 0.077) for a in (math.tau * i / 10 for i in range(11))], 0.006, BLACK, 3, False)


def stuff_sack(z, colour):
    z.soft("shell", (0, 0.10, 0), (0.36, 0.20, 0.20), 0.09, colour, n=4)
    z.tube("plain", [V(0.17, 0.10, 0), V(0.20, 0.10, 0)], [0.05, 0.03], shade(colour, 0.6), 10)
    for s in (-1, 1):
        z.tube("plain", [V(s * 0.08, 0.10 + math.sin(a) * 0.101, math.cos(a) * 0.101) for a in (math.tau * i / 10 for i in range(11))], 0.006, BLACK, 3, False)


def rope(z, colour):
    for k in range(4):
        z.tube("cloth", [V(math.cos(a) * (0.085 + 0.007 * (k % 2)), -0.15 + math.sin(a) * 0.15, -0.012 - k * 0.012) for a in (math.tau * i / 14 for i in range(15))], 0.0085, shade(colour, 0.9 + 0.08 * (k % 2)), 4, False)
    z.tube("cloth", [V(-0.03, -0.03, -0.035), V(0, -0.055, -0.08), V(0.03, -0.03, -0.035)], 0.016, shade(colour, 0.7), 6)


def pan(z, colour):
    """A skillet hung by its handle, bottom to the wall."""
    M = lambda r, y: V(0, -0.29, 0)
    n = 16
    for r0, y0, r1, y1, c in ((0, 0.0, 0.105, 0.0, 0.7), (0.105, 0.0, 0.130, -0.045, 1.0), (0.130, -0.045, 0.136, -0.045, 1.5)):
        for k in range(n):
            a, b = math.tau * k / n, math.tau * (k + 1) / n
            p = lambda t, r, y: M(0, 0) + V(math.cos(t) * r, math.sin(t) * r, y - 0.005)
            pts = [p(a, r0, y0), p(b, r0, y0), p(b, r1, y1), p(a, r1, y1)]
            if r0 == 0:
                pts[1] = pts[0] + V(1e-5, 0, 0)
            z.quad("paint", pts, FULL, shade(colour, c), V(0, 0, -1))
    z.tube("paint", [V(0, -0.165, -0.04), V(0, -0.02, -0.03)], [0.012, 0.016], BLACK, 8)


def mug(z, colour):
    z.lathe("enamel", [(0, 0), (0.038, 0), (0.040, 0.075), (0.036, 0.075), (0.034, 0.01), (0, 0.01)], (0, 0, 0), colour, 10)
    z.tube("enamel", [V(0.038, 0.06, 0), V(0.064, 0.055, 0), V(0.064, 0.022, 0), V(0.038, 0.016, 0)], 0.005, colour, 4)


def folded(z, colour):
    z.soft("cloth", (0, 0.020, 0), (0.27, 0.040, 0.34), 0.018, colour, n=2)
    z.tube("cloth", [V(-0.06, 0.042, -0.12), V(0, 0.045, -0.085), V(0.06, 0.042, -0.12)], 0.009, shade(colour, 0.8), 5)


def crate(z, w, h, d, back=True):
    """An old fruit crate lying on its side, open to -z."""
    t = 0.016
    tone = lambda: shade(OLD, rng.uniform(0.85, 1.35))
    n = max(2, round(d / 0.11))
    for k in range(n):
        zz = -d / 2 + (k + 0.5) * d / n
        for y in (t / 2, h - t / 2):
            z.box("wood", (0, y, zz), (w, t, d / n - 0.008), tone())
        for s in (-1, 1):
            z.box("wood", (s * (w / 2 - t / 2), h / 2, zz), (t, h - 2 * t, d / n - 0.008), tone(), grain="y")
    if back:
        m = max(2, round(h / 0.12))
        for k in range(m):
            z.box("wood", (0, (k + 0.5) * h / m, d / 2 - 0.006), (w, h / m - 0.008, 0.012), tone(), faces="zZyY")
    for sx in (-1, 1):
        for y in (0.03, h - 0.03):
            z.box("wood", (sx * (w / 2 - 0.035), y, 0), (0.035, 0.028, d - 0.01), tone(), grain="z", faces="xXyYz")


# -------------------------------------------------------------------- room
def room():
    z = Zone("room")
    p = [(X0, Z0 - 0.35), (X1, Z0 - 0.35), (X1, Z1), (X0, Z1)]
    z.quad("floor", [V(a, FLOOR, b) for a, b in p], [(a / 2.0, b / 2.0) for a, b in p], (0.80, 0.56, 0.34), Y)
    z.quad("plain", [V(a, CEIL, b) for a, b in p], FULL, (0.085, 0.085, 0.09), -Y)

    def wall(mat, a, b, y0, y1, out, col, w=1.76, h=1.21):
        run = math.hypot(b[0] - a[0], b[1] - a[1])
        z.quad(mat, [V(a[0], y0, a[1]), V(b[0], y0, b[1]), V(b[0], y1, b[1]), V(a[0], y1, a[1])], [(0, -y0 / h), (run / w, -y0 / h), (run / w, -y1 / h), (0, -y1 / h)], col, out)

    e = 0.012
    white = (1, 1, 1)
    wall("brick", (X0 + e, Z0), (X0 + e, Z1), 0, CEIL, (1, 0, 0), white)
    wall("brick", (X1 - e, Z0), (X1 - e, Z1), 0, CEIL, (-1, 0, 0), white)
    wall("brick", (X0, Z1 - e), (X1, Z1 - e), 0, CEIL, (0, 0, -1), white)
    # Round the door and the two windows of the front.
    f = Z0 + 0.008
    for a, b, y0, y1 in ((X0, -31.15, 0, CEIL), (-30.05, -29.0, 0, CEIL), (-27.0, -23.95, 0, CEIL), (-22.85, X1, 0, CEIL), (-31.15, -30.05, 0, 0.8), (-31.15, -30.05, 2.4, CEIL), (-29.0, -27.0, 2.4, CEIL), (-23.95, -22.85, 0, 0.8), (-23.95, -22.85, 2.4, CEIL)):
        z.quad("brick", [V(a, y0, f), V(b, y0, f), V(b, y1, f), V(a, y1, f)], [(a / 1.76, -y0 / 1.21), (b / 1.76, -y0 / 1.21), (b / 1.76, -y1 / 1.21), (a / 1.76, -y1 / 1.21)], white, V(0, 0, 1))
    s = 0.03
    for a, b in ((9.5, 17.3), (17.5, 24.5)):
        wall("slat", (X0 + s, a), (X0 + s, b), 0.12, 2.36, (1, 0, 0), HONEY, 0.64, 0.64)
        z.box("wood", (X0 + 0.03, 2.385, (a + b) / 2), (0.06, 0.05, b - a), OLD, grain="z")
        z.box("wood", (X0 + 0.02, 0.07, (a + b) / 2), (0.04, 0.12, b - a), OLD, grain="z")
        for q in (a, b):
            z.box("wood", (X0 + 0.03, 1.2, q), (0.06, 2.42, 0.06), OLD, grain="y")
    wall("slat", (X1 - s, 9.5), (X1 - s, 13.0), 0.12, 2.36, (-1, 0, 0), HONEY, 0.64, 0.64)
    z.box("wood", (X1 - 0.03, 2.385, 11.25), (0.06, 0.05, 3.5), OLD, grain="z")
    # Weathered grey boards behind the jackets, and across the back.
    for k in range(43):
        zz = 13.32 + k * 0.17
        z.box("wood", (X1 - 0.022, 1.42, zz), (0.022, 2.84, 0.162), shade((0.42, 0.40, 0.38), rng.uniform(0.8, 1.2)), grain="y", faces="xzZY")
    for k in range(int((X1 - X0) / 0.2)):
        z.box("wood", (X0 + 0.1 + k * 0.2, 1.25, Z1 - 0.025), (0.192, 2.5, 0.022), shade(OLD, rng.uniform(0.75, 1.15)), grain="y", faces="xXzY")
    # Boards hung edge down under a black ceiling, and spots on their tracks.
    for i in range(8):
        x = X0 + 0.75 + i * 1.157
        z.tube("paint", [(x, 3.22, Z0 + 0.3), (x, 3.22, Z1 - 0.3)], 0.012, BLACK, 5)
        zz = Z0 + 0.5 + (i % 2) * 0.42
        while zz < Z1 - 0.6:
            if not (-28.4 < x < -26.0 and 17.4 < zz < 22.6):
                h = rng.choice((0.24, 0.30, 0.36))
                z.box("wood", (x, 3.21 - h / 2, zz), (0.62, h, 0.018), shade((0.86, 0.62, 0.40), rng.uniform(0.8, 1.1)), rot(rng.uniform(-0.05, 0.05)), faces="yxXzZ")
            zz += 0.84
    for x in (-29.95, -26.5, -23.6):
        z.box("paint", (x, 3.10, 16.6), (0.03, 0.03, 13.6), BLACK)
        for k in range(6):
            zz = 10.6 + k * 2.4
            tip = V(0.10 if x < -29 else -0.10 if x > -24 else 0, -0.13, 0.05 * (-1) ** k)
            z.tube("paint", [V(x, 3.08, zz), V(x, 3.04, zz)], 0.008, BLACK, 5)
            z.tube("paint", [V(x, 3.05, zz), V(x, 3.05, zz) + tip], 0.036, BLACK, 12)
            z.tube("glow", [V(x, 3.05, zz) + tip * 0.99, V(x, 3.05, zz) + tip * 1.02], 0.029, (1, 1, 1), 12)


def board(z, text, c, right, w=1.0, h=0.17, wide=1.0):
    c, r = V(*c), V(*right)
    n = np.cross(r, Y)
    size = abs(r) * w + V(0, h, 0) + abs(n) * 0.03
    z.box("wood", c - n * 0.016, size, OLD)
    picture(z, sign_uv(SIGNS.index(text), wide), c + n * 0.0005, r, Y, w - 0.01, h - 0.01)


def shelf(z, x, y, z0, z1, depth, side):
    """A plank on brackets; `side` is 1 on the west wall, -1 on the east."""
    c = x + side * depth / 2
    z.box("wood", (c, y - 0.014, (z0 + z1) / 2), (depth, 0.028, z1 - z0), shade(OLD, 1.1), grain="z")
    for q in (z0 + 0.12, z1 - 0.12):
        z.box("paint", (x + side * depth * 0.4, y - 0.036, q), (depth * 0.8, 0.018, 0.022), BLACK)


# ------------------------------------------------------------------- walls
def west():
    z = Zone("footwear")
    W = -math.pi / 2
    board(z, "FOOTWEAR", (X0 + 0.075, 2.62, 11.2), (0, 0, -1), 1.5, 0.24, 0.72)
    for r, y in enumerate((0.42, 0.86, 1.30, 1.74)):
        for a, b in ((9.75, 11.35), (11.45, 13.05)):
            shelf(z, X0 + 0.04, y, a, b, 0.33, 1)
            for k in range(4):
                zz = a + 0.22 + k * 0.385
                item = BOOTS[(k + r * 3 + (a > 11) * 2) % len(BOOTS)]
                for s in (-1, 1):
                    item.put(z, X0 + 0.21, y, zz + s * 0.062, W + 0.22 + s * 0.05, 1.0)
    for k in range(5):
        STUFF[k % 5].put(z, X0 + 0.20, 2.41, 9.95 + k * 0.62, W + math.pi / 2, 0.9)
    solid((X0, 0.30, 9.72), (X0 + 0.38, 1.95, 13.08))

    z = Zone("packs")
    board(z, "PACKS & BAGS", (X0 + 0.075, 2.62, 15.4), (0, 0, -1), 1.7, 0.24, 0.84)
    for k in range(7):
        zz = 13.55 + k * 0.56
        PACKS[k % 6].put(z, X0 + 0.20, 1.42, zz, W, 1.0)
        z.tube("steel", [(X0 + 0.03, 1.98, zz), (X0 + 0.20, 1.98, zz), (X0 + 0.21, 2.01, zz)], 0.005, STEEL, 5)
    for k in range(6):
        PACKS[(k * 5 + 2) % 6].put(z, X0 + 0.18, 0.72, 13.75 + k * 0.62, W, 0.82)
    shelf(z, X0 + 0.04, 0.72, 13.4, 17.1, 0.33, 1)
    shelf(z, X0 + 0.04, 2.40, 13.4, 17.2, 0.36, 1)
    for k in range(6):
        (STUFF if k % 3 else ROLLS)[k % 3].put(z, X0 + 0.22, 2.40, 13.75 + k * 0.62, W, 0.95)
    solid((X0, 0.55, 13.4), (X0 + 0.38, 2.6, 17.2))

    z = Zone("camp kitchen")
    board(z, "CAMP KITCHEN", (X0 + 0.075, 2.62, 20.9), (0, 0, -1), 1.7, 0.24, 0.84)
    for r, y in enumerate((0.36, 0.80, 1.24, 1.68)):
        for b, (a, e) in enumerate(((17.7, 19.9), (20.0, 22.2), (22.3, 24.4))):
            shelf(z, X0 + 0.04, y, a, e, 0.35, 1)
            zz, kind = a + 0.16, (r + b * 2) % 6
            while zz < e - 0.12:
                x = X0 + 0.21
                if kind == 0:
                    CARTONS[int(zz * 1.7) % 8].put(z, x, y, zz, W + rng.uniform(-0.05, 0.05))
                    if int(zz * 9) % 3:
                        CARTONS[int(zz * 1.7) % 8].put(z, x, y + 0.20, zz, W + rng.uniform(-0.05, 0.05))
                    zz += 0.235
                elif kind == 1:
                    for d in (-0.06, 0.06):
                        FLASKS[int(zz * 4) % 5].put(z, x + d, y, zz, 0)
                    zz += 0.105
                elif kind == 2:
                    LANTERNS[int(zz * 3) % 3].put(z, x, y, zz, W)
                    zz += 0.24
                elif kind == 3:
                    ROLLS[int(zz * 2) % 3].put(z, x, y, zz + 0.12, W, 0.72)
                    ROLLS[int(zz * 2 + 1) % 3].put(z, x, y + 0.108, zz + 0.12, W, 0.72)
                    zz += 0.45
                elif kind == 4:
                    for d in (-0.06, 0.05):
                        MUGS[int(zz * 5) % 4].put(z, x + d, y, zz, rng.uniform(-1, 1))
                        MUGS[int(zz * 5) % 4].put(z, x + d, y + 0.075, zz, rng.uniform(-1, 1))
                    zz += 0.135
                else:
                    STUFF[int(zz * 3) % 5].put(z, x, y, zz + 0.08, W, 0.85)
                    zz += 0.42
    for k in range(13):
        c = V(X0 + 0.06, 2.26, 17.9 + k * 0.51)
        (PANS if k % 2 else ROPES)[k // 2 % 3].put(z, c[0], c[1], c[2], W, 0.92)
        z.tube("steel", [c - V(0.03, 0, 0), c + V(0.07, 0.0, 0)], 0.004, STEEL, 5)
    solid((X0, 0.24, 17.66), (X0 + 0.40, 1.96, 24.44))


def east():
    z = Zone("jackets")
    E = math.pi / 2
    board(z, "JACKETS", (X1 - 0.075, 2.98, 16.9), (0, 0, 1), 1.5, 0.24, 0.66)
    x = X1 - 0.34
    for b in range(5):
        q = 13.45 + b * 1.72
        z.tube("paint", [(X1 - 0.07, 0.02, q), (X1 - 0.07, 2.76, q)], 0.020, BLACK, 8)
        for y in (2.52, 1.16):
            z.tube("paint", [(X1 - 0.07, y, q), (x, y, q)], 0.016, BLACK, 7)
            for h in (X1 - 0.07, x):
                z.tube("paint", [(h, y, q - 0.03), (h, y, q + 0.03)], 0.027, BLACK, 8)
        z.lathe("paint", [(0, 0), (0.06, 0), (0.06, 0.012), (0, 0.012)], (X1 - 0.07, FLOOR, q), BLACK, 14)
        if b == 4:
            break
        for y in (2.52, 1.16):
            z.tube("paint", [(x, y, q), (x, y, q + 1.72)], 0.016, BLACK, 8)
        for k in range(3):  # shown face out above
            JACKETS[(b * 3 + k) % 10].put(z, X1 - 0.24, 2.375, q + 0.34 + k * 0.52, E, 1.0)
            z.tube("steel", [(x, 2.52, q + 0.34 + k * 0.52), (X1 - 0.24, 2.49, q + 0.34 + k * 0.52)], 0.005, STEEL, 5)
        if b == 1:  # one bay of folded shirts among the rails
            for r in range(3):
                shelf(z, X1 - 0.06, 0.30 + r * 0.34, q + 0.05, q + 1.67, 0.36, -1)
                for k in range(5):
                    for m in range(rng.randrange(3, 6)):
                        FOLDED[(k + r * 2) % 6].put(z, X1 - 0.24, 0.30 + r * 0.34 + m * 0.040, q + 0.24 + k * 0.31, E, 0.95, 0, 1 + 0.06 * (m % 2))
            continue
        for k in range(17):
            JACKETS[(k // 2 + b * 3) % 10].put(z, x + 0.02, 1.045, q + 0.10 + k * 0.096, rng.uniform(-0.10, 0.10), 0.98, 0, rng.uniform(0.85, 1.1))
    solid((X1 - 0.62, 0.30, 13.45), (X1, 1.22, 20.33))
    solid((X1 - 0.42, 1.60, 13.45), (X1, 2.56, 20.33))

    z = Zone("grill tools")
    board(z, "GRILLS", (X1 - 0.075, 2.62, 11.9), (0, 0, 1), 1.3, 0.24, 0.6)
    for k in range(9):
        c = V(X1 - 0.05, 2.18, 10.85 + k * 0.23)
        z.tube("steel", [c, c - V(0.07, 0, 0)], 0.004, STEEL, 5)
        if k % 3 == 0:
            PANS[k // 3].put(z, c[0], c[1], c[2], E, 0.9)
        else:  # tongs and turners on hooks
            z.tube("wood", [c - V(0.05, 0.02, 0), c - V(0.05, 0.16, 0)], 0.012, PINE, 7)
            z.tube("steel", [c - V(0.05, 0.16, 0), c - V(0.05, 0.34, 0)], 0.005, STEEL, 5)
            z.box("steel", c - V(0.05, 0.40, 0), (0.006, 0.13, 0.075 if k % 3 == 1 else 0.03), STEEL)
    for r, y in enumerate((0.80, 1.22, 1.58)):
        shelf(z, X1 - 0.04, y, 10.75, 12.9, 0.30, -1)
        for k in range(8):
            if r == 1:
                FLASKS[k % 5].put(z, X1 - 0.18, y, 10.9 + k * 0.26, 0, 0.9)
            else:
                CARTONS[(3, 5, 0)[(k // 2 + r) % 3]].put(z, X1 - 0.18, y, 10.92 + k * 0.255, E)
    solid((X1 - 0.36, 0.70, 10.75), (X1, 1.85, 12.9))


# -------------------------------------------------------------------- tent
TENT, TURN = V(-29.95, FLOOR, 15.45), -0.32
HX, HZ, HY = 1.18, 1.10, 1.52


def tent():
    """A dome tent on a square of turf, its door open towards the entrance."""
    z = Zone("tent")
    R = rot(TURN)
    w = lambda p: TENT + R @ np.asarray(p, float)

    def skin(a, t):
        """Round the dome by `a`, up it by `t`; crossed poles lift the corners."""
        c, s = math.cos(a), math.sin(a)
        q = (abs(c) ** 3.4 + abs(s) ** 3.4) ** (-1 / 3.4)
        up = t * math.pi / 2
        r = max(0.0, math.cos(up)) ** 0.72
        sag = 1 - 0.055 * math.cos(2 * a) ** 2 * math.sin(math.pi * min(1, t * 1.1))
        return V(c * q * HX * r * sag, HY * math.sin(up) ** 0.94, s * q * HZ * r * sag)

    def door(p):
        """Negative inside the doorway."""
        if p[2] > -0.05:
            return 1.0
        if p[1] > 0.66:
            return math.hypot(p[0] / 0.56, (p[1] - 0.66) / 0.50) - 1
        return max(abs(p[0]) / 0.56 - 1, (0.15 - p[1]) / 0.5)

    n, m = 96, 34
    grid = [[skin(math.tau * i / n - math.pi, (j / m) ** 0.9) for j in range(m + 1)] for i in range(n)]
    normal = lambda p: (lambda q: q / np.linalg.norm(q))(V(p[0] / HX ** 2, max(0.05, p[1]) / HY ** 2, p[2] / HZ ** 2))
    for i in range(n):
        for j in range(m):
            poly = [grid[i][j], grid[(i + 1) % n][j], grid[(i + 1) % n][j + 1], grid[i][j + 1]]
            cut = []
            for a, b in zip(poly, poly[1:] + poly[:1]):
                fa, fb = door(a), door(b)
                if fa >= 0:
                    cut.append(a)
                if (fa >= 0) != (fb >= 0):
                    cut.append(a + (b - a) * (fa / (fa - fb)))
            if len(cut) < 3:
                continue
            mid = sum(cut) / len(cut)
            low = j < 6
            col = LIME if low else GREY
            # A grey mesh window high in the back, seams a little darker.
            k = 0.93 + 0.10 * math.sin(math.atan2(mid[2], mid[0]) * 8) * (mid[1] / HY)
            base = [normal(p) for p in cut]
            for side in (1, -1):
                pts = [w(p - q * (0.004 if side < 0 else 0)) for p, q in zip(cut, base)]
                nrm = [R @ q * side for q in base]
                tris = []
                for t in range(1, len(cut) - 1):
                    a, b, c = 0, t, t + 1
                    f = np.cross(pts[b] - pts[a], pts[c] - pts[a])
                    if np.linalg.norm(f) > 1e-10:
                        tris.append((a, b, c) if f @ nrm[0] > 0 else (a, c, b))
                if tris:
                    z.mesh("shell", pts, nrm, [(0, 0)] * len(pts), [shade(col, k * (1 if side > 0 else 0.72))] * len(pts), tris)

    def on(x, y):
        """The point of the front at x, y."""
        t = math.asin(min(1, (y / HY)) ** (1 / 0.94)) / (math.pi / 2)
        lo, hi = -math.pi / 2 - 0.9, -math.pi / 2 + 0.9
        for _ in range(40):
            mid = (lo + hi) / 2
            lo, hi = (mid, hi) if skin(mid, t)[0] < x else (lo, mid)
        return skin(lo, t)

    arch = [on(-0.56, 0.15 + 0.51 * i / 6) for i in range(6)] + [on(-0.56 * math.cos(math.pi * i / 22), 0.66 + 0.50 * math.sin(math.pi * i / 22)) for i in range(23)]
    arch += [on(0.56, 0.66 - 0.51 * i / 6) for i in range(1, 7)] + [on(0.56 - 1.12 * i / 8, 0.15) for i in range(1, 9)]
    z.tube("shell", [w(p + V(0, 0, -0.004)) for p in arch], 0.013, ORANGE, 7, False)
    # The door rolled aside and tied, a zip pull, a vent hood over the arch.
    roll = [on(0.60, 0.20 + 0.72 * i / 9) + V(0.0, 0, -0.035) for i in range(10)]
    z.tube("shell", [w(p) for p in roll], [0.050 + 0.010 * math.sin(i * 1.9) for i in range(10)], shade(GREY, 0.82), 10)
    for i in (2, 6):
        z.tube("plain", [w(roll[i] + V(math.cos(a) * 0.064, 0, math.sin(a) * 0.064)) for a in (math.tau * k / 12 for k in range(13))], 0.006, ORANGE, 5, False)
    hood = [on(-0.34 + 0.68 * i / 10, 1.22 + 0.05 * math.sin(math.pi * i / 10)) for i in range(11)]
    for a, b in zip(hood, hood[1:]):
        out = V(0, -0.03, -0.15)
        z.quad("shell", [w(a), w(b), w(b + out), w(a + out)], FULL, ORANGE, R @ V(0, 1, -0.3))
        z.quad("shell", [w(a - Y * 0.004), w(b - Y * 0.004), w(b + out - Y * 0.004), w(a + out - Y * 0.004)], FULL, shade(ORANGE, 0.6), -Y)
    # Crossed poles in their clips, pegs and guy lines.
    for a in (math.pi / 4, 3 * math.pi / 4):
        path = [skin(a, i / 14) for i in range(15)] + [skin(a + math.pi, 1 - i / 14) for i in range(1, 15)]
        path = [w(p + normal(p) * 0.028) for p in path]
        z.tube("paint", path, 0.0085, (0.12, 0.13, 0.14), 7)
        for i in (2, 5, 8, 11, 17, 20, 23, 26):
            z.box("plain", path[i] - Y * 0.012, (0.03, 0.022, 0.03), BLACK)
    for a in (math.pi / 4, 3 * math.pi / 4, -math.pi / 4, -3 * math.pi / 4):
        foot = skin(a, 0) * 1.03
        z.tube("steel", [w(foot + V(0, 0.05, 0)), w(foot * 1.02)], 0.006, STEEL, 6)
        if a > 0:
            z.tube("plain", [w(skin(a, 0.55)), w(foot * 1.12 + V(0, 0.01, 0))], 0.0025, ORANGE, 4)
    # Inside: groundsheet, two bags, a pillow and a lantern.
    z.quad("shell", [w(V(x, 0.02, d)) for x, d in ((-1.06, -0.98), (1.06, -0.98), (1.06, 0.98), (-1.06, 0.98))], FULL, (0.16, 0.17, 0.18), Y)
    for x, c in ((-0.42, (0.80, 0.30, 0.09)), (0.36, (0.10, 0.28, 0.45))):
        z.soft("cloth", w(V(x, 0.08, 0.16)), (0.58, 0.11, 1.55), 0.055, c, R, 6)
        for k in range(6):
            z.tube("cloth", [w(V(x - 0.27, 0.10, -0.42 + k * 0.24)), w(V(x, 0.138, -0.42 + k * 0.24)), w(V(x + 0.27, 0.10, -0.42 + k * 0.24))], 0.008, shade(c, 0.6), 4)
        z.soft("cloth", w(V(x, 0.17, 0.72)), (0.42, 0.10, 0.26), 0.05, CREAM, R, 4)
    p = w(V(-0.02, 0.03, -0.50))
    LANTERNS[0].put(z, *p, TURN)
    # Turf underneath, blades standing in it.
    a, b, c, d = -1.62, 1.62, -2.55, 1.28
    clip = lambda p: V(max(p[0], X0 + 0.42), p[1], p[2])
    edge = [clip(w(V(x, 0.012, q))) for x, q in ((a, c), (b, c), (b, d), (a, d))]
    z.quad("turf", edge, FULL, (0.13, 0.30, 0.09), Y)
    for p, q in zip(edge, edge[1:] + edge[:1]):
        z.quad("turf", [p - Y * 0.012, q - Y * 0.012, q, p], FULL, (0.08, 0.17, 0.06), np.cross(Y, q - p) * -1)
    for _ in range(5200):
        q = V(rng.uniform(a, b), 0.012, rng.uniform(c, d))
        if abs(q[0]) < HX - 0.03 and abs(q[2]) < HZ - 0.03:
            continue
        g = w(q)
        if g[0] < X0 + 0.43:
            continue
        t, h = rng.random() * math.tau, rng.uniform(0.014, 0.030)
        side, lean = V(math.cos(t), 0, math.sin(t)) * 0.0045, V(rng.uniform(-0.01, 0.01), h, rng.uniform(-0.01, 0.01))
        k = rng.uniform(0.75, 1.4)
        z.mesh("turf", [g - side, g + side, g + lean], [Y] * 3, [(0, 0)] * 3, [shade((0.13, 0.31, 0.08), k * 0.8)] * 2 + [shade((0.24, 0.50, 0.14), k)], [(0, 2, 1) if np.cross(lean, side)[1] < 0 else (0, 1, 2)])
    # Collision: thin sloping walls, the doorway left open to creep in.
    prof = lambda t: (max(0, math.cos(t * math.pi / 2)) ** 0.72 * 0.965, HY * math.sin(t * math.pi / 2) ** 0.94)
    for turn, half, reach in ((math.pi, HX, HZ), (math.pi / 2, HZ, HX), (-math.pi / 2, HZ, HX), (0, HX, HZ)):
        for t0, t1, k in ((0.0, 0.42, 0.86), (0.42, 0.78, 0.66), (0.78, 0.985, 0.30)):
            (r0, y0), (r1, y1) = prof(t0), prof(t1)
            slope = math.atan2((r0 - r1) * reach, y1 - y0)
            M = R @ rot(turn) @ rot(0, -slope)
            length = math.hypot((r0 - r1) * reach, y1 - y0)
            at = lambda x: w(rot(turn) @ V(x, (y0 + y1) / 2, -(r0 + r1) / 2 * reach))
            if turn == 0 and t0 < 0.7:
                x0, x1 = 0.60, half * (r0 + r1) / 2 * 0.98
                if x1 > x0 + 0.05:
                    for s in (-1, 1):
                        plate(at(s * (x0 + x1) / 2), (x1 - x0, length, 0.03), M)
            else:
                plate(at(0), (2 * half * k, length, 0.03), M)


def camp_chair(z, c, yaw, colour):
    """A sling chair on a folding frame, its seat to -z at yaw 0."""
    R = rot(yaw)
    w = lambda x, y, d: V(*c) + R @ V(x, y, d)
    prof = [(0.98, 0.40), (0.90, 0.365), (0.72, 0.30), (0.52, 0.20), (0.38, 0.08), (0.335, -0.05), (0.36, -0.18), (0.42, -0.27)]
    rows = []
    for y, d in prof:
        half = 0.27 if y > 0.6 else 0.29
        rows.append([w(half * s, y + 0.07 * abs(s) ** 2 * (1 if y < 0.6 else 0.3), d - 0.05 * abs(s) ** 2 * (1 if y > 0.5 else 0)) for s in (-1, -0.66, -0.33, 0, 0.33, 0.66, 1)])
    for i, (a, b) in enumerate(zip(rows, rows[1:])):
        for k in range(6):
            col = shade(colour, (0.55 if k in (2, 3) else 1.0) * (0.95 + 0.05 * (k % 2)))
            n = np.cross(a[k + 1] - a[k], b[k] - a[k])
            n = n if n @ (R @ V(0, 0.5, -1)) > 0 else -n
            z.quad("cloth", [a[k], a[k + 1], b[k + 1], b[k]], FULL, col, n)
            n = n / np.linalg.norm(n)
            z.quad("cloth", [p - n * 0.006 for p in (a[k], a[k + 1], b[k + 1], b[k])], FULL, shade(col, 0.6), -n)
    for s in (-1, 1):
        z.tube("cloth", [r[0 if s < 0 else 6] for r in rows], 0.010, BLACK, 6)
    z.soft("cloth", w(0, 0.99, 0.385), (0.46, 0.10, 0.06), 0.03, shade(colour, 0.7), R, 4)
    metal = (0.10, 0.10, 0.11)
    hub = [w(s * 0.20, 0.24, 0.02) for s in (-1, 1)]
    for s, h in ((-1, hub[0]), (1, hub[1])):
        for end in ((s * 0.27, 0.955, 0.385), (s * 0.29, 0.47, -0.27), (s * 0.33, 0.012, 0.36), (s * 0.33, 0.012, -0.32)):
            z.tube("paint", [h, w(*end)], 0.0105, metal, 7)
            if end[1] < 0.1:
                ball(z, "plain", w(*end), 0.019, BLACK, 0.7, 8)
        ball(z, "plain", h, 0.032, BLACK, 1, 10)
    z.tube("paint", hub, 0.0105, metal, 7)
    a = abs(math.cos(yaw)) * 0.27 + abs(math.sin(yaw)) * 0.27
    solid((c[0] - a, 0, c[2] - a), (c[0] + a, 0.42, c[2] + a))


def camp():
    z = Zone("camp")
    f = FLOOR + 0.012
    camp_chair(z, (-28.62, f, 13.62), -0.95 + math.pi, (0.14, 0.17, 0.14))
    camp_chair(z, (-30.95, f, 13.05), -2.35 + math.pi, (0.62, 0.10, 0.07))
    # A zinc bucket of firewood.
    c = V(-29.75, f, 13.45)
    z.lathe("steel", [(0, 0), (0.125, 0), (0.130, 0.012), (0.165, 0.29), (0.172, 0.30), (0.160, 0.30), (0.125, 0.02), (0, 0.02)], c, shade(STEEL, 0.85), 28)
    for h, r in ((0.09, 0.1425), (0.21, 0.1565)):
        z.lathe("steel", [(r, h - 0.006), (r + 0.004, h), (r, h + 0.006)], c, STEEL, 28)
    for k in range(9):
        a, q = k * 2.4, 0.032 * math.sqrt(k)
        lo, hi = c + V(math.cos(a) * q, 0.03, math.sin(a) * q), c + V(math.cos(a) * q * 1.35, rng.uniform(0.38, 0.50), math.sin(a) * q * 1.35)
        z.tube("wood", [lo, hi], rng.uniform(0.024, 0.034), shade((0.52, 0.36, 0.24), rng.uniform(0.7, 1.1)), 6)
        z.tube("wood", [hi, hi + Y * 0.002], 0.024, (0.95, 0.74, 0.50), 6)
    solid(c - V(0.15, f, 0.15), c + V(0.15, 0.34, 0.15), "metal")
    # A crate of goods beside it.
    CRATE_S.put(z, -30.22, f, 13.60, -0.25, 1.0, math.pi / 2)
    CARTONS[0].put(z, -30.27, f + 0.05, 13.80, -0.2)
    CARTONS[4].put(z, -30.10, f + 0.05, 13.80, 0.1)
    # The signpost: arrows nailed to an old post.
    x, zz = -28.15, 17.55
    z.box("wood", (x, 1.10, zz), (0.10, 2.20, 0.10), OLD, grain="y")
    z.box("wood", (x, 0.04, zz), (0.46, 0.08, 0.46), shade(OLD, 0.8))
    for k, (t, y, yaw) in enumerate((("BASE CAMP 2 KM", 2.00, 0.10), ("SNACKS", 1.76, -0.22), ("BEARS (MAYBE)", 1.52, 0.18), ("LOST & FOUND", 1.28, -0.10))):
        R, s = rot(yaw, 0, 0.03 * (-1) ** k), (-1) ** k
        c = V(x, y, zz - 0.065)
        z.box("wood", c + R @ V(s * 0.08, 0, 0), (0.66, 0.17, 0.022), shade(OLD, 1.1), R)
        tip = [c + R @ V(s * 0.41, 0.085, e) for e in (-0.011, 0.011)] + [c + R @ V(s * 0.41, -0.085, e) for e in (-0.011, 0.011)] + [c + R @ V(s * 0.50, 0, e) for e in (-0.011, 0.011)]
        for e, o in ((0, -1), (1, 1)):
            z.quad("wood", [tip[e], tip[2 + e], tip[4 + e], tip[4 + e] + V(0, 1e-5, 0)], FULL, OLD, R @ V(0, 0, o))
        picture(z, sign_uv(SIGNS.index(t)), c + R @ V(s * 0.08, 0, -0.0118), R @ V(-1, 0, 0), R @ Y, 0.64, 0.155)
    solid((x - 0.06, 0, zz - 0.06), (x + 0.06, 2.2, zz + 0.06))
    # Bunting over the door of the tent.
    a, b = V(X0 + 0.08, 2.50, 13.2), V(-27.7, 2.78, 14.5)
    line = [a + (b - a) * t - Y * 0.34 * 4 * t * (1 - t) for t in (i / 28 for i in range(29))]
    z.tube("plain", line, 0.004, CREAM, 4)
    for k in range(9):
        p, q = line[1 + k * 3], line[3 + k * 3]
        c = [(0.10, 0.48, 0.56), (0.32, 0.24, 0.58), (0.10, 0.42, 0.66), (0.78, 0.74, 0.22), (0.80, 0.35, 0.50)][k % 5]
        drop = V(0.02 * math.sin(k * 2), -0.25, 0.03 * math.cos(k * 3))
        n = np.cross(q - p, Y)
        for s in (1, -1):
            z.quad("cloth", [p + n * s * 0.01, q + n * s * 0.01, q + drop + n * s * 0.01, p + drop + n * s * 0.01], FULL, shade(c, 1 if s > 0 else 0.85), n * s)
            m = (p + q) / 2 + drop * 0.52 + n * s * 0.022
            u = (q - p) / np.linalg.norm(q - p)
            z.quad("cloth", [m - u * 0.065 - Y * 0.045, m + u * 0.065 - Y * 0.045, m + u * 0.012 + Y * 0.06, m - u * 0.012 + Y * 0.06], FULL, shade(c, 0.45), n * s)
    z.tube("steel", [b, V(b[0], CEIL, b[2])], 0.003, STEEL, 4)


# ------------------------------------------------------------------ island
def island():
    """Fruit crates stacked two high under a bent hoop."""
    z = Zone("crates")
    cx, cz, d = -25.35, 14.55, 0.52
    for r in range(2):
        for k in range(4):
            w = (0.62, 0.78, 0.78, 0.62)[k]
            x = cx + (-1.09, -0.39, 0.39, 1.09)[k]
            for s, yaw in ((-1, 0.0), (1, math.pi)):  # open to both sides
                y = 0.02 + r * 0.50
                (CRATE_L if w > 0.7 else CRATE_M).put(z, x, y, cz + s * d / 2, yaw)
                y += 0.018
                kind = (k + r * 2 + (s > 0)) % 5
                f = cz + s * (d / 2 + 0.04)
                if kind == 0:
                    for q in (-1, 1):
                        PACKS[(k + r) % 3 * 2 % 6].put(z, x + q * 0.15, y, f, yaw, 0.68 if w < 0.7 else 0.74)
                elif kind == 1:
                    for q in range(5):
                        FLASKS[q].put(z, x + (q - 2) * 0.105, y, f + 0.04 * (q % 2), yaw)
                elif kind == 2:
                    for q in range(3):
                        for u in range(2):
                            CARTONS[(q + r * 3) % 8].put(z, x + (q - 1) * 0.185, y + u * 0.196, f, yaw, 0.95)
                elif kind == 3:
                    for q in (-1, 1):
                        for u in range(5):
                            FOLDED[(q + u // 3 + r) % 6].put(z, x + q * 0.15, y + u * 0.040, f, yaw, 0.9)
                else:
                    for q in (-1, 1):
                        LANTERNS[(q + 1) // 2 + r].put(z, x + q * 0.14, y, f, yaw)
    z.box("wood", (cx, 1.045, cz), (2.94, 0.035, 1.14), shade(OLD, 1.2))
    hoop = [V(cx - math.cos(a) * 1.62, math.sin(a) * 2.42 + 0.02, cz) for a in (math.pi * i / 36 for i in range(37))]
    z.tube("wood", hoop, 0.022, (0.50, 0.36, 0.25), 8)
    for q in (-0.45, -0.05, 0.40):  # enamel mugs and a pack hang from it
        t = min(hoop, key=lambda p: abs(p[0] - cx - q) if p[1] > 1.5 else 9)
        z.tube("plain", [t, t - Y * 0.17], 0.003, CREAM, 4)
        MUGS[int(q * 10) % 4].put(z, t[0] - 0.05, t[1] - 0.24, t[2], q * 3, 1.15)
    # On the top: folded shirts, a torso in a printed tee, a kettle of a lantern.
    y = 1.063
    for k in range(3):
        for u in range(6 - k):
            FOLDED[(k * 2 + u // 2) % 6].put(z, cx - 1.18 + k * 0.32, y + u * 0.040, cz - 0.22, 0)
            FOLDED[(k + 3 + u // 3) % 6].put(z, cx - 1.18 + k * 0.32, y + u * 0.040, cz + 0.24, math.pi)
    c = V(cx + 0.28, y, cz)
    z.lathe("paint", [(0, 0), (0.13, 0), (0.13, 0.012), (0.02, 0.025), (0.014, 0.10)], c, BLACK, 20)
    z.lathe("cloth", [(0.05, 0.73), (0.042, 0.80), (0.0, 0.805)], c, BLACK, 16)
    TEE.put(z, c[0], y + 0.74, c[2], 0, 1.0)
    for k in range(3):
        PACKS[(k * 2 + 1) % 6].put(z, cx + 0.72 + k * 0.30, y, cz - 0.10 + 0.12 * (k % 2), 0.3 - k * 0.3, 0.72)
    solid((cx - 1.46, 0, cz - 0.55), (cx + 1.46, 1.062, cz + 0.55))
    solid((c[0] - 0.24, 1.06, cz - 0.09), (c[0] + 0.24, 1.86, cz + 0.09))
    # A round rail of shirts behind it.
    c = V(-25.2, 0, 17.6)
    z.tube("paint", [c, c + Y * 1.42], 0.022, BLACK, 10)
    z.lathe("paint", [(0, 0.014), (0.30, 0.014), (0.30, 0.028), (0.03, 0.05)], c, BLACK, 28)
    z.tube("paint", [c + V(math.cos(a) * 0.46, 1.38, math.sin(a) * 0.46) for a in (math.tau * i / 32 for i in range(33))], 0.014, BLACK, 8, False)
    for k in range(4):
        a = math.tau * k / 4
        z.tube("paint", [c + Y * 1.38, c + V(math.cos(a) * 0.46, 1.38, math.sin(a) * 0.46)], 0.009, BLACK, 6)
    for k in range(26):
        a = math.tau * k / 26
        SHIRTS[k // 3 % 5].put(z, c[0] + math.cos(a) * 0.46, 1.265, c[2] + math.sin(a) * 0.46, -a, 0.95, 0, rng.uniform(0.88, 1.1))
    solid(c - V(0.52, 0, 0.52) + Y * 0.55, c + V(0.52, 1.42, 0.52), "partition")
    solid(c - V(0.05, 0, 0.05), c + V(0.05, 1.42, 0.05), "metal")


# ------------------------------------------------------------------ grills
def kettle(z, colour):
    """A charcoal kettle on three legs with its lid on."""
    z.lathe("enamel", [(0, 0.50), (0.10, 0.51), (0.20, 0.56), (0.265, 0.64), (0.285, 0.74), (0.290, 0.75), (0.285, 0.758)], (0, 0, 0), colour, 32)
    z.lathe("enamel", [(0.291, 0.757), (0.288, 0.775), (0.262, 0.86), (0.19, 0.935), (0.09, 0.97), (0, 0.978)], (0, 0, 0), colour, 32)
    z.lathe("steel", [(0.292, 0.748), (0.297, 0.757), (0.292, 0.767)], (0, 0, 0), STEEL, 32)
    z.tube("steel", [V(-0.05, 0.965, 0), V(-0.045, 1.02, 0), V(0.045, 1.02, 0), V(0.05, 0.965, 0)], 0.006, STEEL, 6)
    z.tube("wood", [V(-0.05, 1.022, 0), V(0.05, 1.022, 0)], 0.015, (0.55, 0.36, 0.22), 9)
    z.lathe("steel", [(0.035, 0), (0.035, 0.004), (0, 0.005)], V(0.14, 0.945, -0.06), STEEL, 12)
    for k in range(3):
        a = math.tau * k / 3 + 0.5
        d = V(math.cos(a), 0, math.sin(a))
        z.tube("steel", [d * 0.20 + Y * 0.57, d * 0.33 + Y * (0.02 if k == 0 else 0.08)], 0.012, shade(STEEL, 0.7), 8)
        if k:
            c, t = d * 0.335 + Y * 0.085, V(-d[2], 0, d[0])
            z.tube("plain", [c - t * 0.018, c + t * 0.018], 0.080, BLACK, 18)
            z.tube("steel", [c - t * 0.020, c + t * 0.020], 0.030, STEEL, 12)
    z.lathe("steel", [(0, 0.29), (0.17, 0.30), (0.18, 0.315)], (0, 0, 0), shade(STEEL, 0.8), 24)
    z.tube("wood", [V(-0.29, 0.70, -0.10), V(-0.36, 0.70, -0.06), V(-0.36, 0.70, 0.06), V(-0.29, 0.70, 0.10)], 0.012, (0.55, 0.36, 0.22), 7)


def gas_grill(z):
    z.box("paint", (0, 0.45, 0), (0.86, 0.74, 0.52), (0.10, 0.105, 0.11))
    for s in (-1, 1):
        z.box("steel", (s * 0.21, 0.43, -0.265), (0.40, 0.62, 0.014), shade(STEEL, 0.95))
        z.tube("steel", [V(s * 0.045, 0.32, -0.295), V(s * 0.045, 0.60, -0.295)], 0.009, STEEL, 7)
        z.box("steel", (s * 0.66, 0.855, 0), (0.42, 0.030, 0.46), STEEL)
        z.box("steel", (s * 0.66, 0.825, -0.22), (0.42, 0.05, 0.02), shade(STEEL, 0.8))
        for d in (-0.19, 0.19):
            z.tube("plain", [V(s * 0.38 - 0.02, 0.045, d), V(s * 0.38 + 0.02, 0.045, d)], 0.042, BLACK, 12)
    z.box("steel", (0, 0.86, -0.27), (0.88, 0.11, 0.05), STEEL)
    for k in range(4):
        c = V(-0.30 + k * 0.2, 0.86, -0.297)
        z.tube("steel", [c, c - V(0, 0, 0.012)], 0.032, shade(STEEL, 0.6), 16)
        z.tube("plain", [c - V(0, 0, 0.010), c - V(0, 0, 0.040)], 0.022, BLACK, 14)
        z.box("plain", c - V(0, -0.012, 0.041), (0.004, 0.016, 0.002), ORANGE)
    n = 12  # the hood is a quarter barrel
    ring = [(0.24 - 0.50 * i / n if i else 0.24, 0.0) for i in range(1)]
    ring = [V(0, 0.92 + 0.30 * math.sin(math.pi * i / n) ** 0.7, 0.25 * math.cos(math.pi * i / n)) for i in range(n + 1)]
    for a, b in zip(ring, ring[1:]):
        mid = (a + b) / 2 - V(0, 0.92, 0)
        z.quad("enamel", [a + V(-0.42, 0, 0), a + V(0.42, 0, 0), b + V(0.42, 0, 0), b + V(-0.42, 0, 0)], FULL, (0.12, 0.125, 0.13), mid)
        for s in (-1, 1):
            z.quad("enamel", [a + V(s * 0.42, 0, 0), b + V(s * 0.42, 0, 0), V(s * 0.42, 0.92, b[2]), V(s * 0.42, 0.92, a[2])], FULL, (0.10, 0.10, 0.105), V(s, 0, 0))
    z.tube("steel", [V(-0.30, 1.02, -0.245), V(-0.30, 1.02, -0.30), V(0.30, 1.02, -0.30), V(0.30, 1.02, -0.245)], 0.012, STEEL, 9)
    z.lathe("plain", [(0.045, 0), (0.045, 0.004), (0, 0.004)], (0, 1.215, -0.04), CREAM, 18)


def grills():
    z = Zone("grills")
    # A low deck of boards in the window.
    x0, x1, z0, z1 = -25.9, -22.75, 9.75, 11.75
    for k in range(14):
        zz = z0 + (k + 0.5) * (z1 - z0) / 14
        z.box("wood", ((x0 + x1) / 2, 0.075, zz), (x1 - x0, 0.026, (z1 - z0) / 14 - 0.008), shade(PINE, rng.uniform(0.60, 0.85)))
    z.box("wood", ((x0 + x1) / 2, 0.035, (z0 + z1) / 2), (x1 - x0 - 0.04, 0.06, z1 - z0 - 0.04), OLD)
    solid((x0, 0, z0), (x1, 0.088, z1))
    y = 0.088
    for x, zz, c, yaw in ((-25.35, 10.45, (0.55, 0.05, 0.03), 0.4), (-24.45, 10.95, (0.06, 0.07, 0.08), 1.2)):
        KETTLES[c[0] < 0.3].put(z, x, y, zz, yaw)
        solid((x - 0.27, 0.08, zz - 0.27), (x + 0.27, 1.05, zz + 0.27), "metal")
    GAS.put(z, -23.45, y, 10.45, -0.25 + math.pi / 2 + 0.35)
    solid((-23.80, 0.08, 9.98), (-23.10, 1.28, 10.92), "metal")
    for k in range(4):  # sacks of charcoal
        z.soft("cloth", (-23.1 - (k % 2) * 0.05, y + 0.07 + k * 0.125, 11.42), (0.46, 0.13, 0.32), 0.05, [(0.13, 0.12, 0.12), (0.48, 0.10, 0.06)][k % 2], rot(0.1 * (-1) ** k), 4)
        z.box("plain", (-23.1 - (k % 2) * 0.05, y + 0.07 + k * 0.125, 11.262), (0.26, 0.07, 0.004), CREAM, rot(0.1 * (-1) ** k))
    solid((-23.36, 0.08, 11.25), (-22.85, 0.62, 11.60))


# ---------------------------------------------------------------- the back
def ghillie(z, x, zz, yaw, seed):
    """A suit of leaves and jute strips on a stand."""
    r = random.Random(seed)
    R, c = rot(yaw), V(x, FLOOR, zz)
    z.lathe("paint", [(0, 0), (0.24, 0), (0.24, 0.02), (0.02, 0.04)], c, BLACK, 24)
    z.tube("steel", [c, c + Y * 1.1], 0.02, STEEL, 8)
    base = (0.20, 0.23, 0.12)
    body = [(0.10, 0.16, 0.13), (0.50, 0.19, 0.14), (0.95, 0.20, 0.145), (1.25, 0.25, 0.15), (1.45, 0.24, 0.13), (1.54, 0.10, 0.10)]
    pts = lambda t, k: c + R @ V(math.cos(t) * body[k][1], body[k][0], math.sin(t) * body[k][2])
    for k in range(5):
        for i in range(14):
            a, b = math.tau * i / 14, math.tau * (i + 1) / 14
            m = (a + b) / 2
            z.quad("cloth", [pts(a, k), pts(b, k), pts(b, k + 1), pts(a, k + 1)], FULL, shade(base, r.uniform(0.7, 1.1)), R @ V(math.cos(m), 0, math.sin(m)))
    arms = []
    for s in (-1, 1):
        arm = [c + R @ V(s * 0.22, 1.42, 0), c + R @ V(s * 0.34, 1.15, -0.03), c + R @ V(s * 0.33, 0.82, -0.12)]
        arms.append(arm)
        z.tube("cloth", arm, [0.075, 0.065, 0.055], base, 8)
    head = c + V(0, 1.68, 0)
    ball(z, "cloth", head, 0.125, base, 1.2, 14)
    z.soft("plain", head + R @ V(0, 0.0, -0.105), (0.15, 0.10, 0.05), 0.02, (0.02, 0.02, 0.02), R, 3)
    tones = [(0.30, 0.36, 0.16), (0.42, 0.40, 0.20), (0.22, 0.28, 0.12), (0.50, 0.42, 0.26), (0.34, 0.25, 0.14), (0.44, 0.50, 0.22)]
    for i in range(1500):
        q = r.random()
        if q < 0.16:
            t, u = r.random() * math.tau, r.uniform(0.0, 1.0)
            d = V(math.cos(t) * math.sqrt(1 - u * u), u, math.sin(t) * math.sqrt(1 - u * u))
            if (R.T @ d)[2] < -0.55 and u < 0.5:
                continue
            p, out = head + d * V(0.125, 0.15, 0.125), d
        elif q < 0.42:
            arm = arms[i % 2]
            t, k = r.random(), i // 2 % 2
            p = arm[k] * (1 - t) + arm[k + 1] * t
            a = r.random() * math.tau
            out = V(math.cos(a), 0.1, math.sin(a))
            p = p + out * 0.06
        else:
            h, t = r.uniform(0.28, 1.50), r.random() * math.tau
            k = max(j for j in range(5) if body[j][0] <= h)
            f = (h - body[k][0]) / (body[k + 1][0] - body[k][0])
            out = R @ V(math.cos(t), 0, math.sin(t))
            p = pts(t, k) * (1 - f) + pts(t, k + 1) * f
        L = r.uniform(0.07, 0.19)
        side = np.cross(out, Y)
        side = side / (np.linalg.norm(side) or 1) * r.uniform(0.004, 0.011)
        mid, tip = p + out * r.uniform(0.02, 0.05) - Y * L * 0.35, p + out * r.uniform(0.01, 0.06) - Y * L + side * r.uniform(-3, 3)
        col = shade(tones[r.randrange(6)], r.uniform(0.7, 1.25))
        n = out / np.linalg.norm(out)
        for s in (1, -1):
            pp = [p - side, p + side, mid + side * 1.3, mid - side * 1.3, tip]
            tri = [(0, 1, 2), (0, 2, 3), (3, 2, 4)]
            m = np.cross(pp[1] - pp[0], pp[2] - pp[0])
            tri = tri if (m @ n) * s > 0 else [(a_, c_, b_) for a_, b_, c_ in tri]
            z.mesh("leaf", pp, [n * s] * 5, [(0, 0)] * 5, [shade(col, 0.7)] * 2 + [col] * 3, tri)
    solid((x - 0.26, 0, zz - 0.22), (x + 0.26, 1.85, zz + 0.22), "partition")


def back():
    z = Zone("counter")
    # The desk: old boards, a thick top, the till.
    x0, x1, z0, z1 = -28.9, -25.6, 22.15, 22.85
    n = 19
    for k in range(n):
        z.box("wood", (x0 + (k + 0.5) * (x1 - x0) / n, 0.48, z0 + 0.012), ((x1 - x0) / n - 0.006, 0.92, 0.024), shade(OLD, rng.uniform(0.75, 1.35)), grain="y", faces="xXz")
    for x in (x0 + 0.012, x1 - 0.012):
        z.box("wood", (x, 0.48, (z0 + z1) / 2), (0.024, 0.92, z1 - z0), OLD, grain="y")
    z.box("wood", ((x0 + x1) / 2, 0.48, z1 - 0.10), (x1 - x0 - 0.05, 0.92, 0.02), shade(OLD, 0.6))
    z.box("wood", ((x0 + x1) / 2, 0.975, (z0 + z1) / 2), (x1 - x0 + 0.10, 0.055, z1 - z0 + 0.10), shade(PINE, 0.72))
    picture(z, sign_uv(SIGNS.index("PAY HERE"), 0.6), (-26.35, 0.60, z0 - 0.002), (-1, 0, 0), Y, 0.9, 0.18)
    z.soft("plain", (-26.35, 1.20, 22.50), (0.36, 0.25, 0.03), 0.012, (0.07, 0.07, 0.075), rot(0, -0.3), 2)
    z.box("plain", (-26.35, 1.03, 22.48), (0.22, 0.06, 0.20), BLACK)
    for k in range(3):
        LANTERNS[k].put(z, -28.55 + k * 0.24, 1.003, 22.45 + 0.08 * (k % 2), math.pi)
    for k in range(5):
        MUGS[k % 4].put(z, -27.45 + k * 0.12, 1.003, 22.38 + 0.08 * (k % 2), k)
    solid((x0, 0, z0), (x1, 1.0, z1))
    # Over it the shop's own sign, posters and an archery butt.
    z.box("wood", (-27.25, 2.02, Z1 - 0.07), (3.3, 0.66, 0.05), OLD)
    picture(z, WALLSIGN, (-27.25, 2.02, Z1 - 0.0965), (-1, 0, 0), Y, 3.24, 0.608)
    for s in (-1, 1):
        z.tube("paint", [(-27.25 + s * 1.2, 2.35, Z1 - 0.06), (-27.25 + s * 1.2, 2.55, Z1 - 0.12), (-27.25 + s * 1.2, 2.56, Z1 - 0.34)], 0.010, BLACK, 7)
        z.lathe("paint", [(0.075, -0.05), (0.03, 0.02), (0, 0.025)], (-27.25 + s * 1.2, 2.55, Z1 - 0.36), BLACK, 18)
        z.lathe("glow", [(0, -0.045), (0.068, -0.045)], (-27.25 + s * 1.2, 2.55, Z1 - 0.36), (1, 1, 1), 14)
    for i, x in enumerate((-30.1, -24.45)):
        z.box("wood", (x, 1.72, Z1 - 0.05), (0.76, 0.76, 0.03), BLACK)
        picture(z, POSTERS[i], (x, 1.72, Z1 - 0.067), (-1, 0, 0), Y, 0.70, 0.70)
    c = V(-24.45, 0.78, Z1 - 0.30)
    for r, col in ((0.42, (0.62, 0.48, 0.28)), (0.36, CREAM), (0.29, (0.08, 0.08, 0.09)), (0.22, (0.12, 0.36, 0.62)), (0.15, (0.74, 0.12, 0.09)), (0.075, (0.95, 0.76, 0.14))):
        d = 0.10 if r == 0.42 else 0
        z.tube("cloth", [c + V(0, 0, d), c - V(0, 0, 0.012 * (1 + (0.42 - r) * 8))], r, col, 36)
    for a, b in (((-0.36, 0.0, 0.05), (-0.12, 1.45, 0.16)), ((0.36, 0.0, 0.05), (0.12, 1.45, 0.16))):
        z.box("wood", V(c[0], 0, c[2]) + (V(*a) + V(*b)) / 2, (0.045, 1.44, 0.03), PINE, rot(0, 0.07, 0.165 if a[0] > 0 else -0.165), grain="y")
    for dx, dy in ((0.03, 0.02), (-0.07, 0.05), (0.19, -0.16)):
        p = c + V(dx, dy, -0.06)
        z.tube("wood", [p, p + V(0.02, 0.03, -0.52)], 0.0035, PINE, 5)
        for k in range(3):
            a = math.tau * k / 3
            e = V(math.cos(a), math.sin(a), 0) * 0.022
            q = p + V(0.018, 0.027, -0.45)
            z.quad("plain", [q, q + e, q + e + V(0, 0, -0.06), q + V(0, 0, -0.07)], FULL, ORANGE, np.cross(e, V(0, 0, 1)))
            z.quad("plain", [q, q + e, q + e + V(0, 0, -0.06), q + V(0, 0, -0.07)], FULL, ORANGE, -np.cross(e, V(0, 0, 1)))
    solid(c - V(0.42, 0.42, 0.03), c + V(0.42, 0.42, 0.12))
    ghillie(Zone("ghillie suit"), -31.0, 10.0, -0.9 + math.pi * 0, 3)
    ghillie(Zone("ghillie suit two"), -22.95, 23.9, 0.7, 4)


def kayaks():
    """Two boats slung under the ceiling."""
    z = Zone("kayaks")
    for x, y, col, deck in ((-27.55, 2.72, (0.78, 0.09, 0.05), (0.90, 0.42, 0.06)), (-26.75, 2.72, (0.05, 0.34, 0.46), (0.62, 0.72, 0.14))):
        n, m, L = 26, 16, 3.9
        zc = 19.95
        rings = []
        for i in range(n + 1):
            t = -1 + 2 * i / n
            w = 0.29 * max(0.0, 1 - abs(t) ** 2.3) ** 0.8 + 0.006
            keel, top = -0.15 + 0.17 * abs(t) ** 3, 0.10 + 0.10 * abs(t) ** 2.2
            top = max(top - 0.0, keel + 0.012)
            rings.append([V(x + math.cos(a) * w, y + ((keel + top) / 2 + (top - keel) / 2 * math.copysign(abs(math.sin(a)) ** 0.8, math.sin(a))), zc + t * L / 2) for a in (math.tau * k / m for k in range(m))])
        for i in range(n):
            for k in range(m):
                q = [rings[i][k], rings[i][(k + 1) % m], rings[i + 1][(k + 1) % m], rings[i + 1][k]]
                mid = sum(q) / 4
                c = V(x, y, mid[2])
                z.quad("paint", q, FULL, deck if k < m // 2 else col, mid - c + V(0, 1e-4, 0))
        z.tube("plain", [V(x + math.cos(a) * 0.21, y + 0.115, zc + 0.15 + math.sin(a) * 0.40) for a in (math.tau * k / 24 for k in range(25))], 0.018, BLACK, 7, False)
        for s in (-1, 1):
            zz = zc + s * 1.05
            z.tube("cloth", [V(x + 0.33 * math.cos(a), y + 0.02 - 0.20 * math.sin(a), zz) for a in (math.pi * k / 12 for k in range(13))], 0.010, BLACK, 6)
            for e in (-1, 1):
                z.tube("cloth", [V(x + e * 0.33, y + 0.02, zz), V(x + e * 0.33, CEIL, zz)], 0.007, BLACK, 5)
        solid((x - 0.26, y - 0.13, zc - 1.7), (x + 0.26, y + 0.13, zc + 1.7), "partition")


def table():
    """Boots and blankets on a trestle by the back."""
    z = Zone("trestle")
    x, zz = -25.1, 20.25
    z.box("wood", (x, 0.76, zz), (1.9, 0.045, 0.85), shade(PINE, 0.7))
    for s in (-1, 1):
        for e in (-1, 1):
            z.box("wood", (x + s * 0.72, 0.37, zz + e * 0.24), (0.05, 0.76, 0.05), PINE, rot(0, e * 0.22), grain="y")
        z.box("wood", (x + s * 0.72, 0.30, zz), (0.04, 0.05, 0.62), PINE, grain="z")
    for k in range(4):
        for u in range(4 + k % 2):
            FOLDED[(k * 2 + u // 2) % 6].put(z, x - 0.72 + k * 0.32, 0.783 + u * 0.040, zz + 0.18, 0)
    for k in range(5):
        for s in (-1, 1):
            BOOTS[k % len(BOOTS)].put(z, x - 0.74 + k * 0.36 + s * 0.062, 0.783, zz - 0.22, 0.12 + s * 0.05)
    for k in range(2):
        ROLLS[k].put(z, x + 0.66, 0.783 + k * 0.14, zz + 0.16, 0, 0.8)
    solid((x - 0.95, 0.70, zz - 0.42), (x + 0.95, 0.80, zz + 0.42))
    for s in (-1, 1):
        solid((x + s * 0.72 - 0.05, 0, zz - 0.34), (x + s * 0.72 + 0.05, 0.70, zz + 0.34))


def main():
    sans, slab, script = sys.argv[1:4]
    styles = ("plain", "yoke", "band")
    globals().update(
        JACKETS=[Item(garment, HUES[i], HUES[(i * 3 + 5) % 10], styles[i % 3]) for i in range(10)],
        SHIRTS=[Item(garment, HUES[i], CREAM, "shirt", 9, 10) for i in (2, 5, 7, 4, 9)], TEE=Item(garment, (0.62, 0.70, 0.76), ORANGE, "shirt"),
        BOOTS=[Item(boot, c, s, h) for c, s, h in (((0.40, 0.23, 0.12), BLACK, True), ((0.62, 0.44, 0.27), (0.30, 0.20, 0.14), True), ((0.16, 0.17, 0.18), (0.75, 0.30, 0.08), False), ((0.28, 0.32, 0.22), BLACK, True), ((0.50, 0.52, 0.54), (0.20, 0.45, 0.60), False), ((0.52, 0.16, 0.10), BLACK, True))],
        PACKS=[Item(pack, c, t, b) for c, t, b in (((0.80, 0.27, 0.06), BLACK, False), ((0.10, 0.26, 0.42), (0.80, 0.55, 0.10), True), ((0.42, 0.52, 0.44), (0.40, 0.26, 0.15), False), ((0.58, 0.08, 0.08), (0.12, 0.12, 0.13), True), ((0.75, 0.58, 0.10), (0.20, 0.20, 0.20), False), ((0.22, 0.26, 0.16), (0.50, 0.42, 0.26), True))],
        CARTONS=[Item(carton, i, 0.18, 0.195, 0.12) for i in range(8)], FLASKS=[Item(flask, c) for c in ((0.08, 0.24, 0.46), (0.62, 0.10, 0.08), (0.12, 0.38, 0.28), (0.85, 0.62, 0.10), (0.78, 0.78, 0.76))],
        LANTERNS=[Item(lantern, c) for c in ((0.58, 0.08, 0.05), (0.10, 0.30, 0.22), (0.12, 0.13, 0.14))], ROLLS=[Item(mat_roll, c) for c in ((0.20, 0.34, 0.46), (0.52, 0.16, 0.10), (0.32, 0.36, 0.20))],
        STUFF=[Item(stuff_sack, c) for c in ((0.42, 0.62, 0.12), (0.22, 0.44, 0.62), (0.50, 0.16, 0.36), (0.86, 0.44, 0.08), (0.16, 0.18, 0.20))], ROPES=[Item(rope, c) for c in ((0.80, 0.30, 0.08), (0.15, 0.42, 0.58), (0.55, 0.62, 0.12))],
        PANS=[Item(pan, c) for c in ((0.10, 0.10, 0.105), (0.32, 0.33, 0.34), (0.12, 0.11, 0.11))], MUGS=[Item(mug, c) for c in (CREAM, (0.10, 0.26, 0.42), (0.58, 0.09, 0.06), (0.14, 0.34, 0.24))],
        FOLDED=[Item(folded, c) for c in ((0.62, 0.20, 0.12), (0.22, 0.30, 0.38), (0.72, 0.64, 0.48), (0.28, 0.34, 0.20), (0.80, 0.52, 0.12), (0.40, 0.40, 0.42))],
        KETTLES=[Item(kettle, (0.55, 0.05, 0.03)), Item(kettle, (0.06, 0.07, 0.08))], GAS=Item(gas_grill),
        CRATE_L=Item(crate, 0.77, 0.49, 0.52), CRATE_M=Item(crate, 0.61, 0.49, 0.52), CRATE_S=Item(crate, 0.40, 0.24, 0.30))
    kit.solids.clear()
    kit.ORIGIN = bk.ORIGIN = AT
    for part in (room, west, east, tent, camp, island, grills, back, kayaks, table):
        part()
    kit.write({"floor": kit.jpeg(kit.oak(1024, 41, 8), 88), "wood": kit.jpeg(kit.oak(512, 21), 88), "slat": kit.jpeg(slatwall(), 90), "brick": kit.jpeg(bricks(), 88), "print": kit.jpeg(prints(sans, slab, script), 92)},
              "scripts/make-embassy-outfitter.py")
    for z in Zone.all:
        print(z.name, sum(len(p[4]) for p in z.parts.values()) // 3, end="; ")
    if "--solids" in sys.argv:
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(kit.solids))


if __name__ == "__main__":
    main()
