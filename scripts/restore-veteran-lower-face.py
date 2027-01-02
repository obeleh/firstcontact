#!/usr/bin/env python3
"""Bring the veteran's lower face forward again, where the scan had it.

scripts/recess-veteran-jaw.py (archived, see scripts/ARCHIVED.md) pulled his cheeks, upper lip, mouth, chin
and front jaw 10.5 to 13.3 mm back to flatten his profile. Seen from the
front that narrowed and hollowed the lower face: the cheeks under the
eyes fell back into shade and the face read as pinched. Players see him
from the front and at three quarters, not in profile, and the face before
the recess read better there.

This moves every point the recess moved forward again by RESTORE of what
it moved. The recess weighted each point by where it stood before the
move, so the weight is found again by iterating back to that point. The
eyes, lids and nose (above y = 0.622) and the back of the head are not
touched. The mouth interior (scripts/add-mouth-interior.py) was fitted
to the scan's lips, not the recessed ones, so it stays where it is. The
rest normals and the ARKit shapes'
normal offsets in the moved region follow the new surface; the shapes'
point offsets are kept as they are.

    uv run -q --no-project --with numpy --with scipy python scripts/restore-veteran-lower-face.py

Rewrites assets/kit/torso.glb. Run it after scripts/repaint-lower-lid-rims.py.
A model already done is left as it is.
"""

import importlib.util
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, ROOT / path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


arkit = load("arkit", "scripts/add-arkit-shapes.py")
teeth = load("teeth", "scripts/shape-teeth.py")

MODEL = ROOT / "assets" / "kit" / "torso.glb"
FACE = "Veteran head"
MARK = "restoredLowerFace"
# The share of the recess that is taken back: 1 is the scan's own face.
RESTORE = 1.0


def smooth(x):
    t = np.clip(x, 0, 1)
    return t * t * (3 - 2 * t)


def welded_normals(points, triangles, groups):
    """Area-weighted vertex normals, shared by points at the same place."""
    a, b, c = points[triangles].transpose(1, 0, 2)
    face = np.cross(b - a, c - a)
    total = np.zeros_like(points)
    for indices in triangles.T:
        np.add.at(total, groups[indices], face)
    n = total[groups]
    return n / np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)


def pulled(x, y, z):
    """The recess's backward pull (metres, +Z) of a point that stood at
    (x, y, z) before it (scripts/recess-veteran-jaw.py)."""
    s = smooth
    weight = (
        s((0.621 - y) / 0.023)
        * s((y - 0.508) / 0.032)
        * s((-z - 0.040) / 0.068)
        * s((0.095 - np.abs(x)) / 0.045)
    )
    return (0.0105 + 0.0028 * s((0.600 - y) / 0.045)) * weight, weight


def restore(points):
    """Points moved forward by RESTORE of the recess that put them here."""
    x, y, z = points.T
    before = z.copy()
    for _ in range(40):
        dz, weight = pulled(x, y, before)
        before = z - dz
    out = points.copy()
    out[:, 2] = z - RESTORE * dz
    return out, weight


def main():
    glb = arkit.cars.Glb(MODEL)
    nodes = {n.get("name"): n for n in glb.doc["nodes"]}
    mesh = glb.doc["meshes"][nodes[FACE]["mesh"]]
    if mesh.get("extras", {}).get(MARK):
        print(f"{MODEL.name}: lower face already restored")
        return
    (prim,) = mesh["primitives"]
    names = mesh["extras"]["targetNames"]
    # Copies: the shapes below append to the buffer, which a live view of it
    # would stop from growing.
    pos = glb.view(prim["attributes"]["POSITION"]).copy()
    normal = glb.view(prim["attributes"]["NORMAL"]).copy()
    tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
    old = pos.astype(np.float64)
    new, weight = restore(old)
    groups = np.unique(np.round(old / 0.00002), axis=0, return_inverse=True)[1].ravel()
    # The rest normals follow the surface where it moved, as the recess
    # blended them, so the lids' sculpted normals above stay as they are.
    blend = smooth(weight / 0.05)[:, None]
    mixed = normal * (1.0 - blend) + welded_normals(new, tris, groups) * blend
    rest_normals = mixed / np.maximum(np.linalg.norm(mixed, axis=1, keepdims=True), 1e-12)
    # A shape's normal offsets change wherever the surface's normals do.
    turned = (
        np.linalg.norm(arkit.vertex_normals(new, tris) - arkit.vertex_normals(old, tris), axis=1)
        > 1e-6
    )
    shapes = 0
    for name, target in zip(names, prim.get("targets", [])):
        if "NORMAL" not in target:
            continue
        delta = teeth.sparse(glb, target["POSITION"])
        if not (np.linalg.norm(delta[turned], axis=1) > 1e-7).any():
            continue
        offsets = teeth.sparse(glb, target["NORMAL"])
        offsets[turned] = arkit.normals_delta(new, tris, delta, rest_normals)[turned]
        target["NORMAL"] = arkit.append_sparse(glb, offsets)
        shapes += 1
    glb.view(prim["attributes"]["POSITION"])[:] = new
    glb.view(prim["attributes"]["NORMAL"])[:] = rest_normals
    glb.doc["accessors"][prim["attributes"]["POSITION"]].update(
        min=new.min(0).tolist(), max=new.max(0).tolist()
    )
    mesh["extras"][MARK] = True
    arkit.compact(glb)
    glb.save(MODEL)
    gone = (new - old)[:, 2]
    print(
        f"{MODEL.name}: lower face forward by up to {-gone.min() * 1000:.1f} mm "
        f"({int((gone < -1e-6).sum())} points, {shapes} shapes' normals)"
    )


if __name__ == "__main__":
    main()
