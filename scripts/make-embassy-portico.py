"""Rebuild the Embassy porch. Units are metres from the line of pier centres."""

import json
import math
import struct
import sys
from itertools import pairwise
from math import cos, sin, tau
from pathlib import Path

out = Path("assets/embassy-portico.glb")
# The bundled GLB contains the source JPEG verbatim.
if len(sys.argv) > 1:
    stone = Path(sys.argv[1]).read_bytes()
else:
    old = out.read_bytes()
    size = struct.unpack_from("<I", old, 12)[0]
    doc = json.loads(old[20 : 20 + size])
    view_info = doc["bufferViews"][doc["images"][0]["bufferView"]]
    start = 28 + size + view_info.get("byteOffset", 0)
    stone = old[start : start + view_info["byteLength"]]
blob = bytearray()
views = []
accessors = []
meshes = []
nodes = []


def view(data):
    blob.extend(bytes(-len(blob) % 4))
    views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(data)})
    blob.extend(data)
    return len(views) - 1


def attr(data, typ):
    n = len(data[0])
    fmt = "I" if typ == "SCALAR" else "f"
    data_bytes = b"".join(struct.pack("<" + str(n) + fmt, *v) for v in data)
    acc = {
        "bufferView": view(data_bytes),
        "type": typ,
        "count": len(data),
        "componentType": 5125 if fmt == "I" else 5126,
    }
    if typ == "VEC3":
        acc.update(min=list(map(min, zip(*data))), max=list(map(max, zip(*data))))
    accessors.append(acc)
    return len(accessors) - 1


class Part:
    def __init__(self):
        self.pos = []
        self.norm = []
        self.uv = []
        self.tint = []
        self.indices = []

    def quad(self, points, uv, tints):
        a, b, _c, d = points
        x, y, z = [b[i] - a[i] for i in range(3)]
        u, v, w = [d[i] - a[i] for i in range(3)]
        normal = (y * w - z * v, z * u - x * w, x * v - y * u)
        length = math.hypot(*normal)
        assert length > 1e-10
        self.norm.extend([tuple(t / length for t in normal)] * 4)
        self.indices.extend((len(self.pos) + i,) for i in (0, 1, 2, 0, 2, 3))
        self.pos.extend(points)
        self.uv.extend(uv)
        self.tint.extend((s, s, s, 1.0) for s in tints)

    def primitive(self, material):
        a = {
            "POSITION": attr(self.pos, "VEC3"),
            "NORMAL": attr(self.norm, "VEC3"),
            "TEXCOORD_0": attr(self.uv, "VEC2"),
            "COLOR_0": attr(self.tint, "VEC4"),
        }
        return {
            "material": material,
            "attributes": a,
            "indices": attr(self.indices, "SCALAR"),
        }


# Each row sets height, half-width, relief depth multiplier and occlusion.
rows = [
    (-0.005, 0.495, 0, 0.24),
    (0.08, 0.495, 0, 0.36),
    (0.17, 0.495, 0, 0.63),
    (0.28, 0.495, 0, 0.77),
    (0.295, 0.48, 0, 0.85),
    (0.3, 0.48, 0, 0.44),
    (0.307, 0.46, 0, 0.49),
    (0.318, 0.46, 0, 0.86),
    (0.34, 0.46, 0, 0.91),
    (0.354, 0.436, 0, 0.95),
    (0.419, 0.406, 0, 0.83),
    (0.436, 0.405, 0, 0.50),
    (0.445, 0.425, 0, 0.61),
    (0.465, 0.425, 0, 0.9),
    (0.481, 0.405, 0, 1),
    (0.49, 0.39, 0, 0.46),
    (0.515, 0.39, 0, 0.83),
    (0.55, 0.39, 1, 0.95),
]
for i in range(1, 8):
    h = 0.55 + i * 0.5
    rows.extend(
        [
            (h - 0.011, 0.39, 1, 0.96),
            (h - 0.002, 0.386, 1, 0.48),
            (h + 0.002, 0.386, 1, 0.44),
            (h + 0.009, 0.39, 1, 0.82),
        ]
    )
rows.extend(
    [
        (4.53, 0.39, 1, 0.78),
        (4.565, 0.39, 0, 0.66),
        (4.59, 0.39, 0, 0.43),
        (4.60, 0.412, 0, 0.65),
        (4.625, 0.412, 0, 0.89),
        (4.632, 0.40, 0, 0.49),
        (4.70, 0.432, 0, 0.62),
        (4.714, 0.432, 0, 0.41),
        (4.732, 0.47, 0, 0.56),
        (4.77, 0.47, 0, 0.89),
        (4.785, 0.452, 0, 0.48),
        (4.818, 0.50, 0, 0.58),
        (4.846, 0.50, 0, 0.85),
        (4.86, 0.48, 0, 0.57),
        (4.975, 0.48, 0, 0.64),
        (5.01, 0.50, 0, 0.43),
    ]
)
pier = Part()
for side in range(4):
    # Course joints wrap continuously around all four sides.
    line = [(-1, 0)]
    for i in range(6):
        for j in range(7):
            line.append(
                (
                    (i - 2.5) * 0.292 + (j - 3) * 0.035,
                    sin(math.pi * j / 6) ** 0.78 if side % 2 == 0 else 0,
                )
            )
    line.append((1, 0))

    def vertex(row, point, side=side):
        h, r, cut, ao = row
        t, depth = point
        x, z = t * r, r - 0.029 * cut * depth
        for _ in range(side):
            x, z = z, -x
        vein = sin(t * 19 + side * 2) + sin(t * 39 + h * 22)
        shade = (
            ao
            * (1.0 - 0.52 * cut * depth)
            * (1.0 + (0.108 if h < 0.28 else 0.022) * vein)
        )
        return (x, h, z), (side * 0.53 + t * 0.39, -h * 0.88), shade

    for lower, upper in pairwise(rows):
        # Only the flutes need dense geometry. Keep a few samples for staining at the foot.
        profile = line
        if side % 2 or not (lower[2] or upper[2]):
            profile = (
                [(i / 8, 0) for i in range(-8, 9)]
                if lower[0] < 0.30
                else [(-1, 0), (1, 0)]
            )
        for left, right in pairwise(profile):
            pier.quad(
                *zip(
                    vertex(lower, left),
                    vertex(lower, right),
                    vertex(upper, right),
                    vertex(upper, left),
                )
            )
meshes.append({"name": "Coursed limestone", "primitives": [pier.primitive(0)]})
for x in [-7.5, -4.5, -1.5, 1.5, 4.5, 7.5]:
    nodes.append({"name": f"Pier {x}", "mesh": 0, "translation": [x, 0, 0]})

frame = Part()
glass = Part()


def turn(part, profile, n=24, x=0, z=0):
    for (h, right), (k, s) in pairwise(profile):
        for j in range(n):

            def point(i, y, radius):
                return (x + sin(tau * i / n) * radius, y, z + cos(tau * i / n) * radius)

            part.quad(
                [
                    point(j, h, right),
                    point(j + 1, h, right),
                    point(j + 1, k, s),
                    point(j, k, s),
                ],
                [(0, 0), (1, 0), (1, 1), (0, 1)],
                [1] * 4,
            )


turn(
    frame,
    [
        (3.842, 0.002),
        (3.86, 0.045),
        (3.90, 0.06),
        (3.931, 0.174),
        (3.955, 0.174),
        (3.961, 0.158),
        (3.98, 0.158),
        (3.99, 0.165),
        (4, 0.165),
        (4.004, 0.145),
    ],
)
turn(glass, [(3.985, 0.143), (4.31, 0.143)])
turn(
    frame,
    [
        (4.298, 0.15),
        (4.31, 0.166),
        (4.34, 0.166),
        (4.344, 0.181),
        (4.361, 0.181),
        (4.41, 0.138),
        (4.446, 0.078),
        (4.449, 0.044),
        (4.49, 0.044),
        (4.5, 0.018),
        (4.93, 0.018),
        (4.96, 0.07),
        (5.01, 0.07),
    ],
)
for i in range(8):
    turn(
        frame,
        [(3.994, 0.009), (4.322, 0.009)],
        6,
        0.145 * sin(tau * i / 8),
        0.145 * cos(tau * i / 8),
    )
meshes.append(
    {
        "name": "Bronze cage lantern",
        "primitives": [frame.primitive(1), glass.primitive(2)],
    }
)
for x in [-6, -3, 0, 3, 6]:
    nodes.append({"name": f"Lantern {x}", "mesh": 1, "translation": [x, 0, 1.08]})
# Infill the existing half-metre bays without duplicating their square posts.
rail = Part()
for j in range(-24, 25):
    if j % 4 and abs(abs(j) - 12) > 3:
        turn(
            rail,
            [
                (3.365, 0.014),
                (3.48, 0.014),
                (3.50, 0.027),
                (3.518, 0.027),
                (3.54, 0.013),
                (3.92, 0.013),
                (3.942, 0.027),
                (3.96, 0.027),
                (3.98, 0.014),
                (4.13, 0.014),
            ],
            8,
            j / 8,
            -0.1,
        )
for height, radius in [(3.366, 0.026), (3.50, 0.012), (3.95, 0.012)]:
    bar = Part()
    turn(bar, [(-3.02, radius), (3.02, radius)], 8)
    for i in range(0, len(bar.pos), 4):
        rail.quad(
            [(y, height - x, z - 0.1) for x, y, z in bar.pos[i : i + 4]],
            bar.uv[i : i + 4],
            [1] * 4,
        )
meshes.append({"name": "Balcony ironwork", "primitives": [rail.primitive(1)]})
nodes.append({"name": "Balcony", "mesh": 2})
materials = [
    {
        "pbrMetallicRoughness": {
            "baseColorTexture": {"index": 0},
            "metallicFactor": 0,
            "roughnessFactor": 0.93,
        }
    },
    {
        "pbrMetallicRoughness": {
            "baseColorFactor": [0.052, 0.043, 0.035, 1],
            "metallicFactor": 0.48,
            "roughnessFactor": 0.62,
        }
    },
    {
        "pbrMetallicRoughness": {
            "baseColorFactor": [0.52, 0.46, 0.36, 1],
            "metallicFactor": 0,
            "roughnessFactor": 0.53,
        },
        "emissiveFactor": [1, 0.72, 0.44],
    },
]
image = {"bufferView": view(stone), "mimeType": "image/jpeg"}
blob.extend(bytes(-len(blob) % 4))
meta = json.dumps(
    {
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": list(range(len(nodes)))}],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "textures": [{"source": 0}],
        "images": [image],
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": len(blob)}],
    },
    separators=(",", ":"),
).encode()
meta += b" " * (-len(meta) % 4)
out.write_bytes(
    struct.pack("<4sIII4s", b"glTF", 2, 28 + len(meta) + len(blob), len(meta), b"JSON")
    + meta
    + struct.pack("<I4s", len(blob), b"BIN\0")
    + blob
)
