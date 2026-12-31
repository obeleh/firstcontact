#!/usr/bin/env python3
"""The inside of the fire station: assets/embassy-fire-station.glb.

    python3 scripts/make-embassy-fire-station.py INTER.ttf SLAB.ttf [--solids FILE]   (numpy and pillow; from the repository root)

An apparatus bay with its walls dressed and its middle clear, so that the fire
engine still fits: mesh racks of turnout gear on one side, breathing apparatus,
tools and lockers on the other, hoses and ladders above them, and pipes, an
exhaust rail and lamps under a white ceiling. Map coordinates. It shares the
tools of make-embassy-workshop.py.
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
spec = importlib.util.spec_from_file_location("workshop", HERE / "make-embassy-workshop.py")
shop = importlib.util.module_from_spec(spec)
spec.loader.exec_module(shop)
kit, V, Y, rot, shade, turned = shop.kit, shop.V, shop.Y, shop.rot, shop.shade, shop.turned
At, UP, drawers, can, coil, tyre = shop.At, shop.UP, shop.drawers, shop.can, shop.coil, shop.tyre
EAST, WEST, NORTH = shop.EAST, shop.WEST, shop.NORTH  # local z into the room from the west, east and south walls
SOUTH = rot(0)
kit.OUT = HERE.parent / "assets" / "embassy-fire-station.glb"
kit.ORIGIN = np.array([37.0, 0.0, 17.0])
kit.MATERIALS = {
    **{k: v for k, v in kit.MATERIALS.items()},
    "cloth": (None, 0, 0.9, None), "band": (None, 0.1, 0.35, None), "brass": (None, 1.0, 0.22, None), "screen": ("print", 0, 0.3, (0.55, 0.55, 0.55)),
}
X0, X1, Z0, Z1, F, CEIL = 32.9, 41.1, 9.4, 24.6, 0.032, 5.0
RED, PALE, DARK, STEEL, GREY, YELLOW = (0.62, 0.05, 0.045), (0.90, 0.90, 0.88), (0.05, 0.052, 0.056), (0.72, 0.73, 0.74), (0.45, 0.47, 0.49), (0.90, 0.70, 0.08)
NAVY, LIME, SILVER, BRASS = (0.065, 0.075, 0.105), (0.80, 0.86, 0.10), (0.80, 0.81, 0.82), (0.72, 0.52, 0.22)
rng = random.Random(1910)

CELLS = {"company": (0, 0, 760, 760), "map": (770, 0, 1240, 330), "roster": (1250, 0, 1536, 400), "smoke": (770, 340, 1010, 680), "screen": (1020, 410, 1536, 700), "photo1": (0, 770, 300, 970), "photo2": (310, 770, 610, 970), "photo3": (620, 770, 920, 970),
         "names": (930, 770, 1536, 1060), "ext": (0, 980, 120, 1080), "air": (130, 980, 330, 1080), "clear": (340, 980, 900, 1080)}


def print_picture(sans, slab):
    img = Image.new("RGB", (1536, 1088), (238, 236, 228))
    d = ImageDraw.Draw(img)
    F_ = lambda s, f=sans: ImageFont.truetype(f, s)  # noqa: E731
    red, gold, ink = (158, 24, 20), (226, 178, 62), (28, 28, 32)

    # The company's shield: a cross with flared arms, axes over a ladder.
    d.rectangle((0, 0, 760, 760), fill=(226, 224, 216))
    cx = cy = 380
    for grow, col in ((14, ink), (0, gold), (-14, red)):
        for k in range(4):
            a = math.pi / 2 * k
            R = lambda u, v: (cx + u * math.cos(a) - v * math.sin(a), cy + u * math.sin(a) + v * math.cos(a))  # noqa: B023,E731
            r = 330 + grow
            edge = [R(r * math.cos(t), r * math.sin(t)) for t in np.linspace(-0.62 - grow * 0.0012, 0.62 + grow * 0.0012, 24)]
            d.polygon([R(60, -64 - grow), *edge, R(60, 64 + grow)], fill=col)
    d.ellipse((190, 190, 570, 570), fill=ink); d.ellipse((202, 202, 558, 558), fill=gold); d.ellipse((216, 216, 544, 544), fill=(238, 234, 222))
    for s in (-1, 1):
        d.line((cx - s * 105, cy + 120, cx + s * 95, cy - 105), fill=(120, 78, 40), width=20)
        d.polygon([(cx + s * 62, cy - 118), (cx + s * 118, cy - 62), (cx + s * 150, cy - 92), (cx + s * 132, cy - 140), (cx + s * 92, cy - 148)], fill=(70, 72, 78))
    d.ellipse((290, 300, 470, 480), fill=red); d.ellipse((300, 310, 460, 470), outline=gold, width=6)
    d.text((cx, cy + 10), "10", font=F_(108, slab), fill=(244, 236, 214), anchor="mm")
    d.text((cx, 112), "ENGINE", font=F_(62, slab), fill=(246, 236, 206), anchor="mm"); d.text((cx, 652), "COMPANY", font=F_(54, slab), fill=(246, 236, 206), anchor="mm")
    for a, t in ((106, "EST."), (654, "1910")):
        d.text((a, cy), t, font=F_(46, slab), fill=(246, 236, 206), anchor="mm")
    # A district map with pins, the roster, a smoke-alarm poster, a dispatch screen.
    x0, y0, x1, y1 = CELLS["map"]
    d.rectangle((x0, y0, x1, y1), fill=(232, 228, 210))
    r = random.Random(4)
    for k in range(9):
        a = x0 + 25 + k * 52
        d.line((a, y0, a + 18, y1), fill=(250, 250, 246), width=11 if k == 4 else 6); d.line((x0, y0 + 14 + k * 38, x1, y0 + 6 + k * 38), fill=(250, 250, 246), width=11 if k == 4 else 6)
    d.rectangle((x0 + 60, y0 + 50, x0 + 150, y0 + 130), fill=(176, 202, 150)); d.line((x1 - 70, y0, x1 - 40, y1), fill=(120, 120, 124), width=5)
    for _ in range(16):
        a, b = r.randint(x0 + 20, x1 - 20), r.randint(y0 + 20, y1 - 20)
        d.ellipse((a - 6, b - 6, a + 6, b + 6), fill=r.choice((red, (30, 80, 160), (40, 130, 60))))
    d.rectangle((x0, y0, x1 - 1, y1 - 1), outline=(90, 90, 92), width=7); d.rectangle((x0 + 7, y0 + 7, x0 + 250, y0 + 42), fill=(250, 248, 240)); d.text((x0 + 16, y0 + 24), "FIRST DUE DISTRICT", font=F_(22), fill=ink, anchor="lm")
    x0, y0, x1, y1 = CELLS["roster"]
    d.rectangle((x0, y0, x1, y1), fill=(246, 246, 242)); d.rectangle((x0, y0, x1, y0 + 54), fill=red); d.text(((x0 + x1) / 2, y0 + 28), "ON DUTY", font=F_(34, slab), fill=(246, 240, 226), anchor="mm")
    for k, (t, c) in enumerate((("CAPTAIN", 0), ("LIEUTENANT", 1), ("DRIVER", 0), ("PUMP", 2), ("LADDER", 1), ("RESCUE", 2), ("MEDIC", 0))):
        y = y0 + 84 + k * 45
        d.text((x0 + 16, y), t, font=F_(21), fill=ink, anchor="lm"); d.line((x0 + 10, y + 21, x1 - 10, y + 21), fill=(180, 180, 178), width=2); d.rectangle((x1 - 92, y - 13, x1 - 16, y + 13), fill=((40, 120, 60), (210, 150, 30), (40, 90, 160))[c])
    x0, y0, x1, y1 = CELLS["smoke"]
    d.rectangle((x0, y0, x1, y1), fill=(228, 112, 28)); d.ellipse((x0 + 55, y0 + 40, x1 - 55, y0 + 170), fill=(248, 246, 240)); d.ellipse((x0 + 95, y0 + 80, x1 - 95, y0 + 130), outline=(150, 150, 150), width=6); d.ellipse((x1 - 82, y0 + 96, x1 - 72, y0 + 106), fill=red)
    for k, t in enumerate(("TEST YOUR", "SMOKE ALARM", "MONTHLY")):
        d.text(((x0 + x1) / 2, y0 + 216 + k * 42), t, font=F_(30, slab), fill=(250, 246, 236), anchor="mm")
    x0, y0, x1, y1 = CELLS["screen"]
    d.rectangle((x0, y0, x1, y1), fill=(12, 18, 28)); d.rectangle((x0, y0, x1, y0 + 44), fill=(150, 24, 22)); d.text((x0 + 16, y0 + 23), "DISPATCH", font=F_(28), fill=(250, 250, 250), anchor="lm"); d.text((x1 - 16, y0 + 23), "10:28", font=F_(28), fill=(250, 250, 250), anchor="rm")
    for k, (a, b, c) in enumerate((("ENGINE 10", "IN QUARTERS", (90, 200, 120)), ("LADDER 4", "ON SCENE", (240, 180, 60)), ("RESCUE 2", "AVAILABLE", (90, 200, 120)), ("CITY MARATHON", "MAIN ST CLOSED", (120, 180, 250)))):
        d.text((x0 + 16, y0 + 78 + k * 48), a, font=F_(25), fill=(230, 234, 240), anchor="lm"); d.text((x1 - 16, y0 + 78 + k * 48), b, font=F_(25), fill=c, anchor="rm"); d.line((x0 + 12, y0 + 102 + k * 48, x1 - 12, y0 + 102 + k * 48), fill=(46, 56, 72), width=2)
    for n, dark in (("photo1", 60), ("photo2", 84), ("photo3", 48)):  # old engines and crews
        a, b, q, e = CELLS[n]
        d.rectangle((a, b, q, e), fill=(206, 196, 174)); d.rectangle((a, b + 140, q, e), fill=(140, 128, 108)); c = (dark, dark - 8, dark - 16)
        d.rectangle((a + 60, b + 88, a + 215, b + 138), fill=c); d.rectangle((a + 60, b + 58, a + 110, b + 90), outline=c, width=6); d.line((a + 100, b + 66, a + 238, b + 78), fill=c, width=6)
        for u in (92, 188):
            d.ellipse((a + u - 24, b + 112, a + u + 24, b + 160), fill=(36, 32, 28)); d.ellipse((a + u - 10, b + 126, a + u + 10, b + 146), fill=(170, 160, 140))
        for u in range(3):
            d.ellipse((a + 236 + u * 15, b + 84, a + 248 + u * 15, b + 98), fill=c); d.rectangle((a + 235 + u * 15, b + 98, a + 249 + u * 15, b + 142), fill=c)
        d.rectangle((a, b, q - 1, e - 1), outline=(250, 248, 240), width=14)
    x0, y0, x1, y1 = CELLS["names"]
    for k, t in enumerate(("REYES", "OKAFOR", "LINDQVIST", "MORETTI", "HAYES", "TANAKA", "BRANDT", "SILVA")):
        a, b = x0 + (k % 2) * 303, y0 + (k // 2) * 72
        d.rectangle((a, b, a + 302, b + 71), fill=(24, 25, 28)); s = 44
        d.text((a + 151, b + 36), t, font=F_(s), fill=(236, 226, 120), anchor="mm")
    d.rectangle((0, 980, 120, 1080), fill=red); d.text((60, 1030), "FIRE", font=F_(38, slab), fill=(250, 246, 240), anchor="mm")
    d.rectangle((130, 980, 330, 1080), fill=(24, 90, 150)); d.text((230, 1014), "BREATHING", font=F_(28), fill=(250, 250, 250), anchor="mm"); d.text((230, 1050), "AIR", font=F_(34), fill=(250, 250, 250), anchor="mm")
    d.rectangle((340, 980, 900, 1080), fill=red); d.text((620, 1031), "KEEP BAY CLEAR", font=F_(56, slab), fill=(250, 246, 240), anchor="mm")
    return img


def floor_picture(slab, w=1104, h=2048):
    """The bay's floor: sealed concrete with tyre marks, red lane lines and the company's name before the doors."""
    ppm = w / 8.2
    g = 0.56 + 0.06 * (kit.noise(w, h, 5, 9, 1) - 0.5) + 0.05 * (kit.noise(w, h, 40, 74, 2) - 0.5) + 0.03 * (np.random.default_rng(1).random((h, w)) - 0.5)
    yy, xx = np.mgrid[0:h, 0:w] / ppm
    for c in (4.1 - 1.02, 4.1 + 1.02):
        g -= 0.085 * np.exp(-((xx - c + 0.05 * np.sin(yy * 0.5)) / 0.17) ** 4) * np.clip(0.35 + kit.noise(w, h, 9, 60, 3), 0, 1) * (yy < 11.4)
    img = np.repeat(g[..., None], 3, 2) * np.array([0.99, 1.0, 1.0])
    for q in (3.8, 7.6, 11.4):  # saw cuts
        img *= (1 - 0.45 * np.exp(-((yy - q) / 0.006) ** 2))[..., None]
    blot, r = kit.noise(w, h, 30, 56, 9) - 0.5, random.Random(6)
    for _ in range(24):
        cx, cy, s = r.uniform(2.4, 5.8), r.uniform(1, 11), r.uniform(0.03, 0.12)
        img *= (1 - 0.30 * np.clip(1.25 - np.hypot(xx - cx, yy - cy) / s - blot * 1.3, 0, 1))[..., None]
    paint, text = Image.new("L", (w, h), 0), Image.new("L", (w, h), 0)
    d, t = ImageDraw.Draw(paint), ImageDraw.Draw(text)
    m = lambda *v: tuple(int(q * ppm) for q in v)  # noqa: E731
    for a in (m(2.22, 0.0, 2.32, 11.9), m(5.88, 0.0, 5.98, 11.9), m(2.22, 11.9, 5.98, 12.0)):
        d.rectangle(a, fill=255)
    f = ImageFont.truetype(slab, int(0.52 * ppm))
    t.text(m(4.1, 1.35), "ENGINE", font=f, fill=255, anchor="mm"); t.text(m(4.1, 2.02), "10", font=f, fill=255, anchor="mm")
    wear = np.clip(1.6 - 2.6 * kit.noise(w, h, 60, 110, 12) * kit.noise(w, h, 7, 12, 13), 0.25, 0.92)
    for mask, col in ((paint, (0.62, 0.07, 0.06)), (text, (0.62, 0.07, 0.06))):
        k = (np.asarray(mask, float) / 255 * wear)[..., None]
        img = img * (1 - k) + np.array(col) * k
    return Image.fromarray((np.clip(img, 0, 1) * 255).astype("u1"))


# ----------------------------------------------------------------- things
def rings(z, mat, c, R, sections, col, n=22, lump=0.0, seed=0.0, cap=True):
    """Cloth: ovals (height, half width, half depth, forward) joined into a soft body."""
    P, N, T = [], [], []
    for i, (y, a, b, f) in enumerate(sections):
        for k in range(n):
            t = math.tau * k / n
            w = 1 + lump * (math.sin(5 * t + seed + 3.1 * y * 4) + 0.6 * math.sin(9 * t - seed * 2 + y * 17))
            P.append(np.asarray(c, float) + R @ V(a * w * math.cos(t), y, f + b * w * math.sin(t)))
    P = np.array(P)
    m = len(sections)
    G = P.reshape(m, n, 3)
    du = np.roll(G, -1, 1) - np.roll(G, 1, 1)
    dv = np.concatenate([G[1:2] - G[:1], G[2:] - G[:-2], G[-1:] - G[-2:-1]])
    Q = np.cross(du, dv)
    Q /= np.maximum(np.linalg.norm(Q, axis=2, keepdims=True), 1e-9)
    mid = G.mean(1, keepdims=True)
    Q *= np.sign((Q * (G - mid)).sum(2).mean())
    for i in range(m - 1):
        for k in range(n):
            a, b = i * n + k, i * n + (k + 1) % n
            T += [(a, b, a + n), (b, b + n, a + n)]
    z._closed(mat, list(P), list(Q.reshape(-1, 3)), col, T)
    if cap:
        for i, s in ((0, 1), (m - 1, 1)):
            z._closed(mat, [mid[i, 0]] + list(G[i]), [R @ V(0, -1 if i == 0 else 1, 0)] * (n + 1), shade(col, 0.5), [(0, k + 1, (k + 1) % n + 1) for k in range(n)])


def helmet(z, c, R, col):
    """A helmet with a long brim behind, a comb and a front shield; `R` turns its front (local z)."""
    dome = [(0.0, 0.122, 0.150, 0.0), (0.045, 0.120, 0.147, 0.0), (0.085, 0.104, 0.128, 0.0), (0.112, 0.074, 0.092, 0.0), (0.126, 0.036, 0.046, 0.0), (0.129, 0.004, 0.005, 0.0)]
    rings(z, "gloss", c, R, dome, col, 24, cap=False)
    rings(z, "gloss", c, R, [(-0.022, 0.150, 0.205, -0.030), (-0.010, 0.158, 0.215, -0.030), (0.004, 0.126, 0.156, -0.004)], col, 28, cap=False)
    rings(z, "plain", c, R, [(-0.022, 0.150, 0.205, -0.030), (-0.018, 0.10, 0.13, 0.0)], DARK, 24, cap=False)
    z.tube("gloss", [c + R @ V(0, 0.030 + 0.105 * math.cos(a), 0.150 * math.sin(a)) for a in np.linspace(-1.25, 1.25, 12)], 0.008, shade(col, 0.85), 6)
    for s in (-1, 1):
        z.tube("gloss", [c + R @ V(s * 0.120 * math.sin(a), 0.020 + 0.105 * math.cos(a), 0.0) for a in np.linspace(0.1, 1.45, 8)], 0.006, shade(col, 0.85), 6)
    z.soft("plain", c + R @ V(0, 0.070, 0.150), (0.082, 0.105, 0.010), 0.004, (0.10, 0.10, 0.11), R @ rot(0, -0.22), 3)
    z.soft("band", c + R @ V(0, 0.076, 0.156), (0.050, 0.050, 0.008), 0.003, (0.85, 0.80, 0.55), R @ rot(0, -0.22), 3)
    z.tube("band", [c + R @ V(0.133 * math.cos(a), 0.012, 0.163 * math.sin(a)) for a in np.linspace(math.pi + 0.3, math.tau - 0.3, 14)], 0.008, LIME, 6)


def coat(q, x, y, d, col, seed, trousers=True):
    """Turnout gear on a hook: a coat with bright bands over a pair of trousers, boots below."""
    z, c, R = q.z, q.p(x, y, d), q.R @ rot(math.pi / 2 + 0.10 * math.sin(seed * 3))  # side on, as it hangs in a rack
    s = lambda y, a, b, f=0.0: (y, a, b, f)  # noqa: E731
    body = [s(-0.92, 0.250, 0.105), s(-0.86, 0.255, 0.108), s(-0.62, 0.238, 0.112), s(-0.36, 0.235, 0.118), s(-0.18, 0.232, 0.110), s(-0.08, 0.190, 0.088), s(-0.02, 0.105, 0.070), s(0.035, 0.085, 0.062), s(0.075, 0.092, 0.068)]
    rings(z, "cloth", c, R, body, col, 26, 0.022, seed)
    at = lambda y: tuple(np.interp(y, [b[0] for b in body], [b[i] for b in body]) for i in (1, 2))  # noqa: E731
    for h in (-0.80, -0.42):
        for u, v, e, m in ((h - 0.036, h + 0.036, 0.0035, LIME), (h - 0.013, h + 0.013, 0.006, SILVER)):
            a, b = at(u), at(v)
            rings(z, "band", c, R, [(u, a[0] + e, a[1] + e, 0.0), (v, b[0] + e, b[1] + e, 0.0)], m, 26, 0.022, seed, cap=False)
    for k in (-1, 1):
        arm = [c + R @ V(k * 0.200, -0.095, 0), c + R @ V(k * 0.262, -0.24, 0.02), c + R @ V(k * 0.275, -0.46, 0.05), c + R @ V(k * 0.262, -0.70, 0.075)]
        z.tube("cloth", arm, [0.072, 0.074, 0.066, 0.058], shade(col, 0.95), 14)
        e = arm[2] + (arm[3] - arm[2]) * 0.55
        u = (arm[3] - arm[2]) / np.linalg.norm(arm[3] - arm[2])
        z.tube("band", [e - u * 0.034, e + u * 0.034], 0.0665, LIME, 14, False); z.tube("band", [e - u * 0.012, e + u * 0.012], 0.0690, SILVER, 14, False)
        z.tube("plain", [arm[3], arm[3] + u * 0.015], 0.050, DARK, 12)
    z.box("plain", c + R @ V(0, -0.45, 0.1185), (0.030, 0.80, 0.006), DARK, R)
    for h in (-0.62, -0.30):
        z.box("cloth", c + R @ V(0.115, h, 0.120), (0.120, 0.130, 0.018), shade(col, 1.15), R)
    if trousers:
        for k in (-1, 1):
            leg = [(-1.36, 0.075, 0.080, 0.0), (-1.30, 0.085, 0.090, 0.0), (-1.12, 0.090, 0.085, 0.0), (-0.88, 0.105, 0.085, 0.0)]
            p = c + R @ V(k * 0.105, 0, 0)
            rings(z, "cloth", p, R, leg, shade(col, 0.85), 16, 0.03, seed + k)
            rings(z, "band", p, R, [(-1.27, 0.090, 0.093, 0.0), (-1.20, 0.092, 0.091, 0.0)], LIME, 16, 0.03, seed + k, cap=False); rings(z, "band", p, R, [(-1.25, 0.0925, 0.0955, 0.0), (-1.222, 0.0935, 0.0945, 0.0)], SILVER, 16, 0.03, seed + k, cap=False)


def boots(q, x, d, turn=0.0):
    for s in (-1, 1):
        R = q.R @ rot(turn)
        p = q.p(x, 0, d) + R @ V(s * 0.062, 0, 0)
        rings(q.z, "rubber", p, R, [(0.018, 0.048, 0.125, 0.055), (0.05, 0.050, 0.125, 0.055), (0.085, 0.047, 0.100, 0.035), (0.13, 0.045, 0.062, 0.0), (0.26, 0.054, 0.060, -0.005), (0.34, 0.060, 0.066, -0.005)], (0.045, 0.045, 0.048), 18, cap=True)
        q.z.soft("rubber", p + R @ V(0, 0.012, 0.055), (0.106, 0.024, 0.260), 0.010, (0.55, 0.45, 0.10), R, 3)
        rings(q.z, "band", p, R, [(0.300, 0.0585, 0.0645, -0.005), (0.325, 0.0600, 0.0660, -0.005)], YELLOW, 18, cap=False)


def rolled(z, c, R, r, w, col):
    """A flat hose rolled up, its coupling on the outside."""
    turns = max(3, int(r / 0.016))
    prof = []
    for k in range(turns):
        a = 0.02 + (r - 0.02) * k / turns
        b = 0.02 + (r - 0.02) * (k + 1) / turns
        prof += [(a + 0.001, w / 2 - 0.005), ((a + b) / 2, w / 2), (b - 0.001, w / 2 - 0.005)]
    turned(z, "cloth", prof[::-1], c, R, col, 30)
    turned(z, "cloth", [(a, -b) for a, b in prof], c, R, col, 30)
    turned(z, "cloth", [(r, -w / 2 + 0.005), (r + 0.002, 0.0), (r, w / 2 - 0.005)], c, R, shade(col, 0.92), 34)
    z.tube("brass", [c + R @ V(r * 0.45, r * 0.93, 0), c + R @ V(r * 0.05, r + 0.030, 0)], 0.030, BRASS, 14)


def cylinder(z, c, R, col, h=0.56, r=0.075):
    """An air cylinder in its harness; local z faces the room."""
    U = R @ UP
    turned(z, "gloss", [(0.0, 0.0), (r * 0.6, 0.004), (r, 0.045), (r, h - 0.10), (r * 0.75, h - 0.045), (0.024, h - 0.015), (0.024, h + 0.02), (0.0, h + 0.02)], c, U, col, 26)
    turned(z, "steel", [(0.020, h + 0.015), (0.020, h + 0.050), (0.0, h + 0.050)], c, U, STEEL, 12)
    turned(z, "plain", [(0.028, h + 0.045), (0.028, h + 0.075), (0.0, h + 0.078)], c, U, DARK, 12)
    for y in (0.13, 0.38):
        turned(z, "plain", [(r + 0.003, y), (r + 0.004, y + 0.035)], c, U, DARK, 26)


# ---------------------------------------------------------------- the room
def shell():
    z = kit.Zone("station shell")
    walls = ((V(X0, 0, Z1), V(X0, 0, Z0), V(1, 0, 0), None), (V(X1, 0, Z0), V(X1, 0, Z1), V(-1, 0, 0), None),
             (V(X1, 0, Z1), V(X0, 0, Z1), V(0, 0, -1), None), (V(X0, 0, Z0), V(X1, 0, Z0), V(0, 0, 1), (2.28, 5.92, 2.80)))
    shop.lining(z, walls, (0.66, 0.67, 0.67), RED)
    z.quad("floor", [V(X0, F, Z1), V(X1, F, Z1), V(X1, F, Z0), V(X0, F, Z0)], [(0, 1), (1, 1), (1, 0), (0, 0)], (1, 1, 1), Y)
    # White tiles in a grid under the roof.
    z.quad("paint", [V(X0, CEIL - 0.012, Z0), V(X1, CEIL - 0.012, Z0), V(X1, CEIL - 0.012, Z1), V(X0, CEIL - 0.012, Z1)], [(0, 0)] * 4, PALE, -Y)
    for k in range(1, 8):
        z.box("paint", (X0 + k * 8.2 / 8, CEIL - 0.017, 17), (0.024, 0.012, Z1 - Z0), (0.70, 0.71, 0.71), faces="xXy")
    for k in range(1, 15):
        z.box("paint", (37, CEIL - 0.0165, Z0 + k * 15.2 / 15), (8.2, 0.012, 0.024), (0.70, 0.71, 0.71), faces="zZy")
    # The channel down the middle of the bay, under gratings.
    z.box("plain", (37, F + 0.0015, 15.6), (0.24, 0.003, 11.2), DARK, faces="Y")
    for s in (-1, 1):
        z.box("steel", (37 + s * 0.125, F + 0.004, 15.6), (0.018, 0.008, 11.2), GREY, faces="xXzZY")
    for k in range(186):
        z.box("steel", (37, F + 0.004, 10.04 + k * 0.060), (0.232, 0.006, 0.020), (0.30, 0.31, 0.32), faces="zZY")
    # Bumper guards in yellow and black at the doorway.
    for x in (35.03, 38.97):
        for k in range(12):
            z.box("paint", (x, F + 0.06 + k * 0.12, 9.47), (0.22, 0.12, 0.10), YELLOW if k % 2 else DARK, faces="xXzZY")


def overhead():
    """Pipes, ducts, the exhaust rail, lamps and reels, all above the engine."""
    z = kit.Zone("station overhead")
    # The sprinkler main is red, its branches black.
    z.tube("paint", [V(X0 + 0.10, F, 24.25), V(X0 + 0.10, 4.62, 24.25), V(X0 + 0.55, 4.70, 24.25), V(X0 + 0.95, 4.70, 24.0), V(X0 + 0.95, 4.70, Z0 + 0.15)], 0.052, RED, 16)
    for y in (0.95, 2.5):
        z.tube("paint", [V(X0 + 0.10, y, 24.25), V(X0 + 0.10, y + 0.09, 24.25)], 0.074, shade(RED, 0.8), 16)
    turned(z, "gloss", [(0.095, -0.006), (0.095, 0.006), (0.080, 0.006), (0.080, -0.006), (0.095, -0.006)], V(X0 + 0.20, 1.45, 24.25), EAST, RED, 24)
    z.tube("steel", [V(X0 + 0.10, 1.45, 24.25), V(X0 + 0.21, 1.45, 24.25)], 0.014, STEEL, 10)
    for q in (10.9, 13.9, 16.9, 19.9, 22.9):
        z.tube("paint", [V(X0 + 0.95, 4.70, q), V(X1 - 0.35, 4.70, q)], 0.026, (0.07, 0.07, 0.075), 12)
        for x in (34.9, 37.0, 39.1):
            z.tube("brass", [V(x, 4.70, q), V(x, 4.61, q)], 0.011, BRASS, 8); turned(z, "brass", [(0.026, 0.0), (0.026, 0.004), (0.0, 0.004)], V(x, 4.605, q), UP, BRASS, 12)
            z.tube("steel", [V(x + 0.3, 4.72, q), V(x + 0.3, CEIL, q)], 0.004, GREY, 5)
    # A round duct on the east side with branches that turn down.
    x, y = X1 - 0.48, 4.36
    z.tube("steel", [V(x, y, Z0 + 0.02), V(x, y, Z1 - 0.02)], 0.20, (0.72, 0.73, 0.74), 28)
    for k in range(17):
        q = Z0 + 0.5 + k * 0.9
        z.tube("steel", [V(x, y, q - 0.012), V(x, y, q + 0.012)], 0.208, (0.63, 0.64, 0.65), 28)
    for q in (12.4, 17.2, 22.0):
        z.tube("steel", [V(x, y, q), V(x - 0.62, y, q), V(x - 0.80, y - 0.06, q), V(x - 0.86, y - 0.22, q), V(x - 0.86, y - 0.40, q)], 0.095, (0.70, 0.71, 0.72), 20)
        turned(z, "steel", [(0.150, -0.02), (0.098, 0.10), (0.090, 0.10), (0.140, -0.02)], V(x - 0.86, y - 0.44, q), UP, STEEL, 24)
    # The exhaust rail: a slotted aluminium box along the bay, a hose that travels on it.
    x, y = 35.05, 3.98
    z.box("steel", (x, y, 16.6), (0.17, 0.20, 13.6), (0.74, 0.75, 0.76)); z.box("plain", (x, y - 0.101, 16.6), (0.035, 0.004, 13.5), DARK)
    z.tube("steel", [V(x, y + 0.12, 16.6), V(x, 4.55, 16.6), V(x, CEIL - 0.03, 16.6)], 0.10, (0.70, 0.71, 0.72), 20)
    for q in (10.4, 13.0, 15.4, 17.8, 20.2, 22.8):
        z.box("steel", (x, y, q), (0.20, 0.23, 0.03), GREY)
        for s in (-1, 1):
            z.tube("steel", [V(x + s * 0.09, y + 0.11, q), V(x + s * 0.20, CEIL - 0.02, q)], 0.006, GREY, 6)
    z.soft("paint", (x, y - 0.17, 20.6), (0.16, 0.12, 0.26), 0.02, YELLOW, n=3)
    hang = [V(x, y - 0.22, 20.6), V(x - 0.02, 3.2, 20.62), V(x - 0.10, 2.35, 20.75), V(x - 0.30, 1.80, 21.10), V(x - 0.62, 1.72, 21.55), V(x - 0.95, 2.05, 21.86), V(x - 1.20, 2.42, 21.95)]
    path = []
    for i in range(len(hang) - 1):
        a, b, c, d = hang[max(i - 1, 0)], hang[i], hang[i + 1], hang[min(i + 2, len(hang) - 1)]
        path += [0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t ** 3) for t in np.linspace(0, 1, 13)[:-1]]
    z.tube("rubber", path, [0.062 + 0.006 * (k % 2) for k in range(len(path))], (0.075, 0.075, 0.08), 16)
    turned(z, "gloss", [(0.066, -0.02), (0.075, 0.05), (0.095, 0.16), (0.088, 0.16), (0.060, 0.04)], hang[-1], rot(-math.pi / 2, 0.75), YELLOW, 24)
    z.tube("steel", [V(X0 + 0.02, 2.62, 21.95), V(X0 + 0.55, 2.62, 21.95), V(X0 + 0.66, 2.56, 21.95)], 0.014, STEEL, 8)  # the bracket it rests on
    # Lamps between the pipes.
    for x in (34.2, 37.0, 39.55):
        for q in (12.4, 15.4, 18.4, 21.4):
            z.soft("paint", (x, 4.36, q), (0.34, 0.09, 1.15), 0.02, (0.80, 0.81, 0.81), n=3); z.box("lamp", (x, 4.3135, q), (0.28, 0.003, 1.07), (1, 1, 1), faces="y")
            for s in (-1, 1):
                z.tube("steel", [V(x, 4.40, q + s * 0.45), V(x, CEIL - 0.01, q + s * 0.45)], 0.004, GREY, 5)
    # Two reels with a yellow socket box on a cord, clear of the engine's roof.
    for q in (12.9, 19.4):
        c = V(38.35, 4.55, q)
        turned(z, "paint", [(0.0, -0.06), (0.17, -0.06), (0.175, -0.045), (0.12, -0.04), (0.12, 0.04), (0.175, 0.045), (0.17, 0.06), (0.0, 0.06)][::-1], c, rot(0), DARK, 26)
        z.box("steel", c + V(0, 0.24, 0), (0.05, 0.36, 0.05), GREY)
        z.tube("rubber", [c + V(0.12, 0, 0), c + V(0.125, -0.6, 0), c + V(0.125, -1.02, 0)], 0.009, DARK, 6)
        z.soft("gloss", c + V(0.125, -1.12, 0), (0.11, 0.20, 0.09), 0.014, YELLOW, n=3); z.box("plain", c + V(0.125, -1.12, -0.0465), (0.06, 0.12, 0.003), (0.30, 0.32, 0.36))
    # A brass pole comes down through a round hatch in the back corner.
    c = V(34.25, 0, 23.35)
    z.tube("brass", [c + Y * F, c + Y * CEIL], 0.040, BRASS, 28)
    turned(z, "rubber", [(0.0, 0.0), (0.55, 0.0), (0.58, 0.012), (0.55, 0.055), (0.05, 0.065)], c + Y * F, UP, (0.10, 0.10, 0.11), 44)
    turned(z, "paint", [(0.545, 0.0565), (0.48, 0.0590)], c + Y * F, UP, YELLOW, 44)
    turned(z, "plain", [(0.50, 0.0), (0.0, 0.0)][::-1], V(c[0], CEIL - 0.024, c[2]), rot(0, math.pi / 2), (0.02, 0.02, 0.022), 40)
    z.tube("steel", [V(c[0] + 0.52 * math.cos(a), CEIL - 0.030, c[2] + 0.52 * math.sin(a)) for a in np.linspace(0, math.tau, 49)], 0.024, STEEL, 10, False)
    kit.solid(c - V(0.04, 0, 0.04), c + V(0.04, CEIL, 0.04), "metal")


def gear():
    """Red mesh racks with turnout gear along the west wall."""
    z = kit.Zone("station gear racks")
    n, w, dep, h = 8, 0.66, 0.56, 1.98
    q = At(z, V(X0 + 0.02, F, 13.55), EAST)  # local x runs towards the doors
    x0 = -n * w / 2
    q.solid(n * w, h, dep, "metal")
    colours = [(0.075, 0.082, 0.115), (0.40, 0.31, 0.16), (0.075, 0.082, 0.115), (0.085, 0.085, 0.09), (0.40, 0.31, 0.16)]
    heads = [YELLOW, (0.06, 0.06, 0.065), RED, YELLOW, (0.88, 0.88, 0.86)]
    for k in range(n + 1):
        x = x0 + k * w
        for d in (0.03, dep):
            q.tube("paint", [(x, 0, d), (x, h, d)], 0.015, RED, 8)
        for y in (0.10, 1.66, h):
            q.tube("paint", [(x, y, 0.03), (x, y, dep)], 0.012, RED, 8)
        for i in range(1, 7):  # the mesh of each side
            q.tube("paint", [(x, 0.10, 0.03 + i * 0.0757), (x, h, 0.03 + i * 0.0757)], 0.0032, RED, 4)
        for i in range(1, 23):
            q.tube("paint", [(x, 0.10 + i * 0.0815, 0.03), (x, 0.10 + i * 0.0815, dep)], 0.0032, RED, 4)
    for y, d in ((0.10, 0.03), (0.10, dep), (1.66, 0.03), (1.66, dep), (h, 0.03), (h, dep)):
        q.tube("paint", [(x0, y, d), (-x0, y, d)], 0.013, RED, 8)
    for i in range(1, 12):  # wire shelf
        q.tube("paint", [(x0, 1.66, 0.03 + i * 0.044), (-x0, 1.66, 0.03 + i * 0.044)], 0.0035, RED, 4)
    for k in range(n):
        x = x0 + (k + 0.5) * w
        a, b, e, g = CELLS["names"]
        u, v = a + (k % 2) * 303, b + (k // 2 % 4) * 72
        W, H = 1536, 1088
        q.box("plain", x, h + 0.005, dep + 0.018, 0.40, 0.10, 0.008, DARK)
        z.quad("print", [q.p(x - 0.19, h - 0.040, dep + 0.0225), q.p(x + 0.19, h - 0.040, dep + 0.0225), q.p(x + 0.19, h + 0.050, dep + 0.0225), q.p(x - 0.19, h + 0.050, dep + 0.0225)],
               [(u / W, (v + 71) / H), ((u + 302) / W, (v + 71) / H), ((u + 302) / W, v / H), (u / W, v / H)], (1, 1, 1), q.R @ V(0, 0, 1))
        q.tube("steel", [(x, 1.62, 0.05), (x, 1.62, 0.28), (x, 1.58, 0.30)], 0.008, STEEL, 8)
        if k == 6:  # one is out on a call: only shoes and a bag stay
            z.soft("cloth", q.p(x, 0.28, 0.30), (0.40, 0.30, 0.34), 0.09, RED, q.R @ rot(0.2), 6); q.tube("cloth", [(x - 0.12, 0.42, 0.30), (x - 0.06, 0.52, 0.30), (x + 0.06, 0.52, 0.30), (x + 0.12, 0.42, 0.30)], 0.013, DARK, 6)
            continue
        coat(q, x + 0.02 * math.sin(k * 5), 1.53, 0.29, colours[k % 5], k * 1.7)
        helmet(z, q.p(x + 0.03 * math.sin(k * 2.2), 1.70, 0.30), q.R @ rot(0.35 * math.sin(k * 3.3)), heads[k % 5])
        boots(q, x - 0.02, 0.30, 0.25 * math.sin(k * 4.0))
    # Ladders on hooks over the racks.
    for j, (y, L) in enumerate(((2.62, 5.4), (3.12, 4.6))):
        for s in (-0.19, 0.19):
            q.box("steel", 0.2 * j, y + s, 0.12, L, 0.065, 0.028, (0.76, 0.77, 0.78))
        for i in range(int(L / 0.30)):
            u = 0.2 * j - L / 2 + 0.17 + i * 0.30
            q.tube("steel", [(u, y - 0.19, 0.12), (u, y + 0.19, 0.12)], 0.014, STEEL, 8)
        for s in (-1, 1):
            u = 0.2 * j + s * L * 0.33
            q.tube("paint", [(u, y - 0.20, 0.0), (u, y - 0.235, 0.09), (u, y - 0.235, 0.17), (u, y - 0.17, 0.19)], 0.012, RED, 8)
            q.box("rubber", 0.2 * j + s * (L / 2 + 0.01), y, 0.12, 0.035, 0.45, 0.034, DARK)


def west_rest():
    """Behind the racks: the hose store, and machines to wash the gear."""
    z = kit.Zone("station hoses")
    q = At(z, V(X0 + 0.02, F, 18.05), EAST)
    for a in (-1.20, 0.0, 1.20):
        for d in (0.03, 0.57):
            q.box("paint", a, 1.05, d, 0.045, 2.10, 0.045, RED)
    q.solid(2.44, 2.12, 0.62, "wood")
    for k, y in enumerate((0.14, 0.66, 1.18, 1.70)):
        for d in (0.10, 0.30, 0.50):
            q.tube("steel", [(-1.20, y, d), (1.20, y, d)], 0.013, STEEL, 8)
        for i in range(12):
            if (k, i) in ((3, 4), (3, 5), (2, 9), (1, 2)):
                continue
            col = ((0.58, 0.55, 0.47), (0.55, 0.10, 0.07), (0.60, 0.57, 0.48), (0.68, 0.56, 0.12))[(i // 3 + k) % 4]
            r = 0.205 + 0.012 * math.sin(i * 7 + k)
            rolled(z, q.p(-1.10 + i * 0.20, y + 0.015 + r, 0.31), EAST @ rot(math.pi / 2) @ rot(0, 0, 0.5 * math.sin(i * 3 + k)), r, 0.085, col)
    for i in range(3):  # nozzles on top
        c = q.p(-0.8 + i * 0.42, 2.10, 0.30)
        turned(z, "gloss", [(0.0, 0.0), (0.045, 0.0), (0.045, 0.05), (0.030, 0.07), (0.030, 0.17), (0.050, 0.21), (0.054, 0.26), (0.040, 0.265), (0.0, 0.25)], c, UP, (RED, YELLOW, (0.12, 0.30, 0.55))[i], 22)
        z.tube("plain", [c + V(0.03, 0.09, 0), c + V(0.13, 0.06, 0), c + V(0.14, 0.13, 0)], 0.012, DARK, 8)
    # Washer and dryer for the gear, on a plinth, with a board above them.
    q = At(z, V(X0 + 0.02, F, 20.55), EAST)
    q.box("plain", 0, 0.05, 0.42, 1.66, 0.10, 0.80, (0.30, 0.31, 0.32))
    q.solid(1.66, 1.32, 0.84, "metal")
    for i, s in enumerate((-0.42, 0.42)):
        z.soft("steel", q.p(s, 0.70, 0.42), (0.80, 1.20, 0.80), 0.02, (0.66, 0.67, 0.68), EAST, 3)
        q.box("plain", s, 1.19, 0.824, 0.72, 0.13, 0.010, DARK); q.box("gloss", s - 0.20, 1.19, 0.830, 0.16, 0.06, 0.006, (0.10, 0.35, 0.20))
        for k in range(3):
            q.turn("steel", [(0.020, 0.0), (0.020, 0.022), (0.0, 0.024)], s + 0.05 + k * 0.10, 1.19, 0.829, STEEL, 16)
        q.turn("steel", [(0.285, 0.0), (0.285, 0.030), (0.262, 0.050), (0.215, 0.052), (0.205, 0.030)], s, 0.68, 0.820, STEEL, 40)
        q.turn("gloss", [(0.207, 0.030), (0.14, 0.012), (0.0, 0.002)], s, 0.68, 0.822, (0.06, 0.075, 0.085), 32)
        q.box("steel", s + (0.27 if i else -0.27), 0.68, 0.872, 0.03, 0.12, 0.03, GREY)
        q.tube("steel", [(s, 1.30, 0.20), (s, 1.75, 0.16), (s, 2.30, 0.10), (s, 2.42, 0.0)], 0.05, (0.70, 0.71, 0.72), 16)
    for k, col in enumerate((LIME, (0.15, 0.35, 0.65), PALE)):  # soap
        z.soft("gloss", q.p(-0.60 + k * 0.19, 1.40, 0.36), (0.15, 0.20, 0.10), 0.02, col, EAST, 4); q.turn("plain", [(0.02, 0.0), (0.02, 0.025), (0.0, 0.026)], -0.60 + k * 0.19, 1.498, 0.36, DARK, 12, UP)
    w = At(z, V(X0 + 0.014, 0, 17), EAST)
    w.box("paint", 0.10 - 1.05, 2.86, 0.012, 1.16, 0.84, 0.024, DARK); w.picture("map", -0.95, 2.86, 0.0255, 1.10, 0.772)
    # A reel of red hose on the wall beside the doors, and the panel that opens them.
    n = At(z, V(X0 + 1.14, 0, Z0 + 0.014), SOUTH)
    n.turn("paint", [(0.0, 0.0), (0.33, 0.0), (0.335, 0.012), (0.17, 0.02), (0.17, 0.16), (0.335, 0.168), (0.33, 0.18), (0.0, 0.18)], -0.20, 1.75, 0.02, RED, 36)
    z.tube("rubber", coil(n.p(-0.20, 1.75, 0.055), (0, 0, 1), 0.21, 5, 0.022, 26), 0.0125, (0.50, 0.04, 0.035), 8); z.tube("rubber", coil(n.p(-0.20, 1.75, 0.058), (0, 0, 1), 0.245, 5, 0.022, 26), 0.0125, (0.52, 0.045, 0.04), 8)
    n.tube("rubber", [(0.05, 1.70, 0.12), (0.10, 1.40, 0.13), (0.08, 1.12, 0.12)], 0.0125, (0.50, 0.04, 0.035), 8); n.tube("brass", [(0.08, 1.13, 0.12), (0.075, 0.97, 0.12)], [0.016, 0.022], BRASS, 12)
    n.box("paint", 0.62, 1.45, 0.05, 0.24, 0.36, 0.10, GREY)
    for k, col in enumerate(((0.10, 0.45, 0.20), YELLOW, RED)):
        n.turn("gloss", [(0.024, 0.0), (0.024, 0.014), (0.0, 0.018)], 0.62, 1.55 - k * 0.095, 0.10, col, 16)
    n.tube("steel", [(0.62, 1.63, 0.05), (0.62, 3.3, 0.04)], 0.012, STEEL, 8)
    n.picture("ext", 0.62, 2.0, 0.006, 0.24, 0.20)
    n.turn("gloss", [(0.0, 0.0), (0.066, 0.004), (0.072, 0.03), (0.072, 0.38), (0.055, 0.44), (0.022, 0.47), (0.022, 0.50), (0.0, 0.50)], 0.88, 0.95, 0.09, RED, 24, UP); n.box("plain", 0.88, 1.47, 0.09, 0.03, 0.045, 0.11, DARK); n.tube("rubber", [(0.90, 1.46, 0.10), (0.965, 1.40, 0.11), (0.965, 1.06, 0.12)], 0.011, DARK, 8)


def east_side():
    """Breathing apparatus, the tool wall over a bench, lockers and bins."""
    z = kit.Zone("station east side")
    q = At(z, V(X1 - 0.02, F, 11.55), WEST)  # local x runs away from the doors
    q.box("paint", 0, 0.06, 0.25, 2.60, 0.12, 0.48, (0.30, 0.31, 0.32))
    for y in (0.16, 1.12):
        q.box("steel", 0, y, 0.24, 2.60, 0.03, 0.44, (0.62, 0.63, 0.64))
        for k in range(8):
            x = -1.13 + k * 0.323
            cylinder(z, q.p(x, y + 0.02, 0.24), q.R, YELLOW if k % 4 != 3 else (0.62, 0.64, 0.66), 0.62)
            q.box("rubber", x, y + 0.36, 0.120, 0.20, 0.44, 0.035, DARK)  # back plate
            for s in (-1, 1):
                q.tube("cloth", [(x + s * 0.055, y + 0.62, 0.14), (x + s * 0.095, y + 0.60, 0.335), (x + s * 0.105, y + 0.36, 0.350), (x + s * 0.080, y + 0.12, 0.28)], 0.012, (0.09, 0.09, 0.10), 6)
            if k % 2 == 0:  # masks hang from every other set
                c = q.p(x + 0.03, y + 0.33, 0.375)
                rings(z, "rubber", c, q.R, [(-0.085, 0.045, 0.030, 0.0), (-0.04, 0.072, 0.045, 0.0), (0.03, 0.080, 0.048, 0.0), (0.085, 0.062, 0.030, 0.0)], DARK, 18)
                z.soft("gloss", c + q.R @ V(0, 0.022, 0.036), (0.112, 0.085, 0.034), 0.016, (0.16, 0.20, 0.23), q.R, 5); turned(z, "plain", [(0.026, 0.0), (0.026, 0.035), (0.0, 0.037)], c + q.R @ V(0, -0.055, 0.034), q.R, GREY, 16)
    for a in (-1.30, 1.30):
        q.box("steel", a, 1.0, 0.24, 0.03, 1.98, 0.46, (0.62, 0.63, 0.64))
    q.box("steel", 0, 1.99, 0.24, 2.60, 0.03, 0.46, (0.62, 0.63, 0.64)); q.solid(2.62, 2.0, 0.47, "metal")
    q.picture("air", 0, 2.24, 0.004, 0.50, 0.25)
    for k in range(5):  # cases on top
        z.soft("gloss", q.p(-0.95 + k * 0.46, 2.10, 0.24), (0.40, 0.18, 0.32), 0.03, ((0.85, 0.42, 0.06), DARK)[k % 2], q.R, 4)
    # The bench with drawers, a board of tools over it.
    b = At(z, V(X1 - 0.02, F, 14.80), WEST)
    drawers(b, -0.85, 0.84, 0.90, 0.60, (1, 1, 1.5, 1.8), RED, castors=False); drawers(b, 0.0, 0.84, 0.90, 0.60, (1, 1, 1, 1, 1.4), RED, castors=False); drawers(b, 0.85, 0.84, 0.90, 0.60, (1, 3.2), RED, castors=False)
    b.box("oak", 0, 0.948, 0.32, 2.62, 0.045, 0.66, (0.78, 0.64, 0.48)); b.solid(2.62, 0.98, 0.64, "wood")
    b.box("plain", 0, 1.80, 0.020, 2.60, 1.30, 0.022, (0.80, 0.80, 0.78))
    for s, col in ((0.0, RED), (0.42, YELLOW), (0.84, RED)):  # axes
        a = -1.10 + s
        b.tube("oak", [(a, 1.28, 0.06), (a + 0.008, 1.60, 0.065), (a, 2.16, 0.06)], [0.017, 0.013, 0.015], (0.80, 0.62, 0.42) if col == RED else (0.95, 0.80, 0.10), 10)
        z.soft("gloss", b.p(a, 2.18, 0.06), (0.085, 0.060, 0.036), 0.008, col, b.R, 3)
        z._closed("steel", [b.p(a + u, 2.18 + v, 0.06 + w) for u, v, w in ((0.04, 0.026, 0.014), (0.04, -0.026, 0.014), (0.155, -0.075, 0.001), (0.155, 0.070, 0.001), (0.04, 0.026, -0.014), (0.04, -0.026, -0.014))], [b.R @ V(0.1, 0, 1)] * 4 + [b.R @ V(0.1, 0, -1)] * 2, (0.66, 0.67, 0.68), [(0, 1, 2), (0, 2, 3)])
        b.tube("gloss", [(a - 0.04, 2.18, 0.06), (a - 0.11, 2.17, 0.06), (a - 0.17, 2.145, 0.06)], [0.017, 0.011, 0.003], col, 8)
    for k in range(2):  # pry bars with a fork and a spike
        a = 0.12 + k * 0.17
        b.tube("steel", [(a, 1.30, 0.06), (a, 2.24, 0.06)], 0.014, (0.22, 0.22, 0.23), 8); b.box("steel", a, 1.27, 0.065, 0.055, 0.10, 0.012, (0.30, 0.30, 0.31)); b.tube("steel", [(a, 2.24, 0.06), (a + 0.09, 2.26, 0.06)], [0.013, 0.003], (0.30, 0.30, 0.31), 8); b.box("steel", a - 0.03, 2.26, 0.06, 0.07, 0.035, 0.05, (0.30, 0.30, 0.31))
    c = 0.62  # bolt cutters
    for s in (-1, 1):
        b.tube("gloss", [(c + s * 0.10, 1.30, 0.05), (c + s * 0.055, 1.62, 0.05), (c + s * 0.018, 1.88, 0.05)], [0.018, 0.013, 0.013], RED, 8); b.tube("steel", [(c + s * 0.018, 1.88, 0.05), (c + s * 0.040, 1.96, 0.05), (c + s * 0.006, 2.06, 0.05)], [0.016, 0.018, 0.006], (0.25, 0.25, 0.26), 8)
    for k in range(4):  # spanners for couplings
        a = 0.88 + k * 0.10
        b.tube("steel", [(a, 1.42, 0.045), (a, 1.78, 0.045), (a + 0.03, 1.84, 0.045), (a + 0.015, 1.90, 0.045), (a - 0.03, 1.88, 0.045)], 0.009, STEEL if k % 2 else BRASS, 8)
    for k in range(3):  # radios charging, a torch in each colour, papers
        z.soft("plain", b.p(-0.95 + k * 0.13, 1.055, 0.20), (0.065, 0.16, 0.045), 0.010, DARK, b.R @ rot(0, -0.15), 3); b.tube("rubber", [(-0.97 + k * 0.13, 1.13, 0.19), (-0.97 + k * 0.13, 1.24, 0.17)], 0.005, DARK, 6)
        b.turn("gloss", [(0.0, 0.0), (0.030, 0.0), (0.024, 0.05), (0.020, 0.17), (0.0, 0.172)], 0.72 + k * 0.12, 0.972, 0.22, (YELLOW, (0.85, 0.42, 0.06), DARK)[k], 16, UP)
    b.box("plain", -0.82, 0.985, 0.20, 0.44, 0.03, 0.16, (0.2, 0.2, 0.21))
    for k in range(3):
        b.box("print", -0.10 + 0.01 * k, 0.9715 + k * 0.0012, 0.36, 0.21, 0.001, 0.29, (0.93, 0.92, 0.88))
    helmet(z, b.p(0.38, 1.00, 0.36), b.R @ rot(-0.4), RED)
    b.box("lamp", 0, 2.475, 0.18, 2.20, 0.012, 0.06, (1, 1, 1)); b.box("paint", 0, 2.50, 0.12, 2.40, 0.04, 0.24, (0.35, 0.36, 0.37))
    # The dispatcher's screen and the duty board.
    w = At(z, V(X1 - 0.014, 0, 17.15), WEST)
    z.soft("plain", w.p(-0.02, 2.62, 0.09), (1.12, 0.66, 0.05), 0.012, DARK, w.R @ rot(0, 0.10), 3); w.box("steel", -0.02, 2.62, 0.035, 0.20, 0.20, 0.07, GREY)
    T = w.R @ rot(0, 0.10)
    a, e, f, g = CELLS["screen"]
    p = w.p(-0.02, 2.62, 0.09) + T @ V(0, 0, 0.0262)
    z.quad("screen", [p + T @ V(-0.53, -0.30, 0), p + T @ V(0.53, -0.30, 0), p + T @ V(0.53, 0.30, 0), p + T @ V(-0.53, 0.30, 0)], [(a / 1536, g / 1088), (f / 1536, g / 1088), (f / 1536, e / 1088), (a / 1536, e / 1088)], (1, 1, 1), T @ V(0, 0, 1))
    w.picture("roster", -0.42, 1.68, 0.006, 0.52, 0.727); w.picture("smoke", 0.28, 1.68, 0.006, 0.48, 0.68)
    # A steel basin under them.
    z.soft("steel", w.p(-0.05, 0.86, 0.27), (0.80, 0.24, 0.50), 0.03, STEEL, w.R, 4); w.box("plain", -0.05, 0.9815, 0.28, 0.66, 0.003, 0.36, (0.28, 0.29, 0.30)); w.tube("steel", [(-0.05, 0.98, 0.06), (-0.05, 1.18, 0.06), (-0.05, 1.23, 0.12), (-0.05, 1.19, 0.21)], 0.012, STEEL, 10); w.tube("steel", [(-0.05, 0.74, 0.22), (-0.05, 0.50, 0.22), (-0.05, 0.48, 0.05)], 0.024, STEEL, 12)
    kit.solid(V(X1 - 0.53, 0.70, 16.70), V(X1, 0.98, 17.50), "metal")
    # Lockers, six doors, and what lies on them.
    k0 = At(z, V(X1 - 0.02, F, 19.45), WEST)
    for k in range(7):
        a = -1.26 + k * 0.42
        k0.box("paint", a, 0.98, 0.25, 0.415, 1.92, 0.48, shade(RED, 0.9)); k0.box("paint", a, 0.98, 0.494, 0.385, 1.86, 0.010, shade(RED, 1.0 + 0.06 * (k % 2)))
        for j in range(5):
            k0.box("plain", a, 1.66 + j * 0.036, 0.4995, 0.20, 0.012, 0.002, DARK)
        k0.box("steel", a + 0.13, 1.05, 0.505, 0.022, 0.12, 0.014, STEEL); k0.box("steel", a, 1.50, 0.500, 0.10, 0.045, 0.003, (0.82, 0.80, 0.70))
    k0.solid(2.94, 1.96, 0.50)
    for k, a in enumerate((-1.0, -0.45, 0.35, 0.95)):
        z.soft("cloth", k0.p(a, 2.06, 0.25), (0.46, 0.22, 0.34), 0.09, ((0.075, 0.082, 0.115), RED, (0.40, 0.31, 0.16), (0.12, 0.13, 0.15))[k], k0.R @ rot(0.15 * (k - 1.5)), 5)
    # Two green bins and traffic cones by the back corner.
    for k in range(2):
        c = V(X1 - 0.40, F, 21.50 + k * 0.68)
        rings(z, "gloss", c, WEST, [(0.10, 0.215, 0.225, 0.02), (0.55, 0.245, 0.270, 0.0), (0.98, 0.270, 0.310, -0.02), (1.02, 0.285, 0.325, -0.02)], (0.06, 0.20, 0.11), 4 * 7)
        z.soft("gloss", c + V(0, 1.045, 0), (0.70, 0.050, 0.60), 0.022, (0.05, 0.17, 0.09), n=4)
        z.tube("plain", [c + V(0.33, 0.96, -0.22), c + V(0.36, 0.98, -0.18), c + V(0.36, 0.98, 0.18), c + V(0.33, 0.96, 0.22)], 0.014, DARK, 8)
        for s in (-1, 1):
            turned(z, "rubber", [(0.0, -0.025), (0.09, -0.025), (0.10, 0.0), (0.09, 0.025), (0.0, 0.025)][::-1], c + V(0.20, 0.10, s * 0.22), rot(0), DARK, 20)
        kit.solid(c - V(0.32, 0, 0.28), c + V(0.34, 1.06, 0.28), "wood")
    # On the wall beside the doors: loops of yellow line, a fan on the floor.
    n = At(z, V(X1 - 1.10, 0, Z0 + 0.014), SOUTH)
    for k in range(3):
        a = -0.62 + k * 0.42
        n.tube("steel", [(a, 2.10, 0.0), (a, 2.10, 0.12), (a, 2.14, 0.13)], 0.010, STEEL, 8)
        for i in range(4):
            z.tube("cloth", [n.p(a + (0.105 + 0.012 * i) * math.sin(t), 1.72 + 0.385 * math.cos(t) - 0.012 * i, 0.035 + 0.021 * i + 0.006 * math.sin(3 * t)) for t in np.linspace(0, math.tau, 34)], 0.011, (YELLOW, (0.80, 0.30, 0.06), PALE)[k], 7, False)
    c = V(X1 - 0.60, F + 0.40, Z0 + 0.42)
    R = rot(-0.35)
    turned(z, "gloss", [(0.30, -0.10), (0.325, -0.09), (0.325, 0.09), (0.30, 0.10), (0.295, 0.0), (0.30, -0.10)][::-1], c, R, RED, 40)
    for r in (0.08, 0.15, 0.22, 0.29):
        z.tube("steel", [c + R @ V(r * math.cos(t), r * math.sin(t), 0.105) for t in np.linspace(0, math.tau, 33)], 0.0035, STEEL, 5, False)
    for k in range(12):
        t = math.tau * k / 12
        z.tube("steel", [c + R @ V(0.04 * math.cos(t), 0.04 * math.sin(t), 0.105), c + R @ V(0.305 * math.cos(t), 0.305 * math.sin(t), 0.100)], 0.0035, STEEL, 5)
    for k in range(7):
        Q = R @ rot(0, 0, math.tau * k / 7) @ rot(0, 0.55)
        z.box("plain", c + R @ rot(0, 0, math.tau * k / 7) @ V(0.155, 0, 0), (0.24, 0.10, 0.006), DARK, Q)
    turned(z, "paint", [(0.0, -0.09), (0.07, -0.09), (0.07, 0.06), (0.0, 0.08)], c, R, GREY, 20)
    for s in (-1, 1):
        z.tube("steel", [c + R @ V(s * 0.24, -0.22, -0.02), c + R @ V(s * 0.26, -0.39, 0.12), c + R @ V(s * 0.26, -0.39, -0.16), c + R @ V(s * 0.24, -0.22, -0.02)], 0.012, STEEL, 8)
    kit.solid(c - V(0.33, 0.40, 0.18), c + V(0.33, 0.33, 0.18), "metal")


def back_wall():
    """The company's shield over a bench, its bell and its pictures."""
    z = kit.Zone("station back wall")
    w = At(z, V(37.0, 0, Z1 - 0.014), NORTH)  # local x runs towards −x
    w.turn("paint", [(0.86, 0.0), (0.86, 0.05), (0.82, 0.062), (0.80, 0.030)], 0, 3.20, 0.0, DARK, 64)
    w.turn("gloss", [(0.80, 0.030), (0.0, 0.030)], 0, 3.20, 0.0, (0.886, 0.878, 0.847), 64)
    w.picture("company", 0, 3.20, 0.033, 1.06, 1.06)
    for k in range(3):
        a = -0.78 + k * 0.78
        w.box("oak", a, 1.98, 0.012, 0.68, 0.47, 0.024, (0.42, 0.28, 0.18)); w.picture(f"photo{k + 1}", a, 1.98, 0.0255, 0.60, 0.40)
    # A long bench with boots under it.
    q = At(z, V(37.0, F, Z1 - 0.02), NORTH)
    for k in range(4):
        q.box("oak", 0, 0.46, 0.08 + k * 0.115, 3.0, 0.035, 0.100, shade((0.72, 0.55, 0.38), 0.94 + 0.04 * (k % 3)))
    for a in (-1.3, 0.0, 1.3):
        q.box("paint", a, 0.22, 0.25, 0.05, 0.44, 0.40, DARK)
    q.solid(3.0, 0.48, 0.50, "wood")
    for a in (-0.95, -0.55, 0.45, 0.95):
        boots(q, a, 0.24, 0.1 * math.sin(a * 9))
    z.soft("cloth", q.p(-0.72, 0.56, 0.26), (0.44, 0.15, 0.32), 0.06, (0.075, 0.082, 0.115), q.R @ rot(0.2), 5); helmet(z, q.p(0.68, 0.505, 0.28), q.R @ rot(0.4), YELLOW)
    # The brass bell on its bracket.
    c = w.p(-1.62, 2.55, 0.26)
    turned(z, "brass", [(0.150, -0.02), (0.158, 0.0), (0.135, 0.05), (0.100, 0.13), (0.085, 0.20), (0.060, 0.235), (0.0, 0.245)], c, UP, BRASS, 40); turned(z, "brass", [(0.145, -0.015), (0.090, 0.12), (0.0, 0.18)][::-1], c, UP, shade(BRASS, 0.5), 32)
    z.lathe("brass", [(0.0, -0.045), (0.022, -0.035), (0.026, -0.015), (0.010, 0.0), (0.008, 0.10)], c, BRASS, 16); z.tube("cloth", [c - Y * 0.04, c - Y * 0.42], 0.008, RED, 8)
    w.tube("steel", [(-1.62, 2.99, 0.0), (-1.62, 2.95, 0.14), (-1.62, 2.80, 0.26)], 0.016, DARK, 10); w.box("oak", -1.62, 2.90, 0.012, 0.22, 0.34, 0.024, (0.42, 0.28, 0.18))
    w.picture("clear", 1.55, 2.55, 0.006, 0.95, 0.17)
    # Extinguishers in a row, cones and a stack of tyres.
    q.box("paint", -2.45, 0.06, 0.20, 1.30, 0.12, 0.36, RED)
    for k in range(5):
        q.turn("gloss", [(0.0, 0.0), (0.075, 0.004), (0.082, 0.03), (0.082, 0.42), (0.060, 0.48), (0.024, 0.51), (0.024, 0.54), (0.0, 0.54)], -2.95 + k * 0.25, 0.12, 0.20, RED if k != 3 else STEEL, 24, UP); q.box("plain", -2.95 + k * 0.25, 0.68, 0.20, 0.03, 0.045, 0.12, DARK); q.box("print", -2.95 + k * 0.25, 0.40, 0.2835, 0.07, 0.10, 0.003, PALE)
    q.solid(1.30, 0.70, 0.38, "metal", -2.45)
    c = V(39.05, F, 23.45)
    for k in range(4):
        z.lathe("gloss", [(0.125, 0.03), (0.030, 0.46), (0.024, 0.46), (0.024, 0.44)], c + Y * 0.055 * k, (0.86, 0.28, 0.04), 22)
        z.box("rubber", c + Y * (0.016 + 0.055 * k), (0.30, 0.030, 0.30), DARK, rot(0.12 * k)) if k == 0 else None
    z.lathe("band", [(0.0885, 0.36), (0.0665, 0.46)], c, PALE, 22); z.lathe("band", [(0.0555, 0.51), (0.0445, 0.56)], c, PALE, 22)
    kit.solid(c - V(0.14, 0, 0.14), c + V(0.14, 0.62, 0.14), "wood")


def main():
    shop.CELLS.clear(); shop.CELLS.update(CELLS)
    for part in (shell, overhead, gear, west_rest, east_side, back_wall):
        part()
    kit.threshold(kit.Zone("station threshold"), 35.2, 38.8, 9.268, F)
    sans, slab = sys.argv[1:3]
    kit.write({"wall": kit.jpeg(shop.wall_picture(), 90), "floor": kit.jpeg(floor_picture(slab), 90), "oak": kit.jpeg(kit.oak(512, 7), 88), "print": kit.jpeg(print_picture(sans, slab), 92)}, "scripts/make-embassy-fire-station.py")
    if "--solids" in sys.argv:
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps(kit.solids), encoding="utf-8")


if __name__ == "__main__":
    main()
