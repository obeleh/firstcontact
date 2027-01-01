#!/usr/bin/env python3
"""Close both faces' blinks over the eyeballs and shade the shut lids.

`eyeBlinkLeft` and `eyeBlinkRight` (scripts/add-arkit-shapes.py, the two
halves of the hand-fitted `blink`) carried positions only. A shut lid kept
the normals it has open, where the upper lid's skin faces down into the
socket, so in the game the closed lid shaded in dark patches along the seam:
an uneven dark gap and pupil-like specks. And at the veteran's left outer
corner the shut lid sat 1-2 mm inside his eyeball, whose white showed
through: the upper margin stopped 0.5-1 mm short of the lower one there.

Each blink half now:
- keeps every bit of lid skin (skin that rests outside the eyeball) at least
  CLEARANCE outside the ball when shut, over the cornea's bulge within
  CORNEA of straight ahead and the white elsewhere, pushed straight out from
  the eye's centre;
- brings the upper lid down wherever a ray from the front, level or 11
  degrees up or down, still reaches the eyeball between the shut margins:
  by the slit's height and MEET more at the margin, fading out over REACH up
  the lid and 1 mm either side;
- gets the normal offsets of its shape, so the shut lid shades as the
  smooth surface it is.

    uv run -q --no-project --with numpy --with scipy python scripts/close-blink-lids.py

Rewrites assets/kit/torso.glb. Run it after scripts/add-arkit-shapes.py. A
model already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location(
    "arkit", ROOT / "scripts/add-arkit-shapes.py"
)
arkit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(arkit)
spec = importlib.util.spec_from_file_location("teeth", ROOT / "scripts/shape-teeth.py")
teeth = importlib.util.module_from_spec(spec)
spec.loader.exec_module(teeth)

MODEL = ROOT / "assets" / "kit" / "torso.glb"
FACES = {"face1": "face1 eye", "Veteran head": "Veteran eye"}
BLINKS = ("eyeBlinkLeft", "eyeBlinkRight")
MARK = "closedBlinkLids"
# Metres: how far outside the eyeball a shut lid stays.
CLEARANCE = 0.0003
# Radians either side of straight ahead that the cornea bulges over.
CORNEA = np.radians(40)
# How far past the lower margin the upper one comes, and how far up the lid
# the move reaches, metres.
MEET = 0.0003
REACH = 0.003
# Rays from the front onto each eye: across and up (metres) and their tilts.
ACROSS = np.arange(-0.013, 0.0131, 0.0005)
UP = np.arange(-0.008, 0.004, 0.0001)
TILTS = (0.0, -0.2, 0.2)


def first_hit(origins, direction, tris):
    """Distance along `direction` to the nearest of `tris` per origin."""
    v0 = tris[:, 0]
    e1, e2 = tris[:, 1] - v0, tris[:, 2] - v0
    p = np.cross(direction, e2)
    det = (e1 * p).sum(1)
    ok = np.abs(det) > 1e-14
    inv = np.where(ok, 1 / np.where(ok, det, 1), 0)
    out = np.full(len(origins), np.inf)
    for i in range(0, len(origins), 256):
        t0 = origins[i : i + 256, None, :] - v0[None]
        u = (t0 * p[None]).sum(2) * inv
        q = np.cross(t0, e1[None])
        v = (q * direction).sum(2) * inv
        t = (q * e2[None]).sum(2) * inv
        hit = ok & (u >= 0) & (v >= 0) & (u + v <= 1) & (t > 0)
        out[i : i + 256] = np.where(hit, t, np.inf).min(1)
    return out


def slits(shut, tris, centre, eye):
    """Where the eyeball shows between the shut margins: per column across
    the eye (head frame x), the slit's lowest and highest y."""
    near = np.linalg.norm(shut[tris].mean(1) - centre, axis=1) < 0.03
    skin = shut[tris[near]]
    xs, ys = np.meshgrid(ACROSS, UP)
    found = {}
    for tilt in TILTS:
        direction = np.array([0.0, tilt, 1.0]) / np.hypot(tilt, 1.0)
        origins = (
            np.stack([xs.ravel(), ys.ravel(), np.full(xs.size, -0.05)], 1) + centre
        )
        seen = (
            first_hit(origins, direction, eye)
            < first_hit(origins, direction, skin) - 1e-6
        )
        for x, y in origins[seen, :2]:
            lo, hi = found.get(round(x, 5), (y, y))
            found[round(x, 5)] = (min(lo, y), max(hi, y))
    return found


def meet(rest, shut, d, found):
    """Bring the upper lid down over each slit."""
    upper = d[:, 1] < -0.001
    move = np.zeros(len(rest))
    for x, (lo, hi) in found.items():
        column = upper & (np.abs(shut[:, 0] - x) < 0.001)
        above = shut[:, 1] - hi
        fade = np.clip(1 - above / REACH, 0, 1) * (above > -0.002)
        across = np.clip(1 - np.abs(shut[:, 0] - x) / 0.001, 0, 1)
        move = np.maximum(move, column * (hi - lo + 0.0001 + MEET) * fade * across)
    shut[:, 1] -= move
    return int((move > 0).sum())


def ball(glb, node):
    """An eyeball's centre (head frame), white and cornea radii, and its
    triangles about the centre."""
    centre = np.array(node["translation"])
    points, tris = [], []
    for p in glb.doc["meshes"][node["mesh"]]["primitives"]:
        v = glb.view(p["attributes"]["POSITION"]).astype(np.float64)
        tris.append(glb.view(p["indices"]).reshape(-1, 3) + sum(map(len, points)))
        points.append(v)
    points = np.concatenate(points)
    r = np.linalg.norm(points, axis=1)
    return centre, r.min(), r.max(), points[np.concatenate(tris)]


def main():
    glb = arkit.cars.Glb(MODEL)
    nodes = {n.get("name"): n for n in glb.doc["nodes"]}
    done = []
    for face, eyes in FACES.items():
        node = nodes[face]
        mesh = glb.doc["meshes"][node["mesh"]]
        if mesh.get("extras", {}).get(MARK):
            continue
        (prim,) = mesh["primitives"]
        names = mesh["extras"]["targetNames"]
        rest = glb.view(prim["attributes"]["POSITION"]).astype(np.float64)
        normals = glb.view(prim["attributes"]["NORMAL"]).astype(np.float64)
        tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
        offset = np.array(node.get("translation", [0.0, 0.0, 0.0]))
        balls = [ball(glb, nodes[f"{eyes} {side}"]) for side in "LR"]
        report = []
        for name in BLINKS:
            target = prim["targets"][names.index(name)]
            d = teeth.sparse(glb, target["POSITION"])
            shut = rest + d
            pushed = met = 0
            for centre, white, cornea, eye in balls:
                centre = centre - offset
                for _ in range(3):
                    found = slits(shut, tris, centre, eye + centre)
                    if not found:
                        break
                    met += meet(rest, shut, shut - rest, found)
                out = shut - centre
                r1 = np.linalg.norm(out, axis=1)
                r0 = np.linalg.norm(rest - centre, axis=1)
                ahead = np.arccos(np.clip(-out[:, 2] / np.maximum(r1, 1e-9), -1, 1))
                limit = np.where(ahead < CORNEA, cornea, white) + CLEARANCE
                lid = (
                    (r0 > white)
                    & (r1 < limit)
                    & (out[:, 2] < 0)
                    & (np.abs(d).max(1) > 0)
                    & (r1 > 0.5 * white)
                )
                shut[lid] = centre + out[lid] * (limit[lid] / r1[lid])[:, None]
                pushed += int(lid.sum())
            d = shut - rest
            n = arkit.normals_delta(rest, tris, d, normals)
            target["POSITION"] = arkit.append_sparse(glb, d)
            target["NORMAL"] = arkit.append_sparse(glb, n)
            report.append(f"{name} {pushed} lid points off the eye, {met} met")
        mesh.setdefault("extras", {})[MARK] = True
        done.append(f"{face}: " + ", ".join(report))
    if not done:
        print(f"{MODEL.name}: blink lids already closed")
        return
    arkit.compact(glb)
    glb.save(MODEL)
    print(f"{MODEL.name}: " + "; ".join(done))


if __name__ == "__main__":
    main()
