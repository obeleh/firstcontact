#!/usr/bin/env python3
"""Re-map the upper trunk of assets/fir.glb.

Above about 2 m the scanned trunk's UVs collapse into a strip 0.04 wide,
so the bark smears into a flat dark column with a ring where it meets
the detailed base. Give those vertices a mirrored cylindrical mapping at
the base's texel density: u runs 0..1..0 round the trunk (no wrap seam
without duplicating vertices) and v repeats every 2 m of height.

The UV floats are rewritten in place, so the file keeps its layout, and
the mapping comes from the positions alone, so rerunning is harmless.
"""
import json
import math
import struct
from pathlib import Path

import numpy as np

PATH = Path(__file__).resolve().parent.parent / "assets" / "fir.glb"
TRUNK = "fir_tree_01_trunk_a"
FROM = 2.17  # metres: the base's top ring ends at 2.16 m
PERIOD = 2.0  # metres of trunk per texture repeat, as on the base
V0 = 0.567  # the base's top ring sits at v 0.567, 2.16 m up

raw = bytearray(PATH.read_bytes())
jlen = struct.unpack_from("<I", raw, 12)[0]
gltf = json.loads(raw[20:20 + jlen])
bin0 = 20 + jlen + 8
trunk = next(i for i, m in enumerate(gltf["materials"]) if m.get("name") == TRUNK)


def view(index):
    a = gltf["accessors"][index]
    bv = gltf["bufferViews"][a["bufferView"]]
    comps = {"VEC2": 2, "VEC3": 3}[a["type"]]
    assert a["componentType"] == 5126 and bv.get("byteStride", 4 * comps) == 4 * comps
    off = bin0 + bv.get("byteOffset", 0) + a.get("byteOffset", 0)
    return off, np.frombuffer(bytes(raw[off:off + 4 * comps * a["count"]]), np.float32).reshape(-1, comps).copy()


changed = 0
for mesh in gltf["meshes"]:
    for prim in mesh["primitives"]:
        if prim.get("material") != trunk:
            continue
        _, pos = view(prim["attributes"]["POSITION"])
        off, uv = view(prim["attributes"]["TEXCOORD_0"])
        up = pos[:, 1] >= FROM
        # The upper trunk leans a little: fit its axis as a line in height.
        ax = np.polyfit(pos[up, 1], pos[up, 0], 1)
        az = np.polyfit(pos[up, 1], pos[up, 2], 1)
        for k in np.nonzero(up)[0]:
            y = pos[k, 1]
            ang = math.degrees(math.atan2(pos[k, 2] - np.polyval(az, y), pos[k, 0] - np.polyval(ax, y)))
            # Across the atlas's full width the rows are evenly lit; a
            # narrow column swings from pale bole to dark root bark.
            uv[k] = (abs(ang) / 180.0, V0 - (y - 2.16) / PERIOD)
        raw[off:off + uv.nbytes] = uv.astype(np.float32).tobytes()
        changed += int(up.sum())
PATH.write_bytes(bytes(raw))
print(f"re-mapped {changed} upper-trunk vertices in {PATH.name}")
