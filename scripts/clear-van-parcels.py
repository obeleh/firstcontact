"""Keep the parcels in both vans' cargo bays clear of the side rails.

The parcel load spans the full width of the bay floor, so the outermost
boxes ran through the side stakes, the tie-down rails and the kick plates
along the walls. Narrow the load about the van's centre line until it sits
inside the kick plates. Safe to repeat.
"""

import importlib.util
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VANS = ("embassy-parcel-van.glb", "embassy-van.glb")
# Inner face of the kick plates along the cargo bay walls.
CLEAR = 0.73


def load(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / "scripts" / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def clear(glb):
    """Narrow the parcels mesh to the clear width; return whether it changed."""
    mesh = next(m for m in glb.doc["meshes"] if m["name"] == "Taped parcels")
    accessors = [p["attributes"]["POSITION"] for p in mesh["primitives"]]
    reach = max(abs(glb.view(a)[:, 0]).max() for a in accessors)
    if reach <= CLEAR + 1e-4:
        return False
    for a in accessors:
        pos = glb.view(a)
        pos[:, 0] *= CLEAR / reach
        glb.doc["accessors"][a]["min"] = pos.min(0).tolist()
        glb.doc["accessors"][a]["max"] = pos.max(0).tolist()
    return True


def main():
    cars = load("make-street-cars")
    changed = 0
    for name in VANS:
        glb = cars.Glb(ROOT / "assets" / name)
        if clear(glb):
            glb.save(ROOT / "assets" / name)
            changed += 1
    print(f"cleared {changed}")


if __name__ == "__main__":
    main()
