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
import struct
import zlib
from pathlib import Path

OUT = Path("assets/maps/temple.map.json")
solids, decorations, scenery, models, lights = [], [], [], [], []
falls = []  # canopies dropping petals (#758)
HARD = []  # plan (u, v, radius) to keep clear of bamboo and new obstacles
FOOT = []  # plan points at wall feet: scuffed, bare earth for the terrain tint

HALF = 75.0  # playable half-width
EDGE = 175.0  # terrain half-width: a 100 m backdrop beyond the bounds

MOSS = 0x82966C  # mossy ground (soil texture): spring moss, a muted yellow-green (ref01); brighter read acid in the sun
STONE = 0xADB39C  # grey-green weathered stone (paving texture): damp and lichened, never pale grey
STONE_MOSS = 0x86A45C
CEDAR = 0x86735F  # dark, rain-weathered cedar (wood texture): brown-grey, no fresh lacquer
CEDAR_DARK = 0x5E5144
FADED_RED = 0x665D4E  # the old vermilion, worn back to the grain
DECK = 0xD2B08C  # plank deck
# Deck boards: silvered by sun and rain, damp ones, a few newer patches and
# moss-stained ones, so the floor reads as old timber, not red lacquer.
DECK_BOARDS = (0xD8C2A2, 0x9A8068, 0xC9B396, 0x8C8274, 0xDEC49E, 0x8E8C6A, 0xB59878)
# Old iron and dull bronze fittings, dark with patina and soot: never mint.
FITTING = 0x4A4236
VERMILION = 0xC8452E  # torii lacquer
BLOSSOM = (0xF7C6D4, 0xF2B0C4, 0xFBDDE6, 0xEFA3BB)
BARK = 0x4E3A30
# Bamboo carries its colour in its textures (#767): the culm's nodes and
# fibres, the leaf cards' lance-shaped leaves. These tints only vary it.
BAMBOO = (0xBFCB98, 0x95AE84, 0xF8D874, 0x849F88, 0xD8BD70, 0x719579)  # older culms yellow or dusky (#791)
BAMBOO_LEAF = (0xA9BC8A, 0x8FA882, 0xB8B888)  # backlit near-white tints blew out to white shrubs
INTERNODE = 0.38  # metres between bamboo nodes
# Spring wildflowers: white, pale primrose, violet, soft pink and cream.
FLOWERS = (0xF4F2EA, 0xF2E08A, 0xA88AD0, 0xF0B4CC, 0xEFE2C2)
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
# Weathered granite blocks (granite texture, regraded to pale grey): each
# block its own shade of lichened grey.
GRANITE_TONES = (0x868C88, 0x737A6C, 0x92948A, 0x7A807E, 0x8A8E84)
PERIOD = {"concrete": 3.0, "plaster": 2.6, "roof_tile": 1.6, "wood": 1.4, "planks": 2.0, "sandstone": 2.6,
          "cobblestone": 2.4, "soil": 6.0, "paving": 2.6, "marble": 2.0, "granite": 1.5}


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
            rep = list(extra["repeats"])
        else:
            rep = [max(v / PERIOD[texture], 0.05) for v in size]
        # A cylinder's cap takes its UVs from the round and height repeats
        # alike: a flat disc keeps them equal or its top smears.
        if shape == "cylinder" and size[1] < 0.25 * min(size[0], size[2]):
            rep[1] = rep[0]
        d["texture_repeats"] = [r4(v) for v in rep]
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
    # Even in v, so both teams' halves of the valley are the same.
    return -50.0 + 5.0 * math.cos(v / 16.0) + 2.5 * math.cos(v / 6.5)


STREAM_HALF = 2.6  # half-width of the wadeable bed
BRIDGE_V = 25.0  # the two footbridges, one in each half


def ridge(u, v):
    """Mountain height in the backdrop."""
    e = max(abs(u), abs(v)) - HALF
    if e <= 0:
        return 0.0
    bank = 7.0 * smoothstep(0.0, 9.0, e)  # the steep mossy embankment
    rise = 55.0 * smoothstep(14.0, 100.0, e) ** 1.3
    wobble = 1 + 0.35 * math.sin(u / 21.0 + 1.3) * math.cos(v / 27.0) + 0.2 * math.sin((u - v) / 13.0)
    # Ridged detail on the far slopes: spurs, gullies and sharper crests so
    # the skyline reads as weathered hills, not smooth humps.
    far = smoothstep(18.0, 60.0, e)
    detail = 0.0
    for amp, wl, ph in ((24.0, 33.0, 0.7), (10.0, 14.0, 2.1), (3.5, 6.0, 4.4)):
        n = math.sin(u / wl + ph) * math.cos(v / (wl * 1.17) - ph) + 0.5 * math.sin((u + 1.6 * v) / (wl * 0.8))
        detail += amp * (1.0 - abs(n) / 1.5) ** 2  # ridged: sharp crests, rounded gullies
    return bank + rise * wobble + far * detail * (0.5 + 0.5 * smoothstep(0.0, 55.0, rise))


# The distant pagodas (#842): plan (u, v), storeys, scale. Each stands on a
# levelled stone terrace cut into its slope.
PAGODAS = ((-40, 150, 5, 1.4), (120, 110, 3, 1.2), (130, -120, 5, 1.3), (-150, -60, 3, 1.3),
           (-120, 135, 3, 1.1), (40, -160, 3, 1.2))
TERRACE_HALF = 8.6  # level square round a pagoda (podium, steps and a margin), at scale 1
TERRACE_BLEND = 16.0  # metres over which the terrace eases back into the slope


def terrace(u, v):
    """The pagoda whose terrace is nearest (u, v), as (weight, level, pagoda):
    weight 1 on the level square, easing to 0 at its blend's edge."""
    best = (0.0, 0.0, None)
    for pg in PAGODAS:
        pu, pv, _, s = pg
        e = max(abs(u - pu), abs(v - pv)) - TERRACE_HALF * s
        w = 1 - smoothstep(0.0, TERRACE_BLEND, e)
        if w > best[0]:
            best = (w, slope_height(pu, pv), pg)
    return best


def height(u, v):
    """The slope's height with each pagoda's terrace levelled into it."""
    h = slope_height(u, v)
    w, level, _ = terrace(u, v)
    return h * (1 - w) + level * w


HILLS = ()  # knolls lifted shooters over the cover more than they hid them


def slope_height(u, v):
    """Mossy ground. Inside the bounds it rolls gently above the stream
    surface; the pavilion clearing and the spawns are level."""
    h = 0.62 + 0.3 * math.sin(u / 13.0) * math.cos(v / 17.0) + 0.22 * math.sin(u / 9.0) * math.cos(v / 9.0)
    # Walkable knolls between the lanes, mirrored for both teams: they cut
    # the long eye-level lines across the open moss into short fights.
    for (hu, hv, hr, hh) in HILLS:
        for sv in (1, -1):
            d = math.hypot(u - hu, v - hv * sv) / hr
            if d < 1:
                h += hh * (0.5 + 0.5 * math.cos(math.pi * d))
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
    # Beyond the bounds the bed climbs into the mountains, so the gorge
    # closes on a wooded slope instead of opening onto the void at the edge.
    bed = WATER_FLOOR - 0.45 + 42.0 * smoothstep(18.0, 105.0, e) ** 1.6
    h = h * (1 - c) + bed * c
    return h


SPAWN_PLAN = [(-8.0, 67.0), (14.0, 67.0), (-8.0, -67.0), (14.0, -67.0)]
# Reserve pockets: Gold's in the north half, Blue's in the south half.
POCKET_PLAN = [(60.0, 54.0), (-67.0, 54.0), (60.0, -54.0), (-67.0, -54.0)]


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


LOGS = []  # (u, v, unit direction in plan, half length) of each fallen trunk
BOULDERS = []  # (x, z, top, half diagonal) of each boulder's cover box


def boulder(u, v, s, seed, heading=None):
    """A mossy boulder: hard cover."""
    # Never through a fallen trunk: step clear of any log it would meet.
    for (lu, lv, (du, dv), half) in LOGS:
        t = max(-half, min(half, (u - lu) * du + (v - lv) * dv))
        cu, cv = lu + t * du, lv + t * dv
        d, need = math.hypot(u - cu, v - cv), 0.9 * s + 0.5
        if d < need:
            nu, nv = ((u - cu) / d, (v - cv) / d) if d > 1e-3 else (-dv, du)
            u, v = cu + nu * need, cv + nv * need
    r = rand_stream(seed)
    y = ground(u, v)
    # No mantle perch: a top within a ledge climb of the ground beside it
    # stands clear of the climb instead, a head-high stone.
    for _ in range(3):
        ring_ = [ground(u + d_ * math.cos(a_), v + d_ * math.sin(a_))
                 for d_ in (0.55 * s + 0.2, 0.68 * s + 0.5) for a_ in [k_ * math.pi / 8 for k_ in range(16)]]
        lo_, hi_ = min(ring_), max(ring_)
        if y + 0.74 * s - lo_ > 0.7 and y + 0.74 * s - hi_ < 1.22:
            s = (hi_ + 1.22 - y) / 0.74
    x, z = W(u, v)
    # Each stone sits a little askew in the moss, its own proportions and
    # shade of weathered grey, and wears a thick, draped cap of moss that
    # spills over its shoulders rather than a pale dot on its crown.
    theta = r() * 6.28
    if heading is not None:  # long side along plan heading (degrees from east), a little askew
        theta = math.radians(90.0 + heading) + (r() - 0.5) * 0.3
    # South-half stones are the north half's mirror images (same seed), so
    # both teams fight round the same collision.
    mirror = v < 0
    if mirror:
        theta = -theta
    yaw = yaw_q(theta)
    # A scanned rock (rock.glb: 0.17 x 0.14 x 0.32 m, long along z) turned
    # so its long side runs along the cover box, sunk a fifth of its height
    # into the moss so it rises out of the ground instead of resting on it.
    long_x = q_mul(yaw, yaw_q(math.pi / 2 + (r() - 0.5) * 0.4))
    k = 0.92 + 0.16 * r()
    models.append({"name": "temple_rock", "pos": [r4(x), r4(y - 0.2 * s), r4(z)], "rot": long_x,
                    "scale": [r4(4.9 * s * k), r4(6.6 * s), r4(3.4 * s / k)]})
    # A smaller rock leaning on its flank breaks the outline into a cluster.
    side = (1 if r() < 0.5 else -1) * (-1 if mirror else 1)
    ox, oz = q_rot(yaw, (0.45 * s * side, 0, 0.32 * s))[0], q_rot(yaw, (0.45 * s * side, 0, 0.32 * s))[2]
    models.append({"name": "temple_rock", "pos": [r4(x + ox), r4(y - 0.12 * s), r4(z + oz)],
                    "rot": q_mul(yaw, yaw_q(r() * 6.28)),
                    # Low enough to step onto at a run: its crown stays under the step-up.
                    "scale": [r4(2.6 * s), r4(min(2.8 * s, (0.34 + 0.12 * s) / 0.14)), r4(2.1 * s)]})
    side2 = -side
    o2 = q_rot(yaw, (0.5 * s * side2, 0, -0.3 * s))
    models.append({"name": "temple_rock", "pos": [r4(x + o2[0]), r4(y - 0.1 * s), r4(z + o2[2])],
                    "rot": q_mul(q_mul(yaw, yaw_q(r() * 6.28)), ROT_X(0.3 + 0.3 * r())),
                    "scale": [r4(2.2 * s), r4(min(2.4 * s, (0.34 + 0.1 * s) / 0.14)), r4(2.4 * s)]})
    # Dark, damp soil where the stone meets the moss: a contact shadow the
    # sun cannot reach, wider than the foot.
    deco("sphere", (x, y - 0.03, z), (1.2 * s, 0.09, 1.0 * s), 0x5A6236, 1.0, rot=yaw, texture="soil",
         repeats=(0.3, 0.05, 0.3), opacity=0.7)
    # Ferns and tall grass grown up against its foot, so it sits in the
    # garden rather than on it.
    for k in range(2):
        ang = theta + math.pi * k + (r() - 0.5) * 1.2
        fx, fz = x + math.cos(ang) * 0.55 * s, z + math.sin(ang) * 0.48 * s
        cushion(fx, y - 0.05, fz, 0.9 + 0.5 * r(), 0.55 + 0.3 * r(), seed * 7 + k)
    solid("stone", (x, y + 0.37 * s - 0.2, z), (1.06 * s, 0.74 * s + 0.4, 0.84 * s), yaw, collision_only=True)
    BOULDERS.append((x, z, y + 0.74 * s, 0.68 * s))
    # The flank rock's box is a step: beside a boulder too tall to climb
    # from the ground it would make a perch, so only small stones keep it.
    if 0.74 * s <= 1.0:
        solid("stone", (x + ox, y - 0.05, z + oz), (0.62 * s, 0.6, 0.5 * s), yaw, collision_only=True)
    HARD.append((u, v, 0.75 * s))


def fallen_log(u, v, phi, length, d=0.62):
    """A slim fallen trunk lying on the moss: low enough to jump over."""
    x, z = W(u, v)
    y = ground(u, v) + d / 2 - 0.08
    psi = math.radians(90.0 + phi)
    rot = q_mul(yaw_q(psi), ROT_Z(math.pi / 2))
    g = ground(u, v)
    solid("trunk", (x, g + 0.21, z), (length, 0.62, d * 0.92), yaw_q(psi), collision_only=True)
    HARD.append((u, v, length / 2))
    # Plan direction of the trunk: world (cos psi, -sin psi) is plan (sin psi, -cos psi).
    LOGS.append((u, v, (math.sin(psi), -math.cos(psi)), length / 2))
    r = rand_stream(int(abs(u * 31 + v * 17)) + 7)
    along = lambda t, dy=0.0: (x + math.cos(psi) * t, y + dy, z - math.sin(psi) * t)  # noqa: E731
    # One continuous barked trunk tapering from the root end to the broken
    # crown, bowed a little and settled into the moss where it sags.
    wood = ([], [], [], [], [])
    LOG_ORIGINS.add(len(cherry_wood))
    cherry_wood.append(((x, g, z),) + wood)
    bow = (r() - 0.5) * 0.3
    pts, radii = [], []
    for k in range(6):
        f = k / 5
        t = (f - 0.5) * length
        rk = d / 2 * (1.0 - 0.18 * f)
        sag = -0.05 * math.sin(math.pi * f)
        cx, cy, cz = along(t, -(d / 2 - rk) - 0.03 + sag)
        side = bow * math.sin(math.pi * f)
        pts.append((cx + math.sin(psi) * side, cy, cz + math.cos(psi) * side))
        radii.append(rk)
    bark_tube(wood, pts, radii, 12, furrows=0.06, cut=True)
    # A root plate at the base and a splintered, paler break at the crown.
    # The torn root end: a dark, earth-caked stump of broken roots, not a
    # sawn face.
    deco("sphere", along(-length / 2 - 0.1, -d / 2 + 0.02), (1.3, 0.34, d * 1.9), 0x3F3A2C, 1.0,
         rot=yaw_q(psi), texture="soil", repeats=(0.3, 0.1, 0.4))
    for k in range(6):
        ang = k * 1.05 + r()
        deco("cone", along(-length / 2 - 0.05, d * 0.3 * math.sin(ang)), (0.18, 0.7 + 0.3 * r(), 0.18), 0x54463A, 1.0,
             rot=q_mul(yaw_q(psi + 0.6 * math.cos(ang)), ROT_Z(math.pi / 2 + 0.5 * math.sin(ang))), texture="wood",
             repeats=(0.2, 0.3, 0.2))
    # Pale end grain where the crown snapped off: a weathered disc on the
    # trunk's broken face.
    dk = d * 0.82
    # Weathered round, not sawn flat: a low dome of grey end grain.
    deco("sphere", along(length / 2 - 0.01, -(d - dk) / 2 - 0.03), (dk * 0.97, 0.16, dk * 0.97), 0x6E6250, 0.95,
         rot=rot, texture="wood", repeats=(0.3, 0.05, 0.3))
    for k in range(3):  # (the old splinters' draws keep the moss placement stable)
        r(), r(), r()
    # Irregular moss patches on the upper side, and damp litter where it
    # presses into the ground.
    for k in range(3):
        t = (r() - 0.5) * length * 0.7
        # Hugging the bark: seated on the trunk's crown where it has tapered.
        kt = 1.0 - 0.18 * (t / length + 0.5)
        top = d * kt - d / 2 - 0.03
        deco("sphere", along(t, top - 0.035), (length * (0.15 + 0.12 * r()), 0.1, d * kt * 0.8), (0x5E7A3C, 0x6A8640)[k % 2],
             1.0, rot=yaw_q(psi), texture="soil", repeats=(0.3, 0.05, 0.2))
    deco("sphere", along(0, -d / 2 + 0.04), (length * 1.05, 0.1, d * 1.6), 0x4C4A32, 1.0, rot=yaw_q(psi),
         texture="soil", repeats=(0.6, 0.05, 0.2))


LANTERN_REP = (0.4, 0.3, 0.4)


def lantern(u, v, light=False, y=None):
    """A square stone kaku-doro, its blocks dressed and weathered."""
    x, z = W(u, v)
    y = ground(u, v) if y is None else y
    q = rand_stream(int(abs(u) * 31 + abs(v) * 17) + 5)
    turn = yaw_q((q() - 0.5) * 0.5)  # each set a little off square
    lean = lambda: q_mul(turn, yaw_q((q() - 0.5) * 0.06))  # noqa: E731

    def block(h, w, t, tone=STONE):
        deco("box", (x, y + h, z), (w, t, w), tone, 0.96, rot=lean(), texture="concrete",
             repeats=(w / 1.3, t / 1.3, w / 1.3))

    # Kiso foot, sunk into the moss with a damp dark collar.
    deco("sphere", (x, y - 0.03, z), (1.0, 0.09, 1.0), 0x5A6236, 1.0, texture="soil", repeats=(0.2, 0.05, 0.2),
         opacity=0.7)
    block(0.07, 0.84, 0.24)
    block(0.23, 0.62, 0.1, STONE_MOSS)
    # Sao shaft with a mid band, then the chudai platform and its bevel.
    block(0.72, 0.28, 0.9)
    block(0.74, 0.34, 0.07)
    block(1.21, 0.62, 0.1)
    block(1.13, 0.46, 0.08)
    # Hibukuro fire box: four stone posts round a warm paper screen, open
    # windows on two sides so the dark interior and the flame show through.
    for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
        deco("box", (x + a * 0.19, y + 1.48, z + b * 0.19), (0.09, 0.44, 0.09), STONE, 0.96, rot=turn,
             texture="concrete", repeats=(0.1, 0.34, 0.1))
    deco("box", (x, y + 1.48, z), (0.34, 0.4, 0.34), 0x1E1A14, 1.0, rot=turn)
    deco("box", (x, y + 1.48, z), (0.36, 0.3, 0.2), 0xE8D2A6, 0.85, rot=turn, opacity=0.5, emissive=[0.35, 0.2, 0.08])
    deco("box", (x, y + 1.48, z), (0.2, 0.3, 0.36), 0xE8D2A6, 0.85, rot=turn, opacity=0.5, emissive=[0.35, 0.2, 0.08])
    # Dark timber lattice over the paper: a cross on every face and a rail.
    deco("box", (x, y + 1.48, z), (0.025, 0.3, 0.375), 0x2A241C, 0.9, rot=turn)
    deco("box", (x, y + 1.48, z), (0.375, 0.3, 0.025), 0x2A241C, 0.9, rot=turn)
    deco("box", (x, y + 1.48, z), (0.375, 0.025, 0.375), 0x2A241C, 0.9, rot=turn)
    block(1.72, 0.5, 0.06)
    # Kasa roof: a broad eave slab stepped up to a ridge block, corners
    # turned up in warabite, lichen and moss settled on the treads.
    block(1.8, 0.98, 0.1)
    block(1.9, 0.72, 0.1)
    deco("box", (x, y + 1.856, z), (0.9, 0.012, 0.9), STONE_MOSS, 1.0, rot=turn, texture="soil",
         repeats=(0.3, 0.1, 0.3), opacity=0.55)
    for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
        c = q_rot(turn, (a * 0.45, 0, b * 0.45))
        deco("sphere", (x + c[0], y + 1.85, z + c[2]), (0.14, 0.06, 0.14), STONE, 0.96, texture="paving", repeats=LANTERN_REP)
    deco("sphere", (x, y + 2.11, z), (0.13, 0.17, 0.13), STONE, 0.96, texture="paving", repeats=LANTERN_REP)  # hoju jewel
    block(2.0, 0.34, 0.1)
    solid("stone", (x, y + 0.08, z), (0.86, 0.36, 0.86), collision_only=True)
    solid("stone", (x, y + 0.98, z), (0.34, 1.5, 0.34), collision_only=True)
    solid("stone", (x, y + 1.72, z), (0.6, 0.6, 0.6), collision_only=True)
    HARD.append((u, v, 0.6))
    if light:
        lights.append({"pos": [r4(x), r4(y + 1.55), r4(z)], "color": [1.0, 0.78, 0.5], "intensity": 3500.0,
                       "range": 9.0, "radius": 0.1})


# The warm morning sun pushes plain pinks towards salmon, so the off-palette
# tones stay pale: sunlit tops read as shell pink, and the shaded
# undersides as a deeper rose rather than grey lilac (ref01).
BLOSSOM_LIGHT = 0xF8E4F0  # sunlit crown, almost white
BLOSSOM_MID = 0xF8D8E0  # the body of the crown, a pale petal pink
# The green moss bounce greys any blue in the shade, so the underside
# carries more red and less blue: rose in shadow, not purple-grey (#750 r38).
BLOSSOM_DEEP = 0xF0AABA  # shaded underside of a spray
# Grey-brown, lichened cherry bark (ref01): a dark trunk in shade read as a
# standing player, so it takes the tone of the moss-shaded stones instead,
# lifted again with lichen so it never drops to a dark upright in shade.
BRANCH = 0x7B7062


def _step(p, a, elev, length):
    return (p[0] + math.cos(a) * math.cos(elev) * length, p[1] + math.sin(elev) * length,
            p[2] + math.sin(a) * math.cos(elev) * length)


def _lerp(p, q, t):
    return tuple(p[i] + (q[i] - p[i]) * t for i in range(3))


# --- Cherry wood as one bundled model (#841) ----------------------------------------------------
# Each near cherry's trunk, limbs and twigs are smooth tubes that taper from
# a flared foot to fine twig tips and meet without steps or flat cut ends,
# with furrowed bark and light lenticel bands. One mesh per tree keeps them
# culled one by one. The model's origin is the world origin.
CHERRY_WOOD = Path("assets/temple-cherry-wood.glb")
cherry_wood = []  # per tree: (origin, positions, normals, colours, indices)
LOG_ORIGINS = set()  # indices of cherry_wood entries that are fallen logs


def _catmull(points, per):
    """A smooth curve through `points`, `per` steps between each pair."""
    out = []
    pts = [points[0]] + list(points) + [points[-1]]
    for i in range(1, len(pts) - 2):
        p0, p1, p2, p3 = pts[i - 1], pts[i], pts[i + 1], pts[i + 2]
        for k in range(per):
            t = k / per
            t2, t3 = t * t, t * t * t
            out.append(tuple(0.5 * (2 * p1[j] + (-p0[j] + p2[j]) * t + (2 * p0[j] - 5 * p1[j] + 4 * p2[j] - p3[j]) * t2
                                    + (-p0[j] + 3 * p1[j] - 3 * p2[j] + p3[j]) * t3) for j in range(3)))
    out.append(tuple(points[-1]))
    return out


# The bark's dark grey-brown, in sRGB.
BARK_SRGB = (74, 66, 60)


def _lin(c):
    """An sRGB byte as the linear byte glTF vertex colours hold."""
    return round(255 * ((c / 255 + 0.055) / 1.055) ** 2.4)


def _norm(v):
    n = math.sqrt(sum(c * c for c in v)) or 1.0
    return tuple(c / n for c in v)


def _cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def bark_tube(mesh, points, radii, sides, ground_y=None, furrows=0.0, cut=False):
    """Sweep a ring of `sides` along the smoothed path through `points`,
    its radius eased through `radii` (one per point), closed at the tip.
    Near `ground_y` the foot flares into roots."""
    pos, nor, col, idx, uv = mesh
    path = _catmull(points, 4)
    seg = [math.dist(path[i], path[i + 1]) for i in range(len(path) - 1)]
    total = sum(seg) or 1.0
    along = [0.0]
    for d in seg:
        along.append(along[-1] + d)
    # The radius at each knot of the path, eased between the given radii.
    def radius(f):
        x = f * (len(radii) - 1)
        i = min(int(x), len(radii) - 2)
        t = x - i
        t = t * t * (3 - 2 * t)
        return radii[i] + (radii[i + 1] - radii[i]) * t
    tangent = _norm(tuple(path[1][j] - path[0][j] for j in range(3)))
    ref = (1.0, 0.0, 0.0) if abs(tangent[1]) > 0.9 else (0.0, 1.0, 0.0)
    side = _norm(_cross(tangent, ref))
    first = len(pos)
    for i, p in enumerate(path):
        if 0 < i < len(path) - 1:
            tangent = _norm(tuple(path[i + 1][j] - path[i - 1][j] for j in range(3)))
        elif i:
            tangent = _norm(tuple(path[i][j] - path[i - 1][j] for j in range(3)))
        # Parallel transport keeps the ring from twisting along the limb.
        side = _norm(tuple(side[j] - tangent[j] * sum(side[k] * tangent[k] for k in range(3)) for j in range(3)))
        up = _cross(tangent, side)
        f = along[i] / total
        r = radius(f)
        if ground_y is not None:
            r *= 1 + 0.9 * math.exp(-max(p[1] - ground_y, 0.0) / 0.22)
        for k in range(sides):
            a = math.tau * k / sides
            ring = tuple(math.cos(a) * side[j] + math.sin(a) * up[j] for j in range(3))
            bump = 1 + furrows * math.sin(7 * a + 2.3 * along[i])
            pos.append(tuple(p[j] + ring[j] * r * bump for j in range(3)))
            nor.append(ring)
            # Round the stem twice, a repeat every 0.6 m along it.
            uv.append((2 * k / sides, along[i] / 0.6))
            # Dark furrows, with the cherry's pale horizontal lenticels.
            shade = 0.82 + 0.18 * math.sin(7 * a + 2.3 * along[i]) if furrows else 0.95
            band = 1.28 if (along[i] / 0.17) % 1 < 0.14 and r > 0.05 else 1.0
            tip = 1 + 0.25 * f
            col.append(tuple(_lin(min(255, c * shade * band * tip)) for c in BARK_SRGB) + (255,))
    rings = len(path)
    for i in range(rings - 1):
        for k in range(sides):
            a, b = first + i * sides + k, first + i * sides + (k + 1) % sides
            c, d = a + sides, b + sides
            idx.extend((a, b, c, b, d, c))
    if cut:
        # A fallen trunk ends in weathered cross-sections: grey sapwood
        # round pale, cracked heartwood rings, slightly sunk and uneven.
        start_t = _norm(tuple(path[0][j] - path[1][j] for j in range(3)))
        for ring0, centre, out in ((first, path[0], start_t), (first + (rings - 1) * sides, path[-1], tangent)):
            prev = list(range(ring0, ring0 + sides))
            rim = [pos[i] for i in prev]
            for step, f in enumerate((0.86, 0.66, 0.45, 0.24)):
                tone = (0xB4AC98, 0xF0D2A2, 0xC8A880, 0xF8DCAC)[step]
                ring = []
                for k in range(sides):
                    q = tuple(centre[j] + (rim[k][j] - centre[j]) * f * (1 + 0.06 * math.sin(5.3 * k + step))
                              - out[j] * 0.015 * (step + 1) for j in range(3))
                    pos.append(q)
                    nor.append(out)
                    uv.append((0.5, 0.5))
                    col.append(tuple(_lin(min(255, int(c * (0.92 + 0.08 * math.sin(3.1 * k))))) for c in
                                     ((tone >> 16) & 255, (tone >> 8) & 255, tone & 255)) + (255,))
                    ring.append(len(pos) - 1)
                for k in range(sides):
                    a, b2 = prev[k], prev[(k + 1) % sides]
                    c, d = ring[k], ring[(k + 1) % sides]
                    tri = (a, b2, c, b2, d, c) if out is tangent else (a, c, b2, b2, c, d)
                    idx.extend(tri)
                prev = ring
            pos.append(tuple(centre[j] - out[j] * 0.07 for j in range(3)))
            nor.append(out)
            uv.append((0.5, 0.5))
            col.append(tuple(_lin(c) for c in (0x6A, 0x58, 0x44)) + (255,))
            apex = len(pos) - 1
            for k in range(sides):
                tri = (prev[k], prev[(k + 1) % sides], apex)
                idx.extend(tri if out is tangent else (tri[0], tri[2], tri[1]))
        return
    # A short rounded cap closes the tip.
    end = path[-1]
    tip_dir = tangent
    pos.append(tuple(end[j] + tip_dir[j] * radius(1.0) for j in range(3)))
    nor.append(tip_dir)
    col.append(col[-1])
    uv.append(uv[-1])
    apex = len(pos) - 1
    last = first + (rings - 1) * sides
    for k in range(sides):
        idx.extend((last + k, last + (k + 1) % sides, apex))


def bark_png(n=256):
    """A seamless cherry-bark detail map, multiplied over the vertex tint:
    pale horizontal lenticels round the stem, darker fissures and peeling
    bands along it. Neutral grey, so the bark keeps its baked colour."""
    rng = rand_stream(4471)
    def lattice(cells):
        g = [[rng() for _ in range(cells)] for _ in range(cells)]
        def at(x, y):
            fx, fy = x * cells / n, y * cells / n
            i, j = int(fx), int(fy)
            tx, ty = fx - i, fy - j
            tx, ty = tx * tx * (3 - 2 * tx), ty * ty * (3 - 2 * ty)
            a, b = g[j % cells][i % cells], g[j % cells][(i + 1) % cells]
            c, d = g[(j + 1) % cells][i % cells], g[(j + 1) % cells][(i + 1) % cells]
            return (a + (b - a) * tx) * (1 - ty) + (c + (d - c) * tx) * ty
        return at
    coarse, fine, streak = lattice(8), lattice(32), lattice(64)
    lent = []
    for _ in range(260):  # (x, y, half-length, half-height)
        lent.append((rng() * n, rng() * n, 4 + 9 * rng(), 1.0 + 1.2 * rng()))
    rows = []
    for y in range(n):
        row = bytearray([0])
        band = 0.9 + 0.12 * math.sin(math.tau * y / n * 6 + 3 * coarse(0, y))
        for x in range(n):
            # Fissures run along the stem (v), stretched streak noise.
            fis = streak(x, (y * 0.25) % n)
            g = 170 * band * (0.7 + 0.45 * coarse(x, y) + 0.3 * fine(x, y)) * (0.5 if fis > 0.74 else 1.0)
            r, gg, b = g, g * 0.97, g * 0.95
            for (lx, ly, hl, hh) in lent:
                dx = (x - lx + n / 2) % n - n / 2
                dy = (y - ly + n / 2) % n - n / 2
                if abs(dy) < hh and abs(dx) < hl:
                    r, gg, b = 245, 215, 180
                    break
            row.extend(bytes((min(255, int(r)), min(255, int(gg)), min(255, int(b)))))
        rows.append(bytes(row))
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(b"".join(rows), 9)) + chunk(b"IEND", b""))


def write_cherry_wood():
    """Write every near cherry's wood to one GLB: one node and mesh a tree."""
    blob = bytearray()
    views, accessors, meshes, nodes = [], [], [], []

    def add(values, fmt, kind, comp, target, minmax=None, normalized=False):
        while len(blob) % 4:
            blob.append(0)
        offset = len(blob)
        blob.extend(struct.pack("<%d%s" % (len(values), fmt), *values))
        views.append({"buffer": 0, "byteOffset": offset, "byteLength": len(blob) - offset, "target": target})
        width = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[kind]
        acc = {"bufferView": len(views) - 1, "componentType": comp, "count": len(values) // width, "type": kind}
        if minmax:
            acc["min"], acc["max"] = minmax
        if normalized:
            acc["normalized"] = True
        accessors.append(acc)
        return len(accessors) - 1

    for n, (origin, pos, nor, col, idx, uv) in enumerate(cherry_wood):
        local = [tuple(p[j] - origin[j] for j in range(3)) for p in pos]
        flat = [round(c, 4) for p in local for c in p]
        lo = [min(p[j] for p in local) for j in range(3)]
        hi = [max(p[j] for p in local) for j in range(3)]
        attrs = {
            "POSITION": add(flat, "f", "VEC3", 5126, 34962, (lo, hi)),
            "NORMAL": add([round(c, 4) for v in nor for c in v], "f", "VEC3", 5126, 34962),
            "COLOR_0": add([c for v in col for c in v], "B", "VEC4", 5121, 34962, normalized=True),
            "TEXCOORD_0": add([round(c, 4) for v in uv for c in v], "f", "VEC2", 5126, 34962),
        }
        name = f"Log {n}" if n in LOG_ORIGINS else f"Cherry {n}"
        meshes.append({"name": name, "primitives": [{"attributes": attrs, "indices": add(idx, "I", "SCALAR", 5125, 34963), "material": 0}]})
        nodes.append({"name": name, "mesh": n, "translation": [r4(c) for c in origin]})
    png = bark_png()
    while len(blob) % 4:
        blob.append(0)
    views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(png)})
    blob.extend(png)
    image = len(views) - 1
    doc = {
        "asset": {"version": "2.0", "generator": "First Contact original scene models"},
        "scene": 0,
        "scenes": [{"nodes": list(range(len(nodes)))}],
        "nodes": nodes,
        "meshes": meshes,
        "materials": [{"name": "Cherry bark", "pbrMetallicRoughness": {"baseColorFactor": [1.25, 1.25, 1.25, 1], "baseColorTexture": {"index": 0},
                                                                     "metallicFactor": 0.0, "roughnessFactor": 0.93}}],
        "textures": [{"sampler": 0, "source": 0}],
        "samplers": [{"wrapS": 10497, "wrapT": 10497}],
        "images": [{"bufferView": image, "mimeType": "image/png"}],
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": len(blob)}],
    }
    text = json.dumps(doc, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    while len(blob) % 4:
        blob.append(0)
    out = struct.pack("<III", 0x46546C67, 2, 28 + len(text) + len(blob))
    out += struct.pack("<II", len(text), 0x4E4F534A) + text
    out += struct.pack("<II", len(blob), 0x004E4942) + bytes(blob)
    CHERRY_WOOD.write_bytes(out)
    return sum(len(t[4]) for t in cherry_wood) // 3


def blossom_puff(p, s, shade, r):
    """One small, lumpy cluster of blossom. Shade 0 is the underside of the
    crown (deeper pink, as if in its own shadow), 1 its sunlit top."""
    # Layer the crown: deep rose beneath, pale and cool through the body,
    # near white on top, and only a few of the warm, salmon-prone pinks.
    if shade < 0.3:
        c = BLOSSOM_DEEP if r() < 0.7 else BLOSSOM[0]
    elif shade < 0.72:
        k = r()
        # Mostly the pale pinks; the saturated tone is rare, so the sunlit
        # crown is soft rather than blotched with hard patches.
        c = BLOSSOM_MID if k < 0.45 else (BLOSSOM[2] if k < 0.88 else BLOSSOM[0])
    else:
        c = BLOSSOM_LIGHT if r() < 0.6 else BLOSSOM[2]
    # Each blossom mesh has three crossed surfaces. Keep their projected
    # widths similar and roll the whole cluster off the vertical so a
    # single edge-on spray cannot form a long streak through the crown.
    twist = r() * 6.28
    rot = q_mul(yaw_q(twist), q_mul(ROT_X(0.45 + 0.83 * r()), ROT_Z(0.35 + 0.72 * math.sin(twist))))
    deco("box", p, (s * (1.52 + 0.27 * r()), s * (1.43 + 0.32 * r()), s * 1.58), c, 1.0,
         rot=rot, texture="cherry_spray", repeats=(1, 1, 1))


def cherry(u, v, seed, scale=1.0, weeping=False, collide=True, petals=True, far=False):
    """A cherry tree in full blossom: a short, leaning, forking trunk, limbs
    that spread (or, weeping, arch and fall), twigs, and blossom held in
    many small clusters along the outer wood with sky between them. The
    trunk stops bullets; the blossom only hides."""
    r = rand_stream(seed)
    x, z = W(u, v)
    y = ground(u, v)
    s = scale
    trunk_h = (2.4 if weeping else 2.8) * s
    top = (x + 0.2 * s, y + trunk_h, z - 0.1 * s)
    lean = r() * 6.28
    mid = (x + 0.1 * s + 0.22 * s * math.cos(lean), y + 0.5 * trunk_h, z - 0.05 * s + 0.22 * s * math.sin(lean))
    wood = None
    if not far:
        # One smooth trunk from a flared, rooted foot through the lean to
        # the fork, running on a little so the limbs grow out of it (#841).
        wood = ([], [], [], [], [])
        cherry_wood.append(((x, y, z),) + wood)
        crown = _lerp(mid, top, 1.12)
        bark_tube(wood, [(x, y - 0.3, z), _lerp((x, y, z), mid, 0.5), mid, top, crown],
                  [0.27 * s, 0.25 * s, 0.21 * s, 0.17 * s, 0.1 * s], 12, ground_y=y, furrows=0.07)
    else:
        cylinder_between((x, y - 0.2, z), top, 0.45 * s, BRANCH, 0.95)
    if collide:
        solid("trunk", (x, y + trunk_h / 2, z), (0.45 * s, trunk_h, 0.45 * s), collision_only=True)
        # Foot the trunk in a low skirt of moss and ferns (models, no
        # collision), so a bare upright under the crown never reads as a
        # standing figure in the shade (#750 r39).
        cushion(x + 0.35 * math.cos(lean), y - 0.04, z + 0.35 * math.sin(lean), 1.5 * s, 0.42, seed)
        for j in range(2):
            fa = lean + 2.2 + 2.0 * j
            fu, fv = u + 0.85 * s * math.cos(fa), v + 0.85 * s * math.sin(fa)
            plant("fern02", fu, fv, 0.85 + 0.25 * j, seed + j)
    puffs = []
    n = 3 if far else (5 if weeping else 4)
    for k in range(n):
        a = k / n * 6.28 + 0.7 * r()
        base = _lerp(mid, top, 0.7 + 0.3 * k / n)
        if weeping:
            e1, e2 = 1.00 + 0.24 * r(), 0.20 + 0.32 * r()
        else:
            e1, e2 = 0.65 + 0.35 * r(), 0.3 + 0.25 * r()
        p1 = _step(base, a, e1, (1.3 + 0.5 * r()) * s)
        a2 = a + 0.5 * (r() - 0.5)
        p2 = _step(p1, a2, e2, (1.2 + 0.6 * r()) * s)
        if far:
            cylinder_between(base, p2, 0.2 * s, BRANCH, 0.95)
            puffs += [(p1, 1.3 * s), (p2, 1.5 * s), (_step(p2, a2, 0.3, 0.8 * s), 1.1 * s)]
            continue
        # Each limb tapers without a step from where it leaves the trunk.
        bark_tube(wood, [_lerp(mid, base, 0.85), base, p1, p2], [0.15 * s, 0.13 * s, 0.08 * s, 0.045 * s], 8,
                  furrows=0.04)
        puffs.append(((p1[0], p1[1] + 0.35 * s, p1[2]), 0.85 * s))
        puffs.append(((p2[0], p2[1] + 0.25 * s, p2[2]), 1.1 * s))
        for j in (-1, 1):
            at = a2 + j * (0.45 + 0.35 * r())
            et = -(0.3 + 0.46 * r()) if weeping else -0.18 + 0.98 * r()
            p3 = _step(p2, at, et, (1.0 + 0.6 * r()) * s)
            bark_tube(wood, [_lerp(p1, p2, 0.85), p2, p3], [0.05 * s, 0.038 * s, 0.012 * s], 5)
            # Expose the arching fork between the crown and each tip.
            if not weeping or j == 1:
                puffs.append((_lerp(p2, p3, 0.55), (0.75 + 0.25 * r()) * s))
            puffs.append((p3, (0.6 + 0.25 * r()) * s))
            if weeping and j == -1:
                # One short, airy flowering spur per limb. Anchor the top
                # at the twig and fan it outwards instead of trailing to eye level.
                hang = 1.03 + 0.11 * r()
                rot = q_mul(yaw_q(-at), ROT_Z(0.48 + 0.42 * r()))
                down = q_rot(rot, (0, -hang / 2, 0))
                deco("box", tuple(c + d for c, d in zip(p3, down)), (1.17, hang, 1.15),
                     BLOSSOM[k % 4], 1.0, rot=rot, sway="hang",
                     texture="cherry_trail", repeats=(1, 1, 1))
                # A round knot of flowers at the bend breaks up the
                # trailing twig, leaving the final few petals in motion.
                puffs.append((tuple(c + 0.75 * d for c, d in zip(p3, down)), 0.44 * s))
    # A few clusters fill the crown over the fork.
    # Each is two smaller sprays: one large card shows its straight edge.
    for k in range(2 if far else 3):
        a = r() * 6.28
        c0 = (top[0] + 0.9 * s * math.cos(a), top[1] + (0.6 if weeping else 1.1) * s + 0.5 * r() * s,
              top[2] + 0.9 * s * math.sin(a))
        for half in (-1, 1):
            b = a + half * 1.2
            puffs.append(((c0[0] + 0.3 * s * math.cos(b), c0[1] + 0.12 * half * s, c0[2] + 0.3 * s * math.sin(b)),
                          (0.7 + 0.2 * r()) * s))
    lo = min(p[1] for p, _ in puffs)
    hi = max(p[1] for p, _ in puffs)
    for p, size in puffs:
        # Smaller sprays on the weeping cherries by the clearing: seen close,
        # the big ones read as hard pink cards; smaller ones let sky through.
        blossom_puff(p, size * (0.81 if weeping else 1.0), (p[1] - lo) / max(hi - lo, 0.1), r)
    if petals:
        # Petals drift down under the canopy (#758) and lie on the moss.
        # (The five-centimetre petal specks once scattered on the moss here
        # vanished beyond arm's length; the falling petals carry it.)
        falls.append({"pos": [r4(top[0]), r4(y), r4(top[2])], "radius": r4(2.6 * scale),
                      "height": r4(trunk_h + 0.6 * scale)})


def frame_q(x, y):
    """The rotation taking +X and +Y onto the orthonormal axes x and y."""
    z = _cross(x, y)
    m00, m11, m22 = x[0], y[1], z[2]
    tr = m00 + m11 + m22
    if tr > 0:
        s = math.sqrt(tr + 1.0) * 2
        q = ((y[2] - z[1]) / s, (z[0] - x[2]) / s, (x[1] - y[0]) / s, 0.25 * s)
    elif m00 > m11 and m00 > m22:
        s = math.sqrt(1.0 + m00 - m11 - m22) * 2
        q = (0.25 * s, (y[0] + x[1]) / s, (z[0] + x[2]) / s, (y[2] - z[1]) / s)
    elif m11 > m22:
        s = math.sqrt(1.0 + m11 - m00 - m22) * 2
        q = ((y[0] + x[1]) / s, 0.25 * s, (z[1] + y[2]) / s, (z[0] - x[2]) / s)
    else:
        s = math.sqrt(1.0 + m22 - m00 - m11) * 2
        q = ((z[0] + x[2]) / s, (z[1] + y[2]) / s, 0.25 * s, (x[1] - y[0]) / s)
    return [r4(c) for c in q]


def culm(foot, axis, h, d, color, out):
    """A whole bamboo culm (#840): one decoration that the game draws as a
    stalk tapering from its foot to a whip-thin tip, rising along `axis`
    and arching over towards the horizontal direction `out`, with its
    leaf sprays hung all the way up the arch. Its texture goes once round
    and shows a node every internode (#767). Heights and diameters come
    in steps so that culms share their meshes."""
    h = max(0.25, round(h * 4) / 4)
    d = round(d, 2)
    y = _norm(axis)
    x = _norm(tuple(o - y[i] * sum(a * b for a, b in zip(out, y)) for i, o in enumerate(out)))
    mid = tuple(foot[i] + y[i] * h / 2 for i in range(3))
    deco("culm", mid, (d, h, d), color, 0.76, rot=frame_q(x, y), texture="bamboo",
         repeats=(1, max(1, math.ceil(h / INTERNODE)), 1), sway="stem")


def bamboo_grove(u, v, radius, count, seed, keep=lambda u, v: True):
    """A clump of bamboo: decorations only, so bullets pass through and
    the stalks hide rather than protect."""
    r = rand_stream(seed)
    arch = rand_stream(seed + 840)  # its own stream keeps the culms where they stood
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
        h = 7.0 + 5.5 * r()
        # A clump splays like a vase: the outer culms lean out over the
        # gaps and their sprays close overhead into a broken canopy, so the
        # paths between groves lie in dappled shade. In world space the
        # angle `a` turns the other way, so lean along W of the offset.
        out = rr / max(radius, 0.1)
        lean = 0.02 + (0.06 + 0.08 * r()) * out
        ox, oz = W(math.cos(a), math.sin(a))
        # Each culm arches out over the gap too; inner ones any way.
        b = a + (1 - out) * (arch() - 0.5) * 4.0
        bx, bz = W(math.cos(b), math.sin(b))
        culm((x, y, z), (ox * lean, 1.0, oz * lean), h, 0.07 + 0.05 * r(), BAMBOO[placed % len(BAMBOO)],
             (bx, 0.0, bz))
        # Draws the old spray drops took, so every culm stands where it did.
        for _ in range(2 if placed % 2 == 0 else 1):
            r()
        placed += 1
    return placed


def flowers(u, v, seed, n=5):
    r = rand_stream(seed)
    c = FLOWERS[seed % len(FLOWERS)]
    for _ in range(n):
        a, rr = r() * 6.28, 0.9 * r()
        fu, fv = u + math.cos(a) * rr, v + math.sin(a) * rr
        x, z = W(fu, fv)
        # Small open blooms held low among the grass blades, which stand in
        # for their stems, rather than big balls floating over the moss.
        s = 0.08 + 0.06 * r()
        deco("sphere", (x, ground(fu, fv) + 0.07 + 0.12 * r(), z), (s, s * 0.42, s * (0.8 + 0.3 * r())), c, 0.97,
             rot=yaw_q(r() * 6.28), sway="stem")


bank_plants = []


def plant(name, u, v, s, seed):
    x, z = W(u, v)
    if name in ("grass", "shrub02"):
        # Scaled up, their long blades and leaves sweep past the eye as flat
        # green ribbons.
        s = min(s, 1.0 if name == "shrub02" else 1.3)
    models.append({"name": name, "pos": [r4(x), r4(ground(u, v)), r4(z)], "rot": yaw_q(seed * 0.73),
                   "scale": [r4(s)] * 3})
    if name == "fern02" and abs(u - stream_u(v)) <= STREAM_HALF + 2.4:
        bank_plants.append(models[-1])


def moss_clump(x, y, z, sx, sy, sz, seed, tones, n=3):
    """Moss as a ragged cluster of small, overlapping cushions within an
    sx by sz footprint, not one smooth oval that reads as a pasted disc."""
    r = rand_stream(int(abs(seed * 977 + x * 31 + z * 17)) + 3)
    for k in range(n):
        f = 0.38 + 0.3 * r()
        ox, oz = (r() - 0.5) * sx * (1 - f), (r() - 0.5) * sz * (1 - f)
        deco("sphere", (x + ox, y - sy * 0.15 * r(), z + oz), (sx * f, sy * (0.6 + 0.4 * r()), sz * f * (0.7 + 0.5 * r())),
             tones[k % len(tones)], 1.0, rot=yaw_q(r() * 6.28), texture="soil", repeats=(0.2, 0.1, 0.2))


def cushion(x, y, z, width, height, seed):
    """Low, spreading leaf clusters rooted in ledges and moss hummocks."""
    # Small bank ferns have roughly the same spread and height after
    # scaling, at 6,232 rather than 27,327 triangles per tuft.
    models.append({"name": "fern02", "pos": [r4(x), r4(y), r4(z)], "rot": yaw_q(seed * 2.4),
                   "scale": [r4(width * 0.31), r4(height * 0.51), r4(width * 0.18)]})


def grass(name, u, v, s, seed):
    x, z = W(u, v)
    if name in ("fern", "tall_grass", "grass"):
        # Kept under eye height: a frond at the lens reads as a flat card.
        s = min(s, 1.05)
    scenery.append({"name": name, "pos": [r4(x), r4(ground(u, v)), r4(z)], "rot": yaw_q(seed * 0.91),
                    "scale": [r4(s), r4(s * 1.2), r4(s)]})


def stepping_stone(u, v, seed):
    r = rand_stream(seed)
    x, z = W(u, v)
    s = 0.91 + 0.41 * r()
    # Weathered grey-green, sunk almost flush: pale tints read as pancakes.
    tint = (0x8A8C7E, 0x7E8276, 0x6E7468)[seed % 3]
    deco("sphere", (x, ground(u, v) - 0.13, z), (s, 0.35, s * (0.72 + 0.22 * r())), tint,
         0.87, rot=yaw_q(r() * 6.28), texture="concrete", repeats=(0.72, 0.23, 0.61))


# --- The pavilion (exact centre: the Hamburger Hill zone) ------------------------------------

BASE_H = 2.0  # the pavilion's hill: high enough to command the ring, under the roof's beams
BASE_HALF = 9.0
DECK_HALF = 8.2
NST = math.ceil(BASE_H / 0.3 - 1e-6)  # treads in each main flight
RISE = BASE_H / NST
DECK_TOP = BASE_H + 0.03  # planks sit proud of the stone rim
PILLAR_TOP = 5.4
PILLAR_GRID = (-7.0, -2.35, 2.35, 7.0)

# Raised stone foundation, with a mossy skirt.
solid("stone", (0, BASE_H / 2 - 0.25, 0), (2 * BASE_HALF, BASE_H + 0.5, 2 * BASE_HALF), collision_only=True)
deco("box", (0, BASE_H / 2 - 0.25, 0), (2 * BASE_HALF, BASE_H + 0.5, 2 * BASE_HALF), 0x8C957A, 0.98, texture="cobblestone", repeats=(4.5, (BASE_H + 0.5) / 3.6, 4.5))
# Moss creeping over the rim of the foundation and spilling down its faces
# in uneven cushions; the stair mouths stay clear.
_rm = rand_stream(9311)
for _side in range(4):
    for _k in range(7):
        _along = -BASE_HALF + 0.9 + (2 * BASE_HALF - 1.8) * (_k + 0.5 * _rm()) / 7
        if abs(_along) < 4.6:  # thickest towards the corners
            continue
        # Each cushion straddles the outer lip of the coping: its top rounds
        # over the edge where rain keeps the stone damp and its belly drapes
        # a hand's width down the face, so it grows from the stone rather
        # than sitting on it like a pasted oval.
        _w = 1.3 + 1.5 * _rm()
        _sx, _sz = ((1, 0), (-1, 0), (0, 1), (0, -1))[_side]
        _px = _sx * (BASE_HALF + 0.27) + (_sz != 0) * _along
        _pz = _sz * (BASE_HALF + 0.27) + (_sx != 0) * _along
        _t = 0.24 + 0.16 * _rm()
        _size = (0.2, _t, _w) if _sx else (_w, _t, 0.2)
        moss_clump(_px, BASE_H - 0.04 - 0.05 * _rm(), _pz, *_size, _k + 11 * _side, (0x5E8638, 0x6A9040, 0x527832))
deco("box", (0, BASE_H + 0.005, 0), (2 * BASE_HALF + 0.12, 0.02, 2 * BASE_HALF + 0.12), STONE_MOSS, 1.0,
     texture="soil")
# The creaking plank deck.
solid("wood", (0, DECK_TOP - 0.05, 0), (2 * DECK_HALF, 0.1, 2 * DECK_HALF), collision_only=True)
deco("box", (0, DECK_TOP - 0.06, 0), (2 * DECK_HALF, 0.1, 2 * DECK_HALF), 0x4D4B34, 0.99, texture="soil")
# Individual boards over it, each its own tint and length, butt joints
# staggered, a dark gap between them: an old floor, not one flat sheet.
_rd = rand_stream(4711)
_BW = 0.41
for _i in range(int(2 * DECK_HALF / _BW)):
    _z = -DECK_HALF + (_i + 0.5) * _BW
    _x = -DECK_HALF
    while _x < DECK_HALF - 0.05:
        _len = min(DECK_HALF - _x, 4.2 + 3.6 * _rd())
        _c = DECK_BOARDS[int(_rd() * len(DECK_BOARDS)) % len(DECK_BOARDS)]
        _ry = 0.006 * (_rd() - 0.5)
        # Foot traffic has scoured the centre of each approach to paler
        # wood. Stagger the wear so that no stripe runs across the floor.
        worn = (abs(_z) < 1.65 or abs(_x + _len / 2) < 1.75) and _i % 5 != 2
        # Select different bands of grain and turn alternate boards end
        # for end. Vary finish on the actual timber without an overlay.
        if worn:
            _c = (0xD2B898, 0xC6AE90, 0xBBA284)[_i % 3]
        elif abs(_z) > 7.3:
            _c = (0x8C9160, 0x9C9468)[_i % 2]  # moss-stained where the eaves drip
        # Deep under the roof the sky never reaches the boards: they darken
        # towards the middle, so the hall reads as an interior.
        _shade = 0.72 + 0.28 * max(0.0, min(1.0, (max(abs(_x + _len / 2), abs(_z)) - 2.0) / 5.0))
        _c = sum(int(((_c >> s) & 255) * _shade) << s for s in (16, 8, 0))
        # Every board is matte: no sheen that could read as grey strips.
        deco("box", (_x + _len / 2, DECK_TOP - 0.012 + _ry, _z), (_len - 0.018, 0.03, _BW - 0.019), _c,
             0.94 + 0.05 * _rd(), texture="wood", rot=yaw_q(math.pi * (_i % 2)),
             repeats=(_len / (1.3 + 0.2 * (_i % 4)), 1, _BW / 1.4))
        _x += _len
# Steps up on all four sides (rises of at most 0.3 under the 0.36 m step height).
for side in range(4):
    for i in range(NST):
        top = RISE * (i + 1)
        depth = 0.36 * (NST - i)
        out = BASE_HALF + depth / 2
        if side < 2:  # world +-x
            sx = 1 if side == 0 else -1
            pos, size = (sx * out, top / 2 - 0.2, 0), (depth, top + 0.4, 6.0)
        else:
            sz = 1 if side == 2 else -1
            pos, size = (0, top / 2 - 0.2, sz * out), (6.0, top + 0.4, depth)
        solid("stair", pos, size, collision_only=True)
_rs = rand_stream(5150)
_STEP_STONE = (0xC2BCA4, 0xA5A28A, 0xBAB8A2, 0x9C9C84, 0xB6AF96, 0xC4BEA4)
for side in range(4):
    for i in range(NST):
        # Each tread is laid from two to four old blocks of uneven length,
        # not one cast slab: the joints never line up from step to step,
        # every block has settled or been lifted a little out of true, and
        # the middle of the flight is worn hollow where centuries of feet
        # climbed. The collision under them stays the plain stair.
        top = RISE * (i + 1)
        depth = 0.36 * (NST - i)
        cuts = [-3.0]
        while cuts[-1] < 3.0 - 1.1:
            cuts.append(min(cuts[-1] + 1.0 + 1.7 * _rs(), 3.0))
        if cuts[-1] < 3.0:
            cuts[-1] = 3.0
        for j in range(len(cuts) - 1):
            a0, a1 = cuts[j] + 0.012, cuts[j + 1] - 0.012
            mid = (a0 + a1) / 2
            worn = 0.022 * (1 - min(1.0, abs(mid) / 2.2)) + 0.012 * _rs()
            nose = 0.05 * (_rs() - 0.5)
            yaw = 0.025 * (_rs() - 0.5)
            hgt = top + 0.4 - worn
            d = depth + nose
            if side < 2:
                sx = 1 if side == 0 else -1
                pos, size = (sx * (BASE_HALF + d / 2), (top - worn) / 2 - 0.2, mid), (d, hgt, a1 - a0)
            else:
                sz = 1 if side == 2 else -1
                pos, size = (mid, (top - worn) / 2 - 0.2, sz * (BASE_HALF + d / 2)), (a1 - a0, hgt, d)
            # A single weathered slab between real joints. The open ends
            # stay damp, while the central treads are polished by footfall.
            stone = _STEP_STONE[int(_rs() * 6) % 6]
            wet = abs(mid) > 1.65
            # The damp ends stay stone, darkened and lichen-stained: a green
            # tint on the whole block read as flat slabs of moss (#750 r39).
            # The moss itself is the soft cushions tucked against the risers.
            deco("box", pos, size, 0x8F9580 if wet else stone, 0.97 if wet else 0.9,
                 rot=yaw_q(yaw), texture="concrete", repeats=tuple(t / (1.7 + 0.4*j) for t in size))
# Thick cedar pillars: hard cover all round, and none of them walls.
for a in PILLAR_GRID:
    for b in PILLAR_GRID:
        outer = abs(a) == 7.0 or abs(b) == 7.0
        inner = abs(a) == 2.35 and abs(b) == 2.35
        if not (outer or inner):
            continue
        h = PILLAR_TOP - DECK_TOP
        solid("timber", (a, DECK_TOP + h / 2, b), (0.7, h, 0.7), collision_only=True)
        # Rotate each log so knots and checks land on different faces.
        # The damp foot is painted into the grain, with no horizontal seam.
        tint = (0x9C8670, 0x8A7866, 0x93806C, 0x857160, 0x988270)[round(3*a + 7*b) % 5]
        if outer:
            # Rain and sun have silvered the outer ring; the sheltered inner
            # posts keep the warm cedar, so the columns don't read as a set.
            tint = (0xA29886, 0x958C7C, 0x9E927E, 0x8E8676, 0xA49A88)[round(3*a + 7*b) % 5]
        deco("cylinder", (a, DECK_TOP + h / 2, b), (0.72, h, 0.72), tint, 0.95,
             rot=yaw_q(a * 2.71 + b), texture="wood", repeats=(1, 1, 1))
        deco("cylinder", (a, DECK_TOP + 0.12, b), (0.95, 0.24, 0.95), STONE, 0.95, texture="paving")
        # Dark water and dirt collect around the foot of the stone shoe.
        # Sink a shallow, uneven stain into the boards below each column.
        deco("sphere", (a, DECK_TOP - 0.025, b), (1.66, 0.085, 1.37), 0x453A2F, 0.98,
             rot=yaw_q(a + b), texture="planks", repeats=(0.79, 0.1, 0.46))
        if outer:
            # Damp moss on the weather (outer) side of the plinth stone.
            oa, ob = 0.14 * (abs(a) == 7.0) * math.copysign(1, a), 0.14 * (abs(b) == 7.0) * math.copysign(1, b)
            moss_clump(a + 2.2 * oa, DECK_TOP + 0.2, b + 2.2 * ob, 0.7, 0.12, 0.7, a * 3 + b, (0x4E6A30, 0x587436, 0x46602C), n=2)
# Tie beams and the bracket course under the eaves.
for s in (-7.0, 7.0):
    deco("box", (s, PILLAR_TOP - 0.25, 0), (0.45, 0.5, 14.9), CEDAR_DARK, 0.85, texture="wood")
    deco("box", (0, PILLAR_TOP - 0.25, s), (14.9, 0.5, 0.45), CEDAR_DARK, 0.85, texture="wood")
    deco("box", (s, PILLAR_TOP - 1.0, 0), (0.3, 0.3, 14.4), FADED_RED, 0.93, texture="wood")
    # Plastered frieze boards close the bracket course, so the low sun
    # does not spill blocky patches across the floor.
    deco("box", (s, PILLAR_TOP - 0.65, 0), (0.1, 0.46, 14.4), 0xCFC4A8, 0.97, texture="plaster")
    deco("box", (0, PILLAR_TOP - 0.65, s), (14.4, 0.46, 0.1), 0xCFC4A8, 0.97, texture="plaster")
    deco("box", (0, PILLAR_TOP - 1.0, s), (14.4, 0.3, 0.3), FADED_RED, 0.93, texture="wood")
    # Moss and lichen settled along the top of the old beams.
    deco("box", (s, PILLAR_TOP - 0.84, 0), (0.26, 0.035, 13.2), 0x739F48, 1.0, texture="soil")
    deco("box", (0, PILLAR_TOP - 0.84, s), (13.2, 0.035, 0.26), 0x739F48, 1.0, texture="soil")
for s in (-2.35, 2.35):
    deco("box", (s, PILLAR_TOP - 0.25, 0), (0.4, 0.45, 14.9), CEDAR_DARK, 0.85, texture="wood")
    deco("box", (0, PILLAR_TOP - 0.25, s), (14.9, 0.45, 0.4), CEDAR_DARK, 0.85, texture="wood")
# The two-tier tiled roof: solid, so grenades lobbed high bounce off it.
solid("roof", (0, PILLAR_TOP + 0.3, 0), (21.0, 0.6, 21.0), collision_only=True)
solid("roof", (0, PILLAR_TOP + 1.6, 0), (12.0, 2.0, 12.0), collision_only=True)
solid("roof", (0, PILLAR_TOP + 3.6, 0), (7.0, 2.0, 7.0), collision_only=True)
# Close the gaps behind the rafters with a continuous timber lining,
# then recess lighter panels between the main beams above the altar.
deco("box", (0, PILLAR_TOP + 0.17, 0), (15.1, 0.28, 15.1), CEDAR_DARK, 0.97, texture="wood")
for ix, x in enumerate((-4.7, 0, 4.7)):
    for iz, z in enumerate((-4.7, 0, 4.7)):
        tone = (0xB5ACA2, 0xA79C8E, 0xC5B9A6)[(ix+iz) % 3]  # shadowed under the roof
        deco("box", (x, PILLAR_TOP, z), (4.56, 0.12, 4.56), tone, 0.93,
             texture="wood", rot=yaw_q(math.pi / 2 * ((ix+iz) % 2)), repeats=(1.5, 0.2, 1.5))
# Position the reflected light below the beams, clear of the main joists.
for a in (-2.95, 2.95):
    for b in (-2.95, 2.95):
        lights.append({"pos": [a, r4(PILLAR_TOP - 1.42), b], "color": [0.9, 0.95, 0.78],
                       "intensity": 715000.0, "range": 6.8, "radius": 1.4})
for c in (-4.7, 4.7):
    deco("box", (c, PILLAR_TOP - 0.12, 0), (0.24, 0.26, 14.6), CEDAR, 0.88, texture="wood")
    deco("box", (0, PILLAR_TOP - 0.12, c), (14.6, 0.26, 0.24), CEDAR, 0.88, texture="wood")
for c in (-5.85, -3.5, -1.2, 1.2, 3.5, 5.85):
    deco("box", (c, PILLAR_TOP - 0.11, 0), (0.14, 0.18, 14.6), CEDAR_DARK, 0.9, texture="wood")
    deco("box", (0, PILLAR_TOP - 0.10, c), (14.6, 0.17, 0.14), CEDAR_DARK, 0.9, texture="wood")
# Bracket blocks (masu) on every outer pillar head.
for a in PILLAR_GRID:
    for b in PILLAR_GRID:
        if abs(a) == 7.0 or abs(b) == 7.0:
            deco("box", (a, PILLAR_TOP - 0.62, b), (0.95, 0.24, 0.95), CEDAR_DARK, 0.88, texture="wood")
# Paper lanterns hang in the four inner bays and light the deck warmly.
for (a, b) in ((-4.7, -4.7), (4.7, -4.7), (-4.7, 4.7), (4.7, 4.7)):
    if b > 0 and a < 0:
        continue  # the bell hangs on this side
    deco("cylinder", (a, PILLAR_TOP - 0.45, b), (0.03, 0.9, 0.03), 0x2A2420, 0.8)
    deco("sphere", (a, PILLAR_TOP - 1.15, b), (0.5, 0.62, 0.5), 0xFFE2B8, 0.6, emissive=[1.6, 1.05, 0.55])
    deco("cylinder", (a, PILLAR_TOP - 0.82, b), (0.3, 0.06, 0.3), 0x2A2420, 0.7)
    deco("cylinder", (a, PILLAR_TOP - 1.48, b), (0.3, 0.06, 0.3), 0x2A2420, 0.7)
    lights.append({"pos": [a, r4(PILLAR_TOP - 1.25), b], "color": [1.0, 0.8, 0.56], "intensity": 1250000.0,
                   "range": 11.0, "radius": 0.2})
# Weathered stone coping round the base and moss creeping up its faces.
_rc = rand_stream(6203)
_COPING = (0x98A086, 0x8B937A, 0xA3A88E, 0x848D70, 0x949A7C)
for sgn in (-1, 1):
    for axis in (0, 1):
        # The coping is a run of separate dressed stones of uneven length,
        # some settled, some lifted by roots, a few greener than the rest,
        # rather than one machined kerb.
        t = -BASE_HALF - 0.2
        while t < BASE_HALF + 0.2 - 0.05:
            n = min(BASE_HALF + 0.2 - t, 1.6 + 1.9 * _rc())
            m = t + n / 2
            dy = 0.02 * (_rc() - 0.4)
            jog = 0.04 * (_rc() - 0.5)
            p = (sgn * BASE_HALF + jog, BASE_H - 0.06 + dy, m) if axis == 0 else (m, BASE_H - 0.06 + dy, sgn * BASE_HALF + jog)
            sz = (0.6, 0.14, n - 0.02) if axis == 0 else (n - 0.02, 0.14, 0.6)
            deco("box", p, sz, _COPING[int(_rc() * 5) % 5], 0.96, rot=yaw_q(0.012 * (_rc() - 0.5)), texture="concrete")
            t += n
        # Damp moss climbing the foundation face from the ground: patches of
        # differing reach, so its upper edge is ragged, thickest at the
        # corners where the eaves drip, and none across the stair mouths.
        for side in (-1, 1):
            u = 3.3
            while u < BASE_HALF - 0.1:
                w = min(BASE_HALF - u, 0.9 + 1.3 * _rc())
                corner = smoothstep(4.0, BASE_HALF, u + w / 2)
                reach = 0.25 + 0.45 * _rc() + 0.35 * corner
                m = side * (u + w / 2)
                c = (0x6A9640, 0x7CA84A, 0x5E8A38, 0x86AE52)[int(_rc() * 4) % 4]
                p = (sgn * (BASE_HALF + 0.02 + 0.01 * _rc()), -0.2 + reach / 2, m) if axis == 0 else \
                    (m, -0.2 + reach / 2, sgn * (BASE_HALF + 0.02 + 0.01 * _rc()))
                # Cushion the foot of the wall and spill across the upper lip.
                cushion(p[0], -0.06, p[2], 0.8 * w, reach, u * side)
                cushion(p[0], BASE_H - 0.08, p[2], 0.5 * w, 0.14 + 0.22 * corner, m)
                sz = (0.24, reach + 0.2, w) if axis == 0 else (w, reach + 0.2, 0.24)
                deco("sphere", p, sz, c, 1.0, texture="soil", repeats=(max(w, 0.06) / 3, 0.2, max(w, 0.06) / 3))
                u += w + 0.25 * _rc()  # gaps of bare stone, never overlaps that flicker
# Moss on the worn step ends, and soft mounds at their feet.
for side in range(4):
    for i in range(NST):
        top = RISE * (i + 1)
        depth = 0.36 * (NST - i)
        # Moss gathers where feet never fall: in the back corner of each
        # tread, against the riser above and round the open end of the step.
        # Half of each cushion is buried in the riser and its end overhangs
        # the step's edge, so only a soft wedge shows, not a disc.
        out = BASE_HALF + depth - 0.36 + (0.08 if i == NST - 1 else 0.0)
        for end in (-1, 1):
            w = 0.78 + 0.21 * ((side + i + end) % 3)
            along = end * (3.0 - w * 0.41)
            pos = (out, top - 0.012, along) if side < 2 else (along, top - 0.012, out)
            if side % 2 == 1:
                pos = (-pos[0], pos[1], pos[2]) if side < 2 else (pos[0], pos[1], -pos[2])
            cushion(*pos, 0.63 + 0.09 * i, 0.55 + 0.18 * end, i + side)
            size = (0.59, 0.19, w) if side < 2 else (w, 0.19, 0.59)
            moss_clump(*pos, *size, side * 7 + i * 3 + end, (0x5E7C38, 0x587434, 0x66843E), n=2)
    for end in (-1, 1):
        sx, sz = ((1, 0), (-1, 0), (0, 1), (0, -1))[side]
        px = sx * (BASE_HALF + 0.36 * NST - 0.24) + (sz != 0) * end * 3.9
        pz = sz * (BASE_HALF + 0.36 * NST - 0.24) + (sx != 0) * end * 3.9
        deco("sphere", (px, 0.0, pz), (2.4, 0.34, 1.7), 0x587E36, 1.0, rot=yaw_q(side + end), texture="soil",
             repeats=(0.5, 0.1, 0.4))
# The two tile courses, their joined hips, the eaves and the finial all
# share one roof model. Its origin is the centre of the pavilion ceiling.
models.append({"name": "pavilion_roof", "pos": [0, PILLAR_TOP, 0],
               "rot": IDENTITY, "scale": [1, 1, 1]})
# The lower tiles end at 10.68 m. Follow their sweep with broken mats
# of low growth where water collects in the valleys between tiles.
drip = rand_stream(951)
for sx, sz in ((1, 0), (-1, 0), (0, 1), (0, -1)):
    for start in (-8.4, -5.8, -1.6, 3.6, 6.5):
        # Set the mat into the tile lip. Dark trailing growth underneath
        # and bright fern tips above break up the gold line of the eaves.
        t = start + 0.48 + 0.92 * drip()
        y = PILLAR_TOP + 0.39 + 0.32 * (abs(t) / 9) ** 5
        mat = 0.84 + drip() * 1.14
        deco("sphere", (sx * 10.58 + sz * t, y, sz * 10.58 + sx * t),
             (0.52, 0.17, mat) if sx else (mat, 0.17, 0.52),
             0x6A9A3A, 0.99, texture="soil", repeats=(0.44, 0.3, 0.44))
        for j in range(5):
            along = t + mat * (drip() - 0.5)
            edge = 10.49 + 0.18 * drip()
            y = PILLAR_TOP + 0.39 + 0.32 * (abs(along) / 9) ** 5
            px, pz = sx * edge + sz * along, sz * edge + sx * along
            models.append({"name": "fern02" if j % 2 else "privet",
                           "pos": [r4(px), r4(y), r4(pz)],
                           "rot": q_mul(yaw_q(along), ROT_X(0 if j % 2 else math.pi)),
                           "scale": [0.41, r4(0.13 + 0.43 * drip()), 0.41]})
# Thicker moss along the whole eave line, as on ref01's green roof: low
# leafy cushions between the mats, so the tile ends read as overgrown
# rather than a clean cream row. Models only, the decoration budget is full.
for sx, sz in ((1, 0), (-1, 0), (0, 1), (0, -1)):
    for k in range(9):
        t = -9.2 + 2.3 * k + 0.9 * drip()
        y = PILLAR_TOP + 0.47 + 0.32 * (min(abs(t), 9.6) / 9) ** 5
        edge = 10.3 + 0.2 * drip()
        cushion(sx * edge + sz * t, y, sz * edge + sx * t, 0.7 + 0.7 * drip(), 0.2 + 0.16 * drip(), k + 9 * sx + 5 * sz)
# High reflected light from the open bays catches the edge of the bell.
lights.append({"pos": [-2.9, 3.8, 6.1], "color": [1.0, 0.84, 0.59],
               "intensity": 600000.0, "range": 7.0, "radius": 0.65})
# The altar, an incense bowl and a bronze bell under the roof.
solid("stone", (0, DECK_TOP + 0.56, 0), (1.8, 1.12, 1.1), collision_only=True)  # above the ledge climb
# The altar sits inside the original waist-high block. Cut stone feet,
# a shadow line under the cap, bronze fittings and a pair of votives.
for h, w, depth, t, tint in ((0.09, 1.94, 1.22, 0.18, 0x746F5C),
                              (0.24, 1.78, 1.06, 0.12, 0xC4BD97),
                              (0.52, 1.64, 0.98, 0.46, 0x988D6E),
                              (0.78, 1.78, 1.08, 0.10, 0x565746),
                              (0.91, 1.94, 1.22, 0.18, 0xC7BFA6)):
    deco("box", (0, DECK_TOP + h, 0), (w, t, depth), tint, 0.86, texture="concrete")
# A narrow brocade runner folds over the stone cap. The bronze crest
# remains visible below its hem, flanked by two timber relief panels.
deco("box", (0, DECK_TOP + 1.008, 0), (0.94, 0.016, 1.26), 0xFFEBCC,
     texture="damask", repeats=(1, 0.1, 1.3))
for side in (-1, 1):
    deco("box", (0, DECK_TOP + 0.877, side * 0.62), (0.94, 0.246, 0.02), 0xFFEBCC,
         texture="damask", repeats=(1, 0.27, 1))
    deco("box", (0, DECK_TOP + 0.763, side * 0.631), (0.94, 0.037, 0.018), 0xD4A45E, 0.53, 0.3)
    for dx in (-0.55, 0.55):
        deco("box", (dx, DECK_TOP + 0.51, side * 0.493), (0.42, 0.31, 0.024),
             0x814936, 0.81, texture="wood", repeats=(0.4, 0.1, 0.3))
        deco("box", (dx, DECK_TOP + 0.51, side * 0.509), (0.14, 0.14, 0.019),
             0xCAA15C, 0.48, 0.45, rot=ROT_Z(math.pi / 4))
    for radius, ink in ((0.38, 0x564738), (0.30, 0xB59356), (0.22, 0x734B26)):
        deco("cylinder", (0, DECK_TOP + 0.52, side * (0.56 - radius * 0.15)),
             (radius, 0.046, radius), ink, 0.45, 0.4, rot=ROT_X(math.pi / 2))
    x = 0.71 * side
    for h, width, length, ink in ((1.04, 0.22, 0.08, 0x695032), (1.18, 0.07, 0.26, 0x87623A),
                                   (1.32, 0.19, 0.06, 0xC69F5A), (1.44, 0.09, 0.22, 0xF9D39D)):
        deco("cylinder", (x, DECK_TOP + h, 0), (width, length, width), ink, 0.48)
    deco("sphere", (x, DECK_TOP + 1.6, 0), (0.05, 0.14, 0.05), 0xFFD476, emissive=[7., 3., 0.8])
    lights.append({"pos": [x, 2.91, 0], "color": [1., 0.62, 0.32], "intensity": 21000.,
                   "range": 2.5, "radius": 0.12})
    # The central columns' heads: a soot-dark iron band under a worn cedar
    # impost (daito) that keeps a ghost of its old red, and a broad cedar
    # bearing plate with a crust of dust and lichen on its top. A matching
    # iron shoe wraps the foot. Nothing here is fresh paint or green metal.
    for z in (-2.35, 2.35):
        for h, tall in ((DECK_TOP + 0.36, 0.16), (4.54, 0.12)):
            deco("cylinder", (side * 2.35, h, z), (0.765, tall, 0.765), FITTING, 0.82, 0.15,
                 texture="wood", repeats=(2, 0.2, 2))
        deco("box", (side * 2.35, 4.78, z), (0.92, 0.28, 0.92), 0x6E4C40, 0.95, texture="wood")
        deco("box", (side * 2.35, 4.97, z), (1.22, 0.12, 1.22), CEDAR_DARK, 0.95, texture="wood",
             repeats=(1, 0.2, 1))
        deco("box", (side * 2.35, 5.035, z), (1.06, 0.012, 1.06), 0x77805E, 1.0, texture="soil")
# Lifted (was 780000 over 9 m) so the deck under the roof is not murky
# from outside and a defender's silhouette reads against it (#750 r39).
lights.append({"pos": [0, 4.2, 0], "color": [1., 0.73, 0.45], "intensity": 1000000.,
               "range": 10., "radius": 1.})

# Panelled cedar screens close the north and south bays between the inner
# columns: the altar becomes a sanctum to fight round, and no line runs
# the length of the map over the deck.
for sv in (1, -1):
    x, z = W(0, 2.35 * sv)
    solid("wood", (x, DECK_TOP + 1.0, z), (0.14, 2.0, 3.95), collision_only=True)
    for (h, t, tone) in ((0.16, 0.32, CEDAR_DARK), (1.04, 1.44, 0x7A6652), (1.89, 0.22, CEDAR_DARK)):
        deco("box", (x, DECK_TOP + h, z), (0.14, t, 3.95), tone, 0.9, texture="wood", repeats=(1, t / 1.2, 3.2))
    for k in range(5):  # stiles framing four tall panels
        deco("box", (x, DECK_TOP + 1.0, z - 1.92 + k * 0.96), (0.18, 2.0, 0.09), CEDAR_DARK, 0.9, texture="wood",
             repeats=(0.2, 1.6, 0.1))
    deco("box", (x, DECK_TOP + 0.31, z), (0.17, 0.04, 3.95), 0x3E352C, 0.9)  # a dark kick-rail shadow line

# Round bronze censer, with a foot, rolled lip and pale ash inside.
deco("cylinder", (0, DECK_TOP + 1.06, 0), (0.35, 0.09, 0.35), 0x5D503E, 0.61, 0.4)
deco("sphere", (0, DECK_TOP + 1.19, 0), (0.59, 0.25, 0.59), 0x61705A, 0.47, 0.52)
deco("cylinder", (0, DECK_TOP + 1.302, 0), (0.49, 0.058, 0.49), 0xAF8752, 0.45, 0.53)
deco("cylinder", (0, DECK_TOP + 1.33, 0), (0.42, 0.012, 0.42), 0xB1A794, 0.95)
for k in (-1, 0, 1):
    cylinder_between((k * 0.05, DECK_TOP + 1.32, 0), (k * 0.13, DECK_TOP + 1.64 + 0.03*k, 0),
                     0.018, 0x572F26)
# A tall cedar backboard stands on the altar behind the censer, with the
# shrine's bronze mirror on it: it closes the east-west line through the
# sanctum between the two perches.
BRONZE_MIRROR = 0x6A5A3A
_bz = -0.47  # plan u 0.47, the altar's east half
solid("wood", (0, DECK_TOP + 1.0 + 0.9, _bz), (1.7, 1.8, 0.14), collision_only=True)
deco("box", (0, DECK_TOP + 1.9, _bz), (1.62, 1.72, 0.1), 0x6E5442, 0.9, texture="wood", repeats=(1.2, 1.3, 0.1))
for dx in (-0.83, 0.83):
    deco("box", (dx, DECK_TOP + 1.9, _bz), (0.1, 1.82, 0.16), CEDAR_DARK, 0.9, texture="wood", repeats=(0.1, 1.4, 0.1))
for dy in (1.02, 2.78):
    deco("box", (0, DECK_TOP + dy, _bz), (1.78, 0.1, 0.16), CEDAR_DARK, 0.9, texture="wood", repeats=(1.3, 0.1, 0.1))
deco("box", (0, DECK_TOP + 2.92, _bz), (1.95, 0.08, 0.3), CEDAR_DARK, 0.9, texture="wood", repeats=(1.4, 0.1, 0.2))
deco("cylinder", (0, DECK_TOP + 2.05, _bz + 0.06), (0.62, 0.03, 0.62), BRONZE_MIRROR, 0.32, 0.85, rot=ROT_X(math.pi / 2))
deco("cylinder", (0, DECK_TOP + 2.05, _bz + 0.075), (0.5, 0.012, 0.5), 0xB39A6A, 0.22, 0.95, rot=ROT_X(math.pi / 2))
# The bonsho: a patinated bronze temple bell under its own beam, with a
# dragon loop, domed crown, cast bands, a lip and a striking boss, and the
# roped log that rings it.
BX, BZ, BY = -4.7, 4.7, PILLAR_TOP - 1.6  # bell centre: its lip clears a standing head
BRONZE, BRONZE_DARK = 0x4A4636, 0x2C2A22  # old bronze, browned, a faint green bloom in the hollows
deco("box", (BX, PILLAR_TOP - 0.42, BZ), (0.34, 0.4, 4.6), CEDAR_DARK, 0.88, texture="wood")
deco("box", (BX, BY + 0.98, BZ), (0.12, 0.42, 0.34), BRONZE_DARK, 0.45, 0.8)
deco("cylinder", (BX, PILLAR_TOP - 0.85, BZ), (0.07, 0.5, 0.07), 0x2E2A26, 0.6, 0.5)
deco("sphere", (BX, BY + 0.58, BZ), (0.86, 0.62, 0.86), BRONZE, 0.42, 0.85)
deco("cylinder", (BX, BY, BZ), (0.86, 1.2, 0.86), BRONZE, 0.42, 0.85)
for (dy, d, h) in ((0.5, 0.9, 0.06), (0.05, 0.9, 0.05), (-0.25, 0.9, 0.05), (-0.58, 0.96, 0.14)):
    deco("cylinder", (BX, BY + dy, BZ), (d, h, d), BRONZE_DARK, 0.45, 0.8)
for yaw in (0.0, math.pi / 2):
    deco("box", (BX, BY + 0.25, BZ), (0.9, 0.5, 0.05), BRONZE_DARK, 0.45, 0.8, rot=yaw_q(yaw))
for ka in range(4):  # rows of cast bosses in the upper panels
    for kb in range(3):
        ang = math.pi / 4 + ka * math.pi / 2
        deco("sphere", (BX + 0.44 * math.cos(ang) + 0.06 * (kb - 1) * math.sin(ang), BY + 0.38 - 0.13 * kb,
                        BZ + 0.44 * math.sin(ang) - 0.06 * (kb - 1) * math.cos(ang)), (0.07, 0.07, 0.07),
             BRONZE_DARK, 0.45, 0.8)
deco("cylinder", (BX + 0.44, BY - 0.35, BZ), (0.2, 0.04, 0.2), 0x8A7A4E, 0.45, 0.7, rot=ROT_Z(math.pi / 2))
deco("cylinder", (BX + 1.45, BY - 0.35, BZ), (0.22, 1.7, 0.22), 0x8E7556, 0.9, rot=ROT_Z(math.pi / 2),
     texture="wood")
# Two old hemp ropes carry the striker from the bell beam: dark with age
# and handling, slung from the beam's underside and wrapping the log, so
# they read as rope under load rather than pale rods ending in mid-air.
for dx in (0.95, 1.95):
    for offset in (-0.068, 0.068):
        deco("cylinder", (BX + dx + offset, BY - 0.35, BZ), (0.254, 0.038, 0.254),
             0xAF9063, 0.88, rot=ROT_Z(math.pi / 2))
    top_y, low_y = PILLAR_TOP - 0.23, BY - 0.35 - 0.1  # into the joist over the bell bay
    deco("cylinder", (BX + dx, (top_y + low_y) / 2, BZ), (0.042, top_y - low_y, 0.042), 0x5C4D3A, 1.0)
    deco("cylinder", (BX + dx, BY - 0.35, BZ), (0.27, 0.09, 0.27), 0x4E4233, 1.0, rot=ROT_Z(math.pi / 2))
# Stone lanterns at the corners of the clearing.
for (u, v) in ((13.5, 13.5), (-13.5, 13.5), (13.5, -13.5), (-13.5, -13.5)):
    lantern(u, v, light=True)
# Weeping cherries frame the clearing and half hide the pavilion.
for k, (u, v) in enumerate(((16.5, 6.5), (16.5, -6.5), (-7.0, 17.5), (-7.0, -17.5))):
    cherry(u, v, 900 + k, 1.05, weeping=True)

# --- The western stream -----------------------------------------------------------------------

# One sunken wading floor under the whole stream band: the rolling moss is
# above it everywhere except in the bed, so only the bed reads as water.
WU0, WU1 = -64.0, -32.0
x0, z0 = W(WU0, -HALF - 1)
x1, z1 = W(WU1, HALF + 1)
solid("water", ((x0 + x1) / 2, WATER_FLOOR - 0.3, (z0 + z1) / 2), (abs(x1 - x0), 0.6, abs(z1 - z0)), color=0x4C4A3B)
x0, z0 = W(WU0, -EDGE)
x1, z1 = W(WU1, EDGE)
# A dark, tea-clear brook (ref03): a deep olive-brown tint, glossy enough
# to catch the sky, and thin enough that the wet gravel and the pale
# stones on the bottom show through instead of a milky blue sheet.
# A lower opacity passes less of the grazing sky sheen through the blend,
# so the brook reads clear and dark over its bed, not as a pale sheet.
# The sky sheen is blended at the sheet's opacity, so a thinner sheet
# reads as clear water over its stones (ref03) rather than a pale
# grey-blue plane with stones floating on it (#750 r39).
deco("box", ((x0 + x1) / 2, WATER_SURFACE, (z0 + z1) / 2), (abs(x1 - x0), 0.04, abs(z1 - z0)), 0x1C2A22, 0.34,
     0.0, opacity=0.5, texture="pool", repeats=(24, 1, 1.5))
# Wet shingle just above the wading floor: a warm grey-brown gravel that
# shows through the clear water. The terrain masks both sides.
for reach in range(5):
    deco("box", (-140 + reach * 70, WATER_FLOOR + 0.005, (z0 + z1) / 2),
         (70, 0.02, abs(z1 - z0)), 0x2C2A22, 0.98, texture="soil", repeats=(24, 1, 11))
# Pale, rounded river stones scattered over the bed (ref03): flattened
# pebbles a hand to a forearm across, sunk to the waterline so they break
# the surface here and there. Decoration only; the wading floor is flat.
# Only the big ones lie high enough to show, and those break the surface
# with a low wet crown rather than standing proud of it like bubbles.
peb = rand_stream(7031)
for k in range(64):
    pv = -73 + k * 2.3 + 1.2 * peb()
    if abs(abs(pv) - BRIDGE_V) < 2.5:
        continue
    pu = stream_u(pv) + (STREAM_HALF - 0.4) * (2 * peb() - 1)
    x, z = W(pu, pv)
    s = 0.22 + 0.42 * peb() ** 1.6
    # Wet stones, a shade darker than dry ones, bedded in the gravel: only
    # the largest crowns break the surface, the rest lie under the water.
    tone = (0x8E8B7A, 0x7C7A6A, 0x9A9583, 0x666A5C)[k % 4]
    if s < 0.42:
        peb()
        peb()
        continue
    deco("sphere", (x, WATER_SURFACE - 0.42 * s, z), (s * (1.1 + 0.4 * peb()), s * 0.7, s),
         tone, 0.5, rot=yaw_q(peb() * 6.28), texture="concrete", repeats=(0.3, 0.2, 0.3))
# Low shelves of wet, fractured rock alternate between banks. Set the
# inner stones in the shallows and embed the larger ones into the slope.
# Mirrored in v like the rest of the cover: the larger shelves collide.
for n in range(22):
    for sv in (1, -1):
        bank_rng = rand_stream(79900 + n)
        v = 1.2 + n * 3.25 + bank_rng()
        if abs(v - BRIDGE_V) < 3:
            continue
        side = (-1) ** n
        for j in range(3):
            pv = sv * (v + 1.45 * (j - 1) + bank_rng() * 0.6)
            pu = stream_u(pv) + side * (STREAM_HALF + 0.45 + bank_rng() - 0.56 * j)
            x, z = W(pu, pv)
            w = 1.94 + 0.69 * bank_rng() - 0.62 * j
            h = (1.36, 0.86, 0.48)[j] + bank_rng() * 0.24
            y = max(WATER_SURFACE - 0.12, ground(pu, pv) - 0.15)
            rock = (0x485253, 0x89908C, 0x465059, 0x6B7370)[(n+j) % 4]
            if abs(pv) <= 2.0:  # the ford: knee-high at most, so nothing there looks like cover
                h = min(h, max(0.3, 2 * (WATER_FLOOR + 0.5 - y)))
            deco("sphere", (x, y, z), (w, h, w * 0.58), rock, 0.58, texture="concrete",
                 rot=q_mul(yaw_q(sv * (2.4 * n + j)), ROT_X(side * (0.22 + 0.14*j))), repeats=(0.8, 0.6, 0.8))
            if y + h / 2 - WATER_FLOOR > 0.55 and abs(pv) > 2.0:  # cover that looks like cover is; v=0 stays a ford
                solid("stone", (x, y, z), (w * 0.66, h * 0.8, w * 0.4), yaw_q(sv * (2.4 * n + j)), collision_only=True)
            if j == 0:
                # A leafy tuft on the rock, no moss cap: a soil dome over the
                # crown read as a green pancake.
                if y + h / 2 - ground(pu, pv) > 0.55:
                    cushion(x, y + h * 0.5, z, 1.65, 1.17, n)
                plant("fern02", pu + side * 0.94, pv, 1.32, n)
            if j == 2 and n % 2 == 0:
                # Small broken pieces at the waterline beside the parent rock,
                # wet and dark, on every other shoal (pale ones read as floating).
                # Leave patches of exposed gravel between the shoals.
                deco("sphere", (x + 0.46 * sv, WATER_SURFACE - 0.1, z + side * 0.31),
                     (0.56, 0.39, 0.41), 0x8E948A if n % 3 else 0x5E6A6C, 0.54, texture="concrete",
                     rot=q_mul(yaw_q(sv * (n)), ROT_X(0.54)), repeats=(0.44, 0.3, 0.38))
            if j == 1:
                deco("box", (x + 0.92 * sv, WATER_SURFACE + 0.28, z), (1.36, 0.82, 1.06),
                     0xCFDA94, 0.93, texture="reed_bed", rot=yaw_q(sv * (n * 1.32)), repeats=(1, 1, 1))
        for j in range(6):
            pv = sv * (v + 4.7 * (bank_rng() - 0.5))
            pu = stream_u(pv) + side * (STREAM_HALF + 1.14 + 0.85 * bank_rng())
            plant(("fern02", "shrub04", "grass")[j % 3], pu, pv, 1.05 + bank_rng(), n*6+j)
# The cut bank itself: low moss cushions and grass tussocks along the lip
# and down the slope to the waterline, so the terrain's facets are hidden
# under a soft, overhanging green edge as in ref03. Knee high at most and
# visual only: the bank stays open to wade in and out of.
lip = rand_stream(7033)
for k in range(110):
    pv = -73 + k * 1.33 + 0.6 * lip()
    if abs(abs(pv) - BRIDGE_V) < 3.2:
        continue
    side = 1 if k % 2 else -1
    pu = stream_u(pv) + side * (STREAM_HALF + 0.35 + 1.5 * lip())
    x, z = W(pu, pv)
    y = max(WATER_SURFACE, ground(pu, pv)) - 0.05
    if k % 3 == 0:
        plant("grass", pu, pv, 1.2 + 0.8 * lip(), 4000 + k)
    else:
        cushion(x, y, z, 1.1 + 0.9 * lip(), 0.5 + 0.35 * lip(), 4000 + k)
        bank_plants.append(models[-1])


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
        # The tread's body: dark stringers under the planks.
        deco("box", (pos[0], top - 0.32, pos[2]), (size[0], 0.36, size[2] - 0.5), 0x4A3F30, 0.95, texture="wood")
    # Planks laid across the stringers, each its own weathered board with a
    # little gap, lift and wear, so the deck reads as timber, not a box.
    pr = rand_stream(seed + 90)
    a = -span / 2
    while a < span / 2 - 0.05:
        w = 0.24 + 0.06 * pr()
        t = min(1.0, (a + w / 2 + span / 2) / span)
        top = gw + (ge - gw) * t + 0.45 * math.sin(math.pi * t) + 0.08
        x, z = W(uc + a + w / 2, v + (pr() - 0.5) * 0.12)
        slope = math.atan2((ge - gw) / span + 0.45 * math.pi / span * math.cos(math.pi * t), 1.0)
        tone = (0x8C8270, 0x7E7564, 0x968C78, 0x746C5C, 0x887E6A)[int(pr() * 5)]  # weathered grey cedar
        deco("box", (x, top - 0.03 + 0.012 * pr(), z), (2.3 + 0.1 * pr(), 0.07, w - 0.025), tone, 0.92,
             rot=q_mul(ROT_X(slope + (pr() - 0.5) * 0.02), ROT_Z((pr() - 0.5) * 0.015)), texture="wood",
             repeats=(0.8, 0.05, 0.1))
        a += w
    rail_y = max(gw, ge) + 0.6
    for side in (-1.1, 1.1):
        x0, z0 = W(uc - span / 2, v + side)
        x1, z1 = W(uc + span / 2, v + side)
        solid("timber", ((x0 + x1) / 2, rail_y + 0.75, (z0 + z1) / 2), (0.12, 0.12, abs(z1 - z0)),
              collision_only=True)
        # A round handrail of grey, sun-bleached cedar.
        deco("cylinder", ((x0 + x1) / 2, rail_y + 0.75, (z0 + z1) / 2), (0.11, abs(z1 - z0), 0.11), 0x8A8478, 0.9,
             rot=ROT_X(math.pi / 2), texture="wood", repeats=(0.3, abs(z1 - z0) / 1.5, 0.3))
        for k in range(6):
            pu = uc - span / 2 + k * span / 5
            px, pz = W(pu, v + side)
            solid("timber", (px, rail_y - 0.2, pz), (0.16, 2.0, 0.16), collision_only=True)
            # Round posts, greyed and green at the foot, each under a bronze
            # giboshi: the onion cap of a Japanese bridge post.
            deco("cylinder", (px, rail_y - 0.2, pz), (0.17, 2.0, 0.17), 0x7E786C, 0.9, texture="wood",
                 repeats=(0.3, 1.2, 0.3))
            deco("cylinder", (px, rail_y + 0.83, pz), (0.2, 0.06, 0.2), 0x4E5A4E, 0.6)
            deco("sphere", (px, rail_y + 0.93, pz), (0.2, 0.2, 0.2), 0x55665A, 0.55)
            deco("cylinder", (px, rail_y + 1.06, pz), (0.035, 0.12, 0.035), 0x55665A, 0.55)
    # Piles carry the span down into the bed, dark and wet below the waterline.
    for du in (-0.55 * STREAM_HALF, 0.55 * STREAM_HALF):
        t = (du + span / 2) / span
        top = gw + (ge - gw) * t + 0.45 * math.sin(math.pi * t) + 0.08
        for dv in (-0.85, 0.85):
            px, pz = W(uc + du, v + dv)
            h_ = top - 0.5 - (WATER_FLOOR - 0.3)
            deco("cylinder", (px, WATER_FLOOR - 0.3 + h_ / 2, pz), (0.22, h_, 0.22), 0x4A4438, 0.95,
                 texture="wood", repeats=(0.3, h_ / 1.2, 0.3))
    # A boarded screen on the mid-span rail facing the enemy half: chest
    # cover for whoever is caught crossing.
    sv_ = 1 if v > 0 else -1
    mid = gw + (ge - gw) * 0.5 + 0.45 + 0.08
    sx_, sz_ = W(uc, v - 0.95 * sv_)
    solid("timber", (sx_, mid + 0.5, sz_), (0.12, 1.0, 1.8), collision_only=True)
    deco("box", (sx_, mid + 0.5, sz_), (0.1, 0.96, 1.78), 0x7F6E55, 0.92, texture="wood", repeats=(0.1, 0.7, 1.3))
    for dz in (-0.9, 0.9):
        deco("box", (sx_, mid + 0.55, sz_ + dz), (0.14, 1.1, 0.12), 0x6E5F48, 0.9, texture="wood", repeats=(0.1, 0.8, 0.1))
    for k in range(3):
        boulder(uc + (-1) ** k * (STREAM_HALF + 5.0), v + math.copysign(3.5 - 3.5 * k, v), 1.1, seed + k)


footbridge(BRIDGE_V, 31)
footbridge(-BRIDGE_V, 31)

r = rand_stream(750)
# River boulders in and along the bed, and wildflowers, ferns and reeds on
# the banks: low concealment and some hard cover along the flank.
for k in range(8):
    v = 4 + k * 9.2 + 3 * r()
    side = (-1) ** k
    u = stream_u(v) + side * (STREAM_HALF + 2.5 + 2.5 * r())
    sc = 1.0 + 0.6 * r()
    if abs(v - BRIDGE_V) < 6:
        continue
    for sv in (1, -1):
        boulder(u, v * sv, sc, 100 + 2 * k)
for k in range(58):
    v = -72 + k * 2.5 + r()
    side = (-1) ** k
    u = stream_u(v) + side * (STREAM_HALF + 2.0 + 3.0 * r())
    flowers(u, v, 300 + k, 3)
    grass("tall_grass", stream_u(v) - side * (STREAM_HALF + 1.6 + r()), v + 1, 1.1 + 0.4 * r(), k)
for k in range(44):
    v = -72 + k * 3.3 + r()
    side = (-1) ** (k // 2)
    u = stream_u(v) + side * (STREAM_HALF + 3.5 + 4.0 * r())
    plant(("fern02", "shrub02", "shrub03", "fern02")[k % 4], u, v, 0.9 + 0.5 * r(), k)

# Wet cobbles and gravel along the waterline: the bank turns from moss to
# dark, glistening stone where the stream laps it.
rb = rand_stream(760)
v = -74.0
while v < 74.0:
    v += 0.9 + 0.7 * rb()
    for side in (-1, 1):
        if abs(abs(v) - BRIDGE_V) < 2.5 and rb() < 0.5:
            continue
        u = stream_u(v) + side * (STREAM_HALF - 0.1 + 0.9 * rb())
        x, z = W(u, v)
        sz = 0.35 + 0.45 * rb()
        tone = (0x4E5650, 0x5A615A, 0x454C48, 0x646A60)[int(rb() * 4)]
        deco("sphere", (x, ground(u, v) - 0.06 + 0.04 * rb(), z), (sz, 0.16 + 0.1 * rb(), sz * (0.6 + 0.3 * rb())),
             tone, 0.35, rot=yaw_q(rb() * 6.28), texture="concrete", repeats=(0.2, 0.1, 0.2))

# --- Spawns: ruins in the north, a torii in the south -----------------------------------------


RUIN_LOG = []


def open_lane(u0, v0, u1, v1):
    """Leave a worn path where the wall stood, clear of bamboo and boulders."""
    length = math.hypot(u1 - u0, v1 - v0)
    n = max(1, int(length / 1.6))
    for k in range(n):
        t = (k + 0.5) / n
        u, v = u0 + (u1 - u0) * t, v0 + (v1 - v0) * t
        HARD.append((u, v, (length / n + 0.05) / 2 + 0.4))
        FOOT.append((u, v))


def ruin_wall(u0, v0, u1, v1, h, seed, min_frac=0.55, thin=True):
    """A broken stone wall: hard cover, its top ragged."""
    r = rand_stream(seed)
    n = max(1, int(math.hypot(u1 - u0, v1 - v0) / 1.6))
    # Thin the mid-ring maze into readable lanes: the centre lane keeps only
    # waist-high stone, and two in five short stubs around it are gone.
    um_, vm_ = (u0 + u1) / 2, abs(v0 + v1) / 2
    if thin and 12 <= vm_ <= 45 and abs(um_) <= 35:
        if abs(um_) <= 6:
            h, min_frac = min(h, 1.1), 1.0
        elif math.hypot(u1 - u0, v1 - v0) <= 6 and (round(um_ * 3.7) * 7 + round(vm_ * 5.3) * 13) % 5 < (3 if abs(um_) < 18 and vm_ > 15 else 2):
            return
    # Open the short cross walls on both approaches. Keep the spawn
    # screens, the stream weirs, the central gate and the long lane walls.
    if 8 <= vm_ < 45 and stream_u(vm_) + STREAM_HALF < um_ < 47 and math.hypot(u1 - u0, v1 - v0) <= 7:
        open_lane(u0, v0, u1, v1)
        return
    RUIN_LOG.append((u0, v0, u1, v1, h, seed))
    # The ragged heights are drawn first, so the stonework's own draws never
    # move the cover. Two clear heights: a wall you crouch behind (1.1 m, past the 1.0 m ledge climb) or one
    # you cannot see over (≥2.2 m), nothing that only looks climbable.
    heights_ = [h * (min_frac + (1 - min_frac) * r()) for _ in range(n)]
    heights_ = [x if x <= 0.85 or x >= 2.2 else (1.1 if x < 1.4 else 2.2) for x in heights_]
    for k in range(n):
        t0, t1 = k / n, (k + 1) / n
        a = (u0 + (u1 - u0) * t0, v0 + (v1 - v0) * t0)
        b = (u0 + (u1 - u0) * t1, v0 + (v1 - v0) * t1)
        hh = heights_[k]
        (xa, za), (xb, zb) = W(*a), W(*b)
        psi = math.atan2(-(zb - za), xb - xa)
        um, vm = (a[0] + b[0]) / 2, (a[1] + b[1]) / 2
        y = ground(um, vm)
        pos = ((xa + xb) / 2, y + hh / 2 - 0.3, (za + zb) / 2)
        size = (math.hypot(xb - xa, zb - za) + 0.05, hh + 0.6, 0.7)
        solid("stone", pos, size, yaw_q(psi), collision_only=True)
        HARD.append((um, vm, size[0] / 2 + 0.4))
        FOOT.append((um, vm))
        # Dry-laid courses of dressed blocks, each a little proud or shy of
        # the face and its own shade, the top course broken and slumped.
        seg_len, cx, cz = size[0], pos[0], pos[2]
        ex, ez = math.cos(psi), -math.sin(psi)  # along the wall
        nx, nz = math.sin(psi), math.cos(psi)  # across it
        courses = max(1, round((hh + 0.3) / 0.8))
        # Courses of uneven height, as stone came from the quarry: a deep
        # footing course, thinner ones above.
        wts = [1.25 if c == 0 else 0.7 + 0.6 * r() for c in range(courses)]
        cys = [0.0]
        for wgt in wts:
            cys.append(cys[-1] + (hh + 0.3) * wgt / sum(wts))
        for c in range(courses):
            ch = cys[c + 1] - cys[c]
            t = -seg_len / 2 + (0.0 if c % 2 == 0 else -0.35)
            while t < seg_len / 2:
                bl = 1.8 + 1.1 * r()
                t0, t1 = max(t, -seg_len / 2), min(t + bl, seg_len / 2)
                t = t + bl
                if t1 - t0 < 0.12:
                    continue
                mid = (t0 + t1) / 2
                face = (r() - 0.5) * 0.1
                tone = GRANITE_TONES[int(r() * 5)]
                bh = ch - 0.008 - (0.14 * r() if c == courses - 1 else 0)
                # Each stone settled its own way: a slight roll and pitch,
                # and turned end for end so the grain never repeats.
                tilt = q_mul(yaw_q(psi + (r() - 0.5) * 0.02 + math.pi * (r() < 0.5)),
                             q_mul(ROT_Z((r() - 0.5) * 0.008), ROT_X((r() - 0.5) * 0.008)))
                deco("box", (cx + ex * mid + nx * face, y - 0.3 + cys[c] + bh / 2 + 0.004, cz + ez * mid + nz * face),
                     (t1 - t0 - 0.03, bh, 0.68 + 0.04 * r()), tone, 0.96, rot=tilt, texture="granite",
                     repeats=((t1 - t0) / 1.0, bh / 1.0, 0.5))
        # Mortar-dark core behind the joints, so gaps read as depth, not sky.
        core_top = y - 0.3 + cys[-1] - 0.16

        # Thin enough that no block's face, slumped and turned, dips behind it.
        deco("box", (cx, (y - 0.3 + core_top) / 2, cz), (seg_len - 0.04, core_top - y + 0.3, 0.42), 0x45473F, 1.0,
             rot=yaw_q(psi), texture="granite", repeats=(seg_len / 1.0, 1.5, 0.2))
        # Moss along the broken top and a damp, mossy grime band at the foot.
        # Earth and moss washed against the foot, burying the lowest joint.
        deco("sphere", (cx, y - 0.08, cz), (seg_len + 0.5, 0.3, 1.2), 0x5C6E3E, 1.0, rot=yaw_q(psi),
             texture="soil", repeats=(seg_len / 2.5, 0.2, 0.4))
        if False:  # (moss caps on the broken tops read as pancakes)
            deco("sphere", (cx, y - 0.3 + cys[-1] - 0.01, cz), (seg_len * (0.5 + 0.4 * r()), 0.11, 0.6),
                 STONE_MOSS, 1.0, rot=yaw_q(psi + (r() - 0.5) * 0.05), texture="soil",
                 repeats=(seg_len / 2.5, 0.05, 0.3))
        # Fallen spalls and weathered stones half sunk at the foot, so the
        # wall stands in its own rubble rather than on clean turf.
        for _ in range(1 if r() < 0.42 else 0):
            o, sd = (r() - 0.5) * seg_len, (0.62 + 0.25 * r()) * (1 if r() < 0.5 else -1)
            k_ = 0.7 + 0.8 * r()
            models.append({"name": "temple_rock",
                           "pos": [r4(cx + ex * o + nx * sd), r4(ground(um + (r() - 0.5) * 0.01, vm) - 0.08), r4(cz + ez * o + nz * sd)],
                           "rot": q_mul(yaw_q(r() * 6.28), ROT_X((r() - 0.5) * 0.6)),
                           "scale": [r4(2.4 * k_), r4(2.0 * k_), r4(1.6 * k_)]})


PLASTER_TONES = (0xCDAE84, 0xC4A57C, 0xD2B58C, 0xBEA076, 0xC9AA80)  # earthen ochre, greyed by weather


def tsuiji(u0, v0, u1, v1, seed, h=2.4):
    """A plaster compound wall. Where an east-west run reaches into the
    stream bed, the plaster stops at the bank and the line carries on
    across the shallows as a stone weir of the same height."""
    if v0 == v1:
        lo, hi = min(u0, u1), max(u0, u1)
        c = stream_u(v0)
        b0, b1 = c - STREAM_HALF - 0.4, c + STREAM_HALF + 0.4
        if lo < b1 and hi > b0:
            if lo < b0 < hi and hi <= b1:
                _tsuiji(lo, v0, b0, v0, seed, h)
                ruin_wall(b0, v0, hi, v0, h, seed + 900, 0.95)
                return
            if lo < b1 < hi and lo >= b0:
                ruin_wall(lo, v0, b1, v0, h, seed + 900, 0.95)
                _tsuiji(b1, v0, hi, v0, seed, h)
                return
    _tsuiji(u0, v0, u1, v1, seed, h)


def _tsuiji(u0, v0, u1, v1, seed, h=2.4):
    """A tsuiji-bei: an earthen compound wall on a stone footing, its
    weathered ochre plaster under a coping of grey tiles. Each bay of about
    3.6 m steps with the ground, and some have lost plaster to the clay."""
    r = rand_stream(seed)
    L = math.hypot(u1 - u0, v1 - v0)
    n = max(1, round(L / 3.6))
    for k in range(n):
        t0, t1 = k / n, (k + 1) / n
        a = (u0 + (u1 - u0) * t0, v0 + (v1 - v0) * t0)
        b = (u0 + (u1 - u0) * t1, v0 + (v1 - v0) * t1)
        (xa, za), (xb, zb) = W(*a), W(*b)
        psi = math.atan2(-(zb - za), xb - xa)
        yaw = yaw_q(psi)
        um, vm = (a[0] + b[0]) / 2, (a[1] + b[1]) / 2
        y = min(ground(*a), ground(*b), ground(um, vm))
        cx, cz = (xa + xb) / 2, (za + zb) / 2
        seg = math.hypot(xb - xa, zb - za) + 0.03
        nx, nz = math.sin(psi), math.cos(psi)  # across the wall
        top = y + h
        # Up to the ridge tiles: no head shows over a coping a round passes through.
        solid("stone", (cx, (y - 0.6 + top + 0.38) / 2, cz), (seg, top + 0.38 - y + 0.6, 0.8), yaw,
              collision_only=True)
        HARD.append((um, vm, seg / 2 + 0.4))
        FOOT.append((um, vm))
        # Footing of dressed stone, buried at the foot.
        deco("box", (cx, y - 0.1, cz), (seg + 0.02, 1.0, 0.96), (0x8E8C7E, 0x85857A, 0x96927F)[k % 3], 0.95,
             rot=yaw, texture="granite", repeats=(seg / 1.0, 1.0, 1.0))
        # The plastered clay body, its tone drifting from bay to bay.
        body_h = top - (y + 0.4)
        # Weathered lime render over the clay, its tone drifting from bay
        # to bay: a fine mottle (the cracked-concrete scan read as camouflage).
        deco("box", (cx, y + 0.4 + body_h / 2, cz), (seg, body_h, 0.74), PLASTER_TONES[int(r() * 5)], 0.97,
             rot=yaw, texture="limewash", repeats=(seg / 3.2, body_h / 3.2, 0.5))
        # Coping: two tiled slopes and a ridge, overhanging both faces.
        for side in (1, -1):
            deco("box", (cx + nx * side * 0.34, top + 0.12, cz + nz * side * 0.34), (seg + 0.06, 0.09, 0.8),
                 (0x5A5F60, 0x535859)[k % 2], 0.8, rot=q_mul(yaw, ROT_X(side * 0.42)), texture="roof_tile",
                 repeats=(seg / 1.6, 0.1, 0.5))
        deco("box", (cx, top + 0.3, cz), (seg + 0.08, 0.16, 0.24), 0x41464A, 0.75, rot=yaw, texture="roof_tile",
             repeats=(seg / 1.6, 0.1, 0.15))
        # A row of round eave tiles along each edge, so the coping ends in
        # fired clay rather than the cut edge of a slab.
        for side in (1, -1):
            deco("cylinder", (cx + nx * side * 0.7, top - 0.035, cz + nz * side * 0.7), (0.15, seg + 0.06, 0.15),
                 0x4C5153, 0.7, rot=q_mul(yaw, ROT_Z(math.pi / 2)), texture="roof_tile", repeats=(0.5, seg / 0.3, 0.5))
        # Rain splash and rising damp darken the plaster's foot.
        # Splash and rising damp fading upward: three thin veils, each
        # taller and fainter, so the band has no ruled top edge.
        for _k, (_bh, _op) in enumerate(((0.3, 0.16), (0.55, 0.13), (0.85, 0.1))):
            deco("box", (cx, y + 0.4 + _bh / 2, cz), (seg + 0.002 * (_k + 1), _bh, 0.76 + 0.002 * _k), 0x5E4E38, 1.0,
                 rot=yaw, texture="soil", repeats=(seg / 1.2, 0.45, 0.5), opacity=_op)
        # A cedar post closes each end of the run, so the plaster never
        # ends in a bare cut face.
        for end, t in ((k == 0, -1), (k == n - 1, 1)):
            if not end:
                continue
            ex, ez = cx + t * (seg / 2 - 0.08) * math.cos(psi), cz - t * (seg / 2 - 0.08) * math.sin(psi)
            deco("box", (ex, y + 0.4 + body_h / 2 + 0.05, ez), (0.24, body_h + 0.1, 0.84), CEDAR_DARK, 0.9,
                 rot=yaw, texture="wood", repeats=(0.2, body_h / 1.5, 0.4))
        if r() < 0.0:  # moss where the coping holds the damp
            side = 1 if r() < 0.5 else -1
            deco("box", (cx + nx * side * 0.36, top + 0.175, cz + nz * side * 0.36), (seg * (0.4 + 0.4 * r()), 0.02, 0.5),
                 STONE_MOSS, 1.0, rot=q_mul(yaw, ROT_X(side * 0.42)), texture="soil", repeats=(0.3, 0.05, 0.2),
                 opacity=0.8)


def fallen_pillar(u, v, phi, length):
    x, z = W(u, v)
    y = ground(u, v) + 0.32
    psi = math.radians(90.0 + phi)
    deco("cylinder", (x, y, z), (0.7, length, 0.7), STONE, 0.95, rot=q_mul(yaw_q(psi), ROT_Z(math.pi / 2)),
         texture="paving")
    solid("column", (x, y, z), (length, 0.62, 0.62), yaw_q(psi), collision_only=True)


TU, TV = 3.0, -58.0
# North: the defenders' ruined temple court.
# Both courts share one plan (mirrored in v): a front wall either side of
# the gate, a back wall behind it and two side walls.
COURT_WALLS = ((-20, 57, -10, 57.5, 2.4), (16, 57.5, 26, 56.5, 2.4),
               (-20, 57, -21, 66, 2.0), (26, 56.5, 27, 64, 1.8))
for k, (a0, b0, a1, b1, hh) in enumerate(COURT_WALLS):
    for sv in (1, -1):
        ruin_wall(a0, b0 * sv, a1, b1 * sv, hh, 1 + k, 0.8)
# Behind the gate a compound wall hides both spawn points from the gate
# axis; the courts open round its ends. Long compound walls flank them.
for sv in (1, -1):
    tsuiji(-12, 62.5 * sv, 18, 62.5 * sv, 20 + (sv < 0))
    # A gate from the stream lane into the rear alley, so the west flank
    # is a lane rather than a detour.
    tsuiji(-30, 44 * sv, -30, 54.0 * sv, 22 + (sv < 0))
    tsuiji(-30, 56.8 * sv, -30, 74.5 * sv, 28 + (sv < 0))
    # A breach two-thirds up lets the corner field loop back to the rear court.
    tsuiji(36, 46 * sv, 36, 59.5 * sv, 24 + (sv < 0))
    tsuiji(36, 63.5 * sv, 36, 74.5 * sv, 26 + (sv < 0))
for (u, v) in ((TU - 3.0, -TV), (TU + 3.0, -TV)):  # the broken gate posts, where Blue's torii stands
    x, z = W(u, v)
    y = ground(u, v)
    solid("column", (x, y + 1.6, z), (0.55, 3.2, 0.55), collision_only=True)
    deco("box", (x, y + 1.6, z), (0.55, 3.2, 0.55), STONE, 0.95, texture="concrete", repeats=(0.8, 4.5, 0.8))
    deco("box", (x, y + 3.25, z), (0.75, 0.2, 0.75), STONE_MOSS, 1.0, texture="soil")
for sv in (1, -1):
    fallen_pillar(16, 54 * sv, 20 * sv, 4.5)
    fallen_pillar(-20, 49 * sv, -35 * sv, 3.8)
    lantern(-12, 64 * sv)
    lantern(22, 64 * sv)
lantern(TU - 5.5, -TV - 1.0, light=True)
lantern(TU + 5.5, -TV - 1.0, light=True)
# South: the attackers' torii, half lost in the bamboo.
TORII_RED = 0xF0684A  # vermilion lacquer, sun-faded and chalky
TORII_WORN = 0xA06A52  # lacquer worn back to grey-brown timber at the foot
TORII_BLACK = 0x2B2724  # the black-lacquered kasagi cap


def torii_beam(xt, y, zt, length, h, d, color, sweep, rough=0.8, segs=7):
    """A beam along world z whose ends sweep up by `sweep` metres, built
    from short segments that each follow the curve's slope."""
    for k in range(segs):
        z0, z1 = -length / 2 + k * length / segs, -length / 2 + (k + 1) * length / segs
        zc = (z0 + z1) / 2
        lift = lambda zz: sweep * (2 * zz / length) ** 4  # noqa: E731
        slope = (lift(z1) - lift(z0)) / (z1 - z0)
        rot = axis_q((1, 0, 0), -math.atan(slope))
        seg = math.hypot(z1 - z0, lift(z1) - lift(z0)) + 0.02
        deco("box", (xt, y + lift(zc), zt + zc), (d, h, seg), color, rough, rot=rot, texture="wood",
             repeats=(0.3, 0.2, seg / 1.4))


for su in (TU - 3.0, TU + 3.0):
    x, z = W(su, TV)
    y = ground(su, TV)
    solid("timber", (x, y + 2.6, z), (0.5, 5.2, 0.5), collision_only=True)
    # Lacquered post with the grain showing through, the lacquer worn to
    # timber where hands and rain splash reach, on a black kamebara foot.
    deco("cylinder", (x, y + 2.7, z), (0.5, 5.0, 0.5), TORII_RED, 0.78, texture="wood", repeats=(1.0, 3.2, 1.0))
    deco("cylinder", (x, y + 0.75, z), (0.515, 0.7, 0.515), TORII_WORN, 0.95, texture="wood",
         repeats=(1.0, 0.5, 1.0))
    deco("cylinder", (x, y + 0.2, z), (0.66, 0.46, 0.66), 0x2E2C28, 0.7, texture="wood", repeats=(1.2, 0.3, 1.2))
    deco("cylinder", (x, y + 0.45, z), (0.6, 0.05, 0.6), 0x26241F, 0.6)
    deco("sphere", (x, y - 0.03, z), (1.0, 0.09, 1.0), 0x5A6236, 1.0, texture="soil", repeats=(0.2, 0.05, 0.2),
         opacity=0.7)
xt, zt = W(TU, TV)
yt = ground(TU, TV)
# The nuki tie beam passes through both posts and sticks out past them.
deco("box", (xt, yt + 4.25, zt), (0.26, 0.34, 7.9), TORII_RED, 0.8, texture="wood", repeats=(0.2, 0.25, 5.6))
deco("box", (xt, yt + 4.25, zt + 3.95), (0.27, 0.35, 0.02), TORII_WORN, 0.95)
deco("box", (xt, yt + 4.25, zt - 3.95), (0.27, 0.35, 0.02), TORII_WORN, 0.95)
# Shimaki under the kasagi, then the upswept black kasagi itself.
torii_beam(xt, yt + 5.2, zt, 9.0, 0.36, 0.48, TORII_RED, 0.32)
torii_beam(xt, yt + 5.5, zt, 10.0, 0.26, 0.6, TORII_BLACK, 0.5, rough=0.65)
# Moss and lichen on the cap's top where the rain sits.
for zc in (-2.6, -0.4, 1.8):
    deco("box", (xt + 0.03, yt + 5.64, zt + zc), (0.44, 0.02, 1.1), 0x6E8A44, 1.0, texture="soil",
         repeats=(0.2, 0.05, 0.4))
# The gakuzuka strut carrying a dark weathered name plaque.
deco("box", (xt, yt + 4.72, zt), (0.2, 0.62, 0.28), TORII_RED, 0.8, texture="wood", repeats=(0.2, 0.5, 0.2))
deco("box", (xt + 0.06, yt + 4.72, zt), (0.08, 0.58, 0.42), 0x3A3028, 0.85, texture="wood",
     repeats=(0.1, 0.4, 0.3))
deco("box", (xt + 0.105, yt + 4.72, zt), (0.01, 0.42, 0.06), 0xB8A77A, 0.6)  # faded gilt characters
lantern(TU - 5.5, TV + 1.0, light=True)
lantern(TU + 5.5, TV + 1.0, light=True)

# --- The garden: boulders, logs, cherries and the old paths ----------------------------------

def north_half(items, gap=4.0):
    """Fold placements onto Gold's half (v >= 0), dropping any that land
    within `gap` of one kept before it, so each can be placed mirrored."""
    kept = []
    for it in items:
        it = (it[0], abs(it[1])) + tuple(it[2:])
        if all(math.hypot(it[0] - k[0], it[1] - k[1]) >= gap for k in kept):
            kept.append(it)
    return kept


for k, (u, v, s) in enumerate(north_half(((28, 30, 1.6), (31, 27, 1.2), (-22, 34, 1.5), (-26, 30, 1.0), (40, -6, 1.8),
                               (43, -9, 1.2), (24, -34, 1.5), (-20, -30, 1.7), (-17, -34, 1.1), (52, 40, 1.4),
                               (50, -44, 1.6), (-30, 4, 1.4), (-28, -6, 1.2), (8, 34, 1.3), (-6, -36, 1.3),
                               (36, 12, 1.1), (62, 4, 1.5), (60, -32, 1.2), (34, 52, 1.2), (-34, -50, 1.3),
                               (-34, 48, 1.2), (69, 21, 1.4), (66, -50, 1.3)))):
    for sv in (1, -1):
        boulder(u, v * sv, s, 500 + 2 * k)
for (u, v, phi, L) in north_half(((20, 22, 30, 7.0), (-14, 26, -20, 6.0), (30, -20, 70, 7.5), (-12, -24, 15, 6.5),
                       (46, 26, -40, 6.0), (44, -30, 25, 7.0), (-26, -44, 80, 6.0), (2, 44, 5, 6.5),
                       (4, -44, -10, 7.0), (56, 54, 60, 5.5), (-30, 58, 0, 6.0)), gap=7.0):
    for sv in (1, -1):
        fallen_log(u, v * sv, phi * sv, L)
for k, (u, v) in enumerate(north_half(((34, 38), (54, 20), (58, -22), (30, -46), (-24, 44), (-20, -46),
                                       (18, 48), (16, -50), (64, 44), (64, -40), (-36, 20), (-36, -22)))[:6]):
    for sv in (1, -1):
        cherry(u, v * sv, 700 + 2 * k + (sv < 0), 1.0 + 0.15 * (k % 3))
lantern(44, 0)
for (u, v) in ((-18, 6), (22, 40), (59, 34)):
    for sv in (1, -1):
        lantern(u, v * sv)
WORN = []  # plan points along the trodden paths
# Half-buried stepping stones along the old paths from the spawns, the
# pockets and the bridges to the clearing.
# The old paths of Gold's half; Blue's are their mirror images.
LANES = (((3, 54), (0, 12), 1), ((58, 28), (12, 2), 3), ((stream_u(BRIDGE_V) + 6, BRIDGE_V), (-12, 6), 5))


def lane_point(p0, p1, seed, t, off=0.0):
    """Plan point a fraction `t` along a lane, `off` metres to its side of
    the lane's gentle bend."""
    L = math.hypot(p1[0] - p0[0], p1[1] - p0[1])
    bend = 3.0 * math.sin(t * math.pi * 1.5 + seed) + off
    nu, nv = -(p1[1] - p0[1]) / L, (p1[0] - p0[0]) / L
    return p0[0] + (p1[0] - p0[0]) * t + nu * bend, p0[1] + (p1[1] - p0[1]) * t + nv * bend


for (p0, p1, seed) in LANES:
    n = int(math.hypot(p1[0] - p0[0], p1[1] - p0[1]) / 1.25)
    rs = rand_stream(seed)
    for k in range(n):
        u, v = lane_point(p0, p1, seed, k / n, 0.4 * (-1) ** k)
        lost = rs() < 0.22  # lost under the moss
        for sv in (1, -1):
            WORN.append((u, v * sv))
            if not lost:
                stepping_stone(u, v * sv, seed * 100 + k + (sv < 0) * 50)
# The rest of the trodden network: spawn courts to the stones, the bridges
# on to the west pockets, the east pockets' last stretch and the deck steps.
for (p0, p1) in (((3, 64), (3, 54)), ((3, -64), (3, -54)), ((stream_u(BRIDGE_V) - 6, BRIDGE_V), (-64, 30)),
                 ((stream_u(-BRIDGE_V) - 6, -BRIDGE_V), (-64, -30)), ((60, 29), (58, 28)), ((60, -29), (58, -28)),
                 ((0, 12), (0, 9)), ((0, -12), (0, -9)), ((12, 2), (9, 0)), ((12, -3), (9, 0)),
                 ((-12, 6), (-9, 0)), ((-12, -6), (-9, 0))):
    L = math.hypot(p1[0] - p0[0], p1[1] - p0[1])
    for k in range(int(L / 1.0) + 1):
        t = k / max(1, int(L / 1.0))
        WORN.append((p0[0] + (p1[0] - p0[0]) * t, p0[1] + (p1[1] - p0[1]) * t))

# --- Gameplay layer (temple-nine) -------------------------------------------------------------
# Measured against a ray-cast review: spawns must not see each other or the
# deck, main lanes get hard cover every 10-12 m on both halves alike, the
# ring round the pavilion and the deck get half-cover, and two exposed
# platforms plus a bank terrace add height that pays off but is open to fire.


def masonry(cx, y0, cz, psi, length, height, depth, seed, tone=None):
    """Visual dry-laid block courses on a box face run along heading psi."""
    r = rand_stream(seed)
    ex, ez = math.cos(psi), -math.sin(psi)
    # Tall faces are laid in heavier blocks, like a castle base's ishigaki.
    big = 1.0 if height < 3.0 else 1.45
    courses = max(1, round(height / (0.62 * big)))
    ch = height / courses
    for c in range(courses):
        t = -length / 2 - (0.0 if c % 2 == 0 else 0.35 * big)
        while t < length / 2:
            bl = (1.55 + 0.8 * r()) * big
            t0, t1 = max(t, -length / 2), min(t + bl, length / 2)
            t += bl
            if t1 - t0 < 0.12:
                continue
            mid = (t0 + t1) / 2
            # Weathered granite, cool enough to cancel the warm concrete
            # scan: the paler set burnt to sandstone in the morning sun.
            col = tone or GRANITE_TONES[int(r() * 5)]
            # Hairline joints: a wide open bed joint reads as a black slit,
            # and seen from above as a dark strip lying on the course below.
            bh = ch - 0.008
            # Each block has slumped a little out of line: pushed in or out
            # of the face and leaning off true.
            out = 0.05 * (r() - 0.5)
            deco("box", (cx + ex * mid - ez * out, y0 + c * ch + bh / 2 + 0.004, cz + ez * mid + ex * out),
                 (t1 - t0 - 0.03, bh, depth + 0.03 * r()), col, 0.96,
                 rot=q_mul(yaw_q(psi + (r() - 0.5) * 0.015), ROT_X((r() - 0.5) * 0.008)),
                 # At 0.7 m a tile the scan's pits read as granite grain, not blotches.
                 texture="granite",
                 repeats=((t1 - t0) / 1.0, bh / 1.0, 0.5))


def plinth(u0, u1, v0, v1, top, seed, name="stone"):
    """A level stone platform (plan box) with coursed faces and a mossy paved top."""
    corners = [ground(u, v) for u in (u0, u1) for v in (v0, v1)]
    yb, yt = min(corners) - 0.3, max(corners) + top
    (x0, z0), (x1, z1) = W(u0, v0), W(u1, v1)
    cx, cz = (x0 + x1) / 2, (z0 + z1) / 2
    su, sv = u1 - u0, v1 - v0
    solid(name, (cx, (yb + yt) / 2, cz), (sv, yt - yb, su), collision_only=True)
    deco("box", (cx, (yb + yt) / 2, cz), (sv - 0.08, yt - yb - 0.02, su - 0.08), 0x45473F, 1.0,
         texture="granite", repeats=(sv / 1.0, (yt - yb) / 1.0, su / 1.0))
    # Faces: along plan u (heading east, psi=pi/2 in world) and along plan v.
    for vv in (v0, v1):
        fx, fz = W((u0 + u1) / 2, vv)
        masonry(fx, yb, fz, math.radians(90.0), su, yt - yb, 0.3, seed + int(vv))
    for uu in (u0, u1):
        fx, fz = W(uu, (v0 + v1) / 2)
        masonry(fx, yb, fz, 0.0, sv, yt - yb, 0.3, seed + 7 + int(uu))
    deco("box", (cx, yt + 0.01, cz), (sv, 0.04, su), 0x8C9080, 0.95, texture="paving", repeats=(sv / 1.3, 0.02, su / 1.3))
    deco("sphere", (cx, yt + 0.03, cz), (sv * 0.6, 0.05, su * 0.5), STONE_MOSS, 1.0, texture="soil",
         repeats=(0.4, 0.05, 0.4), opacity=0.7)
    for (u, v) in ((u0, v0), (u1, v0), (u0, v1), (u1, v1)):
        x, z = W(u, v)
        deco("sphere", (x, ground(u, v) - 0.02, z), (1.6, 0.4, 1.6), 0x667A48, 1.0, texture="soil",
             repeats=(0.3, 0.1, 0.3))
    HARD.append(((u0 + u1) / 2, (v0 + v1) / 2, math.hypot(su, sv) / 2))
    return yt


def steps(u, v, du, dv, width, top, rise=0.3, run=0.42):
    """A flight of stone steps from ground at the foot up to `top`, rising
    towards (-du, -dv) from (u, v), each tread a separate stair solid."""
    n = max(1, math.ceil((top - ground(u, v)) / rise))
    for _ in range(4):  # the foot of a longer flight lands lower on a slope
        foot = ground(u + du * n * run, v + dv * n * run)
        if math.ceil((top - foot) / rise) <= n:
            break
        n = math.ceil((top - foot) / rise)
    foot = min(foot, ground(u + du * (n - 0.5) * run, v + dv * (n - 0.5) * run),
               ground(u + du * (n - 1) * run, v + dv * (n - 1) * run))
    n = max(n, math.ceil((top - foot) / rise))
    h = (top - foot) / n
    for k in range(n):
        a = n - 1 - k  # the highest tread sits against the platform
        cu, cv = u + du * (a + 0.5) * run, v + dv * (a + 0.5) * run
        x, z = W(cu, cv)
        yt = foot + h * (k + 1)
        yb = min(ground(cu, cv), foot) - 0.3
        sx, sz = (run, width) if dv else (width, run)  # world x is plan v
        if du:
            sx, sz = width, run
        solid("stair", (x, (yb + yt) / 2, z), (sx, yt - yb, sz), collision_only=True)
        deco("box", (x, (yb + yt) / 2, z), (sx, yt - yb, sz), GRANITE_TONES[k % 5], 0.96, texture="granite",
             repeats=(sx / 1.0, (yt - yb) / 1.0, sz / 1.0))
        deco("box", (x, yt + 0.006, z), (sx * 0.98, 0.012, sz * 0.4), 0x7E8A5A, 1.0, texture="soil",
             repeats=(0.2, 0.05, 0.1), opacity=0.5)


def parapet(u0, v0, u1, v1, y, h, seed):
    """A low coursed parapet on a platform edge: solid and visual. A
    crouch parapet stands clear of the 1.0 m ledge climb, so no one jumps
    onto its coping."""
    if 0.5 < h < 1.12:
        h = 1.12
    (xa, za), (xb, zb) = W(u0, v0), W(u1, v1)
    psi = math.atan2(-(zb - za), xb - xa)
    L = math.hypot(xb - xa, zb - za)
    cx, cz = (xa + xb) / 2, (za + zb) / 2
    solid("stone", (cx, y + h / 2, cz), (L, h, 0.45), yaw_q(psi), collision_only=True)
    # The core only fills the joints: kept under the top course, so no flat
    # grey strip shows along the coping.
    deco("box", (cx, y + (h - 0.2) / 2, cz), (L - 0.06, h - 0.2, 0.3), 0x45473F, 1.0, rot=yaw_q(psi),
         texture="granite", repeats=(L / 1.0, (h - 0.2) / 1.0, 0.5))
    masonry(cx, y, cz, psi, L, h, 0.45, seed)


def offering_chest(a, b, along_u, ch=1.25):
    """A weathered saisen-bako on the deck: half-cover for defenders."""
    x, z = W(a, b)
    sx, sz = (0.7, 2.0) if along_u else (2.0, 0.7)
    y = DECK_TOP
    solid("timber", (x, y + ch / 2, z), (sx, ch, sz), collision_only=True)
    deco("box", (x, y + ch / 2 - 0.04, z), (sx, ch - 0.08, sz), CEDAR, 0.9, texture="wood",
         repeats=(max(sx, sz) / 1.4, 0.66 * ch, 0.5))
    for k in range(4):  # slatted top the offerings fall through
        o = -0.36 * max(sx, sz) + k * 0.24 * max(sx, sz)
        ox, oz = (0, o) if along_u else (o, 0)
        deco("box", (x + ox, y + ch - 0.05, z + oz), (sx * 0.98 if along_u else 0.08, 0.06, 0.08 if along_u else sz * 0.98),
             CEDAR_DARK, 0.9, texture="wood", repeats=(0.3, 0.05, 0.3))
    for cxs in (-1, 1):
        for czs in (-1, 1):
            deco("box", (x + cxs * (sx / 2 - 0.02), y + ch / 2 - 0.04, z + czs * (sz / 2 - 0.02)), (0.07, ch - 0.06, 0.07), FITTING,
                 0.6, 0.6)
    deco("box", (x, y + 0.2, z), (sx + 0.02, 0.06, sz + 0.02), FITTING, 0.6, 0.6)


# Spawn screens: standing-height ruin walls that break the spawn-to-spawn
# and deck-to-spawn lines, the gaps offset from both spawn points.
for (a0, a1, seed) in ((-19.5, -3, 61), (9, 21.8, 62)):
    for sv in (1, -1):
        ruin_wall(a0, 52 * sv, a1, 52 * sv, 2.5, seed, 0.92)
# Hide the court's east flank from the pavilion deck, and break the
# mid-east lane into short sightlines.
for sv in (1, -1):
    ruin_wall(25.0, 52.5 * sv, 30.8, 52.5 * sv, 2.6, 66 + (sv < 0), 0.93)
    ruin_wall(20.0, 17.0 * sv, 23.5, 17.0 * sv, 2.3, 68 + (sv < 0), 0.93, thin=False)
    ruin_wall(20.5, 27.5 * sv, 24.0, 27.5 * sv, 2.3, 70 + (sv < 0), 0.93, thin=False)
# A baffle behind each screen's gate, so no line runs through the gap
# into the court: the path forks round it.
for sv in (1, -1):
    ruin_wall(-4, 47.5 * sv, 11.5, 47.5 * sv, 2.5, 65, 0.95)
    ruin_wall(21.3, 55.5 * sv, 26.0, 55.5 * sv, 2.5, 72 + (sv < 0), 0.95)
# Each reserve pocket gets an L of wall on the side facing its twin.
for (pu, pv) in POCKET_PLAN:
    sv = 1 if pv > 0 else -1
    ruin_wall(pu - 6, pv - 5 * sv, pu + 6, pv - 5 * sv, 2.5, 70 + int(pu + abs(pv)), 0.92)
    inner = pu - 6 * (1 if pu > 0 else -1)
    ruin_wall(inner, pv - 5 * sv, inner, pv - 1 * sv, 2.4, 80 + int(pu + abs(pv)), 0.9)
    ruin_wall(inner, pv + 1 * sv, inner, pv + 4 * sv, 2.4, 85 + int(pu + abs(pv)), 0.9)

# The ring: broken stone steles flank every stair axis, boulders stagger
# further out, so taking the hill is a run between cover, not a sprint.
for k, (a, b, along_u) in enumerate(((5, 15, True), (-5, 15, True), (5, -15, True), (-5, -15, True),
                                     (15, 5, False), (15, -5, False), (-15, 5, False), (-15, -5, False))):
    # An ishigumi: a long standing stone set across the approach.
    boulder(a, b, 2.1, 90 + k - 2 * (b < 0 and along_u) - (b < 0 and not along_u), heading=0.0 if along_u else 90.0)
for k, (a, b) in enumerate(((11, 18), (-11, 18), (11, -18), (-11, -18), (18, 11), (18, -11), (-18, 11), (-18, -11))):
    boulder(a, b, 1.75, 1100 + int(a * 3 + abs(b)))
# Offering chests on the deck: half-cover between the corner pillars.
for sa in (-1, 1):
    for sb in (-1, 1):
        offering_chest(4.7 * sa, 6.0 * sb, True)
        offering_chest(6.0 * sa, 4.7 * sb, False)

# Two ruined platforms on the east lane (one each side of the hill) and a
# terrace on the stream bank: height that sees the stairs, open to the deck.
for sv in (1, -1):
    top = plinth(35, 41, 18 * sv - 3, 18 * sv + 3, 1.4, 300 + sv)
    steps(41, 18 * sv, 1, 0, 2.2, top)
    parapet(35.2, 18 * sv - 2.8 * sv, 35.2, 18 * sv, top, 0.9, 310 + sv)
    # Standing height on the spawn-side quarter: it watches the lane and
    # the deck, not the court exits behind it.
    parapet(35.2, 18 * sv, 35.2, 18 * sv + 2.8 * sv, top, 1.7, 312 + sv)
    parapet(35.2, 18 * sv + 2.8 * sv, 38.0, 18 * sv + 2.8 * sv, top, 1.7, 314 + sv)
    # A standing-height screen on the edge facing the enemy half, so the
    # platform covers its own lane and the deck, never the far spawn.
    # Its top stays above 3.9 m and runs past the platform's west end on a
    # pier: rays leaving over the corner reached the far spawn exit.
    sh = max(1.7, 3.9 - top)
    parapet(35.2, 18 * sv - 2.8 * sv, 38.0, 18 * sv - 2.8 * sv, top, sh, 320 + sv)
    parapet(38.0, 18 * sv - 2.8 * sv, 40.8, 18 * sv - 2.8 * sv, top, sh, 325 + sv)
    _g = ground(34.6, 15.2 * sv) - 0.3
    parapet(34.3, 15.2 * sv, 34.95, 15.2 * sv, _g, 3.9 - _g, 327 + sv)
for sv in (1, -1):
    top = plinth(-38.5, -33.5, 7 * sv - 2.5, 7 * sv + 2.5, 1.0, 330 + sv)
    steps(-33.5, 7 * sv, 1, 0, 1.6, top)
    parapet(-38.3, 7 * sv - 2.3, -38.3, 7 * sv + 2.3, top, 1.0, 333 + sv)
    parapet(-38.3, 7 * sv - 2.3 * sv, -34.0, 7 * sv - 2.3 * sv, top, 1.7, 336 + sv)
# Broken side stairs at the base's corners: four more ways onto the deck
# besides the main flights, each beside a corner pillar.
for su in (1, -1):
    for sv in (1, -1):
        steps(BASE_HALF * su, 7.6 * sv, su, 0, 1.4, BASE_H)

# Hard cover along every lane: boulders every ~11 m, alternating sides.
for (p0, p1, seed) in LANES:
    L = math.hypot(p1[0] - p0[0], p1[1] - p0[1])
    for k, d in enumerate(range(6, int(L) - 3, 8)):
        u, v = lane_point(p0, p1, seed, d / L, 2.8 * (-1) ** k)
        if math.hypot(u, v) < 15 or abs(u - stream_u(v)) < STREAM_HALF + 2.5:
            continue
        if any(math.hypot(u - hu, abs(v) - abs(hv)) < hr + 1.6 for hu, hv, hr in HARD):
            continue
        for sv in (1, -1):
            boulder(u, v * sv, 1.8, 1200 + seed * 20 + k)
# Mirrored pairs fill the outer lanes, the mid and both halves of the
# east field; a half-wall breaks the west stair's long axis.
extra = ((47, 22), (32, 14), (27, 40), (43, 41), (-18, 42), (-31, 13), (1.5, 34), (40, 55), (55, 60))
for k, (a, b) in enumerate(extra):
    if not any(math.hypot(a - hu, b - abs(hv)) < hr + 1.2 for hu, hv, hr in HARD):
        for sb in (1, -1):
            boulder(a, b * sb, 1.8, 1300 + 2 * k)
ruin_wall(25, -4.5, 25, -7, 2.2, 340, 1.0)
ruin_wall(25, 4.5, 25, 7, 2.2, 340, 1.0)
ruin_wall(25, -4.5, 25, -1.5, 4.2, 343, 1.0)
ruin_wall(25, 1.5, 25, 4.5, 4.2, 343, 1.0)
# Its broken middle stands only to 3 m: a gatehouse rifle sees over it
# onto the deck's east face, a player on the ground does not.
ruin_wall(25, -1.5, 25, 1.5, 2.45, 352, 1.0)
# Standing-height cover where the review found the longest open runs.
for k, (a, b) in enumerate(((30, 42), (-28, 42), (36, 34), (22, 5), (0, 21), (17, 28), (-16, 29), (12, 40))):
    if not any(math.hypot(a - hu, b - abs(hv)) < hr + 1.0 for hu, hv, hr in HARD):
        for sb in (1, -1):
            boulder(a, b * sb, 2.0, 1500 + 2 * k)
# Compound walls that cut the long lines down the stream valley, the east
# field and across the garden into 30-50 m pieces. In the valley they run
# out into the shallows as old weirs, leaving a wading gap.
for sv in (1, -1):
    for k, (a0, b0, a1, b1) in enumerate((
            (-61, 3.5, -58.3, 3.5), (-56.3, 3.5, -46.5, 3.5), (-62, 16, -50.5, 16), (-51.2, 44, -33, 44), (-69, 62, -59.3, 62),
            (38, 38, 47.4, 38), (50.6, 38, 58, 38), (60, 12, 75.3, 12), (59.9, 52, 75.3, 52),
            (-20, 9.0, -20, 28), (28, 17, 28, 27), (48, 4, 48, 17.5))):
        tsuiji(a0, b0 * sv, a1, b1 * sv, 400 + 2 * k + (sv < 0))
# Keep the far-west trail beyond the stream open in both directions.
open_lane(-68, -9, -61, -7)
open_lane(-61, 7, -68, 9)
for k, (a, b) in enumerate(((-70, 17), (-58, 50))):
    if not any(math.hypot(a - hu, b - abs(hv)) < hr + 1.2 for hu, hv, hr in HARD):
        for sb in (1, -1):
            boulder(a, b * sb, 1.5, 1400 + 2 * k)
# --- Round 4: hard lanes, closed alleys and contested height -------------------------------


def report_overlap(tag, u0, v0, u1, v1, pad=0.6):
    """Name any hard cover already standing where a new wall would go."""
    for k in range(11):
        t = k / 10
        u, v = u0 + (u1 - u0) * t, v0 + (v1 - v0) * t
        for hu, hv, hr in HARD:
            if math.hypot(u - hu, v - hv) < hr * 0.6 + pad:
                OVERLAPS.append((tag, round(u, 1), round(v, 1), round(hu, 1), round(hv, 1)))
                return


OVERLAPS = []
for sv in (1, -1):
    # The rear alleys between the compound walls and the courts: a jogged
    # wall with an offset doorway, so no line runs their length.
    for (a0, a1, b0), (c0, c1, d0) in (((-30, -25, 44), (-26.5, -21, 46.5)), ((36, 31, 46), (32.5, 27, 48.5))):
        report_overlap("alley", a0, b0 * sv, a1, b0 * sv)
        report_overlap("alley", c0, d0 * sv, c1, d0 * sv)
        tsuiji(a0, b0 * sv, a1, b0 * sv, 600 + (a0 > 0), h=2.6)
        tsuiji(c0, d0 * sv, c1, d0 * sv, 602 + (a0 > 0), h=2.6)
    # Staggered ruins halfway down each alley.
    # The west one stands chest high: a rifle line down the west alley.
    for (a0, a1, b, seed, hh) in ((-29, -22, 14, 610, 1.15), (28, 35, 11.5, 611, 2.4)):
        report_overlap("alley2", a0, b * sv, a1, b * sv)
        ruin_wall(a0, b * sv, a1, b * sv, hh, seed, 0.95)
    # Standing ruins across the full-width lines at v ~ 38.
    # Inside the rifle court (u -20..22, v 28..42) they stand only chest
    # high: cover to crouch behind, open to a standing rifle at 35-55 m.
    for (a, seed, hh) in ((14, 612, 1.15), (-12, 613, 1.15), (-42, 614, 1.15)):
        report_overlap("v38", a, 34.5 * sv, a, 41.5 * sv)
        ruin_wall(a, 34.5 * sv, a, 41.5 * sv, hh, seed, 0.95)
    # Cross walls either side of the centre lane cut the north-south runs
    # past the pavilion; others break the east-west runs across the field.
    for (a0, b0, a1, b1, seed, hh) in ((-17, 31, -12, 31, 650, 1.15), (-12, 31, -7.5, 31, 649, 2.3),
                                   (-7.5, 31, -2.5, 31, 648, 1.15), (8.5, 31, 22, 31, 651, 1.15),
                                   (50, 26, 50, 37.5, 652, 1.15), (48, 41.5, 48, 48.5, 653, 1.15),
                                   (-75, 24, -66, 24, 654, 2.3), (-46, 21, -37, 21, 655, 2.3), (26, 7, 33, 7, 656, 2.3),
                                   (-22, 27, -22, 34, 657, 2.3), (-35, 30, -31.5, 30, 658, 2.3), (-32.5, 33, -28, 33, 659, 2.3),
                                   (-35, 58, -30.4, 58, 660, 2.3), (65, 33, 65, 45, 662, 2.3), (-62, 16.4, -62, 23, 664, 2.3)):
        report_overlap("cross", a0, b0 * sv, a1, b1 * sv)
        ruin_wall(a0, b0 * sv, a1, b1 * sv, hh, seed, 0.95)
    # Seal the dead-end NE/SE corner fields behind the compound walls.
    report_overlap("corner", 36.4, 52 * sv, 56, 52 * sv)
    tsuiji(35.6, 52 * sv, 45.3, 52 * sv, 620, h=3.2)
    tsuiji(46.5, 52 * sv, 56, 52 * sv, 621, h=3.2)
    # The east reserve pocket gets a second way out (the gap at u 56-59.9
    # into the slot behind the v 49 wall), and two walls screen its front
    # from the east midline field.
    for (a0, a1, seed) in ((50.5, 56.5, 622), (61.5, 67.5, 624)):
        report_overlap("pocket screen", a0, 46 * sv, a1, 46 * sv)
        ruin_wall(a0, 46.0 * sv, a1, 46.0 * sv, 2.6, seed + (sv < 0), 1.0)
    # A baffle inside the door in the u -30 compound wall: the deck's lines
    # through it reached the west reserve pocket.
    report_overlap("door baffle", -28.2, 16.4 * sv, -28.2, 19.6 * sv)
    _g = ground(-28.2, 18.0 * sv) - 0.3
    parapet(-28.2, 16.4 * sv, -28.2, 19.6 * sv, _g, 3.5, 626 + (sv < 0))
    boulder(49.0, 61.0 * sv, 1.9, 1708)
    boulder(62.0, 67.0 * sv, 1.9, 1709)
    boulder(58.0, 57.0 * sv, 1.7, 1710)
# Cover on the centre approach: a standing stone off the stair axis and a
# low ruin stub, so a runner breaks from the line the deck watches.
for sv in (1, -1):
    boulder(-3.5, 42 * sv, 2.0, 1600)
    boulder(3.0, 37.5 * sv, 2.5, 1712)
    boulder(-32.0, 41.5 * sv, 2.0, 1601)
    ruin_wall(2.0, 26 * sv, 5.5, 26 * sv, 1.2, 661, 1.0)
    # The stream flank's alley gets hard cover every ~8 m.
    for k in range(3):
        t = (k + 0.5) / 3
        boulder(-25 + (-44 + 25) * t, (41 + (27 - 41) * t) * sv, 1.8, 1610 + k)
# Widen the passage on the east lip of the stream.
open_lane(-36, -3.8, -36, -0.8)
open_lane(-36, 0.8, -36, 3.8)
# Low garden walls give the inner groves a hard edge rounds cannot pass.
for (a, b) in ((24, 12), (12, 24)):
    for su in (1, -1):  # the west groves already have the compound walls
        for sv in (1, -1):
            u, v = a * su, b * sv
            tu, tv = -v / math.hypot(u, v), u / math.hypot(u, v)  # tangent to the ring
            if any(math.hypot(u - hu, v - hv) < hr + 2.6 for hu, hv, hr in HARD):
                OVERLAPS.append(("grove-skip", u, v))
                continue
            ruin_wall(u - 2.5 * tu, v - 2.5 * tv, u + 2.5 * tu, v + 2.5 * tv, 1.2, 630 + int(a), 1.0)


def perch(u0, u1, v0, v1, h, seed, inner, window=1.0, inner_jambs=False):
    """A broken gatehouse: stairs from both halves, a crouch-high parapet
    towards the deck and a standing wall at its back, so it overlooks its
    flank and one face of the deck but not the far side of the map."""
    top = plinth(u0, u1, v0, v1, h, seed)
    um = (u0 + u1) / 2
    steps(um, v1, 0, 1, 2.0, top)
    steps(um, v0, 0, -1, 2.0, top)
    near, far = (u0 + 0.2, u1 - 0.2) if inner < um else (u1 - 0.2, u0 + 0.2)
    # Standing height towards the deck too, but for a 2 m crouch window on
    # the midline: it watches one deck face, not the whole far map.
    vm = (v0 + v1) / 2
    parapet(near, v0, near, vm - window, top, 1.8, seed + 1)
    parapet(near, vm + window, near, v1, top, 1.8, seed + 5)
    # Returns along the stair-head edges at the front corners, so the roof's
    # corners do not look out diagonally into either backfield.
    ret = near + (1.4 if far > near else -1.4)
    for vv in (v0 + 0.2, v1 - 0.2):
        parapet(near, vv, ret, vv, top, 1.8, seed + 7 + int(vv))
    parapet(near, vm - window, near, vm + window, top, 1.0, seed + 6)
    parapet(far, v0 + 0.3, far, v1 - 0.3, top, 1.8, seed + 2)
    # Broken standing jambs at the stair heads: cover from the enemy half's
    # long lines, with the stair gap between them.
    # Only on the back half: the deck-side stair heads lie open to the east
    # platforms, so the gatehouse can be fought from 25 m.
    back = (um + 1.1, u1 - 0.2) if inner < um else (u0 + 0.2, um - 1.1)
    for vv in (v0 + 0.25, v1 - 0.25):
        for (a0, a1) in (back,):
            parapet(a0, vv, a1, vv, top, 1.8, seed + 3 + int(a0))
        # Half-jambs over the inner side of each stair head: a player at the
        # head sees down the field, not across to the spawn aprons.
        if inner_jambs:
            a0, a1 = (um - 1.0, um) if inner < um else (um, um + 1.0)
            parapet(a0, v0 + 0.2 if vv < vm else v1 - 0.2, a1, v0 + 0.2 if vv < vm else v1 - 0.2, top, 1.8, seed + 9)
    return top


# The contested height: a gatehouse on the east midline that sees the deck's
# east face and both east fields, and a raised weir walk on the far west.
report_overlap("gatehouse", 53, -3, 53, 3, pad=3.0)
report_overlap("weir", -64, -2, -64, 2, pad=2.0)
perch(50.0, 56.0, -3.0, 3.0, 2.5, 640, inner=0.0, inner_jambs=True)
perch(-66.5, -61.5, -2.5, 2.5, 1.5, 641, inner=0.0, window=0.25)
# A raised shrine on the west midline, the counter-height to the gatehouse:
# it overlooks the deck's west stair and the inner stream bank.
report_overlap("shrine", -25, -3, -25, 3, pad=3.0)


def shrine_room(u0, u1, v0, v1, seed):
    """A small stone oratory: a dim room with a door to each half, and a
    flat roof walk reached by a stair from the stream side and the deck side."""
    um, vm = (u0 + u1) / 2, (v0 + v1) / 2
    g = max(ground(u, v) for u in (u0, u1) for v in (v0, v1))
    yb, yt = g - 0.3, g + 2.7
    t = 0.2  # half the wall thickness
    parapet(u0 + t, v0, u0 + t, v1, yb, yt - yb, seed)
    parapet(u1 - t, v0, u1 - t, v1, yb, yt - yb, seed + 1)
    for k, vv in enumerate((v0 + t, v1 - t)):
        parapet(u0 + 2 * t, vv, um - 0.8, vv, yb, yt - yb, seed + 2 + k)
        parapet(um + 0.8, vv, u1 - 2 * t, vv, yb, yt - yb, seed + 4 + k)
        parapet(um - 0.8, vv, um + 0.8, vv, g + 2.2, yt - g - 2.2, seed + 6 + k)  # the lintel
    # The roof slab, paved on top and boarded underneath.
    (x0, z0), (x1, z1) = W(u0, v0), W(u1, v1)
    cx, cz = (x0 + x1) / 2, (z0 + z1) / 2
    top = yt + 0.35
    solid("stone", (cx, yt + 0.175, cz), (v1 - v0 + 0.2, 0.35, u1 - u0 + 0.2), collision_only=True)
    deco("box", (cx, yt + 0.175, cz), (v1 - v0 + 0.2, 0.35, u1 - u0 + 0.2), 0x868C88, 0.96, texture="granite",
         repeats=((v1 - v0) / 1.0, 0.35, (u1 - u0) / 1.0))
    deco("box", (cx, top + 0.01, cz), (v1 - v0, 0.03, u1 - u0), 0xA8AC96, 0.95, texture="paving",
         repeats=((v1 - v0) / 2.6, 0.02, (u1 - u0) / 2.6))
    deco("box", (cx, yt - 0.02, cz), (v1 - v0 - 0.8, 0.05, u1 - u0 - 0.8), CEDAR_DARK, 0.9, texture="wood",
         repeats=((v1 - v0) / 1.4, 0.05, (u1 - u0) / 1.4))
    deco("box", (cx, g + 0.01, cz), (v1 - v0 - 0.8, 0.02, u1 - u0 - 0.8), 0x4A4436, 1.0, texture="soil",
         repeats=(0.5, 0.05, 0.5))
    # Stairs up to the roof from both lanes, the roof edged with a crouch
    # parapet towards each half and standing jambs at the stair heads.
    steps(u1, vm, 1, 0, 1.6, top)
    steps(u0, vm, -1, 0, 1.6, top)
    # Stepped cheek walls flank both flights at standing height above the
    # treads, so the stairs are no slot into either backfield.
    for (ue, du) in ((u1, 1), (u0, -1)):
        for k in range(3):
            a, b = ue + du * 1.5 * k, ue + du * 1.5 * (k + 1)
            tread = top - 1.5 * k * 0.3 / 0.42
            if tread - 0.3 < ground(b, vm) + 0.2:
                break
            yb_ = min(ground(a, vm), ground(b, vm)) - 0.3
            for vv in (vm - 0.95, vm + 0.95):
                parapet(a, vv, b, vv, yb_, tread + 1.8 - yb_, seed + 20 + k)
    for vv in (v0 + 0.25, v1 - 0.25):
        # Standing on the faces towards each half, with a 2 m crouch slot
        # at the middle: the roof covers one inner alley, not the far field.
        parapet(u0 + 0.2, vv, um - 1.0, vv, top, 1.8, seed + 8 + int(vv))
        # Closed: the crouch slot raked the enemy's rear west corner at 100 m.
        parapet(um - 1.0, vv, um + 1.0, vv, top, 1.8, seed + 12 + int(vv))
        parapet(um + 1.0, vv, u1 - 0.2, vv, top, 1.8, seed + 14 + int(vv))
    for uu in (u0 + 0.25, u1 - 0.25):
        parapet(uu, v0 + 0.5, uu, vm - 0.9, top, 1.8, seed + 10)
        parapet(uu, vm + 0.9, uu, v1 - 0.5, top, 1.8, seed + 10)
    return top


_roof = shrine_room(-28.0, -22.0, -3.0, 3.0, 642)
# A standing stele beside the pavilion's west stair breaks the 90 m line
# between the two spawn exit fields.
report_overlap("exit stele", -14.5, 0.0, -11.5, 0.0, pad=0.8)
ruin_wall(-14.8, 0.0, -11.5, 0.0, 3.4, 748, 0.97, thin=False)
# Standing cheeks along the west stair: the lines ran over its low treads.
for sv in (1, -1):
    report_overlap("west stair cheek", -11.8, 3.75 * sv, -8.9, 3.75 * sv, pad=0.3)
    ruin_wall(-11.8, 3.75 * sv, -8.9, 3.75 * sv, 3.0, 750, 0.97, thin=False)
# Walk straight off the east stair and turn either way at its foot.
open_lane(11.4, 0.0, 14.2, 0.0)
open_lane(14.5, -2.2, 14.5, 2.2)
# A weathered hokora on the roof's centre: something to fight round up there.
_hx, _hz = W(-25.0, 0.0)
solid("stone", (_hx, _roof + 0.55, _hz), (1.2, 1.1, 1.0), collision_only=True)
deco("box", (_hx, _roof + 0.45, _hz), (1.2, 0.9, 1.0), 0x8A9090, 0.96, texture="concrete", repeats=(0.9, 0.7, 0.8))
deco("box", (_hx, _roof + 1.0, _hz), (1.45, 0.2, 1.25), 0x7E8584, 0.96, texture="concrete", repeats=(1.1, 0.15, 1.0))
# A tall ruin across the inner stream bank on the midline: it ends the
# gatehouse's lines straight through the open pavilion to the far west.
ruin_wall(-53.5, -6, -53.5, 6, 3.0, 344, 1.0)
# The north and south faces, towards the spawns, keep only their main
# flights, and a chest-high cedar rail gives the defenders a lip to hold.
for sv in (1, -1):
    for (a0, a1) in ((2.75, 6.65), (-6.65, -2.75)):
        (xa, za), (xb, zb) = W(a0, 7.0 * sv), W(a1, 7.0 * sv)
        xc, zc, L = (xa + xb) / 2, (za + zb) / 2, abs(zb - za)
        solid("timber", (xc, DECK_TOP + 0.55, zc), (0.16, 1.1, L), collision_only=True)
        deco("box", (xc, DECK_TOP + 0.55, zc), (0.14, 1.1, L), CEDAR, 0.9, texture="wood", repeats=(0.2, 0.7, L / 1.6))
        deco("box", (xc, DECK_TOP + 1.12, zc), (0.2, 0.08, L + 0.04), CEDAR_DARK, 0.88, texture="wood")
for sv in (1, -1):
    boulder(18.0, 46.0 * sv, 1.8, 1707)
    ruin_wall(45.0, 6.0 * sv, 45.0, 10.0 * sv, 1.2, 345, 1.0)
    # An offset ruin west of the pavilion cuts the rear-court-to-rear-court
    # line down u -18.5, and a stele breaks the long rear diagonal.
    # It butts into the u -20 wall, closing the slit a spawn-to-spawn
    # line once ran through down u -19.5.
    ruin_wall(-20.3, 26.0 * sv, -14.0, 26.0 * sv, 2.2, 346, 0.9)
    report_overlap("stele", 10, 44 * sv, 10, 46 * sv)
    boulder(10.0, 45.0 * sv, 2.5, 1711)
    # Standing cover on the rear diagonals, the east lane and the centre's
    # final approach, and a wall screening each reserve pocket from the midline.
    for (a0, b0, a1, b1, hh, seed, tag) in ((23, 42, 26, 42, 2.5, 347, "diag"), (35, 22.5, 37.5, 25.5, 2.3, 348, "east lane"),
                                             (-5.5, 19, -2.5, 19, 2.2, 349, "centre"), (18, 4, 20.5, 4, 2.2, 350, "east axis"),
                                             (-20.5, 4, -18, 4, 2.2, 351, "west axis")):
        report_overlap(tag, a0, b0 * sv, a1, b1 * sv)
        ruin_wall(a0, b0 * sv, a1, b1 * sv, hh, seed, 0.9)
    # Cover on the long open runs: the east lane, the west field and the
    # shrine axis.
    for (a, b, seed) in ((32, 29, 390), (33.2, 21.0, 391)):
        report_overlap("east run", a - 1.2, b * sv, a + 1.2, b * sv)
        ruin_wall(a - 1.2, b * sv, a + 1.2, b * sv, 1.3, seed, 0.9)
    report_overlap("west run", -35, 12 * sv, -32.3, 12 * sv)
    ruin_wall(-35, 12.0 * sv, -32.3, 12.0 * sv, 2.3, 388, 0.9)
    report_overlap("shrine axis", -15.2, 1.7 * sv, -12.8, 1.7 * sv)
    ruin_wall(-15.2, 1.7 * sv, -12.8, 1.7 * sv, 1.2, 389, 0.9)
    # Standing stones on the hill's final approaches.
    for k, (a, b) in enumerate(((15.5, 21.8), (-8.5, 20.5), (9.5, 14.0))):
        report_overlap("approach", a - 0.9, b * sv, a + 0.9, b * sv)
        ruin_wall(a - 0.9, b * sv, a + 0.9, b * sv, 3.2 if k == 0 else 2.2, 393 + k, 0.95)
    # Standing walls every 10-15 m on the runs into the hill: they stand
    # across the north-south lines from the deck, end-on to the court's
    # east-west lines.
    for k, (a0, a1, b) in enumerate(((3, 7, 30), (19, 22.6, 34), (-18, -14, 37), (-4.2, -0.8, 17.2), (13.4, 16.1, 26.3))):
        report_overlap("hill run", a0, b * sv, a1, b * sv)
        ruin_wall(a0, b * sv, a1, b * sv, 2.3, 396 + k, 0.95)
    # Long-line breaks: an L-return on the west field ruin closes the
    # gatehouse's cross-map lines, and a ruin covers the far-west strip's
    # last leg into the stream.
    report_overlap("L-return", -43, 21 * sv, -43, 25 * sv)
    ruin_wall(-43.0, 21.3 * sv, -43.0, 25.0 * sv, 3.0, 401, 0.95)
    # Standing ruins on the centre approach and between the deck and the
    # east inner lane, and a stub on the far-east midline run.
    for k, (a0, b0, a1, b1) in enumerate(((-14, 44, -10, 44), (-8.5, 37.6, -5, 37.6), (18, 12.7, 18, 16.2),
                                          (60, 6, 63, 6))):
        report_overlap("approach2", a0, b0 * sv, a1, b1 * sv)
        ruin_wall(a0, b0 * sv, a1, b1 * sv, 2.3, 404 + k, 0.95)
    # Taller where the deck's long line to the far reserve field skims them.
    ruin_wall(18, 20.8 * sv, 18, 24.3 * sv, 3.2, 412, 0.95)
    # The u -30 lane wall stands taller: the yagura stair head's line over it
    # into the far bridge field is closed.
    tsuiji(-30, 5 * sv, -30, 13 * sv, 420 + (sv < 0), h=3.6)
    # Standing stones across the centre stair axis and the east inner lane's
    # last run into the deck.
    report_overlap("axis stone", -0.1, 30 * sv, 1.1, 30 * sv)
    ruin_wall(-0.1, 30.0 * sv, 1.1, 30.0 * sv, 1.8, 410, 0.95)
    report_overlap("inner stub", 9, 17 * sv, 11, 15 * sv)
    ruin_wall(9.0, 17.0 * sv, 11.0, 15.0 * sv, 1.2, 411, 0.95)
    report_overlap("strip leg", -60, 10 * sv, -56, 10 * sv)
    ruin_wall(-60.0, 10.0 * sv, -56.0, 10.0 * sv, 2.3, 402, 0.95)
    # The pocket's L-wall returns east, closing the deck's line to it.
    report_overlap("pocket return", -61, 52.5 * sv, -58, 52.5 * sv)
    ruin_wall(-61.0, 52.5 * sv, -58.0, 52.5 * sv, 2.4, 392, 0.95)
    # A rain-shelter wall shields each reserve pocket's ring from the far
    # half's boulder tops across the west field.
    report_overlap("pocket wall", -66, 37 * sv, -50, 37 * sv)
    tsuiji(-66, 37.0 * sv, -50, 37.0 * sv, 24 + (sv < 0), h=3.0)
    # Stone weirs across the stream bed, each open at one bank, so the
    # brook is a run of short reaches rather than one 130 m lane.
    for wv, gap in ((40.0, 1), (10.0, -1)):
        c = stream_u(wv * sv)
        a0, a1 = c - STREAM_HALF - 0.6, c + STREAM_HALF + 0.6
        a0, a1 = (a0, a1 - 1.6) if gap > 0 else (a0 + 1.6, a1)
        report_overlap("weir", a0, wv * sv, a1, wv * sv)
        ruin_wall(a0, wv * sv, a1, wv * sv, 2.4, 383 + int(wv), 0.95)
    # A broken stub across the far-east edge lane.
    report_overlap("edge stub", 67.5, 30 * sv, 75.3, 30 * sv)
    ruin_wall(67.5, 30.0 * sv, 75.3, 30.0 * sv, 2.4, 385, 0.95)
    # Screens in front of the court walls, so the outer respawn ring
    # sites are not seen from mid-map.
    report_overlap("ring screen W", -10.5, 48.5 * sv, -5, 48.5 * sv)
    ruin_wall(-10.5, 48.5 * sv, -5.0, 48.5 * sv, 2.3, 386, 0.95)
    # A coursed pier carries the screen east, off the weir walk's window line.
    parapet(-5.0, 48.5 * sv, -3.4, 48.5 * sv, ground(-4.2, 48.5 * sv) - 0.3, 2.6, 395)
    # And another across the shrine roof's line up the west alley.
    report_overlap("shrine pier", -23.5, 49.0 * sv, -17.0, 49.0 * sv)
    parapet(-23.5, 49.0 * sv, -17.0, 49.0 * sv, ground(-20.5, 49.0 * sv) - 0.3, 3.3, 403)
    report_overlap("ring screen E", 19.5, 49.5 * sv, 24.5, 49.5 * sv)
    ruin_wall(19.5, 49.5 * sv, 24.5, 49.5 * sv, 2.3, 387, 0.95)
    # Court-exit screens: the deck and the shrine roof no longer see a team
    # leaving its spawn court to the east.
    report_overlap("court", 26.6, 57 * sv, 31, 57 * sv)
    ruin_wall(26.6, 57 * sv, 31, 57 * sv, 2.6, 353, 0.9)
    # The rifle lane down u 49, through a gate in the v 38 wall: court wall
    # to court wall, 104 m, with chest-high ruins along it every 12-15 m so
    # it can be crossed and held.
    for k, (a, b) in enumerate(((51.4, 17.5), (46.4, 30.0), (51.4, 44.5))):
        report_overlap("rifle", a, (b - 1.1) * sv, a, (b + 1.1) * sv)
        ruin_wall(a, (b - 1.1) * sv, a, (b + 1.1) * sv, 1.2, 360 + k, 1.0)
    # Steles cut the spawn-exit diagonals past the pavilion's flanks.
    boulder(-12.0, 22.0 * sv, 2.2, 1715)
    boulder(23.0, 23.0 * sv, 1.3, 1719)  # the east inner lane's open sprint
    boulder(-48.5, 36.5 * sv, 1.4, 1720)  # cover at the ford
    boulder(13.5, 19.8 * sv, 2.2, 1716)
    # Cover down the inner west corridor and the east midline.
    boulder(-25.0, 25.5 * sv, 1.6, 1717)
    boulder(-24.5, 37.5 * sv, 1.7, 1718)
    ruin_wall(36.0, 1.3 * sv, 36.0, 3.3 * sv, 1.2, 364, 1.0)
    # Standing cover on the far-west strip by the stream.
    boulder(-56.0, 38.0 * sv, 2.3, 1713)
    boulder(-61.0, 33.0 * sv, 2.2, 1714)
    report_overlap("pocket E", 52, 22 * sv, 62, 22 * sv)
    tsuiji(52, 22 * sv, 62, 22 * sv, 720 + (sv < 0), h=3.2)
    report_overlap("pocket W", -74, 22 * sv, -63.8, 22 * sv)
    tsuiji(-74, 22 * sv, -63.8, 22 * sv, 722 + (sv < 0), h=3.0)
# The lane walls: one long compound wall each side of the centre, with two
# gates per half, so the map reads as the stream lane, the centre and the
# east field. In the west gate a short baffle splits the gap in two.
for sv in (1, -1):
    for k, (a0, b0, a1, b1) in enumerate(((-30, 13, -30, 18), (-30, 21, -30, 30.5), (-30, 35.5, -30, 44),
                                          (28, 27, 28, 34), (28, 45, 28, 48.5))):
        report_overlap("lane wall", a0, b0 * sv, a1, b1 * sv, pad=0.5)
        tsuiji(a0, b0 * sv, a1, b1 * sv, 700 + 2 * k + (sv < 0))
    # The yagura's firing slot to the north-west: waist-high stone only.
    ruin_wall(28, 37 * sv, 28, 42 * sv, 0.9, 706 + (sv < 0), 0.95, thin=False)
    ruin_wall(25.5, 33 * sv, 25.5, 38 * sv, 0.9, 712 + (sv < 0), 0.95, thin=False)
    # The weir walk looked straight down the stream bed into the west exit court.
    ruin_wall(-63.0, 10.0 * sv, -57.0, 10.0 * sv, 3.0, 730 + (sv < 0), 0.95)
    # Standing cover on the open east lane and the far-west route.
    ruin_wall(43.2, 14.0 * sv, 45.8, 14.0 * sv, 2.3, 732 + (sv < 0), 0.95, thin=False)
    ruin_wall(44.2, 7.0 * sv, 46.8, 7.0 * sv, 2.3, 734 + (sv < 0), 0.95, thin=False)
    boulder(-40.0, 35.0 * sv, 1.7, 1706)
    # The weir gaps lined up into a 130 m line down the stream valley.
    ruin_wall(-50.0, 6.0 * sv, -47.5, 6.0 * sv, 2.6, 746 + (sv < 0), 0.97, thin=False)
    # Standing cover halfway up the centre approach.
    _sx, _sz = W(-7.0, 38.0 * sv)
    _sy = ground(-7.0, 38.0 * sv)
    solid("stone", (_sx, _sy + 0.7, _sz), (0.9, 1.8, 0.5), yaw_q(0.0), collision_only=True)
    HARD.append((-7.0, 38.0 * sv, 0.9))
    deco("box", (_sx, _sy + 0.75, _sz), (0.86, 1.6, 0.46), GRANITE_TONES[1], 0.96, texture="granite", repeats=(0.9, 1.6, 0.5))
    deco("box", (_sx, _sy + 1.6, _sz), (1.0, 0.12, 0.6), GRANITE_TONES[3], 0.96, texture="granite", repeats=(1.0, 0.1, 0.6))
    deco("sphere", (_sx, _sy - 0.03, _sz), (1.4, 0.09, 1.0), 0x5A6236, 1.0, texture="soil", repeats=(0.3, 0.05, 0.3), opacity=0.7)
    ruin_wall(-41.5, 31.0 * sv, -39.0, 31.0 * sv, 2.2, 738 + (sv < 0), 0.97, thin=False)
    ruin_wall(-9.7, 27.0 * sv, -7.3, 27.0 * sv, 2.2, 740 + (sv < 0), 0.97, thin=False)
    # The rear zones fired on the hill through the bamboo past the court
    # walls; the shrine roof raked the west reserve court.
    ruin_wall(48.3, 56.0 * sv, 54.0, 56.0 * sv, 3.0, 742 + (sv < 0), 0.97, thin=False)
    report_overlap("reserve W screen", -67, 46 * sv, -55.5, 46 * sv)
    ruin_wall(-67.0, 46.0 * sv, -55.5, 46.0 * sv, 3.2, 744 + (sv < 0), 0.97, thin=False)
    # Standing cover on the open stretches the review measured.
    boulder(-42.0, 12.0 * sv, 1.9, 1700)
    boulder(17.0, 18.0 * sv, 1.9, 1701)
    boulder(55.0, 10.0 * sv, 1.9, 1702)
    boulder(42.5, 27.5 * sv, 1.9, 1704)
    boulder(20.0, 37.0 * sv, 1.9, 1705)
boulder(73.0, 0.0, 2.0, 1703)
# An offset wall closes the u 49 rifle lane at the midline.
report_overlap("u49 break", 46.5, 0, 50.0, 0)
ruin_wall(46.5, 0.0, 50.0, 0.0, 2.6, 381, 0.95)
# A ruined yagura base on each team's east quarter: the one real height on
# the map, 3 m up, reached by a single exposed flight from the inner lane.
# Towards the deck and the lane its parapets stand just above a crouching
# head, so a defender can drop out of sight but must stand to shoot; the
# face towards the enemy half is a standing wall, so the tower never looks
# into the far spawn exits or at its twin.
for sv in (1, -1):
    t0, t1 = 29.5 * sv, 34.0 * sv
    report_overlap("yagura", 40.25, min(t0, t1), 40.25, max(t0, t1), pad=1.0)
    top = plinth(38.0, 42.5, min(t0, t1), max(t0, t1), 3.0, 370 + (sv < 0))
    steps(38.0, 31.75 * sv, -1, 0, 1.8, top)
    vm = 31.75 * sv
    # The full-height enemy face wraps round both front corners, so the
    # tower sees the mid field but not down the flanks to the far spawn.
    parapet(38.2, t0, 38.2, vm - 1.0 * sv, top, 1.9, 372)
    # The deck shows only through the stair head, a narrow angle to hold.
    parapet(38.2, vm + 1.0 * sv, 38.2, t1, top, 1.9, 373)
    # A jamb on the enemy side of the stair head: standing in the notch,
    # the court across the midline is out of sight.
    parapet(37.1, vm - 1.05 * sv, 38.2, vm - 1.05 * sv, top - 0.4, 2.3, 378)
    parapet(42.3, t0, 42.3, t0 + 1.8 * sv, top, 1.9, 374)
    parapet(42.3, t0 + 1.8 * sv, 42.3, t1, top, 1.3, 377)
    parapet(38.6, t0 + 0.2 * sv, 41.9, t0 + 0.2 * sv, top, 1.9, 375)
    parapet(38.6, t1 - 0.2 * sv, 41.9, t1 - 0.2 * sv, top, 1.3, 376)


def deck_screen(x0, x1, z):
    """A cedar screen between two outer pillars: a solid lower panel that
    stops rounds and an open lattice above it."""
    xc, L = (x0 + x1) / 2, abs(x1 - x0) - 0.75
    solid("timber", (xc, DECK_TOP + 0.55, z), (L, 1.1, 0.16), collision_only=True)
    deco("box", (xc, DECK_TOP + 0.55, z), (L, 1.1, 0.14), CEDAR, 0.9, texture="wood", repeats=(L / 1.6, 0.7, 0.2))
    deco("box", (xc, DECK_TOP + 1.12, z), (L + 0.04, 0.08, 0.2), CEDAR_DARK, 0.88, texture="wood")
    deco("box", (xc, DECK_TOP + 2.25, z), (L + 0.04, 0.1, 0.18), CEDAR_DARK, 0.88, texture="wood")
    # A close-set lattice: its sunlight falls as a fine, even grid.
    n = int(L / 0.15)
    for k in range(n + 1):
        deco("box", (xc - L / 2 + k * L / n, DECK_TOP + 1.7, z), (0.04, 1.05, 0.06), CEDAR_DARK, 0.9, texture="wood")
    for k in range(6):
        deco("box", (xc, DECK_TOP + 1.3 + k * 0.15, z), (L, 0.035, 0.05), CEDAR_DARK, 0.9, texture="wood")


# West (plan u < 0, world +z) and east faces, in the side bays only: the
# centre bay keeps its stair.
for zf in (7.0, -7.0):
    for (x0, x1) in ((2.35, 7.0), (-7.0, -2.35)):
        deck_screen(x0, x1, zf)
# A landmark for the defenders' half: a three-storey pagoda behind the
# north court, outside the playable ground, its roofs above every wall so
# a player in the middle can tell north from south (the torii marks the
# south). Visual only.
# The same detailed three-storey model as the ridge pagodas, smaller and
# set on the highest ground of its footprint. Visual only.
_pu, _pv = 3.0, 84.0
_px, _pz = W(_pu, _pv)
_py = max(ground(_pu + a, _pv + b) for a in (-5, 0, 5) for b in (-5, 0, 5))
models.append({"name": "pagoda3", "pos": [r4(_px), r4(_py), r4(_pz)], "rot": yaw_q(round(math.atan2(-_px, -_pz) / (math.pi / 2)) * (math.pi / 2)),
               "scale": [0.8] * 3})

print("overlaps:", OVERLAPS)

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
for k in range(300):  # a thicker forest floor of ferns, grass and low cover
    u, v = -73 + 146 * r(), -73 + 146 * r()
    if math.hypot(u, v) < 11.5 or abs(u - stream_u(v)) < STREAM_HALF + 1.5:
        continue
    if any(math.hypot(u - su, v - sv) < 4 for su, sv in SPAWN_PLAN + POCKET_PLAN):
        continue
    if k % 5 == 0:
        plant(("fern02", "fern02", "shrub02")[k % 3], u, v, 0.7 + 0.5 * r(), k + 400)
    else:
        grass(("fern", "ground_cover", "grass", "ground_cover")[k % 4], u, v, 0.9 + 0.5 * r(), k + 400)
# Cushions of bright moss (the moss garden of the references): low, soft
# mounds round the clearing, under the cherries and against the boulders.
r = rand_stream(7750)
mounds = 0
# The field mounds beyond the clearing ring are fewer (74, was 100), each
# with a leafy model hummock beside it; their budget moves to the clearing
# floor that every approach to the pavilion looks across (#750 r39).
while mounds < 74:
    if mounds < 44:
        a, rr = r() * 6.28, 11.5 + 9.0 * r()
        u, v = rr * math.cos(a), rr * math.sin(a)
    else:
        u, v = -72 + 144 * r(), -72 + 144 * r()
    if abs(u - stream_u(v)) < STREAM_HALF + 1.0 or max(abs(u), abs(v)) < BASE_HALF + 2.0:
        continue
    if any(math.hypot(u - su, v - sv) < 3 for su, sv in SPAWN_PLAN + POCKET_PLAN):
        continue
    x, z = W(u, v)
    # Leafy cushions only: primitive domes read as smooth blobs up close.
    w = 1.1 + 1.9 * r()
    if mounds < 44:
        cushion(x, ground(u, v) + 0.04, z, w * 0.75, 1.36, mounds)
        plant("fern02", u + w * 0.31, v, 0.55 + 0.18 * (mounds % 4), mounds)
    else:
        hx, hz = W(u - 0.8 * w, v + 0.5 * w)
        cushion(hx, ground(u - 0.8 * w, v + 0.5 * w) - 0.05, hz, 0.9 * w, 0.4, 600 + mounds)
    mounds += 1
# Low leafy moss hummocks (models, knee height at most) roll across the
# clearing ring like ref02's moss garden, clear of the four stair axes.
_hm = rand_stream(7761)
_hummocks = 0
while _hummocks < 70:
    a, rr = _hm() * 6.28, 12.0 + 22.0 * _hm()
    u, v = rr * math.cos(a), rr * math.sin(a)
    if min(abs(u), abs(v)) < 4.5 or abs(u - stream_u(v)) < STREAM_HALF + 1.5:
        continue
    if any(math.hypot(u - su, v - sv) < 4 for su, sv in SPAWN_PLAN + POCKET_PLAN):
        continue
    x, z = W(u, v)
    w = 1.2 + 1.6 * _hm()
    cushion(x, ground(u, v) - 0.05, z, w, 0.32 + 0.22 * _hm(), 300 + _hummocks)
    _hummocks += 1
for k in range(40):
    u, v = -70 + 140 * r(), -70 + 140 * r()
    if math.hypot(u, v) < 14 or abs(u - stream_u(v)) < STREAM_HALF + 1:
        continue
    if k % 3:
        continue  # wildflowers belong to the stream banks; a few strays here
    flowers(u, v, 1000 + k, 2)


def slope_rot(u, v, yaw):
    """A rotation that lays a flat patch on the rolling ground at (u, v)."""
    e = 0.6
    du = (ground(u + e, v) - ground(u - e, v)) / (2 * e)
    dv = (ground(u, v + e) - ground(u, v - e)) / (2 * e)
    # World x = -v and z = -u, so dh/dx = -dv and dh/dz = -du.
    nx, ny, nz = dv, 1.0, du
    ln = math.sqrt(nx * nx + ny * ny + nz * nz)
    nx, ny, nz = nx / ln, ny / ln, nz / ln
    s = math.hypot(nz, nx)
    tilt = IDENTITY if s < 1e-6 else axis_q((nz / s, 0.0, -nx / s), math.acos(ny))
    return q_mul(tilt, yaw_q(yaw))


# The moss is never one even lawn: deep, damp, blue-green sheets pool in
# the groves' shade and along the hollows, sun-warmed yellow-green beds
# lie in the gaps where light falls through, and olive, half-dry patches
# show where roots lift the ground. Thin plates laid on the slope with
# the ground's own texture, so only the tone changes, not the surface.
GROVES_FOR_LITTER = [(24, 12, 5.5), (12, 25, 5.0), (-14, 24, 5.5), (-25, 10, 4.5), (-24, -14, 5.5),
                     (-10, -26, 5.0), (14, -25, 5.5), (26, -10, 4.5), (40, 20, 5.0), (44, -18, 6.0),
                     (36, 46, 6.0), (40, -54, 5.5), (-14, 44, 5.0), (-12, -48, 5.5), (1, -38, 4.5), (5, 38, 4.5)]
MOSS_TONES = {"shade": (0x5E8648, 0x557E44, 0x648C50), "sun": (0xC2DA6E, 0xCCDC72, 0xB6D466),
              "dry": (0xB0A866, 0xA89F5E)}
r = rand_stream(7790)
patches = 0
_placed_patches = []
_tries = 0
while patches < 0 and _tries < 9000:  # (flat tone plates read as discs; the terrain tint carries this)
    _tries += 1
    if patches % 2 == 0:
        gu, gv, gr = GROVES_FOR_LITTER[(patches // 2) % len(GROVES_FOR_LITTER)]
        a, rr = r() * 6.28, (gr + 1.5) * math.sqrt(r())
        u, v, tone = gu + math.cos(a) * rr, gv + math.sin(a) * rr, "shade"
    else:
        u, v = -70 + 140 * r(), -70 + 140 * r()
        tone = "dry" if patches % 7 == 1 else "sun"
    if abs(u - stream_u(v)) < STREAM_HALF + 1.6 or max(abs(u), abs(v)) < BASE_HALF + 2.2:
        continue
    pw = 3.0 + 4.6 * r()
    # Never two plates over one another: coplanar tones would flicker.
    if any(math.hypot(u - pu, v - pv) < (pw + pq) / 2 + 0.2 for pu, pv, pq in _placed_patches):
        continue
    _placed_patches.append((u, v, pw))
    x, z = W(u, v)
    pal = MOSS_TONES[tone]
    deco("cylinder", (x, ground(u, v) + 0.004, z), (pw, 0.032, pw * (0.45 + 0.4 * r())), pal[patches % len(pal)],
         1.0, rot=slope_rot(u, v, r() * 6.28), texture="soil", repeats=(pw / 5.0, 0.05, pw / 5.0))
    patches += 1
# A bamboo spray is modelled upright in XY. Turn it onto its back so
# all three twigs lie on the planks or follow the slope of the garden.
LITTER = (0xC9B27E, 0xB89E6A, 0xD6C493, 0xA89464, 0xBFAE7A)
drift = rand_stream(7529)
for a in PILLAR_GRID:
    for b in PILLAR_GRID:
        # Blown into the lee of each post. Keep the main walkways clear.
        for j in range(2):
            angle = 0.55 + drift() * 1.85
            reach = 0.52 + 0.37 * j
            x = a - math.copysign(abs(math.cos(angle)) * reach, a)
            z = b + math.sin(angle) * reach * (-1 if b > 0 else 1)
            width = 0.75 + 0.58 * drift()
            deco("box", (x, DECK_TOP + 0.018 + 0.005 * j, z), (width, width * 0.81, 0.012),
                 (0xFFCE76, 0xDB8A45, 0xF5E9AA)[j], 0.99,
                 rot=q_mul(yaw_q(angle + 3 * drift()), ROT_X(-math.pi / 2)),
                 texture="bamboo_leaf", repeats=(1, 1, 1))
r = rand_stream(7760)
litter = 0
while litter < 40:  # fallen bamboo leaves drift under every grove (brief §3)
    gu, gv, gr = GROVES_FOR_LITTER[litter % len(GROVES_FOR_LITTER)]
    a, rr = r() * 6.28, (gr + 2.5) * math.sqrt(r())
    u, v = gu + math.cos(a) * rr, gv + math.sin(a) * rr
    if abs(u - stream_u(v)) < STREAM_HALF + 1.0 or max(abs(u), abs(v)) < BASE_HALF + 1.6:
        continue
    x, z = W(u, v)
    y = ground(u, v) + 0.03 + 0.004 * (litter % 6)  # over the moss plates, never coplanar
    s = 1.1 + 0.9 * r()
    deco("box", (x, y, z), (s, s * (0.8 + 0.3 * r()), 0.01), LITTER[litter % len(LITTER)], 1.0,
         rot=q_mul(slope_rot(u, v, r() * 6.28), ROT_X(-math.pi / 2)),
         texture="bamboo_leaf", repeats=(1, 1, 1))
    litter += 1
# The clearing floor (#750 r39): the four approaches to the stairs were one
# smooth, even lawn in the foreground of every pavilion view. Like ref02's
# clearing, each approach is now a faint trodden way of dry bamboo leaves
# through the moss, flanked by knee-high moss hummocks, tufts of grass and
# young ferns; the off-axis ring gets the same lumpy cover. All models and
# flat cards: nothing here collides, conceals or blocks a stair mouth.
LANTERNS_RING = ((13.5, 13.5), (-13.5, 13.5), (13.5, -13.5), (-13.5, -13.5))
DRY_LEAVES = (0xC4A876, 0xB19463, 0xD2BC8A, 0x9F8A5E, 0xBBA272)
app = rand_stream(7840)
fl = 0
for ax, (du, dv) in enumerate(((1, 0), (-1, 0), (0, 1), (0, -1))):
    for k in range(24):
        d = 10.8 + 11.5 * app()
        cross = (1 if k % 2 else -1) * (1.8 + 2.7 * app())
        u, v = du * d - dv * cross, dv * d + du * cross
        x, z = W(u, v)
        if k % 4 == 0:
            cushion(x, ground(u, v) - 0.05, z, 0.9 + 1.1 * app(), 0.26 + 0.2 * app(), 7840 + 30 * ax + k)
        elif k % 4 == 3:
            plant("fern02", u, v, 0.6 + 0.45 * app(), 7840 + 30 * ax + k)
        else:
            plant("grass", u, v, 0.9 + 0.9 * app(), 7840 + 30 * ax + k)
    # The trodden middle: dry leaves drifted into the worn way, thinning
    # out towards the stairs where the stone takes over.
    for k in range(5):
        d = 10.9 + 2.2 * k + 0.9 * app()
        cross = 1.5 * (app() - 0.5)
        u, v = du * d - dv * cross, dv * d + du * cross
        x, z = W(u, v)
        s = 1.0 + 0.6 * app()
        deco("box", (x, ground(u, v) + 0.008 + 0.002 * (k % 3), z), (s, s * (0.8 + 0.3 * app()), 0.01),
             DRY_LEAVES[(k + ax) % len(DRY_LEAVES)], 1.0,
             rot=q_mul(slope_rot(u, v, app() * 6.28), ROT_X(-math.pi / 2)), texture="bamboo_leaf", repeats=(1, 1, 1))
        fl += 1
_ring = 0
_tries = 0
while _ring < 130 and _tries < 4000:
    _tries += 1
    a, rr = app() * 6.28, 10.6 + 13.0 * app()
    u, v = rr * math.cos(a), rr * math.sin(a)
    if min(abs(u), abs(v)) < 4.8 or max(abs(u), abs(v)) < BASE_HALF + 1.0:
        continue
    if any(math.hypot(u - lu, v - lv) < 1.3 for lu, lv in LANTERNS_RING):
        continue
    x, z = W(u, v)
    kind = _ring % 5
    if kind in (0, 3):
        cushion(x, ground(u, v) - 0.05, z, 1.0 + 1.4 * app(), 0.28 + 0.24 * app(), 7900 + _ring)
    elif kind == 4:
        plant("fern02", u, v, 0.55 + 0.5 * app(), 7900 + _ring)
    else:
        plant("grass", u, v, 0.9 + 1.0 * app(), 7900 + _ring)
    if _ring % 4 == 1 and fl < 50:
        # Fallen leaves blown against the hummocks.
        s = 1.0 + 0.7 * app()
        lu, lv = u + 0.9 * math.cos(a + 1.3), v + 0.9 * math.sin(a + 1.3)
        lx, lz = W(lu, lv)
        deco("box", (lx, ground(lu, lv) + 0.009 + 0.002 * (_ring % 3), lz), (s, s * (0.8 + 0.3 * app()), 0.01),
             DRY_LEAVES[_ring % len(DRY_LEAVES)], 1.0,
             rot=q_mul(slope_rot(lu, lv, app() * 6.28), ROT_X(-math.pi / 2)), texture="bamboo_leaf",
             repeats=(1, 1, 1))
        fl += 1
    _ring += 1
# (The seven-centimetre petal specks once scattered round the plinth were
# invisible beyond arm's length; their budget now fills the cherry crowns,
# and the drifting petal falls carry the effect.)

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
    for hu, hv, hr in HARD:
        if math.hypot(u - hu, v - hv) < hr + 0.6 + gap:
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
# A shaded understory under each grove: ferns crowding the culms' feet and
# low shrubs at the drip line, so the groves sit in the moss on dark,
# layered greenery rather than standing up out of a lawn. Models only:
# they neither stop rounds nor hide anyone beyond what they already did.
r = rand_stream(3131)
for k, (u, v, rad) in enumerate(grove_sites):
    for j in range(8):
        a, rr = r() * 6.28, (rad + 1.8) * math.sqrt(r())
        fu, fv = u + math.cos(a) * rr, v + math.sin(a) * rr
        if math.hypot(fu, fv) < 14 or abs(fu - stream_u(fv)) < STREAM_HALF + 1.2 or max(abs(fu), abs(fv)) > HALF:
            continue
        if any(math.hypot(fu - su, fv - sv) < 4 for su, sv in SPAWN_PLAN + POCKET_PLAN):
            continue
        name = ("fern02", "fern02", "shrub04", "fern02", "shrub02")[(j + k) % 5]
        plant(name, fu, fv, 0.9 + 0.7 * r(), 900 + 8 * k + j)
# Tight islands of new growth around the established ferns. Keep the
# edges low and broken so the gaps between groves still read as paths.
shoot = rand_stream(791)
for k, (u, v, rad) in enumerate(grove_sites):
    for j in range(6):
        a = j * 2.4 + k
        rr = rad * (0.36 + 0.55 * shoot())
        for m, name in enumerate(("privet", "fern02", "grass", "grass", "shrub04")):
            fu = u + rr * math.cos(a) + 1.6 * (shoot() - 0.5)
            fv = v + rr * math.sin(a) + 1.6 * (shoot() - 0.5)
            if clear(fu, fv):
                scale = (0.35, 1.13, 2.1, 2.7, 1.54)[m]
                plant(name, fu, fv, scale * (0.8 + 0.45 * shoot()), k * 30 + j * 5 + m)
# The impassable thickets round the edge: a dense band of bamboo on the
# embankment, with an invisible bank behind it.
r = rand_stream(4242)
arch = rand_stream(4242 + 840)
band = 0
for side in range(4):
    for k in range(int(2 * (HALF + 8) / 0.95)):
        t = -HALF - 8 + k * 0.95 + 0.4 * r()
        depth = HALF + 0.8 + 6.5 * r()
        u, v = ((depth, t), (-depth, t), (t, depth), (t, -depth))[side]
        if not clear(u, v):
            continue
        x, z = W(u, v)
        y = ground(u, v) - 0.2
        h = 7.0 + 5.0 * r()
        axis = (0.3 * (r() - 0.5) / h, 1.0, 0.3 * (r() - 0.5) / h)
        d = 0.08 + 0.05 * r()
        if (k % 8 == 5 and depth > HALF + 3.5) or (k % 8 == 1 and depth > HALF + 5.0):
            continue  # a gap in the back rank, lost in the thicket
        # The thicket arches in over the garden, give or take.
        inward = (math.pi, 0.0, -math.pi / 2, math.pi / 2)[side] + 1.6 * (arch() - 0.5)
        ix, iz = W(math.cos(inward), math.sin(inward))
        culm((x, y, z), axis, h, d, BAMBOO[k % len(BAMBOO)], (ix, 0.0, iz))
        band += 1
for (pos, size) in (((-HALF - 0.5, 0), (1.0, 2 * HALF + 2)), ((HALF + 0.5, 0), (1.0, 2 * HALF + 2)),
                    ((0, -HALF - 0.5), (2 * HALF + 2, 1.0)), ((0, HALF + 0.5), (2 * HALF + 2, 1.0))):
    solid("bank", (pos[0], 12.0, pos[1]), (size[0], 40.0, size[1]), collision_only=True)

# --- Backdrop: misty mountains, pagodas, blossom and forest ----------------------------------


def pagoda(u, v, tiers, s):
    """A detailed pagoda model on its levelled terrace, its steps turned
    toward the garden."""
    x, z = W(u, v)
    # The model's front is local +Z; face the map centre, square to the terrace.
    yaw = round(math.atan2(-x, -z) / (math.pi / 2)) * (math.pi / 2)
    models.append({"name": f"pagoda{tiers}", "pos": [r4(x), r4(ground(u, v)), r4(z)], "rot": yaw_q(yaw),
                   "scale": [r4(s)] * 3})
    # A dressed-stone retaining wall under the terrace, so the pagoda stands
    # on a built platform where the slope falls away, not on a hidden ledge.
    # Battered like castle ishigaki: three courses, each stepped out from
    # the one above, of dark, lichened stone that the haze greys softly.
    g = ground(u, v)
    for k, tone in enumerate((0x5E6156, 0x585B50, 0x52564B)):
        w = 2 * TERRACE_HALF * s * (0.82 + 0.07 * k)
        deco("box", (x, g - 1.25 - 2.4 * k, z), (w, 2.5, w), tone, 0.98, rot=yaw_q(yaw), texture="concrete",
             repeats=(w / 3.4, 2.5 / 3.4, w / 3.4))
        # Moss and fern along each ledge.
        deco("box", (x, g - 2.4 * k + 0.02 - (0.0 if k == 0 else 0.0), z), (w + 0.1, 0.06, w + 0.1), 0x4E6232,
             1.0, rot=yaw_q(yaw), texture="soil", repeats=(w / 3, 0.05, w / 3)) if k else None


def on_terrace(u, v, margin=2.0):
    """Whether (u, v) is on, or within `margin` of, a pagoda's level square."""
    return any(max(abs(u - pu), abs(v - pv)) < TERRACE_HALF * s + margin for (pu, pv, _, s) in PAGODAS)


for (u, v, tiers, s) in PAGODAS:
    pagoda(u, v, tiers, s)
# Blossom on the slopes and forest on the far ridges.
r = rand_stream(1750)
placed = 0
tries = 0
while placed < 13:
    u, v = -EDGE + 10 + (2 * EDGE - 20) * r(), -EDGE + 10 + (2 * EDGE - 20) * r()
    e = max(abs(u), abs(v)) - HALF
    tries += 1
    if not (12 < e < 70) or abs(u - stream_u(v)) < 10:
        continue
    # Fewer, farther blossom trees on the slopes: the fog melts them into
    # the haze, and the budget goes to the floor and the pavilion.
    if e <= 22 and tries % 2:
        continue
    scale = 1.4 + r()
    # Every fourth slope tree is left out (the sequence is kept so the far
    # forest is unchanged): its budget goes to the stream bed and litter.
    if placed % 4 != 3 and e <= 22:  # far ones read as pink blobs in the conifers
        cherry(u, v, 5000 + placed, scale, collide=False, petals=False, far=e > 22)
    placed += 1
placed = 0
while placed < 240:
    u, v = -EDGE + 8 + (2 * EDGE - 16) * r(), -EDGE + 8 + (2 * EDGE - 16) * r()
    e = max(abs(u), abs(v)) - HALF
    if e < 16 or abs(u - stream_u(v)) < 9:
        continue
    if e > 45:  # off the far slopes: full-size trees there shrink the range to hills
        continue
    x, z = W(u, v)
    s = 1.0 + 0.7 * r()
    # No tree grows through a pagoda or its terrace. (The draw is kept, so
    # the rest of the forest stays where it was.)
    if not on_terrace(u, v):
        scenery.append({"name": "fir" if placed % 3 else "pine", "pos": [r4(x), r4(ground(u, v) - 0.3), r4(z)],
                        "rot": yaw_q(placed * 0.7), "scale": [r4(s)] * 3})
    placed += 1
# Stagger dark evergreen silhouettes on the near and middle slopes.
# Distant spires remain visible between the stands through the valley haze.
woods = rand_stream(4175)
for side in range(4):
    for stand in range(17):
        along = -92 + stand * 11 + 6 * woods()
        depth = HALF + 12 + 30 * woods()
        for i in range(5):
            d = depth + 12 * woods()
            t = along + 14 * (woods() - 0.5)
            u, v = ((d, t), (-d, t), (t, d), (t, -d))[side]
            if abs(u - stream_u(v)) > 13:
                plant("distant_fir", u, v, 0.54 + 0.84 * woods(), side * 85 + stand * 5 + i)
# A conifer belt over the upper slopes, thinning to bare rock on the
# crests and the steep faces, so the ridges read as forested mountain
# instead of bare grey planes through the haze.
crest = rand_stream(4321)
placed = 0
while placed < 320:
    u, v = -EDGE + 4 + (2 * EDGE - 8) * crest(), -EDGE + 4 + (2 * EDGE - 8) * crest()
    e = max(abs(u), abs(v)) - HALF
    s = 1.3 + 1.1 * crest()
    if not (44 < e < 97) or abs(u - stream_u(v)) < 14 or on_terrace(u, v):
        continue
    gu = (height(u + 3, v) - height(u - 3, v)) / 6
    gv = (height(u, v + 3) - height(u, v - 3)) / 6
    if math.hypot(gu, gv) > 2.2 or crest() < 0.6 * smoothstep(70, 97, e):
        continue
    plant("distant_fir", u, v, 1.15 * s, 6000 + placed)
    placed += 1
# The stream's valley walls beyond the bounds: forest down to the water,
# so the cut through the ridges reads as a wooded gorge, not a bare wedge.
gorge = rand_stream(4407)
placed = 0
while placed < 150:
    e = 6 + 94 * gorge() ** 0.8
    v = math.copysign(HALF + e, gorge() - 0.5)
    valley = STREAM_HALF + 2.4 + 0.5 * e
    d = valley * (0.35 + 0.9 * gorge())
    u = stream_u(v) + math.copysign(d, gorge() - 0.5)
    s = 1.0 + 1.0 * gorge()
    if d < STREAM_HALF + 3.0 or abs(u) > EDGE - 6 or abs(v) > EDGE - 6:
        continue
    plant("distant_fir", u, v, 1.15 * s, 7000 + placed)
    placed += 1
# Valley mist comes from the scene fog alone (see "environment"): the old
# translucent mist volumes had hard rims that read as grey walls behind
# the trees, against the brief's "no artificial boundary walls".

# Fringes of ferns at the foot of the plinth, clear of the stairways.
for side in range(4):
    for k in range(14):
        along = (-1 if k % 2 else 1) * (3.4 + 0.83 * (k // 2))
        edge = (9.95 + 0.3 * math.sin(k * 1.8)) * (1 if side < 2 else -1)  # clear of the deck edge
        u, v = (along, edge) if side % 2 else (edge, along)
        plant("fern02", u, v, 1.1 + 0.34 * (k % 3), k + 50 * side)

# High, fine branches filter the morning sun in the gaps between groves.
# Keep the approach clear on all four sides.
# Mirrored pairs, so both teams fight round the same trunks.
for i, (u, v) in enumerate((u, v * sv) for (u, v) in ((12, 8), (-14, 11), (20, 13), (-21, 5), (-41, 9), (-53, 4))
                           for sv in (1, -1)):
    # Keep the trunk and the whole root planting out of the stream.
    bank = stream_u(v)
    if abs(u - bank) < STREAM_HALF + 3.0:
        u = bank + math.copysign(STREAM_HALF + 3.0, u - bank)
    s = 1.25 + 0.22 * ((i // 2) % 3)  # twins share a scale
    grass("fir", u, v, s, 78 + i)
    # The stock birch is a clean white pole that reads as a post (or, beside
    # a dark cherry, as a figure). Sheathe the lower trunk in lichen-grey,
    # bark like ref02's old maples; the ferns below foot it. Its collider is unchanged.
    bx, bz = W(u, v)
    by = ground(u, v)
    q = yaw_q((78 + i) * 0.91)
    ring = [q_rot(q, (px * s, py * s * 1.2, pz * s)) for px, py, pz in
            ((0.0, -0.15, 0.0), (0.02, 1.3, -0.01), (0.05, 2.7, 0.02), (0.03, 3.6, 0.04))]
    for (p0, p1, rad) in ():
        cylinder_between((bx + p0[0], by + p0[1], bz + p0[2]), (bx + p1[0], by + p1[1], bz + p1[2]),
                         2 * rad * s + 0.07, (0x9A9682, 0x8C8A78, 0xA29C88)[i % 3], 0.95, texture="wood",
                         repeats=(1, 2.5, 1))
    for k in range(7):
        a = 2.4 * k + i
        plant(("fern02", "shrub04", "grass")[k % 3],
              u + 1.2 * math.cos(a), v + 1.2 * math.sin(a), 1.3, k)
for u, v in ((-7, -13), (13, -8), (7, 13), (-13, 8)):
    bamboo_grove(u, v, 1.4, 5, 250 + u)
# Low spreading ground cover on the sheltered sides of the approaches.
# Leave the four stair axes open.
floor_rng = rand_stream(7504)
for sx, sz in ((1, 0), (-1, 0), (0, 1), (0, -1)):
    for sign in (-1, 1):
        for i in range(8):
            t = sign * (3.4 + floor_rng() * 7.7)
            d = 10.1 + floor_rng() * 4.4
            px, pz = sx*d + sz*t, sz*d + sx*t
            plant(("grass", "fern02", "shrub04", "grass")[i % 4], -pz, -px,
                  1.03 + floor_rng() * (0.56 if i % 4 == 1 else 1.94), i+sign)
# Stagger leafy shrubs against the toe of the outer bank to soften its
# silhouette, leaving the stream and both approaches to it clear.
for side in range(4):
    for i in range(18):
        t = -72 + 8*i + floor_rng()
        d = HALF + 1.4 + 3.2 * floor_rng()
        u, v = ((d,t),(-d,t),(t,d),(t,-d))[side]
        if abs(u - stream_u(v)) > STREAM_HALF + 2.5:
            # Break up the long straight crest with an alternating line
            # of evergreens and lower thickets on the near slope.
            if i % 3:
                plant("distant_fir", u, v, 0.52 + 0.52 * floor_rng(), side + i)
            else:
                plant("privet", u, v, 1.85 + 0.94 * floor_rng(), side + i)
# --- Spawns, terrain and the spring morning --------------------------------------------------

spawns = []
for (u, v) in SPAWN_PLAN:
    # Each spawn faces down the map, towards the enemy half.
    x, z = W(u, v)
    a = -90.0 if v > 0 else 90.0
    yaw = math.radians((180.0 - a + 180.0) % 360.0 - 180.0)
    spawns.append({"pos": [r4(x), r4(z)], "yaw": r4(yaw)})
fallback = [[r4(c) for c in W(u, v)] for (u, v) in POCKET_PLAN]

CELL = 1.4
N = int(2 * EDGE / CELL) + 1
heights = []
for row in range(N):
    zz = -EDGE + row * CELL
    for col in range(N):
        xx = -EDGE + col * CELL
        heights.append(round(height(-zz, -xx), 2))


def bank_height(x, z):
    """Match the i10-to-i01 diagonal in build_terrain_mesh."""
    col, dx = divmod((x + EDGE) / CELL, 1)
    row, dz = divmod((z + EDGE) / CELL, 1)
    i = int(row) * N + int(col)
    east, south = heights[i + 1], heights[i + N]
    if dx + dz <= 1:
        return heights[i] * (1 - dx - dz) + east * dx + south * dz
    return heights[i + N + 1] * (dx + dz - 1) + east * (1 - dz) + south * (1 - dx)


# fern_02.glb has four roots on a metre square. Turn exposed clumps
# toward the bank before lowering them to the lowest support point.
for fern in bank_plants:
    x, y, z = fern["pos"]
    sx, _, sz = fern["scale"]
    best = -math.inf
    for turn in range(4):
        rot = q_mul(fern["rot"], yaw_q(turn * math.pi / 2))
        roots = [q_rot(rot, (a, 0, b)) for a in (0, sx) for b in (0, sz)]
        support = min(bank_height(x + dx, z + dz) for dx, _, dz in roots)
        if support > best:
            best, best_rot = support, rot
        if best >= y:
            break
    fern["rot"] = best_rot
    fern["pos"][1] = min(y, r4(best - 0.03))

# Foot wear for the terrain tint: bare earth on the path line, frayed into
# the moss over a metre or two, never on the levelled clearing.
wear = [0] * (N * N)
for (pu, pv) in WORN:
    px, pz = W(pu, pv)
    c0, r0 = round((px + EDGE) / CELL), round((pz + EDGE) / CELL)
    for row in range(max(0, r0 - 3), min(N, r0 + 4)):
        for col in range(max(0, c0 - 3), min(N, c0 + 4)):
            xx, zz = -EDGE + col * CELL, -EDGE + row * CELL
            d = math.hypot(xx - px, zz - pz)
            fray = 0.35 * math.sin(xx * 1.7 + zz * 0.9) * math.cos(zz * 1.3 - xx * 0.6)
            w = 1 - smoothstep(0.7 + fray, 2.3 + fray, d)
            if math.hypot(-zz, -xx) < 13:
                w *= 0.45
            i = row * N + col
            wear[i] = max(wear[i], int(235 * w))

# Bare, scuffed earth along every wall foot, fainter than the paths.
for (pu, pv) in FOOT:
    px, pz = W(pu, pv)
    c0, r0 = round((px + EDGE) / CELL), round((pz + EDGE) / CELL)
    for row in range(max(0, r0 - 2), min(N, r0 + 3)):
        for col in range(max(0, c0 - 2), min(N, c0 + 3)):
            xx, zz = -EDGE + col * CELL, -EDGE + row * CELL
            fray = 0.4 * math.sin(xx * 1.3 + zz * 1.1) * math.cos(zz * 0.9 - xx * 1.4)
            w = 1 - smoothstep(0.6 + fray, 2.4 + fray, math.hypot(xx - px, zz - pz))
            i = row * N + col
            wear[i] = max(wear[i], int(150 * w))

# Every rock that stands above a crouching head stops rounds: any scanned
# stone taller than 0.6 m whose body is not already inside a cover box gets
# its own collision box, fitted to its turned footprint.
ROCK_LO, ROCK_HI = (-0.0876, -0.0019, -0.178), (0.0813, 0.1418, 0.142)


def _inside(p):
    for s_ in solids:
        sx, sy, sz = s_["size"]
        dx, dy, dz = p[0] - s_["pos"][0], p[1] - s_["pos"][1], p[2] - s_["pos"][2]
        if dx * dx + dz * dz > (sx * sx + sz * sz) / 4 + 0.01 or abs(dy) > sy / 2:
            continue
        qx, qy, qz, qw = s_["rot"]
        lx, ly, lz = q_rot((-qx, -qy, -qz, qw), (dx, dy, dz))
        if abs(lx) <= sx / 2 and abs(ly) <= sy / 2 and abs(lz) <= sz / 2:
            return True
    return False


# South-half stones copy the turn and size of their north twins, so the
# visual and its collision box mirror exactly.
_north = {(round(-mo["pos"][0], 2), round(mo["pos"][2], 2)): mo for mo in models
          if mo["name"] == "temple_rock" and mo["pos"][0] < -0.05}
for mo in models:
    if mo["name"] == "temple_rock" and mo["pos"][0] > 0.05:
        tw = _north.get((round(mo["pos"][0], 2), round(mo["pos"][2], 2)))
        if tw:
            qx, qy, qz, qw = tw["rot"]
            mo["rot"], mo["scale"] = [qx, -qy, -qz, qw], list(tw["scale"])
_rock_boxes = 0
_rocks = []
for mo in [mo for mo in models if mo["name"] == "temple_rock"]:
    sc, q, (px, py, pz) = mo["scale"], mo["rot"], mo["pos"]
    pts = [q_rot(q, (a * sc[0], b * sc[1], c * sc[2])) for a in (ROCK_LO[0], ROCK_HI[0])
           for b in (ROCK_LO[1], ROCK_HI[1]) for c in (ROCK_LO[2], ROCK_HI[2])]
    pts = [(px + a, py + b, pz + c) for a, b, c in pts]
    gy = ground(-pz, -px)
    top = max(p[1] for p in pts)
    if top - gy < 0.6:
        continue
    # The rock's long horizontal axis sets the box's heading.
    ax = q_rot(q, (0, 0, 1))
    psi = math.atan2(ax[0], ax[2]) if abs(ax[0]) + abs(ax[2]) > 1e-3 else 0.0
    ca, sa = math.cos(psi), math.sin(psi)
    loc = [((p[0] - px) * sa + (p[2] - pz) * ca, (p[0] - px) * ca - (p[2] - pz) * sa) for p in pts]
    la0, la1 = min(a for a, _ in loc), max(a for a, _ in loc)
    lb0, lb1 = min(b for _, b in loc), max(b for _, b in loc)
    cl, cb = (la0 + la1) / 2, (lb0 + lb1) / 2
    cx, cz = px + cl * sa + cb * ca, pz + cl * ca - cb * sa
    h_ = gy + 0.6 * (top - gy)
    probes = [(cx, h_, cz)] + [(cx + f * ((la1 - la0) * 0.3) * sa + g * ((lb1 - lb0) * 0.3) * ca, h_,
                                cz + f * ((la1 - la0) * 0.3) * ca - g * ((lb1 - lb0) * 0.3) * sa)
                               for f, g in ((1, 0), (-1, 0), (0, 1), (0, -1))]
    if sum(_inside(p) for p in probes) >= 4:
        continue
    yt = gy + 0.92 * (top - gy)
    _rocks.append([cx, cz, gy, yt, (lb1 - lb0) * 0.78, (la1 - la0) * 0.78, psi])
# A boulder pile is no staircase: a lower box beside a taller one stays
# more than a ledge climb below it, so the tall rock's top is reached only
# if it stands within a climb of the ground.
_rocks.sort(key=lambda r_: -r_[3])
for i, hi in enumerate(_rocks):
    for lo in _rocks[i + 1:]:
        reach = (math.hypot(hi[4], hi[5]) + math.hypot(lo[4], lo[5])) / 2 + 1.0
        if math.hypot(hi[0] - lo[0], hi[1] - lo[1]) < reach and lo[3] > hi[3] - 1.05:
            lo[3] = hi[3] - 1.05
# The same against each boulder's own cover box: a rock beside it is no step.
for lo in _rocks:
    for (bx, bz, btop, bhalf) in BOULDERS:
        if math.hypot(bx - lo[0], bz - lo[1]) < bhalf + math.hypot(lo[4], lo[5]) / 2 + 1.0 and lo[3] > btop - 1.05:
            lo[3] = btop - 1.05
for cx, cz, gy, yt, sx_, sz_, psi in _rocks:
    if yt < gy + 0.3:
        continue
    solid("stone", (cx, (gy - 0.2 + yt) / 2, cz), (sx_, yt - gy + 0.2, sz_), yaw_q(psi), collision_only=True)
    _rock_boxes += 1
print("rock collision boxes", _rock_boxes)

# Every near cherry's wood is one bundled model placed at the origin (#841).
models.append({"name": "cherry_wood", "pos": [0, 0, 0], "rot": IDENTITY, "scale": [1, 1, 1]})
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
                "wear": wear, "texture": "soil", "color": MOSS, "uv_scale": 3.0},
    # A hazy spring morning: low warm sun, pale green-white valley haze that
    # starts beyond combat range so silhouettes stay clear, and a lifted,
    # slightly green ambient for the bounce off the moss.
    # The sun sits lower and warmer so the culms throw long bars of shade
    # across the moss; the shade itself is cooler and greener, and the far
    # haze takes the blue-green of the valley rather than plain grey.
    # A stronger, warmer key against a lower, cooler green fill gives
    # ref01's rich contrast: sunlit moss glows, the groves and the roof
    # throw deep shade, and the warm green valley haze (kept beyond combat
    # range, as the map tests require) layers the far groves and ridges.
    # A paler, faintly cooler haze lifts the far ridges into layers of mist.
    # Round 40: a paler, warmer valley haze and a slightly warmer sky so the
    # distance reads as morning mist rather than a flat blue (ref01), and a
    # touch more green bounce so defenders under the roof stay readable.
    # The morning sun stands due east, 35 degrees up: across the north-south
    # mirror, so neither team attacks into it.
    "environment": {"fog_color": 0xB4C4D0, "sky_tint": 0xFFF0DC, "fog_start": 150.0, "fog_end": 720.0,
                    "ambient_brightness": 12200.0, "sun_illuminance": 96000.0,
                    "sun_direction": [0.0, 0.57, -0.82], "sun_color": 0xFFE0B4, "ambient_tint": 0xB2C4D8},
}
assert len(falls) <= 64, len(falls)
# Mirror the art budgets the map tests hold the garden to.
_pink = set(BLOSSOM)
_counts = {
    "blossom": sum(d["material"].get("texture") == "cherry_spray" and d["material"]["color"] in _pink for d in decorations),
    "stalks": sum(d.get("sway") == "stem" and d["shape"] == "culm" for d in decorations),
    "swaying": sum("sway" in d for d in decorations),
    "cascades": sum(d["shape"] == "box" and d["material"].get("texture") == "cherry_trail" and d["size"][1] > 1
                    and d["material"]["color"] in _pink and d.get("sway") == "hang" for d in decorations),
}
assert _counts["cascades"] >= 20, _counts
assert _counts["blossom"] >= 100 and _counts["stalks"] >= 1500 and _counts["swaying"] >= 1800, _counts
assert not any(d["shape"] == "sphere" and d.get("sway") == "hang" for d in decorations)
assert sum(s["name"] == "trunk" for s in solids) >= 25
print(_counts)
assert len(decorations) <= 13312 and len(models) <= 4096 and len(lights) <= 24, \
    (len(decorations), len(models), len(lights))
wood_triangles = write_cherry_wood()
OUT.write_text(json.dumps(m, separators=(",", ":")) + "\n")
print(f"cherry wood: {len(cherry_wood)} trees, {wood_triangles} triangles, {CHERRY_WOOD.stat().st_size} bytes")
print(f"solids {len(solids)} decorations {len(decorations)} (bamboo {stalks} + band {band}) "
      f"scenery {len(scenery)} models {len(models)} lights {len(lights)} bytes {OUT.stat().st_size}")
