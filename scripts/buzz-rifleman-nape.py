#!/usr/bin/env python3
"""Paint a clipped back-and-sides onto the helmeted soldier's bald scan.

The helmeted soldier's head (`face1` in assets/kit/torso.glb) is a shaved
scan. Under the helmet his nape showed a block of hair cards that hung well
below the rim and ended in points. This paints short, dark hair straight
into the scan's colour texture instead: full under the helmet, thinning out
at a hairline about 3 cm below the rim at the middle of the nape that
curves up behind the ears.

    uv run --no-project --with numpy --with pillow python scripts/buzz-rifleman-nape.py

Rewrites assets/kit/torso.glb. A model already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, ROOT / "scripts" / file)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


cars = load("cars", "make-street-cars.py")
groom = load("groom", "groom-veteran-hair.py")

MODEL = ROOT / "assets" / "kit" / "torso.glb"
HEAD = "face1"
MARK = "buzzedNape"
# The head's vertical axis, in the head's frame.
AXIS_Z = -0.009
# Hairline height at the middle of the nape and behind the ears (at 1.55 rad
# round from the back), and how far it thins out, in metres.
NAPE, BEHIND_EARS, FADE = 0.630, 0.668, 0.01
HAIR = np.array([0.045, 0.034, 0.026])


def hairline(angle):
    """Height of the hairline round the back of the head; angle 0 is the back."""
    t = np.clip(np.abs(angle) / 1.55, 0.0, 1.0)
    return NAPE + (BEHIND_EARS - NAPE) * t**2.2


def strands(shape, rng, count, length):
    """Short, roughly downward strokes, 1 px wide, as a coverage map."""
    h, w = shape
    out = np.zeros(shape)
    x = rng.uniform(0, w, count)
    y = rng.uniform(0, h, count)
    lean = rng.normal(0.0, 0.35, count)
    size = rng.uniform(0.5, 1.0, count) * length
    tone = rng.uniform(0.6, 1.0, count)
    for s in np.linspace(0.0, 1.0, int(length) + 1):
        xs = np.clip((x + np.sin(lean) * size * s).astype(int), 0, w - 1)
        ys = np.clip((y + np.cos(lean) * size * s).astype(int), 0, h - 1)
        np.maximum.at(out, (ys, xs), tone * (1.0 - 0.5 * s))
    return out


def main():
    glb = cars.Glb(MODEL)
    _, prim = groom.primitive(glb, HEAD)
    material = glb.doc["materials"][prim["material"]]
    if material.get("extras", {}).get(MARK):
        print("already buzzed")
        return
    image = groom.image_of(glb, prim)
    face = groom.read_image(glb, image)
    h, w, _ = face.shape
    positions = glb.view(prim["attributes"]["POSITION"]).astype(np.float64)
    uv = groom.uvs(glb, prim["attributes"]["TEXCOORD_0"]).astype(np.float64)
    tris = glb.view(prim["indices"]).astype(np.int64).reshape(-1, 3)
    # Only the back of the head and the nape.
    back = tris[(positions[tris, 2] > -0.06).all(1) & (positions[tris, 1] > 0.55).all(1)]
    y = groom.rasterize(uv, back, positions[:, 1], (h, w))
    angle = groom.rasterize(uv, back, np.arctan2(positions[:, 0], positions[:, 2] - AXIS_Z), (h, w))
    painted = ~np.isnan(y)
    line = hairline(np.nan_to_num(angle))
    # Full hair above the hairline, thinning out below it, none in front of
    # the ears (the helmet's ear cups cover that).
    density = np.clip((np.nan_to_num(y) - line + FADE) / (2 * FADE), 0.0, 1.0)
    density *= np.clip((1.75 - np.abs(np.nan_to_num(angle))) / 0.2, 0.0, 1.0)
    density[~painted] = 0.0
    rng = np.random.default_rng(7)
    # About 4 texels a millimetre here: strands 2-3 mm long, densest at the top.
    cover = strands((h, w), rng, 260_000, 11)
    # The thinning edge keeps only some strands, so it breaks up rather than
    # ending in a line.
    keep = np.clip(density * 1.4 - (1 - cover) * 0.4, 0.0, 1.0)
    shadow = 0.7 * density
    out = face * (1 - shadow[..., None]) + face * 0.6 * HAIR / HAIR.max() * shadow[..., None]
    strand = np.clip(cover * keep, 0.0, 1.0)[..., None]
    out = out * (1 - 0.85 * strand) + HAIR * 0.85 * strand
    groom.replace_images(glb, {image: out})
    material.setdefault("extras", {})[MARK] = True
    glb.save(MODEL)
    print(f"painted {int((density > 0).sum())} texels of hair")


if __name__ == "__main__":
    main()
