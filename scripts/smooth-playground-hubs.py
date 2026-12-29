#!/usr/bin/env python3
"""Round off the axles and hubs on the Embassy's noughts-and-crosses frames.

The playground model draws each block's axle and its two end hubs as
ten-sided prisms, so they read as faceted at the distance a player stands
from the blocks. This replaces every such prism in the frame mesh with a
48-sided cylinder of the same length, radius, centre and colour. Prisms that
were already replaced are not touched, so it is safe to repeat.

    python3 scripts/smooth-playground-hubs.py

Rewrites assets/embassy-playground.glb. Needs numpy.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("cars", ROOT / "scripts/make-street-cars.py")
cars = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cars)

MODEL = ROOT / "assets" / "embassy-playground.glb"
SIDES = 48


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


def is_decagon_prism(points):
    """A prism of ten sides around the Z axis (the axle direction)."""
    if len(points) != 60:
        return False
    d = points[:, :2] - (points[:, :2].min(0) + points[:, :2].max(0)) / 2
    angles = np.unique(np.round(np.degrees(np.arctan2(d[:, 1], d[:, 0]))))
    return len(angles) == 10


def cylinder(centre, radius, z0, z1):
    """A Z-axis cylinder: smooth sides and flat end caps, outward winding."""
    t = np.linspace(0, 2 * np.pi, SIDES, endpoint=False)
    ring = np.stack([np.cos(t), np.sin(t)], 1)
    xy = centre + ring * radius
    pos, nrm, idx = [], [], []
    # Sides.
    for z in (z0, z1):
        pos += [(x, y, z) for x, y in xy]
        nrm += [(x, y, 0.0) for x, y in ring]
    for i in range(SIDES):
        j = (i + 1) % SIDES
        idx += [i, j, SIDES + j, i, SIDES + j, SIDES + i]
    # Caps.
    for z, n in ((z0, -1.0), (z1, 1.0)):
        base = len(pos)
        pos.append((centre[0], centre[1], z))
        nrm.append((0.0, 0.0, n))
        pos += [(x, y, z) for x, y in xy]
        nrm += [(0.0, 0.0, n)] * SIDES
        for i in range(SIDES):
            j = (i + 1) % SIDES
            a, b = base + 1 + i, base + 1 + j
            idx += [base, b, a] if n < 0 else [base, a, b]
    return np.array(pos, np.float32), np.array(nrm, np.float32), np.array(idx)


def main():
    glb = cars.Glb(MODEL)
    doc = glb.doc
    frame = next(n for n in doc["nodes"] if n.get("name") == "Noughts and crosses 1 frame")
    changed = 0
    for prim in doc["meshes"][frame["mesh"]]["primitives"]:
        if doc["materials"][prim["material"]]["name"] != "Enamel":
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
            points = pos[piece]
            if not is_decagon_prism(points):
                continue
            lo, hi = points.min(0), points.max(0)
            centre = (lo[:2] + hi[:2]) / 2
            radius = np.hypot(*(points[:, :2] - centre).T).max()
            p, n, i = cylinder(centre, radius, lo[2], hi[2])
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
        # Orphaned vertices stay in the buffer but no triangle uses them.
        indices = np.concatenate([keep] + new_idx)
        index_type = np.uint16 if count < 65536 else np.uint32
        prim["attributes"] = {
            "POSITION": glb.append(np.concatenate(new_pos).astype(np.float32), cars.ARRAY, "VEC3"),
            "NORMAL": glb.append(np.concatenate(new_nrm).astype(np.float32), cars.ARRAY, "VEC3"),
            "COLOR_0": glb.append(np.concatenate(new_col).astype(np.uint16), cars.ARRAY, "VEC4", normalized=True),
        }
        prim["indices"] = glb.append(indices.astype(index_type), cars.ELEMENTS, "SCALAR")
    if changed:
        glb.save(MODEL)
    print(f"rounded {changed} axle and hub prisms")


if __name__ == "__main__":
    main()
