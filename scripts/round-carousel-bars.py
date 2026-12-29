#!/usr/bin/env python3
"""Bend the Embassy carousel's grab bars round instead of kinking them.

The playground model draws each of the carousel's four grab bars as a
ten-sided tube through 24 rings, with only one or two rings in each bend, so
the corners read as kinks. This takes each bar's centre line, rounds it with
corner cutting, keeps rings only where the line turns or runs long, and sweeps
a 20-sided tube of the same radius and colour along it. Bars that were
already rebuilt have no ten-sided rings left, so it is safe to repeat.

    python3 scripts/round-carousel-bars.py

Rewrites assets/embassy-playground.glb. Needs numpy.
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


cars = load("cars", "scripts/make-street-cars.py")
hubs = load("hubs", "scripts/smooth-playground-hubs.py")

MODEL = ROOT / "assets" / "embassy-playground.glb"
OLD_SIDES, SIDES = 10, 20


def bar_rings(points):
    """Ring centres and radius when `points` is a ten-sided tube, else None."""
    if len(points) % OLD_SIDES or len(points) < 10 * OLD_SIDES:
        return None
    rings = points.reshape(-1, OLD_SIDES, 3)
    centres = rings.mean(1)
    r = np.linalg.norm(rings - centres[:, None], axis=2)
    # Hubs and collars are short ring stacks; a bar runs over a metre.
    if r.std(1).max() > 1e-3 or np.linalg.norm(np.diff(centres, axis=0), axis=1).sum() < 1.0:
        return None
    return centres, float(r.mean())


def rounded(line, passes=4):
    """Chaikin corner cutting with fixed ends."""
    for _ in range(passes):
        a, b = line[:-1], line[1:]
        cut = np.empty((2 * len(a), 3))
        cut[0::2] = 0.75 * a + 0.25 * b
        cut[1::2] = 0.25 * a + 0.75 * b
        line = np.vstack([line[:1], cut, line[-1:]])
    return line


def thinned(line, turn=np.radians(5), run=0.12):
    """Keep a point where the line has turned or run far since the last one."""
    keep = [0]
    for i in range(1, len(line) - 1):
        d0 = line[i] - line[keep[-1]]
        d1 = line[i + 1] - line[i]
        cos = np.dot(d0, d1) / (np.linalg.norm(d0) * np.linalg.norm(d1) + 1e-12)
        if np.arccos(np.clip(cos, -1, 1)) > turn or np.linalg.norm(d0) > run:
            keep.append(i)
    keep.append(len(line) - 1)
    return line[keep]


def tube(line, radius):
    """Sweep a ring along `line` with parallel-transported frames."""
    tangents = np.gradient(line, axis=0)
    tangents /= np.linalg.norm(tangents, axis=1, keepdims=True)
    side = np.cross(tangents[0], [0.0, 1.0, 0.0] if abs(tangents[0][1]) < 0.9 else [1.0, 0.0, 0.0])
    side /= np.linalg.norm(side)
    t = np.linspace(0, 2 * np.pi, SIDES, endpoint=False)
    pos, nrm = [], []
    for c, tan in zip(line, tangents):
        side = side - np.dot(side, tan) * tan
        side /= np.linalg.norm(side)
        up = np.cross(tan, side)
        ring = np.cos(t)[:, None] * side + np.sin(t)[:, None] * up
        pos.append(c + radius * ring)
        nrm.append(ring)
    idx = []
    for k in range(len(line) - 1):
        for i in range(SIDES):
            j = (i + 1) % SIDES
            a, b, c, d = k * SIDES + i, k * SIDES + j, (k + 1) * SIDES + j, (k + 1) * SIDES + i
            idx += [a, b, c, a, c, d]
    pos, nrm, idx = np.concatenate(pos), np.concatenate(nrm), np.array(idx).reshape(-1, 3)
    # Outward winding.
    p = pos[idx[0]]
    if np.dot(np.cross(p[1] - p[0], p[2] - p[0]), nrm[idx[0][0]]) < 0:
        idx = idx[:, ::-1]
    return pos.astype(np.float32), nrm.astype(np.float32), idx.ravel()


def main():
    glb = cars.Glb(MODEL)
    doc = glb.doc
    node = next(n for n in doc["nodes"] if n.get("name") == "Carousel")
    changed = 0
    for prim in doc["meshes"][node["mesh"]]["primitives"]:
        if doc["materials"][prim["material"]]["name"] != "Enamel":
            continue
        attrs = prim["attributes"]
        pos = glb.view(attrs["POSITION"]).copy()
        nrm = glb.view(attrs["NORMAL"]).copy()
        col = glb.view(attrs["COLOR_0"]).copy()
        tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
        drop = np.zeros(len(pos), bool)
        new_pos, new_nrm, new_col, new_idx = [pos], [nrm], [col], []
        count = len(pos)
        for piece in hubs.pieces(pos, tris):
            piece = np.sort(piece)
            found = bar_rings(pos[piece].astype(np.float64))
            if found is None:
                continue
            centres, radius = found
            p, n, i = tube(thinned(rounded(centres)), radius)
            new_pos.append(p)
            new_nrm.append(n)
            new_col.append(np.tile(col[piece[0]], (len(p), 1)))
            new_idx.append(i + count)
            count += len(p)
            drop[piece] = True
            changed += 1
        if not new_idx:
            continue
        keep = tris[~drop[tris].any(1)].reshape(-1)
        indices = np.concatenate([keep] + new_idx)
        index_type = np.uint16 if count < 65536 else np.uint32
        prim["attributes"] = {
            "POSITION": glb.append(np.concatenate(new_pos).astype(np.float32), cars.ARRAY, "VEC3"),
            "NORMAL": glb.append(np.concatenate(new_nrm).astype(np.float32), cars.ARRAY, "VEC3"),
            "COLOR_0": glb.append(np.concatenate(new_col).astype(np.uint16), cars.ARRAY, "VEC4", normalized=True),
        }
        prim["indices"] = glb.append(indices.astype(index_type), cars.ELEMENTS, "SCALAR")
    if changed:
        glb.save(MODEL)
    print(f"rounded {changed} carousel grab bars")


if __name__ == "__main__":
    main()
