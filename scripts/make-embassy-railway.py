#!/usr/bin/env python3
"""Makes the Embassy's railway: bank, tunnel, train, station and glass shop.

    pip install bpy numpy
    python3 scripts/make-embassy-railway.py [--parts FILE] [--only NAME ...]

Run it from the repository root. Every model stands at the map's origin, so
the numbers here are map coordinates: +x is east, +z is south. Earth, masonry
and paving are map solids and get the game's own textures; --parts writes the
solids, player walls, lamps and lights for assets/maps/embassy.map.json.
"""

import importlib.util
import json
import math
import random
import sys
from pathlib import Path

HERE = Path(__file__).parent
sys.path.insert(0, str(HERE))
spec = importlib.util.spec_from_file_location("school", HERE / "make-embassy-school.py")
school = importlib.util.module_from_spec(spec)
spec.loader.exec_module(school)
kit, Face, Vector = school.kit, school.Face, school.Vector
add, ball, beam, box, lathe, rod, tube = kit.add, kit.ball, kit.beam, kit.box, kit.lathe, kit.rod, kit.tube

school.ORIGIN = (0.0, 0.0, 0.0)
SOLIDS = school.SOLIDS
WALLS, GLOW, LIGHTS, PLANTS, TREES, STAINS = [], [], [], [], [], []
rng = random.Random(1840)

# --- The line --------------------------------------------------------------
FOOT_W, TOP_W, TOP_E, FOOT_E, CREST = 51.0, 55.5, 62.7, 67.2, 3.5
TRACK, BALLAST, RAIL = 60.2, 3.74, 3.98
LINE_N, LINE_S = -110.0, 90.0  # where the detailed bank ends; the city goes on
AXIS = 0.5  # Main Street's centre line
PLATFORM_W, PLATFORM_E, PLATFORM_Y, PLATFORM_N, PLATFORM_S = 56.0, 58.62, 4.55, -98.0, -47.0
STAIR_N, STAIR_S, STAIR_W = -64.1, -60.9, 50.2
# --- The tunnel ------------------------------------------------------------
MOUTH_W, MOUTH_E = 53.0, 65.2
INNER, OUTER, SPRING, RISE = 5.3, 5.95, 0.35, 2.95
ROAD_HALF, CUT = 3.7, 5.5
DIP = [(49.5, -0.093), (57.0, -1.05), (61.2, -1.05), (68.7, -0.05)]
# --- The station -----------------------------------------------------------
BRICK, GRASS, CONCRETE, STONE, PAVING = 0x7B5248, 0x5E7A3A, 0x909090, 0xD6D0C2, 0xBFA987
BACK, FRONT, WEST, EAST, EAVE = -74.5, -64.5, 36.6, 50.2, 7.4  # the front lines up with the garden wall


def solid(name, lo, hi, color, hidden=False):
    school.solid(name, lo, hi, color, hidden)


def slab(name, a, b, z0, z1, thick, color, hidden=False):
    """A solid whose top runs from `a` to `b`, both (x, y)."""
    dx, dy = b[0] - a[0], b[1] - a[1]
    long, t = math.hypot(dx, dy), math.atan2(dy, dx)
    x = (a[0] + b[0]) / 2 + math.sin(t) * thick / 2
    y = (a[1] + b[1]) / 2 - math.cos(t) * thick / 2
    entry = {"name": name, "pos": [round(x, 4), round(y, 4), round((z0 + z1) / 2, 4)],
             "rot": [0.0, 0.0, round(math.sin(t / 2), 7), round(math.cos(t / 2), 7)],
             "size": [round(long, 4), round(thick, 4), round(z1 - z0, 4)], "color": color}
    if hidden:
        entry["collision_only"] = True
    SOLIDS.append(entry)


# The renderer adds glow after exposure: 1 is paper white, more also blooms.
def glow(shape, pos, size, rgb, strength, rot=(0.0, 0.0, 0.0, 1.0), color=0xFFFFFF):
    GLOW.append({"material": {"color": color, "emissive": [round(c * strength, 3) for c in rgb], "metallic": 0.0, "roughness": 0.5},
                 "pos": [round(v, 4) for v in pos], "rot": list(rot), "shape": shape, "size": [round(v, 4) for v in size]})


def light(pos, rgb, intensity, reach, radius=0.3):
    LIGHTS.append({"color": list(rgb), "intensity": float(intensity), "pos": list(pos), "radius": radius, "range": reach})


def wall(lo, hi):
    WALLS.append({"pos": [round((a + b) / 2, 4) for a, b in zip(lo, hi)], "size": [round(b - a, 4) for a, b in zip(lo, hi)]})


def paints(*names):
    m = kit.material
    table = {
        "white": ("White paint", 0xE9E7E0, 0.0, 0.5), "shade": ("Grey white paint", 0xC9C7C0, 0.0, 0.6),
        "glass": ("Dark window glass", 0x27323A, 0.0, 0.07), "stone": ("Weathered sandstone", 0xB9AD94, 0.0, 0.88),
        "dark": ("Sooty stone", 0x5B534C, 0.0, 0.9), "red": ("Red door paint", 0xA3161D, 0.0, 0.42),
        "green": ("Green steelwork", 0x4E6A55, 0.3, 0.6), "iron": ("Black iron", 0x1D1F20, 0.5, 0.45),
        "steel": ("Brushed steel", 0xA9ADAE, 0.8, 0.35), "rail": ("Worn rail", 0x8D8780, 0.85, 0.32),
        "rust": ("Rusty steel", 0x5A3B2A, 0.3, 0.85), "sleeper": ("Concrete sleepers", 0x8B867C, 0.0, 0.92),
        "copper": ("Contact wire", 0x3B2F28, 0.4, 0.6), "porcelain": ("Insulators", 0x6B3A25, 0.0, 0.25),
        "concrete": ("Cast concrete", 0xA8A59B, 0.0, 0.9), "lining": ("Tunnel lining", 0x8F8778, 0.0, 0.85),
        "stain": ("Sooty lining", 0x6E675B, 0.0, 0.9), "paint": ("Road paint", 0xD8D4C4, 0.0, 0.8),
        "blue": ("Sign blue", 0x12469B, 0.0, 0.4), "yellow": ("Train yellow", 0xE8B31C, 0.1, 0.34),
        "navy": ("Train blue", 0x1B2F6B, 0.1, 0.34), "roof": ("Train roof", 0x6D7174, 0.2, 0.6),
        "under": ("Running gear", 0x2A2B2B, 0.4, 0.7), "pane": ("Train glass", 0x10171C, 0.0, 0.05),
        "lamp": ("Lamp glass", 0xF4E6C4, 0.0, 0.3), "ridge": ("Ridge slate", 0x33363B, 0.0, 0.85),
        "earth": ("Bank beyond", 0x46592B, 0.0, 0.95), "stones": ("Ballast beyond", 0x6F6A62, 0.0, 0.95),
        "oak": ("Pale oak", 0xB98E5E, 0.0, 0.55), "plaster": ("White wall", 0xF1F0EC, 0.0, 0.7),
        "floor": ("Terrazzo", 0xC9C6BE, 0.0, 0.3), "black": ("Black screens", 0x0B0D10, 0.0, 0.1),
        "leaf": ("Tree leaves", 0x4C7A35, 0.0, 0.7), "bark": ("Tree bark", 0x5B4735, 0.0, 0.9),
        "cloth1": ("Folded cloth 1", 0x34526E, 0.0, 0.9), "cloth2": ("Folded cloth 2", 0xB5643C, 0.0, 0.9),
        "paver1": ("Grass pavers 1", 0x8F8D84, 0.0, 0.92), "paver2": ("Grass pavers 2", 0x858177, 0.0, 0.92), "paver3": ("Grass pavers 3", 0x98948A, 0.0, 0.92),
        "kerb": ("Worn entrance kerb", 0x6F6B62, 0.0, 0.95),
        "soil": ("Soil in the pavers", 0x55702F, 0.0, 0.98), "blade": ("Paver grass", 0x5C8630, 0.0, 0.8), "dry": ("Dry grass", 0x8A8449, 0.0, 0.85),
        "cloth3": ("Folded cloth 3", 0xD9CDB4, 0.0, 0.9),
    }
    p = {k: m(*v) for k, v in table.items()}
    p["slate"] = [m(f"Slate {i}", c, 0.0, 0.8) for i, c in enumerate((0x454A52, 0x3D4149, 0x4F545C))]
    p["clear"] = m("Shop glass", 0xBFD3D6, 0.0, 0.03, 0.07)
    return p


def level(x):
    for (x0, y0), (x1, y1) in zip(DIP, DIP[1:]):
        if x0 <= x <= x1:
            return y0 + (y1 - y0) * (x - x0) / (x1 - x0)
    return DIP[0][1] if x < DIP[0][0] else DIP[-1][1]


def arch(half, rise, n=36):
    return [(-half * math.cos(math.pi * i / n), SPRING + rise * math.sin(math.pi * i / n)) for i in range(n + 1)]


def sheet(name, rows, mat, smooth=50, inward=None):
    """A surface through equal rows of points, facing `inward` if given."""
    n = len(rows[0])
    verts = [q for row in rows for q in row]
    faces = [(i * n + j, i * n + j + 1, (i + 1) * n + j + 1, (i + 1) * n + j) for i in range(len(rows) - 1) for j in range(n - 1)]
    out = add(name, verts, faces, mat, smooth)
    if inward is not None:
        side = sum(f.normal.dot(Vector(inward) - f.center) * f.area for f in out.data.polygons)
        if side < 0:
            out.data.flip_normals()
    return out


def bank():
    """Grass slopes, the crest and the ballast, open at the tunnel."""
    gap0, gap1 = AXIS - OUTER, AXIS + OUTER
    for z0, z1 in ((LINE_N, STAIR_N), (STAIR_N, STAIR_S), (STAIR_S, gap0), (gap1, LINE_S)):
        if z0 != STAIR_N:
            slab("bank", (FOOT_W, 0.0), (TOP_W, CREST), z0, z1, 0.8, GRASS)
        slab("bank", (TOP_E, CREST), (FOOT_E, 0.0), z0, z1, 0.8, GRASS)
        solid("bank", (TOP_W, -0.5, z0), (TOP_E, CREST, z1), GRASS)
    # Over the tunnel the slope starts where it clears the concrete arch.
    n = 30
    run = (TOP_W - FOOT_W) / CREST
    for i in range(n):
        a, b = -OUTER + 2 * OUTER * i / n, -OUTER + 2 * OUTER * (i + 1) / n
        near = 0 if a < 0 < b else min(abs(a), abs(b))
        far = max(abs(a), abs(b))
        roof = SPRING + (RISE + 0.65) * math.sqrt(max(0, 1 - (far / OUTER) ** 2))
        y = max(0.02, roof - 0.12)
        if y < CREST - 0.05:
            y = max(y, (MOUTH_W + 0.3 - FOOT_W) / run)  # behind the concrete ring
            slab("bank", (FOOT_W + y * run, y), (TOP_W, CREST), AXIS + a, AXIS + b, 0.35, GRASS)
            slab("bank", (TOP_E, CREST), (FOOT_E - y * run, y), AXIS + a, AXIS + b, 0.35, GRASS)
        vault = SPRING + RISE * math.sqrt(max(0, 1 - (near / INNER) ** 2)) if near < INNER else -1.2
        solid("bank", (TOP_W, vault + 0.12, AXIS + a), (TOP_E, CREST, AXIS + b), GRASS)
    solid("gravel", (TRACK - 1.75, CREST - 0.1, LINE_N), (TRACK + 1.75, BALLAST - 0.12, LINE_S), 0x7E786E)
    solid("gravel", (TRACK - 1.5, CREST - 0.1, LINE_N), (TRACK + 1.5, BALLAST, LINE_S), 0x7E786E)
    # A low wall holds the foot of the slope.
    for z0, z1 in ((STAIR_S + 0.3, gap0), (gap1, 31.0)):
        solid("stone", (FOOT_W - 0.1, 0.0, z0), (FOOT_W + 0.2, 0.32, z1), STONE)
    for z0, z1 in ((LINE_N, AXIS - CUT), (AXIS + CUT, LINE_S)):
        wall((FOOT_W - 0.1, -2.0, z0), (70.0, 60.0, z1))
    wall((MOUTH_W + 0.3, -3.0, AXIS - CUT), (70.0, 60.0, AXIS + CUT))
    wall((20.0, 6.2, -110.0), (FOOT_W, 60.0, -65.7))
    wall((18.5, 5.15, -68.2), (27.5, 60.0, -64.6))  # over Brew & Chew, which breaks the garden wall
    # Shrubs on the slope, clear of the arch, the stairs and the platform.
    z = -45.0
    while z < 30:
        if abs(z - AXIS) > OUTER + 1.6:
            for _ in range(rng.choice((1, 2, 2, 3))):
                h = rng.uniform(0.5, 2.7)
                PLANTS.append({"name": rng.choice(("privet", "privet", "privet", "fern02")), "pos": [round(FOOT_W + h * run, 3), round(h - 0.12, 3), round(z + rng.uniform(-1.0, 1.0), 3)],
                               "scale": round(rng.uniform(0.55, 0.95), 3), "yaw": rng.uniform(0, math.tau)})
        z += rng.uniform(3.2, 5.6)
    # A linden on either side of the tunnel, rooted in the slope.
    for x, z, scale, yaw in ((53.55, -9.5, 1.2, 0.7), (53.45, 11.7, 1.3, 2.6)):
        TREES.append({"name": "linden", "pos": [x, round((x - FOOT_W) / run - 0.3, 3), z], "rot": [0.0, round(math.sin(yaw / 2), 6), 0.0, round(math.cos(yaw / 2), 6)], "scale": [scale] * 3})


def tunnel(p):
    for (x0, y0), (x1, y1) in zip(DIP, DIP[1:]):
        slab("asphalt", (x0, y0), (x1, y1), AXIS - ROAD_HALF, AXIS + ROAD_HALF, 0.5, 0x2B2D2A)
        for s in (-1, 1):
            a, b = sorted((AXIS + s * ROAD_HALF, AXIS + s * CUT))
            slab("platform", (x0, y0 + 0.1), (x1, y1 + 0.1), a, b, 0.6, PAVING)
            a, b = sorted((AXIS + s * ROAD_HALF, AXIS + s * (ROAD_HALF + 0.14)))
            slab("stone", (x0, y0 + 0.11), (x1, y1 + 0.11), a, b, 0.4, CONCRETE)
    # A coping holds the pavement where the ramp drops away beside it.
    for s in (-1, 1):
        solid("stone", (49.42, -0.6, min(AXIS + s * CUT, AXIS + s * (CUT + 0.24))), (FOOT_W - 0.1, 0.02, max(AXIS + s * CUT, AXIS + s * (CUT + 0.24))), CONCRETE)
    # Retaining walls beside both ramps, their tops following the grass.
    run = (TOP_W - FOOT_W) / CREST
    for s in (-1, 1):
        z0, z1 = sorted((AXIS + s * CUT, AXIS + s * (OUTER + 0.02)))
        for foot, mouth in ((FOOT_W, MOUTH_W), (FOOT_E, MOUTH_E)):
            d = 1 if mouth > foot else -1
            side = [(foot - d * 0.12, -1.0), (mouth + d * 0.2, -1.0), (mouth + d * 0.2, (abs(mouth - foot) + 0.2) / run + 0.22), (foot - d * 0.12, 0.34)]
            add("wing wall", [(x, y, z0) for x, y in side] + [(x, y, z1) for x, y in side],
                [(0, 1, 2, 3), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)], p["concrete"], 20)
            n = 5
            for i in range(n):
                a, b = sorted((foot + (mouth - foot) * i / n, foot + (mouth - foot) * (i + 1) / n))
                solid("concrete", (a, -1.0, z0), (b, 0.3 + abs((a + b) / 2 - foot) / run, z1), CONCRETE, True)
    # The lining: concrete haunches, a sooty crown and ring joints.
    inner, outer = arch(INNER, RISE), arch(OUTER, RISE + 0.65)
    foot = lambda pts: [(pts[0][0], -1.3)] + pts + [(pts[-1][0], -1.3)]
    a, b = foot(inner), foot(outer)
    joints = [MOUTH_W + 0.9 + (MOUTH_E - MOUTH_W - 1.8) * i / 5 for i in range(6)]
    for x0, x1 in zip(joints, joints[1:]):
        sheet("lining", [[(x, y, AXIS + z) for z, y in a] for x in (x0 + 0.012, x1 - 0.012)], p["lining"], inward=(59.1, 0.8, AXIS))
    for x in joints:
        sheet("joint", [[(xx, y + 0.006, AXIS + z * 1.002) for z, y in a] for xx in (x - 0.02, x + 0.02)], p["stain"], inward=(59.1, 0.8, AXIS))
    for x, d in ((MOUTH_W, 1), (MOUTH_E, -1)):
        # The ring that stands out of the grass, with a chamfered lip.
        lip = [(z + (0.07 if z < 0 else -0.07 if z > 0 else 0), y + (0.05 if y < 0.5 else -0.05)) for z, y in b]
        rows = [[(x + d * 0.9, y, AXIS + z) for z, y in a], [(x + d * 0.03, y, AXIS + z) for z, y in a],
                [(x, y + 0.03, AXIS + z * 1.006) for z, y in a], [(x, y, AXIS + z) for z, y in lip],
                [(x + d * 0.06, y, AXIS + z) for z, y in b], [(x + d * 3.0, y, AXIS + z) for z, y in b]]
        sheet("portal", rows, p["concrete"], 28)
    # What rounds and grenades meet: walls, and a vault of short boxes.
    n = 14
    for s in (-1, 1):
        z0, z1 = sorted((AXIS + s * INNER, AXIS + s * OUTER))
        solid("concrete", (MOUTH_W, -1.3, z0), (MOUTH_E, SPRING + 0.3, z1), CONCRETE, True)
        for i in range(n):
            u0, u1 = INNER * i / n, INNER * (i + 1) / n
            y = SPRING + RISE * math.sqrt(1 - ((u0 + u1) / 2 / INNER) ** 2)
            top = SPRING + (RISE + 0.65) * math.sqrt(1 - (u1 / OUTER) ** 2)
            z0, z1 = sorted((AXIS + s * u0, AXIS + s * u1))
            solid("concrete", (MOUTH_W, y, z0), (MOUTH_E, max(top, y + 0.2), z1), CONCRETE, True)
    # Kerb line, centre dashes, handrail, conduit and two rows of lamps.
    for i in range(7):
        x = 50.6 + i * 2.7
        beam((x, level(x) + 0.004, AXIS), (x + 1.3, level(x + 1.3) + 0.004, AXIS), 0.13, 0.012, p["paint"], bevel=0)
    ends = 51.8, 66.4  # the handrail stops where the wing walls get too low
    for s in (-1, 1):
        for x0, x1 in ((49.6, 57.0), (57.0, 61.2), (61.2, 68.6)):
            beam((x0, level(x0) + 0.004, AXIS + s * 3.4), (x1, level(x1) + 0.004, AXIS + s * 3.4), 0.1, 0.012, p["paint"], bevel=0)
            x0, x1 = max(x0, ends[0]), min(x1, ends[1])
            rod((x0, level(x0) + 1.05, AXIS + s * 5.2), (x1, level(x1) + 1.05, AXIS + s * 5.2), 0.025, p["steel"], 8)
        for k in range(12):
            x = ends[0] + k * (ends[1] - ends[0]) / 11
            rod((x, level(x) + 1.05, AXIS + s * 5.2), (x, level(x) + 1.05, AXIS + s * 5.48), 0.016, p["steel"], 6)
        z = AXIS + s * 2.3
        y = SPRING + RISE * math.sqrt(1 - (2.3 / INNER) ** 2)
        box((MOUTH_W + 0.3, y - 0.09, z - 0.16), (MOUTH_E - 0.3, y + 0.02, z + 0.16), p["stain"], 0.01, 1)
        for k in range(8):
            x = MOUTH_W + 0.9 + k * 1.49
            box((x - 0.34, y - 0.19, z - 0.15), (x + 0.34, y - 0.08, z + 0.15), p["steel"], 0.02, 1)
            glow("box", (x, y - 0.2, z), (0.56, 0.03, 0.2), (1.0, 0.56, 0.2), 5.0)
    for x in (54.6, 59.1, 63.6):
        light((x, 2.45, AXIS), (1.0, 0.56, 0.24), 1700000, 12.0, 0.5)
    # Clearance plate on the ring.
    y = SPRING + RISE + 0.33
    box((MOUTH_W - 0.05, y - 0.15, AXIS - 0.42), (MOUTH_W + 0.02, y + 0.15, AXIS + 0.42), p["yellow"], 0.01, 1)
    west = lambda u, v, d: (MOUTH_W - 0.05 - d, y + v, AXIS + u)
    kit.lettering("3.6 m", 0.24, west, p["iron"], depth=0.004)


def line(p):
    """Sleepers, rails, masts and wires, and a plainer bank out to the haze."""
    z = LINE_N
    while z < LINE_S:
        box((TRACK - 1.25, BALLAST - 0.08, z - 0.12), (TRACK + 1.25, BALLAST + 0.07, z + 0.12), p["sleeper"], 0.02, 1)
        for s in (-1, 1):
            box((TRACK + s * 0.7525 - 0.13, BALLAST + 0.065, z - 0.08), (TRACK + s * 0.7525 + 0.13, BALLAST + 0.1, z + 0.08), p["rust"], 0)
        z += 0.65
    for s in (-1, 1):
        x = TRACK + s * 0.7525
        box((x - 0.07, BALLAST + 0.07, -590), (x + 0.07, BALLAST + 0.1, 590), p["rust"], 0)
        box((x - 0.012, BALLAST + 0.1, -590), (x + 0.012, RAIL - 0.04, 590), p["rust"], 0)
        box((x - 0.036, RAIL - 0.045, -590), (x + 0.036, RAIL, 590), p["rail"], 0.006, 1)
    for z0, z1 in ((-590, LINE_N), (LINE_S, 590)):
        n = 6
        for i in range(n):
            a, b = z0 + (z1 - z0) * i / n, z0 + (z1 - z0) * (i + 1) / n
            sheet("bank", [[(FOOT_W, 0, q), (TOP_W, CREST, q), (TOP_E, CREST, q), (FOOT_E, 0, q)] for q in (a, b)], p["earth"], 20, (TRACK, 900.0, (a + b) / 2))
            sheet("ballast", [[(TRACK - 1.9, CREST, q), (TRACK - 1.5, BALLAST, q), (TRACK + 1.5, BALLAST, q), (TRACK + 1.9, CREST, q)] for q in (a, b)], p["stones"], 20, (TRACK, 900.0, (a + b) / 2))
    wire, carrier, mast = RAIL + 5.45, RAIL + 6.65, 62.25
    span = 34.0
    first = AXIS + 17.0
    stops = [first + span * k for k in range(-9, 10)]
    for k, z in enumerate(stops):
        near = LINE_N - 60 < z < LINE_S + 60
        for s in (-1, 1):  # an H section
            box((mast - 0.11, CREST - 0.3, z + s * 0.1 - 0.012), (mast + 0.11, CREST + 7.6, z + s * 0.1 + 0.012), p["green"], 0)
        box((mast - 0.01, CREST - 0.3, z - 0.1), (mast + 0.01, CREST + 7.6, z + 0.1), p["green"], 0)
        box((mast - 0.3, CREST - 0.1, z - 0.3), (mast + 0.3, CREST + 0.18, z + 0.3), p["concrete"], 0.03, 1)
        lean = 0.2 if k % 2 else -0.2  # the contact wire's stagger
        rod((mast, carrier - 0.1, z), (TRACK, carrier + 0.05, z), 0.035, p["green"], 8)
        rod((mast, wire - 0.15, z), (TRACK + 0.1, carrier, z), 0.03, p["green"], 8)
        rod((mast - 0.8, wire + 0.17, z), (TRACK - 0.6, wire + 0.3, z), 0.02, p["steel"], 6)
        rod((TRACK - 0.6, wire + 0.3, z), (TRACK + lean, wire + 0.02, z), 0.014, p["steel"], 6)
        if near:
            for y in (carrier - 0.1, wire - 0.15):
                for i in range(5):
                    rod((mast - 0.2 - i * 0.07, y + 0.01 + i * 0.004, z), (mast - 0.23 - i * 0.07, y + 0.01 + i * 0.004, z), 0.075, p["porcelain"], 10)
            solid("metal", (mast - 0.11, CREST, z - 0.11), (mast + 0.11, CREST + 7.6, z + 0.11), 0x42484A, True)
    for k, (z0, z1) in enumerate(zip(stops, stops[1:])):
        a, b = (0.2 if k % 2 else -0.2), (-0.2 if k % 2 else 0.2)
        rod((TRACK + a, wire, z0), (TRACK + b, wire, z1), 0.016, p["copper"], 5)
        sag = lambda t: carrier - 0.95 * 4 * t * (1 - t)
        tube([(TRACK, sag(i / 10), z0 + (z1 - z0) * i / 10) for i in range(11)], 0.014, p["copper"], 5)
        rod((mast + 0.3, CREST + 7.45, z0), (mast + 0.3, CREST + 7.45, z1), 0.016, p["copper"], 5)
        for i in range(1, 8):
            t = i / 8
            z = z0 + (z1 - z0) * t
            rod((TRACK, sag(t), z), (TRACK + a + (b - a) * t, wire, z), 0.008, p["copper"], 4)
    # A post and wire fence along the crest, south of the platform.
    z = PLATFORM_S + 1.5
    posts = []
    while z < 60:
        posts.append(z)
        z += 2.8
    for z in posts:
        box((TOP_W + 0.35, CREST - 0.1, z - 0.05), (TOP_W + 0.45, CREST + 1.05, z + 0.05), p["sleeper"], 0.012, 1)
    for y in (0.35, 0.68, 0.98):
        rod((TOP_W + 0.34, CREST + y, posts[0]), (TOP_W + 0.34, CREST + y, posts[-1]), 0.009, p["steel"], 4)
    # A colour-light signal and a relay cabinet.
    x, z = TRACK - 2.6, 24.0
    rod((x, CREST - 0.1, z), (x, CREST + 4.2, z), 0.07, p["steel"], 12)
    box((x - 0.24, CREST + 3.2, z - 0.1), (x + 0.24, CREST + 4.5, z + 0.12), p["iron"], 0.05, 2)
    for i, y in enumerate((4.2, 3.85, 3.5)):
        tube([(x, CREST + y, z + 0.1), (x, CREST + y, z + 0.32)], 0.11, p["iron"], 14)
    glow("sphere", (x, CREST + 3.5, z + 0.33), (0.17, 0.17, 0.04), (1.0, 0.03, 0.01), 4.0, color=0xD01208)
    box((TOP_W + 0.9, CREST - 0.05, 19.4), (TOP_W + 1.5, CREST + 1.35, 20.7), p["shade"], 0.03, 1)
    box((TOP_W + 0.85, CREST + 1.35, 19.33), (TOP_W + 1.55, CREST + 1.42, 20.77), p["steel"], 0.01, 1)
    solid("metal", (TOP_W + 0.9, CREST, 19.4), (TOP_W + 1.5, CREST + 1.4, 20.7), 0x42484A, True)


# --- The train -------------------------------------------------------------
def train(p):
    """A three-car electric unit, waiting at the platform."""
    long, gap, half = 17.2, 0.7, 1.38
    south = -45.5
    low, high = RAIL + 0.78, RAIL + 3.72

    def section(z, pinch=0.0, drop=0.0):
        h, t = half - pinch, high - drop
        pts = [(-h + 0.10, low - 0.32), (-h, low), (-h, low + 1.55), (-h + 0.10, t - 0.42), (-h + 0.32, t - 0.12), (-0.55, t), (0.55, t),
               (h - 0.32, t - 0.12), (h - 0.10, t - 0.42), (h, low + 1.55), (h, low), (h - 0.10, low - 0.32)]
        return [(TRACK + x, y, z) for x, y in pts]

    for c in range(3):
        z1 = south - c * (long + gap)
        z0 = z1 - long
        nose = {0: 1, 2: -1}.get(c, 0)
        rows = [(z0, 0.0, 0.0), (z1, 0.0, 0.0)]
        if nose:
            tip = z1 if nose > 0 else z0
            body = [(tip - nose * 2.0, 0.0, 0.0), (tip - nose * 1.1, 0.05, 0.10), (tip - nose * 0.45, 0.16, 0.45), (tip, 0.34, 1.25)]
            rows = [((z0 if nose > 0 else z1), 0.0, 0.0)] + body
        rings = [section(*r) for r in rows]
        n = len(rings[0])
        verts = [q for ring in rings for q in ring]
        faces = [(i * n + j, i * n + (j + 1) % n, (i + 1) * n + (j + 1) % n, (i + 1) * n + j) for i in range(len(rings) - 1) for j in range(n)]
        faces += [tuple(range(n)), tuple((len(rings) - 1) * n + j for j in range(n))]
        add("car", verts, faces, p["yellow"], 32)
        a = z0 + (2.3 if nose < 0 else 0.25)
        b = z1 - (2.3 if nose > 0 else 0.25)
        for s in (-1, 1):
            x = TRACK + s * half
            out = lambda e, s=s: x + s * e
            strip = lambda y0, y1, q0, q1, e, mat, bevel=0.0: box((min(out(-0.03), out(e)), y0, q0), (max(out(-0.03), out(e)), y1, q1), mat, bevel, 1)
            strip(low - 0.02, low + 0.42, a, b, 0.008, p["navy"])
            strip(low + 0.98, low + 1.06, a, b, 0.008, p["navy"])
            # Doors at a third and two thirds, windows between them.
            doors = [z0 + long * 0.30, z0 + long * 0.70]
            for d in doors:
                strip(low - 0.05, low + 2.05, d - 0.72, d + 0.72, 0.016, p["navy"], 0.004)
                for q in (-0.36, 0.36):
                    strip(low + 0.72, low + 1.80, d + q - 0.25, d + q + 0.25, 0.024, p["pane"], 0.004)
                    strip(low + 0.02, low + 2.0, d + q * 0.02 - 0.006, d + q * 0.02 + 0.006, 0.022, p["under"])
                strip(low - 0.16, low - 0.10, d - 0.8, d + 0.8, 0.07, p["steel"])
            edges = [a] + [e for d in doors for e in (d - 0.85, d + 0.85)] + [b]
            for q0, q1 in zip(edges[::2], edges[1::2]):
                count = max(1, round((q1 - q0) / 1.75))
                for i in range(count):
                    u0, u1 = q0 + (q1 - q0) * i / count + 0.12, q0 + (q1 - q0) * (i + 1) / count - 0.12
                    strip(low + 0.72, low + 1.50, u0, u1, 0.012, p["pane"], 0.004)
        if nose:
            tip = z1 if nose > 0 else z0
            # Windscreen, lamps and coupler follow the raked nose.
            q = lambda t: tip - nose * t
            screen = [(-0.95, low + 1.50, q(0.10)), (0.95, low + 1.50, q(0.10)), (0.90, low + 2.28, q(0.50)), (-0.90, low + 2.28, q(0.50))]
            lift = Vector((0, 0.05, nose * 0.05))
            front = [Vector((TRACK + x, y, z)) + lift for x, y, z in screen]
            rear = [v - lift * 5 for v in front]
            add("windscreen", front + rear, [(0, 1, 2, 3), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)], p["pane"], 20)
            for s in (-1, 1):
                rod((TRACK + s * 0.72, low + 0.62, tip - nose * 0.05), (TRACK + s * 0.72, low + 0.62, tip + nose * 0.05), 0.15, p["under"], 16)
                glow("sphere", (TRACK + s * 0.72, low + 0.62, tip + nose * 0.05), (0.2, 0.2, 0.05), (1.0, 0.93, 0.8) if nose > 0 else (1.0, 0.04, 0.02), 6.0 if nose > 0 else 3.0)
            box((TRACK - 1.0, low - 0.6, min(q(0.25), q(-0.05))), (TRACK + 1.0, low - 0.05, max(q(0.25), q(-0.05))), p["under"], 0.05, 2)
            rod((TRACK, low - 0.2, q(0)), (TRACK, low - 0.2, q(-0.42)), 0.09, p["steel"], 10)
            glow("box", (TRACK, low + 2.45, q(0.52)), (0.9, 0.15, 0.03), (1.0, 0.55, 0.1), 2.5)
        # Roof gear and running gear.
        box((TRACK - 0.62, high - 0.02, a + 0.6), (TRACK + 0.62, high + 0.05, b - 0.6), p["roof"], 0.02, 1)
        for t in (0.25, 0.75):
            q = z0 + long * t
            box((TRACK - 0.6, high, q - 1.0), (TRACK + 0.6, high + 0.26, q + 1.0), p["roof"], 0.05, 2)
        for t in (0.17, 0.83):
            q = z0 + long * t
            for s in (-1, 1):
                box((TRACK + s * 0.98 - 0.07, RAIL + 0.25, q - 1.5), (TRACK + s * 0.98 + 0.07, RAIL + 0.52, q + 1.5), p["under"], 0.02, 1)
                for w in (-1.1, 1.1):
                    rod((TRACK + s * 0.70, RAIL + 0.43, q + w), (TRACK + s * 0.83, RAIL + 0.43, q + w), 0.43, p["rust"], 24)
                    box((TRACK + s * 0.92, RAIL + 0.28, q + w - 0.16), (TRACK + s * 1.1, RAIL + 0.58, q + w + 0.16), p["under"], 0.03, 1)
        box((TRACK - 1.15, RAIL + 0.3, z0 + long * 0.33), (TRACK + 1.15, low - 0.2, z0 + long * 0.67), p["under"], 0.04, 1)
        if c < 2:
            box((TRACK - 1.05, low - 0.2, z0 - gap - 0.05), (TRACK + 1.05, high - 0.25, z0 + 0.05), p["under"], 0.0)
        solid("metal", (TRACK - half, RAIL + 0.3, z0), (TRACK + half, high, z1), 0x42484A, True)
    # One raised pantograph on the middle car.
    q, top = south - long - gap - long / 2, RAIL + 5.42
    for s in (-1, 1):
        rod((TRACK + s * 0.42, high + 0.12, q - 0.9), (TRACK + s * 0.28, high + 0.75, q + 0.85), 0.03, p["steel"], 8)
        rod((TRACK + s * 0.28, high + 0.75, q + 0.85), (TRACK + s * 0.42, top - 0.05, q - 0.1), 0.022, p["steel"], 8)
    tube([(TRACK - 0.85, top - 0.2, q - 0.1), (TRACK - 0.62, top - 0.02, q - 0.1), (TRACK + 0.62, top - 0.02, q - 0.1), (TRACK + 0.85, top - 0.2, q - 0.1)], 0.022, p["under"], 8)


# --- The station -----------------------------------------------------------
def pane(face, p, u, sill, h, w, lights=2, depth=0.14):
    """A white Dutch window: small panes above a transom, tall ones below."""
    a, b, top = u - w / 2, u + w / 2, sill + h
    bar = sill + h * 0.66
    face.box(a, b, sill, top, -depth, -0.105, p["glass"])
    for c, e in ((a, a + 0.07), (b - 0.07, b)):
        face.box(c, e, sill, top, -depth, -0.03, p["white"])
    for y0, y1 in ((sill, sill + 0.07), (top - 0.07, top), (bar - 0.04, bar + 0.04)):
        face.box(a, b, y0, y1, -depth, -0.028, p["white"])
    for i in range(1, lights):
        x = a + w * i / lights
        face.box(x - 0.035, x + 0.035, sill, top, -depth, -0.032, p["white"])
    for i in range(1, lights * 2):
        x = a + w * i / (lights * 2)
        face.box(x - 0.012, x + 0.012, bar, top, -depth, -0.06, p["white"])
    mid = (bar + top) / 2
    face.box(a, b, mid - 0.012, mid + 0.012, -depth, -0.06, p["white"])
    face.box(a - 0.09, b + 0.09, sill - 0.12, sill, -depth, 0.07, p["stone"], 0.012)
    n = max(5, round((w + 0.3) / 0.11))
    for i in range(n):  # a soldier course
        c = a - 0.15 + (w + 0.3) * (i + 0.5) / n
        face.box(c - 0.047, c + 0.047, top, top + 0.22, -0.03, 0.022, p["dark"])
    face.solid("glass", a, b, sill, top, -depth, -0.105, 0x27323A, True)


def bore(u, sill, h, w):
    return (u - w / 2, u + w / 2, sill, sill + h)


def hip(p, x0, x1, z0, z1, y0, y1, courses=20):
    """A slated hipped roof, one course over the other."""
    run = min(x1 - x0, z1 - z0) / 2
    for k in range(courses):
        t0, t1 = k / courses, (k + 1) / courses
        a, b = run * t0, run * t1
        ya, yb = y0 + (y1 - y0) * t0, y0 + (y1 - y0) * t1
        q = [(x0 + a, ya, z0 + a), (x1 - a, ya, z0 + a), (x1 - a, ya, z1 - a), (x0 + a, ya, z1 - a),
             (x0 + a, ya + 0.03, z0 + a), (x1 - a, ya + 0.03, z0 + a), (x1 - a, ya + 0.03, z1 - a), (x0 + a, ya + 0.03, z1 - a),
             (x0 + b, yb + 0.004, z0 + b), (x1 - b, yb + 0.004, z0 + b), (x1 - b, yb + 0.004, z1 - b), (x0 + b, yb + 0.004, z1 - b)]
        for j in range(4):
            i = (j + 1) % 4
            out = add("slates", [q[j], q[i], q[4 + i], q[4 + j], q[8 + i], q[8 + j]], [(0, 1, 2, 3), (3, 2, 4, 5)], p["slate"][(k + j) % 3], 10)
            if sum(f.normal.y * f.area for f in out.data.polygons) < 0:  # an open sheet has no outside of its own
                out.data.flip_normals()
    layers = 8
    for i in range(layers):
        g = run * (i + 0.4) / layers
        solid("roof", (x0 + g, y0 + (y1 - y0) * i / layers, z0 + g), (x1 - g, y0 + (y1 - y0) * (i + 1) / layers, z1 - g), 0x3D4248, True)


def eave(p, x0, x1, z0, z1, y, out=0.42):
    """A white gutter on brackets round a block."""
    for grow, a, b, mat in ((0.06, y - 0.34, y - 0.12, "white"), (out, y - 0.12, y - 0.02, "white"), (out + 0.07, y - 0.02, y + 0.12, "white"), (out + 0.03, y + 0.12, y + 0.15, "ridge")):
        box((x0 - grow, a, z0 - grow), (x1 + grow, b, z1 + grow), p[mat], 0.012, 1)
    for u in [x0 + (x1 - x0) * i / 24 for i in range(25)]:
        box((u - 0.05, y - 0.26, z1), (u + 0.05, y - 0.12, z1 + out - 0.06), p["white"], 0)
    for v in [z0 + (z1 - z0) * i / 18 for i in range(19)]:
        for s, x in ((-1, x0), (1, x1)):
            box((min(x, x + s * (out - 0.06)), y - 0.26, v - 0.05), (max(x, x + s * (out - 0.06)), y - 0.12, v + 0.05), p["white"], 0)


def arched_door(f, p, u, r, spring, mid):
    """Red double doors in a stone arch that meets its neighbour's at `mid`."""
    n = 11
    inner, reach = r - 0.02, abs(mid - u) - 0.004  # the stone stands proud of the brick reveal
    for i in range(n):  # voussoirs
        t0, t1 = math.pi * i / n + 0.008, math.pi * (i + 1) / n - 0.008
        far = r + (0.42 if i % 2 == 0 else 0.32)
        out = lambda t: min(far, reach / abs(math.cos(t))) if math.cos(t) * (mid - u) > 0.01 else far
        pts = [(u + q * math.cos(t), spring + q * math.sin(t)) for q, t in ((inner, t0), (out(t0), t0), (out(t1), t1), (inner, t1))]
        f.prism(pts, -0.3, 0.06, p["stone"])
    for s in (-1, 1):
        for i in range(4):
            y0, y1 = spring * i / 4, spring * (i + 1) / 4
            w = 0.42 if i % 2 else 0.32
            if s * (mid - u) > 0:
                w = reach - r
                f.box(*sorted((mid, mid + s * -0.03)), 0, spring + 0.45, -0.3, 0.045, p["dark"])
            f.box(*sorted((u + s * inner, u + s * (r + w))), y0 + 0.006, y1 - 0.006, -0.3, 0.06, p["stone"], 0.01)
    half = school.arc(r - 0.05, 0, math.pi, 20, u, spring)
    f.prism(half, -0.34, -0.31, p["glass"])
    f.prism(school.arc(r, 0, math.pi, 20, u, spring) + school.arc(r - 0.09, math.pi, 0, 20, u, spring), -0.36, -0.22, p["red"], 40)
    for t in (0.25, 0.5, 0.75):
        c, s = math.cos(math.pi * t), math.sin(math.pi * t)
        f.prism([(u - 0.02 * s, spring + 0.02 * c), (u + (r - 0.06) * c - 0.02 * s, spring + (r - 0.06) * s + 0.02 * c),
                 (u + (r - 0.06) * c + 0.02 * s, spring + (r - 0.06) * s - 0.02 * c), (u + 0.02 * s, spring - 0.02 * c)], -0.33, -0.26, p["red"])
    f.box(u - r, u + r, spring - 0.06, spring + 0.06, -0.36, -0.2, p["red"], 0.008)
    for s in (-1, 1):
        a, b = sorted((u + s * 0.01, u + s * r))
        for c, e in ((a, a + 0.12), (b - 0.12, b)):
            f.box(c, e, 0.16, spring - 0.06, -0.34, -0.26, p["red"], 0.005)
        for y0, y1 in ((0.16, 0.36), (0.92, 1.04), (spring - 0.2, spring - 0.06)):
            f.box(a, b, y0, y1, -0.34, -0.262, p["red"])
        f.box(a + 0.1, b - 0.1, 0.34, 0.94, -0.32, -0.29, p["red"])
        f.box(a + 0.1, b - 0.1, 1.02, spring - 0.18, -0.315, -0.295, p["glass"])
        h = u + s * 0.1
        rod(f.at(h, 0.95, -0.2), f.at(h, 1.35, -0.2), 0.014, p["steel"], 8)
    f.solid("wood", u - r, u + r, 0, spring + r, -0.36, -0.24, 0x6A4A32, True)


def balustrade(f, p, u0, u1, y, d0, d1):
    """A dark stone balcony with turned balusters on three sides."""
    f.box(u0, u1, y - 0.28, y, d0, d1, p["dark"], 0.02)
    f.box(u0 - 0.06, u1 + 0.06, y - 0.10, y - 0.02, d0, d1 + 0.06, p["dark"], 0.015)
    f.box(u0, u1, y + 0.72, y + 0.86, d1 - 0.22, d1, p["dark"], 0.02)
    for u in (u0, u1 - 0.22):
        f.box(u, u + 0.22, y + 0.72, y + 0.86, d0, d1, p["dark"], 0.02)
    n = round((u1 - u0) / 1.6)
    for i in range(n + 1):
        u = u0 + (u1 - u0 - 0.26) * i / n
        f.box(u, u + 0.26, y, y + 0.92, d1 - 0.24, d1 + 0.02, p["dark"], 0.015)
    profile = [(0.0, 0.0), (0.07, 0.0), (0.07, 0.06), (0.04, 0.1), (0.075, 0.28), (0.04, 0.5), (0.065, 0.62), (0.065, 0.72), (0.0, 0.72)]
    m = round((u1 - u0) / 0.21)
    for i in range(m):
        lathe(profile, f.at(u0 + (u1 - u0) * (i + 0.5) / m, y, d1 - 0.11), (0, 1, 0), p["dark"], 8)
    f.solid("stone", u0, u1, y - 0.28, y, d0, d1, 0x5B534C, True)
    f.solid("stone", u0, u1, y, y + 0.88, d1 - 0.22, d1, 0x5B534C, True)


def canopy(f, p, u0, u1, y, reach, anchor):
    # The deck stops inside the fascia, whose sides butt against its front.
    f.box(u0 + 0.05, u1 - 0.05, y, y + 0.05, 0, reach - 0.05, p["shade"], 0.0)
    for a, b, c, d in ((u0, u1, reach - 0.09, reach), (u0, u0 + 0.09, 0, reach - 0.088), (u1 - 0.09, u1, 0, reach - 0.088)):
        f.box(a, b, y - 0.07, y + 0.17, c, d, p["white"], 0.012)
    f.box(u0 + 0.05, u1 - 0.05, y + 0.05, y + 0.09, 0, reach - 0.05, p["ridge"])
    n = max(2, round((u1 - u0) / 1.7))
    for i in range(n + 1):
        u = u0 + 0.12 + (u1 - u0 - 0.24) * i / n
        f.box(u - 0.025, u + 0.025, y - 0.05, y + 0.01, 0, reach - 0.08, p["white"])
        if i in (0, n):
            rod(f.at(u, y + 0.12, reach - 0.12), f.at(u, y + anchor, 0.0), 0.016, p["iron"], 6)
    f.solid("wood", u0, u1, y - 0.05, y + 0.12, 0, reach, 0x6A4A32, True)


def clock(p, at, axis, r):
    at, axis = Vector(at), Vector(axis)
    side = Vector((0, 1, 0)).cross(axis).normalized()
    rod(at - axis * 0.05, at + axis * 0.03, r, p["blue"], 32)
    rod(at + axis * 0.03, at + axis * 0.045, r * 0.9, p["white"], 32)
    for i in range(12):
        t = math.tau * i / 12
        d = side * math.sin(t) + Vector((0, 1, 0)) * math.cos(t)
        beam(at + d * r * 0.68 + axis * 0.048, at + d * r * 0.84 + axis * 0.048, r * 0.06, 0.008, p["iron"], bevel=0, up=axis)
    for t, long, w in ((math.tau * 0.17, 0.48, 0.10), (math.tau * 0.02, 0.76, 0.07)):
        d = side * math.sin(t) + Vector((0, 1, 0)) * math.cos(t)
        beam(at - d * r * 0.1 + axis * 0.055, at + d * r * long + axis * 0.055, r * w, 0.008, p["iron"], bevel=0, up=axis)


def walls_with(face, u0, u1, y0, y1, holes):
    """The school's wall filler wants equal rows; this one cuts each column."""
    marks = sorted({u0, u1, *(v for h in holes for v in h[:2])})
    for a, b in zip(marks, marks[1:]):
        y = y0
        for h in sorted((h for h in holes if h[0] < (a + b) / 2 < h[1]), key=lambda h: h[2]):
            if h[2] > y:
                face.solid("facade", a, b, y, h[2], -0.14, 0, BRICK)
            y = h[3]
        if y1 > y:
            face.solid("facade", a, b, y, y1, -0.14, 0, BRICK)


def station(p):
    main, bay, tower = Face("z", FRONT, 1), Face("z", FRONT + 0.8, 1), Face("z", FRONT + 0.5, 1)
    west, east = Face("x", WEST, -1), Face("x", EAST, 1)
    b0, b1, t0 = 42.3, 47.1, 47.1
    solid("facade", (WEST + 0.14, 0, BACK), (EAST - 0.14, EAVE, FRONT - 0.14), BRICK)
    # The wing on the left.
    rows = [(1.15, 2.0), (4.75, 1.85)]
    cols = [(37.75, 1.25), (39.45, 1.25), (41.15, 1.25)]
    holes = [bore(u, s, h, w) for u, w in cols for s, h in rows]
    walls_with(main, WEST, b0, 0, EAVE, holes)
    for u, w in cols:
        for s, h in rows:
            pane(main, p, u, s, h, w)
    sides = [(FRONT - 2.0, 1.25), (FRONT - 5.0, 1.25), (FRONT - 8.0, 1.25)]
    for face in (west, east):
        holes = [bore(u, s, h, w) for u, w in sides for s, h in rows]
        walls_with(face, BACK, FRONT, 0, EAVE, holes)
        for u, w in sides:
            for s, h in rows:
                pane(face, p, u, s, h, w)
    Face("z", BACK, -1).solid("facade", WEST, EAST, 0, EAVE, -0.02, 0, BRICK)
    # The gabled bay with its two red doors.
    doors, r, spring = (43.72, 45.68), 0.78, 1.95
    solid("facade", (b0, 0, FRONT), (b1, EAVE, FRONT + 0.42), BRICK)
    ups = [(43.6, 1.5), (45.8, 1.5)]
    holes = [(u - r, u + r, 0.0, spring + r + 0.02) for u in doors] + [bore(u, 4.62, 2.0, w) for u, w in ups]
    marks = sorted({b0, b1, *(v for h in holes for v in h[:2])})
    for a, b in zip(marks, marks[1:]):
        y = 0.0
        for h in sorted((h for h in holes if h[0] < (a + b) / 2 < h[1]), key=lambda h: h[2]):
            if h[2] > y:
                bay.solid("facade", a, b, y, h[2], -0.38, 0, BRICK)
            y = h[3]
        bay.solid("facade", a, b, y, EAVE, -0.38, 0, BRICK)
    for u in doors:
        for i in range(6):  # brick above the round heads
            a, b = r * i / 6, r * (i + 1) / 6
            low = spring + math.sqrt(max(0, r * r - a * a))
            for s in (-1, 1):
                q0, q1 = sorted((u + s * a, u + s * b))
                if spring + r + 0.02 - low > 0.004:
                    bay.solid("facade", q0, q1, low, spring + r + 0.02, -0.3, 0, BRICK)
        arched_door(bay, p, u, r, spring, sum(doors) / 2)
    for u, w in ups:
        pane(bay, p, u, 4.62, 2.0, w, 3)
    # Its shaped gable: brick columns under a stone coping.
    mid, half = (b0 + b1) / 2, (b1 - b0) / 2
    outline = [(1.0, 0.0), (1.0, 0.55), (0.90, 0.72), (0.76, 0.86), (0.67, 1.08), (0.64, 1.45), (0.60, 1.85), (0.49, 2.2), (0.36, 2.42), (0.30, 2.5), (0.30, 2.95), (0.0, 2.95)]

    def rise(t):
        for (a, y0), (b, y1) in zip(outline, outline[1:]):
            if b <= t <= a and a > b:
                return y0 + (y1 - y0) * (a - t) / (a - b)
        return 0.0

    slots = [(mid, 0.72, 1.35), (mid - 1.0, 0.5, 0.95), (mid + 1.0, 0.5, 0.95)]
    n = 48
    for i in range(n):
        a, b = b0 + (b1 - b0) * i / n, b0 + (b1 - b0) * (i + 1) / n
        t = max(abs(a - mid), abs(b - mid)) / half
        bay.solid("facade", a, b, EAVE, EAVE + max(0.45, rise(t)), -0.42, 0, BRICK)
    for u, w, h in slots:
        # Blind lights set proud of the thin gable.
        bay.box(u - w / 2, u + w / 2, EAVE + 0.35, EAVE + 0.35 + h, -0.02, 0.012, p["glass"])
        for c, e, y0, y1 in ((u - w / 2 - 0.05, u - w / 2 + 0.03, 0.3, h + 0.4), (u + w / 2 - 0.03, u + w / 2 + 0.05, 0.3, h + 0.4),
                             (u - w / 2, u + w / 2, 0.3, 0.38), (u - w / 2, u + w / 2, h + 0.32, h + 0.4), (u - w / 2, u + w / 2, h * 0.66 + 0.33, h * 0.66 + 0.38), (u - 0.015, u + 0.015, 0.35, h + 0.35)):
            bay.box(c, e, EAVE + y0, EAVE + y1, -0.02, 0.045, p["white"])
        bay.box(u - w / 2 - 0.1, u + w / 2 + 0.1, EAVE + 0.2, EAVE + 0.3, -0.02, 0.08, p["stone"], 0.01)
    for s in (-1, 1):
        path = [(mid + s * t * half, EAVE + y) for t, y in outline]
        for (u, y), (v, q) in zip(path, path[1:]):
            d = Vector((v - u, q - y)).normalized() * 0.05
            beam(bay.at(u - d.x, y - d.y, -0.2), bay.at(v + d.x, q + d.y, -0.2), 0.56, 0.12, p["stone"], bevel=0.015, up=(0, 0.3, 1) if abs(v - u) < 0.01 else (0, 1, 0))
    ball(bay.at(mid, EAVE + 3.18, -0.2), 0.17, p["stone"], sides=16)
    # The tower on the right.
    x0, x1, z0, z1, top = t0, EAST, FRONT + 0.5 - (EAST - t0), FRONT + 0.5, 13.0
    cx, cz = (x0 + x1) / 2, (z0 + z1) / 2
    solid("facade", (x0 + 0.14, 0, z0 + 0.14), (x1 - 0.14, top, z1 - 0.14), BRICK)
    faces = [(tower, x0, x1, cx), (Face("z", z0, -1), x0, x1, cx), (Face("x", x0, -1), z0, z1, cz), (Face("x", x1, 1), z0, z1, cz)]
    for k, (face, a, b, c) in enumerate(faces):
        slits = [(5.0, 1.25), (9.1, 1.25)] if k == 0 else [(9.1, 1.25)]
        base = 0 if k in (0, 3) else EAVE - 0.5
        hs = [bore(c, s, h, 0.62) for s, h in slits] + ([bore(c, 1.1, 1.7, 0.7)] if k == 0 else [])
        walls_with(face, a, b, base, top, hs)
        for s, h in slits:
            pane(face, p, c, s, h, 0.62, 1)
        if k == 0:
            pane(face, p, c, 1.1, 1.7, 0.7, 1)
        for y, w, d in ((7.9, 0.16, 0.05), (11.05, 0.2, 0.08)):
            face.box(a - d, b + d, y, y + w, -0.02, d, p["stone"], 0.012)
        for i in range(8):  # brick corbels under the clock stage
            u = a + (b - a) * (i + 0.5) / 8
            face.box(u - 0.09, u + 0.09, 10.72, 11.05, -0.02, 0.09, p["dark"])
        out = Vector(face.at(c, 0, 1)) - Vector(face.at(c, 0, 0))
        clock(p, face.at(c, 12.05, 0.05), out, 0.62)
    for grow, a, b in ((0.10, top - 0.2, top), (0.28, top, top + 0.12), (0.36, top + 0.12, top + 0.24)):
        box((x0 - grow, a, z0 - grow), (x1 + grow, b, z1 + grow), p["white"], 0.015, 1)
    reach = (x1 - x0) / 2 + 0.38
    courses = 26
    for k in range(courses):
        s0, s1 = 1 - k / courses, 1 - (k + 1) / courses
        flare = lambda s: reach * (s * 0.78 + 0.22 * s ** 4)
        ya, yb = top + 0.24 + 4.3 * k / courses, top + 0.24 + 4.3 * (k + 1) / courses
        a, b = flare(s0) + 0.02, max(0.03, flare(s1))
        q = [(cx - a, ya, cz - a), (cx + a, ya, cz - a), (cx + a, ya, cz + a), (cx - a, ya, cz + a), (cx - b, yb + 0.01, cz - b), (cx + b, yb + 0.01, cz - b), (cx + b, yb + 0.01, cz + b), (cx - b, yb + 0.01, cz + b)]
        add("spire", q, [(0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7), (0, 3, 2, 1)], p["slate"][k % 3], 10)
    tip = top + 4.5
    lathe([(0.0, 0.0), (0.12, 0.0), (0.06, 0.12), (0.11, 0.22), (0.02, 0.34), (0.02, 1.15), (0.0, 1.15)], (cx, tip, cz), (0, 1, 0), p["iron"], 12)
    beam((cx - 0.38, tip + 0.75, cz), (cx + 0.38, tip + 0.75, cz), 0.03, 0.03, p["iron"], bevel=0)
    beam((cx, tip + 0.75, cz - 0.38), (cx, tip + 0.75, cz + 0.38), 0.03, 0.03, p["iron"], bevel=0)
    beam((cx - 0.32, tip + 1.02, cz + 0.1), (cx + 0.34, tip + 1.02, cz - 0.1), 0.02, 0.16, p["iron"], bevel=0)
    solid("wood", (x0 - 0.3, top, z0 - 0.3), (x1 + 0.3, top + 1.3, z1 + 0.3), 0x6A4A32, True)
    solid("roof", (x0 + 0.5, top + 1.3, z0 + 0.5), (x1 - 0.5, top + 2.8, z1 - 0.5), 0x3D4248, True)
    solid("roof", (cx - 0.5, top + 2.8, cz - 0.5), (cx + 0.5, top + 4.4, cz + 0.5), 0x3D4248, True)
    # Eaves, roof, chimneys and a dormer.
    eave(p, WEST, EAST, BACK, FRONT, EAVE)
    hip(p, WEST - 0.5, EAST + 0.5, BACK - 0.5, FRONT + 0.5, EAVE + 0.12, 11.0)
    for x, z in ((39.0, -70.1), (42.6, -69.1), (46.0, -70.9)):
        solid("facade", (x - 0.42, 9.0, z - 0.32), (x + 0.42, 12.1, z + 0.32), BRICK)
        box((x - 0.52, 12.1, z - 0.42), (x + 0.52, 12.28, z + 0.42), p["stone"], 0.02, 1)
        for s in (-1, 1):
            lathe([(0.0, 0.0), (0.12, 0.0), (0.09, 0.38), (0.0, 0.38)], (x + s * 0.2, 12.28, z), (0, 1, 0), p["dark"], 12)
    f = Face("z", FRONT - 0.55, 1)
    f.box(38.55, 40.35, 8.1, 9.35, -1.6, 0, p["white"])
    for u in (39.05, 39.85):
        pane(f, p, u, 8.3, 0.85, 0.62, 1, 0.02)
        f.box(u - 0.26, u + 0.26, 8.36, 9.08, 0, 0.012, p["glass"])
    f.box(38.35, 40.55, 9.35, 9.5, -2.0, 0.2, p["ridge"], 0.02)
    # A stone plinth, strings and downpipes tie the fronts together.
    for face, a, b in ((main, WEST - 0.05, b0), (tower, t0, EAST + 0.05), (west, BACK, FRONT + 0.05), (east, BACK, FRONT + 0.05)):
        face.solid("stone", a, b, 0, 0.55, 0, 0.05, STONE)
        if face is not tower:
            face.box(a, b, 3.85, 4.0, -0.02, 0.05, p["stone"], 0.01)
    for u in (42.18, 41.95 - 5.2):
        rod(main.at(u, 0.1, 0.09), main.at(u, EAVE - 0.3, 0.09), 0.045, p["shade"], 10)
    # Balcony, canopies, signs and the clock.
    balustrade(bay, p, b0 + 0.02, b1 - 0.02, 4.1, 0.0, 1.05)
    canopy(bay, p, b0 - 0.1, b1 + 0.3, 3.2, 2.1, 0.62)
    canopy(tower, p, t0 + 0.75, EAST - 0.05, 2.95, 0.9, 0.6)
    bay.box(43.5, 45.9, 3.42, 3.8, 2.02, 2.1, p["blue"], 0.02)
    kit.lettering("STATION", 0.3, lambda u, v, d: bay.at(44.7 + u, 3.61 + v, 2.1 + d), p["white"], bold=0.006, depth=0.005)
    clock(p, bay.at(46.5, 3.72, 2.06), (0, 0, 1), 0.3)
    for u in (43.72, 45.68):
        glow("box", bay.at(u, 3.17, 1.1), (0.9, 0.04, 0.16), (1.0, 0.86, 0.66), 4.0)
    light((44.7, 2.7, FRONT + 2.2), (1.0, 0.86, 0.66), 260000, 8.0)
    # Two broad steps in front of the doors.
    bay.solid("platform", b0 + 0.3, b1 - 0.3, 0, 0.15, 0, 0.75, PAVING)
    bay.solid("platform", b0 + 0.3, b1 - 0.3, 0, 0.075, 0.75, 1.1, PAVING)
    for u in (b0 + 0.5, mid, b1 - 0.5):
        tube([bay.at(u, 0.0, 1.05), bay.at(u, 0.95, 1.05), bay.at(u, 1.05, 0.95), bay.at(u, 1.1, 0.1)], 0.022, p["red"], 8)
    # Yellow timetables on the wing, a mailbox on the tower front.
    for u in (38.6, 40.3):
        main.box(u - 0.33, u + 0.33, 1.2, 2.2, 0.02, 0.06, p["steel"], 0.01)
        main.box(u - 0.29, u + 0.29, 1.24, 2.16, 0.055, 0.066, p["yellow"])
        for i in range(9):
            main.box(u - 0.25, u + 0.25 - 0.08 * (i % 3), 2.02 - i * 0.085, 2.04 - i * 0.085, 0.06, 0.069, p["iron"])


def stairs(p):
    """Steps from the plaza to the platform, roofed over like the platform."""
    n = 26
    run, rise = (PLATFORM_W - STAIR_W) / n, PLATFORM_Y / n
    for i in range(n):
        solid("platform", (STAIR_W + run * i, -0.3 if i < 8 else rise * i - 1.2, STAIR_N + 0.3), (PLATFORM_W + 0.01 if i == n - 1 else STAIR_W + run * (i + 1) + 0.02, rise * (i + 1), STAIR_S - 0.3), PAVING)
        box((STAIR_W + run * i - 0.02, rise * (i + 1) - 0.03, STAIR_N + 0.31), (STAIR_W + run * i + 0.045, rise * (i + 1) + 0.004, STAIR_S - 0.31), p["stone"], 0)
    steps = 9
    for z0, z1 in ((STAIR_N, STAIR_N + 0.3), (STAIR_S - 0.3, STAIR_S)):
        for i in range(steps):
            a, b = STAIR_W + (PLATFORM_W - STAIR_W) * i / steps, STAIR_W + (PLATFORM_W - STAIR_W) * (i + 1) / steps
            top = PLATFORM_Y * (i + 1) / steps + 0.75
            solid("facade", (a, -0.3, z0), (b, top, z1), BRICK)
            box((a - 0.03, top, z0 - 0.04), (b + 0.0, top + 0.09, z1 + 0.04), p["stone"], 0.012, 1)
    for z in (STAIR_N + 0.4, (STAIR_N + STAIR_S) / 2, STAIR_S - 0.4):
        a, b = Vector((STAIR_W + 0.1, 1.0, z)), Vector((PLATFORM_W, PLATFORM_Y + 0.95, z))
        rod(a, b, 0.025, p["green"], 8)
        for i in range(6):
            c = a.lerp(b, i / 5)
            rod(c, c - Vector((0, 0.95, 0)), 0.02, p["green"], 6)
    # A blue sign over the foot of the stairs.
    x = STAIR_W + 0.05
    for z in (STAIR_N + 0.15, STAIR_S - 0.15):
        rod((x + 0.3, 1.2, z), (x + 0.3, 3.35, z), 0.05, p["green"], 10)
    box((x + 0.24, 2.75, STAIR_N + 0.1), (x + 0.36, 3.3, STAIR_S - 0.1), p["blue"], 0.015, 1)
    kit.lettering("PLATFORM 1", 0.3, lambda u, v, d: (x + 0.24 - d, 3.02 + v, (STAIR_N + STAIR_S) / 2 + u), p["white"], bold=0.006, depth=0.006)
    wall((STAIR_W - 0.05, -2.0, STAIR_N - 0.5), (FOOT_W, 60.0, STAIR_S + 0.05))


def platform(p):
    solid("facade", (PLATFORM_W, CREST - 0.2, PLATFORM_N), (PLATFORM_W + 0.3, PLATFORM_Y - 0.12, PLATFORM_S), BRICK)
    solid("facade", (PLATFORM_E - 0.3, CREST - 0.2, PLATFORM_N), (PLATFORM_E - 0.1, PLATFORM_Y - 0.12, PLATFORM_S), BRICK)
    solid("facade", (PLATFORM_W, CREST - 0.2, PLATFORM_S - 0.3), (PLATFORM_E - 0.1, PLATFORM_Y - 0.12, PLATFORM_S), BRICK)
    solid("platform", (PLATFORM_W - 0.06, PLATFORM_Y - 0.12, PLATFORM_N), (PLATFORM_E, PLATFORM_Y, PLATFORM_S + 0.04), PAVING)
    box((PLATFORM_E - 0.5, PLATFORM_Y, PLATFORM_N), (PLATFORM_E - 0.4, PLATFORM_Y + 0.005, PLATFORM_S), p["paint"], 0)
    # Railing, open at the stairs.
    for z0, z1 in ((PLATFORM_N, STAIR_N), (STAIR_S, PLATFORM_S)):
        n = max(1, round((z1 - z0) / 1.9))
        for i in range(n + 1):
            z = z0 + (z1 - z0) * i / n
            rod((PLATFORM_W + 0.08, PLATFORM_Y, z), (PLATFORM_W + 0.08, PLATFORM_Y + 1.1, z), 0.028, p["green"], 8)
        for y in (0.4, 0.75, 1.1):
            rod((PLATFORM_W + 0.08, PLATFORM_Y + y, z0), (PLATFORM_W + 0.08, PLATFORM_Y + y, z1), 0.02, p["green"], 6)
    # The roof on green steel posts.
    a, b, y = -92.0, -50.0, PLATFORM_Y + 3.0
    n = 9
    for i in range(n + 1):
        z = a + 1.0 + (b - a - 2.0) * i / n
        box((57.12, PLATFORM_Y, z - 0.08), (57.28, y + 0.1, z + 0.08), p["green"], 0.01, 1)
        beam((55.9, y + 0.22, z), (57.2, y + 0.02, z), 0.09, 0.14, p["green"], bevel=0)
        beam((57.2, y + 0.02, z), (58.5, y + 0.22, z), 0.09, 0.14, p["green"], bevel=0)
        for s in (-1, 1):
            rod((57.2, y - 0.75, z), (57.2 + s * 0.8, y + 0.08, z), 0.03, p["green"], 8)
        solid("metal", (57.12, PLATFORM_Y, z - 0.08), (57.28, y, z + 0.08), 0x42484A, True)
        if i < n:
            glow("box", (57.2, y - 0.03, z + 2.1), (0.12, 0.05, 1.2), (1.0, 0.95, 0.85), 2.5)
    for x0, y0, x1, y1 in ((55.7, y + 0.36, 57.2, y + 0.12), (57.2, y + 0.12, 58.6, y + 0.36)):
        add("platform roof", [(x0, y0, a), (x1, y1, a), (x1, y1, b), (x0, y0, b), (x0, y0 + 0.07, a), (x1, y1 + 0.07, a), (x1, y1 + 0.07, b), (x0, y0 + 0.07, b)],
            [(0, 1, 2, 3), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)], p["shade"], 20)
    for x in (55.68, 58.6):
        box((x - 0.03, y + 0.26, a - 0.02), (x + 0.03, y + 0.52, b + 0.02), p["white"], 0.008, 1)
    solid("wood", (55.7, y + 0.12, a), (58.6, y + 0.43, b), 0x6A4A32, True)
    # Benches, name boards and a departures screen.
    for z in (-86.0, -76.0, -58.5, -53.0):
        box((56.55, PLATFORM_Y + 0.44, z - 0.9), (56.95, PLATFORM_Y + 0.48, z + 0.9), p["oak"], 0.008, 1)
        for i in range(1, 4):
            x, y0 = 56.46 - i * 0.02, PLATFORM_Y + 0.46 + i * 0.12
            box((x, y0, z - 0.9), (x + 0.03, y0 + 0.1, z + 0.9), p["oak"], 0.006, 1)
        for s in (-0.7, 0.7):
            box((56.5, PLATFORM_Y, z + s - 0.03), (56.92, PLATFORM_Y + 0.44, z + s + 0.03), p["iron"], 0.008, 1)
    for z in (-81.0, -55.6):
        for q in (z - 1.0, z + 1.0):
            rod((56.35, PLATFORM_Y, q), (56.35, PLATFORM_Y + 2.35, q), 0.035, p["steel"], 8)
        box((56.32, PLATFORM_Y + 1.75, z - 1.1), (56.38, PLATFORM_Y + 2.3, z + 1.1), p["blue"], 0.01, 1)
        for d in (-1, 1):
            kit.lettering("EMBASSY EAST", 0.27, lambda u, v, e, d=d: (56.35 + d * (0.03 + e), PLATFORM_Y + 2.02 + v, z - d * u), p["white"], bold=0.004, depth=0.005)


def plaza(p):
    """Benches, bicycles, lamps and planters in front of the station."""
    for z in (-59.4, -55.0):  # raised beds: brick, stone coping, soil and shrubs
        solid("brick", (42.6, 0, z - 0.8), (46.0, 0.5, z + 0.8), 0x8F4A35)
        box((42.5, 0.5, z - 0.9), (46.1, 0.58, z + 0.9), p["stone"], 0.015, 1)
        box((42.75, 0.56, z - 0.65), (45.85, 0.6, z + 0.65), p["bark"], 0)
        solid("stone", (42.5, 0.5, z - 0.9), (46.1, 0.58, z + 0.9), STONE, True)
        for i in range(6):
            PLANTS.append({"name": "privet", "pos": [round(43.15 + (i % 3) * 1.15, 3), 0.52, round(z + (-0.28 if i < 3 else 0.28), 3)], "scale": round(rng.uniform(0.42, 0.5), 3), "yaw": rng.uniform(0, math.tau)})
    for x, z, face in ((44.3, -57.75, -1), (44.3, -56.65, 1), (44.3, -53.3, 1)):
        for i in range(4):
            box((x - 1.0, 0.43, z - 0.22 + i * 0.115), (x + 1.0, 0.47, z - 0.13 + i * 0.115), p["oak"], 0.006, 1)
        for s in (-0.75, 0.75):
            box((x + s - 0.04, 0, z - 0.2), (x + s + 0.04, 0.43, z + 0.22), p["iron"], 0.01, 1)
        solid("wood", (x - 1.0, 0, z - 0.22), (x + 1.0, 0.47, z + 0.23), 0x6A4A32, True)
    # A row of hoops with a few bicycles, against the garden side.
    for i in range(6):
        z = -63.2 + i * 0.95
        tube([(37.4, 0, z), (37.4, 0.72, z), (37.5, 0.82, z), (38.1, 0.82, z), (38.2, 0.72, z), (38.2, 0, z)], 0.024, p["steel"], 8)
        solid("metal", (37.38, 0, z - 0.03), (38.22, 0.84, z + 0.03), 0x42484A, True)
        if i in (0, 1, 3, 4):
            solid("metal", (36.9, 0, z + 0.09), (38.62, 0.92, z + 0.15), 0x42484A, True)
            bicycle(p, 37.75, z + 0.12, p[("navy", "red", "iron", "green")[i % 4]])
    for x, z in ((40.4, -62.8), (48.6, -58.0), (40.4, -52.8)):
        lathe([(0.0, 0.0), (0.13, 0.0), (0.11, 0.5), (0.06, 0.6), (0.045, 3.7), (0.0, 3.7)], (x, 0, z), (0, 1, 0), p["green"], 14)
        lathe([(0.0, 4.02), (0.24, 4.02), (0.25, 4.06), (0.06, 4.24), (0.0, 4.32)], (x, 0, z), (0, 1, 0), p["green"], 14)
        glow("sphere", (x, 3.87, z), (0.3, 0.36, 0.3), (1.0, 0.86, 0.62), 1.6)
        solid("metal", (x - 0.08, 0, z - 0.08), (x + 0.08, 4.2, z + 0.08), 0x42484A, True)
    # A way-finding post and a bin.
    x, z = 48.9, -59.7
    rod((x, 0, z), (x, 2.9, z), 0.045, p["steel"], 10)
    for y, text in ((2.6, "TRAINS"), (2.28, "CITY")):
        box((x - 0.03, y - 0.13, z), (x + 0.03, y + 0.13, z + 1.05), p["blue"], 0.01, 1)
        kit.lettering(text, 0.16, lambda u, v, d, y=y: (x - 0.03 - d, y + v, z + 0.52 + u), p["white"], depth=0.004)
    lathe([(0.0, 0.0), (0.2, 0.0), (0.24, 0.85), (0.2, 0.92), (0.0, 0.92)], (41.6, 0, -64.1), (0, 1, 0), p["iron"], 18)
    solid("metal", (41.4, 0, -64.3), (41.8, 0.92, -63.9), 0x42484A, True)


def bicycle(p, x, z, paint):
    r, y = 0.34, 0.35
    for c in (-0.52, 0.52):
        tube([(x + c + r * math.cos(t), y + r * math.sin(t), z) for t in [math.tau * i / 20 for i in range(20)]], 0.018, p["iron"], 6, True)
        for i in range(6):
            t = math.pi * i / 6
            rod((x + c - r * math.cos(t), y - r * math.sin(t), z), (x + c + r * math.cos(t), y + r * math.sin(t), z), 0.003, p["steel"], 4)
    joint = {"rear": (-0.52, 0.35), "seat": (-0.2, 0.82), "crank": (-0.07, 0.3), "head": (0.36, 0.84), "front": (0.52, 0.35), "low": (0.4, 0.68)}
    at = lambda k: (x + joint[k][0], joint[k][1], z)
    for a, b in (("rear", "seat"), ("rear", "crank"), ("crank", "seat"), ("crank", "low"), ("seat", "head"), ("head", "front")):
        rod(at(a), at(b), 0.017, paint, 8)
    box((x - 0.36, 0.9, z - 0.07), (x - 0.1, 0.96, z + 0.07), p["iron"], 0.02, 2)
    rod(at("seat"), (x - 0.23, 0.92, z), 0.014, p["steel"], 6)
    rod(at("head"), (x + 0.33, 1.0, z), 0.014, p["steel"], 6)
    tube([(x + 0.2, 0.98, z - 0.27), (x + 0.33, 1.0, z - 0.1), (x + 0.33, 1.0, z + 0.1), (x + 0.2, 0.98, z + 0.27)], 0.014, p["iron"], 6)


# --- The firehouse yard ----------------------------------------------------
YARD_W, BAY_W, BAY_E, BAY_N, BAY_S, YARD_S = 41.585, 48.35, 50.88, 10.6, 28.6, 29.52


def turned(name, a, b, wide, y0, y1, color):
    """A bar on the ground between two (x, z) points."""
    dx, dz = b[0] - a[0], b[1] - a[1]
    yaw = math.atan2(-dz, dx)
    SOLIDS.append({"name": name, "pos": [round((a[0] + b[0]) / 2, 4), round((y0 + y1) / 2, 4), round((a[1] + b[1]) / 2, 4)],
                   "rot": [0.0, round(math.sin(yaw / 2), 7), 0.0, round(math.cos(yaw / 2), 7)],
                   "size": [round(math.hypot(dx, dz), 4), round(y1 - y0, 4), wide], "color": color})


def upward(obj):
    if sum(f.normal.y * f.area for f in obj.data.polygons) < 0:
        obj.data.flip_normals()


def tufts(name, spots, mat):
    """Grass blades as slim three-sided spikes: (x, y, z, height, spread, count)."""
    verts, faces = [], []
    for x, y, z, tall, spread, count in spots:
        for _ in range(count):
            t, r = rng.uniform(0, math.tau), spread * math.sqrt(rng.random())
            a, b, h, w = x + r * math.cos(t), z + r * math.sin(t), tall * rng.uniform(0.6, 1.15), rng.uniform(0.008, 0.014)
            n, q = len(verts), rng.uniform(0, math.tau)
            verts += [(a + w * math.cos(q + k * math.tau / 3), y, b + w * math.sin(q + k * math.tau / 3)) for k in range(3)]
            lean = tall * rng.uniform(0.1, 0.55)
            verts.append((a + lean * math.cos(t), y + h, b + lean * math.sin(t)))
            faces += [(n, n + 1, n + 3), (n + 1, n + 2, n + 3), (n + 2, n, n + 3)]
    if faces:
        add(name, verts, faces, mat, 60)


def stain(index, x, z, w, d, opacity, color=0x211E1A):
    """Dirt on top of the solid at `index`."""
    STAINS.append({"solid": index, "at": [round(x, 3), round(z, 3)], "size": [round(w, 3), round(d, 3)], "pattern": "grime", "color": color, "opacity": round(opacity, 2)})


def yard(p):
    """Pavement, worn cobbles and grass-paver parking bays beside the firehouse."""
    near = lambda x: 6.585 + (x - 41.5) * (4.27 - 6.585) / (49.47 - 41.5)
    far = lambda x: 9.1 - (x - 41.5) * 3.0 / 8.0
    n = 20
    for i in range(n):
        a, b = YARD_W + (49.5 - YARD_W) * i / n, YARD_W + (49.5 - YARD_W) * (i + 1) / n
        mid = (a + b) / 2
        solid("stone", (a, -0.3, near(mid)), (b, 0.01, far(mid)), PAVING)
        solid("ground", (a, -0.3, far(mid) - 0.1), (b, 0.0, BAY_N - 0.15), 0x999890)
    turned("stone", (41.46, near(41.46)), (49.5, near(49.5)), 0.17, -0.2, 0.018, CONCRETE)
    turned("stone", (41.5, far(41.5)), (49.52, far(49.52)), 0.2, -0.2, 0.016, CONCRETE)
    # A sloped entrance kerb lets cars over the pavement.
    x0, x1 = 43.2, 48.2
    add("entrance kerb", [(x0 - 0.35, -0.092, near(x0) - 0.09), (x1 + 0.35, -0.092, near(x1) - 0.09), (x1 + 0.3, -0.092, near(x1) - 0.47), (x0 - 0.45, -0.092, near(x0) - 0.47),
                          (x0, 0.016, near(x0) - 0.06), (x1, 0.016, near(x1) - 0.06)],
        [(4, 5, 2, 3), (4, 3, 0), (5, 1, 2), (0, 1, 5, 4), (0, 3, 2, 1)], p["kerb"], 10)
    here = len(SOLIDS)
    solid("ground", (YARD_W, -0.6, BAY_N - 0.15), (BAY_W - 0.15, 0.0, YARD_S), 0x999890)
    solid("ground", (BAY_W - 0.15, -0.6, BAY_S + 0.15), (49.52, 0.0, YARD_S), 0x999890)
    # An old trench, closed with asphalt.
    solid("asphalt", (43.3, -0.05, 13.4), (44.05, 0.008, 21.2), 0x2B2D2A)
    solid("asphalt", (41.62, -0.05, 20.45), (43.3, 0.008, 21.2), 0x2B2D2A)
    # The bays: a flush concrete frame round grass pavers.
    solid("stone", (BAY_W - 0.15, -0.3, BAY_N - 0.15), (BAY_W, 0.012, BAY_S + 0.15), CONCRETE)
    for z in (BAY_N - 0.15, BAY_S):
        solid("stone", (BAY_W, -0.3, z), (FOOT_W - 0.1, 0.012, z + 0.15), CONCRETE)
    solid("concrete", (BAY_W, -0.5, BAY_N), (FOOT_W - 0.1, 0.0, BAY_S), CONCRETE, True)
    third = (BAY_S - BAY_N) / 3
    upward(add("soil", [(BAY_W, -0.022, BAY_N), (FOOT_W, -0.022, BAY_N), (FOOT_W, -0.022, BAY_S), (BAY_W, -0.022, BAY_S)], [(0, 1, 2, 3)], p["soil"]))
    for k in (1, 2):
        box((BAY_W, -0.04, BAY_N + third * k - 0.07), (BAY_E, 0.01, BAY_N + third * k + 0.07), p["paint"], 0.004, 1)
    across, along = 20, 56
    q, d = (BAY_E - BAY_W) / across, (BAY_S - BAY_N) / along
    oil = [(BAY_W + 1.3, BAY_N + third * (k + 0.5) + rng.uniform(-1.6, 1.6), rng.uniform(0.25, 0.5)) for k in range(3)]
    sets = {key: ([], []) for key in ("paver1", "paver2", "paver3", "stain")}
    lush, dry = [], []
    clamp = lambda v, a, b: min(max(v, a), b)
    for j in range(across + 1):
        for i in range(along + 1):
            x, z = BAY_W + j * q, BAY_N + (i + (0.5 if j % 2 else 0)) * d
            if z > BAY_S + 1e-6:
                continue
            rim = [(x - q, z), (x, z - d / 2), (x + q, z), (x, z + d / 2)]
            whole = all(BAY_W - 1e-6 <= a <= BAY_E + 1e-6 and BAY_N - 1e-6 <= b <= BAY_S + 1e-6 for a, b in rim)
            stained = any(math.hypot(x - a, (z - b) * 0.8) < r * rng.uniform(0.75, 1.1) for a, b, r in oil)
            key = "stain" if stained else ("paver1", "paver2", "paver3")[(j // 5 * 7 + i // 3 * 3 + (j // 5) * (i // 3)) % 3]
            verts, faces = sets[key]
            m = len(verts)
            lift = -0.002 if (j // 5 + i // 3) % 2 else 0.0
            if not whole:
                pts = []
                for a, b in rim:
                    c = (clamp(a, BAY_W, BAY_E), clamp(b, BAY_N, BAY_S))
                    if c not in pts:
                        pts.append(c)
                if len(pts) > 2:
                    verts += [(a, lift, b) for a, b in pts]
                    faces.append(tuple(range(m, m + len(pts))))
                continue
            hole = [(x + (a - x) * 0.6, z + (b - z) * 0.6) for a, b in rim]
            verts += [(a, lift, b) for a, b in rim] + [(a, lift, b) for a, b in hole] + [(a, lift - 0.0002, b) for a, b in hole] + [(x + (a - x) * 0.9, -0.045, z + (b - z) * 0.9) for a, b in hole]
            for k in range(4):
                e = (k + 1) % 4
                faces += [(m + k, m + e, m + 4 + e, m + 4 + k), (m + 8 + k, m + 8 + e, m + 12 + e, m + 12 + k)]
            # Tyres keep the grass down in two tracks; oil kills it.
            worn = min(abs(x - BAY_W - 0.5), abs(x - BAY_W - 2.0)) < 0.2
            if stained or (worn and rng.random() < 0.4):
                continue
            tall = rng.uniform(0.045, 0.065) if worn else rng.uniform(0.07, 0.12)
            (dry if worn or rng.random() < 0.18 else lush).append((x, -0.024, z, tall, 0.066, 7 if worn else 13))
    for key, (verts, faces) in sets.items():
        out = add("grass pavers", verts, faces, p[key], 20)
        for f in out.data.polygons:  # tops look up, the sides of a hole look into it
            c = f.center
            j = round((c.x - BAY_W) / q)
            i = round((c.z - BAY_N) / d - (0.5 if j % 2 else 0))
            want = Vector((0, 1, 0)) if abs(f.normal.y) > 0.7 else Vector((BAY_W + j * q - c.x, 0, BAY_N + (i + (0.5 if j % 2 else 0)) * d - c.z))
            if f.normal.dot(want) < 0:
                f.flip()
    # Weeds where nobody walks: along the walls and between a few stones.
    for _ in range(70):
        lush.append((YARD_W + rng.uniform(-0.05, 0.12), -0.005, rng.uniform(10.5, 29.8), rng.uniform(0.05, 0.16), 0.05, rng.randint(4, 9)))
    for _ in range(60):
        lush.append((rng.uniform(41.7, 50.8), -0.005, 30.98 - rng.uniform(0.0, 0.1), rng.uniform(0.05, 0.18), 0.06, rng.randint(4, 9)))
    for _ in range(45):
        dry.append((rng.uniform(41.8, 48.0), -0.005, rng.uniform(10.5, 29.5), rng.uniform(0.02, 0.05), 0.04, rng.randint(3, 6)))
    tufts("paver grass", lush, p["blade"])
    tufts("dry grass", dry, p["dry"])
    # A drain, and the parking sign on the berm wall.
    x, z = 46.4, 23.0
    box((x - 0.27, -0.03, z - 0.27), (x + 0.27, 0.004, z + 0.27), p["iron"], 0.004, 1)
    for i in range(7):
        box((x - 0.21, 0.0, z - 0.2 + i * 0.063), (x + 0.21, 0.012, z - 0.175 + i * 0.063), p["rust"], 0.002, 1)
    x, z = 50.72, BAY_N - 0.35
    rod((x, 0, z), (x, 2.75, z), 0.032, p["steel"], 12)
    box((x - 0.26, 2.15, z - 0.05), (x + 0.26, 2.67, z - 0.032), p["blue"], 0.006, 1)
    kit.lettering("P", 0.42, lambda u, v, d: (x - u, 2.41 + v, z - 0.05 - d), p["white"], bold=0.01, depth=0.004)
    solid("metal", (x - 0.08, 0, z - 0.08), (x + 0.08, 2.75, z + 0.08), 0x42484A, True)
    # Wear: tyre marks through the yard, oil, damp corners and dirt.
    for x in (45.1, 46.65):
        for z in (13.2, 17.4, 21.8, 26.0):
            stain(here, x + rng.uniform(-0.12, 0.12), z, rng.uniform(0.4, 0.6), rng.uniform(4.8, 5.4), rng.uniform(0.75, 0.9))
    for _ in range(16):
        w = rng.uniform(0.9, 2.6)
        stain(here, rng.uniform(42.6, 47.3), rng.uniform(11.5, 28.5), w, w * rng.uniform(0.6, 1.1), rng.uniform(0.45, 0.7))
    for x, z, w in ((47.6, 14.2, 0.9), (47.4, 19.8, 0.6), (45.9, 26.2, 1.1), (46.4, 23.0, 1.5), (42.9, 17.0, 0.7)):
        stain(here, x, z, w, w * 0.8, 0.9)
        stain(here, x + 0.1, z - 0.06, w * 0.5, w * 0.42, 0.95)
    for z in (12.5, 16.5, 20.5, 24.5, 28.0):
        stain(here, YARD_W + 0.28, z, 0.7, 4.4, rng.uniform(0.75, 0.9), 0x3A4522)
    for x in (43.0, 46.0):
        stain(here, x, YARD_S - 0.6, 3.6, 1.1, 0.85, 0x3A4522)


def square(p):
    """East Road in cobbles, and one brick floor from the garden to the station."""
    end, west, bend = -45.0, 28.95, 32.5  # the road's end; the square's west edge and its cut corner
    here = len(SOLIDS)
    solid("ground", (40.5, -0.6, end), (49.5, -0.093, -6.0), 0x999890)
    solid("stone", (40.58, -0.4, -6.15), (49.42, -0.084, -5.9), CONCRETE)
    solid("brick", (bend, -0.4, FRONT), (49.5, 0.01, end), 0x986451)
    solid("brick", (49.5, -0.4, FRONT), (50.2, 0.01, STAIR_S), 0x986451)
    line = lambda x: end - 4.2 + 4.2 * (x - west) / (bend - west)
    n = 24
    for i in range(n):
        a, b = west + (bend - west) * i / n, west + (bend - west) * (i + 1) / n
        solid("brick", (a, -0.4, FRONT), (b, 0.01, line((a + b) / 2)), 0x986451)
    turned("stone", (west, line(west)), (bend, end), 0.24, -0.3, 0.016, CONCRETE)
    solid("stone", (west - 0.12, -0.3, FRONT), (west + 0.06, 0.014, line(west)), CONCRETE)
    solid("stone", (bend, -0.3, end - 0.08), (40.42, 0.014, end + 0.1), CONCRETE)
    solid("stone", (49.42, -0.3, STAIR_S), (49.58, 0.014, end), CONCRETE)
    for x in (42.0, 43.5, 46.5, 48.0):  # wheel tracks
        for k in range(8):
            stain(here, x + rng.uniform(-0.1, 0.1), -42.2 + k * 4.8, rng.uniform(0.4, 0.6), rng.uniform(4.8, 5.3), rng.uniform(0.6, 0.8))
    for _ in range(26):
        w = rng.uniform(0.8, 2.6)
        stain(here, rng.uniform(42.0, 48.0), rng.uniform(-43.2, -7.8), w, w * rng.uniform(0.6, 1.1), rng.uniform(0.4, 0.65))
    for x in (40.85, 49.15):  # damp gutters
        for k in range(8):
            stain(here, x, -42.4 + k * 4.8, 0.5, 4.6, rng.uniform(0.7, 0.9), 0x343A22)


# --- The glass shop --------------------------------------------------------
def shop(p):
    """A lit glass pavilion that closes the view through the tunnel."""
    x0, x1, z0, z1, high = 80.0, 97.0, -12.0, 13.0, 7.2
    mid = (z0 + z1) / 2
    box((77.8, 0.05, z0 - 3), (x1 + 1, 0.14, z1 + 3), p["concrete"], 0.02, 1)
    box((x0, 0.14, z0), (x1, 0.17, z1), p["oak"], 0)
    # Stone flanks, a plaster back wall and a thin floating roof.
    for s, z in ((-1, z0), (1, z1)):
        for i in range(10):
            a, b = x0 + 0.6 + (x1 - x0 - 0.6) * i / 10, x0 + 0.6 + (x1 - x0 - 0.6) * (i + 1) / 10
            for k in range(5):
                box((a + 0.008, 0.14 + high * k / 5 + 0.008, min(z, z + s * 0.5)), (b - 0.008, 0.14 + high * (k + 1) / 5 - 0.008, max(z, z + s * 0.5)), p["stone"], 0.006, 1)
        box((x0 + 0.65, 0.14, min(z + s * 0.05, z + s * 0.45)), (x1, 0.1 + high, max(z + s * 0.05, z + s * 0.45)), p["shade"], 0)
    box((x1 - 0.4, 0.14, z0), (x1, 0.14 + high, z1), p["plaster"], 0)
    box((x0 - 2.3, high + 0.14, z0 - 1.2), (x1 + 0.5, high + 0.42, z1 + 1.2), p["shade"], 0.05, 2)
    box((x0 - 2.34, high + 0.08, z0 - 1.2), (x0 - 2.28, high + 0.62, z1 + 1.2), p["black"], 0.01, 1)
    box((x0 - 2.25, high + 0.42, z0 - 1.15), (x1 + 0.45, high + 0.5, z1 + 1.15), p["steel"], 0.01, 1)
    # Tall sheets of glass with slim fins, and a pair of doors.
    n = 10
    for i in range(n):
        a, b = z0 + (z1 - z0) * i / n, z0 + (z1 - z0) * (i + 1) / n
        if abs((a + b) / 2 - mid) > 1.5:
            box((x0, 0.2, a + 0.015), (x0 + 0.03, high + 0.12, b - 0.015), p["clear"], 0)
        else:
            box((x0, 2.75, a + 0.015), (x0 + 0.03, high + 0.12, b - 0.015), p["clear"], 0)
            box((x0 - 0.02, 0.2, a + 0.03), (x0 + 0.02, 2.65, b - 0.03), p["clear"], 0)
            c = b - 0.16 if (a + b) / 2 < mid else a + 0.16
            rod((x0 - 0.09, 0.9, c), (x0 - 0.09, 1.9, c), 0.022, p["steel"], 8)
        if i:
            box((x0 + 0.03, 0.17, a - 0.012), (x0 + 0.38, high + 0.14, a + 0.012), p["steel"], 0)
    box((x0 - 0.03, 2.65, mid - 2.5), (x0 + 0.06, 2.75, mid + 2.5), p["steel"], 0.004, 1)
    for y0, y1 in ((0.14, 0.2), (high + 0.08, high + 0.14)):
        box((x0 - 0.03, y0, z0), (x0 + 0.06, y1, z1), p["steel"], 0)
    # A luminous ceiling in long panels.
    for i in range(5):
        z = z0 + (z1 - z0) * (i + 0.5) / 5
        glow("box", ((x0 + x1) / 2, high + 0.08, z), (x1 - x0 - 2.0, 0.05, 2.6), (1.0, 0.95, 0.87), 1.5)
    for x, z in ((84.0, mid - 6.5), (84.0, mid + 6.5), (92.0, mid - 6.0), (92.0, mid + 6.0)):
        light((x, 4.6, z), (1.0, 0.86, 0.68), 2000000, 15.0, 0.6)
    # Lit picture walls, oak tables with screens, and shelves of folded clothes.
    for i, (rgb, color) in enumerate((((0.05, 0.25, 0.9), 0x2A63E0), ((0.9, 0.16, 0.06), 0xE0502A), ((0.05, 0.5, 0.26), 0x2AA066), ((0.95, 0.5, 0.06), 0xF0A82A))):
        z = z0 + 3.4 + i * 6.05
        box((x1 - 0.5, 2.3, z - 2.3), (x1 - 0.38, 5.4, z + 2.3), p["black"], 0.01, 1)
        glow("box", (x1 - 0.51, 3.85, z), (0.02, 2.9, 4.4), rgb, 0.8, color=color)
        glow("sphere", (x1 - 0.54, 3.85, z), (0.06, 1.7, 1.7), (1.0, 0.93, 0.82), 1.3)
    for x in (83.6, 87.4, 91.2):
        for z in (mid - 8.2, mid - 3.9, mid + 3.9, mid + 8.2):
            box((x - 0.75, 1.0, z - 1.6), (x + 0.75, 1.09, z + 1.6), p["oak"], 0.012, 1)
            for a in (-0.62, 0.62):
                box((x + a - 0.05, 0.17, z - 1.5), (x + a + 0.05, 1.0, z - 1.38), p["oak"], 0)
                box((x + a - 0.05, 0.17, z + 1.38), (x + a + 0.05, 1.0, z + 1.5), p["oak"], 0)
            for k in range(4):
                q = z - 1.2 + k * 0.8
                if abs(z - mid) > 5:
                    for h in range(4):
                        box((x - 0.4, 1.09 + h * 0.055, q - 0.22), (x + 0.1, 1.14 + h * 0.055, q + 0.22), p[f"cloth{(k + h) % 3 + 1}"], 0.015, 1)
                else:
                    beam((x - 0.1, 1.1, q), (x + 0.1, 1.42, q), 0.5, 0.02, p["black"], bevel=0.004)
                    box((x + 0.05, 1.09, q - 0.08), (x + 0.2, 1.11, q + 0.08), p["steel"], 0)
    for s, z in ((-1, z0 + 0.35), (1, z1 - 0.35)):
        for k in range(5):
            y = 0.7 + k * 0.75
            box((x0 + 2.0, y, min(z, z - s * 0.4)), (x1 - 1.5, y + 0.05, max(z, z - s * 0.4)), p["oak"], 0.004, 1)
            for i in range(22):
                x = x0 + 2.4 + i * 0.6
                box((x - 0.2, y + 0.05, min(z, z - s * 0.32)), (x + 0.2, y + 0.05 + rng.uniform(0.12, 0.34), max(z, z - s * 0.32)), p[f"cloth{rng.randint(1, 3)}"], 0.015, 1)
    # An indoor avenue of small trees in white tubs.
    for x in (85.5, 89.3, 93.0):
        lathe([(0.0, 0.17), (0.42, 0.17), (0.5, 0.75), (0.44, 0.75), (0.42, 0.68), (0.0, 0.68)], (x, 0, mid), (0, 1, 0), p["white"], 24)
        tube([(x, 0.6, mid), (x + 0.04, 1.5, mid + 0.03), (x - 0.03, 2.6, mid)], 0.05, p["bark"], 8)
        for i in range(420):
            t, u, r = rng.uniform(0, math.tau), rng.uniform(-1, 1), rng.uniform(0.5, 1.0)
            c = Vector((x + math.cos(t) * math.sqrt(1 - u * u) * r * 0.95, 3.2 + u * r * 0.85, mid + math.sin(t) * math.sqrt(1 - u * u) * r * 0.95))
            a = Vector((rng.uniform(-1, 1), rng.uniform(-0.4, 0.4), rng.uniform(-1, 1))).normalized()
            b = a.cross(Vector((rng.uniform(-1, 1), rng.uniform(-1, 1), rng.uniform(-1, 1)))).normalized()
            lift = a.cross(b) * 0.02
            add("leaf", [c - a * 0.11, c + b * 0.05 + lift, c + a * 0.11, c - b * 0.05 + lift, c - lift], [(0, 1, 2, 3), (0, 4, 1), (1, 4, 2), (2, 4, 3), (3, 4, 0)], p["leaf"], 60)
    # The name over the doors: a lit sun and letters.
    front = lambda u, v, d: (x0 - 2.34 - d, high + 0.35 + v, mid + u)
    glow("sphere", (x0 - 0.25, 5.3, mid), (0.12, 1.5, 1.5), (1.0, 0.95, 0.84), 2.2)
    ball((x0 - 0.12, 5.3, mid), 0.86, p["steel"], (0.08, 1, 1), 40)
    kit.lettering("NOON & CO", 0.4, front, p["plaster"], bold=0.006, spacing=1.25, depth=0.02, back=0.0)
    # A warm wash along the foot of the picture wall and the shelves.
    glow("box", (x1 - 0.45, 1.9, mid), (0.05, 0.05, z1 - z0 - 1.0), (1.0, 0.72, 0.42), 2.5)
    for s, z in ((-1, z0), (1, z1)):
        for k in range(1, 5):
            glow("box", ((x0 + x1) / 2 + 0.2, 0.68 + k * 0.75, z - s * 0.72), (x1 - x0 - 3.6, 0.02, 0.03), (1.0, 0.74, 0.45), 2.0)
    for s in (-1, 1):  # street trees' round planters and bollards
        for k in range(4):
            lathe([(0.0, 0.05), (0.09, 0.05), (0.09, 0.85), (0.06, 0.92), (0.0, 0.92)], (78.2, 0, mid + s * (4 + k * 2.4)), (0, 1, 0), p["steel"], 14)
    for name, lo, hi in (("glass", (x0, 0.14, z0), (x0 + 0.05, high, z1)), ("stone", (x0 + 0.6, 0, z0 - 0.5), (x1, high, z0)),
                         ("stone", (x0 + 0.6, 0, z1), (x1, high, z1 + 0.5)), ("stone", (x1 - 0.4, 0, z0), (x1, high, z1)),
                         ("stone", (x0 - 2.3, high + 0.14, z0 - 1.2), (x1 + 0.5, high + 0.5, z1 + 1.2))):
        solid(name, lo, hi, 0x27323A if name == "glass" else STONE, True)


MODELS = {
    "railway": ("embassy-railway", lambda p: (bank(), tunnel(p), line(p), yard(p), square(p))),
    "train": ("embassy-train", train),
    "station": ("embassy-station", lambda p: (station(p), stairs(p), platform(p), plaza(p))),
    "shop": ("embassy-glass-store", shop),
}


def main():
    only = sys.argv[sys.argv.index("--only") + 1:] if "--only" in sys.argv else list(MODELS)
    for key, (name, make) in MODELS.items():
        rng.seed(name)
        school.rng.seed(name)
        kit.reset()
        make(paints())
        if key in only:
            kit.export(Path(f"assets/{name}.glb"), name)
    if "--parts" in sys.argv:
        parts = {"solids": SOLIDS, "player_walls": WALLS, "decorations": GLOW, "lights": LIGHTS, "plants": PLANTS, "scenery": TREES, "stains": STAINS}
        Path(sys.argv[sys.argv.index("--parts") + 1]).write_text(json.dumps(parts))
        print({k: len(v) for k, v in parts.items()})


if __name__ == "__main__":
    main()
