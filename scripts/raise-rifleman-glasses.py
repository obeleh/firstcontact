#!/usr/bin/env python3
"""Seat the rifleman's shooting glasses over the eyes.

The lenses were centred on the pupils (y 0.649 in the head joint's frame,
see scripts/smooth-veteran-eyelids.py) but are only 3.6 cm tall, with their
top edge level with the brows. Under the helmet a broad band of brow showed
above them, and from a three-quarter view they read as resting on the nose.
This raises the lenses and their frame 6 mm, so the top edge sits over the
brows and the lower edge clears the bridge of the nose, as shooting glasses
are worn.

    uv run --no-project --with numpy python scripts/raise-rifleman-glasses.py

Rewrites assets/kit/torso.glb. A model already done is left as it is.
"""

import importlib.util
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("cars", ROOT / "scripts/make-street-cars.py")
cars = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cars)

MODEL = ROOT / "assets" / "kit" / "torso.glb"
# The lenses and the frame with its arms.
PARTS = ("torso_3238311", "torso_2325281")
RAISE = 0.006


def main():
    glb = cars.Glb(MODEL)
    for name in PARTS:
        node = next(n for n in glb.doc["nodes"] if n.get("name") == name)
        if node.get("translation"):
            print(f"{name}: already done")
            continue
        node["translation"] = [0.0, RAISE, 0.0]
        print(f"{name}: raised {RAISE * 1000:.0f} mm")
    glb.save(MODEL)


if __name__ == "__main__":
    main()
