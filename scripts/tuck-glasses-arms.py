#!/usr/bin/env python3
"""Tuck the helmeted soldier's glasses arms under the headset ear cups (#991).

The arms of the tinted glasses in assets/kit/torso.glb flared out from the
hinges to 11.4 cm off the centre line, level with the top rim of the
headset cup. They showed along the outside of the cup instead of passing
under it to the ears. This bends each arm in along the side of the head.
Behind the hinge it stays a few millimetres off the skin and inside the
inner face of the cup, so the cup covers it over the ear. Arm thickness,
height and the front frame are kept. A model already treated is left
as it is, so it is safe to repeat.

    uv run --no-project --with numpy python scripts/tuck-glasses-arms.py

Rewrites assets/kit/torso.glb.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("cars", ROOT / "scripts/make-street-cars.py")
cars = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cars)

MODEL = ROOT / "assets" / "kit" / "torso.glb"
GLASSES = "torso_2325281"
HEAD = "face1"
HEADSET = "Comms and webbing1"
HINGE = (-0.105, -0.085)  # z over which an arm blends from the frame into the bend
SKIN_GAP = 0.004  # arm centre off the skin
CUP_GAP = 0.003  # arm outer edge inside the cup's inner face
BIN = 0.005


def positions(glb, name):
    node = next(n for n in glb.doc["nodes"] if n.get("name") == name)
    prim = glb.doc["meshes"][node["mesh"]]["primitives"][0]
    return glb.view(prim["attributes"]["POSITION"]), prim["attributes"]["POSITION"]


def profile(points, pick, reduce, bins):
    """Reduce |x| of the picked points into z bins; NaN where a bin is empty."""
    out = np.full(len(bins), np.nan)
    idx = np.floor((points[:, 2] - bins[0]) / BIN).astype(int)
    for i in range(len(bins)):
        sel = pick & (idx == i)
        if sel.any():
            out[i] = reduce(np.abs(points[sel, 0]))
    return out


def main():
    glb = cars.Glb(MODEL)
    arms, accessor = positions(glb, GLASSES)
    head, _ = positions(glb, HEAD)
    cups, _ = positions(glb, HEADSET)
    side = (np.abs(arms[:, 0]) > 0.06) & (arms[:, 2] > HINGE[0])
    if np.abs(arms[side, 0]).max() < 0.1:
        print("already done")
        return
    y0, y1 = arms[side, 1].min() - 0.01, arms[side, 1].max() + 0.01
    bins = np.arange(HINGE[0] - BIN, arms[:, 2].max() + 2 * BIN, BIN)
    centre = (bins + BIN / 2)

    skin = profile(head, (head[:, 1] > y0) & (head[:, 1] < y1), np.max, bins)
    # Widest skin in a bin and its neighbours, so the bend never cuts the cheek or ear.
    skin = np.array([np.nanmax(skin[max(i - 1, 0) : i + 2]) for i in range(len(skin))])
    rim = (np.abs(cups[:, 0]) > 0.09) & (cups[:, 1] > 0.56) & (cups[:, 1] < y1)
    inner = profile(cups, rim, np.min, bins)
    old = profile(arms, side, np.mean, bins)
    width = profile(arms, side, lambda a: a.max() - a.min(), bins)

    target = skin + SKIN_GAP
    covered = ~np.isnan(inner)
    target[covered] = np.minimum(target[covered], inner[covered] - CUP_GAP - width[covered] / 2)
    valid = ~np.isnan(old)
    shift = np.interp(arms[:, 2], centre[valid], (target - old)[valid])
    blend = np.clip((arms[:, 2] - HINGE[0]) / (HINGE[1] - HINGE[0]), 0.0, 1.0)
    shift = np.minimum(shift, 0.0) * blend * side
    for z, o, t in zip(centre[valid], old[valid], target[valid]):
        print(f"z {z:+.3f}  arm {o:.3f} -> {min(o, t):.3f}")
    arms[:, 0] += np.sign(arms[:, 0]) * shift
    acc = glb.doc["accessors"][accessor]
    acc["min"], acc["max"] = arms.min(0).tolist(), arms.max(0).tolist()
    glb.save(MODEL)


if __name__ == "__main__":
    main()
