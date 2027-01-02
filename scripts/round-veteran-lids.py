#!/usr/bin/env python3
"""Round the veteran's lid margins the way a relaxed eye's run.

scripts/level-veteran-eyes.py opened both eyes alike, with the upper lid
covering about 1.7 mm of the iris top and the lower lid at the iris
bottom. Its upper margins peak 2 to 3 mm out from the middle of the eye
towards the temple and drop steeply to the outer corner, and its lower
margins run nearly straight under the iris. A lid that peaks towards the
temple is the flare of a startled or staring eye; a relaxed upper lid
peaks just in from the pupil, towards the nose, and follows the eyeball
down to the outer corner, and the lower lid dips under it in a shallow
curve.

So each eye keeps its inner corner. Its outer corner is where its lids
first come within CORNER of each other, out from the iris: past it, one
eye showed a sliver of eyeball beyond the corner, a pale notch from the
side. That is closed, and the skin past the corner that dipped into the
eyeball stands OUTSIDE off it. Between the corners its upper margin becomes
an arch over the line between the corners that peaks PEAK in from the
middle, at TOP, and falls to each corner as (1 - s^2)^ROUND. Its lower
margin takes the curve of the scan before the lids were sculpted (commit
382121f8, its right eye, smoothed over 2 mm) under that line, scaled so
it meets the iris bottom.

The lids turn about the eyeball as scripts/level-veteran-eyes.py turns
them, so they stay the same height off the ball and wrap it. The shut
lids (`eyeBlinkLeft`, `eyeBlinkRight` and the hand-fitted `blink`) keep
the scan's seam, tucked at the corners and closed over any slit left.

    uv run -q --no-project --with numpy --with scipy python scripts/round-veteran-lids.py

Rewrites assets/kit/torso.glb. Run it after scripts/restore-veteran-lower-face.py.
A model already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, ROOT / path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


level = load("level", "scripts/level-veteran-eyes.py")
bury = load("bury", "scripts/bury-veteran-eye-sheet.py")
arkit, teeth, close = level.arkit, level.teeth, level.close

MODEL = ROOT / "assets" / "kit" / "torso.glb"
FACE = "Veteran head"
# Each eye and the ARKit blink that shuts it.
EYES = (("Veteran eye L", "eyeBlinkRight"), ("Veteran eye R", "eyeBlinkLeft"))
MARK = "roundedLids"
# The scan's lower margins, mm: out from the nose and height above the
# eyeball's centre, smoothed over 2 mm.
SCAN = np.array([
    (-11.5, -2.2), (-11, -3.7), (-10, -4.3), (-9, -4.6), (-8, -5.0), (-7, -5.2),
    (-6, -5.4), (-5, -5.7), (-4, -5.9), (-3, -6.0), (-2, -6.0), (-1, -6.1),
    (0, -5.9), (1, -5.8), (2, -5.6), (3, -5.4), (4, -5.1), (5, -4.7),
    (6, -4.3), (7, -4.0), (8, -3.4), (9, -2.6), (10, -1.9),
]) * 1e-3
# The upper lid's highest point, out from the nose (metres, so 1 mm in
# towards the nose from the pupil), and its height above the centre: it
# covers 2.15 mm of the iris's 5.45 mm radius, as a relaxed lid does. At
# 1.6 mm the white showed round the iris from a few metres and he stared.
PEAK = -0.001
TOP = 0.0033
# How the upper lid falls from its peak to each corner: as
# (1 - s^2)^ROUND, s running from 0 at the peak to 1 at the corner. An
# eyeball's own outline (an ellipse) is 0.5; at 0.65 the lid stands about
# 1.3 mm lower 6.5 mm out towards the temple than at its peak, as a
# relaxed adult's does.
ROUND = 0.65
# The lower lid meets the iris bottom.
BOTTOM = -0.0055
# Metres: where the lids come this close, out towards the temple, is the
# outer corner.
CORNER = 0.0007
PASSES = 3
# Metres: past the outer corner the lid skin stands at least OUTSIDE off
# the eyeball, taken up over TUCK out from the corner.
OUTSIDE = 0.0004
TUCK = 0.0008
BAND = 0.006
# Metres a shape may leave the lifted skin short of it: float32's rounding.
SLACK = 1e-6


def wanted(across, top, bottom, reach=np.inf):
    """The margins an eye is fitted to, per column: between the eye's own
    corners, the upper lid's rounded arch and the scan's lower curve, NaN
    past them. Its outer corner comes no further out than `reach`."""
    open_ = ~np.isnan(top)
    first, last = np.flatnonzero(open_)[[0, -1]]
    # Out towards the temple the lids end where they first meet, and the
    # sliver of eyeball past it is closed.
    shut = np.flatnonzero((across > 0) & open_ & ((top - bottom < CORNER) | (across > reach)))
    if len(shut):
        last = min(last, shut[0])
    ends = across[[first, last]]
    meet = np.array([top[first] + bottom[first], top[last] + bottom[last]]) / 2
    line = np.interp(across, ends, meet)
    inside = (across >= ends[0]) & (across <= ends[1])
    # The upper lid: an arch over the line between the corners.
    reach = np.where(across < PEAK, PEAK - ends[0], ends[1] - PEAK)
    s = np.clip((across - PEAK) / reach, -1.0, 1.0)
    arch = (1 - s * s) ** ROUND
    peak_line = np.interp(PEAK, ends, meet)
    want_top = line + (TOP - peak_line) * arch
    # The lower lid: the scan's curve under the line between its corners,
    # scaled so it meets the iris bottom.
    u, scan = SCAN.T
    scan_line = np.interp(across, u[[0, -1]], scan[[0, -1]])
    below = np.interp(across, u, scan) - scan_line
    middle = np.argmin(np.abs(across))
    want_bottom = line + (BOTTOM - line[middle]) / below[middle] * below
    return np.where(inside, want_top, np.nan), np.where(inside, want_bottom, np.nan), ends[1]


def tuck(points, centre, white, corner):
    """Past the outer corner, lift the skin that dips into the eyeball
    out to OUTSIDE off it, so no eyeball shows beyond the corner from the
    side. `corner` is out from the nose, metres. Returns each point's
    share of the lift."""
    r = points - centre
    u = r[:, 0] * np.sign(centre[0])
    radius = np.linalg.norm(r, axis=1)
    weight = level.smooth((u - corner + TUCK) / TUCK) * (1 - level.smooth((np.abs(r[:, 1]) - BAND) / TUCK))
    lifted = radius + weight * np.maximum(white + OUTSIDE - radius, 0.0)
    points[:] = centre + r * (lifted / np.maximum(radius, 1e-9))[:, None]
    return weight


def clear(glb, prim, names, rest, normals, tris, tucked):
    """Keep the skin lifted past the outer corners off the eyeballs in every
    shape but the blinks: looking in pulled it back into the ball. A point
    resting outside a ball may not end nearer its centre than
    white + OUTSIDE times its share of the lift, or than it rests. Returns
    the shapes it changes."""
    cleared = []
    for name in arkit.ARKIT:
        if name in bury.SHUTTING:
            continue
        target = prim["targets"][names.index(name)]
        delta = teeth.sparse(glb, target["POSITION"])
        after = rest + delta
        moved = np.zeros(len(rest), bool)
        for centre, white, weight in tucked:
            resting = np.linalg.norm(rest - centre, axis=1)
            floor = np.minimum(white + OUTSIDE * weight, resting)
            r = np.linalg.norm(after - centre, axis=1)
            low = (weight > 0) & (resting >= white) & (r < floor - SLACK)
            after[low] = centre + (after[low] - centre) * (floor[low] / r[low])[:, None]
            moved |= low
        if not moved.any():
            continue
        delta = after - rest
        target["POSITION"] = arkit.append_sparse(glb, delta)
        if "NORMAL" in target:
            target["NORMAL"] = arkit.append_sparse(glb, arkit.normals_delta(rest, tris, delta, normals))
        cleared.append(f"{name} {int(moved.sum())}")
    return cleared


def main():
    glb = arkit.cars.Glb(MODEL)
    nodes = {n.get("name"): n for n in glb.doc["nodes"]}
    mesh = glb.doc["meshes"][nodes[FACE]["mesh"]]
    if mesh.get("extras", {}).get(MARK):
        print(f"{MODEL.name}: lids already rounded")
        return
    (prim,) = mesh["primitives"]
    names = mesh["extras"]["targetNames"]
    rest = glb.view(prim["attributes"]["POSITION"]).astype(np.float64)
    normals = glb.view(prim["attributes"]["NORMAL"]).astype(np.float64)
    tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
    blinks = {name: teeth.sparse(glb, prim["targets"][names.index(name)]["POSITION"]) for _, name in EYES}
    blink = sum(blinks.values())
    shut = rest + blink
    points = rest.copy()
    report = []
    tucked = []
    reach = np.inf
    for eye, _ in EYES:
        centre, white, _, ball = close.ball(glb, nodes[eye])
        across, top, bottom = level.margins(points, tris, centre, ball)
        want_top, want_bottom, corner = wanted(across, top, bottom, reach)
        # The fitted eye's lids meet no further out than the reference's:
        # open past it, its upper lid hung in a curtain down to a long
        # slit of eyeball, a dip in its outer third from the side.
        if eye == level.REFERENCE:
            reach = corner
        # The eye scripts/level-veteran-eyes.py fitted turns gently at its
        # corners as it did there: turned about +X, the skin at its outer
        # corner folded into the opening.
        gentle = eye == level.FIT
        turns = [
            level.fit_margins(
                points, tris, (centre, ball), across, want_top, want_bottom, gentle=gentle
            )
            for _ in range(PASSES)
        ]
        tucked.append((centre, white, tuck(points, centre, white, corner)))
        tuck(shut, centre, white, corner)
        met = 0
        for _ in range(3):
            found = close.slits(shut, tris, centre, ball + centre)
            if not found:
                break
            met += close.meet(points, shut, shut - points, found)
        report.append(
            f"{eye} turned " + ", ".join(f"{t * 1000:.2f}" for t in turns) + f" mm, {met} shut points met"
        )
    change = (shut - points) - blink
    # The lids' new shading, the same across the scan's UV seams, as
    # scripts/level-veteran-eyes.py shades them.
    normals = normals + arkit.normals_delta(rest, tris, points - rest, normals)
    normals /= np.linalg.norm(normals, axis=1, keepdims=True)
    _, groups = np.unique(np.round(points / level.WELD), axis=0, return_inverse=True)
    groups = groups.ravel()
    summed = np.zeros_like(normals)
    np.add.at(summed, groups, normals)
    average = summed[groups]
    agree = (average * normals).sum(1) > 0.01
    normals[agree] = average[agree] / np.linalg.norm(average[agree], axis=1, keepdims=True)
    prim["attributes"]["POSITION"] = glb.append(points.astype(np.float32), 34962, "VEC3")
    acc = glb.doc["accessors"][prim["attributes"]["POSITION"]]
    acc["min"] = points.min(0).astype(np.float32).tolist()
    acc["max"] = points.max(0).astype(np.float32).tolist()
    prim["attributes"]["NORMAL"] = glb.append(normals.astype(np.float32), 34962, "VEC3")
    # Each eye's blink takes the change on its own side of the face; the
    # hand-fitted `blink` shuts both.
    for eye, name in EYES:
        side = (points[:, 0] > 0) == (nodes[eye]["translation"][0] > 0)
        delta = blinks[name] + change * side[:, None]
        target = prim["targets"][names.index(name)]
        target["POSITION"] = arkit.append_sparse(glb, delta)
        if "NORMAL" in target:
            target["NORMAL"] = arkit.append_sparse(glb, arkit.normals_delta(points, tris, delta, normals))
    legacy = prim["targets"][names.index("blink")]
    legacy["POSITION"] = arkit.append_sparse(glb, teeth.sparse(glb, legacy["POSITION"]) + change)
    report.append("cleared " + (", ".join(clear(glb, prim, names, points, normals, tris, tucked)) or "none"))
    # The sunk eye openings stay inside the balls in every other shape.
    held = bury.hold(glb, nodes, prim, names, points, normals, tris)
    report.append("held " + (", ".join(held) or "none"))
    mesh["extras"][MARK] = True
    arkit.compact(glb)
    glb.save(MODEL)
    print(f"{MODEL.name}: " + "; ".join(report))


if __name__ == "__main__":
    main()
