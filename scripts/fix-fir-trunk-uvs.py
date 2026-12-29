#!/usr/bin/env python3
"""Continue the scanned fir's last intact bark ring through both crowns.

Run with uv run --with numpy scripts/fix-fir-trunk-uvs.py. The texture is
an atlas, so wrapping across its edges samples roots and branch ends.
Reflect within the lower trunk's bark island instead. Split vertices at
each reflection so normal mapping gets independent tangent frames.
"""
import json
import struct
from pathlib import Path

import numpy as np

PATH = Path(__file__).resolve().parent.parent / "assets" / "fir.glb"
raw = memoryview(PATH.read_bytes())
length = struct.unpack_from("<I", raw, 12)[0]
gltf = json.loads(bytes(raw[20:20 + length]))
start = 28 + length
blocks = [raw[start + b["byteOffset"]:][:b["byteLength"]] for b in gltf["bufferViews"]]

# Height, centre X/Z and radius in metres, measured along the near scan.
PROFILE = np.array([
    [2.15, .037, -.018, .096], [3.85, .035, -.009, .090],
    [6.02, .057, -.013, .089], [7.3, .095, -.026, .085],
    [8.8, .124, -.031, .074], [9.5, .138, -.060, .072],
    [10.5, .145, -.040, .070], [11.8, .166, -.140, .064],
    [12.5, .150, -.157, .055], [13.5, .208, -.154, .049],
    [14.7, .253, -.260, .046], [15.8, .280, -.347, .035],
    [17.466, .354, -.455, .019],
])


def read(index):
    a = gltf["accessors"][index]
    dtype, width = {"SCALAR": ("<u2", 3), "VEC3": ("<f4", 3), "VEC2": ("<f4", 2)}[a["type"]]
    return np.frombuffer(blocks[a["bufferView"]], dtype).reshape(-1, width)


def write(index, data):
    a = gltf["accessors"][index]
    data = np.asarray(data, dtype=read(index).dtype)
    a["count"] = data.size if a["type"] == "SCALAR" else len(data)
    if "min" in a:
        a.update(min=data.min(0).tolist(), max=data.max(0).tolist())
    blocks[a["bufferView"]] = data.tobytes()


def rebuild(prim, rim):
    attrs = prim["attributes"]
    ids = [attrs[key] for key in ("POSITION", "NORMAL", "TEXCOORD_0")]
    vertices = np.column_stack([read(i) for i in ids])
    faces = read(prim["indices"])
    base = faces[vertices[faces, 1].max(1) < 2.17]
    # A collapsed spur on the distant rim survived as two coincident,
    # oppositely wound faces. Remove both before splitting the rim.
    _, ids_base, counts = np.unique(np.sort(base, axis=1), axis=0,
                                    return_inverse=True, return_counts=True)
    base = base[(counts[ids_base] == 1).ravel() | (vertices[base, 1].max(1) < 2.14)]
    keep, inverse = np.unique(base, return_inverse=True)
    vertices = vertices[keep]
    faces = inverse.reshape(-1, 3).tolist()
    edge = vertices[vertices[:, 1] > 2.14]
    edge = edge[edge[:, 6].argsort()]
    if rim is None:
        rim = edge
        assert len(rim) == 7  # six sides plus a duplicate at the UV seam
    elif len(edge) == 3:
        # The decimator left only the corners at rim[1], [4] and [6].
        # Split the two long edges of the last base triangles to meet
        # the near outline exactly, keeping their original winding.
        corners = np.flatnonzero(vertices[:, 1] > 2.14)
        a, b, c = corners[vertices[corners, 6].argsort()]
        d = len(vertices)
        vertices = np.vstack([vertices, rim[[2, 3, 5]]])
        for chain in ([b, d+1, d, a], [c, d+2, b]):
            face = next(f for f in faces if chain[0] in f and chain[-1] in f)
            opposite = next(k for k in face if k not in chain)
            faces.remove(face)
            faces.extend([i, j, opposite] for i, j in zip(chain, chain[1:]))

    # Keep the seam, taper and slight asymmetry of the scanned cross section.
    offsets = (rim[:, [0, 2]] - PROFILE[0, 1:3]) / PROFILE[0, 3]
    rings = [rim]
    for step, y in enumerate(np.linspace(2.15, 17.466, 21)[1:]):
        x, z, radius = (np.interp(y, PROFILE[:, 0], col) for col in PROFILE.T[1:])
        ring = rim.copy()
        ring[:, 1] = y
        ring[:, [0, 2]] = [x, z] + radius * offsets
        if step % 2 == 0:
            ring[:, 7] = .95
        rings.append(ring)

    parts = [vertices]
    for step, (lower, upper) in enumerate(zip(rings, rings[1:])):
        parts.extend([lower, upper])
        first = len(vertices) + step * 14
        for k in range(first, first + 6):
            faces.extend([[k, k+1, k+7], [k+1, k+8, k+7]])
    data = np.vstack(parts)
    for index, values in zip(ids, np.split(data, [3, 6], axis=1)):
        write(index, values)
    write(prim["indices"], faces)
    return rim


rim = None
for mesh in gltf["meshes"]:
    for prim in mesh["primitives"]:
        if gltf["materials"][prim["material"]]["name"] == "fir_tree_01_trunk_a":
            rim = rebuild(prim, rim)

binary = bytearray()
for b, data in zip(gltf["bufferViews"], blocks):
    b.update(byteOffset=len(binary), byteLength=len(data))
    binary.extend(data)
    binary.extend(bytes(-len(binary) % 4))
gltf["buffers"][0]["byteLength"] = len(binary)
header = json.dumps(gltf, separators=(",", ":")).encode()
header += b" " * (-len(header) % 4)
PATH.write_bytes(struct.pack("<4sIII4s", b"glTF", 2, 28 + len(header) + len(binary),
                             len(header), b"JSON") + header +
                 struct.pack("<I4s", len(binary), b"BIN\0") + binary)
