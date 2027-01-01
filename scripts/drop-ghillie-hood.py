#!/usr/bin/env python3
"""Stop drawing the observer's modelled hood.

The modelled hood was a deep cowl with about 400 pointed leaf plates
standing off it; up close they read as opaque triangles rather than jute.
`src/garment.rs` now builds a fitted woven hood with a face opening and
lays the jute strips along it, so this detaches the old hood's mesh from
its node. The buffers are left as they are.

    uv run --no-project --with numpy python scripts/drop-ghillie-hood.py

Rewrites assets/kit/torso.glb. A model already done is left as it is.
"""

import importlib.util
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("cars", ROOT / "scripts/make-street-cars.py")
cars = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cars)

MODEL = ROOT / "assets" / "kit" / "torso.glb"
HOOD = "Draped hood"


def main():
    glb = cars.Glb(MODEL)
    node = next(n for n in glb.doc["nodes"] if n.get("name") == HOOD)
    if "mesh" not in node:
        print(f"{HOOD}: already done")
        return
    del node["mesh"]
    glb.save(MODEL)
    print(f"{HOOD}: no longer drawn")


if __name__ == "__main__":
    main()
