#!/usr/bin/env python3
"""Add the veteran's closed-lid and combined blink/wince correctives.

Run with numpy on the fitted torso.glb after fit-veteran-expression.py.
Lengths are in metres in the scan's head frame.
"""
import importlib.util
from pathlib import Path

import numpy as np

spec = importlib.util.spec_from_file_location("cars", Path(__file__).with_name("make-street-cars.py"))
cars = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cars)
MODEL = cars.ROOT / "assets/kit/torso.glb"


def smooth(x):
    t = np.clip(x, 0, 1)
    return t*t*(3 - 2*t)


def lids(rest, closed, centre, squeeze):
    """Wrap both margins on one surface. Keep their order through the blink."""
    x, y, z = (rest - centre).T
    # The scanned upper and lower margins travel past one another when
    # blink and brow compression add. Reparameterize the skin over the
    # ball, compressing the painted sclera to a narrow curved lash line.
    arc = np.minimum((x/.012)**2, 1.)
    seam = -.0036 + .0021*arc + .0013*squeeze
    h = np.interp(y, [-.012, -.008, -.0055, .0038, .006, .008, .010],
                  [-.012, -.007, -.0042, -.0035, -.0012, .0045, .010])
    h += (seam + .0036) * smooth((y+.012)/.006) * smooth((.010-y)/.004)
    # A shallow groove at the meeting line and a second one where the
    # upper lid folds back under the brow. Preserve corneal clearance.
    r = h - seam
    depth = np.sqrt(np.maximum(.0137**2 - x*x*.68 - h*h*.78, 0))
    depth += .0007*np.exp(-((r-.0016)/.0015)**2)
    depth -= .00065*np.exp(-(r/.00055)**2) + .0007*np.exp(-((r-.006)/.0014)**2)
    weight = smooth((.015-np.abs(x))/.005)*smooth(-z/.008)
    weight *= smooth((y+.012)/.005)*smooth((.010-y)/.003)
    closed[:, 1] += weight * (centre[1] + h - closed[:, 1])
    closed[:, 2] += weight * (centre[2] - depth - closed[:, 2])
    return weight


def normals(points, triangles, groups):
    a, b, c = points[triangles].transpose(1, 0, 2)
    face = np.cross(b-a, c-a)
    total = np.zeros_like(points)
    for indices in triangles.T:
        np.add.at(total, groups[indices], face)
    n = total[groups]
    return n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)


def main():
    glb = cars.Glb(MODEL)
    doc = glb.doc
    nodes = {n.get("name"): n for n in doc["nodes"]}
    mesh = doc["meshes"][nodes["Veteran head"]["mesh"]]
    names = mesh["extras"]["targetNames"]
    if "squeeze" in names:
        return
    assert mesh["extras"]["fittedExpression"] and names == ["blink", "wince"]
    prim, = mesh["primitives"]
    rest, normal = (glb.view(prim["attributes"][k]) for k in ("POSITION", "NORMAL"))
    blink, pain = (glb.view(t["POSITION"]) for t in prim["targets"])
    # Raise one cheek into the eye, tighten the upper lip on that side
    # and pull the opposing corner down. Keep the centre compressed.
    x, y, z = rest.T
    front = smooth((-z-.09)/.025)
    cheek = front*np.exp(-((x-.033)/.022)**2 - ((y-.61)/.025)**2)
    corner = front*np.exp(-((x+.023)/.015)**2 - ((y-.592)/.016)**2)
    pain[:, 1] += .0055*cheek - .005*corner
    pain[:, 0] += .002*cheek - .002*corner
    pain[:, 2] -= .002*cheek

    shut = rest + blink
    combined = shut + pain
    mask = np.zeros(len(rest))
    for side in ("L", "R"):
        centre = np.array(nodes["Veteran eye " + side]["translation"])
        mask += lids(rest, shut, centre, 0.)
        lids(rest, combined, centre, 1.)
    blink[:] = shut - rest
    for target in prim["targets"]:
        acc = target["POSITION"]
        data = glb.view(acc)
        doc["accessors"][acc].update(min=data.min(0).tolist(), max=data.max(0).tolist())

    # Morph normals with the folds. Weld split UV vertices at bind time
    # so opposing surfaces don't weld together as the eye closes.
    tri = glb.view(prim["indices"]).reshape(-1, 3)
    groups = np.unique(np.round(rest/.00002), axis=0, return_inverse=True)[1].ravel()
    def delta(p):
        return (normals(p, tri, groups) - normal) * mask[:, None]

    def append(v):
        return glb.append(v.astype(np.float32), 34962, "VEC3")

    glb.bin = glb.bin.copy()  # detach the exported numpy views before appending
    shut_normal = delta(shut)
    prim["targets"][0]["NORMAL"] = append(shut_normal)
    prim["targets"].append({
        "POSITION": append(combined - (shut + pain)),
        "NORMAL": append(delta(combined) - shut_normal),
    })
    mesh["weights"].append(0.)
    names.append("squeeze")
    glb.save(MODEL)


if __name__ == "__main__":
    main()
