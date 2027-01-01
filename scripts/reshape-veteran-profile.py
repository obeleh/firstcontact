#!/usr/bin/env python3
"""Lengthen the veteran's nose and give his lips some fullness.

In profile the veteran's lower face read as jutting. Against the
Rocketbox military heads (midline, cm from the eye centre, forward +):

    landmark        Rocketbox            veteran before
    nose tip        -3.5..-4.0, +5.2..5.4   -2.5, +4.3
    subnasale       -5.0..-6.0, +3.4..4.3   -5.0, +2.0
    lips            -6.5,       +3.5..4.4   -5.5, +2.1
    chin            -10.0..-10.5, +3.3..3.5  -9.5, +1.4

The chin is not forward (scripts/recess-veteran-jaw.py set it back): the
nose is short and high and the lips flat. So the nose tip is drawn 8 mm
down and 6 mm forward (nasion to tip 2.2 cm to about 2.9 cm, as Rocketbox),
fading out before the nasion, the subnasale and the cheeks; and the lips are
pushed forward at the centre, the lower 2.6 mm and the upper 1 mm (it stays
2 mm behind the brow's vertical), less towards the corners, which deepens
the fold between lower lip and chin; that fold is then set back another
1.5 mm at its deepest, so it reads as a hollow, not 4-5 cm of flat face.
The chin is left where it is.

Only rest positions move, and the normals by how the move turns the surface.
Morph targets are deltas and stay as they are, as do the texture and the
mouth interior (which sits behind the lips and only gains room).

    uv run -q --no-project --with numpy --with scipy python scripts/reshape-veteran-profile.py

Rewrites assets/kit/torso.glb. A model already done is left as it is.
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

MODEL = ROOT / "assets" / "kit" / "torso.glb"
HEAD = "Veteran head"
MARK = "reshapedProfile"
# Head frame, metres: +y up, faces -z.
NOSE_MOVE = np.array([0.0, -0.008, -0.006])
# How far from the tip the move fades out: across, up and down, in depth.
NOSE_REACH = np.array([0.016, 0.019, 0.02])
# Forward, the lower lip more than the upper: the upper lip stays 2 mm
# behind the brow's vertical (recess-veteran-jaw.py), the lower just
# behind the upper, over heights (lower, upper).
LIPS_MOVE = (0.0026, 0.0010)
LIPS_HEIGHTS = (0.586, 0.594)
# Where the lips meet, and how far their fullness reaches.
LIPS_MEET = 0.5905
LIPS_REACH = np.array([0.026, 0.016, 0.016])
# The fold under the lower lip: its height, how far back it goes and over
# what reach, clear of the lower lip and the chin's front.
FOLD_AT = 0.5715
FOLD_DEPTH = 0.0015
FOLD_REACH = np.array([0.016, 0.006, 0.012])


def smooth(t):
    t = np.clip(t, 0.0, 1.0)
    return t * t * (3 - 2 * t)


def bump(points, centre, reach, flat=0.0):
    """1 at `centre` (and out to `flat` of the way), easing to 0 over the
    ellipsoid `reach`."""
    r = np.linalg.norm((points - centre) / reach, axis=1)
    return smooth((1 - r) / (1 - flat))


def front_point(v, y_range, half_width=0.003):
    """The most forward midline point within a height range."""
    m = (np.abs(v[:, 0]) < half_width) & (v[:, 1] > y_range[0]) & (v[:, 1] < y_range[1])
    return v[m][v[m][:, 2].argmin()]


def main():
    glb = arkit.cars.Glb(MODEL)
    node = next(n for n in glb.doc["nodes"] if n.get("name") == HEAD)
    mesh = glb.doc["meshes"][node["mesh"]]
    if mesh.get("extras", {}).get(MARK):
        print(f"{MODEL.name}: profile already reshaped")
        return
    (prim,) = mesh["primitives"]
    positions = glb.view(prim["attributes"]["POSITION"])
    normals = glb.view(prim["attributes"]["NORMAL"])
    rest = positions.astype(np.float64)
    tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)

    tip = front_point(rest, (0.61, 0.645))
    lips = front_point(rest, (0.57, 0.6))
    lips[1] = LIPS_MEET
    # Only the outer surface in front of the face moves, not the nose's
    # inside or the mouth's lining behind the lips.
    nose = bump(rest, tip, NOSE_REACH) * (rest[:, 2] < tip[2] + 0.022)
    lip = bump(rest, lips, LIPS_REACH, 0.45) * (rest[:, 2] < lips[2] + 0.008)
    fold_front = front_point(rest, (FOLD_AT - 0.002, FOLD_AT + 0.002))
    fold_front[1] = FOLD_AT
    fold = bump(rest, fold_front, FOLD_REACH, 0.3) * (
        rest[:, 2] < fold_front[2] + 0.008
    )
    forward = np.interp(rest[:, 1], LIPS_HEIGHTS, LIPS_MOVE)
    moved = rest + nose[:, None] * NOSE_MOVE
    moved[:, 2] -= lip * forward
    moved[:, 2] += fold * FOLD_DEPTH

    turned = arkit.vertex_normals(moved, tris) - arkit.vertex_normals(rest, tris)
    n = normals.astype(np.float64) + turned
    n /= np.linalg.norm(n, axis=1, keepdims=True)
    positions[:] = moved.astype(np.float32)
    normals[:] = n.astype(np.float32)
    accessor = glb.doc["accessors"][prim["attributes"]["POSITION"]]
    accessor["min"] = moved.min(0).tolist()
    accessor["max"] = moved.max(0).tolist()
    mesh.setdefault("extras", {})[MARK] = True
    glb.save(MODEL)
    print(
        f"{MODEL.name}: nose tip {tip.round(4).tolist()} moved {(NOSE_MOVE * 1000).round(1).tolist()} mm, "
        f"lips {lips.round(4).tolist()} forward {LIPS_MOVE[0] * 1000:.1f} mm (lower) "
        f"to {LIPS_MOVE[1] * 1000:.1f} mm (upper)"
    )


if __name__ == "__main__":
    main()
