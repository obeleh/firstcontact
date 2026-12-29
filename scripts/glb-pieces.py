"""Shared helpers for scripts that edit the Embassy's binary glTF models.

Loaded by path with importlib, next to scripts/make-street-cars.py.
"""

import numpy as np


def pieces(pos, tris):
    """Vertex groups joined by triangles or by sharing a position."""
    parent = np.arange(len(pos))

    def root(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    def join(a, b):
        ra, rb = root(a), root(b)
        if ra != rb:
            parent[ra] = rb

    seen = {}
    for i, p in enumerate(map(tuple, pos.round(4))):
        if p in seen:
            join(i, seen[p])
        else:
            seen[p] = i
    for a, b, c in tris:
        join(a, b)
        join(b, c)
    groups = {}
    for i in range(len(pos)):
        groups.setdefault(root(i), []).append(i)
    return [np.array(g) for g in groups.values()]


def compact(glb):
    """Drop buffer data that no accessor or image refers to any more."""
    doc = glb.doc
    used = sorted(
        {a["bufferView"] for a in doc["accessors"]}
        | {i["bufferView"] for i in doc.get("images", []) if "bufferView" in i}
    )
    remap = {}
    out = bytearray()
    views = []
    for old in used:
        v = dict(doc["bufferViews"][old])
        start = v.get("byteOffset", 0)
        chunk = glb.bin[start : start + v["byteLength"]]
        while len(out) % 4:
            out.append(0)
        v["byteOffset"] = len(out)
        out += chunk
        remap[old] = len(views)
        views.append(v)
    for a in doc["accessors"]:
        a["bufferView"] = remap[a["bufferView"]]
    for i in doc.get("images", []):
        if "bufferView" in i:
            i["bufferView"] = remap[i["bufferView"]]
    doc["bufferViews"] = views
    glb.bin = out
