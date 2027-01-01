#!/usr/bin/env python3
"""Stand the garden gate's two dressed posts round the opening in the wall.

The Embassy and its garden moved 7 m east, and the opening to the playground
with them, but the posts are part of the playground's model and stayed.
Safe to repeat: once they have moved nothing changes.

    python3 scripts/move-embassy-gate-posts.py

Rewrites assets/embassy-playground.glb. Needs numpy.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("hubs", ROOT / "scripts/smooth-playground-hubs.py")
hubs = importlib.util.module_from_spec(spec)
spec.loader.exec_module(hubs)

EAST = 7.0
# The old posts, in the model's own coordinates.
X, Z = (1.2, 2.2), (10.96, 11.76)


def main():
    glb = hubs.cars.Glb(hubs.MODEL)
    doc = glb.doc
    court = next(n for n in doc["nodes"] if n.get("name") == "Garden court 1")
    offset = np.array(court.get("translation", [0, 0, 0]))
    moved = 0
    for prim in doc["meshes"][court["mesh"]]["primitives"]:
        # Copies: nothing may look into the file's data while it grows.
        pos = np.array(glb.view(prim["attributes"]["POSITION"]))
        at = pos + offset
        post = (np.abs(at[:, 0]) > X[0]) & (np.abs(at[:, 0]) < X[1]) & (at[:, 2] > Z[0]) & (at[:, 2] < Z[1])
        tris = np.array(glb.view(prim["indices"])).reshape(-1, 3)
        whole = post[tris]
        assert (whole.all(1) == whole.any(1)).all(), "a post is joined to something else"
        if post.any():
            pos[post, 0] += EAST
            moved += int(post.sum())
            prim["attributes"]["POSITION"] = glb.append(pos.astype(np.float32), hubs.cars.ARRAY, "VEC3")
    print(f"{moved} corners moved")
    if moved:
        glb.save(hubs.MODEL)


if __name__ == "__main__":
    main()
