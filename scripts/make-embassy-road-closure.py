#!/usr/bin/env python3
"""The avenue is shut for a race: assets/embassy-crowd-barrier.glb and embassy-marathon-sign.glb.

    python3 scripts/make-embassy-road-closure.py INTER.ttf   (numpy and pillow; from the repository root)

A galvanised crowd barrier, 2.4 m long along x, that the map repeats across
the street, and a yellow notice on two weighted posts that faces z.
"""

import importlib.util
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("bookstore", HERE / "make-embassy-bookstore.py")
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)
V, Y = kit.V, kit.Y
kit.ORIGIN = np.zeros(3)
ZINC, DARK = (0.62, 0.64, 0.65), (0.33, 0.34, 0.35)


def bend(points, r, n=5):
    """Rounds the corners of a path of tube."""
    out = [np.asarray(points[0], float)]
    for a, b, c in zip(points, points[1:], points[2:]):
        a, b, c = (np.asarray(p, float) for p in (a, b, c))
        p, q = b + (a - b) / np.linalg.norm(a - b) * r, b + (c - b) / np.linalg.norm(c - b) * r
        out += [p * (1 - t) ** 2 + b * 2 * t * (1 - t) + q * t * t for t in np.linspace(0, 1, n)]
    return out + [np.asarray(points[-1], float)]


def barrier():
    z = kit.Zone("crowd barrier")
    w, low, high = 1.17, 0.20, 1.10
    z.tube("zinc", bend([V(-w, 0.05, 0), V(-w, high, 0), V(w, high, 0), V(w, 0.05, 0)], 0.13), 0.019, ZINC, 12)
    z.tube("zinc", [V(-w, low, 0), V(w, low, 0)], 0.014, ZINC, 10)
    n = 19
    for i in range(1, n):
        x = -w + 2 * w * i / n
        z.tube("zinc", [V(x, low, 0), V(x, high, 0)], 0.0075, (0.58, 0.60, 0.61), 6, False)
    for s in (-1, 1):
        # Flat feet across the line, turned up a little at both ends.
        x = s * (w - 0.18)
        z.tube("zinc", bend([V(x, low, 0), V(x, 0.02, 0.0)], 0.01), 0.016, ZINC, 10)
        z.tube("zinc", bend([V(x, 0.045, -0.31), V(x, 0.016, -0.26), V(x, 0.016, 0.26), V(x, 0.045, 0.31)], 0.03), 0.016, ZINC, 10)
        # The hook and the eye that join it to the next.
        for y in (0.36, 0.92):
            z.tube("zinc", bend([V(s * w, y, 0), V(s * (w + 0.045), y, 0), V(s * (w + 0.045), y - 0.07 * s, 0)], 0.015), 0.007, DARK, 8)


def notice(font):
    img = Image.new("RGB", (2048, 1024), (250, 200, 12))
    d = ImageDraw.Draw(img)
    F = lambda s: ImageFont.truetype(font, s)
    ink = (18, 18, 20)
    d.rounded_rectangle((26, 26, 2022, 998), 44, outline=ink, width=16)
    for y, text, tall in ((196, "CITY MARATHON", 250), (510, "ROAD CLOSED", 330), (812, "ALL DAY", 250)):
        s = tall
        while F(s).getlength(text) > 1800:
            s -= 2
        d.text((1024, y), text, font=F(s), fill=ink, anchor="mm", stroke_width=s // 26, stroke_fill=ink)
    for y in (346, 672):
        d.rectangle((120, y - 5, 1928, y + 5), fill=ink)
    # Rain has left faint runs from the top edge.
    a = np.asarray(img).astype(float)
    runs = kit.noise(2048, 1024, 150, 3, 8) * kit.noise(2048, 1024, 23, 2, 9)
    a *= (1 - 0.10 * np.clip(runs - 0.35, 0, 1))[..., None]
    return Image.fromarray(a.clip(0, 255).astype("u1"))


def sign():
    z = kit.Zone("marathon sign")
    w, y0, y1 = 2.70, 1.22, 2.57
    z.quad("notice", [V(-w / 2, y0, 0.022), V(w / 2, y0, 0.022), V(w / 2, y1, 0.022), V(-w / 2, y1, 0.022)], [(0, 1), (1, 1), (1, 0), (0, 0)], (1, 1, 1), V(0, 0, 1))
    z.box("zinc", (0, (y0 + y1) / 2, 0.008), (w, y1 - y0, 0.026), (0.70, 0.71, 0.72))
    for y in (y0 + 0.25, y1 - 0.25):
        z.box("zinc", (0, y, -0.016), (w - 0.2, 0.045, 0.022), ZINC)
    for s in (-1, 1):
        x = s * 0.95
        z.tube("zinc", [V(x, 0.03, -0.052), V(x, y1 - 0.06, -0.052)], 0.026, ZINC, 14)
        for y in (y0 + 0.25, y1 - 0.25):
            z.box("zinc", (x, y, -0.052), (0.085, 0.05, 0.062), DARK)
        # A steel cross on the ground under two sandbags.
        z.box("zinc", (x, 0.022, -0.052), (0.06, 0.044, 1.05), ZINC)
        z.box("zinc", (x, 0.020, -0.052), (0.55, 0.040, 0.06), ZINC)
        for t in (-1, 1):
            z.soft("sack", V(x, 0.115, -0.052 + t * 0.30), (0.46, 0.17, 0.27), 0.08, (0.50, 0.44, 0.33), kit.rot(0.2 * t * s), 7)
            z.tube("sack", [V(x - 0.06, 0.185, -0.052 + t * 0.30), V(x + 0.05, 0.20, -0.052 + t * 0.32)], 0.012, (0.40, 0.35, 0.26), 6)


def main():
    out = HERE.parent / "assets"
    font, script = sys.argv[1], "scripts/make-embassy-road-closure.py"
    zinc = (None, 0.75, 0.42, None)
    kit.MATERIALS = {"zinc": zinc}
    kit.OUT = out / "embassy-crowd-barrier.glb"
    barrier()
    kit.write({}, script)
    kit.Zone.all.clear()
    kit.MATERIALS = {"zinc": zinc, "notice": ("notice", 0, 0.45, None), "sack": (None, 0, 0.95, None)}
    kit.OUT = out / "embassy-marathon-sign.glb"
    sign()
    kit.write({"notice": kit.jpeg(notice(font), 90)}, script)


if __name__ == "__main__":
    main()
