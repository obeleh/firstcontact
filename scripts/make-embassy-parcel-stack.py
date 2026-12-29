#!/usr/bin/env python3
"""Makes the parcels stacked behind the delivery van in the Embassy's east lane.

    pip install bpy numpy
    python3 scripts/make-embassy-parcel-stack.py

Run it from the repository root. The cardboard, tape, barcode labels and
arrows repeat the load inside assets/embassy-parcel-van.glb. The model's
origin is on the ground at (27, 0, -18) of the map; its collision boxes are
map solids.
"""

import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import vehicle_kit as kit  # noqa: E402  (loads bpy, which brings mathutils)
from mathutils import Matrix, Vector  # noqa: E402

# Centre, size and turn in degrees of each parcel, and the faces with a label.
PARCELS = [
    ((-0.44, 0.24, -0.30), (0.86, 0.48, 0.58), 0.0, "back"),
    ((0.45, 0.235, -0.31), (0.86, 0.47, 0.56), 1.5, "back"),
    ((-0.44, 0.24, 0.30), (0.86, 0.48, 0.58), 0.0, "front"),
    ((0.44, 0.24, 0.30), (0.86, 0.48, 0.58), 0.0, "front"),
    ((-0.60, 0.67, 0.0), (0.58, 0.38, 1.16), 0.0, "back front"),
    ((0.0, 0.67, -0.02), (0.56, 0.38, 1.12), -2.0, "back front"),
    ((0.60, 0.67, 0.02), (0.58, 0.38, 1.16), 0.0, "back front"),
    ((0.05, 0.98, -0.05), (0.68, 0.24, 0.53), 3.0, "back front"),
]
SHADES = (0xD59D5A, 0xCF9755, 0xD8A262, 0xCB9250)


def main():
    kit.reset()
    m = kit.material
    card = [m(f"Corrugated cardboard {i}", c, 0.0, 0.87) for i, c in enumerate(SHADES)]
    rim = m("Folded edge", 0xC89A61, 0.0, 0.87)
    tape = m("Parcel tape", 0xDDBA80, 0.01, 0.46)
    seam = m("Flap seam", 0x7A5530, 0.0, 0.8)
    paper = m("Label paper", 0xEEE8D1, 0.01, 0.46)
    ink = m("Label ink", 0x38271E, 0.01, 0.46)
    mark = m("Printed arrows", 0x6E4328, 0.0, 0.8)

    for k, (at, (w, h, d), turn, labels) in enumerate(PARCELS):
        spin = Matrix.Rotation(math.radians(turn), 3, "Y")
        at = Vector(at)

        def part(centre, size, mat, bevel=0.0, flip=1, at=at, spin=spin):
            """A box in the parcel's frame; `flip` -1 is seen from +z."""
            c = Vector((centre[0] * flip, centre[1], centre[2] * flip))
            half = Vector(size) / 2
            c = at + spin @ c
            kit.box(c - half, c + half, mat, bevel, turn=spin)

        x, y, z = w / 2, h / 2, d / 2
        part((0, 0, 0), (w, h, d), card[k % len(card)], 0.007)
        for s in (-1, 1):
            part((s * x, y - 0.006, 0), (0.005, 0.009, d - 0.014), rim)
            # Side tape just above the middle, as on the load in the van.
            part((s * x, 0.02, 0), (0.002, 0.05, d - 0.012), tape)
            part((0, y - 0.0565, s * z), (0.06, 0.113, 0.0024), tape)
        part((0, y, 0), (0.06, 0.0024, d), tape)
        part((0.03, y, 0), (0.0022, 0.003, d), seam)
        for face in labels.split():
            f = 1 if face == "back" else -1
            lx, ly = -x + 0.16, y - 0.125 if h > 0.3 else 0.02
            part((lx, ly, -z), (0.138, 0.13, 0.003), paper, 0, f)
            for i in range(13):
                part((lx - 0.054 + i * 0.009, ly - 0.034, -z - 0.0016),
                     (0.004 if i % 2 else 0.002, 0.034, 0.0016), ink, 0, f)
            for i, wide in enumerate((0.105, 0.068, 0.086, 0.105)):
                part((lx, ly + 0.004 + i * 0.014, -z - 0.0016), (wide, 0.005, 0.0016), ink, 0, f)
            ax, ay = x - 0.13, -y + 0.05
            part((ax, ay, -z), (0.071, 0.008, 0.0026), mark, 0, f)
            for s in (-1, 1):
                u = ax + s * 0.018
                part((u, ay + 0.032, -z), (0.007, 0.05, 0.0026), mark, 0, f)
                tip = [(u - 0.0115, ay + 0.052), (u + 0.0115, ay + 0.052), (u, ay + 0.077)]
                kit.add("arrow", [at + spin @ Vector((p * f, q, (-z - e) * f)) for e in (-0.001, 0.0013) for p, q in tip],
                        [(0, 1, 2), (3, 4, 5), (0, 1, 4, 3), (1, 2, 5, 4), (2, 0, 3, 5)], mark)
    kit.export(Path("assets/embassy-parcel-stack.glb"), "embassy-parcel-stack")


if __name__ == "__main__":
    main()
