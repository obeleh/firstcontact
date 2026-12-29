#!/usr/bin/env python3
"""Where the Embassy's forecourt meets its lawns: assets/embassy-lawn-edge.glb.

    python3 scripts/make-embassy-lawn-edge.py   (numpy and pillow; from the repository root)

In map coordinates. Grass and earth creep into the joints of the cobbles and
the last stones sink into the lawn, instead of both ending on a ruled line.
The cobbles' own photo and depth map decide which joints fill first, laid out
exactly as the game tiles them, so every stone continues the pattern. Upright
blades follow the frayed edge. Shares the helpers of make-embassy-park-wear.py.
"""

import importlib.util
import math
import random
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("wear", HERE / "make-embassy-park-wear.py")
wear = importlib.util.module_from_spec(spec)
spec.loader.exec_module(wear)
kit, step, V, Y = wear.kit, wear.step, wear.V, wear.Y
ASSETS = HERE.parent / "assets"
kit.OUT = ASSETS / "embassy-lawn-edge.glb"
kit.ORIGIN = np.zeros(3)
kit.MATERIALS = {"west": ("west", 0, 0.96, None, True), "east": ("east", 0, 0.96, None, True), "leaf": (None, 0, 1.0, None)}

EDGE, Z0, Z1 = 8.2, -17.78, -10.2       # the paving's sides, back and front
PERIOD = 2.4                            # metres of one repeat of the cobbles
INTO, OVER = 1.05, 0.85                 # reach over the paving and over the lawn
W, H = 512, 2048
LEVEL = 0.0085
rng = random.Random(411)


def sample(img, u, v):
    """Bilinear lookup in a repeating picture."""
    h, w = img.shape[:2]
    x, y = u * w - 0.5, v * h - 0.5
    x0, y0 = np.floor(x).astype(int), np.floor(y).astype(int)
    fx, fy = x - x0, y - y0
    if img.ndim == 3:
        fx, fy = fx[..., None], fy[..., None]
    g = lambda a, b: img[b % h, a % w]
    return (g(x0, y0) * (1 - fx) + g(x0 + 1, y0) * fx) * (1 - fy) + (g(x0, y0 + 1) * (1 - fx) + g(x0 + 1, y0 + 1) * fx) * fy


def strip(side):
    """The picture for one side and how much grass covers each spot."""
    cob = np.asarray(Image.open(ASSETS / "cobblestone_square.jpg").convert("RGB"), float) / 255
    deep = np.asarray(Image.open(ASSETS / "cobblestone_square-depth.png").convert("L").filter(ImageFilter.GaussianBlur(2)), float) / 255
    soil = np.asarray(Image.open(ASSETS / "fc-ground.jpg").convert("RGB"), float) / 255
    d = (np.arange(W) + 0.5) / W * (INTO + OVER) - INTO      # metres into the lawn
    z = Z0 + (np.arange(H) + 0.5) / H * (Z1 - Z0)
    d, z = np.meshgrid(d, z)
    x = side * (EDGE + d)
    u, v = (x + EDGE) / PERIOD, (z - Z0) / PERIOD
    stone, depth = sample(cob, u, v), sample(deep, u, v)
    earth = sample(soil, x / 1.7, z / 1.7)
    seed = 40 + side
    slow = kit.noise(W, H, 3, 12, seed)
    mid = kit.noise(W, H, 10, 40, seed + 1)
    fine = kit.noise(W, H, 90, 360, seed + 2)
    # Rank the height within each neighbourhood: 0 in a joint, 1 on a crown.
    lo, hi = np.percentile(depth, [4, 97])
    height = 1 - np.clip((depth - lo) / (hi - lo), 0, 1)
    # The lawn's level against the stones rises through the frayed border.
    wander = (slow - 0.5) * 0.85 + (mid - 0.5) * 0.45
    level = 0.5 + (d + wander * 0.75) / 0.95
    level = level + (fine - 0.5) * 0.16
    grass = step(-0.07, 0.07, level - (0.10 + 0.86 * height))
    rim = np.exp(-((level - (0.10 + 0.86 * height)) / 0.13) ** 2)
    tone = earth.mean(2, keepdims=True) / earth.mean()
    dry = step(0.35, 0.75, mid + 0.5 * (1 - np.clip(d / OVER + 0.5, 0, 1)) - 0.25)[..., None]
    lawn = (np.array([0.235, 0.300, 0.130]) * (1 - dry) + np.array([0.315, 0.300, 0.165]) * dry) * tone ** 1.5 * (0.72 + 0.56 * fine)[..., None]
    dirt = np.array([0.26, 0.205, 0.145]) * tone * (0.75 + 0.5 * fine)[..., None]
    lawn = lawn * (1 - 0.55 * rim[..., None]) + dirt * 0.55 * rim[..., None]
    sunk = np.clip(1 - (d + 0.25) * 0.5, 0.72, 1)[..., None]
    stone = stone * sunk * (1 - 0.40 * rim[..., None]) + dirt * 0.18 * rim[..., None]
    colour = lawn * grass[..., None] + stone * (1 - grass[..., None])
    # Lay down only what the ground below does not show already.
    alpha = np.where(d < 0, np.maximum(grass, rim * 0.55), np.maximum(1 - grass, rim * 0.45))
    # Where both sides meet the picture is whole, so no line shows through.
    alpha = np.maximum(alpha, 1 - step(0.05, 0.20, abs(d)))
    alpha *= step(-INTO, -INTO + 0.12, d) * (1 - step(OVER - 0.12, OVER, d))
    # Plain colour where nothing shows keeps the file small.
    colour = np.where(alpha[..., None] < 0.004, np.array([0.27, 0.27, 0.15]), colour)
    out = np.concatenate([np.clip(colour, 0, 1), np.clip(alpha, 0, 1)[..., None]], 2)
    return Image.fromarray((out * 255).astype("u1"), "RGBA"), grass, d, z


def blade(z, p, h, col):
    """One bent, tapered blade."""
    a = rng.uniform(0, math.tau)
    out = V(math.cos(a), 0, math.sin(a))
    wide = V(-out[2], 0, out[0]) * rng.uniform(0.0016, 0.0030)
    bend = rng.uniform(0.15, 0.75) * h
    q0, q1, q2 = p, p + out * bend * 0.35 + Y * h * 0.6, p + out * bend + Y * h
    n = np.array([out[0] * -0.3, 0.95, out[2] * -0.3])
    pts = [q0 - wide, q0 + wide, q1 + wide * 0.8, q1 - wide * 0.8, q2]
    tone = [kit.shade(col, 0.55)] * 2 + [col] * 2 + [kit.shade(col, 1.15)]
    z.mesh("leaf", pts, [n] * 5, [(0, 0)] * 5, tone, [(0, 1, 2), (0, 2, 3), (3, 2, 4)])


def main():
    pictures = {}
    for side, name in ((-1, "west"), (1, "east")):
        img, grass, d, zz = strip(side)
        pictures[name] = wear.png(img)
        z = kit.Zone(name)
        x0, x1 = side * (EDGE - INTO), side * (EDGE + OVER)
        z.quad(name, [V(x0, LEVEL, Z0), V(x1, LEVEL, Z0), V(x1, LEVEL, Z1), V(x0, LEVEL, Z1)], [(0, 0), (1, 0), (1, 1), (0, 1)], (1, 1, 1), Y)
        # Tufts where grass has taken hold, thinning out over the paving.
        made = 0
        while made < 620:
            i, j = rng.randrange(W), rng.randrange(H)
            if grass[j, i] < 0.6 or d[j, i] > 0.55 or rng.random() > 0.30 + 0.9 * max(0, d[j, i] + 0.55):
                continue
            made += 1
            p = V(side * (EDGE + d[j, i]), 0.004, zz[j, i])
            tall = rng.uniform(0.022, 0.050) * (1.0 if d[j, i] > -0.15 else 0.75)
            g = rng.uniform(0.85, 1.2)
            col = (0.36 * g, 0.42 * g, 0.17 * g) if rng.random() < 0.75 else (0.50 * g, 0.47 * g, 0.25 * g)
            for _ in range(rng.randrange(3, 7)):
                blade(z, p + V(rng.gauss(0, 0.012), 0, rng.gauss(0, 0.012)), tall * rng.uniform(0.6, 1.2), col)
    kit.write(pictures, "scripts/make-embassy-lawn-edge.py")


if __name__ == "__main__":
    main()
