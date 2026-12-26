#!/usr/bin/env python3
"""Generate assets/maps/oasis.map.json, the Oasis desert night map (#734).

Run from the repository root: python3 scripts/make-oasis-map.py

The layout follows the issue's "Oasis Old Town" plan, a 200 x 200 m square.
Plan coordinates are metres east (u) and north (v) of the centre. The game
splits team halves along world X, so the plan's north becomes world -X:
world x = -v and z = -u. North spawn (Gold) is at x = -86 and South spawn
(Blue) at x = +86. Everything is mirrored across x = 0, so both teams get the
same open desert on their right and the oasis village on their left.
"""
import json
import math
from pathlib import Path

OUT = Path("assets/maps/oasis.map.json")
HALF = 100.0  # playable half-width
EDGE = 120.0  # terrain half-width, for a horizon beyond the walls

# Palette colours that select bundled textures (src/map_art.rs PALETTE).
ADOBE = 0xC39F7C  # clay plaster
ADOBE_LIGHT = 0xD6B997  # clay plaster
ADOBE_OLD = 0x8F7D5E  # clay plaster, weathered
SANDSTONE = 0xA99A7B  # old sandstone
PLANKS = 0x6A4A32  # wood plank wall
TIMBER = 0x3F2C1E  # wood
IRON = 0x42484A  # painted metal shutter: reads as corrugated sheet

solids, decorations, scenery, models, lights, ladders = [], [], [], [], [], []


def r4(v):
    return round(v, 4)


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
    """Rotate vector v by unit quaternion q."""
    x, y, z, w = q
    vx, vy, vz = v
    tx, ty, tz = 2 * (y * vz - z * vy), 2 * (z * vx - x * vz), 2 * (x * vy - y * vx)
    return (vx + w * tx + y * tz - z * ty, vy + w * ty + z * tx - x * tz, vz + w * tz + x * ty - y * tx)


def world(u, v):
    """Plan (east, north) to world (x, z)."""
    return -v, -u


class Frame:
    """A local frame on the ground: origin (x, z) and a yaw about Y."""

    def __init__(self, x, z, yaw=0.0, y=0.0):
        self.x, self.z, self.yaw, self.y = x, z, yaw, y

    def at(self, a, b):
        c, s = math.cos(self.yaw), math.sin(self.yaw)
        return self.x + a * c + b * s, self.z - a * s + b * c

    def rot(self, extra=None):
        q = yaw_q(self.yaw)
        return q_mul(q, extra) if extra else q


def solid(name, pos, size, color, rot=None, collision_only=False):
    s = {"name": name, "pos": [r4(p) for p in pos], "rot": rot or [0.0, 0.0, 0.0, 1.0],
         "size": [r4(v) for v in size], "color": color}
    if collision_only:
        s["collision_only"] = True
    solids.append(s)


def deco(shape, pos, size, color, rough=0.9, metal=0.0, rot=None, **extra):
    mat = {"color": color, "roughness": rough, "metallic": metal}
    for k in ("opacity", "emissive", "texture"):
        if k in extra:
            mat[k] = extra[k]
    d = {"shape": shape, "material": mat, "pos": [r4(p) for p in pos],
         "size": [r4(v) for v in size], "rot": rot or [0.0, 0.0, 0.0, 1.0]}
    if "repeats" in extra:
        d["texture_repeats"] = [r4(max(0.01, v)) for v in extra["repeats"]]
    decorations.append(d)


# Lamps: map lights are in lumens against a 9900 lux moon, so a lantern needs
# around a hundred times its old output to pool warm light on the plaster.
LUMENS = 116.0
GLOW = 14.0  # emissive gain for lantern glass, to read as the light's source


def basis_q(X, Y, Z):
    """Quaternion of the rotation whose columns are the unit axes X, Y, Z."""
    m00, m10, m20 = X
    m01, m11, m21 = Y
    m02, m12, m22 = Z
    tr = m00 + m11 + m22
    if tr > 0:
        s = math.sqrt(tr + 1.0) * 2
        q = [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s]
    elif m00 > m11 and m00 > m22:
        s = math.sqrt(1.0 + m00 - m11 - m22) * 2
        q = [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]
    elif m11 > m22:
        s = math.sqrt(1.0 + m11 - m00 - m22) * 2
        q = [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s]
    else:
        s = math.sqrt(1.0 + m22 - m00 - m11) * 2
        q = [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s]
    n = math.sqrt(sum(c * c for c in q))
    return [r4(c / n) for c in q]


def hw(x, z):
    """Terrain height at world (x, z)."""
    return height(-z, -x)


def ground_q(x, z, yaw, roll=0.0, pitch=0.0):
    """Orientation that lays a prop's local X along heading yaw on the slope."""
    e = 0.5
    gx = (hw(x + e, z) - hw(x - e, z)) / (2 * e)
    gz = (hw(x, z + e) - hw(x, z - e)) / (2 * e)
    n = (-gx, 1.0, -gz)
    ln = math.sqrt(sum(c * c for c in n))
    n = tuple(c / ln for c in n)
    d = (math.cos(yaw), 0.0, -math.sin(yaw))
    dn = sum(a * b for a, b in zip(d, n))
    X = tuple(a - dn * b for a, b in zip(d, n))
    lx = math.sqrt(sum(c * c for c in X))
    X = tuple(c / lx for c in X)
    Y = n
    Z = (X[1] * Y[2] - X[2] * Y[1], X[2] * Y[0] - X[0] * Y[2], X[0] * Y[1] - X[1] * Y[0])
    q = basis_q(X, Y, Z)
    if roll:
        q = q_mul(q, axis_q((1, 0, 0), roll))
    if pitch:
        q = q_mul(q, axis_q((0, 0, 1), pitch))
    return q


def mirror_since(start):
    """Mirror decorations added since index start across x = 0 (for props on
    the centre line, so both teams see the same thing)."""
    for d in list(decorations[start:]):
        twin = json.loads(json.dumps(d))
        twin["pos"][0] = r4(-twin["pos"][0])
        twin["rot"] = [r4(twin["rot"][0]), r4(-twin["rot"][1]), r4(-twin["rot"][2]), r4(twin["rot"][3])]
        decorations.append(twin)


class Rng:
    def __init__(self, seed):
        self.s = seed

    def __call__(self, lo=0.0, hi=1.0):
        self.s = (self.s * 1103515245 + 12345) % 2 ** 31
        return lo + (hi - lo) * ((self.s >> 7) % 100000) / 100000


def fbox(f, name, a, y, b, sa, sy, sb, color, yaw=0.0, collision_only=False):
    x, z = f.at(a, b)
    solid(name, (x, f.y + y, z), (sa, sy, sb), color, f.rot(yaw_q(yaw)) if yaw else f.rot(),
          collision_only=collision_only)


def fdeco(f, shape, a, y, b, size, color, rough=0.9, metal=0.0, local=None, **extra):
    x, z = f.at(a, b)
    deco(shape, (x, f.y + y, z), size, color, rough, metal, f.rot(local), **extra)


# --- Terrain ---------------------------------------------------------------------------------

def smoothstep(e0, e1, x):
    t = min(1.0, max(0.0, (x - e0) / (e1 - e0)))
    return t * t * (3 - 2 * t)


def shade(c, k):
    """Scale a 0xRRGGBB colour's value by k, clamped."""
    return sum(min(255, int(((c >> s) & 0xFF) * k)) << s for s in (16, 8, 0))


def seg_dist(p, a, b):
    """Distance from p to segment ab, the position t along it, and the side."""
    (px, py), (ax, ay), (bx, by) = p, a, b
    dx, dy = bx - ax, by - ay
    t = max(0.0, min(1.0, ((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)))
    cx, cy = ax + t * dx, ay + t * dy
    side = (px - ax) * dy - (py - ay) * dx
    return math.hypot(px - cx, py - cy), t, side


def ridge(p, line, height, windward, lee):
    """An asymmetric dune along a polyline: a long windward slope and a
    steeper lee, tapering towards both ends."""
    best = None
    total = len(line) - 1
    for i in range(total):
        d, t, side = seg_dist(p, line[i], line[i + 1])
        if best is None or d < best[0]:
            best = (d, (i + t) / total, side)
    d, along, side = best
    taper = math.sin(math.pi * min(1.0, max(0.0, along))) ** 0.6
    width = windward if side >= 0 else lee
    return height * taper * math.exp(-((d / width) ** 2))


def plan(px, py):
    """Pixel on the 2000 px layout image to plan metres."""
    s = 200.0 / 1315.0
    return ((px - 709.5) * s, (709.5 - py) * s)


LOW_DUNES = [
    [plan(517, 455), plan(500, 530), plan(482, 612)],  # west, beside the ruins
    [plan(612, 330), plan(690, 288), plan(752, 262)],  # north-west, by the shacks
]
SPAWN_RIDGE = [plan(640, 210), plan(815, 196), plan(990, 212)]
RING = (24.0, 0.0, 68.0)  # medium dune ring: centre u, v and radius
POOL = (29.0, 0.0, 22.5)  # oasis: centre u, v and mean radius
HILLS = [(-72.0, 48.0, 15.0, 12.0, 2.6), (-70.0, 0.0, 13.0, 10.0, 2.0)]  # u, v, ru, rv, height


def pool_radius(theta):
    return POOL[2] * (1 + 0.10 * math.cos(3 * theta) + 0.06 * math.cos(5 * theta + 0.6)
                      + 0.05 * math.cos(2 * theta))


def pool_d(u, v):
    du, dv = u - POOL[0], v - POOL[1]
    return math.hypot(du, dv) / pool_radius(math.atan2(dv, du))


FLAT = []  # (u, v, half_u, half_v, margin): building pads levelled to y = 0


def flat_mask(u, v):
    m = 0.0
    for cu, cv, hu, hv, margin in FLAT:
        du = max(0.0, abs(u - cu) - hu)
        dv = max(0.0, abs(abs(v) - cv) - hv)
        m = max(m, 1 - smoothstep(0.0, margin, math.hypot(du, dv)))
    return m


def horizon(u, v, out):
    """Sand beyond the invisible walls (out > 0 only, so play is untouched):
    the old berm, its crest rising and falling along the edge, and a train
    of windward dunes. The wind blows from the moon (plan west), so each dune
    has a long lit slope facing west and a shorter lee in shadow, rounded at
    the crest so the skyline rolls like wind-smoothed sand, not rock."""
    rise = smoothstep(0.0, 18.0, out)
    # Long, low-frequency swells only: wind-smoothed sand, never rocky lumps.
    swell = 1.0 + 0.3 * math.sin(u / 19.0 + 0.7) * math.cos(v / 23.0) \
        + 0.1 * math.sin((u + v) / 13.0)
    h = 7.5 * rise * swell
    phase = (u * 0.92 + 9.0 * math.sin(v / 27.0)) / 16.0
    f = phase - math.floor(phase)
    # A skewed cosine: a long windward rise and a shorter lee, but rounded at
    # both crest and trough so the 1 m terrain grid never shows a sharp edge.
    g = 0.5 * f / 0.68 if f < 0.68 else 0.5 + 0.5 * (f - 0.68) / 0.32
    wave = 0.5 - 0.5 * math.cos(2 * math.pi * g)
    amp = 2.2 * (0.6 + 0.4 * math.sin(v / 15.0 + u / 31.0))
    h += amp * wave * smoothstep(1.5, 9.0, out)
    return h


def height(u, v):
    v = abs(v)  # mirrored north and south
    h = 0.0
    # Open desert: long mirrored swells of 1-3 m and two broad hills.
    desert = smoothstep(-28.0, -42.0, u)
    swell = 1.0 + 0.9 * math.cos(2 * math.pi * (u + 100) / 46) * math.cos(2 * math.pi * v / 58) \
        + 0.5 * math.cos(2 * math.pi * v / 23 + 0.4) * math.cos(2 * math.pi * u / 31)
    h += desert * max(0.0, swell)
    for hu, hv, ru, rv, hh in HILLS:
        d = math.hypot((u - hu) / ru, (v - hv) / rv)
        h += hh * math.exp(-d * d)
    # Low dunes 3-4 m broken by gaps, and a low ridge screening each spawn.
    pv = (u, v)
    for line, hh in zip(LOW_DUNES, (3.0, 3.2)):
        h += ridge(pv, line, hh, 6.0, 3.0)
    h += ridge(pv, SPAWN_RIDGE, 1.3, 4.0, 2.5)
    # Ruins and shacks: gentle hummocks.
    h += 0.3 * (1 - desert) * (1 + math.cos(2 * math.pi * u / 17) * math.cos(2 * math.pi * v / 13))
    # Medium dunes 5-7 m in a ring east of the village, dipping behind the tower.
    du, dv = u - RING[0], v - RING[1]
    theta = math.degrees(math.atan2(dv, du))
    if du > 0:
        arc = smoothstep(78.0, 66.0, abs(theta))
        saddle = 1 - 0.55 * math.exp(-((theta / 7.0) ** 2))
        crest = 6.4 + 0.6 * math.cos(math.radians(theta) * 5)
        off = math.hypot(du, dv) - RING[2]
        width = 9.0 if off < 0 else 5.5  # gentle towards the town, steep outside
        h += arc * saddle * crest * math.exp(-((off / width) ** 2))
    # Beyond the arena the sand climbs to a berm, a horizon past the walls.
    out = max(abs(u), v) - HALF
    if out > 0.0:
        h += horizon(u, v, out)
    # The oasis basin: sand dips to a pool floor below the water.
    d = pool_d(u, v)
    basin = 1 - smoothstep(0.80, 1.14, d)
    h = h * (1 - smoothstep(1.35, 1.0, d)) - 1.2 * basin
    # Level building pads and the spawns.
    h *= 1 - flat_mask(u, v)
    for su in (4.0, 28.0):
        h *= smoothstep(6.0, 14.0, math.hypot(u - su, v - 86.0))
    return h


# --- Buildings -----------------------------------------------------------------------------

WALL_T = 0.45


SHUTTER = 0x4D6E6B  # faded teal paint, the village's one accent colour
SILL = 0xB59E7A


# Hand-laid lime-and-clay render over the adobe: warm, pale and patchy, so the
# walls catch the moon and lamplight instead of reading as dark boxes.
RENDER_TONES = (0xFFF2D8, 0xF5D29E, 0xFFE7BA, 0xE6C496)
render_rng = Rng(8123)


def wall(f, a0, b0, a1, b1, y0, y1, color, openings=(), name="wall", t=WALL_T, lintels=True,
         inside=None, skin=False):
    """A straight wall in frame f from (a0, b0) to (a1, b1). Openings are
    (centre along the wall, width, bottom, top) holes for doors and windows.
    With skin, each piece gets a thin plaster render on its outer face."""
    length = math.hypot(a1 - a0, b1 - b0)
    ua, ub = (a1 - a0) / length, (b1 - b0) / length
    yaw = math.atan2(ub, ua)  # wall runs along its local +a
    oa, ob = -ub, ua  # outward normal (away from inside)
    if inside is not None:
        ma, mb = (a0 + a1) / 2, (b0 + b1) / 2
        if (ma - inside[0]) * oa + (mb - inside[1]) * ob < 0:
            oa, ob = -oa, -ob

    def piece(s0, s1, lo, hi):
        if s1 - s0 < 0.05 or hi - lo < 0.05:
            return
        m = (s0 + s1) / 2
        a, b = a0 + ua * m, b0 + ub * m
        x, z = f.at(a, b)
        solid(name, (x, f.y + (lo + hi) / 2, z), (s1 - s0, hi - lo, t), color, f.rot(yaw_q(-yaw)))
        # Faded zinc and driftwood catch the moon even at grazing angles.
        # Clad each solid panel independently to leave window/door cuts open.
        if color in (PLANKS, IRON):
            zinc = color == IRON
            off = t / 2 + 0.008
            width = s1 - s0
            fdeco(f, "box", a + oa * off, (lo + hi) / 2, b + ob * off,
                  (width, hi - lo, 0.013), 0xD4D4C4 if zinc else 0xD4B084,
                  0.62 if zinc else 0.89, 0.06 if zinc else 0., local=yaw_q(-yaw),
                  texture="metal_shutter" if zinc else "planks",
                  repeats=(width / 1.65, (hi - lo) / 2.8, 0.01))
            if zinc and hi > 0.4:
                # Pressed corrugations: pale crowns standing proud of the
                # sheet, so each tin wall carries vertical moonlit ribs and
                # dark grooves at range; every fifth sheet edge rusted.
                n = int(width / 0.26)
                lo3 = max(lo, -0.1)
                for k in range(n):
                    s2 = s0 + (k + 0.5) * width / n
                    ra, rb = a0 + ua * s2 + oa * (off + 0.03), b0 + ub * s2 + ob * (off + 0.03)
                    fdeco(f, "box", ra, (lo3 + hi) / 2, rb, (0.06, hi - lo3, 0.035),
                          0xC9CCC4 if k % 5 else 0xA88466, 0.55, 0.05, local=yaw_q(-yaw))
        if skin:
            lo2 = max(lo, -0.05)
            off = t / 2 + 0.006
            w = s1 - s0 + (0.02 if s0 < 0.01 or s1 > length - 0.01 else 0.0)
            fdeco(f, "box", a + oa * off, (lo2 + hi) / 2, b + ob * off, (w, hi - lo2, 0.012),
                  RENDER_TONES[int(render_rng(0, 3.99))], 0.96, local=yaw_q(-yaw),
                  texture="plaster", repeats=(w / 2.6, (hi - lo2) / 2.6, 0.01))

    cuts = sorted(openings)
    s = 0.0
    for centre, width, lo, hi in cuts:
        piece(s, centre - width / 2, y0, y1)
        piece(centre - width / 2, centre + width / 2, y0, lo)
        piece(centre - width / 2, centre + width / 2, hi, y1)
        if lintels:
            a, b = a0 + ua * centre, b0 + ub * centre
            for side in (-1, 1):
                na, nb = -ub * side * (t / 2 + 0.03), ua * side * (t / 2 + 0.03)
                fdeco(f, "box", a + na, hi + 0.09, b + nb, (width + 0.5, 0.18, 0.08), TIMBER,
                      local=yaw_q(-yaw))
            if inside is not None and lo > 0.5:
                # A window: a stone sill and a pair of weathered shutters
                # folded back flat against the outer face.
                fdeco(f, "box", a, lo - 0.04, b, (width + 0.24, 0.08, t + 0.14), SILL, 0.95,
                      local=yaw_q(-yaw))
                na, nb = -ub * (t / 2 + 0.03), ua * (t / 2 + 0.03)
                if (a + na - inside[0]) * na + (b + nb - inside[1]) * nb < 0:
                    na, nb = -na, -nb
                for side in (-1, 1):
                    sa = a + na + ua * side * (width / 2 + 0.3)
                    sb = b + nb + ub * side * (width / 2 + 0.3)
                    fdeco(f, "box", sa, (lo + hi) / 2, sb, (0.52, hi - lo + 0.06, 0.04), SHUTTER, 0.9,
                          local=yaw_q(-yaw))
                    for yy in (lo + 0.2, hi - 0.2):
                        fdeco(f, "box", sa + na * 0.4, yy, sb + nb * 0.4, (0.54, 0.05, 0.05), TIMBER, 0.95,
                              local=yaw_q(-yaw))
        s = centre + width / 2
    piece(s, length, y0, y1)


def house(u, v, lu, lv, h, color, doors, windows, collapsed=False, lamp=False, glow=False):
    """An adobe house on plan centre (u, v), lu x lv metres, h tall. Doors and
    windows name a side (W, E, N, S on the plan) and an offset along it."""
    x, z = world(u, v)
    f = Frame(x, z)
    sx, sz = lv / 2, lu / 2  # half sizes along world x and z
    FLAT.append((u, abs(v), lu / 2, lv / 2, 3.0))
    # Plan W (towards the pool) is world +z; plan N is world -x.
    sides = {
        "W": (-sx, sz, sx, sz),
        "E": (sx, -sz, -sx, -sz),
        "N": (-sx, -sz, -sx, sz),
        "S": (sx, sz, sx, -sz),
    }
    holes = {k: [] for k in sides}
    for side, off in doors:
        holes[side].append((off, 1.25, -0.5, 2.25))
    for side, off in windows:
        holes[side].append((off, 0.95, 1.15, 2.1))
    for k, (a0, b0, a1, b1) in sides.items():
        length = math.hypot(a1 - a0, b1 - b0)
        holes_k = [(length / 2 + o, w, lo, hi) for o, w, lo, hi in holes[k]]
        wall(f, a0, b0, a1, b1, -0.5, h, color, holes_k, inside=(0.0, 0.0), skin=True)
    # Floor of packed earth, and a roof slab with a parapet and beam ends.
    fbox(f, "floor", 0, -0.05, 0, lv - 0.2, 0.1, lu - 0.2, SANDSTONE)
    roof_y = h - 0.15
    if collapsed:
        # Half the roof has fallen in; its timbers and earth lie inside.
        fbox(f, "roof", -lv / 4, roof_y, 0, lv / 2, 0.3, lu, color)
        for i, (a, b, tilt) in enumerate(((lv * 0.15, -lu * 0.2, 0.5), (lv * 0.3, lu * 0.15, -0.4),
                                          (lv * 0.22, lu * 0.32, 0.25))):
            fdeco(f, "cylinder", a, 0.5 + 0.3 * i, b, (0.18, lu * 0.6, 0.18), TIMBER, 0.95,
                  local=q_mul(axis_q((1, 0, 0), math.pi / 2), axis_q((0, 0, 1), tilt)))
        fbox(f, "stone", lv * 0.22, 0.3, 0, lv * 0.35, 0.6, lu * 0.5, ADOBE_OLD)
    else:
        fbox(f, "roof", 0, roof_y, 0, lv, 0.3, lu, color)
    for a0, b0, a1, b1 in sides.values():
        if collapsed and max(a0, a1) > 0.1 and min(a0, a1) > -0.1:
            continue
        wall(f, a0, b0, a1, b1, h, h + 0.55, color, name="parapet", lintels=False, inside=(0.0, 0.0),
             skin=True)
    # An irregular, hand-built roofline: the parapet steps up at the corners
    # and over the door bays in thick plaster merlons, every top worn round
    # by rain so the skyline is soft and uneven rather than a ruled line.
    pr = Rng(int(u * 31 + abs(v) * 7 + h * 11))
    pt = WALL_T + 0.06
    for k, (a0, b0, a1, b1) in sides.items():
        if collapsed and max(a0, a1) > 0.1 and min(a0, a1) > -0.1:
            continue
        length = math.hypot(a1 - a0, b1 - b0)
        ua, ub = (a1 - a0) / length, (b1 - b0) / length
        q = yaw_q(-math.atan2(ub, ua))
        steps = [(pr(0.5, 0.8), pr(1.1, 1.7), pr(0.32, 0.55)),
                 (length - pr(0.5, 0.8), pr(1.1, 1.7), pr(0.32, 0.55))]
        if length > 9 and pr() < 0.8:
            steps.append((length * pr(0.35, 0.65), pr(1.6, 2.6), pr(0.22, 0.4)))
        for s, w, rise in steps:
            s = min(max(s, w / 2 - 0.05), length - w / 2 + 0.05)
            a, b = a0 + ua * s, b0 + ub * s
            top = h + 0.55 + rise
            fdeco(f, "box", a, (h + 0.5 + top) / 2, b, (w, top - h - 0.5, pt), RENDER_TONES[int(pr(0, 3.99))],
                  0.96, local=q, texture="plaster", repeats=(w / 2.6, 0.3, pt / 2.6))
            fdeco(f, "sphere", a, top - 0.02, b, (w + 0.04, 0.2, pt + 0.04), RENDER_TONES[int(pr(0, 3.99))],
                  0.97, local=q)
        # Rounded coping between the steps: long, low plaster pillows.
        n = max(2, int(length / 3.2))
        for i in range(n):
            s = length * (i + 0.5) / n + pr(-0.3, 0.3)
            a, b = a0 + ua * s, b0 + ub * s
            fdeco(f, "sphere", a, h + 0.55, b, (length / n + 0.5, pr(0.16, 0.26), pt + 0.03),
                  RENDER_TONES[int(pr(0, 3.99))], 0.97, local=q)
    # Vigas: rough-hewn roof beams poking well out of the long walls under
    # the parapet, uneven in length, girth and droop, each throwing its own
    # small moon shadow down the plaster.
    for k in ("W", "E"):
        a0, b0, a1, b1 = sides[k]
        n = max(4, int(lv / 1.15))
        out = 1 if b0 > 0 else -1
        for i in range(n):
            a = a0 + (a1 - a0) * (i + 0.5 + pr(-0.12, 0.12)) / n
            ln, d = pr(0.52, 0.76), pr(0.17, 0.25)
            fdeco(f, "cylinder", a, h - 0.42 + pr(-0.012, 0.012), b0 + out * (WALL_T / 2 + ln / 2 - 0.12),
                  (d, ln, d), (TIMBER, 0x4A3524, 0x352518)[i % 3], 0.95,
                  local=axis_q((1, 0, 0), math.pi / 2 + out * pr(-0.025, 0.025)),
                  texture="wood", repeats=(0.3, ln / 1.5, 0.3))
    # Weathering: a darker plinth band of splashed earth.
    for k, (a0, b0, a1, b1) in sides.items():
        a, b = (a0 + a1) / 2, (b0 + b1) / 2
        along_a = abs(a1 - a0) > 0.1
        size = (abs(a1 - a0) + 0.1, 0.5, 0.04) if along_a else (0.04, 0.5, abs(b1 - b0) + 0.1)
        na = 0 if along_a else (WALL_T / 2 + 0.01) * (1 if a > 0 else -1)
        nb = (WALL_T / 2 + 0.01) * (1 if b > 0 else -1) if along_a else 0
        fdeco(f, "box", a + na, 0.25, b + nb, size, ADOBE_OLD, 0.98, opacity=0.55)
    # Canales: timber rain spouts through the parapet, each with a dark streak below.
    a0, b0, a1, b1 = sides["W"]
    out = 1 if b0 > 0 else -1
    for t in (0.22, 0.78):
        a = a0 + (a1 - a0) * t
        fdeco(f, "box", a, h + 0.05, b0 + out * (WALL_T / 2 + 0.3), (0.22, 0.16, 0.7), TIMBER, 0.95)
        fdeco(f, "box", a, h - 1.0, b0 + out * (WALL_T / 2 + 0.012), (0.3, 1.9, 0.02), ADOBE_OLD, 0.98,
              opacity=0.5)
    if glow:
        # Set-back drying rooms step up from the parapet. Seal the volume
        # above the intact slab so sight lines agree with the silhouette.
        a, b = (-1.6 if h > 4 else 1.3), -1.1
        rise = 3.2 if h > 4 else 2.25
        w = 6.4 if h > 4 else 5.2
        fbox(f, "wall", a, h + rise/2, b, w, rise, 4.8, color, collision_only=True)
        fdeco(f, "box", a, h + rise/2, b, (w, rise, 4.8), color,
              texture="plaster", repeats=(w/2.6, rise/2.6, 1.85))
        fdeco(f, "box", a, h + rise, b, (w+.24,.18,5.04), ADOBE_LIGHT,
              texture="plaster", repeats=(2.5,.1,2))
        for i in range(-4, 5):
            fdeco(f, "box", a+i*w/10, h+rise-.23, b+2.55, (.13,.15,.46), TIMBER)
        for side in (-1, 1):
            for i in (-1,0,1):
                cx, cy = a + i*w/4.2, h+rise-.98
                fdeco(f, "box", cx, cy, b+side*2.42, (.78,1.04,.06), TIMBER)
                if i != side:
                    fdeco(f, "box", cx, cy, b+side*2.46, (.61,.88,.04), 0xF5A563,
                          emissive=[GLOW*.72,GLOW*.29,GLOW*.064])
                for dx in (-.17,0,.17):
                    fdeco(f, "box", cx+dx, cy, b+side*2.5, (.048,.92,.065), TIMBER)
                fdeco(f, "box", cx, cy-.52, b+side*2.51, (.97,.13,.32), ADOBE_OLD)
    # Clay water jars beside the pool-side door.
    side, off = doors[0]
    da0, db0, da1, db1 = sides[side]
    dl = math.hypot(da1 - da0, db1 - db0)
    for dt, s in ((1.4, 0.62), (1.95, 0.5)):
        tt = (dl / 2 + off + dt) / dl
        a, b = da0 + (da1 - da0) * tt, db0 + (db1 - db0) * tt
        jo = (WALL_T / 2 + 0.4) * (1 if b > 0 else -1)
        fdeco(f, "sphere", a, s * 0.45, b + jo, (s, s * 0.95, s), 0x9A5E3A, 0.85)
        fdeco(f, "cylinder", a, s * 0.95, b + jo, (s * 0.42, 0.12, s * 0.42), 0x7E4A2C, 0.85)
    if glow:
        # Warm lamplight inside, spilling out of the doors and windows.
        gx, gz = f.at(0.0, 0.0)
        deco("box", (gx, h - 0.55, gz), (0.2, 0.28, 0.2), 0xFFC27A, 0.4, 0.0, emissive=[3.0 * GLOW, 1.55 * GLOW, 0.5 * GLOW])
        lights.append({"pos": [r4(gx), r4(h - 0.8), r4(gz)], "color": [1.0, 0.66, 0.36],
                       "intensity": 7000.0 * LUMENS, "range": 12.0, "radius": 0.1})
    if lamp:
        # A lantern on a bracket above the pool-side door.
        side, off = doors[0]
        a0, b0, a1, b1 = sides[side]
        length = math.hypot(a1 - a0, b1 - b0)
        t = (length / 2 + off) / length
        a, b = a0 + (a1 - a0) * t, b0 + (b1 - b0) * t
        out = (WALL_T / 2 + 0.25) * (1 if b > 0 else -1)
        x2, z2 = f.at(a, b + out)
        x3, z3 = f.at(a, b + out * 0.5)
        deco("box", (x3, 2.98, z3), (0.06, 0.06, abs(out) + 0.1), TIMBER, 0.95)
        deco("box", (x2, 2.75, z2), (0.2, 0.3, 0.2), 0xFFC27A, 0.4, 0.0,
             emissive=[6.0 * GLOW, 3.1 * GLOW, 1.1 * GLOW])
        deco("box", (x2, 2.93, z2), (0.27, 0.05, 0.27), 0x2A2420, 0.6, 0.6)  # lantern cap
        # The light hangs just off the plaster, at the glass, so it rakes
        # along the wall: a hot fan round the door that falls away across
        # the render and picks out every viga, sill and shutter edge.
        x4, z4 = f.at(a, b + (WALL_T / 2 + 0.3) * (1 if b > 0 else -1))
        lights.append({"pos": [r4(x4), 2.82, r4(z4)],
                       "color": [1.0, 0.68, 0.38], "intensity": 17000.0 * LUMENS, "range": 25.0,
                       "radius": 0.08})
        # Bracket hardware: an iron hook and a soot bloom on the plaster above.
        x5, z5 = f.at(a, b + (WALL_T / 2 + 0.022) * (1 if b > 0 else -1))
        deco("box", (x5, 3.25, z5), (0.55, 0.6, 0.012), 0x3A2E24, 0.98, 0.0, f.rot(), opacity=0.45)


def shack(u, v, lu, lv, yaw_deg, door_side=1):
    x, z = world(u, v)
    f = Frame(x, z, math.radians(yaw_deg))
    FLAT.append((u, abs(v), lu / 2 + 1, lv / 2 + 1, 2.0))
    sa, sb = lv / 2, lu / 2
    front, back = 2.45, 2.1
    # Plank walls with a doorway and a window gap; tin patches on one side.
    door = [(sa, 1.1, -0.5, 2.0)]
    wall(f, -sa, sb * door_side, sa, sb * door_side, -0.5, front, PLANKS, door, t=0.12, inside=(0., 0.))
    wall(f, sa, -sb * door_side, -sa, -sb * door_side, -0.5, back, IRON, [(sa * 0.7, 0.9, 1.1, 1.8)],
         t=0.08, lintels=False, inside=(0., 0.))
    for a in (-sa, sa):
        wall(f, a, -sb, a, sb, -0.5, back, PLANKS if a < 0 else IRON, t=0.1, lintels=False, inside=(0., 0.))
    # A corrugated iron roof pitched front to back, with an overhang.
    tilt = math.atan2(front - back, lu) * door_side
    fbox(f, "roof", 0, (front + back) / 2 + 0.06, 0, lv + 0.5, 0.06, lu + 0.7, IRON)
    solids[-1]["rot"] = f.rot(axis_q((1, 0, 0), tilt))
    # Corrugation ribs on the exposed upper side, and a storm lamp under the eave.
    for rib in range(-10, 11):
        fdeco(f, "box", rib * sa / 10, (front + back) / 2 + 0.085, 0,
              (0.065, 0.06, lu + 0.68), 0xD6D2C4, 0.5, 0.06, local=axis_q((1, 0, 0), tilt))
    x, z = f.at(-sa * 0.63, sb * door_side + 0.23 * door_side)
    deco("cylinder", (x, 2.03, z), (0.19, 0.23, 0.19), 0xFFC67F, emissive=[46., 23., 9.])
    deco("cylinder", (x, 2.17, z), (0.31, 0.06, 0.31), 0x453A2F)
    lights.append({"pos": [r4(x), 2.02, r4(z + door_side * 0.4)], "color": [1., 0.65, 0.32],
                   "intensity": 1430000., "range": 15., "radius": 0.12})
    # Rust streaks and a stone weighting the roof sheet.
    for i in range(3):
        fdeco(f, "box", -sa + (i + 0.6) * lv / 3.5, back - 0.55, -sb * door_side - 0.07 * door_side,
              (0.25, 0.9, 0.02), 0x7A3E22, 0.95, opacity=0.6)
    fdeco(f, "sphere", sa * 0.4, front + 0.08, 0, (0.35, 0.22, 0.3), SANDSTONE, 0.95)
    ds = door_side
    r = Rng(int(abs(u) * 97 + abs(v) * 13 + lu * 7))
    roof_q = axis_q((1, 0, 0), tilt)
    mid = (front + back) / 2 + 0.06

    def on_roof(a, dy, b):
        p = q_rot(roof_q, (a, dy, b))
        return p[0], mid + p[1], p[2]

    # Patchwork sheets over the ribs: one rusted through, one faded blue-grey,
    # their corrugations running with the fall of the roof.
    for a, w, tone in ((-sa * 0.45, 1.3, 0x7A4428), (sa * 0.5, 1.1, 0x5E6C72)):
        b = r(-0.3, 0.3) * sb
        pa, py, pb = on_roof(a, 0.06, b)
        fdeco(f, "box", pa, py, pb, (w, 0.012, lu * r(0.45, 0.6)), tone, 0.8, 0.4, local=roof_q,
              texture="metal_shutter", repeats=(w / 0.9, 0.01, lu * 0.25))
    # Drip edges along both eaves, and a weathered ridge flashing.
    for eb in (-1, 1):
        pa, py, pb = on_roof(0, 0.0, eb * (lu + 0.7) / 2)
        fdeco(f, "box", pa, py - 0.04, pb, (lv + 0.55, 0.1, 0.05), 0x3A3634, 0.7, 0.55, local=roof_q)
    # A worn tyre and two stones holding the sheets down against the wind.
    pa, py, pb = on_roof(-sa * 0.15, 0.13, sb * 0.3)
    fdeco(f, "cylinder", pa, py, pb, (0.62, 0.18, 0.62), 0x181513, 0.95, local=roof_q)
    for a in (sa * 0.75, -sa * 0.8):
        pa, py, pb = on_roof(a, 0.13, r(-0.6, 0.6) * sb)
        fdeco(f, "sphere", pa, py, pb, (0.3, 0.18, 0.26), 0xA89676, 0.95, local=roof_q)
    # Timber corner posts and a cap board on the raised plank front.
    for a in (-sa, sa):
        for b in (-sb, sb):
            fdeco(f, "box", a + 0.04 * (1 if a > 0 else -1), (front if b * ds > 0 else back) / 2 - 0.2,
                  b + 0.04 * (1 if b > 0 else -1), (0.12, (front if b * ds > 0 else back) + 0.4, 0.12),
                  TIMBER, 0.95)
    fdeco(f, "box", 0, front + 0.03, sb * ds, (lv + 0.22, 0.07, 0.2), TIMBER, 0.95)
    # Battens over the board joints of the plank front, skipping the doorway.
    for i in range(-5, 6):
        a = i * sa / 5.5
        if abs(a) < 0.72:
            continue
        fdeco(f, "box", a, front / 2 - 0.25, ds * (sb + 0.075), (0.07, front + 0.4, 0.03), 0x2E2116, 0.95)
    # The door leaf, swung right back flat against the front wall, ajar on a
    # leather hinge; a tin sign and a hook board beside it.
    fdeco(f, "box", -1.15, 0.98, ds * (sb + 0.1), (1.0, 1.95, 0.04), 0x5A4030, 0.92,
          texture="planks", repeats=(0.5, 1.0, 0.02))
    fdeco(f, "box", -1.15, 1.6, ds * (sb + 0.125), (0.95, 0.08, 0.02), TIMBER, 0.95)
    fdeco(f, "box", -1.15, 0.45, ds * (sb + 0.125), (0.95, 0.08, 0.02), TIMBER, 0.95)
    fdeco(f, "box", sa * 0.62, 1.55, ds * (sb + 0.08), (0.55, 0.36, 0.015), 0x6F7A6A, 0.7, 0.45,
          local=axis_q((0, 0, 1), 0.06))
    # Corrugated sheet skin on the tin walls, the back window framed in timber
    # with a slatted vent under the high eave.
    # Weathered galvanised grey, pale enough to catch the moon from across
    # the map instead of reading as a dark box.
    # Stop the galvanised skirt at the sill, leaving the firing gap open.
    fdeco(f, "box", 0, 0.55, -ds * (sb + 0.055), (lv - 0.1, 1.05, 0.012), 0xA9ADAA, 0.72,
          0.06, texture="metal_shutter", repeats=(lv / 0.8, 1.1, 0.01))
    fdeco(f, "box", sa + 0.065, back / 2 - 0.25, 0, (0.012, back - 0.55, lu - 0.1), 0x9DA3A2, 0.72, 0.06,
          texture="metal_shutter", repeats=(0.01, 1.6, lu / 0.8))
    # The roof's own corrugated sheet, its ribs running down the fall.
    pa, py, pb = on_roof(0, 0.04, 0)
    fdeco(f, "box", pa, py, pb, (lv + 0.48, 0.012, lu + 0.66), 0xA3A6A2, 0.6, 0.08, local=roof_q,
          texture="metal_shutter", repeats=((lv + 0.48) / 0.7, 0.01, 1.0))
    wa = sa - sa * 0.7
    for y, sz in ((1.1, (1.1, 0.08, 0.08)), (1.8, (1.1, 0.08, 0.08))):
        fdeco(f, "box", wa, y, -ds * (sb + 0.08), sz, TIMBER, 0.95)
    for da in (-0.5, 0.5):
        fdeco(f, "box", wa + da, 1.45, -ds * (sb + 0.08), (0.08, 0.78, 0.08), TIMBER, 0.95)
    gap_lo, gap_hi = back, on_roof(0, 0.0, -sb * ds)[1]
    if gap_hi - gap_lo > 0.12:
        for i in range(-7, 8):
            fdeco(f, "box", i * sa / 7.5, (gap_lo + gap_hi) / 2, -ds * sb, (0.05, gap_hi - gap_lo, 0.04),
                  TIMBER, 0.95)
    # Use and neglect at the threshold: a jerrycan, a dented bucket, a coil
    # of wire and sand drifted against the tin.
    ja, jb = sa * 0.55, ds * (sb + 0.45)
    fdeco(f, "box", ja, 0.22, jb, (0.34, 0.46, 0.17), 0x4A5236, 0.6, 0.3, local=yaw_q(0.3))
    fdeco(f, "cylinder", ja + 0.45, 0.15, jb + 0.1 * ds, (0.3, 0.3, 0.3), 0x6A6E6C, 0.6, 0.5)
    fdeco(f, "cylinder", -sa - 0.5, 0.05, -sb * 0.4, (0.55, 0.07, 0.55), 0x3E3A36, 0.6, 0.6,
          local=axis_q((1, 0, 0), 0.15))
    fdeco(f, "sphere", 0, -0.12, -ds * (sb + 0.4), (lv * 0.9, 0.55, 1.1), 0xB59E80, 0.98)
    fdeco(f, "sphere", sa + 0.35, -0.12, 0, (0.9, 0.45, lu * 0.8), 0xB59E80, 0.98)


def ruin(u, v, arms, yaw_deg, seed):
    """An L of crumbling adobe walls with stepped, eroded tops."""
    x, z = world(u, v)
    f = Frame(x, z, math.radians(yaw_deg), height(u, v) - 0.1)
    rnd = seed
    for (a0, b0, a1, b1, top) in arms:
        length = math.hypot(a1 - a0, b1 - b0)
        n = max(2, int(length / 1.1))
        ruin_footing(f, a0, b0, a1, b1, seed + n)
        for i in range(n):
            rnd = (rnd * 1103515245 + 12345) % 2 ** 31
            hgt = top * (0.45 + 0.55 * ((rnd >> 8) % 1000) / 1000)
            t0, t1 = i / n, (i + 1) / n
            wall(f, a0 + (a1 - a0) * t0, b0 + (b1 - b0) * t0, a0 + (a1 - a0) * t1,
                 b0 + (b1 - b0) * t1, -0.5, hgt, ADOBE_OLD, t=0.55, lintels=False)
            # Erosion: rain-rounded crumbs on the stepped top, exposed brick
            # courses where the plaster has sloughed off, and a sand drift
            # banked against the foot of the wall.
            ma, mb = a0 + (a1 - a0) * (t0 + t1) / 2, b0 + (b1 - b0) * (t0 + t1) / 2
            seg = length / n
            yaw = -math.atan2(b1 - b0, a1 - a0)
            rr = Rng(rnd)
            for k in range(2):
                fdeco(f, "box", ma + (a1 - a0) / length * rr(-0.3, 0.3) * seg, hgt + 0.04,
                      mb + (b1 - b0) / length * rr(-0.3, 0.3) * seg, (rr(0.25, 0.5), rr(0.1, 0.18), 0.4),
                      0x9C8462, 0.98, local=q_mul(yaw_q(yaw), axis_q((1, 0, 0), rr(-0.4, 0.4))),
                      texture="plaster", repeats=(0.2, 0.08, 0.2))
            na, nb = -(b1 - b0) / length, (a1 - a0) / length
            for side in (-1, 1):
                if rr() < 0.55:
                    fdeco(f, "box", ma + na * side * 0.285, rr(0.5, hgt - 0.4), mb + nb * side * 0.285,
                          (seg * rr(0.3, 0.6), rr(0.35, 0.6), 0.02), 0x8A6A4C, 0.98, local=yaw_q(yaw),
                          texture="brick", repeats=(0.35, 0.25, 0.02))
                fdeco(f, "sphere", ma + na * side * 0.55, -0.12, mb + nb * side * 0.55,
                      (seg * 1.3, rr(0.5, 0.9), 1.1), 0x786449, 0.98, local=yaw_q(yaw))
            ruin_detail(f, a0, b0, a1, b1, t0, t1, hgt, prev if i else None, Rng(rnd + 7))
            prev = hgt
    rubble(f, 1.5, 1.2, seed)


def ruin_footing(f, a0, b0, a1, b1, seed):
    """A course of rough fieldstone stepping out along the foot of a ruin
    arm (#793), one long block so the arm's detail stays within budget."""
    length = math.hypot(a1 - a0, b1 - b0)
    r = Rng(seed)
    fdeco(f, "box", (a0 + a1) / 2, 0.095, (b0 + b1) / 2, (length + 0.1, r(0.55, 0.7), 0.78), 0xC6AA86, 0.97,
          local=yaw_q(-math.atan2(b1 - b0, a1 - a0)), texture="sandstone", repeats=(length * 0.5, 0.2, 0.3))


def ruin_detail(f, a0, b0, a1, b1, t0, t1, hgt, prev, r):
    """Close-up detail on one stepped ruin segment (#793): toothed brick
    where the top steps down, the putlog sockets of the old scaffolding and
    a settlement crack."""
    length = math.hypot(a1 - a0, b1 - b0)
    ua, ub = (a1 - a0) / length, (b1 - b0) / length
    na, nb = -ub, ua
    seg = length * (t1 - t0)
    ma, mb = a0 + (a1 - a0) * (t0 + t1) / 2, b0 + (b1 - b0) * (t0 + t1) / 2
    yaw = -math.atan2(ub, ua)
    face = 0.275  # half the ruin's wall thickness
    # Toothed brick at a step: courses staircase down from the taller
    # neighbour onto this segment's top (or from this one onto it).
    if prev is not None and abs(prev - hgt) > 0.3:
        ja, jb = a0 + (a1 - a0) * t0, b0 + (b1 - b0) * t0
        low, drop = min(prev, hgt), abs(prev - hgt)
        d = 1 if prev > hgt else -1  # towards the lower segment
        for j in range(2):
            hb = drop * (0.7 - 0.35 * j) + r(-0.05, 0.05)
            s = d * (0.12 + 0.24 * j)
            fdeco(f, "box", ja + ua * s, low + hb / 2 - 0.02, jb + ub * s, (0.24, hb, 0.5 - 0.06 * j),
                  0x8A6A4C, 0.98, local=q_mul(yaw_q(yaw), axis_q((0, 0, 1), r(-0.05, 0.05))),
                  texture="brick", repeats=(0.14, hb * 0.5, 0.3))
    # A putlog hole where a scaffold beam passed right through the wall: one
    # dark block a hair thicker than the wall shows as a socket on both faces.
    if hgt > 1.6:
        s = r(-0.25, 0.25) * seg
        fdeco(f, "box", ma + ua * s, 1.45, mb + ub * s, (0.14, 0.13, 2 * face + 0.02), 0x1E1812, 0.99,
              local=yaw_q(yaw))
    # One settlement crack zigzagging down from the top, thinning as it goes.
    side = 1 if r() < 0.5 else -1
    piece = r(0.5, min(1.1, hgt * 0.6)) / 2
    s, y = r(-0.3, 0.3) * seg, hgt - 0.02
    lean = r(-0.35, 0.35)
    for k in range(2):
        th = lean + (0.35 if k % 2 else -0.35) * (1 if lean < 0 else -1) + r(-0.15, 0.15)
        ds, dy = math.sin(th) * piece, -math.cos(th) * piece
        s2 = max(-seg / 2 + 0.05, min(seg / 2 - 0.05, s + ds / 2))
        fdeco(f, "box", ma + ua * s2 + na * side * (face + 0.006), y + dy / 2,
              mb + ub * s2 + nb * side * (face + 0.006), (0.015 - 0.006 * k, piece + 0.01, 0.012), 0x534031,
              0.99, local=q_mul(yaw_q(yaw), axis_q((0, 0, 1), th)))
        s, y = s + ds, y + dy


def rubble(f, a, b, seed, n=7):
    # In the open lane the same low hard cover is a weathered outcrop.
    # Retain the whole collision box, covering its corners with stone.
    if f.z > 18:
        # The hard box is collision only; a weathered, rounded sandstone
        # outcrop (a domed core, split shoulders and fallen spalls) sits over
        # it so the stone, not a tiled slab, is what the player sees and hits.
        fbox(f, "stone", a, 0.2, b, 2.0, 0.5, 1.6, SANDSTONE, collision_only=True)
        stone_cover(f, a, b, seed, (0xB49B7C, 0xA08A70, 0xC4AC8C))
        # Half sanded over: a rounded drift hump over the low cover, so in the
        # open lane it reads as a wind-buried rock knoll, with only the
        # stone's crown and a single scanned rock edge breaking the sand,
        # instead of a dark slab lying on the dunes.
        fdeco(f, "sphere", a, 0.03, b, (2.36, 0.84, 1.96), 0xD3BD9A, 0.98,
              local=yaw_q(0.2), texture="sand", repeats=(0.6, 0.18, 0.5))
        rng = Rng(349 * seed)
        side = 1 if seed % 2 else -1
        x, z = f.at(a + side * 0.4, b + rng(-0.2, 0.2))
        slope = axis_q((0, 0, 1), -side * rng(0.18, 0.3))
        scenery.append({"name": "rock", "pos": [r4(x), r4(f.y - 0.3), r4(z)],
                        "rot": f.rot(q_mul(yaw_q(rng(-0.33, 0.33)), slope)), "scale": [6.4, 3.6, 5.0]})
        return
    rnd = seed
    for i in range(n):
        rnd = (rnd * 1103515245 + 12345) % 2 ** 31
        da = ((rnd >> 4) % 200) / 100 - 1
        db = ((rnd >> 12) % 200) / 100 - 1
        s = 0.25 + ((rnd >> 20) % 50) / 100
        fdeco(f, "box", a + da * 1.4, s * 0.3, b + db * 1.4, (s * 1.3, s * 0.6, s),
              0xB49A7A if i % 2 else 0xC9B497, 0.97,
              local=q_mul(yaw_q(rnd % 7), axis_q((1, 0, 0), 0.25 * da)),
              texture="plaster" if i % 2 else "sandstone", repeats=(s * 0.65, s * 0.3, s * 0.5))
    fbox(f, "stone", a, 0.2, b, 2.0, 0.5, 1.6, SANDSTONE, collision_only=True)
    # A collapsed footing: a hump of slumped mud brick and fieldstone over
    # the hidden collision box, sand drifted round its foot.
    stone_cover(f, a, b, seed, (0xA88E70, 0x96806A, 0xB69C7C))
    fdeco(f, "sphere", a, 0.042, b, (2.92, 0.84, 2.44), 0xE2CCAF,
          texture="sand", repeats=(0.6, 0.18, 0.5))
    # Mud bricks spilled from the heap, and sand drifted against its lee.
    r = Rng(seed * 7 + 3)
    for i in range(6):
        fdeco(f, "box", a + r(-2.4, 2.4), 0.06, b + r(-2.0, 2.0), (0.38, 0.1, 0.2), 0xB08E6C, 0.97,
              local=q_mul(yaw_q(r(0, 3.1)), axis_q((1, 0, 0), r(-0.3, 0.3))),
              texture="plaster", repeats=(0.2, 0.06, 0.1))
    # Tumbled adobe coping stones lodged on the hump.
    for i in range(5):
        fdeco(f, "box", a + r(-0.7, 0.7), r(0.5, 0.6), b + r(-0.5, 0.5),
              (r(0.27, 0.61), r(0.12, 0.26), r(0.27, 0.52)), 0xBC9969, 0.97,
              local=q_mul(yaw_q(r(0, 3)), axis_q((1, 0, 0), r(-0.58, 0.58))),
              texture="sandstone", repeats=(0.2, 0.1, 0.2))


def stone_cover(f, a, b, seed, tones):
    """Visible stone over a collision-only 2.0 x 0.5 x 1.6 rubble box (centre
    y 0.2): a fill block just inside the box, then rounded, tilted lumps over
    its corners and crown that break the square top and outline without
    standing more than a hand's width proud of the collision."""
    r = Rng(seed * 13 + 5)
    fdeco(f, "box", a, 0.11, b, (1.86, 0.44, 1.45), tones[1], 0.96,
          local=yaw_q(r(-0.04, 0.04)), texture="concrete", repeats=(0.45, 0.12, 0.36))
    for da, db in ((-1, -1), (1, -1), (-1, 1), (1, 1), (0, 0)):
        big = da == 0
        size = (r(1.6, 1.8), r(0.9, 0.98), r(1.3, 1.45)) if big else (r(0.90, 1.04), r(0.74, 0.8), r(0.78, 0.91))
        fdeco(f, "sphere", a + da * r(0.43, 0.5), r(0.04, 0.08) if big else r(0.06, 0.1), b + db * r(0.3, 0.34),
              size, tones[int(r(0, 2.99))], 0.96,
              local=q_mul(yaw_q(r(0, 6.3)), axis_q((1, 0, 0), r(-0.14, 0.14))),
              texture="concrete", repeats=(size[0] * 0.3, size[1] * 0.3, size[2] * 0.3))
    for i in range(3):  # frost-split spalls leaning on the flanks
        ang = r(0, 6.3)
        ca, cb = math.cos(ang), math.sin(ang)
        fdeco(f, "box", a + ca * 1.02, 0.1, b + cb * 0.84, (r(0.45, 0.75), 0.12, r(0.35, 0.55)), tones[i], 0.96,
              local=q_mul(yaw_q(-ang), axis_q((0, 0, 1), -0.55)), texture="concrete", repeats=(0.2, 0.05, 0.15))
    for i in range(3):  # gravel shed at the foot
        ang = r(0, 6.3)
        s = r(0.12, 0.22)
        fdeco(f, "sphere", a + math.cos(ang) * r(1.2, 1.6), 0.0, b + math.sin(ang) * r(1.0, 1.35),
              (s * 1.5, s * 0.7, s), tones[(i + 1) % 3], 0.96, local=yaw_q(r(0, 6.3)))


def wreck(u, v, yaw_deg):
    """A burnt-out car, stripped of wheels and half buried on its sand drift."""
    x, z = world(u, v)
    f = Frame(x, z, math.radians(yaw_deg), height(u, v) - 0.12)
    # Collision is unchanged: the same two boxes, now collision only, with a
    # shaped car shell built over them (front at -b): a rounded tub, a long
    # low bonnet, a raked windscreen frame, a caved roof and a sloping rear
    # sail, so it reads as a car rather than a crate at range.
    RUST, CHAR = 0x5C3622, 0x2A2420
    fbox(f, "metal", 0, 0.42, 0, 1.75, 0.75, 4.3, RUST, collision_only=True)
    fbox(f, "metal", 0, 1.33, 0.25, 1.55, 0.08, 1.9, RUST, collision_only=True)
    # Round 37 read best: a sun-faded duck-egg blue body, darker than the
    # moonlit sand on its flanks, chalky where the roof and shoulders catch
    # the moon, with rust only at the sills, arches and dents.
    PAINT, PAINT_TOP, PAINT_D, RUST_L = 0x4F6E7C, 0x9DB6C0, 0x3A505A, 0x8A4A2A
    EDGE_HI = 0xC8D8DE  # chalky moonlit crown on roof and waist edges
    flat = axis_q((0, 0, 1), math.pi / 2)  # cylinder axis across the car
    along = axis_q((1, 0, 0), math.pi / 2)  # cylinder axis along the car
    fdeco(f, "box", 0, 0.36, 0, (1.68, 0.5, 3.86), PAINT_D, 0.78, 0.3)  # lower tub
    fdeco(f, "box", 0, 0.66, 0.02, (1.64, 0.22, 3.7), PAINT, 0.74, 0.3)  # waist
    for side in (-1, 1):
        fdeco(f, "cylinder", side * 0.74, 0.7, 0.02, (0.2, 3.66, 0.2), PAINT_TOP, 0.72, 0.3, local=along)  # shoulder
        fdeco(f, "cylinder", side * 0.77, 0.18, 0.0, (0.2, 3.8, 0.22), RUST_L, 0.9, 0.25, local=along)  # rotten sill
    for b, y in ((-1.92, 0.5), (1.94, 0.52)):  # rounded nose and tail
        fdeco(f, "cylinder", 0, y, b, (0.5, 1.68, 0.5), PAINT, 0.76, 0.3, local=flat)
    # Bonnet, sprung and soot-black at the front, and a shallow boot deck.
    fdeco(f, "box", 0, 0.8, -1.45, (1.6, 0.07, 1.35), PAINT_TOP, 0.72, 0.3, local=axis_q((1, 0, 0), -0.09))
    fdeco(f, "box", 0, 0.835, -1.6, (1.2, 0.02, 0.9), 0x1E1916, 0.95, 0.2, opacity=0.75,
          local=axis_q((1, 0, 0), -0.09))
    fdeco(f, "box", 0, 0.79, 1.72, (1.58, 0.06, 0.8), PAINT_TOP, 0.72, 0.3, local=axis_q((1, 0, 0), 0.08))
    # Glasshouse: raked A pillars, a buckled screen header, broad rear sails
    # sloping down to the boot, and the caved roof skin with rain gutters.
    for side in (-1, 1):
        a = side * 0.72
        # Pillars thick enough that the cabin outline survives at 60 m.
        fdeco(f, "box", a, 1.06, -0.9, (0.1, 0.6, 0.12), PAINT_D, 0.8, 0.35, local=axis_q((1, 0, 0), 0.62))
        fdeco(f, "box", a, 1.06, 0.35, (0.1, 0.5, 0.14), PAINT_D, 0.8, 0.35)  # B pillar
        fdeco(f, "box", a, 1.06, 1.42, (0.06, 0.62, 0.5), PAINT, 0.78, 0.3, local=axis_q((1, 0, 0), -0.66))
        fdeco(f, "cylinder", a + side * 0.04, 1.32, 0.25, (0.06, 1.9, 0.06), EDGE_HI, 0.6, 0.1, local=along)
        # Chalky crown along the waist line: the moon's edge highlight that
        # draws the body's long horizontal at range.
        fdeco(f, "cylinder", side * 0.8, 0.78, 0.02, (0.05, 3.5, 0.05), EDGE_HI, 0.6, 0.1, local=along)
    fdeco(f, "box", 0, 1.3, -0.68, (1.5, 0.07, 0.08), PAINT_D, 0.85, 0.3)  # screen header
    fdeco(f, "box", 0, 0.84, -1.12, (1.5, 0.06, 0.08), RUST, 0.9, 0.4)  # scuttle
    fdeco(f, "box", 0, 1.35, 0.25, (1.5, 0.05, 1.86), 0xAFC4CC, 0.7, 0.1)  # moonlit roof skin
    # Leave clear sightlines through the burnt-out cabin.
    fdeco(f, "sphere", 0.12, 1.37, 0.2, (0.95, 0.06, 0.85), 0x6A4A34, 0.9, 0.3)  # caved, rusted dent
    fdeco(f, "box", -0.35, 1.12, -0.88, (0.55, 0.3, 0.015), 0x8FA4A8, 0.15, 0.2, opacity=0.35,
          local=q_mul(axis_q((1, 0, 0), 0.62), axis_q((0, 0, 1), 0.2)))  # last shard of glass
    # Interior: burnt floor, bare seat frames, a split cushion, sand drifted in.
    fdeco(f, "box", 0, 0.86, 0.25, (1.5, 0.06, 1.8), CHAR, 0.98)
    for b in (-0.3, 0.75):
        fdeco(f, "box", 0, 0.98, b, (1.3, 0.2, 0.08), 0x2A2018, 0.9, 0.5, local=axis_q((1, 0, 0), -0.25))
    fdeco(f, "box", 0.35, 1.02, 0.75, (0.55, 0.1, 0.5), 0x6E5A44, 0.98, local=axis_q((1, 0, 0), -0.2))
    fdeco(f, "sphere", -0.3, 0.86, -0.5, (1.2, 0.3, 1.0), 0xC6AA84, 0.98)
    fdeco(f, "sphere", 0.4, 0.86, 1.1, (0.9, 0.22, 0.8), 0xC6AA84, 0.98)
    # Flanks: black wheel wells over sunk rims, rust bloom round the arches
    # and along the doors, a soot band under the windows, panel seams,
    # door handles and bullet holes from an old firefight.
    for side in (-1, 1):
        a = side * 0.845
        for b in (-1.35, 1.35):
            fdeco(f, "cylinder", a, 0.22, b, (0.98, 0.04, 0.98), 0x14110E, 0.95, local=flat)  # wheel well
            fdeco(f, "cylinder", a * 1.01, 0.2, b, (0.5, 0.06, 0.5), CHAR, 0.85, 0.4, local=flat)  # bare rim
            fdeco(f, "cylinder", a * 0.995, 0.26, b, (1.14, 0.02, 1.14), 0x7E949C, 0.8, 0.1, local=flat)  # arch lip
            if side > 0 or b > 0:  # three perished tyres still on, sunk to the hub
                fdeco(f, "cylinder", side * 0.855, 0.17, b, (0.72, 0.18, 0.72), 0x1A1816, 0.97, local=flat)
                fdeco(f, "cylinder", side * 0.94, 0.17, b, (0.36, 0.03, 0.36), 0x4A4440, 0.6, 0.6,
                      local=flat)
        for b, h, w in ((-0.55, 0.24, 0.7), (0.4, 0.18, 0.55), (0.95, 0.3, 0.42)):
            fdeco(f, "box", a * 1.012, 0.36 + 0.04 * math.sin(b * 5), b, (0.012, h, w), RUST_L, 0.92, 0.2,
                  local=axis_q((1, 0, 0), 0.25 * b))
        fdeco(f, "box", a * 1.005, 0.76, 0.1, (0.012, 0.1, 3.0), 0x2A2622, 0.95, 0.2, opacity=0.8)  # soot
        for b in (-0.78, 0.36, 1.12):
            fdeco(f, "box", a * 1.014, 0.45, b, (0.01, 0.48, 0.018), 0x2A2622, 0.9)  # door seams
        fdeco(f, "box", a * 1.016, 0.6, 0.15, (0.02, 0.03, 0.14), 0x3A3634, 0.5, 0.7)  # door handle
        for b, y in ((-0.9, 0.58), (-0.75, 0.48), (0.35, 0.62), (0.5, 0.55), (0.62, 0.66)):
            fdeco(f, "cylinder", a * 1.018, y, b, (0.035, 0.01, 0.035), 0x050403, 0.95, local=flat)
    # The front and back: grille slats, empty headlight sockets, bumpers
    # (one corner hanging), tail-light holes and an exhaust stub.
    for b, w in ((-2.17, 1.8), (2.17, 1.78)):
        fdeco(f, "box", 0, 0.34, b, (w, 0.14, 0.12), 0x8E9598, 0.5, 0.3)  # dull chrome bumper
    for i in range(5):
        fdeco(f, "box", -0.4 + i * 0.2, 0.55, -2.15, (0.05, 0.2, 0.03), CHAR, 0.7, 0.6)
    for a in (-0.6, 0.6):
        fdeco(f, "cylinder", a, 0.56, -2.13, (0.24, 0.04, 0.24), 0x0E0C0A, 0.9, local=along)
        fdeco(f, "box", a, 0.58, 2.16, (0.3, 0.12, 0.03), 0x3A1410, 0.8)
    fdeco(f, "box", 0.75, 0.26, -2.2, (0.4, 0.12, 0.1), 0x3A3634, 0.55, 0.7, local=axis_q((1, 0, 0), 0.5))
    fdeco(f, "cylinder", -0.5, 0.16, 2.3, (0.07, 0.45, 0.07), CHAR, 0.7, 0.6, local=along)
    # A door torn off and lying paint-side up, a half-buried tyre, and sand
    # drifted into the lee and round the sills.
    fdeco(f, "box", -1.95, 0.06, 0.6, (0.06, 1.0, 1.05), PAINT, 0.78, 0.3,
          local=q_mul(axis_q((0, 0, 1), 1.45), yaw_q(0.4)))
    fdeco(f, "box", -1.92, 0.1, 0.55, (0.012, 0.3, 0.5), RUST_L, 0.92, 0.2,
          local=q_mul(axis_q((0, 0, 1), 1.45), yaw_q(0.4)))
    fdeco(f, "cylinder", 2.2, 0.05, -2.6, (0.7, 0.24, 0.7), 0x161412, 0.95, local=axis_q((1, 0, 0), 0.35))
    fdeco(f, "sphere", 1.1, 0.0, 0.4, (1.6, 1.0, 4.6), 0xC8AC86, 0.98)
    fdeco(f, "sphere", -1.0, -0.15, -0.8, (1.2, 0.55, 2.6), 0xCDB08A, 0.98)
    fdeco(f, "sphere", 0.2, -0.1, 2.5, (2.2, 0.45, 1.3), 0xCDB08A, 0.98)


def palm(u, v, hgt, lean_deg, seed):
    """A date palm: a ringed, curving trunk and a crown of drooping fronds."""
    x, z = world(u, v)
    base = height(u, v) - 0.1
    rnd = seed
    lean = math.radians(lean_deg)
    heading = (seed % 628) / 100
    dx, dz = math.cos(heading), math.sin(heading)
    solid("trunk", (x + dx * hgt * 0.08, base + hgt * 0.42, z + dz * hgt * 0.08), (0.45, hgt * 0.84, 0.45),
          0x6B5639)
    segs = 5
    px, py, pz = x, base, z
    for i in range(segs):
        bend = lean * (0.4 + 0.6 * i / segs)
        step = hgt / segs
        nx, ny, nz = px + dx * math.sin(bend) * step, py + math.cos(bend) * step, pz + dz * math.sin(bend) * step
        r = 0.24 - 0.012 * i
        tilt = axis_q((dz, 0, -dx), bend)
        # Bark: brick coursing tinted fibre-brown reads as the ring scars of
        # old frond bases stacked up the trunk.
        deco("cylinder", ((px + nx) / 2, (py + ny) / 2, (pz + nz) / 2), (r * 2, step + 0.05, r * 2),
             0x9A7E5C if i % 2 else 0x8C7252, 0.97, 0.0, tilt, texture="brick",
             repeats=(1.2, (step + 0.05) / 0.34, 1.2))
        for t in (0.18, 0.55, 0.86):
            diameter = r * 2 + 0.038
            deco("cylinder", (px + t * (nx - px), py + t * (ny - py), pz + t * (nz - pz)),
                 (diameter, 0.064, diameter), 0x695338, 0.98, 0.0, tilt)
        px, py, pz = nx, ny, nz
    # Crownshaft: old frond bases, a fibrous boss under the crown.
    deco("cylinder", (px, py - 0.35, pz), (0.62, 0.8, 0.62), 0x5E4A30, 0.98)
    deco("sphere", (px, py, pz), (0.75, 0.55, 0.75), 0x55603A, 0.95)
    def leaf(origin, az, pitch, length, width, tint, twist):
        frame = q_mul(yaw_q(-az), axis_q((0, 0, 1), -pitch))
        dx, dy, dz = q_rot(frame, (length / 2, 0, 0))
        centre = (origin[0] + dx, origin[1] + dy, origin[2] + dz)
        deco("box", centre, (length, width, width), tint, 0.81, 0.0,
             q_mul(frame, axis_q((1, 0, 0), twist - math.pi / 2)),
             texture="palm_frond", repeats=(1, 1, 1))

    # A skirt of dead fronds hanging against the trunk, pale straw in moonlight.
    for i in range(9):
        rnd = (rnd * 1103515245 + 12345) % 2 ** 31
        az = 2 * math.pi * i / 9 + ((rnd >> 8) % 100) / 200
        pitch = 1.15 + ((rnd >> 16) % 100) / 400
        length = 1.85 + ((rnd >> 4) % 100) / 91
        leaf((px, py - 0.25, pz), az, pitch, length, 0.86, (0xD99B52, 0x99774B, 0xC19B66)[i % 3], 0.24)
    # Young upright spears open into a lower skirt of long arching leaves.
    tiers = ((-0.75, 0.10, 7, 2.6, (0x6F8E42, 0x7C9A4A, 0x66843D)),
             (-0.30, 0.0, 9, 3.6, (0x5E7E3A, 0x6B8A42, 0x587538)),
             (0.10, -0.12, 8, 3.9, (0x6E7A40, 0x7E8A4A, 0x8A8650)))
    for ti, (lift, dy, count, reach, greens) in enumerate(tiers):
        for i in range(count):
            rnd = (rnd * 1103515245 + 12345) % 2 ** 31
            az = 2 * math.pi * (i + 0.5 * ti) / count + ((rnd >> 8) % 100) / 260
            droop = ((rnd >> 16) % 100) / 205 - 0.09
            length = reach * (0.71 + ((rnd >> 4) % 100) / 210)
            leaf((px, py + dy, pz), az, lift + droop + 0.19 * ti, length*1.14, 1.27 + 0.14 * ti,
                 greens[i % 3], 0.33 * math.sin(az * 5 + ti))
    # Hanging date clusters under the crown, amber and ripe brown.
    for k in range(4):
        a = heading + k * 1.6
        deco("sphere", (px + 0.42 * math.cos(a), py - 0.55, pz + 0.42 * math.sin(a)),
             (0.36, 0.55, 0.36), (0xA8641E, 0x8A4A1E)[k % 2], 0.65)
    # Date palms grow in clumps: suckers sprout round the foot of the old
    # trunk on the side away from its lean, a fan of stiff young fronds that
    # thickens the base of the silhouette (foliage only, no new cover).
    for j, (spread, size) in enumerate(((1.2, 1.0), (1.5, 0.8))):
        az0 = heading + math.pi + (0.9 if j else -0.75)
        ox0, oz0 = x + spread * math.cos(az0), z + spread * math.sin(az0)
        g = hw(ox0, oz0) - 0.05
        deco("sphere", (ox0, g + 0.2 * size, oz0), (0.75 * size, 0.6 * size, 0.75 * size), 0x6A5636, 0.97)
        for i in range(6):
            rnd = (rnd * 1103515245 + 12345) % 2 ** 31
            az = 2 * math.pi * i / 6 + ((rnd >> 8) % 100) / 160
            length = (1.5 + ((rnd >> 4) % 100) / 120) * size
            leaf((ox0, g + 0.35 * size, oz0), az, -0.72 + ((rnd >> 16) % 100) / 170,
                 length, 0.7 * size, (0x83AC50, 0x8AB85A, 0x74974D)[(i+j) % 3], 0.1 * i)


def boulder(u, v, scale, yaw_deg):
    x, z = world(u, v)
    y = height(u, v) - 0.15 * scale * 0.14
    rot = yaw_q(math.radians(yaw_deg))
    # The scanned rock is kept only as a sunken, shadowed foot inside the
    # cover box; what the player sees is a wind-carved sandstone boulder.
    scenery.append({"name": "rock", "pos": [r4(x), r4(y - 0.035 * scale), r4(z)], "rot": rot,
                    "scale": [scale * 0.9, scale * 0.55, scale * 0.92]})
    solid("stone", (x, y + 0.06 * scale, z), (0.14 * scale, 0.11 * scale, 0.27 * scale), SANDSTONE,
          rot, collision_only=True)
    # A rounded, wind-carved sandstone boulder that hugs the existing cover
    # box (0.14 x 0.11 x 0.27 of scale, base at y): a domed core, a lower
    # shoulder at each end, a lighter moon-caught cap, sheared facets on the
    # flanks and a dark undercut skirt where the sand has scoured its foot,
    # so it reads as one heavy rock with a clear silhouette, not a slab.
    # No lobe stands more than a few centimetres proud of the collision.
    s = scale
    r = Rng(int(abs(x) * 37 + abs(z) * 11 + s))

    def lobe(a, h, b, size, tone, tilt=(0.0, 0.0), shape="sphere", tex="sandstone"):
        dx, _, dz = q_rot(rot, (a * s, 0, b * s))
        q = q_mul(rot, q_mul(axis_q((1, 0, 0), tilt[0]), axis_q((0, 0, 1), tilt[1])))
        sz = tuple(c * s for c in size)
        deco(shape, (x + dx, y + h * s, z + dz), sz, tone, 0.97, 0.0, q, texture=tex,
             repeats=(max(0.3, sz[0] * 0.35), max(0.3, sz[1] * 0.35), max(0.3, sz[2] * 0.35)))

    LIT, MID, DEEP, FOOT = 0xD2B996, 0xBFA17E, 0xA4876A, 0x5E5246
    lobe(0, 0.008, 0, (0.168, 0.034, 0.292), FOOT)  # scoured, shadowed undercut
    lobe(0, 0.046, 0.012, (0.15, 0.12, 0.205), MID, (r(-0.06, 0.06), r(-0.05, 0.05)))  # domed core
    lobe(0.006, 0.034, 0.086, (0.138, 0.096, 0.11), DEEP, (0.12, r(-0.08, 0.08)))  # back shoulder
    lobe(-0.006, 0.03, -0.084, (0.142, 0.084, 0.112), MID, (-0.1, r(-0.08, 0.08)))  # front shoulder
    lobe(0.012, 0.086, -0.012, (0.104, 0.052, 0.142), LIT, (r(-0.08, 0.08), 0.1))  # moon-caught cap
    lobe(-0.02, 0.07, 0.06, (0.09, 0.05, 0.09), LIT, (0.15, -0.12))  # second crown, breaks the top
    # Sheared bedding faces on both flanks and at one end: flat planes that
    # catch the moon crisply against the rounded mass.
    for side in (-1, 1):
        lobe(side * 0.058, 0.05, r(-0.03, 0.03), (0.018, 0.068, 0.12), (LIT if side < 0 else DEEP),
             (r(-0.1, 0.1), side * 0.28), "box")
    lobe(0, 0.045, -0.121, (0.1, 0.06, 0.016), DEEP, (-0.35, r(-0.15, 0.15)), "box")
    # Bedding lines: thin darker bands wrapped round the core.
    for h, w in ((0.032, 0.153), (0.064, 0.146)):
        lobe(0, h, 0.01, (w, 0.006, 0.236), 0x8A7058)
    outcrop(x, z, scale, yaw_deg)


def outcrop(x, z, scale, yaw_deg):
    """Weathering round a boulder: a talus apron of spalled, frost-cracked
    slabs, wind-scoured gravel, low knuckles of bedrock breaking the sand and
    a long drift trailing in its lee."""
    r = Rng(int(abs(x) * 131 + abs(z) * 17 + scale))
    reach = 0.16 * scale
    f = Frame(x, z, math.radians(yaw_deg))
    # Talus: a few rounded sandstone spalls hugging the foot, the larger ones
    # on the lee side where they fell, then a thin trail of gravel. Rounded
    # and warm so they read as broken boulder, not as dark tiles in the sand.
    for i in range(16):
        ang = r(0, 2 * math.pi)
        d = reach * r(0.95, 1.5) if i < 9 else reach * r(1.5, 2.6)
        a, b = d * math.cos(ang) * 0.6, d * math.sin(ang)
        px, pz = f.at(a, b)
        s = r(0.16, 0.36) if i < 9 else r(0.06, 0.14)
        tone = (0xB89C7C, 0xA48A6E, 0xC6AE8E)[i % 3]
        deco("sphere", (px, hw(px, pz) - s * 0.12, pz), (s * 1.6, s * 0.75, s * 1.2), tone, 0.96, 0.0,
             ground_q(px, pz, r(0, 6.3), r(-0.25, 0.25), r(-0.2, 0.2)), texture="sandstone",
             repeats=(max(0.2, s * 0.6), 0.2, max(0.2, s * 0.45)))
    # A drift trailing off one end, a soft sand tail that grounds the
    # boulder (ankle high, no cover).
    px, pz = f.at(0.0, reach * 1.6)
    deco("sphere", (px, hw(px, pz) - 0.14, pz), (reach * 2.4, 0.5, reach * 1.05), 0xCDB492, 0.98, 0.0,
         ground_q(px, pz, f.yaw - math.pi / 2), texture="sand", repeats=(2.0, 0.2, 1.0))
    for i in range(3):  # bedrock knuckles: low, wind-rounded humps
        ang = r(0, 2 * math.pi)
        a, b = reach * 1.25 * math.cos(ang) * 0.6, reach * 1.25 * math.sin(ang)
        px, pz = f.at(a, b)
        w = r(0.9, 1.6)
        deco("sphere", (px, hw(px, pz) - 0.06, pz), (w, 0.36, w * 0.62), 0xA88E70, 0.96, 0.0,
             ground_q(px, pz, r(0, 6.3), r(-0.1, 0.1)), texture="sandstone", repeats=(w * 0.4, 0.2, w * 0.25))
# --- The north half (mirrored below) ---------------------------------------------------------

# Village: adobe houses round the oasis.
house(47, 41, 16, 10, 3.6, ADOBE, doors=[("W", -3.0), ("S", 2.0)], windows=[("W", 3.5), ("N", 0.0), ("E", -2)],
      collapsed=True, lamp=True)
house(57, 26, 13, 12, 4.4, ADOBE_LIGHT, doors=[("W", 1.5), ("N", -2.5)], windows=[("W", -3.0), ("E", 2.5), ("S", 2.0)],
      lamp=True, glow=True)
house(72, 14, 12, 12, 3.8, ADOBE, doors=[("W", -1.5), ("S", -2.0)], windows=[("W", 2.5), ("N", 2.0), ("E", 0.0)],
      lamp=True, glow=True)
# Corrugated-iron shacks between the ruins and the oasis.
shack(23, 39, 8.5, 5.5, 10)
shack(8, 31, 7.0, 5.0, -15, door_side=-1)
shack(-0.7, 10.5, 6.0, 4.5, 8)
# Crumbling adobe ruins in the transition zone.
ruin(-4.5, 46, [(-4.0, -2.5, 4.0, -2.5, 2.6), (4.0, -2.5, 4.0, 3.0, 2.2)], 15, 11)
ruin(-13, 25, [(-3.5, 2.5, 3.5, 2.5, 2.4), (-3.5, 2.5, -3.5, -3.0, 1.8)], -10, 29)
for i, (u, v) in enumerate([(-10, 56), (-20, 34), (-25, 21), (-31, 13), (-17, 12), (-24, 5), (-8, 22),
                            (-38, 8)]):
    x, z = world(u, v)
    rubble(Frame(x, z, i * 0.7, height(u, v) - 0.05), 0, 0, 101 + 17 * i, n=5)
# Open desert: boulders and two wrecks.
for u, v, s, yw in [(-82, 56, 12, 20), (-56, 26, 10, 75), (-77, 13, 13, -30)]:
    boulder(u, v, s, yw)
wreck(-60, 35, 28)
# Date palms round the pool.
for i, (u, v, hgt, lean) in enumerate([(34, 27.5, 9.0, 10), (45.5, 24.5, 7.5, 14), (13.5, 24.5, 8.5, 12),
                                       (3.5, 16, 7.0, 16), (56, 10, 9.5, 6), (22, 31, 6.5, 18)]):
    palm(u, v, hgt, lean, 37 + 53 * i)

OBST = [world(u, v) for u, v in ((-82, 56), (-56, 26), (-77, 13), (-60, 35), (-76, 0), (-44, 0))]
# Remnants in the barren west: the footings of a long-abandoned farmstead
# (wall stubs no higher than a boot), a buried well head and a scatter of
# windblown gravel, so the open lane reads as used ground.
r = Rng(5150)
for fu, fv, fyaw, fl, fw in ((-66, 70, 12, 9.0, 6.0), (-88, 30, -20, 7.0, 5.0)):
    fx, fz = world(fu, fv)
    f = Frame(fx, fz, math.radians(fyaw))
    for a0, b0, a1, b1 in ((-fw / 2, -fl / 2, fw / 2, -fl / 2), (fw / 2, -fl / 2, fw / 2, fl / 2),
                           (fw / 2, fl / 2, -fw / 2, fl / 2), (-fw / 2, fl / 2, -fw / 2, -fl / 2)):
        length = math.hypot(a1 - a0, b1 - b0)
        n = int(length / 0.9)
        for i in range(n):
            if r() < 0.3:
                continue  # robbed out
            t = (i + 0.5) / n
            a, b = a0 + (a1 - a0) * t, b0 + (b1 - b0) * t
            px, pz = f.at(a, b)
            hgt = r(0.08, 0.24)
            deco("box", (px, hw(px, pz) + hgt / 2 - 0.08, pz), (0.85, hgt + 0.08, 0.45), 0xA48C6C, 0.97, 0.0,
                 q_mul(f.rot(yaw_q(-math.atan2(b1 - b0, a1 - a0))), axis_q((1, 0, 0), r(-0.08, 0.08))),
                 texture="plaster", repeats=(0.4, 0.1, 0.2))
    for i in range(10):
        px, pz = f.at(r(-fw, fw), r(-fl, fl))
        s = r(0.15, 0.3)
        deco("box", (px, hw(px, pz) + 0.03, pz), (s * 1.6, 0.09, s), 0xA38A68, 0.97, 0.0,
             ground_q(px, pz, r(0, 6.3), r(-0.2, 0.2)), texture="plaster", repeats=(s * 0.8, 0.05, s * 0.5))
wx, wz = world(-70, 62)
for k in range(10):  # well head: a ring of stones, sanded up to the brim
    ang = 2 * math.pi * k / 10
    px, pz = wx + 0.9 * math.cos(ang), wz + 0.9 * math.sin(ang)
    deco("box", (px, hw(px, pz) + 0.05, pz), (0.5, 0.2, 0.3), 0x9C8B72, 0.95, 0.0, yaw_q(-ang + math.pi / 2),
         texture="sandstone", repeats=(0.25, 0.1, 0.15))
deco("cylinder", (wx, hw(wx, wz) + 0.02, wz), (1.4, 0.04, 1.4), 0x2A241C, 0.98)
for i in range(80):  # gravel lag on the scoured swells
    u, v = r(-97, -42), r(2, 97)
    x, z = world(u, v)
    if any(math.hypot(x - ox, z - oz) < 3.0 for ox, oz in OBST):
        continue
    s = r(0.05, 0.14)
    deco("sphere", (x, hw(x, z) - s * 0.1, z), (s * 1.5, s * 0.6, s), (0x8E7E68, 0x7A6C5A, 0xA49278)[i % 3],
         0.95, 0.0, yaw_q(r(0, 6.3)))

NORTH = (len(solids), len(decorations), len(scenery), len(lights))

# Mirror the north half to the south: world x -> -x, yaw -> -yaw.


def mirror_q(q):
    return [q[0], -q[1], -q[2], q[3]]


for items in (solids, decorations, scenery, lights):
    for item in list(items):
        twin = json.loads(json.dumps(item))
        twin["pos"][0] = r4(-twin["pos"][0])
        if "rot" in twin:
            twin["rot"] = [r4(c) + 0.0 for c in mirror_q(twin["rot"])]
        items.append(twin)

# --- On the centre line -------------------------------------------------------------------

# The tower: an adobe block with a parapet, a gap for its one ladder, and a lamp.
TU, TOP, TS = 83.5, 8.0, 4.2
tx, tz = world(TU, 0)
FLAT.append((TU, 0.0, TS / 2, TS / 2, 3.0))
tf = Frame(tx, tz)
fbox(tf, "wall", 0, (TOP - 0.5) / 2, 0, TS, TOP + 0.5, TS, ADOBE)
for a0, b0, a1, b1, gap in [(-TS / 2, TS / 2, TS / 2, TS / 2, True), (TS / 2, -TS / 2, -TS / 2, -TS / 2, False),
                            (-TS / 2, -TS / 2, -TS / 2, TS / 2, False), (TS / 2, TS / 2, TS / 2, -TS / 2, False)]:
    holes = [(TS / 2, 1.2, TOP - 0.1, TOP + 1.3)] if gap else [(TS / 2, 0.5, TOP + 0.55, TOP + 1.3)]
    wall(tf, a0, b0, a1, b1, TOP, TOP + 1.1, ADOBE, holes, name="parapet", t=0.35, lintels=False)
for a in (-1.2, 1.2):
    fdeco(tf, "box", a, 5.2, TS / 2 + 0.01, (0.18, 0.9, 0.03), 0x161310, 0.95)  # arrow slits
    fdeco(tf, "box", TS / 2 + 0.01, 5.2, a, (0.03, 0.9, 0.18), 0x161310, 0.95)
    fdeco(tf, "box", -TS / 2 - 0.01, 5.2, a, (0.03, 0.9, 0.18), 0x161310, 0.95)
ladders.append({"pos": [r4(tx), 0.0, r4(tz + TS / 2 + 0.15)], "height": TOP, "normal": [0.0, 1.0]})
fdeco(tf, "box", TS / 2 - 0.35, TOP + 1.35, -TS / 2 + 0.35, (0.18, 0.26, 0.18), 0xFFC27A, 0.4,
      emissive=[3.0 * GLOW, 1.6 * GLOW, 0.55 * GLOW])
lx, lz = tf.at(TS / 2 - 0.35, -TS / 2 + 0.35)
lights.append({"pos": [r4(lx), TOP + 1.35, r4(lz)], "color": [1.0, 0.7, 0.4],
               "intensity": 9800.0 * LUMENS, "range": 24.0, "radius": 0.08})
# Bright pierced lantern windows mark the two flanks of the watchtower.
# Leave the ladder face and the lookout clear, with the cornice below it.
for side in (-1, 1):
    for y, h, out in ((7.7, 0.21, 0.22), (6.1, 0.14, 0.17), (5.91, 0.09, 0.12)):
        fdeco(tf, "box", side * (TS/2 + out/2), y, 0, (out,h,TS+0.12),
              ADOBE_LIGHT, texture="plaster", repeats=(0.12,0.12,2.1))
    for k in (-1,0,1):
        b = k * 1.15
        fdeco(tf, "box", side * 2.13, 6.87, b, (0.08,1.18,0.91), TIMBER)
        fdeco(tf, "box", side * 2.18, 6.87, b, (0.04,1.02,0.78), 0xFFC27A,
              emissive=[GLOW*1.65,GLOW*0.72,GLOW*0.22])
        for off in (-0.22,0,0.22):
            fdeco(tf, "box", side * 2.23, 6.87, b+off, (0.085,1.10,0.053), TIMBER)
        fdeco(tf, "box", side * 2.24, 7.11, b, (0.085,0.064,0.9), TIMBER)
    lights.append({"pos": [r4(tx+side*3.1),6.82,r4(tz)], "color":[1.,0.61,0.3],
                   "intensity": 9200*LUMENS, "range": 11., "radius": 0.35})
# A boulder and a wreck on the centre line of the open desert.
start = len(decorations)
boulder(-76, 0, 9, 90)
mirror_since(start)
wreck(-44, 0, 0)

# The oasis: a sunken floor you wade on, under a still, dark water surface.
pu0, pu1 = POOL[0] - 32, POOL[0] + 32
x0, z0 = world(pu0, 0)
x1, z1 = world(pu1, 0)
pz, pw = (z0 + z1) / 2, abs(z1 - z0)
solid("water", (0, -0.9, pz), (60, 0.6, pw), 0x3A3626)
# The surface: a glossy dark film whose depth comes from the sunken sand
# floor showing through, darkest where the basin is deepest. Over it, two
# drifting sheets of the engine's animated caustics at different scales and
# headings, so the ripple light never lines up into a visible tile. The
# shoreline is wherever the sand rises through the water: irregular, with no
# flat disks or seams of our own.
# The surface sits 0.34 m over the wading floor (-0.6), low enough that the
# waterline falls on the steeper part of the basin: a clean, narrow lip of
# shallows instead of a broad pale shelf with a stepped outline.
WATER = -0.258
deco("box", (0, WATER - 0.022, pz), (60, 0.04, pw), 0x04161C, 0.84, 0.0, opacity=0.9)
# At night the pool is a dark mirror, not a lit turquoise bed: the caustic
# texture is tinted almost black so its bright veins no longer read as sand
# ripples, the tile is broad so the normals stay soft at range, and the
# surface is glossy so the moon path, lantern streaks and the blue sky
# reflection carry the water instead. Both ripple sheets turn off the view
# axes and cross at a wide angle, with unrelated tile sizes, so no grid
# lines up along the pool. Any rotation of the 60 x 64 m sheet still covers
# the 27 m pool.
deco("box", (0, WATER, pz), (60, 0.008, pw), 0x0A2C38, 0.16, 0.0, yaw_q(0.37), opacity=0.95,
     texture="pool", repeats=(60 / 21.0, 0.01, pw / 21.0))
deco("box", (0, WATER - 0.01, pz), (74, 0.008, 78), 0x0E2E38, 0.3, 0.0, yaw_q(-0.52), opacity=0.12,
     texture="pool", repeats=(74 / 23.7, 0.01, 78 / 23.7))
# Wet sand: overlapping damp lobes where the water laps the shore.
start = len(decorations)
r = Rng(777)
for i in range(46):
    theta = math.pi * (i + r(0, 0.6)) / 46
    rr = pool_radius(theta) * r(1.0, 1.07)
    u, v = POOL[0] + rr * math.cos(theta), POOL[1] + rr * math.sin(theta)
    x, z = world(u, v)
    w = r(2.6, 4.0)
    deco("sphere", (x, max(hw(x, z), WATER - 0.06) - 0.1, z), (w, 0.22, r(1.2, 1.9)), 0x6C5A42, 0.62, 0.0,
         yaw_q(theta + r(-0.2, 0.2)))
# Reed beds in the shallows: tapered reed tufts (cut-out cards, no bare
# sticks) grouped in irregular stands, tall and dense in the middle of a
# stand, thinning and shortening to its edges, gathered in the bays.
REED_TINTS = (0xE8EBD8, 0xD8DCBF, 0xF0E6CC, 0xC8D2B0)


def reed_stand(cx, cz, n, spread, tall):
    for k in range(n):
        d = spread * math.sqrt(r()) * (0.35 if k == 0 else 1.0)
        ang = r(0, 6.3)
        x, z = cx + d * math.cos(ang), cz + d * math.sin(ang)
        hgt = tall * (1.0 - 0.45 * d / spread) * r(0.8, 1.1)
        w = hgt * r(0.55, 0.8)
        g = max(hw(x, z), -0.6)
        lean = q_mul(yaw_q(r(0, 6.3)), axis_q((1, 0, 0), r(-0.1, 0.1)))
        deco("box", (x, g + hgt * 0.5 - 0.12, z), (w, hgt, w * r(0.85, 1.05)), REED_TINTS[k % 4], 0.86, 0.0,
             lean, texture="reed_bed", repeats=(1, 1, 1))


for i in range(16):
    theta = math.pi * r(0.04, 0.96)
    if 0.35 < theta < 1.1 and r() < 0.75:
        continue  # keep the ruin-side shore open for crossing fire
    stand = 2 + int(r(0, 2.9))  # stands of two to four clumps along the bank
    for j in range(stand):
        t = theta + r(-0.04, 0.04) + 0.03 * j
        rr = pool_radius(t) * r(0.9, 0.99)
        cx, cz = world(POOL[0] + rr * math.cos(t), POOL[1] + rr * math.sin(t))
        reed_stand(cx, cz, int(r(3, 6.9)), r(0.8, 1.4), r(1.5, 2.2))


def waterline(theta, level=WATER + 0.003):
    """Radius factor where the sand rises through the water surface."""
    lo, hi = 0.85, 1.3
    for _ in range(22):
        m = (lo + hi) / 2
        rr = pool_radius(theta) * m
        if height(POOL[0] + rr * math.cos(theta), POOL[1] + rr * math.sin(theta)) < level:
            lo = m
        else:
            hi = m
    return (lo + hi) / 2


def shore(theta, k):
    rr = pool_radius(theta) * k
    return world(POOL[0] + rr * math.cos(theta), POOL[1] + rr * math.sin(theta))


# The waterline itself, banded like a real shore: a dark, glossy lip of
# saturated sand right at the water, a damp middle band and, highest,
# a crust of dried salt and silt
# left by a higher water level. Bands wander in width so the edge never
# reads as a drawn outline.
r = Rng(9091)
for i in range(64):
    theta = math.pi * (i + r(0.1, 0.9)) / 64
    k = waterline(theta)
    tang = theta + math.pi / 2
    x, z = shore(theta, k * r(1.0, 1.025))
    deco("sphere", (x, max(hw(x, z), WATER - 0.012) - 0.065, z), (r(2.2, 3.4), 0.20, r(0.9, 1.4)), 0x2B231B, 0.38,
         0.0, yaw_q(tang + math.pi / 2 + r(-0.15, 0.15)))
    if i % 2 == 0:
        x, z = shore(theta, k * r(1.1, 1.17))
        deco("sphere", (x, hw(x, z) - 0.045, z), (r(1.4, 2.8), 0.1, r(0.3, 0.6)), 0xB9AD92, 0.97, 0.0,
             yaw_q(tang + math.pi / 2 + r(-0.3, 0.3)))
# Sandstone shelves break the hard perimeter at the feet of the palms.
# Sink the edge cobbles into the local bed and keep them ankle high.
bank = Rng(8093)
for arc in (0.09, 0.38, 0.53, 0.81, 0.94):
    for j in range(13):
        theta = math.pi * arc + bank(-0.094, 0.094)
        x, z = shore(theta, waterline(theta) * bank(0.974, 1.075))
        w = bank(0.38, 1.65)
        deco("sphere", (x, hw(x, z) - 0.035, z), (w, 0.3*w, 0.58*w),
             (0x947357, 0xC6A786, 0xCDB380)[j%3], 0.78, 0., yaw_q(theta+bank(-0.6,0.6)),
             texture="sandstone", repeats=(1,1,1))
# Reed litter: broken stalks washed up and dried pale along the lap line.
for i in range(30):
    theta = math.pi * r(0.03, 0.97)
    x, z = shore(theta, waterline(theta) * r(1.01, 1.08))
    ln = r(0.5, 1.3)
    deco("box", (x, hw(x, z) + 0.015, z), (ln, 0.025, 0.035), (0xA8986A, 0x8E7E58, 0xBCAC80)[i % 3], 0.95,
         0.0, ground_q(x, z, r(0, 6.3)))
# Dense cattail stands in a few bays on the village side, marking where the
# wading starts: dense tapered tufts in the water, with a few short ones
# straggling up the damp bank behind.
for theta in (0.12, 0.2, 0.3, 1.25, 1.36, 1.5, 1.62, 1.9, 2.05, 2.3, 2.42):
    k = waterline(theta) * r(0.95, 0.99)
    cx, cz = shore(theta, k)
    reed_stand(cx, cz, int(r(5, 7.9)), r(1.1, 1.6), r(1.9, 2.5))
    # A few short, sparse tufts creeping up the damp bank behind the stand.
    bx, bz = shore(theta + r(-0.02, 0.02), k * r(1.04, 1.07))
    reed_stand(bx, bz, 2, 0.7, r(0.8, 1.1))
mirror_since(start)
# Smooth pale stones half sunk at the water's edge.
rnd = 4242
for i in range(22):
    rnd = (rnd * 1103515245 + 12345) % 2 ** 31
    theta = 2 * math.pi * (i + ((rnd >> 8) % 100) / 140) / 22
    rr = pool_radius(theta) * (1.03 + ((rnd >> 3) % 100) / 2000)
    u, v = POOL[0] + rr * math.cos(theta), POOL[1] + rr * math.sin(theta)
    x, z = world(u, v)
    s = 0.45 + ((rnd >> 17) % 100) / 160
    deco("sphere", (x, max(height(u, v), -0.2) - 0.05, z), (s * 1.4, s * 0.55, s), 0xB7AC94, 0.8, 0.0,
         yaw_q(theta))
# Shore lanterns on timber posts, warm pools of light on the village side.
for su, sv in ((POOL[0] + 12.0, 23.5), (POOL[0] + 12.0, -23.5), (POOL[0] - 20.0, 20.0), (POOL[0] - 20.0, -20.0)):
    x, z = world(su, sv)
    g = height(su, sv)
    deco("cylinder", (x, g + 1.15, z), (0.12, 2.3, 0.12), TIMBER, 0.95)
    deco("box", (x, g + 2.3, z), (0.5, 0.06, 0.06), TIMBER, 0.95)
    deco("box", (x + 0.22, g + 2.08, z), (0.18, 0.28, 0.18), 0xFFC27A, 0.4, 0.0, emissive=[21.0, 11.0, 4.0])
    deco("box", (x + 0.22, g + 2.24, z), (0.24, 0.05, 0.24), 0x2A2420, 0.6, 0.6)
    lights.append({"pos": [r4(x + 0.22), r4(g + 2.0), r4(z)], "color": [1.0, 0.68, 0.38],
                   "intensity": 700000.0, "range": 13.0, "radius": 0.08})
# Reeds and shrubs along the shore, and lush cover round the palms.
rnd = 734
for i in range(110):
    rnd = (rnd * 1103515245 + 12345) % 2 ** 31
    theta = 2 * math.pi * ((rnd >> 8) % 10000) / 10000
    if abs(math.sin(theta)) < 0.05:
        continue
    rr = pool_radius(theta) * (0.98 + ((rnd >> 3) % 100) / 900)
    u, v = POOL[0] + rr * math.cos(theta), POOL[1] + rr * math.sin(theta)
    x, z = world(u, v)
    s = 1.1 + ((rnd >> 17) % 100) / 120
    scenery.append({"name": "tall_grass", "pos": [r4(x), r4(height(u, v)), r4(z)],
                    "rot": yaw_q(theta), "scale": [s, s * 1.25, s]})
for i in range(68):
    rnd = (rnd * 1103515245 + 12345) % 2 ** 31
    theta = 2 * math.pi * ((rnd >> 8) % 10000) / 10000
    rr = pool_radius(theta) * (1.12 + ((rnd >> 3) % 100) / 400)
    u, v = POOL[0] + rr * math.cos(theta), POOL[1] + rr * math.sin(theta)
    x, z = world(u, v)
    s = 1.35 + ((rnd >> 17) % 100) / 105
    models.append({"name": ("shrub02", "shrub03", "shrub04", "fern02")[i % 4],
                   "pos": [r4(x), r4(height(u, v)), r4(z)], "rot": yaw_q(theta), "scale": [s, s, s]})

# --- The far horizon ------------------------------------------------------------------------
# Beyond the terrain, two ranks of tall dunes stand in the haze so the
# skyline layers like the issue's dune photographs instead of ending at one
# bank. Each is a broad textured mound, half buried, its crest offset towards
# the lee. Towards the moon (plan west) they stand back-lit, low and cool
# silver-blue; opposite they face the moon, taller and paler, catching the
# light, so the horizon brightens and darkens round the compass. All of it
# stands well outside the walls, and the moon-side ones are low and far
# enough that their shadows end before the arena.
start = len(decorations)
r = Rng(2468)
value = Rng(1357)
for rank, (dist, count) in enumerate(((178.0, 15), (240.0, 11))):
    for i in range(count):
        theta = math.pi * (i + r(0.2, 0.8)) / count  # plan angle, north half
        cu, cv = math.cos(theta), math.sin(theta)
        d = dist * r(0.92, 1.08) / max(abs(cu), abs(cv)) ** 0.35
        u, v = d * cu, d * cv
        x, z = world(u, v)
        moonward = smoothstep(0.2, -0.9, cu)  # 1 on the open-desert side
        # Broad and low: a 14-sided sphere only reads as soft sand when its
        # facets lie at shallow angles, so these are long whalebacks with a
        # gentle crest, not tall domes that facet into rocky peaks.
        length = r(110.0, 170.0) * (1 + 0.3 * rank)
        depth = r(60.0, 85.0)
        top = (20.0 + 14.0 * rank) * r(0.8, 1.15) * (1 - 0.28 * moonward)
        if u < 0 and v < 100.0 + depth / 2 + 20.0:
            # Moonward of the arena: low enough that the shadow ends outside it.
            top = max(5.0, min(top, 0.42 * (abs(u) - depth / 2 - 104.0)))
        tone = (0xC2A678, 0xC9B493)[rank] if moonward < 0.5 else (0xB8ABA0, 0xABA397)[rank]
        # Each dune gets its own value, and its shoulder swell a shade
        # deeper, so the overlapping ridgelines separate by tone like the
        # issue's dune photographs instead of merging into one flat cut-out.
        tone = shade(tone, value(0.86, 1.04))  # own stream: the dune layout is unchanged
        swell = shade(tone, 0.8 if moonward < 0.5 else 0.86)
        yaw = math.atan2(-x, -z) + r(-0.25, 0.25)
        deco("sphere", (x, top - 2.6 * top / 2, z), (length, 2.6 * top, depth), tone, 0.98, 0.0,
             yaw_q(yaw), texture="sand", repeats=(length / 9.0, top / 9.0, depth / 9.0))
        # A softer secondary swell on the shoulder, so ridgelines overlap.
        off = r(-0.3, 0.3) * length
        sx, sz = x + math.cos(yaw) * off, z - math.sin(yaw) * off
        crest = top * r(0.55, 0.8)
        deco("sphere", (sx, crest - 2.4 * crest / 2 + top * 0.2, sz), (length * 0.6, 2.4 * crest, depth * 0.6),
             swell, 0.98, 0.0, yaw_q(yaw + r(-0.3, 0.3)), texture="sand",
             repeats=(length * 0.06, crest / 9.0, depth * 0.06))
mirror_since(start)

# --- Bounds, spawns and the night ----------------------------------------------------------

for (x, z, sx, sz) in [(-HALF - 0.5, 0, 1, 2 * HALF + 2), (HALF + 0.5, 0, 1, 2 * HALF + 2),
                       (0, -HALF - 0.5, 2 * HALF + 2, 1), (0, HALF + 0.5, 2 * HALF + 2, 1)]:
    solid("wall", (x, 15, z), (sx, 40, sz), ADOBE, collision_only=True)

spawns = []
for sx, yaw in ((-86.0, -math.pi / 2), (86.0, math.pi / 2)):
    for u in (4.0, 28.0):
        spawns.append({"pos": [sx, -u], "yaw": r4(yaw)})

# The terrain (after every building has registered its levelled pad).
N = int(2 * EDGE) + 1
heights = []
for row in range(N):
    zz = -EDGE + row
    for col in range(N):
        xx = -EDGE + col
        heights.append(round(height(-zz, -xx), 2))

m = {
    "schema": 2,
    "id": "oasis",
    "spawns": spawns,
    "solids": solids,
    "scenery": scenery,
    "decorations": decorations,
    "lights": lights,
    "models": models,
    "terrain": {"origin": [-EDGE, -EDGE], "cell_size": 1.0, "cols": N, "rows": N, "heights": heights,
                "texture": "sand", "color": 0xFFFFFF, "uv_scale": 5.0},
    "environment": {
        # A bright, silver-blue moon low over the open desert (plan west), the
        # same for both teams: raking light models the dunes and casts long,
        # clean shadows. Silver-white light against a deeper blue fill gives
        # the hard moonlit contrast of the brief: lit slopes and walls read
        # pale, shadow dips stay blue and readable but clearly darker (night
        # vision earns its place there). The haze reaches further, so the far
        # dune flanks keep their light and shadow. The fill sits well under
        # the moon (about 1:3.5) so cast shadows from rocks, wrecks and walls
        # land as crisp, clearly darker blue shapes on the pale sand, and
        # dune lee faces and alleys between houses fall into cool shade.
        "fog_color": 0x344D72, "fog_start": 70.0, "fog_end": 450.0,
        "sun_direction": [0.39, 0.36, 0.84], "sun_illuminance": 9900.0,
        "ambient_brightness": 2850.0, "sun_color": 0xCCE4FF, "ambient_tint": 0x8FB2FF,
        "sky_tint": 0x14223A,
    },
    "ladders": ladders,
}
# The ruins' close-up detail (#793) spends most of the old 6400 headroom; keep
# about a hundred spare under the loader's cap.
assert len(decorations) <= 6560, f"{len(decorations)} decorations, keep headroom under the 6656 cap"
assert len(lights) <= 24 and len(models) <= 4096
OUT.write_text(json.dumps(m, separators=(",", ":")) + "\n")
print(f"solids {len(solids)} decorations {len(decorations)} scenery {len(scenery)} models {len(models)} "
      f"lights {len(lights)} bytes {OUT.stat().st_size}")
