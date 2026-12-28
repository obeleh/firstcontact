#!/usr/bin/env python3
"""Draws assets/gravel.png: tileable, rounded roof-ballast stones (#814, #838),
and its parallax depth map assets/gravel-depth.png (white is deepest).

Pure Python (no Pillow) so it runs anywhere: run from the repository root.
Irregular stones, lit from the upper left, each casting a soft shadow into
the dark gaps, packed so later ones sit on earlier ones. Edges are
anti-aliased so the stones stay round, not stepped, up close.
"""
import math
import random
import struct
import zlib

SIZE = 1024
rng = random.Random(838)
light = (-0.5, -0.6, 0.62)
ln = math.sqrt(sum(c * c for c in light))
light = tuple(c / ln for c in light)
# Where a stone's shadow falls, in pixels per pixel of stone radius.
SHADOW = (0.32, 0.38)

# Dark, slightly mottled gaps of grit and dirt.
img = [[[66 + rng.uniform(-8, 8)] * 3 for _ in range(SIZE)] for _ in range(SIZE)]
# Height above the bed in pixels. Kept apart from the random draws, so the
# colour texture stays the same.
height = [[0.0] * SIZE for _ in range(SIZE)]


def tone():
    g = rng.uniform(112, 210)
    kind = rng.random()
    if kind < 0.18:  # warm, ochre-stained
        return (g * 1.06, g * 0.98, g * 0.86)
    if kind < 0.38:  # blue-grey slate
        return (g * 0.92, g * 0.96, g * 1.03)
    if kind < 0.46:  # dark basalt
        return (g * 0.55, g * 0.54, g * 0.53)
    return (g, g * 0.98, g * 0.94)


def blend(x, y, rgb, a):
    px = img[y % SIZE][x % SIZE]
    for i in range(3):
        px[i] += (rgb[i] - px[i]) * a


def stone(cx, cy, a):
    b = a * rng.uniform(0.55, 0.92)
    th = rng.uniform(0, math.pi)
    c, s = math.cos(th), math.sin(th)
    # A lumpy outline: the radius wobbles round the stone.
    lumps = [(rng.randint(2, 5), rng.uniform(0, 2 * math.pi), rng.uniform(0.04, 0.11)) for _ in range(2)]
    base = tone()
    # Flatter stones catch less light on their shoulders.
    flat = rng.uniform(0.45, 0.8)
    speck = rng.uniform(0.03, 0.09)
    reach = int(a * 1.25) + 3
    sx, sy = SHADOW[0] * a, SHADOW[1] * a

    def edge(dx, dy):
        u = (dx * c + dy * s) / a
        v = (-dx * s + dy * c) / b
        r = math.sqrt(u * u + v * v)
        ang = math.atan2(v, u)
        wob = 1 + sum(amp * math.sin(k * ang + ph) for k, ph, amp in lumps)
        return u, v, r / wob

    # The shadow first, so the stone covers its own share of it.
    for dy in range(-reach, reach + 1):
        for dx in range(-reach, reach + 1):
            _, _, r = edge(dx - sx, dy - sy)
            if r < 1.15:
                cover = min(1.0, (1.15 - r) / 0.3)
                blend(cx + dx, cy + dy, (24, 22, 20), 0.45 * cover)
    for dy in range(-reach, reach + 1):
        for dx in range(-reach, reach + 1):
            u, v, r = edge(dx, dy)
            # About one pixel of soft edge.
            cover = max(0.0, min(1.0, (1 - r) * a * 0.7 + 0.5))
            if cover <= 0:
                continue
            rr = min(r * r, 0.999)
            h = math.sqrt(1 - rr) * flat
            top = height[(cy + dy) % SIZE]
            top[(cx + dx) % SIZE] += (h * b - top[(cx + dx) % SIZE]) * cover
            nx, ny = u * c - v * s, u * s + v * c
            nl = math.sqrt(nx * nx + ny * ny + h * h) or 1
            lam = max(0.0, (nx * light[0] + ny * light[1] + h * light[2]) / nl)
            k = 0.46 + 0.78 * lam
            # A dull highlight on the lit shoulder and a dark foot.
            k += 0.25 * lam ** 12
            if r > 0.78:
                k *= 1 - 0.45 * (r - 0.78) / 0.22
            k *= 1 + rng.uniform(-speck, speck)
            blend(cx + dx, cy + dy, tuple(ch * k for ch in base), cover)


# A jittered grid packs the bed; a second, smaller pass fills its gaps.
cells = 64  # 16 px each, dividing the tile exactly so it wraps
cell = SIZE / cells
order = [(gx, gy) for gy in range(cells) for gx in range(cells)]
rng.shuffle(order)
for gx, gy in order:
    stone(
        int(gx * cell + rng.uniform(0, cell)),
        int(gy * cell + rng.uniform(0, cell)),
        rng.uniform(8.5, 12.5),
    )
for _ in range(3600):
    stone(rng.randrange(SIZE), rng.randrange(SIZE), rng.uniform(3.5, 6.5))


def chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))


raw = b"".join(
    b"\0" + bytes(max(0, min(255, int(ch))) for px in row for ch in px) for row in img
)
png = (
    b"\x89PNG\r\n\x1a\n"
    + chunk(b"IHDR", struct.pack(">IIBBBBB", SIZE, SIZE, 8, 2, 0, 0, 0))
    + chunk(b"IDAT", zlib.compress(raw, 9))
    + chunk(b"IEND", b"")
)
with open("assets/gravel.png", "wb") as f:
    f.write(png)
print("assets/gravel.png", len(png), "bytes")

peak = max(max(row) for row in height)
raw = b"".join(
    b"\0" + bytes(round(255 * (1 - v / peak)) for v in row) for row in height
)
png = (
    b"\x89PNG\r\n\x1a\n"
    + chunk(b"IHDR", struct.pack(">IIBBBBB", SIZE, SIZE, 8, 0, 0, 0, 0))
    + chunk(b"IDAT", zlib.compress(raw, 9))
    + chunk(b"IEND", b"")
)
with open("assets/gravel-depth.png", "wb") as f:
    f.write(png)
print("assets/gravel-depth.png", len(png), "bytes")
