#!/usr/bin/env python3
"""Generate assets/maps/temple.map.json, the overgrown temple garden (#750).

Run from the repository root: python3 scripts/make-temple-map.py

A 150 x 150 m springtime bamboo garden round an open-sided temple
pavilion, inside a 100 m backdrop of misty mountains, cherry blossom and
distant pagodas. The layout follows the issue's "Untamed Pavilion" plan:

* the pavilion stands at the exact centre (the Hamburger Hill zone) on a
  raised stone base with steps on all four sides, thick cedar pillars, a
  creaking plank deck and a two-tier tiled roof, and no walls at all;
* bamboo groves (visual only: rounds pass through) and weeping cherries
  half hide the clearing;
* a stream meanders north to south down the west side, wadeable at a
  slow, splashing pace, with two quiet moss-grown footbridges;
* mossy boulders, fallen logs, stone lanterns and the pillars are the hard
  cover; stepping stones, ferns and wildflowers mark the old paths;
* the defenders (Gold) spawn in the north behind temple ruins, the
  attackers (Blue) in the south behind an overgrown torii; each team has
  two reserve garden pockets east and west that the server opens when
  both of its own spawns are under threat.

Plan coordinates are metres east (u) and north (v) of the centre. The game
splits team halves along world X, so the plan's north becomes world -X:
world x = -v and z = -u.
"""
import json
import math
from pathlib import Path

OUT = Path("assets/maps/temple.map.json")
solids, decorations, scenery, models, lights = [], [], [], [], []
falls = []  # canopies dropping petals (#758)

HALF = 75.0  # playable half-width
EDGE = 175.0  # terrain half-width: a 100 m backdrop beyond the bounds

MOSS = 0xA9C48A  # mossy ground (soil texture)
STONE = 0xC9CEBF  # grey-green weathered stone (paving texture)
STONE_MOSS = 0x9DAE86
CEDAR = 0x9A5A3C  # weathered cedar (wood texture)
CEDAR_DARK = 0x6A3E2C
DECK = 0xB58A62  # plank deck
VERMILION = 0xC8452E  # torii lacquer
BLOSSOM = (0xF7C6D4, 0xF2B0C4, 0xFBDDE6, 0xEFA3BB)
BARK = 0x4E3A30
# Bamboo carries its colour in its textures (#767): the culm's nodes and
# fibres, the leaf cards' lance-shaped leaves. These tints only vary it.
BAMBOO = (0xFFFFFF, 0xEEF4DE, 0xF8F0D0, 0xDDE8CC)
BAMBOO_LEAF = (0xFFFFFF, 0xE4EED8, 0xF4F4DC)
INTERNODE = 0.32  # metres between bamboo nodes
FLOWERS = (0xFFFFFF, 0xFFE36A, 0xB48AE0, 0xF6A6C8, 0xFFB65C)
WATER_FLOOR = -0.45  # the stream bed you wade on
WATER_SURFACE = -0.12

# --- Geometry helpers (shared with make-waldau-map.py) --------------------------------------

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
        if "repeats" in extra:
            d["texture_repeats"] = [r4(v) for v in extra["repeats"]]
        else:
            p = PERIOD[texture]
            d["texture_repeats"] = [r4(max(v / p, 0.05)) for v in size]
    if "sway" in extra:
        # Soft growth a passing round sets swaying (#758).
        d["sway"] = extra["sway"]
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



def rand_stream(seed):
    """A small deterministic LCG, so the map regenerates byte for byte."""
    state = [seed]

    def nxt():
        state[0] = (state[0] * 1103515245 + 12345) % 2 ** 31
        return ((state[0] >> 8) % 100000) / 100000

    return nxt


def smoothstep(e0, e1, x):
    t = min(1.0, max(0.0, (x - e0) / (e1 - e0)))
    return t * t * (3 - 2 * t)


def stream_u(v):
    """Centre line of the western stream, winding north to south."""
    return -48.0 + 7.0 * math.sin(v / 16.0 + 0.5) + 3.5 * math.sin(v / 6.5)


STREAM_HALF = 2.6  # half-width of the wadeable bed


def ridge(u, v):
    """Mountain height in the backdrop."""
    e = max(abs(u), abs(v)) - HALF
    if e <= 0:
        return 0.0
    bank = 7.0 * smoothstep(0.0, 9.0, e)  # the steep mossy embankment
    rise = 55.0 * smoothstep(14.0, 100.0, e) ** 1.3
    wobble = 1 + 0.35 * math.sin(u / 21.0 + 1.3) * math.cos(v / 27.0) + 0.2 * math.sin((u - v) / 13.0)
    return bank + rise * wobble


def height(u, v):
    """Mossy ground. Inside the bounds it rolls gently above the stream
    surface; the pavilion clearing and the spawns are level."""
    h = 0.62 + 0.3 * math.sin(u / 13.0) * math.cos(v / 17.0) + 0.22 * math.sin((u + v) / 9.0)
    # Level the pavilion clearing and the spawn courts.
    h *= smoothstep(15.0, 24.0, math.hypot(u, v))
    for su, sv in SPAWN_PLAN + POCKET_PLAN:
        h = h * smoothstep(5.0, 11.0, math.hypot(u - su, v - sv)) + 0.3 * (1 - smoothstep(5.0, 11.0, math.hypot(u - su, v - sv)))
    h += ridge(u, v)
    # The stream: a bed below the water, its valley widening into the hills.
    d = abs(u - stream_u(v))
    e = max(0.0, abs(v) - HALF)
    valley = STREAM_HALF + 2.4 + 0.5 * e
    c = 1 - smoothstep(STREAM_HALF - 0.2, valley, d)
    bed = WATER_FLOOR - 0.45
    h = h * (1 - c) + bed * c
    return h


SPAWN_PLAN = [(-8.0, 67.0), (14.0, 67.0), (-8.0, -67.0), (14.0, -67.0)]
# Reserve pockets: Gold's in the north half, Blue's in the south half.
POCKET_PLAN = [(62.0, 30.0), (-67.0, 30.0), (62.0, -30.0), (-67.0, -30.0)]


def ground(u, v):
    return height(u, v)


# --- Props ------------------------------------------------------------------------------------


def hip_tier(cx, cz, y0, half0, y1, half1, color, thick=0.22, texture="roof_tile"):
    """Four sloped roof slabs from an eave square of half-width half0 at y0
    up to a square of half-width half1 at y1 (world-aligned)."""
    run, rise = half0 - half1, y1 - y0
    theta = math.atan2(rise, run)
    slope = math.hypot(run, rise) + 0.35
    mid, ym = (half0 + half1) / 2, (y0 + y1) / 2
    for sx, sz, rot in ((1, 0, ROT_Z(-theta)), (-1, 0, ROT_Z(theta)), (0, 1, ROT_X(theta)), (0, -1, ROT_X(-theta))):
        size = (slope, thick, 2 * half0 + 0.3) if sx else (2 * half0 + 0.3, thick, slope)
        deco("box", (cx + sx * mid, ym, cz + sz * mid), size, color, 0.6, rot=rot, texture=texture)


def cylinder_between(p0, p1, d, color, rough=0.85, texture=None, **extra):
    """A cylinder decoration from point p0 to p1 (world)."""
    dx, dy, dz = p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]
    length = math.sqrt(dx * dx + dy * dy + dz * dz)
    # Rotate +Y onto the segment: about the axis Y x dir.
    nx, ny, nz = dx / length, dy / length, dz / length
    ax, az = nz, -nx  # cross((0,1,0), n) = (nz, 0, -nx)
    s = math.hypot(ax, az)
    if s < 1e-6:
        rot = IDENTITY
    else:
        rot = axis_q((ax / s, 0.0, az / s), math.atan2(s, ny))
    mid = ((p0[0] + p1[0]) / 2, (p0[1] + p1[1]) / 2, (p0[2] + p1[2]) / 2)
    deco("cylinder", mid, (d, length, d), color, rough, rot=rot, texture=texture, **extra)


def boulder(u, v, s, seed):
    """A mossy boulder: hard cover."""
    r = rand_stream(seed)
    y = ground(u, v)
    x, z = W(u, v)
    yaw = yaw_q(r() * 6.28)
    deco("sphere", (x, y + 0.32 * s, z), (1.5 * s, 1.0 * s, 1.2 * s), STONE, 0.95, rot=yaw, texture="paving")
    deco("sphere", (x + 0.15 * s, y + 0.62 * s, z - 0.1 * s), (1.05 * s, 0.45 * s, 0.85 * s), STONE_MOSS, 1.0,
         rot=yaw, texture="soil")
    solid("stone", (x, y + 0.36 * s - 0.2, z), (1.0 * s, 0.72 * s + 0.4, 0.8 * s), yaw, collision_only=True)


def fallen_log(u, v, phi, length, d=0.8):
    """A fallen trunk lying on the moss: hard cover to crouch behind."""
    x, z = W(u, v)
    y = ground(u, v) + d / 2 - 0.08
    psi = math.radians(90.0 + phi)
    rot = q_mul(yaw_q(psi), ROT_Z(math.pi / 2))
    deco("cylinder", (x, y, z), (d, length, d), BARK, 0.95, rot=rot, texture="wood")
    solid("trunk", (x, y, z), (length, d * 0.9, d * 0.9), yaw_q(psi), collision_only=True)
    # A moss stripe along the top and a broken stub of a branch.
    deco("box", (x, y + d * 0.42, z), (length * 0.8, 0.06, d * 0.5), STONE_MOSS, 1.0, rot=yaw_q(psi),
         texture="soil")


def lantern(u, v, light=False, y=None):
    """A stone toro lantern."""
    x, z = W(u, v)
    y = ground(u, v) if y is None else y
    deco("box", (x, y + 0.15, z), (0.8, 0.3, 0.8), STONE, texture="paving")
    deco("cylinder", (x, y + 0.75, z), (0.32, 0.9, 0.32), STONE, texture="paving")
    deco("box", (x, y + 1.25, z), (0.6, 0.12, 0.6), STONE, texture="paving")
    deco("box", (x, y + 1.52, z), (0.48, 0.42, 0.48), 0xFFE6B0, 0.5, emissive=[1.4, 0.9, 0.4])
    deco("box", (x, y + 1.82, z), (0.95, 0.16, 0.95), STONE_MOSS, texture="paving")
    deco("sphere", (x, y + 2.0, z), (0.3, 0.26, 0.3), STONE, texture="paving")
    solid("stone", (x, y + 1.0, z), (0.6, 2.0, 0.6), collision_only=True)
    if light:
        lights.append({"pos": [r4(x), r4(y + 1.55), r4(z)], "color": [1.0, 0.78, 0.5], "intensity": 3500.0,
                       "range": 9.0, "radius": 0.1})


def cherry(u, v, seed, scale=1.0, weeping=False, collide=True, petals=True):
    """A cherry tree in full blossom. The trunk stops bullets; the blossom
    only hides."""
    r = rand_stream(seed)
    x, z = W(u, v)
    y = ground(u, v)
    trunk_h = (2.4 if weeping else 2.8) * scale
    cylinder_between((x, y - 0.2, z), (x + 0.2 * scale, y + trunk_h, z - 0.1 * scale), 0.42 * scale, BARK,
                     0.95, texture="wood")
    if collide:
        solid("trunk", (x, y + trunk_h / 2, z), (0.45 * scale, trunk_h, 0.45 * scale), collision_only=True)
    top = (x + 0.2 * scale, y + trunk_h, z - 0.1 * scale)
    for k in range(3):
        a = r() * 6.28
        reach = (2.2 + r()) * scale
        tip = (top[0] + math.cos(a) * reach, top[1] + (0.4 if weeping else 1.4) * scale, top[2] + math.sin(a) * reach)
        cylinder_between(top, tip, 0.2 * scale, BARK, 0.95, texture="wood")
    n = 7 if weeping else 6
    for k in range(n):
        a = k / n * 6.28 + r()
        rr = (1.2 + 1.6 * r()) * scale
        cy = top[1] + ((0.9 + 0.7 * r()) if weeping else (1.0 + 1.4 * r())) * scale
        s = ((1.7 + 0.9 * r()) if weeping else (2.2 + 1.4 * r())) * scale
        deco("sphere", (top[0] + math.cos(a) * rr, cy, top[2] + math.sin(a) * rr), (s, s * 0.75, s),
             BLOSSOM[k % 4], 0.8)
    if weeping:
        # Drooping strands of blossom hanging almost to the ground.
        for k in range(16):
            a = k / 16 * 6.28 + 0.3 * r()
            rr = (2.2 + 0.9 * r()) * scale
            hang = (1.4 + 0.8 * r()) * scale
            deco("box", (top[0] + math.cos(a) * rr, top[1] + 0.9 * scale - hang / 2, top[2] + math.sin(a) * rr),
                 (0.1, hang, 0.1), BLOSSOM[(k + 1) % 4], 0.85, rot=yaw_q(a), sway="hang")
    if petals:
        # Petals drift down under the canopy (#758).
        falls.append({"pos": [r4(top[0]), r4(y), r4(top[2])], "radius": r4(2.6 * scale),
                      "height": r4(trunk_h + 0.6 * scale)})
        for k in range(8):
            a, rr = r() * 6.28, 0.8 + 3.2 * r()
            pu, pv = u + math.cos(a) * rr, v + math.sin(a) * rr
            px, pz = W(pu, pv)
            deco("box", (px, ground(pu, pv) + 0.02, pz), (0.25 + 0.3 * r(), 0.02, 0.2 + 0.3 * r()), BLOSSOM[k % 4], 0.9,
                 rot=yaw_q(a))


def culm(p0, p1, d, color):
    """A bamboo stalk: the culm texture once round it and one internode
    every INTERNODE metres along it, so its nodes show (#767)."""
    length = math.dist(p0, p1)
    cylinder_between(p0, p1, d, color, 0.55, texture="bamboo", repeats=(1, max(1, round(length / INTERNODE)), 1),
                     sway="stem")


def leaf_sprays(tip, a, k):
    """Drooping sprays of narrow leaves down the top of a bamboo stalk: thin
    cut-out cards hung from the stalk, each turned outwards and tipped a
    little so they also read from below (#767)."""
    for j, drop in enumerate((0.3, 1.2, 2.2)):
        side = a + j * 2.1 + k
        size = 1.5 - 0.15 * j
        tilt = (0.35 + 0.1 * ((k + j) % 3)) * (1 if (k + j) % 2 else -1)
        top = (tip[0] + 0.1 * math.cos(side), tip[1] - drop, tip[2] + 0.1 * math.sin(side))
        rot = q_mul(yaw_q(-side), axis_q((1, 0, 0), tilt))
        # The spray's twig starts at the top centre of the card and arches
        # outwards, so the card hangs from the stalk by that edge.
        down = q_rot(rot, (0.0, -size / 2, 0.0))
        deco("box", (top[0] + down[0], top[1] + down[1], top[2] + down[2]),
             (size, size, 0.01), BAMBOO_LEAF[(k + j) % 3], 0.75, rot=rot, texture="bamboo_leaf",
             repeats=(1, 1, 1), sway="hang")


def bamboo_grove(u, v, radius, count, seed, keep=lambda u, v: True):
    """A clump of bamboo: decorations only, so bullets pass through and
    the stalks hide rather than protect."""
    r = rand_stream(seed)
    placed = 0
    tries = 0
    while placed < count and tries < count * 4:
        tries += 1
        a, rr = r() * 6.28, radius * math.sqrt(r())
        su, sv = u + math.cos(a) * rr, v + math.sin(a) * rr
        if not keep(su, sv):
            continue
        x, z = W(su, sv)
        y = ground(su, sv) - 0.1
        h = 6.5 + 5.0 * r()
        lean = 0.12 * (r() - 0.5)
        tip = (x + math.cos(a) * h * lean, y + h, z + math.sin(a) * h * lean)
        culm((x, y, z), tip, 0.07 + 0.05 * r(), BAMBOO[placed % 4])
        if placed % 2 == 0:
            leaf_sprays(tip, a, placed)
        placed += 1
    return placed


def flowers(u, v, seed, n=5):
    r = rand_stream(seed)
    c = FLOWERS[seed % len(FLOWERS)]
    for _ in range(n):
        a, rr = r() * 6.28, 0.9 * r()
        fu, fv = u + math.cos(a) * rr, v + math.sin(a) * rr
        x, z = W(fu, fv)
        s = 0.14 + 0.1 * r()
        deco("sphere", (x, ground(fu, fv) + 0.35 + 0.25 * r(), z), (s, s * 0.7, s), c, 0.8, sway="stem")


def plant(name, u, v, s, seed):
    x, z = W(u, v)
    models.append({"name": name, "pos": [r4(x), r4(ground(u, v)), r4(z)], "rot": yaw_q(seed * 0.73),
                   "scale": [r4(s)] * 3})


def grass(name, u, v, s, seed):
    x, z = W(u, v)
    scenery.append({"name": name, "pos": [r4(x), r4(ground(u, v)), r4(z)], "rot": yaw_q(seed * 0.91),
                    "scale": [r4(s), r4(s * 1.2), r4(s)]})


def stepping_stone(u, v, seed):
    r = rand_stream(seed)
    x, z = W(u, v)
    s = 0.7 + 0.35 * r()
    deco("cylinder", (x, ground(u, v) + 0.03, z), (s, 0.12, s * (0.8 + 0.2 * r())), STONE, 0.95,
         rot=yaw_q(r() * 6.28), texture="paving")


# --- The pavilion (exact centre: the Hamburger Hill zone) ------------------------------------

BASE_H = 1.2
BASE_HALF = 9.0
DECK_HALF = 8.2
DECK_TOP = BASE_H + 0.03  # planks sit proud of the stone rim
PILLAR_TOP = 5.4
PILLAR_GRID = (-7.0, -2.35, 2.35, 7.0)

# Raised stone foundation, with a mossy skirt.
solid("stone", (0, BASE_H / 2 - 0.25, 0), (2 * BASE_HALF, BASE_H + 0.5, 2 * BASE_HALF), collision_only=True)
deco("box", (0, BASE_H / 2 - 0.25, 0), (2 * BASE_HALF, BASE_H + 0.5, 2 * BASE_HALF), STONE, 0.95, texture="paving")
deco("box", (0, BASE_H + 0.005, 0), (2 * BASE_HALF + 0.12, 0.02, 2 * BASE_HALF + 0.12), STONE_MOSS, 1.0,
     texture="soil")
# The creaking plank deck.
solid("wood", (0, DECK_TOP - 0.05, 0), (2 * DECK_HALF, 0.1, 2 * DECK_HALF), collision_only=True)
deco("box", (0, DECK_TOP - 0.05, 0), (2 * DECK_HALF, 0.1, 2 * DECK_HALF), DECK, 0.8, texture="planks")
# Steps up on all four sides (rises of 0.3 under the 0.36 m step height).
for side in range(4):
    for i in range(4):
        top = 0.3 * (i + 1)
        depth = 0.36 * (4 - i)
        out = BASE_HALF + depth / 2
        if side < 2:  # world +-x
            sx = 1 if side == 0 else -1
            pos, size = (sx * out, top / 2 - 0.2, 0), (depth, top + 0.4, 6.0)
        else:
            sz = 1 if side == 2 else -1
            pos, size = (0, top / 2 - 0.2, sz * out), (6.0, top + 0.4, depth)
        solid("stair", pos, size, collision_only=True)
        deco("box", pos, size, STONE, 0.95, texture="paving")
# Thick cedar pillars: hard cover all round, and none of them walls.
for a in PILLAR_GRID:
    for b in PILLAR_GRID:
        outer = abs(a) == 7.0 or abs(b) == 7.0
        inner = abs(a) == 2.35 and abs(b) == 2.35
        if not (outer or inner):
            continue
        h = PILLAR_TOP - DECK_TOP
        solid("timber", (a, DECK_TOP + h / 2, b), (0.7, h, 0.7), collision_only=True)
        deco("cylinder", (a, DECK_TOP + h / 2, b), (0.72, h, 0.72), CEDAR, 0.85, texture="wood")
        deco("cylinder", (a, DECK_TOP + 0.12, b), (0.95, 0.24, 0.95), STONE, 0.95, texture="paving")
# Tie beams and the bracket course under the eaves.
for s in (-7.0, 7.0):
    deco("box", (s, PILLAR_TOP - 0.25, 0), (0.45, 0.5, 14.9), CEDAR_DARK, 0.85, texture="wood")
    deco("box", (0, PILLAR_TOP - 0.25, s), (14.9, 0.5, 0.45), CEDAR_DARK, 0.85, texture="wood")
    deco("box", (s, PILLAR_TOP - 1.0, 0), (0.3, 0.3, 14.4), VERMILION, 0.8)
    deco("box", (0, PILLAR_TOP - 1.0, s), (14.4, 0.3, 0.3), VERMILION, 0.8)
for s in (-2.35, 2.35):
    deco("box", (s, PILLAR_TOP - 0.25, 0), (0.4, 0.45, 14.9), CEDAR_DARK, 0.85, texture="wood")
    deco("box", (0, PILLAR_TOP - 0.25, s), (14.9, 0.45, 0.4), CEDAR_DARK, 0.85, texture="wood")
# The two-tier tiled roof: solid, so grenades lobbed high bounce off it.
solid("roof", (0, PILLAR_TOP + 0.3, 0), (21.0, 0.6, 21.0), collision_only=True)
solid("roof", (0, PILLAR_TOP + 1.6, 0), (12.0, 2.0, 12.0), collision_only=True)
solid("roof", (0, PILLAR_TOP + 3.6, 0), (7.0, 2.0, 7.0), collision_only=True)
deco("box", (0, PILLAR_TOP + 0.05, 0), (15.0, 0.1, 15.0), CEDAR_DARK, 0.9, texture="planks")  # ceiling
# The two tile courses, their joined hips, the eaves and the finial all
# share one roof model. Its origin is the centre of the pavilion ceiling.
models.append({"name": "pavilion_roof", "pos": [0, PILLAR_TOP, 0],
               "rot": IDENTITY, "scale": [1, 1, 1]})
# The altar, an incense bowl and a bronze bell under the roof.
solid("stone", (0, DECK_TOP + 0.5, 0), (1.8, 1.0, 1.1), collision_only=True)
deco("box", (0, DECK_TOP + 0.5, 0), (1.8, 1.0, 1.1), STONE, 0.9, texture="paving")
deco("cylinder", (0, DECK_TOP + 1.12, 0), (0.6, 0.25, 0.6), 0x6A5A3A, 0.4, 0.7)
deco("cylinder", (0, PILLAR_TOP - 1.4, 4.7), (0.06, 1.4, 0.06), 0x3A3A3A, 0.6, 0.5)
deco("cylinder", (0, PILLAR_TOP - 2.4, 4.7), (0.9, 1.2, 0.9), 0x6C5A2E, 0.35, 0.85)
# Stone lanterns at the corners of the clearing.
for (u, v) in ((13.5, 13.5), (-13.5, 13.5), (13.5, -13.5), (-13.5, -13.5)):
    lantern(u, v, light=True)
# Weeping cherries frame the clearing and half hide the pavilion.
for k, (u, v) in enumerate(((17.0, 6.0), (-16.0, -7.0), (6.5, -18.0), (-7.0, 17.5))):
    cherry(u, v, 900 + k, 1.05, weeping=True)

# --- The western stream -----------------------------------------------------------------------

# One sunken wading floor under the whole stream band: the rolling moss is
# above it everywhere except in the bed, so only the bed reads as water.
WU0, WU1 = -64.0, -32.0
x0, z0 = W(WU0, -HALF - 1)
x1, z1 = W(WU1, HALF + 1)
solid("water", ((x0 + x1) / 2, WATER_FLOOR - 0.3, (z0 + z1) / 2), (abs(x1 - x0), 0.6, abs(z1 - z0)), color=0x3A4A36)
x0, z0 = W(WU0, -EDGE)
x1, z1 = W(WU1, EDGE)
deco("box", ((x0 + x1) / 2, WATER_SURFACE, (z0 + z1) / 2), (abs(x1 - x0), 0.04, abs(z1 - z0)), 0x3E6A66, 0.05,
     0.1, opacity=0.82)


def footbridge(v, seed):
    """A low arched footbridge of moss-grown planks: dry, quiet and quick,
    but in the open. Its deck runs from bank to bank in short treads, each
    an easy step from the last."""
    uc = stream_u(v)
    span = 2 * (STREAM_HALF + 3.4)
    gw, ge = ground(uc - span / 2, v), ground(uc + span / 2, v)
    n = 9
    for k in range(n):
        a0, a1 = -span / 2 + k * span / n, -span / 2 + (k + 1) * span / n
        t = (k + 0.5) / n
        top = gw + (ge - gw) * t + 0.45 * math.sin(math.pi * t) + 0.08
        u0, u1 = uc + a0, uc + a1
        x0, z0 = W(u0, v - 1.1)
        x1, z1 = W(u1, v + 1.1)
        pos = ((x0 + x1) / 2, top - 0.25, (z0 + z1) / 2)
        size = (abs(x1 - x0), 0.5, abs(z1 - z0) + 0.02)
        solid("bank", pos, size, collision_only=True)
        deco("box", pos, size, 0x9A8466, 0.9, texture="planks")
    rail_y = max(gw, ge) + 0.6
    for side in (-1.1, 1.1):
        x0, z0 = W(uc - span / 2, v + side)
        x1, z1 = W(uc + span / 2, v + side)
        solid("rail", ((x0 + x1) / 2, rail_y, (z0 + z1) / 2), (0.15, 1.6, abs(z1 - z0)), collision_only=True)
        deco("box", ((x0 + x1) / 2, rail_y + 0.75, (z0 + z1) / 2), (0.12, 0.12, abs(z1 - z0)), CEDAR_DARK, 0.9,
             texture="wood")
        for k in range(6):
            pu = uc - span / 2 + k * span / 5
            px, pz = W(pu, v + side)
            deco("box", (px, rail_y - 0.2, pz), (0.16, 2.0, 0.16), CEDAR_DARK, 0.9, texture="wood")
    for k in range(3):
        boulder(uc + (-1) ** k * (STREAM_HALF + 5.0), v + 3.5 - 3.5 * k, 1.1, seed + k)


footbridge(24.0, 31)
footbridge(-27.0, 41)

r = rand_stream(750)
# River boulders in and along the bed, and wildflowers, ferns and reeds on
# the banks: low concealment and some hard cover along the flank.
for k in range(16):
    v = -70 + k * 9.2 + 3 * r()
    if any(abs(v - b) < 6 for b in (24.0, -27.0)):
        continue
    side = (-1) ** k
    u = stream_u(v) + side * (STREAM_HALF + 2.5 + 2.5 * r())
    boulder(u, v, 1.0 + 0.6 * r(), 100 + k)
for k in range(58):
    v = -72 + k * 2.5 + r()
    side = (-1) ** k
    u = stream_u(v) + side * (STREAM_HALF + 2.0 + 3.0 * r())
    flowers(u, v, 300 + k)
    grass("tall_grass", stream_u(v) - side * (STREAM_HALF + 1.6 + r()), v + 1, 1.1 + 0.4 * r(), k)
for k in range(44):
    v = -72 + k * 3.3 + r()
    side = (-1) ** (k // 2)
    u = stream_u(v) + side * (STREAM_HALF + 3.5 + 4.0 * r())
    plant(("fern02", "shrub02", "shrub03", "fern02")[k % 4], u, v, 0.9 + 0.5 * r(), k)

# --- Spawns: ruins in the north, a torii in the south -----------------------------------------


def ruin_wall(u0, v0, u1, v1, h, seed):
    """A broken stone wall: hard cover, its top ragged."""
    r = rand_stream(seed)
    n = max(1, int(math.hypot(u1 - u0, v1 - v0) / 1.6))
    for k in range(n):
        t0, t1 = k / n, (k + 1) / n
        a = (u0 + (u1 - u0) * t0, v0 + (v1 - v0) * t0)
        b = (u0 + (u1 - u0) * t1, v0 + (v1 - v0) * t1)
        hh = h * (0.55 + 0.45 * r())
        (xa, za), (xb, zb) = W(*a), W(*b)
        psi = math.atan2(-(zb - za), xb - xa)
        um, vm = (a[0] + b[0]) / 2, (a[1] + b[1]) / 2
        y = ground(um, vm)
        pos = ((xa + xb) / 2, y + hh / 2 - 0.3, (za + zb) / 2)
        size = (math.hypot(xb - xa, zb - za) + 0.05, hh + 0.6, 0.7)
        solid("stone", pos, size, yaw_q(psi), collision_only=True)
        deco("box", pos, size, STONE if k % 2 else 0xBFC4B2, 0.95, rot=yaw_q(psi), texture="paving")
        if r() < 0.5:
            deco("box", (pos[0], y + hh + 0.02, pos[2]), (size[0] * 0.8, 0.08, 0.75), STONE_MOSS, 1.0,
                 rot=yaw_q(psi), texture="soil")


def fallen_pillar(u, v, phi, length):
    x, z = W(u, v)
    y = ground(u, v) + 0.32
    psi = math.radians(90.0 + phi)
    deco("cylinder", (x, y, z), (0.7, length, 0.7), STONE, 0.95, rot=q_mul(yaw_q(psi), ROT_Z(math.pi / 2)),
         texture="paving")
    solid("column", (x, y, z), (length, 0.62, 0.62), yaw_q(psi), collision_only=True)


# North: the defenders' ruined temple court.
ruin_wall(-24, 57, -12, 57.5, 2.4, 1)
ruin_wall(-4, 58, 6, 58.5, 1.8, 2)
ruin_wall(20, 57.5, 30, 56.5, 2.2, 3)
ruin_wall(-24, 57, -25, 66, 2.0, 4)
ruin_wall(30, 56.5, 31, 64, 1.6, 5)
for (u, v) in ((-1.0, 60.0), (9.0, 60.5)):  # the broken gate posts
    x, z = W(u, v)
    y = ground(u, v)
    solid("column", (x, y + 1.6, z), (0.9, 3.2, 0.9), collision_only=True)
    deco("box", (x, y + 1.6, z), (0.9, 3.2, 0.9), STONE, 0.95, texture="paving")
    deco("box", (x, y + 3.25, z), (1.2, 0.2, 1.2), STONE_MOSS, 1.0, texture="soil")
fallen_pillar(16, 54, 20, 4.5)
fallen_pillar(-16, 53, -35, 3.8)
lantern(-12, 64)
lantern(22, 64)
# South: the attackers' torii, half lost in the bamboo.
TU, TV = 3.0, -58.0
for su in (TU - 3.0, TU + 3.0):
    x, z = W(su, TV)
    y = ground(su, TV)
    solid("timber", (x, y + 2.6, z), (0.5, 5.2, 0.5), collision_only=True)
    deco("cylinder", (x, y + 2.6, z), (0.52, 5.2, 0.52), VERMILION, 0.75)
    deco("cylinder", (x, y + 0.25, z), (0.7, 0.5, 0.7), 0x2A2A2A, 0.8)
xt, zt = W(TU, TV)
yt = ground(TU, TV)
deco("box", (xt, yt + 4.3, zt), (0.3, 0.35, 7.6), VERMILION, 0.75)  # nuki
deco("box", (xt, yt + 5.35, zt), (0.45, 0.4, 9.2), VERMILION, 0.75)  # kasagi
deco("box", (xt, yt + 5.65, zt), (0.55, 0.22, 9.8), 0x2A2420, 0.8)
deco("box", (xt, yt + 4.85, zt), (0.2, 0.6, 0.4), VERMILION, 0.75)  # gakuzuka
for k in range(3):  # vines on the posts
    deco("box", (xt + 0.28, yt + 1.2 + k * 1.2, zt + (-1) ** k * 3.0 + 0.1), (0.05, 0.9, 0.35), STONE_MOSS, 1.0)
lantern(TU - 5.5, TV + 1.0, light=True)
lantern(TU + 5.5, TV + 1.0, light=True)
ruin_wall(-20, -57, -10, -57.5, 1.6, 6)
ruin_wall(16, -57.5, 26, -56.5, 1.7, 7)

# --- The garden: boulders, logs, cherries and the old paths ----------------------------------

for k, (u, v, s) in enumerate(((28, 30, 1.6), (31, 27, 1.2), (-22, 34, 1.5), (-26, 30, 1.0), (40, -6, 1.8),
                               (43, -9, 1.2), (24, -34, 1.5), (-20, -30, 1.7), (-17, -34, 1.1), (52, 40, 1.4),
                               (50, -44, 1.6), (-30, 4, 1.4), (-28, -6, 1.2), (8, 34, 1.3), (-6, -36, 1.3),
                               (36, 12, 1.1), (62, 4, 1.5), (60, -32, 1.2), (34, 52, 1.2), (-34, -50, 1.3),
                               (-34, 48, 1.2), (69, 21, 1.4), (66, -50, 1.3))):
    boulder(u, v, s, 500 + k)
for (u, v, phi, L) in ((20, 22, 30, 7.0), (-14, 26, -20, 6.0), (30, -20, 70, 7.5), (-12, -24, 15, 6.5),
                       (46, 26, -40, 6.0), (44, -30, 25, 7.0), (-26, -44, 80, 6.0), (2, 44, 5, 6.5),
                       (4, -44, -10, 7.0), (56, 54, 60, 5.5), (-30, 58, 0, 6.0)):
    fallen_log(u, v, phi, L)
for k, (u, v) in enumerate(((34, 38), (54, 20), (58, -22), (30, -46), (-24, 44), (-20, -46), (18, 48),
                            (16, -50), (64, 44), (64, -40), (-36, 20), (-36, -22))):
    cherry(u, v, 700 + k, 1.0 + 0.15 * (k % 3))
for (u, v) in ((44, 0), (-18, 6), (22, 40), (24, -40), (58, 26), (58, -26)):
    lantern(u, v)
# Half-buried stepping stones along the old paths from the spawns, the
# pockets and the bridges to the clearing.
for (p0, p1, seed) in (((3, 54), (0, 12), 1), ((3, -54), (0, -12), 2), ((58, 28), (12, 2), 3),
                       ((58, -28), (12, -3), 4), ((stream_u(24) + 6, 24), (-12, 6), 5),
                       ((stream_u(-27) + 6, -27), (-12, -6), 6)):
    L = math.hypot(p1[0] - p0[0], p1[1] - p0[1])
    n = int(L / 1.25)
    rs = rand_stream(seed)
    for k in range(n):
        t = k / n
        bend = 3.0 * math.sin(t * math.pi * 1.5 + seed)
        nu, nv = -(p1[1] - p0[1]) / L, (p1[0] - p0[0]) / L
        u = p0[0] + (p1[0] - p0[0]) * t + nu * (bend + 0.4 * (-1) ** k)
        v = p0[1] + (p1[1] - p0[1]) * t + nv * (bend + 0.4 * (-1) ** k)
        if rs() < 0.22:
            continue  # lost under the moss
        stepping_stone(u, v, seed * 100 + k)
# Ground cover: ferns and shrubs under the trees, grass in the open.
r = rand_stream(77)
for k in range(150):
    u, v = -72 + 144 * r(), -72 + 144 * r()
    if math.hypot(u, v) < 13 or abs(u - stream_u(v)) < STREAM_HALF + 1.5:
        continue
    if any(math.hypot(u - su, v - sv) < 4 for su, sv in SPAWN_PLAN + POCKET_PLAN):
        continue
    if k % 3 == 0:
        plant(("fern02", "shrub04", "fern02", "shrub02")[k % 4], u, v, 0.8 + 0.6 * r(), k)
    else:
        grass(("grass", "tall_grass", "fern", "ground_cover")[k % 4], u, v, 1.0 + 0.5 * r(), k)
for k in range(40):
    u, v = -70 + 140 * r(), -70 + 140 * r()
    if math.hypot(u, v) < 14 or abs(u - stream_u(v)) < STREAM_HALF + 1:
        continue
    flowers(u, v, 1000 + k, 4)

# --- Bamboo -----------------------------------------------------------------------------------


def clear(u, v, gap=0.0):
    """Keep bamboo off the clearing, the stream, the paths' ends, the spawns
    and the pockets."""
    if math.hypot(u, v) < 19.5 + gap:
        return False
    if abs(u - stream_u(v)) < STREAM_HALF + 2.5:
        return False
    for su, sv in SPAWN_PLAN + POCKET_PLAN:
        if math.hypot(u - su, v - sv) < 7.5:
            return False
    return True


# Groves round the clearing hide the pavilion until players push in; more
# stand through the garden. Gaps between them are the organic approaches.
grove_sites = [(24, 12, 5.5), (12, 25, 5.0), (-14, 24, 5.5), (-25, 10, 4.5), (-24, -14, 5.5), (-10, -26, 5.0),
               (14, -25, 5.5), (26, -10, 4.5), (40, 20, 5.0), (44, -18, 6.0), (36, 46, 6.0), (40, -54, 5.5),
               (-14, 44, 5.0), (-12, -48, 5.5), (56, 32, 4.5), (52, -6, 4.0), (-30, 30, 4.0), (-30, -28, 4.5),
               (18, 58, 4.0), (-14, -62, 4.0), (66, 60, 5.0), (66, -62, 5.0), (-62, 46, 5.5), (-60, -46, 5.5),
               (-70, 2, 4.0), (8, 66, 3.0), (1, -38, 4.5), (5, 38, 4.5)]
stalks = 0
for k, (u, v, rad) in enumerate(grove_sites):
    stalks += bamboo_grove(u, v, rad, int(rad * rad * 1.6), 2000 + k, clear)
# The impassable thickets round the edge: a dense band of bamboo on the
# embankment, with an invisible bank behind it.
r = rand_stream(4242)
band = 0
for side in range(4):
    for k in range(int(2 * (HALF + 8) / 0.85)):
        t = -HALF - 8 + k * 0.85 + 0.4 * r()
        depth = HALF + 0.8 + 6.5 * r()
        u, v = ((depth, t), (-depth, t), (t, depth), (t, -depth))[side]
        if not clear(u, v):
            continue
        x, z = W(u, v)
        y = ground(u, v) - 0.2
        h = 7.0 + 5.0 * r()
        culm((x, y, z), (x + 0.3 * (r() - 0.5), y + h, z + 0.3 * (r() - 0.5)), 0.08 + 0.05 * r(), BAMBOO[k % 4])
        if k % 3 == 0:
            leaf_sprays((x, y + h, z), k * 0.7, k)
        band += 1
for (pos, size) in (((-HALF - 0.5, 0), (1.0, 2 * HALF + 2)), ((HALF + 0.5, 0), (1.0, 2 * HALF + 2)),
                    ((0, -HALF - 0.5), (2 * HALF + 2, 1.0)), ((0, HALF + 0.5), (2 * HALF + 2, 1.0))):
    solid("bank", (pos[0], 12.0, pos[1]), (size[0], 40.0, size[1]), collision_only=True)

# --- Backdrop: misty mountains, pagodas, blossom and forest ----------------------------------


def pagoda(u, v, tiers, s):
    x, z = W(u, v)
    y = ground(u, v) - 0.5
    w = 7.0 * s
    for k in range(tiers):
        body = w * (1 - 0.12 * k)
        h = 3.2 * s
        deco("box", (x, y + h / 2, z), (body, h, body), 0xA4423A if k == 0 else 0xB0503E, 0.8)
        hip_tier(x, z, y + h, body / 2 + 1.8 * s, y + h + 1.1 * s, body / 2 - 0.4 * s, 0x4E5654, 0.4 * s)
        y += h + 1.1 * s
    deco("cylinder", (x, y + 2.5 * s, z), (0.35 * s, 5.0 * s, 0.35 * s), 0x8A7440, 0.4, 0.6)


for (u, v, tiers, s) in ((-40, 150, 5, 1.4), (120, 110, 3, 1.2), (130, -120, 5, 1.3), (-150, -60, 3, 1.3),
                         (-120, 135, 3, 1.1), (40, -160, 3, 1.2)):
    pagoda(u, v, tiers, s)
# Blossom on the slopes and forest on the far ridges.
r = rand_stream(1750)
placed = 0
while placed < 70:
    u, v = -EDGE + 10 + (2 * EDGE - 20) * r(), -EDGE + 10 + (2 * EDGE - 20) * r()
    e = max(abs(u), abs(v)) - HALF
    if not (12 < e < 70) or abs(u - stream_u(v)) < 10:
        continue
    cherry(u, v, 5000 + placed, 1.4 + r(), collide=False, petals=False)
    placed += 1
placed = 0
while placed < 240:
    u, v = -EDGE + 8 + (2 * EDGE - 16) * r(), -EDGE + 8 + (2 * EDGE - 16) * r()
    e = max(abs(u), abs(v)) - HALF
    if e < 16 or abs(u - stream_u(v)) < 9:
        continue
    x, z = W(u, v)
    s = 1.0 + 0.7 * r()
    scenery.append({"name": "fir" if placed % 3 else "pine", "pos": [r4(x), r4(ground(u, v) - 0.3), r4(z)],
                    "rot": yaw_q(placed * 0.7), "scale": [r4(s)] * 3})
    placed += 1
# Low mist lying in the stream valley beyond the bounds.
for vv in (-150, -120, 120, 150):
    x, z = W(stream_u(vv), vv)
    deco("box", (x, ground(stream_u(vv), vv) + 3.0, z), (26.0, 2.5, 22.0), 0xF4F6F8, 1.0, opacity=0.18)

# --- Spawns, terrain and the spring morning --------------------------------------------------

spawns = []
for (u, v) in SPAWN_PLAN[:2]:  # defenders, north (Gold, -X), facing south
    x, z = W(u, v)
    spawns.append({"pos": [r4(x), r4(z)], "yaw": r4(-math.pi / 2)})
for (u, v) in SPAWN_PLAN[2:]:  # attackers, south (Blue, +X), facing north
    x, z = W(u, v)
    spawns.append({"pos": [r4(x), r4(z)], "yaw": r4(math.pi / 2)})
fallback = [[r4(c) for c in W(u, v)] for (u, v) in POCKET_PLAN]

CELL = 1.4
N = int(2 * EDGE / CELL) + 1
heights = []
for row in range(N):
    zz = -EDGE + row * CELL
    for col in range(N):
        xx = -EDGE + col * CELL
        heights.append(round(height(-zz, -xx), 2))

m = {
    "schema": 2,
    "id": "temple",
    "spawns": spawns,
    "fallback_spawns": fallback,
    "petals": falls,
    "solids": solids,
    "scenery": scenery,
    "decorations": decorations,
    "lights": lights,
    "models": models,
    "terrain": {"origin": [-EDGE, -EDGE], "cell_size": CELL, "cols": N, "rows": N, "heights": heights,
                "texture": "soil", "color": MOSS, "uv_scale": 5.0},
    "environment": {"fog_color": 0xD8E2E0, "fog_start": 90.0, "fog_end": 520.0,
                    "sun_direction": [0.7, 0.5, 0.35], "sun_color": 0xFFEBD0, "ambient_tint": 0xEAF2E4},
}
assert len(falls) <= 64, len(falls)
assert len(decorations) <= 6656 and len(models) <= 4096 and len(lights) <= 24, \
    (len(decorations), len(models), len(lights))
OUT.write_text(json.dumps(m, separators=(",", ":")) + "\n")
print(f"solids {len(solids)} decorations {len(decorations)} (bamboo {stalks} + band {band}) "
      f"scenery {len(scenery)} models {len(models)} lights {len(lights)} bytes {OUT.stat().st_size}")
