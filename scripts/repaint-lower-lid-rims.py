#!/usr/bin/env python3
"""Give the veteran's lower lids one even rim colour where they meet the
eyeballs.

Seen from the front, along each lower lid margin the face texture showed
three colours in turn: the pale wet band scripts/give-veteran-eyeballs.py
painted just outside the painted opening, the dark moist inner margin it
painted just inside, and lid skin. The fitted lids cut the eyeball along
the scan's triangles, not along the painted opening, so the margin showed
a jagged pale and dark line under each iris.

Each lower lid's rim, from RIM texture pixels outside the painted opening
to INSIDE pixels in (about 1 and 1.5 mm), is painted the lid skin just
below it, per column, darkened and reddened by TINT, the colour of the
moist lower lid margin. The tint eases back into the skin over the outer
part of the rim. The skin is the median of the texels SKIN pixels below
the opening, smoothed over SMOOTH columns.

    uv run -q --no-project --with numpy --with scipy --with pillow python scripts/repaint-lower-lid-rims.py

Rewrites assets/kit/torso.glb. Run it after scripts/bury-veteran-eye-sheet.py.
A model already done is left as it is.
"""

import importlib.util
import io
from pathlib import Path

import numpy as np
from PIL import Image, JpegImagePlugin
from scipy import ndimage

ROOT = Path(__file__).resolve().parent.parent


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, ROOT / path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


arkit = load("arkit", "scripts/add-arkit-shapes.py")
eyeballs = load("eyeballs", "scripts/give-veteran-eyeballs.py")

MODEL = ROOT / "assets" / "kit" / "torso.glb"
FACE = "Veteran head"
MARK = "lowerLidRims"
# Texture pixels: the rim's reach outside and inside the painted opening,
# the part of it that eases into the skin, and the skin sampled below it.
RIM = 2.6
INSIDE = 4.0
EASE = 2.0
SKIN = (4.0, 9.0)
SMOOTH = 9
TINT = np.array([0.86, 0.74, 0.72])


def smooth(x):
    t = np.clip(x, 0.0, 1.0)
    return t * t * (3 - 2 * t)


def repaint(tex):
    t = tex.astype(np.float64)
    h, w, _ = t.shape
    yy, xx = np.mgrid[0:h, 0:w]
    px = np.stack([xx.ravel() + 0.5, yy.ravel() + 0.5], 1)
    flat = t.reshape(-1, 3)
    painted = 0
    for eye in eyeballs.EYES:
        box = np.flatnonzero(
            (np.abs(px[:, 0] - np.mean([eye["outer"][0], eye["inner"][0]])) < 50)
            & (np.abs(px[:, 1] - eye["outer"][1]) < 25)
        )
        d, below = eyeballs.opening(px[box], eye, below=True)
        x = xx.ravel()[box]
        columns = np.arange(x.min(), x.max() + 1)
        sample = below & (d >= SKIN[0]) & (d <= SKIN[1])
        skin = np.array(
            [
                np.median(flat[box[sample & (x == c)]], 0)
                if (sample & (x == c)).any()
                else np.full(3, np.nan)
                for c in columns
            ]
        )
        ok = ~np.isnan(skin[:, 0])
        skin = np.stack([np.interp(columns, columns[ok], skin[ok, k]) for k in range(3)], 1)
        skin = ndimage.uniform_filter1d(skin, SMOOTH, axis=0, mode="nearest")
        rim = below & (d < RIM) & (d > -INSIDE)
        weight = smooth((RIM - d[rim]) / EASE)[:, None]
        colour = skin[x[rim] - columns[0]] * TINT
        at = box[rim]
        flat[at] = flat[at] * (1 - weight) + colour * weight
        painted += int(rim.sum())
    return np.rint(t).clip(0, 255).astype(np.uint8), painted


def main():
    glb = arkit.cars.Glb(MODEL)
    doc = glb.doc
    nodes = {n.get("name"): n for n in doc["nodes"]}
    mesh = doc["meshes"][nodes[FACE]["mesh"]]
    if mesh.get("extras", {}).get(MARK):
        print(f"{MODEL.name}: lower lid rims already repainted")
        return
    prim = mesh["primitives"][0]
    material = doc["materials"][prim["material"]]
    image = doc["images"][
        doc["textures"][material["pbrMetallicRoughness"]["baseColorTexture"]["index"]]["source"]
    ]
    bv = doc["bufferViews"][image["bufferView"]]
    start = bv.get("byteOffset", 0)
    source = Image.open(io.BytesIO(bytes(glb.bin[start : start + bv["byteLength"]])))
    painted, count = repaint(np.array(source.convert("RGB")))
    data = io.BytesIO()
    Image.fromarray(painted).save(
        data,
        "JPEG",
        qtables=source.quantization,
        subsampling=JpegImagePlugin.get_sampling(source),
    )
    raw = data.getvalue()
    while len(glb.bin) % 4:
        glb.bin.append(0)
    doc["bufferViews"].append({"buffer": 0, "byteOffset": len(glb.bin), "byteLength": len(raw)})
    glb.bin += raw
    image["bufferView"] = len(doc["bufferViews"]) - 1
    mesh["extras"][MARK] = True
    arkit.compact(glb)
    glb.save(MODEL)
    print(f"{MODEL.name}: {FACE} lower lid rims repainted, {count} texels")


if __name__ == "__main__":
    main()
