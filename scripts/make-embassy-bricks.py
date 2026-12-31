#!/usr/bin/env python3
"""Make the brick of Joe's Garage and of the fire station at the Embassy.

    python3 scripts/make-embassy-bricks.py JOE_DIFF.jpg JOE_DISP.png FIRE_DIFF.jpg FIRE_DISP.png

Needs numpy and pillow; run it from the repository root. The four files are the
2K diffuse and 1K displacement of Poly Haven's Brick Wall 006 and Red Brick
(both CC0). The displacement tells the bricks from the mortar.

Joe's old wall mixes salmon and yellow clay: more than half of the bricks turn
yellow, each keeping its own chips, stains and shade. The fire station is warm
red brick with the odd dark or pale one in light mortar; its photo is laid two
by two, and every brick takes its own shade so the repeat does not show. Writes
assets/embassy-{joes,fire}-brick.jpg and their -depth.png, white deepest.
"""

import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

OUT = Path(__file__).resolve().parents[1] / "assets"
GREY = np.array([0.30, 0.59, 0.11])


def soft(a, r):
    """Blur that wraps round, so the texture still tiles."""
    f = np.exp(-2 * (np.pi * r * np.fft.fftfreq(a.shape[0])) ** 2)
    return np.real(np.fft.ifft2(np.fft.fft2(a) * f[:, None] * f[None, :]))


def joined(mask):
    """Labels joined pixels, across the edges of the tile too."""
    n = mask.shape[0]
    label = np.where(mask, np.arange(n * n).reshape(n, n), -1)
    while True:
        old = label.copy()
        for axis in (0, 1):
            for way in (1, -1):
                for _ in range(8):
                    label = np.where(mask, np.maximum(label, np.roll(label, way, axis)), -1)
        if (label == old).all():
            return label


class Wall:
    def __init__(self, diff, disp, seed, tiles=1, loose=0.15, wide=0.5):
        self.rng = np.random.default_rng(seed)
        raw = np.asarray(Image.open(disp), float)
        raw = raw[..., 0] if raw.ndim == 3 else raw
        photo = Image.open(diff).convert("RGB")
        if tiles > 1:
            photo = photo.resize((photo.width // tiles,) * 2, Image.LANCZOS)
            raw = np.asarray(Image.fromarray(raw.astype(np.float32)).resize((raw.shape[0] // tiles,) * 2, Image.BOX), float)
        self.diff = np.tile(np.asarray(photo, float) / 255, (tiles, tiles, 1))
        raw = np.tile(raw, (tiles, tiles))
        lo, hi = np.percentile(raw, (0.05, 99.95))
        self.high = np.clip((raw - lo) / (hi - lo), 0, 1)
        n = self.high.shape[0]
        small = np.asarray(Image.fromarray((self.diff * 255).astype(np.uint8)).resize((n, n), Image.LANCZOS), float) / 255
        red = small[..., 0] - small[..., 2]
        # Mortar is lower than the bricks around it, and greyer.
        step, tone = (soft(a, 1.2) - soft(a, 16) for a in (self.high, red))
        mask = step / step.std() + 1.3 * tone / tone.std() > -loose
        thin = np.minimum.reduce([np.roll(mask, s, a) for a in (0, 1) for s in (-2, -1, 0, 1, 2)])
        label = joined(thin)
        ids, back, self.count = np.unique(label, return_inverse=True, return_counts=True)
        self.back, self.n = back.reshape(label.shape), len(ids)
        self.part = (label >= 0).astype(float)
        self.weight = np.maximum(soft(self.part, 1.6), 1e-3)
        self.on = self.up(np.clip(soft(mask.astype(float), 1.0) * 1.7 - 1.2 + 1.4 * wide, 0, 1))
        self.lum = (self.diff @ GREY)[..., None]
        print(self.n - 1, "bricks, median", np.median(self.count[1:]), "pixels")

    def up(self, a):
        size = self.diff.shape[0]
        return np.asarray(Image.fromarray(a.astype(np.float32)).resize((size, size), Image.BICUBIC), float)[..., None]

    def spread(self, per):
        """One value per brick, as a picture."""
        return self.up(soft(per[self.back] * self.part, 1.6) / self.weight)

    def drift(self, r):
        a = soft(self.rng.standard_normal(self.high.shape), r)
        return a / a.std()

    def save(self, name, rgb):
        rgb = (np.clip(rgb, 0, 1) * 255 + 0.5).astype(np.uint8)
        path = OUT / f"embassy-{name}-brick.jpg"
        Image.fromarray(rgb).filter(ImageFilter.UnsharpMask(1.2, 45, 2)).save(path, quality=92, subsampling=0)
        depth = OUT / f"embassy-{name}-brick-depth.png"
        Image.fromarray(((1 - self.high) * 255 + 0.5).astype(np.uint8)).save(depth, optimize=True)
        print(path.name, path.stat().st_size, depth.stat().st_size, rgb.reshape(-1, 3).mean(0).round())


def joes(diff, disp):
    w = Wall(diff, disp, 750)
    r, n = w.rng, w.n
    patch = np.bincount(w.back.ravel(), w.drift(60).ravel()) / w.count
    yellow = np.clip((patch * 0.5 + r.standard_normal(n) + 0.30) * 1.1 + 0.5, 0, 1)
    y, s, t = (w.spread(v) for v in (yellow, r.normal(1.0, 0.085, n), r.uniform(0, 1, n)))
    # An older, sun-bleached wall: dark burnt marks fade, chips stay.
    lum = np.clip(0.60 + (w.lum - 0.40) * 0.80 + np.minimum(w.lum - 0.30, 0) * -0.45, 0.08, 0.97)
    clay = np.array([1.13, 0.99, 0.70]) * (1 - t) + np.array([1.06, 1.00, 0.80]) * t
    rose = np.array([1.27, 0.89, 0.72]) * (1 - t) + np.array([1.17, 0.93, 0.80]) * t
    film = w.up(np.clip(w.drift(7) * 0.5 - 0.25, 0, 0.55))  # old lime and dust on the faces
    fleck = (w.diff - w.lum) * 0.22
    brick = lum * (clay * y + rose * (1 - y)) * s + fleck
    brick = brick * (1 - film * 0.6) + (lum * np.array([1.05, 1.0, 0.92]) + 0.03) * film * 0.6
    joint = (w.diff * 0.4 + w.lum * np.array([0.64, 0.60, 0.54])) * 0.86
    w.save("joes", brick * w.on + joint * (1 - w.on))


def fire(diff, disp):
    w = Wall(diff, disp, 1887, tiles=2, loose=0.75, wide=0.72)
    r, n = w.rng, w.n
    pick = r.uniform(0, 1, n)
    shade = r.normal(1.0, 0.085, n) * np.where(pick < 0.09, 0.74, 1) * np.where(pick > 0.94, 1.12, 1)
    s, t = w.spread(shade), w.spread(r.uniform(0, 1, n))
    # Even out the photo brick by brick: its own dark ones would repeat.
    small = np.asarray(Image.fromarray((w.lum[..., 0] * 255).astype(np.uint8)).resize(w.high.shape, Image.BOX), float) / 255
    own = np.bincount(w.back.ravel(), small.ravel()) / w.count
    lum = np.clip(0.475 + (w.lum - w.spread(own)) * 1.15, 0.05, 0.95)
    warm = np.array([1.40, 0.83, 0.70]) * (1 - t) + np.array([1.27, 0.88, 0.79]) * t
    film = w.up(np.clip(w.drift(6) * 0.5 - 0.2, 0, 0.6))  # lime bloom
    brick = lum * warm * s + (w.diff - w.lum) * 0.12
    brick = brick * (1 - film * 0.35) + np.array([0.74, 0.60, 0.53]) * film * 0.35
    joint = np.clip(w.lum * 1.05 + 0.11, 0, 1) * np.array([1.14, 0.98, 0.89])
    w.save("fire", brick * w.on + joint * (1 - w.on))


if __name__ == "__main__":
    joes(*sys.argv[1:3])
    fire(*sys.argv[3:5])
