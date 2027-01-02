#!/usr/bin/env python3
"""Wrap the knee protector's lower edge in towards the shin.

The pad's cup is a flat shell 10.5 cm in front of the knee, so below the
kneecap its lower edge stood 3-4 cm clear of the trouser leg and read as a
detached rounded shell whenever the knee bent. This bends the cup back
below the kneecap, easing in from nothing 1 cm above the knee joint to
2.4 cm at the lower edge, which leaves it 1-2 cm off the tibia. The straps
round the back of the leg stay where they are.

    uv run --no-project --with numpy python scripts/wrap-kneepad.py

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
PART = "Knee protector"
# Node frame, at the knee joint with -Z forward: the bend starts at HINGE and
# is full REACH below it.
HINGE, REACH, WRAP = 0.01, 0.08, 0.024


def smoothstep(t):
    t = np.clip(t, 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def wrap(pos):
    """How far back each vertex moves, and the slope of that along y."""
    t = (HINGE - pos[:, 1]) / REACH
    # The cup, not the straps that run round the back of the leg.
    cup = np.clip((-pos[:, 2] - 0.06) / 0.02, 0.0, 1.0)
    back = WRAP * smoothstep(t) * cup
    inside = (t > 0) & (t < 1)
    slope = np.where(inside, -WRAP * 6 * t * (1 - t) / REACH, 0.0) * cup
    return back, slope


def main():
    glb = cars.Glb(MODEL)
    node = next(n for n in glb.doc["nodes"] if n.get("name") == PART)
    if node.get("extras", {}).get("wrapped"):
        print(f"{PART}: already done")
        return
    for prim in glb.doc["meshes"][node["mesh"]]["primitives"]:
        attrs = prim["attributes"]
        pos = glb.view(attrs["POSITION"])
        back, slope = wrap(pos)
        pos[:, 2] += back
        accessor = glb.doc["accessors"][attrs["POSITION"]]
        accessor["min"] = pos.min(0).tolist()
        accessor["max"] = pos.max(0).tolist()
        # The surface z = f(y) tilts by dz/dy: turn each normal about x.
        normal = glb.view(attrs["NORMAL"])
        angle = np.arctan(slope)
        c, s = np.cos(angle), np.sin(angle)
        y, z = normal[:, 1].copy(), normal[:, 2].copy()
        normal[:, 1] = c * y - s * z
        normal[:, 2] = s * y + c * z
        normal /= np.linalg.norm(normal, axis=1, keepdims=True)
    node.setdefault("extras", {})["wrapped"] = True
    print(f"{PART}: wrapped")
    glb.save(MODEL)


if __name__ == "__main__":
    main()
