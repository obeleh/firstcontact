#!/usr/bin/env python3
"""Round off the collars around the fire engine's pump outlets.

The pump panels on both sides of the Embassy fire engine draw each outlet's
alloy collar as an 18-sided disc with chamfered edges, so its outline looks
lumpy from the pavement. This replaces every such disc with a 64-sided one of
the same radii, chamfers, thickness, centre and colour. Discs that were
already replaced are not touched, so it is safe to repeat.

    python3 scripts/smooth-fire-engine-collars.py

Rewrites assets/embassy-fire-engine.glb. Needs numpy.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("cars", ROOT / "scripts/make-street-cars.py")
cars = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cars)

MODEL = ROOT / "assets" / "embassy-fire-engine.glb"
MESH = "Pumps and six roll up shutters"
MATERIAL = "Brushed alloy and brightwork"
SIDES = 64


def pieces(pos, tris):
    """Vertex groups joined by triangles or by sharing a position."""
    parent = np.arange(len(pos))

    def root(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    seen = {}
    for i, p in enumerate(map(tuple, pos.round(4))):
        parent[root(i)] = root(seen.setdefault(p, i))
    for a, b, c in tris:
        parent[root(a)] = root(b)
        parent[root(b)] = root(c)
    roots = np.array([root(i) for i in range(len(pos))])
    return [np.flatnonzero(roots == r) for r in np.unique(roots)]


def collar_profile(points):
    """(centre, x faces, x chamfers, cap radius, rim radius) of an 18-sided collar."""
    if len(points) != 108:
        return None
    lo, hi = points.min(0), points.max(0)
    centre = (lo + hi) / 2
    d = points - centre
    if np.ptp(d[:, 0]) > 0.5 * np.ptp(d[:, 1]):
        return None
    angles = np.unique(np.round(np.degrees(np.arctan2(d[:, 2], d[:, 1]))))
    if len(angles) != 18:
        return None
    xs = np.unique(np.round(np.abs(d[:, 0]), 4))
    rs = np.unique(np.round(np.hypot(d[:, 1], d[:, 2]), 4))
    if len(xs) != 2 or len(rs) != 2:
        return None
    return centre, xs.max(), xs.min(), rs.min(), rs.max()


def collar(centre, face, chamfer, cap, rim):
    """A disc about the X axis: flat faces, chamfered edges, a smooth rim."""
    t = np.linspace(0, 2 * np.pi, SIDES, endpoint=False)
    ring = np.stack([np.cos(t), np.sin(t)], 1)
    pos, nrm, idx = [], [], []

    def band(x0, r0, x1, r1, n_axial, n_radial):
        base = len(pos)
        for x, r in ((x0, r0), (x1, r1)):
            for c, s in ring:
                pos.append((x, c * r, s * r))
                nrm.append((n_axial, c * n_radial, s * n_radial))
        for i in range(SIDES):
            j = (i + 1) % SIDES
            idx.extend([base + i, base + j, base + SIDES + j, base + i, base + SIDES + j, base + SIDES + i])

    for side in (-1.0, 1.0):
        # Flat face.
        base = len(pos)
        pos.append((side * face, 0.0, 0.0))
        nrm.append((side, 0.0, 0.0))
        for c, s in ring:
            pos.append((side * face, c * cap, s * cap))
            nrm.append((side, 0.0, 0.0))
        for i in range(SIDES):
            j = (i + 1) % SIDES
            idx.extend([base, base + 1 + i, base + 1 + j])
        # Chamfer from the face out to the rim.
        band(side * face, cap, side * chamfer, rim, side * (rim - cap), face - chamfer)
    band(-chamfer, rim, chamfer, rim, 0.0, 1.0)
    pos = np.array(pos) + centre
    nrm = np.array(nrm)
    nrm /= np.linalg.norm(nrm, axis=1, keepdims=True)
    tris = np.array(idx).reshape(-1, 3)
    # Wind every triangle to face along its normals.
    a, b, c = pos[tris[:, 0]], pos[tris[:, 1]], pos[tris[:, 2]]
    flip = (np.cross(b - a, c - a) * nrm[tris].sum(1)).sum(1) < 0
    tris[flip] = tris[flip][:, [0, 2, 1]]
    return pos.astype(np.float32), nrm.astype(np.float32), tris.reshape(-1)


def main():
    glb = cars.Glb(MODEL)
    doc = glb.doc
    mesh = next(m for m in doc["meshes"] if m["name"] == MESH)
    changed = 0
    for prim in mesh["primitives"]:
        if doc["materials"][prim["material"]]["name"] != MATERIAL:
            continue
        attrs = prim["attributes"]
        pos = glb.view(attrs["POSITION"]).copy()
        nrm = glb.view(attrs["NORMAL"]).copy()
        col = glb.view(attrs["COLOR_0"]).copy()
        tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
        drop = np.zeros(len(pos), bool)
        new_pos, new_nrm, new_col, new_idx = [pos], [nrm], [col], []
        count = len(pos)
        for piece in pieces(pos, tris):
            profile = collar_profile(pos[piece])
            if profile is None:
                continue
            p, n, i = collar(*profile)
            new_pos.append(p)
            new_nrm.append(n)
            new_col.append(np.tile(col[piece[0]], (len(p), 1)))
            new_idx.append(i + count)
            count += len(p)
            drop[piece] = True
            changed += 1
        if not new_idx:
            continue
        keep = tris[~drop[tris].any(1)].reshape(-1)
        indices = np.concatenate([keep] + new_idx)
        index_type = np.uint16 if count < 65536 else np.uint32
        a = doc["accessors"][attrs["COLOR_0"]]
        prim["attributes"] = {
            "POSITION": glb.append(np.concatenate(new_pos).astype(np.float32), cars.ARRAY, "VEC3"),
            "NORMAL": glb.append(np.concatenate(new_nrm).astype(np.float32), cars.ARRAY, "VEC3"),
            "COLOR_0": glb.append(
                np.concatenate(new_col).astype(col.dtype), cars.ARRAY, a["type"], normalized=a.get("normalized", False)
            ),
        }
        prim["indices"] = glb.append(indices.astype(index_type), cars.ELEMENTS, "SCALAR")
    if changed:
        glb.save(MODEL)
    print(f"rounded {changed} pump outlet collars")


if __name__ == "__main__":
    main()
