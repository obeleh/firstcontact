#!/usr/bin/env python3
"""Builds assets/embassy-interior.glb: the Embassy's wallpaper and panelling (#814).

Run with uv run --with pillow scripts/make-embassy-interior.py from the
repository root. The walls come from the map itself, so rerun this after
moving a wall, door or window of the main building.

Wallpaper and panel faces lie under a millimetre off the plaster, closer than
a bullet hole is drawn, so holes stay visible. Only the mouldings stand proud.
"""
import io
import json
import math
import struct
from itertools import pairwise
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

OUT = Path("assets/embassy-interior.glb")
MAP = json.loads(Path("assets/maps/embassy.map.json").read_text("utf-8"))
# The model is built round x 0; the map holds the building this far east.
EAST = 7.0
for solid in MAP["solids"]:
    solid["pos"][0] -= EAST
SHEET = 0.0007
# One repeat of the paper in metres: a motif and its half-drop neighbour.
PAPER = (0.56, 0.68)

# --- The paper -------------------------------------------------------------
S = 1024
SS = 2


def damask():
    """An ogee lattice of acanthus leaves round a palmette, drawn from scratch."""
    n = S * SS
    mask = Image.new("L", (n, n), 0)
    draw = ImageDraw.Draw(mask)

    def shape(points, fill):
        # Every piece repeats across the tile's edges.
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                moved = [((x + dx) * n, (y + dy) * n) for x, y in points]
                if any(-n * 0.2 < x < n * 1.2 and -n * 0.2 < y < n * 1.2 for x, y in moved):
                    draw.polygon(moved, fill=fill)

    def leaf(x, y, angle, length, width, lobes=4, curl=0.0, tone=255):
        """A serrated leaf from its root, with a fine vein left open."""
        c, s = math.cos(angle), math.sin(angle)

        def at(t, side):
            bend = curl * t * t * length
            u, v = t * length, side + bend
            return x + (u * c - v * s), y + (u * s + v * c)

        edge = []
        steps = lobes * 8
        for i in range(steps + 1):
            t = i / steps
            body = math.sin(math.pi * min(1, t * 0.93 + 0.07)) ** 0.75
            tooth = 0.72 + 0.28 * abs(math.sin(math.pi * lobes * t)) ** 0.6
            edge.append((t, width * body * tooth / 2))
        # A thin gap sets each leaf off from the ones it lies over.
        for grow, shade in ((0.0045, 0), (0.0, tone)):
            shape([at(t, w + grow) for t, w in edge] + [at(t, -w - grow) for t, w in reversed(edge)], shade)
        vein = width * 0.045
        shape([at(0.08, vein), at(0.86, vein * 0.3), at(0.86, -vein * 0.3), at(0.08, -vein)], 0)
        for k in range(1, lobes + 1):
            t = 0.12 + 0.62 * k / (lobes + 0.5)
            w = width * 0.33 * math.sin(math.pi * min(1, t + 0.05)) ** 0.8
            for side in (-1, 1):
                shape([at(t, 0), at(t + 0.10, side * w), at(t + 0.085, side * w)], 0)

    up = -math.pi / 2
    for cx, cy in ((0.5, 0.5), (0.0, 0.0)):
        # The palmette: outer leaves first, so the middle ones overlap them.
        for i in range(6, -1, -1):
            for side in (-1, 1) if i else (0,):
                spread = side * i * 0.35
                length = 0.285 - 0.011 * i + (0.03 if i == 0 else 0)
                root = (cx + side * 0.006 * i, cy + 0.03 + 0.006 * i)
                leaf(*root, up + spread, length, 0.088, 5, side * -0.12)
        # The calyx and its two rolled leaves below.
        for side in (-1, 1):
            leaf(cx + side * 0.008, cy + 0.075, math.pi / 2 - side * 0.95, 0.19, 0.078, 4, side * 0.62)
            leaf(cx + side * 0.004, cy + 0.085, math.pi / 2 - side * 0.38, 0.17, 0.06, 4, side * 0.34)
        leaf(cx, cy + 0.08, math.pi / 2, 0.18, 0.056, 4)
        shape(
            [(cx + 0.017 * math.cos(a * math.tau / 24), cy + 0.055 + 0.017 * math.sin(a * math.tau / 24)) for a in range(24)],
            255,
        )
        # A crown above, where two frames meet.
        for i in (2, 1, 0):
            for side in (-1, 1) if i else (0,):
                leaf(cx, cy - 0.325, up + side * i * 0.62, 0.10 - i * 0.012, 0.042, 3, side * -0.25)
        # The ogee frame: a stem with acanthus leaves climbing both sides.
        for side in (-1, 1):

            def stem(t):
                # t runs from the foot of the frame, 0, to its head, 1.
                return cx + side * 0.25 * (1 - math.cos(math.tau * t)), cy + 0.5 - t

            line = [stem(i / 96) for i in range(97)]
            for (ax, ay), (bx, by) in pairwise(line):
                dx, dy = bx - ax, by - ay
                k = 0.005 / math.hypot(dx, dy)
                shape(
                    [(ax - dy * k, ay + dx * k), (bx - dy * k, by + dx * k), (bx + dy * k, by - dx * k), (ax + dy * k, ay - dx * k)],
                    255,
                )
            for i in range(9):
                t = 0.10 + i * 0.09
                (ax, ay), (bx, by) = stem(t), stem(t + 0.01)
                along = math.atan2(by - ay, bx - ax)
                turn = side * (1 if i % 2 else -1)
                size = 0.75 + 0.35 * math.sin(math.pi * t)
                leaf(ax, ay, along + turn * 0.55, 0.16 * size, 0.074 * size, 4, -turn * 0.45)
    mask = mask.filter(ImageFilter.GaussianBlur(1.2)).resize((S, S), Image.LANCZOS)
    # A warm white ground and a motif one shade deeper, on a fine laid weave.
    ground, motif = (241, 238, 231), (216, 208, 196)
    image = Image.new("RGB", (S, S))
    pixels = []
    for i, m in enumerate(mask.tobytes()):
        x, y = i % S, i // S
        weave = 1.6 * math.sin(math.tau * y / 4) + 1.0 * math.sin(math.tau * x / 8)
        a = m / 255
        pixels.append(tuple(round(g + (h - g) * a + weave * (1 - 0.5 * a)) for g, h in zip(ground, motif)))
    image.putdata(pixels)
    return image


# --- glTF ------------------------------------------------------------------
blob = bytearray()
views, accessors = [], []


def view(data):
    blob.extend(bytes(-len(blob) % 4))
    views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(data)})
    blob.extend(data)
    return len(views) - 1


def attr(rows, kind):
    code = "I" if kind == "SCALAR" else "f"
    flat = [v for row in rows for v in row]
    entry = {
        "bufferView": view(struct.pack(f"<{len(flat)}{code}", *flat)),
        "type": kind,
        "count": len(rows),
        "componentType": 5125 if code == "I" else 5126,
    }
    if kind == "VEC3":
        entry.update(min=[min(c) for c in zip(*rows)], max=[max(c) for c in zip(*rows)])
    accessors.append(entry)
    return len(accessors) - 1


class Part:
    def __init__(self):
        self.pos, self.norm, self.uv, self.tint, self.index = [], [], [], [], []

    def quad(self, points, normal, uv=None, tint=(1, 1, 1, 1)):
        a, b, c, d = points
        p = [c[i] - a[i] for i in range(3)]
        q = [d[i] - b[i] for i in range(3)]
        cross = (p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0])
        order = [(0, 1, 2), (0, 2, 3)]
        if sum(c * n for c, n in zip(cross, normal)) < 0:
            order = [(0, 2, 1), (0, 3, 2)]
        # A moulding's end can taper to a point, which leaves one triangle.
        order = [i for t in order if len({points[i] for i in t}) == 3 for i in t]
        base = len(self.pos)
        self.pos += points
        self.norm += [normal] * 4
        self.uv += uv or [(0.0, 0.0)] * 4
        self.tint += tint if isinstance(tint, list) else [tint] * 4
        self.index += [(base + i,) for i in order]

    def primitive(self, material):
        return {
            "material": material,
            "attributes": {
                "POSITION": attr(self.pos, "VEC3"),
                "NORMAL": attr(self.norm, "VEC3"),
                "TEXCOORD_0": attr(self.uv, "VEC2"),
                "COLOR_0": attr(self.tint, "VEC4"),
            },
            "indices": attr(self.index, "SCALAR"),
        }


paper, paint, gold = Part(), Part(), Part()


class Wall:
    """A wall's inner face: `u` runs along it, `y` up and `d` into the room."""

    def __init__(self, axis, plane, facing):
        self.axis, self.plane, self.facing = axis, plane, facing
        self.solids = []
        for s in MAP["solids"]:
            if s.get("collision_only") or s["name"] != "stone" or abs(s["rot"][3]) < 0.999:
                continue
            across = 0 if axis == "x" else 2
            face = s["pos"][across] + facing * s["size"][across] / 2
            if abs(face - plane) > 0.002 or s["size"][across] > 0.45:
                continue
            along = 2 - across
            self.solids.append(
                (
                    s["pos"][along] - s["size"][along] / 2,
                    s["pos"][along] + s["size"][along] / 2,
                    s["pos"][1] - s["size"][1] / 2,
                    s["pos"][1] + s["size"][1] / 2,
                )
            )
        assert self.solids, (axis, plane)

    def at(self, u, y, d):
        off = self.plane + self.facing * d
        return (off, y, u) if self.axis == "x" else (u, y, off)

    def turn(self, u, y, d):
        """A direction in the wall's own frame."""
        d *= self.facing
        return (d, y, u) if self.axis == "x" else (u, y, d)

    def covered(self, u, y):
        return any(a <= u <= b and c <= y <= d for a, b, c, d in self.solids)

    def cells(self, u0, u1, y0, y1, holes=()):
        """The wall inside a rectangle, less its openings, in tall strips."""
        us = {u0, u1}
        ys = {y0, y1}
        for a, b, c, d in list(self.solids) + list(holes):
            us |= {v for v in (a, b) if u0 < v < u1}
            ys |= {v for v in (c, d) if y0 < v < y1}

        def merge(values):
            out = []
            for v in sorted(values):
                if not out or v - out[-1] > 0.003:
                    out.append(v)
            return out

        columns = []
        for a, b in pairwise(merge(us)):
            runs = []
            for c, d in pairwise(merge(ys)):
                u, y = (a + b) / 2, (c + d) / 2
                open_ = any(h[0] < u < h[1] and h[2] < y < h[3] for h in holes)
                if self.covered(u, y) and not open_:
                    if runs and runs[-1][1] == c:
                        runs[-1] = (runs[-1][0], d)
                    else:
                        runs.append((c, d))
            if columns and columns[-1][2] == runs:
                columns[-1] = (columns[-1][0], b, runs)
            else:
                columns.append((a, b, runs))
        return [(a, b, c, d) for a, b, runs in columns for c, d in runs]

    def sheet(self, part, rect, d, uv=False, tint=(1, 1, 1, 1)):
        a, b, c, e = rect
        # The paper runs the same way up and unmirrored on every wall.
        flip = -self.facing if self.axis == "x" else self.facing
        corners = [(a, c), (b, c), (b, e), (a, e)]
        coords = [(flip * u / PAPER[0], -y / PAPER[1]) for u, y in corners] if uv else None
        part.quad([self.at(u, y, d) for u, y in corners], self.turn(0, 0, 1), coords, tint)

    def moulding(self, part, u0, u1, y, profile, shade=None):
        """Runs a profile of (height, depth) points along the wall."""
        for i, ((h, d), (k, e)) in enumerate(pairwise(profile)):
            n = math.hypot(k - h, e - d)
            normal = self.turn(0, -(e - d) / n, (k - h) / n)
            points = [self.at(u0, y + h, d), self.at(u1, y + h, d), self.at(u1, y + k, e), self.at(u0, y + k, e)]
            low, high = (shade[i], shade[i + 1]) if shade else (1, 1)
            tint = [(low,) * 3 + (1,)] * 2 + [(high,) * 3 + (1,)] * 2
            part.quad(points, normal, None, tint)
        for u, out in ((u0, -1), (u1, 1)):
            for (h, d), (k, e) in pairwise(profile):
                part.quad(
                    [self.at(u, y + h, 0), self.at(u, y + h, d), self.at(u, y + k, e), self.at(u, y + k, 0)],
                    self.turn(out, 0, 0),
                )

    def frame(self, part, rect, profile, shade=None):
        """A mitred frame; its profile is (distance inwards, depth) points."""
        a, b, c, e = rect
        for i, ((h, d), (k, f)) in enumerate(pairwise(profile)):
            n = math.hypot(k - h, f - d)
            low, high = (shade[i], shade[i + 1]) if shade else (1, 1)
            tint = [(low,) * 3 + (1,)] * 2 + [(high,) * 3 + (1,)] * 2

            def ring(t, z):
                return [
                    self.at(a + t, c + t, z),
                    self.at(b - t, c + t, z),
                    self.at(b - t, e - t, z),
                    self.at(a + t, e - t, z),
                ]

            outer, inner = ring(h, d), ring(k, f)
            inward = [(0, 1), (-1, 0), (0, -1), (1, 0)]
            for j, (iu, iy) in enumerate(inward):
                slope = -(f - d) / n
                normal = self.turn(iu * slope, iy * slope, (k - h) / n)
                j2 = (j + 1) % 4
                part.quad([outer[j], outer[j2], inner[j2], inner[j]], normal, None, tint)


SKIRTING = [(0.0, 0.026), (0.115, 0.026), (0.122, 0.022), (0.135, 0.021), (0.150, 0.012), (0.158, 0.011), (0.160, 0.0)]
SKIRTING_SHADE = [0.62, 0.95, 0.80, 0.97, 0.86, 1, 1]
RAIL = [(-0.075, 0.0), (-0.074, 0.009), (-0.060, 0.012), (-0.040, 0.026), (-0.034, 0.034), (-0.012, 0.034), (-0.010, 0.030), (-0.008, 0.030)]
RAIL_SHADE = [0.60, 0.62, 0.72, 0.84, 0.95, 1, 0.9, 1]
RAIL_CAP = [(-0.008, 0.030), (-0.007, 0.038), (0.007, 0.038), (0.010, 0.034), (0.011, 0.0)]
PANEL_GOLD = [(-0.008, 0.0), (-0.007, 0.016), (0.004, 0.019), (0.006, 0.014)]
PANEL = [(0.006, 0.014), (0.009, 0.013), (0.014, 0.014), (0.022, 0.012), (0.027, 0.012), (0.034, 0.005), (0.040, 0.0045), (0.041, SHEET)]
PANEL_SHADE = [0.72, 0.95, 1, 0.80, 0.95, 0.78, 0.9, 0.7]
CORNICE = [(-0.115, 0.0), (-0.113, 0.012), (-0.098, 0.014), (-0.085, 0.022), (-0.050, 0.040), (-0.022, 0.068), (-0.018, 0.078), (0.0, 0.080)]
CORNICE_SHADE = [0.78, 0.86, 0.92, 0.84, 0.88, 0.80, 0.95, 0.80]


def panels(wall, u0, u1, y0, top):
    """Fielded panels along a clear run, a narrow one at each end if it fits."""
    margin, stile = 0.10, 0.10
    room = u1 - u0 - 2 * margin
    if room < 0.16:
        return
    low, high = y0 + 0.16 + 0.075, top - 0.075 - 0.07
    if room > 2.6:
        narrow = 0.42
        middle = room - 2 * (narrow + stile)
        n = max(1, round(middle / 1.5))
        wide = (middle - (n - 1) * stile) / n
        widths = [narrow] + [wide] * n + [narrow]
    else:
        n = max(1, round(room / 1.35))
        widths = [(room - (n - 1) * stile) / n] * n
    u = u0 + margin
    for w in widths:
        rect = (u, u + w, low, high)
        wall.frame(gold, rect, PANEL_GOLD)
        wall.frame(paint, rect, PANEL, PANEL_SHADE)
        u += w + stile


def joined(spans):
    """Merges spans that touch, so a moulding runs through without a joint."""
    out = []
    for a, b in sorted(spans):
        if out and a - out[-1][1] < 0.003:
            out[-1] = (out[-1][0], b)
        else:
            out.append((a, b))
    return out


def storey(wall, u0, u1, floor, ceiling, dado, holes=(), cornice=True, columns=()):
    """Dresses one storey of a wall: skirting, panels, rail, paper, cornice."""
    top = floor + dado
    clear = []
    for a, b, c, d in wall.cells(u0, u1, floor, top - 0.001, holes):
        shade = [(0.80, 0.80, 0.80, 1)] * 2 + [(1, 1, 1, 1)] * 2
        wall.sheet(paint, (a, b, c, d), SHEET, tint=shade if c < floor + 0.01 else (1, 1, 1, 1))
        if c < floor + 0.01 and d > top - 0.01:
            clear.append((a, b))
    for a, b in joined(clear):
        wall.moulding(paint, a, b, floor, SKIRTING, SKIRTING_SHADE)
        wall.moulding(paint, a, b, top, RAIL, RAIL_SHADE)
        wall.moulding(gold, a, b, top, RAIL_CAP)
        # Panels stand between the columns, never behind them.
        for c, d in columns:
            if a < d and c < b:
                panels(wall, a, c, floor, top)
                a = d
        panels(wall, a, b, floor, top)
    papered = wall.cells(u0, u1, top, ceiling, holes)
    for rect in papered:
        wall.sheet(paper, rect, SHEET, uv=True)
    if cornice:
        for a, b in joined((a, b) for a, b, _, d in papered if d > ceiling - 0.01):
            wall.moulding(paint, a, b, ceiling, CORNICE, CORNICE_SHADE)


BACK, FRONT, SIDE = -39.8, -18.2, 12.8
LOBBY = -26.2  # The gallery's edge: the hall in front of it is two storeys high.
SPLIT = (-32.15, -31.85)
DADO, DADO_UP = 0.985, 0.57
for plane, facing in ((-SIDE, 1), (SIDE, -1)):
    side = Wall("x", plane, facing)
    storey(side, LOBBY, FRONT, 0.0, 6.2, DADO)
    # The partition stands against the wall up to the ceiling.
    storey(side, BACK, LOBBY, 0.0, 3.2, DADO, holes=[(*SPLIT, 0.0, 3.2)])
    storey(side, BACK, LOBBY, 3.4, 6.2, DADO_UP)
front = Wall("z", FRONT, -1)
storey(front, -SIDE, SIDE, 0.0, 6.2, DADO)
back = Wall("z", BACK, 1)
storey(back, -SIDE, SIDE, 0.0, 3.2, DADO)
storey(back, -SIDE, SIDE, 3.4, 6.2, DADO_UP)
# Columns frame the pictures on the partition's hall side.
COLUMNS = sorted((x * s - 0.24, x * s + 0.24) for x in (2.4, 5.76, 9.12, 12.48) for s in (-1, 1))
for plane, facing, columns in ((SPLIT[1], 1, COLUMNS), (SPLIT[0], -1, ())):
    storey(Wall("z", plane, facing), -SIDE, SIDE, 0.0, 3.2, DADO, cornice=False, columns=columns)

png = io.BytesIO()
damask().quantize(64, dither=Image.Dither.NONE).save(png, "PNG", optimize=True)
primitives = [paper.primitive(0), paint.primitive(1), gold.primitive(2)]


def linear(rgb):
    return [round(((v / 255 + 0.055) / 1.055) ** 2.4, 4) for v in rgb] + [1]


materials = [
    {"name": "Damask paper", "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicFactor": 0, "roughnessFactor": 0.82}},
    {"name": "White eggshell", "pbrMetallicRoughness": {"baseColorFactor": linear((233, 232, 229)), "metallicFactor": 0, "roughnessFactor": 0.52}},
    {"name": "Aged gilding", "pbrMetallicRoughness": {"baseColorFactor": linear((158, 120, 74)), "metallicFactor": 0.35, "roughnessFactor": 0.5}},
]
image = {"bufferView": view(png.getvalue()), "mimeType": "image/png"}
blob.extend(bytes(-len(blob) % 4))
meta = json.dumps(
    {
        "asset": {"version": "2.0", "generator": "make-embassy-interior.py"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"name": "Interior panelling", "mesh": 0}],
        "meshes": [{"name": "Interior panelling", "primitives": primitives}],
        "materials": materials,
        "textures": [{"source": 0, "sampler": 0}],
        "samplers": [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}],
        "images": [image],
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": len(blob)}],
    },
    separators=(",", ":"),
).encode()
meta += b" " * (-len(meta) % 4)
OUT.write_bytes(
    struct.pack("<4sIII4s", b"glTF", 2, 28 + len(meta) + len(blob), len(meta), b"JSON")
    + meta
    + struct.pack("<I4s", len(blob), b"BIN\0")
    + blob
)
print(f"{OUT}: {OUT.stat().st_size} bytes,", ", ".join(f"{len(p.index) // 3} triangles" for p in (paper, paint, gold)))
