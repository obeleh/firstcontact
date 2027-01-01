#!/usr/bin/env python3
"""Fit the existing veteran scan's lid margins, blink and pain shapes.

Run with numpy after arch-veteran-lids.py. Positions in head-frame metres.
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


def main():
    glb = cars.Glb(MODEL)
    doc = glb.doc
    nodes = {n.get("name"): n for n in doc["nodes"]}
    mesh = doc["meshes"][nodes["Veteran head"]["mesh"]]
    if mesh["extras"].get("fittedExpression"):
        return
    assert mesh["extras"]["archedLids"]
    prim = mesh["primitives"][0]
    position = prim["attributes"]["POSITION"]
    normal = prim["attributes"]["NORMAL"]
    blink, pain = (target["POSITION"] for target in prim["targets"])
    # These buffers belong to the veteran alone. Do not edit the rifleman.
    for other in doc["meshes"]:
        if other is mesh:
            continue
        for part in other["primitives"]:
            for attrs in [part["attributes"], *part.get("targets", [])]:
                assert not set(attrs.values()).intersection([position, normal, blink, pain])
    at, normals, shut, wince = map(glb.view, [position, normal, blink, pain])
    closed = at + shut
    for side in ("L", "R"):
        centre = np.array(nodes["Veteran eye " + side]["translation"])
        rel = at - centre
        u = rel[:, 0] * np.sign(centre[0])
        y, z = rel[:, 1], rel[:, 2]
        socket = smooth((.014 - np.abs(u))/.005) * smooth(-z/.007)
        upper = smooth((y + .004)/.005) * (1-smooth((y-.003)/.008))
        lower = smooth((y + .012)/.006) * (1-smooth((y+.005)/.004))
        # Fit the margin itself, not the vertices with the most travel
        # (those belong to the crease several mm above the opening).
        lift = .00215 * np.exp(-((u-.005)/.009)**2)
        angle = socket * (lift*upper + .00055*lower) / .012
        c, s = np.cos(angle), np.sin(angle)
        at[:, 1] = centre[1] + y*c - z*s
        at[:, 2] = centre[2] + z*c + y*s
        ny, nz = normals[:, 1:].copy().T
        normals[:, 1] = ny*c - nz*s
        normals[:, 2] = nz*c + ny*s
        # Cover the last sliver of cornea. Fade out at the orbital rim
        # so a blink doesn't haul the brow down with it.
        closed[:, 2] -= .0011 * socket * smooth((y+.009)/.004) * (1-smooth((y-.006)/.005))
        share = 1 - smooth((y-.005)/.005)
        mask = (np.abs(u)<.023) & (z<0) & (y>0)
        closed[mask] = at[mask] + (closed[mask]-at[mask])*share[mask, None]
    # Match the scan's normal weld tolerance after moving the margins.
    _, groups = np.unique(np.round(at / np.float32(.00002)), axis=0, return_inverse=True)
    groups = groups.ravel()
    summed = np.zeros_like(normals)
    np.add.at(summed, groups, normals)
    average = summed[groups]
    lengths = np.linalg.norm(average, axis=1)
    agree = (average * normals).sum(1) > .01
    normals[agree] = average[agree] / lengths[agree, None]
    shut[:] = closed - at

    # Compress the lips together. Lift one corner into the cheek,
    # including the moustache above it, and draw the jaw to that side.
    x, y, z = at.T
    front = smooth((-z-.087)/.035)
    lip = front * np.exp(-((y-.592)/.016)**2 - (x/.032)**4)
    corner = front * np.exp(-((x-.024)/.018)**2 - ((y-.597)/.021)**2)
    jaw = front * np.exp(-((y-.566)/.03)**2 - (x/.048)**2)
    wince[:, 1] += .0038*corner - .0021*np.tanh((y-.592)/.005)*lip + .0009*jaw
    wince[:, 0] += .002*jaw + .001*corner
    wince[:, 2] += .002*lip + .0015*corner
    for key in (position, normal, blink, pain):
        v = glb.view(key)
        doc["accessors"][key].update(min=v.min(0).tolist(), max=v.max(0).tolist())
    mesh["extras"]["fittedExpression"] = True
    glb.save(MODEL)


if __name__ == "__main__":
    main()
