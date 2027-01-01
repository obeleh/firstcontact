#!/usr/bin/env python3
"""Tuck the helmeted face's neck inside its collar.

The scanned neck of `face1` (the rifleman's and the observer's head) flares
out to the shoulders where it was cut, in its bottom 2.5 cm. The rolled
collar of the helmeted head (`torso_43442e1`) sits over that flare, and
behind and beside the neck the flare stood up to 3 cm out through the
collar. It showed as a jagged skin-coloured strip along the outside of the
collar wherever its back and underside came into view: with the head
flexed forward or turned, and in deaths. Both pieces hang from the head,
so the strip was the same in every pose and only its view changed.

So every neck vertex below the chin that a level ray out from the collar's
axis meets the collar's inner face beyond is pulled in along that ray to
GAP inside it. The chin and the jaw are left where they are, and so is the
rest of the neck, which already runs inside the collar.

    uv run -q --no-project --with numpy --with scipy python scripts/tuck-rifleman-neck.py

Rewrites assets/kit/torso.glb. Run it after scripts/paint-veteran-lid-margins.py.
A model already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, ROOT / path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


arkit = load("arkit", "scripts/add-arkit-shapes.py")

MODEL = ROOT / "assets" / "kit" / "torso.glb"
FACE = "face1"
COLLAR = "torso_43442e1"
MARK = "tuckedNeck"
# Metres, in the head's frame: the collar is the helmeted head's piece below
# TOP, and the neck below CHIN is the part that runs down into it.
TOP = 0.58
CHIN = 0.515
# How far inside the collar's inner face the neck ends up.
GAP = 0.0025


def inner(origins, directions, a, b, c):
    """Per ray, the nearest distance at which it meets a triangle (NaN for a
    miss), Moller-Trumbore."""
    e1, e2 = b - a, c - a
    out = np.full(len(origins), np.nan)
    for k, (o, d) in enumerate(zip(origins, directions)):
        h = np.cross(d, e2)
        det = (e1 * h).sum(1)
        ok = np.abs(det) > 1e-12
        f = np.where(ok, 1.0 / np.where(ok, det, 1.0), 0.0)
        s = o - a
        u = f * (s * h).sum(1)
        q = np.cross(s, e1)
        v = f * (q @ d)
        t = f * (e2 * q).sum(1)
        hit = ok & (u >= 0) & (v >= 0) & (u + v <= 1) & (t > 0)
        if hit.any():
            out[k] = t[hit].min()
    return out


def main():
    glb = arkit.cars.Glb(MODEL)
    nodes = {n.get("name"): n for n in glb.doc["nodes"]}
    mesh = glb.doc["meshes"][nodes[FACE]["mesh"]]
    if mesh.get("extras", {}).get(MARK):
        print(f"{MODEL.name}: neck already tucked")
        return
    (prim,) = mesh["primitives"]
    collar = glb.doc["meshes"][nodes[COLLAR]["mesh"]]["primitives"][0]
    ring = glb.view(collar["attributes"]["POSITION"]).astype(np.float64)
    tris = glb.view(collar["indices"]).reshape(-1, 3).astype(np.int64)
    tris = tris[(ring[tris][:, :, 1] < TOP).all(1)]
    low = ring[np.unique(tris)]
    axis = (low.min(0) + low.max(0)) / 2
    points = glb.view(prim["attributes"]["POSITION"]).astype(np.float64)
    neck = np.flatnonzero(points[:, 1] < CHIN)
    origins = np.column_stack([np.full(len(neck), axis[0]), points[neck, 1], np.full(len(neck), axis[2])])
    out = points[neck] - origins
    out[:, 1] = 0
    reach = np.linalg.norm(out, axis=1)
    out /= reach[:, None]
    wall = inner(origins, out, ring[tris[:, 0]], ring[tris[:, 1]], ring[tris[:, 2]])
    through = ~np.isnan(wall) & (reach > wall - GAP)
    moved = neck[through]
    points[moved] = origins[through] + out[through] * (wall[through] - GAP)[:, None]
    depth = (reach - wall)[through]
    prim["attributes"]["POSITION"] = glb.append(points.astype(np.float32), 34962, "VEC3")
    acc = glb.doc["accessors"][prim["attributes"]["POSITION"]]
    acc["min"] = points.min(0).astype(np.float32).tolist()
    acc["max"] = points.max(0).astype(np.float32).tolist()
    mesh.setdefault("extras", {})[MARK] = True
    arkit.compact(glb)
    glb.save(MODEL)
    print(
        f"{MODEL.name}: tucked {len(moved)} neck points, "
        f"{int((depth > 0).sum())} through the collar by up to {depth.max() * 1000:.1f} mm"
    )


if __name__ == "__main__":
    main()
