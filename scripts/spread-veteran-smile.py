#!/usr/bin/env python3
"""Bend the veteran's moustache over the width of a smile, not at its centre.

The moustache is painted on the veteran's upper lip (scripts/trim-veteran-
moustache.py), so it follows the lip in `mouthSmileLeft` and
`mouthSmileRight`. Those lift the lip from the corners and leave the centre
where it is: 4-5 mm of rise within 15 mm of the centre line, most of it
right under the nose, so in a smile the moustache dropped into a pointed V
about 4 mm deep.

In each smile half, the upper lip and moustache, from the lip line to the
nose's base, now:
- move as the average of their neighbours over about SPREAD across (and a
  little up and down and in depth), in full within BEND of the centre line,
  fading out to the smile's own move by REACH, so the bend is a curve 15-20
  mm wide;
- rise RAISE at the centre line, fading out by REACH, so with both halves
  the centre comes up 2 mm and the lip still rises steadily outwards.

The lower lip (what `jawOpen` moves most) and the nose (above the nose's base)
keep the smile as it was.

    uv run -q --no-project --with numpy --with scipy python scripts/spread-veteran-smile.py

Rewrites assets/kit/torso.glb. Run it after scripts/reshape-veteran-profile.py.
A model already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np
from scipy.spatial import cKDTree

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
HEAD = "Veteran head"
SMILES = ("mouthSmileLeft", "mouthSmileRight")
MARK = "spreadSmile"
# Head frame, metres: +y up, faces -z. The lips meet at LIP and the nose's
# base is at NOSE; the upper lip is in front of BEHIND.
LIP, NOSE = 0.5885, 0.6135
BEHIND = -0.115
# Gaussian widths of the average: across, up and down, in depth.
SPREAD = np.array([0.006, 0.0015, 0.002])
# In full within BEND of the centre line, fading out by REACH.
BEND, REACH = 0.010, 0.022
RAISE = 0.001
# `jawOpen` drops the lower lip 18-25 mm and the upper lip and cheeks less.
LOWER_LIP = 0.016


def smooth(t):
    t = np.clip(t, 0.0, 1.0)
    return t * t * (3 - 2 * t)


def main():
    glb = arkit.cars.Glb(MODEL)
    node = next(n for n in glb.doc["nodes"] if n.get("name") == HEAD)
    mesh = glb.doc["meshes"][node["mesh"]]
    if mesh.get("extras", {}).get(MARK):
        print(f"{MODEL.name}: smile already spread")
        return
    (prim,) = mesh["primitives"]
    names = mesh["extras"]["targetNames"]
    rest = glb.view(prim["attributes"]["POSITION"]).astype(np.float64)
    jaw = teeth.sparse(glb, prim["targets"][names.index("jawOpen")]["POSITION"])
    lip = (
        (np.abs(rest[:, 0]) < REACH)
        & (rest[:, 1] > LIP - 0.002)
        & (rest[:, 1] < NOSE)
        & (rest[:, 2] < BEHIND)
        & (np.linalg.norm(jaw, axis=1) < LOWER_LIP)
    )
    where = np.flatnonzero(lip)
    points = rest[where]
    tree = cKDTree(points / SPREAD)
    pairs = tree.query_pairs(3.0, output_type="ndarray")
    pairs = np.concatenate(
        [pairs, pairs[:, ::-1], np.repeat(np.arange(len(points)), 2).reshape(-1, 2)]
    )
    gap = (points[pairs[:, 0]] - points[pairs[:, 1]]) / SPREAD
    weight = np.exp(-0.5 * (gap**2).sum(1))
    total = np.bincount(pairs[:, 0], weight, len(points))
    across = np.abs(points[:, 0])
    share = smooth((REACH - across) / (REACH - BEND))
    # Full height up the lip, fading under the nose.
    height = smooth((NOSE - points[:, 1]) / 0.004)
    # Soft at the edges of what is averaged over, so the two halves stay
    # each other's mirror image: not the inside of the lip, the lower lip
    # or the lip line's underside.
    inside = (
        smooth((BEHIND - 0.004 - points[:, 2]) / 0.004)
        * smooth((LOWER_LIP - 0.002 - np.linalg.norm(jaw[where], axis=1)) / 0.004)
        * smooth((points[:, 1] - LIP + 0.002) / 0.002)
    )
    height *= inside
    share *= height
    rise = RAISE * smooth(1 - across / REACH) * height
    report = []
    for name in SMILES:
        target = prim["targets"][names.index(name)]
        d = teeth.sparse(glb, target["POSITION"])
        mine = d[where]
        mean = (
            np.stack(
                [
                    np.bincount(pairs[:, 0], weight * mine[pairs[:, 1], k], len(points))
                    for k in range(3)
                ],
                1,
            )
            / total[:, None]
        )
        new = mine + share[:, None] * (mean - mine)
        new[:, 1] += rise
        d[where] = new
        target["POSITION"] = arkit.append_sparse(glb, d)
        report.append(f"{name} {int((share > 0).sum())} points")
    mesh.setdefault("extras", {})[MARK] = True
    arkit.compact(glb)
    glb.save(MODEL)
    print(f"{MODEL.name}: {HEAD} smile spread: " + ", ".join(report))


if __name__ == "__main__":
    main()
