#!/usr/bin/env python3
"""Draws assets/gravel.png: tileable, rounded roof-ballast stones (#814).

Pure Python (no Pillow) so it runs anywhere: run from the repository root.
Stones are lit from the upper left, packed so later ones sit on earlier
ones, with dark gaps between, in the greys and occasional warm or blue-grey
tones of washed river gravel.
"""
import math
import random
import struct
import zlib

SIZE = 512
rng = random.Random(814)
light = (-0.5, -0.6, 0.62)
ln = math.sqrt(sum(c * c for c in light))
light = tuple(c / ln for c in light)

# Dark, slightly mottled gaps.
img = [[(58 + rng.randint(-8, 8),) * 3 for _ in range(SIZE)] for _ in range(SIZE)]


def tone():
    g = rng.uniform(125, 205)
    kind = rng.random()
    if kind < 0.15:  # warm, ochre-stained
        return (g * 1.05, g * 1.0, g * 0.9)
    if kind < 0.35:  # blue-grey slate
        return (g * 0.95, g * 0.98, g * 1.02)
    return (g, g * 0.99, g * 0.96)


def stone(cx, cy, a):
    b = a * rng.uniform(0.6, 0.95)
    th = rng.uniform(0, math.pi)
    c, s = math.cos(th), math.sin(th)
    base = tone()
    reach = int(a) + 1
    for dy in range(-reach, reach + 1):
        for dx in range(-reach, reach + 1):
            u = (dx * c + dy * s) / a
            v = (-dx * s + dy * c) / b
            r2 = u * u + v * v
            if r2 >= 1:
                continue
            h = math.sqrt(1 - r2)
            # Surface normal of the half-ellipsoid, back in image axes.
            nx, ny = u * c - v * s, u * s + v * c
            nl = math.sqrt(nx * nx + ny * ny + h * h)
            lam = max(0.0, (nx * light[0] + ny * light[1] + h * light[2]) / nl)
            k = 0.5 + 0.65 * lam
            if r2 > 0.82:  # the shadowed edge where stones meet
                k *= 0.7
            k *= 1 + rng.uniform(-0.05, 0.05)
            x, y = (cx + dx) % SIZE, (cy + dy) % SIZE
            img[y][x] = tuple(max(0, min(255, int(ch * k))) for ch in base)


# A jittered grid packs the bed; a second, smaller pass fills its gaps.
cells = 46  # about 11 px each, dividing the tile exactly so it wraps
cell = SIZE / cells
for gy in range(cells):
    for gx in range(cells):
        stone(
            int(gx * cell + rng.uniform(0, cell)),
            int(gy * cell + rng.uniform(0, cell)),
            rng.uniform(6.0, 9.5),
        )
for _ in range(1100):
    stone(rng.randrange(SIZE), rng.randrange(SIZE), rng.uniform(3.5, 6.0))


def chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))


raw = b"".join(b"\0" + bytes(ch for px in row for ch in px) for row in img)
png = (
    b"\x89PNG\r\n\x1a\n"
    + chunk(b"IHDR", struct.pack(">IIBBBBB", SIZE, SIZE, 8, 2, 0, 0, 0))
    + chunk(b"IDAT", zlib.compress(raw, 9))
    + chunk(b"IEND", b"")
)
with open("assets/gravel.png", "wb") as f:
    f.write(png)
print("assets/gravel.png", len(png), "bytes")
