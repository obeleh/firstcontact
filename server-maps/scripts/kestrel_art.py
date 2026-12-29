"""Original, non-interactive scenery for Kestrel Pass.

All coordinates are metres in First Contact's Y-up frame. Gameplay cover and
walkable geometry belong in the map's collision data instead.
The scene has one embedded buffer, no external dependencies and a handful
of material batches. Vertex tints carry the rock strata and foliage colours.
"""

import hashlib
import json
import math
import random
import struct
import zlib
from collections import defaultdict
from math import cos, sin, tau


def minus(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def cross(a, b):
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


def unit(v):
    size = math.hypot(*v)
    return tuple(c / size for c in v)


def tint(hex_color, scale=1):
    return tuple(
        min(255, round(((hex_color >> shift & 255) / 255) ** 2.2 * 255 * scale))
        for shift in (16, 8, 0)
    ) + (255,)


def strata():
    """Tileable, fine limestone bedding. Write one embedded RGB PNG."""

    def chunk(tag, data):
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data))
        )

    size = 512
    rng = random.Random(147)
    pixels = bytearray()
    for row in range(size):
        pixels.append(0)
        y = row * tau / size
        for column in range(size):
            x = column * tau / size
            # Warped bedding intersected by irregular vertical fractures.
            rock = sin(13 * x + 7 * y) + sin(23 * x - 12 * y) + sin(37 * x + 31 * y)
            bed = 7 * y + 2 * sin(x + 2 * y) + 0.7 * sin(4 * x + y) + rock * 0.19
            fault = 5 * x + 2 * sin(3 * y + x) + 0.34 * rock
            value = 211 + 17 * sin(bed) + 9 * rock + rng.uniform(-17, 17)
            value -= 45 * max(0, 1 - abs(sin(bed)) * 4)
            value -= 44 * max(0, 1 - abs(sin(fault)) * 7)
            pixels.extend([min(255, round(value))] * 3)
    header = struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0)
    return (
        bytes.fromhex("89504e470d0a1a0a")
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(pixels))
        + chunk(b"IEND", b"")
    )


class Scene:
    def __init__(self):
        self.parts = defaultdict(list)
        self.indexed = {}
        self.batch = "Hills"
        # Vertical offset applied to everything emitted while it is set.
        self.lift = 0.0

    def tri(self, a, b, c, rgb):
        if self.lift:
            a, b, c = ((p[0], p[1] + self.lift, p[2]) for p in (a, b, c))
        normal = unit(cross(minus(b, a), minus(c, a)))
        color = tint(rgb) if isinstance(rgb, int) else rgb
        self.parts[self.batch].extend((v, normal, color) for v in (a, b, c))

    def quad(self, a, b, c, d, rgb):
        self.tri(a, b, c, rgb)
        self.tri(a, c, d, rgb)

    def block(self, x, y, z, w, h, depth, c):
        lo, hi = x - w * 0.5, x + w * 0.5
        a, b = y - h * 0.5, y + h * 0.5
        f, g = z - depth * 0.5, z + depth * 0.5
        bottom = [(lo, a, f), (hi, a, f), (hi, a, g), (lo, a, g)]
        top = [(u, b, v) for u, _, v in bottom]
        self.quad(*bottom, c)
        self.quad(*reversed(top), c)
        for k in range(4):
            self.quad(bottom[k - 1], top[k - 1], top[k], bottom[k], c)

    def tube(self, start, end, r0, r1, color, segments=8, caps=True):
        axis = unit(minus(end, start))
        u = unit(cross(axis, (0, 1, 0) if abs(axis[1]) < 0.9 else (0, 0, 1)))
        v = cross(axis, u)

        def ring(origin, r):
            return [
                tuple(
                    o + r * (a * cos(tau * k / segments) + b * sin(tau * k / segments))
                    for o, a, b in zip(origin, u, v)
                )
                for k in range(segments)
            ]

        bot, top = ring(start, r0), ring(end, r1)
        for k in range(segments):
            self.quad(bot[k - 1], bot[k], top[k], top[k - 1], color)
            if caps:
                self.tri(start, bot[k], bot[k - 1], color)
                self.tri(end, top[k - 1], top[k], color)

    def encode(self):
        blob = bytearray()
        views = []
        accessors = []
        parts = []

        def attribute(rows, fmt, typ, ctype, bounds=False):
            begin = len(blob)
            pack = struct.Struct("<" + fmt).pack
            for row in rows:
                blob.extend(pack(*row))
            index = typ == "SCALAR"
            views.append(
                {
                    "buffer": 0,
                    "byteOffset": begin,
                    "byteLength": len(blob) - begin,
                    "target": 34963 if index else 34962,
                }
            )
            item = {
                "bufferView": len(views) - 1,
                "type": typ,
                "componentType": ctype,
                "count": len(rows),
            }
            if bounds:
                item.update(
                    min=list(map(min, zip(*rows))), max=list(map(max, zip(*rows)))
                )
            if ctype == 5121:
                item["normalized"] = True
            accessors.append(item)
            return len(accessors) - 1

        for name, vertices in self.parts.items():
            # Weld only identical position/normal/tint triples. Keep hard edges
            # and colour boundaries, and skip indexing if it would cost bytes.
            lookup = {}
            indices = [lookup.setdefault(vertex, len(lookup)) for vertex in vertices]
            stride = 2 if len(lookup) <= 65535 else 4
            if len(lookup) * 28 + len(indices) * stride < len(vertices) * 28:
                self.indexed[name] = (list(lookup), indices)
            else:
                self.indexed[name] = (vertices, None)
        for name, (vertices, indices) in self.indexed.items():
            pos, norm, col = zip(*vertices)
            attrs = {
                "POSITION": attribute(pos, "3f", "VEC3", 5126, True),
                "NORMAL": attribute(norm, "3f", "VEC3", 5126),
                "COLOR_0": attribute(col, "4B", "VEC4", 5121),
            }
            parts.append(
                {"name": name, "primitives": [{"attributes": attrs, "material": 0}]}
            )
            if name == "Pass ridges":
                attrs["TEXCOORD_0"] = attribute(self.ridge_uv, "2f", "VEC2", 5126)
                parts[-1]["primitives"][0]["material"] = 1
            if indices:
                fmt, component = ("H", 5123) if len(vertices) <= 65535 else ("I", 5125)
                parts[-1]["primitives"][0]["indices"] = attribute(
                    [(n,) for n in indices], fmt, "SCALAR", component
                )
                blob.extend(bytes(-len(blob) % 4))
        doc = {
            "asset": {"version": "2.0", "generator": "Kestrel Pass"},
            "scene": 0,
            "scenes": [{"nodes": list(range(len(parts)))}],
            "nodes": [{"mesh": n, "name": p["name"]} for n, p in enumerate(parts)],
            "meshes": parts,
            "materials": [
                {
                    "name": "Mineral",
                    "doubleSided": True,
                    "pbrMetallicRoughness": {
                        "metallicFactor": 0,
                        "roughnessFactor": 0.91,
                    },
                }
            ],
            "buffers": [{"byteLength": len(blob)}],
            "bufferViews": views,
            "accessors": accessors,
        }
        texture = strata()
        doc["images"] = [{"bufferView": len(views), "mimeType": "image/png"}]
        doc["textures"] = [{"source": 0}]
        doc["materials"].append(
            {
                "name": "Bedded limestone",
                "doubleSided": True,
                "pbrMetallicRoughness": {
                    "baseColorTexture": {"index": 0},
                    "roughnessFactor": 1.0,
                    "metallicFactor": 0.0,
                },
            }
        )
        views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(texture)})
        blob.extend(texture)
        blob.extend(bytes(-len(blob) % 4))
        doc["buffers"][0]["byteLength"] = len(blob)
        header = json.dumps(doc, separators=(",", ":"), allow_nan=False).encode()
        header += b" " * (-len(header) % 4)
        return (
            struct.pack(
                "<4sIII4s",
                b"glTF",
                2,
                28 + len(header) + len(blob),
                len(header),
                b"JSON",
            )
            + header
            + struct.pack("<I4s", len(blob), b"BIN\0")
            + blob
        )


def mountain_basin(scene, trees):
    rng = random.Random(920)
    count = 1024
    # The edge under the old trees stays low. Above the tree line the
    # ribs of rock carry the same orientation down each mountainside.
    offsets = [-1, 14] + list(range(16, 123, 2))
    grid = []
    for offset in offsets:
        row = []
        for k in range(count):
            angle = tau * k / count
            u, v = cos(angle), sin(angle)
            edge = 1 / max(abs(u) / 84, abs(v) / 72)
            r = edge + offset
            x, z = u * r, v * r
            peak = math.fsum(
                amp * math.exp(-((math.remainder(angle - centre, tau) / width) ** 2))
                for centre, width, amp in (
                    (-1.84, 0.22, 31),
                    (-1.41, 0.2, 21),
                    (-0.39, 0.24, 27),
                    (0.17, 0.18, 29),
                    (0.53, 0.19, 17),
                    (1.28, 0.22, 21),
                    (1.83, 0.21, 27),
                    (2.56, 0.31, 19),
                    (3.10, 0.17, 28),
                    (-2.87, 0.18, 17),
                )
            )
            ridge = (
                1
                + 0.09 * sin(angle * 11 + offset * 0.012)
                + 0.036 * sin(angle * 29 + offset * 0.056 + sin(angle * 7))
                + 0.023 * sin(angle * 51 + offset * 0.09)
            )
            crest = (29 + peak) * ridge
            snow_height = 46 + cos(63 * angle) * 2 + sin(x * 0.48 + z * 0.28) * 1.1
            crest_radius = 90 + 9 * sin(6 * angle) + 5 * cos(17 * angle)
            dist = abs(offset - crest_radius)
            erosion = 1.5 * abs(sin(x * 0.21 + z * 0.065)) + 2.6 * abs(
                cos(x * 0.072 + z * 0.109)
            )
            foothill = (
                (offset - 13) * 0.38
                + 1.6 * sin(x * 0.11 - z * 0.12)
                + 2 * cos(x * 0.065 + z * 0.137)
            )
            height = max(foothill if offset < 60 else 17, crest - 0.89 * dist)
            height += (
                0.65 * sin(x * 0.48 + z * 0.28 + cos(z * 0.23))
                + rng.uniform(-0.74, 0.74)
                - erosion
            )
            # Incised gullies and shelves in the upper limestone. Keep the
            # old skyline and the low shelf behind the curtain walls.
            relief = min(1.0, max(0.0, (height - 5.0) / 20.0))
            fold = angle * 57 + 0.06 * offset + 0.45 * sin(13 * angle)
            seam = 0.51 * x + 0.37 * z + 1.8 * sin(23 * angle)
            height += (
                0.37
                * relief
                * (
                    3.8 * abs(sin(fold))
                    + 1.8 * abs(sin(2.4 * fold + 0.31 * seam))
                    - 4.1 * math.exp(-12 * sin(fold) ** 2)
                    + 0.75 * sin(height * 1.55 + 0.27 * seam)
                )
            )
            if offset <= 14:
                height = -0.32
            else:
                height = max(-0.7, height * min(1, (offset - 14) / 9))
            if offset >= 120:
                height = -2
            row.append(((x, height, z), snow_height))
        grid.append(row)

    # Shared normals make gradual slopes read as a single face, while
    # slope-dependent colour separates talus, forest, stone and patches of snow.
    verts = []
    indices = []
    scene.ridge_uv = []
    for n, row in enumerate(grid):
        for k, (pt, snow) in enumerate(row):
            x, y, z = pt
            dx = minus(row[(k + 1) % count][0], row[k - 1][0])
            dy = minus(grid[min(n + 1, len(grid) - 1)][k][0], grid[max(0, n - 1)][k][0])
            normal = unit(cross(dx, dy))
            level = normal[1]
            # Cool broken limestone on cliffs, warmer scree on shallow slopes.
            band = sin(y * 1.72 + x * 0.115 - z * 0.09 + sin(x * 0.18))
            fleck = rng.uniform(0.61, 1.23) * (1.0 + 0.12 * band)
            if y > snow - 6 and level > 0.56:
                color = 0xE2E5E3
            elif y > 23 or level < 0.58:
                color = 0x494D50 if band < -0.48 else 0x73767A
            elif y > 16 or level < 0.7:
                color = 0x918A76
            else:
                color = 0x516137 if y > 8 else 0x647447
            scene.ridge_uv.append(
                (
                    k * 38 / count,
                    -(y + offsets[n] * 0.32 + 1.2 * cos(z * 0.25) + sin(x * 0.33)) / 19,
                )
            )
            verts.append((pt, normal, tint(color, fleck * 1.38)))
            if n:
                a = (n - 1) * count + k
                b = (n - 1) * count + (k + 1) % count
                indices.extend([a, b, b + count, a, b + count, a + count])
    # The wrap must interpolate to the next repeat, not back across all 38.
    seam = {}
    for i in range(0, len(indices), 3):
        if any(j % count == count - 1 for j in indices[i : i + 3]):
            for slot in range(i, i + 3):
                j = indices[slot]
                if j % count == 0:
                    if j not in seam:
                        seam[j] = len(verts)
                        verts.append(verts[j])
                        scene.ridge_uv.append((38, scene.ridge_uv[j][1]))
                    indices[slot] = seam[j]
    scene.indexed["Pass ridges"] = (verts, indices)
    # Sample actual hillside vertices. The game's existing distant fir
    # supplies the branches and needles without adding colliders.
    for n in range(3, 23):
        for k, ((x, y, z), _) in enumerate(grid[n]):
            if verts[n * count + k][1][1] < 0.77:
                continue
            if y < 0.6 or y > 21 or (x > 84 and -16 < z < 12):
                continue
            grove = sin(x * 0.17 + z * 0.14) + cos(z * 0.28 - x * 0.11)
            if rng.random() > (0.19 if grove > 0.35 else 0.008):
                continue
            if any((x - a) ** 2 + (z - b) ** 2 < 7 for a, _, b, *_ in trees):
                continue
            scale = rng.uniform(0.33, 0.95) * (1 - 0.012 * y)
            trees.append((x, y - 0.55, z, scale, rng.random() * tau))

    # Clear both tower bases and leave room for their surrounding crowns.
    trees[:] = [
        tree for tree in trees if not (109 < tree[0] < 132 and -15 < tree[2] < 29)
    ]


def viaduct(scene):
    # A stone railway viaduct crosses the gorge north of the playable area.
    scene.batch = "North viaduct"
    z = -96
    for side in [-1, 1]:
        # Stone abutments embedded directly in the bank.
        for n in range(6):
            scene.block(side * (51 + n * 3), 6, z, 3.04, 16, 7 + 2 * n, 0x837867)
            scene.block(side * (51 + n * 3), 14, z, 3.08, 0.56, 7.5 + 2 * n, 0xB0A38B)
        scene.block(side * 57, 14.61, z, 16.9, 0.26, 4.5, 0x776B5B)
    for x in range(-48, 49, 12):
        scene.block(x, 4, z, 2.25, 12, 4.7, 0x897C69)
        scene.block(x, 8.35, z, 2.84, 0.46, 5.25, 0xB7AF97)
        scene.block(x, 1, z, 3.55, 5, 5.8, 0x6A655B)
    for x in range(-42, 43, 12):
        for k in range(13):
            a, b = math.pi * k / 13, math.pi * (k + 1) / 13

            def span(angle, r, d, centre=x):
                return centre + r * cos(angle), 8.56 + r * sin(angle), z + d

            for s in [-1, 1]:
                p, q = span(a, 5, s * 2.35), span(b, 5, s * 2.35)
                scene.quad(p, q, (q[0], 14.45, q[2]), (p[0], 14.45, p[2]), 0x938776)
                scene.quad(
                    span(a, 5, s * 2.39),
                    span(b, 5, s * 2.39),
                    span(b, 5.72, s * 2.39),
                    span(a, 5.72, s * 2.39),
                    0xC4BDA9 if k % 2 else 0xB9AC94,
                )
            scene.quad(
                span(a, 5, -2.35),
                span(b, 5, -2.35),
                span(b, 5, 2.35),
                span(a, 5, 2.35),
                0x6A6256,
            )
        for s in [-1, 1]:
            scene.block(x, 14.6, z + s * 2.23, 12, 0.54, 0.48, 0xB4AB95)
            scene.block(x, 15.7, z + s * 2.22, 12, 0.12, 0.15, 0x453E32)
            for k in range(-6, 6, 2):
                scene.block(x + k, 15.28, z + s * 2.22, 0.13, 0.87, 0.13, 0x453E32)
    scene.block(0, 14.28, z, 98, 0.38, 4.82, 0x776B5B)


def high_keep(scene):
    # The ruined signal station above the east ascent. The bases reach
    # below the slope so the silhouette survives a change in ridge height.
    scene.batch = "East signal station"
    x, z = 120, 7
    for side in (-1, 1):
        a, b = x + side * 2, z + side * 12
        h = 32 if side < 0 else 25
        scene.tube((a, -1, b), (a, h, b), 7, 4.7, 0x897D6D, 12)
        for y in [h - 7, h - 1.6, h - 0.3]:
            radius = 4.97 if y > h - 3 else 5.38
            scene.tube((a, y, b), (a, y + 0.37, b), radius, radius, 0xC0AD8E, 12)
        for k in range(12):
            q = tau * k / 12
            if (k + side) % 5:
                scene.block(
                    a + 4.25 * cos(q),
                    h + 0.61,
                    b + 4.25 * sin(q),
                    1.37,
                    1.3,
                    1.37,
                    0x928371,
                )
        for y in [h - 4, h - 10]:
            r = 4.7 + (h - y) * 2.3 / (h + 1)
            scene.block(a - r, y, b, 0.16, 2, 0.61, 0x25231D)
        if side < 0:
            scene.tube((a, h, b), (a, h + 7, b), 4.3, 0.28, 0x484749, 12)
            scene.tube((a, h + 6.8, b), (a, h + 10, b), 0.11, 0.07, 0x322622, 6)
    for k in range(8):
        top = [21, 22, 19, 17, 16, 19, 20, 20][k]
        scene.block(x, top / 2, z - 9 + k * 2.6, 4.4, top, 2.61, 0x837467)

        scene.block(x, top + 0.18, z - 9 + k * 2.6, 4.79, 0.36, 2.63, 0xB7A58D)
        scene.block(x - 2.22, top - 2.8, z - 9 + k * 2.6, 0.12, 1.53, 0.39, 0x382F2A)
        scene.block(x - 2.32, top - 3.59, z - 9 + k * 2.6, 0.38, 0.16, 0.74, 0xCFBE9C)


def dial(scene, u, v):
    # Face-local right, up and depth coordinates.
    def face(x, y, depth):
        return u * depth + v * x, 9.21 + y, v * depth - u * x

    def hand(x0, y0, x1, y1, w, depth, c):
        scene.tube(face(x0, y0, depth), face(x1, y1, depth), w, w, c, 6, False)

    ink, brass = 0x182122, 0xE3B456
    for d, r, c in [
        (2.03, 1.56, 0x354946),
        (2.09, 1.45, brass),
        (2.14, 1.36, ink),
        (2.18, 1.28, 0xFFEBBC),
    ]:
        scene.tube(face(0, 0, d - 0.045), face(0, 0, d + 0.018), r, r, c, 48)
    for k in range(60):
        q = k * tau / 60
        size = 0.17 if k % 5 == 0 else 0.064
        width = 0.044 if k % 5 == 0 else 0.016
        hand(
            (1.21 - size) * sin(q),
            (1.21 - size) * cos(q),
            1.21 * sin(q),
            1.21 * cos(q),
            width,
            2.218,
            ink,
        )
    for q, r, width in [(-0.953, 0.76, 0.064), (1.047, 1.06, 0.044)]:
        hand(-0.19 * sin(q), -0.19 * cos(q), r * sin(q), r * cos(q), width, 2.27, ink)
    scene.tube(face(0, 0, 2.23), face(0, 0, 2.36), 0.138, 0.108, brass, 16)
    for side in (-1, 1):
        for h in (-1, 1):
            scene.tube(
                face(side * 1.53, h * 1.32, 2),
                face(side * 1.53, h * 1.32, 2.08),
                0.14,
                0.11,
                brass,
                6,
            )
        for k in range(6):
            scene.tube(
                face(side * 1.91, -1.45 + k * 0.54, 2.03),
                face(side * 1.91, -1.03 + k * 0.54, 2.03),
                0.119,
                0.119,
                0xD7C8A9,
                8,
            )
    for k in range(9):
        x = (k - 4) * 0.47
        scene.tube(face(x, 1.63, 2.09), face(x, 1.82, 2.26), 0.086, 0.1, 0xA48B62, 5)
    # Bronze louvres in the open belfry.
    for k in range(6):
        h = -4.55 + k * 0.43
        scene.quad(
            face(-1.43, h, 1.49),
            face(1.43, h, 1.49),
            face(1.43, h + 0.28, 1.31),
            face(-1.43, h + 0.28, 1.31),
            0x926443,
        )


def clock_tower(scene):
    scene.batch = "Clockmaker"
    for u, v in [(0, 1), (1, 0), (0, -1), (-1, 0)]:
        dial(scene, u, v)
    # A standing-seam copper roof over the stepped collision core.
    for k in range(4):
        a, b = k * tau / 4, (k + 1) * tau / 4

        def corner(angle):
            return cos(angle) - sin(angle), sin(angle) + cos(angle)

        left, right = corner(a), corner(b)
        for n in range(10):
            lo, hi = n / 10, (n + 1) / 10
            surf = []
            for t in (lo, hi):
                x = left[0] * (1 - t) + right[0] * t
                z = left[1] * (1 - t) + right[1] * t
                base = (x * 2.59, 11.46, z * 2.59)
                top = (x * 0.19, 15.59, z * 0.19)
                surf.append((base, top))
                if t == lo:
                    scene.tube(base, top, 0.033, 0.019, 0x91A598, 5, False)
            scene.quad(
                surf[0][0],
                surf[1][0],
                surf[1][1],
                surf[0][1],
                tint(0x44716C, 1 + 0.07 * (n % 3)),
            )
    scene.tube((0, 15.48, 0), (0, 15.86, 0), 0.35, 0.17, 0xE6B653, 12)
    scene.tube((0, 15.79, 0), (0, 17.35, 0), 0.08, 0.04, 0x49382A, 8)
    scene.tube((-0.97, 16.75, 0), (0.97, 16.75, 0), 0.053, 0.053, 0x715429, 6)
    scene.tri((0.63, 17.03, 0), (1.28, 16.75, 0), (0.63, 16.47, 0), 0xE5B768)
    scene.quad(
        (-1.02, 16.55, 0),
        (-0.58, 16.55, 0),
        (-0.46, 16.95, 0),
        (-0.91, 16.95, 0),
        0xCF973B,
    )
    for i in (-1, 1):
        # Paired fountain spouts, matching the client's arc origins.
        for x in (-0.58, 0.58):
            scene.tube(
                (x, 1.91, 1.03 * i), (x, 1.91, 1.16 * i), 0.31, 0.27, 0xD2B88A, 8
            )
            scene.tube(
                (x, 1.91, 1.14 * i), (x, 1.88, 1.48 * i), 0.12, 0.096, 0x876038, 12
            )
            scene.tube(
                (x, 1.88, 1.47 * i), (x, 1.88, 1.51 * i), 0.104, 0.104, 0x342F22, 12
            )
        for j in (-1, 1):
            for h in [1.12, 3.54]:
                scene.block(i * 1.99, h, j * 1.84, 0.68, 0.24, 0.58, 0xBFB095)
            scene.tube(
                (i * 1.91, 4.38, j * 1.91),
                (i * 1.91, 7.53, j * 1.91),
                0.13,
                0.13,
                0x507063,
            )
    # A patinated band with a pale top bead around the cistern.
    for k in range(12):
        q = k * tau / 12
        for y, c in [(0.78, 0x39584E), (0.86, 0xC0AD83)]:
            p = [
                (
                    3.41 * sin(q + s * (tau / 24 + 0.006)),
                    y,
                    3.41 * cos(q + s * (tau / 24 + 0.006)),
                )
                for s in (-1, 1)
            ]
            scene.tube(*p, 0.055, 0.055, c, 6, False)


def portal(scene, u, v, r):
    def p(x, y, d):
        return u * (r + d) + v * x, y, v * (r + d) - u * x

    def top(t, rise, f):
        return p(t * 4.04, 3.02 + rise - 0.68 * t * t, f)

    for k in range(23):
        a, b = (k - 11.49) / 11.5, (k - 10.51) / 11.5
        col = (0xC5B597, 0xA79880, 0xB9A98C)[k % 3]
        scene.quad(
            top(a, 0.38, 1.96),
            top(b, 0.38, 1.96),
            top(b, 0.79, 1.96),
            top(a, 0.79, 1.96),
            col,
        )
        scene.quad(
            top(a, 0.38, 1.61),
            top(b, 0.38, 1.61),
            top(b, 0.38, 1.96),
            top(a, 0.38, 1.96),
            0x8E816A,
        )
        scene.quad(
            top(a, 0.79, 1.61),
            top(b, 0.79, 1.61),
            top(b, 0.79, 1.96),
            top(a, 0.79, 1.96),
            col,
        )
    for s in (-1, 1):
        scene.tube(
            p(6.6 * s - 0.94, 4.84, 1.74),
            p(6.6 * s + 0.94, 4.84, 1.74),
            0.07,
            0.07,
            0x40342A,
        )
        # Split tail and paired gold wing emblem on the gate standards.
        x = 6.6 * s
        for side in [-1, 1]:
            scene.tri(
                p(x, 1.64, 1.75),
                p(x + side * 0.64, 0.99, 1.75),
                p(x + side * 0.64, 1.64, 1.75),
                0xDDA64B,
            )
            for k in range(3):
                y = 3.47 - k * 0.19
                scene.tri(
                    p(x, y - 0.14, 1.81),
                    p(x + side * (0.58 - 0.11 * k), y + 0.23, 1.81),
                    p(x + side * 0.11, y - 0.32, 1.81),
                    0xF5D697,
                )
        scene.tri(
            p(x - 0.14, 3.42, 1.835),
            p(x + 0.14, 3.42, 1.835),
            p(x, 2.52, 1.835),
            0xF0B95B,
        )
        scene.tube(p(x, 3.54, 1.79), p(x, 3.54, 1.85), 0.128, 0.128, 0xFFE6B5, 8)
        # Hinges and iron door straps lie flush against the gate reveals.
        for y in (0.52, 1.58, 2.6):
            scene.tube(
                p(s * (3.46 if u else 3.96), y, -1.48),
                p(s * (3.46 if u else 3.96), y, 1.52),
                0.08,
                0.08,
                0x514132,
                6,
            )
        for side in (-1, 1):
            for q in (-1, 1):
                scene.tube(
                    p(s * 4.68 + 0.13 * side, 2.46, 2.55 + 0.13 * q),
                    p(s * 4.68 + 0.13 * side, 2.86, 2.55 + 0.13 * q),
                    0.018,
                    0.018,
                    0x332C28,
                    5,
                    False,
                )
        for k in range(5):
            scene.tube(
                p(s * 4.68, 4.7 + k * 0.038, 1.82),
                p(s * 4.68, 4.74 + k * 0.038, 1.82),
                0.43 - 0.066 * k,
                0.37 - 0.066 * k,
                0x625445,
                8,
            )
    for k in (-1, 1):
        for h in (3.3, 3.8):
            scene.tube(
                p(k * 1.61, h, 1.94), p(k * 1.61, h, 2.03), 0.05, 0.05, 0xC1AA72, 8
            )


def fortress(scene):
    scene.batch = "Gate ironwork"
    for u, v in [(0, 1), (1, 0), (0, -1), (-1, 0)]:
        portal(scene, u, v, 29 if u else 23)
    scene.batch = "Creepers"
    rng = random.Random(9203)
    for i in [-1, 1]:
        for j in [-1, 1]:
            for n in range(5):
                x = i * (8.1 + n * 3.79)
                for branch in range(4):
                    length = rng.randrange(9, 21)
                    dx = rng.uniform(-0.046, 0.046)
                    for k in range(length):
                        px = x + dx * k + rng.uniform(-0.14, 0.14)
                        y = 0.2 + k * 0.139 + rng.uniform(-0.1, 0.1)
                        pz = j * (24.65 + rng.uniform(0, 0.09))
                        size = rng.uniform(0.09, 0.2)
                        c = tint(0x54713C, rng.uniform(0.59, 1.33))
                        left = (px - size, y, pz)
                        right = (px + size, y - 0.05, pz)
                        crown = (px, y + size, pz - 0.03 * j)
                        tip = (px + dx, y - 1.42 * size, pz - 0.03 * j)
                        front = (px, y, pz + 0.11 * j)
                        for a, b in [
                            (left, crown),
                            (crown, right),
                            (right, tip),
                            (tip, left),
                        ]:
                            scene.tri(a, b, front, c)


def scales(scene, x, z):
    # A steelyard with two suspended pans, set on the middle of the counter.
    brass, iron = 0xD6AC60, 0x432E21
    scene.tube((x, 0.91, z), (x, 1.02, z), 0.18, 0.13, iron, 12)
    scene.tube((x, 1, z), (x, 1.74, z), 0.054, 0.031, brass)
    scene.tube((x - 0.39, 1.59, z), (x + 0.39, 1.67, z), 0.027, 0.027, iron)
    for s in (-1, 1):
        a, b = x + s * 0.36, 1.63 + s * 0.037
        for n in range(3):
            ang = n * tau / 3
            scene.tube(
                (a, b, z),
                (a + 0.144 * cos(ang), b - 0.34, z + 0.144 * sin(ang)),
                0.008,
                0.008,
                brass,
                4,
                False,
            )
        scene.tube((a, b - 0.39, z), (a, b - 0.34, z), 0.1, 0.16, brass, 12)


def stalls(scene):
    scene.batch = "Fruit exchange"
    for i in (-1, 1):
        z = -i * 15.8
        for n, hue in enumerate((0xA53826, 0x205361, 0xD18C33)):
            x = i * (5.6 + 5.25 * n)
            # Piped, scalloped valances. Keep the low points above head height.
            edge = z + 1.66 * i
            for k in range(11):
                a = x + (k - 5) * 0.406
                color = hue if k % 2 else 0xFFE6BE
                for m in range(6):

                    def hem(t, *, a=a, edge=edge, i=i):
                        return (
                            a - 0.203 * cos(t * tau / 12),
                            2.33 - 0.124 * sin(t * tau / 12),
                            edge + 0.04 * i * sin(t * tau / 12),
                        )

                    p, q = hem(m), hem(m + 1)
                    scene.quad(p, q, (q[0], 2.42, edge), (p[0], 2.42, edge), color)
                    scene.tube(p, q, 0.012, 0.012, 0xF6D9A0, 4, False)
            for s in (-1, 1):
                # Lash the rear canopy edge to its post. Front struts meet the beam.
                a = x + 2 * s
                scene.tube(
                    (a, 2.9, z - i * 1.15),
                    (a, 3.126, z - i * 1.15),
                    0.066,
                    0.066,
                    0x503829,
                )
                scene.tube(
                    (a, 2.19, z + i * 1.15),
                    (a - s * 0.51, 2.83, z + i * 1.15),
                    0.056,
                    0.058,
                    0x83532F,
                    5,
                )
                for k in range(3):
                    y = 2.6 + k * 0.033
                    scene.tube(
                        (a, y, z - i * 1.15),
                        (a, y + 0.033, z - i * 1.15),
                        0.121,
                        0.122,
                        0xB38A5A,
                    )
            for y in (0.16, 0.85):
                scene.block(x, y, z + i * 1.405, 4.22, 0.082, 0.08, 0x61371D)
                for k in range(9):
                    a = x + 0.49 * (k - 4)
                    scene.tube(
                        (a, y, z + i * 1.44),
                        (a, y, z + i * 1.46),
                        0.024,
                        0.024,
                        0x322823,
                        6,
                    )
            for k in range(4):
                if n == 1 and k in (1, 2):
                    continue
                a = x + 0.94 * k - 1.42
                for s in (-1, 1):
                    scene.block(
                        a + 0.43 * s, 1.04, z + 0.86 * i, 0.048, 0.155, 0.8, 0x9B6B42
                    )
                    scene.block(
                        a, 1.04, z + (0.86 + s * 0.38) * i, 0.9, 0.155, 0.052, 0xC79462
                    )
                # Chalk tally board on the crate lip.
                scene.block(a, 0.984, z + i * 1.287, 0.31, 0.169, 0.028, 0x352F23)
                for m in range(2 + (k + n) % 3):
                    f = a - 0.087 + m * 0.05
                    scene.tube(
                        (f, 0.937, z + i * 1.304),
                        (f + 0.024, 1.034, z + i * 1.304),
                        0.009,
                        0.009,
                        0xFFEBC6,
                        4,
                        False,
                    )
            if n == 1:
                scales(scene, x, z + i * 0.89)
                scene.tube((x, 2.71, z), (x, 2.96, z), 0.02, 0.02, 0x342F24)
                for s in (-1, 1):
                    for q in (-1, 1):
                        scene.tube(
                            (x + 0.13 * s, 2.3, z + 0.13 * q),
                            (x + 0.13 * s, 2.69, z + 0.13 * q),
                            0.016,
                            0.016,
                            0x332C28,
                            5,
                            False,
                        )
            if n == 2:
                # Bunches of dried peppers hung high under the awning.
                for s in (-1, 1):
                    for k in range(3):
                        a = x + (1.45 - k * 0.19) * s
                        for t in range(5 + k):
                            y = 2.73 - 0.097 * t
                            scene.tube(
                                (a, y, z + 0.92 * i),
                                (a + (-1) ** t * 0.095, y - 0.18, z + i * 1.04),
                                0.073,
                                0.01,
                                0xB9371B if t % 2 else 0xE27921,
                                6,
                            )
                        scene.tube(
                            (a, 2.42, z + 0.92 * i),
                            (a, 2.87, z + 0.92 * i),
                            0.012,
                            0.012,
                            0x564028,
                            4,
                        )


def wheel_tracks(scene, x, z, along_z, length, half_width, height, rng):
    def p(u, v, h=0):
        return (x + u, height + h, z + v) if along_z else (x + v, height + h, z + u)

    for s in (-1, 1):
        a, b = -length * 0.5, s * 0.9
        # Imperfect parallel bands of compacted soil. Leave gaps where they
        # merge with the existing dirt tracks at junctions.
        while a < length * 0.5:
            end = min(a + rng.uniform(0.44, 1.67), length * 0.5)
            if end - a < 0.08:
                break
            c = s * 0.91 + 0.16 * sin(0.26 * end) + rng.uniform(-0.045, 0.045)
            w = rng.uniform(0.054, 0.115)
            if rng.random() > 0.24:
                # Feather the broken edges into the road with uneven trapezoids.
                u = w * rng.uniform(0.37, 1.22)
                v = w * rng.uniform(0.37, 1.22)

                def patch(left, right, start, stop, near, far):
                    pts = [
                        p(left - near, start),
                        p(right - far, stop),
                        p(right + far, stop),
                        p(left + near, start),
                    ]
                    if not along_z:
                        pts.reverse()
                    scene.quad(*pts, tint(0x493D26, rng.uniform(0.78, 1.43)))

                middle = (b + c) * 0.5 + rng.uniform(-0.041, 0.041)
                patch(b, middle, a, (a + end) * 0.5, u, w)
                patch(middle, c, (a + end) * 0.5, end, w, v)
            a, b = end, c
        # The edges have broken gravel, leaf litter and occasional weeds.
        for k in range(int(length * 0.74)):
            u = s * rng.uniform(half_width - 0.62, half_width - 0.08)
            v = rng.uniform(-length / 2, length / 2)
            for _ in range(rng.randrange(2, 7)):
                a = u + rng.uniform(-0.26, 0.26)
                b = v + rng.uniform(-0.39, 0.39)
                r = rng.uniform(0.026, 0.093)
                col = rng.choice([0x807558, 0x695E48, 0x554732, 0x765622, 0x584E2F])
                tip = p(a, b, r * 0.44)
                left = p(a - r, b - r * 0.48, -0.004)
                right = p(a + r, b, -0.004)
                back = p(a, b + r * 1.35, -0.004)
                for f, g in [(left, back), (back, right), (right, left)]:
                    scene.tri(f, g, tip, col)
            if k % 4 == 0:
                for _ in range(7):
                    a = u + rng.uniform(-0.18, 0.18)
                    b = v + rng.uniform(-0.16, 0.16)
                    scene.tri(
                        p(a - 0.03, b),
                        p(a + 0.03, b),
                        p(
                            a + rng.uniform(-0.14, 0.14),
                            b + 0.09,
                            rng.uniform(0.08, 0.27),
                        ),
                        rng.choice([0x807B43, 0x7D8B49, 0x898749]),
                    )


def cart_sites(s):
    return [(s * 9.2, s * 13.1), (s * 33, -s * 42), (s * 56.15, s * 40)]


def roads(scene):
    scene.batch = "Carriageways"
    rng = random.Random(44)
    for s in (-1, 1):
        wheel_tracks(scene, s * 40, 0, True, 115, 2.29, 0.026, rng)
        wheel_tracks(scene, 0, s * 42, False, 120, 1.97, 0.021, rng)
        wheel_tracks(scene, s * 53, 0, False, 43, 2.76, 0.033, rng)
        for x, z in cart_sites(s):
            for j in (-1, 1):

                def axle(y, offset, *, x=x, z=z, j=j):
                    return x, y, z + j * offset

                scene.tube(
                    axle(0.55, 0.91), axle(0.55, 1.012), 0.148, 0.111, 0x9C6137, 12
                )
                scene.tube(
                    axle(0.55, 1.01), axle(0.55, 1.052), 0.077, 0.077, 0x393631, 8
                )
                for k in range(24):
                    a, b = k * tau / 24, (k + 1) * tau / 24
                    scene.tube(
                        (x + 0.493 * cos(a), 0.55 + 0.493 * sin(a), z + j * 0.943),
                        (x + 0.493 * cos(b), 0.55 + 0.493 * sin(b), z + j * 0.943),
                        0.04,
                        0.04,
                        0xA07448,
                        6,
                        False,
                    )
                for dx in (-1.24, -0.81, 0.81, 1.24):
                    scene.block(
                        x + dx, 0.92, z + j * 0.765, 0.099, 0.76, 0.061, 0x674129
                    )
                    for h in (0.64, 1.185):
                        scene.tube(
                            (x + dx, h, z + j * 0.788),
                            (x + dx, h, z + j * 0.817),
                            0.035,
                            0.035,
                            0x392C1F,
                            6,
                        )


def build_art(assets, trees):
    scene = Scene()
    mountain_basin(scene, trees)
    viaduct(scene)
    high_keep(scene)
    clock_tower(scene)
    fortress(scene)
    stalls(scene)
    roads(scene)
    data = scene.encode()
    name = "fc-" + hashlib.sha256(data).hexdigest() + ".glb"
    (assets / name).write_bytes(data)
    return name
