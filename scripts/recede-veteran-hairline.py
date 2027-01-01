#!/usr/bin/env python3
"""Recede the veteran's front hairline and break up its edge.

His grey crop in assets/kit/torso.glb met the forehead along one smooth
cap-shaped line, equally dense all the way across: it read as a band
12-14 cm wide painted on. A man his age has recessed temples and a front
edge of sparse, shorter hairs.

- The crop's shell is slid up and back over the scalp, most at its front
  edge and not at all 15 mm behind it: 5 mm across the front, and at the
  temple corners 9 mm more on his left and 6 mm more on his right.
- Cards rooted on the moved shell move with it; those within 5 mm of the new
  edge are thinned to every third one and shortened.
- The skin texture that the shell uncovers is repainted: bare forehead skin
  where the temples recede, and the front 5 mm as sparse short strands (the
  crop's own strand texture through a density that rises towards the crop),
  and the smooth painted fade in front of the old edge is mostly taken out.

Strand choice and edge noise come from a fixed seed, so the model
regenerates byte for byte. Run it after scripts/groom-veteran-hair.py (the
shell edge it reads is the groomed one).

    uv run -q --no-project --with numpy --with pillow --with scipy python scripts/recede-veteran-hairline.py

Rewrites assets/kit/torso.glb. A model already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np
from scipy import ndimage
from scipy.spatial import cKDTree

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location(
    "groom", ROOT / "scripts/groom-veteran-hair.py"
)
groom = importlib.util.module_from_spec(spec)
spec.loader.exec_module(groom)
spec = importlib.util.spec_from_file_location(
    "trim", ROOT / "scripts/trim-veteran-moustache.py"
)
trim = importlib.util.module_from_spec(spec)
spec.loader.exec_module(trim)

MODEL = ROOT / "assets" / "kit" / "torso.glb"
MARK = "recededHairline"
# Head frame, metres: +x is his right, faces -z.
FRONT = 0.005
# Temple corners: where, how much more, and how wide.
TEMPLES = ((-0.046, 0.009), (0.047, 0.006))
TEMPLE_WIDTH = 0.011
# How far behind the old edge the shell still moves.
BLEND = 0.015
# The scalp's curvature: the shell turns about this x axis.
AXIS = np.array([0.0, 0.70, -0.01])
SPARSE = 1 / 3
# How much of the old edge's smooth painted fade stays in front of the
# sparse strands.
FADE = 0.25
SEED = 30


def dense(points, tris, n=6):
    """Points over the triangles, n steps along each side."""
    i, j = np.mgrid[0 : n + 1, 0 : n + 1]
    keep = i + j <= n
    w = np.stack([i[keep], j[keep], n - i[keep] - j[keep]], 1) / n
    return np.einsum("kw,twc->tkc", w, points[tris]).reshape(-1, 3)


def rim_of(points, tris, n=8):
    """Points along the shell's front rim edges."""
    edges = np.sort(
        np.concatenate([tris[:, [0, 1]], tris[:, [1, 2]], tris[:, [2, 0]]]), 1
    )
    unique, count = np.unique(edges, axis=0, return_counts=True)
    rim = unique[count == 1]
    t = np.linspace(0, 1, n)[:, None, None]
    pts = (points[rim[:, 0]] * (1 - t) + points[rim[:, 1]] * t).reshape(-1, 3)
    return pts[(pts[:, 2] < -0.03) & (pts[:, 1] > 0.66)]


def temple(x):
    return sum(
        depth * np.exp(-0.5 * ((x - at) / TEMPLE_WIDTH) ** 2) for at, depth in TEMPLES
    )


def slide(points, by):
    """Turn points about AXIS so they travel `by` metres up and back."""
    rel = points - AXIS
    radius = np.hypot(rel[:, 1], rel[:, 2])
    angle = by / np.maximum(radius, 0.03)
    # Up and back: from -z towards +y, then over the crown to +z.
    c, s = np.cos(angle), np.sin(angle)
    y = rel[:, 1] * c - rel[:, 2] * s
    z = rel[:, 1] * s + rel[:, 2] * c
    return np.stack([points[:, 0], y + AXIS[1], z + AXIS[2]], 1)


def main():
    glb = groom.cars.Glb(MODEL)
    crop_mesh, crop = groom.primitive(glb, groom.CROP)
    if crop_mesh.get("extras", {}).get(MARK):
        print(f"{MODEL.name}: hairline already receded")
        return
    rng = np.random.default_rng(SEED)

    # The shell and its front edge (the rest of its rim is over the ears and
    # the nape, and stays).
    rest = glb.view(crop["attributes"]["POSITION"]).astype(np.float64)
    tris = glb.view(crop["indices"]).reshape(-1, 3).astype(np.int64)
    roots = groom.components(len(rest), tris)
    ids, counts = np.unique(roots, return_counts=True)
    shell = roots == ids[counts.argmax()]
    rim = rest[groom.boundary(tris[shell[tris[:, 0]]])]
    edge = rim[(rim[:, 2] < -0.03) & (rim[:, 1] > 0.66)]
    shell_v = rest[shell]

    def recess(points):
        return FRONT + temple(points[:, 0])

    def moved(points):
        """How far each point slides, from its distance behind the old edge."""
        behind, _ = groom.nearest(points, edge)
        r = recess(points)
        reach = r + BLEND
        return r * np.clip(1 - behind / reach, 0, 1) * (points[:, 2] < 0.02), behind

    positions = glb.view(crop["attributes"]["POSITION"])
    _, head = groom.primitive(glb, groom.HEAD)
    face_v = glb.view(head["attributes"]["POSITION"]).astype(np.float64)
    face_n = glb.view(head["attributes"]["NORMAL"]).astype(np.float64)
    scalp = cKDTree(face_v)

    def height(points):
        q = scalp.query(points)[1]
        return ((points - face_v[q]) * face_n[q]).sum(1), face_n[q]

    def settle(before, after):
        """Keep each point as high off the scalp as it was: the turn is
        only roughly the scalp's curve."""
        want, _ = height(before)
        have, normal = height(after)
        return after - (have - want)[:, None] * normal

    # The shell thins down onto the scalp at its edge. The slide packs the
    # front 15 mm closer to the edge, so each point takes the height of the
    # old shell as far in from the old edge as it now is from the new one.
    by, behind = moved(rest[shell])
    packed = np.where(
        by > 0, behind * recess(rest[shell]) / (recess(rest[shell]) + BLEND), 0
    )
    source = cKDTree(rest[shell]).query(slide(rest[shell], -packed))[1]
    positions[shell] = settle(rest[shell][source], slide(rest[shell], by)).astype(
        np.float32
    )
    kept = thinned = 0
    for card in ids[ids != ids[counts.argmax()]]:
        part = roots == card
        centre = rest[part].mean(0)[None]
        by, behind = moved(centre)
        if by[0] <= 0:
            continue
        points = slide(rest[part], by[0])
        points += settle(centre, points.mean(0)[None]) - points.mean(0)
        # Within 5 mm of the new edge: every third card, shortened.
        if behind[0] < recess(centre)[0] + FRONT - by[0]:
            depth, _ = groom.nearest(rest[part], shell_v)
            anchor = points[depth.argmin()]
            if rng.random() < SPARSE:
                points = anchor + (points - anchor) * 0.6
                kept += 1
            else:
                points = np.repeat(anchor[None], len(points), 0)
                thinned += 1
        positions[part] = points.astype(np.float32)
    accessor = glb.doc["accessors"][crop["attributes"]["POSITION"]]
    accessor["min"] = positions.min(0).tolist()
    accessor["max"] = positions.max(0).tolist()

    # The scalp the shell uncovered, by how far in from the old edge each
    # texel sits (negative in front of it).
    face_uv = groom.uvs(glb, head["attributes"]["TEXCOORD_0"]).astype(np.float64)
    face_tris = glb.view(head["indices"]).reshape(-1, 3).astype(np.int64)
    front = face_tris[face_v[face_tris][:, :, 2].mean(1) < -0.02]
    shell_tris = tris[shell[tris[:, 0]]]
    new_v = positions.astype(np.float64)
    index = groom.image_of(glb, head)
    skin = groom.srgb_to_linear(groom.read_image(glb, index))
    size = skin.shape[:2]
    x, y, z = (groom.rasterize(face_uv, front, face_v[:, k], size) for k in range(3))
    valid = ~np.isnan(x)
    x, y, z = (np.nan_to_num(a, nan=9.0) for a in (x, y, z))
    region = valid & (y > 0.64) & (z < 0.0)
    texels = np.stack([x[region], y[region], z[region]], 1)

    def under(points):
        """Whether each texel sits under the shell, and how far from its rim."""
        surface = cKDTree(dense(points, shell_tris)).query(texels)[0]
        rim = cKDTree(rim_of(points, shell_tris)).query(texels)[0]
        return rim - surface > 0.0005, rim

    old_cover, new_cover = np.zeros(size, bool), np.zeros(size, bool)
    from_edge = np.ones(size)
    old_cover[region] = under(rest)[0]
    new_cover[region], from_edge[region] = under(new_v)
    near = region & (from_edge < 0.03)
    # 1 at the new edge thinning to 0 over the 5 mm in front of it; bare
    # beyond where the temples recede.
    noise = ndimage.gaussian_filter(rng.standard_normal(size), 1.5)
    noise = 0.0008 * noise / noise.std()
    t = np.clip(1 - (from_edge + noise) / FRONT, 0, 1)
    bare = np.clip(temple(x) / 0.0015, 0, 1)
    strands = groom.read_image(glb, groom.image_of(glb, crop))[..., 0]
    ys, xs = np.mgrid[0 : size[0], 0 : size[1]]
    tile = strands.shape[0]
    hair = strands[
        (ys / groom.STRAND_SCALE).astype(int) % tile,
        (xs / groom.STRAND_SCALE).astype(int) % tile,
    ]
    # The strand texture's brightest tenth to half, as the density rises.
    rank = np.empty(hair.size)
    rank[np.argsort(hair, axis=None, kind="stable")] = np.linspace(0, 1, hair.size)
    rank = rank.reshape(size)
    strand = np.clip((rank - 1 + 0.1 + 0.4 * t) * 20, 0, 1)
    crown = (
        glb.view(crop["attributes"]["COLOR_0"])[shell].astype(np.float64).mean(0)[:3]
    )
    grey = (
        groom.srgb_to_linear(np.stack([hair, hair, hair * 0.97], -1))
        * crown.mean()
        * 2.4
    )
    forehead = region & ~old_cover & (from_edge > 0.016) & (np.abs(x) < 0.07)
    fair = trim.fill(skin, forehead, near)
    # Under the moved shell: as it was. Uncovered: bare, then sparse. In
    # front of the old edge: its painted fade, gone where the temples recede.
    cover = (strand * (t > 0))[..., None]
    out = fair * (1 - cover) + grey * cover
    fade = (FADE * (1 - bare))[..., None]
    out = np.where(old_cover[..., None], out, skin * fade + fair * (1 - fade))
    out = np.where(new_cover[..., None], skin, out)
    out = np.where(near[..., None], out, skin)

    groom.replace_images(glb, {index: groom.linear_to_srgb(out)})
    crop_mesh.setdefault("extras", {})[MARK] = True
    glb.save(MODEL)
    print(
        f"{MODEL.name}: hairline receded {FRONT * 1000:.0f} mm, temples "
        + ", ".join(
            f"{(FRONT + d) * 1000:.0f} mm at x={at * 1000:+.0f}" for at, d in TEMPLES
        )
        + f"; {kept} edge cards kept short, {thinned} thinned out"
    )


if __name__ == "__main__":
    main()
