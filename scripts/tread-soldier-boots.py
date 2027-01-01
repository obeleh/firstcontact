#!/usr/bin/env python3
"""Cut a waist and opposing banks of tread into the existing boot (numpy).

Keep the lugs in the rubber primitive so the same toe morph drives them
and the rest of the outsole. Ground and ankle heights are unchanged.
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
MODEL = cars.ROOT / "assets/kit/shin.glb"


def main():
    glb = cars.Glb(MODEL)
    node = next(n for n in glb.doc["nodes"] if n["name"] == "shin_272821")
    if node["extras"].get("lugged"):
        return
    node["extras"]["lugged"] = True
    prim = glb.doc["meshes"][node["mesh"]]["primitives"][0]
    attrs = prim["attributes"]
    pos, color = (glb.view(attrs[k]).copy() for k in ("POSITION", "COLOR_0"))
    faces = glb.view(prim["indices"]).reshape(-1, 3).copy()
    assert len(pos) == 7 * 40 and np.allclose(pos[:40, 1], -.456)
    # Recess the web between lugs, more deeply in the waist of the foot.
    depth = np.clip((-.428 - pos[:, 1]) / .028, 0, 1)
    arch = np.exp(-((pos[:, 2] + .015) / .019)**2)
    pos[:, 1] += depth * (.0055 + .008 * arch)
    pos[:, 0] *= 1 - .13 * arch * depth
    color *= (1 - .52 * depth[:, None])

    # The old cap fans connected heel and toe directly. Bridge opposite
    # sides of each transverse row instead, so no triangle spans the flex.
    triangles = faces[(faces//40).min(1) != (faces//40).max(1)].tolist()
    for ring in (0, 240):
        for j in range(-10, 10):
            a, b, c, d = [ring + i % 40 for i in (j, j+1, 20-j, 19-j)]
            for tri in ([a, b, c], [c, b, d]):
                if len(set(tri)) == 3:
                    triangles.append(tri if ring == 0 else tri[::-1])
    vertices, shades = pos.tolist(), color.tolist()

    def lug(x0, x1, z, half, rake, sign):
        # Clipped corners and a small bevel around the wearing face.
        first = len(vertices)
        for level, inset, shade in [(-.441, 0, .35), (-.4545, 0, .72), (-.456, .0014, 1.)]:
            a, b, h = x0+inset, x1-inset, half-inset
            for x, dz in [(a, -h+.002), (a+.002, -h), (b-.002, -h), (b, -h+.002),
                          (b, h-.002), (b-.002, h), (a+.002, h), (a, h-.002)]:
                vertices.append([sign*x, level, z + dz + rake*(x-x0)])
                shades.append([shade]*3)
        tris = []
        for start in [first, first+8]:
            for i in range(8):
                a, b = start+i, start+(i+1)%8
                tris.extend([[a, b, a+8], [a+8, b, b+8]])
        for i in range(1, 7):
            tris.append([first+16, first+16+i, first+17+i])
        triangles.extend(t if sign > 0 else t[::-1] for t in tris)

    for sign in (-1, 1):
        for z, width in [(-.166, .026), (-.145, .039), (-.124, .046),
                         (-.103, .049), (-.082, .051), (-.061, .051),
                         (-.040, .05), (.012, .048), (.033, .044), (.054, .034)]:
            rake = .24 if z < 0 else -.24
            if width < .036:
                lug(.003, width, z, .008, rake, sign)
            else:
                lug(.003, .021, z, .008, rake, sign)
                lug(.026, width, z + .021*rake, .008, -rake, sign)

    v, f = np.array(vertices), np.array(triangles)
    a, b, c = v[f].transpose(1, 0, 2)
    n = np.zeros_like(v)
    normals = np.cross(b-a, c-a)
    for col in f.T:
        np.add.at(n, col, normals)
    n /= np.linalg.norm(n, axis=1, keepdims=True)
    for key, values in [("POSITION", v), ("NORMAL", n), ("COLOR_0", shades)]:
        attrs[key] = glb.append(np.asarray(values, np.float32), 34962, "VEC3")
    prim["indices"] = glb.append(f.flatten().astype(np.uint32), 34963, "SCALAR")
    pieces.prune(glb)
    glb.save(MODEL)


if __name__ == "__main__":
    main()
