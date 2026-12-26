#!/usr/bin/env python3
"""Generate assets/maps/waldau.map.json, the Waldau village map (#748).

Run from the repository root: python3 scripts/make-waldau-map.py

The layout follows the issue's "Rotenburg Valley" plan: a 150 x 150 m
playable village on three tiers, framed by forested cliffs and a castle wall
(north), a river with a collapsed bridge (east), a lake promenade (south) and
barricaded gatehouse streets (west).

Plan coordinates are metres east (u) and north (v) of the centre. The game
splits team halves along world X, so the plan's north becomes world -X:
world x = -v and z = -u. Defenders (Gold) spawn in the upper courtyard in the
north, attackers (Blue) on the lake promenade in the south.

Tiers: the riverbank lane and the promenade sit at y = -3 (low), the market
square, the clocktower and the cobbled fork at y = 0 (mid), the north
courtyard and the winery terrace at y = 4.5 (high). Cobbled ramps and stone
staircases (rises of 0.3 m, under the 0.36 m step height) join them; the
steep Winery Stairs climb straight from the river lane to the winery.

Five buildings are enterable (town hall cafe, winery cellar, clocktower,
steep stairs inn and the bakery by the west gate) through doors; every other
house is a solid block with a pitched tile roof to throw utility over.
"""
import json
import math
from pathlib import Path

OUT = Path("assets/maps/waldau.map.json")
HALF = 75.0  # playable half-width
EDGE = 176.0  # terrain half-width: a 100 m scenic backdrop beyond the bounds
LOW, MID, HIGH = -3.0, 0.0, 4.5
RISE, TREAD = 0.3, 0.32  # stone steps

# Colours. Decorations multiply their texture by the colour.
# Walls use the pale cracked render texture; tints read as limewash paint.
CREAM, OCHRE, ROSE, SKY, SAGE, CHALK, APRICOT = (0xFFFBF0, 0xFFE27A, 0xFFD8D0, 0xE6F2FF, 0xF0F8D4,
                                                 0xFFFFFF, 0xFFE2B8)
TIMBER = 0x5A3A26
ROOF, ROOF_DARK, ROOF_OLD = 0xF08A6A, 0xD9735A, 0xC98A72
STONE = 0xF2EEE6  # grey dressed stone (the paving texture)
STONE_DARK = 0xC4BEB4
GLASS = 0x22303A
FRAME = 0xF6F4EE
SHUTTERS = (0x3E6B4A, 0x8A3A2E, 0x3D5C7A, 0x6B4A2A)
IRON = 0x2B2D2F
LEAF = 0x4F7A3A

solids, decorations, scenery, models, lights = [], [], [], [], []
doors, windows, fountains, signs, flags = [], [], [], [], []

# --- Geometry helpers -------------------------------------------------------------------------


def r4(v):
    return round(v, 4) + 0.0


def yaw_q(theta):
    return [0.0, r4(math.sin(theta / 2)), 0.0, r4(math.cos(theta / 2))]


def axis_q(axis, theta):
    s = math.sin(theta / 2)
    return [r4(axis[0] * s), r4(axis[1] * s), r4(axis[2] * s), r4(math.cos(theta / 2))]


def q_mul(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return [
        r4(aw * bx + ax * bw + ay * bz - az * by),
        r4(aw * by - ax * bz + ay * bw + az * bx),
        r4(aw * bz + ax * by - ay * bx + az * bw),
        r4(aw * bw - ax * bx - ay * by - az * bz),
    ]


def q_rot(q, v):
    x, y, z, w = q
    vx, vy, vz = v
    # t = 2 * cross(q.xyz, v)
    tx, ty, tz = 2 * (y * vz - z * vy), 2 * (z * vx - x * vz), 2 * (x * vy - y * vx)
    return (vx + w * tx + (y * tz - z * ty), vy + w * ty + (z * tx - x * tz),
            vz + w * tz + (x * ty - y * tx))


def W(u, v):
    """Plan (east, north) to world (x, z)."""
    return -v, -u


IDENTITY = [0.0, 0.0, 0.0, 1.0]
PERIOD = {"concrete": 3.0, "plaster": 2.6, "roof_tile": 1.6, "wood": 1.4, "planks": 2.0, "sandstone": 2.6,
          "cobblestone": 2.4, "soil": 6.0, "paving": 2.6, "marble": 2.0}


def solid(name, pos, size, rot=None, collision_only=False, color=0xFFFFFF):
    s = {"name": name, "pos": [r4(p) for p in pos], "rot": rot or IDENTITY,
         "size": [r4(v) for v in size], "color": color}
    if collision_only:
        s["collision_only"] = True
    solids.append(s)


def deco(shape, pos, size, color, rough=0.9, metal=0.0, rot=None, texture=None, **extra):
    mat = {"color": color, "roughness": rough, "metallic": metal}
    for k in ("opacity", "emissive"):
        if k in extra:
            mat[k] = extra[k]
    d = {"shape": shape, "material": mat, "pos": [r4(p) for p in pos],
         "size": [r4(v) for v in size], "rot": rot or IDENTITY}
    if texture:
        mat["texture"] = texture
        p = PERIOD[texture]
        d["texture_repeats"] = [r4(max(v / p, 0.05)) for v in size]
    decorations.append(d)


def pbox(name, u0, u1, v0, v1, y0, y1, texture=None, color=0xFFFFFF, rough=0.9, visible=True):
    """A plan-aligned box: collision named `name`, drawn either by the
    renderer's name texture or as a tinted textured decoration."""
    (x0, z0), (x1, z1) = W(u0, v0), W(u1, v1)
    pos = ((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2)
    size = (abs(x1 - x0), y1 - y0, abs(z1 - z0))
    solid(name, pos, size, collision_only=texture is not None or not visible)
    if texture and visible:
        deco("box", pos, size, color, rough, texture=texture)


def pdeco(shape, u, v, y, su, sy, sv, color, rough=0.9, metal=0.0, texture=None, rot=None, **extra):
    x, z = W(u, v)
    deco(shape, (x, y, z), (sv, sy, su), color, rough, metal, rot, texture, **extra)


class Frame:
    """A local frame: origin at plan (u, v) and height y, its local +a axis
    heading `phi` degrees anticlockwise from plan east."""

    def __init__(self, u, v, phi=0.0, y=0.0):
        self.x, self.z = W(u, v)
        self.yaw = math.radians(90.0 + phi)
        self.y = y

    def at(self, a, b):
        c, s = math.cos(self.yaw), math.sin(self.yaw)
        return self.x + a * c + b * s, self.z - a * s + b * c

    def rot(self, extra=None):
        q = yaw_q(self.yaw)
        return q_mul(q, extra) if extra else q

    def vec(self, a, y, b):
        x, z = self.at(a, b)
        return x, self.y + y, z


def fsolid(f, name, a, y, b, sa, sy, sb, local=None, collision_only=True):
    solid(name, f.vec(a, y, b), (sa, sy, sb), f.rot(local), collision_only)


def fdeco(f, shape, a, y, b, sa, sy, sb, color, rough=0.9, metal=0.0, local=None, texture=None, **extra):
    deco(shape, f.vec(a, y, b), (sa, sy, sb), color, rough, metal, f.rot(local), texture, **extra)


def fbox(f, name, a, y, b, sa, sy, sb, color, texture="concrete", local=None, rough=0.92):
    """Collision plus its tinted, textured skin."""
    fsolid(f, name, a, y, b, sa, sy, sb, local)
    fdeco(f, "box", a, y, b, sa, sy, sb, color, rough, local=local, texture=texture)


ROT_X = lambda t: axis_q((1, 0, 0), t)  # noqa: E731
ROT_Z = lambda t: axis_q((0, 0, 1), t)  # noqa: E731


def beam(f, a0, y0, b0, a1, y1, b1, t=0.16, color=TIMBER, depth=0.07):
    """A timber strip on a facade between two local points in a plane of
    constant a or b (the strip's thickness points out of the wall)."""
    da, dy, db = a1 - a0, y1 - y0, b1 - b0
    length = math.sqrt(da * da + dy * dy + db * db)
    mid = ((a0 + a1) / 2, (y0 + y1) / 2, (b0 + b1) / 2)
    if abs(db) < 1e-6:  # in a plane of constant b: strip along a/y
        local = ROT_Z(math.atan2(dy, da))
        fdeco(f, "box", mid[0], mid[1], mid[2], length + t * 0.3, t, depth, color, 0.85, local=local,
              texture="wood")
    else:  # constant a: strip along b/y
        local = ROT_X(-math.atan2(dy, db))
        fdeco(f, "box", mid[0], mid[1], mid[2], depth, t, length + t * 0.3, color, 0.85, local=local,
              texture="wood")


def window_deco(f, a, y, b, normal, w=0.95, h=1.3, shutter=None, sill=True):
    """A painted window on a facade: frame, dark glass, sill and shutters.
    `normal` is the facade's outward axis: '+b', '-b', '+a' or '-a'."""
    axis, sign = normal[1], 1 if normal[0] == "+" else -1

    def put(off, along, sy, sz_along, color, depth, rough=0.6, metal=0.0, dy=0.0, tex=None):
        if axis == "b":
            fdeco(f, "box", a + along, y + dy, b + sign * off, sz_along, sy, depth, color, rough, metal,
                  texture=tex)
        else:
            fdeco(f, "box", a + sign * off, y + dy, b + along, depth, sy, sz_along, color, rough, metal,
                  texture=tex)

    put(0.1, 0, h + 0.16, w + 0.16, FRAME, 0.06)
    put(0.135, 0, h - 0.04, w - 0.08, GLASS, 0.03, 0.15, 0.3)
    if sill:
        put(0.16, 0, 0.08, w + 0.3, STONE_DARK, 0.18, 0.9, dy=-h / 2 - 0.1)
    if shutter is not None:
        # One board behind the frame shows as a shutter on either side.
        put(0.085, 0, h, w + 1.0, shutter, 0.03, 0.75)


# --- Houses ----------------------------------------------------------------------------------

def gable_roof(f, L, D, H, wall, roof, timbered, overhang=0.5, chimney=None):
    """A 45 degree roof over an L x D body of height H: a diamond prism for
    the gables (half of it inside the body) and two tile slabs."""
    s = D / math.sqrt(2)
    fsolid(f, "roof", 0, H, 0, L, s, s, ROT_X(math.pi / 4))
    fdeco(f, "box", 0, H, 0, L - 0.02, s, s, wall, 0.92, local=ROT_X(math.pi / 4), texture="concrete")
    slope = (D / 2 + overhang) * math.sqrt(2)
    thick = 0.2
    for side in (1, -1):
        theta = side * math.pi / 4
        d = (0.0, -math.sin(math.pi / 4), side * math.cos(math.pi / 4))  # from ridge towards the eave
        n = (0.0, math.cos(math.pi / 4), side * math.sin(math.pi / 4))
        cy = H + D / 2 + d[1] * slope / 2 + n[1] * thick / 2
        cb = d[2] * slope / 2 + n[2] * thick / 2
        fdeco(f, "box", 0, cy, cb, L + 2 * overhang * 0.8, thick, slope, roof, 0.8, local=ROT_X(theta),
              texture="roof_tile")
        # Fascia boards along the eaves.
        fdeco(f, "box", 0, H - overhang + 0.02, side * (D / 2 + overhang - 0.04), L + 2 * overhang * 0.8,
              0.16, 0.06, TIMBER, 0.8, texture="wood")
    fdeco(f, "box", 0, H + D / 2 + 0.18, 0, L + 2 * overhang * 0.8 + 0.05, 0.2, 0.3, ROOF_DARK, 0.8,
          texture="roof_tile")  # ridge tiles
    if chimney is not None:
        ca, cb = chimney
        top = H + D / 2 + 0.9
        bottom = H + (D / 2 - abs(cb))
        fbox(f, "wall", ca, (top + bottom) / 2, cb, 0.7, top - bottom, 0.7, 0xD8C8B8, "paving")
        fdeco(f, "box", ca, top + 0.06, cb, 0.85, 0.12, 0.85, STONE_DARK, 0.9)
    if timbered:
        # Gable-end framing: a collar beam, a king post and two struts.
        for end in (1, -1):
            a = end * (L / 2 + 0.035)
            fy = H + 0.05
            beam(f, a, fy, -D / 2, a, fy, D / 2)
            beam(f, a, fy, 0, a, H + D / 2 - 0.15, 0)
            for s2 in (-1, 1):
                beam(f, a, fy, s2 * D / 4, a, H + D / 4 - 0.05, s2 * D / 4)
                beam(f, a, fy, s2 * D / 2 * 0.85, a, H + D / 4, s2 * D / 4 * 0.3)


def facade_timber(f, L, D, y0, y1, floors):
    """Half-timbering over the walls between y0 and y1: posts, rails at each
    floor and braces in the end panels, on all four faces."""
    for face, half, other in (("b", D / 2, L), ("a", L / 2, D)):
        n = max(2, round(other / 2.4))
        for sign in (1, -1):
            off = sign * (half + 0.035)
            for i in range(n + 1):
                t = -other / 2 + other * i / n
                if face == "b":
                    beam(f, t, y0, off, t, y1, off)
                else:
                    beam(f, off, y0, t, off, y1, t)
            for k in range(floors + 1):
                yy = y0 + (y1 - y0) * k / floors
                if face == "b":
                    beam(f, -other / 2, yy, off, other / 2, yy, off, t=0.2)
                else:
                    beam(f, off, yy, -other / 2, off, yy, other / 2, t=0.2)
            # Braces in the corner panels of each storey (the "Mann" figure).
            for k in range(floors):
                ya, yb = y0 + (y1 - y0) * k / floors, y0 + (y1 - y0) * (k + 1) / floors
                step = other / n
                for corner in (-1, 1):
                    t0 = corner * other / 2
                    t1 = corner * (other / 2 - step)
                    if face == "b":
                        beam(f, t0, ya + 0.1, off, t1, yb - 0.1, off, t=0.13)
                    else:
                        beam(f, off, ya + 0.1, t0, off, yb - 0.1, t1, t=0.13)


def house(u, v, phi, L, D, H, wall, tier, roof=ROOF, timbered=True, shutter=None, jetty=True,
          ground=0xF6F2EA, chimney=True, door_side=1, skip_faces=(), detail=True):
    """A solid village house: L along its ridge, D deep, H to the eaves. It
    blocks movement and shots; only its skin is decorated."""
    f = Frame(u, v, phi, tier)
    g = 3.1  # ground storey height
    j = 0.35 if jetty else 0.0  # upper storeys overhang the street
    bottom = -1.0
    fbox(f, "wall", 0, (g + bottom) / 2, 0, L, g - bottom, D, ground, "concrete")
    fbox(f, "wall", 0, (H + g) / 2, 0, L + 2 * j, H - g, D + 2 * j, wall, "concrete")
    if j:
        for side in (1, -1):
            fdeco(f, "box", 0, g + 0.08, side * (D / 2 + j / 2), L + 2 * j, 0.18, j + 0.02, TIMBER, 0.85,
                  texture="wood")
    floors = max(1, round((H - g) / 2.8))
    if timbered:
        facade_timber(f, L + 2 * j, D + 2 * j, g, H, floors)
    gable_roof(f, L + 2 * j, D + 2 * j, H, wall, roof, timbered,
               chimney=(L * 0.25, D * 0.18) if chimney else None)
    if not detail:
        return f
    # Windows on the long faces, a door and a stone plinth.
    for side in (1, -1):
        normal = ("+" if side > 0 else "-") + "b"
        if normal in skip_faces:
            continue
        n = max(2, int(L / 3.0))
        for i in range(n):
            a = -L / 2 + L * (i + 0.5) / n
            for k in range(floors):
                y = g + (H - g) * (k + 0.55) / floors
                window_deco(f, a, y, side * (D / 2 + j), normal, shutter=shutter)
            if side == door_side and i == n // 2:
                door_deco(f, a, side * D / 2, normal)
            elif i % 2 == 0:
                window_deco(f, a, 1.6, side * D / 2, normal, w=0.9, h=1.2, shutter=shutter)
    # Gable windows.
    for end in (1, -1):
        normal = ("+" if end > 0 else "-") + "a"
        if normal in skip_faces:
            continue
        window_deco(f, end * (L / 2 + j), H + D / 4, 0, normal, w=0.7, h=0.9, sill=False)
        y = g + (H - g) * 0.55 / floors
        for b in (-D / 4, D / 4):
            window_deco(f, end * (L / 2 + j), y, b, normal, w=0.85, h=1.2, shutter=shutter)
    for side in (1, -1):
        fdeco(f, "box", 0, 0.25, side * (D / 2 + 0.04), L + 0.1, 0.5, 0.1, STONE_DARK, 0.95, texture="paving")
        fdeco(f, "box", side * (L / 2 + 0.04), 0.25, 0, 0.1, 0.5, D + 0.1, STONE_DARK, 0.95, texture="paving")
    return f


def door_deco(f, a, b, normal, color=0x5A3A22):
    axis, sign = normal[1], 1 if normal[0] == "+" else -1
    if axis == "b":
        fdeco(f, "box", a, 1.1, b + sign * 0.05, 1.3, 2.3, 0.1, STONE_DARK, 0.9, texture="paving")
        fdeco(f, "box", a, 1.05, b + sign * 0.1, 1.05, 2.1, 0.06, color, 0.7, texture="planks")
    else:
        fdeco(f, "box", a + sign * 0.05, 1.1, b, 0.1, 2.3, 1.3, STONE_DARK, 0.9, texture="paving")
        fdeco(f, "box", a + sign * 0.1, 1.05, b, 0.06, 2.1, 1.05, color, 0.7, texture="planks")


# --- Enterable buildings ---------------------------------------------------------------------

WALL_T = 0.4


def hollow(f, L, D, h, wall, openings, floor_y=0.0):
    """Four walls of an L x D room, `h` tall, with openings per face:
    face -> [(centre along the face, width, bottom, top, kind)]. Kind 'door'
    hangs a door leaf; 'glass' fills the hole with a breakable pane."""
    faces = {
        "+b": ((-L / 2, D / 2), (L / 2, D / 2)),
        "-b": ((L / 2, -D / 2), (-L / 2, -D / 2)),
        "+a": ((L / 2, D / 2), (L / 2, -D / 2)),
        "-a": ((-L / 2, -D / 2), (-L / 2, D / 2)),
    }
    for face, ((a0, b0), (a1, b1)) in faces.items():
        length = math.hypot(a1 - a0, b1 - b0)
        ua, ub = (a1 - a0) / length, (b1 - b0) / length
        local_yaw = -math.atan2(ub, ua)

        def piece(s0, s1, lo, hi):
            if s1 - s0 < 0.05 or hi - lo < 0.05:
                return
            m = (s0 + s1) / 2
            ext = WALL_T if face in ("+b", "-b") else 0.0  # long faces cover the corners
            s0e, s1e = (s0 - ext / 2 if s0 == 0 else s0), (s1 + ext / 2 if s1 == length else s1)
            m = (s0e + s1e) / 2
            a, b = a0 + ua * m, b0 + ub * m
            fbox(f, "wall", a, floor_y + (lo + hi) / 2, b, s1e - s0e, hi - lo, WALL_T, wall, "concrete",
                 local=yaw_q(local_yaw))

        s = 0.0
        for centre, width, lo, hi, kind in sorted(openings.get(face, [])):
            c = length / 2 + centre
            piece(s, c - width / 2, -0.6, h)
            piece(c - width / 2, c + width / 2, -0.6, lo)
            piece(c - width / 2, c + width / 2, hi, h)
            a, b = a0 + ua * c, b0 + ub * c
            out = (-ub, ua)  # outward normal for clockwise faces is to the left... checked below
            # Stone surround on both faces of the opening.
            for side in (-1, 1):
                na, nb = out[0] * side * (WALL_T / 2 + 0.03), out[1] * side * (WALL_T / 2 + 0.03)
                fdeco(f, "box", a + na, floor_y + hi + 0.1, b + nb, width + 0.4, 0.2, 0.08, STONE_DARK, 0.9,
                      local=yaw_q(local_yaw), texture="paving")
                for e in (-1, 1):
                    fdeco(f, "box", a + na + ua * e * (width / 2 + 0.1), floor_y + (lo + hi) / 2,
                          b + nb + ub * e * (width / 2 + 0.1), 0.2, hi - lo, 0.08, STONE_DARK, 0.9,
                          local=yaw_q(local_yaw), texture="paving")
            if kind == "door":
                hx, hz = f.at(a - ua * width / 2, b - ub * width / 2)
                doors.append({"hinge": [r4(hx), r4(f.y + floor_y), r4(hz)],
                              "yaw": r4(f.yaw + local_yaw), "size": [r4(width - 0.04), r4(hi - lo - 0.04), 0.08],
                              "swing": r4(-1.55), "color": 0x6A4426})
            elif kind == "glass":
                gx, gz = f.at(a, b)
                windows.append({"pos": [r4(gx), r4(f.y + floor_y + (lo + hi) / 2), r4(gz)],
                                "rot": f.rot(yaw_q(local_yaw)),
                                "size": [r4(width - 0.02), r4(hi - lo - 0.02), 0.03], "color": 0x8FA7B3})
            s = c + width / 2
        piece(s, length, -0.6, h)


def enterable(u, v, phi, L, D, wall, tier, openings, H=7.0, room=3.6, roof=ROOF, shutter=None,
              timbered=True):
    """A building with a ground-floor room you walk into; the upper storeys
    above the room are solid."""
    f = Frame(u, v, phi, tier)
    hollow(f, L, D, room, wall, openings)
    fsolid(f, "wood", 0, -0.085, 0, L - 0.05, 0.23, D - 0.05, collision_only=False)  # 3 cm over the street
    fbox(f, "ceiling", 0, room + 0.15, 0, L - 2 * WALL_T + 0.02, 0.3, D - 2 * WALL_T + 0.02, 0xEFE6D6,
         "concrete")
    fbox(f, "wall", 0, (H + room) / 2, 0, L + 0.3, H - room, D + 0.3, wall, "concrete")
    floors = max(1, round((H - room) / 2.8))
    if timbered:
        facade_timber(f, L + 0.3, D + 0.3, room, H, floors)
    for side in (1, -1):
        normal = ("+" if side > 0 else "-") + "b"
        n = max(2, int(L / 2.6))
        for i in range(n):
            a = -L / 2 + L * (i + 0.5) / n
            for k in range(floors):
                window_deco(f, a, room + (H - room) * (k + 0.55) / floors, side * (D / 2 + 0.15), normal,
                            shutter=shutter)
    gable_roof(f, L + 0.3, D + 0.3, H, wall, roof, timbered, chimney=(-L * 0.3, D * 0.15))
    # Ceiling beams.
    for i in range(1, int(L / 1.6)):
        a = -L / 2 + i * 1.6
        fdeco(f, "box", a, room - 0.1, 0, 0.22, 0.2, D - 2 * WALL_T, TIMBER, 0.85, texture="wood")
    return f


def table(f, a, b, chairs=True):
    fdeco(f, "cylinder", a, 0.37, b, 0.12, 0.74, 0.12, TIMBER, 0.8)
    fbox(f, "counter", a, 0.76, b, 1.0, 0.06, 1.0, 0x7A5232, "wood")
    fsolid(f, "counter", a, 0.38, b, 0.5, 0.74, 0.5)
    if chairs:
        for da, db in ((0.85, 0), (-0.85, 0)):
            fdeco(f, "box", a + da, 0.45, b + db, 0.45, 0.06, 0.45, TIMBER, 0.8, texture="wood")
            fdeco(f, "box", a + da * 1.22, 0.8, b + db, 0.06, 0.7, 0.45, TIMBER, 0.8, texture="wood")


def barrel(f, a, y, b, lying=False):
    local = ROT_X(math.pi / 2) if lying else None
    fdeco(f, "cylinder", a, y, b, 0.8, 1.1, 0.8, 0x7A5232, 0.75, local=local)
    for k in (-0.35, 0.0, 0.35):
        if lying:
            fdeco(f, "cylinder", a, y, b + k, 0.84, 0.07, 0.84, IRON, 0.5, 0.6, local=local)
        else:
            fdeco(f, "cylinder", a, y + k, b, 0.84, 0.07, 0.84, IRON, 0.5, 0.6)
    if lying:
        fsolid(f, "wood", a, y, b, 0.75, 0.75, 1.1)
    else:
        fsolid(f, "wood", a, y, b, 0.75, 1.1, 0.75)


def steps(u0, u1, v0, v1, y0, direction, n, name="stair"):
    """A flight of n stone steps rising RISE each from y0, climbing towards
    plan `direction` ('n', 's', 'e', 'w') from the given edge."""
    for i in range(n):
        top = y0 + RISE * (i + 1)
        if direction == "n":
            a0, a1 = v0 + TREAD * i, v1
            pbox(name, u0, u1, a0, a1, y0 - 0.5, top)
        elif direction == "s":
            pbox(name, u0, u1, v0, v1 - TREAD * i, y0 - 0.5, top)
        elif direction == "e":
            pbox(name, u0 + TREAD * i, u1, v0, v1, y0 - 0.5, top)
        else:
            pbox(name, u0, u1 - TREAD * i, v0, v1, y0 - 0.5, top)


def ramp(u0, v0, y0, u1, v1, y1, width, name="cobble", thick=0.8):
    """A straight cobbled ramp from plan point 0 to 1, `width` wide, its top
    surface running from y0 to y1."""
    (x0, z0), (x1, z1) = W(u0, v0), W(u1, v1)
    hx, hz = x1 - x0, z1 - z0
    run = math.hypot(hx, hz)
    psi = math.atan2(-hz, hx)
    theta = math.atan2(y1 - y0, run)
    rot = q_mul(yaw_q(psi), ROT_Z(theta))
    length = math.hypot(run, y1 - y0) + 0.6
    nx, ny, nz = q_rot(rot, (0.0, 1.0, 0.0))
    cx, cy, cz = (x0 + x1) / 2 - nx * thick / 2, (y0 + y1) / 2 - ny * thick / 2, (z0 + z1) / 2 - nz * thick / 2
    solid(name, (cx, cy, cz), (length, thick, width), rot)
    base = min(y0, y1) - 0.5
    n = max(1, math.ceil(run / 2.0))
    for k in range(n):
        t0, t1 = k / n, (k + 1) / n
        top = min(y0 + (y1 - y0) * t0, y0 + (y1 - y0) * t1) - 0.05
        if top - base < 0.1:
            continue
        mx, mz = x0 + hx * (t0 + t1) / 2, z0 + hz * (t0 + t1) / 2
        solid(name, (mx, (top + base) / 2, mz), (run / n + 0.02, top - base, width - 0.02), yaw_q(psi))


def parapet(u0, v0, u1, v1, y, h=1.0, t=0.5):
    """A low stone wall along a plan segment, standing on y."""
    (x0, z0), (x1, z1) = W(u0, v0), W(u1, v1)
    length = math.hypot(x1 - x0, z1 - z0)
    psi = math.atan2(-(z1 - z0), x1 - x0)
    pos = ((x0 + x1) / 2, y + h / 2, (z0 + z1) / 2)
    solid("parapet", pos, (length + t, h, t), yaw_q(psi), collision_only=True)
    deco("box", pos, (length + t, h, t), STONE, 0.92, rot=yaw_q(psi), texture="paving")
    deco("box", (pos[0], y + h + 0.06, pos[2]), (length + t + 0.1, 0.12, t + 0.1), STONE_DARK, 0.9,
         rot=yaw_q(psi), texture="paving")


def railing(u0, v0, u1, v1, y, h=1.05):
    """An iron railing on stone posts (players cannot climb it)."""
    (x0, z0), (x1, z1) = W(u0, v0), W(u1, v1)
    length = math.hypot(x1 - x0, z1 - z0)
    psi = math.atan2(-(z1 - z0), x1 - x0)
    solid("rail", ((x0 + x1) / 2, y + h / 2, (z0 + z1) / 2), (length, h, 0.2), yaw_q(psi), collision_only=True)
    for k in (0.35, 0.95):
        deco("box", ((x0 + x1) / 2, y + k, (z0 + z1) / 2), (length, 0.05, 0.05), IRON, 0.5, 0.6,
             rot=yaw_q(psi))
    n = max(1, int(length / 3.0))
    for i in range(n + 1):
        t = i / n
        deco("box", (x0 + (x1 - x0) * t, y + h / 2, z0 + (z1 - z0) * t), (0.3, h + 0.1, 0.3), STONE, 0.9,
             rot=yaw_q(psi), texture="paving")


def lamp(u, v, y, light=False):
    x, z = W(u, v)
    deco("cylinder", (x, y + 1.7, z), (0.12, 3.4, 0.12), IRON, 0.5, 0.6)
    deco("box", (x, y + 3.55, z), (0.32, 0.45, 0.32), 0xFFE2A8, 0.4, emissive=[1.6, 1.1, 0.5])
    deco("box", (x, y + 3.85, z), (0.42, 0.1, 0.42), IRON, 0.5, 0.6)
    solid("post", (x, y + 1.7, z), (0.16, 3.4, 0.16), collision_only=True)
    if light:
        lights.append({"pos": [r4(x), r4(y + 3.5), r4(z)], "color": [1.0, 0.8, 0.55], "intensity": 6000.0,
                       "range": 12.0, "radius": 0.1})


def tree(u, v, y, kind="birch", scale=1.0, seed=0):
    x, z = W(u, v)
    scenery.append({"name": kind, "pos": [r4(x), r4(y), r4(z)], "rot": yaw_q(seed * 0.7),
                    "scale": [r4(scale)] * 3})


def crate_stack(u, v, y, seed):
    x, z = W(u, v)
    rot = yaw_q(seed * 0.37)
    solid("wood", (x, y + 0.45, z), (1.8, 0.9, 0.9), rot, collision_only=True)
    deco("box", (x, y + 0.45, z), (1.8, 0.9, 0.9), 0xB08A5A, 0.85, rot=rot, texture="planks")
    if seed % 2:
        q = yaw_q(seed * 0.37 + 0.2)
        solid("wood", (x, y + 1.25, z), (0.8, 0.7, 0.8), q, collision_only=True)
        deco("box", (x, y + 1.25, z), (0.8, 0.7, 0.8), 0xA67C4E, 0.85, rot=q, texture="planks")


def stall(u, v, y, phi, canopy):
    """A market stall: a counter, posts and a striped canopy."""
    f = Frame(u, v, phi, y)
    fbox(f, "counter", 0, 0.5, 0, 2.6, 1.0, 1.0, 0xA27A50, "planks")
    for a in (-1.25, 1.25):
        for b in (-0.45, 1.2):
            fdeco(f, "box", a, 1.25, b, 0.08, 2.5, 0.08, TIMBER, 0.85)
    for i in range(4):
        fdeco(f, "box", -1.05 + i * 0.7, 2.45, 0.38, 0.7, 0.05, 2.0, canopy if i % 2 == 0 else 0xF4EFE3, 0.9,
              local=ROT_X(-0.25))
    for i, c in enumerate((0xC8402E, 0xE2B13C, 0x6E9A3C, 0xD86A2A)):
        fdeco(f, "sphere", -0.9 + i * 0.6, 1.08, 0.1, 0.42, 0.18, 0.42, c, 0.7)


# --- Ground tiers ----------------------------------------------------------------------------

# Mid tier: the market, the clocktower and the fork.
pbox("cobble", -HALF - 6, 30, -40, 44, LOW - 0.5, MID)
# High tier: the upper courtyard across the north, and the winery terrace.
pbox("cobble", -HALF - 6, 30, 44, HALF + 6, LOW - 0.5, HIGH)
pbox("cobble", 30, 66, 4, HALF + 6, LOW - 0.5, HIGH)
pbox("cobble", 66, 72, 12.0 + 0.0, HALF + 6, LOW - 0.5, HIGH)
pbox("cobble", 72, HALF + 6, 4, HALF + 6, LOW - 0.5, HIGH)
# Low tier: the lake promenade and the river lane.
pbox("cobble", -HALF - 6, HALF + 6, -HALF - 1, -40, LOW - 0.5, LOW)
pbox("cobble", 30, HALF + 6, -40, 4, LOW - 0.5, LOW)
# Retaining walls of dressed stone over the tier edges.
for (u0, u1, v0, v1, y0, y1) in [
    (-HALF, 30, -40.03, -40.0, LOW, MID),  # mid over the promenade
    (30.0, 30.03, -40, 4, LOW, MID),  # mid over the river lane
    (-HALF, 30, 43.97, 44.0, MID, HIGH),  # high over the mid tier
    (29.97, 30.0, 4, 44, MID, HIGH),  # winery terrace over the fork
    (30, 66, 3.97, 4.0, LOW, HIGH),  # winery terrace over the river lane
    (72, HALF, 3.97, 4.0, LOW, HIGH),
]:
    (x0, z0), (x1, z1) = W(u0, v0), W(u1, v1)
    size = (max(abs(x1 - x0), 0.04), y1 - y0, max(abs(z1 - z0), 0.04))
    deco("box", ((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2), size, STONE, 0.92, texture="paving")

# Ramps. R1: the attackers' main lane up to the fork. R2: the west lane to
# the market. R3: the lower road from the fork down to the river. R4: the
# north road up through the gate arch to the upper courtyard.
ramp(5, -40.2, MID, 5, -58, LOW, 10)
ramp(-60, -40.2, MID, -60, -56, LOW, 8)
ramp(29.8, -2, MID, 48, -2, LOW, 7)
ramp(0, 20, MID, 0, 44.2, HIGH, 7)

# Stone staircases.
steps(-30, -25, -40 - 10 * TREAD, -40.0, LOW, "n", 10)  # S1: promenade up to the town hall
steps(-58, -53, 44 - 15 * TREAD, 44, MID, "n", 15)  # S2: market up to the upper courtyard
steps(30 - 15 * TREAD, 30, 16, 20, MID, "e", 15)  # S3: fork up to the winery terrace
steps(66, 72, 4, 12, LOW, "n", 25)  # S4: the steep Winery Stairs from the river lane

# Parapets and railings along every drop, open at each ramp and stair.
parapet(-HALF, -40.3, -64, -40.3, MID)
parapet(-56, -40.3, -30, -40.3, MID)
parapet(-25, -40.3, 0, -40.3, MID)
parapet(10, -40.3, 29.7, -40.3, MID)
parapet(29.7, -40.3, 29.7, -5.5, MID)
parapet(29.7, 1.5, 29.7, 4, MID)
parapet(-HALF, 44.3, -58, 44.3, HIGH)
parapet(-53, 44.3, -3.5, 44.3, HIGH)
parapet(3.5, 44.3, 30.3, 44.3, HIGH)
parapet(30.3, 44, 30.3, 20, HIGH)
parapet(30.3, 16, 30.3, 4.3, HIGH)
parapet(30.3, 4.3, 66, 4.3, HIGH)
parapet(72, 4.3, HALF, 4.3, HIGH)
for u0, u1 in ((-58.3, -58.3), (-52.7, -52.7)):
    parapet(u0, 44 - 15 * TREAD, u1, 44, MID, h=1.0 + 0.0)
for v0 in (15.7, 20.3):
    parapet(30 - 15 * TREAD, v0, 30, v0, MID)
for u0 in (-30.3, -24.7):
    parapet(u0, -40 - 10 * TREAD, u0, -40.3, LOW, h=0.9)
# The ramps' own side walls over the drop.
for v0 in (-5.8, 1.8):
    parapet(30.2, v0, 48, v0, LOW, h=1.2 + 0.0)
for u0 in (-0.3, 10.3):
    parapet(u0, -58, u0, -40.5, LOW, h=1.2)
for u0 in (-64.3, -55.7):
    parapet(u0, -56, u0, -40.5, LOW, h=1.2)

# --- The fork: the yellow house, the gate tower and the clocktower ----------------------------

# The narrow yellow half-timbered house in the fork's wedge, its gable facing
# the attackers' lane, between the upper road (west) and the lower road (east).
yf = house(11, 9.5, 90, 10, 7.5, 9.6, OCHRE, MID, roof=ROOF, shutter=SHUTTERS[0], door_side=-1)
# A little fountain-well column and railing in front of it, as at the Ploenlein.
fx, fz = W(10.5, 1.6)
solid("stone", (fx, 0.45, fz), (2.2, 0.9, 2.2), collision_only=True)
for dx, dz, sx, sz in ((1.0, 0, 0.2, 2.2), (-1.0, 0, 0.2, 2.2), (0, 1.0, 1.8, 0.2), (0, -1.0, 1.8, 0.2)):
    deco("box", (fx + dx, 0.45, fz + dz), (sx, 0.9, sz), STONE, 0.9, texture="paving")
deco("box", (fx, 0.05, fz), (1.8, 0.1, 1.8), 0x5A5E52, 0.9)
deco("cylinder", (fx, 1.6, fz - 0.95), (0.3, 2.2, 0.3), STONE_DARK, 0.9, texture="paving")
deco("sphere", (fx, 2.8, fz - 0.95), (0.42, 0.42, 0.42), 0xB89A5A, 0.5, 0.5)
fountains.append({"surface": [r4(fx), 0.75, r4(fz)], "size": [1.7, 1.7], "color": 0x4F7E8A,
                  "jets": [{"spout": [r4(fx), 1.9, r4(fz - 0.8)], "land": [r4(fx), 0.75, r4(fz - 0.2)]}]})

# The gate tower over the upper road: two piers and an arch over the ramp.
GV = 33.0  # gate centre (north)
gate_y = MID + (GV - 20) / 24.2 * (HIGH - MID)
g = Frame(0, GV, 0, 0)
for side in (-1, 1):
    fbox(g, "wall", side * 4.25, 8.0, 0, 3.5, 20.0, 7.0, CHALK, "concrete")
    fdeco(g, "box", side * 4.25, 1.2 + gate_y / 2, 0, 3.7, 2.4 + gate_y, 7.2, STONE_DARK, 0.92,
          texture="paving")
arch_bottom = gate_y + 4.6
fbox(g, "arch", 0, (18.0 + arch_bottom) / 2, 0, 5.0, 18.0 - arch_bottom, 7.0, CHALK, "concrete")
fdeco(g, "box", 0, arch_bottom + 0.2, 0, 5.2, 0.4, 7.2, STONE_DARK, 0.9, texture="paving")
for ring in range(5):
    t = (ring + 0.5) / 5 * math.pi
    fdeco(g, "box", -2.5 * math.cos(t), arch_bottom - 0.05 + 0.75 * math.sin(t), 0, 0.6, 0.55, 7.25,
          STONE_DARK, 0.9, local=ROT_Z(t - math.pi / 2), texture="paving")
# Corner quoins and a hipped-gable roof.
for sa in (-1, 1):
    for sb in (-1, 1):
        for k in range(9):
            fdeco(g, "box", sa * 6.0, 0.5 + 2.0 * k, sb * 3.5, 0.32, 0.9, 0.32 + 0.3 * (k % 2), STONE_DARK, 0.9,
                  texture="paving")
gable_roof(g, 12.0, 7.0, 18.0, CHALK, ROOF, False, overhang=0.4)
for b in (-1, 1):
    window_deco(g, 0, 13.5, b * 3.5, ("+" if b > 0 else "-") + "b", w=0.9, h=1.3, sill=True)
    window_deco(g, 0, 9.5, b * 3.5, ("+" if b > 0 else "-") + "b", w=0.7, h=1.0, sill=True)
# A lantern under the arch.
lx, lz = g.at(0, 3.6)
deco("box", (lx, arch_bottom - 0.4, lz), (0.3, 0.4, 0.3), 0xFFE2A8, 0.4, emissive=[1.6, 1.1, 0.5])
# The clock on the gate tower's south face, over the fork.
cx, cz = g.at(0, 3.56)
deco("cylinder", (cx, 15.6, cz), (1.8, 0.08, 1.8), FRAME, 0.6, rot=g.rot(ROT_X(math.pi / 2)))
deco("cylinder", (cx, 15.6, cz - 0.0), (1.95, 0.05, 1.95), 0x1E3A5F, 0.6, rot=g.rot(ROT_X(math.pi / 2)))
for k in range(12):
    t = k / 12 * 2 * math.pi
    ox, oz = g.at(0.7 * math.cos(t), 3.62)
    deco("box", (ox, 15.6 + 0.7 * math.sin(t), oz), (0.06, 0.16, 0.06), 0xC9A24A, 0.4, 0.8)
deco("box", g.vec(0, 15.85, 3.64), (0.07, 0.5, 0.04), 0x1A1A1A, 0.5, rot=g.rot())
deco("box", g.vec(0.25, 15.6, 3.64), (0.55, 0.06, 0.04), 0x1A1A1A, 0.5, rot=g.rot())

# The clocktower post (enterable): a stone tower west of the upper road
# with stairs inside up to a lookout over the fork.
CT = Frame(-10, 22, 0, MID)
CTL, CTH = 7.0, 15.0
hollow(CT, CTL, CTL, 7.75, CHALK, {
    "+a": [(0.0, 1.3, 0.0, 2.3, "door"), (-2.0, 0.9, 5.4, 6.8, "open"), (2.0, 0.9, 5.4, 6.8, "open")],
    "+b": [(-1.2, 1.2, 5.4, 6.8, "open"), (1.2, 1.2, 5.4, 6.8, "open")],
    "-b": [(0.0, 1.2, 5.4, 6.8, "open")],
    "-a": [(1.4, 1.1, 5.4, 6.8, "open")],
})
CT_IN = CTL - 2 * WALL_T
fsolid(CT, "wood", 0, -0.085, 0, CT_IN, 0.23, CT_IN, collision_only=False)
# 15 steps along the west wall, then a lookout floor at HIGH.
for i in range(15):
    top = RISE * (i + 1)
    a = -CT_IN / 2 + 0.5
    b0 = -CT_IN / 2 + TREAD * i
    fsolid(CT, "stair", a, top / 2, b0 + TREAD / 2, 1.0, top, TREAD, collision_only=False)
# The lookout floor, open over the stairwell beside the first steps.
fsolid(CT, "wood", 0.5, HIGH - 0.1, 0.9, CT_IN - 1.0, 0.2, CT_IN - 1.8, collision_only=False)
landing = -CT_IN / 2 + 15 * TREAD
fsolid(CT, "wood", -CT_IN / 2 + 0.5, HIGH - 0.1, (landing + CT_IN / 2) / 2, 1.0, 0.2, CT_IN / 2 - landing,
       collision_only=False)
fbox(CT, "ceiling", 0, 7.6, 0, CT_IN, 0.3, CT_IN, 0xEFE6D6, "concrete")
fbox(CT, "wall", 0, (CTH + 7.75) / 2, 0, CTL + 0.1, CTH - 7.75, CTL + 0.1, CHALK, "concrete")
gable_roof(CT, CTL + 0.4, CTL + 0.4, CTH, CHALK, ROOF_DARK, False, overhang=0.4)
# A slender bell turret on the ridge.
tx, ty, tz = CT.vec(0, CTH + CTL / 2 + 0.2, 0)
deco("cylinder", (tx, ty + 1.2, tz), (1.3, 2.4, 1.3), CHALK, 0.9, texture="concrete")
deco("cylinder", (tx, ty + 2.6, tz), (1.5, 0.4, 1.5), 0x33463C, 0.6, 0.3)
deco("sphere", (tx, ty + 3.3, tz), (1.1, 1.2, 1.1), 0x33463C, 0.6, 0.3)
deco("cylinder", (tx, ty + 4.4, tz), (0.08, 1.6, 0.08), 0xC9A24A, 0.4, 0.8)
for k in range(3):
    for sa in (-1, 1):
        for sb in (-1, 1):
            fdeco(CT, "box", sa * CTL / 2, 0.5 + 5 * k + 2.0, sb * CTL / 2, 0.36, 4.0, 0.36, STONE_DARK, 0.9,
                  texture="paving")
# Clock faces on the tower's south and east.
for normal in ("+b", "+a"):
    da, db = (0, 1) if normal == "+b" else (1, 0)
    rot = CT.rot(ROT_X(math.pi / 2)) if normal == "+b" else CT.rot(ROT_Z(math.pi / 2))
    for off, size, color in ((0.1, 1.9, 0x1E3A5F), (0.13, 1.5, 0xF7F2E2)):
        r = CTL / 2 + 0.05 + off
        deco("cylinder", CT.vec(da * r, 11.2, db * r), (size, 0.06, size), color, 0.6, rot=rot)
    r = CTL / 2 + 0.05 + 0.18
    deco("box", CT.vec(da * r, 11.45, db * r), (0.06, 0.55, 0.06), 0x1A1A1A, 0.5, rot=CT.rot())
    deco("box", CT.vec(da * r + db * 0.18, 11.2, db * r + da * 0.18), (0.06 + 0.3 * db, 0.06, 0.06 + 0.3 * da),
         0x1A1A1A, 0.5, rot=CT.rot())
signs.append({"pos": list(CT.vec(CTL / 2 + 0.25, 2.9, -2.0)), "yaw": r4(CT.yaw + math.pi / 2),
              "size": [2.2, 0.4], "text": "UHRTURM", "paper": 0xF2E6C8, "ink": 0x2A2A2A})

# --- The market square (bombsite A side) ------------------------------------------------------

MX, MV = -47.0, 2.0
mf = Frame(MX, MV, 0, MID)
# An octagonal stone basin with a central column and four jets.
for k in range(8):
    t = k / 8 * 2 * math.pi
    fbox(mf, "stone", 3.2 * math.cos(t), 0.45, 3.2 * math.sin(t), 2.75, 0.9, 0.4, STONE, "paving",
         local=yaw_q(-t + math.pi / 2))
fdeco(mf, "cylinder", 0, 0.02, 0, 6.4, 0.04, 6.4, 0x6C7468, 0.9)
fbox(mf, "column", 0, 1.3, 0, 0.7, 2.6, 0.7, STONE, "paving")
fdeco(mf, "cylinder", 0, 2.7, 0, 1.6, 0.25, 1.6, STONE_DARK, 0.9, texture="paving")
fdeco(mf, "cylinder", 0, 3.3, 0, 0.35, 1.2, 0.35, STONE, 0.9, texture="paving")
fdeco(mf, "sphere", 0, 4.1, 0, 0.6, 0.7, 0.6, 0xC9A24A, 0.4, 0.8)
fx, fy, fz = mf.vec(0, 0.7, 0)
jets = []
for k in range(4):
    t = k / 4 * 2 * math.pi + math.pi / 4
    sx, sz = fx + 0.5 * math.cos(t), fz + 0.5 * math.sin(t)
    jets.append({"spout": [r4(sx), 2.55, r4(sz)], "land": [r4(fx + 2.0 * math.cos(t)), 0.7, r4(fz + 2.0 * math.sin(t))]})
fountains.append({"surface": [r4(fx), 0.7, r4(fz)], "size": [4.2, 4.2], "color": 0x4A7C88, "jets": jets})
for i, (u, v, phi, c) in enumerate([(-56, -5, 10, 0xB8402E), (-52, 10, -20, 0x2E6B8A), (-38, 9, 15, 0x6E8A2E),
                                    (-40, -6, -10, 0xD8922A)]):
    stall(u, v, MID, phi, c)
for i, (u, v) in enumerate([(-58, 4), (-35, 1), (-44, -9), (-49, 12), (-28, 12), (-30, -10)]):
    crate_stack(u, v, MID, i + 3)
for u, v in ((-60, -8), (-36, 12), (-59, 13), (-34, -10)):
    lamp(u, v, MID)
tree(-62, -10, MID, "birch", 1.1, 3)
tree(-32, 14, MID, "birch", 1.0, 5)
mx, mz = W(-61.93, 2.0)
signs.append({"pos": [mx, 2.6, mz], "yaw": r4(math.pi), "size": [2.8, 0.45], "text": "MARKTPLATZ"})

# Town hall cafe (enterable, bombsite A).
th = enterable(-33, -24, 0, 18, 12, CREAM, MID, {
    "-b": [(-4.0, 1.4, 0.0, 2.4, "door"), (1.0, 1.6, 1.0, 2.4, "glass"), (5.0, 1.6, 1.0, 2.4, "glass")],
    "+b": [(-5.0, 1.6, 1.0, 2.4, "glass"), (0.0, 1.4, 0.0, 2.4, "door"), (5.0, 1.6, 1.0, 2.4, "glass")],
    "+a": [(1.5, 1.4, 0.0, 2.4, "door")],
    "-a": [(0.0, 1.2, 1.0, 2.4, "open")],
}, H=8.4, shutter=SHUTTERS[1])
for a, b in ((-5.5, -2.5), (-1.5, -2.5), (2.5, -2.5), (-5.5, 2.0), (2.5, 2.2)):
    table(th, a, b)
fbox(th, "counter", 6.6, 0.55, -1.5, 1.0, 1.1, 5.0, 0x6A4426, "wood")
fdeco(th, "box", 6.6, 1.13, -1.5, 1.15, 0.06, 5.15, 0x3A2A1E, 0.4)
for k in range(4):
    barrel(th, 8.2, 0.55, -3.4 + 1.0 * k)
signs.append({"pos": [r4(c) for c in th.vec(0, 4.3, -6.22)], "yaw": r4(th.yaw + math.pi), "size": [4.2, 0.6],
              "text": "RATHAUS CAFE", "paper": 0xF2E6C8, "ink": 0x5A2A1A})
# Outdoor cafe tables on the market side.
for a in (-7.0, 3.5):
    table(th, a, -8.5, chairs=True)

# Bakery by the west gate (enterable).
bk = enterable(-66, 24, 0, 12, 9, APRICOT, MID, {
    "+a": [(0.0, 1.3, 0.0, 2.3, "door")],
    "+b": [(2.5, 1.3, 0.0, 2.3, "door"), (-2.5, 1.4, 1.0, 2.3, "glass")],
    "-b": [(0.0, 1.2, 1.1, 2.3, "open")],
}, H=7.2, shutter=SHUTTERS[0])
fbox(bk, "counter", -2.0, 0.5, 1.5, 4.0, 1.0, 0.9, 0x8A6440, "wood")
fbox(bk, "stone", -4.8, 1.1, -2.6, 1.6, 2.2, 2.0, 0x9A8A78, "paving")  # the oven
fdeco(bk, "box", -4.0, 0.9, -2.6, 0.06, 0.6, 0.8, 0x2A1A10, 0.9, emissive=[0.9, 0.35, 0.1])
signs.append({"pos": [r4(c) for c in bk.vec(-1.5, 3.0, 4.72)], "yaw": r4(bk.yaw), "size": [2.6, 0.5],
              "text": "BAECKEREI", "paper": 0xF6E7C1, "ink": 0x6A3A1A})

# Mid-tier houses (solid).
house(-12, 8, 0, 12, 9, 7.6, SKY, MID, shutter=SHUTTERS[2])
house(-24, 22, 0, 13, 9, 8.2, ROSE, MID, shutter=SHUTTERS[1])
house(21, 10, 90, 10, 11, 8.4, CREAM, MID, shutter=SHUTTERS[3])
house(16, 26, 0, 13, 9, 7.8, SAGE, MID, shutter=SHUTTERS[0])
house(-10, -14, 90, 12, 11, 8.0, APRICOT, MID, shutter=SHUTTERS[0])
house(19, -20, 0, 14, 10, 8.4, ROSE, MID, shutter=SHUTTERS[2])
house(-68, 2, 90, 11, 12, 8.6, CREAM, MID, shutter=SHUTTERS[1])
house(-66, -20, 0, 16, 11, 8.0, SAGE, MID, shutter=SHUTTERS[3])
house(-44, 32, 0, 15, 10, 8.4, OCHRE, MID, shutter=SHUTTERS[0])
house(-25, 36, 0, 12, 9, 7.6, SKY, MID, shutter=SHUTTERS[1])
house(-48, -34, 0, 12, 9, 7.4, APRICOT, MID, shutter=SHUTTERS[2])
house(-12, -32, 90, 10, 11, 7.8, CREAM, MID, shutter=SHUTTERS[3])
house(22, -33, 0, 12, 9, 7.4, SAGE, MID, shutter=SHUTTERS[1])

# --- The upper village: courtyard, winery terrace, castle gate ---------------------------------

house(-52, 56, 0, 20, 12, 9.0, CREAM, HIGH, shutter=SHUTTERS[1])
house(-24, 60, 0, 14, 10, 8.4, ROSE, HIGH, shutter=SHUTTERS[0])
house(48, 62, 0, 15, 10, 8.4, OCHRE, HIGH, shutter=SHUTTERS[2])
house(-68, 66, 90, 14, 10, 8.0, SAGE, HIGH, shutter=SHUTTERS[3])
# The castle gatehouse towers on the north boundary.
for tu, ts, th_ in ((-6, 7.0, 15.0), (18, 6.0, 13.0)):
    tf = Frame(tu, 71.5, 0, HIGH)
    fbox(tf, "wall", 0, (th_ - 1) / 2, 0, ts, th_ + 1, ts, 0xD9CDB5, "paving")
    for a in (-ts / 2 + 0.6, 0, ts / 2 - 0.6):
        for b in (-1, 1):
            fbox(tf, "parapet", a, th_ + 0.55, b * (ts / 2 - 0.3), 1.0, 1.1, 0.6, 0xD9CDB5, "paving")
    for k in range(2):
        window_deco(tf, 0, 5.0 + 4.5 * k, -ts / 2, "-b", w=0.5, h=1.1, sill=False)
# Castle wall linking the towers, along the boundary.
pbox("wall", -HALF, HALF - 10, 75.2, 77.2, HIGH - 1, HIGH + 7.0, "paving", 0xD9CDB5)
for i in range(int(2 * HALF / 2.6) - 3):
    u = -HALF + 1.3 + i * 2.6
    if i % 2 == 0:
        pdeco("box", u, 76.2, HIGH + 7.5, 1.3, 1.0, 2.0, 0xD9CDB5, texture="paving")
# The defenders' courtyard: a linden, a well and benches.
tree(7, 64, HIGH, "birch", 1.5, 9)
wf = Frame(-12, 54, 0, HIGH)
fbox(wf, "stone", 0, 0.45, 0, 2.2, 0.9, 2.2, STONE, "paving")
for a in (-0.9, 0.9):
    fdeco(wf, "box", a, 1.8, 0, 0.18, 1.9, 0.18, TIMBER, 0.85, texture="wood")
fdeco(wf, "box", 0, 2.9, 0, 2.6, 0.12, 1.6, ROOF, 0.85, local=ROT_X(0.4), texture="roof_tile")
fdeco(wf, "box", 0, 2.9, 0, 2.6, 0.12, 1.6, ROOF, 0.85, local=ROT_X(-0.4), texture="roof_tile")
for u, v in ((-12, 48), (24, 50), (-14, 66), (30, 66)):
    lamp(u, v, HIGH)
for i, (u, v) in enumerate([(-8, 64), (22, 62), (-18, 50), (14, 48)]):
    crate_stack(u, v, HIGH, i + 11)

# Winery cellar (enterable, bombsite B).
wc = enterable(50, 21, 0, 16, 14, CHALK, HIGH, {
    "-a": [(-2.0, 1.6, 0.0, 2.5, "door"), (3.5, 1.4, 1.0, 2.4, "glass")],
    "+b": [(3.0, 1.6, 0.0, 2.5, "door")],
    "-b": [(-4.0, 1.4, 1.0, 2.4, "glass"), (4.0, 1.4, 1.0, 2.4, "glass")],
    "+a": [(0.0, 1.2, 1.0, 2.2, "open")],
}, H=8.0, roof=ROOF_OLD, shutter=SHUTTERS[3])
for a in (-5.0, -3.4, -1.8, 1.8, 3.4, 5.0):
    barrel(wc, a, 0.55, -5.2, lying=True)
for a in (-5.0, -3.4, 3.4, 5.0):
    barrel(wc, a, 1.4, -5.2, lying=True)
fbox(wc, "wood", 0, 0.75, 1.5, 2.6, 1.5, 2.6, 0x6A4426, "planks")  # wine press
fdeco(wc, "cylinder", 0, 2.1, 1.5, 0.3, 1.4, 0.3, IRON, 0.5, 0.6)
signs.append({"pos": [r4(c) for c in wc.vec(-8.2, 3.0, 0)], "yaw": r4(wc.yaw + math.pi / 2 + math.pi),
              "size": [2.6, 0.5], "text": "WEINKELLER", "paper": 0xF2E6C8, "ink": 0x5A1A2A})
# Vineyard rows on the terrace: posts, wires and vines.
for r in range(8):
    u = 36.0 + r * 3.4
    v0, v1 = 31.0, 47.0
    pbox("post", u - 0.1, u + 0.1, v0, v1, HIGH, HIGH + 1.15, visible=False)
    n = 7
    for k in range(n + 1):
        v = v0 + (v1 - v0) * k / n
        pdeco("box", u, v, HIGH + 0.75, 0.1, 1.5, 0.1, 0x6A5034, texture="wood")
    pdeco("box", u, (v0 + v1) / 2, HIGH + 1.2, 0.03, 0.03, v1 - v0, IRON, 0.5, 0.6)
    for k in range(14):
        v = v0 + 0.6 + (v1 - v0 - 1.2) * k / 13
        x, z = W(u, v)
        s = 0.9 + 0.15 * ((r * 7 + k * 3) % 5) / 4
        models.append({"name": ("shrub02", "shrub03", "shrub04")[(r + k) % 3],
                       "pos": [r4(x), HIGH, r4(z)], "rot": yaw_q((r * 13 + k * 7) % 10 * 0.6),
                       "scale": [r4(s * 0.8), r4(s * 0.9), r4(s * 0.8)]})

# --- The river lane and the lake promenade ---------------------------------------------------

inn = enterable(56, -14, 0, 16, 12, ROSE, LOW, {
    "-b": [(4.0, 1.4, 0.0, 2.4, "door"), (-1.0, 1.4, 1.0, 2.4, "glass"), (-5.0, 1.4, 1.0, 2.4, "glass")],
    "-a": [(1.0, 1.4, 0.0, 2.4, "door")],
    "+b": [(0.0, 1.2, 1.1, 2.3, "open"), (5.0, 1.2, 1.1, 2.3, "open")],
    "+a": [(0.0, 1.2, 1.1, 2.3, "open")],
}, H=8.6, shutter=SHUTTERS[0])
for a, b in ((-5.0, -2.0), (-1.0, -2.0), (-5.0, 2.0), (-1.0, 2.5)):
    table(inn, a, b)
fbox(inn, "counter", 5.0, 0.55, -1.0, 4.0, 1.1, 1.0, 0x6A4426, "wood")
for k in range(3):
    barrel(inn, 6.6, 0.55, 2.0 + 1.0 * k)
signs.append({"pos": [r4(c) for c in inn.vec(-1.5, 4.3, -6.22)], "yaw": r4(inn.yaw + math.pi), "size": [4.4, 0.6],
              "text": "GASTHAUS ZUR STIEGE", "paper": 0xF2E6C8, "ink": 0x3A2A1A})
# A hanging guild sign beside the inn door.
fdeco(inn, "box", 5.6, 3.0, -6.6, 0.06, 0.06, 1.0, IRON, 0.5, 0.6)
fdeco(inn, "cylinder", 5.6, 2.6, -7.0, 0.7, 0.05, 0.7, 0xC9A24A, 0.4, 0.8, local=ROT_X(math.pi / 2))

house(37, -27, 90, 16, 10, 7.8, SKY, LOW, shutter=SHUTTERS[1])
house(66, -32, 90, 14, 9, 7.6, CREAM, LOW, shutter=SHUTTERS[2])
# Houses facing the promenade, screening the mid tier.
house(-38, -49, 0, 16, 8, 7.0, ROSE, LOW, shutter=SHUTTERS[0])
house(-14, -48, 0, 14, 8, 7.2, OCHRE, LOW, shutter=SHUTTERS[3])
house(24, -48, 0, 14, 9, 7.4, CREAM, LOW, shutter=SHUTTERS[1])
house(-70.5, -52, 90, 8, 8, 6.6, SKY, LOW, shutter=SHUTTERS[2])
house(48, -50, 0, 12, 9, 7.2, SAGE, LOW, shutter=SHUTTERS[0])
# The lane's quay wall over the river, and the broken bridge.
railing(74.2, -40, 74.2, -3.0, LOW)
railing(74.2, 3.0, 74.2, 4.0, LOW)
for side in (-1, 1):
    pbox("stone", 74.0, 80, side * 3.0 - 0.3, side * 3.0 + 0.3, LOW, LOW + 1.0, "paving", STONE)
# A barricade of beams and a cart blocks the bridge head.
bf = Frame(72.5, 0, 90, LOW)
for k, tilt in enumerate((0.25, -0.2, 0.1)):
    fdeco(bf, "box", 0, 0.6 + 0.35 * k, 0, 5.6, 0.25, 0.25, 0x6A5034, 0.85, local=ROT_Z(tilt), texture="wood")
fsolid(bf, "wood", 0, 0.8, 0, 5.8, 1.6, 0.8)
crate_stack(71.0, -2.0, LOW, 4)
# Promenade: planters with birches, benches, lamps and the lake railing.
for i, u in enumerate((-66, -50, -30, -12, 32, 50, 64)):
    v = -64.0
    pbox("stone", u - 2.2, u + 2.2, v - 1.0, v + 1.0, LOW, LOW + 0.6, "paving", STONE)
    pbox("lawn", u - 1.9, u + 1.9, v - 0.7, v + 0.7, LOW + 0.6, LOW + 0.65)
    tree(u, v, LOW + 0.6, "birch", 1.0 + 0.1 * (i % 3), i)
for u in (-57, -38, -17, 6, 28, 48, 66):
    lamp(u, -72.5, LOW)
    f = Frame(u + 3.0, -72.2, 0, LOW)
    fbox(f, "board", 0, 0.45, 0, 1.8, 0.08, 0.5, 0x8A6440, "planks")
    fdeco(f, "box", 0, 0.8, -0.25, 1.8, 0.5, 0.06, 0x8A6440, 0.85, texture="planks")
    for a in (-0.75, 0.75):
        fdeco(f, "box", a, 0.22, 0, 0.08, 0.45, 0.45, IRON, 0.5, 0.6)
railing(-HALF, -74.0, HALF, -74.0, LOW)
sx_, sz_ = W(-3.0, -40.08)
signs.append({"pos": [sx_, -1.2, sz_], "yaw": r4(math.pi / 2),
              "size": [2.6, 0.45], "text": "SEEPROMENADE"})

# --- West gates: barricaded streets out of town ----------------------------------------------

for gv in (12.0, -8.0):
    gf = Frame(-HALF - 3.0, gv, 90, MID)
    for side in (-1, 1):
        fbox(gf, "wall", side * 3.6, 6.0, 0, 2.4, 12.0, 6.0, 0xE0D2B6, "concrete")
    fbox(gf, "arch", 0, 9.0, 0, 4.8, 6.0, 6.0, 0xE0D2B6, "concrete")
    gable_roof(gf, 9.6, 6.0, 12.0, 0xE0D2B6, ROOF, False, overhang=0.3)
    # Barricade: carts, beams and sandbags across the arch.
    for k in range(4):
        fdeco(gf, "box", 0, 0.4 + 0.55 * k, 1.5, 4.8, 0.3, 0.3, 0x6A5034, 0.85, local=ROT_Z(0.12 * (-1) ** k),
              texture="wood")
    fsolid(gf, "wood", 0, 3.0, 1.5, 4.8, 6.0, 0.8)
    for k in range(6):
        fdeco(gf, "sphere", -2.0 + 0.8 * k, 0.3, 2.5, 0.9, 0.45, 0.6, 0xA89A78, 0.95)

# --- Bounds ----------------------------------------------------------------------------------

for (x, z, sx, sz) in [(-HALF - 0.5, 0, 1, 2 * HALF + 2), (HALF + 0.5, 0, 1, 2 * HALF + 2),
                       (0, -HALF - 0.5, 2 * HALF + 2, 1), (0, HALF + 0.5, 2 * HALF + 2, 1)]:
    solid("wall", (x, 20, z), (sx, 50, sz), collision_only=True)

# --- Scenic backdrop: cliffs, river, lake and the town beyond ---------------------------------


def smoothstep(e0, e1, x):
    t = min(1.0, max(0.0, (x - e0) / (e1 - e0)))
    return t * t * (3 - 2 * t)


def river_u(v):
    return 98.0 + 9.0 * math.sin(v / 34.0 + 0.4) + 4.0 * math.sin(v / 13.0)


def height(u, v):
    """Ground beyond the village. Inside the bounds it lies just under the
    low tier; the tiers themselves are solids."""
    inside = max(abs(u), abs(v)) <= HALF + 1
    if inside:
        return LOW - 0.6
    h = 0.0
    # Hills of the far countryside.
    h += 5.0 * math.sin(u / 23.0) * math.cos(v / 31.0) + 3.0 * math.cos(u / 11.0 + v / 17.0)
    # North: forested cliffs climbing to the castle hill.
    if v > HALF:
        h = HIGH - 1 + 32.0 * smoothstep(HALF + 2, HALF + 40, v) + 0.25 * h
    # West: the old town continues at the mid tier.
    elif u < -HALF:
        h = MID - 0.6 + smoothstep(-HALF - 50, -HALF - 90, u) * (6.0 + h)
    # East: a river gorge, and wooded slopes on the far bank.
    if u > HALF:
        d = u - river_u(v)
        bank = LOW - 0.6 if d < 0 else LOW + 2 + smoothstep(8, 40, d) * (14.0 + h)
        bed = LOW - 6.0
        h_e = bed + (bank - bed) * smoothstep(5.0, 14.0, abs(d))
        if v > HALF:
            h_e = max(h_e, HIGH - 1 + 30.0 * smoothstep(HALF + 2, HALF + 40, v) * smoothstep(5, 30, abs(d)))
        h = h_e
    # South: the lake, with a far shore of hills.
    if v < -HALF:
        lake = LOW - 7.0
        far = LOW + 4 + smoothstep(-HALF - 110, -HALF - 150, v) * (12.0 + h)
        h_s = lake + (far - lake) * smoothstep(-HALF - 90, -HALF - 120, v)
        h_s = min(h_s, LOW - 0.6 + (lake - LOW + 0.6) * smoothstep(-HALF, -HALF - 4, v)) \
            if v > -HALF - 20 else h_s
        h = min(h, h_s) if u > HALF else h_s
    return h


WATER_Y = LOW - 1.6
# River and lake surfaces: still, dark water.
lx_, lz_ = W(0, -HALF - 90)
deco("box", (lx_, WATER_Y, lz_), (180, 0.04, 2 * EDGE), 0x2C4A52, 0.05, 0.1, opacity=0.9)
for k in range(12):
    v0, v1 = -EDGE + k * 2 * EDGE / 12, -EDGE + (k + 1) * 2 * EDGE / 12
    vm = (v0 + v1) / 2
    um = river_u(vm)
    x, z = W(um, vm)
    ang = math.atan2(river_u(v1) - river_u(v0), v1 - v0)
    deco("box", (x, WATER_Y, z), (v1 - v0 + 4, 0.04, 26.0), 0x2E5058, 0.05, 0.1, rot=yaw_q(-ang), opacity=0.9)
# The collapsed bridge: the near arch and the far abutment, its middle gone.
for (u0, u1, top) in ((74.0, 86.0, LOW + 0.0), (108.0, 124.0, LOW + 0.0)):
    pdeco("box", (u0 + u1) / 2, 0, top - 0.4, u1 - u0, 0.8, 6.0, STONE, texture="paving")
    for side in (-1, 1):
        pdeco("box", (u0 + u1) / 2, side * 2.9, top + 0.5, u1 - u0, 1.0, 0.4, STONE, texture="paving")
for uc in (84.0, 112.0):
    pdeco("box", uc, 0, LOW - 4.5, 3.0, 8.0, 6.4, STONE_DARK, texture="paving")
for k, (du, dy, dv, rot) in enumerate(((88.5, -2.2, 0.8, 0.4), (91, -3.5, -1.2, -0.6), (105, -3.0, 0.5, 0.8),
                                       (95, -4.2, 1.6, 0.2))):
    pdeco("box", du, dv, LOW + dy, 3.0, 1.0, 2.2, STONE_DARK, texture="paving",
          rot=q_mul(yaw_q(rot), ROT_Z(0.35 * (-1) ** k)))
# The old town west of the gates, and roofs across the river.
for (u, v, phi, L, D, H, c) in [(-88, 30, 0, 14, 10, 9, CREAM), (-90, 2, 90, 12, 10, 8.5, ROSE),
                                (-86, -26, 0, 16, 10, 9, OCHRE), (-104, 16, 90, 14, 10, 10, SKY),
                                (-102, -12, 0, 14, 9, 8.5, SAGE), (-92, 52, 0, 12, 9, 8.5, APRICOT)]:
    house(u, v, phi, L, D, H, c, MID, timbered=False, detail=False)
for (u, v, phi, L, D, H, c) in [(140, -30, 90, 12, 9, 8, CREAM), (146, 10, 0, 14, 9, 8, ROSE),
                                (138, 40, 90, 12, 9, 8, OCHRE)]:
    house(u, v, phi, L, D, H, c, height(u, v) + 0.3, timbered=False, chimney=False, detail=False)
# The castle on the hill above the cliffs.
for (u, v, s, h) in [(-30, 118, 9, 22), (10, 122, 12, 28), (46, 116, 9, 20)]:
    cf = Frame(u, v, 0, height(u, v) - 1)
    fdeco(cf, "box", 0, h / 2, 0, s, h, s, 0xD3C6AE, texture="paving")
    gable_roof(cf, s + 0.4, s + 0.4, h, 0xD3C6AE, ROOF_DARK, False, overhang=0.4)
pdeco("box", 8, 120, height(8, 120) + 7, 80, 14, 3, 0xD3C6AE, texture="paving")
# Forests: firs on the cliffs and the far banks.
rnd = 748
placed = 0
while placed < 260:
    rnd = (rnd * 1103515245 + 12345) % 2 ** 31
    u = -EDGE + 8 + ((rnd >> 8) % 10000) / 10000 * (2 * EDGE - 16)
    rnd = (rnd * 1103515245 + 12345) % 2 ** 31
    v = -EDGE + 8 + ((rnd >> 8) % 10000) / 10000 * (2 * EDGE - 16)
    north = v > HALF + 4 and not (-40 < u < 56 and v > 108)
    east = u > river_u(v) + 10
    south = v < -HALF - 115
    if not (north or east or south):
        continue
    s = 0.9 + ((rnd >> 3) % 100) / 160
    tree(u, v, height(u, v) - 0.2, "fir" if (rnd >> 5) % 3 else "pine", s, rnd % 9)
    placed += 1
# Reeds along the river and the lake shore.
for k in range(60):
    v = -HALF + k * 2.4
    u = river_u(v) - 8.0 - (k % 3)
    x, z = W(u, v)
    scenery.append({"name": "tall_grass", "pos": [r4(x), r4(height(u, v)), r4(z)], "rot": yaw_q(k * 0.9),
                    "scale": [1.2, 1.4, 1.2]})

# --- Spawns and the day ---------------------------------------------------------------------

spawns = []
for (u, v) in ((-2, 56), (16, 56)):  # defenders, north (Gold, -X), facing south
    x, z = W(u, v)
    spawns.append({"pos": [r4(x), r4(z)], "yaw": r4(-math.pi / 2)})
for (u, v) in ((-2, -66), (16, -66)):  # attackers, south (Blue, +X), facing north
    x, z = W(u, v)
    spawns.append({"pos": [r4(x), r4(z)], "yaw": r4(math.pi / 2)})

for sg in signs:
    sg["pos"] = [r4(c) for c in sg["pos"]]
    sg["yaw"] = r4(math.atan2(math.sin(sg["yaw"]), math.cos(sg["yaw"])))
for d in doors:
    d["yaw"] = r4(math.atan2(math.sin(d["yaw"]), math.cos(d["yaw"])))

CELL = 2.0
N = int(2 * EDGE / CELL) + 1
heights = []
for row in range(N):
    zz = -EDGE + row * CELL
    for col in range(N):
        xx = -EDGE + col * CELL
        heights.append(round(height(-zz, -xx), 2))

m = {
    "schema": 2,
    "id": "waldau",
    "spawns": spawns,
    "solids": solids,
    "scenery": scenery,
    "decorations": decorations,
    "lights": lights,
    "models": models,
    "terrain": {"origin": [-EDGE, -EDGE], "cell_size": CELL, "cols": N, "rows": N, "heights": heights,
                "texture": "soil", "color": 0xC8D8A0, "uv_scale": 6.0},
    "environment": {"fog_color": 0xC9D7E2, "fog_start": 140.0, "fog_end": 620.0},
    "doors": doors,
    "windows": windows,
    "fountains": fountains,
    "signs": signs,
}
OUT.write_text(json.dumps(m, separators=(",", ":")) + "\n")
print(f"solids {len(solids)} decorations {len(decorations)} scenery {len(scenery)} models {len(models)} "
      f"lights {len(lights)} doors {len(doors)} windows {len(windows)} signs {len(signs)} "
      f"bytes {OUT.stat().st_size}")
