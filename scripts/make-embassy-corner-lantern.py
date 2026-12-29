#!/usr/bin/env python3
"""Copies the lantern off the front gate's piers: assets/embassy-corner-lantern.glb.

    python3 scripts/make-embassy-corner-lantern.py   (numpy; from the repository root)

The four corner pillars of the Embassy's wall carry the same light as the
gate. The model's origin is the stone the lantern stands on.
"""

import json
import struct
from pathlib import Path

import numpy as np

ASSETS = Path("assets")
SEAT, CUT = 2.952, 2.9  # the gate pier's top, and a height only the lantern passes
KIND = {"VEC3": 3, "VEC2": 2, "VEC4": 4, "SCALAR": 1}
TYPE = {5126: "<f4", 5125: "<u4", 5123: "<u2", 5121: "u1"}


def main():
    raw = (ASSETS / "embassy-gate.glb").read_bytes()
    n = struct.unpack("<I", raw[12:16])[0]
    g, blob = json.loads(raw[20:20 + n]), raw[28 + n:]

    def array(i):
        a = g["accessors"][i]
        v = g["bufferViews"][a["bufferView"]]
        c = KIND[a["type"]]
        return np.frombuffer(blob, TYPE[a["componentType"]], a["count"] * c, v.get("byteOffset", 0) + a.get("byteOffset", 0)).reshape(-1, c), a

    data, views, accessors, prims, mats = bytearray(), [], [], [], []

    def put(a, like, target):
        data.extend(b"\0" * (-len(data) % 4))
        views.append({"buffer": 0, "byteOffset": len(data), "byteLength": a.nbytes, "target": target})
        data.extend(a.tobytes())
        entry = {"bufferView": len(views) - 1, "componentType": like["componentType"], "count": len(a), "type": like["type"]}
        if like.get("normalized"):
            entry["normalized"] = True
        accessors.append(entry)
        return entry, len(accessors) - 1

    pier = next(m for m in g["meshes"] if m["name"].startswith("Gate pier"))
    for p in pier["primitives"]:
        material = g["materials"][p["material"]]
        pos, _ = array(p["attributes"]["POSITION"])
        idx, _ = array(p["indices"])
        tris = idx.reshape(-1, 3)
        tris = tris[(pos[tris][:, :, 1] > CUT).all(1)]
        if "limestone" in material["name"].lower() or not len(tris):
            continue
        used, flat = np.unique(tris, return_inverse=True)
        attributes = {}
        for name, i in p["attributes"].items():
            a, like = array(i)
            a = a[used].copy()
            if name == "POSITION":
                a[:, 1] -= SEAT
            entry, attributes[name] = put(a, like, 34962)
            if name == "POSITION":
                entry["min"], entry["max"] = a.min(0).tolist(), a.max(0).tolist()
        _, index = put(flat.reshape(-1, 1).astype("<u4"), {"componentType": 5125, "type": "SCALAR"}, 34963)
        prims.append({"attributes": attributes, "indices": index, "material": len(mats)})
        mats.append(material)
    out = {"asset": {"version": "2.0", "generator": "scripts/make-embassy-corner-lantern.py"}, "scene": 0, "scenes": [{"nodes": [0]}],
           "nodes": [{"name": "Corner lantern", "mesh": 0}], "meshes": [{"name": "Corner lantern", "primitives": prims}], "materials": mats,
           "accessors": accessors, "bufferViews": views, "buffers": [{"byteLength": len(data)}]}
    if g.get("extensionsUsed"):
        out["extensionsUsed"] = g["extensionsUsed"]
    js = json.dumps(out, separators=(",", ":")).encode()
    js += b" " * (-len(js) % 4)
    data.extend(b"\0" * (-len(data) % 4))
    path = ASSETS / "embassy-corner-lantern.glb"
    path.write_bytes(struct.pack("<III", 0x46546C67, 2, 28 + len(js) + len(data)) + struct.pack("<II", len(js), 0x4E4F534A) + js + struct.pack("<II", len(data), 0x4E4942) + bytes(data))
    print(path, path.stat().st_size, [m["name"] for m in mats])


if __name__ == "__main__":
    main()
