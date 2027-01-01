#!/usr/bin/env python3
"""Feather the veteran's front hairline into his forehead.

In front of the veteran's grey crop (scripts/recede-veteran-hairline.py) his
skin texture carried two smooth bands along the hairline: a tan one where
the receded crop had uncovered the scalp, filled without skin detail, and
behind it a grey one 8-12 mm deep, the rest of the scan's painted hair
edge. At the temples, most on his left, it read as a second, parallel grey
edge to the crop.

The skin within BAND of the crop's front edge is repainted as the forehead
beyond it: its colour carried in from the clean skin BAND to BAND + RING
from the edge, under the fine detail of his own forehead DETAIL_BELOW lower
down, blending back to the texture as it was over the last EASE. Over the FEATHER nearest the
edge, short grey strands thin out from the crop (its own strand texture,
the density falling with the distance), so the crop ends in 4-6 mm of
sparse hair instead of a line. The sideburns (beyond SIDES) keep theirs.

The strand choice and edge noise come from a fixed seed, so the texture
regenerates byte for byte.

    uv run -q --no-project --with numpy --with pillow --with scipy python scripts/feather-veteran-hairline.py

Rewrites assets/kit/torso.glb. Run it after scripts/recede-veteran-hairline.py.
A model already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np
from scipy import ndimage
from scipy.spatial import cKDTree

ROOT = Path(__file__).resolve().parent.parent


def load(name, script):
    spec = importlib.util.spec_from_file_location(name, ROOT / "scripts" / script)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


groom = load("groom", "groom-veteran-hair.py")
recede = load("recede", "recede-veteran-hairline.py")
trim = load("trim", "trim-veteran-moustache.py")

MODEL = ROOT / "assets" / "kit" / "torso.glb"
MARK = "featheredHairline"
# Metres from the crop's front edge: repainted within BAND, easing back to
# the texture over the EASE before it; the colour comes from the RING
# beyond; strands within FEATHER.
BAND, EASE, RING = 0.024, 0.005, 0.010
FEATHER = 0.005
# Across the head, metres: the forehead and temples, not the sideburns.
SIDES = 0.058
# Skin, not the grey of the painted hair edge: red over blue.
SKIN = 0.45
# Where the repainted skin's fine detail comes from, metres lower.
DETAIL_BELOW = 0.026
SEED = 43


def smooth(t):
    t = np.clip(t, 0.0, 1.0)
    return t * t * (3 - 2 * t)


def main():
    glb = groom.cars.Glb(MODEL)
    mesh, head = groom.primitive(glb, groom.HEAD)
    if mesh.get("extras", {}).get(MARK):
        print(f"{MODEL.name}: hairline already feathered")
        return
    rng = np.random.default_rng(SEED)
    _, crop = groom.primitive(glb, groom.CROP)
    shell_v = glb.view(crop["attributes"]["POSITION"]).astype(np.float64)
    tris = glb.view(crop["indices"]).reshape(-1, 3).astype(np.int64)
    roots = groom.components(len(shell_v), tris)
    ids, counts = np.unique(roots, return_counts=True)
    shell = roots == ids[counts.argmax()]
    shell_tris = tris[shell[tris[:, 0]]]

    face_v = glb.view(head["attributes"]["POSITION"]).astype(np.float64)
    face_uv = groom.uvs(glb, head["attributes"]["TEXCOORD_0"]).astype(np.float64)
    face_tris = glb.view(head["indices"]).reshape(-1, 3).astype(np.int64)
    front = face_tris[face_v[face_tris][:, :, 2].mean(1) < -0.02]
    index = groom.image_of(glb, head)
    skin = groom.srgb_to_linear(groom.read_image(glb, index))
    size = skin.shape[:2]
    x, y, z = (groom.rasterize(face_uv, front, face_v[:, k], size) for k in range(3))
    valid = ~np.isnan(x)
    x, y, z = (np.nan_to_num(a, nan=9.0) for a in (x, y, z))
    region = valid & (y > 0.64) & (z < 0.0) & (np.abs(x) < SIDES + EASE)
    texels = np.stack([x[region], y[region], z[region]], 1)
    surface = cKDTree(recede.dense(shell_v, shell_tris)).query(texels)[0]
    rim = cKDTree(recede.rim_of(shell_v, shell_tris)).query(texels)[0]
    bare = np.zeros(size, bool)
    bare[region] = rim - surface <= 0.0005
    edge = np.full(size, 1.0)
    edge[region] = rim

    # Clean forehead colour carried in over the band, under the detail.
    srgb = groom.read_image(glb, index)
    warmth = (srgb[..., 0] - srgb[..., 2]) / (srgb.max(2) + 1e-3)
    known = bare & (edge > BAND) & (edge < BAND + RING) & (warmth > SKIN)
    band = bare & (edge <= BAND)
    fair = trim.fill(skin, known, band)
    # Each repainted texel takes the fine detail of the skin DETAIL_BELOW
    # straight down the forehead from it.
    fine = skin / trim.blur(skin, (6, 6, 0)).clip(1e-4)
    source = bare & (edge > BAND + RING) & (warmth > SKIN)
    sy, sx = np.nonzero(source)
    tree = cKDTree(np.stack([x[source], y[source]], 1))
    by, bx = np.nonzero(band)
    gap, at = tree.query(np.stack([x[band], y[band] - DETAIL_BELOW], 1))
    detail = np.ones_like(skin)
    detail[by, bx] = np.where(gap[:, None] < 0.005, fine[sy[at], sx[at]], 1.0)
    clean = fair * detail

    # Sparse strands thinning out from the edge.
    noise = ndimage.gaussian_filter(rng.standard_normal(size), 1.5)
    noise = 0.0006 * noise / noise.std()
    t = np.clip(1 - (edge + noise) / FEATHER, 0, 1)
    strands = groom.read_image(glb, groom.image_of(glb, crop))[..., 0]
    ty, tx = np.mgrid[0 : size[0], 0 : size[1]]
    hair = strands[
        (ty / groom.STRAND_SCALE).astype(int) % strands.shape[0],
        (tx / groom.STRAND_SCALE).astype(int) % strands.shape[1],
    ]
    rank = np.empty(hair.size)
    rank[np.argsort(hair, axis=None, kind="stable")] = np.linspace(0, 1, hair.size)
    rank = rank.reshape(size)
    strand = np.clip((rank - 1 + 0.05 + 0.45 * t) * 20, 0, 1) * (t > 0)
    crown = (
        glb.view(crop["attributes"]["COLOR_0"])[shell].astype(np.float64).mean(0)[:3]
    )
    grey = (
        groom.srgb_to_linear(np.stack([hair, hair, hair * 0.97], -1))
        * crown.mean()
        * 2.4
    )
    painted = clean * (1 - strand[..., None]) + grey * strand[..., None]

    share = smooth((BAND - edge) / EASE) * smooth((SIDES + EASE - np.abs(x)) / EASE)
    share = (share * bare)[..., None]
    out = skin * (1 - share) + painted * share

    groom.replace_images(glb, {index: groom.linear_to_srgb(out)})
    mesh.setdefault("extras", {})[MARK] = True
    glb.save(MODEL)
    print(
        f"{MODEL.name}: hairline feathered over {FEATHER * 1000:.0f} mm, "
        f"{int(band.sum())} texels within {BAND * 1000:.0f} mm repainted"
    )


if __name__ == "__main__":
    main()
