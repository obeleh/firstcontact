#!/usr/bin/env python3
"""Soften the veteran's crop into his scalp and calm its bright strands.

The crop in assets/kit/torso.glb is one shell over the scalp with about two
thousand short strand cards on it. Seen in the game it read as a solid grey
cap: the shell ended in a hard edge with a pale tan rim, the cards along that
edge stuck out as spikes, and cards with near-white vertex colours sparkled
against the darker shell.

- The scalp under and just outside the shell's edge is painted with short
  grey hair from the crop's own texture, thinning out over about 7 mm, so
  the edge sits on hair rather than on bare skin.
- The shell's rim takes the grey of the rest of the shell.
- Card colours are compressed into the shell's range, keeping the salt and
  pepper but not the sparkle, and the cards along the edge are shortened.
- The crop texture's brightest strands are toned down.

    uv run --no-project --with numpy --with pillow python scripts/groom-veteran-hair.py

Rewrites assets/kit/torso.glb. A model already done is left as it is.
"""

import importlib.util
import io
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("cars", ROOT / "scripts/make-street-cars.py")
cars = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cars)

MODEL = ROOT / "assets" / "kit" / "torso.glb"
HEAD = "Veteran head"
CROP = "Veteran crop and field receiver"
MARK = "groomedCrop"
# How far beyond the shell's edge the painted hair reaches, and how far
# under it the hair is full, in metres.
OUTSIDE, INSIDE = 0.007, 0.003
# The crop texture's 512 texels cover this many texels of the face texture.
STRAND_SCALE = 160 / 512


def srgb_to_linear(c):
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def linear_to_srgb(c):
    c = np.clip(c, 0.0, 1.0)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055)


def uvs(glb, accessor):
    a = glb.doc["accessors"][accessor]
    v = glb.doc["bufferViews"][a["bufferView"]]
    offset = v.get("byteOffset", 0) + a.get("byteOffset", 0)
    return np.frombuffer(glb.bin, np.float32, a["count"] * 2, offset).reshape(-1, 2)


def nearest(points, to):
    """Distance from each point to the nearest of `to`, and its index."""
    dist = np.empty(len(points))
    index = np.empty(len(points), int)
    for i in range(0, len(points), 512):
        d = ((points[i : i + 512, None, :] - to[None]) ** 2).sum(-1)
        index[i : i + 512] = d.argmin(1)
        dist[i : i + 512] = np.sqrt(d.min(1))
    return dist, index


def components(count, tris):
    parent = np.arange(count)

    def find(x):
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x

    for a, b, c in tris:
        for u, v in ((a, b), (b, c)):
            ru, rv = find(u), find(v)
            if ru != rv:
                parent[ru] = rv
    return np.array([find(i) for i in range(count)])


def boundary(tris):
    edges = np.sort(np.concatenate([tris[:, [0, 1]], tris[:, [1, 2]], tris[:, [2, 0]]]), 1)
    unique, count = np.unique(edges, axis=0, return_counts=True)
    return np.unique(unique[count == 1])


def primitive(glb, name):
    node = next(n for n in glb.doc["nodes"] if n.get("name") == name)
    mesh = glb.doc["meshes"][node["mesh"]]
    return mesh, mesh["primitives"][0]


def image_of(glb, prim):
    material = glb.doc["materials"][prim["material"]]
    texture = material["pbrMetallicRoughness"]["baseColorTexture"]["index"]
    return glb.doc["textures"][texture]["source"]


def read_image(glb, index):
    view = glb.doc["bufferViews"][glb.doc["images"][index]["bufferView"]]
    start = view.get("byteOffset", 0)
    data = bytes(glb.bin[start : start + view["byteLength"]])
    return np.asarray(Image.open(io.BytesIO(data)).convert("RGB")).astype(np.float64) / 255


def replace_images(glb, images):
    """Re-encode images by index and repack the binary chunk around them."""
    replaced = {}
    for index, pixels in images.items():
        out = io.BytesIO()
        Image.fromarray((pixels * 255).round().astype(np.uint8)).save(out, "JPEG", quality=92)
        replaced[glb.doc["images"][index]["bufferView"]] = out.getvalue()
    packed = bytearray()
    for i, view in enumerate(glb.doc["bufferViews"]):
        start = view.get("byteOffset", 0)
        data = replaced.get(i, bytes(glb.bin[start : start + view["byteLength"]]))
        while len(packed) % 4:
            packed.append(0)
        view["byteOffset"] = len(packed)
        view["byteLength"] = len(data)
        packed += data
    glb.bin = packed


def rasterize(uv, tris, values, size):
    """Interpolate per-vertex values over the triangles in UV space."""
    height, width = size
    field = np.full(size, np.nan)
    for t in tris:
        sx, sy = uv[t, 0] * width, uv[t, 1] * height
        x0, x1 = max(int(sx.min()), 0), min(int(sx.max()) + 2, width)
        y0, y1 = max(int(sy.min()), 0), min(int(sy.max()) + 2, height)
        if x0 >= x1 or y0 >= y1:
            continue
        xs, ys = np.meshgrid(np.arange(x0, x1) + 0.5, np.arange(y0, y1) + 0.5)
        d = (sx[1] - sx[0]) * (sy[2] - sy[0]) - (sx[2] - sx[0]) * (sy[1] - sy[0])
        if abs(d) < 1e-12:
            continue
        w1 = ((xs - sx[0]) * (sy[2] - sy[0]) - (sx[2] - sx[0]) * (ys - sy[0])) / d
        w2 = ((sx[1] - sx[0]) * (ys - sy[0]) - (xs - sx[0]) * (sy[1] - sy[0])) / d
        w0 = 1 - w1 - w2
        inside = (w0 >= -0.02) & (w1 >= -0.02) & (w2 >= -0.02)
        value = w0 * values[t[0]] + w1 * values[t[1]] + w2 * values[t[2]]
        field[ys[inside].astype(int), xs[inside].astype(int)] = value[inside]
    return field


def main():
    glb = cars.Glb(MODEL)
    crop_mesh, crop = primitive(glb, CROP)
    if crop_mesh.get("extras", {}).get(MARK):
        print(f"{CROP}: already done")
        return
    _, head = primitive(glb, HEAD)

    hair_v = glb.view(crop["attributes"]["POSITION"]).astype(np.float64)
    hair_colour = glb.view(crop["attributes"]["COLOR_0"])
    hair_tris = glb.view(crop["indices"]).reshape(-1, 3).astype(np.int64)
    roots = components(len(hair_v), hair_tris)
    ids, counts = np.unique(roots, return_counts=True)
    shell = roots == ids[counts.argmax()]
    shell_tris = hair_tris[shell[hair_tris[:, 0]]]
    edge = hair_v[boundary(shell_tris)]
    from_edge, _ = nearest(hair_v, edge)

    # The shell's pale rim takes the grey of its crown.
    crown = hair_colour[shell & (from_edge > 0.01)].astype(np.float64).mean(0)
    rim = shell & (from_edge < 0.01)
    t = np.clip(from_edge[rim] / 0.01, 0.0, 1.0)[:, None]
    hair_colour[rim] = (crown * (1 - t) + hair_colour[rim] * t).astype(np.float32)

    # Cards: the shell's range, and shorter along the edge.
    cards = ~shell
    low, high = 0.18, 0.45
    lit = hair_colour[cards].astype(np.float64)
    hair_colour[cards] = (low + (lit - lit.min()) / (lit.max() - lit.min()) * (high - low)).astype(
        np.float32
    )
    positions = glb.view(crop["attributes"]["POSITION"])
    shell_v = hair_v[shell]
    for card in ids[ids != ids[counts.argmax()]]:
        part = roots == card
        if nearest(hair_v[part].mean(0)[None], edge)[0][0] < 0.006:
            # Shrink towards the end that sits on the shell.
            depth, _ = nearest(hair_v[part], shell_v)
            anchor = hair_v[part][depth.argmin()]
            positions[part] = (anchor + (hair_v[part] - anchor) * 0.55).astype(np.float32)
    accessor = glb.doc["accessors"][crop["attributes"]["POSITION"]]
    accessor["min"] = positions.min(0).tolist()
    accessor["max"] = positions.max(0).tolist()

    # Paint short hair on the scalp along the shell's edge.
    face_v = glb.view(head["attributes"]["POSITION"]).astype(np.float64)
    face_uv = uvs(glb, head["attributes"]["TEXCOORD_0"]).astype(np.float64)
    face_tris = glb.view(head["indices"]).reshape(-1, 3).astype(np.int64)
    to_shell, near = nearest(face_v, shell_v)
    crown_gap = np.median(to_shell[face_v[:, 1] > 0.74])
    shell_edge, _ = nearest(shell_v, edge)
    # Positive under the shell, by how far in from its edge; negative beyond it.
    under = shell_edge[near] - np.maximum(to_shell - 1.5 * crown_gap, 0.0)

    skin_index, strands_index = image_of(glb, head), image_of(glb, crop)
    skin = read_image(glb, skin_index)
    strands = read_image(glb, strands_index)[..., 0]
    field = np.nan_to_num(rasterize(face_uv, face_tris, under, skin.shape[:2]), nan=-1.0)
    ys, xs = np.mgrid[0 : skin.shape[0], 0 : skin.shape[1]]
    tile = strands.shape[0]
    hair = strands[
        (ys / STRAND_SCALE).astype(int) % tile, (xs / STRAND_SCALE).astype(int) % tile
    ]
    t = np.clip((field + OUTSIDE) / (OUTSIDE + INSIDE), 0.0, 1.0)
    density = t * t * (3 - 2 * t)
    # Strands break up the thinning edge.
    cover = np.clip(density * 1.25 + (hair - hair.mean()) * 6 * (1 - density) * density, 0, 1)
    cover = 0.85 * cover[..., None]
    grey = srgb_to_linear(np.stack([hair, hair, hair * 0.97], -1)) * crown.mean() * 2.4
    painted = srgb_to_linear(skin) * (1 - cover) + grey * cover

    # Tone down the crop texture's brightest strands.
    strand_rgb = read_image(glb, strands_index)
    knee = 0.55
    strand_rgb = np.where(strand_rgb > knee, knee + (strand_rgb - knee) * 0.5, strand_rgb)

    replace_images(glb, {skin_index: linear_to_srgb(painted), strands_index: strand_rgb})
    crop_mesh.setdefault("extras", {})[MARK] = True
    print(
        f"{CROP}: rim of {int(rim.sum())} shell vertices, {int(cards.sum())} card vertices recoloured; "
        f"{int((cover[..., 0] > 0.01).sum())} scalp texels painted"
    )
    glb.save(MODEL)


if __name__ == "__main__":
    main()
