"""Measure the centre slit of the deformed lids from the captured GLB weights."""

import json
import struct
from math import dist


def calibration(path):
    # Only the two face primitives in the project's embedded-buffer torso.glb.
    # Their coordinates and the eye node translations share the head frame.
    data = path.read_bytes()
    size = struct.unpack_from("<I", data, 12)[0]
    doc = json.loads(data[20 : 20 + size])
    nodes = {n.get("name"): n for n in doc["nodes"]}

    def values(view, count, fmt):
        b = doc["bufferViews"][view["bufferView"]]
        start = 28 + size + b.get("byteOffset", 0) + view.get("byteOffset", 0)
        step = b.get("byteStride", struct.calcsize(fmt))
        for i in range(count):
            yield struct.unpack_from(fmt, data, start + i * step)

    def vertices(index):
        a = doc["accessors"][index]
        if a["componentType"] != 5126 or a["type"] != "VEC3":
            raise ValueError("expected float VEC3 face positions")
        if "bufferView" in a:
            yield from enumerate(values(a, a["count"], "<3f"))
        if "sparse" in a:
            s = a["sparse"]
            idx = s["indices"]
            fmt = {5121: "<B", 5123: "<H", 5125: "<I"}[idx["componentType"]]
            ids = (i for (i,) in values(idx, s["count"], fmt))
            yield from zip(ids, values(s["values"], s["count"], "<3f"), strict=True)

    def measure(name, eye_prefix):
        primitive = doc["meshes"][nodes[name]["mesh"]]["primitives"][0]
        rest = dict(vertices(primitive["attributes"]["POSITION"]))
        edges = []
        # Use the same iris column and 12 mm ball as the skin aperture test.
        # Track the same upper and lower vertices, including through closure.
        eyes = [nodes[f"{eye_prefix} eye {side}"]["translation"] for side in ("R", "L")]
        for eye in sorted(eyes):  # Same sign-of-X ordering as skin::eyes.
            column = [
                (y - eye[1], i)
                for i, (x, y, z) in rest.items()
                if abs(x - eye[0]) < 0.001
                and z < eye[2]
                and 0.0121 < dist(rest[i], eye) < 0.016
            ]
            top = min((y, i) for y, i in column if y > -0.001)
            bottom = max((y, i) for y, i in column if y < 0.001)
            edges.append((top[1], bottom[1]))

        def widths(at):
            y = lambda i: at.get(i, (0, 0, 0))[1]
            return [(y(top) - y(bottom)) * 1000 for top, bottom in edges]

        return [widths(rest)] + [
            widths(dict(vertices(m["POSITION"]))) for m in primitive["targets"]
        ]

    return {False: measure("face1", "face1"), True: measure("Veteran head", "Veteran")}


def aperture(model, weights):
    rest, *shapes = model
    return [
        rest[i] + sum(w * d[i] for w, d in zip(weights, shapes, strict=True))
        for i in range(2)
    ]
