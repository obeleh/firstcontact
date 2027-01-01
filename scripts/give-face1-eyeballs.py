#!/usr/bin/env python3
"""Give the helmeted face (`face1`, the rifleman's and the observer's) round
eyeballs behind its lids, as scripts/give-veteran-eyeballs.py does for the
veteran: the lids are refined and cut round each ball, and each ball is its
own node, `face1 eye L` and `face1 eye R`, in the `Head` and `Observer head`
scenes, so the game can turn it to look (src/skin.rs).

face1 is the same scan as the veteran, but its lids are modelled shut and
its texture is laid out differently round the eyes, with no iris painted.
So the lid openings are placed in 3D: each head-frame position is carried
into the veteran's texture pixels, where the openings are defined, by the
veteran's own mapping round each eye (an affine fit within 1.8 px), and
the balls reuse the veteran's eyeball textures.

The ARKit shapes are made for the refined lids: run this before
scripts/open-face-mouths.py and scripts/add-arkit-shapes.py. Old ARKit
targets on face1 are dropped here and made again by those.

    uv run -q --with numpy --with pillow python scripts/give-face1-eyeballs.py

Rewrites assets/kit/torso.glb. A face already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("eyeballs", ROOT / "scripts/give-veteran-eyeballs.py")
eyeballs = importlib.util.module_from_spec(spec)
spec.loader.exec_module(eyeballs)
spec = importlib.util.spec_from_file_location("sources", ROOT / "scripts/fetch-face-sources.py")
sources = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sources)

MODEL = eyeballs.MODEL
HEAD = "face1"
SCENES = ["Head", "Observer head"]
# The veteran's texture pixels of a head-frame (x, y) round each eye:
# px = (x, y, 1) @ M, fitted over his front skin 10 to 22 mm from the eye.
TO_PIXELS = {
    "L": np.array([[-3019.15, 40.07], [-24.96, -2660.72], [643.22, 2076.78]]),
    "R": np.array([[-2987.2, -23.02], [33.72, -2629.45], [605.75, 2056.83]]),
}


def pixels(p):
    """Veteran texture pixels for head-frame positions (subject's right
    eye, L in the texture, at +x)."""
    xy1 = np.c_[p[:, :2], np.ones(len(p))]
    return np.where(p[:, :1] > 0, xy1 @ TO_PIXELS["L"], xy1 @ TO_PIXELS["R"])


def main():
    glb = eyeballs.cars.Glb(MODEL)
    doc = glb.doc
    mesh = doc["meshes"][next(n for n in doc["nodes"] if n.get("name") == HEAD)["mesh"]]
    if mesh.get("extras", {}).get(eyeballs.MARK):
        print(f"{HEAD}: already done")
        return
    (prim,) = mesh["primitives"]
    names = mesh.get("extras", {}).get("targetNames", [])
    if names:
        kept = [(n, t) for n, t in zip(names, prim.get("targets", [])) if n not in sources.ARKIT]
        prim["targets"] = [t for _, t in kept]
        mesh["extras"]["targetNames"] = [n for n, _ in kept]
        mesh["weights"] = [0.0] * len(kept)
    textures = {}
    for side in ("L", "R"):
        material = next(m for m in doc["materials"] if m.get("name") == f"Veteran · eye {side}")
        textures[side] = material["pbrMetallicRoughness"]["baseColorTexture"]["index"]
    if eyeballs.give_eyeballs(glb, HEAD, HEAD, SCENES, textures, pixels):
        glb.save(MODEL)


if __name__ == "__main__":
    main()
