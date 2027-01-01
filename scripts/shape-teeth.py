#!/usr/bin/env python3
"""Square the upper front teeth of both scanned faces' mouths and recess
the side teeth.

The teeth that scripts/add-mouth-interior.py takes from ICT-FaceKit narrow
towards their biting edge: the incisors' corners are bevelled and the
laterals and canines taper. With dark gaps between them, at 1.1 m in the
game the upper teeth read as a row of points.

Each upper front tooth (incisors, laterals, canines) is widened towards its
edge to its own widest 3.5-7 mm up, along the arch, so the crowns end square,
the canines' cusps blunt, and the gaps between them close to thin lines. The
teeth are found as the connected pieces that `jawOpen` does not move; the
arch is a parabola through their centres.

The canines, premolars and molars of both rows stood in the opening's outer
ends as pale fragments 5-8 mm from the incisors. They go back, in and
towards the gum, behind the mouth corners, and the veteran's upper incisors
come down 1.5 mm below his low upper lip. His wider mouth still showed the
side teeth as grey wedges beside the tongue, so his go 3-4 mm further, the
lower ones down behind his lower lip; the rifleman's lower ones 2 mm.

    uv run -q --no-project --with numpy --with scipy python scripts/shape-teeth.py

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
MARK = "shapedTeeth"
# The front six are centred within this of the centre line, metres.
FRONT = 0.016
# Widen up to this height above the edge, to the widest found in the next
# as much again.
REFERENCE = 0.0035
# Enough to take a canine's 3.5 mm cusp to its 7 mm crown.
MOST = 2.2
# The side teeth go this far back, in towards the centre line and towards
# the gum, metres, in full from SIDE out and ramped in over the 1 mm before.
RECESS = np.array([0.0015, 0.001, 0.0035])
# And this much more: the veteran's wide mouth showed both rows, the
# rifleman's open jaw his lower row.
MORE = {
    "face1 mouth": {"upper": np.zeros(3), "lower": np.array([0.0005, 0.002, 0.002])},
    "Veteran head mouth": {
        "upper": np.array([0.001, 0.001, 0.003]),
        "lower": np.array([0.001, 0.003, 0.004]),
    },
}
# From the canines out, both rows: at the corners of an open mouth the
# canines were the pale wedges and slabs.
SIDE = {"upper": 0.0125, "lower": 0.0115}
# The veteran's upper lip hangs low at the centre and hid his incisors:
# his four upper incisors come down this far, to show a 2-4 mm arc.
DROP = {"face1 mouth": 0.0, "Veteran head mouth": 0.0015}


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


def square(p, arch):
    """Widen one tooth's lower crown to its width REFERENCE above its edge,
    along the arch `z = arch[0] x^2 + arch[1]`."""
    centre = p.mean(0)
    xz = p[:, [0, 2]] - centre[[0, 2]]
    across = np.array([1.0, 2 * arch[0] * centre[0]])
    across /= np.linalg.norm(across)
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
        pieces = [
            tooth
            for tooth in (roots == root for root in np.unique(roots))
            if tooth.sum() >= 40
        ]
        upper = [tooth for tooth in pieces if not moves[tooth].any()]
        centres = np.array([rest[tooth].mean(0) for tooth in upper])
        arch = np.polyfit(centres[:, 0] ** 2, centres[:, 2], 1)
        out = rest.copy()
        teeth = 0
        for tooth in upper:
            if abs(rest[tooth, 0].mean()) > FRONT:
                continue
            out[tooth] = square(rest[tooth], arch)
            if abs(rest[tooth, 0].mean()) < SIDE["upper"] - 0.001:
                out[tooth, 1] -= DROP[name]
            teeth += 1
        side = 0
        for tooth in pieces:
            x = rest[tooth, 0].mean()
            lower = moves[tooth].any()
            row = "lower" if lower else "upper"
            start = SIDE[row]
            share = np.clip((abs(x) - start + 0.001) / 0.001, 0.0, 1.0)
            if share == 0:
                continue
            gum = -1.0 if lower else 1.0
            recess = RECESS + MORE[name][row]
            out[tooth] += share * recess * [-np.sign(x), gum, 1.0]
            side += 1
        positions[:] = out.astype(np.float32)
        glb.view(prim["attributes"]["NORMAL"])[:] = arkit.vertex_normals(
            out, tris
        ).astype(np.float32)
        accessor = glb.doc["accessors"][prim["attributes"]["POSITION"]]
        accessor["min"] = out.min(0).tolist()
        accessor["max"] = out.max(0).tolist()
        mesh.setdefault("extras", {})[MARK] = True
        done.append(
            f"{name}: {teeth} upper front teeth squared, {side} side teeth recessed"
        )
    if not done:
        print(f"{MODEL.name}: teeth already shaped")
        return
    glb.save(MODEL)
    print(f"{MODEL.name}: " + "; ".join(done))


if __name__ == "__main__":
    main()
