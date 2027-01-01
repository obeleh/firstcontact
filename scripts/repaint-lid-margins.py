#!/usr/bin/env python3
"""Repaint the veteran's eye openings with lid skin, so a shut lid shows
skin and not the stretched inside of the eye.

The veteran's face texture is a photo of open eyes: between the upper lash
line and the lower waterline it holds the dark red inside of the eye. With
the lids open the eyeball hides those texels. When the blink shapes shut the
lids, the triangles that carry them fold into the seam, and the seam showed
a dark red band with bright specks under the lash line.

The texels to repaint are found, not picked by hand: the face is rasterized
from the front and from YAW to the side, with the lids open and with both
blink shapes at 1, with the eyeballs in front. A texel that shows only with
the lids shut, and the dark red ones next to it that do not show with the
lids open, are filled with the lid skin above the lash line:
- per column, the median of the texels SKIN above the opening, smoothed
  over SMOOTH columns so no lash hair gets in;
- from SHADE[0] at the lash line to SHADE[1] at the waterline. The seam
  faces down into the fold, so its lighting darkens it already; a darker
  fill read as a thick dark band at 0.5 m.
A texel that shows with the lids open keeps its colour, so the open eye, its
lash line and its waterline do not change.

The rifleman (face1) is not repainted: his sunglasses cover his eyes, and
his texture has no eye opening in it.

    uv run -q --no-project --with numpy --with scipy --with pillow python scripts/repaint-lid-margins.py

Rewrites assets/kit/torso.glb. Run it after scripts/shade-teeth.py. A model
already done is left as it is.
"""

import importlib.util
import io
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, JpegImagePlugin
from scipy import ndimage

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("arkit", ROOT / "scripts/add-arkit-shapes.py")
arkit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(arkit)
spec = importlib.util.spec_from_file_location("teeth", ROOT / "scripts/shape-teeth.py")
teeth = importlib.util.module_from_spec(spec)
spec.loader.exec_module(teeth)

MODEL = ROOT / "assets" / "kit" / "torso.glb"
FACE = "Veteran head"
EYES = ("Veteran eye L", "Veteran eye R")
BLINKS = ("eyeBlinkLeft", "eyeBlinkRight")
MARK = "repaintedLidMargins"
# Views (radians of yaw) the visibility is taken from, and their pixel (m).
YAW = (0.0, 0.5)
PIXEL = 1e-4
# Metres around the eyes that are rasterized.
AROUND = 0.08
# Texels above the opening the lid skin is taken from, columns it is
# smoothed over, and its shade from the lash line to the waterline.
SKIN = (5, 11)
SMOOTH = 9
SHADE = (1.0, 1.05)
# Dark red: red over green by this much, under this brightness (0-255).
RED = 1.3
DARK = 110


def view(glb, index):
    a = glb.doc["accessors"][index]
    v = glb.doc["bufferViews"][a["bufferView"]]
    kind = {5126: np.float32, 5123: np.uint16, 5125: np.uint32}[a["componentType"]]
    width = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[a["type"]]
    at = v.get("byteOffset", 0) + a.get("byteOffset", 0)
    return np.frombuffer(glb.bin, kind, a["count"] * width, at).reshape(-1, width)


def raster(q, tris, ids, grid, depth, seen):
    """Z-buffer the triangles `tris` of the points `q` (x, y, depth) into
    `seen`, marking each pixel with its triangle's id."""
    x0, y0, nx, ny = grid
    for k, t in zip(ids, tris):
        p = q[t]
        px, py = (p[:, 0] - x0) / PIXEL, (p[:, 1] - y0) / PIXEL
        i0, i1 = int(max(px.min(), 0)), int(min(px.max() + 1, nx))
        j0, j1 = int(max(py.min(), 0)), int(min(py.max() + 1, ny))
        den = (py[1] - py[2]) * (px[0] - px[2]) + (px[2] - px[1]) * (py[0] - py[2])
        if i0 >= i1 or j0 >= j1 or abs(den) < 1e-12:
            continue
        x, y = np.meshgrid(np.arange(i0, i1) + 0.5, np.arange(j0, j1) + 0.5)
        l0 = ((py[1] - py[2]) * (x - px[2]) + (px[2] - px[1]) * (y - py[2])) / den
        l1 = ((py[2] - py[0]) * (x - px[2]) + (px[0] - px[2]) * (y - py[2])) / den
        l2 = 1 - l0 - l1
        z = l0 * p[0, 2] + l1 * p[1, 2] + l2 * p[2, 2]
        d, s = depth[j0:j1, i0:i1], seen[j0:j1, i0:i1]
        w = (l0 >= 0) & (l1 >= 0) & (l2 >= 0) & (z < d)
        d[w], s[w] = z[w], k


def shown(points, tris, near, balls, centre):
    """The ids of the face triangles that show in any of the YAW views."""
    out = set()
    for yaw in YAW:
        c, s = np.cos(yaw), np.sin(yaw)
        turn = np.array([[c, 0, -s], [0, 1, 0], [s, 0, c]])
        grid = (-0.06, -0.025, int(0.12 / PIXEL), int(0.045 / PIXEL))
        depth = np.full((grid[3], grid[2]), np.inf)
        seen = np.full((grid[3], grid[2]), -1)
        raster((points - centre) @ turn.T, tris[near], near, grid, depth, seen)
        for ball, faces in balls:
            raster((ball - centre) @ turn.T, faces, np.full(len(faces), -2), grid, depth, seen)
        out |= set(np.unique(seen[seen >= 0]).tolist())
    return out


def texels(uv, tris, ids, size):
    mask = Image.new("L", size, 0)
    draw = ImageDraw.Draw(mask)
    for t in sorted(ids):
        draw.polygon([(uv[v, 0] * size[0], uv[v, 1] * size[1]) for v in tris[t]], fill=255)
    return np.array(mask) > 0


def repaint(tex, shut, open_):
    """Fill the two largest shut-only regions with shaded lid skin."""
    t = tex.astype(np.float64)
    out = t.copy()
    only = shut & ~open_
    label, n = ndimage.label(only)
    sizes = ndimage.sum(only, label, range(1, n + 1))
    dark_red = (t[..., 0] > RED * t[..., 1]) & (t.mean(2) < DARK) & ~open_
    filled = 0
    for region in np.argsort(sizes)[-2:] + 1:
        r = ndimage.binary_closing(label == region, np.ones((3, 3)), iterations=2)
        r = ndimage.binary_fill_holes(r)
        r = ndimage.binary_fill_holes(r | (dark_red & ndimage.binary_dilation(r, iterations=3)))
        ys, xs = np.where(r)
        columns = range(xs.min(), xs.max() + 1)
        skin = []
        for x in columns:
            col = np.where(r[:, x])[0]
            top = col.min() if len(col) else ys.min()
            skin.append(np.median(t[top - SKIN[1]: top - SKIN[0], x], 0))
        skin = ndimage.uniform_filter1d(np.array(skin), SMOOTH, axis=0, mode="nearest")
        for i, x in enumerate(columns):
            col = np.where(r[:, x])[0]
            if not len(col):
                continue
            f = (col - col.min()) / max(col.max() - col.min(), 1)
            out[col, x] = skin[i] * (SHADE[0] + (SHADE[1] - SHADE[0]) * f)[:, None]
        filled += int(r.sum())
    return np.rint(out).clip(0, 255).astype(np.uint8), filled


def main():
    glb = arkit.cars.Glb(MODEL)
    doc = glb.doc
    nodes = {n.get("name"): n for n in doc["nodes"]}
    mesh = doc["meshes"][nodes[FACE]["mesh"]]
    if mesh.get("extras", {}).get(MARK):
        print(f"{MODEL.name}: lid margins already repainted")
        return
    prim = mesh["primitives"][0]
    rest = view(glb, prim["attributes"]["POSITION"]).astype(np.float64)
    uv = view(glb, prim["attributes"]["TEXCOORD_0"]).astype(np.float64)
    tris = view(glb, prim["indices"]).reshape(-1, 3).astype(np.int64)
    names = mesh["extras"]["targetNames"]
    blink = sum(teeth.sparse(glb, prim["targets"][names.index(b)]["POSITION"]) for b in BLINKS)
    balls = []
    for eye in EYES:
        node = nodes[eye]
        ball = doc["meshes"][node["mesh"]]["primitives"][0]
        points = view(glb, ball["attributes"]["POSITION"]).astype(np.float64)
        balls.append((points + np.array(node["translation"]),
                      view(glb, ball["indices"]).reshape(-1, 3).astype(np.int64)))
    centre = np.mean([nodes[e]["translation"] for e in EYES], 0)
    near = np.where(np.linalg.norm(rest[tris].mean(1) - centre, axis=1) < AROUND)[0]
    opened = shown(rest, tris, near, balls, centre)
    shut = shown(rest + blink, tris, near, balls, centre)

    material = doc["materials"][prim["material"]]
    image = doc["images"][doc["textures"][material["pbrMetallicRoughness"]["baseColorTexture"]["index"]]["source"]]
    bv = doc["bufferViews"][image["bufferView"]]
    start = bv.get("byteOffset", 0)
    source = Image.open(io.BytesIO(bytes(glb.bin[start: start + bv["byteLength"]])))
    tex = np.array(source.convert("RGB"))
    size = source.size
    painted, filled = repaint(tex, texels(uv, tris, shut - opened, size), texels(uv, tris, opened, size))

    data = io.BytesIO()
    Image.fromarray(painted).save(data, "JPEG", qtables=source.quantization,
                                  subsampling=JpegImagePlugin.get_sampling(source))
    raw = data.getvalue()
    while len(glb.bin) % 4:
        glb.bin.append(0)
    doc["bufferViews"].append({"buffer": 0, "byteOffset": len(glb.bin), "byteLength": len(raw)})
    glb.bin += raw
    image["bufferView"] = len(doc["bufferViews"]) - 1
    mesh.setdefault("extras", {})[MARK] = True
    arkit.compact(glb)
    glb.save(MODEL)
    print(f"{MODEL.name}: {FACE} lid margins repainted, {filled} texels "
          f"({len(shut - opened)} triangles show only shut)")


if __name__ == "__main__":
    main()
