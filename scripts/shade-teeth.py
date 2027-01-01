#!/usr/bin/env python3
"""Shade both faces' teeth so they read as teeth in an open mouth.

The teeth from scripts/add-mouth-interior.py have one flat enamel colour.
In the game the open mouth showed the upper front teeth as one flat white
bar, and the teeth behind them as bright as the front ones. Real teeth in a
mouth darken quickly behind the canines, where the cheeks shade them, and
are darker and warmer at the gum, where the enamel is thin.

Each face's teeth get vertex colours (multiplied with the enamel colour):
- DEPTH: from full at the front teeth down to BACK behind them, over DARKEN;
- GUM: down to NECK at the gum, over the CROWN nearest it, per column of
  each row (the upper row's gum is above its edge, the lower row's below);
- a warmer, older tint, TINT.

    uv run -q --no-project --with numpy --with scipy python scripts/shade-teeth.py

Rewrites assets/kit/torso.glb. Run it after scripts/shape-teeth.py. A model
already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("arkit", ROOT / "scripts/add-arkit-shapes.py")
arkit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(arkit)
spec = importlib.util.spec_from_file_location("teeth", ROOT / "scripts/shape-teeth.py")
teeth = importlib.util.module_from_spec(spec)
spec.loader.exec_module(teeth)

MODEL = ROOT / "assets" / "kit" / "torso.glb"
MOUTHS = ("face1 mouth", "Veteran head mouth")
MARK = "shadedTeeth"
# Metres behind the front teeth over which they darken, and to what share.
DARKEN = 0.022
BACK = 0.3
# Metres of crown next to the gum that darken, and to what share.
CROWN = 0.004
NECK = 0.55
# Metres across a column, for finding each column's edge.
COLUMN = 0.002
TINT = np.array([1.0, 0.95, 0.86])


def smooth(t):
    t = np.clip(t, 0.0, 1.0)
    return t * t * (3 - 2 * t)


def shade(rest, jaw):
    """Per-vertex colour factors for one face's teeth."""
    lower = np.linalg.norm(jaw, axis=1) > 0.001
    x, y, z = rest[:, 0], rest[:, 1], rest[:, 2]
    depth = 1 - (1 - BACK) * smooth((z - z.min()) / DARKEN)
    gum = np.ones(len(rest))
    column = np.round(x / COLUMN).astype(int)
    for row in (lower, ~lower):
        for c in np.unique(column[row]):
            m = row & (column == c)
            # The biting edge: the lowest point of an upper column, the
            # highest of a lower one; the gum is a crown's height past it.
            if row is lower:
                to_gum = y[m].max() - y[m]
            else:
                to_gum = y[m] - y[m].min()
            height = to_gum.max()
            gum[m] = 1 - (1 - NECK) * smooth((to_gum - (height - CROWN)) / CROWN)
    f = (depth * gum)[:, None] * TINT
    return np.concatenate([f, np.ones((len(f), 1))], 1).astype(np.float32)


def main():
    glb = arkit.cars.Glb(MODEL)
    nodes = {n.get("name"): n for n in glb.doc["nodes"]}
    report = []
    for name in MOUTHS:
        mesh = glb.doc["meshes"][nodes[name]["mesh"]]
        if mesh.get("extras", {}).get(MARK):
            print(f"{MODEL.name}: teeth already shaded")
            return
        names = mesh["extras"]["targetNames"]
        for prim in mesh["primitives"]:
            material = glb.doc["materials"][prim["material"]]
            if not material.get("name", "").endswith("teeth"):
                continue
            rest = glb.view(prim["attributes"]["POSITION"]).astype(np.float64)
            jaw = teeth.sparse(glb, prim["targets"][names.index("jawOpen")]["POSITION"])
            colors = shade(rest, jaw)
            prim["attributes"]["COLOR_0"] = glb.append(colors, 34962, "VEC4")
            report.append(f"{name}: {len(rest)} points, {colors[:, 0].min():.2f}-{colors[:, 0].max():.2f}")
        mesh["extras"][MARK] = True
    arkit.compact(glb)
    glb.save(MODEL)
    print(f"{MODEL.name}: teeth shaded; " + "; ".join(report))


if __name__ == "__main__":
    main()
