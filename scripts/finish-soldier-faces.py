#!/usr/bin/env python3
"""Finish the scanned heads after the mouth, jaw and eyelid passes.

    uv run -q --no-project --with numpy --with scipy python scripts/finish-soldier-faces.py

Run once on assets/kit/torso.glb. Coordinates below are head-local metres,
forward along -Z. Reuse the fitted ICT geometry and the scan's own shapes.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("teeth", ROOT / "scripts/shape-teeth.py")
teeth = importlib.util.module_from_spec(spec)
spec.loader.exec_module(teeth)
arkit = teeth.arkit
MODEL = ROOT / "assets/kit/torso.glb"


def smooth(t):
    t = np.clip(t, 0, 1)
    return t * t * (3 - 2 * t)


def inner_cheek(glb, bag):
    # A three-quarter view looks along the inside of the far cheek.
    # Roll it in between the two arches, fading into the back of the
    # mouth. Keep the throat dark but let the cheek meet the tongue.
    pos = glb.view(bag["attributes"]["POSITION"]).astype(float)
    x, y, z = pos.T
    side = smooth((np.abs(x) - 0.012) / 0.010)
    fold = side * smooth((z + 0.118) / 0.021) * smooth((-z - 0.070) / 0.015)
    x -= np.sign(x) * 0.0035 * fold * np.exp(-((y - 0.589) / 0.009) ** 2)
    tris = glb.view(bag["indices"]).reshape(-1, 3).copy()
    glb.view(bag["attributes"]["POSITION"])[:] = pos
    glb.view(bag["attributes"]["NORMAL"])[:] = arkit.vertex_normals(pos, tris)

    material = glb.doc["materials"][bag["material"]]["pbrMetallicRoughness"]
    dark = np.array(material["baseColorFactor"][:3])
    flesh = np.array([0.24, 0.059, 0.052])
    weight = side * (0.65 + 0.35 * smooth((-z - 0.076) / 0.025))
    colors = dark + weight[:, None] * (flesh - dark)
    material["baseColorFactor"] = [1, 1, 1, 1]
    bag["attributes"]["COLOR_0"] = glb.append(colors.astype(np.float32), 34962, "VEC3")


def main():
    glb = arkit.cars.Glb(MODEL)
    meshes = {n["name"]: glb.doc["meshes"][n["mesh"]] for n in glb.doc["nodes"] if "mesh" in n}
    veteran = meshes["Veteran head mouth"]
    if not veteran["extras"].get("innerCheek"):
        inner_cheek(glb, veteran["primitives"][0])
        veteran["extras"]["innerCheek"] = True
    glb.save(MODEL)


if __name__ == "__main__":
    main()
