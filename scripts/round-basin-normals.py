"""Shade the fountain basin's ring of stones as one continuous curve.

Each coping stone and carved side panel is curved, but at its two ends the
normals lean 1.5 degrees toward the stone's own centre. Neighbouring stones
then meet with a 3 degree jump in shading at every joint, and the ring reads
as a polygon of flat slabs. Turn every normal on the ring that faces out of
or into the basin to point straight along the radius, keeping its tilt; the
joint faces between stones, whose normals run around the ring, are left
alone. Safe to repeat.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
GLB = ROOT / "assets" / "embassy-basin.glb"
# The ring of stones; the urn and its bowl sit well inside it.
RING = 1.3
# Normals within this many degrees of the radius belong to a curved face.
NEAR = np.radians(4)


def load(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / "scripts" / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def main():
    cars = load("make-street-cars")
    glb = cars.Glb(GLB)
    changed = 0
    for mesh in glb.doc["meshes"]:
        for prim in mesh["primitives"]:
            pos = glb.view(prim["attributes"]["POSITION"])
            nrm = glb.view(prim["attributes"]["NORMAL"])
            radial = pos[:, [0, 2]] / np.maximum(np.hypot(pos[:, 0], pos[:, 2]), 1e-9)[:, None]
            flat = np.hypot(nrm[:, 0], nrm[:, 2])
            across = nrm[:, [0, 2]] / np.maximum(flat, 1e-9)[:, None]
            cos = np.einsum("ij,ij->i", across, radial)
            side = np.sign(cos)
            fix = (
                (np.hypot(pos[:, 0], pos[:, 2]) > RING)
                & (flat > 0.05)
                & (np.abs(cos) > np.cos(NEAR))
                & (np.abs(cos) < 1 - 1e-7)
            )
            if not fix.any():
                continue
            target = radial[fix] * (side[fix] * flat[fix])[:, None]
            nrm[fix, 0] = target[:, 0]
            nrm[fix, 2] = target[:, 1]
            changed += int(fix.sum())
    if changed:
        glb.save(GLB)
    print(f"rounded {changed}")


if __name__ == "__main__":
    main()
