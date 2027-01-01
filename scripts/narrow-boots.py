#!/usr/bin/env python3
"""Narrow the soldier's boots to a boot's width.

The boot shell and sole were 13.6 cm across, a slab wider than a real
combat boot (about 11 cm), so walking boots could not come in under the
hips to a normal 8-12 cm track without the passing boot cutting through
the planted one. This narrows the foot 15% across, easing back to its full
width at the collar, which has to keep wrapping the trouser hem.

    uv run --no-project --with numpy python scripts/narrow-boots.py

Rewrites assets/kit/shin.glb. A model already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("cars", ROOT / "scripts/make-street-cars.py")
cars = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cars)

MODEL = ROOT / "assets" / "kit" / "shin.glb"
# The shell and the sole; the tongue and laces already sit inside the narrower shell.
PARTS = ("shin_493e32", "shin_272821")
ACROSS = 0.85
# Node frame: full narrowing below the ankle, none from the collar up.
ANKLE, COLLAR = -0.36, -0.31


def across(y):
    t = np.clip((y - ANKLE) / (COLLAR - ANKLE), 0.0, 1.0)
    t = t * t * (3.0 - 2.0 * t)
    return ACROSS + (1.0 - ACROSS) * t


def main():
    glb = cars.Glb(MODEL)
    for name in PARTS:
        node = next(n for n in glb.doc["nodes"] if n.get("name") == name)
        if node.get("extras", {}).get("narrowed"):
            print(f"{name}: already done")
            continue
        for prim in glb.doc["meshes"][node["mesh"]]["primitives"]:
            attrs = prim["attributes"]
            pos = glb.view(attrs["POSITION"])
            scale = across(pos[:, 1].copy())
            pos[:, 0] *= scale
            accessor = glb.doc["accessors"][attrs["POSITION"]]
            accessor["min"] = pos.min(0).tolist()
            accessor["max"] = pos.max(0).tolist()
            normal = glb.view(attrs["NORMAL"])
            normal[:, 0] /= scale
            normal /= np.linalg.norm(normal, axis=1, keepdims=True)
        node.setdefault("extras", {})["narrowed"] = True
        print(f"{name}: narrowed")
    glb.save(MODEL)


if __name__ == "__main__":
    main()
