#!/usr/bin/env python3
"""Keep only the collar of the rigid jacket shell.

After scripts/trim-jacket-skirt.py, the old rigid jacket shell in the chest
scenes of assets/kit/torso.glb (`torso_camo0`, and `Veteran 0` for the
veteran's open shirt) still covered the shoulders and the back on the
chest joint. The skinned jacket draws those and follows the arms, but the
rigid shoulder caps stayed put: with the rifle up they stood out behind
the upper arm as a second rounded lobe, and on the veteran's back as a
camouflage hump over his pack. This keeps only the shell's collar round
the neck, which the skinned jacket does not draw.

    uv run --no-project --with numpy --with pillow python scripts/trim-jacket-shoulders.py

Rewrites assets/kit/torso.glb. A model already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, ROOT / "scripts" / file)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


cars = load("cars", "make-street-cars.py")
pieces = load("pieces", "glb-pieces.py")

MODEL = ROOT / "assets" / "kit" / "torso.glb"
SHELLS = ("torso_camo0", "Veteran 0")
MARK = "collarOnly"
# The collar in the chest frame: triangles centred above this height and
# within this far of the neck's axis.
COLLAR_FROM = 0.42
COLLAR_REACH = 0.125
NECK_Z = -0.02


def main():
    glb = cars.Glb(MODEL)
    doc = glb.doc
    prims = []
    for name in SHELLS:
        node = next(n for n in doc["nodes"] if n.get("name") == name)
        mesh = doc["meshes"][node["mesh"]]
        extras = mesh.get("extras", {})
        if extras.get(MARK):
            print(f"{name}: already done")
            return
        assert extras.get("trimmedSkirt"), "run scripts/trim-jacket-skirt.py first"
        prims.append((mesh, mesh["primitives"][0]))
    first = prims[0][1]
    at = glb.view(first["attributes"]["POSITION"]).copy()
    tris = glb.view(first["indices"]).reshape(-1, 3).copy()
    centre = at[tris].mean(1)
    reach = np.hypot(centre[:, 0], centre[:, 2] - NECK_Z)
    kept = tris[(centre[:, 1] > COLLAR_FROM) & (reach < COLLAR_REACH)]
    shared = (first["indices"], first["attributes"]["POSITION"])
    indices = glb.append(kept.reshape(-1).astype(np.uint32), 34963, "SCALAR")
    for mesh, prim in prims:
        assert (prim["indices"], prim["attributes"]["POSITION"]) == shared
        prim["indices"] = indices
        mesh["extras"][MARK] = True
    pieces.prune(glb)
    glb.save(MODEL)
    print(f"kept {len(kept)} of {len(tris)} triangles")


if __name__ == "__main__":
    main()
