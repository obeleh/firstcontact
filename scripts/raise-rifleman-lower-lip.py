#!/usr/bin/env python3
"""Raise the rifleman's lower lip towards the corners of an open mouth.

In `jawOpen` the rifleman's (face1's) lower lip drops 21-25 mm all the way
out to 15 mm from the centre line, as far as at the centre, so his open
mouth was a wide box with a 3 cm bright row of lower teeth along its floor.

The lower lip, from its margin down to its fold, now drops LIFT less from
INNER out to OUTER, easing in over the 6 mm before and out towards the
corner: the opening narrows towards its ends and the lip covers the side
teeth, the lower incisors still showing at the centre.

    uv run -q --no-project --with numpy --with scipy python scripts/raise-rifleman-lower-lip.py

Rewrites assets/kit/torso.glb. Run it after scripts/add-arkit-shapes.py. A
model already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location(
    "arkit", ROOT / "scripts/add-arkit-shapes.py"
)
arkit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(arkit)
spec = importlib.util.spec_from_file_location("teeth", ROOT / "scripts/shape-teeth.py")
teeth = importlib.util.module_from_spec(spec)
spec.loader.exec_module(teeth)

MODEL = ROOT / "assets" / "kit" / "torso.glb"
HEAD = "face1"
MARK = "raisedLowerLip"
# Head frame, metres: +x is his right, +y up, faces -z.
LIFT = 0.003
# Across: in full from INNER to OUTER, easing in and out over EASE.
INNER, OUTER, EASE = 0.009, 0.020, 0.006
# Down the lip: in full from the margin to FULL, easing out by FOLD.
FULL, FOLD = 0.582, 0.572
# The lower lip is what `jawOpen` drops more than this.
LOWER_LIP = 0.012


def smooth(t):
    t = np.clip(t, 0.0, 1.0)
    return t * t * (3 - 2 * t)


def main():
    glb = arkit.cars.Glb(MODEL)
    node = next(n for n in glb.doc["nodes"] if n.get("name") == HEAD)
    mesh = glb.doc["meshes"][node["mesh"]]
    if mesh.get("extras", {}).get(MARK):
        print(f"{MODEL.name}: lower lip already raised")
        return
    (prim,) = mesh["primitives"]
    names = mesh["extras"]["targetNames"]
    target = prim["targets"][names.index("jawOpen")]
    rest = glb.view(prim["attributes"]["POSITION"]).astype(np.float64)
    d = teeth.sparse(glb, target["POSITION"])
    across = np.abs(rest[:, 0])
    share = smooth((across - INNER + EASE) / EASE) * smooth(
        (OUTER + EASE - across) / EASE
    )
    share *= smooth((rest[:, 1] - FOLD) / (FULL - FOLD))
    share *= -d[:, 1] > LOWER_LIP
    d[:, 1] += LIFT * share
    target["POSITION"] = arkit.append_sparse(glb, d)
    mesh.setdefault("extras", {})[MARK] = True
    arkit.compact(glb)
    glb.save(MODEL)
    print(f"{MODEL.name}: {HEAD} lower lip raised at {int((share > 0).sum())} points")


if __name__ == "__main__":
    main()
