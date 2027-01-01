#!/usr/bin/env python3
"""Give the soldiers' scanned faces the 52 ARKit blend shapes.

The shapes come from MakeHuman's CC0 `faceunits01` targets
(assets-src/makehuman/, see scripts/fetch-face-sources.py). Those are
offsets of the MakeHuman HM08 base mesh; our faces (`face1` and `Veteran
head` in assets/kit/torso.glb) are a head scan with its own topology, so the
offsets are transferred:

1. Landmarks. 25 points picked on both heads (eye corners and lid margins,
   nose tip, subnasale and wings, mouth corners, lip margins and contact,
   chin) align the MakeHuman head to the scan (similarity), then a
   thin-plate RBF warp through the landmarks and 40 closest-point pairs
   sampled over the face, refined over a few rounds, lays the MakeHuman
   face onto the scan's surface.
2. Binding. Each scan vertex binds to the closest point of the warped
   MakeHuman surface (triangle and barycentric coordinates). Around the
   mouth and eyes a vertex above the lip contact or lid line binds only to
   the upper lip or lid, below only to the lower one, so the lips and lids
   part instead of smearing. On the scan, which lip a vertex is on comes
   from which of the two lip sheets it belongs to.
3. Deltas. Each target's offsets are turned into the scan's frame through
   the warp's local Jacobian and carried over by the binding, then eased
   out to nothing at the neck seam and smoothed a little. Lid skin that
   rests outside an eyeball stays outside it in every shape.

The hand-fitted `blink` stays the authority for lid closure: `eyeBlinkLeft`
and `eyeBlinkRight` are its two halves. The left/right pairs are made from
one symmetrised MakeHuman source, so they mirror.

Existing non-ARKit targets (the FC correctives `blink`, `wince`,
`squeeze`) keep their names and indices at the front; the 52 ARKit shapes
follow in Apple's order. Old ARKit targets are replaced, so running this
again gives the same file:

    uv run -q --with numpy --with scipy python scripts/add-arkit-shapes.py

Rewrites assets/kit/torso.glb. Run it after scripts/give-face1-eyeballs.py
(the shapes keep the lids off the eyeballs), and run
scripts/add-mouth-interior.py after it (the mouth follows `jawOpen`).
"""

import importlib.util
import json
from pathlib import Path

import numpy as np
from scipy.interpolate import RBFInterpolator
from scipy.spatial import cKDTree

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("cars", ROOT / "scripts/make-street-cars.py")
cars = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cars)
spec = importlib.util.spec_from_file_location("sources", ROOT / "scripts/fetch-face-sources.py")
sources = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sources)

MODEL = ROOT / "assets" / "kit" / "torso.glb"
SOURCE = ROOT / "assets-src" / "makehuman"
FACES = ("face1", "Veteran head")
ARKIT = sources.ARKIT
ARRAY_BUFFER = 34962
# Each face's eyeball nodes (give-veteran-eyeballs.py, give-face1-eyeballs.py).
EYES = {"face1": "face1 eye", "Veteran head": "Veteran eye"}
EYE_RADIUS = 0.012
LID_CLEARANCE = 0.0009
LID_FOLLOW = 0.0027

# Landmarks, (x, y) seen from the front, in the scan's head frame (metres,
# facing -Z). Each is snapped onto the surface in front. Mirrored ones have
# x > 0 here and are repeated at -x. The MakeHuman points are in its frame
# after turning it to face -Z and scaling it to metres.
LANDMARKS = {
    #                      MakeHuman            scan
    "inner canthus": ((0.0170, 0.6495), (0.0182, 0.6475)),
    "outer canthus": ((0.0452, 0.6500), (0.0457, 0.6490)),
    "upper lid": ((0.0310, 0.6558), (0.0330, 0.6550)),
    "lower lid": ((0.0310, 0.6458), (0.0320, 0.6438)),
    "brow": ((0.0310, 0.6680), (0.0320, 0.6660)),
    "alar": ((0.0185, 0.6060), (0.0175, 0.6170)),
    "mouth corner": ((0.0272, 0.5835), (0.0240, 0.5888)),
    "cheek": ((0.0450, 0.6150), (0.0450, 0.6200)),
    "nose tip": ((0.0, 0.6145), (0.0, 0.6235)),
    "subnasale": ((0.0, 0.6010), (0.0, 0.6110)),
    "upper vermilion": ((0.0, 0.5895), (0.0, 0.5975)),
    "upper stomion": ((0.0, 0.5840), (0.0, 0.5910)),
    "lower stomion": ((0.0, 0.5812), (0.0, 0.5900)),
    "lower vermilion": ((0.0, 0.5705), (0.0, 0.5820)),
    "chin": ((0.0, 0.5500), (0.0, 0.5580)),
}
# The lip contact (stomion) and lid lines of each head, for the side rule:
# centre height, corner half-width and corner height.
MOUTH = {"mh": (0.5826, 0.0272, 0.5835), "scan": (0.5905, 0.0240, 0.5888)}
LIDS = {
    "mh": ((0.0170, 0.6495), (0.0452, 0.6500), 0.6508),
    "scan": ((0.0182, 0.6475), (0.0457, 0.6490), 0.6494),
}


# Shapes built as the mirror of a partner.
PAIRS = [(n, n[: -len("Left")] + "Right") for n in ARKIT if n.endswith("Left")]


def smooth(x):
    t = np.clip(x, 0.0, 1.0)
    return t * t * (3 - 2 * t)


def load_makehuman():
    """The HM08 body in the scan's frame (facing -Z, metres, not yet fitted),
    its triangles and the 52 targets as dense offsets in the same frame."""
    v, quads = [], []
    group = None
    for line in (SOURCE / "base.obj").read_text().splitlines():
        if line.startswith("v "):
            v.append([float(x) for x in line.split()[1:4]])
        elif line.startswith("g "):
            group = line.split()[1]
        elif line.startswith("f ") and group == "body":
            quads.append([int(t.split("/")[0]) - 1 for t in line.split()[1:]])
    turn = np.array([-0.1, 0.1, -0.1])
    # Its eyes roughly onto the scan's, where LANDMARKS were picked.
    v = np.array(v) * turn + [0.0, -0.0783, 0.011]
    quads = np.array(quads)
    tris = np.concatenate([quads[:, [0, 1, 2]], quads[:, [0, 2, 3]]])
    targets = {}
    for name in ARKIT:
        d = np.zeros_like(v)
        rows = np.loadtxt(SOURCE / "faceunits01" / f"{name}.target", comments="#", ndmin=2)
        d[rows[:, 0].astype(int)] = rows[:, 1:] * turn
        targets[name] = d
    return v, tris, symmetrise(v, targets)


def symmetrise(v, targets):
    """Average each left/right pair with the mirror of its partner, and make
    the unpaired shapes symmetric, over the mirrored vertex map."""
    mirror = cKDTree(v).query(v * [-1, 1, 1])[1]
    flip = np.array([-1.0, 1.0, 1.0])
    out = dict(targets)
    for name in ARKIT:
        if name.endswith("Left"):
            other = name[: -len("Left")] + "Right"
            left = 0.5 * (targets[name] + targets[other][mirror] * flip)
            out[name] = left
            out[other] = left[mirror] * flip
        elif not name.endswith("Right"):
            # Sideways shapes (jawLeft, mouthLeft) are their own business.
            if name in ("jawForward", "jawOpen", "mouthClose", "mouthFunnel", "mouthPucker",
                        "mouthRollLower", "mouthRollUpper", "mouthShrugLower", "mouthShrugUpper",
                        "browInnerUp", "cheekPuff", "tongueOut"):
                out[name] = 0.5 * (targets[name] + targets[name][mirror] * flip)
    # jawLeft/jawRight and mouthLeft/mouthRight mirror each other.
    for a, b in (("jawLeft", "jawRight"), ("mouthLeft", "mouthRight")):
        left = 0.5 * (targets[a] + targets[b][mirror] * flip)
        out[a], out[b] = left, left[mirror] * flip
    return out


def closest_on_triangles(points, v, tris, allowed=None, k=24):
    """The closest point on a triangle mesh to each point: triangle index and
    barycentric coordinates. `allowed[i]` masks the triangles point i may use."""
    centres = v[tris].mean(1)
    tree = cKDTree(centres)
    _, cand = tree.query(points, k=k)
    best_d = np.full(len(points), np.inf)
    best_t = np.zeros(len(points), int)
    best_b = np.zeros((len(points), 3))
    for j in range(k):
        t = cand[:, j]
        b, q = point_triangle(points, v[tris[t, 0]], v[tris[t, 1]], v[tris[t, 2]])
        d = np.linalg.norm(points - q, axis=1)
        if allowed is not None:
            d = np.where(allowed(np.arange(len(points)), t), d, np.inf)
        better = d < best_d
        best_d[better], best_t[better], best_b[better] = d[better], t[better], b[better]
    return best_t, best_b, best_d


def point_triangle(p, a, b, c):
    """Barycentric coordinates and point of the closest point on triangles
    abc to p (Ericson, Real-Time Collision Detection 5.1.5), vectorised."""
    ab, ac, ap = b - a, c - a, p - a
    d1, d2 = (ab * ap).sum(1), (ac * ap).sum(1)
    bp = p - b
    d3, d4 = (ab * bp).sum(1), (ac * bp).sum(1)
    cp = p - c
    d5, d6 = (ab * cp).sum(1), (ac * cp).sum(1)
    vc = d1 * d4 - d3 * d2
    vb = d5 * d2 - d1 * d6
    va = d3 * d6 - d5 * d4
    with np.errstate(divide="ignore", invalid="ignore"):
        den = 1.0 / (va + vb + vc)
        bary = np.stack([1 - (vb + vc) * den, vb * den, vc * den], 1)
        # Edge and vertex regions.
        regions = [
            ((d1 <= 0) & (d2 <= 0), np.stack([np.ones_like(d1), 0 * d1, 0 * d1], 1)),
            ((d3 >= 0) & (d4 <= d3), np.stack([0 * d1, np.ones_like(d1), 0 * d1], 1)),
            ((d6 >= 0) & (d5 <= d6), np.stack([0 * d1, 0 * d1, np.ones_like(d1)], 1)),
        ]
        v1 = d1 / (d1 - d3)
        regions.append(((vc <= 0) & (d1 >= 0) & (d3 <= 0), np.stack([1 - v1, v1, 0 * d1], 1)))
        w2 = d2 / (d2 - d6)
        regions.append(((vb <= 0) & (d2 >= 0) & (d6 <= 0), np.stack([1 - w2, 0 * d1, w2], 1)))
        w3 = (d4 - d3) / ((d4 - d3) + (d5 - d6))
        regions.append(((va <= 0) & ((d4 - d3) >= 0) & ((d5 - d6) >= 0), np.stack([0 * d1, 1 - w3, w3], 1)))
    out = bary.copy()
    done = np.zeros(len(p), bool)
    for mask, value in regions:
        m = mask & ~done
        out[m] = value[m]
        done |= m
    out = np.nan_to_num(out, nan=1 / 3)
    q = out[:, :1] * a + out[:, 1:2] * b + out[:, 2:] * c
    return out, q


def front_point(v, tris, xy, near=None):
    """Where a ray from in front (-Z) at `xy` first meets the surface."""
    a, b, c = v[tris[:, 0]], v[tris[:, 1]], v[tris[:, 2]]
    o = np.array([xy[0], xy[1], -1.0])
    d = np.array([0.0, 0.0, 1.0])
    e1, e2 = b - a, c - a
    h = np.cross(d, e2)
    det = (e1 * h).sum(1)
    with np.errstate(divide="ignore", invalid="ignore"):
        f = 1.0 / det
        s = o - a
        u = f * (s * h).sum(1)
        q = np.cross(s, e1)
        w = f * (q @ d)
        t = f * (e2 * q).sum(1)
    hit = (np.abs(det) > 1e-14) & (u >= 0) & (w >= 0) & (u + w <= 1) & (t > 0)
    if near is not None:
        hit &= np.abs(o[2] + t - near) < 0.03
    t = np.where(hit, t, np.inf)
    assert np.isfinite(t.min()), f"no surface in front at {xy}"
    return o + d * t.min()


def landmarks(v, tris, which):
    out = []
    for name, pair in LANDMARKS.items():
        x, y = pair[which]
        for s in ((1, -1) if x else (1,)):
            out.append(front_point(v, tris, (x * s, y)))
    return np.array(out)


def similarity(src, dst):
    """Umeyama: scale, rotation and translation taking src onto dst."""
    ms, md = src.mean(0), dst.mean(0)
    a, b = src - ms, dst - md
    u, s, vt = np.linalg.svd(b.T @ a / len(src))
    e = np.eye(3)
    e[2, 2] = np.sign(np.linalg.det(u @ vt))
    r = u @ e @ vt
    scale = (s * np.diag(e)).sum() / (a**2).sum(axis=1).mean()
    return lambda p: scale * p @ r.T + (md - scale * r @ ms), scale


def vertex_normals(v, tris):
    f = np.cross(v[tris[:, 1]] - v[tris[:, 0]], v[tris[:, 2]] - v[tris[:, 0]])
    n = np.zeros_like(v)
    for k in range(3):
        np.add.at(n, tris[:, k], f)
    return n / (np.linalg.norm(n, axis=1, keepdims=True) + 1e-12)


def sides(p, kind):
    """+1 above the lip contact, -1 below, near the mouth; +2 over and -2
    under the lid line, near an eye; 0 elsewhere."""
    label = np.zeros(len(p), int)
    x, y, z = p.T
    centre, half, corner = MOUTH[kind]
    line = centre + (corner - centre) * (x / half) ** 2
    # Only between the corners: beyond them the skin is whole.
    mouth = (np.abs(x) < half - 0.001) & (np.abs(y - line) < 0.016) & (z < -0.11)
    label[mouth] = np.where(y[mouth] > line[mouth], 1, -1)
    (ix, iy), (ox, oy), mid = LIDS[kind]
    for s in (1, -1):
        u = (x * s - ix) / (ox - ix)
        base = iy + (oy - iy) * u
        lid = base + (mid - 0.5 * (iy + oy)) * 4 * u * (1 - u)
        eye = (u > -0.15) & (u < 1.15) & (np.abs(y - lid) < 0.012) & (z < -0.10)
        label[eye] = np.where(y[eye] > lid[eye], 2, -2)
    return label


def fit(mh, mh_tris, scan, scan_tris):
    """A warp laying the MakeHuman head onto the scan."""
    src = landmarks(mh, mh_tris, 0)
    dst = landmarks(scan, scan_tris, 1)
    rigid, scale = similarity(src, dst)
    src = rigid(src)
    moved = rigid(mh)
    # Face samples for the closest-point pairs: the front of the face, from
    # the brows to under the chin, facing forward (not into the sockets).
    normals = vertex_normals(moved, mh_tris)
    used = np.unique(mh_tris)
    face = used[(moved[used, 1] > 0.53) & (moved[used, 1] < 0.685) & (moved[used, 2] < -0.08)
                & (np.abs(moved[used, 0]) < 0.065) & (normals[used, 2] < -0.35)]
    rng = np.random.default_rng(7)
    picks = farthest(moved[face], 40, rng)
    samples = face[picks]
    warp = RBFInterpolator(src, dst - src, kernel="thin_plate_spline", smoothing=1e-6)
    scan_normals = vertex_normals(scan, scan_tris)
    for round_ in range(6):
        at = moved[samples] + warp(moved[samples])
        t, b, dist = closest_on_triangles(at, scan, scan_tris)
        hit = (b[:, :, None] * scan[scan_tris[t]]).sum(1)
        n = (b[:, :, None] * scan_normals[scan_tris[t]]).sum(1)
        ok = dist < 0.012
        ctrl_src = np.concatenate([src, moved[samples][ok]])
        ctrl_dst = np.concatenate([dst, hit[ok]])
        warp = RBFInterpolator(ctrl_src, ctrl_dst - ctrl_src, kernel="thin_plate_spline",
                               smoothing=1e-5 * 0.5**round_)
    err = np.linalg.norm(moved[samples] + warp(moved[samples]) - hit, axis=1)
    print(f"  fit: scale {scale * 10:.3f}, {len(ctrl_src)} control points, "
          f"surface gap median {np.median(err) * 1000:.2f} mm, max {err.max() * 1000:.2f} mm")
    return rigid, warp


def farthest(p, n, rng):
    chosen = [int(rng.integers(len(p)))]
    d = np.linalg.norm(p - p[chosen[0]], axis=1)
    for _ in range(n - 1):
        chosen.append(int(d.argmax()))
        d = np.minimum(d, np.linalg.norm(p - p[chosen[-1]], axis=1))
    return np.array(chosen)


def jacobians(f, p, h=1e-4):
    """The local Jacobian of p -> f(p) at each point."""
    out = np.zeros((len(p), 3, 3))
    for k in range(3):
        e = np.zeros(3)
        e[k] = h
        out[:, :, k] = (f(p + e) - f(p - e)) / (2 * h)
    return out


def welded_edges(v, tris):
    _, weld = np.unique(np.round(v / 2e-5), axis=0, return_inverse=True)
    weld = weld.ravel()
    e = np.concatenate([tris[:, [0, 1]], tris[:, [1, 2]], tris[:, [2, 0]]])
    return weld, np.unique(np.sort(weld[e], 1), axis=0)


def transfer(scan, scan_tris, mh, mh_tris, targets):
    """The 52 ARKit offsets on the scan's vertices."""
    rigid, warp = fit(mh, mh_tris, scan, scan_tris)
    head = np.unique(mh_tris[(rigid(mh)[mh_tris][:, :, 1] > 0.44).all(1)])
    keep = np.isin(mh_tris, head).all(1)
    tris = mh_tris[keep]
    place = lambda p: rigid(p) + warp(rigid(p))
    laid = mh.copy()
    laid[head] = place(mh[head])
    # Side rule: labels from each head's own lines.
    # (MakeHuman's lines are in its own frame, before the fit.)
    mh_side = sides(mh[tris].mean(1), "mh")
    scan_side = lips_by_sheet(scan, scan_tris, sides(scan, "scan"))
    # Never bind to surface facing another way, such as the inside of
    # MakeHuman's lips and sockets.
    scan_normals = vertex_normals(scan, scan_tris)
    f = np.cross(laid[tris[:, 1]] - laid[tris[:, 0]], laid[tris[:, 2]] - laid[tris[:, 0]])
    mh_normals = f / (np.linalg.norm(f, axis=1, keepdims=True) + 1e-12)
    allowed = lambda i, t: ((scan_side[i] == 0) | (mh_side[t] == scan_side[i])) & (
        (scan_normals[i] * mh_normals[t]).sum(1) > 0.2)
    t, bary, dist = closest_on_triangles(scan, laid, tris, allowed)
    print(f"  binding: median {np.median(dist) * 1000:.2f} mm, 95% {np.percentile(dist, 95) * 1000:.2f} mm")
    jac = np.zeros((len(mh), 3, 3))
    jac[head] = jacobians(place, mh[head])
    weld, edges = welded_edges(scan, scan_tris)
    # Ease out to nothing at the neck seam: the scan's open edge.
    e = np.concatenate([scan_tris[:, [0, 1]], scan_tris[:, [1, 2]], scan_tris[:, [2, 0]]])
    we = np.sort(weld[e], 1)
    uniq, count = np.unique(we, axis=0, return_counts=True)
    seam = np.unique(uniq[count == 1])
    rim = scan[np.isin(weld, seam)]
    neck = smooth((cKDTree(rim).query(scan)[0] - 0.004) / 0.03)
    fade = neck.copy()
    # Far from the face (behind the ears, the crown) nothing moves either;
    # the binding there is to whatever MakeHuman surface is nearest.
    fade *= smooth((0.02 - dist) / 0.01)
    out = {}
    for name in ARKIT:
        d = np.einsum("nij,nj->ni", jac, targets[name])
        d = np.einsum("nk,nki->ni", bary, d[tris[t]])
        d *= fade[:, None]
        out[name] = relax(d, weld, edges, scan_side, rounds=4)
    # The scan is not quite symmetric, so each Right shape is its Left
    # partner mirrored across the face rather than transferred separately.
    flip = np.array([-1.0, 1.0, 1.0])
    mirrored = scan * flip
    allowed = lambda i, t: (scan_side[scan_tris[t, 0]] == scan_side[i]) & (
        (scan_normals[i] * flip * scan_tri_normals[t]).sum(1) > 0.2)
    f = np.cross(scan[scan_tris[:, 1]] - scan[scan_tris[:, 0]], scan[scan_tris[:, 2]] - scan[scan_tris[:, 0]])
    scan_tri_normals = f / (np.linalg.norm(f, axis=1, keepdims=True) + 1e-12)
    mt, mb, _ = closest_on_triangles(mirrored, scan, scan_tris, allowed)
    for left, right in PAIRS:
        out[right] = np.einsum("nk,nki->ni", mb, out[left][scan_tris[mt]]) * flip
    # Smoothing and mirroring must not reach the seam again. (Skin bound
    # too far away, like the folds at the mouth corners, keeps what the
    # smoothing gave it.)
    for name in out:
        out[name] *= np.where(neck > 1e-3, 1.0, 0.0)[:, None]
    return out


def lips_by_sheet(scan, tris, side):
    """Upper or lower lip by which sheet a vertex belongs to, rather than by
    its height. The scan's lips are two sheets that touch along the mouth
    and join only near its corners; behind the contact each curls back
    into the mouth, so height alone puts some of one lip's inside on the
    other lip.
    Each sheet is flooded from a point on the front of its lip, out to as
    near the corners as they stay apart; beyond that height decides."""
    weld, edges = welded_edges(scan, tris)
    n = weld.max() + 1
    at = np.zeros((n, 3))
    at[weld] = scan
    seeds = [np.argmin(np.linalg.norm(at - p, axis=1)) for p in ([0, 0.5945, -0.145], [0, 0.586, -0.143])]
    centre, half, corner = MOUTH["scan"]
    line = centre + (corner - centre) * (at[:, 0] / half) ** 2
    for reach in np.arange(half, 0.010, -0.0005):
        inside = (np.abs(at[:, 0]) < reach) & (np.abs(at[:, 1] - line) < 0.016) & (at[:, 2] < -0.11)
        e = edges[inside[edges].all(1)]
        label = np.zeros(n, int)
        for seed, value in zip(seeds, (1, -1)):
            if label[seed]:
                break
            label[seed] = value
            front = np.array([seed])
            while len(front):
                nxt = np.concatenate([e[np.isin(e[:, 0], front), 1], e[np.isin(e[:, 1], front), 0]])
                nxt = np.unique(nxt[label[nxt] == 0])
                label[nxt] = value
                front = nxt
        # Apart: the upper lip's flood did not reach the lower lip's seed.
        if label[seeds[1]] == -1:
            break
    out = side.copy()
    joined = label[weld] != 0
    out[joined] = label[weld][joined]
    print(f"  lips apart to |x| {reach * 1000:.1f} mm: {int((label == 1).sum())} upper, {int((label == -1).sum())} lower")
    return out


def relax(d, weld, edges, side, rounds):
    """Average the offsets with their neighbours a little, never across the
    lip contact or a lid line, and keep copies on UV seams together."""
    n = weld.max() + 1
    field = np.zeros((n, 3))
    count = np.zeros(n)
    np.add.at(field, weld, d)
    np.add.at(count, weld, 1)
    field /= np.maximum(count, 1)[:, None]
    label = np.zeros(n, int)
    label[weld] = side
    # Only the lip contact and lid lines part: no edge from above to below.
    a, b = label[edges[:, 0]], label[edges[:, 1]]
    e = edges[(a * b >= 0) | (np.abs(a) != np.abs(b))]
    deg = np.zeros(n)
    np.add.at(deg, e.ravel(), 1)
    for _ in range(rounds):
        total = np.zeros_like(field)
        np.add.at(total, e[:, 0], field[e[:, 1]])
        np.add.at(total, e[:, 1], field[e[:, 0]])
        mean = total / np.maximum(deg, 1)[:, None]
        field = np.where(deg[:, None] > 0, 0.5 * field + 0.5 * mean, field)
    return field[weld]


def follow_the_gaze(shapes):
    """Rocketbox's lids move 2.4 to 3.0 mm with vertical gaze (plan, Phase
    0); MakeHuman's upper lid drops up to 4 mm looking down. Scale the
    vertical looks to the middle of that range."""
    for name, d in shapes.items():
        if name.startswith(("eyeLookUp", "eyeLookDown")):
            most = np.linalg.norm(d, axis=1).max()
            d *= min(1.0, LID_FOLLOW / max(most, 1e-9))


def keep_off_the_eyes(scan, shapes, centres):
    """Lid skin that rests outside an eyeball stays outside it."""
    for name, d in shapes.items():
        after = scan + d
        for c in centres:
            r0 = np.linalg.norm(scan - c, axis=1)
            r1 = np.linalg.norm(after - c, axis=1)
            limit = np.minimum(r0, EYE_RADIUS + LID_CLEARANCE)
            lid = (r0 > EYE_RADIUS + 1e-4) & (r1 < limit) & (scan[:, 2] < c[2])
            after[lid] = c + (after[lid] - c) * (limit[lid] / r1[lid])[:, None]
        shapes[name] = after - scan


def split_blink(scan, blink):
    """The hand-fitted blink, one eye at a time (ARKit's Left is the
    subject's left, -X in the head frame)."""
    left = smooth((0.004 - scan[:, 0]) / 0.008)
    return blink * left[:, None], blink * (1 - left)[:, None]


def normals_delta(v, tris, d, normals):
    """Per-vertex normal offsets for a shape, shared across UV seams."""
    weld, _ = welded_edges(v, tris)
    moved = vertex_normals(v + d, tris)
    rest = vertex_normals(v, tris)
    n = weld.max() + 1
    acc = np.zeros((n, 3))
    np.add.at(acc, weld, moved - rest)
    count = np.zeros(n)
    np.add.at(count, weld, 1)
    out = (acc / np.maximum(count, 1)[:, None])[weld]
    out[np.linalg.norm(d, axis=1) < 1e-7] = 0.0
    return out


def main():
    glb = cars.Glb(MODEL)
    doc = glb.doc
    mh, mh_tris, targets = load_makehuman()
    for name in FACES:
        node = next(n for n in doc["nodes"] if n.get("name") == name)
        mesh = doc["meshes"][node["mesh"]]
        (prim,) = mesh["primitives"]
        names = mesh.get("extras", {}).get("targetNames", [])
        keep = [(n, t) for n, t in zip(names, prim.get("targets", [])) if n not in ARKIT]
        scan = glb.view(prim["attributes"]["POSITION"]).astype(np.float64)
        scan_tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
        print(f"{name}: {len(scan)} vertices, keeping {[n for n, _ in keep]}")
        shapes = transfer(scan, scan_tris, mh, mh_tris, targets)
        blink = dict(keep).get("blink")
        if blink is not None:
            shapes["eyeBlinkLeft"], shapes["eyeBlinkRight"] = split_blink(
                scan, glb.view(blink["POSITION"]).astype(np.float64))
        follow_the_gaze(shapes)
        centres = [np.array(n["translation"]) for n in doc["nodes"]
                   if n.get("name") in (f"{EYES[name]} L", f"{EYES[name]} R")]
        keep_off_the_eyes(scan, shapes, centres)
        new = []
        for arkit in ARKIT:
            d = shapes[arkit].astype(np.float32)
            new.append({"POSITION": append_sparse(glb, d)})
            moved = np.linalg.norm(d, axis=1)
            print(f"  {arkit}: {int((moved > 1e-4).sum())} verts, max {moved.max() * 1000:.1f} mm")
        prim["targets"] = [t for _, t in keep] + new
        mesh["extras"] = {**mesh.get("extras", {}), "targetNames": [n for n, _ in keep] + list(ARKIT)}
        mesh["weights"] = [0.0] * len(prim["targets"])
    compact(glb)
    glb.save(MODEL)


def append_sparse(glb, d):
    """A morph target as a sparse accessor: only the vertices it moves
    (by more than a hundredth of a millimetre) are stored."""
    d = np.where(np.abs(d) < 1e-5, 0, d).astype(np.float32)
    moved = np.flatnonzero(np.abs(d).max(1) > 0).astype(np.uint32)
    if not len(moved):
        moved = np.array([0], np.uint32)
    acc = {"componentType": cars.FLOAT, "count": len(d), "type": "VEC3",
           "min": d.min(0).tolist(), "max": d.max(0).tolist(), "sparse": {"count": len(moved)}}
    for key, array in (("indices", moved), ("values", d[moved])):
        while len(glb.bin) % 4:
            glb.bin.append(0)
        raw = np.ascontiguousarray(array).tobytes()
        glb.doc["bufferViews"].append({"buffer": 0, "byteOffset": len(glb.bin), "byteLength": len(raw)})
        glb.bin += raw
        acc["sparse"][key] = {"bufferView": len(glb.doc["bufferViews"]) - 1}
    acc["sparse"]["indices"]["componentType"] = cars.U32
    glb.doc["accessors"].append(acc)
    return len(glb.doc["accessors"]) - 1


def compact(glb):
    """Drop accessors and buffer views nothing refers to any more, and
    repack the binary chunk, so a rerun does not grow the file."""
    doc = glb.doc
    used = set()

    def walk(x):
        if isinstance(x, dict):
            for k, val in x.items():
                if k in ("POSITION", "NORMAL", "TANGENT", "indices", "inverseBindMatrices", "input", "output") or \
                        k.startswith(("TEXCOORD_", "COLOR_", "JOINTS_", "WEIGHTS_")):
                    if isinstance(val, int):
                        used.add(val)
                walk(val)
        elif isinstance(x, list):
            for val in x:
                walk(val)

    walk(doc.get("meshes", []))
    walk(doc.get("skins", []))
    walk(doc.get("animations", []))
    accessors = sorted(used)
    remap = {old: new for new, old in enumerate(accessors)}

    def rewrite(x):
        if isinstance(x, dict):
            for k, val in list(x.items()):
                if (k in ("POSITION", "NORMAL", "TANGENT", "indices", "inverseBindMatrices", "input", "output") or
                        k.startswith(("TEXCOORD_", "COLOR_", "JOINTS_", "WEIGHTS_"))) and isinstance(val, int):
                    x[k] = remap[val]
                else:
                    rewrite(val)
        elif isinstance(x, list):
            for val in x:
                rewrite(val)

    for key in ("meshes", "skins", "animations"):
        rewrite(doc.get(key, []))
    doc["accessors"] = [doc["accessors"][i] for i in accessors]
    sparse = [a["sparse"][k] for a in doc["accessors"] if "sparse" in a for k in ("indices", "values")]
    views = sorted({a["bufferView"] for a in doc["accessors"] if "bufferView" in a}
                   | {s["bufferView"] for s in sparse}
                   | {im["bufferView"] for im in doc.get("images", []) if "bufferView" in im})
    vmap = {old: new for new, old in enumerate(views)}
    packed = bytearray()
    new_views = []
    for old in views:
        view = dict(doc["bufferViews"][old])
        start = view.get("byteOffset", 0)
        data = bytes(glb.bin[start: start + view["byteLength"]])
        while len(packed) % 4:
            packed.append(0)
        view["byteOffset"] = len(packed)
        packed += data
        new_views.append(view)
    doc["bufferViews"] = new_views
    for a in doc["accessors"] + sparse:
        if "bufferView" in a:
            a["bufferView"] = vmap[a["bufferView"]]
    for im in doc.get("images", []):
        if "bufferView" in im:
            im["bufferView"] = vmap[im["bufferView"]]
    glb.bin = packed


if __name__ == "__main__":
    main()
