#!/usr/bin/env python3
"""Lay the edge of the veteran's crop down onto his scalp.

The crop in assets/kit/torso.glb is a shell about 8 mm off the scalp with
strand cards on it (see scripts/groom-veteran-hair.py). Its edge stood up
as a ledge that read as a dark seam at the temples. This:

- lowers the shell over the last 2.5 cm to its edge until it lies on the
  scalp, carrying the cards rooted there with it;
- paints thinning grey hair onto the temples and above the ears for about
  2 cm beyond the edge, so the hair fades into the skin instead of ending.

    uv run --no-project --with numpy --with pillow python scripts/taper-veteran-crop.py

Rewrites assets/kit/torso.glb. A model already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("groom", ROOT / "scripts/groom-veteran-hair.py")
groom = importlib.util.module_from_spec(spec)
spec.loader.exec_module(groom)

MARK = "taperedCrop"
# Over how far in from its edge the shell comes down, and how far it still
# stands off the scalp at the edge, in metres.
TAPER, LEFT = 0.025, 0.0006
# How far beyond the edge thin hair reaches at the temples and sides.
BEYOND = 0.02


def smooth(t):
    t = np.clip(t, 0.0, 1.0)
    return t * t * (3 - 2 * t)


def main():
    glb = groom.cars.Glb(groom.MODEL)
    crop_mesh, crop = groom.primitive(glb, groom.CROP)
    extras = crop_mesh.setdefault("extras", {})
    if extras.get(MARK):
        print(f"{groom.CROP}: already done")
        return
    if not extras.get(groom.MARK):
        raise SystemExit("run scripts/groom-veteran-hair.py first")
    _, head = groom.primitive(glb, groom.HEAD)

    positions = glb.view(crop["attributes"]["POSITION"])
    normals = glb.view(crop["attributes"]["NORMAL"])
    v = positions.astype(np.float64)
    tris = glb.view(crop["indices"]).reshape(-1, 3).astype(np.int64)
    roots = groom.components(len(v), tris)
    ids, counts = np.unique(roots, return_counts=True)
    shell = roots == ids[counts.argmax()]
    # Its edge, with the copies split along its UV seams welded first.
    weld = np.unique(np.round(v / 1e-5).astype(np.int64), axis=0, return_inverse=True)[1].ravel()
    rim = np.isin(weld, groom.boundary(weld[tris[shell[tris[:, 0]]]])) & shell
    edge = v[rim]
    from_edge, _ = groom.nearest(v, edge)

    face_v = glb.view(head["attributes"]["POSITION"]).astype(np.float64)
    face_n = glb.view(head["attributes"]["NORMAL"]).astype(np.float64)
    _, on = groom.nearest(v, face_v)
    n = face_n[on]
    height = np.einsum("ij,ij->i", v - face_v[on], n)
    # Down to LEFT at the edge, untouched TAPER in from it.
    keep = smooth(from_edge / TAPER)
    target = height * keep + np.minimum(height, LEFT) * (1 - keep)
    shift = -n * (height - target)[:, None]
    shift[~shell] = 0.0

    # Each card moves with the shell under its root.
    shell_index = np.flatnonzero(shell)
    for card in ids[ids != ids[counts.argmax()]]:
        part = roots == card
        depth, under = groom.nearest(v[part], v[shell])
        shift[part] = shift[shell_index[under[depth.argmin()]]]
    positions[:] = (v + shift).astype(np.float32)
    # The lowered rim tilts towards the scalp; its normals follow the scalp's.
    low = shell & (keep < 1)
    blend = normals[low] * keep[low, None] + n[low] * (1 - keep[low, None])
    normals[low] = (blend / np.linalg.norm(blend, axis=1, keepdims=True)).astype(np.float32)
    accessor = glb.doc["accessors"][crop["attributes"]["POSITION"]]
    accessor["min"] = positions.min(0).tolist()
    accessor["max"] = positions.max(0).tolist()

    # Thin hair beyond the edge at the temples and sides, not the forehead.
    face_uv = groom.uvs(glb, head["attributes"]["TEXCOORD_0"]).astype(np.float64)
    face_tris = glb.view(head["indices"]).reshape(-1, 3).astype(np.int64)
    beyond, _ = groom.nearest(face_v, edge)
    to_shell, _ = groom.nearest(face_v, v[shell])
    outside = to_shell > 0.002
    weight = np.where(outside, 1 - smooth(beyond / BEYOND), 1.0)
    weight *= smooth((np.abs(face_v[:, 0]) - 0.045) / 0.012)
    weight *= face_v[:, 1] > 0.6
    skin_index, strands_index = groom.image_of(glb, head), groom.image_of(glb, crop)
    skin = groom.read_image(glb, skin_index)
    strands = groom.read_image(glb, strands_index)[..., 0]
    field = np.nan_to_num(groom.rasterize(face_uv, face_tris, weight, skin.shape[:2]), nan=0.0)
    ys, xs = np.mgrid[0 : skin.shape[0], 0 : skin.shape[1]]
    tile = strands.shape[0]
    hair = strands[
        (ys / groom.STRAND_SCALE).astype(int) % tile, (xs / groom.STRAND_SCALE).astype(int) % tile
    ]
    colour = glb.view(crop["attributes"]["COLOR_0"])[shell].astype(np.float64).mean(0)[:3]
    grey = groom.srgb_to_linear(np.stack([hair, hair, hair * 0.97], -1)) * colour.mean() * 2.4
    # Only the brighter strands of the tile survive as the hair thins.
    cover = np.clip((hair - (1 - field) * 0.9 * hair.max()) * 4, 0.0, 1.0) * field * 0.8
    painted = groom.srgb_to_linear(skin) * (1 - cover[..., None]) + grey * cover[..., None]
    groom.replace_images(glb, {skin_index: groom.linear_to_srgb(painted)})
    extras[MARK] = True
    glb.save(groom.MODEL)
    print(
        f"lowered {int((np.linalg.norm(shift, axis=1) > 1e-4).sum())} vertices, "
        f"at most {np.linalg.norm(shift, axis=1).max() * 1000:.1f} mm; "
        f"painted {int((cover > 0.01).sum())} texels"
    )


if __name__ == "__main__":
    main()
