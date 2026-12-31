"""Embedded material batches for The Country. Grid coordinates are metres."""

import json
import random
import struct
from collections import defaultdict
from contextlib import contextmanager
from dataclasses import dataclass
from math import atan2, cos, dist, pi, sin, sqrt, tau
from pathlib import Path

from kestrel_art import Scene, cross, minus, tint, unit

BRIDGES = (-67, 0, 67)


@dataclass
class RoundLog:
    start: tuple
    end: tuple
    diameters: tuple
    material: str
    color: int
    uv: tuple
    turn: float
    shades: tuple

    @property
    def length(self):
        return dist(self.start, self.end)

    def placement(self, length):
        # Rotate local +Z onto the original axis, including nearly vertical posts.
        x, y, z = unit(minus(self.end, self.start))
        if z < -1 + 1e-12:
            rotation = (0, 1, 0, 0)
        else:
            rotation = unit((-y, x, 0, 1 + z))
        return dict(translation=self.start, rotation=rotation, scale=(1, 1, self.length / length))


def log_groups(logs):
    """Bound the entire group, so a chain of near matches cannot absorb a large trunk."""
    groups = []
    for log in sorted(logs, key=lambda t: (t.material, t.length, t.diameters)):
        best, score = None, float("inf")
        for group in reversed(groups):
            first = group[0]
            # Limit bark stretch. The first log is the shortest in each group.
            if first.material != log.material or log.length > 1.2 * first.length:
                break
            spread = max(
                abs(a - b)
                for other in group
                for a, b in zip(log.diameters, other.diameters)
            )
            if spread <= 0.05 and spread < score:
                best, score = group, spread
        if best is None:
            groups.append([log])
        else:
            best.append(log)
    return groups


class Valley(Scene):
    def __init__(self):
        super().__init__()
        self.r = random.Random(479)
        self.positions = {}
        self.shore = defaultdict(list)
        self.faces = []
        self.rock_contacts = []
        self.groups = defaultdict(lambda: ([], []))
        self.object_id = None
        self.instances = {}
        self.round_logs = []
        self.firs = 0
        self.files = {
            "stone": "granite.jpg",
            "laurel": "laurel.png",
            "hazel": "hazel.png",
            "labels": "bottles.jpg",
            "gravel": "creekbed.jpg",
            "moss": "moss.jpg",
            "grass": "meadow.jpg",
            "spruce": "spruce.png",
            "alpine": "alpine.png",
            "bough": "bough.png",
            "water": "stream.jpg",
            "foam": "foam.png",
            "tin": "roof.jpg",
            "board": "siding.jpg",
            "end": "rings.jpg",
            "log": "logskin.jpg",
            "bark": "bark.jpg",
        }

    @contextmanager
    def scene_object(self, object_id):
        """Keep all material primitives of this object out of the tiled batches."""
        previous, self.object_id = self.object_id, object_id
        try:
            yield
        finally:
            self.object_id = previous

    def add(self, mat, verts, faces):
        if self.lift:
            verts = [((p[0], p[1] + self.lift, p[2]), *rest) for p, *rest in verts]
        x, _, z = verts[0][0]
        batch = self.object_id or f"{int(x // 72)} {int(z // 72)}"
        name = f"{mat} {batch}"
        vs, fs = self.groups[name]
        k = len(vs)
        vs.extend(verts)
        fs.extend(k + i for i in faces)

    def panel(self, mat, points, col, uv=((0, 1), (1, 1), (1, 0), (0, 0)), n=None):
        a, b, c, _ = points
        n = n or unit(cross(minus(b, a), minus(c, a)))
        foliage = mat in ("spruce", "bough")
        indices = [0, 1, 2, 0, 2, 3]

        self.add(
            mat,
            [
                (
                    p,
                    n,
                    tuple(round(q * 0.46) for q in col[:3]) + (255,)
                    if foliage and i < 2
                    else col,
                    t,
                )
                for i, (p, t) in enumerate(zip(points, uv))
            ],
            indices,
        )

    def encode(self):
        self.build_round_logs()
        base = super().encode()
        size = struct.unpack_from("<I", base, 12)[0]
        doc = json.loads(base[20 : 20 + size])
        doc["asset"]["generator"] = "First Contact • The Country"
        data = bytearray(base[28 + size :])

        def view(buf):
            i = len(doc["bufferViews"])
            doc["bufferViews"].append(
                {"buffer": 0, "byteOffset": len(data), "byteLength": len(buf)}
            )
            data.extend(buf)
            data.extend(bytes(-len(data) % 4))
            return i

        def attr(values, fmt, t, component):
            pack = struct.Struct("<" + fmt).pack
            i = view(b"".join(pack(*a) for a in values))
            field = {
                "bufferView": i,
                "type": t,
                "componentType": component,
                "count": len(values),
            }
            if fmt == "3f":
                field.update(
                    min=list(map(min, zip(*values))), max=list(map(max, zip(*values)))
                )
            if component == 5121 or (component == 5123 and t == "VEC2"):
                field["normalized"] = True
            doc["accessors"].append(field)
            return len(doc["accessors"]) - 1

        materials = {}
        for mat, file in self.files.items():
            path = Path(__file__).parent / "country" / file
            img = view(path.read_bytes())
            doc["images"].append(
                {
                    "bufferView": img,
                    "mimeType": "image/png" if file.endswith("png") else "image/jpeg",
                }
            )
            doc["textures"].append({"source": len(doc["images"]) - 1})
            item = {
                "name": mat,
                "doubleSided": True,
                "pbrMetallicRoughness": {
                    "baseColorTexture": {"index": len(doc["textures"]) - 1},
                    "metallicFactor": 0,
                    "roughnessFactor": 0.94,
                },
            }
            if mat in ("spruce", "bough"):
                item.update(
                    alphaMode="MASK",
                    alphaCutoff=0.4,
                    doubleSided=True,
                )
            if mat in ("spruce", "bough"):
                # Keep the underside of layered branches readable in shadow.
                item["emissiveTexture"] = item["pbrMetallicRoughness"][
                    "baseColorTexture"
                ]
                item["emissiveFactor"] = (
                    [0.04, 0.05, 0.032] if mat == "bough" else [0.07, 0.09, 0.08]
                )
            if mat == "hazel":
                item.update(alphaMode="MASK", alphaCutoff=.45)
            if mat == "laurel":
                item["pbrMetallicRoughness"]["roughnessFactor"] = .52
            if mat == "alpine":
                doc["extensionsUsed"] = ["KHR_materials_unlit"]
                item.update(alphaMode="MASK", alphaCutoff=0.53)
                item["extensions"] = {"KHR_materials_unlit": {}}
            if mat == "foam":
                item["name"] = "Country River Foam"
                item["alphaMode"] = "BLEND"
                item["pbrMetallicRoughness"]["baseColorFactor"] = [
                    0.92,
                    0.98,
                    1.0,
                    1.0,
                ]
            if mat == "water":
                item["name"] = "Country River"
                item["pbrMetallicRoughness"].update(
                    {
                        "roughnessFactor": 0.2,
                        "baseColorFactor": [0.96, 0.98, 0.94, 1.0],
                    }
                )
                # Fade from dark current to visible submerged gravel at each edge.
                # A shallow ford has only a few centimetres of water above the bed.
                item["alphaMode"] = "BLEND"
            materials[mat] = len(doc["materials"])
            doc["materials"].append(item)
        materials["path"] = len(doc["materials"])
        gravel = doc["materials"][materials["gravel"]]
        doc["materials"].append({**gravel, "name": "Worn earth", "alphaMode": "BLEND"})
        materials["pane"] = len(doc["materials"])
        doc["materials"].append(
            {
                "name": "Weathered glass",
                "doubleSided": True,
                "alphaMode": "BLEND",
                "pbrMetallicRoughness": {
                    "baseColorFactor": [0.38, 0.61, 0.64, 0.55],
                    "roughnessFactor": 0.17,
                    "metallicFactor": 0.14,
                },
            }
        )
        materials["brass"] = len(doc["materials"])
        doc["materials"].append({
            "name": "Patinated brass", "doubleSided": True,
            "pbrMetallicRoughness": {"metallicFactor": .67, "roughnessFactor": .36},
        })
        materials["glass"] = len(doc["materials"])
        doc["materials"].append({
            "name": "Bottle glaze", "doubleSided": True,
            "pbrMetallicRoughness": {"metallicFactor": .1, "roughnessFactor": .22},
        })
        materials["foliage"] = len(doc["materials"])
        doc["materials"].append({
            "name": "Shrub leaves and stems", "doubleSided": True,
            "pbrMetallicRoughness": {"metallicFactor": 0, "roughnessFactor": 0.83},
        })
        objects = {}
        for name, (vs, fs) in self.groups.items():
            mat, batch = name.split(" ", 1)
            p, n, c, uv = zip(*vs)
            # Pack foliage UVs in the unit square. Keep tiled world UVs full precision.
            compact_uv = mat == "foliage" and all(0 <= min(t) <= max(t) <= 1 for t in uv)
            if compact_uv or mat in ("bough", "spruce", "laurel", "hazel"):
                coords = attr(
                    [(round(u * 65535), round(v * 65535)) for u, v in uv],
                    "2H",
                    "VEC2",
                    5123,
                )
            else:
                coords = attr(uv, "2f", "VEC2", 5126)
            attributes = {
                "POSITION": attr(p, "3f", "VEC3", 5126),
                "NORMAL": attr(n, "3f", "VEC3", 5126),
                "COLOR_0": attr(c, "4B", "VEC4", 5121),
                "TEXCOORD_0": coords,
            }
            # Most sector batches fit in 16 bits. Reserve 0xffff for restart.
            compact = len(vs) <= 65535
            idx = attr(
                [(i,) for i in fs],
                "H" if compact else "I",
                "SCALAR",
                5123 if compact else 5125,
            )
            prim = {
                "attributes": attributes,
                "indices": idx,
                "material": materials[mat],
            }
            if " " not in batch:
                objects.setdefault(batch, []).append(prim)
                continue
            doc["scenes"][0]["nodes"].append(len(doc["nodes"]))
            doc["nodes"].append({"mesh": len(doc["meshes"]), "name": name})
            doc["meshes"].append({"name": name, "primitives": [prim]})
        for name, primitives in objects.items():
            for i, transform in enumerate(self.instances.get(name, [{}])):
                doc["scenes"][0]["nodes"].append(len(doc["nodes"]))
                doc["nodes"].append({"mesh": len(doc["meshes"]), "name": name if not i else f"{name}-{i}", **transform})
            doc["meshes"].append({"name": name, "primitives": primitives})
        doc["buffers"][0]["byteLength"] = len(data)
        head = json.dumps(doc, separators=(",", ":"), allow_nan=False).encode()
        head += b" " * (-len(head) % 4)
        return (
            struct.pack(
                "<4sIII4s", b"glTF", 2, 28 + len(head) + len(data), len(head), b"JSON"
            )
            + head
            + struct.pack("<I4s", len(data), b"BIN\0")
            + data
        )

    def crag(self, x, y, z, r, h, small=False):
        # Oblique fracture planes, tilted bedding, asymmetric shoulders and wet feet.
        if y < 0.22 and h > 0.044:
            for i in range(round(x - r) - 1, round(x + r) + 2):
                for j in range(round(z - r) - 1, round(z + r) + 2):
                    self.shore[i, j].append((x, z, r))
        u = self.r.uniform
        count = 6 if small else self.r.choice((9, 11, 13))
        a = u(0, tau)
        phase = u(0, tau)
        skew = u(-0.34, 0.34)
        tilt = u(-0.33, 0.33)
        mode = self.r.randrange(3)
        ring = []
        for j in range(count):
            t = tau * (j + u(-0.22, 0.22)) / count
            l = u(0.82, 1.19)
            ring.append((l * cos(t), l * sin(t), t))
        base = self.r.choice((0xE2DFD9, 0xC4CAD3, 0xE2DFD1, 0xA6A39F, 0xE5E5DC))
        # Keep the placement stream identical to the former ring mesh. Each
        # ring vertex drew four uniforms. All fracture work is local to this rock.
        courses = 3 if small else (5, 6, 5)[mode]
        for _ in range(count * courses * 4):
            self.r.random()
        rng = random.Random(phase)
        u = rng.uniform
        verts, fs = [], []

        def clamp(t):
            return min(1, max(0, t))

        def point(X, Y, Z):
            return (
                x + r * (X * cos(a) - Z * sin(a)),
                y + h * Y,
                z + r * 0.86 * (Z * cos(a) + X * sin(a)),
            )

        if small:
            # Water-worn scree. Unfold the sides away from the crown in UV
            # space so the cap has area too, with no wrap seam across it.
            for level, width in ((-0.42, 0.92), (0.44, 1), (0.89, 0.57)):
                for dx, dz, t in ring:
                    w = width * u(0.97, 1.03)
                    X = dx * (0.86 + 0.25 * sin(phase)) * w + 0.6 * skew * level
                    Z = dz * (0.77 + 0.22 * cos(phase)) * w + level * 0.096
                    p = point(X, level + tilt * X + 0.06 * sin(2 * t + phase), Z)
                    n = unit(
                        (cos(t + a), level * 0.8 if level < 0.7 else 1.55, sin(t + a))
                    )
                    damp = 0.26 + 0.74 * clamp((p[1] - 0.084) * 11) if y < 0.18 else 1
                    c = tint(base, damp * u(0.78, 1.18) * clamp(level + 0.62))
                    if y < 0.18:
                        # Creek stones are darker, with olive algae below the
                        # splash line, so they sit in the bed rather than on it.
                        algae = clamp((0.2 - p[1]) * 9)
                        c = tuple(
                            round(q * 0.61 * (1 - algae * f))
                            for q, f in zip(c, (0.42, 0.2, 0.55))
                        ) + (255,)
                    span = (width * r + (1 - level) * h * 0.68) * 0.83
                    verts.append((p, n, c, (x + dx * span, z + dz * span)))
            for j in range(2 * count):
                k = j + 1 if (j + 1) % count else j + 1 - count
                fs.extend((j, j + count, k, k, j + count, k + count))
            # A centre vertex keeps even concave crowns consistently wound.
            p = point(skew * 0.534, 0.94 + tilt * skew * 0.534, 0.096 * 0.89)
            damp = 0.26 + 0.74 * clamp((p[1] - 0.084) * 11) if y < 0.18 else 1
            verts.append(
                (p, (0, 1, 0), tint(base, damp * (0.78 if y < 0.18 else 1)), (x, z))
            )
            if r >= 0.33:
                verts.append(
                    (
                        point(-skew * 0.252, -0.46, -0.04032),
                        (0, -1, 0),
                        tint(base, 0.22),
                        (x, z),
                    )
                )
            for j in range(count):
                k = (j + 1) % count
                fs.extend((3 * count, 2 * count + k, 2 * count + j))
                if r >= 0.33:
                    fs.extend((3 * count + 1, j, k))
        else:
            # Intersect tilted granite beds with two joint families. Cut the
            # shoulders back independently so the cracks open towards daylight.
            def dot(p, q):
                return sum(i * j for i, j in zip(p, q))

            def clip(poly, n, limit):
                cut = []
                for i, p in enumerate(poly):
                    q = poly[i - 1]
                    dp, dq = dot(p, n) - limit, dot(q, n) - limit
                    if (dp < 0) != (dq < 0):
                        cut.append(
                            tuple(v + (w - v) * dp / (dp - dq) for v, w in zip(p, q))
                        )
                    if dp < 0:
                        cut.append(p)
                return cut

            def frame(n):
                along = unit(cross((0, 1, 0) if abs(n[1]) < 0.86 else (1, 0, 0), n))
                return along, cross(n, along)

            # A common envelope holds the footprint. A crossing fracture can
            # release one smaller wedge on either side of the main split.
            sides = []
            # Most river boulders flare at the foot. The exposed side is cut
            # further back than the lee, so no pair of faces rises in parallel.
            for j in range(10):
                t = (j + u(-0.29, 0.29)) * tau / 10
                rake = 0.21 + 0.16 * cos(t - phase) + u(-0.11, 0.12)
                sides.append(((cos(t), rake, sin(t)), u(0.83, 1.05)))
            dip = (u(-0.37, 0.37), 1, u(-0.29, 0.29))
            joint = (1, u(-0.36, 0.36), u(-0.48, 0.48))
            offset = u(-0.42, 0.42)
            seam = (u(-0.55, 0.55), u(-0.32, 0.32), 1)
            shift = u(-0.4, 0.4)
            slabs = []
            for sign in (-1, 1):
                main = (tuple(sign * v for v in joint), sign * offset + 0.009)
                if r > 1.55 and (sign * offset > 0 or mode == 2):
                    for k in (-1, 1):
                        slabs.append(
                            [main, (tuple(k * v for v in seam), k * shift + 0.008)]
                        )
                else:
                    slabs.append([main])
            rng.shuffle(slabs)
            for idx, cuts in enumerate(slabs):
                height = u(1.0, 1.09) if idx == 0 else u(0.43, 0.90)
                top = (dip[0] + u(-0.14, 0.14), 1, dip[2] + u(-0.13, 0.13))
                planes = cuts + [((0, -1, 0), 0.56), (top, height)]
                for n, d in sides + cuts:
                    if (n, d) in sides:
                        planes.append((n, d + u(-0.08, 0.08)))
                    bevel = u(0.37, 1.06)
                    spall = u(0.19, 0.46) if (n, d) in sides else u(0.065, 0.23)
                    planes.append(
                        (
                            tuple(v + bevel * w for v, w in zip(n, top)),
                            d + bevel * height - spall * min(1, height / 0.8),
                        )
                    )
                for face, (norm, dist) in enumerate(planes):
                    normal = unit(norm)
                    s, t = frame(normal)
                    origin = tuple(v * dist / dot(norm, norm) for v in norm)
                    poly = [
                        tuple(o + i * v + j * w for o, v, w in zip(origin, s, t))
                        for i, j in ((-4, -4), (4, -4), (4, 4), (-4, 4))
                    ]
                    for k, (n, d) in enumerate(planes):
                        if k != face:
                            poly = clip(poly, n, d)
                        if not poly:
                            break
                    if len(poly) < 3:
                        continue
                    # Transform the plane normal by the inverse transpose. The
                    # two texture axes are perpendicular in metres, even on a
                    # steep, thin flake. Share a vertex across each face fan.
                    nx, ny, nz = norm
                    normal = unit(
                        (
                            (nx * cos(a) - nz * sin(a)) / r,
                            ny / h,
                            (nz * cos(a) + nx * sin(a)) / (0.86 * r),
                        )
                    )
                    right, up = frame(normal)
                    # Vary the grain between adjacent cuts without stretching it.
                    angle = phase + 1.77 * idx + 0.42 * face
                    right = tuple(
                        cos(angle) * v + sin(angle) * w for v, w in zip(right, up)
                    )
                    up = cross(normal, right)
                    world = [point(*p) for p in poly]
                    bands = [world]
                    if y < 0.22:
                        for line in (0.125, 0.235):
                            if (
                                min(p[1] for p in world)
                                < line
                                < max(p[1] for p in world)
                            ):
                                above = bands.pop()
                                bands.extend(
                                    (
                                        clip(above, (0, 1, 0), line),
                                        clip(above, (0, -1, 0), -line),
                                    )
                                )
                    shade = u(0.83, 1.08) * (0.46 if face < len(cuts) else 1)
                    scale = 0.63 + 0.08 * sin(phase)
                    shared = {}
                    for band in bands:
                        # Both sides of a long edge use the same cut, including
                        # across UV seams. A fan keeps the cut in the silhouette.
                        loop = []
                        for i, q in enumerate(band):
                            prev = band[i - 1]
                            edge = minus(q, prev)
                            if dot(edge, edge) > 0.72**2:
                                loop.append(
                                    tuple((a + b) * 0.5 for a, b in zip(q, prev))
                                )
                            loop.append(q)
                        subdivide = len(loop) > len(band)
                        if subdivide:
                            loop.append(
                                tuple(sum(axis) / len(band) for axis in zip(*band))
                            )
                        ids = []
                        for p in loop:
                            p = tuple(round(v, 5) for v in p)
                            if p not in shared:
                                px, py, pz = p
                                wet = (
                                    0.18 + 0.82 * clamp((py - 0.125) / 0.11)
                                    if y < 0.22
                                    else 1
                                )
                                ao = 0.55 + 0.45 * clamp((py - y) / h * 2.7)
                                lichen = clamp(
                                    normal[1] * 0.79
                                    + 0.41 * sin(px * 2 + pz * 3)
                                    + 0.27 * cos(pz * 5 - px)
                                    - 0.25
                                )
                                c = tint(base, shade * wet * ao)
                                col = tuple(
                                    round(q * (1 - f * lichen))
                                    for q, f in zip(c, (0.53, 0.27, 0.73))
                                ) + (255,)
                                uv = (dot(p, right) * scale, dot(p, up) * scale)
                                shared[p] = len(verts)
                                n = unit(
                                    (
                                        normal[0] + 0.11 * cos(py * 4 + 2.7 * pz),
                                        normal[1] + 0.11 * sin(px * 5 + 2 * pz),
                                        normal[2] + 0.11 * cos(px * 3 - 3.4 * py),
                                    )
                                )
                                verts.append((p, n, col, uv))
                            if shared[p] not in ids:
                                ids.append(shared[p])
                        if subdivide and len(ids) > 3:
                            centre = ids.pop()
                            for j in range(len(ids)):
                                fs.extend((centre, ids[j - 1], ids[j]))
                        else:
                            for j in range(1, len(ids) - 1):
                                fs.extend((ids[0], ids[j], ids[j + 1]))
            # Apply the same erosion to both sides of each UV seam. Keep
            # hairline slivers planar if displacement would fold them over.
            weathered = []
            for (px, py, pz), n, c, uv in verts:
                strength = 0.074 * clamp((py - y) / 0.42)
                p = (
                    round(px + strength * sin(4 * py + 2.7 * pz), 5),
                    round(py + strength * cos(5 * px + 2 * pz), 5),
                    round(pz + strength * sin(3 * px - 3.4 * py), 5),
                )
                weathered.append((p, n, c, uv))
            for i in range(0, len(fs), 3):
                p, q, t = [weathered[j][0] for j in fs[i : i + 3]]
                if dot(cross(minus(q, p), minus(t, p)), verts[fs[i]][1]) <= 0:
                    break
            else:
                verts = weathered
        # Render and hit detection use exactly the same triangles. Only tiny
        # gravel is excluded, consistent with the original movement threshold.
        if not small or r >= 0.33:
            keys = [
                self.positions.setdefault(
                    tuple(round(v, 5) for v in p), len(self.positions)
                )
                for p, *_ in verts
            ]
            self.faces.extend(
                [keys[j] for j in fs[i : i + 3]] for i in range(0, len(fs), 3)
            )
        self.add("moss" if small and x * z % 4 < 1 else "stone", verts, fs)

    def boulder(self, x, y, z, r, h, ground, moisture=0, dress=False):
        """A glacial erratic: an eroded, rounded mass cut by a few joint
        planes, sunk into the soil, lichened on top and damp at the foot."""
        if y < 0.22:
            for i in range(round(x - r) - 1, round(x + r) + 2):
                for j in range(round(z - r) - 1, round(z + r) + 2):
                    self.shore[i, j].append((x, z, r))
        rng = random.Random(round(x * 1000 + z * 7919))
        u = rng.uniform
        a = u(0, tau)
        base = rng.choice((0xD8D5CE, 0xC4C8CC, 0xD6D2C6, 0xB4B0A8, 0xDAD8CE))
        # Icosphere: level 3 for the big stones, level 2 for the rest.
        t = (1 + sqrt(5)) / 2
        pts = [unit(p) for p in (
            (-1, t, 0), (1, t, 0), (-1, -t, 0), (1, -t, 0),
            (0, -1, t), (0, 1, t), (0, -1, -t), (0, 1, -t),
            (t, 0, -1), (t, 0, 1), (-t, 0, -1), (-t, 0, 1))]
        tris = [
            (0, 11, 5), (0, 5, 1), (0, 1, 7), (0, 7, 10), (0, 10, 11),
            (1, 5, 9), (5, 11, 4), (11, 10, 2), (10, 7, 6), (7, 1, 8),
            (3, 9, 4), (3, 4, 2), (3, 2, 6), (3, 6, 8), (3, 8, 9),
            (4, 9, 5), (2, 4, 11), (6, 2, 10), (8, 6, 7), (9, 8, 1)]
        levels = 3 if r > 2.7 else 2
        coarse = tris
        for level in range(levels):
            if level == levels - 1:
                # Collide against the level below the rendered mesh.
                coarse = tris
            mids = {}

            def mid(i, j):
                key = (min(i, j), max(i, j))
                if key not in mids:
                    mids[key] = len(pts)
                    pts.append(unit(tuple((p + q) / 2 for p, q in zip(pts[i], pts[j]))))
                return mids[key]

            tris = [
                q
                for i, j, k in tris
                for q in (
                    (i, mid(i, j), mid(k, i)),
                    (j, mid(j, k), mid(i, j)),
                    (k, mid(k, i), mid(j, k)),
                    (mid(i, j), mid(j, k), mid(k, i)),
                )
            ]
        waves = [
            (unit((u(-1, 1), u(-1, 1), u(-1, 1))), f, amp, u(0, tau))
            for f, amp, n in ((1.4, 0.13, 3), (3.2, 0.055, 4), (7.5, 0.02, 5))
            for _ in range(n)
        ]
        joints = []
        # Fracture planes: several sharp joints cut the eroded mass, so the
        # stone reads as split granite rather than a smooth pebble.
        q0 = u(0, tau)
        for k in range(rng.choice((3, 4, 5))):
            q = q0 + k * tau / 4.6 + u(-0.5, 0.5)
            joints.append((unit((cos(q), u(-0.35, 0.45), sin(q))), u(0.52, 0.8)))
        if rng.random() < 0.8:
            joints.append((unit((u(-0.4, 0.4), 1, u(-0.4, 0.4))), u(0.55, 0.75)))
        sx, sz = u(0.9, 1.1), u(0.78, 0.95)
        sink = min(0.9, 0.25 + 0.25 * r)
        out = []
        for d in pts:
            n = sum(amp * sin(f * sum(p * q for p, q in zip(d, w)) + ph) for w, f, amp, ph in waves)
            p = tuple(c * (1 + n) for c in d)
            for jn, jd in joints:
                e = sum(i * j for i, j in zip(p, jn)) - jd
                if e > 0:
                    p = tuple(c - k * e * 0.95 for c, k in zip(p, jn))
            X, Y, Z = p
            # Broader below: the foot flares into the soil.
            flare = 1 + 0.18 * max(0, -Y)
            X, Z = X * r * sx * flare, Z * r * sz * flare
            out.append((
                x + X * cos(a) - Z * sin(a),
                y - sink + (Y + 0.55) / 1.3 * (h + sink),
                z + Z * cos(a) + X * sin(a),
            ))
        normals = [[0.0, 0.0, 0.0] for _ in out]
        for i, j, k in tris:
            fn = cross(minus(out[j], out[i]), minus(out[k], out[i]))
            for m in (i, j, k):
                for c in range(3):
                    normals[m][c] += fn[c]
        normals = [unit(n) for n in normals]
        # Classify the rendered foot against the same surface its detail stands on.
        clearance = [py - ground(px, pz) for px, py, pz in out]
        if dress:
            # One outermost ground intersection per sector, including the
            # uphill side, where the rock may be seated well above its pivot.
            edges = {}
            phase = q0 / tau
            for tri in tris:
                for i, j in zip(tri, (tri[1], tri[2], tri[0])):
                    a0, a1 = clearance[i], clearance[j]
                    if (a0 < 0) == (a1 < 0):
                        continue
                    t = a0 / (a0 - a1)
                    px = out[i][0] + t * (out[j][0] - out[i][0])
                    pz = out[i][2] + t * (out[j][2] - out[i][2])
                    dx, dz = px - x, pz - z
                    distance = sqrt(dx * dx + dz * dz)
                    if distance < 0.3 * r:
                        continue
                    sector = int(((atan2(dz, dx) / tau + phase) % 1) * 7)
                    if sector not in edges or distance > edges[sector][0]:
                        edges[sector] = (distance, px, pz, dx / distance, dz / distance)
            self.rock_contacts.append((x, z, moisture, list(edges.values())))

        verts = []
        for p, n, above in zip(out, normals, clearance):
            px, py, pz = p
            wet = 0.18 + 0.82 * min(1, max(0, (py - 0.125) / 0.11)) if y < 0.22 else 1
            coarse_growth = sin(px * 2.1 + pz * 1.7 + q0) * cos(pz * 2.6 - py * 1.3)
            fine_growth = sin(px * 6.7 - pz * 3.1 + py * 4.4)
            pockets = min(1, max(0, 0.46 + 0.65 * coarse_growth + 0.24 * fine_growth))
            # Soil splash and damp moss vary in both height and coverage.
            # The dry spaces between pockets retain the exposed granite.
            foot = 1 - (0.22 + 0.32 * pockets) * max(0, 1 - max(0, above) / 0.46)
            ao = 0.72 + 0.28 * min(1, max(0, n[1] + 0.6))
            spots = sin(px * 1.7 + pz * 2.3) * cos(pz * 1.1 - px * 0.6) + 0.55 * sin(px * 4.3 + pz * 3.7 + py * 2.9)
            lichen = min(1, max(0, (n[1] * 1.1 - 0.3 + 0.7 * spots) * 2.6))
            reach = (0.34 + 1.12 * pockets) * (0.62 + 0.48 * moisture)
            ground_moss = (0.42 + 0.58 * pockets) * max(0, 1 - max(0, above) / reach)
            moss = max((0.55 + 0.21 * moisture) * lichen, (0.54 + 0.46 * moisture) * ground_moss)
            if dress:
                # Climb higher in damp pockets, leaving dry faces exposed.
                growth = min(1, pockets * (0.9 + moisture))
                moss = min(1, moss + growth * max(0, 1 - max(0, above) / (reach + 0.28)) * 0.52)
            mottle = 1 + 0.1 * sin(px * 2.3 + py * 1.7) * cos(pz * 1.9 - px * 0.7) + 0.06 * sin(pz * 5.3 + py * 4.1)
            c = tint(base, wet * foot * ao * mottle)
            col = tuple(
                round(q * (1 - f * moss)) for q, f in zip(c[:3], (0.62, 0.30, 0.81))
            ) + (255,)
            verts.append(((round(px, 5), round(py, 5), round(pz, 5)), n, col, None))

        # Each stone gets its own texture rotation and offset, so the same
        # crack never lines up on two neighbouring rocks.
        spin = [u(0, tau) for _ in range(3)]
        shift = [(u(0, 9), u(0, 9)) for _ in range(3)]

        def project(p, ax):
            px, py, pz = p
            s0, s1 = [(pz, py), (px, pz), (px, py)][ax]
            c, s = cos(spin[ax]), sin(spin[ax])
            return ((c * s0 - s * s1) * 0.55 + shift[ax][0], (s * s0 + c * s1) * 0.55 + shift[ax][1])

        # Box-project each region onto the axis its surface faces. Triangles
        # that straddle two regions get their own vertices, so the texture
        # never smears across a seam.
        axes = [max(range(3), key=lambda i: abs(n[i])) for _, n, _, _ in verts]
        verts = [(p, n, c, project(p, ax)) for (p, n, c, _), ax in zip(verts, axes)]
        # Share identical projections across faces to leave room for bank details.
        projected = {(i, ax): i for i, ax in enumerate(axes)}
        fs = []
        for tri in tris:
            if axes[tri[0]] == axes[tri[1]] == axes[tri[2]]:
                fs.extend(tri)
                continue
            fn = cross(minus(verts[tri[1]][0], verts[tri[0]][0]), minus(verts[tri[2]][0], verts[tri[0]][0]))
            ax = max(range(3), key=lambda i: abs(fn[i]))
            for i in tri:
                if (i, ax) not in projected:
                    p, n, c, _ = verts[i]
                    projected[i, ax] = len(verts)
                    verts.append((p, n, c, project(p, ax)))
                fs.append(projected[i, ax])
        used = sorted({i for tri in coarse for i in tri})
        keys = {i: self.positions.setdefault(verts[i][0], len(self.positions)) for i in used}
        self.faces.extend([keys[i] for i in tri] for tri in coarse)
        live = sorted(set(fs))
        index = {i: k for k, i in enumerate(live)}
        self.add("stone", [verts[i] for i in live], [index[i] for i in fs])

    def dress_rock_contacts(self, ground, river, on_path):
        self.rock_soil = []
        deposits = {}
        # The existing scenery RNG determines cover and plant locations.
        # Every added clump uses an independent stream, including its gravel.
        scenery_rng = self.r
        try:
            for x, z, moisture, edges in self.rock_contacts:
                rng = self.r = random.Random(round(x * 1637 + z * 6211))
                rng.shuffle(edges)
                for _, px, pz, dx, dz in edges[:round(2 + 3 * moisture)]:
                    if on_path(px, pz, 0.45):
                        continue
                    # Scatter a little earth beyond the contact, with clear
                    # space between these patches and on the walking routes.
                    self.rock_soil.append((px, pz, rng.uniform(0.85, 1.32)))
                    offset = rng.uniform(0.16, 0.39)
                    x1 = px + dx * offset
                    z1 = pz + dz * offset
                    y1 = ground(x1, z1)
                    if y1 < 0.10 or abs(x1 - river(z1)) < 2.92 or on_path(x1, z1, 0.42):
                        continue
                    if min(abs(z1 - bridge) for bridge in BRIDGES) < 3 and abs(x1 - river(z1)) < 7:
                        continue
                    self.deposit_sand(deposits, px, pz, dx, dz, ground)
                    # A patch climbs the rock, then trails off in smaller
                    # cushions along the slope. Keep some exposed fractures.
                    width = rng.uniform(0.36, 0.54) + moisture * 0.12
                    if not on_path(px, pz, width):
                        if rng.random() > 0.48 + moisture * 0.5:
                            width *= 0.68
                        self.moss_bank(px - dz * width * 0.62, pz + dx * width * 0.62, dx, dz, width * (1.03 + 0.22 * moisture), ground, rng)
                        side = rng.choice((-1, 1)) * width * 0.67
                        for offset, scale in ((side, 0.79), (-side * 0.78, 0.55)):
                            a, b = x1 - dz * offset, z1 + dx * offset
                            if not on_path(a, b, width * scale) and ground(a, b) > 0.1:
                                self.moss_bank(a, b, dx, dz, width * scale, ground, rng)
                        self.rock_tuft(x1, z1, ground, moisture, rng)
                    for k in range(rng.randrange(1, 4)):
                        side = rng.uniform(-0.49, 0.49)
                        away = rng.uniform(0.06, 0.45)
                        a, b = x1 + dx * away - dz * side, z1 + dz * away + dx * side
                        size = rng.uniform(0.12, 0.27) / (1 + k * 0.62)
                        if not on_path(a, b, size) and ground(a, b) > 0.1:
                            self.crag(a, ground(a, b) - size * 0.22, b, size, size * 0.81, True)
            self.sand_surface(deposits, ground, on_path, river)
        finally:
            self.r = scenery_rng

    def deposit_sand(self, deposits, x, z, dx, dz, ground):
        # Extend the sediment farther downhill. Adjacent contacts contribute
        # to one height field, including where two rocks meet.
        slope = ground(x, z) - ground(x + dx, z + dz)
        reach = 0.81 + 0.36 * max(-1, min(1, slope)) + 0.11 * sin(x + z)
        for i in range(round(7 * x) - 10, round(7 * x) + 11):
            for j in range(round(7 * z) - 10, round(7 * z) + 11):
                a, b = i / 7 - x, j / 7 - z
                along = a * dx + b * dz
                across = a * dz - b * dx
                # A concave apron starts behind the contact and gradually
                # flattens out. Vary the edge with world-space drainage lines.
                run = max(0, along + 0.18) / reach
                t = 1 - run - 0.54 * across ** 2 + 0.07 * sin(i * 0.62 + j * 0.35)
                if t <= 0 or along < -0.72:
                    continue
                h = 0.32 * t ** 2 * min(1, (along + 0.72) / 0.42)
                deposits[i, j] = max(deposits.get((i, j), 0), h)

    def sand_surface(self, deposits, ground, on_path, river):
        # The grid divides every metre evenly so its diagonals follow the
        # terrain triangles. Smooth the deposited depth, never the terrain.
        verts, faces, indices = [], [], {}
        for i, j in list(deposits):
            x, z = i / 7, j / 7
            if ground(x, z) < 0.08 or on_path(x, z, 0.18) or abs(x - river(z)) < 2.65:
                del deposits[i, j]
        for i, j in deposits:
            x, z = i / 7, j / 7
            y = ground(x, z)
            h = sum(deposits.get((i + a, j + b), 0) * (2 - abs(a)) * (2 - abs(b))
                    for a in (-1, 0, 1) for b in (-1, 0, 1)) / 16
            # Lower the last two rows into the ground even when a path or
            # water cutoff clips the thick part of a deposit.
            for step in (1, 2):
                if any((i + a * step, j + b * step) not in deposits
                       for a, b in ((1, 0), (-1, 0), (0, 1), (0, -1))):
                    h *= 0 if step == 1 else 0.52
                    break
            edge = min(1, h / 0.095)
            wet = min(1, h / 0.28)
            color = tint(0xFFE6B4, 1 - 0.52 * wet)[:3] + (round(255 * edge),)
            indices[i, j] = len(verts)
            verts.append(((x, y + h + 0.005, z), color, (x * 4.2, z * 4.2)))
        for (i, j), a in indices.items():
            b = indices.get((i, j + 1))
            c = indices.get((i + 1, j))
            d = indices.get((i + 1, j + 1))
            if None not in (b, c, d):
                faces.extend((a, b, c, c, b, d))
        if not faces:
            return
        normals = [[0., 0., 0.] for _ in verts]
        for j in range(0, len(faces), 3):
            tri = faces[j:j + 3]
            a, b, c = (verts[k][0] for k in tri)
            normal = cross(minus(b, a), minus(c, a))
            for k in tri:
                for axis in range(3):
                    normals[k][axis] += normal[axis]
        live = sorted(set(faces))
        remap = {k: i for i, k in enumerate(live)}
        self.add("path", [(verts[k][0], unit(normals[k]), *verts[k][1:]) for k in live],
                 [remap[k] for k in faces])

    def moss_bank(self, x, z, dx, dz, width, ground, rng):
        # Uneven lobes with a buried outer skirt. Sample the actual triangles
        # under each vertex so the downhill edge stays seated on steep banks.
        verts, faces = [], []
        count = 10
        rim = [rng.uniform(0.7, 1.19) for _ in range(count)]
        height = width * rng.uniform(0.32, 0.49)
        for row, (radius, rise) in enumerate(((0.26, 1), (0.75, 0.52), (1, 0))):
            for i, length in enumerate(rim):
                angle = tau * i / count
                u, v = cos(angle), sin(angle)
                across = width * radius * length * u
                out = width * (radius * length * v * 0.67 + 0.1)
                a, b = x + dx * out - dz * across, z + dz * out + dx * across
                y = ground(a, b) + (height * rise * rng.uniform(0.78, 1.12) if row < 2 else -0.095)
                normal = unit(((dx * v - dz * u) * radius, 1.2 - radius, (dz * v + dx * u) * radius))
                color = tint((0xD9F9AC, 0xAACB7C, 0x675439)[row], rng.uniform(0.74, 1))
                verts.append(((a, y, b), normal, color, (a * 1.55, b * 1.55)))
                if row:
                    j = (row - 1) * count + i
                    k = (row - 1) * count + (i + 1) % count
                    faces.extend((j, j + count, k, k, j + count, k + count))
        for i in range(1, count - 1):
            faces.extend((0, i, i + 1))
        self.add("moss", verts, faces)

    def rock_tuft(self, x, z, ground, moisture, rng):
        # Fold the blades along their ribs and spread them around the root
        # rather than making the clump from crossed cards.
        verts, faces = [], []
        for blade in range(rng.randrange(5, 9)):
            angle = blade * 2.4 + rng.uniform(-0.45, 0.45)
            dx, dz = cos(angle), sin(angle)
            root = rng.uniform(0.015, 0.079)
            x0, z0 = x + dx * root, z + dz * root
            y0 = ground(x0, z0) - 0.025
            h = rng.uniform(0.16, 0.32)
            lean = rng.uniform(0.09, 0.21)
            width = rng.uniform(0.011, 0.027)
            pigment = rng.choice((0x647D34, 0x7F943C, 0x64763F) if moisture > 0.42
                                 else (0x8B8A4F, 0x9E965B, 0x838348))
            first = len(verts)
            for row, t in enumerate((0, 0.39, 0.75)):
                for side in (-1, 0, 1):
                    spread = side * width * (1 - 0.72 * t)
                    fold = (1 - abs(side)) * width * 0.28
                    along = lean * t * t + fold
                    pos = (x0 + dx * along - dz * spread,
                           y0 + h * t,
                           z0 + dz * along + dx * spread)
                    normal = unit((-dx - side * dz * 0.48, 0.48, -dz + side * dx * 0.48))
                    verts.append((pos, normal, tint(pigment, 0.55 + 0.58 * t), (0.5 + 0.5 * side, t)))
                if row:
                    for side in (0, 1):
                        i = first + 3 * (row - 1) + side
                        faces.extend((i, i + 1, i + 3, i + 1, i + 4, i + 3))
            verts.append(((x0 + dx * lean, y0 + 0.93 * h, z0 + dz * lean),
                          unit((-dx, 0.71, -dz)), tint(pigment), (0.5, 1)))
            faces.extend((first + 6, first + 7, first + 9, first + 7, first + 8, first + 9))
        self.add("foliage", verts, faces)

    def spruce_profile(self, h):
        a = self.r.uniform(0, pi)
        col = tint(
            self.r.choice([0xB4C7A9, 0xD6DDBA, 0xC4D7B5, 0xA9C6AE, 0xBCC9B8, 0xC9CFA6]),
            self.r.uniform(0.72, 1.14),
        )
        w = h * self.r.uniform(0.33, 0.55)
        return a, col, w

    def spruce(self, x, y, z, h, far=False, crown=1.0, tiers=13, gnawed=False):
        a, col, w = self.spruce_profile(h)
        self.firs += 1
        silver = self.firs % 3 == 2
        if silver:
            col = tint(0xB6D7D1)
        if not far:
            self.pine(x, y, z, h, a, w * crown, col, tiers, gnawed, silver)
            return
        # Fold the canopy around the trunk. Recessed seams keep the
        # branches connected as the crown twists and tapers upward.
        rng = random.Random(round(x * 7919 + z * 1000))
        self.tube((x, y, z), (x, y + 0.76 * h, z), h * 0.014, h * 0.004,
                  0x64513C, 4, caps=False, mat="bark", exact=True)
        col = tuple(round(q * f) for q, f in zip(col, (0.62, 0.70, 0.68))) + (255,)
        verts, faces = [], []
        sides = 14
        profile = (.8, .97, .86, .55, .19) if silver else (1, 1, .91, .75, .38)
        for level, taper in enumerate(profile):
            for j in range(sides):
                theta = a + level * 0.29 + tau * (j + rng.uniform(-0.15, 0.15)) / sides
                dx, dz = cos(theta), sin(theta)
                tip = j % 2 == 0
                reach = w * taper * rng.uniform(0.85, 1.15) * (0.65 if tip else 0.075)
                height = level / 4
                if level in (1, 2, 3):
                    height += rng.uniform(-0.06, 0.01) if tip else 0.04
                point = (x + reach * dx, y + h * height, z + reach * dz)
                uv = (0.14 if tip else 0.5, 1 - level / 4)
                verts.append((point, unit((dx, 0.85, dz)), col, uv))
                if level:
                    i = len(verts) - 1
                    k = level * sides + (j + 1) % sides
                    faces.extend((i - sides, i, k, i - sides, k, k - sides))
        self.add("spruce", verts, faces)

    def pine(self, x, y, z, h, a, w, col, tiers, gnawed, silver):
        # Tapered, fluted trunk with a buttressed base. Use the fissured
        # granite texture lengthwise, tinted to match the lower limbs.
        rng = random.Random(x * 27 + z)
        verts, faces = [], []
        rings = [(0, 0.45), (0.09, 0.225), (0.53, 0.135), (0.87, 0.067), (1, 0.015)]
        if gnawed:
            # Meadow trunks start 49 cm below grade. Cut a scalloped waist
            # 40 cm above the soil, using a separate seed for the tooth marks.
            cuts = random.Random(round(x * 47 + z * 101))
            for level in (0.72, 0.9, 1.07):
                t = level / h
                rings.append((t, 0.45 - min(t, 0.09) * 2.5 - max(t - 0.09, 0) * 0.09 / 0.44))
            rings = sorted((t, r) for t, r in rings if t != 0.09 or t * h > 1.12)
        for height, radius in rings:
            seam = len(verts)
            for j in range(11):
                angle = a + tau * j / 10
                r = radius * (1 + 0.11 * cos(5 * angle))
                level = h * height
                color = tint(0xA99E87 if silver else 0x986F50, 0.76 + 0.19 * cos(angle * 5))
                if gnawed and 0.71 < level < 1.08:
                    if abs(level - 0.9) < 0.01:
                        r *= 0.75 + 0.19 * cos(angle)
                        color = tint(0xFFE0A0, cuts.uniform(0.82, 1.08))
                    level += cuts.uniform(-0.04, 0.04)
                pos = (x + r * cos(angle), y + level, z + r * sin(angle))
                if j == 10:
                    pos, _, color, _ = verts[seam]
                i = len(verts)
                verts.append((pos, (cos(angle), 0, sin(angle)), color, (j / 10, height * h / 3)))
                if height and j:
                    faces.extend((i - 12, i - 1, i, i - 12, i, i - 11))
        self.add("bark", verts, faces)

        start = rng.uniform(0.16, 0.38)
        tone = rng.uniform(0.23, 0.39)
        taper = rng.uniform(1.25, 1.68)
        sweep = rng.uniform(-0.25, 0.02)
        # Silver fir has horizontal whorls, upward tips and flatter sprays.
        if silver:
            start = rng.uniform(.22, .31)
            tone, taper, sweep = .44, 1.05, .09
        needle = (.72, .9, .88) if silver else (.60, .90, .58)
        wind = rng.uniform(0, tau)
        for tier in range(tiers):
            v = tier / tiers
            top = y + h * (start + (1 - start) * v)
            count = rng.choice((5, 5, 6))
            spread = w * (0.074 + 0.44 * (1 - v**taper)) * rng.uniform(0.84, 1.1)
            for j in range(count):
                angle = a + tier * 2.4 + (j + rng.uniform(-0.18, 0.18)) * tau / count
                dx, dz = cos(angle), sin(angle)
                r = spread * rng.uniform(0.72, 1.14) * (1 + 0.12 * cos(angle - wind))
                base = top + h * rng.uniform(-0.012, 0.012)
                slope = sweep + rng.uniform(-0.15, 0.14) + 0.81 * v**4
                sag = (.045 if silver else .12) * (1 - v)
                light = tone * rng.uniform(0.78, 1.12) * (0.84 + 0.3 * v)
                leaf = tuple(
                    round(q * light * f) for q, f in zip(col, needle)
                ) + (255,)

                # Bend the central spray at midspan. All side shoots start on
                # that exact broken line so their stems stay attached in profile.
                def spine(t, sag=sag, dx=dx, dz=dz, base=base, slope=slope, r=r):
                    drop = sag * (1 - abs(2 * t - 1))
                    return x + dx * t * r, base + r * (slope * t - drop), z + dz * t * r

                if tier < (5 if tiers == 13 else 2):
                    # Exposed, tapered timber beneath the lower canopy.
                    thick = min(0.052, r * 0.023)
                    limb = []
                    for k in range(3):
                        turn = k * tau / 3
                        n = (dz * cos(turn), sin(turn), -dx * cos(turn))
                        pos = tuple(u + thick * d for u, d in zip(spine(0), n))
                        limb.append((pos, n, tint(0x705038), (k / 3, 0)))
                    limb.append((spine(0.5), (0, 1, 0), tint(0x604636), (0.5, r / 3)))
                    self.add("bark", limb, (0, 1, 3, 1, 2, 3, 2, 0, 3))

                roll = rng.uniform(-0.55, 0.55) * (.44 if silver else 1)
                width = rng.uniform(0.28, 0.36) * r * (1.3 if tiers < 13 else 1)
                spray = []
                normal = unit((dx, 1.34, dz))
                for t in (0, 0.5, 1):
                    px, py, pz = spine(t)
                    # Near-black at the stem, paler blue-green new growth at the tip.
                    color = tuple(
                        round(q * (0.2 + 0.8 * t) + (tip - q) * 0.18 * t * t * light)
                        for q, tip in zip(leaf[:3], (150, 196, 170))
                    ) + (255,)
                    for edge in (-1, 1):
                        side = width * edge * cos(roll)
                        pos = (
                            px + dz * side,
                            py + edge * width * sin(roll),
                            pz - dx * side,
                        )
                        spray.append((pos, normal, color, ((edge + 1) / 2, 1 - t)))
                self.add("bough", spray, (0, 1, 3, 0, 3, 2, 2, 3, 5, 2, 5, 4))

                # The upper crown needs vertical sprays between the whorls.
                # Incline the shoots away from the stem and curl them upward
                # at the leader, where a horizontal spray vanishes in profile.
                if tier >= 3:
                    lean = 1.28 + 0.23 * sin(7 * angle)
                    rise = slope + 0.22 * v
                    reach = 0.89 * r
                    upright = []
                    for edge, t in ((-1, 0), (1, 0), (1, 1), (-1, 1)):
                        offset = edge * r * (0.44 + 0.1 * v)
                        side = offset * cos(lean)
                        upright.append(
                            (
                                x + dx * t * reach + dz * side,
                                base + rise * t * reach + offset * sin(lean),
                                z + dz * t * reach - dx * side,
                            )
                        )
                    self.panel("bough", upright, leaf, n=normal)

                if tiers < 13:
                    continue
                # Short pendant fans split away on independent axes. Vary their
                # pitch and roll so the full limb has depth from below as well.
                for side in (-1, 1):
                    px, py, pz = spine(rng.uniform(0.18, 0.46))
                    turn = angle + side * rng.uniform(0.38, 0.93)
                    length = r * rng.uniform(0.52, 0.74)
                    vx, vz = length * cos(turn), length * sin(turn)
                    pitch = slope + (rng.uniform(-.12, .14) if silver else rng.uniform(-.48, .04))
                    tilt = side * rng.uniform(0.58, 1.27)
                    fan = []
                    for edge, t in ((-1, 0), (1, 0), (1, 1), (-1, 1)):
                        offset = edge * 0.42
                        fan.append(
                            (
                                px + vx * t + vz * offset * cos(tilt),
                                py + length * (pitch * t + offset * sin(tilt)),
                                pz + vz * t - vx * offset * cos(tilt),
                            )
                        )
                    self.panel("bough", fan, leaf, n=normal)

        # Short ascending shoots surround the terminal bud, even where
        # the last horizontal needles disappear at distance.
        for j in range(5):
            angle = a + j * 2.4
            dx, dz = cos(angle), sin(angle)
            width = 0.044 * h
            reach = 0.034 * h if j else 0
            points = []
            for edge, t in ((-1, 0), (1, 0), (1, 1), (-1, 1)):
                points.append(
                    (
                        x + dx * t * reach + dz * edge * width,
                        y + h * (0.887 + t * (0.125 if not j else 0.1)),
                        z + dz * t * reach - dx * edge * width,
                    )
                )
            self.panel("bough", points, leaf, n=unit((dx, 1.34, dz)))

    def cladding(self, x, y, z, w, h, d, c, axis, side):
        # Rounded weather boards with separate sunlit lips and recessed joints.
        length = w if axis == 2 else d
        depth = (d if axis == 2 else w) * 0.5
        count = max(1, round(h / 0.256))
        for j in range(count):
            last = None
            for f in (0, 0.18, 0.54, 0.84, 1):
                off = side * (depth + 0.005 + 0.059 * sin(pi * f))
                b = y - h / 2 + (j + f) * h / count
                row = [
                    (x + u, b, z + off) if axis == 2 else (x + off, b, z + u)
                    for u in (-length / 2, length / 2)
                ]
                if last:
                    t = side * sin(pi * f)
                    n = (0, -cos(pi * f), t) if axis == 2 else (t, -cos(pi * f), 0)
                    uv = [
                        (q[0 if axis == 2 else 2] / 2.86, -q[1] / 2.11)
                        for q in [last[0], last[1], row[1], row[0]]
                    ]
                    self.panel(
                        "board",
                        [last[0], last[1], row[1], row[0]],
                        tint(c, 0.86 + 0.17 * sin(j * 4.25 + y) - 0.29 * (f == 0.18)),
                        uv,
                        n,
                    )
                last = row

    def froth(self, x, z, size, angle):
        # Narrow wake ribbons spread behind obstacles. Fade the ends before
        # scrolling the foam through them so the moving tile has no hard rim.
        rng = random.Random(x * 31 + z)
        # Wakes stream downstream: long and narrow, never cross-channel bars.
        speed = size * rng.uniform(1.6, 2.8)
        drift = 0.08 * sin(angle) + 0.06 * cos(z / 6)
        for bank in (-1, 1):
            if rng.random() < 0.17:
                continue
            width = size * rng.uniform(0.22, 0.38)
            verts = []
            indices = []
            for j in range(5):
                t = j * 0.25
                spread = size * bank * (0.12 + 0.24 * t + 0.06 * sin(t * 5))
                X = x + spread + drift * t
                Z = z + speed * (t - 0.34)
                for k in (-1, 0, 1):
                    alpha = 0 if k else round(72 * sin(pi * t) * (1 - 0.5 * t))
                    verts.append(
                        (
                            (X + k * width, 0.092 + 0.004 * sin(Z * 11), Z),
                            (0, 1, 0),
                            (216, 231, 226, alpha),
                            (-Z / 1.53, 0.5 + 0.28 * k),
                        )
                    )
                if j:
                    i = 3 * j
                    for u in (i, i + 1):
                        indices.extend([u - 3, u, u - 2, u - 2, u, u + 1])
            self.add("foam", verts, indices)

    def boards(self, x, y, z, side):
        # Interior contact shadows under the sill, supply boxes and workbench.
        vs = []
        fs = []
        for j in range(33):
            t = (j - 16) * 0.25
            for i in range(37):
                u = (i - 18) * 0.25
                dist = min(
                    4.32 - abs(u),
                    3.94 - abs(t),
                    max(abs(u * side - 2) - 1.21, abs(t - 2.8) - 0.54),
                    max(abs(u * side + 2.87) - 0.58, abs(t + 3.18) - 0.52),
                    max(abs(u * side + 3.05) - 0.57, abs(t - 1.37) - 1.23),
                )
                c = tint(0xE2C59D, min(1, max(0.16, 0.29 + dist * 1.19)))
                k = len(vs)
                vs.append(((x + u, y + 0.005, z + t), (0, 1, 0), c, (t / 2.5, u / 2)))
                if i < 36 and j < 32:
                    fs.extend([k, k + 37, k + 1, k + 1, k + 37, k + 38])
        self.add("board", vs, fs)

    def forest_floor(self, ground, river, huts, rocks, trunks):
        # Trace the grass triangles so soil patches lie on the walkable slope.
        rng = random.Random(601)
        patches = {}

        def patch(x, z, r, colour, rock_contact=False):
            for i in range(round(x - r) - 1, round(x + r) + 2):
                for j in range(round(z - r) - 1, round(z + r) + 2):
                    distance = sqrt((i - x) ** 2 + (j - z) ** 2)
                    weight = min(1, (r - distance) * 0.81 + 0.25 * sin(2 * i + 3 * j))
                    if (
                        weight > patches.get((i, j), (0, 0))[0]
                        and abs(i - river(j)) > (3.0 if rock_contact else 3.7)
                        and (not rock_contact or self.tracks.get((i, j), 0) < 0.38)
                    ):
                        patches[i, j] = (weight, colour)

        for x, z, r in rocks:
            patch(x, z, r + 1.24, 0x8E7C60)
        for x, z, r in self.rock_soil:
            patch(x, z, r, 0x8A7658, rock_contact=True)
        for x, z in huts:
            for a in range(-4, 5, 2):
                for side in (-1, 1):
                    patch(x + a, z + 4 * side, 1.56, 0xB49D79)
                    patch(x + 4.4 * side, z + a, 1.47, 0xB49D79)
        for x, z in trunks:
            if abs(x) > 93 or abs(z) > 93:
                continue
            patch(x, z, rng.uniform(2.15, 3.54), 0xAF8657)
            if abs(x - river(z)) < 9 or any(
                abs(x - u) < 7 and abs(z - v) < 6 for u, v in huts
            ):
                continue
            # Buttress roots flatten and bury their tips on the local slope.
            for j in range(5):
                angle = tau * (j + rng.random() * 0.54) / 5
                dx, dz = cos(angle), sin(angle)
                length = rng.uniform(0.91, 2.1)
                bend = rng.uniform(-0.24, 0.24)
                verts = []
                faces = []
                for k, (t, w, h) in enumerate(
                    (
                        (0.12, 0.15, 0.28),
                        (0.33, 0.096, 0.116),
                        (0.67, 0.064, 0.071),
                        (1, 0.015, -0.025),
                    )
                ):
                    off = bend * sin(t * pi)
                    for edge in (-1, 0, 1):
                        u = x + dx * t * length - dz * (off + w * edge)
                        v = z + dz * t * length + dx * (off + w * edge)
                        pos = (u, ground(u, v) + (h if not edge else -0.033), v)
                        n = unit((-dz * edge, 0.65, dx * edge))
                        verts.append(
                            (
                                pos,
                                n,
                                tint(0x966D4D, 0.49 if edge else 0.92),
                                (t * 1.35, edge * 0.085),
                            )
                        )
                    if k:
                        for i in (3 * k, 3 * k + 1):
                            faces.extend((i - 3, i - 2, i, i, i - 2, i + 1))
                self.add("stone", verts, faces)

        soil = []
        faces = []
        indices = {}
        verts, fs = self.meadow
        for i in range(0, len(fs), 3):
            tri = [verts[t] for t in fs[i : i + 3]]
            if not any((p[0], p[2]) in patches for p, *_ in tri):
                continue
            for (x, y, z), n, _, _ in tri:
                key = (x, y, z)
                if key not in indices:
                    weight, colour = patches.get((x, z), (0, 0xAF986A))
                    tint_soil = tint(colour, 0.85 + 0.15 * sin(x * 3 + z))[:3] + (
                        round(198 * weight),
                    )
                    indices[key] = len(soil)
                    soil.append(((x, y + 0.004, z), n, tint_soil, (x / 1.76, z / 1.76)))
                faces.append(indices[key])
        self.add("path", soil, faces)

    def contact(self, rocks, huts, trunks):
        # Bake soft contact shadows into the near-ground vertex colours.
        shade = defaultdict(lambda: 1.0)
        for x, z, r in (
            rocks + [(x, z, 5.3) for x, z in huts] + [(x, z, 1.65) for x, z in trunks]
        ):
            for i in range(round(x - r) - 2, round(x + r) + 3):
                for j in range(round(z - r) - 2, round(z + r) + 3):
                    dist = sqrt((i - x) ** 2 + (j - z) ** 2)
                    shade[i, j] = min(shade[i, j], max(0.24, 0.29 + (dist - r) * 0.32))
        for x, z, radius in self.rock_soil:
            for i in range(round(x) - 1, round(x) + 2):
                for j in range(round(z) - 1, round(z) + 2):
                    dist = sqrt((i - x) ** 2 + (j - z) ** 2)
                    shade[i, j] = min(shade[i, j], 1 - 0.47 * max(0, 1 - dist / radius))
        # Conifer drip lines. Needle duff and canopy shade reach past the trunk
        # flare to a ragged edge, so the meadow fades into the stand floor and
        # neighbouring crowns merge into one continuous shaded understorey.
        duff = {}
        for x, z in trunks:
            if abs(x) > 104 or abs(z) > 104:
                continue
            reach = 4.1 + 0.85 * sin(x * 0.71 + z * 1.37)
            for i in range(round(x - reach) - 2, round(x + reach) + 3):
                for j in range(round(z - reach) - 2, round(z + reach) + 3):
                    dist = sqrt((i - x) ** 2 + (j - z) ** 2)
                    edge = (
                        reach
                        + 0.62 * sin(1.7 * i + 2.3 * j)
                        + 0.41 * cos(0.9 * i - 1.4 * j)
                    )
                    weight = min(1, max(0, (edge - dist) / 2.3))
                    if weight > duff.get((i, j), 0):
                        duff[i, j] = weight
        needle = (138, 116, 78)
        straw = {}
        for x, z, r in getattr(self, "dry", ()):
            for i in range(round(x - r) - 2, round(x + r) + 3):
                for j in range(round(z - r) - 2, round(z + r) + 3):
                    edge = r + 0.5 * sin(1.9 * i + 1.3 * j) + 0.3 * cos(0.7 * i - 2.1 * j)
                    w = min(1, max(0, (edge - sqrt((i - x) ** 2 + (j - z) ** 2)) / 1.6))
                    straw[i, j] = max(straw.get((i, j), 0), w)
        for k, (vs, _) in self.groups.items():
            if k.startswith(("grass ", "path ")):
                for j, (p, n, c, t) in enumerate(vs):
                    a = shade[p[0], p[2]]
                    litter = min(1, (1 - a) * 1.3)
                    fall = duff.get((p[0], p[2]), 0)
                    cure = straw.get((p[0], p[2]), 0)
                    if cure:
                        c = tuple(round(q * (1 - 0.6 * cure) + d * 0.6 * cure) for q, d in zip(c[:3], (168, 150, 96))) + (c[3],)
                    # Desaturate towards rust-olive litter, then dim under the crown.
                    mix = 0.58 * fall
                    dim = 1 - 0.26 * fall
                    vs[j] = (
                        p,
                        n,
                        tuple(
                            min(
                                255,
                                round(
                                    (q * a * (1 + litter * f) * (1 - mix) + d * mix)
                                    * dim
                                ),
                            )
                            for q, f, d in zip(c, (0.62, -0.13, -0.39), needle)
                        )
                        + (c[3],),
                        t,
                    )

    def floor(self, ground, river, huts, doors=None):
        # Worn paths converge on the three crossings. Fade the edges into meadow.
        tracks = defaultdict(float)
        for n, (a, b) in enumerate(huts):
            side = 1 if a > 0 else -1
            end = min(BRIDGES, key=lambda j: abs(j - b))
            dx, dz = doors[n] if doors else (-side, 0)
            for j in range(161):
                f = j / 160
                x = (
                    (a + dx * 5) * (1 - f)
                    + (river(end) + side * 4.8) * f
                    + 1.8 * sin(f * tau)
                )
                z = (b + dz * 5 - 2 * abs(dx)) * (1 - f) + end * f + 2.5 * sin(f * pi)
                for i in range(round(x) - 2, round(x) + 3):
                    for k in range(round(z) - 2, round(z) + 3):
                        tracks[i, k] = max(
                            tracks[i, k],
                            min(
                                1,
                                1.62
                                - sqrt((x - i) ** 2 + (z - k) ** 2)
                                + 0.18 * sin(k * 2 + i),
                            ),
                        )

        self.tracks = tracks
        vs = []
        fs = []
        for z in range(-100, 101):
            for x in range(-100, 101):
                d = abs(x - river(z))
                y = ground(x, z)
                n = unit(
                    (
                        ground(x - 1, z) - ground(x + 1, z),
                        2,
                        ground(x, z - 1) - ground(x, z + 1),
                    )
                )
                c = tint(
                    0x938469 if d < 3.8 else 0xB8FA93,
                    0.92
                    + 0.20 * sin(0.4 * x + 0.23 * z)
                    + 0.13 * cos(0.13 * x - 0.29 * z)
                    + self.r.uniform(-0.1, 0.1),
                )
                # Cool, saturated grass on the damp slopes; straw at the crests.
                patch = (
                    0.50
                    + 0.24 * sin(0.49 * x + 0.17 * z)
                    + 0.26 * cos(0.32 * z - 0.13 * x)
                )
                c = tuple(
                    round(q * (lo + (hi - lo) * patch))
                    for q, lo, hi in zip(
                        c, (0.54, 0.83, 0.66, 1), (1.28, 1.06, 0.51, 1)
                    )
                )
                # Broad 40–90 m swathes of cured straw and lusher hollows, then
                # pull the whole meadow toward a muted alpine olive.
                dry = min(1, max(0,
                    0.5
                    + 0.55 * sin(x * 0.047 + z * 0.031 + 1.3)
                    + 0.35 * cos(x * 0.026 - z * 0.058 + 0.4)
                    - 0.4 * max(0, 1 - (d - 4) / 14)
                    + 0.08 * (y - 6)
                ))
                dry = dry * dry * (3 - 2 * dry)
                c = tuple(
                    q * (1 + 0.6 * dry * (k - 1)) for q, k in zip(c[:3], (1.32, 1.04, 0.66))
                )
                # Hollows hold moisture and shade: darker, cooler green.
                # Convex shoulders and steep faces bake to straw and soil.
                bend = (
                    ground(x - 2, z) + ground(x + 2, z) + ground(x, z - 2) + ground(x, z + 2)
                ) / 4 - y
                steep = sqrt(1 - n[1] * n[1]) / max(n[1], 0.2)
                hollow = min(1, max(-1, bend * 1.6))
                if hollow > 0:
                    c = tuple(q * (1 - 0.22 * hollow * f) for q, f in zip(c, (1.1, 0.8, 0.55)))
                else:
                    c = tuple(q * (1 - 0.5 * hollow * (k - 1)) for q, k in zip(c, (1.25, 1.05, 0.7)))
                soil = min(0.45, max(0, (steep - 0.55) * 0.8))
                c = tuple(q * (1 - soil) + v * soil for q, v in zip(c, tint(0xA48A66)))
                grey = sum(c) / 3
                c = tuple(min(255, round(0.93 * (grey + (q - grey) * 0.52))) for q in c[:3]) + (255,)
                wear = tracks[x, z]
                earth = tint(0xE2B071, 0.92 + 0.23 * sin(x * 3 + z))
                c = tuple(round(q * (1 - wear) + v * wear) for q, v in zip(c, earth))
                i = len(vs)
                vs.append(
                    (
                        (x, y + 0.016, z),
                        n,
                        c,
                        ((x + 0.4 * sin(z * 0.37)) / 5, (z + 0.5 * cos(0.23 * x)) / 5),
                    )
                )
                if x < 100 and z < 100:
                    fs.extend([i, i + 201, i + 1, i + 1, i + 201, i + 202])
        self.meadow = (vs, fs)
        self.add("grass", vs, fs)
        # Match the underlying triangulation exactly so steep bits do not float.
        path = []
        for i in range(0, len(fs), 3):
            tri = [vs[k] for k in fs[i : i + 3]]
            if not any(tracks[p[0], p[2]] > 0.05 for p, *_ in tri):
                continue
            for (x, y, z), n, _, _ in tri:
                alpha = round(213 * tracks[x, z])
                path.append(
                    (
                        (x, y + 0.008, z),
                        n,
                        tint(0xE8BE8A)[:3] + (alpha,),
                        (x / 2, z / 2),
                    )
                )
        self.add("path", path, list(range(len(path))))

        def occlusion(x, z):
            # Shade the bed beneath stones. A wider penumbra follows large boulders.
            shade = 1.0
            for u, t, r in self.shore[round(x), round(z)]:
                d = sqrt((u - x) ** 2 + (t - z) ** 2)
                shade = min(shade, max(0.17, (d - r * 0.44) / (0.16 + 0.8 * r)))
            return shade

        # Vary each side independently. Fade back to the original width at
        # the timber crossings and keep the bank below the deck.
        def bank_width(z, side):
            clear = min(1, min(abs(z - a) for a in BRIDGES) * 0.35)
            return 3.08 + clear * (
                0.44 * sin(z * 0.32 + side * 2)
                + 0.24 * cos(z * 0.76 - side)
                + 0.095 * sin(4 * z + side)
            )

        vs = []
        fs = []
        for k in range(1201):
            z = k / 6 - 100
            for j in range(41):
                step = abs(j - 20)
                side = 1 if j >= 20 else -1
                width = bank_width(z, side)
                shelf = 0.38 + 0.21 * sin(0.83 * z + side) + 0.098 * cos(4 * z)
                height = 0.15 + 0.032 * sin(1.3 * z + side) + 0.016 * cos(z * 5)
                if step < 16:
                    d = step / 15
                    reach = d * (width + shelf)
                    h = (
                        0.031
                        + 0.006 * sin(12 * z + 5 * reach)
                        + 0.008 * cos(6 * reach - z * 2)
                    )
                    h += 0.054 * max(0, min(1, (reach - width + 0.47) * 1.6))
                    edge = reach - width
                    if edge < -0.34:
                        # Submerged bed darkens towards the deeper channel.
                        shade = 0xBDAF8A
                        damp = 0.9 - 0.34 * min(1, -edge / width)
                    else:
                        # Saturated silt at the waterline dries up the shelf.
                        shade = 0x9E8A68
                        damp = 0.56 + 0.44 * max(0, min(1, (edge - 0.18) / 0.4))
                    n = (0, 1, 0)
                else:
                    # Root shadow, undercut, overhanging turf, then grass.
                    # Graded wet bank: saturated mud lip at the waterline,
                    # drier silt up the face, then turf rolling into meadow.
                    offset, h, shade, slope = [
                        (0.11, 0.072, 0x5E4D38, 0.95),
                        (0.34, height * 0.62, 0x7B5F47, 0.8),
                        (0.59, height, 0xA3825E, 0.38),
                        (0.98, height * 0.71, 0xA29B64, 0.16),
                        (1.31, -0.042, 0xACC97D, 0),
                    ][step - 16]
                    reach = width + shelf + offset
                    n = unit((-slope * side, 1, 0))
                x = river(z) + side * reach
                c = tint(
                    shade,
                    occlusion(x, z)
                    * (0.97 + 0.21 * sin(4 * x - 2 * z))
                    * (damp if step < 16 else 1),
                )
                i = len(vs)
                vs.append(
                    (
                        (x, ground(x, z) + h, z),
                        n,
                        c,
                        ((x + side * h + 0.07 * sin(z * 3)) / 2.1, z / 2.1),
                    )
                )
                if k < 1200 and j < 40:
                    fs.extend([i, i + 41, i + 1, i + 1, i + 41, i + 42])
        self.add("gravel", vs, fs)
        vs = []
        fs = []
        riffle = random.Random(301)
        for k in range(1345):
            z = k / 6 - 112
            for j in range(31):
                f = (j - 15) / 15
                x = river(z) + f * (bank_width(z, 1 if f >= 0 else -1) + 0.15)
                i = len(vs)
                n = unit(
                    (
                        riffle.gauss(0, 0.07)
                        + 0.03 * sin(2.1 * x + 0.7 * z + sin(z * 1.3))
                        + 0.02 * sin(1.9 * z - 1.3 * x),
                        1,
                        riffle.gauss(0, 0.08)
                        + 0.022 * cos(1.7 * x + 2.3 * z + sin(x * 2.9))
                        + 0.018 * cos(0.8 * z - 2.9 * x),
                    )
                )
                channel = abs(f - 0.18 * sin(z * 0.48) - 0.07 * cos(z * 0.72))
                flow = min(
                    1.0, max(0.0, 1.24 - channel * 1.41 + 0.04 * sin(z * 0.37 + 1.7 * x) + 0.03 * sin(0.23 * z - 2.3 * x))
                )
                # Clear shallows show the bed. The deeper run carries a cool
                # sky reflection. Blend continuously with depth, no hard switch.
                shade = occlusion(x, z)
                # Under a deck the surface sees no sky: no sheen, dark water.
                under = 1 - 0.4 * max(0.0, min(1.0, (3.6 + 0.5 * sin(1.7 * x + 0.9 * z) - min(abs(z - b) for b in BRIDGES)) / 2.6)) ** 2
                shade *= 0.55 + 0.45 * under
                # Tannin-stained mountain water: olive-brown, not pool teal.
                # Sky visibility travels in alpha; the tint only marks depth.
                shallow = tint(0x58604C)
                deep = tint(0x2C3A33, 0.85 + 0.2 * sin(x + z * 0.44))
                depth = flow * flow
                c = tuple(
                    round(s + (d - s) * depth) for s, d in zip(shallow[:3], deep[:3])
                ) + (round(255 * min(1.0, occlusion(x, z)) * (under - 0.6) / 0.4),)
                vs.append(
                    (
                        (
                            x,
                            0.075 + 0.006 * sin(5 * x + 1.3 * z),
                            z,
                        ),
                        n,
                        c,
                        (
                            (0.8 * x - 0.6 * z) / 4.6,
                            (0.6 * x + 0.8 * z + 0.22 * sin(z) + 0.1 * cos(z * 2)) / 4.1,
                        ),
                    )
                )
                if j < 30 and k < 1344:
                    fs.extend([i, i + 31, i + 1, i + 1, i + 31, i + 32])
        self.add("water", vs, fs)
        # Foam collars where the current wraps each emergent stone. A bright
        # pillow on the upstream face trails into a broken wake downstream
        # (+z), so stones break the surface rather than rest on it.
        stones = sorted(
            {s for cell in self.shore.values() for s in cell},
            key=lambda s: (-s[2], s[0], s[1]),
        )
        collars = 0
        for u, t, r in stones:
            if collars >= 96 or r < 0.14:
                break
            side = 1 if u >= river(t) else -1
            if abs(u - river(t)) > bank_width(t, side) - 0.1:
                continue
            if min(abs(t - a) for a in BRIDGES) < 4.6:
                continue
            collars += 1
            verts = []
            indices = []
            for j in range(12):
                angle = tau * j / 12
                dx, dz = cos(angle), sin(angle)
                trail = max(0.0, dz)
                pillow = max(0.0, -dz)
                broken = 0.62 + 0.38 * sin(3 * angle + u * 1.7 + t)
                for reach, alpha in (
                    (0.72 * r, 178 * (0.7 + 0.3 * pillow)),
                    (1.04 * r + 0.07 + 0.18 * r * trail, 128 * broken),
                    ((1.42 * r + 0.24) * (1 + 0.85 * trail), 0),
                ):
                    X = u + dx * reach
                    Z = t + dz * reach * 0.93
                    verts.append(
                        (
                            (X, 0.094 + 0.003 * sin(Z * 11 + X * 3), Z),
                            (0, 1, 0),
                            (222, 234, 230, round(alpha)),
                            (-Z / 1.53, X / 1.53),
                        )
                    )
                n = (j + 1) % 12
                for k in (0, 1):
                    a, b = 3 * j + k, 3 * n + k
                    indices.extend((a, a + 1, b, b, a + 1, b + 1))
            self.add("foam", verts, indices)

    def wall_shading(self, x, y, z):
        for name, (vertices, _) in self.groups.items():
            if not name.startswith("board "):
                continue
            for i, (p, n, c, uv) in enumerate(vertices):
                u, h, t = abs(p[0] - x), p[1] - y, abs(p[2] - z)
                if u > 4.49 or t > 4.1 or not 0 <= h <= 3.06:
                    continue
                if max(u - 4.1, t - 3.71) < 0:
                    continue
                # Wall quads only have corner vertices: one even interior tone.
                a = 0.8
                vertices[i] = (p, n, tuple(round(q * a) for q in c[:3]) + (255,), uv)

    def log(
        self,
        x,
        end,
        y,
        z,
        side,
        shade,
        *,
        corner=False,
        along_z=False,
    ):
        # Split bark rim, displaced saw cuts and annual rings.
        rng = random.Random(x + z * 13 + y)
        count = 15
        reach = rng.uniform(0.105, 0.142)
        points = []
        colors = tint(shade, rng.uniform(0.62, 1.12))
        angle_offset = rng.uniform(0, tau)
        # Some rounds have been split with a maul.
        split = rng.choice([0.06, 0.15, 0.32, 0.56, 1.05])
        for j in range(count):
            angle = tau * j / count
            r = reach * rng.uniform(0.92, 1.08)
            dy = min(r * cos(angle), reach * split)
            dz = r * sin(angle)
            points.append(
                (
                    dy * cos(angle_offset) - dz * sin(angle_offset),
                    dy * sin(angle_offset) + dz * cos(angle_offset),
                )
            )
        heart = None
        if not corner and rng.random() < 0.5:
            # A quarter or third of a larger round: a pie wedge with the
            # heart at one corner and bark across the outer arc.
            span = rng.uniform(1.5, 2.2)
            big = reach * rng.uniform(1.45, 1.7)
            arc = [
                (big * cos(angle_offset + span * (j / (count - 2) - 0.5)) * rng.uniform(0.96, 1.03),
                 big * sin(angle_offset + span * (j / (count - 2) - 0.5)) * rng.uniform(0.96, 1.03))
                for j in range(count - 1)
            ]
            wedge = [(0.0, 0.0)] + arc
            mx = sum(p[0] for p in wedge) / count
            my = sum(p[1] for p in wedge) / count
            points = [(p[0] - mx, p[1] - my) for p in wedge]
            heart = (points[0], 0.45 / big)
        if corner:
            points = [
                (0.13 * cos(tau * j / count), 0.131 * sin(tau * j / count))
                for j in range(count)
            ]
            reach = 0.131

        def orient(a, b, c):
            return (c, b, a) if along_z else (a, b, c)

        scale = rng.uniform(0.27, 0.44) / reach
        cuts = [
            (orient(end - side * 0.002, y, z), orient(-side, 0, 0), colors, (0.5, 0.5))
        ]
        for j, (dy, dz) in enumerate(points):
            ay, az = points[j - 1]
            self.panel(
                "board",
                [
                    orient(x, y + ay, z + az),
                    orient(x, y + dy, z + dz),
                    orient(end, y + dy, z + dz),
                    orient(end, y + ay, z + az),
                ],
                tint(0xB89A74 if heart and j in (0, 1) else 0x714832),
                [(0, j / 19), (0, (j + 1) / 19), (0.73, (j + 1) / 19), (0.73, j / 19)],
                unit(orient(0, ay + dy, az + dz)),
            )
            cuts.append(
                (
                    orient(end - side * 0.002, y + dy, z + dz),
                    orient(-side, 0, 0),
                    colors,
                    (
                        0.5 + dy * scale + 0.099 * sin(angle_offset),
                        0.5 + dz * scale + 0.099 * cos(angle_offset),
                    )
                    if heart is None
                    else (
                        0.5 + (dy - heart[0][0]) * heart[1],
                        0.5 + (dz - heart[0][1]) * heart[1],
                    ),
                )
            )
        if heart:
            (hy, hz), k = heart
            cuts[0] = (*cuts[0][:3], (0.5 - hy * k, 0.5 - hz * k))
        self.add(
            "end",
            cuts,
            [k for j in range(count) for k in (0, 1 + j, 1 + (j + 1) % count)],
        )

    def roundlog(self, a, b, r, col, rng, taper=1.0, mat="log"):
        """Barked round log from a to b with sawn end grain at both ends."""
        r0 = r * rng.uniform(0.93, 1.07)
        r = r * taper
        # Consume the original artwork draws here so grouping cannot move scenery.
        uv = (rng.uniform(0, 1), rng.uniform(0, 1))
        turn = rng.uniform(0, tau)
        end_colors = (0x8A7258, 0x7A7264, 0x8E7A62, 0x6E665A)
        shades = tuple(tint(rng.choice(end_colors), rng.uniform(0.45, 0.75)) for _ in range(2))
        assert not self.object_id and not self.lift
        self.round_logs.append(RoundLog(a, b, (2 * r0, 2 * r), mat, col, uv, turn, shades))

    def build_round_logs(self):
        for index, group in enumerate(log_groups(self.round_logs)):
            # Midrange minimises the maximum displacement at each end (12.5 mm).
            radii = [(min(ds) + max(ds)) / 4 for ds in zip(*(t.diameters for t in group))]
            length = (group[0].length + group[-1].length) / 2
            name = f"roundlog-{index}"
            self.instances[name] = [t.placement(length) for t in group]
            with self.scene_object(name):
                self.log_mesh(group[len(group) // 2], radii, length)

    def log_mesh(self, sample, radii, length):
        sides = 32
        a, b = (0, 0, 0), (0, 0, length)
        col, turn = sample.color, sample.turn
        self.tube(a, b, *radii, col, sides, caps=False, mat=sample.material, uv0=sample.uv, exact=True)
        axis, u, v = (0, 0, 1), (-1, 0, 0), (0, -1, 0)
        for origin, rad, sign, shade in zip((a, b), radii, (-1, 1), sample.shades):
            n = tuple(sign * q for q in axis)
            scale = lambda c, f: tuple(min(255, round(q * f)) for q in c[:3]) + (255,)
            # The end grain darkens through the sapwood to a bark rim.
            rim = tint(col, 0.42) if isinstance(col, int) else scale(col, 0.42)
            verts = [(origin, n, scale(shade, 1.08), (0.5, 0.5))]
            for k in range(sides):
                t = tau * k / sides
                d = tuple(cos(t) * p + sin(t) * q for p, q in zip(u, v))
                verts.append(
                    (
                        tuple(o + rad * e for o, e in zip(origin, d)),
                        n,
                        rim,
                        (0.5 + 0.47 * cos(t + turn), 0.5 + 0.47 * sin(t + turn)),
                    )
                )
            faces = []
            for j in range(sides):
                left, right = 1 + j, 1 + (j + 1) % sides
                faces.extend((0, left, right) if sign > 0 else (0, right, left))
            self.add("end", verts, faces)

    def weather(self, ground, river, huts=(), windows=()):
        """Silver the built timber, then stain it where splash and damp reach."""
        rooms = [(h[0], h[1], ground(h[0], h[1]) + 0.42, *(h[2:4] if len(h) > 2 else (4.4, 4.1))) for h in huts]

        def shade(x, y, z):
            # Rooms get little sky: dim them, and darken the floor-wall and
            # wall-ceiling junctions as contact occlusion would.
            for a, b, floor, ex, ez in rooms:
                if abs(x - a) < ex and abs(z - b) < ez and floor - 0.5 < y < floor + 3.2:
                    k = lambda t: min(1, max(0, t))
                    low = 0.6 + 0.4 * k((y - floor) / 1.3)
                    high = 1 - 0.3 * k((y - floor - 1.9) / 0.7)
                    edge = min(ex - abs(x - a), ez - abs(z - b))
                    deep = 0.85 + 0.15 * k(edge / 1.4)
                    return min(0.999, 1.2 * low * high * deep * (0.8 + 0.2 * k(edge / 0.6)))
            return 1.0

        for name, (vs, fs) in self.groups.items():
            if name.split()[0] not in ("board", "end", "log"):
                continue
            for i, (pos, n, c, uv) in enumerate(vs):
                x, y, z = pos
                lum = 0.3 * c[0] + 0.55 * c[1] + 0.15 * c[2]
                # Sun and rain silver the exposed tops first.
                grey = 0.42 if n[1] < 0.5 else 0.58
                col = [lum + (q - lum) * (1 - grey) for q in c[:3]]
                # Board-scale tone so neighbouring planks never match.
                tone = 1 + 0.09 * sin(x * 7.3 + z * 5.1 + y * 3.7) * cos(z * 2.9 - x * 4.3)
                h = y - ground(x, z)
                splash = max(0.0, min(1.0, 1 - h / 0.5))
                damp = max(0.0, min(1.0, 1 - (abs(x - river(z)) - 3) / 4)) * max(
                    0.0, min(1.0, 1 - (y - 0.2) / 1.6)
                )
                stain = max(splash * 0.55, damp * 0.7)
                col = [
                    q * tone * (1 - stain * (1 - k))
                    for q, k in zip(col, (0.46, 0.52, 0.38))
                ]
                dim = shade(x, y, z)
                if dim < 1:
                    # Worn, sun-warmed floorboards; smoke-dark ceiling boards.
                    if n[1] > 0.8:
                        col = [q * f for q, f in zip(col, (1.16, 1.08, 0.96))]
                    elif n[1] < -0.8:
                        col = [q * f for q, f in zip(col, (0.74, 0.72, 0.7))]
                col = [q * dim for q in col]
                vs[i] = (pos, n, tuple(min(255, max(0, round(q))) for q in col) + c[3:], uv)

    @staticmethod
    def surface(c):
        """Dark or grey hardware reads as worn iron, everything else as wood."""
        r, g, b = (c >> 16) & 255, (c >> 8) & 255, c & 255
        hi, lo = max(r, g, b), min(r, g, b)
        return "tin" if hi < 0x70 or (hi - lo < 0x16 and hi < 0xA0) else "board"

    def block(self, x, y, z, w, h, depth, c):
        # Trim, hardware and furniture get a real surface instead of a flat tint.
        if not isinstance(c, int):
            return super().block(x, y, z, w, h, depth, c)
        self.timber(x, y, z, w, h, depth, c, self.surface(c))

    def tube(self, start, end, r0, r1, color, segments=8, caps=True, mat=None, uv0=(0.0, 0.0), exact=False):
        if not isinstance(color, int):
            return super().tube(start, end, r0, r1, color, segments, caps)
        brown = ((color >> 16) & 255) - (color & 255) > 0x16
        mat = mat or ("log" if brown and max(r0, r1) < 0.14 else self.surface(color))
        if mat == "board" and max(r0, r1) < 0.14:
            # Poles and braces: weathered roundwood, not sawn plank stripes.
            mat = "log"
        if not exact:
            segments = max(segments, 18 if max(r0, r1) > 0.075 else 10)
        axis = unit(minus(end, start))
        length = sqrt(sum(q * q for q in minus(end, start)))
        u = unit(cross(axis, (0, 1, 0) if abs(axis[1]) < 0.9 else (0, 0, 1)))
        v = cross(axis, u)
        col = tint(color)
        verts, faces = [], []
        for k in range(segments + 1):
            a = tau * k / segments
            d = tuple(cos(a) * p + sin(a) * q for p, q in zip(u, v))
            for origin, r, t in ((start, r0, 0.0), (end, r1, length)):
                pos = tuple(o + r * e for o, e in zip(origin, d))
                if mat == "bark":
                    # Bark fissures run along the stem.
                    verts.append((pos, d, col, (uv0[0] + a * max(r0, r1) / 0.55, uv0[1] + t / 0.75)))
                else:
                    verts.append((pos, d, col, (uv0[0] + t / 2.5, uv0[1] + a * max(r0, r1) / 0.9)))
            if k:
                i = 2 * k
                faces.extend((i - 2, i, i - 1, i - 1, i, i + 1))
        if caps:
            for origin, r, sign in ((start, r0, -1), (end, r1, 1)):
                base = len(verts)
                n = tuple(sign * q for q in axis)
                verts.append((origin, n, col, (0.5, 0.5)))
                for k in range(segments):
                    a = tau * k / segments
                    d = tuple(cos(a) * p + sin(a) * q for p, q in zip(u, v))
                    pos = tuple(o + r * e for o, e in zip(origin, d))
                    verts.append((pos, n, col, (0.5 + cos(a) * r / 0.6, 0.5 + sin(a) * r / 0.6)))
                for k in range(segments):
                    a, b = base + 1 + k, base + 1 + (k + 1) % segments
                    faces.extend((base, a, b) if sign > 0 else (base, b, a))
        self.add(mat, verts, faces)

    def timber(self, x, y, z, w, h, d, c, mat="board", upright=False):
        # Box with continuous wall courses and outward normals on both sides.
        a, b = x - w / 2, x + w / 2
        f, g = z - d / 2, z + d / 2
        lo, hi = y - h / 2, y + h / 2
        face = tint(c)
        # Posts, jambs and battens run their grain up the member.
        upright = upright or h > 3 * max(w, d)
        # Each member starts somewhere else in the plank texture.
        ou = 0.0
        ov = 0.0
        for X, Z, U, V in [(a, g, b, g), (b, g, b, f), (b, f, a, f), (a, f, a, g)]:
            u0, u1 = (X, U) if X != U else (Z, V)
            self.panel(
                mat,
                [(X, lo, Z), (U, lo, V), (U, hi, V), (X, hi, Z)],
                face,
                [
                    (-lo / 2.5, u0 / 2),
                    (-lo / 2.5, u1 / 2),
                    (-hi / 2.5, u1 / 2),
                    (-hi / 2.5, u0 / 2),
                ]
                if upright
                else [
                    (u0 / 2.5 + ou, -lo / 2 + ov),
                    (u1 / 2.5 + ou, -lo / 2 + ov),
                    (u1 / 2.5 + ou, -hi / 2 + ov),
                    (u0 / 2.5 + ou, -hi / 2 + ov),
                ],
            )
        self.panel(
            mat,
            [(a, hi, g), (b, hi, g), (b, hi, f), (a, hi, f)],
            face,
            [(a / 2, g / 2), (b / 2, g / 2), (b / 2, f / 2), (a / 2, f / 2)],
        )
        self.panel(
            mat,
            [(a, lo, f), (b, lo, f), (b, lo, g), (a, lo, g)],
            face,
            [(a / 2, f / 2), (b / 2, f / 2), (b / 2, g / 2), (a / 2, g / 2)],
        )
