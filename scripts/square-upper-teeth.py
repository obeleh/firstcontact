#!/usr/bin/env python3
"""Square the upper front teeth of both scanned faces' mouths.

The teeth that scripts/add-mouth-interior.py takes from ICT-FaceKit narrow
towards their biting edge: the incisors' corners are bevelled and the
laterals and canines taper. With dark gaps between them, at 1.1 m in the
game the upper teeth read as a row of points.

Each upper front tooth (incisors, laterals, canines) is widened towards its
edge to its own widest 3.5-7 mm up, along the arch, so the crowns end square
and the gaps between them close to thin lines. The teeth are found as the
connected pieces that `jawOpen` does not move.

    uv run -q --no-project --with numpy --with scipy python scripts/square-upper-teeth.py

Rewrites assets/kit/torso.glb. Run it after scripts/add-mouth-interior.py. A
model already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location(
    "arkit", ROOT / "scripts/add-arkit-shapes.py"
)
arkit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(arkit)

MODEL = ROOT / "assets" / "kit" / "torso.glb"
MOUTHS = ("face1 mouth", "Veteran head mouth")
MARK = "squaredTeeth"
# The front six are centred within this of the centre line, metres.
FRONT = 0.016
# Widen up to this height above the edge, to the widest found in the next
# as much again.
REFERENCE = 0.0035
MOST = 1.6


def sparse(glb, index):
    """A sparse accessor's values as a dense array."""
    a = glb.doc["accessors"][index]
    out = np.zeros((a["count"], 3))
    if "sparse" not in a:
        return glb.view(index).astype(np.float64)
    s = a["sparse"]
    views = glb.doc["bufferViews"]
    kind = np.uint32 if s["indices"]["componentType"] == 5125 else np.uint16
    at = views[s["indices"]["bufferView"]].get("byteOffset", 0) + s["indices"].get(
        "byteOffset", 0
    )
    i = np.frombuffer(glb.bin, kind, s["count"], at).astype(np.int64)
    at = views[s["values"]["bufferView"]].get("byteOffset", 0) + s["values"].get(
        "byteOffset", 0
    )
    out[i] = np.frombuffer(glb.bin, np.float32, s["count"] * 3, at).reshape(-1, 3)
    return out


def square(p):
    """Widen one tooth's lower crown to its width REFERENCE above its edge."""
    centre = p.mean(0)
    xz = p[:, [0, 2]] - centre[[0, 2]]
    across = np.linalg.svd(xz, full_matrices=False)[2][0]
    u = xz @ across
    up = p[:, 1] - p[:, 1].min()
    band = (up > REFERENCE) & (up < 2 * REFERENCE)
    out = p.copy()
    for side in (-1, 1):
        mine = side * u > 0
        if not (band & mine).any():
            return p
        reference = (side * u)[band & mine].max()
        low = mine & (up < REFERENCE)
        for i in np.nonzero(low)[0]:
            level = np.abs(up - up[i]) < 0.0004
            width = (side * u)[level & mine].max()
            scale = min(reference / max(width, 1e-5), MOST)
            t = 1 - up[i] / REFERENCE
            grow = (scale - 1) * min(1.0, 2 * t) * u[i]
            out[i, [0, 2]] += grow * across
    return out


def main():
    glb = arkit.cars.Glb(MODEL)
    done = []
    for name in MOUTHS:
        node = next(n for n in glb.doc["nodes"] if n.get("name") == name)
        mesh = glb.doc["meshes"][node["mesh"]]
        if mesh.get("extras", {}).get(MARK):
            continue
        prim = next(
            p
            for p in mesh["primitives"]
            if glb.doc["materials"][p["material"]]["name"].endswith("teeth")
        )
        positions = glb.view(prim["attributes"]["POSITION"])
        rest = positions.astype(np.float64)
        tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
        moves = (
            np.linalg.norm(sparse(glb, prim["targets"][0]["POSITION"]), axis=1) > 1e-5
        )
        edges = np.concatenate([tris[:, [0, 1]], tris[:, [1, 2]]])
        graph = coo_matrix((np.ones(len(edges)), edges.T), shape=(len(rest), len(rest)))
        roots = connected_components(graph, directed=False)[1]
        front = rest[:, 2] < rest[:, 2].min() + 0.015
        out = rest.copy()
        teeth = 0
        for root in np.unique(roots):
            tooth = roots == root
            if (
                tooth.sum() < 40
                or moves[tooth].any()
                or not front[tooth].any()
                or abs(rest[tooth, 0].mean()) > FRONT
            ):
                continue
            out[tooth] = square(rest[tooth])
            teeth += 1
        positions[:] = out.astype(np.float32)
        glb.view(prim["attributes"]["NORMAL"])[:] = arkit.vertex_normals(
            out, tris
        ).astype(np.float32)
        accessor = glb.doc["accessors"][prim["attributes"]["POSITION"]]
        accessor["min"] = out.min(0).tolist()
        accessor["max"] = out.max(0).tolist()
        mesh.setdefault("extras", {})[MARK] = True
        done.append(f"{name}: {teeth} upper front teeth squared")
    if not done:
        print(f"{MODEL.name}: teeth already squared")
        return
    glb.save(MODEL)
    print(f"{MODEL.name}: " + "; ".join(done))


if __name__ == "__main__":
    main()
