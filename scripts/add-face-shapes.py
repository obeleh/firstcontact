#!/usr/bin/env python3
"""Add blink and wince morph targets to the soldiers' scanned faces.

The helmeted face (`face1`) and the veteran's head in assets/kit/torso.glb
share one scan topology. Its landmarks, in the head joint's frame (metres,
facing -Z): pupils at x +-0.031, y 0.649 between the lids at 0.6445 and
0.656; brows at y 0.666; nose tip at y 0.624; mouth line at y 0.592.

- `blink` closes the upper lids over the eyes. The eyes are painted on
  the scan's surface, so the lid band squashes down onto the lower lid
  and the lid skin slides over the iris.
- `wince` lowers and draws in the brows, narrows the eyes from below,
  lifts the cheeks and pulls the mouth corners back: the face of a hit or a
  hard effort. It moves no lip apart, so no mouth interior is needed.

Each shape is a sum of smooth Gaussian pulls on the front of the face, so
the scan's surface stays continuous. A model that already has the shapes
is left as it is, so it is safe to repeat.

    uv run --no-project --with numpy python scripts/add-face-shapes.py

Rewrites assets/kit/torso.glb.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("cars", ROOT / "scripts/make-street-cars.py")
cars = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cars)

MODEL = ROOT / "assets" / "kit" / "torso.glb"
FACES = ("face1", "Veteran head")
SHAPES = ("blink", "wince")
ARRAY_BUFFER = 34962


def pull(v, centre, sigma, delta, mirror=True):
    """A Gaussian pull of `delta` around `centre`, on both sides when
    `mirror`, with the x delta flipped on the left. Only the front of the
    face moves."""
    out = np.zeros_like(v)
    sides = (1.0, -1.0) if mirror else (1.0,)
    for s in sides:
        c = np.array([centre[0] * s, centre[1], centre[2]])
        d = (v - c) / np.array(sigma)
        w = np.exp(-0.5 * (d**2).sum(1))
        w *= np.clip((-0.09 - v[:, 2]) / 0.02, 0.0, 1.0)
        # Each side's pull keeps to its own half of the face.
        if mirror:
            w *= np.clip(0.5 + v[:, 0] * s / 0.006, 0.0, 1.0)
        out += w[:, None] * np.array([delta[0] * s, delta[1], delta[2]])
    return out


def blink(v):
    lower = 0.6445
    rise = v[:, 1] - lower
    # Full squash up to the upper lid, fading out below the brow.
    band = np.clip((0.668 - v[:, 1]) / 0.012, 0.0, 1.0) * (rise > 0)
    across = np.exp(-0.5 * ((np.abs(v[:, 0]) - 0.031) / 0.014) ** 2)
    front = np.clip((-0.09 - v[:, 2]) / 0.02, 0.0, 1.0)
    out = np.zeros_like(v)
    out[:, 1] = -0.9 * np.minimum(rise, 0.0115) * band * across * front
    return out


def wince(v):
    return (
        # Brows down and in, bunching over the nose.
        pull(v, (0.024, 0.666, -0.135), (0.018, 0.008, 0.03), (-0.004, -0.007, -0.002))
        # Eyes narrow from below as the cheeks rise.
        + pull(v, (0.032, 0.640, -0.125), (0.015, 0.005, 0.03), (0.0, 0.004, 0.0))
        + pull(v, (0.042, 0.620, -0.12), (0.016, 0.012, 0.03), (0.001, 0.006, -0.001))
        # The nose wrinkles up.
        + pull(v, (0.0, 0.635, -0.14), (0.01, 0.008, 0.03), (0.0, 0.003, 0.0), mirror=False)
        # Mouth corners back, out and up: a grimace with closed lips.
        + pull(v, (0.024, 0.592, -0.13), (0.01, 0.008, 0.03), (0.006, 0.004, 0.006))
    )


def main():
    glb = cars.Glb(MODEL)
    meshes = sorted(
        {n["mesh"] for n in glb.doc["nodes"] if n.get("name") in FACES and "mesh" in n}
    )
    for index in meshes:
        mesh = glb.doc["meshes"][index]
        if mesh.get("extras", {}).get("targetNames") == list(SHAPES):
            print(f"{mesh.get('name', index)}: already done")
            continue
        for prim in mesh["primitives"]:
            v = glb.view(prim["attributes"]["POSITION"]).astype(np.float32)
            prim["targets"] = [
                {"POSITION": glb.append(shape(v).astype(np.float32), ARRAY_BUFFER, "VEC3")}
                for shape in (blink, wince)
            ]
            for name, shape in zip(SHAPES, (blink, wince)):
                moved = np.linalg.norm(shape(v), axis=1)
                print(f"{mesh.get('name', index)} {name}: {int((moved > 1e-4).sum())} verts, max {moved.max() * 1000:.1f} mm")
        mesh["weights"] = [0.0] * len(SHAPES)
        mesh.setdefault("extras", {})["targetNames"] = list(SHAPES)
    glb.save(MODEL)


if __name__ == "__main__":
    main()
