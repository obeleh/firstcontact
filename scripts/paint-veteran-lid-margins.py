#!/usr/bin/env python3
"""Paint the veteran's lid margins where the lids meet the eyeballs.

The face texture still carried the eye opening scripts/give-veteran-eyeballs.py
painted: a dark moist inner margin inside it, a lash line over it and a
pale wet band under it, which scripts/repaint-lower-lid-rims.py evened out
into one pinkish band. Both follow the painted opening, an ellipse in
texture space. The fitted lids (scripts/level-veteran-eyes.py,
scripts/round-veteran-lids.py) cut the eyeballs elsewhere, so the margins
showed an irregular dark and pink edge: paint on the lid skin above and
below the real margin, the painted opening's flat interior on the lids
between, and its dark inner margin in streaks where the blink drew the
sunk opening out over the ball.

So the paint follows the geometry instead. Every texel of the face near an
eye is put on the head, on the front of the face: its point at rest, how
far it lies outside the eyeball, and how far it lies from the lid margin,
where the skin meets the eyeball seen from the front. Over the old paint,
the skin under the ball and a band round the margin, the texture becomes
the surrounding skin (the texels well clear of all three, blurred over
SIGMA; the upper lid's over the opening's upper part, the lower lid's
under it), and along the margin the lid's edge: the lower lid's moist rim,
the skin reddened and darkened by TINT over LOWER, and the upper lid's
lash line, the skin darkened to LASH over LINE texels off the skin under
the ball. The repaint eases into the untouched texture over FEATHER.

    uv run -q --no-project --with numpy --with scipy --with pillow python scripts/paint-veteran-lid-margins.py

Rewrites assets/kit/torso.glb. Run it after scripts/round-veteran-lids.py.
A model already done is left as it is.
"""

import importlib.util
import io
from pathlib import Path

import numpy as np
from PIL import Image, JpegImagePlugin
from scipy import ndimage
from scipy.spatial import cKDTree

ROOT = Path(__file__).resolve().parent.parent


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, ROOT / path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


level = load("level", "scripts/level-veteran-eyes.py")
eyeballs = load("eyeballs", "scripts/give-veteran-eyeballs.py")
arkit, close = level.arkit, level.close

MODEL = ROOT / "assets" / "kit" / "torso.glb"
FACE = "Veteran head"
# The texture's eyes, in the order of eyeballs.EYES.
NODES = ("Veteran eye L", "Veteran eye R")
MARK = "paintedLidMargins"
# Texture pixels about each painted opening that are repainted at most.
BOX = (60, 35)
# Metres: the skin round an eye that its texels are looked for on.
NEAR = 0.025
# Metres behind the eyeball's centre that its lids reach, at the outer corner.
BEHIND = 0.002
# Texture pixels: the old paint reaches this far outside the painted opening.
OLD = 4.5
# Metres off the lid margin: the band that is repainted, the lower rim's
# width, and where the skin sampled for the repaint starts.
BAND = 0.0012
LOWER = 0.0009
CLEAN = 0.0018
TINT = np.array([0.90, 0.80, 0.78])
LASH = 0.45
# Texture pixels: the lash line's width off the texels under the eyeball.
LINE = 2.5
# Texture pixels: the skin's blur, and the ease into the untouched texture.
SIGMA = 3.0
FEATHER = 2.0


def texels(points, uv, tris, box, size, centre):
    """Each texel's point on the surface in a texture box (x0, y0, x1, y1);
    NaN where no triangle covers it. The lids' folded triangles cover some
    texels twice: those take the point furthest from the eyeball's centre,
    so a texel counts as under the ball only if all of it is."""
    x0, y0, x1, y1 = box
    w, h = x1 - x0, y1 - y0
    at = np.full((h, w, 3), np.nan)
    corners = uv[tris] * size - [x0, y0]
    pick = np.flatnonzero(
        (corners[:, :, 0].max(1) > 0)
        & (corners[:, :, 0].min(1) < w)
        & (corners[:, :, 1].max(1) > 0)
        & (corners[:, :, 1].min(1) < h)
        # Triangles across a UV seam wrap round the texture.
        & (np.ptp(corners[:, :, 0], 1) < 40)
        # The front of the face, not the socket behind the ball.
        & (np.linalg.norm(points[tris].mean(1) - centre, axis=1) < NEAR)
        & (points[tris].mean(1)[:, 2] < centre[2] + BEHIND)
    )
    for k in pick:
        p = corners[k]
        i0, i1 = int(max(p[:, 0].min(), 0)), int(min(p[:, 0].max() + 1, w))
        j0, j1 = int(max(p[:, 1].min(), 0)), int(min(p[:, 1].max() + 1, h))
        den = (p[1, 1] - p[2, 1]) * (p[0, 0] - p[2, 0]) + (p[2, 0] - p[1, 0]) * (p[0, 1] - p[2, 1])
        if i0 >= i1 or j0 >= j1 or abs(den) < 1e-12:
            continue
        x, y = np.meshgrid(np.arange(i0, i1) + 0.5, np.arange(j0, j1) + 0.5)
        l0 = ((p[1, 1] - p[2, 1]) * (x - p[2, 0]) + (p[2, 0] - p[1, 0]) * (y - p[2, 1])) / den
        l1 = ((p[2, 1] - p[0, 1]) * (x - p[2, 0]) + (p[0, 0] - p[2, 0]) * (y - p[2, 1])) / den
        inside = (l0 >= -1e-6) & (l1 >= -1e-6) & (1 - l0 - l1 >= -1e-6)
        weights = np.stack([l0, l1, 1 - l0 - l1], -1)[inside]
        hit = weights @ points[tris[k]]
        block = at[j0:j1, i0:i1]
        mine = block[inside]
        further = np.isnan(mine[:, 0]) | (
            np.linalg.norm(hit - centre, axis=1) > np.linalg.norm(np.nan_to_num(mine) - centre, axis=1)
        )
        mine[further] = hit[further]
        block[inside] = mine
    return at


def margin(points, tris, centre, ball):
    """The lid margins: where the skin meets the eyeball seen from the
    front, as points on the skin, each with its height in its column of
    the opening, 0 at the bottom and 1 at the top."""
    grid = (centre[0] - 0.02, centre[1] - 0.015, int(0.04 / level.PIXEL), int(0.03 / level.PIXEL))
    depth = np.full((grid[3], grid[2]), np.inf)
    seen = np.full((grid[3], grid[2]), -1)
    near = np.flatnonzero(np.linalg.norm(points[tris].mean(1) - centre, axis=1) < 0.04)
    level.raster(points, tris[near], near, grid, depth, seen)
    skin = depth.copy()
    corners = ball.reshape(-1, 3) + centre
    level.raster(corners, np.arange(len(corners)).reshape(-1, 3), np.full(len(ball), -2), grid, depth, seen)
    shows = seen == -2
    height = np.full(shows.shape, np.nan)
    for j in np.flatnonzero(shows.any(0)):
        r = np.flatnonzero(shows[:, j])
        height[:, j] = (np.arange(shows.shape[0]) - r.min()) / max(r.max() - r.min(), 1)
    # Skin pixels beside a shown one, at that one's height.
    at, up = [], []
    for dj, di in ((1, 0), (-1, 0), (0, 1), (0, -1)):
        beside = np.roll(shows, (dj, di), (0, 1)) & ~shows & (seen >= 0)
        j, i = np.nonzero(beside)
        at.append(np.stack([grid[0] + (i + 0.5) * level.PIXEL, grid[1] + (j + 0.5) * level.PIXEL, skin[j, i]], 1))
        up.append(height[j - dj, i - di])
    return np.concatenate(at), np.clip(np.concatenate(up), 0.0, 1.0)


def fill(region, clean):
    """The skin round the opening: the clean texels blurred over SIGMA,
    normalised by how many fall under the blur, and where too few do,
    over twice and four times that."""
    skin = np.zeros_like(region)
    left = np.ones(clean.shape, bool)
    for sigma in (SIGMA, 2 * SIGMA, 4 * SIGMA, 8 * SIGMA):
        weight = ndimage.gaussian_filter(clean.astype(np.float64), sigma)
        blur = np.stack(
            [ndimage.gaussian_filter(region[..., k] * clean, sigma) for k in range(3)], -1
        ) / np.maximum(weight, 1e-9)[..., None]
        take = left & (weight > 0.2)
        skin[take] = blur[take]
        left &= ~take
    skin[left] = blur[left]
    return skin


def repaint(tex, points, uv, tris, balls):
    flat = tex.astype(np.float64)
    size = np.array([tex.shape[1], tex.shape[0]])
    painted = 0
    for eye, (centre, white, ball) in zip(eyeballs.EYES, balls):
        cx = int(np.mean([eye["outer"][0], eye["inner"][0]]))
        cy = int(eye["outer"][1])
        box = (cx - BOX[0], cy - BOX[1], cx + BOX[0], cy + BOX[1])
        at = texels(points, uv, tris, box, size, centre)
        covered = ~np.isnan(at[..., 0])
        at = np.where(covered[..., None], at, centre)
        rel = at - centre
        gap = np.linalg.norm(rel, axis=2) - white
        edge, height = margin(points, tris, centre, ball)
        off, nearest = cKDTree(edge).query(at.reshape(-1, 3))
        off = np.where(covered, off.reshape(covered.shape), np.inf)
        upper = ndimage.gaussian_filter(level.smooth((height[nearest].reshape(covered.shape) - 0.3) / 0.4), 2.0)
        hidden = covered & (gap < 0)
        yy, xx = np.mgrid[box[1] : box[3], box[0] : box[2]]
        px = np.stack([xx.ravel() + 0.5, yy.ravel() + 0.5], 1)
        old = (eyeballs.opening(px, eye) < OLD).reshape(xx.shape)
        touched = hidden | (covered & old) | (off < BAND)
        clean = covered & ~hidden & ~old & (off > CLEAN)
        region = flat[box[1] : box[3], box[0] : box[2]]
        # The upper lid's skin over the opening's upper part, which a shut
        # lid shows, the lower lid's under its lower part.
        above = upper[..., None]
        skin = fill(region, clean & (upper > 0.5)) * above + fill(region, clean & (upper <= 0.5)) * (1 - above)
        lower_rim = (1 - level.smooth(off / LOWER)) * (1 - upper)
        # The upper margin in the texture is where the lid skin leaves the
        # eyeball: the edge of the texels under it.
        beside = ndimage.distance_transform_edt(~hidden)
        lash = (1 - level.smooth((beside - 0.5) / LINE)) * upper * (off < BAND)
        rim = np.where(hidden, 0.0, lower_rim)[..., None]
        line = np.where(hidden, 0.0, lash)[..., None]
        target = skin * (1 - rim - line) + skin * TINT * rim + skin * LASH * line
        ease = 1 - level.smooth(ndimage.distance_transform_edt(~touched) / FEATHER)
        ease = ease[..., None]
        region[:] = region * (1 - ease) + target * ease
        painted += int(touched.sum())
    return np.rint(flat).clip(0, 255).astype(np.uint8), painted


def main():
    glb = arkit.cars.Glb(MODEL)
    doc = glb.doc
    nodes = {n.get("name"): n for n in doc["nodes"]}
    mesh = doc["meshes"][nodes[FACE]["mesh"]]
    if mesh.get("extras", {}).get(MARK):
        print(f"{MODEL.name}: lid margins already painted")
        return
    prim = mesh["primitives"][0]
    points = glb.view(prim["attributes"]["POSITION"]).astype(np.float64)
    tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
    uv = eyeballs.view2(glb, prim["attributes"]["TEXCOORD_0"]).astype(np.float64)
    balls = []
    for name in NODES:
        centre, white, _, ball = close.ball(glb, nodes[name])
        balls.append((centre, white, ball))
    material = doc["materials"][prim["material"]]
    image = doc["images"][
        doc["textures"][material["pbrMetallicRoughness"]["baseColorTexture"]["index"]]["source"]
    ]
    bv = doc["bufferViews"][image["bufferView"]]
    start = bv.get("byteOffset", 0)
    source = Image.open(io.BytesIO(bytes(glb.bin[start : start + bv["byteLength"]])))
    painted, count = repaint(np.array(source.convert("RGB")), points, uv, tris, balls)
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
    print(f"{MODEL.name}: {FACE} lid margins painted, {count} texels")


if __name__ == "__main__":
    main()
