#!/usr/bin/env python3
"""Give the veteran round eyeballs behind his lids.

The veteran's eyes were painted on the scan's surface (see
assets/CREDITS.md), so they could not look anywhere and the lids read as
flat ledges over them. This sets an eyeball behind each lid opening and
shapes the lids round it, as a face rig does:

- The painted opening (an almond in the face texture) sinks about a
  millimetre behind the eyeball, which shows through it. Where the lid skin
  meets the ball is the lid margin, cut cleanly by the depth test.
- Lid skin that cut into the ball is lifted onto it, about 0.35 mm proud,
  with the lift eased out into the lids so they wrap the ball.
- `blink` and `wince` slide the lids over the ball instead of through it,
  and the blink now shuts the upper lid onto the lower one.
- Each eye is its own node, `Veteran eye L` and `Veteran eye R`, centred on
  the ball with its front along -Z, so the game can turn it to look. The
  ball's texture is drawn here: the scan's own iris, unrolled from the
  lower half that the lid leaves clear, a darker limbal ring, a pupil and
  an aged sclera, with a cornea bulging about half a millimetre.
- The lower lid gets a thin pale, wet rim along its margin in the face
  texture.

    uv run --no-project --with numpy --with pillow python scripts/give-veteran-eyeballs.py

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
MARK = "eyeballs"
ARRAY_BUFFER, ELEMENT_ARRAY_BUFFER = 34962, 34963

RADIUS = 0.0120
# Lid skin stands this far off the ball; the painted eye sinks this far in.
CORNEA = 0.0005
# Clear of the cornea too, wherever the eye turns.
PROUD = CORNEA + 0.0004
SUNK = 0.0005
BEHIND = 0.001
# Each eye in the face texture, in pixels of its 1254 px square: the outer
# and inner corners of the lid opening, its height above and below the line
# between them, and the painted iris (centre and radius).
EYES = [
    dict(side="L", outer=(498, 353), inner=(573, 358), iris=(530.2, 349.5), iris_r=17.0),
    dict(side="R", outer=(765, 353), inner=(680, 360), iris=(722.3, 349.3), iris_r=17.0),
]
UPPER, LOWER = 12.5, 10.0


def view2(glb, accessor):
    a = glb.doc["accessors"][accessor]
    v = glb.doc["bufferViews"][a["bufferView"]]
    offset = v.get("byteOffset", 0) + a.get("byteOffset", 0)
    return np.frombuffer(glb.bin, np.float32, a["count"] * 2, offset).reshape(-1, 2)


def opening(px, eye, below=False):
    """Signed distance in texture pixels from the lid opening's margin,
    negative inside. The upper lid peaks a little towards the nose, the
    lower lid dips a little towards the ear, as in a real eye."""
    outer = np.array(eye["outer"], float)
    inner = np.array(eye["inner"], float)
    axis = inner - outer
    length = np.linalg.norm(axis)
    axis /= length
    up = np.array([axis[1], -axis[0]])
    if up[1] > 0:
        up = -up
    d = px - outer
    t = np.clip((d @ axis) / length, 0.0, 1.0)
    h = d @ up
    upper = UPPER * np.sin(np.pi * t ** (np.log(0.5) / np.log(0.56)))
    lower = LOWER * np.sin(np.pi * t ** (np.log(0.5) / np.log(0.44)))
    along = (d @ axis) / length
    beyond = np.maximum(np.maximum(-along, along - 1.0), 0.0) * length
    dist = np.where(h > 0, h - upper, -h - lower) + beyond
    return (dist, h < 0) if below else dist


def surface_point(v, uv, tris, target):
    """The 3D point of the surface under a texture coordinate."""
    a, b, c = uv[tris[:, 0]], uv[tris[:, 1]], uv[tris[:, 2]]
    den = (b[:, 1] - c[:, 1]) * (a[:, 0] - c[:, 0]) + (c[:, 0] - b[:, 0]) * (a[:, 1] - c[:, 1])
    den = np.where(np.abs(den) < 1e-14, 1e-14, den)
    l0 = ((b[:, 1] - c[:, 1]) * (target[0] - c[:, 0]) + (c[:, 0] - b[:, 0]) * (target[1] - c[:, 1])) / den
    l1 = ((c[:, 1] - a[:, 1]) * (target[0] - c[:, 0]) + (a[:, 0] - c[:, 0]) * (target[1] - c[:, 1])) / den
    l2 = 1 - l0 - l1
    hit = (l0 >= 0) & (l1 >= 0) & (l2 >= 0)
    points = (l0[:, None] * v[tris[:, 0]] + l1[:, None] * v[tris[:, 1]] + l2[:, None] * v[tris[:, 2]])[hit]
    # The front of the face, not the inside of the socket.
    return points[np.argmin(points[:, 2])]


def edges_of(tris):
    e = np.concatenate([tris[:, [0, 1]], tris[:, [1, 2]], tris[:, [2, 0]]])
    return np.unique(np.sort(e, 1), axis=0)


def ease(field, edges, free, rounds):
    """Spread a displacement out over the free vertices, holding the rest."""
    count = np.zeros(len(field))
    np.add.at(count, edges.ravel(), 1)
    out = field.copy()
    for _ in range(rounds):
        total = np.zeros_like(out)
        np.add.at(total, edges[:, 0], out[edges[:, 1]])
        np.add.at(total, edges[:, 1], out[edges[:, 0]])
        mean = total / np.maximum(count, 1)[:, None]
        out[free] = 0.5 * out[free] + 0.5 * mean[free]
    return out


def within(dist, front, v):
    """What goes behind the ball: the painted opening seen from the front,
    and the insides of the lids lying behind it."""
    sunk = (dist < 0.0) & front
    hidden = np.flatnonzero(~front & (np.abs(dist) < 40.0))
    seen = np.flatnonzero(front & (np.abs(dist) < 40.0))
    if len(hidden) and len(seen):
        gap = np.linalg.norm(v[hidden, None, :2] - v[None, seen, :2], axis=2)
        sunk[hidden] = dist[seen[gap.argmin(1)]] < 4.0
    return sunk


def seat(p, centre, inside, region, proud=PROUD, depth=None):
    """Sink the opening behind the ball and lift lid skin off it. `depth` is
    the depth of the surface seen from the front at each vertex; without
    it, nothing sinks."""
    out = p.copy()
    d = out - centre
    r = np.linalg.norm(d, axis=1)
    if depth is not None:
        # Straight back until the front surface is behind the ball, with
        # whatever lies behind it keeping its distance.
        across = np.hypot(d[:, 0], d[:, 1])
        behind = centre[2] - np.sqrt(np.maximum(RADIUS**2 - across**2, 0.0)) + SUNK
        sink = inside & (across < RADIUS) & (depth < behind)
        out[sink, 2] += (behind - depth)[sink]
    lift = region & ~inside & (r < RADIUS + proud)
    out[lift] = centre + d[lift] * ((RADIUS + proud) / r[lift])[:, None]
    return out


def seen_from_front(v, tris, cell=0.0001):
    """Whether each vertex is on the surface seen from straight in front
    (-Z), by a depth buffer over the eyes."""
    lo = np.array([-0.07, 0.61])
    size = (np.array([0.14, 0.09]) / cell).astype(int)
    depth = np.full(size[::-1], np.inf)
    xy = (v[:, :2] - lo) / cell
    keep = ((xy >= 0) & (xy < size)).all(1)[tris].any(1)
    for tri in tris[keep]:
        p = xy[tri]
        x0, y0 = np.maximum(np.floor(p.min(0)).astype(int), 0)
        x1, y1 = np.minimum(np.ceil(p.max(0)).astype(int), size - 1)
        if x0 > x1 or y0 > y1:
            continue
        gx, gy = np.meshgrid(np.arange(x0, x1 + 1) + 0.5, np.arange(y0, y1 + 1) + 0.5)
        den = (p[1, 1] - p[2, 1]) * (p[0, 0] - p[2, 0]) + (p[2, 0] - p[1, 0]) * (p[0, 1] - p[2, 1])
        if abs(den) < 1e-12:
            continue
        a = ((p[1, 1] - p[2, 1]) * (gx - p[2, 0]) + (p[2, 0] - p[1, 0]) * (gy - p[2, 1])) / den
        b = ((p[2, 1] - p[0, 1]) * (gx - p[2, 0]) + (p[0, 0] - p[2, 0]) * (gy - p[2, 1])) / den
        inside = (a >= -1e-6) & (b >= -1e-6) & (1 - a - b >= -1e-6)
        z = a * v[tri[0], 2] + b * v[tri[1], 2] + (1 - a - b) * v[tri[2], 2]
        cell_depth = depth[y0 : y1 + 1, x0 : x1 + 1]
        cell_depth[inside] = np.minimum(cell_depth[inside], z[inside])
    ij = np.clip(np.round(xy - 0.5).astype(int), 0, size - 1)
    near = np.full(len(v), np.inf)
    for dy in (-1, 0, 1):
        for dx in (-1, 0, 1):
            k = np.clip(ij + [dx, dy], 0, size - 1)
            near = np.minimum(near, depth[k[:, 1], k[:, 0]])
    inside_box = ((xy >= 0) & (xy < size)).all(1)
    near = np.where(inside_box & np.isfinite(near), near, v[:, 2])
    return ~inside_box | (v[:, 2] <= near + 0.0008), near


def relax(v, edges, weight, rounds):
    """Move each weighted vertex part way to the mean of its neighbours."""
    count = np.zeros(len(v))
    np.add.at(count, edges.ravel(), 1)
    out = v.copy()
    for _ in range(rounds):
        total = np.zeros_like(out)
        np.add.at(total, edges[:, 0], out[edges[:, 1]])
        np.add.at(total, edges[:, 1], out[edges[:, 0]])
        mean = total / np.maximum(count, 1)[:, None]
        out += 0.5 * weight[:, None] * (mean - out)
    return out


def vertex_normals(v, tris):
    face = np.cross(v[tris[:, 1]] - v[tris[:, 0]], v[tris[:, 2]] - v[tris[:, 0]])
    n = np.zeros_like(v)
    for k in range(3):
        np.add.at(n, tris[:, k], face)
    return n / (np.linalg.norm(n, axis=1, keepdims=True) + 1e-12)


def read_image(glb, index):
    view = glb.doc["bufferViews"][glb.doc["images"][index]["bufferView"]]
    start = view.get("byteOffset", 0)
    data = bytes(glb.bin[start : start + view["byteLength"]])
    return np.asarray(Image.open(io.BytesIO(data)).convert("RGB")).astype(np.float64) / 255


def jpeg(pixels):
    out = io.BytesIO()
    Image.fromarray((np.clip(pixels, 0, 1) * 255).round().astype(np.uint8)).save(out, "JPEG", quality=92)
    return out.getvalue()


def repack(glb, contents):
    """Give buffer views new contents and repack the binary chunk round them."""
    packed = bytearray()
    for i, view in enumerate(glb.doc["bufferViews"]):
        start = view.get("byteOffset", 0)
        data = contents.get(i, bytes(glb.bin[start : start + view["byteLength"]]))
        while len(packed) % 4:
            packed.append(0)
        view["byteOffset"] = len(packed)
        view["byteLength"] = len(data)
        packed += data
    glb.bin = packed


def subdivide(data, tris, picked):
    """Split each edge of the picked triangles at its midpoint, and the same
    edges of their neighbours, across the UV seams too, so no crack opens."""
    v = data["POSITION"]
    _, weld = np.unique(np.round(v / 2e-5), axis=0, return_inverse=True)
    weld = weld.ravel()
    split = set()
    for a, b, c in weld[tris[picked]]:
        split.update({(min(a, b), max(a, b)), (min(b, c), max(b, c)), (min(c, a), max(c, a))})
    mids = {}
    extra = []

    def mid(i, j):
        if (min(weld[i], weld[j]), max(weld[i], weld[j])) not in split:
            return None
        key = (min(i, j), max(i, j))
        if key not in mids:
            mids[key] = len(v) + len(extra)
            extra.append(key)
        return mids[key]

    out = []
    for a, b, c in tris:
        ab, bc, ca = mid(a, b), mid(b, c), mid(c, a)
        cut = (ab is not None) + (bc is not None) + (ca is not None)
        if cut == 0:
            out.append((a, b, c))
        elif cut == 3:
            out += [(a, ab, ca), (ab, b, bc), (ca, bc, c), (ab, bc, ca)]
        else:
            # Turn the triangle so its first edge is split.
            while True:
                if ab is not None and (cut == 1 or bc is not None):
                    break
                a, b, c = b, c, a
                ab, bc, ca = bc, ca, ab
            if cut == 1:
                out += [(a, ab, c), (ab, b, c)]
            else:
                out += [(ab, b, bc), (a, ab, bc), (a, bc, c)]
    pairs = np.array(extra, np.int64).reshape(-1, 2)
    grown = {name: np.concatenate([x, 0.5 * (x[pairs[:, 0]] + x[pairs[:, 1]])]) for name, x in data.items()}
    n = grown["NORMAL"]
    grown["NORMAL"] = n / np.linalg.norm(n, axis=1, keepdims=True)
    return grown, np.array(out, np.int64)


def wet_rim(face, eyes):
    """A thin pale, wet band just outside the lower lid margin."""
    h, w, _ = face.shape
    yy, xx = np.mgrid[0:h, 0:w]
    px = np.stack([xx.ravel() + 0.5, yy.ravel() + 0.5], 1)
    out = face.copy()
    rim = np.array([0.80, 0.56, 0.50])
    margin = np.array([0.30, 0.14, 0.11])
    lashes = np.array([0.08, 0.055, 0.045])
    for eye in eyes:
        box = (np.abs(px[:, 0] - np.mean([eye["outer"][0], eye["inner"][0]])) < 50) & (
            np.abs(px[:, 1] - eye["outer"][1]) < 25
        )
        d, below = opening(px[box], eye, below=True)
        band = np.clip(1.0 - np.abs(d - 1.2) / 1.3, 0.0, 1.0) * below
        idx = np.flatnonzero(box)
        flat = out.reshape(-1, 3)
        # The painted eye now lies behind the ball; where the lid turns in
        # to meet it, it shows the dark, moist inner margin instead.
        inner = np.clip(-d / 1.5, 0.0, 1.0)[:, None]
        flat[idx] = flat[idx] * (1 - inner) + margin * inner
        flat[idx] = flat[idx] * (1 - 0.55 * band[:, None]) + rim * 0.55 * band[:, None]
        # The upper lid's lash line: the scan painted iris there, which would
        # ride on the lid once the ball turns.
        lash = (np.clip(1.0 - (d - 2.0) / 1.5, 0.0, 1.0) * (d > 0) * (1 - below))[:, None]
        flat[idx] = flat[idx] * (1 - lash) + lashes * lash
    return out


def eyeball_texture(face, eye, size=256):
    """The ball seen from the front: u, v = 0.5 + (x, -y) / (2.2 r)."""
    yy, xx = np.mgrid[0:size, 0:size]
    x = (xx + 0.5) / size - 0.5
    y = 0.5 - (yy + 0.5) / size
    rho = np.hypot(x, y) * 2.2 * RADIUS
    phi = np.arctan2(y, x)
    iris_r, pupil_r = 0.0059, 0.0019
    # The scan's iris, read from its lower half (the lid covers the top).
    ih, iw, _ = face.shape
    src_phi = -np.abs(phi)  # folded onto the lower half
    s = np.clip(rho / iris_r, 0.0, 1.0) * eye["iris_r"] * 0.93
    sx = eye["iris"][0] + s * np.cos(src_phi)
    sy = eye["iris"][1] - s * np.sin(src_phi)
    iris = face[np.clip(sy.astype(int), 0, ih - 1), np.clip(sx.astype(int), 0, iw - 1)]
    # Lift the iris out of the lid's shadow painted on it, keep its grain.
    iris = iris / max(iris.reshape(-1, 3).mean(0).max(), 1e-3) * np.array([0.21, 0.13, 0.08])
    limbus = np.clip((rho - 0.80 * iris_r) / (0.2 * iris_r), 0.0, 1.0)
    iris *= (1.0 - 0.55 * limbus)[..., None]
    sclera = np.array([0.62, 0.57, 0.51])
    # Aged: warmer and a touch pink towards the corners of the eye.
    corner = np.clip((np.abs(x) * 2.2 * RADIUS - 0.007) / 0.005, 0.0, 1.0)
    sclera = sclera[None, None, :] * (1 - 0.18 * corner[..., None]) + np.array([0.10, 0.02, 0.02]) * corner[..., None]
    in_iris = np.clip((iris_r - rho) / 0.0004, 0.0, 1.0)[..., None]
    in_pupil = np.clip((pupil_r - rho) / 0.0003, 0.0, 1.0)[..., None]
    rgb = sclera * (1 - in_iris) + iris * in_iris
    rgb = rgb * (1 - in_pupil) + np.array([0.015, 0.012, 0.012]) * in_pupil
    return rgb


def sphere(rings=20, segments=32):
    """A ball of RADIUS round the origin, front along -Z, its cornea bulging
    over the iris. Front-projected texture coordinates."""
    verts, uvs = [], []
    for i in range(rings + 1):
        theta = np.pi * i / rings  # 0 at the front pole
        for j in range(segments + 1):
            phi = 2 * np.pi * j / segments
            d = np.array([np.sin(theta) * np.cos(phi), np.sin(theta) * np.sin(phi), -np.cos(theta)])
            bulge = CORNEA * max(0.0, 1.0 - (theta / 0.52) ** 2)
            verts.append(d * (RADIUS + bulge))
            uvs.append([0.5 + d[0] / 2.2, 0.5 - d[1] / 2.2])
    tris = []
    for i in range(rings):
        for j in range(segments):
            a = i * (segments + 1) + j
            b = a + segments + 1
            tris += [[a, a + 1, b], [a + 1, b + 1, b]]
    v = np.array(verts, np.float32)
    t = np.array(tris, np.uint32)
    # Outward faces seen from the front: keep the winding counter-clockwise.
    f = np.cross(v[t[:, 1]] - v[t[:, 0]], v[t[:, 2]] - v[t[:, 0]])
    c = v[t].mean(1)
    if ((f * c).sum(1) < 0).mean() > 0.5:
        t = t[:, [0, 2, 1]]
    n = vertex_normals(v.astype(np.float64), t.astype(np.int64)).astype(np.float32)
    return v, n, np.array(uvs, np.float32), t


def add_image(glb, pixels):
    out = io.BytesIO()
    Image.fromarray((np.clip(pixels, 0, 1) * 255).round().astype(np.uint8)).save(out, "PNG")
    data = out.getvalue()
    while len(glb.bin) % 4:
        glb.bin.append(0)
    glb.doc["bufferViews"].append({"buffer": 0, "byteOffset": len(glb.bin), "byteLength": len(data)})
    glb.bin += data
    glb.doc["images"].append({"bufferView": len(glb.doc["bufferViews"]) - 1, "mimeType": "image/png"})
    glb.doc["textures"].append({"source": len(glb.doc["images"]) - 1})
    return len(glb.doc["textures"]) - 1


def main():
    glb = cars.Glb(MODEL)
    if give_eyeballs(glb, HEAD, "Veteran", [HEAD]):
        glb.save(MODEL)


def give_eyeballs(glb, HEAD, owner, scenes, ball_textures=None, pixels=None):
    """Eyeballs for the scanned face `HEAD`: nodes `<owner> eye L` and
    `<owner> eye R` in each of `scenes`. Their textures are drawn from the
    face's painted irises unless `ball_textures` (L, R) are given. The lid
    openings are found in the face's texture pixels, or, with `pixels`,
    at the pixels that function gives for head-frame positions (and the
    face's texture is left as it is). Returns whether anything changed."""
    head = next(n for n in glb.doc["nodes"] if n.get("name") == HEAD)
    mesh = glb.doc["meshes"][head["mesh"]]
    if mesh.get("extras", {}).get(MARK):
        print(f"{HEAD}: already done")
        return False
    (prim,) = mesh["primitives"]
    attrs = prim["attributes"]
    names = ["POSITION", "NORMAL", "COLOR_0"] + [f"target{k}" for k in range(len(prim.get("targets", [])))]
    accessors = [attrs["POSITION"], attrs["NORMAL"], attrs["COLOR_0"]] + [t["POSITION"] for t in prim.get("targets", [])]
    data = {name: glb.view(acc).astype(np.float64) for name, acc in zip(names, accessors)}
    data["TEXCOORD_0"] = view2(glb, attrs["TEXCOORD_0"]).astype(np.float64)
    tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
    face_index = glb.doc["textures"][glb.doc["materials"][prim["material"]]["pbrMetallicRoughness"]["baseColorTexture"]["index"]]["source"]
    face = read_image(glb, face_index)
    size = face.shape[1]

    # Finer triangles round the eyes, so the lid margins are cut smoothly.
    for _ in range(2):
        px = pixels(data["POSITION"]) if pixels else data["TEXCOORD_0"] * size
        near_eye = np.zeros(len(px), bool)
        for eye in EYES:
            near_eye |= np.abs(opening(px, eye)) < 14.0
        near_eye &= data["POSITION"][:, 2] < -0.1
        data, tris = subdivide(data, tris, near_eye[tris].any(1))
    print(f"{HEAD}: {len(data['POSITION'])} vertices, {len(tris)} triangles after refining the lids")
    v = data["POSITION"]
    uv = data["TEXCOORD_0"]

    # Weld the scan's UV seams so moved copies stay together.
    _, weld = np.unique(np.round(v / 2e-5), axis=0, return_inverse=True)
    weld = weld.ravel()
    welded = np.zeros((weld.max() + 1, 3))
    welded[weld] = v
    wtris = weld[tris]
    edges = edges_of(wtris)
    px = np.zeros((len(welded), 2))
    px[weld] = pixels(v) if pixels else uv * size

    # Only the skin seen from the front moves: the scan also models the
    # inside of each lid, running back into the socket, and lifted onto the
    # ball that would stand in front of it as dark flaps.
    front, depth = seen_from_front(welded, wtris)
    moved = welded.copy()
    centres = {}
    inside_any = np.zeros(len(welded), bool)
    region_any = np.zeros(len(welded), bool)
    for eye in EYES:
        pupil = surface_point(v, pixels(v) / size if pixels else uv, tris, np.array(eye["iris"]) / size)
        # The front of the ball a little behind the lids.
        centre = pupil + np.array([0.0, 0.0, RADIUS + BEHIND])
        centres[eye["side"]] = centre
        near = np.linalg.norm(welded - centre, axis=1) < RADIUS + 0.007
        near &= welded[:, 2] < centre[2] + 0.004
        # The painted opening, and the insides of the lids, go behind the ball.
        inside = near & within(opening(px, eye), front, welded)
        region = near & front
        lifted = seat(moved, centre, np.zeros_like(inside), region & ~inside)
        # Ease the lift (not the sinking) into the lids round it, then seat.
        free = region & ~inside & (np.linalg.norm(lifted - moved, axis=1) < 1e-9)
        delta = ease(lifted - moved, edges, free, 8)
        delta[inside] = 0.0
        moved = seat(moved + delta, centre, inside, region, depth=depth)
        inside_any |= inside
        region_any |= region
        print(f"eye {eye['side']}: centre {np.round(centre, 4)}, {int(inside.sum())} behind the ball, {int((region & ~inside).sum())} lid vertices")

    shift = moved - welded
    print(f"moved {int((np.linalg.norm(shift, axis=1) > 1e-6).sum())} vertices, at most {np.linalg.norm(shift, axis=1).max() * 1000:.2f} mm")

    # Morph targets: lids slide over the ball, never through it.
    for k in range(len(prim.get("targets", []))):
        td = np.zeros_like(welded)
        td[weld] = data[f"target{k}"]
        if k == 0:
            # Shut the upper lid all the way down onto the lower one.
            td[region_any & ~inside_any] *= 1.2
        after = moved + td
        for eye in EYES:
            c = centres[eye["side"]]
            # Lid skin from further up slides down over the ball too.
            near = (np.linalg.norm(welded - c, axis=1) < RADIUS + 0.014) & (welded[:, 2] < c[2] + 0.004)
            inside = near & within(opening(px, eye), front, welded)
            # Shut, the lid's larger triangles need more room over the cornea.
            after = seat(after, c, inside, near & front, PROUD + 0.0006)
        data[f"target{k}"] = (after - moved)[weld]

    data["POSITION"] = moved[weld]
    # Normals from the new shape where it moved, faded into the old ones,
    # and shared by the copies of a vertex on either side of a UV seam.
    fresh = vertex_normals(moved, wtris)[weld]
    blend = np.clip(np.linalg.norm(shift, axis=1) / 0.0003, 0.0, 1.0)
    blend = np.maximum(blend, ease(blend[:, None], edges, np.ones(len(welded), bool), 3)[:, 0])[weld][:, None]
    n = data["NORMAL"] * (1 - blend) + fresh * blend
    shared = np.zeros_like(welded)
    np.add.at(shared, weld, n)
    n = shared[weld]
    data["NORMAL"] = n / np.linalg.norm(n, axis=1, keepdims=True)

    # Write the refined head back over its own buffer views.
    contents = {}
    for name, acc in zip(names + ["TEXCOORD_0"], accessors + [attrs["TEXCOORD_0"]]):
        array = data[name].astype(np.float32)
        a = glb.doc["accessors"][acc]
        a["count"] = len(array)
        if "min" in a:
            a["min"], a["max"] = array.min(0).tolist(), array.max(0).tolist()
        contents[a["bufferView"]] = array.tobytes()
    if not pixels:
        contents[glb.doc["images"][face_index]["bufferView"]] = jpeg(wet_rim(face, EYES))
    repack(glb, contents)
    # The helmeted face shares the scan's triangle list; the veteran gets his own.
    prim["indices"] = glb.append(tris.astype(np.uint32).ravel(), ELEMENT_ARRAY_BUFFER, "SCALAR")

    # The balls.
    bv, bn, buv, bt = sphere()
    meshes = glb.doc["meshes"]
    for eye in EYES:
        if ball_textures:
            texture = ball_textures[eye["side"]]
        else:
            texture = add_image(glb, eyeball_texture(face, eye))
        glb.doc["materials"].append(
            {
                "name": f"{owner} · eye {eye['side']}",
                "pbrMetallicRoughness": {
                    "baseColorTexture": {"index": texture},
                    "metallicFactor": 0.0,
                    "roughnessFactor": 0.22,
                },
            }
        )
        meshes.append(
            {
                "name": f"{owner} eye {eye['side']}",
                "primitives": [
                    {
                        "attributes": {
                            "POSITION": glb.append(bv, ARRAY_BUFFER, "VEC3"),
                            "NORMAL": glb.append(bn, ARRAY_BUFFER, "VEC3"),
                            "TEXCOORD_0": append_vec2(glb, buv),
                        },
                        "indices": glb.append(bt.ravel(), ELEMENT_ARRAY_BUFFER, "SCALAR"),
                        "material": len(glb.doc["materials"]) - 1,
                    }
                ],
            }
        )
        glb.doc["nodes"].append(
            {
                "name": f"{owner} eye {eye['side']}",
                "mesh": len(meshes) - 1,
                "translation": centres[eye["side"]].tolist(),
            }
        )
        for scene in glb.doc["scenes"]:
            if scene.get("name") in scenes:
                scene["nodes"].append(len(glb.doc["nodes"]) - 1)

    mesh.setdefault("extras", {})[MARK] = True
    return True


def append_vec2(glb, array):
    while len(glb.bin) % 4:
        glb.bin.append(0)
    raw = np.ascontiguousarray(array, np.float32).tobytes()
    glb.doc["bufferViews"].append(
        {"buffer": 0, "byteOffset": len(glb.bin), "byteLength": len(raw), "target": ARRAY_BUFFER}
    )
    glb.bin += raw
    glb.doc["accessors"].append(
        {"bufferView": len(glb.doc["bufferViews"]) - 1, "componentType": cars.FLOAT, "count": len(array), "type": "VEC2"}
    )
    return len(glb.doc["accessors"]) - 1


if __name__ == "__main__":
    main()
