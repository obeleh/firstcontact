#!/usr/bin/env python3
"""Keep the veteran's blink in his eyelids.

The `blink` shape (scripts/add-face-shapes.py, then
scripts/give-veteran-eyeballs.py) drew the skin above the upper lid down
almost as far as the lid margin, so each ordinary blink pulled his heavy
brows 5 to 8 mm down into a scowl. This keeps the blink's full travel at
the upper lid margin and fades it to a tenth within 4 mm above the
margin, below the brows, so they move only 1 to 2 mm.

The `wince` squeeze, on top of a full blink, left the upper lid margin
just short of the lower one, and the lower lid's pale wet rim showed
between them as a slit. The veteran's wince now takes the upper margin a
further 2.5 mm down and 1.8 mm forward, in front of the lower lid.

    uv run --no-project --with numpy --with pillow python scripts/calm-veteran-blink.py

Rewrites assets/kit/torso.glb. A model already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("cars", ROOT / "scripts/make-street-cars.py")
cars = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cars)
spec = importlib.util.spec_from_file_location("pieces", ROOT / "scripts/glb-pieces.py")
pieces = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pieces)

MODEL = ROOT / "assets" / "kit" / "torso.glb"
HEAD = "Veteran head"
MARK = "calmBlink"
ARRAY_BUFFER = 34962
# Full travel up to this far above the margin, fading to KEEP by FADE.
HOLD, FADE, KEEP = 0.001, 0.004, 0.1
# The blink's travel at the margin, and the squeeze's extra there.
MARGIN_TRAVEL = 0.009
SEAL = np.array([0.0, -0.0025, -0.0018], np.float32)
EYE_HEIGHT = 0.6497
BIN = 0.002


def main():
    glb = cars.Glb(MODEL)
    doc = glb.doc
    node = next(n for n in doc["nodes"] if n.get("name") == HEAD)
    mesh = doc["meshes"][node["mesh"]]
    extras = mesh.setdefault("extras", {})
    if extras.get(MARK):
        print("already done")
        return
    assert extras["targetNames"][0] == "blink"
    prim = mesh["primitives"][0]
    at = glb.view(prim["attributes"]["POSITION"]).copy()
    blink = glb.view(prim["targets"][0]["POSITION"]).copy()
    moved = np.linalg.norm(blink, axis=1)
    eye = moved > 1e-5
    # The upper lid margin across each eye: where the blink moves the skin
    # furthest, bin by bin across the face.
    bins = np.floor(at[:, 0] / BIN).astype(int)
    xs, margin = [], []
    for b in np.unique(bins[eye]):
        inside = eye & (bins == b)
        if inside.sum() < 4 or moved[inside].max() < 0.004:
            continue
        top = np.where(inside)[0][np.argmax(moved[inside])]
        xs.append((b + 0.5) * BIN)
        margin.append(at[top, 1])
    above = at[:, 1] - np.interp(at[:, 0], xs, margin)
    fade = np.clip((above - HOLD) / (FADE - HOLD), 0, 1)
    scale = np.where(eye, 1 - (1 - KEEP) * fade, 1)
    calm = (blink * scale[:, None]).astype(np.float32)
    brow = eye & (above > FADE)
    print(
        f"margin found across {len(xs)} bins; brow travel "
        f"{moved[brow].max() * 1000:.1f} -> {np.linalg.norm(calm[brow], axis=1).max() * 1000:.1f} mm"
    )
    prim["targets"][0]["POSITION"] = glb.append(calm, ARRAY_BUFFER, "VEC3")
    # Full at the upper margin, fading up the lid with the blink.
    upper = eye & (at[:, 1] > EYE_HEIGHT - 0.001)
    margin_share = np.clip((np.linalg.norm(calm, axis=1) / MARGIN_TRAVEL - 0.15) / 0.85, 0, 1) * upper
    wince = glb.view(prim["targets"][1]["POSITION"]).copy()
    sealed = (wince + margin_share[:, None] * SEAL).astype(np.float32)
    # A new accessor: the helmeted soldier's face shares the old one.
    prim["targets"][1]["POSITION"] = glb.append(sealed, ARRAY_BUFFER, "VEC3")
    extras[MARK] = True
    pieces.prune(glb)
    glb.save(MODEL)


if __name__ == "__main__":
    main()
