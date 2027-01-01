#!/usr/bin/env python3
"""Trim the veteran's painted moustache into a parted, tapered one.

The moustache is painted into the veteran's skin texture in
assets/kit/torso.glb. Seen in the game it read as a rectangular grey block
about 9 cm wide, blunt at both ends and hanging over the whole upper lip.

- The centre is parted over the philtrum: a gap of 3.5 mm under the nose
  widening to 5 mm at the lip.
- The outer 18 mm on each side taper to a point on the band's midline.
- The lower edge is lifted off the middle of the upper lip by up to 1.8 mm
  so the lip's red shows under it.

The hair is found from the texture (grey against warm skin) and located on
the face by rasterizing the head's rest positions into texture space. What
is taken away is filled with the surrounding skin's colour, or the lower
lip's for the upper lip, under fine skin detail from the cheek. The edges
are broken with strand-shaped noise from a fixed seed, so the texture
regenerates byte for byte.

    uv run -q --no-project --with numpy --with pillow --with scipy python scripts/trim-veteran-moustache.py

Rewrites assets/kit/torso.glb. A model already trimmed is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np
from scipy import ndimage

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location(
    "groom", ROOT / "scripts/groom-veteran-hair.py"
)
groom = importlib.util.module_from_spec(spec)
spec.loader.exec_module(groom)

MODEL = ROOT / "assets" / "kit" / "torso.glb"
HEAD = "Veteran head"
MARK = "trimmedMoustache"
# Head frame, metres: +x is his right, faces -z.
PART_TOP, PART_LIP = 0.0035, 0.005
TAPER = 0.018
LIFT, LIFT_HALF_WIDTH = 0.0018, 0.019
# The columella's foot: the part stops under it, off the nose.
NOSE_BASE = 0.6135
# Edge noise: how far an edge wanders, and the strand-shaped grain.
JITTER = 0.0005
SEED = 31


def blur(a, sigma):
    return ndimage.gaussian_filter(a, sigma, mode="nearest")


def fill(colour, known, valid):
    """Smooth colour over `valid` from the `known` texels, coarse where far."""
    out = np.where(known[..., None], colour, np.nan)
    have = known.copy()
    for sigma in (4, 10, 24, 60):
        w = blur(known.astype(float), sigma)
        c = np.stack([blur(colour[..., k] * known, sigma) for k in range(3)], -1)
        fresh = valid & ~have & (w > 0.02)
        out[fresh] = c[fresh] / w[fresh, None]
        have |= fresh
    return np.where(np.isnan(out), colour, out)


def main():
    glb = groom.cars.Glb(MODEL)
    mesh, head = groom.primitive(glb, HEAD)
    if mesh.get("extras", {}).get(MARK):
        print(f"{MODEL.name}: moustache already trimmed")
        return
    index = groom.image_of(glb, head)
    users = [
        p
        for m in glb.doc["meshes"]
        for p in m["primitives"]
        if "material" in p
        and glb.doc["materials"][p["material"]]
        .get("pbrMetallicRoughness", {})
        .get("baseColorTexture")
        and groom.image_of(glb, p) == index
    ]
    assert len(users) == 1, "the veteran's skin texture is shared"

    srgb = groom.read_image(glb, index)
    skin = groom.srgb_to_linear(srgb)
    size = skin.shape[:2]
    uv = groom.uvs(glb, head["attributes"]["TEXCOORD_0"]).astype(np.float64)
    rest = glb.view(head["attributes"]["POSITION"]).astype(np.float64)
    tris = glb.view(head["indices"]).reshape(-1, 3).astype(np.int64)
    front = tris[rest[tris][:, :, 2].mean(1) < -0.05]
    x, y, z = (groom.rasterize(uv, front, rest[:, k], size) for k in range(3))
    valid = ~np.isnan(x)
    x, y, z = (np.nan_to_num(a, nan=9.0) for a in (x, y, z))

    # Grey hair against warm skin.
    warmth = (srgb[..., 0] - srgb[..., 2]) / (srgb.max(2) + 1e-3)
    hair = np.clip((0.5 - warmth) / 0.25, 0, 1)
    box = valid & (np.abs(x) < 0.055) & (y > 0.575) & (y < 0.622) & (z < -0.09)
    hairy = box & (blur(hair, 3) > 0.2)

    # The band's top and bottom edge and its outer ends, per 2 mm column.
    cols = np.arange(-0.056, 0.0561, 0.002)
    top, bottom = np.full(len(cols), np.nan), np.full(len(cols), np.nan)
    for i, c in enumerate(cols):
        ys = y[hairy & (np.abs(x - c) < 0.0015)]
        if len(ys) > 40:
            top[i], bottom[i] = np.percentile(ys, 97), np.percentile(ys, 3)
    known = ~np.isnan(top)
    ends = cols[known][0], cols[known][-1]
    top = np.interp(x, cols[known], top[known])
    bottom = np.interp(x, cols[known], bottom[known])
    mid, half = (top + bottom) / 2, (top - bottom) / 2

    # Strand-shaped noise, long along y, and a soft edge either side of it.
    rng = np.random.default_rng(SEED)
    grain = ndimage.gaussian_filter(rng.standard_normal(size), (6, 1.2))
    grain /= grain.std()
    jitter = JITTER * np.clip(grain, -2, 2)

    def edge(distance):
        """0 inside what stays, 1 a soft 0.4 mm past the cut."""
        return np.clip((distance + jitter) / 0.0004 + 0.5, 0, 1)

    depth = np.clip((top - y) / np.maximum(top - bottom, 1e-3), 0, 1)
    part = edge((PART_TOP + (PART_LIP - PART_TOP) * depth) / 2 - np.abs(x)) * (
        y < np.minimum(top + 0.001, NOSE_BASE)
    )
    reach = np.where(x < 0, -ends[0], ends[1])
    f = np.clip((reach - np.abs(x)) / TAPER, 0, 1)
    taper = edge(np.abs(y - mid) - half * f**0.8)
    lift = LIFT * np.clip(1 - (x / LIFT_HALF_WIDTH) ** 2, 0, 1)
    # Only where hair was: below the band the lip and chin stay as painted.
    lip = (
        edge(bottom + lift - y)
        * np.clip((y - bottom) / 0.0004 + 0.5, 0, 1)
        * (lift > 0)
    )

    # What fills the gaps: the skin around the band, the lower lip for the
    # upper lip, both under the cheek's fine detail.
    around = box & ~ndimage.binary_dilation(hairy, iterations=4)
    fair = fill(skin, around, box)
    lower = valid & (np.abs(x) < 0.015) & (y > 0.578) & (y < 0.587) & (z < -0.1)
    lip_colour = np.median(skin[lower], 0) * 0.85
    cheek = (
        valid
        & (np.abs(np.abs(x) - 0.037) < 0.004)
        & (np.abs(y - 0.63) < 0.004)
        & (hair < 0.3)
    )
    ys, xs = np.nonzero(cheek)
    cy, cx = int(np.median(ys)), int(np.median(xs))
    tile = skin[cy - 24 : cy + 24, cx - 24 : cx + 24]
    tile = tile / blur(tile, (6, 6, 0)).clip(1e-4)
    detail = np.tile(tile, (size[0] // 48 + 1, size[1] // 48 + 1, 1))[
        : size[0], : size[1]
    ]

    near = ndimage.binary_dilation(hairy, iterations=6)
    cut = np.maximum(part, taper) * near
    red = lip * near
    out = skin * (1 - cut[..., None]) + fair * detail * cut[..., None]
    out = out * (1 - red[..., None]) + lip_colour * detail * red[..., None]

    groom.replace_images(glb, {index: groom.linear_to_srgb(out)})
    mesh.setdefault("extras", {})[MARK] = True
    glb.save(MODEL)
    print(
        f"{MODEL.name}: moustache parted {PART_TOP * 1000:.1f}-{PART_LIP * 1000:.1f} mm, "
        f"ends at {ends[0] * 1000:.0f} and {ends[1] * 1000:.0f} mm tapered over {TAPER * 1000:.0f} mm"
    )


if __name__ == "__main__":
    main()
