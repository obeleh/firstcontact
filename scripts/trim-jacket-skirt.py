#!/usr/bin/env python3
"""Cut the rigid jacket shell off below the belt.

The chest scenes of assets/kit/torso.glb still carry the old rigid jacket
shell (`torso_camo0`, and `Veteran 0` for the veteran's open shirt) that
rides on the chest joint. The skinned body now draws the trousers and the
jacket, but below the belt the rigid shell stood 13 cm behind the spine.
When a soldier leaned into the rifle it swung out behind him as a round
seat, well clear of his real hips. This drops its triangles below the belt
so the skinned trousers show there.

    uv run --no-project --with numpy --with pillow python scripts/trim-jacket-skirt.py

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
SHELLS = ("torso_camo0", "Veteran 0")
MARK = "trimmedSkirt"
# The belt's top in the chest frame; the shell's triangles wholly below go.
BELT = 0.09


def main():
    glb = cars.Glb(MODEL)
    doc = glb.doc
    prims = []
    for name in SHELLS:
        node = next(n for n in doc["nodes"] if n.get("name") == name)
        mesh = doc["meshes"][node["mesh"]]
        if mesh.get("extras", {}).get(MARK):
            print(f"{name}: already done")
            return
        prims.append((mesh, mesh["primitives"][0]))
    first = prims[0][1]
    # Copies: the binary chunk can't grow while views into it are alive.
    heights = glb.view(first["attributes"]["POSITION"])[:, 1].copy()
    tris = glb.view(first["indices"]).reshape(-1, 3).copy()
    kept = tris[heights[tris].max(1) >= BELT]
    indices = glb.append(kept.reshape(-1).astype(np.uint32), 34963, "SCALAR")
    shared = (first["indices"], first["attributes"]["POSITION"])
    for mesh, prim in prims:
        assert (prim["indices"], prim["attributes"]["POSITION"]) == shared
        prim["indices"] = indices
        mesh.setdefault("extras", {})[MARK] = True
    glb.save(MODEL)
    print(f"kept {len(kept)} of {len(tris)} triangles")


if __name__ == "__main__":
    main()
