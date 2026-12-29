#!/usr/bin/env python3
"""Space the wall sconces between the paintings in Luigi's dining room.

Along the dining room's west wall in assets/embassy-trattoria.glb each
sconce sat a hand's width before the next painting, its globe standing a
quarter metre off the wall, so from the room it read as stuck into the
frame. The last two paintings also crowded one sconce between them. This
slides the last painting 0.3 m further along the wall and moves each
sconce (globe, arm and back plate) to the middle of its gap. It moves
whole parts only, and a model already spaced is left as it is.

    python3 scripts/space-trattoria-sconces.py

Rewrites assets/embassy-trattoria.glb. Needs numpy.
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
basin = load("basin", "glb-pieces.py")

MODEL = ROOT / "assets" / "embassy-trattoria.glb"
WALL = -21.4  # everything hung on the west wall lies beyond this x
# Sconce centres along the wall (z), before and after.
SCONCES = [(13.05, 12.85), (15.75, 15.35), (18.45, 18.05), (21.15, 20.75), (23.85, 23.45), (25.55, 25.7)]
SCONCE_HALF = 0.11
SCONCE_Y = (1.6, 2.0)
# The last painting: its frame, mount, canvas and painted trees.
PAINTING_Z = (25.68, 26.92)
PAINTING_Y = (1.25, 2.15)
PAINTING_SHIFT = 0.3

COMPONENTS = {5126: np.float32, 5125: np.uint32, 5123: np.uint16, 5121: np.uint8}
WIDTHS = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}


def read(glb, index):
    a = glb.doc["accessors"][index]
    view = glb.doc["bufferViews"][a["bufferView"]]
    width = WIDTHS[a["type"]]
    start = view.get("byteOffset", 0) + a.get("byteOffset", 0)
    data = np.frombuffer(glb.bin, COMPONENTS[a["componentType"]], a["count"] * width, start)
    return data.reshape(-1, width).copy()


def inside(pos, lo, hi, axis):
    return (pos[:, axis] >= lo) & (pos[:, axis] <= hi)


def main():
    glb = cars.Glb(MODEL)
    node = next(n for n in glb.doc["nodes"] if n.get("name", "").startswith("Wine bar, portico and ceiling"))
    prims = glb.doc["meshes"][node["mesh"]]["primitives"]
    plans = []
    first = SCONCES[0][0]
    spaced = True
    for p in prims:
        pos = read(glb, p["attributes"]["POSITION"])
        # The map places the model where its node offset cancels, so mesh
        # positions are map coordinates.
        world = pos
        on_wall = world[:, 0] < WALL
        move = np.zeros(len(pos))
        painting = on_wall & inside(world, *PAINTING_Z, 2) & inside(world, *PAINTING_Y, 1)
        move[painting] = PAINTING_SHIFT
        band = on_wall & inside(world, *SCONCE_Y, 1)
        spaced &= not (band & (np.abs(world[:, 2] - first) <= SCONCE_HALF)).any()
        for old, new in SCONCES:
            near = band & (np.abs(world[:, 2] - old) <= SCONCE_HALF) & ~painting
            move[near] = new - old
        plans.append((p, pos, move))
    if spaced:
        print("spaced 0")
        return
    moved = 0
    for p, pos, move in plans:
        if not move.any():
            continue
        pos[:, 2] += move
        moved += int((move != 0).sum())
        p["attributes"]["POSITION"] = glb.append(pos.astype(np.float32), cars.ARRAY, "VEC3")
    basin.compact(glb)
    glb.save(MODEL)
    print("spaced", moved, "vertices")


if __name__ == "__main__":
    main()
