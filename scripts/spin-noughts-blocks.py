#!/usr/bin/env python3
"""Turn the Embassy playground's noughts-and-crosses blocks on their axles (#813).

Each board in `assets/embassy-playground.glb` was a single mesh whose nine
blocks all stood upright, and the map blocked shots with one solid slab. This
one-shot migration:

* splits every block into its own mesh, centred on its axle;
* gives each block on each board its own node, turned about the axle to a
  seeded random angle, as if a child had spun it and it came to rest there;
* moves the top and bottom rails out so a block can turn without touching
  them, and stretches the inner trim strips to match;
* replaces the slab in `assets/maps/embassy.map.json` with the parts a shot
  can actually hit: one turned box per block, the rails, axles and collars.

The gaps between turned blocks stay open, so shots pass through them.

Run it once on the original layout: python3 scripts/spin-noughts-blocks.py
"""

import json
import math
import random
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GLB = ROOT / "assets/embassy-playground.glb"
MAP = ROOT / "assets/maps/embassy.map.json"
SEED = 813
BOARD_MESH = 2
ROWS = (0.708, 1.12, 1.532)
COLS = (-0.44, 0.0, 0.44)
# A block's body in board space, before it turns: thickness, height, width.
BODY = (0.228, 0.362, 0.376)
# Rails today: bottom tops out at 0.532, top starts at 1.708.
RAIL_LOW = (0.43, 0.532)
RAIL_HIGH = (1.708, 1.81)
STRIP = (0.488, 1.754)
CLEARANCE = 0.006
WOOD = 6965810

COMPONENT = {5120: "b", 5121: "B", 5122: "h", 5123: "H", 5125: "I", 5126: "f"}
WIDTH = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}


def read_glb(path):
    data = path.read_bytes()
    (length,) = struct.unpack_from("<I", data, 12)
    gltf = json.loads(data[20 : 20 + length])
    offset = 20 + length
    (blob_length,) = struct.unpack_from("<I", data, offset)
    return gltf, data[offset + 8 : offset + 8 + blob_length]


def read_accessor(gltf, blob, index):
    acc = gltf["accessors"][index]
    view = gltf["bufferViews"][acc["bufferView"]]
    fmt = COMPONENT[acc["componentType"]]
    width = WIDTH[acc["type"]]
    size = struct.calcsize(fmt)
    stride = view.get("byteStride") or size * width
    start = view.get("byteOffset", 0) + acc.get("byteOffset", 0)
    rows = []
    for i in range(acc["count"]):
        rows.append(struct.unpack_from(f"<{width}{fmt}", blob, start + i * stride))
    meta = {k: acc[k] for k in ("componentType", "type", "normalized") if k in acc}
    return meta, rows


def decode_primitive(gltf, blob, prim):
    attrs = {name: read_accessor(gltf, blob, i) for name, i in prim["attributes"].items()}
    _, indices = read_accessor(gltf, blob, prim["indices"])
    triangles = [tuple(indices[i][0] for i in range(k, k + 3)) for k in range(0, len(indices), 3)]
    return {"material": prim["material"], "attributes": attrs, "triangles": triangles}


def subset(prim, triangles, move=None):
    """A primitive holding only `triangles`, with positions passed through `move`."""
    used = sorted({v for tri in triangles for v in tri})
    remap = {old: new for new, old in enumerate(used)}
    attrs = {}
    for name, (meta, rows) in prim["attributes"].items():
        picked = [rows[v] for v in used]
        if name == "POSITION" and move:
            picked = [move(p) for p in picked]
        attrs[name] = (meta, picked)
    return {
        "material": prim["material"],
        "attributes": attrs,
        "triangles": [tuple(remap[v] for v in tri) for tri in triangles],
    }


def components(prim):
    """Group triangles into parts that share welded vertices."""
    positions = prim["attributes"]["POSITION"][1]
    weld = {}
    ids = [weld.setdefault(tuple(round(c, 4) for c in p), len(weld)) for p in positions]
    parent = list(range(len(weld)))

    def root(a):
        while parent[a] != a:
            parent[a] = parent[parent[a]]
            a = parent[a]
        return a

    for tri in prim["triangles"]:
        a, b, c = (root(ids[v]) for v in tri)
        parent[b] = a
        parent[root(c)] = a
    groups = {}
    for tri in prim["triangles"]:
        groups.setdefault(root(ids[tri[0]]), []).append(tri)
    parts = []
    for tris in groups.values():
        points = [positions[v] for v in {v for tri in tris for v in tri}]
        lo = [min(p[k] for p in points) for k in range(3)]
        hi = [max(p[k] for p in points) for k in range(3)]
        parts.append((tris, lo, hi))
    return parts


def encode(gltf, meshes):
    """Write every mesh into one fresh buffer, replacing views and accessors."""
    blob = bytearray()
    views, accessors = [], []

    def push(meta, rows, target, bounds=False):
        fmt = COMPONENT[meta["componentType"]]
        while len(blob) % 4:
            blob.append(0)
        start = len(blob)
        for row in rows:
            blob.extend(struct.pack(f"<{len(row)}{fmt}", *row))
        views.append({"buffer": 0, "byteOffset": start, "byteLength": len(blob) - start, "target": target})
        acc = dict(meta)
        acc.update(bufferView=len(views) - 1, count=len(rows))
        if bounds:
            acc["min"] = [min(r[k] for r in rows) for k in range(len(rows[0]))]
            acc["max"] = [max(r[k] for r in rows) for k in range(len(rows[0]))]
        accessors.append(acc)
        return len(accessors) - 1

    out = []
    for name, prims in meshes:
        encoded = []
        for prim in prims:
            attributes = {
                key: push(meta, rows, 34962, key == "POSITION")
                for key, (meta, rows) in prim["attributes"].items()
            }
            count = max((v for tri in prim["triangles"] for v in tri), default=0) + 1
            kind = 5123 if count <= 0xFFFF else 5125
            flat = [(v,) for tri in prim["triangles"] for v in tri]
            indices = push({"componentType": kind, "type": "SCALAR"}, flat, 34963)
            encoded.append({"attributes": attributes, "indices": indices, "material": prim["material"]})
        out.append({"name": name, "primitives": encoded})
    gltf["meshes"] = out
    gltf["bufferViews"] = views
    gltf["accessors"] = accessors
    while len(blob) % 4:
        blob.append(0)
    gltf["buffers"] = [{"byteLength": len(blob)}]
    return bytes(blob)


def write_glb(path, gltf, blob):
    text = json.dumps(gltf, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    total = 12 + 8 + len(text) + 8 + len(blob)
    path.write_bytes(
        struct.pack("<III", 0x46546C67, 2, total)
        + struct.pack("<II", len(text), 0x4E4F534A)
        + text
        + struct.pack("<II", len(blob), 0x004E4942)
        + blob
    )


def hull(points):
    pts = sorted(set(points))
    if len(pts) < 3:
        return pts

    def cross(o, a, b):
        return (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])

    lower, upper = [], []
    for p in pts:
        while len(lower) >= 2 and cross(lower[-2], lower[-1], p) <= 0:
            lower.pop()
        lower.append(p)
    for p in reversed(pts):
        while len(upper) >= 2 and cross(upper[-2], upper[-1], p) <= 0:
            upper.pop()
        upper.append(p)
    return lower[:-1] + upper[:-1]


def turned(polygon, angle, lift):
    c, s = math.cos(angle), math.sin(angle)
    return [(x * c - y * s, x * s + y * c + lift) for x, y in polygon]


def overlap(a, b, gap):
    """Separating-axis test on two convex polygons, with a required gap."""
    for poly in (a, b):
        for i, p in enumerate(poly):
            q = poly[(i + 1) % len(poly)]
            axis = (q[1] - p[1], p[0] - q[0])
            norm = math.hypot(*axis)
            axis = (axis[0] / norm, axis[1] / norm)
            pa = [x * axis[0] + y * axis[1] for x, y in a]
            pb = [x * axis[0] + y * axis[1] for x, y in b]
            if max(pa) + gap <= min(pb) or max(pb) + gap <= min(pa):
                return False
    return True


def quat_mul(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return (
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    )


def rotate(q, v):
    x, y, z, _ = quat_mul(quat_mul(q, (*v, 0.0)), (-q[0], -q[1], -q[2], q[3]))
    return (x, y, z)


def main():
    gltf, blob = read_glb(GLB)
    if any("block" in node.get("name", "") for node in gltf["nodes"]):
        sys.exit("the blocks are already split; restore the original GLB to run again")
    meshes = []
    for mesh in gltf["meshes"]:
        meshes.append((mesh.get("name"), [decode_primitive(gltf, blob, p) for p in mesh["primitives"]]))
    names = [m["name"] for m in gltf["materials"]]
    board = meshes[BOARD_MESH][1]

    cells = {(r, c): [] for r in range(3) for c in range(3)}
    frame = []
    reach = 0.0
    outline = []
    for prim in board:
        material = names[prim["material"]]
        keep, rails, strips = [], [], []
        for tris, lo, hi in components(prim):
            mid = [(a + b) / 2 for a, b in zip(lo, hi)]
            if material.startswith("UV stabilised") and abs(mid[2]) < 0.7:
                r = min(range(3), key=lambda i: abs(ROWS[i] - mid[1]))
                c = min(range(3), key=lambda i: abs(COLS[i] - mid[2]))
                cells[(r, c)].extend(tris)
            elif (lo[1] >= RAIL_LOW[0] - 0.05 and hi[1] <= RAIL_LOW[1] + 0.01) or (
                lo[1] >= RAIL_HIGH[0] - 0.05 and hi[1] <= RAIL_HIGH[1] + 0.01 and lo[1] > 1.7
            ):
                rails.extend(tris)
            elif abs(lo[1] - STRIP[0]) < 0.01 and abs(hi[1] - STRIP[1]) < 0.01:
                strips.extend(tris)
            else:
                keep.extend(tris)
        frame.append((prim, keep, rails, strips))
        if material.startswith("UV stabilised"):
            positions = prim["attributes"]["POSITION"][1]
            for (r, c), tris in cells.items():
                for v in {v for tri in tris for v in tri}:
                    x, y, _ = positions[v]
                    point = (x, y - ROWS[r])
                    outline.append(point)
                    reach = max(reach, math.hypot(*point))
    box = [(sx * BODY[0] / 2, sy * BODY[1] / 2) for sx in (-1, 1) for sy in (-1, 1)]
    shape = hull([(round(x, 4), round(y, 4)) for x, y in outline] + box)
    reach = max(reach, math.hypot(BODY[0] / 2, BODY[1] / 2))
    low_shift = ROWS[0] - reach - CLEARANCE - RAIL_LOW[1]
    high_shift = ROWS[2] + reach + CLEARANCE - RAIL_HIGH[0]
    rail_low = (RAIL_LOW[0] + low_shift, RAIL_LOW[1] + low_shift)
    rail_high = (RAIL_HIGH[0] + high_shift, RAIL_HIGH[1] + high_shift)
    strip = (STRIP[0] + low_shift, STRIP[1] + high_shift)

    def stretch(p):
        t = (p[1] - STRIP[0]) / (STRIP[1] - STRIP[0])
        return (p[0], strip[0] + t * (strip[1] - strip[0]), p[2])

    frame_prims = []
    for prim, keep, rails, strips in frame:
        positions = prim["attributes"]["POSITION"][1]
        moved = dict(prim)
        moved["attributes"] = dict(prim["attributes"])
        rows = list(positions)
        for tri in rails:
            for v in tri:
                x, y, z = positions[v]
                rows[v] = (x, y + (low_shift if y < 1 else high_shift), z)
        for tri in strips:
            for v in tri:
                rows[v] = stretch(positions[v])
        moved["attributes"]["POSITION"] = (prim["attributes"]["POSITION"][0], rows)
        tris = keep + rails + strips
        if tris:
            frame_prims.append(subset(moved, tris))
    poly = next(p for p in board if names[p["material"]].startswith("UV stabilised"))
    block_meshes = []
    for (r, c), tris in sorted(cells.items()):
        centre = (0.0, ROWS[r], COLS[c])
        block_meshes.append(
            (
                f"Noughts and crosses block {r}{c}",
                [subset(poly, tris, lambda p, o=centre: tuple(a - b for a, b in zip(p, o)))],
            )
        )
    meshes[BOARD_MESH] = ("Noughts and crosses frame", frame_prims)
    first_block = len(meshes)
    meshes.extend(block_meshes)

    floor = [(-1.0, rail_low[1] - 1.0), (1.0, rail_low[1] - 1.0), (1.0, rail_low[1]), (-1.0, rail_low[1])]
    ceiling = [(-1.0, rail_high[0]), (1.0, rail_high[0]), (1.0, rail_high[0] + 1.0), (-1.0, rail_high[0] + 1.0)]
    boards = [i for i, n in enumerate(gltf["nodes"]) if n.get("mesh") == BOARD_MESH]
    nodes = list(gltf["nodes"])
    roots = list(gltf["scenes"][0]["nodes"])
    placed = []
    rng = random.Random(SEED)
    for b in boards:
        node = nodes[b]
        node["name"] = node["name"] + " frame"
        spin = node.get("rotation", [0.0, 0.0, 0.0, 1.0])
        origin = node.get("translation", [0.0, 0.0, 0.0])
        angles = {}
        for r in range(3):
            for c in range(3):
                for _ in range(10_000):
                    angle = rng.uniform(0.0, 2.0 * math.pi)
                    outline_here = turned(shape, angle, ROWS[r])
                    if overlap(outline_here, floor, CLEARANCE) or overlap(outline_here, ceiling, CLEARANCE):
                        continue
                    below = angles.get((r - 1, c))
                    if below is not None and overlap(outline_here, turned(shape, below, ROWS[r - 1]), CLEARANCE):
                        continue
                    break
                else:
                    sys.exit(f"no room to turn block {r}{c}")
                angles[(r, c)] = angle
                turn = (0.0, 0.0, math.sin(angle / 2), math.cos(angle / 2))
                offset = rotate(spin, (0.0, ROWS[r], COLS[c]))
                nodes.append(
                    {
                        "name": f"{node['name'][: -len(' frame')]} block {r}{c}",
                        "mesh": first_block + r * 3 + c,
                        "translation": [round(a + o, 6) for a, o in zip(origin, offset)],
                        "rotation": [round(v, 6) for v in quat_mul(spin, turn)],
                    }
                )
                roots.append(len(nodes) - 1)
                placed.append((origin, spin, r, c, angle))
    gltf["nodes"] = nodes
    gltf["scenes"][0]["nodes"] = roots
    write_glb(GLB, gltf, encode(gltf, meshes))

    level = json.loads(MAP.read_text())
    model = next(m for m in level["models"] if m["name"] == "playground")
    base = model["pos"]

    def world(origin, spin, local):
        offset = rotate(spin, local)
        return [round(b + o + d, 4) for b, o, d in zip(base, origin, offset)]

    def solid(name, pos, size, rot=(0.0, 0.0, 0.0, 1.0)):
        return {
            "name": name,
            "pos": pos,
            "size": [round(s, 4) for s in size],
            "rot": [round(v, 6) for v in rot],
            "color": WOOD,
            "collision_only": True,
        }

    slabs = []
    for b in boards:
        origin = nodes[b]["translation"]
        slabs.append([round(a + o, 3) for a, o in zip(base, origin)])
    kept = []
    for s in level["solids"]:
        pos = [round(p, 3) for p in s["pos"]]
        is_slab = any(abs(pos[0] - x) < 1e-3 and abs(pos[2] - z) < 1e-3 for x, _, z in slabs)
        if is_slab and s["size"] == [0.139, 1.337, 1.579]:
            continue
        kept.append(s)
    added = []
    for b in boards:
        origin = nodes[b]["translation"]
        spin = nodes[b].get("rotation", [0.0, 0.0, 0.0, 1.0])
        for lo, hi in (rail_low, rail_high):
            added.append(solid("wood", world(origin, spin, (0.0, (lo + hi) / 2, 0.0)), (0.132, hi - lo, 1.484)))
        for z in (-0.703, 0.703):
            added.append(
                solid("wood", world(origin, spin, (0.0, sum(strip) / 2, z)), (0.12, strip[1] - strip[0], 0.046))
            )
        for y in ROWS:
            added.append(solid("metal", world(origin, spin, (0.0, y, 0.0)), (0.048, 0.048, 1.46)))
            for z in (-0.631, -0.249, -0.191, 0.191, 0.249, 0.631):
                added.append(solid("metal", world(origin, spin, (0.0, y, z)), (0.136, 0.144, 0.03)))
    for origin, spin, r, c, angle in placed:
        turn = (0.0, 0.0, math.sin(angle / 2), math.cos(angle / 2))
        added.append(solid("wood", world(origin, spin, (0.0, ROWS[r], COLS[c])), BODY, quat_mul(spin, turn)))
    removed = len(level["solids"]) - len(kept)
    level["solids"] = kept + added
    MAP.write_text(json.dumps(level, separators=(",", ":"), ensure_ascii=False) + "\n")
    print(f"block reach {reach:.3f} m; rails moved {low_shift:+.3f} / {high_shift:+.3f} m")
    print(f"{len(placed)} blocks turned; {len(added)} solids replace {removed}")


if __name__ == "__main__":
    main()
