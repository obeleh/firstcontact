#!/usr/bin/env python3
"""Makes the saw-tooth roof over the distillery's hall (#814).

    pip install bpy numpy
    python3 scripts/make-embassy-distillery-roof.py [--solids FILE]

Run it from the repository root. The model is in map coordinates, so it stands
at the origin. The brick hall, its doors and the breakable roof panes are map
data; --solids writes the collision boxes and the panes that match.
"""

import json
import math
import random
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import vehicle_kit as kit  # noqa: E402  (loads bpy, which brings mathutils)
from mathutils import Matrix, Quaternion, Vector  # noqa: E402
from vehicle_kit import add, ball, beam, box, prism, rod, side  # noqa: E402

X0, X1 = -40.0, -30.0  # outer faces of the long walls
START, PITCH, TEETH = -27.0, 5.25, 4
WALL = 8.0
# A tooth's profile, as (distance north of its front, height).
FOOT, HEAD, RIDGE, VALLEY = (0.10, 8.38), (0.50, 9.93), (0.56, 10.04), (5.25, 8.14)
BAYS = 5
rng = random.Random(1868)
SOLIDS, PANES = [], []


def solid(name, lo, hi, rot=(0.0, 0.0, 0.0, 1.0)):
    SOLIDS.append({"name": name, "pos": [round((a + b) / 2, 4) for a, b in zip(lo, hi)],
                   "size": [round(abs(b - a), 4) for a, b in zip(lo, hi)], "rot": [round(r, 6) for r in rot]})


def paints():
    m = kit.material
    return {
        "zinc": [m("Standing seam zinc", c, 0.55, r) for c, r in ((0x676E71, 0.5), (0x5F6669, 0.54), (0x6E7578, 0.47))],
        "lead": m("Lead flashing", 0x4A4E51, 0.5, 0.58),
        "iron": m("Painted cast iron", 0x24302D, 0.45, 0.5),
        "bar": m("Green glazing bars", 0x22382F, 0.35, 0.42),
        "deal": [m("Pine sarking", c, 0, 0.8) for c in (0x9C7B54, 0x927049, 0xA6865E)],
        "beam": m("Old pine beams", 0x6B4C31, 0, 0.78),
        "pad": m("Sandstone pads", 0xBFAE8E, 0, 0.85),
    }


def at(k, p):
    """A profile point of tooth k as (z, y)."""
    return START - PITCH * k - p[0], p[1]


def slab(x0, x1, a, b, thick, mat, lift=0.0, bevel=0.0):
    """A flat piece lying on the roof line from a to b, both (z, y)."""
    along = Vector((0, b[1] - a[1], b[0] - a[0])).normalized()
    up = Vector((1, 0, 0)).cross(along)
    if up.y < 0:
        up = -up
    corners = []
    for d in (lift - thick, lift):
        for x, e in ((x0, a), (x1, a), (x1, b), (x0, b)):
            corners.append(Vector((x, e[1], e[0])) + up * d)
    return add("slab", corners, [(0, 1, 2, 3), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)], mat)


def tilted(name, x0, x1, a, b, thick, lift=0.0):
    """The collision box for `slab`."""
    dz, dy = b[0] - a[0], b[1] - a[1]
    size = math.hypot(dz, dy)
    turn = Quaternion((1, 0, 0), math.atan2(-dy, dz) if dz > 0 else math.atan2(dy, -dz))
    up = turn @ Vector((0, 1, 0))
    c = Vector(((x0 + x1) / 2, (a[1] + b[1]) / 2, (a[0] + b[0]) / 2)) + up * (lift - thick / 2)
    half = Vector(((x1 - x0) / 2, thick / 2, size / 2))
    solid(name, c - half, c + half, (turn.x, turn.y, turn.z, turn.w))


def tooth(p, k):
    foot, head, ridge, valley = (at(k, q) for q in (FOOT, HEAD, RIDGE, VALLEY))
    front = START - PITCH * k
    last = k == TEETH - 1
    if last:
        # The last slope runs over the north wall to its gutter.
        t = 0.22 / (VALLEY[0] - RIDGE[0])
        valley = (valley[0] - 0.22, valley[1] - (RIDGE[1] - VALLEY[1]) * t)

    # Zinc trays with standing seams over pine sarking.
    trays = 20
    x0, x1 = X0 - 0.12, X1 + 0.12
    for i in range(trays):
        a, b = x0 + (x1 - x0) * i / trays, x0 + (x1 - x0) * (i + 1) / trays
        slab(a, b, ridge, valley, 0.03, p["zinc"][rng.choice((0, 0, 1, 2))])
        if i:
            slab(a - 0.011, a + 0.011, ridge, valley, 0.034, p["zinc"][1], 0.034)
    for x in (x0, x1):
        slab(x - 0.025, x + 0.025, ridge, valley, 0.17, p["lead"], 0.045)
    boards = 22
    for i in range(boards):
        u, v = i / boards + 0.0012, (i + 1) / boards - 0.0012
        lerp = lambda t: (ridge[0] + (valley[0] - ridge[0]) * t, ridge[1] + (valley[1] - ridge[1]) * t)  # noqa: E731
        slab(X0 + 0.15, X1 - 0.15, lerp(u), lerp(v), 0.028, p["deal"][rng.randrange(3)], -0.031)
    tilted("metal", x0, x1, ridge, valley, 0.09)

    # Rafters, the ridge plate and the valley beam.
    for i in range(BAYS + 1):
        x = X0 + 0.2 + (X1 - X0 - 0.4) * i / BAYS
        x = min(max(x, X0 + 0.26), X1 - 0.26)
        low = (at(k, VALLEY)[0] + 0.12, VALLEY[1] + 0.06)
        slab(x - 0.045, x + 0.045, ridge, low, 0.16, p["beam"], -0.061)
    box((X0 + 0.2, HEAD[1] - 0.10, head[0] - 0.13), (X1 - 0.2, HEAD[1] + 0.03, head[0] - 0.02), p["beam"], 0.008)

    # Sill, glazing bars and head of the glass front.
    box((X0 - 0.06, WALL - 0.02, front - 0.24), (X1 + 0.06, FOOT[1] - 0.05, front - 0.02), p["lead"], 0.012)
    slab(X0 + 0.02, X1 - 0.02, (front + 0.02, FOOT[1] - 0.075), (front - 0.2, FOOT[1] - 0.015), 0.03, p["bar"], 0.012)
    solid("metal", (X0, WALL, front - 0.24), (X1, FOOT[1] - 0.02, front - 0.02))
    slab(X0 - 0.1, X1 + 0.1, (head[0] + 0.10, HEAD[1] + 0.02), (ridge[0] - 0.16, RIDGE[1] + 0.03), 0.05, p["lead"], 0.03)
    solid("metal", (X0, HEAD[1] - 0.01, ridge[0] - 0.08), (X1, RIDGE[1] + 0.05, head[0] + 0.08))
    lean = math.atan2(HEAD[0] - FOOT[0], HEAD[1] - FOOT[1])
    out = Vector((0, math.sin(lean), math.cos(lean)))
    inner0, inner1, bar = X0 + 0.2, X1 - 0.2, 0.07
    step = (inner1 - inner0 - bar) / BAYS
    for i in range(BAYS + 1):
        x = inner0 + bar / 2 + step * i
        a, b = Vector((x, FOOT[1] - 0.04, foot[0] + 0.01)), Vector((x, HEAD[1] + 0.03, head[0] - 0.008))
        beam(a, b, bar, 0.09, p["bar"], bevel=0.006, up=out)
        beam(a + out * 0.045, b + out * 0.045, 0.03, 0.03, p["bar"], bevel=0.005, up=out)
        tilted_bar(a, b, bar, 0.09, out)
    for i in range(BAYS):
        x = inner0 + bar / 2 + step * (i + 0.5)
        centre = Vector((x, (FOOT[1] + HEAD[1]) / 2, (foot[0] + head[0]) / 2))
        turn = Quaternion((1, 0, 0), -lean)
        PANES.append({"pos": [round(c, 4) for c in centre], "rot": [round(r, 6) for r in (turn.x, turn.y, turn.z, turn.w)],
                      "size": [round(step - bar + 0.02, 3), round(math.dist(FOOT, HEAD) + 0.03, 3), 0.016]})
        # A hinge pair and stay show which lights open.
        if i % 2:
            for s in (-0.5, 0.5):
                q = Vector((x + s, HEAD[1] - 0.005, head[0])) + out * 0.03
                rod(q - Vector((0.05, 0, 0)), q + Vector((0.05, 0, 0)), 0.014, p["iron"], 8)

    # Zinc cheeks close the tooth at both ends, seams upright.
    outline = [(front - 0.03, WALL - 0.02), (front - 0.03, FOOT[1] - 0.05), (foot[0] + 0.03, FOOT[1]), (head[0] + 0.03, HEAD[1]),
               (ridge[0], RIDGE[1] - 0.02), (at(k, VALLEY)[0], VALLEY[1] - 0.02), (at(k, VALLEY)[0], WALL - 0.02)]
    for s, face in ((1, X1), (-1, X0)):
        prism(outline, side(face - 0.2 if s > 0 else face), (0, 0.2), p["zinc"][1])
        for i in range(1, 8):
            u = 0.56 + (VALLEY[0] - 0.56) * i / 8
            y = RIDGE[1] + (VALLEY[1] - RIDGE[1]) * (u - RIDGE[0]) / (VALLEY[0] - RIDGE[0]) - 0.05
            z = front - u
            box((face - 0.006 if s > 0 else face - 0.03, WALL, z - 0.011), (face + 0.03 if s > 0 else face + 0.006, y, z + 0.011), p["zinc"][0], 0)
        box((face - 0.02 if s > 0 else face - 0.05, WALL - 0.06, front - PITCH), (face + 0.05 if s > 0 else face + 0.02, WALL + 0.05, front),
            p["lead"], 0.008)
        lo, hi = (face - 0.2, face) if s > 0 else (face, face + 0.2)
        steps = 9
        for i in range(steps):
            u0, u1 = 0.3 + (VALLEY[0] - 0.3) * i / steps, 0.3 + (VALLEY[0] - 0.3) * (i + 1) / steps
            mid = max((u0 + u1) / 2, RIDGE[0])
            y = RIDGE[1] + (VALLEY[1] - RIDGE[1]) * (mid - RIDGE[0]) / (VALLEY[0] - RIDGE[0]) - 0.03
            solid("metal", (lo, WALL, front - u1), (hi, y, front - u0))


def tilted_bar(a, b, w, h, out):
    c, n = (a + b) / 2, (b - a).length
    turn = Matrix((Vector((1, 0, 0)), (b - a).normalized(), out)).transposed().to_quaternion()
    half = Vector((w / 2, n / 2, h / 2))
    solid("metal", c - half, c + half, (turn.x, turn.y, turn.z, turn.w))


def frame(p):
    """A riveted lattice girder under each valley, and the north gutter."""
    x0, x1, low, high = X0 + 0.4, X1 - 0.4, 7.22, 7.96
    for k in range(1, TEETH):
        z = START - PITCH * k - 0.10
        for y, s in ((high, -1), (low, 1)):
            box((x0, y - 0.006, z - 0.075), (x1, y + 0.006, z + 0.075), p["iron"], 0)
            for d in (0.022, -0.022):
                box((x0, min(y, y + s * 0.09), z + d - 0.005), (x1, max(y, y + s * 0.09), z + d + 0.005), p["iron"], 0)
        solid("metal", (x0, high - 0.09, z - 0.075), (x1, high + 0.006, z + 0.075))
        solid("metal", (x0, low - 0.006, z - 0.075), (x1, low + 0.09, z + 0.075))
        n = 12
        for i in range(n):
            a, b = x0 + (x1 - x0) * i / n, x0 + (x1 - x0) * (i + 1) / n
            y0, y1 = (low + 0.05, high - 0.05) if i % 2 else (high - 0.05, low + 0.05)
            beam((a, y0, z), (b, y1, z), 0.03, 0.06, p["iron"], bevel=0, up=(0, 0, 1))
            for d in (0.03, -0.03):
                ball((b, y1, z + d), 0.016, p["iron"], (1, 1, 0.6), 8)
        # The girder's ends sit on stone pads in the walls.
        for x, s in ((x0, 1), (x1, -1)):
            box((x, low - 0.16, z - 0.2), (x + s * 0.16, low - 0.006, z + 0.2), p["pad"], 0.01)
    z = START - PITCH * TEETH - 0.26
    pts = [(math.cos(t) * 0.075, math.sin(t) * 0.075) for t in [math.pi + math.pi * i / 8 for i in range(9)]]
    pts += [(c * 0.9, s * 0.9) for c, s in reversed(pts)]
    prism(pts, lambda u, v, d: (d, 7.99 + v, z + u), (X0 - 0.1, X1 + 0.1), p["lead"])
    # Lead apron where the first tooth meets the flat roof.
    slab(X0 - 0.06, X1 + 0.06, (START + 0.28, 8.215), (START - 0.02, 8.30), 0.02, p["lead"], 0.01)


def main():
    kit.reset()
    p = paints()
    for k in range(TEETH):
        tooth(p, k)
    frame(p)
    if "--solids" in sys.argv:
        Path(sys.argv[sys.argv.index("--solids") + 1]).write_text(json.dumps({"solids": SOLIDS, "panes": PANES}))
    kit.export(Path("assets/embassy-distillery-roof.glb"), "embassy-distillery-roof", ())


if __name__ == "__main__":
    main()
