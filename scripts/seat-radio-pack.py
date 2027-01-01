#!/usr/bin/env python3
"""Restore the pack body lost when trimming the rigid jacket. Run once with numpy.

Keep webbing, clasps, hose and loop in their existing primitives. Both
colourways share the new geometry and use the existing ripstop material.
All dimensions in the chest joint's frame, metres.
"""
import importlib.util
from pathlib import Path

import numpy as np


def load(file):
    spec = importlib.util.spec_from_file_location(file, Path(__file__).with_name(file))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


cars = load("make-street-cars.py")
pieces = load("glb-pieces.py")
MODEL = cars.ROOT / "assets/kit/torso.glb"


def pack():
    """Rounded, compressed ripstop panels and slings. +Z points backwards."""
    vertices, triangles, colors = [], [], []

    def cushion(centre, size, radius, dye, yaw=0):
        # Welded bevel along each edge, with normals continuous around corners.
        half = np.array(size) / 2
        core = half - radius
        c, s = np.cos(yaw), np.sin(yaw)
        rotation = np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]])
        weld = {}

        def corner(key):
            if key not in weld:
                offset = half * np.sign(key)
                offset[np.abs(key) == 1] = (core * np.sign(key))[np.abs(key) == 1]
                delta = offset - np.clip(offset, -core, core)
                p = offset - delta + radius * delta / np.linalg.norm(delta)
                weld[key] = len(vertices)
                vertices.append(centre + rotation @ p)
                colors.append(np.array([0.153, 0.175, 0.121]) * dye)
            return weld[key]

        for axis in range(3):
            for sign in (-1, 1):
                grid = np.array([[corner(tuple(np.roll([sign * 2, i, j], axis)))
                                  for j in (-2, -1, 1, 2)] for i in (-2, -1, 1, 2)])
                if sign < 0:
                    grid = grid[::-1]
                for i in range(3):
                    for j in range(3):
                        (a, b), (c, d) = grid[i:i+2, j:j+2]
                        triangles.extend([(a, c, b), (b, c, d)])

    cushion([0, .304, .169], [.205, .228, .106], .023, .72)
    cushion([0, .401, .168], [.213, .041, .103], .015, .96)
    for side in (-1, 1):
        # Cinch the lower corners forward to the sides of the vest.
        for y in (.238, .338):
            cushion([side*.122, y, .151], [.031, .027, .166], .005, 1.12, -side*.48)
            cushion([side*.141, y, .136], [.018, .035, .031], .004, .36, -side*.48)
        # Doubled webbing and two bartacks below each handle end.
        cushion([side*.062, .397, .197], [.032, .063, .035], .009, .65)
        for y in (.409, .416):
            cushion([side*.062, y, .215], [.029, .003, .003], .001, 1.65)
    v, f = np.array(vertices), np.array(triangles)
    a, b, c = v[f].transpose(1, 0, 2)
    normal = np.cross(b-a, c-a)
    n = np.zeros_like(v)
    for col in f.T:
        np.add.at(n, col, normal)
    n /= np.linalg.norm(n, axis=1, keepdims=True)
    uv = np.stack((v[:, 0] + v[:, 2], v[:, 1] - v[:, 2]), axis=1) * 4
    return v, n, uv, np.array(colors), f


def main():
    glb = cars.Glb(MODEL)
    doc = glb.doc
    nodes = {n.get("name"): n for n in doc["nodes"]}

    def part(name):
        return doc["meshes"][nodes[name]["mesh"]]["primitives"][0]

    mark = nodes["Comms and webbing0"].setdefault("extras", {})
    if mark.get("seatedPack"):
        return
    mark["seatedPack"] = True
    # Seat all three layers of fittings by the same amount. Leave the
    # shoulder hose fixed at the front. Flatten the nape's stacked welts.
    for name in ("torso_34362c0", "torso_2325280", "Comms and webbing0", "carrier"):
        key = part(name)["attributes"]["POSITION"]
        p = glb.view(key)
        x, y, z = p.T
        if name == "carrier":
            back = np.clip((z - .035) / .055, 0, 1)
            y -= back * (.013 + .44 * (y - .47))
            z -= .014 * back
        else:
            if name == "torso_34362c0":
                # Turn the upper two strap ends down onto the lid.
                strap = (z > .18) & (y > .45)
                y[strap] -= .046
            if name == "Comms and webbing0":
                handle = (np.abs(x) < .074) & (y > .36) & (z > .185) & (z < .23)
                assert handle.sum() == 48
                y += handle * np.clip((y - .364) / .063, 0, 1) * (.023 + .07*x)
                z += handle * .02
            z -= .033 * np.clip((z - .12) / .065, 0, 1)
        doc["accessors"][key].update(min=p.min(0).tolist(), max=p.max(0).tolist())
        del p, x, y, z

    body, normals, uv, colors, triangles = pack()
    base = part("Comms and webbing0")
    count = doc["accessors"][base["attributes"]["POSITION"]]["count"]
    faces = np.concatenate([glb.view(base["indices"]).reshape(-1), triangles.flatten() + count])
    index = glb.append(faces.astype(np.uint32), 34963, "SCALAR")
    for name, tint in (("Comms and webbing0", 1), ("Veteran 18", [1.93, 1.15, .72])):
        prim = part(name)
        prim["indices"] = index
        attrs = prim["attributes"]
        for key, extra in (("POSITION", body), ("NORMAL", normals), ("TEXCOORD_0", uv),
                           ("COLOR_0", colors * tint)):
            if prim is not base and key != "COLOR_0":
                attrs[key] = base["attributes"][key]
                continue
            accessor = doc["accessors"][attrs[key]]
            if key == "TEXCOORD_0":
                offset = doc["bufferViews"][accessor["bufferView"]]["byteOffset"]
                old = np.frombuffer(glb.bin, "<f4", count*2, offset).reshape(-1, 2).copy()
            else:
                old = glb.view(attrs[key]).copy()
            data = np.vstack([old, extra]).astype(np.float32)
            attrs[key] = glb.append(data, 34962, accessor["type"])
    pieces.prune(glb)
    glb.save(MODEL)


if __name__ == "__main__":
    main()
