#!/usr/bin/env python3
"""Close the pinholes at the ends of the Embassy bakery's loaves.

Each loaf in assets/embassy-bread.glb has a scored ear that, where the score
runs out at the loaf's ends, crumples through the crust: a few triangles
there face inwards, and from the street one of them showed as a pale pinhole.
This irons those crumples out: the vertices of inward-facing triangles near
the ends, and two rings around them, are relaxed towards their neighbours'
average a fixed number of times, then their normals are recomputed. The
bread material is also made double-sided, so any sliver left still shows
crust. A loaf already treated is left as it is, so it is safe to repeat.

    python3 scripts/close-bread-pinholes.py

Rewrites assets/embassy-bread.glb. Needs numpy.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("cars", ROOT / "scripts/make-street-cars.py")
cars = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cars)

MODEL = ROOT / "assets" / "embassy-bread.glb"
ENDS = 0.7  # fraction of the loaf's half-length beyond which crumples are ironed
PASSES = 30


def iron(pos, nrm, tris):
    """Relax the crumpled ends on the welded surface; return vertices moved."""
    _, weld = np.unique(pos.round(5), axis=0, return_inverse=True)
    weld = weld.ravel()
    wpos = np.zeros((weld.max() + 1, 3))
    np.add.at(wpos, weld, pos)
    wpos /= np.bincount(weld)[:, None]
    wn = np.zeros_like(wpos)
    np.add.at(wn, weld, nrm)
    wt = weld[tris]
    face = np.cross(wpos[wt[:, 1]] - wpos[wt[:, 0]], wpos[wt[:, 2]] - wpos[wt[:, 0]])
    bad = np.einsum("ij,ij->i", face, wn[wt].sum(1)) < 0
    half = np.abs(wpos[:, 0]).max()
    bad &= np.abs(wpos[wt].mean(1)[:, 0]) > ENDS * half
    if not bad.any():
        return 0
    edges = np.concatenate([wt[:, [0, 1]], wt[:, [1, 2]], wt[:, [2, 0]]])
    edges = np.unique(np.sort(edges, 1), axis=0)
    region = np.zeros(len(wpos), bool)
    region[wt[bad].ravel()] = True
    for _ in range(2):
        grow = region.copy()
        grow[edges[region[edges[:, 0]], 1]] = True
        grow[edges[region[edges[:, 1]], 0]] = True
        region = grow
    count = np.zeros(len(wpos))
    for a in (0, 1):
        np.add.at(count, edges[:, a], 1)
    for _ in range(PASSES):
        total = np.zeros_like(wpos)
        for a, b in ((0, 1), (1, 0)):
            np.add.at(total, edges[:, a], wpos[edges[:, b]])
        average = total / np.maximum(count, 1)[:, None]
        wpos[region] += 0.5 * (average[region] - wpos[region])
    face = np.cross(wpos[wt[:, 1]] - wpos[wt[:, 0]], wpos[wt[:, 2]] - wpos[wt[:, 0]])
    fresh = np.zeros_like(wpos)
    for k in range(3):
        np.add.at(fresh, wt[:, k], face)
    fresh /= np.linalg.norm(fresh, axis=1, keepdims=True)
    out = region[weld]
    pos[out] = wpos[weld[out]]
    nrm[out] = fresh[weld[out]]
    return int(region.sum())


def main():
    glb = cars.Glb(MODEL)
    material = glb.doc["materials"][0]
    if material.get("doubleSided"):
        print("already done")
        return
    material["doubleSided"] = True
    for mesh in glb.doc["meshes"]:
        for prim in mesh["primitives"]:
            a = prim["attributes"]
            pos = glb.view(a["POSITION"])
            nrm = glb.view(a["NORMAL"])
            tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
            p, n = pos.astype(np.float64), nrm.astype(np.float64)
            moved = iron(p, n, tris)
            pos[:] = p
            nrm[:] = n
            acc = glb.doc["accessors"][a["POSITION"]]
            acc["min"], acc["max"] = pos.min(0).tolist(), pos.max(0).tolist()
            print(mesh.get("name"), "ironed", moved)
    glb.save(MODEL)


if __name__ == "__main__":
    main()
