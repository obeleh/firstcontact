#!/usr/bin/env python3
"""Draws assets/embassy-stucco.png: a tileable, near-white trowelled render
for Embassy's plastered shops and warehouses, and its parallax depth map
assets/embassy-stucco-depth.png (white is deepest).

Run from the repository root: uv run --with numpy --with pillow
scripts/make-stucco-texture.py

The map tints the texture with each wall's colour, so it stays near white:
broad patchy mottling where the render dried unevenly, sweeping trowel
marks with a lit and a shaded edge, fine sand grain and a few hairline
cracks. Every layer wraps at the edges, so the texture tiles.
"""
import math
import random

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

SIZE = 1024
rng = random.Random(1103)
np_rng = np.random.default_rng(1103)


def periodic_noise(scale):
    """White noise low-passed in frequency space, so it wraps."""
    white = np_rng.standard_normal((SIZE, SIZE))
    f = np.fft.fftfreq(SIZE)
    r2 = f[:, None] ** 2 + f[None, :] ** 2
    smooth = np.real(np.fft.ifft2(np.fft.fft2(white) * np.exp(-r2 * (scale * math.pi) ** 2 * 2)))
    return smooth / smooth.std()


def wrapped(draw_fn):
    """Draws onto a 3x3 canvas and folds it back, so strokes wrap."""
    big = Image.new("L", (SIZE * 3, SIZE * 3), 0)
    draw_fn(ImageDraw.Draw(big))
    a = np.asarray(big, dtype=np.float32) / 255.0
    out = np.zeros((SIZE, SIZE), np.float32)
    for i in range(3):
        for j in range(3):
            out = np.maximum(out, a[i * SIZE:(i + 1) * SIZE, j * SIZE:(j + 1) * SIZE])
    return out


# Height of the render surface, in arbitrary units.
height = 0.55 * periodic_noise(60) + 0.25 * periodic_noise(14) + 0.08 * periodic_noise(2)


def trowel(draw, lit):
    for _ in range(170):
        cx, cy = rng.uniform(SIZE, 2 * SIZE), rng.uniform(SIZE, 2 * SIZE)
        r = rng.uniform(70, 260)
        start = rng.uniform(0, 360)
        sweep = rng.uniform(25, 70)
        w = rng.randint(2, 4)
        # The ridge left at the edge of a trowel sweep, offset by a pixel
        # for its lit or shaded side.
        off = -1.5 if lit else 1.5
        box = (cx - r + off, cy - r + off, cx + r + off, cy + r + off)
        draw.arc(box, start, start + sweep, fill=int(rng.uniform(90, 200)), width=w)


ridge_lit = np.asarray(
    Image.fromarray((wrapped(lambda d: trowel(d, True)) * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(1.2)),
    dtype=np.float32,
) / 255.0
rng.seed(1103)
ridge_dark = np.asarray(
    Image.fromarray((wrapped(lambda d: trowel(d, False)) * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(1.2)),
    dtype=np.float32,
) / 255.0
height += 0.9 * ridge_lit


def cracks(draw):
    for _ in range(7):
        x, y = rng.uniform(SIZE, 2 * SIZE), rng.uniform(SIZE, 2 * SIZE)
        heading = rng.uniform(0, 2 * math.pi)
        for _ in range(rng.randint(25, 70)):
            heading += rng.uniform(-0.35, 0.35)
            nx, ny = x + 4 * math.cos(heading), y + 4 * math.sin(heading)
            draw.line((x, y, nx, ny), fill=255, width=1)
            x, y = nx, ny


crack = np.asarray(
    Image.fromarray((wrapped(cracks) * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(0.6)),
    dtype=np.float32,
) / 255.0

# Tone: mostly near-white, with damp patches and sun-bleached ones.
tone = 0.84 + 0.03 * periodic_noise(90) + 0.02 * periodic_noise(22)
tone += 0.06 * ridge_lit - 0.07 * ridge_dark
tone += 0.035 * np_rng.standard_normal((SIZE, SIZE))  # sand grain
tone -= 0.28 * crack
tone = np.clip(tone, 0, 1)
warm = np.stack([tone * 1.0, tone * 0.985, tone * 0.955], axis=-1)
Image.fromarray((warm * 255).astype(np.uint8)).save("assets/embassy-stucco.png", optimize=True)

height -= 1.4 * crack
depth = (height.max() - height) / (height.max() - height.min())
Image.fromarray((depth * 255).astype(np.uint8)).save("assets/embassy-stucco-depth.png", optimize=True)
print("wrote assets/embassy-stucco.png and assets/embassy-stucco-depth.png")
