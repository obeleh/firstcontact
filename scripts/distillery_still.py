"""The copper pot still, its condenser and the steel spirit receiver (#1028).

scripts/make-distillery-hall.py places them in the fermenting hall. The pieces
are drawn with the helpers of scripts/make-distillery.py, passed in as `d`.
Their finishes are baked here with numpy and Pillow: nothing is photographed or
downloaded. A lathe's u runs to the right as the viewer sees it and its v is
negative, so an image's top row lies at the top of the piece.
"""

import io
import math
import random

import numpy as np
from PIL import Image, ImageDraw

TAU = 2 * math.pi
FRONT = 0.75 * TAU  # the lathe angle that faces local +Z
OXBLOOD = (0.55, 0.12, 0.1)


# ---------------------------------------------------------------- noise
def noise(h, w, rows, cols, seed):
    """Value noise that repeats at every edge, 0 to 1."""
    grid = np.random.default_rng(seed).random((rows, cols), dtype=np.float32)
    y, x = np.arange(h) * rows / h, np.arange(w) * cols / w
    y0, x0 = y.astype(int), x.astype(int)
    fy, fx = y - y0, x - x0
    fy, fx = (fy * fy * (3 - 2 * fy))[:, None], (fx * fx * (3 - 2 * fx))[None]
    y1, x1 = (y0 + 1) % rows, (x0 + 1) % cols
    top = grid[y0][:, x0] * (1 - fx) + grid[y0][:, x1] * fx
    low = grid[y1][:, x0] * (1 - fx) + grid[y1][:, x1] * fx
    return top * (1 - fy) + low * fy


def cloud(h, w, rows, cols, seed, octaves=4):
    total, scale, out = 0.0, 1.0, 0.0
    for k in range(octaves):
        out = out + scale * noise(h, w, rows << k, cols << k, seed + k)
        total, scale = total + scale, scale * 0.5
    return out / total


def ramp(x, lo, hi):
    t = np.clip((x - lo) / (hi - lo), 0, 1)
    return t * t * (3 - 2 * t)


def mix(a, b, t):
    return a + (np.asarray(b, np.float32) - a) * t[..., None]


def jpeg(rgb, quality=90):
    out = io.BytesIO()
    Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8)).save(out, "JPEG", quality=quality, subsampling=0, optimize=True)
    return out.getvalue()


def normals(height, across, up, wrap_v=True):
    """A tangent-space normal map from heights in metres. `across` and `up`
    are the metres one pixel covers."""
    dx = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) / (2 * across)
    dy = (np.roll(height, 1, 0) - np.roll(height, -1, 0)) / (2 * up)
    if not wrap_v:
        dy[0] = dy[-1] = 0
    n = np.stack([-dx, -dy, np.ones_like(dx)], -1)
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    return n * 127.5 + 127.5


def finish(colour, rough, metal, normal, occlusion=None):
    occlusion = np.ones_like(rough) if occlusion is None else occlusion
    orm = np.stack([occlusion, np.clip(rough, 0.05, 1), np.clip(metal, 0, 1)], -1) * 255
    return dict(base=jpeg(colour), orm=jpeg(orm, 88), normal=jpeg(normal, 92))


# ---------------------------------------------------------------- finishes
CLEAN = (250, 196, 148)
WORN = (232, 160, 108)
BROWN = (176, 112, 72)
SOOT = (48, 34, 30)
STRAW = (222, 158, 88)
PLUM = (128, 68, 74)
VERDIGRIS = (104, 146, 124)


def copper(h, w, across, up, oxide, seed, rows, cols):
    """Copper sheet planished by hand: dimples, tarnish and its height."""
    dimples = noise(h, w, rows, cols, seed) + 0.5 * noise(h, w, rows * 2, cols * 2, seed + 1)
    height = 0.00085 * dimples
    fine = cloud(h, w, max(2, rows // 4), max(2, cols // 4), seed + 2, 5)
    tarnish = np.clip(oxide + 0.9 * (fine - 0.5), 0, 1)
    colour = np.full((h, w, 3), CLEAN, np.float32)
    colour = mix(colour, WORN, ramp(tarnish, 0.05, 0.5))
    colour = mix(colour, BROWN, ramp(tarnish, 0.45, 1.0))
    colour *= (0.94 + 0.12 * noise(h, w, rows, cols, seed + 9))[..., None]
    rough = 0.13 + 0.27 * tarnish + 0.06 * (fine - 0.5)
    metal = 1.0 - 0.1 * ramp(tarnish, 0.6, 1.0)
    return colour, rough, metal, height


def body_finish(d, profile, seams, s):
    """The pot, ball and neck in one unwrapped sheet, so that each streak
    starts at the seam or fitting it ran from."""
    h, w = 2048, 2048
    pts = np.array(profile)
    along = np.concatenate([[0], np.cumsum(np.hypot(*np.diff(pts, axis=0).T))])
    length = along[-1]
    l = (1 - (np.arange(h) + 0.5) / h) * length
    y = np.interp(l, along, pts[:, 1])[:, None]
    r = np.maximum(np.interp(l, along, pts[:, 0]), 0.05)[:, None]
    u = ((np.arange(w) + 0.5) / w)[None]
    across, up = TAU * r / w, length / h

    # Streaks run down the sheet, wandering a little.
    streak = 0.6 * noise(h, w, 5, 190, 31) + 0.4 * noise(h, w, 9, 420, 32)
    broad = cloud(h, w, 6, 7, 33, 4)
    oxide = 0.16 + 0.55 * (broad - 0.45)
    oxide = oxide + 0.32 * ramp(-y, -1.15 * s, -0.5 * s)
    step = np.zeros((h, w), np.float32)
    grime = np.zeros((h, w), np.float32)
    edges = [0.0, *(l0 for l0 in np.interp([q * s for q in seams], pts[:, 1], along)), length]
    tones = random.Random(1028)
    for k, (lo, hi) in enumerate(zip(edges, edges[1:])):
        inside = ((l >= lo) & (l < hi))[:, None]
        # A fresh sheet: its own tone, and lap joints up its sides.
        sheets = 5 if k < 3 else 2
        shift = 0.31 * k + 0.07
        cell = u * sheets + shift
        which = np.floor(cell).astype(int) % sheets
        tone = np.array([tones.uniform(-0.09, 0.09) for _ in range(sheets)])[which]
        oxide = oxide + inside * tone
        gap = (cell % 1) / sheets * TAU * r  # metres right of the joint
        step += inside * 0.0022 * (1 - ramp(gap, 0.055, 0.062))
        grime = np.maximum(grime, inside * 0.6 * np.exp(-(((gap - 0.063) / 0.005) ** 2)))
        # Every horizontal joint weeps onto the sheet below it.
        under = (hi - l)[:, None]
        if hi < length:
            reach = 0.16 + 0.55 * streak**2
            run = np.exp(-np.maximum(under, 0) / reach) * ramp(streak, 0.38, 0.75)
            oxide = oxide + inside * 0.34 * run
            grime = np.maximum(grime, inside * np.exp(-((under / 0.035) ** 2)))
        above = (l - lo)[:, None]
        if lo > 0:
            grime = np.maximum(grime, inside * np.exp(-((above / 0.03) ** 2)))
    colour, rough, metal, height = copper(h, w, across, up, oxide, 41, 84, 128)
    # Heat has drawn straw and plum bands over the fire.
    heat = np.clip((1.15 * s - y) / (0.6 * s) + 0.5 * (broad - 0.5), 0, 1.3)
    colour = mix(colour, STRAW, 0.35 * ramp(heat, 0.05, 0.35) * (1 - ramp(heat, 0.35, 0.7)))
    colour = mix(colour, PLUM, 0.4 * ramp(heat, 0.35, 0.65) * (1 - ramp(heat, 0.75, 1.0)))
    sooty = ramp(heat + 0.5 * (streak - 0.5), 0.75, 1.15)
    colour = mix(colour, SOOT, 0.85 * sooty)
    rough, metal = rough + 0.28 * sooty, metal - 0.45 * sooty
    # Grime packed into the joints, green where it stays damp.
    colour = mix(colour, SOOT, 0.72 * grime)
    rough, metal = rough + 0.22 * grime, metal - 0.35 * grime
    damp = ramp(grime, 0.25, 0.8) * ramp(cloud(h, w, 26, 34, 51, 3), 0.56, 0.68)
    colour = mix(colour, VERDIGRIS, 0.75 * damp)
    rough, metal = rough + 0.3 * damp, metal - 0.7 * damp
    # Where hands rub past at chest height the metal stays bright.
    rub = np.exp(-(((u - 0.75) / 0.13) ** 2) - ((y - 1.25 * s) / (0.33 * s)) ** 2) * ramp(broad, 0.3, 0.6)
    colour = mix(colour, CLEAN, 0.45 * rub * (1 - grime))
    rough = rough - 0.1 * rub
    out = finish(colour, rough, metal, normals(height + step, across, up, False), 1 - 0.45 * grime)
    return out, length


def sheet_finish():
    """A metre of the same copper, for pipes, bands and the condenser."""
    n = 1024
    oxide = 0.3 + 0.34 * (cloud(n, n, 3, 3, 61) - 0.45) + 0.2 * (noise(n, n, 4, 60, 62) - 0.5)
    colour, rough, metal, height = copper(n, n, 1 / n, 1 / n, oxide, 63, 20, 20)
    return finish(colour, rough, metal, normals(0.6 * height, 1 / n, 1 / n))


def brass_finish():
    """Handled brass: bright on the swell, brown where the polish never gets."""
    n = 512
    tarnish = ramp(cloud(n, n, 5, 5, 66, 5), 0.38, 0.7)
    colour = mix(np.full((n, n, 3), (238, 202, 122), np.float32), (160, 120, 66), 0.6 * tarnish)
    grain = noise(n, n, 90, 90, 67)
    return finish(colour * (0.92 + 0.12 * grain)[..., None], 0.15 + 0.28 * tarnish + 0.05 * grain, 1 - 0.2 * tarnish, normals(0.0002 * grain, 1 / n, 1 / n))


def steel_finish():
    """A metre of steel plate, brushed round the tank."""
    n = 1024
    brush = 0.5 * noise(n, n, 512, 5, 71) + 0.5 * noise(n, n, 300, 9, 72)
    marks = cloud(n, n, 4, 4, 73)
    runs = ramp(cloud(n, n, 2, 16, 74, 3), 0.55, 0.85)
    colour = np.full((n, n, 3), (214, 217, 220), np.float32)
    colour *= (0.9 + 0.1 * brush + 0.2 * (marks - 0.5) - 0.08 * runs)[..., None]
    rough = 0.2 + 0.08 * brush + 0.14 * (marks - 0.5) + 0.1 * runs
    return finish(colour, rough, np.ones((n, n)), normals(0.00012 * brush, 1 / n, 1 / n))


def brick_finish(round_, tall):
    """The furnace wall: five courses of firebrick, sooted over the door."""
    h, w = 320, 2048
    courses, bricks = 5, 24
    v = ((np.arange(h) + 0.5) / h * courses)[:, None]
    u = ((np.arange(w) + 0.5) / w * bricks)[None]
    row = np.floor(v).astype(int)
    u = (u + 0.5 * (row % 2)) % bricks
    col = np.floor(u).astype(int)
    wob = 0.006 * (cloud(h, w, 10, 64, 81) - 0.5)
    ex = np.minimum(u % 1, 1 - u % 1) * round_ / bricks
    ey = np.minimum(v % 1, 1 - v % 1) * tall / courses
    face = ramp(np.minimum(ex, ey) + wob, 0.004, 0.010)
    tone = np.random.default_rng(82).random((courses, bricks))[row, col]
    grit = cloud(h, w, 40, 256, 83, 3)
    brick = mix(np.full((h, w, 3), (150, 82, 58), np.float32), (186, 124, 88), tone)
    brick = brick * (0.72 + 0.56 * grit)[..., None]
    colour = mix(np.full((h, w, 3), (116, 108, 98), np.float32) * (0.75 + 0.5 * grit)[..., None], (0, 0, 0), np.zeros((h, w)))
    colour = colour + (brick - colour) * face[..., None]
    soot = ramp(0.6 * cloud(h, w, 3, 20, 84) + 0.5 * np.exp(-(((np.arange(w) / w - 0.75) / 0.07) ** 2))[None] + 0.25 * (1 - v / courses), 0.45, 1.0)
    colour = mix(colour, (30, 26, 24), 0.75 * soot)
    height = 0.005 * face + 0.0016 * grit
    return finish(colour, 0.86 + 0.1 * grit, np.zeros((h, w)), normals(height, round_ / w, tall / h, False), 0.55 + 0.45 * face)


# ---------------------------------------------------------------- decals
SHEET = 1024
DECALS = {  # left, top, width, height in the sheet
    "maker": (0, 0, 520, 340),
    "number": (0, 352, 520, 190),
    "hot": (532, 0, 236, 300),
    "gauge": (780, 0, 240, 240),
    "tag": (532, 312, 200, 290),
    "low wines": (0, 556, 420, 84),
    "water": (0, 652, 420, 84),
    "receiver": (0, 748, 520, 190),
    "flame": (780, 252, 236, 236),
    "scale": (752, 500, 56, 500),
}


class Sheet:
    def __init__(self, d):
        self.d = d
        self.colour = Image.new("RGB", (SHEET, SHEET), (120, 120, 120))
        self.metal = Image.new("L", (SHEET, SHEET), 0)
        self.height = Image.new("L", (SHEET, SHEET), 0)
        self.pens = [ImageDraw.Draw(i) for i in (self.colour, self.metal, self.height)]
        self.fonts = {}

    def draw(self, shape, xy, colour, metal=0, height=0, **more):
        for pen, fill in zip(self.pens, (colour, metal, height)):
            getattr(pen, shape)(xy, fill=fill, **more)

    def text(self, line, cx, cy, size, colour, pen=3, metal=0, height=0, font="timesrb", squeeze=1.0, fit=None):
        if font not in self.fonts:
            self.fonts[font] = self.d.hershey(self.d.ROOT / "src" / "fonts" / f"{font}.jhf")
        glyphs = [self.fonts[font][ord(c) - 32] for c in line]
        k = size / 21
        if fit:
            squeeze = min(squeeze, fit / (sum(b - a for a, b, _ in glyphs) * k))
        x = cx - sum(b - a for a, b, _ in glyphs) * k * squeeze / 2
        for a, b, strokes in glyphs:
            for stroke in strokes:
                pts = [(x + (px - a) * k * squeeze, cy + (py + 1.5) * k) for px, py in stroke]
                self.draw("line", pts, colour, metal, height, width=pen, joint="curve")
            x += (b - a) * k * squeeze


def decal_finish(d):
    s = Sheet(d)
    brass, dark = (196, 152, 78), (52, 38, 24)
    # The coppersmith's cast plate: raised letters on a darkened ground.
    x, y, w, h = DECALS["maker"]
    s.draw("rectangle", (x, y, x + w, y + h), brass, 255, 90)
    s.draw("rectangle", (x + 16, y + 16, x + w - 16, y + h - 16), dark, 200, 30)
    s.draw("rectangle", (x + 24, y + 24, x + w - 24, y + h - 24), brass, 255, 90)
    s.draw("rectangle", (x + 30, y + 30, x + w - 30, y + h - 30), dark, 200, 30)
    for line, cy, size, pen in (("J. MORVEN & SONS", 78, 42, 5), ("COPPERSMITHS", 138, 32, 4), ("STRATHDUNMORE", 184, 26, 3),
                                ("No. 1147    1868", 238, 34, 4), ("CHARGE  1850 L", 288, 28, 4)):
        s.text(line, x + w / 2, y + cy, size, brass, pen, 255, 90, fit=w - 96)
    for px, py in ((34, 34), (w - 34, 34), (34, h - 34), (w - 34, h - 34)):
        s.draw("ellipse", (x + px - 11, y + py - 11, x + px + 11, y + py + 11), (150, 112, 58), 255, 140)
    # Vitreous enamel signs, chipped at the screws.
    cream, green = (226, 218, 196), (24, 58, 44)
    for key, top, low in (("number", "SPIRIT STILL", "No. 2"), ("receiver", "SPIRIT RECEIVER", "No. 1    2300 L")):
        x, y, w, h = DECALS[key]
        s.draw("rectangle", (x, y, x + w, y + h), cream, 0, 60)
        s.draw("rectangle", (x + 10, y + 10, x + w - 10, y + h - 10), green, 0, 60)
        s.text(top, x + w / 2, y + 62, 46 if key == "number" else 40, cream, 6, 0, 64, fit=w - 84)
        s.text(low, x + w / 2, y + 134, 46 if key == "number" else 38, cream, 6, 0, 64, fit=w - 120)
        chips = random.Random(key)
        for px in (26, w - 26):
            s.draw("ellipse", (x + px - 15, y + h / 2 - 14, x + px + 13, y + h / 2 + 16), (70, 40, 26), 0, 40)
            s.draw("ellipse", (x + px - 9, y + h / 2 - 9, x + px + 9, y + h / 2 + 9), (150, 140, 126), 255, 110)
        for _ in range(9):
            px, py, q = chips.uniform(0, w), chips.choice((3, h - 3)), chips.uniform(4, 11)
            s.draw("ellipse", (x + px - q, y + py - q / 2, x + px + q, y + py + q / 2), (62, 36, 26), 0, 40)
    # Warning labels.
    yellow, black = (232, 178, 28), (22, 20, 18)
    for key in ("hot", "flame"):
        x, y, w, h = DECALS[key]
        s.draw("rectangle", (x, y, x + w, y + h), yellow)
        s.draw("polygon", [(x + w / 2, y + 12), (x + w - 12, y + 206), (x + 12, y + 206)], black)
        s.draw("polygon", [(x + w / 2, y + 42), (x + w - 38, y + 191), (x + 38, y + 191)], yellow)
        if key == "hot":
            for k in (-1, 0, 1):
                wave = [(x + w / 2 + k * 28 + 8 * math.sin(t / 10 * TAU), y + 100 + t * 6) for t in range(11)]
                s.draw("line", wave, black, width=8, joint="curve")
            s.draw("rectangle", (x + 62, y + 168, x + w - 62, y + 177), black)
            s.text("HOT", x + w / 2, y + 232, 32, black, 6, font="futural")
            s.text("SURFACE", x + w / 2, y + 272, 30, black, 5, font="futural")
        else:
            flame = [(0, 92), (26, 122), (20, 140), (34, 132), (36, 156), (22, 176), (-22, 176), (-36, 154), (-28, 126), (-14, 138), (-12, 112)]
            s.draw("polygon", [(x + w / 2 + a, y + b) for a, b in flame], black)
            s.draw("rectangle", (x + 58, y + 180, x + w - 58, y + 187), black)
            s.text("FLAMMABLE", x + w / 2, y + 220, 22, black, 4, font="futural")
    # The pressure gauge's face.
    x, y, w, h = DECALS["gauge"]
    cx, cy = x + w / 2, y + h / 2
    s.draw("rectangle", (x, y, x + w, y + h), (232, 230, 220))
    for k in range(51):
        a = math.radians(225 - 270 * k / 50)
        inner = 84 if k % 10 == 0 else 92 if k % 5 == 0 else 97
        s.draw("line", [(cx + q * math.cos(a), cy - q * math.sin(a)) for q in (inner, 106)], (150, 24, 18) if k > 38 else black, width=5 if k % 10 == 0 else 3)
        if k % 10 == 0:
            s.text(str(k // 10), cx + 66 * math.cos(a), cy - 66 * math.sin(a), 20, black, 3, font="futural")
    s.text("bar", cx, cy + 48, 20, black, 3, font="futural")
    a = math.radians(225 - 270 * 0.17)
    s.draw("line", [(cx - 24 * math.cos(a), cy + 24 * math.sin(a)), (cx + 88 * math.cos(a), cy - 88 * math.sin(a))], black, width=6)
    s.draw("ellipse", (cx - 11, cy - 11, cx + 11, cy + 11), (70, 62, 50), 255)
    # An inspection tag, filled in by pen.
    x, y, w, h = DECALS["tag"]
    s.draw("rectangle", (x, y, x + w, y + h), (214, 200, 164))
    s.draw("rectangle", (x, y, x + w, y + 64), (150, 34, 28))
    s.draw("ellipse", (x + w / 2 - 9, y + 6, x + w / 2 + 9, y + 24), (40, 34, 30))
    s.text("INSPECTED", x + w / 2, y + 44, 21, (236, 228, 208), 3, font="futural")
    for k, (label, note) in enumerate((("DATE", "12 NOV"), ("BY", "A. Reid"), ("NEXT", "12 MAY"), ("SEAL", "0417"))):
        cy = y + 94 + k * 50
        s.text(label, x + 36, cy, 15, (70, 56, 44), 2, font="futural")
        s.text(note, x + 126, cy - 2, 22, (34, 48, 104), 2, font="futural")
        s.draw("line", [(x + 66, cy + 16), (x + w - 14, cy + 16)], (130, 112, 86), width=2)
    # Pipe bands with the direction of flow.
    for key, line, ground in (("low wines", "LOW WINES", (186, 112, 34)), ("water", "COOLING WATER", (38, 104, 70))):
        x, y, w, h = DECALS[key]
        s.draw("rectangle", (x, y, x + w, y + h), ground)
        s.text(line, x + 172, y + h / 2, 32, (240, 236, 224), 5, font="futural", squeeze=0.95 if key == "low wines" else 0.82)
        s.draw("polygon", [(x + w - 76, y + 30), (x + w - 46, y + 30), (x + w - 46, y + 14), (x + w - 12, y + 42), (x + w - 46, y + 70), (x + w - 46, y + 54), (x + w - 76, y + 54)], (240, 236, 224))
    # A scale beside the receiver's gauge glass.
    x, y, w, h = DECALS["scale"]
    s.draw("rectangle", (x, y, x + w, y + h), (226, 222, 206))
    for k in range(47):
        long = k % 10 == 0
        cy = y + h - 16 - k * 10
        s.draw("line", [(x, cy), (x + (26 if long else 13), cy)], black, width=3)
        if long:
            s.text(str(k // 2), x + 41, cy, 15, black, 2, font="futural")
    colour = np.asarray(s.colour, np.float32)
    metal = np.asarray(s.metal, np.float32) / 255
    wear = cloud(SHEET, SHEET, 12, 12, 91, 5)
    dirt = ramp(wear, 0.52, 0.8)
    colour = mix(colour * (0.88 + 0.16 * noise(SHEET, SHEET, 200, 200, 92))[..., None], (66, 50, 38), 0.42 * dirt)
    rough = 0.42 - 0.06 * metal + 0.3 * dirt
    height = np.asarray(s.height, np.float32) / 255 * 0.004
    return finish(colour, rough, metal * (1 - 0.3 * dirt), normals(height, 0.0007, 0.0007, False))


# ---------------------------------------------------------------- shapes
def rect(key, inset=1):
    x, y, w, h = DECALS[key]
    return (x + inset) / SHEET, (y + inset) / SHEET, (x + w - inset) / SHEET, (y + h - inset) / SHEET


class Turned:
    """A turned shell that fittings can be set on."""

    def __init__(self, d, part, profile):
        self.d, self.part = d, part
        pts = np.array(profile)
        rising = np.concatenate([[True], np.diff(pts[:, 1]) > 1e-6])
        self.y, self.r = pts[rising][:, 1], pts[rising][:, 0]

    def radius(self, y):
        return float(np.interp(y, self.y, self.r))

    def normal(self, th, y):
        e = 0.01
        slope = (self.radius(y + e) - self.radius(y - e)) / (2 * e)
        return self.d.norm((math.cos(th), -slope, -math.sin(th)))

    def at(self, th, y, off=0.0):
        r = self.radius(y)
        return self.d.add((r * math.cos(th), y, -r * math.sin(th)), self.d.mul(self.normal(th, y), off))

    def frame(self, th, y):
        """Axes with Y out of the shell and X along it to the viewer's right."""
        out = self.normal(th, y)
        right = (-math.sin(th), 0.0, -math.cos(th))
        down = self.d.cross(right, out)
        return tuple((right[i], out[i], down[i]) for i in range(3))

    def patch(self, mat, th, y0, y1, width, uv=(0, 0, 1, 1), off=0.004, n=10, edge=None, color=(1, 1, 1)):
        """A plate bent round the shell, `width` metres wide. `edge` names the
        material of its rim."""
        pr = self.part.p(mat)
        ym = (y0 + y1) / 2
        half = width / 2 / self.radius(ym)
        rows = []
        for j in range(n + 1):
            y = y0 + (y1 - y0) * j / n
            rows.append([pr.vert(self.at(a, y, off), self.normal(a, y),
                                 (uv[0] + (uv[2] - uv[0]) * i / n, uv[3] + (uv[1] - uv[3]) * j / n), color)
                         for i, a in ((i, th - half + 2 * half * i / n) for i in range(n + 1))])
        for lo, hi in zip(rows, rows[1:]):
            for i in range(n):
                pr.tri(lo[i], lo[i + 1], hi[i + 1])
                pr.tri(lo[i], hi[i + 1], hi[i])
        if edge:
            loop = [(th - half + 2 * half * i / n, y0) for i in range(n + 1)] + [(th + half, y0 + (y1 - y0) * j / n) for j in range(1, n + 1)]
            loop += [(th + half - 2 * half * i / n, y1) for i in range(1, n + 1)] + [(th - half, y1 - (y1 - y0) * j / n) for j in range(1, n + 1)]
            self.d.tube(self.part, edge, [self.at(a, y, off - 0.002) for a, y in loop], 0.004, 6)

    def rivets(self, mat, places, size=0.011):
        for th, y in places:
            self.d.lathe(self.part, mat, [(size, 0.0), (size * 0.8, size * 0.45), (0.0, size * 0.7)], 7, self.frame(th, y), self.at(th, y))


def flange(d, part, mat, at, axis, r, bolts, thick=0.016, gap=0.006):
    """Two bolted rings on a pipe, with a gasket between them."""
    m = d.basis_from_y(d.norm(axis))
    for lo in (-thick - gap / 2, gap / 2):
        d.lathe(part, mat, [(0.0, lo), (r - 0.003, lo), (r, lo + 0.003), (r, lo + thick - 0.003), (r - 0.003, lo + thick), (0.0, lo + thick)], 36, m, at)
    d.cylinder(part, "iron", r - 0.006, -gap / 2, gap / 2, 28, m, at, caps=False)
    for k in range(bolts):
        a = TAU * (k + 0.5) / bolts
        c = d.add(at, d.apply(m, ((r - 0.022) * math.cos(a), 0, (r - 0.022) * math.sin(a))))
        d.cylinder(part, "brass", 0.011, -thick - gap - 0.008, thick + gap + 0.008, 6, m, c)


def handwheel(d, part, at, axis, r=0.075):
    """A valve's wheel on its stem, `at` the hub."""
    m = d.basis_from_y(d.norm(axis))
    d.ring(part, "paint", r, 0.009, 0.0, 28, 8, m, at, d.const(OXBLOOD))
    d.cylinder(part, "paint", 0.018, -0.012, 0.012, 14, m, at, color=d.const(OXBLOOD))
    d.cylinder(part, "brass", 0.009, -0.09, 0.02, 10, m, at)
    for k in range(5):
        a = TAU * k / 5
        d.tube(part, "paint", [at, d.add(at, d.apply(m, (r * math.cos(a), 0, r * math.sin(a))))], 0.006, 6, color=d.const(OXBLOOD))


def disc(d, part, mat, at, m, r, lift, uv, n=28):
    """A flat round face with its picture upright: local -Z is up."""
    pr = part.p(mat)
    out = d.apply(m, (0, 1, 0))
    u, v = (uv[0] + uv[2]) / 2, (uv[1] + uv[3]) / 2
    hub = pr.vert(d.add(at, d.mul(out, lift)), out, (u, v), (1, 1, 1))
    rim = []
    for k in range(n + 1):
        a = TAU * k / n
        rim.append(pr.vert(d.add(at, d.apply(m, (r * math.cos(a), lift, -r * math.sin(a)))), out,
                           (u + (uv[2] - uv[0]) / 2 * math.cos(a), v - (uv[3] - uv[1]) / 2 * math.sin(a)), (1, 1, 1)))
    for a, b in zip(rim, rim[1:]):
        pr.tri(hub, a, b)


def pipe(d, part, mat, path, radius, seg=18):
    d.tube(part, mat, path, radius, seg)


# ---------------------------------------------------------------- pieces
SEAMS = (0.98, 1.72, 2.36, 2.94)
BODY = [
    (0.0, 0.47), (0.80, 0.47), (1.12, 0.58), (1.31, 0.86), (1.375, 1.25), (1.365, 1.62), (1.27, 2.0),
    (1.08, 2.32), (0.82, 2.58), (0.60, 2.78), (0.50, 2.94), (0.53, 3.06), (0.62, 3.24), (0.64, 3.38), (0.60, 3.54),
    (0.47, 3.72), (0.385, 3.95), (0.315, 4.4), (0.26, 4.85), (0.235, 5.15),
]


def body_profile(d, s):
    return [p for p in d.smooth([(r * s, y * s) for r, y in BODY], 5)]


def pot_still(d, name, s, arm_to, length):
    """A hand-beaten pot still on a brick furnace, its swan neck and a lyne
    arm that turns down into the condenser's head at `arm_to`."""
    part = d.Part(name)
    profile = body_profile(d, s)
    shell = Turned(d, part, profile)
    d.lathe(part, "still", profile, 96, v_scale=-1 / length)
    # Strap joints with their rivets, and a row up each lap.
    for k, seam in enumerate(SEAMS[:3]):
        y, r = seam * s, shell.radius(seam * s)
        d.lathe(part, "sheet", [shell_at(shell, y + e, off) for e, off in ((-0.03, 0.0), (-0.028, 0.006), (0.028, 0.006), (0.03, 0.0))], 96, u_wrap=7.0, color=d.const((0.86, 0.8, 0.76)))
        count = int(TAU * r / 0.105)
        for e in (-0.015, 0.015):
            shift = 0.5 if e > 0 else 0.0
            for j in range(count):
                th = TAU * (j + shift) / count
                d.lathe(part, "sheet", [(0.0095, 0.0), (0.0075, 0.004), (0.0, 0.0065)], 6, shell.frame(th, y + e), shell.at(th, y + e, 0.0055), d.const((0.95, 0.86, 0.8)))
    edges = [0.62, *SEAMS[:3]]
    for k, (lo, hi) in enumerate(zip(edges, edges[1:])):
        for j in range(5):
            th = (j - 0.31 * k - 0.07) / 5 * TAU
            rows = int((hi - lo) * s / 0.085)
            places = [(th + 0.03 / shell.radius(y), y) for y in ((lo + 0.07 + (hi - lo - 0.12) * i / max(1, rows - 1)) * s for i in range(rows))]
            shell.rivets("sheet", places, 0.0095)
    # The ball is bolted to the pot, and the neck to the ball.
    for y, n in ((SEAMS[3], 16), (3.95, 12)):
        flange(d, part, "sheet", (0, y * s, 0), (0, 1, 0), shell.radius(y * s) + 0.05, n)

    # A brick furnace with its coping, ash door and damper.
    r, top = 1.02 * s, 0.5 * s
    d.lathe(part, "firebrick", [(r, 0.0), (r, top)], 72, v_scale=-1 / top)
    d.lathe(part, "stone", [(r - 0.02, top - 0.012), (r + 0.03, top - 0.012), (r + 0.036, top - 0.004), (r + 0.036, top + 0.03), (r + 0.028, top + 0.038), (0.72 * s, top + 0.045)], 72, color=d.const((0.4, 0.37, 0.34)))
    for y in (0.07 * s, 0.43 * s):
        d.lathe(part, "iron", [(r, y - 0.02), (r + 0.006, y - 0.02), (r + 0.006, y + 0.02), (r, y + 0.02)], 72)
    wall = Turned(d, part, [(r, 0.0), (r, top)])
    wall.patch("iron", FRONT, 0.05 * s, 0.45 * s, 0.44, off=0.016, edge="iron")
    wall.patch("iron", FRONT, 0.1 * s, 0.4 * s, 0.32, off=0.03, edge="iron", color=(0.8, 0.78, 0.76))
    for y in (0.16 * s, 0.34 * s):
        a, b = wall.at(FRONT - 0.2, y, 0.036), wall.at(FRONT + 0.16, y, 0.036)
        d.tube(part, "iron", [a, wall.at(FRONT, y, 0.04), b], 0.009, 8)
        d.cylinder(part, "iron", 0.014, -0.03, 0.03, 10, t=wall.at(FRONT - 0.23, y, 0.032))
    d.tube(part, "brass", [wall.at(FRONT + 0.15, 0.25 * s, q) for q in (0.03, 0.065)], 0.008, 8)
    d.cylinder(part, "brass", 0.02, -0.035, 0.035, 14, t=wall.at(FRONT + 0.15, 0.25 * s, 0.07))

    # The manway on the shoulder: a collar, and a hinged door dogged shut.
    th, y = FRONT + 0.42, 2.02 * s
    m, at = shell.frame(th, y), shell.at(th, y, -0.02)
    d.lathe(part, "sheet", [(0.215, 0.0), (0.2, 0.03), (0.19, 0.07), (0.225, 0.075), (0.225, 0.092), (0.0, 0.092)], 40, m, at)
    d.lathe(part, "brass", d.smooth([(0.218, 0.094), (0.218, 0.108), (0.19, 0.113), (0.1, 0.117), (0.0, 0.118)], 3), 40, m, at)
    d.ring(part, "brass", 0.158, 0.008, 0.116, 40, 8, m, at)
    d.lathe(part, "brass", d.smooth([(0.058, 0.116), (0.05, 0.13), (0.02, 0.136), (0.0, 0.137)], 3), 24, m, at)
    for k in range(6):
        a = TAU * k / 6
        d.tube(part, "brass", [d.add(at, d.apply(m, (q * math.cos(a), 0.117, q * math.sin(a)))) for q in (0.05, 0.155)], 0.008, 8)
    for k in range(6):
        a = TAU * (k + 0.5) / 6
        c = d.add(at, d.apply(m, (0.2 * math.cos(a), 0, 0.2 * math.sin(a))))
        d.cylinder(part, "iron", 0.012, 0.06, 0.15, 8, m, c)
        d.cylinder(part, "iron", 0.021, 0.11, 0.13, 6, m, c)
        d.tube(part, "iron", [d.add(c, d.apply(m, (q * math.sin(a), 0.147, -q * math.cos(a)))) for q in (-0.034, 0.034)], 0.0065, 6)
    d.tube(part, "iron", [d.add(at, d.apply(m, (q, 0.112, -0.235))) for q in (-0.07, 0.07)], 0.012, 10)
    d.tube(part, "iron", [d.add(at, d.apply(m, p)) for p in ((-0.055, 0.115, 0.0), (-0.055, 0.17, 0.0), (0.055, 0.17, 0.0), (0.055, 0.115, 0.0))], 0.008, 8)

    # One sight glass in the neck, lit from a port behind it.
    for th in (FRONT + 0.1, FRONT + 0.1 + math.pi):
        y = 4.28 * s
        m, at = shell.frame(th, y), shell.at(th, y, -0.03)
        d.lathe(part, "sheet", [(0.085, 0.0), (0.08, 0.05), (0.098, 0.052), (0.098, 0.066)], 28, m, at)
        d.lathe(part, "brass", [(0.098, 0.066), (0.098, 0.08), (0.066, 0.082), (0.062, 0.074)], 28, m, at)
        d.cylinder(part, "glass", 0.064, 0.05, 0.074, 24, m, at, color=d.const((0.16, 0.12, 0.08)))
        for k in range(6):
            a = TAU * k / 6
            d.cylinder(part, "brass", 0.008, 0.07, 0.09, 6, m, d.add(at, d.apply(m, (0.083 * math.cos(a), 0, 0.083 * math.sin(a)))))

    # The gauge on its siphon, and the air valve that keeps the pot from
    # collapsing as it cools.
    th, y = FRONT - 0.34, 2.2 * s
    foot, out = shell.at(th, y, -0.01), shell.normal(th, y)
    flat = d.norm((math.cos(th), 0, -math.sin(th)))
    knee = d.add(foot, d.mul(out, 0.07))
    hub = d.add(d.add(knee, (0, 0.15, 0)), d.mul(flat, 0.05))
    d.cylinder(part, "brass", 0.03, 0.0, 0.02, 6, d.basis_from_y(out), shell.at(th, y))
    d.tube(part, "brass", [foot, knee, d.add(knee, (0, 0.06, 0)), d.sub(hub, (0, 0.07, 0)), hub], 0.011, 10)
    right = d.cross((0, 1, 0), flat)
    face = tuple((right[i], flat[i], (0, -1, 0)[i]) for i in range(3))
    d.lathe(part, "brass", [(0.0, -0.02), (0.07, -0.02), (0.078, -0.012), (0.08, 0.022), (0.072, 0.026), (0.068, 0.018)], 32, face, hub)
    disc(d, part, "decal", hub, face, 0.07, 0.016, rect("gauge"))
    th, y = FRONT - 0.95, 2.3 * s
    at, out = shell.at(th, y, -0.01), shell.normal(th, y)
    d.cylinder(part, "brass", 0.055, 0.0, 0.022, 24, d.basis_from_y(out), at)
    tip = d.add(at, d.mul(out, 0.06))
    d.tube(part, "brass", [at, tip, d.add(tip, (0, 0.05, 0))], 0.026, 14)
    d.lathe(part, "brass", d.smooth([(0.03, 0.04), (0.05, 0.07), (0.05, 0.13), (0.034, 0.16), (0.016, 0.175), (0.0, 0.178)], 3), 24, t=tip)
    d.tube(part, "iron", [d.add(tip, (0, 0.17, 0)), d.add(d.add(tip, (0, 0.18, 0)), d.mul(right, 0.16))], 0.007, 8)
    d.cylinder(part, "iron", 0.028, -0.025, 0.025, 14, d.basis_from_y(right), d.add(d.add(tip, (0, 0.18, 0)), d.mul(right, 0.16)))

    # The discharge cock over the furnace, with a drip under its flange.
    th, y = FRONT + 0.78, 0.74 * s
    at = shell.at(th, y, -0.03)
    flat = (math.cos(th), 0, -math.sin(th))
    q = lambda k, dy=0.0: d.add(at, d.add(d.mul(flat, k), (0, dy, 0)))
    d.tube(part, "sheet", [q(0.0), q(0.11)], 0.042, 18)
    flange(d, part, "brass", q(0.1), flat, 0.082, 6, 0.012)
    d.lathe(part, "brass", d.smooth([(0.036, 0.12), (0.055, 0.15), (0.058, 0.18), (0.05, 0.21), (0.036, 0.235)], 3), 24, d.basis_from_y(flat), at)
    d.tube(part, "brass", [q(0.22), q(0.27), q(0.305, -0.02), q(0.315, -0.07), q(0.315, -0.13)], 0.03, 16)
    d.cylinder(part, "brass", 0.026, 0.03, 0.09, 14, t=q(0.18))
    handwheel(d, part, q(0.18, 0.135), (0, 1, 0))

    # What the coppersmith, the excise and the insurers left on it.
    shell.patch("decal", FRONT - 0.1, 1.2 * s, 1.52 * s, 0.39, rect("maker"), 0.007, edge="brass")
    shell.patch("decal", FRONT - 0.72, 1.24 * s, 1.43 * s, 0.415, rect("number"), 0.007, edge="iron")
    shell.patch("decal", FRONT + 0.44, 1.22 * s, 1.5 * s, 0.176, rect("hot"), 0.0025)

    # The swan neck and lyne arm, flanged at both ends.
    top = (0.0, BODY[-1][1] * s, 0.0)
    flat = d.norm((arm_to[0], 0, arm_to[2]))
    rn, ra = BODY[-1][0] * s, 0.125 * s
    lift, bend = d.add(top, (0, 0.06, 0)), 0.26
    path = [d.sub(top, (0, 0.02, 0)), lift]
    path += d.arc(d.add(lift, d.mul(flat, bend)), bend, math.pi, 0.62 * math.pi, 8, (flat, (0, 1, 0)))[1:]
    crown = d.arc(d.add(lift, d.mul(flat, bend)), bend, 0.62 * math.pi, 0.3 * math.pi, 7, (flat, (0, 1, 0)))[1:]
    path += crown
    fall = d.add(arm_to, (0, 0.34, 0))
    start = path[-1]
    slope = d.norm(d.sub(fall, start))
    near = d.sub(fall, d.mul(slope, 0.16))
    path += [d.lerp(start, near, k / 8) for k in range(1, 9)]
    for k in range(1, 7):  # round the last corner to plumb
        t = k / 6
        path.append(d.lerp(d.lerp(near, fall, t), d.lerp(fall, d.sub(fall, (0, 0.16, 0)), t), t))
    path.append(d.add(arm_to, (0, -0.02, 0)))
    grow = lambda k: ra + (rn - ra) * max(0.0, 1 - k / 9) ** 1.2
    pipe(d, part, "sheet", path, [grow(k) for k in range(len(path))], 28)
    flange(d, part, "sheet", top, (0, 1, 0), rn + 0.045, 10)
    flange(d, part, "sheet", d.lerp(start, near, 0.3), slope, ra + 0.045, 8)
    label(d, part, "low wines", d.lerp(start, near, 0.5), slope, ra + 0.002, 0.36)
    return part


def shell_at(shell, y, off):
    """The profile point `off` metres proud of the shell."""
    n = shell.normal(0.0, y)
    return shell.radius(y) + off * n[0], y + off * n[1]


def label(d, part, key, at, along, r, length):
    """A band of lettering half round a pipe, facing local +Z and read along
    its flow."""
    y = d.norm(along)
    face = d.norm(d.sub((0, 0, 1), d.mul(y, y[2])))
    # With the flow to the right, the letters' tops point this way.
    over = d.cross(face, y)
    u0, v0, u1, v1 = rect(key)
    pr = part.p("decal")
    half = length * DECALS[key][3] / DECALS[key][2] / 2 / r
    rows = []
    for j in range(9):
        a = -half + 2 * half * j / 8
        out = d.add(d.mul(face, math.cos(a)), d.mul(over, math.sin(a)))
        rows.append([pr.vert(d.add(at, d.add(d.mul(out, r), d.mul(y, (e - 0.5) * length))), out,
                             (u0 + (u1 - u0) * e, v1 + (v0 - v1) * j / 8), (1, 1, 1)) for e in (0.0, 1.0)])
    for lo, hi in zip(rows, rows[1:]):
        pr.tri(lo[0], lo[1], hi[1])
        pr.tri(lo[0], hi[1], hi[0])


def condenser(d, name, h, r):
    """A shell and tube condenser: bolted heads, riveted seam, water and low
    wines pipes. Its head takes the lyne arm at the height `h + 0.08`."""
    part = d.Part(name)
    lo, hi = 0.46, h - 0.16
    shell = Turned(d, part, [(r, lo), (r, hi)])
    d.lathe(part, "sheet", [(r, lo), (r, hi)], 48, u_wrap=2.0, v_scale=-1)
    for y in (lo, hi):
        flange(d, part, "sheet", (0, y, 0), (0, 1, 0), r + 0.045, 14)
    d.lathe(part, "sheet", d.smooth([(0.0, lo - 0.16), (r * 0.5, lo - 0.14), (r * 0.9, lo - 0.07), (r, lo)], 4), 48, u_wrap=2.0)
    d.lathe(part, "sheet", d.smooth([(r, hi), (r * 0.94, hi + 0.06), (r * 0.66, hi + 0.14), (0.13, hi + 0.18), (0.105, hi + 0.24)], 4), 48, u_wrap=2.0)
    flange(d, part, "sheet", (0, h + 0.08, 0), (0, 1, 0), 0.15, 8)
    for y in (lo + 0.62, lo + 1.42):
        d.lathe(part, "sheet", [(r, y - 0.028), (r + 0.006, y - 0.026), (r + 0.006, y + 0.026), (r, y + 0.028)], 48, u_wrap=2.0, color=d.const((0.86, 0.8, 0.76)))
        for j in range(18):
            th = TAU * j / 18
            d.lathe(part, "sheet", [(0.009, 0.0), (0.007, 0.004), (0.0, 0.006)], 6, shell.frame(th, y), shell.at(th, y, 0.0055))
    shell.rivets("sheet", [(FRONT + 0.95, lo + 0.1 + 0.08 * k) for k in range(int((hi - lo - 0.14) / 0.08))], 0.0085)
    for k in range(3):
        a = TAU * k / 3 + 0.4
        x, z = (r + 0.005) * math.cos(a), -(r + 0.005) * math.sin(a)
        d.tube(part, "iron", [(x, 0.0, z), (x, lo + 0.2, z)], 0.024, 10)
        d.cylinder(part, "iron", 0.055, 0.0, 0.014, 16, t=(x, 0, z))
        d.cylinder(part, "iron", 0.036, lo + 0.13, lo + 0.17, 12, t=(x, 0, z))
    # Cooling water in low and out high, each with a valve.
    low, high = lo + 0.26, hi - 0.24
    d.tube(part, "sheet", [(r * 0.9, low, 0), (r + 0.2, low, 0), (r + 0.255, low - 0.02, 0), (r + 0.275, low - 0.075, 0), (r + 0.275, 0.0, 0)], 0.034, 14)
    d.tube(part, "sheet", [(-r * 0.9, high, 0), (-r - 0.17, high, 0), (-r - 0.23, high + 0.02, 0), (-r - 0.25, high + 0.08, 0), (-r - 0.25, d.CEILING - 0.3, 0)], 0.038, 14)
    flange(d, part, "brass", (r + 0.1, low, 0), (1, 0, 0), 0.072, 6, 0.01)
    flange(d, part, "brass", (-r - 0.1, high, 0), (1, 0, 0), 0.078, 6, 0.01)
    flange(d, part, "brass", (-r - 0.25, high + 0.75, 0), (0, 1, 0), 0.078, 6, 0.01)
    d.lathe(part, "brass", d.smooth([(0.034, 0.3), (0.052, 0.33), (0.052, 0.39), (0.034, 0.42)], 3), 20, t=(r + 0.275, 0, 0))
    d.cylinder(part, "brass", 0.02, 0.0, 0.08, 12, d.rot_x(math.pi / 2), (r + 0.275, 0.36, 0.02))
    handwheel(d, part, (r + 0.275, 0.36, 0.13), (0, 0, 1), 0.062)
    label(d, part, "water", (-r - 0.25, high + 0.42, 0), (0, 1, 0), 0.04, 0.34)
    # A thermometer in the shell, and the tag from the last inspection.
    y = lo + 1.02
    m, at = shell.frame(FRONT, y), shell.at(FRONT, y)
    d.cylinder(part, "brass", 0.02, 0.0, 0.03, 12, m, at)
    d.box(part, "brass", d.add(at, (0, 0.1, 0.03)), (0.05, 0.26, 0.018))
    d.box(part, "paint", d.add(at, (0, 0.11, 0.04)), (0.034, 0.2, 0.004), color=d.const((0.92, 0.9, 0.83)))
    d.box(part, "paint", d.add(at, (0, 0.07, 0.043)), (0.006, 0.12, 0.003), color=d.const(OXBLOOD))
    shell.patch("decal", FRONT + 0.3, lo + 1.56, lo + 1.75, 0.13, rect("tag"), 0.004)
    return part


def dress_receiver(d, part, r, h, turned):
    """Signs on the steel receiver, on the side `turned` that faces the room."""
    leg = 0.55
    shell = Turned(d, part, [(r, leg + 0.3), (r, leg + h)])
    shell.patch("decal", turned, leg + 0.98, leg + 1.18, 0.55, rect("receiver"), 0.008, edge="iron")
    shell.patch("decal", turned - 0.62, leg + 0.92, leg + 1.14, 0.22, rect("flame"), 0.004)
    shell.patch("decal", 0.11, leg + 0.55, leg + h - 0.25, 0.07, rect("scale"), 0.004)


def finishes(d, s):
    """Every baked finish as material entries and their images, and the length
    of the still's profile that its sheet is wrapped along."""
    body, length = body_finish(d, body_profile(d, s), SEAMS, s)
    sets = {
        "still": body, "sheet": sheet_finish(), "plate": steel_finish(), "brass": brass_finish(),
        "firebrick": brick_finish(TAU * 1.02 * s, 0.5 * s), "decal": decal_finish(d),
    }
    images, materials = {}, {}
    for name, maps in sets.items():
        for kind, data in maps.items():
            images[f"{name} {kind}"] = data
        materials[name] = dict(color=(1.0, 1.0, 1.0), metallic=1.0, roughness=1.0, texture=f"{name} base", orm=f"{name} orm", normal=f"{name} normal")
    return materials, images, length
