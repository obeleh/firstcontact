#!/usr/bin/env python3
"""Upholster the seats and dashboards of the Embassy's parked vehicles.

Seen through the glass, the sedan's and taxi's seats, headrests and dash were
plain chamfered blocks in one flat colour, and the bus seats were smooth
slabs. This rebuilds each of them as a rounded, slightly pillowed cushion in
its own frame, with texture coordinates, and gives them generated textures:
fluted seat cloth in the cars, grained vinyl on the car dashboards and a
patterned moquette on the bus seats. The cars get a steering wheel on its
column, two dials under the instrument cowl, a round padded roll along the
dash over a lighter fascia with a trim strip, face vents, a glovebox handle
and a radio in the centre stack, and their rear pillar feet are faired
into the deck. It also retints their glass and makes it glossy: the bus
panes dark, the car panes a light haze that still reads as glass against a
dark cabin.

    python3 scripts/upholster-vehicle-seats.py

Run it after scripts/make-street-cars.py and scripts/make-embassy-bus.py,
which rebuild these models. Rewrites assets/embassy-sedan.glb,
assets/embassy-taxi.glb and assets/embassy-bus.glb. A model that already
carries the textures is left as it is, so it is safe to repeat. Needs numpy
and Pillow.
"""

import importlib.util
import io
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("cars", ROOT / "scripts/make-street-cars.py")
cars = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cars)
spec = importlib.util.spec_from_file_location("basin", ROOT / "scripts/glb-pieces.py")
basin = importlib.util.module_from_spec(spec)
spec.loader.exec_module(basin)

SIZE = 256
UNSIGNED = {5121: np.uint8, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}


def png(rgb):
    out = io.BytesIO()
    Image.fromarray(np.clip(rgb * 255 + 0.5, 0, 255).astype(np.uint8)).save(out, "PNG", optimize=True)
    return out.getvalue()


def weave(rng, amount):
    """A fine two-way weave with a little fibre noise, centred on 1."""
    y, x = np.mgrid[0:SIZE, 0:SIZE]
    cross = np.where((x // 2 + y // 2) % 2 == 0, 1.0, -1.0) * 0.5
    noise = rng.standard_normal((SIZE, SIZE))
    return 1 + amount * (cross + 0.6 * noise)


def seat_cloth():
    """Light fluted cloth: the vertex colour gives the seat its tone."""
    rng = np.random.default_rng(3)
    u = (np.arange(SIZE) + 0.5) / SIZE * 4 % 1
    flute = 0.7 + 0.3 * np.sin(np.pi * u) ** 0.5
    flute = np.where(np.minimum(u, 1 - u) < 0.03, 0.45, flute)
    lum = flute[None, :] * weave(rng, 0.05)
    return np.repeat(lum[..., None], 3, axis=2) * 0.95


DASH = (0.27, 0.19, 0.15)  # a warm brown, so it still reads through the glass
FASCIA = (0.5, 0.39, 0.29)  # the lower dash, lighter under the dark top
CHROME = (0.78, 0.78, 0.76)


def vinyl():
    rng = np.random.default_rng(5)
    grain = Image.fromarray(((rng.standard_normal((SIZE, SIZE)) * 0.5 + 0.5).clip(0, 1) * 255).astype(np.uint8))
    blur = np.asarray(grain.filter(ImageFilter.GaussianBlur(1.2)), float) / 255
    fine = np.asarray(grain, float) / 255
    lum = 0.86 + 0.12 * (blur - 0.5) * 2 + 0.05 * (fine - 0.5)
    return np.repeat(lum[..., None], 3, axis=2)


def moquette():
    """A transit moquette: navy ground, teal lattice, red and gold flecks."""
    rng = np.random.default_rng(7)
    navy, teal, red, gold = (np.array(c) for c in ((0.09, 0.13, 0.30), (0.10, 0.46, 0.50), (0.70, 0.16, 0.14), (0.86, 0.62, 0.16)))
    y, x = (np.mgrid[0:SIZE, 0:SIZE] + 0.5) / SIZE
    img = np.broadcast_to(navy, (SIZE, SIZE, 3)).copy()
    cell = 4
    u, v = x * cell % 1 - 0.5, y * cell % 1 - 0.5
    diamond = np.abs(u) + np.abs(v)
    img[(diamond > 0.40) & (diamond < 0.47)] = teal
    img[diamond < 0.12] = red
    s, t = (x * cell + 0.5) % 1 - 0.5, (y * cell + 0.5) % 1 - 0.5
    img[(np.abs(s) < 0.06) & (np.abs(t) < 0.06)] = gold
    return img * weave(rng, 0.06)[..., None]


def shaping(x, v, inner_x, inner_v, places):
    """Side bolsters and a dished centre for each of `places` seats across
    the lateral run `x`, fading out towards the ends of the run along `v`."""
    w = inner_x / places
    slot = np.clip(np.floor((x + inner_x) / (2 * w)), 0, places - 1)
    t = np.abs(x - ((2 * slot + 1) * w - inner_x)) / w
    ridge = 0.02 * np.exp(-(((t - 0.74) / 0.1) ** 2))
    dish = -0.008 * (1 - np.clip(t, 0, 1) ** 2)
    fade = 1 - np.clip(np.abs(v) / inner_v, 0, 1) ** 6
    return (ridge + dish) * fade


def rounded_cushion(center, axes, half, radius, bulge, tile, lateral, places=0):
    """Six face grids that meet on a rounded box, crack-free, with the two
    largest faces pillowed outwards. `axes` are its unit axes as rows.
    Texture u runs across `lateral`, so flutes run fore and aft. With
    `places`, the outward face of the thin axis gets bolsters per seat."""
    inner = half - radius
    thin = int(np.argmin(half))

    def coords(a):
        """Flat run plus three steps over each rounded edge."""
        band = inner[a] + radius * np.linspace(0, 1, 4)[1:]
        step = 0.02 if places and a == lateral else 0.09
        flat = np.linspace(-inner[a], inner[a], max(3, int(np.ceil(2 * inner[a] / step)) + 1))
        return np.concatenate([-band[::-1], flat, band])

    pos, nrm, uv, tri = [], [], [], []
    for k in range(3):
        for sgn in (1, -1):
            i, j = [a for a in range(3) if a != k]
            if sgn < 0:
                i, j = j, i
            # Keep texture u across the seat whatever face this is.
            if j == lateral:
                i, j = j, i
            xi, xj = np.meshgrid(coords(i), coords(j), indexing="ij")
            q = np.zeros(xi.shape + (3,))
            q[..., k] = sgn * half[k]
            q[..., i] = xi
            q[..., j] = xj
            c = np.clip(q, -inner, inner)
            d = q - c
            nn = d / np.linalg.norm(d, axis=-1, keepdims=True)
            p = c + radius * nn
            shaped = places and sgn > 0 and i == lateral
            if k == thin and (bulge > 0 or shaped):
                # Pillow the flat run only, so the rounded rims stay true.
                ui, uj = np.clip(xi / inner[i], -1, 1), np.clip(xj / inner[j], -1, 1)
                off = bulge * (1 - ui**2) * (1 - uj**2)
                if shaped:
                    off = off + shaping(xi, xj, inner[i], inner[j], places) * (np.abs(xi) <= inner[i]) * (np.abs(xj) <= inner[j])
                p[..., k] += sgn * off
                grad = np.zeros_like(nn)
                grad[..., i] = np.gradient(off, coords(i), axis=0)
                grad[..., j] = np.gradient(off, coords(j), axis=1)
                nn = nn - sgn * grad
                nn /= np.linalg.norm(nn, axis=-1, keepdims=True)
            rows, cols = xi.shape
            base = sum(len(a) for a in pos)
            pos.append(p.reshape(-1, 3))
            nrm.append(nn.reshape(-1, 3))
            uv.append(np.stack([p[..., i], p[..., j]], -1).reshape(-1, 2) / tile)
            idx = np.arange(rows * cols).reshape(rows, cols)
            a, b2, c2, d2 = idx[:-1, :-1], idx[1:, :-1], idx[1:, 1:], idx[:-1, 1:]
            t = np.stack([np.stack([a, b2, c2], -1), np.stack([a, c2, d2], -1)], 2).reshape(-1, 3)
            # Outward winding: (e_i x e_j) points along the face normal.
            if np.dot(np.cross(np.eye(3)[i], np.eye(3)[j]), np.eye(3)[k] * sgn) < 0:
                t = t[:, ::-1]
            tri.append(t + base)
    pos = np.concatenate(pos) @ axes + center
    nrm = np.concatenate(nrm) @ axes
    return pos.astype(np.float32), nrm.astype(np.float32), np.concatenate(uv).astype(np.float32), np.concatenate(tri)


def frame(points):
    """Centre, unit axes (rows) and half-extents of a box-like piece."""
    centre = (points.min(0) + points.max(0)) / 2
    _, _, vt = np.linalg.svd(points - points.mean(0), full_matrices=False)
    # Order the axes closest to x, y, z so `lateral` keeps its meaning.
    order = [int(np.argmax(np.abs(vt[:, a]))) for a in range(3)]
    axes = np.array([vt[o] * np.sign(vt[o][a]) for a, o in enumerate(order)])
    local = (points - centre) @ axes.T
    mid = (local.min(0) + local.max(0)) / 2
    return centre + mid @ axes, axes, (local.max(0) - local.min(0)) / 2


def read(glb, accessor):
    a = glb.doc["accessors"][accessor]
    v = glb.doc["bufferViews"][a["bufferView"]]
    width = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[a["type"]]
    arr = np.frombuffer(
        glb.bin, UNSIGNED[a["componentType"]], a["count"] * width, v.get("byteOffset", 0) + a.get("byteOffset", 0)
    ).reshape(-1, width)
    if a.get("normalized"):
        arr = arr / float(np.iinfo(arr.dtype).max)
    return arr.astype(np.float32) if width > 1 else arr.ravel().copy()


def add_texture(glb, name, rgb, metallic, roughness):
    doc = glb.doc
    data = png(rgb)
    while len(glb.bin) % 4:
        glb.bin.append(0)
    doc["bufferViews"].append({"buffer": 0, "byteOffset": len(glb.bin), "byteLength": len(data)})
    glb.bin += data
    doc.setdefault("images", []).append({"name": name, "mimeType": "image/png", "bufferView": len(doc["bufferViews"]) - 1})
    doc.setdefault("samplers", [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}])
    doc.setdefault("textures", []).append({"sampler": 0, "source": len(doc["images"]) - 1})
    doc["materials"].append(
        {
            "name": name,
            "pbrMetallicRoughness": {
                "baseColorFactor": [1, 1, 1, 1],
                "metallicFactor": metallic,
                "roughnessFactor": roughness,
                "baseColorTexture": {"index": len(doc["textures"]) - 1},
            },
        }
    )
    return len(doc["materials"]) - 1


def pieces_of(glb, mesh, prim):
    p = glb.doc["meshes"][mesh]["primitives"][prim]
    pos = read(glb, p["attributes"]["POSITION"])
    tris = read(glb, p["indices"]).reshape(-1, 3)
    return pos, tris, basin.pieces(pos, tris)


def drop(glb, mesh, prim, tris, keep):
    p = glb.doc["meshes"][mesh]["primitives"][prim]
    p["indices"] = glb.append(np.ascontiguousarray(tris[keep].ravel().astype(np.uint32)), cars.ELEMENTS, "SCALAR")


def upholster(glb, mesh, cushions, material):
    """Add the rebuilt cushions to `mesh` as one textured primitive."""
    pos, nrm, uv, col, tri = [], [], [], [], []
    for centre, axes, half, radius, bulge, tile, lateral, colour, places in cushions:
        p, n, t, i = rounded_cushion(centre, axes, half, radius, bulge, tile, lateral, places)
        tri.append(i + sum(len(a) for a in pos))
        pos.append(p)
        nrm.append(n)
        uv.append(t)
        if colour is not None:
            col.append(np.tile(np.append(cars.srgb_to_linear(colour), 1.0) * 65535 + 0.5, (len(p), 1)).astype(np.uint16))
    attrs = {
        "POSITION": glb.append(np.concatenate(pos), cars.ARRAY, "VEC3"),
        "NORMAL": glb.append(np.concatenate(nrm), cars.ARRAY, "VEC3"),
        "TEXCOORD_0": glb.append(np.concatenate(uv), cars.ARRAY, "VEC2"),
    }
    if col:
        attrs["COLOR_0"] = glb.append(np.concatenate(col), cars.ARRAY, "VEC4", normalized=True)
    tri = np.concatenate(tri).ravel()
    tri = tri.astype(np.uint16 if tri.max() < 65536 else np.uint32)
    glb.doc["meshes"][mesh]["primitives"].append(
        {"attributes": attrs, "indices": glb.append(tri, cars.ELEMENTS, "SCALAR"), "material": material}
    )


def soft(points, colour, tile, lateral, radius=0.05, bulge=0.012, places=0):
    centre, axes, half = frame(points)
    r = min(radius, 0.45 * half.min())
    return centre, axes, half, r, min(bulge, 0.25 * half.min()), tile, lateral, colour, places


WHEEL = (0.05, 0.05, 0.055)
GAUGE_FACE, GAUGE_RING = (0.02, 0.02, 0.025), (0.55, 0.55, 0.52)


def ring(centre, u, v, major, minor, around=48, across=10):
    """A torus in the plane of unit vectors u and v."""
    n = np.cross(u, v)
    a = np.linspace(0, 2 * np.pi, around, endpoint=False)
    b = np.linspace(0, 2 * np.pi, across, endpoint=False)
    A, B = np.meshgrid(a, b, indexing="ij")
    radial = np.cos(A)[..., None] * u + np.sin(A)[..., None] * v
    nrm = np.cos(B)[..., None] * radial + np.sin(B)[..., None] * n
    pos = centre + major * radial + minor * nrm
    i, j = np.meshgrid(np.arange(around), np.arange(across), indexing="ij")
    q0 = i * across + j
    q1 = ((i + 1) % around) * across + j
    q2 = ((i + 1) % around) * across + (j + 1) % across
    q3 = i * across + (j + 1) % across
    tri = np.concatenate([np.stack([q0, q1, q2], -1).reshape(-1, 3), np.stack([q0, q2, q3], -1).reshape(-1, 3)])
    return pos.reshape(-1, 3), nrm.reshape(-1, 3), tri


def tube(p0, p1, radius, sides=16, caps=True):
    """A closed cylinder from p0 to p1."""
    p0, p1 = np.asarray(p0, float), np.asarray(p1, float)
    w = (p1 - p0) / np.linalg.norm(p1 - p0)
    u = np.cross(w, [0.0, 1.0, 0.0] if abs(w[1]) < 0.9 else [1.0, 0.0, 0.0])
    u /= np.linalg.norm(u)
    v = np.cross(w, u)
    a = np.linspace(0, 2 * np.pi, sides, endpoint=False)
    radial = np.cos(a)[:, None] * u + np.sin(a)[:, None] * v
    pos = [p0 + radius * radial, p1 + radius * radial]
    nrm = [radial, radial]
    k = np.arange(sides)
    tri = [np.stack([k, (k + 1) % sides, sides + (k + 1) % sides], 1), np.stack([k, sides + (k + 1) % sides, sides + k], 1)]
    if caps:
        for end, normal, flip in ((p0, -w, True), (p1, w, False)):
            base = sum(len(x) for x in pos)
            pos.append(np.vstack([end, end + radius * radial]))
            nrm.append(np.tile(normal, (sides + 1, 1)))
            fan = np.stack([np.zeros(sides, int), 1 + k, 1 + (k + 1) % sides], 1)
            tri.append(base + (fan[:, ::-1] if flip else fan))
    pos, nrm = np.vstack(pos), np.vstack(nrm)
    # Wind every triangle so it faces along its normal.
    tri = np.vstack(tri)
    face = np.cross(pos[tri[:, 1]] - pos[tri[:, 0]], pos[tri[:, 2]] - pos[tri[:, 0]])
    flip = (face * nrm[tri].sum(1)).sum(1) < 0
    tri[flip] = tri[flip][:, ::-1]
    return pos, nrm, tri


def steering(cowl_x):
    """A steering wheel on its column, and two dials under the cowl."""
    tilt = np.radians(25)
    u = np.array([1.0, 0.0, 0.0])
    v = np.array([0.0, np.cos(tilt), np.sin(tilt)])
    n = np.cross(u, v)  # towards the driver
    hub = np.array([cowl_x, 0.93, 0.40])
    parts = [(ring(hub, u, v, 0.17, 0.016), WHEEL)]
    parts.append((tube(hub - 0.01 * n, hub + 0.035 * n, 0.045, 24), WHEEL))
    for angle in (np.radians(-20), np.radians(200), np.radians(270)):
        rim = hub + 0.158 * (np.cos(angle) * u + np.sin(angle) * v)
        parts.append((tube(hub + 0.012 * n, rim, 0.011, 10), WHEEL))
    parts.append((tube(hub - 0.005 * n, np.array([cowl_x, 0.83, 0.58]), 0.032, 16), WHEEL))
    for dx in (-0.06, 0.06):
        centre = np.array([cowl_x + dx, 0.975, 0.546])
        parts.append((tube(centre + [0, 0, 0.004], centre - [0, 0, 0.002], 0.032, 24), GAUGE_FACE))
        parts.append((ring(centre - [0, 0, 0.002], u, np.array([0.0, 1.0, 0.0]), 0.032, 0.0035, 32, 8), GAUGE_RING))
    return parts


def fascia():
    """A round padded roll along the dash's front edge, a radio in the centre
    stack, a trim strip, face vents and the glovebox handle."""
    parts = [(tube([-0.67, 0.912, 0.575], [0.67, 0.912, 0.575], 0.046, 32), DASH)]
    radio = np.array([0.0, 0.795, 0.528])
    corners = radio + np.array([[sx, sy, sz] for sx in (-0.09, 0.09) for sy in (-0.022, 0.022) for sz in (-0.004, 0.004)])
    parts.append((box(corners), GAUGE_FACE))
    for dx in (-0.065, 0.065):
        parts.append((tube(radio + [dx, 0, -0.004], radio + [dx, 0, -0.018], 0.011, 16), GAUGE_RING))
    # A bright trim strip along the fascia, under the lip.
    parts.append((tube([-0.64, 0.858, 0.527], [0.64, 0.858, 0.527], 0.005, 10), CHROME))
    # Round face vents at both ends, and the glovebox handle.
    u, v = np.array([1.0, 0.0, 0.0]), np.array([0.0, 1.0, 0.0])
    for x in (-0.6, 0.6):
        vent = np.array([x, 0.815, 0.529])
        parts.append((tube(vent + [0, 0, 0.002], vent - [0, 0, 0.004], 0.034, 24), GAUGE_FACE))
        parts.append((ring(vent - [0, 0, 0.004], u, v, 0.034, 0.005, 32, 8), CHROME))
        parts.append((tube(vent - [0.03, 0, 0.006], vent + [0.03, 0, -0.006], 0.004, 8), CHROME))
    parts.append((tube([0.33, 0.792, 0.508], [0.43, 0.792, 0.508], 0.006, 10), CHROME))
    return parts


def box(corners):
    lo, hi = corners.min(0), corners.max(0)
    pos, nrm, tri = [], [], []
    for axis in range(3):
        for sign in (-1, 1):
            normal = np.zeros(3)
            normal[axis] = sign
            a, b = [i for i in range(3) if i != axis]
            quad = []
            for ua, ub in ((0, 0), (1, 0), (1, 1), (0, 1)):
                p = np.where(normal > 0, hi, lo).astype(float)
                p[axis] = hi[axis] if sign > 0 else lo[axis]
                p[a] = (lo, hi)[ua][a]
                p[b] = (lo, hi)[ub][b]
                quad.append(p)
            base = len(pos)
            pos += quad
            nrm += [normal] * 4
            t = np.array([[0, 1, 2], [0, 2, 3]]) + base
            face = np.cross(quad[1] - quad[0], quad[2] - quad[0])
            tri.append(t if face @ normal > 0 else t[:, ::-1])
    return np.array(pos), np.array(nrm), np.vstack(tri)


def add_solid(glb, mesh, parts, material):
    """Add plain coloured parts to `mesh` as one primitive."""
    pos, nrm, col, tri = [], [], [], []
    for (p, n, t), colour in parts:
        tri.append(t + sum(len(a) for a in pos))
        pos.append(p)
        nrm.append(n)
        col.append(np.tile(np.append(cars.srgb_to_linear(colour), 1.0) * 65535 + 0.5, (len(p), 1)).astype(np.uint16))
    pos = np.concatenate(pos).astype(np.float32)
    attrs = {
        "POSITION": glb.append(pos, cars.ARRAY, "VEC3"),
        "NORMAL": glb.append(np.concatenate(nrm).astype(np.float32), cars.ARRAY, "VEC3"),
        "TEXCOORD_0": glb.append(np.ascontiguousarray(pos[:, [0, 1]] * 4), cars.ARRAY, "VEC2"),
        "COLOR_0": glb.append(np.concatenate(col), cars.ARRAY, "VEC4", normalized=True),
    }
    tri = np.concatenate(tri).ravel().astype(np.uint32)
    glb.doc["meshes"][mesh]["primitives"].append(
        {"attributes": attrs, "indices": glb.append(tri, cars.ELEMENTS, "SCALAR"), "material": material}
    )


def glaze(glb, prefix, srgb, alpha):
    """Tint the glass and make it glossy, so the pane reads as glass while
    what is behind it still shows through."""
    mat = next(i for i, m in enumerate(glb.doc["materials"]) if m["name"].startswith(prefix))
    pbr = glb.doc["materials"][mat]["pbrMetallicRoughness"]
    pbr["baseColorFactor"][3] = alpha
    # A glossy, non-metallic face so the pane shows as glass from the side too.
    pbr["metallicFactor"] = 0.0
    pbr["roughnessFactor"] = 0.04
    for mesh in glb.doc["meshes"]:
        for p in mesh["primitives"]:
            if p["material"] != mat:
                continue
            a = p["attributes"]
            count = glb.doc["accessors"][a["COLOR_0"]]["count"]
            colour = np.append(cars.srgb_to_linear(srgb), 1.0)
            a["COLOR_0"] = glb.append(
                np.tile(colour * 65535 + 0.5, (count, 1)).astype(np.uint16), cars.ARRAY, "VEC4", normalized=True
            )


def fair_pillar_feet(glb):
    """Slope the paint plates under the rear pillars down to the deck behind
    them, so each reads as a fairing rather than a slab laid on the body, and
    drop the gasket stubs that stuck out past them."""
    paint = glb.doc["meshes"][0]["primitives"][0]
    pos, tris, groups = pieces_of(glb, 0, 0)
    nrm = read(glb, paint["attributes"]["NORMAL"]).copy()
    deck = 0.781
    feet = [
        g
        for g in groups
        if len(g) == 96
        and 0.6 < np.abs(pos[g][:, 0]).mean() < 0.8
        and pos[g][:, 1].min() > 0.75
        and pos[g][:, 1].max() < 0.82
        and pos[g][:, 2].max() < -1.0
    ]
    for g in feet:
        q = pos[g]
        rear = q[:, 2].min()
        slope = np.clip((q[:, 2] - rear) / 0.13, 0.08, 1.0)
        top = q[:, 1] > deck
        q[top, 1] = deck + (q[top, 1] - deck) * slope[top]
        pos[g] = q
        own = tris[np.isin(tris, g).all(1)]
        face = np.cross(pos[own[:, 1]] - pos[own[:, 0]], pos[own[:, 2]] - pos[own[:, 0]])
        total = np.zeros_like(pos)
        for k in range(3):
            np.add.at(total, own[:, k], face)
        length = np.linalg.norm(total[g], axis=1, keepdims=True)
        n = np.where(length > 0, total[g] / np.maximum(length, 1e-12), nrm[g])
        n[(n * nrm[g]).sum(1) < 0] *= -1
        nrm[g] = n
    paint["attributes"]["POSITION"] = glb.append(pos.astype(np.float32), cars.ARRAY, "VEC3")
    paint["attributes"]["NORMAL"] = glb.append(nrm.astype(np.float32), cars.ARRAY, "VEC3")
    trim = next(i for i, m in enumerate(glb.doc["materials"]) if m["name"].startswith("Satin black"))
    body = next(i for i, m in enumerate(glb.doc["meshes"][0]["primitives"]) if m["material"] == trim)
    pos, tris, groups = pieces_of(glb, 0, body)
    stubs = [
        g
        for g in groups
        if len(g) == 24
        and 0.69 < np.abs(pos[g][:, 0]).mean() < 0.74
        and pos[g][:, 2].max() < -1.2
        and pos[g][:, 1].min() > 0.78
    ]
    if stubs:
        drop(glb, 0, body, tris, ~np.isin(tris, np.concatenate(stubs)).any(1))
    return len(feet)


def car(path, seat_colour):
    glb = cars.Glb(path)
    if any(m["name"] == "Seat cloth" for m in glb.doc["materials"]):
        return False
    cloth = add_texture(glb, "Seat cloth", seat_cloth(), 0.0, 0.9)
    dash_mat = add_texture(glb, "Dash vinyl", vinyl(), 0.0, 0.85)
    trim = next(i for i, m in enumerate(glb.doc["materials"]) if m["name"].startswith("Satin black"))
    body = next(i for i, m in enumerate(glb.doc["meshes"][0]["primitives"]) if m["material"] == trim)
    pos, tris, groups = pieces_of(glb, 0, body)
    seats, dash, gone = [], [], set()
    for g in groups:
        pts = pos[g]
        lo, hi = pts.min(0), pts.max(0)
        if len(g) != 96 or hi[0] > 0.72 or lo[0] < -0.72:
            continue
        mid = (lo + hi) / 2
        if -1.2 < mid[2] < 0.2 and 0.7 < mid[1] < 1.3:
            # Backs and cushions get bolsters, one set per seat; headrests stay plain.
            width = hi[0] - lo[0]
            places = 0 if width < 0.4 else 1 if width < 0.8 else 2
            seats.append(soft(pts, seat_colour, 0.24, 0, places=places))
        elif mid[2] > 0.5 and hi[0] - lo[0] > 1.2:
            dash.append(soft(pts, FASCIA, 0.15, 0, radius=0.08, bulge=0.02))
            # Two defroster grilles along the top, under the windscreen.
            for x in (-0.24, 0.24):
                c = np.array([x, hi[1] + 0.006, hi[2] - 0.07])
                corners = c + np.array([[sx, sy, sz] for sx in (-0.17, 0.17) for sy in (-0.006, 0.006) for sz in (-0.022, 0.022)])
                dash.append(soft(corners, (0.03, 0.03, 0.035), 0.15, 0, radius=0.004, bulge=0.0))
        else:
            continue
        gone.update(g.tolist())
    keep = ~np.isin(tris, list(gone)).any(1)
    drop(glb, 0, body, tris, keep)
    upholster(glb, 0, seats, cloth)
    # The dash's own parts (scripts/make-street-cars.py dashboard()).
    pad_mesh = {n["name"]: n for n in glb.doc["nodes"]}
    for name in ("Dash top roll", "Instrument cowl"):
        node = pad_mesh[name]
        p = glb.doc["meshes"][node["mesh"]]["primitives"][0]
        pts = read(glb, p["attributes"]["POSITION"]) + np.array(node["translation"]) - np.array(glb.doc["nodes"][0]["translation"])
        # The top roll gives way to the round padded roll in fascia().
        if name != "Dash top roll":
            dash.append(soft(pts, DASH, 0.15, 0, radius=0.05, bulge=0.012))
        glb.doc["meshes"][node["mesh"]]["primitives"] = []
        node.pop("mesh")
    upholster(glb, 0, dash, dash_mat)
    add_solid(glb, 0, steering(pad_mesh["Instrument cowl"]["translation"][0]) + fascia(), dash_mat)
    assert fair_pillar_feet(glb) == 2
    glaze(glb, "Smoked laminated glass", (0.62, 0.68, 0.72), 0.3)
    prune_empty_meshes(glb)
    basin.compact(glb)
    glb.save(path)
    return True


def prune_empty_meshes(glb):
    doc = glb.doc
    keep = [i for i, m in enumerate(doc["meshes"]) if m["primitives"]]
    remap = {old: new for new, old in enumerate(keep)}
    doc["meshes"] = [doc["meshes"][i] for i in keep]
    for node in doc["nodes"]:
        if "mesh" in node:
            node["mesh"] = remap[node["mesh"]]
    used = {p["indices"] for m in doc["meshes"] for p in m["primitives"]} | {
        a for m in doc["meshes"] for p in m["primitives"] for a in p["attributes"].values()
    }
    remap_acc = {}
    accessors = []
    for i, a in enumerate(doc["accessors"]):
        if i in used:
            remap_acc[i] = len(accessors)
            accessors.append(a)
    doc["accessors"] = accessors
    for m in doc["meshes"]:
        for p in m["primitives"]:
            p["indices"] = remap_acc[p["indices"]]
            p["attributes"] = {k: remap_acc[v] for k, v in p["attributes"].items()}


def bus(path):
    glb = cars.Glb(path)
    if any(m["name"] == "Moquette" for m in glb.doc["materials"]):
        return False
    mat = add_texture(glb, "Moquette", moquette(), 0.0, 0.88)
    fabric = next(i for i, m in enumerate(glb.doc["materials"]) if m["name"].startswith("Seat moquette"))
    prim = next(i for i, p in enumerate(glb.doc["meshes"][0]["primitives"]) if p["material"] == fabric)
    p = glb.doc["meshes"][0]["primitives"][prim]
    col = read(glb, p["attributes"]["COLOR_0"])
    pos, tris, groups = pieces_of(glb, 0, prim)
    navy = cars.srgb_to_linear((0.16, 0.27, 0.36))
    seats, gone = [], set()
    for g in groups:
        if np.abs(col[g[0], :3] - navy).max() > 0.01:
            continue
        seats.append(soft(pos[g], None, 0.3, 2, radius=0.045, bulge=0.012))
        gone.update(g.tolist())
    keep = ~np.isin(tris, list(gone)).any(1)
    drop(glb, 0, prim, tris, keep)
    upholster(glb, 0, seats, mat)
    glaze(glb, "Saloon window glass", (0.2, 0.22, 0.22), 0.22)
    prune_empty_meshes(glb)
    basin.compact(glb)
    glb.save(path)
    return True


def main():
    done = [
        car(ROOT / "assets" / "embassy-sedan.glb", (0.64, 0.46, 0.3)),
        car(ROOT / "assets" / "embassy-taxi.glb", (0.48, 0.22, 0.18)),
        bus(ROOT / "assets" / "embassy-bus.glb"),
    ]
    print("upholstered", sum(done))


if __name__ == "__main__":
    main()
