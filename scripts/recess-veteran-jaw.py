#!/usr/bin/env python3
"""Pull the veteran's protruding lower face back into a normal adult profile.

Run with numpy on assets/kit/torso.glb after sculpt-veteran-lids.py.
Lengths are in metres in the scan's head frame (-Z is forward, +Y is up).
"""
import importlib.util
from pathlib import Path

import numpy as np

spec = importlib.util.spec_from_file_location("cars", Path(__file__).with_name("make-street-cars.py"))
cars = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cars)
MODEL = cars.ROOT / "assets/kit/torso.glb"


def smooth(x):
    t = np.clip(x, 0, 1)
    return t * t * (3 - 2 * t)


def normals(points, triangles, groups):
    a, b, c = points[triangles].transpose(1, 0, 2)
    face = np.cross(b - a, c - a)
    total = np.zeros_like(points)
    for indices in triangles.T:
        np.add.at(total, groups[indices], face)
    n = total[groups]
    return n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)


def main():
    glb = cars.Glb(MODEL)
    doc = glb.doc
    nodes = {n.get("name"): n for n in doc["nodes"]}
    mesh = doc["meshes"][nodes["Veteran head"]["mesh"]]
    extras = mesh.setdefault("extras", {})
    if extras.get("recessedJaw"):
        return
    prim, = mesh["primitives"]
    pos_acc = prim["attributes"]["POSITION"]
    norm_acc = prim["attributes"]["NORMAL"]
    pos = glb.view(pos_acc)
    normal = glb.view(norm_acc)

    x, y, z = pos.T
    # Keep the eyes, lids, nose bridge and nose tip untouched (y >= 0.622).
    # Ramp smoothly from just under the nose tip through subnasale into the
    # upper lip, mouth, chin and front jaw, then fade to zero above the neck
    # cut (y <= 0.508) and toward the ears/back of the head (z >= -0.040).
    upper = smooth((0.621 - y) / 0.023)
    lower = smooth((y - 0.508) / 0.032)
    front = smooth((-z - 0.040) / 0.068)
    side = smooth((0.095 - np.abs(x)) / 0.045)
    weight = upper * lower * front * side

    # Pull back ~10.5 mm at the upper lip/moustache, ramping to ~13 mm at the
    # lower lip and chin so the profile sits behind the brow vertical.
    recess = 0.0105 + 0.0028 * smooth((0.600 - y) / 0.045)
    dz = recess * weight

    # Weld split UV vertices before recomputing normals so UV seams stay smooth.
    tri = glb.view(prim["indices"]).reshape(-1, 3)
    groups = np.unique(np.round(pos / 0.00002), axis=0, return_inverse=True)[1].ravel()

    pos[:, 2] += dz
    new_normals = normals(pos, tri, groups)
    # Blend normals only in the modified region so the sculpted lid normals
    # above y = 0.622 remain bit-for-bit untouched.
    blend = smooth(weight / 0.05)[:, None]
    mixed = normal * (1.0 - blend) + new_normals * blend
    normal[:] = mixed / np.maximum(np.linalg.norm(mixed, axis=1, keepdims=True), 1e-12)

    doc["accessors"][pos_acc].update(min=pos.min(0).tolist(), max=pos.max(0).tolist())
    extras["recessedJaw"] = True
    glb.save(MODEL)


if __name__ == "__main__":
    main()
