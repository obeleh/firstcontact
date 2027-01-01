#!/usr/bin/env python3
"""Arch the veteran's upper lids over his irises.

His upper lid margins ran almost level across the eyes, a little too
closed at the outer corners, which gave him a flat, exhausted stare. This
lifts the outer two thirds of each upper lid, up to 2 mm a third of the way
in from the outer corner and easing out to nothing at the inner corner, so
the margin arches over the iris. The skin turns about the eyeball's
centre, so it stays the same height off the ball. The lift is full at the
margin and fades up the lid the way the blink does
(scripts/calm-veteran-blink.py), and the blink is re-aimed so the shut lid
lands where it did.

    uv run --no-project --with numpy --with pillow python scripts/arch-veteran-lids.py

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
MARK = "archedLids"
ARRAY_BUFFER = 34962
RADIUS = 0.012
LIFT = 0.002
# The blink's travel at the margin, for the fade up the lid.
MARGIN_TRAVEL = 0.009


def lift(u):
    """Lift in metres across an eye, u from its centre outwards in radii."""
    rise = np.clip((u + 0.3) / 0.8, 0, 1)
    fall = np.clip((1.15 - u) / 0.35, 0, 1)
    return LIFT * rise * fall


def main():
    glb = cars.Glb(MODEL)
    doc = glb.doc
    node = next(n for n in doc["nodes"] if n.get("name") == HEAD)
    mesh = doc["meshes"][node["mesh"]]
    extras = mesh.setdefault("extras", {})
    if extras.get(MARK):
        print("already done")
        return
    assert extras.get("calmBlink"), "run scripts/calm-veteran-blink.py first"
    prim = mesh["primitives"][0]
    at = glb.view(prim["attributes"]["POSITION"]).copy()
    normals = glb.view(prim["attributes"]["NORMAL"]).copy()
    blink = glb.view(prim["targets"][0]["POSITION"]).copy()
    travel = np.linalg.norm(blink, axis=1)
    new_at, new_normals = at.copy(), normals.copy()
    most = 0.0
    for side in ("L", "R"):
        centre = np.array(next(n for n in doc["nodes"] if n.get("name") == f"Veteran eye {side}")["translation"])
        rel = at - centre
        outward = np.sign(centre[0])
        u = rel[:, 0] * outward / RADIUS
        near = (np.abs(rel[:, 0]) < 1.3 * RADIUS) & (rel[:, 2] < 0) & (rel[:, 1] > -0.002)
        near &= np.linalg.norm(rel, axis=1) < RADIUS + 0.006
        # Full at the margin, where the blink moves the lid furthest.
        up_lid = np.clip((travel / MARGIN_TRAVEL - 0.15) / 0.85, 0, 1)
        angle = np.where(near, lift(u) * up_lid / RADIUS, 0)
        c, s = np.cos(angle), np.sin(angle)
        # Front (-Z) turns towards +Y.
        y, z = rel[:, 1], rel[:, 2]
        moved = near & (angle > 0)
        new_at[moved, 1] = centre[1] + (y * c - z * s)[moved]
        new_at[moved, 2] = centre[2] + (y * s + z * c)[moved]
        ny, nz = normals[:, 1], normals[:, 2]
        new_normals[moved, 1] = (ny * c - nz * s)[moved]
        new_normals[moved, 2] = (ny * s + nz * c)[moved]
        most = max(most, float(np.linalg.norm(new_at - at, axis=1)[moved].max()))
    # The shut lid stays where it was.
    new_blink = (at + blink - new_at).astype(np.float32)
    changed = np.linalg.norm(new_at - at, axis=1) > 1e-7
    print(f"arched {changed.sum()} vertices, at most {most * 1000:.2f} mm")
    prim["attributes"]["POSITION"] = glb.append(new_at.astype(np.float32), ARRAY_BUFFER, "VEC3")
    prim["attributes"]["NORMAL"] = glb.append(new_normals.astype(np.float32), ARRAY_BUFFER, "VEC3")
    prim["targets"][0]["POSITION"] = glb.append(new_blink, ARRAY_BUFFER, "VEC3")
    extras[MARK] = True
    pieces.prune(glb)
    glb.save(MODEL)


if __name__ == "__main__":
    main()
