#!/usr/bin/env python3
"""Draws assets/embassy-lawn.jpg: a tileable patch of closely mown turf for
the Embassy's lawns, 1.6 m square.

Run from the repository root: uv run --with numpy --with pillow
scripts/make-lawn-texture.py

Blades are drawn from the shaded thatch up, each a little brighter than the
ones beneath. The game lights and darkens the stripes and the worn patches
with vertex colours, so the picture itself stays even. Strokes wrap at the
edges, so it tiles.
"""
import math
import random

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

SIZE = 1024
SCALE = 2  # drawn at twice the size, then reduced
rng = random.Random(1201)

side = SIZE * SCALE
img = Image.new("RGB", (side, side), (38, 52, 22))
draw = ImageDraw.Draw(img)
BLADES = 150_000
for i in range(BLADES):
    depth = i / BLADES
    x, y = rng.random() * side, rng.random() * side
    angle = rng.random() * math.tau
    length = SCALE * rng.uniform(9, 21)
    bend = rng.uniform(-0.5, 0.5)
    light = (0.42 + 0.58 * depth) * rng.uniform(0.80, 1.16)
    # Mostly one green, a few younger blades and the odd dry one.
    pick = rng.random()
    tone = (104, 142, 58) if pick < 0.80 else (124, 158, 70) if pick < 0.97 else (142, 140, 82)
    fill = tuple(min(255, int(c * light)) for c in tone)
    mid = (x + math.cos(angle) * length / 2, y + math.sin(angle) * length / 2)
    tip = (mid[0] + math.cos(angle + bend) * length / 2, mid[1] + math.sin(angle + bend) * length / 2)
    reach = length + 4
    for dx in (0, side if x < reach else -side if x > side - reach else None):
        for dy in (0, side if y < reach else -side if y > side - reach else None):
            if dx is None or dy is None:
                continue
            at = [(px + dx, py + dy) for px, py in ((x, y), mid, tip)]
            draw.line(at[:2], fill, 4)
            draw.line(at[1:], fill, 2)

small = np.asarray(img.resize((SIZE, SIZE), Image.LANCZOS), dtype=np.float32)
# Even out broad light and dark areas, which would show as a repeat.
tiled = Image.fromarray(np.tile(small, (3, 3, 1)).astype(np.uint8))
broad = np.asarray(tiled.filter(ImageFilter.GaussianBlur(60)), dtype=np.float32)[SIZE:2 * SIZE, SIZE:2 * SIZE]
even = np.clip(small * (broad.mean((0, 1)) / broad), 0, 255).astype(np.uint8)
Image.fromarray(even).save("assets/embassy-lawn.jpg", quality=90, optimize=True)
print("embassy-lawn.jpg", even.mean((0, 1)).round(1))
