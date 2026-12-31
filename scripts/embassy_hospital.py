"""The hospital across the street from the Embassy's railway tunnel.

make-embassy-railway.py builds it with `make(env, p)`, where `env` is that
script's own namespace: its paints and its lists of lamps, plants and
collision boxes. The front looks west, down the tunnel; players see it and the
north side, so those carry the detail. The east and south sides are plain.
"""

import math
import random
from types import SimpleNamespace

AXIS = 0.5  # the tunnel's centre line, and the entrance's
LOT = (78.0, 142.0, -44.5, 45.5)  # x0, x1, z0, z1: the whole block
GROUND = 0.14
# The slate building on columns: its upper floors stand out over the glass.
SLATE = (86.0, 108.0, -40.0, 24.0)
SOFFIT, PARAPET = 4.6, 13.4
GLASS_W, GLASS_N = 91.0, -35.5
# The pavilion behind white louvres.
LOUVRES = (84.5, 106.0, 28.5, 42.0)
# Two concrete slabs, set off from each other with a dark joint between.
STOREY = 3.4
SOUTH_SLAB, NORTH_SLAB = (111.0, 125.0, -5.0, 38.0, 10), (121.0, 135.0, -31.0, -9.5, 9)
RIBBED = (108.0, 140.0, -43.0, -31.0, 11.4)  # the silver wing on the north side


class Lot:
    """Boxes and panes gathered into one mesh for each finish."""

    def __init__(self, bpy):
        self.bpy, self.parts = bpy, {}

    def faces(self, mat, verts, faces):
        v, f = self.parts.setdefault(mat, ([], []))
        n = len(v)
        v += verts
        f += [tuple(n + i for i in face) for face in faces]

    def box(self, lo, hi, mat, skip=()):
        x0, y0, z0 = (min(a, b) for a, b in zip(lo, hi))
        x1, y1, z1 = (max(a, b) for a, b in zip(lo, hi))
        sides = {"-y": (0, 1, 2, 3), "+y": (4, 7, 6, 5), "-z": (0, 4, 5, 1), "+z": (3, 2, 6, 7), "-x": (0, 3, 7, 4), "+x": (1, 5, 6, 2)}
        self.faces(mat, [(x0, y0, z0), (x1, y0, z0), (x1, y0, z1), (x0, y0, z1), (x0, y1, z0), (x1, y1, z0), (x1, y1, z1), (x0, y1, z1)],
                   [f for k, f in sides.items() if k not in skip])

    def flush(self):
        for mat, (verts, faces) in self.parts.items():
            mesh = self.bpy.data.meshes.new("lot")
            mesh.from_pydata(verts, [], faces)
            mesh.materials.append(mat)
            obj = self.bpy.data.objects.new("lot", mesh)
            self.bpy.context.collection.objects.link(obj)
            obj["smooth"] = 20


class Wall:
    """A flat side of a building: `u` runs along it and `d` stands out of it."""

    def __init__(self, lot, axis, plane, out):
        self.lot, self.axis, self.plane, self.out = lot, axis, plane, out
        self.back = {("x", -1): "+x", ("x", 1): "-x", ("z", -1): "+z", ("z", 1): "-z"}[axis, out]

    def at(self, u, y, d):
        off = self.plane + self.out * d
        return (off, y, u) if self.axis == "x" else (u, y, off)

    def box(self, u0, u1, y0, y1, d0, d1, mat):
        self.lot.box(self.at(u0, y0, d0), self.at(u1, y1, d1), mat, (self.back,))

    def pane(self, u0, u1, y0, y1, d, mat):
        """One flat sheet facing out."""
        q = [self.at(u0, y0, d), self.at(u1, y0, d), self.at(u1, y1, d), self.at(u0, y1, d)]
        turned = (self.axis == "z") == (self.out > 0)
        self.lot.faces(mat, q, [(0, 1, 2, 3) if turned else (3, 2, 1, 0)])


def make(env, p):
    e = SimpleNamespace(**env)
    import bpy

    rng = random.Random(1843)
    m = e.kit.material
    p.update(
        concrete3=[m(f"Hospital concrete {i}", c, 0.0, 0.9) for i, c in enumerate((0xB9A88E, 0xB3A288, 0xBFAE95))],
        reveal=m("Hospital concrete in the reveals", 0x9C8C74, 0.0, 0.92),
        tiles=[m(f"Slate cladding {i}", c, 0.05, 0.62) for i, c in enumerate((0x5D6570, 0x565E69, 0x646C77, 0x606873))],
        bed=m("Slate joints", 0x2E3338, 0.0, 0.85), panel=m("Pale window panels", 0xE3E5E2, 0.0, 0.5), bright=m("Hospital white", 0xF6F6F2, 0.0, 0.45),
        silver=[m(f"Ribbed cladding {i}", c, 0.35, 0.45) for i, c in enumerate((0xA3A9AD, 0x868D92))],
        night=m("Hospital glass", 0x1C272E, 0.1, 0.06), drape=m("Hospital curtains", 0xA9ADA8, 0.0, 0.4),
        lit=m("Rooms with a lamp on", 0x4F4A3C, 0.0, 0.3, glow=(0.07, 0.055, 0.032)),
        tube=m("Lamps in the rooms", 0xE8DDBE, 0.0, 0.4, glow=(0.5, 0.42, 0.28)),
        green2=m("Glass behind the louvres", 0x3E5A58, 0.1, 0.07), plant=m("Roof plant", 0x2C3947, 0.2, 0.6),
        cross=m("Red cross", 0xB3262B, 0.0, 0.5), beacon=m("Lit red cross", 0xB3262B, 0.0, 0.5, glow=(0.2, 0.012, 0.012)),
        letter=m("Lit sign white", 0xF1F0EC, 0.0, 0.5, glow=(0.24, 0.24, 0.23)), sky=m("Lit sign blue", 0x2E8FCB, 0.0, 0.4, glow=(0.015, 0.1, 0.2)),
        azure=m("Hospital blue", 0x2E8FCB, 0.0, 0.4),
        seat=m("Waiting room seats", 0x2F6F8F, 0.0, 0.7), gravel=m("Roof gravel", 0x8E8A80, 0.0, 0.95),
        frame=m("Dark window frames", 0x2A2F34, 0.3, 0.5),
    )
    lot = Lot(bpy)
    lettering(e, p)  # first, while the scene is still small
    grounds(e, p, lot, rng)
    lobby(e, p, lot, rng)
    slate(e, p, lot, rng)
    louvres(e, p, lot)
    tower(p, lot, rng)
    ribbed(e, p, lot)
    behind(p, lot)
    street(e)
    collide(e)
    lot.flush()


def emblem(e, p, at, r):
    """A small red cross on a white plate. `at` takes (u, v, d)."""
    e.box(*pair(at(-r, -r, 0.0), at(r, r, 0.06)), p["letter"], 0.02, 1)
    a, b = r * 0.62, r * 0.21
    e.box(*pair(at(-a, -b, 0.05), at(a, b, 0.085)), p["beacon"], 0.0)
    e.box(*pair(at(-b, -a, 0.05), at(b, a, 0.086)), p["beacon"], 0.0)


def pair(a, b):
    return tuple(min(q) for q in zip(a, b)), tuple(max(q) for q in zip(a, b))


def lettering(e, p):
    x0, x1, z0, z1 = SLATE
    west = lambda u0, v0, d0=0.0: lambda u, v, d: (x0 - d0 - d, v0 + v, u0 + u)  # noqa: E731
    north = lambda u0, v0, d0=0.0: lambda u, v, d: (u0 - u, v0 + v, z0 - d0 - d)  # noqa: E731
    text = e.kit.lettering
    # Letters that stand on the parapet, on both sides that show.
    for face, a, b in ((west, -17.6, -7.6), (north, 102.2, 92.4)):
        text("embassy", 2.1, face(a, PARAPET + 1.15, -0.35), p["letter"], bold=0.03, depth=0.12, back=-0.1)
        text("hospital", 2.1, face(b, PARAPET + 1.15, -0.35), p["sky"], bold=0.03, depth=0.12, back=-0.1)
        for u in range(-13, 14, 2):
            c = (a + b) / 2 + u * 0.72
            e.rod(face(c, PARAPET, -0.36)(0, 0, 0), face(c, PARAPET + 0.6, -0.36)(0, 0, 0), 0.025, p["steel"], 6)
        e.rod(face(a, PARAPET + 0.45, -0.36)(-5 if face is west else -4.8, 0, 0), face(b, PARAPET + 0.45, -0.36)(4.8, 0, 0), 0.03, p["steel"], 6)
    # The name and the cross over the doors, in sight through the tunnel.
    text("HOSPITAL", 0.72, west(AXIS + 0.62, 5.25, 0.03), p["letter"], bold=0.012, spacing=1.12, depth=0.06, back=0.0)
    emblem(e, p, west(AXIS - 2.75, 5.25, 0.02), 0.52)
    text("EMERGENCY", 0.62, lambda u, v, d: (114.0 - u, 4.02 + v, RIBBED[2] - 3.04 - d), p["letter"], bold=0.012, spacing=1.08, depth=0.03)
    text("RECEPTION", 0.42, lambda u, v, d: (104.3 - d, 3.35 + v, AXIS + u), p["azure"], bold=0.01, spacing=1.1, depth=0.04, back=0.0)
    # High on the tower: one plate towards the map, one towards the station.
    a0, _, az0, _, floors = SOUTH_SLAB
    top = GROUND + floors * STOREY
    emblem(e, p, lambda u, v, d: (a0 - 0.12 - d, top - 1.3 + v, az0 + 2.0 + u), 1.35)
    _, b1, bz0, _, floors = NORTH_SLAB
    top = GROUND + floors * STOREY
    emblem(e, p, lambda u, v, d: (b1 - 2.6 - u, top - 1.3 + v, bz0 - 0.12 - d), 1.35)


def grounds(e, p, lot, rng):
    x0, x1, z0, z1 = LOT
    front = 91.5
    e.solid("platform", (x0, -0.3, z0), (front, GROUND - 0.02, z1), e.PAVING)
    e.solid("stone", (x0 - 0.16, -0.4, z0 - 0.16), (x0, GROUND, z1 + 0.16), e.CONCRETE)
    lot.box((front, -0.1, z0), (x1, GROUND - 0.02, z1), p["concrete"])
    for s, z in ((-1, z0), (1, z1)):
        lot.box((x0, -0.1, z), (x1, GROUND, z + s * 0.16), p["concrete"])
    # Tapered bollards keep cars off the forecourt.
    for i in range(20):
        z = -30.0 + i * 3.2
        if abs(z - AXIS) > 1.4:
            a, b, y = 0.24, 0.14, 0.95
            v = [(79.3 + sx * r, h, z + sz * r) for h, r in ((GROUND - 0.02, a), (y, b)) for sx, sz in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
            lot.faces(p["shade"], v, [(4, 7, 6, 5), (0, 4, 5, 1), (1, 5, 6, 2), (2, 6, 7, 3), (3, 7, 4, 0)])
    # Beds with shrubs and a tree each, edged with a bench of slats.
    for z in (-33.0, -17.0, 18.0, 34.0):
        lot.box((80.9, 0.1, z - 3.2), (83.5, 0.5, z + 3.2), p["concrete"])
        lot.box((81.1, 0.5, z - 3.0), (83.3, 0.52, z + 3.0), p["bark"])
        for i in range(10):
            e.PLANTS.append({"name": "privet", "pos": [round(81.65 + (i % 2) * 1.1, 3), 0.46, round(z - 2.5 + (i // 2) * 1.25, 3)], "scale": round(rng.uniform(0.55, 0.72), 3), "yaw": rng.uniform(0, math.tau)})
        yaw = rng.uniform(0, math.tau)
        e.TREES.append({"name": "linden", "pos": [82.2, 0.3, z], "rot": [0.0, round(math.sin(yaw / 2), 6), 0.0, round(math.cos(yaw / 2), 6)], "scale": [round(rng.uniform(0.85, 1.0), 3)] * 3})
        for i in range(4):
            lot.box((80.36 + i * 0.13, 0.52, z - 2.4), (80.46 + i * 0.13, 0.57, z + 2.4), p["oak"])
        for q in (-2.1, 0.0, 2.1):
            lot.box((80.4, 0.1, z + q - 0.04), (80.85, 0.52, z + q + 0.04), p["iron"])
    for z in (-24.5, -8.5, 9.5, 26.0):  # lamp posts
        e.lathe([(0.0, 0.0), (0.09, 0.0), (0.07, 5.2), (0.0, 5.2)], (80.2, GROUND - 0.02, z), (0, 1, 0), p["frame"], 12)
        lot.box((80.1, 5.2, z - 0.09), (81.3, 5.3, z + 0.09), p["frame"])
        e.glow("box", (80.95, 5.19, z), (0.6, 0.03, 0.14), (1.0, 0.94, 0.82), 2.0)
    # A low hedge bed along the north side, clear of the ambulance drive.
    lot.box((87.0, 0.1, -43.9), (106.0, 0.42, -42.3), p["concrete"])
    for i in range(15):
        e.PLANTS.append({"name": "privet", "pos": [round(87.8 + i * 1.25, 3), 0.38, -43.1], "scale": round(rng.uniform(0.6, 0.78), 3), "yaw": rng.uniform(0, math.tau)})


def lobby(e, p, lot, rng):
    x0, x1, z0, z1 = GLASS_W, SLATE[1], GLASS_N, SLATE[3]
    top = SOFFIT
    lot.box((x0, GROUND - 0.02, z0), (x1, GROUND, z1), p["floor"])
    lot.box((104.5, GROUND, z0 + 0.06), (x1 - 0.05, top, z1), p["plaster"])
    lot.box((x0 + 0.06, GROUND, z1 - 0.3), (x1 - 0.05, top, z1), p["plaster"])
    lot.box((SLATE[0], top - 0.05, SLATE[2]), (x1, top + 0.02, z1), p["plaster"])
    # Tall sheets of glass between slim fins, in from both open sides.
    west, north = Wall(lot, "x", x0, -1), Wall(lot, "z", z0, -1)
    n = 38
    step = (z1 - z0) / n
    for i in range(n + 1):
        z = z0 + i * step
        west.box(z - 0.03, z + 0.03, GROUND, top, -0.14, 0.05, p["frame"])
        if i < n and abs(z + step / 2 - AXIS) > 2.3:
            west.pane(z + 0.03, z + step - 0.03, GROUND, top, 0.0, p["clear"])
            west.box(z, z + step, 0.95, 1.01, -0.03, 0.03, p["frame"])
    west.box(z0, z1, GROUND, 0.24, -0.1, 0.06, p["frame"])
    west.box(z0, z1, 3.1, 3.18, -0.08, 0.04, p["frame"])
    for i in range(10):
        x = x0 + i * 1.5
        north.box(x - 0.03, x + 0.03, GROUND, top, -0.14, 0.05, p["frame"])
        north.pane(x + 0.03, x + 1.47, GROUND, top, 0.0, p["clear"])
    north.box(x0, 106.0, 3.1, 3.18, -0.08, 0.04, p["frame"])
    # A glazed porch with sliding doors.
    a, b, front = AXIS - 2.3, AXIS + 2.3, x0 - 1.7
    lot.box((front - 0.35, 2.95, a - 0.15), (x0, 3.2, b + 0.15), p["plaster"])
    for z in (a, b):
        lot.box((front, GROUND, z - 0.04), (x0, 2.95, z + 0.04), p["clear"])
        for x in (front, x0):
            lot.box((x - 0.05, GROUND, z - 0.05), (x + 0.05, 2.95, z + 0.05), p["frame"])
    porch = Wall(lot, "x", front, -1)
    for u0, u1 in ((a, a + 1.1), (a + 1.15, AXIS - 0.02), (AXIS + 0.02, b - 1.15), (b - 1.1, b)):
        porch.pane(u0 + 0.05, u1 - 0.05, 0.2, 2.9, 0.0, p["clear"])
        for u in (u0, u1 - 0.05):
            porch.box(u, u + 0.05, GROUND, 2.95, -0.04, 0.02, p["steel"])
        porch.box(u0, u1, 1.05, 1.12, -0.02, 0.012, p["azure"])
    lot.box((front - 1.6, GROUND - 0.02, a + 0.4), (x0 + 1.5, GROUND + 0.012, b - 0.4), p["bed"])
    e.glow("box", (front + 0.7, 2.93, AXIS), (0.9, 0.03, 3.4), (1.0, 0.95, 0.86), 1.6)
    # The desk, before a wall of oak slats.
    lot.box((101.0, GROUND, AXIS - 3.6), (101.9, 1.22, AXIS + 3.6), p["plaster"])
    lot.box((100.85, 1.22, AXIS - 3.75), (102.0, 1.28, AXIS + 3.75), p["oak"])
    e.glow("box", (100.97, 0.24, AXIS), (0.03, 0.05, 7.0), (0.45, 0.8, 1.0), 1.8)
    for i in range(44):
        z = AXIS - 5.4 + i * 0.25
        lot.box((104.36, GROUND, z), (104.5, top - 0.05, z + 0.13), p["oak"])
    for z in (AXIS - 2.0, AXIS + 0.6, AXIS + 2.2):
        lot.box((101.5, 1.28, z - 0.3), (101.54, 1.7, z + 0.3), p["black"])
    for z in (-14.0, -11.2, -8.4):  # lifts
        lot.box((104.42, GROUND, z - 0.75), (104.5, 2.5, z + 0.75), p["steel"])
        lot.box((104.4, GROUND, z - 0.012), (104.43, 2.45, z + 0.012), p["frame"])
        e.glow("box", (104.44, 2.75, z), (0.05, 0.16, 0.5), (0.5, 0.8, 1.0), 1.2)
    lot.box((104.42, 0.9, 8.2), (104.5, 3.5, 21.0), p["azure"])
    for i in range(3):  # pictures on the blue wall
        z = 10.4 + i * 4.1
        lot.box((104.36, 1.4, z - 1.3), (104.44, 3.1, z + 1.3), p["white"])
        lot.box((104.33, 1.5, z - 1.2), (104.38, 3.0, z + 1.2), p[("leaf", "oak", "seat")[i]])
    for row in (94.4, 97.6):  # rows of seats on steel beams
        for z0_, z1_ in ((-27.0, -17.0), (8.5, 19.5)):
            lot.box((row - 0.04, 0.4, z0_), (row + 0.04, 0.46, z1_), p["steel"])
            z = z0_ + 0.35
            while z < z1_:
                lot.box((row - 0.26, 0.5, z - 0.26), (row + 0.24, 0.56, z + 0.26), p["seat"])
                lot.box((row + 0.2, 0.56, z - 0.26), (row + 0.27, 1.0, z + 0.26), p["seat"])
                z += 0.62
            for z in (z0_ + 0.6, (z0_ + z1_) / 2, z1_ - 0.6):
                lot.box((row - 0.22, GROUND, z - 0.03), (row + 0.22, 0.42, z + 0.03), p["steel"])
    for x in (95.6, 101.0):
        for z in (-31.0, -22.0, -6.0, 7.0, 15.0):
            e.rod((x, GROUND, z), (x, top, z), 0.24, p["white"], 20)
    # Round columns under the overhang, a grid of lamps in its soffit.
    for i in range(10):
        z = -38.6 + i * 6.8
        if abs(z - AXIS) > 2.0:
            e.rod((87.2, 0.1, z), (87.2, top, z), 0.34, p["white"], 28)
    for x in (92.4, 97.8, 103.2):
        e.rod((x, 0.1, -38.6), (x, top, -38.6), 0.34, p["white"], 28)
    for i in range(16):
        for x in (88.9, 94.0, 99.0):
            z = -33.8 + i * 3.75
            e.glow("box", (x, top - 0.06, z), (0.3, 0.02, 0.3) if x < 90 else (1.5, 0.02, 0.24), (1.0, 0.94, 0.84), 2.4 if x < 90 else 1.7)
    for x, z in ((94.5, -9.0), (94.5, 10.0), (89.0, AXIS), (99.5, AXIS)):
        e.light((x, 3.9, z), (1.0, 0.9, 0.76), 1900000, 17.0, 0.6)


def cladding(wall, p, rng, u0, u1, y0, y1, holes):
    """Slates in running bond on a dark bed, cut round the window fields."""
    high, wide = 0.34, 1.15
    rows = round((y1 - y0) / high)
    high = (y1 - y0) / rows
    for r in range(rows):
        a, b = y0 + r * high, y0 + (r + 1) * high
        u = u0 - (wide / 2 if r % 2 else 0)
        while u < u1:
            spans = [(max(u, u0), min(u + wide, u1))]
            for h0, h1, k0, k1 in holes:
                if a < k1 - 0.02 and b > k0 + 0.02:
                    spans = [s for q0, q1 in spans for s in ((q0, min(q1, h0)), (max(q0, h1), q1)) if s[1] - s[0] > 0.03]
            mat = rng.choice(p["tiles"])
            for q0, q1 in spans:
                if q1 - q0 > 0.03:
                    wall.pane(q0 + 0.008, q1 - 0.008, a + 0.01, b, 0.02, mat)
            u += wide


def field(wall, p, rng, u0, u1, y0, y1, bays):
    """Two storeys of slim windows in one white frame, as in a strip of film."""
    d = -0.16
    for a, b, c, f in ((u0, u1, y0, y0 + 0.1), (u0, u1, y1 - 0.1, y1), (u0, u0 + 0.1, y0, y1), (u1 - 0.1, u1, y0, y1)):
        wall.box(a, b, c, f, d - 0.05, 0.07, p["bright"])
    wall.pane(u0, u1, y0, y1, d, p["panel"])
    step = (u1 - u0 - 0.2) / bays
    for i in range(bays):
        c = u0 + 0.1 + (i + 0.5) * step
        pier = i % 5 == 0 and i
        if i:
            w = 0.24 if pier else 0.05
            wall.box(c - step / 2 - w, c - step / 2 + w, y0 + 0.1, y1 - 0.1, d, 0.05 if pier else -0.04, p["bright"])
        for y in (y0 + 0.35, y0 + 0.35 + 3.75):
            a, b, top = c - step * 0.31, c + step * 0.31, y + 2.3
            glass(wall, p, rng, a, b, y, top, d + 0.02)
            for q0, q1, k0, k1 in ((a - 0.06, a, y - 0.06, top + 0.06), (b, b + 0.06, y - 0.06, top + 0.06), (a, b, y - 0.06, y), (a, b, top, top + 0.06)):
                wall.box(q0, q1, k0, k1, d, d + 0.08, p["frame"])


def glass(wall, p, rng, u0, u1, y0, y1, d):
    roll = rng.random()
    wall.pane(u0, u1, y0, y1, d, p["lit"] if roll < 0.09 else p["night"])
    if roll < 0.09:  # the lamp on its ceiling, and the dark of the furniture
        w, h = u1 - u0, y1 - y0
        wall.pane(u0 + w * 0.15, u1 - w * 0.15, y1 - h * 0.16, y1 - h * 0.11, d + 0.008, p["tube"])
        wall.pane(u0, u1, y0, y0 + h * rng.uniform(0.18, 0.34), d + 0.008, p["night"])
    if roll > 0.62:  # curtains drawn part of the way, or a blind let down
        if roll > 0.82:
            wall.pane(u0, u1, y1 - (y1 - y0) * rng.uniform(0.2, 0.7), y1, d + 0.008, p["drape"])
        else:
            w = (u1 - u0) * rng.uniform(0.2, 0.42)
            a, b = (u0, u0 + w) if rng.random() < 0.5 else (u1 - w, u1)
            wall.pane(a, b, y0, y1, d + 0.008, p["drape"])


def slate(e, p, lot, rng):
    x0, x1, z0, z1 = SLATE
    lot.box((x0 + 0.2, SOFFIT, z0 + 0.2), (x1 - 0.1, PARAPET - 0.5, z1 - 0.1), p["gravel"], ("-x", "-z"))
    y0, y1 = 5.95, 12.6
    for wall, a, b, fields in (
        (Wall(lot, "x", x0, -1), z0, z1, ((-37.0, -21.6, 11), (-19.6, -4.2, 11), (-2.2, 8.4, 8), (10.4, 21.6, 8))),
        (Wall(lot, "z", z0, -1), x0, x1, ((88.6, 96.2, 6), (98.2, 105.8, 6))),
    ):
        holes = [(f[0], f[1], y0, y1) for f in fields]
        if wall.axis == "x":  # the sign over the doors takes a smooth band
            holes.append((AXIS - 3.6, AXIS + 3.6, SOFFIT + 0.02, y0 - 0.02))
            wall.pane(AXIS - 3.6, AXIS + 3.6, SOFFIT, y0, 0.02, p["bed"])
        edge = a
        for u0, u1, _, _ in sorted(h for h in holes if h[2] == y0):
            wall.pane(edge, u0, SOFFIT, PARAPET, 0.0, p["bed"])
            wall.pane(u0, u1, SOFFIT, y0, 0.0, p["bed"])
            wall.pane(u0, u1, y1, PARAPET, 0.0, p["bed"])
            edge = u1
        wall.pane(edge, b, SOFFIT, PARAPET, 0.0, p["bed"])
        cladding(wall, p, rng, a, b, SOFFIT + 0.06, PARAPET - 0.02, holes)
        for u0, u1, bays in fields:
            field(wall, p, rng, u0, u1, y0, y1, bays)
        wall.box(a, b - 0.05, SOFFIT - 0.06, SOFFIT + 0.05, -0.3, 0.05, p["frame"])
    # The other two sides are plain panels; a white coping runs round the top.
    lot.box((x0 + 0.02, SOFFIT, z1 - 0.2), (x1, PARAPET, z1), p["tiles"][0])
    lot.box((x1 - 0.2, SOFFIT, z0 + 0.02), (x1, PARAPET, z1), p["tiles"][0])
    for lo, hi in (((x0 - 0.06, z0 - 0.06), (x0 + 0.35, z1 + 0.06)), ((x1 - 0.35, z0 - 0.06), (x1 + 0.06, z1 + 0.06)),
                   ((x0 + 0.35, z0 - 0.06), (x1 - 0.35, z0 + 0.35)), ((x0 + 0.35, z1 - 0.35), (x1 - 0.35, z1 + 0.06))):
        lot.box((lo[0], PARAPET - 0.02, lo[1]), (hi[0], PARAPET + 0.1, hi[1]), p["white"])
    lot.box((x0 + 0.3, PARAPET - 0.5, z0 + 0.3), (x0 + 0.34, PARAPET, z1 - 0.3), p["bed"])
    for x, z, w, h, t in ((97.0, -30.0, 5.0, 2.0, 3.0), (100.0, -12.0, 3.4, 1.5, 6.0), (98.0, 9.0, 6.0, 1.8, 3.0), (103.0, 18.0, 2.4, 1.4, 2.4)):
        lot.box((x - w / 2, PARAPET - 0.5, z - t / 2), (x + w / 2, PARAPET - 0.5 + h, z + t / 2), p["silver"][0])
        for k in range(6):
            y = PARAPET - 0.3 + k * (h - 0.4) / 6
            lot.box((x - w / 2 - 0.03, y, z - t / 2 + 0.2), (x - w / 2, y + 0.06, z + t / 2 - 0.2), p["frame"])
    # A glazed passage to the pavilion.
    lot.box((94.0, GROUND, z1), (103.0, 3.6, LOUVRES[2]), p["green2"])
    lot.box((93.7, 3.6, z1), (103.3, 3.9, LOUVRES[2]), p["white"])
    for i in range(4):
        lot.box((93.95, GROUND, z1 + 0.4 + i * 1.2), (94.02, 3.6, z1 + 0.48 + i * 1.2), p["white"])


def louvres(e, p, lot):
    x0, x1, z0, z1 = LOUVRES
    top = 9.0
    lot.box((x0 + 0.9, GROUND, z0 + 0.9), (x1 - 0.1, top - 0.2, z1 - 0.9), p["green2"])
    lot.box((x0 - 0.35, top, z0 - 0.35), (x1 + 0.2, top + 0.4, z1 + 0.35), p["white"])
    lot.box((x0 - 0.1, top - 0.22, z0 - 0.1), (x1, top, z1 + 0.1), p["shade"])
    sides = ((Wall(lot, "x", x0, -1), z0, z1), (Wall(lot, "z", z0, -1), x0, x1), (Wall(lot, "z", z1, 1), x0, x1))
    for wall, a, b in sides:
        n = round((b - a) / 2.25)
        for i in range(n + 1):
            u = a + (b - a) * i / n
            wall.box(u - 0.06, u + 0.06, GROUND, top - 0.1, -0.94, -0.72, p["white"])
            u = min(max(u, a + 0.1), b - 0.1)
            wall.box(u - 0.025, u + 0.025, 3.5, top - 0.1, -0.72, -0.16, p["steel"])
            if i < n:
                u = a + (b - a) * (i + 0.5) / n
                wall.box(u - 0.03, u + 0.03, GROUND, 3.5, -0.93, -0.84, p["steel"])
        for y in (GROUND + 0.05, 3.42):
            wall.box(a, b, y, y + 0.16, -0.94, -0.76, p["white"])
        for k in range(12):  # blades, tipped down towards the street
            y = 3.85 + k * 0.42
            # Mitred where two sides meet, so the blades close at the corners.
            v = [wall.at(u - d * turn, y + dy, d) for u, turn in ((a, 1), (b, -1 if wall.axis == "x" else 0)) for dy, d in ((0.0, 0.0), (0.045, 0.0), (0.225, -0.34), (0.18, -0.34))]
            f = [(0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7), (3, 2, 1, 0), (4, 5, 6, 7)]
            if (wall.axis == "z") == (wall.out > 0):
                f = [tuple(reversed(q)) for q in f]
            lot.faces(p["white"], v, f)


def blind(wall, p, rng, u0, u1, y0, y1, step=3.0):
    """Concrete with nothing but the joints between its panels."""
    wall.pane(u0, u1, y0, y1, -0.02, p["reveal"])
    n, rows = max(1, round((u1 - u0) / step)), max(1, round((y1 - y0) / STOREY))
    for i in range(n):
        for k in range(rows):
            a, b = u0 + (u1 - u0) * i / n, u0 + (u1 - u0) * (i + 1) / n
            c, f = y0 + (y1 - y0) * k / rows, y0 + (y1 - y0) * (k + 1) / rows
            wall.box(a + 0.012, b - 0.012, c + 0.012, f - 0.012, -0.02, 0.02, rng.choice(p["concrete3"]))


def grid(wall, p, rng, u0, u1, y0, floors, bays):
    """The deep egg-crate of windows on the long sides of the slabs."""
    deep = 0.55
    step = (u1 - u0) / bays
    for k in range(floors):
        y = y0 + k * STOREY
        sill, head = y + 1.15, y + STOREY - 0.42
        wall.pane(u0, u1, sill, head, -deep, p["reveal"])
        for i in range(bays):
            a, b = u0 + i * step, u0 + (i + 1) * step
            tone = rng.choice(p["concrete3"])
            wall.box(a + 0.01, b - 0.01, y + 0.012, sill, -deep, 0.0, tone)
            wall.box(a - 0.01, b + 0.01, head, y + STOREY, -deep, -0.06, p["concrete3"][k % 3])
            wall.box(a - 0.27, a + 0.27, sill, head, -deep, -0.03, tone)
            q0, q1 = a + 0.27, b - 0.27
            glass(wall, p, rng, q0, q1, sill, head, -deep + 0.03)
            m = q0 + (q1 - q0) * 0.36
            wall.box(m - 0.03, m + 0.03, sill, head, -deep, -deep + 0.08, p["white"])
            for c, f in ((sill, sill + 0.07), (head - 0.07, head)):
                wall.box(q0, q1, c, f, -deep, -deep + 0.08, p["white"])
            wall.box(q0 - 0.05, q1 + 0.05, sill, sill + 0.05, -deep, 0.07, p["panel"])
        wall.box(u1 - 0.27, u1, sill, head, -deep, -0.03, p["concrete3"][0])


def tower(p, lot, rng):
    for (x0, x1, z0, z1, floors), bays, ends in ((SOUTH_SLAB, 19, (4.0, 1.2)), (NORTH_SLAB, 8, (2.4, 1.0))):
        top = GROUND + floors * STOREY
        roof = top + 1.3
        lot.box((x0 + 0.6, GROUND, z0 + 0.6), (x1 - 0.05, top + 0.5, z1 - 0.05), p["gravel"], ("-y",))
        west, east = Wall(lot, "x", x0, -1), Wall(lot, "x", x1 + 0.03, 1)
        a, b = z0 + ends[0], z1 - ends[1]
        first = 2  # the lower floors hide behind the front building
        grid(west, p, rng, a, b, GROUND + first * STOREY, floors - first, bays)
        west.box(a, b, GROUND, GROUND + first * STOREY, -0.6, 0.0, p["concrete3"][1])
        blind(west, p, rng, z0, a, GROUND, top)
        blind(west, p, rng, b, z1, GROUND, top, 1.2)
        west.box(z0, z1, top, roof, -0.6, 0.02, p["concrete3"][0])
        west.box(z0, z1, roof, roof + 0.1, -0.66, 0.08, p["shade"])
        # The far side: the same rhythm in flat panes.
        east.pane(z0, z1, GROUND, roof, 0.0, p["concrete3"][1])
        for k in range(floors):
            y = GROUND + k * STOREY + 1.2
            for i in range(bays):
                u = a + (b - a) * (i + 0.5) / bays
                east.pane(u - 0.6, u + 0.6, y, y + 1.6, 0.03, p["night"])
        south, north = Wall(lot, "z", z1 + 0.03, 1), Wall(lot, "z", z0, -1)
        south.pane(x0, x1, GROUND, roof, 0.0, p["concrete3"][2])
        # The north end shows from the station: blind panels round one column of windows.
        mid = x0 + (x1 - x0) * 0.36
        for u0, u1 in ((x0, mid - 0.9), (mid + 0.9, x1)):
            blind(north, p, rng, u0, u1, GROUND, top)
        for k in range(floors):
            y = GROUND + k * STOREY
            north.box(mid - 0.9, mid + 0.9, y, y + 1.15, -0.5, -0.05, p["concrete3"][k % 3])
            north.box(mid - 0.9, mid + 0.9, y + 2.95, y + STOREY, -0.5, -0.05, p["concrete3"][k % 3])
            glass(north, p, rng, mid - 0.85, mid + 0.85, y + 1.15, y + 2.95, -0.45)
            north.box(mid - 0.03, mid + 0.03, y + 1.15, y + 2.95, -0.45, -0.37, p["white"])
        north.box(x0, x1, top, roof, -0.6, 0.02, p["concrete3"][0])
        north.box(x0, x1, roof, roof + 0.1, -0.66, 0.08, p["shade"])
        for wall, u0, u1 in ((east, z0, z1), (south, x0, x1)):
            wall.box(u0, u1, roof, roof + 0.1, -0.5, 0.05, p["shade"])
    # Stair shafts stand proud of the slabs and above their roofs.
    for lo, hi in (((107.6, 32.0), (111.0, 37.0)), ((128.4, -33.4), (133.0, -31.0))):
        height = GROUND + (SOUTH_SLAB if lo[1] > 0 else NORTH_SLAB)[4] * STOREY + 4.0
        lot.box((lo[0], GROUND, lo[1]), (hi[0], height, hi[1]), p["reveal"])
        blind(Wall(lot, "x", lo[0], -1), p, rng, lo[1], hi[1], GROUND, height, 2.5)
        blind(Wall(lot, "z", lo[1], -1), p, rng, lo[0], hi[0], GROUND, height, 2.3)
        lot.box((lo[0] - 0.06, height, lo[1] - 0.06), (hi[0] + 0.06, height + 0.12, hi[1] + 0.06), p["shade"])
    # The dark glass joint between the slabs, with a landing at every floor.
    x0, x1, z0, z1 = 118.0, 128.0, NORTH_SLAB[3], SOUTH_SLAB[2]
    height = GROUND + NORTH_SLAB[4] * STOREY + 0.6
    lot.box((x0, GROUND, z0), (x1, height, z1), p["night"])
    joint = Wall(lot, "x", x0, -1)
    for k in range(1, NORTH_SLAB[4] + 1):
        y = GROUND + k * STOREY
        joint.box(z0, z1, y - 0.3, y + 0.1, 0.0, 0.12, p["plant"])
    for i in range(1, 4):
        u = z0 + (z1 - z0) * i / 4
        joint.box(u - 0.04, u + 0.04, GROUND, height, 0.0, 0.08, p["frame"])
    # Plant rooms: dark cladding over a white band, with vents and masts.
    for x0, x1, z0, z1, y in ((114.0, 123.0, 3.0, 28.0, GROUND + 10 * STOREY + 0.5), (124.0, 133.0, -27.0, -13.0, GROUND + 9 * STOREY + 0.5)):
        lot.box((x0 + 0.15, y, z0 + 0.15), (x1 - 0.15, y + 1.7, z1 - 0.15), p["white"])
        lot.box((x0, y + 1.7, z0), (x1, y + 4.4, z1), p["plant"])
        for i in range(1, round((z1 - z0) / 1.5)):
            lot.box((x0 - 0.03, y + 1.7, z0 + i * 1.5 - 0.03), (x0, y + 4.4, z0 + i * 1.5 + 0.03), p["frame"])
        for i in range(1, round((x1 - x0) / 1.5)):
            lot.box((x0 + i * 1.5 - 0.03, y + 1.7, z0 - 0.03), (x0 + i * 1.5 + 0.03, y + 4.4, z0), p["frame"])
        for k in range(3):
            c = z0 + (z1 - z0) * (k + 0.5) / 3
            lot.box((x0 + 1.0, y + 4.4, c - 0.5), (x0 + 2.0, y + 5.1, c + 0.5), p["silver"][0])
        lot.box((x1 - 1.0, y + 4.4, z0 + 1.0), (x1 - 0.92, y + 8.4, z0 + 1.08), p["steel"])


def ribbed(e, p, lot):
    """The silver wing: ribbed sheet between dark ribbons of windows."""
    x0, x1, z0, z1, top = RIBBED
    lot.box((x0 + 0.2, GROUND, z0 + 0.4), (x1 - 0.02, top - 0.1, z1 - 0.05), p["gravel"], ("-y",))
    lot.box((x1 - 0.1, GROUND, z0 + 0.07), (x1 + 0.03, top, z1), p["silver"][0])
    door = (109.6, 118.4)  # the ambulance bay
    for wall, a, b in ((Wall(lot, "z", z0, -1), x0, x1), (Wall(lot, "x", x0, -1), z0, SLATE[2] + 0.1)):
        for band in range(3):
            sill, head = 0.95 + band * 3.55, 2.55 + band * 3.55
            low = GROUND if not band else sill - 1.95
            for c, f in ((low, sill), *(((head, top),) if band == 2 else ())):
                n = round((f - c) / 0.17)
                for i in range(n):
                    y = c + (f - c) * i / n
                    h = (f - c) / n
                    spans = [(a, b)] if band or wall.axis == "x" else [(a, door[0]), (door[1], b)]
                    for u0, u1 in spans:  # one rib: a lit slope and a shaded one
                        v = [wall.at(u, y + dy, d) for u in (u0, u1) for dy, d in ((0.0, -0.04), (h * 0.35, 0.03), (h * 0.7, 0.03), (h, -0.04))]
                        faces = [(q, q + 4, q + 5, q + 1) for q in range(3)]
                        if wall.axis == "z":
                            faces = [tuple(reversed(q)) for q in faces]
                        lot.faces(p["silver"][0], v, faces)
            spans = [(a, b)] if band or wall.axis == "x" else [(a, door[0]), (door[1], b)]
            for u0, u1 in spans:
                wall.pane(u0, u1, sill, head, -0.12, p["night"])
                for y in (sill, head - 0.06):
                    wall.box(u0, u1, y, y + 0.06, -0.12, 0.05, p["shade"])
                n = max(1, round((u1 - u0) / 1.3))
                for i in range(n + 1):
                    u = u0 + (u1 - u0) * i / n
                    w = 0.2 if i % 3 == 0 else 0.03
                    wall.box(max(a, u - w), min(b - 0.02, u + w), sill, head, -0.12, -0.02, p["frame"])
        wall.box(a, b, top, top + 0.16, -0.3, 0.09, p["shade"])
    # The bay: a deep canopy on two posts, lit doors and yellow guards.
    wall = Wall(lot, "z", z0, -1)
    wall.box(*door, GROUND, 3.6, -0.3, -0.25, p["plaster"])
    for i in range(4):
        u = door[0] + 0.5 + i * 2.0
        wall.box(u, u + 1.8, GROUND, 3.0, -0.25, -0.2, p["steel"])
        wall.pane(u + 0.12, u + 1.68, 1.1, 2.8, -0.19, p["night"])
        wall.pane(u + 0.3, u + 1.5, 2.5, 2.58, -0.18, p["tube"])
        wall.pane(u + 0.12, u + 1.68, 1.1, 1.62, -0.18, p["drape"])
        wall.box(u + 0.885, u + 0.915, GROUND, 3.0, -0.2, -0.17, p["frame"])
    lot.box((door[0] - 0.6, 3.6, z0 - 1.44), (door[1] + 0.6, 4.45, z0 + 0.2), p["cross"])
    lot.box((door[0] - 0.6, 3.6, z0 - 3.0), (door[1] + 0.6, 4.45, z0 - 1.44), p["cross"])
    for x in (door[0] - 0.3, door[1] + 0.3):
        lot.box((x - 0.12, -0.05, z0 - 2.8), (x + 0.12, 3.6, z0 - 2.56), p["white"])
        lot.box((x - 0.15, -0.05, z0 - 2.83), (x + 0.15, 1.0, z0 - 2.53), p["yellow"])
    e.glow("box", ((door[0] + door[1]) / 2, 3.58, z0 - 1.2), (7.0, 0.03, 0.3), (1.0, 0.95, 0.88), 2.0)


def behind(p, lot):
    """What only shows from the air: low wings that fill the block."""
    for x0, x1, z0, z1, top in ((125.0, 141.0, -9.0, 42.0, 8.0), (106.0, 125.0, 38.0, 44.0, 7.0), (108.0, 111.0, -31.0, 32.0, 9.0), (108.0, 121.0, -31.0, -5.0, 9.0), (135.0, 141.0, -31.0, -9.0, 5.0)):
        lot.box((x0, GROUND, z0), (x1, top, z1), p["concrete3"][1], ("-y",))
        lot.box((x0 + 0.3, top, z0 + 0.3), (x1 - 0.3, top + 0.04, z1 - 0.3), p["gravel"])
        for wall, a, b in ((Wall(lot, "x", x1, 1), z0, z1), (Wall(lot, "z", z1, 1), x0, x1)):
            for y in range(1, int(top) - 1, 4):
                wall.pane(a + 0.8, b - 0.8, y + 0.2, y + 1.9, 0.03, p["night"])


def street(e):
    """The street under the bank, painted like Main Street."""
    x0, x1, z0, z1, y = 67.3, LOT[0] - 0.16, -58.5, 59.5, -0.045
    cut = e.CUT + 0.35
    # Not a map solid: the minimap would stretch to take in ground out here.
    for lo, hi, a, b in ((x0 + 2.5, x1, z0, z1), (x0, x0 + 2.5, z0, e.AXIS - cut), (x0, x0 + 2.5, e.AXIS + cut, z1)):
        e.GLOW.append({"material": {"color": 0xFFFFFF, "roughness": 0.8, "metallic": 0, "texture": "asphalt"}, "texture_repeats": [round((hi - lo) / 6, 4), 0.1, round((b - a) / 6, 4)],
                       "pos": [round((lo + hi) / 2, 4), y - 0.2, round((a + b) / 2, 4)], "rot": [0.0, 0.0, 0.0, 1.0], "shape": "box", "size": [round(hi - lo, 4), 0.4, round(b - a, 4)]})

    def paint(x, z, wide, long):
        e.GLOW.append({"material": {"color": 0xC0B298, "roughness": 0.72, "metallic": 0}, "pos": [round(x, 4), y + 0.004, round(z, 4)],
                       "rot": [0.0, 0.0, 0.0, 1.0], "shape": "box", "size": [round(wide, 4), 0.012, round(long, 4)]})

    left, right = 68.0, x1 - 0.1
    mid = (left + right) / 2
    crossings = [-41.0, AXIS - 7.4, AXIS + 7.4, 42.0]
    for z in crossings:
        n = round(right - left - 0.4)
        for i in range(n):
            paint(left + 0.7 + i * (right - left - 1.4) / (n - 1), z, 0.38, 2.65)
        for s in (-1, 1):  # a stop line across the lane that comes up to it
            a, b = (left + 0.2, mid - 0.1) if s < 0 else (mid + 0.1, right - 0.1)
            paint((a + b) / 2, z + s * 2.35, b - a, 0.17)
    z = -36.0
    while z < 39:
        if min(abs(z - c) for c in crossings) > 3.6:
            paint(mid, z, 0.18, 2.4)
        z += 6.0


def collide(e):
    """What rounds meet; nobody can walk here."""
    def hidden(name, lo, hi):
        e.solid(name, lo, hi, 0x27323A if name == "glass" else 0xB9A88E, True)

    x0, x1, z0, z1 = SLATE
    hidden("glass", (GLASS_W, GROUND, GLASS_N), (GLASS_W + 0.05, SOFFIT, z1))
    hidden("concrete", (104.4, GROUND, GLASS_N), (x1, SOFFIT, z1))
    hidden("stone", (x0, SOFFIT, z0), (x1, PARAPET, z1))
    a0, a1, b0, b1 = LOUVRES
    hidden("glass", (a0, GROUND, b0), (a1, 9.4, b1))
    for a0, a1, b0, b1, floors in (SOUTH_SLAB, NORTH_SLAB):
        hidden("concrete", (a0, GROUND, b0), (a1, GROUND + floors * STOREY + 1.4, b1))
    a0, a1, b0, b1, top = RIBBED
    hidden("metal", (a0, GROUND, b0), (a1, top, b1))
