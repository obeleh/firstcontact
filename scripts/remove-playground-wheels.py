#!/usr/bin/env python3
"""Take the two play steering wheels off the Embassy's climbing frame.

Each wheel is a rim, five spokes, a hub and the bar it hangs from, between
two corner posts of a tower. Safe to repeat: without wheels nothing changes.

    python3 scripts/remove-playground-wheels.py

Rewrites assets/embassy-playground.glb. Needs numpy.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("hubs", ROOT / "scripts/smooth-playground-hubs.py")
hubs = importlib.util.module_from_spec(spec)
spec.loader.exec_module(hubs)

# Where the wheels hang, in the model's own coordinates: between the rails
# and the roof, at the outer side of each tower.
Y = (2.5, 3.2)
Z = (0.35, 2.1)
SIDES = ((1.9, 2.2), (7.7, 8.0))


def main():
    glb = hubs.cars.Glb(hubs.MODEL)
    doc = glb.doc
    court = next(n for n in doc["nodes"] if n.get("name") == "Garden court 1")
    # The node's offset is included, so only the map's own offset is left out.
    offset = np.array(court.get("translation", [0, 0, 0]))
    removed = 0
    for prim in doc["meshes"][court["mesh"]]["primitives"]:
        pos = glb.view(prim["attributes"]["POSITION"]) + offset
        tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
        near = np.zeros(len(pos), bool)
        for lo, hi in SIDES:
            near |= (pos[:, 0] > lo) & (pos[:, 0] < hi) & (pos[:, 1] > Y[0]) & (pos[:, 1] < Y[1]) & (pos[:, 2] > Z[0]) & (pos[:, 2] < Z[1])
        # Only pieces that lie wholly inside; posts run through and stay.
        part = tris[near[tris].any(1)]
        if not len(part):
            continue
        used = np.unique(part)
        drop = np.zeros(len(pos), bool)
        for piece in hubs.pieces(pos[used], np.searchsorted(used, part)):
            if near[used[piece]].all():
                drop[used[piece]] = True
                removed += 1
        keep = tris[~drop[tris].any(1)].reshape(-1)
        if len(keep) < tris.size:
            kind = np.uint16 if len(pos) < 65536 else np.uint32
            prim["indices"] = glb.append(keep.astype(kind), hubs.cars.ELEMENTS, "SCALAR")
    print(f"{removed} pieces removed")
    if removed:
        glb.save(hubs.MODEL)


if __name__ == "__main__":
    main()
