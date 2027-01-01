#!/usr/bin/env python3
"""Open the veteran's two eyes the same amount.

Seen from the front at rest, his eyes were open differently. The eye on
the subject's left (`Veteran eye R`, -X) showed about 1 mm more white
under the iris at its centre and up to 3.6 mm more at its outer corner,
where its lower lid sagged away from the ball and the upper lid stood up
to 1.9 mm higher. The game hid that by tipping both eyes 12 degrees down
and by dropping the upper lids a quarter of a blink, so he never looked at
anyone and his other eye, whose blink shape closes faster, drooped.

This fits the subject's left eye's lid margins to the mirror image of his
right eye's, whose margins sit where a relaxed eye's do: the upper lid
covers about 1.7 mm of the iris top, the lower lid meets the iris bottom.
- The margins are measured as the game sees them: the eyeball rasterized
  from the front behind the face, per column every STEP across the eye.
- Each lid vertex turns about the eyeball's centre, and the normals follow
  the turned surface, so the lid stays the
  same height off the ball and wraps it. The turn is full at the margin and
  fades out over REACH into the lid and the cheek, runs from one margin's
  turn to the other's behind the ball between them, and fades past the
  corners over CORNER.
- The measure and the turn repeat PASSES times.
- The eye's shut lids (`eyeBlinkLeft`, and the hand-fitted `blink` it was
  split from) turn about the ball with them, the shut upper lid by the
  lower lid's turn, so it lands on the lower one where it moved to, and
  then close over any slit that still shows the eye, as
  scripts/close-blink-lids.py does.

    uv run -q --no-project --with numpy --with scipy python scripts/level-veteran-eyes.py

Rewrites assets/kit/torso.glb. Run it after scripts/repaint-lid-margins.py.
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


arkit = load("arkit", "scripts/add-arkit-shapes.py")
teeth = load("teeth", "scripts/shape-teeth.py")
close = load("close", "scripts/close-blink-lids.py")

MODEL = ROOT / "assets" / "kit" / "torso.glb"
FACE = "Veteran head"
# The eye whose margins are kept, the eye fitted to them and its blink.
REFERENCE = "Veteran eye L"
FIT = "Veteran eye R"
FIT_BLINK = "eyeBlinkLeft"
MARK = "levelledEyes"
# Metres: raster pixel, column step across the eye, and how far the turn
# reaches past the margins and past the corners.
PIXEL = 1e-4
STEP = 5e-4
REACH = 0.006
CORNER = 0.004
# Metres: the turn fades from full DEPTH in front of the ball's centre to
# nothing DEPTH behind it.
DEPTH = 0.003
# Rounds of averaging each point's turn with its neighbours': about 1.5 mm
# of skin on the scan's 0.6 mm edges.
SPREAD = 10
PASSES = 3
SLIT = 0.0003
# The scan's normal weld tolerance, metres.
WELD = np.float32(0.00002)


def smooth(x):
    t = np.clip(x, 0.0, 1.0)
    return t * t * (3 - 2 * t)


def raster(q, tris, ids, grid, depth, seen):
    x0, y0, nx, ny = grid
    for k, t in zip(ids, tris):
        p = q[t]
        px, py = (p[:, 0] - x0) / PIXEL, (p[:, 1] - y0) / PIXEL
        i0, i1 = int(max(px.min(), 0)), int(min(px.max() + 1, nx))
        j0, j1 = int(max(py.min(), 0)), int(min(py.max() + 1, ny))
        den = (py[1] - py[2]) * (px[0] - px[2]) + (px[2] - px[1]) * (py[0] - py[2])
        if i0 >= i1 or j0 >= j1 or abs(den) < 1e-14:
            continue
        x, y = np.meshgrid(np.arange(i0, i1) + 0.5, np.arange(j0, j1) + 0.5)
        l0 = ((py[1] - py[2]) * (x - px[2]) + (px[2] - px[1]) * (y - py[2])) / den
        l1 = ((py[2] - py[0]) * (x - px[2]) + (px[0] - px[2]) * (y - py[2])) / den
        l2 = 1 - l0 - l1
        z = l0 * p[0, 2] + l1 * p[1, 2] + l2 * p[2, 2]
        d, s = depth[j0:j1, i0:i1], seen[j0:j1, i0:i1]
        w = (l0 >= 0) & (l1 >= 0) & (l2 >= 0) & (z < d)
        d[w], s[w] = z[w], k


def margins(points, tris, centre, ball):
    """Per column across the eye (outward from the nose, metres from the
    ball's centre): the lid margins' heights above the centre where the
    eyeball shows from the front, NaN where it does not."""
    grid = (centre[0] - 0.02, centre[1] - 0.015, int(0.04 / PIXEL), int(0.03 / PIXEL))
    depth = np.full((grid[3], grid[2]), np.inf)
    seen = np.full((grid[3], grid[2]), -1)
    near = np.flatnonzero(np.linalg.norm(points[tris].mean(1) - centre, axis=1) < 0.04)
    raster(points, tris[near], near, grid, depth, seen)
    corners = ball.reshape(-1, 3) + centre
    raster(corners, np.arange(len(corners)).reshape(-1, 3), np.full(len(ball), -2), grid, depth, seen)
    shows = seen == -2
    across = np.arange(-0.013, 0.0131, STEP)
    top, bottom = np.full(len(across), np.nan), np.full(len(across), np.nan)
    for i, u in enumerate(across):
        column = int((u * np.sign(centre[0]) + 0.02) / PIXEL)
        rows = np.flatnonzero(shows[:, column])
        if len(rows):
            top[i] = (rows.max() + 0.5) * PIXEL - 0.015
            bottom[i] = (rows.min() + 0.5) * PIXEL - 0.015
    return across, top, bottom


def filled(across, values):
    """Columns past the corners take the corner's value."""
    ok = ~np.isnan(values)
    return np.interp(across, across[ok], values[ok])


def skin_graph(points, tris):
    """The skin's edges between its welded points: each point's weld group,
    the groups' edges, and their counts."""
    _, groups = np.unique(np.round(points / WELD), axis=0, return_inverse=True)
    groups = groups.ravel()
    ends = groups[np.concatenate([tris[:, [0, 1]], tris[:, [1, 2]], tris[:, [2, 0]]])]
    ends = ends[ends[:, 0] != ends[:, 1]]
    n = groups.max() + 1
    degree = np.bincount(ends.ravel(), minlength=n)
    return groups, ends, np.maximum(degree, 1), np.bincount(groups, minlength=n)


def spread(value, graph):
    """`value` per point, averaged SPREAD times with its neighbours'."""
    groups, ends, degree, size = graph
    n = len(size)
    v = np.bincount(groups, value, minlength=n) / np.maximum(size, 1)
    for _ in range(SPREAD):
        around = np.bincount(ends[:, 0], v[ends[:, 1]], minlength=n) + np.bincount(
            ends[:, 1], v[ends[:, 0]], minlength=n
        )
        v = (v + around / degree) / 2
    return v[groups]


def level(points, shut, tris, ref, fit):
    """One pass: turn the fitted eye's lids onto the mirrored reference
    margins, and the shut lids with them, the upper lid by the lower lid's
    turn so it still lands on it. Returns the largest turn at a margin,
    metres."""
    across, ref_top, ref_bottom = margins(points, tris, *ref)
    return fit_margins(points, shut, tris, fit, across, ref_top, ref_bottom, close=False, gentle=True, gentle_shut=True)


def turn_about_x(q, centre, turn):
    """Turn each point about the +X axis through `centre` by `turn` of arc
    at its distance from the axis: up at the front of the ball."""
    r = q - centre
    rho = np.maximum(np.hypot(r[:, 1], r[:, 2]), 1e-6)
    c, s = np.cos(turn / rho), np.sin(turn / rho)
    q[:, 1] = centre[1] + r[:, 1] * c - r[:, 2] * s
    q[:, 2] = centre[2] + r[:, 2] * c + r[:, 1] * s


def fit_margins(points, shut, tris, fit, across, ref_top, ref_bottom, close=True, gentle=False, gentle_shut=False):
    """One pass: turn an eye's lids onto the wanted margins (per column of
    `across`, NaN past the wanted corners), and its shut lids with them,
    the upper lid by the lower lid's turn so it still lands on it. Past
    the wanted corners the lids close, or with `close` false keep the
    corner's turn, so an eye open further out than the wanted one keeps its
    own outer corner. With `gentle` the open lids' turn eases off at the
    corners, as below, and with `gentle_shut` the shut lids' too. Returns
    the largest turn at a margin, metres."""
    _, top, bottom = margins(points, tris, *fit)
    open_ = ~np.isnan(top)
    if close:
        corner = np.where(np.isnan(ref_top), np.nan, (ref_top + ref_bottom) / 2)
        meet = filled(across, corner)
        # Past the reference's corners its lids meet at the corner's height,
        # SLIT apart so no two lid points land on one another.
        ref_top = np.where(np.isnan(ref_top), meet + SLIT / 2, ref_top)
        ref_bottom = np.where(np.isnan(ref_bottom), meet - SLIT / 2, ref_bottom)
        up = np.where(open_, ref_top - top, 0.0)
        down = np.where(open_, ref_bottom - bottom, 0.0)
    else:
        both = open_ & ~np.isnan(ref_top)
        up = np.where(open_, filled(across, np.where(both, ref_top - top, np.nan)), 0.0)
        down = np.where(open_, filled(across, np.where(both, ref_bottom - bottom, np.nan)), 0.0)
    kernel = np.ones(3) / 3
    up = np.convolve(up, kernel, mode="same")
    down = np.convolve(down, kernel, mode="same")
    # The opening may not close past SLIT, or the points between the
    # margins would cross: where it would, both margins share the turn.
    room = np.maximum(np.where(open_, top - bottom, 0.0) - SLIT, 0.0)
    squeeze = np.maximum(down - up - room, 0.0)
    up, down = up + squeeze / 2, down - squeeze / 2
    top, bottom = filled(across, top), filled(across, bottom)
    inner, outer = across[open_].min(), across[open_].max()

    centre = fit[0]
    rel = points - centre
    u = rel[:, 0] * np.sign(centre[0])
    y = rel[:, 1]
    m_top, m_bottom = np.interp(u, across, top), np.interp(u, across, bottom)
    # Above the upper margin and below the lower one the turn fades out
    # over REACH; between them, behind the ball, it runs from one margin's
    # to the other's, so no two points cross.
    lift_up = np.interp(u, across, up)
    lift_down = np.interp(u, across, down)
    height = np.maximum(m_top - m_bottom, 1e-5)
    between = np.clip((m_top - y) / height, 0.0, 1.0)
    lift = np.where(
        y >= m_top,
        (1 - smooth((y - m_top) / REACH)) * lift_up,
        np.where(
            y <= m_bottom,
            (1 - smooth((m_bottom - y) / REACH)) * lift_down,
            lift_up + (lift_down - lift_up) * between,
        ),
    )
    beyond = np.maximum(np.maximum(inner - u, u - outer), 0.0)
    hard = (1 - smooth(beyond / CORNER)) * (rel[:, 2] < 0) * (np.linalg.norm(rel, axis=1) < 0.02)
    w_top = np.where(y >= m_top, 1 - smooth((y - m_top) / REACH), 1 - between)
    # The shut upper lid follows the lower lid, not its own rest margin.
    shut_lift = lift * hard + (lift_down - lift_up) * w_top * hard * (y > m_bottom)
    if not gentle:
        lift = lift * hard
        for q, turn in ((points, lift), (shut, shut_lift)):
            turn_about_x(q, centre, turn)
        return float(np.abs(np.concatenate([up, down])).max())
    # Gently, the open lids' turn fades out towards the back of the ball
    # over DEPTH either side of its centre, so the skin at the corners,
    # beside the ball, turns no more steeply than the skin beside it. Where
    # the margins meet at a corner, the upper lid's turn and the lower lid's
    # differ across a fraction of a millimetre of skin, and the skin there
    # folded into the opening: the turn spreads over the skin around each
    # point instead.
    behind = smooth((DEPTH - rel[:, 2]) / (2 * DEPTH))
    region = (1 - smooth(beyond / CORNER)) * behind * (np.linalg.norm(rel, axis=1) < 0.02)
    if gentle_shut:
        soft = lift * region + (lift_down - lift_up) * w_top * region * (y > m_bottom)
        climb(shut, centre, soft)
    else:
        # Otherwise the shut lids turn about +X, as they always have, so a
        # seam they already meet in stays crisp.
        turn_about_x(shut, centre, shut_lift)
    climb(points, centre, spread(lift * region, skin_graph(points, tris)))
    return float(np.abs(np.concatenate([up, down])).max())


def climb(q, centre, lift):
    """Each point climbs its own meridian of the ball, up towards the pole
    above the centre, by `lift` of arc at its distance from the centre. At
    the front of the ball that is a turn about +X; beside the ball, at the
    corners, it still lifts the skin by `lift`, where a turn about +X would
    swing it by lift over its small distance from the axis and fold it into
    the opening."""
    r = q - centre
    radius = np.maximum(np.linalg.norm(r, axis=1), 1e-6)
    flat = np.maximum(np.hypot(r[:, 0], r[:, 2]), 1e-9)
    height = np.arctan2(r[:, 1], flat) + lift / radius
    out = radius * np.cos(height) / flat
    q[:, 0] = centre[0] + r[:, 0] * out
    q[:, 1] = centre[1] + radius * np.sin(height)
    q[:, 2] = centre[2] + r[:, 2] * out


def main():
    glb = arkit.cars.Glb(MODEL)
    nodes = {n.get("name"): n for n in glb.doc["nodes"]}
    mesh = glb.doc["meshes"][nodes[FACE]["mesh"]]
    if mesh.get("extras", {}).get(MARK):
        print(f"{MODEL.name}: eyes already levelled")
        return
    (prim,) = mesh["primitives"]
    names = mesh["extras"]["targetNames"]
    rest = glb.view(prim["attributes"]["POSITION"]).astype(np.float64)
    normals = glb.view(prim["attributes"]["NORMAL"]).astype(np.float64)
    tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
    target = prim["targets"][names.index(FIT_BLINK)]
    blink = teeth.sparse(glb, target["POSITION"])
    shut = rest + blink
    eyes = {}
    for name in (REFERENCE, FIT):
        centre, _, _, ball = close.ball(glb, nodes[name])
        eyes[name] = (centre, ball)
    points = rest.copy()
    turns = [level(points, shut, tris, eyes[REFERENCE], eyes[FIT]) for _ in range(PASSES)]
    # Close any slit the moved lids leave in the shut eye.
    centre, ball = eyes[FIT]
    met = 0
    for _ in range(3):
        found = close.slits(shut, tris, centre, ball + centre)
        if not found:
            break
        met += close.meet(points, shut, shut - points, found)
    gap = shut - points - blink
    blink = shut - points
    # The lids' new shading, the same across the scan's UV seams.
    normals = normals + arkit.normals_delta(rest, tris, points - rest, normals)
    normals /= np.linalg.norm(normals, axis=1, keepdims=True)
    # Points the turn brought within the scan's weld tolerance share their
    # normal, as scripts/fit-veteran-expression.py welds them.
    _, groups = np.unique(np.round(points / WELD), axis=0, return_inverse=True)
    groups = groups.ravel()
    summed = np.zeros_like(normals)
    np.add.at(summed, groups, normals)
    average = summed[groups]
    agree = (average * normals).sum(1) > 0.01
    normals[agree] = average[agree] / np.linalg.norm(average[agree], axis=1, keepdims=True)
    # The hand-fitted `blink` the ARKit pair was split from, kept in step.
    legacy = prim["targets"][names.index("blink")]
    legacy["POSITION"] = arkit.append_sparse(glb, teeth.sparse(glb, legacy["POSITION"]) + gap)
    prim["attributes"]["POSITION"] = glb.append(points.astype(np.float32), 34962, "VEC3")
    acc = glb.doc["accessors"][prim["attributes"]["POSITION"]]
    acc["min"] = points.min(0).astype(np.float32).tolist()
    acc["max"] = points.max(0).astype(np.float32).tolist()
    prim["attributes"]["NORMAL"] = glb.append(normals.astype(np.float32), 34962, "VEC3")
    target["POSITION"] = arkit.append_sparse(glb, blink)
    target["NORMAL"] = arkit.append_sparse(
        glb, arkit.normals_delta(points, tris, blink, normals)
    )
    mesh["extras"][MARK] = True
    arkit.compact(glb)
    glb.save(MODEL)
    print(
        f"{MODEL.name}: {FIT} fitted to the mirrored {REFERENCE}; largest margin turn per pass "
        + ", ".join(f"{t * 1000:.2f} mm" for t in turns)
        + f"; {met} shut-lid points met"
    )


if __name__ == "__main__":
    main()
