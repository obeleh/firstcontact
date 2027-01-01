#!/usr/bin/env python3
"""Lay the observer's draped hood against the head.

The hood was modelled as a loose dome, about 38 cm across at the eyes
against a 19 cm face, with vertical sides and a flat crown, so with its
strips the observer's head read twice its size. This pulls the sides in
towards the head above the ears (to about 27 cm across), tucks the back
in, lowers the crown 2 cm and rounds it, and leaves the skirt below the jaw
flaring onto the shoulders as it was.

    uv run --no-project --with numpy python scripts/slim-ghillie-hood.py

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
HOOD = "Draped hood"
# Head frame: the skirt is left alone below JAW and fully taken in above EARS.
JAW, EARS = 0.47, 0.57
SIDES = 0.7
BACK = 0.8
CROWN, DROP = 0.74, 0.02


def ramp(y, a, b):
    t = np.clip((y - a) / (b - a), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def slim(p):
    x, y, z = p[:, 0].copy(), p[:, 1].copy(), p[:, 2].copy()
    k = ramp(y, JAW, EARS)
    x *= 1.0 - (1.0 - SIDES) * k
    z = np.where(z > 0.0, z * (1.0 - (1.0 - BACK) * k), z)
    # The crown comes down, most at the top.
    above = np.clip(y - CROWN, 0.0, None)
    top = above.max()
    y = y - DROP * (above / top) ** 1.5
    return np.stack([x, y, z], axis=1).astype(np.float32)


def main():
    glb = cars.Glb(MODEL)
    node = next(n for n in glb.doc["nodes"] if n.get("name") == HOOD)
    if node.get("extras", {}).get("slimmed"):
        print(f"{HOOD}: already done")
        return
    mesh = glb.doc["meshes"][node["mesh"]]
    for prim in mesh["primitives"]:
        attrs = prim["attributes"]
        view = glb.view(attrs["POSITION"])
        before = view.copy()
        view[:] = slim(before)
        accessor = glb.doc["accessors"][attrs["POSITION"]]
        accessor["min"] = view.min(0).tolist()
        accessor["max"] = view.max(0).tolist()
        if "NORMAL" in attrs:
            # Scaling a side by s turns its normals by 1/s; renormalise.
            n = glb.view(attrs["NORMAL"])
            k = ramp(before[:, 1], JAW, EARS)
            n[:, 0] /= 1.0 - (1.0 - SIDES) * k
            back = before[:, 2] > 0.0
            n[back, 2] /= 1.0 - (1.0 - BACK) * k[back]
            n /= np.linalg.norm(n, axis=1, keepdims=True)
    node.setdefault("extras", {})["slimmed"] = True
    glb.save(MODEL)
    print(f"{HOOD}: slimmed")


if __name__ == "__main__":
    main()
