#!/usr/bin/env python3
"""Keep the veteran's sunk eye openings behind his eyeballs in every
expression.

The scan's painted eye opening is a sheet of skin between the lid
margins. scripts/give-veteran-eyeballs.py sank it about half a millimetre
inside each eyeball, where the ball hides it. The ARKit shapes were
transferred onto the scan without knowing that: `eyeSquint*` raises the
lower lid and `eyeLook*` moves the lids with the gaze, and both carry the
sheet along with the margins. Moving up or across the ball the sheet left
it, so a skin flap stood across the iris whenever the game's idle squint
or a look up was on.

Each ARKit shape but the blinks, which close the lids over the ball on
purpose, is held so a point that rests inside an eyeball never ends
further from the ball's centre than it rests: it may slide deeper, not
out. scripts/add-arkit-shapes.py keeps the lid skin outside the ball the
same way. A shape's normals follow its new positions.

    uv run -q --no-project --with numpy --with scipy python scripts/bury-veteran-eye-sheet.py

Rewrites assets/kit/torso.glb. Run it after scripts/level-veteran-eyes.py.
A model already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, ROOT / path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


arkit = load("arkit", "scripts/add-arkit-shapes.py")
teeth = load("teeth", "scripts/shape-teeth.py")
close = load("close", "scripts/close-blink-lids.py")

MODEL = ROOT / "assets" / "kit" / "torso.glb"
FACE = "Veteran head"
EYES = ("Veteran eye L", "Veteran eye R")
# The shapes that shut the lids over the balls, left as they are.
SHUTTING = ("eyeBlinkLeft", "eyeBlinkRight")
MARK = "buriedEyeSheet"


def hold(glb, nodes, prim, names, rest, normals, tris):
    """Hold each shape but the blinks so no point resting inside an
    eyeball ends further from its centre than it rests. Rewrites the
    shapes it changes and names them, with how many points and how far."""
    balls = []
    for name in EYES:
        centre, white, _, _ = close.ball(glb, nodes[name])
        depth = np.linalg.norm(rest - centre, axis=1)
        balls.append((centre, depth, depth < white))
    held = []
    for name in arkit.ARKIT:
        if name in SHUTTING:
            continue
        target = prim["targets"][names.index(name)]
        delta = teeth.sparse(glb, target["POSITION"])
        after = rest + delta
        moved = np.zeros(len(rest), bool)
        most = 0.0
        for centre, depth, inside in balls:
            r = np.linalg.norm(after - centre, axis=1)
            out = inside & (r > depth)
            if out.any():
                most = max(most, float((r[out] - depth[out]).max()))
                after[out] = centre + (after[out] - centre) * (depth[out] / r[out])[:, None]
                moved |= out
        if not moved.any():
            continue
        delta = after - rest
        target["POSITION"] = arkit.append_sparse(glb, delta)
        if "NORMAL" in target:
            target["NORMAL"] = arkit.append_sparse(
                glb, arkit.normals_delta(rest, tris, delta, normals)
            )
        held.append(f"{name} {int(moved.sum())} ({most * 1000:.2f} mm)")
    return held


def main():
    glb = arkit.cars.Glb(MODEL)
    nodes = {n.get("name"): n for n in glb.doc["nodes"]}
    mesh = glb.doc["meshes"][nodes[FACE]["mesh"]]
    if mesh.get("extras", {}).get(MARK):
        print(f"{MODEL.name}: eye sheet already buried")
        return
    (prim,) = mesh["primitives"]
    names = mesh["extras"]["targetNames"]
    rest = glb.view(prim["attributes"]["POSITION"]).astype(np.float64)
    normals = glb.view(prim["attributes"]["NORMAL"]).astype(np.float64)
    tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
    held = hold(glb, nodes, prim, names, rest, normals, tris)
    mesh["extras"][MARK] = True
    arkit.compact(glb)
    glb.save(MODEL)
    print(f"{MODEL.name}: held inside the balls: " + ", ".join(held))


if __name__ == "__main__":
    main()
