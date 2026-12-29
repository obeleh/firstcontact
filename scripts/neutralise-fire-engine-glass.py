"""Give the fire engine's cab glass a neutral grey tint and silver its mirrors.

The glass carried a dark teal vertex colour, so the whole crew cab read as
one teal-grey block. A light neutral tint at low opacity keeps the pane
visible while the seats and dashboard behind it, seen through two panes,
keep their own colours.

The faces of its side mirrors were part of the brushed alloy and read as
flat matte plates; they move to a polished mirror material of their own.
Safe to repeat.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
GLB = ROOT / "assets" / "embassy-fire-engine.glb"
TINT = (0.5, 0.55, 0.57)
OPACITY = 0.14


def load(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / "scripts" / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def main():
    cars = load("make-street-cars")
    glb = cars.Glb(GLB)
    doc = glb.doc
    glass = next(i for i, m in enumerate(doc["materials"]) if m["name"] == "Reflective cab glass")
    doc["materials"][glass]["pbrMetallicRoughness"]["baseColorFactor"][3] = OPACITY
    linear = [round(cars.srgb_to_linear(c) * 65535) for c in TINT] + [65535]
    data = bytearray(glb.bin)
    changed = 0
    for mesh in doc["meshes"]:
        for prim in mesh["primitives"]:
            if prim.get("material") != glass or "COLOR_0" not in prim["attributes"]:
                continue
            acc = doc["accessors"][prim["attributes"]["COLOR_0"]]
            assert acc["componentType"] == 5123 and acc["type"] == "VEC4"
            view = doc["bufferViews"][acc["bufferView"]]
            start = view.get("byteOffset", 0) + acc.get("byteOffset", 0)
            stride = view.get("byteStride", 8)
            assert stride == 8
            colors = np.frombuffer(data, dtype="<u2", count=acc["count"] * 4, offset=start).reshape(-1, 4).copy()
            changed += int(np.any(colors != linear, axis=1).sum())
            colors[:] = linear
            data[start : start + colors.nbytes] = colors.tobytes()
    glb.bin = data
    silvered = silver_mirrors(glb, cars, load("glb-pieces"))
    glb.save(GLB)
    print(f"retinted {changed}, silvered {silvered}")


def silver_mirrors(glb, cars, helpers):
    """Move the mirror faces (two per side: the main glass and the convex
    spotter below it) from the brushed alloy to a polished mirror material."""
    doc = glb.doc
    if any(m["name"] == "Mirror glass" for m in doc["materials"]):
        return 0
    alloy = next(i for i, m in enumerate(doc["materials"]) if m["name"] == "Brushed alloy and brightwork")
    doc["materials"].append(
        {"name": "Mirror glass", "pbrMetallicRoughness": {"baseColorFactor": [0.95, 0.96, 0.98, 1], "metallicFactor": 1.0, "roughnessFactor": 0.02}}
    )
    mirror = len(doc["materials"]) - 1
    cab = doc["meshes"][0]
    prim = next(p for p in cab["primitives"] if p["material"] == alloy)
    pos = glb.view(prim["attributes"]["POSITION"]).astype(np.float64)
    tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
    faces = []
    for g in helpers.pieces(pos, tris):
        q = pos[g]
        lo, hi = q.min(0), q.max(0)
        if len(g) == 96 and np.abs(q[:, 0]).min() > 1.19 and lo[1] > 1.65 and hi[1] < 1.99 and lo[2] > 3.78 and hi[2] < 3.83:
            faces.append(g)
    assert len(faces) == 4, len(faces)
    moved = np.isin(tris, np.concatenate(faces)).all(1)
    prim["indices"] = glb.append(np.ascontiguousarray(tris[~moved].ravel().astype(np.uint32)), cars.ELEMENTS, "SCALAR")
    cab["primitives"].append(
        {
            "attributes": dict(prim["attributes"]),
            "indices": glb.append(np.ascontiguousarray(tris[moved].ravel().astype(np.uint32)), cars.ELEMENTS, "SCALAR"),
            "material": mirror,
        }
    )
    helpers.compact(glb)
    return len(faces)


if __name__ == "__main__":
    main()
