#!/usr/bin/env python3
"""Give the veteran's eyelids smooth, outward normals.

Opening the veteran's eyes on the scan (see assets/CREDITS.md) moved about
a thousand vertices round the eyes. That folded thin slivers of triangles
along the lid margins, and the normals left there point up, down or into
the head: the upper lids catch the sky as pale grey streaks and the band
under the brow turns black.

This replaces the normals round each eye with those of a relaxed copy of
the surface. The relaxed copy irons out the folds but keeps the brow, the
lid bulge and the curve of the eye, so the lids shade like the skin round
them. The positions, UVs and morph targets stay as they are. The weight
fades out from each eye, so the rest of the face keeps its scanned normals,
averaged across the scan's UV seams so they meet without a crease.

Inside the lid opening the painted eye gets the normals of a round eyeball,
so its wet surface catches a small, sharp highlight.

Landmarks, in the head joint's frame (metres, facing -Z), as in
scripts/add-face-shapes.py: pupils at x +-0.031, y 0.649; brows at 0.666.

    uv run --no-project --with numpy python scripts/smooth-veteran-eyelids.py

Rewrites assets/kit/torso.glb. A model already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("cars", ROOT / "scripts/make-street-cars.py")
cars = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cars)

MODEL = ROOT / "assets" / "kit" / "torso.glb"
HEAD = "Veteran head"
MARK = "smoothEyelids"


def eye_weight(v):
    """1 over each eye and its lids, fading out by the cheek, temple and
    the top of the brow. Only the front of the face."""
    across = np.exp(-0.5 * ((np.abs(v[:, 0]) - 0.033) / 0.016) ** 2)
    up = np.exp(-0.5 * ((v[:, 1] - 0.652) / 0.011) ** 2)
    front = np.clip((-0.09 - v[:, 2]) / 0.02, 0.0, 1.0)
    return np.clip(1.6 * across * up, 0.0, 1.0) * front


def eyeball(v):
    """The normals of a round eye under the lid opening, and a weight that is
    1 inside the opening and fades out over its margin."""
    side = np.sign(v[:, 0])
    dx = v[:, 0] - side * 0.0315
    dy = v[:, 1] - 0.650
    inside = np.hypot(dx / 0.0135, dy / 0.0062)
    weight = np.clip((1.05 - inside) / 0.3, 0.0, 1.0) * (v[:, 2] < -0.09)
    radius = 0.012
    dz = -np.sqrt(np.maximum(radius**2 - dx**2 - dy**2, (0.4 * radius) ** 2))
    n = np.stack([dx, dy, dz], 1)
    return n / np.linalg.norm(n, axis=1, keepdims=True), weight


def vertex_normals(v, tris):
    face = np.cross(v[tris[:, 1]] - v[tris[:, 0]], v[tris[:, 2]] - v[tris[:, 0]])
    n = np.zeros_like(v)
    for k in range(3):
        np.add.at(n, tris[:, k], face)
    return n / (np.linalg.norm(n, axis=1, keepdims=True) + 1e-12)


def relax(v, tris, weight, rounds=60):
    """Move each weighted vertex part way to the mean of its neighbours."""
    edges = np.concatenate([tris[:, [0, 1]], tris[:, [1, 2]], tris[:, [2, 0]]])
    edges = np.unique(np.sort(edges, 1), axis=0)
    count = np.zeros(len(v))
    np.add.at(count, edges.ravel(), 1)
    out = v.copy()
    for _ in range(rounds):
        total = np.zeros_like(out)
        np.add.at(total, edges[:, 0], out[edges[:, 1]])
        np.add.at(total, edges[:, 1], out[edges[:, 0]])
        mean = total / np.maximum(count, 1)[:, None]
        out += 0.5 * weight[:, None] * (mean - out)
    return out


def main():
    glb = cars.Glb(MODEL)
    node = next(n for n in glb.doc["nodes"] if n.get("name") == HEAD)
    mesh = glb.doc["meshes"][node["mesh"]]
    if mesh.get("extras", {}).get(MARK):
        print(f"{HEAD}: already done")
        return
    for prim in mesh["primitives"]:
        v = glb.view(prim["attributes"]["POSITION"]).astype(np.float64)
        normals = glb.view(prim["attributes"]["NORMAL"])
        # The scan splits its UVs along seams, one being under the brows.
        # Weld the split copies so the lids shade across them as one surface.
        _, weld = np.unique(np.round(v / 2e-5), axis=0, return_inverse=True)
        weld = weld.ravel()
        tris = weld[glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)]
        welded = np.zeros((weld.max() + 1, 3))
        welded[weld] = v
        weight = eye_weight(welded)
        smooth = vertex_normals(relax(welded, tris, weight), tris)[weld]
        old = normals.astype(np.float64)
        seam = np.zeros_like(welded)
        np.add.at(seam, weld, old)
        seam = seam[weld] / np.linalg.norm(seam[weld], axis=1, keepdims=True)
        w = weight[weld][:, None]
        new = seam * (1.0 - w) + smooth * w
        ball, inside = eyeball(v)
        new = new * (1.0 - inside[:, None]) + ball * inside[:, None]
        new /= np.linalg.norm(new, axis=1, keepdims=True)
        turned = np.degrees(np.arccos(np.clip((new * old).sum(1), -1.0, 1.0)))
        print(f"{HEAD}: {int((w > 0.01).sum())} normals round the eyes, {int((turned > 30).sum())} turned over 30 degrees")
        normals[:] = new.astype(np.float32)
    mesh.setdefault("extras", {})[MARK] = True
    glb.save(MODEL)


if __name__ == "__main__":
    main()
