#!/usr/bin/env python3
"""Derive the Embassy's Main Street sedan, taxi and van from finished models.

The parked vehicles were built from map boxes and cylinders: disc wheels,
stuck-on door seams and box glass. The sedan and taxi now reuse the saloon from
Joe's Garage (assets/garage-car.glb) with their own paint; the taxi also gets a
roof sign. The van is the parcel van (assets/embassy-parcel-van.glb) in white.

    python3 scripts/make-street-cars.py

Writes assets/embassy-sedan.glb, assets/embassy-taxi.glb and
assets/embassy-van.glb. Gives assets/embassy-parcel-van.glb and
assets/embassy-fire-engine.glb clean number plates, takes the hinge straps
off the inside of the parcel van's open rear doors and stops the door straps
at the door edge, clear of the tail lamps. Safe to repeat. Needs numpy.
Run scripts/upholster-vehicle-seats.py afterwards for the seats and glass.
"""

import json
import struct
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "assets" / "garage-car.glb"
VAN = ROOT / "assets" / "embassy-parcel-van.glb"

FLOAT, U16, U32 = 5126, 5123, 5125
ARRAY, ELEMENTS = 34962, 34963


def srgb_to_linear(c):
    c = np.asarray(c, dtype=np.float64)
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


class Glb:
    def __init__(self, path):
        data = path.read_bytes()
        json_len = struct.unpack_from("<I", data, 12)[0]
        self.doc = json.loads(data[20 : 20 + json_len])
        start = 20 + json_len
        bin_len = struct.unpack_from("<I", data, start)[0]
        self.bin = bytearray(data[start + 8 : start + 8 + bin_len])

    def view(self, accessor):
        a = self.doc["accessors"][accessor]
        v = self.doc["bufferViews"][a["bufferView"]]
        dtype = {FLOAT: np.float32, U16: np.uint16, U32: np.uint32}[a["componentType"]]
        width = {"SCALAR": 1, "VEC3": 3, "VEC4": 4}[a["type"]]
        offset = v.get("byteOffset", 0) + a.get("byteOffset", 0)
        return np.frombuffer(
            self.bin, dtype, a["count"] * width, offset
        ).reshape(-1, width)

    def append(self, array, target, kind, normalized=False):
        """Append an array as a new buffer view and accessor; return its index."""
        while len(self.bin) % 4:
            self.bin.append(0)
        raw = np.ascontiguousarray(array).tobytes()
        self.doc["bufferViews"].append(
            {"buffer": 0, "byteOffset": len(self.bin), "byteLength": len(raw), "target": target}
        )
        self.bin += raw
        comp = {np.float32: FLOAT, np.uint16: U16, np.uint32: U32}[array.dtype.type]
        acc = {
            "bufferView": len(self.doc["bufferViews"]) - 1,
            "componentType": comp,
            "count": int(array.shape[0]),
            "type": kind,
        }
        if normalized:
            acc["normalized"] = True
        if kind == "VEC3" and comp == FLOAT:
            acc["min"] = array.min(0).tolist()
            acc["max"] = array.max(0).tolist()
        self.doc["accessors"].append(acc)
        return len(self.doc["accessors"]) - 1

    def save(self, path):
        while len(self.bin) % 4:
            self.bin.append(0)
        self.doc["buffers"] = [{"byteLength": len(self.bin)}]
        text = json.dumps(self.doc, separators=(",", ":")).encode()
        text += b" " * (-len(text) % 4)
        out = struct.pack("<III", 0x46546C67, 2, 12 + 8 + len(text) + 8 + len(self.bin))
        out += struct.pack("<II", len(text), 0x4E4F534A) + text
        out += struct.pack("<II", len(self.bin), 0x004E4942) + bytes(self.bin)
        path.write_bytes(out)


def repaint(glb, srgb, material="Lacquered", shade=None):
    """Give a body paint a new colour, keeping its baked shading.

    `shade` maps the old colours (linear RGB rows) to a brightness factor.
    """
    paint = glb.doc["materials"].index(
        next(m for m in glb.doc["materials"] if m["name"].startswith(material))
    )
    if shade is None:
        # The oxblood paint is almost pure red; its red channel carries the
        # baked light and wear.
        shade = lambda rgb: rgb.max(1, keepdims=True) / 0.61
    target = srgb_to_linear(srgb)
    for mesh in glb.doc["meshes"]:
        for prim in mesh["primitives"]:
            if prim["material"] != paint:
                continue
            colors = glb.view(prim["attributes"]["COLOR_0"])
            rgb = colors[:, :3].astype(np.float64) / 65535
            colors[:, :3] = np.clip(target * shade(rgb) * 65535, 0, 65535).astype(np.uint16)


def enamel_wear(rgb):
    """The Pullman brown swings from 0.01 to 0.15 in red with grain and wear.

    Light paint at that contrast would look blotched, so keep a tenth of it.
    """
    return 0.9 + 0.1 * np.clip(rgb[:, :1] / 0.141, 0, 1.2)


def box_prism(profile, half_width):
    """Extrude a closed YZ profile (counter-clockwise) along X, flat shaded."""
    profile = np.asarray(profile, dtype=np.float32)
    n = len(profile)
    positions, normals, indices = [], [], []

    def quad(a, b, c, d, normal):
        base = len(positions)
        positions.extend([a, b, c, d])
        normals.extend([normal] * 4)
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3])

    for i in range(n):
        y0, z0 = profile[i]
        y1, z1 = profile[(i + 1) % n]
        edge = np.array([0.0, y1 - y0, z1 - z0])
        normal = np.array([0.0, -edge[2], edge[1]])
        normal /= np.linalg.norm(normal)
        quad(
            (-half_width, y0, z0),
            (half_width, y0, z0),
            (half_width, y1, z1),
            (-half_width, y1, z1),
            tuple(normal),
        )
    for side in (-1, 1):
        base = len(positions)
        for y, z in profile:
            positions.append((side * half_width, y, z))
            normals.append((side, 0.0, 0.0))
        for i in range(1, n - 1):
            tri = [base, base + i, base + i + 1]
            indices.extend(tri if side > 0 else tri[::-1])
    return (
        np.array(positions, np.float32),
        np.array(normals, np.float32),
        np.array(indices, np.uint32),
    )


def chamfered(height, depth, top_depth, bevel):
    """A trapezoid with chamfered corners in YZ, base on y = 0."""
    d, t, b = depth / 2, top_depth / 2, bevel
    slope = (d - t) / height
    return [
        (0.0, -d + b),
        (0.0, d - b),
        (b, d),
        (height - b, t + slope * b),
        (height, t + slope * b - b),
        (height, -t - slope * b + b),
        (height - b, -t - slope * b),
        (b, -d),
    ]


def part_primitives(glb, parts, material):
    primitives = []
    for (positions, normals, indices), color in parts:
        colors = np.tile(
            np.append(np.clip(srgb_to_linear(color), 0, 1), 1.0) * 65535, (len(positions), 1)
        ).astype(np.uint16)
        primitives.append(
            {
                "attributes": {
                    "POSITION": glb.append(positions, ARRAY, "VEC3"),
                    "NORMAL": glb.append(normals, ARRAY, "VEC3"),
                    "COLOR_0": glb.append(colors, ARRAY, "VEC4", normalized=True),
                },
                "indices": glb.append(indices, ELEMENTS, "SCALAR"),
                "material": material,
            }
        )
    return primitives


def add_part(glb, node_name, parts, material, translation):
    """Add a node, or give an existing node of that name the new parts."""
    primitives = part_primitives(glb, parts, material)
    for node in glb.doc["nodes"]:
        if node.get("name") == node_name and "mesh" in node:
            glb.doc["meshes"][node["mesh"]]["primitives"] = primitives
            node["translation"] = translation
            return
    glb.doc["meshes"].append({"name": node_name, "primitives": primitives})
    glb.doc["nodes"].append(
        {"name": node_name, "mesh": len(glb.doc["meshes"]) - 1, "translation": translation}
    )
    glb.doc["scenes"][0]["nodes"].append(len(glb.doc["nodes"]) - 1)


def taxi_sign(glb):
    """A lit roof sign on a black base, across the roof's front half. Its
    front and back are upright, so the map's TAXI lettering sits flat on
    them (assets/maps/embassy.map.json signs)."""
    materials = glb.doc["materials"]
    materials.append(
        {
            "name": "Taxi sign",
            "pbrMetallicRoughness": {
                "baseColorFactor": [1, 1, 1, 1],
                "metallicFactor": 0.0,
                "roughnessFactor": 0.42,
            },
            "emissiveFactor": [0.32, 0.25, 0.08],
        }
    )
    sign = len(materials) - 1
    trim = next(
        i for i, m in enumerate(materials) if m["name"].startswith("Satin black")
    )
    # Roof crown is 1.339 m above the body's origin; the body node sits 0.77 m down.
    roof = 1.336 - 0.77
    add_part(
        glb,
        "Taxi sign base",
        [(box_prism(chamfered(0.035, 0.16, 0.14, 0.01), 0.3), (0.06, 0.06, 0.06))],
        trim,
        [0.0, roof, 0.05],
    )
    add_part(
        glb,
        "Taxi sign",
        [(box_prism(chamfered(0.16, 0.07, 0.07, 0.012), 0.27), (0.98, 0.9, 0.62))],
        sign,
        [0.0, roof + 0.03, 0.05],
    )


def moved(part, dx, dy):
    positions, normals, indices = part
    return positions + np.array([dx, dy, 0.0], np.float32), normals, indices


def dashboard(glb):
    """Shape the plain dashboard slab: a padded top roll, the driver's
    instrument cowl, face vents and a glovebox lid, seen through the glass."""
    trim = next(
        i for i, m in enumerate(glb.doc["materials"]) if m["name"].startswith("Satin black")
    )
    # The body node sits 0.77 m down; the dash spans y 0.765-0.92, z 0.53-0.96.
    y = -0.77
    pad, dark = (0.16, 0.17, 0.17), (0.035, 0.035, 0.04)
    add_part(
        glb,
        "Dash top roll",
        [(box_prism(chamfered(0.05, 0.18, 0.12, 0.018), 0.68), pad)],
        trim,
        [0.0, y + 0.905, 0.63],
    )
    add_part(
        glb,
        "Instrument cowl",
        [(box_prism(chamfered(0.085, 0.17, 0.1, 0.025), 0.19), pad)],
        trim,
        [-0.34, y + 0.93, 0.63],
    )
    add_part(
        glb,
        "Dash vents and glovebox",
        [
            (moved(box_prism(chamfered(0.045, 0.024, 0.024, 0.006), 0.07), -0.1, 0.04), dark),
            (moved(box_prism(chamfered(0.045, 0.024, 0.024, 0.006), 0.07), 0.1, 0.04), dark),
            (moved(box_prism(chamfered(0.11, 0.02, 0.02, 0.008), 0.19), 0.38, -0.03), pad),
        ],
        trim,
        [0.0, y + 0.8, 0.53],
    )


# Block strokes on a unit cell, (0, 0) bottom left, for the van's plates.
PLATE_STROKES = {
    "E": [((0, 0), (0, 1)), ((0, 1), (0.9, 1)), ((0, 0.5), (0.7, 0.5)), ((0, 0), (0.9, 0))],
    "M": [((0, 0), (0, 1)), ((0, 1), (0.5, 0.4)), ((0.5, 0.4), (1, 1)), ((1, 1), (1, 0))],
    "B": [((0, 0), (0, 1)), ((0, 1), (0.8, 0.9)), ((0.8, 0.9), (0.8, 0.6)), ((0.8, 0.6), (0, 0.5)),
          ((0, 0.5), (0.9, 0.4)), ((0.9, 0.4), (0.9, 0.1)), ((0.9, 0.1), (0, 0))],
    "2": [((0, 1), (1, 1)), ((1, 1), (1, 0.5)), ((1, 0.5), (0, 0.5)), ((0, 0.5), (0, 0)), ((0, 0), (1, 0))],
    "7": [((0, 1), (1, 1)), ((1, 1), (0.35, 0))],
    "A": [((0, 0), (0.5, 1)), ((0.5, 1), (1, 0)), ((0.22, 0.42), (0.78, 0.42))],
    "1": [((0.2, 0.8), (0.55, 1)), ((0.55, 1), (0.55, 0))],
    " ": [],
}


def flat_quads(quads, normal):
    """Flat quads (four corners each, counter-clockwise seen from `normal`)."""
    positions = np.array([c for q in quads for c in q], np.float32)
    normals = np.tile(np.array(normal, np.float32), (len(positions), 1))
    indices = np.array(
        [i * 4 + k for i in range(len(quads)) for k in (0, 1, 2, 0, 2, 3)], np.uint32
    )
    return positions, normals, indices


# (plate face z, outward direction, plate centre y) for each plate. Each face
# sits just proud of the source's blocky glyph boxes so it covers them.
VAN_PLATES = ((2.2375, 1, 0.394), (-2.2965, -1, 0.386))
FIRE_ENGINE_PLATES = ((4.1625, 1, 0.394), (-4.0305, -1, 0.361))


def plates(glb, text, faces=VAN_PLATES):
    """Clean number plates. The source vans' and fire engine's plates carry
    blocky glyph boxes that read as noise; a fresh face covers them and
    carries stroke lettering."""
    lettered = [n for n in glb.doc["nodes"] if n.get("name", "").endswith("plate lettering")]
    if lettered and all(n.get("extras", {}).get("text") == text for n in lettered):
        return
    materials = glb.doc["materials"]
    face_mat = next(i for i, m in enumerate(materials) if m["name"].startswith("Glazed ceramic"))
    ink_mat = next(i for i, m in enumerate(materials) if m["name"].startswith("Suspension"))
    h, w, gap, stroke = 0.055, 0.032, 0.014, 0.008
    total = len(text) * (w + gap) - gap
    for z, out, cy in faces:
        fz, iz = z + out * 0.0015, z + out * 0.0025
        def quad(pts, zz):
            corners = [(x, y, zz) for x, y in pts]
            return corners if out > 0 else corners[::-1]
        face = [quad([(-0.176, cy - 0.045), (0.176, cy - 0.045), (0.176, cy + 0.045), (-0.176, cy + 0.045)], fz)]
        # Reading direction: +X seen from the front, -X seen from behind.
        sign = out
        ink = []
        for i, ch in enumerate(text):
            left = sign * (-total / 2 + i * (w + gap))
            for (u0, v0), (u1, v1) in PLATE_STROKES[ch]:
                a = np.array([left + sign * u0 * w, cy - h / 2 + v0 * h])
                b = np.array([left + sign * u1 * w, cy - h / 2 + v1 * h])
                d = (b - a) / np.linalg.norm(b - a)
                n = np.array([-d[1], d[0]]) * stroke / 2
                a, b = a - d * stroke / 2, b + d * stroke / 2
                pts = [a - n, b - n, b + n, a + n]
                # Keep the winding counter-clockwise in XY.
                area = sum(p[0] * q[1] - q[0] * p[1] for p, q in zip(pts, pts[1:] + pts[:1]))
                if area < 0:
                    pts = pts[::-1]
                ink.append(quad([tuple(p) for p in pts], iz))
        name = "Front plate" if out > 0 else "Rear plate"
        add_part(glb, name, [(flat_quads(face, (0, 0, out)), (0.93, 0.91, 0.84))], face_mat, [0.0, 0.0, 0.0])
        add_part(glb, name + " lettering", [(flat_quads(ink, (0, 0, out)), (0.04, 0.04, 0.045))], ink_mat, [0.0, 0.0, 0.0])
        next(n for n in glb.doc["nodes"] if n.get("name") == name + " lettering")["extras"] = {"text": text}


def drop_inner_hinge_straps(glb):
    """Remove the strap hinges the source van draws on the inside of its rear doors.

    The doors stand open, so the straps read as hardware on the wrong face.
    They are the flat bars in the rear-lamp primitive: under 5 cm tall and
    more than 30 cm long. Repeating this finds none and changes nothing.
    """
    for mesh in glb.doc["meshes"]:
        for prim in mesh["primitives"]:
            if glb.doc["materials"][prim["material"]]["name"] != "Ruby lens":
                continue
            pos = glb.view(prim["attributes"]["POSITION"]).copy()
            tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
            parent = np.arange(len(pos))

            def root(i):
                while parent[i] != i:
                    parent[i] = parent[parent[i]]
                    i = parent[i]
                return i

            seen = {}
            for i, p in enumerate(map(tuple, pos.round(4))):
                parent[root(i)] = root(seen.setdefault(p, i))
            for a, b, c in tris:
                parent[root(a)] = root(b)
                parent[root(b)] = root(c)
            roots = np.array([root(i) for i in range(len(pos))])
            strap = set()
            for r in np.unique(roots):
                part = pos[roots == r]
                ext = part.max(0) - part.min(0)
                if ext[1] < 0.05 and ext[2] > 0.3:
                    strap.add(r)
            keep = np.array([roots[t[0]] not in strap for t in tris])
            if keep.all():
                continue
            indices = tris[keep].reshape(-1).astype(np.uint32)
            prim["indices"] = glb.append(indices, ELEMENTS, "SCALAR")


def trim_door_straps(glb):
    """Stop the open rear doors' straps at the door's hinge edge.

    The source straps run about 5 cm past the door leaf into the body pillar,
    straight into the tail lamps. Each strap's hinge end, and the bolt on it,
    is pulled back flush with its door leaf. Repeating this changes nothing.
    """
    names = [m["name"] for m in glb.doc["materials"]]
    prims = glb.doc["meshes"][0]["primitives"]
    coated = next(p for p in prims if names[p["material"]] == "Powder coated aluminium")
    alloy = next(p for p in prims if names[p["material"]] == "Brushed alloy and brightwork")

    def parts(prim):
        pos = glb.view(prim["attributes"]["POSITION"])
        tris = glb.view(prim["indices"]).reshape(-1, 3).astype(np.int64)
        parent = np.arange(len(pos))

        def root(i):
            while parent[i] != i:
                parent[i] = parent[parent[i]]
                i = parent[i]
            return i

        seen = {}
        for i, p in enumerate(map(tuple, pos.round(4))):
            parent[root(i)] = root(seen.setdefault(p, i))
        for a, b, c in tris:
            parent[root(a)] = root(b)
            parent[root(b)] = root(c)
        used = np.zeros(len(pos), bool)
        used[tris.ravel()] = True
        roots = np.array([root(i) for i in range(len(pos))])
        return pos, [np.flatnonzero((roots == r) & used) for r in np.unique(roots[used])]

    pos, groups = parts(coated)
    bolts_pos, bolts = parts(alloy)
    rear = [g for g in groups if np.abs(pos[g, 2]).max() > 2.5]
    leaves = [g for g in rear if np.ptp(pos[g, 1]) > 1.5 and np.ptp(pos[g, 0]) > 0.2]
    straps = [g for g in rear if np.ptp(pos[g, 1]) < 0.07 and np.ptp(pos[g, 0]) > 0.2]
    for strap in straps:
        side = np.sign(pos[strap, 0].mean())
        leaf = next(g for g in leaves if np.sign(pos[g, 0].mean()) == side)
        xz = pos[strap][:, [0, 2]]
        u = np.linalg.svd(xz - xz.mean(0))[2][0]
        hinge = xz[np.abs(xz[:, 1]).argmin()]
        if (hinge - xz.mean(0)) @ u < 0:
            u = -u
        end = (xz @ u).max()
        edge = (pos[leaf][:, [0, 2]] @ u).max()
        shift = end - edge
        if shift < 0.002:
            continue
        move = np.array([u[0], 0, u[1]], np.float32) * np.float32(shift)
        near = strap[pos[strap][:, [0, 2]] @ u > end - 0.03]
        pos[near] -= move
        for bolt in bolts:
            c = bolts_pos[bolt].mean(0)
            if abs(c[1] - pos[strap, 1].mean()) < 0.04 and abs(c[[0, 2]] @ u - end) < 0.04:
                bolts_pos[bolt] -= move


def main():
    sedan = Glb(SOURCE)
    sedan.doc["nodes"][0]["name"] = "Slate-green saloon"
    sedan.doc["asset"]["generator"] = "First Contact scripts/make-street-cars.py"
    repaint(sedan, (0.30, 0.37, 0.34))
    dashboard(sedan)
    sedan.save(ROOT / "assets" / "embassy-sedan.glb")

    taxi = Glb(SOURCE)
    taxi.doc["nodes"][0]["name"] = "Yellow cab"
    taxi.doc["asset"]["generator"] = "First Contact scripts/make-street-cars.py"
    repaint(taxi, (0.93, 0.70, 0.13))
    taxi_sign(taxi)
    dashboard(taxi)
    taxi.save(ROOT / "assets" / "embassy-taxi.glb")

    # The parcel van is a source asset too (East Alley); its plates are
    # rewritten in place, which is safe to repeat.
    parcel = Glb(VAN)
    plates(parcel, "MAB 711")
    drop_inner_hinge_straps(parcel)
    trim_door_straps(parcel)
    parcel.save(VAN)

    van = Glb(VAN)
    van.doc["asset"]["generator"] = "First Contact scripts/make-street-cars.py"
    repaint(van, (0.88, 0.87, 0.83), "Pullman brown", enamel_wear)
    van.doc["materials"][
        next(i for i, m in enumerate(van.doc["materials"]) if m["name"].startswith("Pullman"))
    ]["name"] = "White enamel"
    plates(van, "EMB 272")
    van.save(ROOT / "assets" / "embassy-van.glb")

    fire = Glb(ROOT / "assets" / "embassy-fire-engine.glb")
    plates(fire, "EMB 112", FIRE_ENGINE_PLATES)
    fire.save(ROOT / "assets" / "embassy-fire-engine.glb")


if __name__ == "__main__":
    main()
