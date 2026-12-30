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
EDGE = 236.0  # terrain half-width: a 160 m scenic backdrop beyond the bounds
LOW, MID, HIGH = -3.0, 0.0, 4.5
WATER_Y = LOW - 1.6  # the lake and the river
RISE, TREAD = 0.3, 0.32  # stone steps

# Colours. Decorations multiply their texture by the colour.
# Walls use the pale cracked render texture; tints read as limewash paint.
# Stronger limewash tints so the pink, blue and green fronts of the Ploenlein
# and Bamberg references read against the grey render texture.
# Deeper, more saturated lime paints (Ploenlein ochre, Roemer salmon, Bamberg
# blue) so the fronts read as colour, not as tinted white, in the shade too.
# (Round 10: a third of that saturation taken back out again. Old lime
# chalks and greys in the weather; the bright pastels read as paint chips.)
CREAM, OCHRE, ROSE, SKY, SAGE, CHALK, APRICOT = (0xF4EAD6, 0xE6C680, 0xD8A498, 0xAFC2DA, 0xBFD0A4,
                                                 0xFAF5EE, 0xE8B990)
TIMBER = 0xA5704D  # wood.jpg already carries a dark oak grain
# Per-house frame paint: weathered oak, Roemer oxblood, dark umber and
# ox-red, set by house() so neighbouring fronts do not share one brown.
TIMBERS = (0xA5704D, 0xA8503C, 0x7E5A42, 0xB4583E)
_timber = [TIMBER]
ROOF, ROOF_DARK, ROOF_OLD = 0xE07A58, 0xC8644A, 0xB87C66
STONE = 0xF2EEE6  # grey dressed stone (the paving texture)
STONE_DARK = 0xC4BEB4
WALLSTONE = 0xC4C2B6  # weathered grey-green Franconian sandstone of the retaining walls and parapets
# Walls are laid in coursed rubble (rubble.png, its own normals: roughly
# squared stones of mixed size and tint in recessed lime mortar) and
# dressed in sandstone ashlar: piers, quoins, cheek walls and risers.
WALLTEX = RUBBLE = "rubble"
ASHLAR = 4.1
DRESSED, DRESSED_P = "sandstone", 2.4
BRICK_VAULT = (0x7E6A60, 0x86726A, 0x7A665C, 0x82706A, 0x7E6A60)  # sooty cellar brick
FRAME = 0xF6F4EE
SHUTTERS = (0x5A8E62, 0xB04A3C, 0x5A7EA8, 0x9A6A3E)  # multiplied by the plank texture
IRON = 0x2B2D2F
LEAF = 0x4F7A3A

solids, decorations, scenery, models, lights = [], [], [], [], []
doors, windows, fountains, signs, flags = [], [], [], [], []
ladders = []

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


def q_from_to(a, b):
    """The shortest rotation turning direction a onto direction b."""
    na = math.sqrt(sum(c * c for c in a))
    nb = math.sqrt(sum(c * c for c in b))
    a = [c / na for c in a]
    b = [c / nb for c in b]
    cx, cy, cz = a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]
    w = 1.0 + sum(p * q for p, q in zip(a, b))
    if w < 1e-6:
        return [1.0, 0.0, 0.0, 0.0]
    n = math.sqrt(cx * cx + cy * cy + cz * cz + w * w)
    return [r4(cx / n), r4(cy / n), r4(cz / n), r4(w / n)]


def W(u, v):
    """Plan (east, north) to world (x, z)."""
    return -v, -u


IDENTITY = [0.0, 0.0, 0.0, 1.0]
# Limewashed walls use the cracked render at a broad scale, so it reads as
# soft weathering rather than blotches at arm's length.
PERIOD = {"concrete": 8.5, "pool": 7.3, "limewash": 3.9, "roof_tile": 2.1, "wood": 1.05, "planks": 1.6, "sandstone": 2.4,
          "cobblestone": 1.8, "log_ends": 1.2, "rubble": 1.5, "soil": 6.0, "reed_bed": 1.0, "sand": 3.0, "paving": 2.6, "marble": 2.0, "metal_shutter": 0.9,
          "red_brick": 1.4, "brick": 1.4, "plaster": 4.0}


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
    if texture == "paving" and size[1] >= 0.5 and shape == "box":
        # Upright masonry is coursed rubble in walls, towers and plinths, and
        # dressed sandstone in piers and voussoirs: the paving flags would
        # read as a flat checker on a wall.
        texture = "rubble" if max(size[0], size[2]) >= 1.5 else "sandstone"
    if texture:
        mat["texture"] = texture
        if texture == "casement":
            # Two casements share the tile, one on each face of the pane;
            # half the panes are turned round, so neighbours rarely match.
            d["texture_repeats"] = [0.5, 1, 0.5]
            if hash1(pos[0], pos[1], pos[2], 31.0) > 0:
                d["rot"] = q_mul(d["rot"], yaw_q(math.pi))
        elif texture in ("geranium", "shopfront"):
            d["texture_repeats"] = [1, 1, 1]
        elif "repeats" in extra:  # set per axis: a stretched grain (straw, thatch)
            d["texture_repeats"] = [r4(max(v, 0.05)) for v in extra["repeats"]]
        else:
            # Rubble is drawn at true stone size wherever it is laid.
            per = PERIOD[texture] if texture == "rubble" else extra.get("period", PERIOD[texture])
            d["texture_repeats"] = [r4(max(v / per, 0.05)) for v in size]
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
        self.rails = {}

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


def fbox(f, name, a, y, b, sa, sy, sb, color, texture="limewash", local=None, rough=0.92):
    """Collision plus its tinted, textured skin."""
    fsolid(f, name, a, y, b, sa, sy, sb, local)
    fdeco(f, "box", a, y, b, sa, sy, sb, color, rough, local=local, texture=texture)


ROT_X = lambda t: axis_q((1, 0, 0), t)  # noqa: E731
ROT_Z = lambda t: axis_q((0, 0, 1), t)  # noqa: E731
ROT_Y = lambda t: axis_q((0, 1, 0), t)  # noqa: E731


def hash1(*xs):
    """A repeatable pseudo-random value in [-1, 1] from a few numbers."""
    h = math.sin(sum(x * k for x, k in zip(xs, (12.9898, 78.233, 37.719, 4.581, 91.17, 23.3))) + 0.5) * 43758.5453
    return (h - math.floor(h)) * 2.0 - 1.0


def _beam_seg(f, p0, p1, t, color, depth, wobble, const_b=None):
    a0, y0, b0 = p0
    a1, y1, b1 = p1
    da, dy, db = a1 - a0, y1 - y0, b1 - b0
    if const_b is None:
        const_b = abs(db) < 1e-6
    length = math.sqrt(da * da + dy * dy + db * db)
    mid = ((a0 + a1) / 2, (y0 + y1) / 2, (b0 + b1) / 2)
    # Hand-hewn oak: each length a little thicker or thinner, a little
    # twisted out of true, never a sawn strip.
    tt = t * (1.0 + 0.12 * wobble)
    # Record the full vertical envelope of each sagging rail, including
    # the jetty. A row of windows needs clearance across the whole face.
    if _warp[0] is not None and abs(dy) < 0.3 * math.hypot(da, db):
        wall = mid[2] if const_b else mid[0]
        face = ("+" if wall > 0 else "-") + ("b" if const_b else "a")
        f.rails.setdefault(face, []).append((min(y0, y1) - tt / 2, max(y0, y1) + tt / 2))
    twist = 0.025 * wobble
    if const_b:  # in a plane of constant b: strip along a/y
        local = q_mul(ROT_Z(math.atan2(dy, da)), ROT_X(twist))
        fdeco(f, "box", mid[0], mid[1], mid[2], length + t * 0.35, tt, depth, color, 0.85, local=local,
              texture="wood")
    else:  # constant a: strip along b/y
        local = q_mul(ROT_X(-math.atan2(dy, db)), ROT_Z(twist))
        fdeco(f, "box", mid[0], mid[1], mid[2], depth, tt, length + t * 0.35, color, 0.85, local=local,
              texture="wood")


def beam(f, a0, y0, b0, a1, y1, b1, t=0.18, color=None, depth=0.22, n=None, plane=None):
    """A timber on a facade between two local points in a plane of constant
    a or b (its thickness points out of the wall). The oak stands 11 cm
    proud of the render, as at the Ploenlein, so each member throws a shadow
    line across the infill in the raking sun.

    Old Franconian frames are never true: posts lean one to three degrees,
    rails sag between the posts under the storey above and every hewn
    member bows. Each timber is drawn as a smooth bow of up to four short
    lengths, its ends nudged within the wall plane, so no facade shows a
    ruler-straight line at play distance. The wall itself is unchanged."""
    color = _timber[0] if color is None else color
    key = (f.x, f.z, a0 + 2 * a1, y0 + 3 * y1, b0 + 5 * b1)
    # `plane` names the wall a vertical member stands on ("a": a face of
    # constant a, a gable; "b": a long wall), where its ends alone cannot
    # tell: a post on a gable must lean and bow in the gable, not out of it.
    if plane is not None and abs(a1 - a0) < 1e-6 and abs(b1 - b0) < 1e-6:
        in_b = plane == "b"
    else:
        in_b = abs(b1 - b0) < 1e-6
    # The two in-plane axes: (along, up) as (a, y) or (b, y).
    s0 = a0 if in_b else b0
    s1 = a1 if in_b else b1
    ds, dy = s1 - s0, y1 - y0
    length = math.hypot(ds, dy)
    if length < 1e-6:
        return
    big = t >= 0.12 and length > 0.6  # iron straps and pegs stay true
    # Nudge the ends a few centimetres within the wall plane.
    j = 0.06 if big else 0.02
    s0 += j * hash1(*key, 1.0)
    s1 += j * hash1(*key, 2.0)
    # A rail drawn as one straight length per bay still steps and tilts
    # from bay to bay, so the floor line never runs true along a facade.
    jy = 0.6 * j if not (big and n == 1 and abs(dy) < 0.25 * abs(ds)) else 0.085
    y0 += jy * hash1(*key, 3.0)
    y1 += jy * hash1(*key, 4.0)
    if big and _warp[0] is None and abs(ds) < 0.25 * abs(dy):
        # A post leans out of plumb by one to three degrees, its head
        # carried sideways while its foot stays in the sill.
        lean = math.tan(math.radians(1.5 + 2.5 * abs(hash1(*key, 8.0)))) * abs(dy)
        if y1 > y0:
            s1 += lean * (1 if hash1(*key, 9.0) > 0 else -1)
        else:
            s0 += lean * (1 if hash1(*key, 9.0) > 0 else -1)
    ds, dy = s1 - s0, y1 - y0
    length = math.hypot(ds, dy)
    nx, ny = -dy / length, ds / length  # in-plane normal
    horizontal = abs(dy) < 0.25 * abs(ds)
    if horizontal and ny < 0:
        nx, ny = -nx, -ny
    # Rails sag (bow downwards); posts and braces bow either way.
    span = min(length, 3.5)
    if not big:
        bow = 0.0
    elif horizontal:
        bow = -(0.05 + 0.05 * abs(hash1(*key, 5.0))) * span
    else:
        bow = (0.035 + 0.04 * abs(hash1(*key, 5.0))) * span * (1 if hash1(*key, 6.0) > 0 else -1)
    # Settled facades already lean with the building. A second full
    # lean or bow can carry a post or rail into the adjoining casement.
    if _warp[0] is not None:
        bow *= 0.2
    if not big or length < 1.2 or _far[0]:
        n = 1
    elif n is None:
        n = 2 if length < 4.5 else 3
    # Hewn timber bows smoothly; a little unevenness, never a broken stick.
    pts = []
    for i in range(n + 1):
        u = i / n
        k = 4 * u * (1 - u)  # a parabola, zero at the ends
        kink = 0.0 if i in (0, n) else 0.12 * bow * hash1(*key, 7.0 + i)
        ss = s0 + ds * u + nx * (bow * k + kink)
        yy = y0 + dy * u + ny * (bow * k + kink)
        c = a0 if not in_b else b0
        if _warp[0] is not None:
            ss, yy = _warp[0](in_b, c, ss, yy)
        pts.append((ss, yy, c))
    for i in range(n):
        (sa, ya, c), (sb, yb, _c) = pts[i], pts[i + 1]
        if in_b:
            p0, p1 = (sa, ya, c), (sb, yb, c)
        else:
            p0, p1 = (c, ya, sa), (c, yb, sb)
        _beam_seg(f, p0, p1, t, color, depth, hash1(*key, 11.0 + i), const_b=in_b)


_far = [False]  # backdrop houses: one straight length per timber


class Warp:
    """How an old timber-framed body has settled: the storeys above the
    stone ground floor sag towards the middle of each long wall (down to the
    roof's own eave sag at the wall head), one gable sits lower than the
    other and each face leans a degree out of plumb. Applied to every timber
    and window on the facade, so the floor lines, the windows and the eaves
    sag together, as they do on a real house."""

    def __init__(self, f, L, D, y0, H, Ltot):
        self.L, self.D, self.y0, self.H, self.Ltot = L, D, y0, H, Ltot
        self.prof = roof_sag(f, L, D, Ltot, True)
        self.skew = self.prof[4] - self.prof[0]
        # Where the eaves dip deeper than the tiles are thick, the wall head
        # is drawn that much lower, so it never shows through the roof.
        self.drop = max(0.0, -min(self.prof) - 0.28)
        self.sag_d = 0.12 + 0.08 * abs(hash1(f.x, f.z, 13.0))
        self.lean_a = math.tan(math.radians(1.2 + 1.0 * abs(hash1(f.x, f.z, 14.0)))) * (1 if hash1(f.z, 15.0) > 0 else -1)
        self.lean_b = math.tan(math.radians(1.1 + 0.9 * abs(hash1(f.x, f.z, 16.0)))) * (1 if hash1(f.x, 17.0) > 0 else -1)

    def __call__(self, in_b, c, s, y):
        if y < self.y0 - 0.3:
            return s, y
        k = max(0.0, min(1.0, (y - self.y0) / (self.H - self.y0)))
        w = 0.3 + 0.7 * k
        h = min(y, self.H) - self.y0
        if in_b:  # a long wall: the roof's sag and skew along a
            return s + self.lean_a * h, y + w * sag_dy(s, self.Ltot, self.prof)
        u = max(0.0, min(1.0, s / self.D + 0.5))
        end = self.skew * (0.5 if c > 0 else -0.5)
        return s + self.lean_b * h, y + w * (end - self.sag_d * 4 * u * (1 - u))

    def corner(self, a, y, b):
        a2, y2 = self(True, b, a, y)
        b2, _ = self(False, a, b, y)
        return a2, y2, b2


_warp = [None]


# Weathered oak boards for the "wood" texture (it is already a grey-brown
# board): silvered, sun-bleached, honey and tarred.
HALF_CYL = {"half": {"source": "cylinder", "face": "negative_x"}}
HALF_EGG = {"half": {"source": "sphere", "face": "negative_y"}}
WEATHERED = (0xE4D8C6, 0xD6CCBE, 0xE8D4B4, 0xCDBEA8, 0xDCC8AC)


def basis_q(x_axis, y_hint):
    """The rotation turning local +x onto `x_axis` and local +y as near as
    it can onto `y_hint` (both in the frame's (a, y, b) axes)."""
    def norm(v):
        n = math.sqrt(sum(c * c for c in v))
        return tuple(c / n for c in v)

    def cross(p, q):
        return (p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0])

    x = norm(x_axis)
    z = norm(cross(x, y_hint))
    y = cross(z, x)
    m = ((x[0], y[0], z[0]), (x[1], y[1], z[1]), (x[2], y[2], z[2]))
    tr = m[0][0] + m[1][1] + m[2][2]
    if tr > 0:
        s_ = math.sqrt(tr + 1.0) * 2
        q = ((m[2][1] - m[1][2]) / s_, (m[0][2] - m[2][0]) / s_, (m[1][0] - m[0][1]) / s_, 0.25 * s_)
    elif m[0][0] > m[1][1] and m[0][0] > m[2][2]:
        s_ = math.sqrt(1.0 + m[0][0] - m[1][1] - m[2][2]) * 2
        q = (0.25 * s_, (m[0][1] + m[1][0]) / s_, (m[0][2] + m[2][0]) / s_, (m[2][1] - m[1][2]) / s_)
    elif m[1][1] > m[2][2]:
        s_ = math.sqrt(1.0 + m[1][1] - m[0][0] - m[2][2]) * 2
        q = ((m[0][1] + m[1][0]) / s_, 0.25 * s_, (m[1][2] + m[2][1]) / s_, (m[0][2] - m[2][0]) / s_)
    else:
        s_ = math.sqrt(1.0 + m[2][2] - m[0][0] - m[1][1]) * 2
        q = ((m[0][2] + m[2][0]) / s_, (m[1][2] + m[2][1]) / s_, 0.25 * s_, (m[1][0] - m[0][1]) / s_)
    return [r4(c) for c in q]


def strut(f, p0, p1, w, h, color, rough=0.85, tex="wood", up=(0.0, 1.0, 0.0), shape="box", **extra):
    """A length of timber (or iron) from local p0 to p1, w wide and h deep."""
    d = tuple(b - a for a, b in zip(p0, p1))
    n = math.sqrt(sum(c * c for c in d))
    if n < 1e-4:
        return
    if abs(sum(a * b for a, b in zip(d, up))) > 0.98 * n * math.sqrt(sum(c * c for c in up)):
        up = (1.0, 0.0, 0.0) if abs(d[0]) < 0.9 * n else (0.0, 0.0, 1.0)
    mid = tuple((a + b) / 2 for a, b in zip(p0, p1))
    fdeco(f, shape, mid[0], mid[1], mid[2], n, h, w, color, rough, local=basis_q(d, up), texture=tex, **extra)


def hewn(u0, u1, v0, v1, y0, y1, color, seed=0.0, n=2, amp=0.04, lean=0.02, tex="wood"):
    """The visible skin of a plan-box timber (its collision drawn elsewhere
    or hidden): a hewn length in `n` pieces along its longest side that
    sags (lying) or leans and bows (standing) by a few centimetres, never
    a ruled bar. The ends stay inside the box's end faces."""
    uc, vc = (u0 + u1) / 2, (v0 + v1) / 2
    f = Frame(uc, vc, 0, 0.0)
    su, sv, sy = u1 - u0, v1 - v0, y1 - y0
    h0, h1 = hash1(u0, v0, y0, seed, 1.0), hash1(u1, v1, y1, seed, 2.0)
    if sy >= max(su, sv):  # a post: its head leans, its shaft bows
        la, lb = lean * sy * h0, lean * sy * h1
        pts = []
        for i in range(n + 1):
            t = i / n
            k = 4 * t * (1 - t)
            pts.append((la * t + amp * k * h1, y0 + sy * t, lb * t - amp * k * h0))
        dims, up = (sv, su), (1.0, 0.0, 0.0)
    else:  # a bearer or rail: it sags between its ends
        along_u = su >= sv
        L = su if along_u else sv
        pts = []
        for i in range(n + 1):
            t = i / n
            k = 4 * t * (1 - t)
            s_ = -L / 2 + L * t
            yy = (y0 + y1) / 2 - amp * k + 0.01 * h0 * (1 - 2 * t)
            side = 0.4 * amp * k * h1
            pts.append((s_, yy, side) if along_u else (side, yy, -s_))
        dims, up = ((sv if along_u else su), sy), (0.0, 1.0, 0.0)
    for p, q in zip(pts, pts[1:]):
        d = [b - a for a, b in zip(p, q)]
        m = math.sqrt(sum(c * c for c in d))
        e = 0.015 / m  # overlap the scarf joints
        p_ = tuple(a - c * e for a, c in zip(p, d))
        q_ = tuple(b + c * e for b, c in zip(q, d))
        strut(f, p_, q_, dims[0], dims[1], color, 0.85, tex, up=up)


def log_ends(f, a0, a1, y0, y1, b, out, seed, density=3.2, fresh=0.5, rim=False):
    """Round and split log ends standing proud of a stack's face (the
    plane b, facing `out` = +1 / -1 along b), in staggered courses with
    the odd big round, pale where freshly cut and grey where weathered.
    With `rim`, each log is a dark barked round whose sawn face, a little
    smaller, stands on its end, so a ring of bark shows round it."""
    rows = max(1, int((y1 - y0) / (0.33 if rim else 0.27)))
    k = 0
    for r in range(rows):
        yc = y0 + (r + 0.5) * (y1 - y0) / rows
        per = max(1, int(density * (a1 - a0) * (y1 - y0) / rows + 0.5))
        for i in range(per):
            h = hash1(seed, r, i, 71.0)
            ac = a0 + (i + 0.5 + 0.35 * h + (0.5 if r % 2 else 0.0)) * (a1 - a0) / (per + 0.5)
            dia = 0.17 + 0.09 * abs(hash1(seed, r, i, 72.0)) + (0.08 if abs(h) > 0.8 else 0.0)
            if rim:
                dia += 0.06 + 0.04 * abs(hash1(seed, r, i, 77.0))
            if ac - dia / 2 < a0 or ac + dia / 2 > a1 or yc + dia / 2 > y1 + 0.05:
                continue
            proud = 0.03 + 0.07 * abs(hash1(seed, r, i, 73.0))
            c = (0xE8C89A, 0xD8B888, 0xC4B49C, 0xB8A890, 0xE0BC8A)[int(abs(hash1(seed, r, i, 74.0)) * 97) % 5]
            if abs(hash1(seed, r, i, 75.0)) > fresh:
                c = shade(c, 0.82)
            yy = yc + 0.03 * hash1(seed, r, i, 76.0)
            if rim:
                bark = (0x4A3A2C, 0x5A4634, 0x3E342A)[int(abs(hash1(seed, r, i, 78.0)) * 31) % 3]
                fdeco(f, "cylinder", ac, yy, b + out * (proud - 0.12), dia, 0.24, dia, bark, 0.95,
                      local=ROT_X(math.pi / 2), texture="concrete", period=0.4)
                fdeco(f, "cylinder", ac, yy, b + out * (proud + 0.005), dia - 0.05, 0.02, dia - 0.05, c, 0.9,
                      local=ROT_X(math.pi / 2), texture="wood", period=0.35)
            else:
                fdeco(f, "cylinder", ac, yy, b + out * (proud - 0.12), dia, 0.24, dia,
                      c, 0.95, local=ROT_X(math.pi / 2), texture="wood", period=0.5)
            k += 1
    return k


FLOWERS = (0xC8323A, 0xD8577A, 0xE8A23A, 0xB8304A)
# The pleated awning cloth darkens its tint, so the colours are bright.
AWNINGS = (0xE0584A, 0x4E9A70, 0x5A7AB0, 0xF09A48)
GLASS = 0x22303A
GLASS_WARM = 0x26221E  # a shop window with a dim, lived-in room behind it


def model(name, pos, scale, seed=0):
    models.append({"name": name, "pos": [r4(p) for p in pos], "rot": yaw_q(seed * 1.3),
                   "scale": [r4(scale * 0.9), r4(scale), r4(scale * 0.9)]})


def window_deco(f, a, y, b, normal, w=0.95, h=1.3, shutter=None, sill=True, mullion=False, head=False,
                flowers=None):
    """A window on a facade: frame, dark glass, sill and shutters. Hero
    windows add a casement mullion and transom over the glass, a moulded head
    that shades it and, optionally, a geranium box on the sill.
    `normal` is the facade's outward axis: '+b', '-b', '+a' or '-a'."""
    axis, sign = normal[1], 1 if normal[0] == "+" else -1
    # Keep casements plumb and level. Follow the sideways movement of
    # the posts, but use one height between rails for the entire row.
    hv = (hash1(a, b, y, f.x, f.z, 31.0), hash1(a, b, y, f.x, f.z, 32.0), hash1(a, b, y, f.z, 33.0))
    if not head and hv[2] > 0.45:
        shutter = None
    if flowers is not None and hv[2] < -0.55:
        flowers = None
    if _far[0]:
        shutter = flowers = None
    warp = _warp[0]
    if warp is not None:
        in_b = axis == "b"
        wall = b if in_b else a
        shift, y = warp(in_b, wall, 0, y)
        rails = f.rails.get(normal, [])
        below = max((hi for lo, hi in rails if hi < y), default=None)
        above = min((lo for lo, hi in rails if lo > y), default=None)
        if below is not None and above is not None:
            # Leave space for the stone sill and moulded head, including
            # on bays without that trim so the whole row stays level.
            h = min(h, above - below - 0.46)
            y = (below + above) / 2 - 0.04
        elif below is not None:
            y = max(y, below + h / 2 + 0.18)
        if in_b:
            a += shift
        else:
            b += shift

    def put(off, along, sy, sz_along, color, depth, rough=0.6, metal=0.0, dy=0.0, tex=None, shape="box"):
        if axis == "b":
            fdeco(f, shape, a + along, y + dy, b + sign * off, sz_along, sy, depth, color, rough, metal,
                  texture=tex)
        else:
            fdeco(f, shape, a + sign * off, y + dy, b + along, depth, sy, sz_along, color, rough, metal,
                  texture=tex)

    # Joiners and owners differ: most frames are white lead paint gone
    # chalky or creamy, some bare oak, a few a faded grey-green. The
    # casement texture is the whole window (frame, bars, curtain and the
    # sky in the glass), tinted by its paint, so one box draws it.
    fc = (FRAME, 0xEDE4D0, FRAME, 0xE2D8C2, 0xB08A66, FRAME, 0xA8B4A4, 0xD8CDB8)[
        int(abs(hash1(round(f.x), round(f.z), round(b if axis == "b" else a), 34.0)) * 8) % 8]
    put(0.075, 0, h + 0.18, w + 0.18, fc, 0.14, 0.45, tex="casement")
    if head:
        # A moulded head proud of the frame: it casts a shadow line on the glass.
        put(0.17, 0, 0.13, w + 0.42, STONE_DARK, 0.2, 0.9, dy=h / 2 + 0.16, tex="paving")
    if sill and (head or mullion):
        put(0.16, 0, 0.08, w + 0.3, STONE_DARK, 0.2, 0.9, dy=-h / 2 - 0.1)
    if shutter is not None:
        # One planked board behind the frame shows as a folded-back,
        # board-and-batten shutter leaf on either side.
        # Sun-faded unevenly: each leaf is repainted on its own schedule.
        fade = (1.0, 0.9, 1.07, 0.95)[round(5 * a + 11 * y) % 4]
        put(0.06, 0, h, w + 0.65, shade(shutter, fade), 0.13, 0.8, tex="planks")
    if flowers is not None:
        # A window box with geraniums, petunias or marguerites spilling over
        # it, each owner's box painted differently (no stamped repeat).
        hsh = round(7 * a + 13 * y + 3 * b) % 4
        box = (0xC08A58, 0x8FAE82, 0xD69A64, 0xB8A488)[hsh]
        bloom = (0xFFFFFF, 0xFFCCE6, 0xFFF0C4, 0xFFE2D8)[(hsh + round(y)) % 4]
        if hv[0] > 0.35:
            # Clay pots on the sill instead of a box.
            for kk in (-1, 1):
                put(0.3, kk * w * 0.25, 0.22, 0.2, (0xA85A3A, 0xB86A48, 0x9A5234)[(hsh + kk) % 3], 0.2, 0.9,
                    dy=-h / 2 + 0.0, shape="cylinder")
        else:
            put(0.36, 0, 0.26, w + 0.1, box, 0.3, 0.85, dy=-h / 2 - 0.02, tex="wood")
        put(0.48, 0, 0.62 - 0.08 * (hsh % 2), w + 0.24, bloom, 0.012, 0.8, dy=-h / 2 + 0.34, tex="geranium")
        da, db = (0.0, sign * 0.36) if axis == "b" else (sign * 0.36, 0.0)
        x, z = f.at(a + da, b + db)
        model("shrub04", (x, f.y + y - h / 2 + 0.1, z), 0.22 + 0.05 * hsh, int(a * 7 + y))
        # Trailing growth hangs over the front of every other box and
        # breaks its straight lower edge against the render.
        if hsh % 2 == 0:
            da, db = (0.3 * (hsh - 1), sign * 0.5) if axis == "b" else (sign * 0.5, 0.3 * (hsh - 1))
            x, z = f.at(a + da, b + db)
            model("privet", (x, f.y + y - h / 2 - 0.42, z), 0.3, int(a * 5 + y * 3))


SHOP_SIGNS = (("BAECKEREI", 0x2F4A3A, 0xE8C878), ("METZGEREI", 0x7A2A22, 0xF2E6C8),
              ("APOTHEKE", 0x1F3A2E, 0xE8D8A8), ("KAFFEEHAUS", 0x3A2A1E, 0xE0B868),
              ("WEINSTUBE", 0x5A1A2A, 0xE8C878), ("BUCHHANDLUNG", 0x22344E, 0xF0E2C0),
              ("UHRMACHER", 0x2A2A2A, 0xD8B060), ("KONDITOREI", 0xF2E6C8, 0x7A2A22),
              ("SCHUHMACHER", 0x4A3420, 0xF2E6C8), ("BLUMEN", 0x2F5A44, 0xF6EED8),
              ("GOLDSCHMIED", 0x1E1E24, 0xD8B060), ("TABAK", 0x6A2A1E, 0xF0E0B8))
_shop = [0]


def shopfront(f, a, b, normal, w, awning, shutter=None, glow=True, named=False):
    """A ground-floor shop window: open planked shutters, six panes of
    dark glass in a white frame, a stall board, a painted name board and a
    pleated cloth awning over it."""
    axis, sign = normal[1], 1 if normal[0] == "+" else -1

    def put(off, sy, s_along, color, depth, dy, rough=0.8, tex=None, local=None, along=0.0, **extra):
        if axis == "b":
            fdeco(f, "box", a + along, dy, b + sign * off, s_along, sy, depth, color, rough, local=local,
                  texture=tex, **extra)
        else:
            fdeco(f, "box", a + sign * off, dy, b + along, depth, sy, s_along, color, rough, local=local,
                  texture=tex, **extra)

    # The display sits behind the glazing bars. Model the contents on
    # signed fronts, where the shop type is legible from the street.
    label = SHOP_SIGNS[_shop[0] % len(SHOP_SIGNS)][0] if named else None
    yaw = {"+b": 0.0, "-b": math.pi, "+a": math.pi / 2, "-a": -math.pi / 2}[normal]

    def display(name, height, scale):
        da, db = (0, 0.115 * sign) if axis == "b" else (0.115 * sign, 0)
        # These shop fittings face local -Z. The bakery's rear shelving
        # must recede into the solid shop, never extend into the street.
        models.append({"name": name, "pos": [r4(c) for c in f.vec(a + da, height, b + db)],
                       "rot": f.rot(yaw_q(yaw + math.pi)), "scale": [r4(c) for c in scale]})

    # Folded-back board shutters frame the window (they also stand proud of the wall).
    put(0.024, 1.45, w + 0.7, shutter if shutter is not None else 0x6A4A2E, 0.05, 1.48, 0.82, "planks")
    # Leave clearance for an eye 25 cm from the collision wall. The
    # outer mullion faces are at 20 cm on named shops and 17 cm elsewhere.
    depth = 0.16 if named else 0.13
    if label == "BUCHHANDLUNG":
        display("bookcase", 0.85, (w / 1.46, 0.59, 0.28))
    else:
        # Keep the shelves visible through the glazing. A high emissive
        # tint washed the bottles and pendant lights out in direct sun.
        extra = {"emissive": [0.075, 0.036, 0.012]} if glow else {}
        put(0.056, 1.25, w, 0xFFFFFF, 0.018, 1.48, 0.69, tex="shopfront", **extra)
    if named:
        put(depth + 0.014, 1.25, w, 0xA9C6CC, 0.01, 1.48, 0.16, opacity=0.16)
        if label == "BLUMEN":
            for j in (-1, 0, 1):
                put(0.115, 0.55, 0.41, 0xFFFFFF, 0.018, 1.17, tex="geranium", along=j * w * 0.29)
        elif label in ("BAECKEREI", "KONDITOREI"):
            display("bread_display", 1.37, (w / 3.4, 1.0, 0.21))
            for y in (0.95, 1.32, 1.68):
                put(0.11, 0.035, w, TIMBER, 0.1, y, tex="wood")
    # Deep mullions give the glazing a reveal even at a grazing angle.
    put(depth / 2 + 0.045, 0.075, w, FRAME, depth - 0.025, 1.78, 0.6)
    for side in (-1, 1):
        put(depth / 2 + 0.05, 1.25, 0.065, FRAME, depth - 0.02, 1.48, 0.6, along=side * w / 6)
    put(depth / 2 + 0.02, 0.11, w + 0.3, STONE, depth + 0.06, 0.8, 0.9, "sandstone")
    tilt = ROT_X(sign * 0.45) if axis == "b" else ROT_Z(-sign * 0.45)  # outer edge hangs lower
    put(0.55, 0.05, w + 0.4, awning, 0.95, 2.72, 0.95, "metal_shutter", local=tilt)
    # A scalloped hem hanging from the front edge of the canvas (the thin
    # piping and iron struts were sub-pixel at play distance and are dropped).
    put(0.963, 0.2, w + 0.4, awning, 0.04, 2.44, 0.95, "metal_shutter")
    if named and len(signs) < 38:
        text, paper, ink = SHOP_SIGNS[_shop[0] % len(SHOP_SIGNS)]
        _shop[0] += 1
        pa, pb = (a, b + sign * 0.12) if axis == "b" else (a + sign * 0.12, b)
        signs.append({"pos": list(f.vec(pa, 2.32, pb)), "yaw": r4(f.yaw + yaw), "size": [r4(min(w + 0.3, 1.9)), 0.3],
                      "text": text, "paper": paper, "ink": ink})


def entrance(f, a, b, normal, color=0x5A3A22, glow=True):
    """A front door with a stone surround, a lit fanlight and a step."""
    axis, sign = normal[1], 1 if normal[0] == "+" else -1

    def put(off, sy, s_along, c, depth, dy, rough=0.85, tex=None, **extra):
        if axis == "b":
            fdeco(f, "box", a, dy, b + sign * off, s_along, sy, depth, c, rough, texture=tex, **extra)
        else:
            fdeco(f, "box", a + sign * off, dy, b, depth, sy, s_along, c, rough, texture=tex, **extra)

    put(0.06, 2.9, 1.6, 0xE8DCCC, 0.12, 1.4, 0.9, "sandstone")
    put(0.1, 2.1, 1.1, color, 0.08, 1.05, 0.7, "planks")
    # Raised oak panels edged by dark stiles, with a brass latch.
    for y in (0.57, 1.53):
        put(0.155, 0.78, 0.82, 0x96673D, 0.055, y, 0.8, "wood")
    da, db = (0.39, sign * 0.21) if axis == "b" else (sign * 0.21, 0.39)
    fdeco(f, "sphere", a + da, 1.05, b + db, 0.12, 0.12, 0.12, 0xDEB86C, 0.4, 0.65)
    # A glazed fanlight over the door: leaded panes in an oak transom
    # under a sandstone lintel, a little warm light from the hall behind.
    extra = {"emissive": [0.16, 0.08, 0.02]} if glow else {}
    put(0.13, 0.4, 1.0, 0xB8A486, 0.03, 2.45, 0.45, "casement", **extra)
    put(0.145, 0.07, 1.06, 0x4A3220, 0.05, 2.22, 0.8, "wood")
    put(0.145, 0.42, 0.06, 0x4A3220, 0.05, 2.45, 0.8, "wood")
    put(0.15, 0.16, 1.5, 0xD8C6A8, 0.16, 2.78, 0.92, "sandstone")
    put(0.2, 0.08, 1.7, STONE, 0.3, 0.04, 0.95, "paving")  # a worn threshold, flush enough to walk over
    # Soft greenery (passable foliage) either side of the door.
    da, db = (0.0, sign * 0.3) if axis == "b" else (sign * 0.3, 0.0)
    for s in (-1, 1):
        oa, ob = (s * 1.15, 0.0) if axis == "b" else (0.0, s * 1.15)
        x, z = f.at(a + da + oa, b + db + ob)
        model("privet" if s < 0 else "shrub03", (x, f.y, z), 0.5, int(a + s))


# --- Houses ----------------------------------------------------------------------------------

def shade(c, k):
    return (min(255, int((c >> 16 & 255) * k)) << 16) | (min(255, int((c >> 8 & 255) * k)) << 8) | \
        min(255, int((c & 255) * k))


# Weathered clay in several firings, and one Mosel slate roof (the
# Beilstein reference), all on the same roof_tile texture.
# Deeper terracotta and burnt-umber firings (the Ploenlein roofs read
# red-brown, not salmon), so the lichen of the tile texture shows through.
ROOF_VARIANTS = (0xDE7254, 0xC45A42, 0xE4865E, 0xB66A56, 0xD2623F, 0x9CA2AE, 0xDB7E5C)


def dormer(f, a, s, kind, D, H, wall, roof):
    """A dormer on the 45 degree slope facing side s (+1 = +b): a gabled
    'Gaube' or a wide shed dormer with a lower pitch. The body is buried in
    the roof behind its window face; visual only (the roof solid is unchanged)."""
    bf = D / 2 - 1.5  # the dormer face, 1.5 m up the slope from the wall line
    y0 = H + 1.6
    w, y1 = (1.6, H + 3.0) if kind == "gable" else (2.6, H + 2.7)
    dep = 1.9
    fdeco(f, "box", a, (y0 + y1) / 2, s * (bf - dep / 2), w, y1 - y0, dep, wall, 0.92, texture="limewash")
    wy = (y0 + y1) / 2 + 0.1  # sill clear of the tiles in front
    ww = w - 0.55 if kind == "gable" else w - 0.7
    fdeco(f, "box", a, wy, s * (bf + 0.03), ww + 0.16, 1.0, 0.07, FRAME, 0.45, texture="casement")
    if kind == "gable":
        hs = w / 2 + 0.22
        yr = y1 + hs - 0.05
        back = D / 2 + 0.28 + H - yr
        length = bf + 0.3 - back
        bc = s * (bf + 0.3 + back) / 2
        for k in (1, -1):
            fdeco(f, "box", a + k * (hs / 2 + 0.04), yr - hs / 2 + 0.04, bc, hs * math.sqrt(2), 0.12, length,
                  roof, 0.8, local=ROT_Z(-k * math.pi / 4), texture="roof_tile")
        dsz = (w / 2) * math.sqrt(2)
        fdeco(f, "box", a, y1, s * (bf - 0.51), dsz, dsz, 1.0, wall, 0.92, local=ROT_Z(math.pi / 4),
              texture="limewash")
    else:
        th, ln = 0.3, 2.25
        cb = bf + 0.3 - ln / 2 * math.cos(th)
        cy = y1 + 0.12 + ln / 2 * math.sin(th)
        fdeco(f, "box", a, cy, s * cb, w + 0.3, 0.12, ln, roof, 0.8, local=ROT_X(s * th), texture="roof_tile")
        # The cheek under the shed slab, so no daylight shows between body and roof.
        fdeco(f, "box", a, cy - 0.36, s * (cb - 0.12), w, 0.6, ln - 0.3, wall, 0.92, local=ROT_X(s * th),
              texture="limewash")


def roof_sag(f, L, D, Ltot, on, scale=0.0):
    """The settled line of an old ridge `Ltot` long: its drop (m) at the
    gables and at the quarter points between, each rafter bay creeping on
    its own, so the ridge and eaves undulate rather than bow as one arc."""
    if not on:
        return (0.0,) * 5
    # A short out-building's ridge still creeps: kiosks and sheds keep a
    # hand's breadth of dip however short they are.
    sag = (0.42 + 0.28 * abs(hash1(f.x, f.z, L, 9.0))) * max(0.22 if scale > 0 else 0.0,
                                                             min(1.0, (Ltot - 4.0) / 8.0))
    if abs(L - D) < 0.5:
        sag *= 0.3  # a square tower roof is braced from all four walls
    if scale > 0:
        sag *= scale
    skew = 0.08 * hash1(f.x, f.z, 4.0) * min(1.0, Ltot / 10.0)
    k = [0.0, 0.62 + 0.3 * abs(hash1(f.x, L, 1.0)), 0.75 + 0.25 * abs(hash1(f.z, L, 2.0)),
         0.62 + 0.3 * abs(hash1(f.x, f.z, 3.0)), 0.0]
    return tuple(-sag * k[i] + skew * (i / 4 - 0.5) for i in range(5))


def sag_dy(a, Ltot, prof):
    t = max(0.0, min(1.0, a / Ltot + 0.5)) * 4
    i = min(3, int(t))
    return prof[i] + (prof[i + 1] - prof[i]) * (t - i)


def gable_roof(f, L, D, H, wall, roof, timbered, overhang=0.5, chimney=None, fascia=True, dormers=(),
               solid_body=False, eave_course=False, sag_scale=0.0, gable_tex="limewash", gable_at=None):
    """A 45 degree roof over an L x D body of height H: a diamond prism for
    the gables (half of it inside the body) and two tile slabs."""
    s = D / math.sqrt(2)
    fsolid(f, "roof", 0, H, 0, L, s, s, ROT_X(math.pi / 4))
    # Three half-size diamonds fill the same triangle above the eaves,
    # without the lower point poking out below an overhanging storey.
    # Where the entire diamond fits inside a solid upper floor, one does.
    parts = ((D / 4, 0), (0, -D / 4), (0, D / 4))
    if (not fascia or solid_body) and H - D / 2 >= 3.1:
        parts = ((0, 0),)
    slope = (D / 2 + overhang) * math.sqrt(2)
    thick = 0.24
    # An old roof sags between its gables as the rafters creep: the ridge,
    # the eaves and both slopes dip up to 30 cm mid-span on a long house in a
    # smooth curve of four lengths, one gable a hand lower than the other.
    # Never a ruled line. (Capped so the wall head stays inside the tiles.)
    Ltot = L + 2 * overhang * 0.8
    prof = roof_sag(f, L, D, Ltot, fascia or sag_scale > 0, sag_scale)
    nseg = 3 if any(prof) else 1
    nodes = [(-Ltot / 2 + Ltot * i / nseg, sag_dy(-Ltot / 2 + Ltot * i / nseg, Ltot, prof))
             for i in range(nseg + 1)]
    sag_parts = []
    for (a0_, y0_), (a1_, y1_) in zip(nodes, nodes[1:]):
        sag_parts.append(((a0_ + a1_) / 2, (y0_ + y1_) / 2, math.atan2(y1_ - y0_, a1_ - a0_),
                          math.hypot(a1_ - a0_, y1_ - y0_) + 0.05))

    def tile_parts(run):
        # At a bend, the ridge and eave corners swing opposite ways.
        # Extend only the joining ends by the projected half-depth times
        # tan(half the bend angle), leaving both outer verges unchanged.
        radius = (run + thick) / (2 * math.sqrt(2))
        laps = [0.0]
        for left, right in zip(sag_parts, sag_parts[1:]):
            laps.append(radius * math.tan(abs(left[2] - right[2]) / 2))
        laps.append(0.0)
        for (a, y, tilt, length), left, right in zip(sag_parts, laps, laps[1:]):
            shift = (right - left) / 2
            yield a + shift * math.cos(tilt), y + shift * math.sin(tilt), tilt, length + left + right

    def sag_at(a_):
        return sag_dy(a_, Ltot, prof)

    # The gable infill stands under each verge at the height the ridge has
    # there, short enough that it never shows through the dipped tiles.
    width = s if len(parts) == 1 else s / 2
    Lg = L if gable_at is None else gable_at
    seg = 1.2 if nseg > 1 else Lg - 0.02
    for e in ((-1, 1) if nseg > 1 else (0,)):
        ac = e * (Lg / 2 - 0.01 - seg / 2)
        yc = sag_at(e * Lg / 2) - 0.02 if nseg > 1 else 0.0
        for dy, db in parts:
            fdeco(f, "box", ac, H + dy + yc, db, seg, width, width, wall, 0.92,
                  local=ROT_X(math.pi / 4), texture=gable_tex)
    for side in (1, -1):
        theta = side * math.pi / 4
        d = (0.0, -math.sin(math.pi / 4), side * math.cos(math.pi / 4))  # from ridge towards the eave
        n = (0.0, math.cos(math.pi / 4), side * math.sin(math.pi / 4))
        cy = H + D / 2 + d[1] * slope / 2 + n[1] * thick / 2
        cb = d[2] * slope / 2 + n[2] * thick / 2
        for (sa_, dy_, tilt_, ln_) in tile_parts(slope):
            fdeco(f, "box", sa_, cy + dy_, cb, ln_, thick, slope, roof, 0.8,
                  local=q_mul(ROT_Z(tilt_), ROT_X(theta)), texture="roof_tile",
                  period=1.95 + 0.13 * (int(L + D) % 4))
        if eave_course:
            # A doubled, weathered course of tiles along the eave: its
            # thickness throws a shadow line and the lower edge darkens
            # with run-off, so the slope no longer reads as one flat sheet.
            ln = 1.1
            off = slope / 2 - ln / 2
            for (sa_, dy_, tilt_, ln_) in tile_parts(ln):
                fdeco(f, "box", sa_, cy + d[1] * off + n[1] * 0.1 + dy_, cb + d[2] * off + n[2] * 0.1, ln_ + 0.02,
                      thick, ln, shade(roof, 0.8), 0.86, local=q_mul(ROT_Z(tilt_), ROT_X(theta)),
                      texture="roof_tile", period=1.95 + 0.13 * (int(L + D) % 4))
        # Fascia boards along the eaves (left off the distant backdrop houses).
        if fascia:
            for (sa_, dy_, tilt_, ln_) in sag_parts:
                fdeco(f, "box", sa_, H - overhang - 0.055 + dy_, side * (D / 2 + overhang + 0.025), ln_,
                      0.23, 0.16, _timber[0], 0.8, local=ROT_Z(tilt_), texture="wood")
    for (sa_, dy_, tilt_, ln_) in sag_parts:  # raised cap course, sagging with the ridge
        fdeco(f, "box", sa_, H + D / 2 + 0.235 + dy_, 0, ln_ + 0.1, 0.31, 0.42, shade(roof, 1.13), 0.8,
              local=ROT_Z(tilt_), texture="roof_tile", period=1.2)
    for (da, ds, kind) in dormers:
        dormer(f, da, ds, kind, D, H + sag_at(da), wall, roof)
    if chimney is not None:
        ca, cb = chimney
        top = H + D / 2 + 0.9
        bottom = H + (D / 2 - abs(cb))
        fbox(f, "wall", ca, (top + bottom) / 2, cb, 0.7, top - bottom, 0.7, 0xD8C8B8, "paving")
        fdeco(f, "box", ca, top + 0.06, cb, 0.85, 0.12, 0.85, STONE_DARK, 0.9)
    if timbered:
        # Frame the attic lights between paired posts. The upper storey
        # already supplies the bottom rail. Tie each brace into a post.
        for end in (1, -1):
            a = end * (L / 2 + 0.035)
            for side in (-1, 1):
                post = side * D / 4
                beam(f, a, H, post, a, H + D / 4, post, plane="a", n=1)
                # Brace the outer triangle from the post foot to the rafter.
                beam(f, a, H, post, a, H + D / 8, side * 3 * D / 8, depth=0.12, n=1)


def bays(width, bay=2.4):
    """Centres of the timber bays across a facade `width` wide."""
    n = max(2, round(width / bay))
    return [-width / 2 + width * (i + 0.5) / n for i in range(n)]


def facade_timber(f, L, D, y0, y1, floors, bay=2.4, skip_faces=(), hero_faces=(), jetty=False, glazed=("a", "b")):
    """Half-timbering over the walls between y0 and y1: posts, rails at each
    floor and braces in the end panels, on all four faces."""
    # A single square oak post turns the corner, instead of intersecting
    # a post on the gable with a second one on the long wall.
    for a in (-L / 2, L / 2):
        for b in (-D / 2, D / 2):
            # The corner post kinks a few centimetres at mid-height, like
            # the rest of the frame, but its foot and head stay on the corner.
            # The head leans a little off plumb and the shaft bows between.
            head = (a + 0.06 * hash1(a, b, f.x, 3.0), y1, b)
            mid = (a + 0.03 * hash1(a, b, f.x, 3.0) + 0.08 * hash1(a, b, f.x, f.z), (y0 + y1) / 2, b)
            foot = (a, y0, b)
            if _warp[0] is not None:
                foot, mid, head = (_warp[0].corner(*p) for p in (foot, mid, head))
            _beam_seg(f, foot, mid, 0.31, _timber[0], 0.31, hash1(a, b, f.z, 1.0))
            _beam_seg(f, mid, head, 0.31, _timber[0], 0.31, hash1(a, b, f.z, 2.0))
    for face, half, other in (("b", D / 2, L), ("a", L / 2, D)):
        n = max(2, round(other / bay))
        for sign in (1, -1):
            if ("+" if sign > 0 else "-") + face in skip_faces:
                continue
            off = sign * (half + 0.035)
            # The street fronts players study bow in every length; elsewhere a
            # post bows once and a rail runs straight from post to post, the
            # whole floor line sagging with the settled frame.
            hero_side = ("+" if sign > 0 else "-") + face in hero_faces
            pn, rn = (None, None) if hero_side else (2, 1)
            for i in range(1, n):
                t = -other / 2 + other * i / n
                if face == "b":
                    beam(f, t, y0, off, t, y1, off, n=pn, plane="b")
                else:
                    beam(f, off, y0, t, off, y1, t, n=pn, plane="a")
            for k in range(floors + 1):
                if k == 0 and jetty:
                    continue  # the jetty beam already marks the storey line
                yy = y0 + (y1 - y0) * k / floors
                # Each rail sags in its own bay, between the posts that carry it.
                cuts = [-other / 2 + other * i / n for i in range(n + 1)] if not _far[0] else [-other / 2, 0, other / 2]
                for c0, c1 in zip(cuts, cuts[1:]):
                    e0 = c0 - (0.08 if c0 > -other / 2 else 0.0)
                    e1 = c1 + (0.08 if c1 < other / 2 else 0.0)
                    if face == "b":
                        beam(f, e0, yy, off, e1, yy, off, t=0.2, n=rn)
                    else:
                        beam(f, off, yy, e0, off, yy, e1, t=0.2, n=rn)
            # Braces in the corner panels of each storey (the "Mann" figure);
            # under the windows of a glazed hero face they become short foot braces.
            low = ("+" if sign > 0 else "-") + face in hero_faces
            if face in glazed and not low:
                continue
            for k in range(floors):
                ya, yb = y0 + (y1 - y0) * k / floors, y0 + (y1 - y0) * (k + 1) / floors
                step = other / n
                if low:
                    yb = ya + min(0.55, (yb - ya) / 2 - 0.95)
                for corner in (-1, 1):
                    t0 = corner * other / 2
                    t1 = corner * (other / 2 - step * (0.34 if low else 1.0))
                    if low:
                        t0, t1 = t1, t0
                    if face == "b":
                        beam(f, t0, ya + 0.1, off, t1, yb - 0.1, off, t=0.13)
                    else:
                        beam(f, off, ya + 0.1, t0, off, yb - 0.1, t1, t=0.13)


def house(u, v, phi, L, D, H, wall, tier, roof=ROOF, timbered=True, shutter=None, jetty=True,
          ground=0xF6F2EA, chimney=True, door_side=1, skip_faces=(), detail=True, hero=(), bay=2.4,
          awning=None, far=False):
    """A solid village house: L along its ridge, D deep, H to the eaves. It
    blocks movement and shots; only its skin is decorated."""
    f = Frame(u, v, phi, tier)
    if far:
        # Across the lake only the faces turned towards the town are ever
        # seen; the backs keep their render but not their dressing.
        tu, tv = -u, -v
        n_ = math.hypot(tu, tv)
        pa = (math.cos(math.radians(phi)), math.sin(math.radians(phi)))
        pb = (math.sin(math.radians(phi)), -math.cos(math.radians(phi)))
        for name_, (nu, nv) in (("+a", pa), ("-a", (-pa[0], -pa[1])), ("+b", pb), ("-b", (-pb[0], -pb[1]))):
            if (nu * tu + nv * tv) / n_ < -0.25 and name_ not in skip_faces:
                skip_faces = tuple(skip_faces) + (name_,)
    g = 3.1  # ground storey height
    j = 0.35 if jetty else 0.0  # upper storeys overhang the street
    bottom = -1.0
    # Vary local lime and sand tints between neighbouring street fronts.
    seed = int(abs(u * 3 + v * 7))
    ground = (ground, 0xF5DCB9, 0xEED6C3, 0xE3DFCF)[seed % 4]
    # Warm lime on the shadowed fork and the two market returns. Keep
    # the plaster a little lighter here than on the sunlit shop fronts.
    shaded = (u, v) in ((-12, 8), (-10, -14), (-44, 32))
    if shaded:
        ground = 0xFFE7BD
    _timber[0] = TIMBERS[(seed // 3) % len(TIMBERS)] if timbered and detail else TIMBER
    _far[0] = not detail or far
    wp = Warp(f, L + 2 * j, D + 2 * j, g, H, L + 2 * j + 0.8) if detail else None
    _warp[0] = wp
    # The ground storeys are the worn part of a street front: dressed
    # sandstone ashlar under the timbering (as at the Ploenlein), or old
    # render with patched, weathered plaster (kept light on the shaded fork).
    # Both read more textured than the painted lime upstairs, so the street
    # level holds contrast in the shade.
    if detail and not shaded and seed % 3 == 0:
        gtex, gcol, gper = "sandstone", 0xFFEAD2, 2.5
    elif detail:
        gtex, gcol, gper = "concrete", shade(ground, 1.1), 5.2
    else:
        gtex, gcol, gper = "limewash", ground, None
    fsolid(f, "wall", 0, (g + bottom) / 2, 0, L, g - bottom, D)
    fdeco(f, "box", 0, (g + bottom) / 2, 0, L, g - bottom, D, gcol, 0.93, texture=gtex,
          **({"period": gper} if gper else {}))
    # Each front was limewashed in its own year: the render's cracks and
    # stains sit at a different scale per house and the paint has aged a
    # touch lighter or duller, so neighbours of one colour no longer stamp
    # the same flat sheet (same collision; the skin is still one box).
    fsolid(f, "wall", 0, (H + g) / 2, 0, L + 2 * j, H - g, D + 2 * j)
    Ht = H - (wp.drop if wp else 0.0)
    fdeco(f, "box", 0, (Ht + g) / 2, 0, L + 2 * j, Ht - g, D + 2 * j,
          shade(wall, (1.0, 0.95, 1.03, 0.97, 0.93)[seed % 5]) if detail else wall, 0.92,
          texture="limewash", period=3.9 * ((0.8, 1.25, 1.55, 1.0, 1.4)[(seed // 2) % 5] if detail else 1.0))
    if j:
        # The jetty sill: one beam ring under the overhanging upper storeys.
        # It is four hewn sills, each sagging a hand's breadth between the
        # corners where the posts below carry it.
        La, Db = L + 2 * j + 0.29, D + 2 * j + 0.29
        for along, span, across, in_b in ((La, La, Db, True), (Db, Db, La, False)):
            for side in (-1, 1):
                sag = 0.06 + 0.06 * abs(hash1(f.x, f.z, side, span))
                n = 1 if _far[0] else 2  # across the lake the sag is sub-pixel
                pts = []
                c = side * (across / 2 - 0.15)
                for i in range(n + 1):
                    u_ = i / n
                    pt = (-span / 2 + span * u_, g + 0.08 - sag * 4 * u_ * (1 - u_))
                    pts.append(wp(in_b, c, *pt) if wp else pt)
                for (s0, y0_), (s1, y1_) in zip(pts, pts[1:]):
                    p0, p1 = ((s0, y0_, c), (s1, y1_, c)) if in_b else ((c, y0_, s0), (c, y1_, s1))
                    _beam_seg(f, p0, p1, 0.27, _timber[0], 0.3, hash1(f.x, s0, side))
        if hero:
            # Contact shade under the jetty: the overhang keeps sky light off
            # the top of the ground storey, so the soffit line reads as depth.
            fdeco(f, "box", 0, g - 0.23, 0, L + 0.03, 0.4, D + 0.03, shade(gcol, 0.66), 0.95, texture=gtex,
                  **({"period": gper} if gper else {}))
    if hero:
        # Eave shadow and soot: the oversailing roof keeps sky light and
        # rain off the top of the render, so a dull, slightly greyed course
        # under the eaves grounds the roof on the walls instead of the plaster
        # meeting the tiles as one flat even colour. Timbers stay proud of it.
        r_, g_, b_ = wall >> 16 & 255, wall >> 8 & 255, wall & 255
        m_ = (r_ + g_ + b_) / 3
        grey = (int((r_ * 0.72 + m_ * 0.28) * 0.8) << 16) | (int((g_ * 0.72 + m_ * 0.28) * 0.8) << 8) | \
            int((b_ * 0.72 + m_ * 0.28) * 0.8)
        # It sags with the eaves in four lengths, each wrapping both long walls.
        Lb = L + 2 * j + 0.024
        for i in range(4):
            a0_, a1_ = -Lb / 2 + Lb * i / 4, -Lb / 2 + Lb * (i + 1) / 4
            y0_, y1_ = (H - 0.19 + wp(True, D, aa, H)[1] - H for aa in (a0_, a1_))
            fdeco(f, "box", (a0_ + a1_) / 2, (y0_ + y1_) / 2, 0, Lb / 4 + 0.03, 0.36, D + 2 * j + 0.024, grey, 0.96,
                  local=ROT_Z(math.atan2(y1_ - y0_, Lb / 4)), texture="limewash", period=2.7)
    floors = max(1, round((H - g) / 2.8))
    if timbered:
        facade_timber(f, L + 2 * j, D + 2 * j, g, H, floors, bay, skip_faces, hero, jetty=bool(j))
    if roof == ROOF:
        roof = ROOF_VARIANTS[seed % len(ROOF_VARIANTS)]
    # Dormers break the long roof lines as in the Bamberg and Rothenburg
    # references: two on a street (hero) slope of a long house, one on some
    # back slopes, gabled and shed types alternating. None on the backdrop.
    drm = []
    if detail and D + 2 * j >= 7.5:
        for k, s in enumerate((1, -1)):
            side = ("+" if s > 0 else "-") + "b"
            if side in skip_faces:
                continue
            if side in hero:
                spots = (-0.27 * L, 0.04 * L if s > 0 else 0.27 * L) if L >= 12 else (-0.12 * L,)
            elif (u, v, side) == (-10, -14, "-b"):
                # The back slope of the apricot house faces the market.
                spots = (-0.16 * L,)
            elif (seed + k) % 2 == 0:
                spots = (-0.2 * L,) if s > 0 else (0.15 * L,)
            else:
                continue
            for i, da in enumerate(spots):
                drm.append((da, s, "gable" if (seed + i + k) % 2 == 0 else "shed"))
    gable_roof(f, L + 2 * j, D + 2 * j, H, wall, roof, timbered,
               chimney=(L * 0.25, D * 0.18) if chimney else None, fascia=detail, dormers=drm, solid_body=True,
               eave_course=bool(hero))
    if not detail:
        _far[0] = False
        _warp[0] = None
        return f
    awn = AWNINGS[seed % len(AWNINGS)] if awning is None else awning
    # Windows on the long faces, a door and a stone plinth.
    for side in (1, -1):
        normal = ("+" if side > 0 else "-") + "b"
        if normal in skip_faces:
            continue
        if normal in hero:
            hero_face(f, normal, L, L + 2 * j, side * D / 2, side * (D / 2 + j), g, H, floors, bay, shutter,
                      awn, seed)
            continue
        centres = bays(L + 2 * j, bay)
        n = max(2, int(L / 3.0))
        w = min(1.05, (L + 2 * j) / len(centres) - 1.2)
        for i in range(n):
            upper = centres[int((i + 0.5) * len(centres) / n)]
            for k in range(floors):
                y = g + (H - g) * (k + 0.5) / floors
                window_deco(f, upper, y, side * (D / 2 + j), normal, w=w, h=1.4, shutter=shutter)
            a = -L / 2 + L * (i + 0.5) / n
            if side == door_side and i == n // 2:
                door_deco(f, a, side * D / 2, normal)
            elif i % 2 == 0:
                window_deco(f, a, 1.6, side * D / 2, normal, w=1.0, h=1.3, shutter=shutter)
    # Gable windows.
    for end in (1, -1):
        normal = ("+" if end > 0 else "-") + "a"
        if normal in skip_faces:
            continue
        if normal in hero:
            hero_face(f, normal, D, D + 2 * j, end * L / 2, end * (L / 2 + j), g, H, floors, bay, shutter, awn,
                      seed, oriel=wall)
            # Attic windows over the collar beam and a small one near the peak.
            Dj = D + 2 * j
            # A collar above the paired lights and a central stud between
            # them. Keep the two high braces outside the small peak light.
            face = end * (L / 2 + j + 0.035)
            collar = H + Dj / 4 - 0.08
            beam(f, face, collar, -Dj / 4, face, collar, Dj / 4, depth=0.12)
            beam(f, face, H, 0, face, collar, 0, plane="a")
            for s in (-1, 1):
                beam(f, face, collar, s * Dj / 7, face, H + Dj / 2 - 0.7, s * 0.7, depth=0.13)
            for bb in (-Dj / 7, Dj / 7):
                window_deco(f, end * (L / 2 + j), H + 1.05, bb, normal, w=0.7, h=1.0, mullion=True, head=True,
                            flowers=FLOWERS[(seed + 1) % 4] if bb > 0 else None)
            window_deco(f, end * (L / 2 + j), H + Dj / 2 - 1.25, 0, normal, w=0.5, h=0.7, sill=False)
            continue
        window_deco(f, end * (L / 2 + j), H + D / 4, 0, normal, w=0.7, h=0.9, sill=False)
        y = g + (H - g) * 0.5 / floors
        centres = bays(D + 2 * j, bay)
        w = min(1.0, (D + 2 * j) / len(centres) - 1.2)
        b0 = centres[len(centres) // 4]
        for b in (b0, -b0):
            window_deco(f, end * (L / 2 + j), y, b, normal, w=w, h=1.3, shutter=shutter)
    if shaded:
        # Projecting sandstone quoins catch the raking sun along the
        # exposed corners, terminating against the underside of the jetty.
        for sa in (-1, 1):
            for sb in (-1, 1):
                fdeco(f, "box", sa * (L / 2 - 0.14), 1.77, sb * (D / 2 - 0.14),
                      0.51, 2.58, 0.51, 0xF5D8AC, texture="sandstone", period=1.42)
        # Warm wall sconces under the street-side beam. Keep the iron
        # brackets against the wall, above standing eye level.
        outward = -1 if "+b" in hero else 1
        for side in (-1, 1):
            a = side * (L / 2 - 0.62)
            b = outward * (D / 2 + 0.24)
            fdeco(f, "box", a, 2.92, b, 0.085, 0.09, 0.54, IRON, 0.51, 0.5)
            fdeco(f, "box", a, 2.7, b + outward * 0.18, 0.24, 0.36, 0.24, 0xFFD890, 0.4,
                  emissive=[2.5, 1.18, 0.26])
            fdeco(f, "box", a, 2.5, b + outward * 0.18, 0.28, 0.06, 0.28, IRON, 0.47, 0.5)
    # A dressed stone plinth round the foot of the walls.
    # Darkened by splash-back and boot traffic, so the walls sit on the setts.
    if detail and not far:  # (across the lake the plinth and damp are below a pixel)
        fdeco(f, "box", 0, 0.23, 0, L + 0.12, 0.65, D + 0.12, 0x9A8B74, 0.96, texture="concrete", period=1.62)
        # Grime on the setts where the walls meet them: drip and dirt line.
        fdeco(f, "box", 0, 0.024 if hero else 0.012, 0, L + 0.75, 0.012, D + 0.75, 0x2A261E, 0.97, opacity=0.38)
    if not hero and detail and not far:
        # Rising damp and splash-back: a dull, greyed band of render
        # above the plinth, so the walls do not meet the street clean.
        fdeco(f, "box", 0, 0.78, 0, L + 0.03, 0.5, D + 0.03, shade(gcol, 0.72), 0.97, texture="concrete",
              period=2.3, opacity=0.6)
    if hero:
        # Water-stained render immediately above the plinth. The wider
        # dark course at street level reads as a gutter beneath the jetty.
        fdeco(f, "box", 0, 0.66, 0, L + 0.036, 0.27, D + 0.036, shade(gcol, 0.8), texture=gtex,
              period=3.2 if gtex == "concrete" else gper)
        fdeco(f, "box", 0, -0.026, 0, L + 1.38, 0.086, D + 1.38, 0x9E9685, texture="cobblestone", period=1.17)
        fdeco(f, "box", 0, 0.092, 0, L + 0.26, 0.22, D + 0.26, 0x847C67, texture="sandstone", period=1.3)
        fdeco(f, "box", 0, 0.555, 0, L + 0.19, 0.095, D + 0.19, 0xD6BF9F, texture="sandstone")
    # Clusters of low growth at the ends of the dressed plinths. Keep
    # the doors, shop thresholds and the centre of the street clear.
    if hero:
        for sa in (-1, 1):
            for sb in (-1, 1):
                for i, size in enumerate((0.42, 0.31, 0.23)):
                    x, z = f.at(sa * (L / 2 + 0.19), sb * (D / 2 - 0.41 * i))
                    model(("fern02", "shrub04", "grass")[i], (x, f.y + 0.016, z), size, seed + i + sa)
    # Weeds and moss tufts in the gutter where the plinth meets the setts.
    for k, (ta, tb) in enumerate(((0.42, 0.5), (-0.31, -0.5), (0.5, -0.18), (-0.5, 0.27))):
        x, z = f.at(ta * (L + 0.5), tb * (D + 0.5))
        model(("fern02", "shrub02")[(k + seed) % 2], (x, f.y, z), 0.32 + 0.05 * ((k + seed) % 3), seed + k)
    _timber[0] = TIMBER
    _far[0] = False
    _warp[0] = None
    return f


def hero_face(f, normal, ground_w, upper_w, ground_off, upper_off, g, H, floors, bay, shutter, awning, seed, oriel=None):
    """A street front that players look at: a window in every timber bay
    with casements, heads and geranium boxes, and a ground storey of shop
    windows under awnings around a front door."""
    axis = normal[1]
    centres = bays(upper_w, bay)
    step = upper_w / len(centres)
    w = min(1.25, step - 1.2)

    def at(t, off):
        return (off, t) if axis == "a" else (t, off)

    # Project one timber bay above the entrance on gable fronts. Its
    # cheeks, sills and braces sit above the shop threshold.
    door = len(centres) // 2
    out = 1 if normal[0] == "+" else -1
    projection = 0.58 if oriel is not None else 0.0
    if oriel is not None:
        t = centres[door]
        centre = upper_off + out * projection / 2
        fdeco(f, "box", centre, (g + H) / 2, t, projection, H - g, step, oriel, texture="limewash")
        for side in (-1, 1):
            edge = t + side * step / 2
            fdeco(f, "box", centre, (g + H) / 2, edge, projection + 0.14, H - g, 0.15, _timber[0], texture="wood")
            beam(f, ground_off, g - 0.55, edge, upper_off + out * 0.43, g, edge, t=0.15, depth=0.16)
        for k in range(floors + 1):
            fdeco(f, "box", centre, g + k * (H - g) / floors, t, projection + 0.25, 0.21, step + 0.26,
                  _timber[0], texture="wood")
        fdeco(f, "box", centre, H + 0.19, t, projection + 0.36, 0.12, step + 0.38, ROOF_DARK,
              local=ROT_Z(-out * 0.19), texture="roof_tile")
        lights.append({"pos": [r4(c) for c in f.vec(ground_off + out * 0.7, 2.36, t)],
                       "color": [1.0, 0.57, 0.23], "intensity": 98000.0, "range": 6.0, "radius": 0.22})

    for i, t in enumerate(centres):
        for k in range(floors):
            y = g + (H - g) * (k + 0.5) / floors
            a, b = at(t, upper_off + (out * projection if i == door else 0))
            # Boxes where owners keep them, not on a checkerboard.
            fl = FLOWERS[(seed + i + k) % 4] if (seed * 5 + i * 3 + k * 7) % 7 in (0, 2, 3, 5) else None
            style = (seed + i * 7 + k * 3) % 5
            # Vary width, keeping the heads and sills on a common line.
            wk = (0.84, 1.0, 0.93, 1.0, 0.9)[style]
            window_deco(f, a, y, b, normal, w=w * wk, h=1.45,
                        shutter=shutter if style != 3 else None, mullion=True, head=style != 1, flowers=fl)
    # Joist ends under the jetty at every bay post, each pair of bays
    # carried on a carved knee brace (the Ploenlein's corbelled overhang):
    # the shadowed rhythm under the oversailing storey reads as depth from
    # across the square, where the flat sill beam alone looked pasted on.
    jet = abs(upper_off - ground_off)
    if jet > 0.1:
        mid_off = (ground_off + upper_off) / 2 + out * 0.08
        for i in range(1, len(centres)):
            if oriel is not None and i in (door, door + 1):
                continue
            t = -upper_w / 2 + step * i
            a, b = at(t, mid_off)
            sa, sb = at(0.2, jet + 0.2)
            fdeco(f, "box", a, g - 0.1, b, sa, 0.22, sb, shade(_timber[0], 0.8), 0.86, texture="wood")
            if i % 2 == 1:
                a0, b0 = at(t, ground_off + out * 0.075)
                a1, b1 = at(t, upper_off - out * 0.02)
                beam(f, a0, g - 0.8, b0, a1, g - 0.2, b1, t=0.15, depth=0.17)
    scale = ground_w / upper_w
    for i, t in enumerate(centres):
        a, b = at(t * scale, ground_off)
        if i == door:
            entrance(f, a, b, normal)
        else:
            shopfront(f, a, b, normal, min(1.6, step * scale - 0.8), awning, shutter,
                      glow=(seed + i) % 3 != 1, named=abs(i - door) == 1 and (i < door or len(centres) > 4))
    # Ferns where the walls meet the cobbles.
    for e, t in enumerate((-ground_w / 2 + 0.35, ground_w / 2 - 0.35)):
        a, b = at(t, ground_off + out * 0.35)
        x, z = f.at(a, b)
        model("fern02", (x, f.y, z), 0.7, seed)
        # Ivy and climbing roses creeping up one corner of each street front
        # (the Beilstein alley): a tapering column of foliage hugging the wall.
        if (seed + e) % 2 == 0:
            for k, (name, y, s) in enumerate((("privet", 0.0, 0.62), ("shrub04", 1.1, 0.55), ("shrub04", 2.2, 0.5),
                                              ("privet", 3.2, 0.42), ("shrub04", 4.1, 0.36))):
                if y > H - 1.5:
                    break
                a, b = at(t + (0.15 if e else -0.15) * (k % 2), (upper_off if y > g else ground_off) + out * 0.22)
                x, z = f.at(a, b)
                model(name, (x, f.y + y, z), s, seed + k)
    # Clipped box shrubs and potted geraniums against the shop piers.
    for i in range(len(centres) - 1):
        if (i + seed) % 3 == 0:
            a, b = at((centres[i] + centres[i + 1]) / 2 * scale, ground_off + out * 0.3)
            x, z = f.at(a, b)
            fdeco(f, "cylinder", a, 0.19, b, 0.45, 0.38, 0.45, 0xBA6343, texture="limewash")
            fdeco(f, "cylinder", a, 0.36, b, 0.5, 0.09, 0.5, 0xD58359, texture="limewash")
            model(("shrub03", "privet", "shrub02")[(i + seed) % 3], (x, f.y + 0.3, z), 0.54, seed + i)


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
            fbox(f, "wall", a, floor_y + (lo + hi) / 2, b, s1e - s0e, hi - lo, WALL_T, wall, "limewash",
                 local=yaw_q(local_yaw))

        s = 0.0
        for centre, width, lo, hi, kind in sorted(openings.get(face, [])):
            c = length / 2 + centre
            piece(s, c - width / 2, -0.6, h)
            piece(c - width / 2, c + width / 2, -0.6, lo)
            piece(c - width / 2, c + width / 2, hi, h)
            a, b = a0 + ua * c, b0 + ub * c
            # Stone surround through the wall, proud of both faces of the opening.
            # Cover the wall cut edges so the plaster and stone never
            # share a plane in the reveal. Leave the passage collider intact.
            thru = WALL_T + 0.14
            # The surround stands 1.5 cm into the hole on every side, so no
            # cut face of the wall (its tint) ever shares a plane with it.
            reveal = 0.015
            if kind == "open":
                # An unglazed loft light in a timber frame: an oak head and
                # posts pegged into the studs, a weathered sandstone sill
                # that throws its drip outwards, a darker inner lining.
                oak = shade(0x6E5038, 1.0 + 0.08 * hash1(a, b, lo))
                fdeco(f, "box", a, floor_y + hi + 0.09 - reveal, b, width + 0.34, 0.18, thru, oak, 0.85,
                      local=q_mul(yaw_q(local_yaw), ROT_Z(0.012 * hash1(a, hi))), texture="wood", period=1.1)
                for e in (-1, 1):
                    fdeco(f, "box", a + ua * e * (width / 2 + 0.08 - reveal), floor_y + (lo + hi - reveal) / 2,
                          b + ub * e * (width / 2 + 0.08 - reveal), 0.16, hi - lo - reveal, thru, oak, 0.85,
                          local=q_mul(yaw_q(local_yaw), ROT_Z(0.01 * e * hash1(b, lo))), texture="wood",
                          period=1.1)
                fdeco(f, "box", a, floor_y + lo - 0.035, b, width + 0.36, 0.09, thru + 0.12, 0xC8B79A, 0.9,
                      local=yaw_q(local_yaw), texture="sandstone", period=0.9)
                if lo >= 0.3:
                    # The loft behind lies in shade: a thin veil of shadow
                    # set back at the inner face, so the light reads deep.
                    na, nb = -ub, ua
                    fdeco(f, "box", a - na * (WALL_T / 2 - 0.03), floor_y + (lo + hi) / 2, b - nb * (WALL_T / 2 - 0.03),
                          width - 0.02, hi - lo - 0.02, 0.02, 0x1E1812, 0.95, local=yaw_q(local_yaw), opacity=0.5)
                if lo < 0.3:
                    # A street doorway stands open: its two ledged oak leaves
                    # are folded back flat against the wall either side, and
                    # the hall behind lies in deep shadow: a dark veil set
                    # back at the inner face, so the oak reveal reads deep
                    # and no lit plaster shows through like a door panel.
                    na, nb = -ub, ua  # the face's outward normal
                    fdeco(f, "box", a - na * (WALL_T / 2 - 0.01), floor_y + (lo + hi) / 2, b - nb * (WALL_T / 2 - 0.01),
                          width - 0.02, hi - lo - 0.02, 0.02, 0x140F0A, 0.95, local=yaw_q(local_yaw), opacity=0.72)
                    lw = width / 2
                    for e in (-1, 1):
                        off = e * (width / 2 + 0.14 + lw / 2)
                        fdeco(f, "box", a + ua * off + na * (WALL_T / 2 + 0.06), floor_y + (hi - 0.04) / 2,
                              b + ub * off + nb * (WALL_T / 2 + 0.06), hi - 0.06, lw, 0.06,
                              shade(0xB08E6C, 1.0 + 0.1 * e * hash1(a, b)), 0.85,
                              local=q_mul(yaw_q(local_yaw), ROT_Z(math.pi / 2 + 0.008 * e)), texture="wood",
                              period=1.3)
            else:
                fdeco(f, "box", a, floor_y + hi + 0.1 - reveal, b, width + 0.4, 0.2, thru, STONE_DARK, 0.9,
                      local=yaw_q(local_yaw), texture="paving")
                for e in (-1, 1):
                    fdeco(f, "box", a + ua * e * (width / 2 + 0.1 - reveal), floor_y + (lo + hi - reveal) / 2,
                          b + ub * e * (width / 2 + 0.1 - reveal), 0.2, hi - lo - reveal, thru, STONE_DARK, 0.9,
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


LOFT_HEAD = 2.9  # headroom in an upper room


def ground_dress(f, L, D, ops, shutter):
    """Dress the blank stretches of a hollow ground storey's outer faces:
    a sandstone plinth between the openings, and in the longest blank run
    a shuttered window or two over a barred cellar light, so no street
    front is a bare sheet of render. Visual only; the walls are unchanged."""
    out = WALL_T / 2
    for face in ("+b", "-b", "+a", "-a"):
        along_a = face[1] == "b"
        length = L if along_a else D
        sgn = 1 if face[0] == "+" else -1
        # Opening centres in this face's own along-coordinate (a or b).
        flip = -1 if face in ("-b", "+a") else 1
        cuts = sorted((flip * c - w / 2, flip * c + w / 2) for c, w, lo, hi, kind in ops.get(face, []) if lo < 2.6)
        spans, s0 = [], -length / 2
        for c0, c1 in cuts:
            spans.append((s0, c0 - 0.22))
            s0 = c1 + 0.22
        spans.append((s0, length / 2))
        n_open = len(cuts)
        if n_open > 1:  # a front with its own doors and windows is dressed already
            continue

        def at(s_, off):
            return (s_, sgn * (D / 2 + out + off)) if along_a else (sgn * (L / 2 + out + off), s_)

        for k, (p0, p1) in enumerate(spans):
            if p1 - p0 < 0.8:
                continue
            a_, b_ = at((p0 + p1) / 2, 0.035)
            sa, sb = (p1 - p0, 0.07) if along_a else (0.07, p1 - p0)
            fdeco(f, "box", a_, 0.28, b_, sa, 0.56, sb, shade(0xA8A49A, 1.0 + 0.05 * hash1(f.x, k, sgn)), 0.95,
                  texture=RUBBLE)
        p0, p1 = max(spans, key=lambda sp: sp[1] - sp[0])
        run = p1 - p0
        if run < 3.2:
            continue
        nwin = 2 if run > 6.5 else 1
        normal = face[0] + ("b" if along_a else "a")
        for i in range(nwin):
            s_ = p0 + run * (i + 1) / (nwin + 1)
            a_, b_ = at(s_, 0.0)
            window_deco(f, a_, 1.75, b_, normal, w=0.9, h=1.15, shutter=shutter)
        # A barred cellar light at the foot of the wall, in its stone frame.
        s_ = p0 + run * (0.5 if nwin == 2 else 0.22)
        for off, w_, h_, c_, rough in ((0.045, 0.78, 0.5, 0xB0D4F4, 0.92), (0.06, 0.56, 0.3, 0x1C1814, 0.97)):
            a_, b_ = at(s_, off)
            sa, sb = (w_, 2 * off) if along_a else (2 * off, w_)
            fdeco(f, "box", a_, 0.36, b_, sa, h_, sb, c_, rough, texture="sandstone" if c_ != 0x1C1814 else None)
        a_, b_ = at(s_, 0.09)  # its one iron bar
        fdeco(f, "box", a_, 0.36, b_, 0.035, 0.32, 0.035, IRON, 0.55, 0.5)


def enterable(u, v, phi, L, D, wall, tier, openings, H=7.0, room=3.6, roof=ROOF, shutter=None,
              timbered=True, dormers=(), grime=True, loft=None):
    """A building with a ground-floor room you walk into; the upper storeys
    above the room are solid.

    With `loft` (gameplay pass 5) the first floor is open too: a plank
    loft over the +b or -b half of the room (loft["side"], loft["depth"]
    metres deep) reached by a ladder at its edge (at a = loft["ladder"]),
    with loft["windows"] (a positions) opened in that face as unglazed
    windows over the street, and loft["end"] ((face, b) pairs) opened in
    the gable ends. The rest of the room is open to the upper
    ceiling, so a player on the loft is in sight of the door below."""
    f = Frame(u, v, phi, tier)
    up = room + 0.3 + LOFT_HEAD if loft else room  # the top of the hollow storeys
    # The upper hollow storey's walls are proud of the ground walls'
    # centre line by half their thickness, so the body above them and its
    # timbering sit 5 cm further out on a house with a loft.
    Lw, Dw = (L + 0.4, D + 0.4) if loft else (L + 0.3, D + 0.3)
    floors = max(1, round((H - room) / 2.8))
    if loft:
        # The gable infill's lower diamonds reach Dw / 4 under the eaves:
        # keep them above the loft's ceiling, inside the solid storey.
        H = max(H, up + Dw / 4)
    wy0 = room + (H - room) * 0.5 / floors  # first-floor window centre
    ops = {k: list(v_) for k, v_ in openings.items()}
    if loft:
        side = loft["side"]
        sg = 1 if side[0] == "+" else -1
        lo_, hi_ = room + 0.3 + 0.88, room + 0.3 + 1.98
        wy0 = (lo_ + hi_) / 2
        for a in loft["windows"]:
            # hollow() runs the +b face from -a to +a and the -b face back.
            ops.setdefault(side, []).append((a if sg > 0 else -a, 1.1, lo_, hi_, "open"))
        for face, b in loft.get("end", ()):
            # A gable-end window over the loft: hollow() runs the +a face
            # from +b to -b and the -a face the other way.
            ops.setdefault(face, []).append((-b if face[0] == "+" else b, 1.1, lo_, hi_, "open"))
    hollow(f, L, D, up, wall, ops)
    ground_dress(f, L, D, ops, shutter)
    fsolid(f, "wood", 0, -0.085, 0, L - 0.05, 0.23, D - 0.05, collision_only=False)  # 3 cm over the street
    if loft:
        inner_b = D / 2 - WALL_T
        b_edge = sg * (inner_b - loft["depth"])
        bc = (b_edge + sg * inner_b) / 2
        # The loft: oak boards on joists, its edge a hewn beam.
        fbox(f, "wood", 0, room + 0.15, bc, L - 2 * WALL_T + 0.02, 0.3, loft["depth"] + 0.02, 0x9A7452, "wood")
        beam(f, -L / 2 + WALL_T, room + 0.06, b_edge, L / 2 - WALL_T, room + 0.06, b_edge, t=0.24, color=0x7A5A3C,
             depth=0.3, n=2)
        # The upper ceiling over the whole room.
        fbox(f, "ceiling", 0, up + 0.15, 0, L - 2 * WALL_T + 0.02, 0.3, D - 2 * WALL_T + 0.02, 0xEFE6D6,
             "concrete")
        # A ladder up the loft edge; at its head the climber steps onto the boards.
        lx, lz = f.at(loft["ladder"], b_edge)
        nx, nz = f.at(loft["ladder"], b_edge - sg)
        ladders.append({"pos": [r4(lx), r4(f.y), r4(lz)], "height": r4(room + 0.3),
                        "normal": [r4(nx - lx), r4(nz - lz)]})
        top = up
    else:
        fbox(f, "ceiling", 0, room + 0.15, 0, L - 2 * WALL_T + 0.02, 0.3, D - 2 * WALL_T + 0.02, 0xEFE6D6,
             "concrete")
        top = room
    fbox(f, "wall", 0, (H + top) / 2, 0, Lw, H - top, Dw, wall, "limewash")
    _warp[0] = Warp(f, Lw, Dw, room, H, Lw + 0.8)
    if _warp[0].drop > 0:
        # The visible wall head drops under the sagging eaves (the collision stays).
        decorations.pop()
        Ht = H - _warp[0].drop
        fdeco(f, "box", 0, (Ht + top) / 2, 0, Lw, Ht - top, Dw, wall, 0.92, texture="limewash")
    if timbered:
        # (Round 10) A hewn sill ring over the stone storey, as on the
        # street houses: four sills, each sagging between the corner posts
        # with the settled frame, so the storey line never runs ruler-true
        # (it replaces the frame's bottom rails).
        wp = _warp[0]
        La, Db = Lw + 0.29, Dw + 0.29
        for along, span, across, in_b in ((La, La, Db, True), (Db, Db, La, False)):
            for side in (-1, 1):
                sag = 0.06 + 0.06 * abs(hash1(f.x, f.z, side, span))
                c = side * (across / 2 - 0.15)
                pts = [wp(in_b, c, -span / 2 + span * i / 2, room + 0.08 - sag * 4 * (i / 2) * (1 - i / 2))
                       for i in range(3)]
                for (s0, y0_), (s1, y1_) in zip(pts, pts[1:]):
                    p0, p1 = ((s0, y0_, c), (s1, y1_, c)) if in_b else ((c, y0_, s0), (c, y1_, s1))
                    _beam_seg(f, p0, p1, 0.27, _timber[0], 0.3, hash1(f.x, s0, side))
        facade_timber(f, Lw, Dw, room, H, floors, glazed=("b",), jetty=True)
    for side_ in (1, -1):
        normal = ("+" if side_ > 0 else "-") + "b"
        for a in bays(Lw):
            for k in range(floors):
                y_ = wy0 if k == 0 else room + (H - room) * (k + 0.5) / floors
                if loft and k == 0 and normal == loft["side"] and any(abs(a - w_) < 0.3 for w_ in loft["windows"]):
                    # The opened window: its two board-and-batten leaves
                    # folded back against the frame either side.
                    for e in (-1, 1):
                        fdeco(f, "box", a + e * 0.86, y_, side_ * (Dw / 2 + 0.05), 0.56, 1.12, 0.05,
                              shade(shutter or 0x6A5A48, 0.92 + 0.08 * e), 0.8, texture="planks",
                              local=ROT_Z(0.02 * e))
                    continue
                window_deco(f, a, y_, side_ * (Dw / 2), normal, shutter=shutter)
    for face, b in (loft or {}).get("end", ()):
        sa_ = 1 if face[0] == "+" else -1
        for e in (-1, 1):
            fdeco(f, "box", sa_ * (Lw / 2 + 0.05), wy0, b + e * 0.86, 0.05, 1.12, 0.56,
                  shade(shutter or 0x6A5A48, 0.92 + 0.08 * e), 0.8, texture="planks", local=ROT_X(0.02 * e))
    n0 = len(solids)
    gable_roof(f, Lw, Dw, H, wall, roof, timbered, chimney=(-L * 0.3, D * 0.15), dormers=dormers)
    _warp[0] = None
    # The roof's collision diamond reaches D/2 below the eaves, down into
    # the room. Keep only its gable above the eaves, in stepped slabs.
    assert solids[n0]["name"] == "roof"
    del solids[n0]
    Dr = Dw
    for j in range(5):
        fsolid(f, "roof", 0, H + (j + 0.5) * Dr / 10, 0, Lw, Dr / 10, Dr * (1 - (j + 0.5) / 5))
    if grime:  # the dirt line where the walls meet the setts
        fdeco(f, "box", 0, 0.012, 0, L + 0.95, 0.012, D + 0.95, 0x2A261E, 0.97, opacity=0.38)
    # Ceiling beams (under the loft only, where it has one).
    for i in range(1, int(L / 1.6)):
        a = -L / 2 + i * 1.6
        if loft:
            fdeco(f, "box", a, room - 0.1, bc, 0.22, 0.2, loft["depth"], TIMBER, 0.85, texture="wood")
        else:
            fdeco(f, "box", a, room - 0.1, 0, 0.22, 0.2, D - 2 * WALL_T, TIMBER, 0.85, texture="wood")
    return f


def table(f, a, b):
    # The cane set has a 10.8 cm origin offset. Seat it on the floor,
    # matching the existing tabletop and pedestal collision.
    models.append({"name": "bistro_table", "pos": [r4(c) for c in f.vec(a, -0.108, b)],
                   "rot": f.rot(), "scale": [1.0, 1.0, 1.0]})
    fsolid(f, "counter", a, 0.76, b, 1.0, 0.06, 1.0)
    fsolid(f, "counter", a, 0.38, b, 0.5, 0.74, 0.5)


def barrel(f, a, y, b, lying=False):
    local = ROT_X(math.pi / 2) if lying else None
    # A bellied oak cask: staves on a rounded body under iron hoops.
    # The planks run along the axis as staves (the renderer turns a planked
    # rounded cylinder's grain), stained dark with wine and age.
    oak = shade(0x8A6A4E, 0.85 + 0.15 * abs(hash1(f.x + a, f.z + b, y, 51.0)))
    fdeco(f, "rounded_cylinder", a, y, b, 0.82, 1.1, 0.82, oak, 0.8, local=local, texture="planks")
    # The heads: a darker, end-grain disc set into each chime.
    fdeco(f, "cylinder", a, y, b, 0.6, 1.104, 0.6, 0x2C2016, 0.85, local=local, texture="wood", repeats=(0.6, 0.6, 0.6))
    for k in (-0.37, 0.37):
        if lying:
            fdeco(f, "cylinder", a, y, b + k, 0.835, 0.06, 0.835, 0x34302C, 0.45, 0.7, local=local)
        else:
            fdeco(f, "cylinder", a, y + k, b, 0.835, 0.06, 0.835, 0x34302C, 0.45, 0.7)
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
    deco("box", pos, (length + t, h, t), WALLSTONE, 0.95, rot=yaw_q(psi), texture=WALLTEX, period=ASHLAR)
    # The coping in lengths that have settled on their own: each a couple
    # of centimetres up or down from the next, rocked and turned a little.
    # (Round 10) Dressed slabs of about 1.8 m, each with its own joint,
    # set and tilt, rather than one stretched sheet per 6.5 m.
    full = length + t + 0.1
    n = max(1, round(full / 1.8))
    for i in range(n):
        k = hash1(u0, v0, i, 61.0)
        off = -full / 2 + full * (i + 0.5) / n
        pc = (pos[0] + math.cos(psi) * off, y + h + 0.06 + 0.014 * k, pos[2] - math.sin(psi) * off)
        deco("box", pc, (full / n - 0.012, 0.12 + 0.02 * abs(k), t + 0.1 + 0.03 * hash1(v0, i, 62.0)),
             shade(0xC0E4FF, 1.0 + 0.06 * k), 0.9, texture="sandstone", period=1.5,
             rot=q_mul(yaw_q(psi + 0.006 * hash1(u0, i, 63.0)), q_mul(ROT_X(0.012 * k), ROT_Z(0.006 * k))))


def ramp_wall(u0, v0, y0, u1, v1, y1, h=1.0, t=0.5, base=LOW, head=0.6):
    """A ramp's side wall over the drop (#849): its coping climbs with the
    ramp, h above the ramp surface, which runs from y0 at the head (plan
    point 0, on the parapet line above) to y1 at the foot (point 1). One box
    pitched to the slope reaches down to `base` along the whole wall. Its
    pitched ends lean back by the slope: about 0.2 m over the metre showing at
    the foot, while the head runs `head` metres on into the terrace corner so
    no notch opens under the parapet."""
    (x0, z0), (x1, z1) = W(u0, v0), W(u1, v1)
    run = math.hypot(x1 - x0, z1 - z0)
    psi = math.atan2(-(z1 - z0), x1 - x0)
    theta = math.atan2(y1 - y0, run)
    rot = q_mul(yaw_q(psi), ROT_Z(theta))
    dx, dz, slope = (x1 - x0) / run, (z1 - z0) / run, (y1 - y0) / run
    span = max(y0, y1) - base + h + 0.3  # vertical extent of the box at every point
    # The body, lengthened uphill by `head`.
    hx, hz, hy = x0 - dx * head, z0 - dz * head, y0 - slope * head
    length = math.hypot(run + head, y1 - hy)
    pos = ((hx + x1) / 2, (hy + y1) / 2 + h - span / 2, (hz + z1) / 2)
    size = (length, span * math.cos(theta), t)
    solid("parapet", pos, size, rot, collision_only=True)
    deco("box", pos, size, WALLSTONE, 0.95, rot=rot, texture=WALLTEX, period=ASHLAR)
    # The coping between the parapet line and the foot.
    deco("box", ((x0 + x1) / 2, (y0 + y1) / 2 + h + 0.06, (z0 + z1) / 2),
         (math.hypot(run, y1 - y0) + 0.1, 0.12, t + 0.1), 0xC0E4FF, 0.9, rot=rot, texture="sandstone", period=1.5)


def railing(u0, v0, u1, v1, y, h=1.05):
    """An iron railing on stone posts (players cannot climb it)."""
    (x0, z0), (x1, z1) = W(u0, v0), W(u1, v1)
    length = math.hypot(x1 - x0, z1 - z0)
    psi = math.atan2(-(z1 - z0), x1 - x0)
    solid("rail", ((x0 + x1) / 2, y + h / 2, (z0 + z1) / 2), (length, h, 0.2), yaw_q(psi), collision_only=True)
    for k in (0.35, 0.95):
        deco("box", ((x0 + x1) / 2, y + k, (z0 + z1) / 2), (length, 0.05, 0.05), IRON, 0.5, 0.6,
             rot=yaw_q(psi))
    n = max(1, int(length / 5.5))
    for i in range(n + 1):
        t = i / n
        deco("box", (x0 + (x1 - x0) * t, y + h / 2, z0 + (z1 - z0) * t), (0.3, h + 0.1, 0.3), STONE, 0.9,
             rot=yaw_q(psi), texture="paving")


def lamp(u, v, y, light=False):
    x, z = W(u, v)
    # Cast iron foot, narrow stem, flared lantern seat and brass finial.
    deco("cylinder", (x, y + 0.29, z), (0.32, 0.58, 0.32), IRON, 0.52, 0.58)
    deco("cylinder", (x, y + 1.88, z), (0.12, 2.72, 0.12), IRON, 0.5, 0.6)
    deco("cylinder", (x, y + 3.22, z), (0.42, 0.12, 0.42), IRON, 0.48, 0.6)
    deco("box", (x, y + 3.55, z), (0.36, 0.55, 0.36), 0xFFD692, 0.38, emissive=[2.6, 1.48, 0.38])
    deco("box", (x, y + 3.87, z), (0.51, 0.1, 0.51), IRON, 0.48, 0.6)
    deco("sphere", (x, y + 4.0, z), (0.17, 0.22, 0.17), 0xDEA550, 0.42, 0.68)
    if y == MID:
        for dx in (-0.178, 0.178):
            for dz in (-0.178, 0.178):
                deco("box", (x + dx, y + 3.55, z + dz), (0.036, 0.56, 0.036), IRON, 0.55, 0.55)
    solid("post", (x, y + 1.7, z), (0.16, 3.4, 0.16), collision_only=True)
    if light:
        # Sodium-warm lantern pools in the sunset (lumens).
        lights.append({"pos": [r4(x), r4(y + 3.4), r4(z)], "color": [1.0, 0.72, 0.42], "intensity": 680000.0,
                       "range": 16.0, "radius": 0.12})


BARK = 0x5E564A  # linden bark, furrowed grey-brown


def tree(u, v, y, kind="birch", scale=1.0, seed=0, linden=False):
    x, z = W(u, v)
    scenery.append({"name": kind, "pos": [r4(x), r4(y), r4(z)], "rot": yaw_q(seed * 0.7),
                    "scale": [r4(scale)] * 3})
    if linden:
        # A town linden: furrowed grey-brown bark sleeved over the whole
        # birch frame, bole and boughs alike, so no pale birch skin shows
        # above a seam; a flared, root-buttressed foot and a mossy north side.
        rot = yaw_q(seed * 0.7)
        d0 = 0.3 * scale
        # The birch bole's centre line and radius (scene.rs build_birch_meshes).
        bole = ((0.0, 0.0, 0.0, 0.145), (0.02, 1.3, -0.01, 0.125), (0.05, 2.7, 0.02, 0.105),
                (0.02, 4.1, 0.05, 0.078), (-0.02, 5.4, 0.02, 0.05), (0.0, 6.6, 0.0, 0.022))

        def sleeve(p0, p1, r, col):
            a = q_rot(rot, tuple(c * scale for c in p0))
            b = q_rot(rot, tuple(c * scale for c in p1))
            d = (b[0] - a[0], b[1] - a[1], b[2] - a[2])
            n = math.sqrt(d[0] ** 2 + d[1] ** 2 + d[2] ** 2)
            deco("cylinder", (x + (a[0] + b[0]) / 2, y + (a[1] + b[1]) / 2, z + (a[2] + b[2]) / 2),
                 (2 * r, n + 0.06 * scale, 2 * r), col, 0.95, rot=q_from_to((0.0, 1.0, 0.0), d), texture="concrete",
                 period=0.7)

        for i in range(1, 5):
            p0, p1 = bole[i][:3], bole[i + 1][:3]
            if i == 4:
                p1 = (0.0, 6.75, 0.0)
            sleeve(p0, p1, (bole[i][3] * 1.12 + 0.035) * scale, BARK)
        for bi in range(6):
            frac = bi / 5.0
            y0 = 2.65 + frac * 2.85
            ang = bi * 2.39996 + 0.35  # golden-angle spiral round the bole
            out = (math.cos(ang), 0.0, math.sin(ang))
            reach = (1.85 - 0.85 * frac) * (0.88 + 0.24 * (math.sin(bi * 1.9) * 0.5 + 0.5))
            rise = 1.10 + 0.45 * frac
            r0 = 0.048 * (1.0 - 0.45 * frac)
            p0 = (0.0, y0, 0.0)
            p1 = (out[0] * reach * 0.52, y0 + rise * 0.58, out[2] * reach * 0.52)
            p2 = (out[0] * reach, y0 + rise, out[2] * reach)
            sleeve(p0, p1, r0 * 1.3 + 0.022, BARK)
            if scale >= 1.65:  # the biggest market lindens are seen from under their crowns
                sleeve(p1, p2, r0 * 0.85 + 0.018, shade(BARK, 1.04))
        # The butt swells into the ground: a bole wider than the trunk above
        # it, overlapping the first sleeve so no birch skin shows at the seam,
        # a flared foot and three root buttresses running out into the setts.
        deco("cylinder", (x, y + 0.78 * scale, z), (d0 * 1.3, 1.56 * scale, d0 * 1.3), BARK, 0.95, rot=rot,
             texture="concrete", period=0.7)
        deco("cone", (x, y + 0.45 * scale, z), (d0 * 2.1, 0.9 * scale, d0 * 2.1), shade(BARK, 0.92), 0.97,
             rot=rot, texture="concrete", period=0.6)
        for j in range(2):
            ang = seed * 1.3 + j * 2.7 + 0.3 * hash1(seed, j)
            ox, oz = math.cos(ang) * d0 * 0.55, math.sin(ang) * d0 * 0.55
            deco("cone", (x + ox, y + 0.2 * scale, z + oz), (d0 * 1.5, 0.75 * scale, d0 * 0.5), shade(BARK, 0.9),
                 0.97, rot=yaw_q(-ang), texture="concrete", period=0.6)
        mx, mz = W(u, v + 0.02 * scale)
        deco("cylinder", (mx, y + 0.7 * scale, mz), (d0 * 1.06, 1.4 * scale, d0 * 1.06), 0x3E4A2A, 0.98,
             texture="concrete", period=1.4, opacity=0.45)


def crate_stack(u, v, y, seed):
    x, z = W(u, v)
    rot = yaw_q(seed * 0.37)
    solid("wood", (x, y + 0.45, z), (1.8, 0.9, 0.9), rot, collision_only=True)
    # Recess the stained boards between pale, rough-sawn battens. Wrap
    # the end hoops round the lid so the stacked crates read from above.
    deco("box", (x, y + 0.45, z), (1.76, 0.87, 0.85), 0xC69463, 0.85, rot=rot, texture="planks", period=0.78)
    for side in (-1, 1):
        dx, _, dz = q_rot(rot, (0, 0, side * 0.438))
        deco("box", (x + dx, y + 0.45, z + dz), (1.52, 0.13, 0.06), 0xFFD898, 0.85,
             rot=q_mul(rot, ROT_Z(side * 0.46)), texture="wood")
        dx, _, dz = q_rot(rot, (side * 0.74, 0, 0))
        deco("box", (x + dx, y + 0.45, z + dz), (0.13, 0.91, 0.96), 0xEAC58D, 0.85, rot=rot, texture="wood")
        deco("box", (x, y + 0.45 + side * 0.39, z), (1.8, 0.12, 0.94), 0xFFDBA1, 0.85, rot=rot, texture="wood")
    if seed % 2:
        q = yaw_q(seed * 0.37 + 0.2)
        solid("wood", (x, y + 1.25, z), (0.8, 0.7, 0.8), q, collision_only=True)
        deco("box", (x, y + 1.25, z), (0.8, 0.7, 0.8), 0xE5B97D, 0.85, rot=q, texture="planks", period=0.7)
        for h in (0.99, 1.51):
            deco("box", (x, y + h, z), (0.84, 0.085, 0.84), 0x59493E, 0.7, 0.4, rot=q)


def stall(u, v, y, phi, canopy):
    """A market stall: a counter, posts and a striped canopy."""
    f = Frame(u, v, phi, y)
    fbox(f, "counter", 0, 0.5, 0, 2.6, 1.0, 1.0, 0xA27A50, "planks")
    for a in (-1.25, 1.25):
        for b in (-0.45, 1.2):
            fdeco(f, "box", a, 1.25, b, 0.08, 2.5, 0.08, TIMBER, 0.85)
    # A pitched, striped market canopy (two slopes of three cloth panels)
    # with a pleated valance hanging over the customer side.
    pitch, run, ridge = 0.35, 1.12, 2.78
    for k in (1, -1):
        cb = 0.38 + k * run / 2
        cy = ridge - run / 2 * math.tan(pitch) + 0.03
        for i in range(3):
            fdeco(f, "box", -0.97 + i * 0.97, cy, cb, 0.97, 0.04, run / math.cos(pitch) + 0.06,
                  canopy if i % 2 == 0 else 0xF4EFE3, 0.92, local=ROT_X(k * pitch), texture="metal_shutter",
                  period=0.7)
    fdeco(f, "box", 0, ridge - run * math.tan(pitch) - 0.1, 0.38 - run - 0.02, 2.95, 0.24, 0.03, canopy, 0.92,
          texture="metal_shutter", period=0.5)
    # Produce in three plank crates tipped towards the customer, a striped
    # cloth over the counter front and a chalk price board.
    for a, c in ((-0.82, 0xC8402E), (0.0, 0x7AA03A), (0.82, 0xE2A93C)):
        fdeco(f, "box", a, 1.1, 0.05, 0.74, 0.18, 0.62, 0xC49A6A, 0.85, local=ROT_X(-0.22), texture="planks")
        fdeco(f, "sphere", a, 1.2, 0.05, 0.64, 0.2, 0.52, c, 0.7, local=ROT_X(-0.22))
    fdeco(f, "box", 0, 0.78, -0.515, 2.5, 0.42, 0.02, canopy, 0.9)
    fdeco(f, "box", 1.05, 1.18, -0.38, 0.42, 0.3, 0.03, 0x2E302C, 0.8, local=ROT_X(-0.3))
    # Woven baskets and a stack of spare crates behind the counter.
    for a, c in ((-0.85, 0xB8302A), (0.85, 0xE0B040)):
        fdeco(f, "cylinder", a, 0.24, 0.95, 0.6, 0.48, 0.6, 0xC8A468, 0.95, texture="wood", period=0.3)
        fdeco(f, "sphere", a, 0.5, 0.95, 0.52, 0.2, 0.52, c, 0.7)
    fdeco(f, "box", 0, 0.3, 1.05, 0.7, 0.6, 0.5, 0xD8B888, 0.85, texture="planks")
    fdeco(f, "box", 0.05, 0.85, 1.05, 0.62, 0.5, 0.46, 0xC8A070, 0.85, local=yaw_q(0.2), texture="planks")


# --- Ground tiers ----------------------------------------------------------------------------

# Openings in the retaining walls (stairs, ramps, ladders): plan intervals
# along each wall left free of pilasters and weep-hole streaks.
WALL_GAPS = [(-31, -24), (-59, -52), (0, 10.5), (-64.5, -55.5), (14, 22), (-4, 4), (14, 21), (-6, 2),
             (50.4, 54.4), (64, 74)]


def retaining_dress(u0, u1, v0, v1, y0, y1):
    """Break up a long rubble retaining wall: a projecting sandstone coping,
    pilasters (stepped buttresses on the tall terrace wall), weep holes
    with the damp streaks they leave and a mossy, weedy foot. Visual only;
    the dressing stands at most 14 cm proud of the collision face."""
    along_u = abs(u1 - u0) > abs(v1 - v0)
    lo, hi = (u0, u1) if along_u else (v0, v1)
    c = (v0 + v1) / 2 if along_u else (u0 + u1) / 2
    # The lower tier lies on the outward side: south of every east-west
    # wall; east of the river-lane wall, west of the winery terrace wall.
    out = -1 if along_u else (1 if c > 30.0 else -1)
    h = y1 - y0
    face = c + out * 0.03

    def put(t, off, y, st, sy, sn, color, tex, period, **extra):
        if along_u:
            pdeco("box", t, face + out * off, y, st, sy, sn, color, 0.96, texture=tex, period=period, **extra)
        else:
            pdeco("box", face + out * off, t, y, sn, sy, st, color, 0.96, texture=tex, period=period, **extra)

    # A dressed coping laid in lengths that have settled on their own: each
    # steps a couple of centimetres up or down from the next, bellies out a
    # little and has weathered to its own shade.
    nseg = max(1, round((hi - lo + 0.3) / 6.5))
    ls = (hi - lo + 0.3) / nseg
    for s_ in range(nseg):
        r_ = hash1(lo, c, s_, 21.0)
        # Each length has also tipped a little along the wall and twisted
        # off the line, so the coping never draws one ruled edge.
        tip_ = 0.007 * hash1(lo, c, s_, 24.0)
        twist_ = 0.006 * hash1(lo, c, s_, 25.0)
        q_ = q_mul(yaw_q(twist_), axis_q((1, 0, 0) if along_u else (0, 0, 1), tip_))
        put(lo - 0.15 + ls * (s_ + 0.5), 0.06 + 0.025 * hash1(lo, c, s_, 22.0), y1 - 0.12 + 0.045 * r_, ls - 0.03,
            0.26 + 0.04 * abs(r_), 0.2 + 0.05 * abs(hash1(c, s_, 23.0)), shade(0xC4E8FF, 0.88 + 0.14 * abs(r_)),
            "sandstone", 1.5, rot=q_)
    # Rising damp: a soft grey-green wash fading up from the dark footing
    # course, and on the setts a dirty contact line where splash, silt and
    # moss gather in the angle of wall and paving.
    put((lo + hi) / 2, 0.004, y0 + 0.95, hi - lo, 0.8, 0.008, 0x4A4C3E, None, None, opacity=0.3)
    put((lo + hi) / 2, 0.2, y0 + 0.006, hi - lo, 0.012, 0.44, 0x2E2C24, None, None, opacity=0.45)
    gaps = WALL_GAPS if along_u else [(-6.0, 2.0), (15.0, 21.0)]
    step = 6.5 if h > 5 else 5.5
    t = lo + step * 0.6
    k = 0
    while t < hi - 1.0:
        if not any(g0 - 0.8 < t < g1 + 0.8 for g0, g1 in gaps):
            if h > 5:
                # A stepped buttress: deep at the foot, a weathered set-off half-way up.
                put(t, 0.07, y0 + h * 0.3, 1.0, h * 0.6, 0.14, 0xA8CCF0, "sandstone", 1.7)
                put(t, 0.05, y0 + h * 0.62, 0.8, h * 0.76, 0.1, 0xB0D4F4, "sandstone", 1.7)
                put(t, 0.1, y0 + h * 0.6 + 0.05, 1.06, 0.14, 0.2, 0xC9C2B4, "paving", 1.2)  # set-off cap
            else:
                put(t, 0.05, (y0 + y1) / 2, 0.7, h - 0.1, 0.1, 0xB0D4F4, "sandstone", 1.7)
            # Between the piers: a weep hole and the damp streak below it.
            tw = t + step / 2
            if tw < hi - 1.0 and not any(g0 - 0.5 < tw < g1 + 0.5 for g0, g1 in gaps):
                put(tw, 0.035, y0 + 0.95, 0.16, 0.16, 0.02, 0x221E1A, None, None)
                put(tw, 0.03, y0 + 0.55 + 0.04 * (k % 3), 0.32 + 0.08 * (k % 2), 0.78, 0.01, 0x4A4A3C, None, None,
                    opacity=0.55)
                x, z = W(tw, face + out * 0.25) if along_u else W(face + out * 0.25, tw)
                model(("fern02", "grass", "shrub02")[k % 3], (x, y0, z), 0.38 + 0.08 * (k % 2), k + 31)
            k += 1
        t += step
    if hi - lo < 5.0:
        return
    # Coursed rubble: each course laid from different stones (its own
    # texture phase and scale), a little lighter or darker than the next,
    # so the wall reads as built in lifts rather than one stamped sheet.
    y = y0 + 0.55
    j = 0
    while y < y1 - 0.4:
        hc = min(0.42 + 0.2 * abs(hash1(lo, c, j, 1.0)), y1 - 0.25 - y)
        # A thin wash of colour only, so the ashlar joints run through unbroken.
        r_ = hash1(lo, c, j, 2.0)
        tint = (0x5E5A4E, 0x7A7262, 0x6E6A5A, 0x66604C)[int(abs(r_) * 4) % 4]
        if abs(r_) > 0.72:  # the faintest washes never read; they only spent the budget
            put((lo + hi) / 2, -0.005, y + hc / 2, hi - lo, hc, 0.012, tint, None, None, opacity=0.05 + 0.08 * abs(r_))
        y += hc
        j += 1
    # Moss and green algae where water runs: over the footing, and in
    # streaks under the coping.
    t = lo + 1.5
    m = 0
    while t < hi - 1.0:
        r = hash1(t, c, 4.0)
        put(t, 0.02, y0 + 0.62, 1.8 + 0.8 * abs(r), 0.16, 0.01, 0x4E5C34, None, None, opacity=0.45)
        if m % 2 == 0:
            put(t + 1.2 * r, 0.02, y1 - 0.75 - 0.3 * abs(r), 0.25 + 0.15 * abs(r), 1.0 + 0.6 * abs(r), 0.01, 0x3E4A30,
                None, None, opacity=0.35)
        t += 4.5 + 2.0 * abs(r)
        m += 1



# Mid tier: the market, the clocktower and the fork.
pbox("cobble", -HALF - 6, 30, -40, 44, LOW - 0.5, MID)
# High tier: the upper courtyard across the north, and the winery terrace.
pbox("cobble", -HALF - 6, 30, 44, HALF + 6, LOW - 0.5, HIGH)
# The terrace is cut by the winery cellar passage (CU0..CU1); see the
# routes section for its floor, stepped ceiling and stair.
CU0, CU1 = 55.0, 57.8
pbox("cobble", 30, CU0, 4, HALF + 6, LOW - 0.5, HIGH)
# A side niche (NI0..NI1) opens east off the passage at the stair foot.
NI0, NI1 = 7.4, 9.6
# Gameplay pass 4: the niche is now the far end of a loop. A stone cross
# wall (XV0..XV1) closes the straight run, so the way to the stair turns
# east through a door (DV0..DV1) into a vaulted side gallery (GU0..GU1,
# GV0..GV1), round the end of the cross wall at GT and back west through
# the niche: about 16 m and a door more than the old straight passage. A
# light shaft (SH*) in the terrace looks down into the gallery's south run.
# Gameplay pass 7: a shoulder-wide slot (CU0..XS) at the west end of the
# cross wall lets a player push straight on to the stair, single file and
# in the dark; the gallery loop stays the way to the light-shaft hatch.
GU0, GU1, GV0, GV1, GT = CU1 + 0.6, 65.4, 4.6, 10.2, 63.6
XV0, XV1, DV0, DV1 = 7.0, 7.5, 5.0, 6.8
XS = CU0 + 1.0
SHU0, SHU1, SHV0, SHV1 = 60.2, 61.8, 4.95, 6.65
pbox("cobble", CU1, 66, 4, GV0, LOW - 0.5, HIGH)
pbox("cobble", CU1, 66, GV1, HALF + 6, LOW - 0.5, HIGH)
pbox("cobble", GU1, 66, GV0, GV1, LOW - 0.5, HIGH)
pbox("cobble", CU1, GU1, GV0, GV1, LOW - 0.5, LOW)
for (u0_, u1_, v0_, v1_) in ((CU1, SHU0, GV0, GV1), (SHU1, GU1, GV0, GV1), (SHU0, SHU1, GV0, SHV0),
                             (SHU0, SHU1, SHV1, GV1)):
    pbox("cobble", u0_, u1_, v0_, v1_, LOW + 2.6, HIGH)  # the gallery's rubble ceiling
for (v0_, v1_) in ((GV0, DV0), (DV1, NI0), (NI1, GV1)):  # the pier wall between passage and gallery
    pbox("stone", CU1, GU0, v0_, v1_, LOW, LOW + 2.6)
pbox("stone", XS, CU1, XV0, XV1, LOW, LOW + 2.6)  # the cross wall
for vf_ in (XV0 - 0.006, XV1 + 0.006):
    # Lined in coursed rubble to the vault's springing, under a dressed
    # string course; above it the brick of the vault fills the head.
    pdeco("box", (XS + CU1) / 2, vf_, LOW + 0.95, CU1 - XS, 1.9, 0.012, 0x9C968A, 0.95, texture=RUBBLE)
    pdeco("box", (XS + CU1) / 2, vf_, LOW + 2.25, CU1 - XS, 0.7, 0.012, BRICK_VAULT[1], 0.97, texture="red_brick",
          period=1.4)
    pdeco("box", (XS + CU1) / 2, vf_ + (0.05 if vf_ > XV0 else -0.05), LOW + 1.93, CU1 - XS + 0.02, 0.12, 0.1,
          0xB8AE9C, 0.92, texture="sandstone", period=1.2)
    pdeco("box", (XS + CU1) / 2, vf_ + (0.004 if vf_ > XV0 else -0.004), LOW + 0.3, CU1 - XS, 0.6, 0.012,
          0x5A5446, 0.97, opacity=0.4)
pbox("stone", GU0, GT, XV0, XV1, LOW, LOW + 2.6)
for (u0_, u1_, v0_, v1_) in ((SHU0 - 0.3, SHU1 + 0.3, SHV0 - 0.3, SHV0), (SHU0 - 0.3, SHU0, SHV0, SHV1 + 0.3),
                             (SHU1, SHU1 + 0.3, SHV0, SHV1 + 0.3)):
    # The shaft's kerb on the terrace, in dressed sandstone under a coping.
    pbox("stone", u0_, u1_, v0_, v1_, HIGH, HIGH + 0.85, texture="sandstone", color=0xD4C8B2)
    pdeco("box", (u0_ + u1_) / 2, (v0_ + v1_) / 2, HIGH + 0.83, u1_ - u0_ + 0.08, 0.07, v1_ - v0_ + 0.08,
          0xC6BCA8, 0.9, texture="paving", period=1.3, rot=yaw_q(0.008 * hash1(u0_, v0_)))
# Gameplay pass 5: the north side of the shaft is a hatch with a ladder
# down into the gallery (see the routes section), so its kerb is only an
# oak sill a boot steps over.
pbox("wood", SHU0, SHU1, SHV1, SHV1 + 0.3, HIGH, HIGH + 0.2, texture="sandstone", color=0xD4C8B2)
pdeco("box", (SHU0 + SHU1) / 2, SHV1 + 0.15, HIGH + 0.215, SHU1 - SHU0 + 0.62, 0.05, 0.38, 0xC6BCA8, 0.9,
      texture="paving", period=1.3)  # its worn coping, a step lower than the kerb's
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
    (30, CU0, 3.97, 4.0, LOW, HIGH),  # winery terrace over the river lane,
    (CU1, 66, 3.97, 4.0, LOW, HIGH),  # either side of the cellar mouth
    (CU0, CU1, 3.97, 4.0, LOW + 2.6, HIGH),
    (72, HALF, 3.97, 4.0, LOW, HIGH),
]:
    (x0, z0), (x1, z1) = W(u0, v0), W(u1, v1)
    size = (max(abs(x1 - x0), 0.04), y1 - y0, max(abs(z1 - z0), 0.04))
    deco("box", ((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2), size, WALLSTONE, 0.96, texture=WALLTEX,
         period=ASHLAR)
    # A darker damp footing course along the foot of the rubble, kept flush
    # (2 cm proud) so the collision faces are unchanged.
    fx_, fz_ = (x0 + x1) / 2, (z0 + z1) / 2
    fsize = (size[0] + (0.04 if size[0] < 0.1 else 0.0), 0.55, size[2] + (0.04 if size[2] < 0.1 else 0.0))
    deco("box", (fx_, y0 + 0.275, fz_), fsize, 0x5E5A50, 0.97, texture=RUBBLE, period=5.2)
    retaining_dress(u0, u1, v0, v1, y0, y1)

# Ivy and vine curtains spilling over the rubble retaining walls, as on the
# terraces of the Winery reference: clumps at the coping, trails lower down
# and ferns at the foot. Visual only; gaps are left at every stair and ramp.
vine = 0
for u in range(-70, 29, 7):
    if -61 <= u <= -50 or -6 <= u <= 6:
        continue
    for y, name, s in ((HIGH - 0.6, "shrub04", 0.6), (HIGH - 2.0, "privet", 0.45), (MID, "fern02", 0.65)):
        x, z = W(u + 1.3 * (vine % 3), 43.75)
        model(name, (x, y, z), s, vine)
        vine += 1
for v in (7.0, 12.0, 25.0, 31.0, 38.0):
    for y, name, s in ((HIGH - 0.6, "shrub04", 0.55), (HIGH - 1.9, "privet", 0.42), (MID, "fern02", 0.6)):
        x, z = W(29.75, v)
        model(name, (x, y, z), s, vine)
        vine += 1
for u in (-70, -46, -38, -18, -8, 16, 24):
    for y, name, s in ((MID - 0.6, "shrub04", 0.55), (MID - 1.8, "privet", 0.4)):
        x, z = W(u, -40.25)
        model(name, (x, y, z), s, vine)
        vine += 1
for v in (-34, -24, -14, -10):
    x, z = W(30.25, v)
    model("shrub04", (x, MID - 0.6, z), 0.55, vine)
    vine += 1

# Ramps. R1: the attackers' main lane up to the fork. R2: the west lane to
# the market. R3: the lower road from the fork down to the river. R4: the
# north road up through the gate arch to the upper courtyard.
ramp(5, -40.2, MID, 5, -58, LOW, 10)
ramp(-60, -40.2, MID, -60, -56, LOW, 8)
ramp(29.8, -2, MID, 48, -2, LOW, 7)
ramp(0, 20, MID, 0, 44.2, HIGH, 7)

# Stone staircases. (S1, the old stair from the promenade straight up to
# the town hall, is now the risky L2 ladder in the routes section.)
steps(-58, -53, 44 - 15 * TREAD, 44, MID, "n", 15)  # S2: market up to the upper courtyard
steps(30 - 15 * TREAD, 30, 16, 20, MID, "e", 15)  # S3: fork up to the winery terrace
steps(66, 72, 4, 12, LOW, "n", 25)  # S4: the steep Winery Stairs from the river lane
# The Winery Stairs dressed as in the reference alley: worn cobbled treads,
# coursed sandstone cheek walls and ivy spilling from the terrace above
# (visual only; the step solids are unchanged).
for i in range(25):
    top = LOW + RISE * (i + 1)
    v0 = 4 + TREAD * i - 0.012
    # Each step a block of sandstone, its riser one course high and a shade
    # off its neighbours, under a pale, foot-polished slab tread whose
    # rounded nosing oversails the riser by a couple of centimetres.
    pdeco("box", 69.0, (v0 + 12.0) / 2, top - 0.15 + 0.006, 6.0 - 0.01, 0.312, 12.0 - v0,
          shade(0xBCDCF8, 0.78 + 0.16 * abs(hash1(i, 41.0))), 0.95, texture="sandstone", period=1.3)
    # (Round 10) The tread in three slabs of their own width, stone and
    # settlement, the joints wandering from step to step.
    cuts = [66.0, 67.6 + 0.6 * hash1(i, 43.0), 70.2 + 0.7 * hash1(i, 44.0), 72.0]
    for j, (ua, ub) in enumerate(zip(cuts, cuts[1:])):
        pdeco("box", (ua + ub) / 2, v0 + 0.15, top - 0.012 + 0.005 * hash1(i, j, 45.0), ub - ua - 0.014, 0.06, 0.34,
              shade(0xD8D2C6, 0.84 + 0.16 * abs(hash1(i, j, 42.0))), 0.9, texture="paving", period=1.3,
              rot=yaw_q(0.006 * hash1(i, j, 46.0)))
    if i % 3 == 0:
        # Dished and polished where most feet land.
        pdeco("box", 69 + 0.8 * hash1(i, 3.0), v0 + 0.1, top + 0.0195, 1.7, 0.003, 0.2, 0x5E574C, 0.55,
              opacity=0.32)
for uc in (66.0 - 0.05, 72.0 + 0.05):
    pdeco("box", uc, 7.985, (LOW + HIGH) / 2, 0.12, HIGH - LOW, 8.03, 0x9A9282, 0.96, texture=RUBBLE)


def stair_y(v):
    return LOW + RISE * (min(24, max(0, (v - 4) / TREAD)) + 1)


# Where the treads meet the cheek walls nothing is swept: moss and dark
# grime gather in the corners, and the wall foot above each run of steps
# is stained by splash-back (thin skins on the tread and the wall face).
for side, uw in ((-1, 66.0), (1, 72.0)):
    for i in range(1 if side < 0 else 0, 25, 3):
        top = LOW + RISE * (i + 1)
        v0 = 4 + TREAD * i
        w_ = 0.16 + 0.1 * abs(hash1(i, side * 7.0))
        pdeco("box", uw - side * (0.0 + w_ / 2), v0 + TREAD * 0.55, top + 0.004, w_, 0.008, TREAD * 0.8,
              shade(0x4E5A2E, 0.85 + 0.2 * abs(hash1(i, 9.0))), 0.98, texture="reed_bed", period=0.6, opacity=0.85)
    for k in range(4):
        va, vb = 4 + k * 2.0, 6.0 + k * 2.0
        ya = stair_y(va) + 0.02
        yb = stair_y(vb) + 0.02
        pdeco("box", uw - side * 0.003, (va + vb) / 2, (ya + yb) / 2 + 0.2, 0.012, 0.42, 2.0, 0x3E3A2E, 0.97,
              opacity=0.26, rot=ROT_Z(-math.atan2(yb - ya, 2.0)))


# Handrails follow the nosings. Set planters into the masonry above
# them; trail foliage back down the wall without narrowing the walk.
ivy = 0
for side in (-1, 1):
    uc = 69 + side * 2.8
    rail = Frame(uc, 4, 90, LOW)
    for h in (0.63, 1.12):
        beam(rail, 0, h, 0, 8, h + 25 * RISE, 0, 0.065, 0x675A46, 0.07)
    for k in range(6):
        pdeco("box", uc, 4 + k * 5 * TREAD, LOW + k * 5 * RISE + 0.55,
              0.085, 1.16, 0.085, IRON, 0.65, 0.4)
    for k in range(4):
        v = 4.9 + k * 1.64
        y = min(HIGH - 0.3, stair_y(v) + 2.45)
        recess = uc + side * 0.27  # keep the lip inside the player radius
        # A sandstone trough let into the wall on two plain corbels, its
        # lip dressed level with the coursing (not a terracotta box).
        pdeco("box", recess + side * 0.04, v, y, 0.4, 0.29, 1.55, 0xCDB698, texture="sandstone", period=1.1)
        pdeco("box", recess + side * 0.04, v, y + 0.155, 0.44, 0.05, 1.6, 0xD9C6A8, texture="sandstone",
              period=1.1)
        for e in (-1, 1):
            pdeco("box", recess + side * 0.1, v + e * 0.55, y - 0.23, 0.26, 0.2, 0.16, 0xC4AE90,
                  texture="sandstone", period=0.8)
        for j in range(5):
            x, z = W(recess - side * 0.09, v + (j - 2) * 0.31)
            model(("shrub04", "privet", "shrub02")[(k + j) % 3], (x, y + 0.09, z), 0.38, ivy)
            ivy += 1
        x, z = W(recess - side * 0.25, v)
        deco("box", (x, y + 0.24, z), (1.46, 0.65, 0.018), 0xFFFFFF, texture="geranium")
    for j in range(18):
        x, z = W(uc, 4.28 + j * 0.43)
        model(("privet", "shrub04", "fern02")[j % 3], (x, HIGH - 0.18, z), 0.78, ivy)
        ivy += 1
# Projecting string courses and planted terraces flank the alley mouth.
for u, width in ((59.55, 12.9), (73.5, 3)):  # pass 7: clear of the L1 ladder
    for y in (0.45, 3.75):
        pdeco("box", u, 3.82, y, width, 0.29, 0.4, 0xE1C7A1, texture="sandstone")
        for k in range(round(width * 2)):
            x, z = W(u - width / 2 + 0.25 + k * 0.5, 3.72)
            model(("shrub04", "shrub02", "privet")[k % 3], (x, y + 0.06, z), 0.8 + 0.12 * (k % 3), ivy)
            ivy += 1
            if k % 3 == 1:
                model("shrub04", (x + 0.05, y - 0.52, z), 0.68, ivy)
                ivy += 1
# Ivy curtains hanging from the terrace edge over the river lane, and ferns at the foot.
for u in (58.5, 61.0, 63.5, 65.2, 72.8, 74.5):
    for y, name, s in ((HIGH - 0.7, "shrub04", 0.55), (HIGH - 2.1, "privet", 0.42), (LOW, "fern02", 0.7)):
        x, z = W(u, 3.72)
        model(name, (x, y, z), s, ivy)
        ivy += 1
# A wall lantern at the foot of the stairs.
lx_, lz_ = W(72.5, 3.75)
deco("box", (lx_, LOW + 3.0, lz_), (0.26, 0.38, 0.26), 0xFFE2A8, 0.4, emissive=[3.2, 2.1, 0.9])
for h in (2.79, 3.21):
    deco("box", (lx_, LOW + h, lz_), (0.39, 0.07, 0.39), IRON)
deco("box", (lx_ - 0.14, LOW + 3.32, lz_), (0.42, 0.2, 0.07), IRON)
# (Its point light was lost in the daylight; it now hangs in the cellar.)

# Parapets and railings along every drop, open at each ramp and stair.
parapet(-HALF, -40.3, -64, -40.3, MID)
parapet(-56, -40.3, -28.3, -40.3, MID)
parapet(-26.7, -40.3, 0, -40.3, MID)
parapet(10, -40.3, 29.7, -40.3, MID)
parapet(29.7, -40.3, 29.7, -5.5, MID)
parapet(29.7, 1.5, 29.7, 4, MID)
parapet(-HALF, 44.3, -58, 44.3, HIGH)
# Return the coping along the west boundary. The existing bounds solid
# supplies the collision from u = -HALF outwards.
pdeco("box", -HALF - 0.25, 59.8, HIGH + 0.5, 0.5, 1, 30.5, WALLSTONE, 0.95,
      texture=WALLTEX, period=ASHLAR)
pdeco("box", -HALF - 0.25, 59.85, HIGH + 1.06, 0.6, 0.12, 30.5, STONE_DARK, texture="paving")
for v in (44.3, 51, 58, 65, 72):
    pdeco("box", -HALF - 0.27, v, HIGH + 0.59, 0.66, 1.18, 0.7, STONE, texture="paving")
    pdeco("box", -HALF - 0.27, v, HIGH + 1.26, 0.76, 0.16, 0.8, STONE_DARK, texture="paving")
    x, z = W(-HALF + 0.06, v + 0.52)
    model("fern02", (x, HIGH, z), 0.55, int(v))
parapet(-53, 44.3, -36.3, 44.3, HIGH)
parapet(-31.7, 44.3, -3.5, 44.3, HIGH)
parapet(3.5, 44.3, 30.3, 44.3, HIGH)
parapet(30.3, 44, 30.3, 20, HIGH)
parapet(30.3, 16, 30.3, 14.3, HIGH)
parapet(30.3, 12.5, 30.3, 4.3, HIGH)  # pass 9: open over the L3 ladder from the east street
parapet(30.3, 4.3, 51.6, 4.3, HIGH)  # open over the L1 ladder (gameplay pass 4)
parapet(53.2, 4.3, 66, 4.3, HIGH)
parapet(72, 4.3, HALF, 4.3, HIGH)
for u0, u1 in ((-58.3, -58.3), (-52.7, -52.7)):
    parapet(u0, 44 - 15 * TREAD, u1, 44, MID, h=1.0 + 0.0)
for v0 in (15.7, 20.3):
    parapet(30 - 15 * TREAD, v0, 30, v0, MID)
# The ramps' own side walls over the drop, their coping climbing with each
# ramp to meet the parapet at its head (#849).
def on_ramp(a, a_top, a_foot):
    """The surface height of a MID-to-LOW ramp at a along its axis."""
    return MID + (LOW - MID) * (a - a_top) / (a_foot - a_top)


# R3, from u = 29.8 (MID) to 48 (LOW). (Its north wall was cut over the
# old L1 slot; L1 now climbs from the lane, east of the ramp foot.)
ramp_wall(29.7, -5.8, on_ramp(29.7, 29.8, 48), 48, -5.8, LOW)
ramp_wall(29.7, 1.8, on_ramp(29.7, 29.8, 48), 48, 1.8, LOW)
for u0 in (-0.3, 10.3):  # R1, from v = -40.2 (MID) to -58 (LOW)
    ramp_wall(u0, -40.3, on_ramp(-40.3, -40.2, -58), u0, -58, LOW)
for u0 in (-64.3, -55.7):  # R2, from v = -40.2 (MID) to -56 (LOW)
    ramp_wall(u0, -40.3, on_ramp(-40.3, -40.2, -56), u0, -56, LOW)

# --- The fork: the yellow house, the gate tower and the clocktower ----------------------------

# The narrow yellow half-timbered house in the fork's wedge, its gable facing
# the attackers' lane, between the upper road (west) and the lower road (east).
yf = house(11, 9.5, 90, 10, 7.5, 9.6, OCHRE, MID, roof=ROOF, shutter=SHUTTERS[0], door_side=-1,
           hero=("-a", "-b", "+b"), bay=2.0, awning=0x2F5A44)
# A little fountain-well column and railing in front of it, as at the Ploenlein.
fx, fz = W(10.5, 1.6)
solid("stone", (fx, 0.45, fz), (2.2, 0.9, 2.2), collision_only=True)
for dx, dz, sx, sz in ((1.0, 0, 0.2, 2.2), (-1.0, 0, 0.2, 2.2), (0, 1.0, 1.8, 0.2), (0, -1.0, 1.8, 0.2)):
    deco("box", (fx + dx, 0.45, fz + dz), (sx, 0.9, sz), 0xAD8972, 0.9, texture="sandstone")
    deco("box", (fx + dx, 0.85, fz + dz), (sx + 0.12, 0.13, sz + 0.12), 0xFFF1CF, texture="paving")
    deco("sphere", (fx + dx * 1.12, 0.46, fz + dz * 1.12), (0.13, 0.44, 0.5) if not dz else
         (0.5, 0.44, 0.13), 0xB5914A, 0.6, 0.55)
deco("box", (fx, 0.1, fz), (2.38, 0.2, 2.38), 0x837669, texture="paving")
for dx in (-1, 1):
    for dz in (-1, 1):
        deco("cylinder", (fx + dx, 0.48, fz + dz), (0.4, 0.82, 0.4), STONE, texture="sandstone")
for h, width in ((1.02, 0.55), (2.45, 0.52), (2.57, 0.63)):
    deco("cylinder", (fx, h, fz - 0.95), (width, 0.13, width), 0xCFAB69, 0.62, 0.34)
deco("box", (fx, 0.05, fz), (1.8, 0.1, 1.8), 0x5A5E52, 0.9)
deco("cylinder", (fx, 1.6, fz - 0.95), (0.3, 2.2, 0.3), STONE_DARK, 0.9, texture="paving")
deco("sphere", (fx, 2.8, fz - 0.95), (0.42, 0.42, 0.42), 0xB89A5A, 0.5, 0.5)
fountains.append({"surface": [r4(fx), 0.75, r4(fz)], "size": [1.7, 1.7], "color": 0x4F7E8A,
                  "jets": [{"spout": [r4(fx), 1.9, r4(fz - 0.8)], "land": [r4(fx), 0.75, r4(fz - 0.2)]}]})

# The gate tower over the upper road: two piers and an arch over the ramp.
GV = 33.0  # gate centre (north)
gate_y = MID + (GV - 20) / 24.2 * (HIGH - MID)
g = Frame(0, GV, 0, 0)
# The Siebersturm's render is a warm, sun-aged cream rather than paper white,
# over a grey dressed-stone socle; grey long-and-short quoins frame it.
GATE_LIME = 0xF7E7CC
for side in (-1, 1):
    fbox(g, "wall", side * 4.25, 8.0, 0, 3.5, 20.0, 7.0, GATE_LIME, "limewash")
    fdeco(g, "box", side * 4.25, 1.2 + gate_y / 2, 0, 3.7, 2.4 + gate_y, 7.2, 0xDCD5CA, 0.94,
          texture="paving", period=1.9)
arch_bottom = gate_y + 4.6
fbox(g, "arch", 0, (18.0 + arch_bottom) / 2, 0, 5.0, 18.0 - arch_bottom, 7.0, GATE_LIME, "limewash")
# A round-headed passage as at the Ploenlein: the square collision opening
# keeps its clearance, its top corners are filled by thin visual spandrels
# above head height and a ring of dressed voussoirs follows the curve.
ARCH_R, ARCH_RISE = 3.2, 1.2
arch_c = arch_bottom - ARCH_R
for side in (-1, 1):
    for j in range(10):
        x0 = 0.25 * j
        y_arc = arch_c + math.sqrt(ARCH_R ** 2 - x0 ** 2)
        if y_arc >= arch_bottom - 0.01:
            continue
        fdeco(g, "box", side * (x0 + 0.125), (y_arc + arch_bottom) / 2, 0, 0.26, arch_bottom - y_arc, 7.0,
              GATE_LIME, 0.92, texture="limewash")
half_t = math.asin(2.5 / ARCH_R)
for ring in range(9):
    t = -half_t + (ring + 0.5) / 9 * 2 * half_t
    xr, yr = ARCH_R * math.sin(t), arch_c + ARCH_R * math.cos(t)
    for bsign in (-1, 1):
        fdeco(g, "box", xr + 0.22 * math.sin(t), yr + 0.22 * math.cos(t), bsign * 3.52, 0.62, 0.62, 0.14, 0xCFC6B6 if ring % 2 else 0xBDB3A2,
              0.9, local=ROT_Z(-t), texture="sandstone")
    # The soffit under the ring, through the full depth of the passage.
    fdeco(g, "box", xr, yr + 0.02, 0, 0.62, 0.08, 7.0, 0xB4AA98, 0.92, local=ROT_Z(-t), texture="paving")
# A keystone at the crown.
fdeco(g, "box", 0, arch_bottom + 0.36, 0, 0.5, 0.8, 7.26, 0xD8CDBA, 0.9, texture="sandstone")
# Corner quoins and a hipped-gable roof.
# Pale weathered sandstone, a shade off the render as on the Siebersturm
# (grey paving blocks read as dark checker squares down the shaded edge).
# Long-and-short: each block wraps the corner, its long face alternating
# between the front and the side, laid course over course up the tower.
for sa in (-1, 1):
    for sb in (-1, 1):
        for k in range(9):
            la, lb = (1.05, 0.62) if k % 2 else (0.62, 1.05)
            # The tower's own grey-cream stone, a centimetre proud of the render.
            fdeco(g, "box", sa * (6.0 - la / 2 + 0.01), 0.5 + 2.0 * k, sb * (3.5 - lb / 2 + 0.01), la, 0.92, lb,
                  (0xE6DDCC, 0xDCD3C2, 0xEEE6D6)[(k + sa + sb) % 3], 0.94, texture=DRESSED, period=1.7)
# The roof collision of the old gable stays exactly as it was; only the skin
# changes to the Ploenlein's steep red hipped roof with a lantern and spire.
fsolid(g, "roof", 0, 18.0, 0, 12.0, 7.0 / math.sqrt(2), 7.0 / math.sqrt(2), ROT_X(math.pi / 4))


def hipped_roof(f, L, D, H, pitch, roof, k=22, thick=0.22):
    """A hipped roof skin over an L x D eave rectangle at height H: each face
    is laid in k tapering courses, the steps hidden under hip and ridge caps."""
    tp = math.tan(pitch)
    rise = D / 2 * tp
    slant = D / 2 / math.cos(pitch)
    for i in range(k):
        t0, t1 = i / k, (i + 1) / k
        dist = (t0 + t1) / 2 * slant
        run, up = dist * math.cos(pitch), dist * math.sin(pitch)
        nrm = (math.sin(pitch) * thick / 2, math.cos(pitch) * thick / 2)
        tint = roof
        for side in (1, -1):  # the long faces, tilted about a
            width = L - D * t0 + 0.05
            fdeco(f, "box", 0, H + up + nrm[1], side * (D / 2 - run + nrm[0]), width, thick, slant / k + 0.06,
                  tint, 0.8, local=ROT_X(side * pitch), texture="roof_tile")
            width = D * (1 - t0) + 0.05  # the hip ends, tilted about b
            fdeco(f, "box", side * (L / 2 - run + nrm[0]), H + up + nrm[1], 0, slant / k + 0.06, thick, width,
                  tint, 0.8, local=ROT_Z(-side * pitch), texture="roof_tile")
    # Hip rafters' cap tiles from each eave corner to the ridge ends.
    for sa in (-1, 1):
        for sb in (-1, 1):
            p0 = (sa * L / 2, H, sb * D / 2)
            p1 = (sa * (L - D) / 2, H + rise, 0.0)
            da, dy, db = p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]
            length = math.sqrt(da * da + dy * dy + db * db)
            local = q_mul(yaw_q(math.atan2(-db, da)), ROT_Z(math.atan2(dy, math.hypot(da, db))))
            fdeco(f, "box", (p0[0] + p1[0]) / 2, (p0[1] + p1[1]) / 2 + thick * 0.9, (p0[2] + p1[2]) / 2,
                  length + 0.1, 0.24, 0.3, ROOF_DARK, 0.8, local=local, texture="roof_tile")
    fdeco(f, "box", 0, H + rise + thick * 0.9, 0, L - D + 0.3, 0.26, 0.32, ROOF_DARK, 0.8, texture="roof_tile")
    # Timber eaves fascia all round.
    for side in (1, -1):
        fdeco(f, "box", 0, H - 0.06, side * (D / 2 - 0.03), L, 0.2, 0.08, TIMBER, 0.8, texture="wood")
        fdeco(f, "box", side * (L / 2 - 0.03), H - 0.06, 0, 0.08, 0.2, D, TIMBER, 0.8, texture="wood")
    return H + rise


GATE_TOP = hipped_roof(g, 12.9, 7.9, 18.0, math.radians(62), ROOF)
# The original triangular collision runs right to each end. Return a
# matching gabled dormer over both hips, including the end faces.
for side in (-1, 1):
    fdeco(g, "box", side * 5.15, 18, 0, 1.82, 4.96, 4.96, GATE_LIME,
          local=ROT_X(math.pi / 4), texture="limewash")
    for slope in (-1, 1):
        fdeco(g, "box", side * 5.15, 19.8, slope * 1.75, 2.04, 0.18, 5.2, ROOF,
              local=ROT_X(slope * math.pi / 4), texture="roof_tile")
    fdeco(g, "box", side * 6.09, 19.4, 0, 0.05, 1.34, 1, 0xFFFFFF, texture="casement")
# Dormer-like hatches on the long faces, as on the Siebersturm.
for bsign in (-1, 1):
    fdeco(g, "box", 0, 20.4, bsign * 2.75, 1.0, 1.1, 0.5, GATE_LIME, 0.9, texture="limewash")
    fdeco(g, "box", 0, 20.3, bsign * 3.01, 0.55, 0.75, 0.04, GLASS, 0.3)
    fdeco(g, "box", 0, 21.05, bsign * 2.7, 1.2, 0.14, 0.9, ROOF_DARK, 0.8, texture="roof_tile")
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
# Rain has run off the dial, the sills and the string courses and left the
# render streaked and greyed below them; the foot is dark with splash-back.
for (a_, y_, w_, h_, op) in ((-0.35, 13.4, 0.22, 2.6, 0.22), (0.42, 13.1, 0.14, 3.2, 0.16), (0.0, 12.9, 1.4, 1.6, 0.1),
                             (-0.3, 12.6, 0.5, 1.4, 0.16), (0.25, 8.4, 0.4, 1.7, 0.18),
                             (-3.6, 11.3, 2.4, 1.3, 0.12), (3.4, 11.4, 1.9, 1.0, 0.1),
                             (-2.2, arch_bottom + 0.55, 3.2, 1.0, 0.13), (2.6, arch_bottom + 0.6, 2.4, 0.9, 0.11)):
    fdeco(g, "box", a_, y_, 3.513, w_, h_, 0.01, 0x4E4A40, 0.97, opacity=op)
for side in (-1, 1):
    fdeco(g, "box", side * 4.25, 2.6 + gate_y + 0.45, 3.515, 3.5, 0.9, 0.01, 0x5A5244, 0.97, opacity=0.18)
# A gilded bezel behind the dial, string courses between the stages, a
# moulded cornice under the eaves and a copper lantern on the ridge.
deco("cylinder", g.vec(0, 15.6, 3.53), (2.35, 0.05, 2.35), 0xB8923E, 0.45, 0.7, rot=g.rot(ROT_X(math.pi / 2)))
for yy, hh, grow in ((arch_bottom + 1.2, 0.28, 0.3), (12.2, 0.24, 0.26), (17.85, 0.36, 0.5)):
    fdeco(g, "box", 0, yy, 0, 12.0 + grow, hh, 7.0 + grow, STONE_DARK, 0.9, texture="paving")
# The open lantern and needle spire over the ridge, as on the Ploenlein tower:
# a white drum, a slate cap, an onion, a tall tapering needle and a gilt ball.
SLATE = 0x3A4048
gt = GATE_TOP
for dy, size, color, shape, rough, metal in (
        (0.9, (1.5, 1.8, 1.5), CHALK, "cylinder", 0.9, 0.0),
        (1.85, (1.8, 0.16, 1.8), STONE_DARK, "cylinder", 0.9, 0.0),
        (2.25, (1.3, 0.7, 1.3), SLATE, "cylinder", 0.6, 0.2),
        (2.95, (1.05, 1.0, 1.05), SLATE, "sphere", 0.6, 0.2),
        (3.9, (0.55, 1.4, 0.55), SLATE, "cylinder", 0.6, 0.2),
        (5.2, (0.3, 1.6, 0.3), SLATE, "cylinder", 0.6, 0.2),
        (6.5, (0.14, 1.4, 0.14), SLATE, "cylinder", 0.6, 0.3),
        (7.35, (0.3, 0.3, 0.3), 0xC9A24A, "sphere", 0.35, 0.85),
        (8.0, (0.05, 1.1, 0.05), 0xC9A24A, "cylinder", 0.35, 0.85)):
    fdeco(g, shape, 0, gt + dy, 0, *size, color, rough, metal)
for k in range(4):  # the lantern's arched openings
    t = k * math.pi / 2
    fdeco(g, "box", 0.76 * math.cos(t), gt + 0.95, 0.76 * math.sin(t), 0.12, 0.9, 0.4, GLASS, 0.4,
          local=yaw_q(-t))
lights.append({"pos": [r4(lx), r4(arch_bottom - 0.6), r4(lz)], "color": [1.0, 0.74, 0.46], "intensity": 1650000.0,
               "range": 14.0, "radius": 0.1})
# The town's name over the arch on both faces, sandstone at the foot of the
# piers and ivy climbing the pier corners.
for bsign in (1, -1):
    signs.append({"pos": list(g.vec(0, arch_bottom + 1.56, bsign * 3.62)),
                  "yaw": r4(g.yaw + (0.0 if bsign > 0 else math.pi)), "size": [3.2, 0.42], "text": "WALDAU",
                  "paper": 0x7A2A22, "ink": 0xE8C878})
    for side in (-1, 1):
        x, z = g.at(side * 6.25, bsign * 3.75)
        for k, (yy, name, s) in enumerate(((MID, "privet", 0.8), (MID + 1.9, "shrub04", 0.6),
                                            (MID + 3.6, "shrub04", 0.45))):
            model(name, (x, yy, z), s, k + side)

# The yellow house's guild sign on its iron bracket, over its door at the fork.
fdeco(yf, "box", -5.6, 3.6, 2.9, 1.2, 0.07, 0.07, IRON, 0.5, 0.6)
fdeco(yf, "cylinder", -5.85, 3.15, 2.9, 0.8, 0.05, 0.8, 0xC9A24A, 0.4, 0.8, local=ROT_X(math.pi / 2))
yx, yy_, yz = yf.vec(-5.9, 2.6, 0.0)
lights.append({"pos": [r4(yx), r4(yy_), r4(yz)], "color": [1.0, 0.74, 0.46], "intensity": 18000.0, "range": 10.0,
               "radius": 0.1})
# Ivy and box hedging round the fountain-well railing in front of it.
for k, (du, dv) in enumerate(((12.4, 1.0), (8.7, 2.4), (12.3, 2.6))):
    x, z = W(du, dv)
    model(("privet", "shrub02", "fern02")[k], (x, MID, z), 0.6, k)

# The clocktower post (enterable): a stone tower west of the upper road
# with stairs inside up to a lookout over the fork.
CT = Frame(-10, 22, 0, MID)
CTL, CTH = 7.0, 15.0
hollow(CT, CTL, CTL, 7.75, 0xF8EAD4, {
    "+a": [(0.0, 1.3, 0.0, 2.3, "door"), (-2.0, 0.9, 5.4, 6.8, "open"), (2.0, 0.9, 5.4, 6.8, "open")],
    "+b": [(-1.2, 1.2, 5.4, 6.8, "open"), (1.2, 1.2, 5.4, 6.8, "open")],
    "-b": [(0.0, 1.2, HIGH, 6.8, "open")],  # the lookout door onto the plank bridge
    "-a": [(1.4, 1.1, 5.4, 6.8, "open")],
})
# hollow() centres the masonry on the perimeter. Meet its interior
# surface so daylight cannot leak around the floors or behind the steps.
CT_IN = CTL - WALL_T
fsolid(CT, "wood", 0, -0.085, 0, CT_IN, 0.23, CT_IN, collision_only=False)
# Turn on a full-width landing instead of entering the first step
# sideways against the wall. Keep the upper flight clear of the floor.
flight = 1.85
run = 0.36
corner = -CT_IN / 2 + flight
centre = corner - flight / 2
oak = 0xD6A36B
for i in range(6):
    top = RISE * (i + 1)
    a = corner + (5.5 - i) * run
    fsolid(CT, "stair", a, top / 2, centre, run, top, flight, collision_only=False)
    fdeco(CT, "box", a + run / 2, top - 0.022, centre, 0.07, 0.06, flight, oak, texture="wood")
fsolid(CT, "stair", centre, 7 * RISE / 2, centre, flight, 7 * RISE, flight, collision_only=False)
fdeco(CT, "box", corner, 7 * RISE - 0.022, centre, 0.07, 0.06, flight, oak, texture="wood")
for i in range(8):
    top = RISE * (8 + i)
    b = corner + (i + 0.5) * run
    fsolid(CT, "stair", centre, top / 2, b, flight, top, run, collision_only=False)
    fdeco(CT, "box", centre, top - 0.022, b - run / 2, flight, 0.06, 0.07, oak, texture="wood")
landing = corner + 8 * run
fsolid(CT, "wood", flight / 2, HIGH - 0.1, 0, CT_IN - flight, 0.2, CT_IN, collision_only=False)
fsolid(CT, "wood", centre, HIGH - 0.1, (landing + CT_IN / 2) / 2, flight, 0.2, CT_IN / 2 - landing,
       collision_only=False)
fdeco(CT, "box", centre, HIGH + 0.008, landing, flight, 0.02, 0.12, oak, texture="wood")
# Oak handrail around the outside of the turn, on iron wall brackets.
rail = -CT_IN / 2 + 0.12
turn = 7 * RISE + 0.9
beam(CT, corner + 6 * run, turn - 6 * RISE, rail, corner, turn, rail, 0.09, oak, 0.09)
beam(CT, corner, turn, rail, rail, turn, rail, 0.09, oak, 0.09)
beam(CT, rail, turn, rail, rail, turn, corner, 0.09, oak, 0.09)
beam(CT, rail, turn, corner, rail, HIGH + 0.9, landing, 0.09, oak, 0.09)
for i in (0, 3, 6):
    fdeco(CT, "box", corner + i * run, turn - i * RISE - 0.055, rail - 0.06, 0.055, 0.06, 0.15, IRON)
for i in (0, 4, 8):
    fdeco(CT, "box", rail - 0.06, turn + i * RISE - 0.055, corner + i * run, 0.15, 0.06, 0.055, IRON)
fbox(CT, "ceiling", 0, 7.6, 0, CT_IN, 0.3, CT_IN, 0xEFE6D6, "limewash")
fbox(CT, "wall", 0, (CTH + 7.75) / 2, 0, CTL + 0.1, CTH - 7.75, CTL + 0.1, 0xF8EAD4, "limewash")
gable_roof(CT, CTL + 0.4, CTL + 0.4, CTH, CHALK, ROOF_DARK, False, overhang=0.4)
# A slender bell turret on the ridge.
tx, ty, tz = CT.vec(0, CTH + CTL / 2 + 0.2, 0)
deco("cylinder", (tx, ty + 1.2, tz), (1.3, 2.4, 1.3), CHALK, 0.9, texture="limewash")
deco("cylinder", (tx, ty + 2.6, tz), (1.5, 0.4, 1.5), 0x33463C, 0.6, 0.3)
deco("sphere", (tx, ty + 3.3, tz), (1.1, 1.2, 1.1), 0x33463C, 0.6, 0.3)
deco("cylinder", (tx, ty + 4.4, tz), (0.08, 1.6, 0.08), 0xC9A24A, 0.4, 0.8)
# Long-and-short dressed-stone quoins up every corner (as on the gate tower),
# a dressed socle and a moulded eaves cornice, so the tower reads as
# rendered masonry rather than a grey box.
for sa in (-1, 1):
    for sb in (-1, 1):
        for k in range(8):
            la, lb = (0.95, 0.55) if (k + sa * sb) % 2 else (0.55, 0.95)
            o = CTL / 2 + (0.21 if k < 4 else 0.06)  # a centimetre proud: the hollow's walls stand 0.2 out
            fdeco(CT, "box", sa * (o - la / 2), 1.45 + 1.85 * k, sb * (o - lb / 2),
                  la, 0.82, lb, (0xE2DACB, 0xD9D1C1, 0xE8E0D2)[(k + sa + sb) % 3], 0.94, texture=DRESSED,
                  period=1.7)
CTO = CTL / 2 + 0.2
for (a, b, sa_, sb_) in ((0, CTO, CTL + 0.54, 0.14), (0, -CTO, CTL + 0.54, 0.14),
                         (-CTO, 0, 0.14, CTL + 0.54)):
    fdeco(CT, "box", a, 0.45, b, sa_, 1.05, sb_, 0xE6DFD4, 0.95, texture="paving", period=1.9)
for b0_, b1_ in ((-CTO - 0.07, -0.85), (0.85, CTO + 0.07)):  # either side of the door on +a
    fdeco(CT, "box", CTO, 0.45, (b0_ + b1_) / 2, 0.14, 1.05, b1_ - b0_, 0xE6DFD4, 0.95, texture="paving", period=1.9)
fdeco(CT, "box", 0, CTH - 0.2, 0, CTL + 0.4, 0.3, CTL + 0.4, 0xE4DED4, 0.9, texture="paving")
fdeco(CT, "box", 0, CTH - 0.42, 0, CTL + 0.24, 0.16, CTL + 0.24, 0xD4CEC4, 0.9, texture="paving")
# Dressed sills and lintels proud of the loopholes and the lookout door.
for (a, b, along_a, w_, lo, hi) in ((CTL / 2, -2.0, False, 0.9, 5.4, 6.8), (CTL / 2, 2.0, False, 0.9, 5.4, 6.8),
                                    (-1.2, CTL / 2, True, 1.2, 5.4, 6.8), (1.2, CTL / 2, True, 1.2, 5.4, 6.8),
                                    (-CTL / 2, 1.4, False, 1.1, 5.4, 6.8), (0.0, -CTL / 2, True, 1.2, HIGH, 6.8),
                                    (CTL / 2, 0.0, False, 1.3, 0.0, 2.3)):
    out = 1 if (a if not along_a else b) > 0 else -1
    for y_, hgt, grow in ((lo - 0.07, 0.14, 0.5), (hi + 0.13, 0.26, 0.6)):
        if y_ < 0.2:
            continue
        sa_, sb_ = (w_ + grow, 0.7) if along_a else (0.7, w_ + grow)
        fdeco(CT, "box", a, y_, b, sa_, hgt, sb_, 0xEAE4DA, 0.9, texture="paving", period=2.2)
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
# String courses, gilded clock bezels, a window over each clock and a taller spire.
for yy in (7.9, 13.0):
    fdeco(CT, "box", 0, yy, 0, CTL + 0.42, 0.26, CTL + 0.42, STONE_DARK, 0.9, texture="paving")
for normal in ("+b", "+a"):
    da, db = (0, 1) if normal == "+b" else (1, 0)
    rot = CT.rot(ROT_X(math.pi / 2)) if normal == "+b" else CT.rot(ROT_Z(math.pi / 2))
    r = CTL / 2 + 0.1
    deco("cylinder", CT.vec(da * r, 11.2, db * r), (2.3, 0.05, 2.3), 0xB8923E, 0.45, 0.7, rot=rot)
    window_deco(CT, da * (CTL / 2 + 0.05), 13.85, db * (CTL / 2 + 0.05), normal, w=0.7, h=1.0, head=True)
deco("cylinder", (tx, ty + 4.0, tz), (0.42, 1.3, 0.42), 0x33463C, 0.6, 0.3)
lights.append({"pos": [r4(c) for c in CT.vec(0, 3.0, 0)], "color": [1.0, 0.76, 0.5], "intensity": 22000.0,
               "range": 10.0, "radius": 0.1})
signs.append({"pos": list(CT.vec(CTL / 2 + 0.25, 2.9, -2.0)), "yaw": r4(CT.yaw + math.pi / 2),
              "size": [2.2, 0.4], "text": "UHRTURM", "paper": 0xF2E6C8, "ink": 0x2A2A2A})

# --- The market square (bombsite A side) ------------------------------------------------------

MX, MV = -47.0, 2.0
mf = Frame(MX, MV, 0, MID)
# An octagonal Justitia-style fountain after the Roemerberg reference (ref03):
# a carved, reeded sandstone basin with corner pilasters and cartouches, a
# row of low wrought-iron swags around the basin, a pedestal
# with lion-mask spouts, a fluted shaft and a dark bronze Justice figure
# with raised sword and scales. Collision is unchanged: the eight basin
# slabs and the 0.7 m column only.
# Red Main sandstone, as round the Roemerberg: a warm body, a pale worn
# coping that catches the sun and a dark, damp plinth at the setts.
BASIN, BASIN_LIGHT, BASIN_DARK = 0xE6BCA4, 0xF6E2D0, 0x8E7466
BRONZE = 0x3F5148
GILT = 0xB08E4A


def seg(f, p0, p1, t, color, rough=0.55, metal=0.5, shape="box"):
    """A bar or rod (its local y axis) from frame point p0 to p1."""
    w0, w1 = f.vec(*p0), f.vec(*p1)
    d = [w1[i] - w0[i] for i in range(3)]
    n = math.sqrt(sum(c * c for c in d))
    dx, dy, dz = (c / n for c in d)
    q = [dz, 0.0, -dx, 1.0 + dy]
    if dy < -0.999999:
        q = [1., 0., 0., 0.]
    m = math.sqrt(sum(c * c for c in q))
    deco(shape, [(w0[i] + w1[i]) / 2 for i in range(3)], (t, n, t), color, rough, metal,
         rot=[r4(c / m) for c in q])


def ring_at(r, u, t):
    return r * math.cos(t) - u * math.sin(t), r * math.sin(t) + u * math.cos(t)


RAIL_R = 3.25
RAIL_H = RAIL_R * math.tan(math.pi / 8)
for k in range(8):
    t = k / 8 * 2 * math.pi
    side = yaw_q(-t + math.pi / 2)
    a, b = ring_at(3.2, 0, t)
    fbox(mf, "stone", a, 0.45, b, 2.75, 0.9, 0.4, BASIN, "paving", local=side)
    # Moulded plinth and an overhanging coping.
    a, b = ring_at(3.28, 0, t)
    fdeco(mf, "box", a, 0.09, b, 2.95, 0.18, 0.5, BASIN_DARK, 0.95, local=side, texture="paving", period=1.4)
    a, b = ring_at(3.2, 0, t)
    fdeco(mf, "box", a, 0.845, b, 2.95, 0.12, 0.62, BASIN_LIGHT, 0.88, local=side, texture="paving", period=1.4)
    # Carved reeds either side of an oval cartouche on every panel.
    for u in (-0.95, -0.6, 0.6, 0.95):
        a, b = ring_at(3.4, u, t)
        fdeco(mf, "cylinder", a, 0.52, b, 0.11, 0.52, 0.11, BASIN_LIGHT, 0.9, texture="paving", period=1.0)
    a, b = ring_at(3.4, 0, t)
    fdeco(mf, "sphere", a, 0.53, b, 0.62, 0.46, 0.12, BASIN_LIGHT, 0.85, local=side, texture="paving", period=0.8)
    # Pilaster over each corner joint.
    tv = t + math.pi / 8
    a, b = ring_at(3.6, 0, tv)
    fdeco(mf, "box", a, 0.53, b, 0.28, 0.7, 0.3, BASIN_LIGHT, 0.9, local=yaw_q(-tv + math.pi / 2),
          texture="paving", period=1.2)
    # Recess the ironwork into the carved face. Keep the 0.9 m rim
    # walkable and the space above it clear of non-colliding bars.
    pts = [(-RAIL_H, 0.76), (-0.67, 0.54), (0.0, 0.46), (0.67, 0.54), (RAIL_H, 0.76)]
    for (u0, y0), (u1, y1) in zip(pts, pts[1:]):
        a0, b0 = ring_at(3.54, u0, t)
        a1, b1 = ring_at(3.54, u1, t)
        seg(mf, (a0, y0, b0), (a1, y1, b1), 0.038, IRON)
# Pedestal, lion-mask drum, fluted shaft and a moulded capital.
fsolid(mf, "column", 0, 1.3, 0, 0.7, 2.6, 0.7)
fdeco(mf, "cylinder", 0, 0.8, 0, 1.5, 0.22, 1.5, BASIN_DARK, 0.92, texture="paving", period=1.2)
fdeco(mf, "box", 0, 1.32, 0, 0.92, 0.9, 0.92, BASIN, 0.9, texture="paving", period=1.4)
fdeco(mf, "box", 0, 1.83, 0, 1.08, 0.12, 1.08, BASIN_LIGHT, 0.88, texture="paving", period=1.4)
for da, db in ((1, 0), (-1, 0), (0, 1), (0, -1)):
    # A bronze lion mask on each face, standing proud of the block (the
    # flat plaques read as green paper squares at square range).
    fdeco(mf, "sphere", 0.47 * da, 1.32, 0.47 * db, 0.34 if db else 0.16, 0.38, 0.16 if db else 0.34,
          BRONZE, 0.45, 0.6)
fdeco(mf, "cylinder", 0, 2.24, 0, 0.94, 0.7, 0.94, BASIN, 0.9, texture="paving", period=1.2)
for k in range(4):
    t = k * math.pi / 2 + math.pi / 4
    fdeco(mf, "sphere", 0.47 * math.cos(t), 2.5, 0.47 * math.sin(t), 0.2, 0.22, 0.2, BRONZE, 0.5, 0.55)
fdeco(mf, "cylinder", 0, 2.64, 0, 1.2, 0.1, 1.2, BASIN_LIGHT, 0.88, texture="paving", period=1.2)
fdeco(mf, "cylinder", 0, 2.74, 0, 0.58, 0.1, 0.58, BASIN_LIGHT, 0.88, texture="paving", period=1.0)
fdeco(mf, "cylinder", 0, 3.3, 0, 0.42, 1.2, 0.42, BASIN, 0.9, texture="paving", period=1.0)
for k in range(8):
    t = k * math.pi / 4
    fdeco(mf, "cylinder", 0.205 * math.cos(t), 3.3, 0.205 * math.sin(t), 0.075, 1.12, 0.075, BASIN_LIGHT, 0.9)
fdeco(mf, "cylinder", 0, 3.94, 0, 0.56, 0.12, 0.56, BASIN_LIGHT, 0.88, texture="paving", period=1.0)
fdeco(mf, "box", 0, 4.05, 0, 0.7, 0.1, 0.7, BASIN_LIGHT, 0.88, texture="paving", period=1.0)
for k in range(4):
    t = k * math.pi / 2 + math.pi / 4
    fdeco(mf, "sphere", 0.36 * math.cos(t), 3.98, 0.36 * math.sin(t), 0.13, 0.13, 0.13, BASIN_LIGHT, 0.88)
fdeco(mf, "cylinder", 0, 4.18, 0, 0.5, 0.16, 0.5, BASIN_DARK, 0.9, texture="paving", period=1.0)
# Justitia in dark patinated bronze, facing the west approach across the square:
# sword raised in her right hand, scales held out in her left.
statue = Frame(MX, MV, -90, MID)
S0 = 4.26
for shape, a, y, b, size in (
        ("cylinder", 0, 0.06, 0, (0.5, 0.12, 0.46)),     # robe hem
        ("cylinder", 0, 0.42, 0, (0.44, 0.62, 0.38)),    # skirt
        ("cylinder", 0, 0.86, 0, (0.34, 0.32, 0.28)),    # waist
        ("sphere", 0, 1.1, 0, (0.38, 0.5, 0.28)),        # bodice
        ("sphere", 0, 1.3, 0, (0.48, 0.16, 0.26)),       # shoulders
        ("cylinder", 0, 1.42, 0, (0.11, 0.12, 0.11)),    # neck
        ("sphere", 0, 1.56, 0.01, (0.2, 0.25, 0.21)),    # head
        ("sphere", 0, 1.62, -0.09, (0.13, 0.12, 0.12)),  # hair knot
        ("box", 0.08, 0.45, 0.2, (0.07, 0.6, 0.05)),     # drapery folds
        ("box", -0.1, 0.5, 0.19, (0.06, 0.5, 0.05)),
        ("sphere", -0.36, 1.72, 0.03, (0.09, 0.1, 0.09)),  # sword hand
        ("sphere", 0.6, 1.2, 0.04, (0.09, 0.09, 0.09))):   # scales hand
    fdeco(statue, shape, a, S0 + y, b, *size, BRONZE, 0.5, 0.55)
seg(statue, (-0.2, S0 + 1.3, 0.0), (-0.36, S0 + 1.7, 0.03), 0.095, BRONZE, 0.5, 0.55)
seg(statue, (0.2, S0 + 1.3, 0.0), (0.6, S0 + 1.2, 0.04), 0.095, BRONZE, 0.5, 0.55)
seg(statue, (0.17, S0 + 1.22, 0.1), (-0.15, S0 + 0.86, 0.15), 0.06, BRONZE, 0.5, 0.55)  # sash
fdeco(statue, "box", -0.36, S0 + 2.2, 0.03, 0.045, 0.9, 0.014, GILT, 0.45, 0.7)
fdeco(statue, "box", -0.36, S0 + 1.77, 0.03, 0.22, 0.03, 0.035, GILT, 0.45, 0.7)
fdeco(statue, "sphere", -0.36, S0 + 1.64, 0.03, 0.05, 0.05, 0.05, GILT, 0.45, 0.7)
fdeco(statue, "cylinder", 0.6, S0 + 1.11, 0.04, 0.025, 0.14, 0.025, GILT, 0.45, 0.7)
fdeco(statue, "box", 0.6, S0 + 1.04, 0.04, 0.46, 0.025, 0.025, GILT, 0.45, 0.7)
for pa in (0.4, 0.8):
    fdeco(statue, "box", pa, S0 + 0.93, 0.04, 0.012, 0.22, 0.012, GILT, 0.45, 0.7)
    fdeco(statue, "cylinder", pa, S0 + 0.82, 0.04, 0.2, 0.03, 0.2, GILT, 0.45, 0.7)
fx, fy, fz = mf.vec(0, 0.7, 0)
jets = []
for k in range(4):
    t = k / 4 * 2 * math.pi + math.pi / 4
    sx, sz = fx + 0.5 * math.cos(t), fz + 0.5 * math.sin(t)
    jets.append({"spout": [r4(sx), 2.55, r4(sz)], "land": [r4(fx + 2.0 * math.cos(t)), 0.7, r4(fz + 2.0 * math.sin(t))]})
fountains.append({"surface": [r4(fx), 0.7, r4(fz)], "size": [6.1, 6.1], "octagonal": True, "color": 0x4A7C88, "jets": jets})
# (Gameplay pass 5: the four open stalls round the fountain are gone; the
# market's open stands are in the two rows of the pass 5 section.)
for i, (u, v) in enumerate([(-58, 4), (-35, 1), (-26.5, 10.5), (-62.5, 13.5), (-28, 12), (-30, -10)]):
    if i == 5:  # pass 7: the rest gave way to the log stores by the west house and the Schranne
        crate_stack(u, v, MID, i + 3)
    # Dress existing market cover as flower stands with linen parasols.
    # The canopy clears heads and leaves the lanes between stalls open.
    if i % 2:
        canopy = (0xB44330, 0x3B826F, 0xD59439)[i // 2]
        # A linen parasol: eight gores of striped cloth on ash ribs round a
        # turned pole, a deep scalloped skirt at the rim and a crown at the
        # top, so seen from under it is a tent of cloth, not a lid.
        pdeco("cylinder", u, v, 1.6, 0.07, 3.2, 0.07, 0xB89A74, texture="wood")
        pf = Frame(u, v, 22.5 * i, MID)
        R_, top_, rim_ = 1.45, 3.15, 2.62
        slant = math.hypot(R_, top_ - rim_)
        tilt = math.atan2(top_ - rim_, R_)
        for j in range(8):
            t = (j + 0.5) * math.pi / 4
            ca_, cb_ = math.cos(t), math.sin(t)
            for (r0_, r1_) in ((0.0, R_ * 0.52), (R_ * 0.48, R_)):  # inner and outer half of the gore
                rm_ = (r0_ + r1_) / 2
                fdeco(pf, "box", ca_ * rm_, top_ - (top_ - rim_) * rm_ / R_, cb_ * rm_, (r1_ - r0_) / math.cos(tilt),
                      0.012, 2 * r1_ * math.sin(math.pi / 8) + 0.03, canopy if j % 2 else 0xF2E4C8, 0.95,
                      local=q_mul(yaw_q(-t), ROT_Z(-tilt)), texture="limewash", period=0.8)
            if j % 2 == 0:  # an ash rib under every other seam
                tr = j * math.pi / 4
                strut(pf, (0.0, top_ - 0.02, 0.0), (math.cos(tr) * R_ * 0.98, rim_ - 0.03, math.sin(tr) * R_ * 0.98),
                      0.025, 0.025, 0x8A7050)
            fdeco(pf, "box", math.cos(t) * R_ * 0.93, rim_ - 0.1, math.sin(t) * R_ * 0.93, 0.03, 0.2,
                  2 * R_ * math.sin(math.pi / 8) * 0.93, canopy if j % 2 else 0xF2E4C8, 0.95,
                  local=yaw_q(-t), texture="limewash", period=0.6)
        fdeco(pf, "cone", 0, top_ + 0.06, 0, 0.3, 0.16, 0.3, canopy, 0.9, texture="limewash")
        fdeco(pf, "sphere", 0, top_ + 0.18, 0, 0.08, 0.08, 0.08, 0xC8A060, 0.5, 0.4)
        for sign in (-1, 1):
            x, z = W(u, v)
            dx, _, dz = q_rot(yaw_q((i + 3) * 0.37), (sign * 0.46, 0, 0))
            model("shrub04", (x + dx, 0.91, z + dz), 0.5, i)
            deco("box", (x + dx, 1.17, z + dz), (0.77, 0.61, 0.018), 0xFFFFFF,
                 rot=yaw_q((i + 3) * 0.37), texture="geranium")
# Low planted tubs hug the market counters, keeping sightlines clear
# between the existing pieces of cover.
for u, v in ((-55.3, 9.6), (-39.6, 9.4), (-55.6, -8.4), (-44.6, -7.0)):
    pdeco("cylinder", u, v, 0.24, 0.64, 0.48, 0.64, 0xB96138, texture="limewash")
    pdeco("cylinder", u, v, 0.46, 0.72, 0.11, 0.72, 0xD69566, texture="limewash")
    x, z = W(u, v)
    model("privet", (x, 0.42, z), 0.79, round(u))
    model("fern02", (x, 0.45, z), 0.63, round(v))
for u, v in ((-60, -8), (-36, 12), (-59, 13), (-34, -10)):
    lamp(u, v, MID, light=True)
# No flat paved disc or spokes: the square's own cobbles run up to a narrow
# kerb of darker setts round the basin. Drainage gutters run down the
# middle of the two lanes into the square.
for k in range(8):
    t = k / 8 * 2 * math.pi
    fdeco(mf, "box", 3.75 * math.cos(t), 0.03, 3.75 * math.sin(t), 3.2, 0.06, 0.7, 0x857D71, 0.95,
          local=yaw_q(-t + math.pi / 2), texture="cobblestone", period=1.0)
# The Ploenlein's centre drain: a dark, damp sett channel down the crown
# with a pale foot-worn kerb sett either side, so it reads as a cut in the
# street rather than a smeared decal. Stop at the ramp so no horizontal
# surface pokes through the incline.
pdeco("box", 0, 7.0, 0.004, 0.5, 0.02, 25.8, 0x8A877E, 0.6, texture="cobblestone", period=0.32)
pdeco("box", 0, 7.0, 0.01, 0.26, 0.01, 25.8, 0x56554E, 0.4, opacity=0.2)
for side in (-1, 1):
    pdeco("box", side * 0.31, 7.0, 0.005, 0.12, 0.022, 25.8, 0xB4B2AC, 0.9, texture="cobblestone", period=0.4)
# The market square is laid in fields: bands of pale granite slabs split
# the cobbles into panels, and slab crossings step over the lane gutters.
for bu in (MX - 9.5, MX + 9.5):
    pdeco("box", bu, MV + 1.0, 0.006, 0.62, 0.02, 28.0, 0xCFC6B6, 0.92, texture="paving", period=1.2)
for bv in (MV - 10.0, MV + 12.0):
    pdeco("box", MX, bv, 0.007, 30.0, 0.02, 0.62, 0xCFC6B6, 0.92, texture="paving", period=1.2)
for (cu, cv, wu) in ((5.0, -20.0, 9.0), (5.0, -31.0, 9.0), (-60.0, -33.0, 7.0)):
    pdeco("box", cu, cv, 0.012, wu, 0.024, 1.3, 0xD2C8B6, 0.9, texture="paving", period=1.3)
# Wheel-worn bands either side of the crown, polished by carts to the gate.
for gu in (-2.15, 2.15):
    pdeco("box", gu, 7.0, 0.003, 0.72, 0.022, 25.8, 0xC6B9A1, texture="cobblestone", period=1.5)
# Warm iron lanterns either side of the arch on the town face, as in the
# Ploenlein photograph (emissive only; the light budget is spent).
for side in (-1, 1):
    la_, lb_ = side * 3.45, 3.5
    fdeco(g, "box", la_, gate_y + 3.62, lb_ + 0.28, 0.07, 0.07, 0.56, IRON, 0.5, 0.5)
    fdeco(g, "box", la_, gate_y + 3.3, lb_ + 0.5, 0.26, 0.4, 0.26, 0xFFD890, 0.4, emissive=[2.6, 1.3, 0.32])
    fdeco(g, "box", la_, gate_y + 3.55, lb_ + 0.5, 0.36, 0.1, 0.36, IRON, 0.5, 0.5)
# Sett gutters down the R1 lane (draining to the well-house) and the west
# lane: a dark, damp channel of small setts between pale foot-worn kerb
# setts, laid by hand in short runs that wander a hand's width off true.
for (gu, gv0, gv1) in ((5.0, -39.6, -9.0), (-60.0, -39.6, -27.0)):
    n = max(3, int((gv1 - gv0) / 3.2))
    for k in range(n):
        va, vb = gv0 + (gv1 - gv0) * k / n, gv0 + (gv1 - gv0) * (k + 1) / n
        ua = gu + 0.09 * hash1(gu, va, 3.0)
        ub = gu + 0.09 * hash1(gu, vb, 3.0)
        ang = math.atan2(ub - ua, vb - va)
        (xa, za), (xb, zb) = W(ua, va), W(ub, vb)
        rot = yaw_q(math.pi / 2 - ang + math.pi / 2)
        length = math.hypot(ub - ua, vb - va) + 0.04
        deco("box", ((xa + xb) / 2, 0.006, (za + zb) / 2), (length, 0.022, 0.44), 0x8A877E, 0.6, rot=rot,
             texture="cobblestone", period=0.32)
        deco("box", ((xa + xb) / 2, 0.012, (za + zb) / 2), (length, 0.012, 0.24), 0x56554E, 0.4, rot=rot,
             opacity=0.2)
        for side in (-1, 1):
            ox, oz = W(side * 0.28 * math.cos(ang), -side * 0.28 * math.sin(ang))
            deco("box", ((xa + xb) / 2 + ox, 0.008, (za + zb) / 2 + oz), (length, 0.024, 0.13), 0xB4B2AC, 0.9,
                 rot=rot, texture="cobblestone", period=0.4)
tree(-62, -10, MID, "birch", 1.1, 3, linden=True)
tree(-32, 14, MID, "birch", 1.0, 5, linden=True)
mx, mz = W(-61.93, 2.0)
signs.append({"pos": [mx, 2.6, mz], "yaw": r4(math.pi), "size": [2.8, 0.45], "text": "MARKTPLATZ"})

# Town hall cafe (enterable, bombsite A).
th = enterable(-33, -24, 0, 18, 12, CREAM, MID, {
    "-b": [(-4.0, 1.4, 0.0, 2.4, "door"), (1.0, 1.6, 1.0, 2.4, "glass"), (5.0, 1.6, 1.0, 2.4, "glass")],
    "+b": [(-5.0, 1.6, 1.0, 2.4, "glass"), (0.0, 1.6, 1.0, 2.4, "glass"), (5.0, 1.6, 1.0, 2.4, "glass")],
    "+a": [(1.5, 1.4, 0.0, 2.4, "door")],
    "-a": [(0.0, 1.3, 0.0, 2.4, "open")],  # pass 5: the west-edge rotation's way in
}, H=8.4, shutter=SHUTTERS[1], roof=0xFFAA7D,
   dormers=((-5.1, -1, "gable"), (0, -1, "shed"), (5.1, -1, "gable")))
for a, b in ((-5.5, -2.5), (-1.5, -2.5), (2.5, -2.5), (-5.5, 2.0), (2.5, 2.2)):
    table(th, a, b)
fbox(th, "counter", 6.6, 0.55, -1.5, 1.0, 1.1, 5.0, 0x6A4426, "wood")
fdeco(th, "box", 6.6, 1.13, -1.5, 1.15, 0.06, 5.15, 0x3A2A1E, 0.4)
for k in range(4):
    barrel(th, 8.2, 0.55, -3.4 + 1.0 * k)
signs.append({"pos": [r4(c) for c in th.vec(0, 4.3, -6.22)], "yaw": r4(th.yaw + math.pi), "size": [4.2, 0.6],
              "text": "RATHAUS CAFE", "paper": 0xF2E6C8, "ink": 0x5A2A1A})
# Alternating wine and linen canvas over the two café tables. Each
# awning meets the wall above the glazing and clears the door swing.
for a in (-7.0, 3.5):
    table(th, a, -8.5)
    for k in range(7):
        colour = 0xA72D23 if k % 2 == 0 else 0xFFF0CB
        fdeco(th, "box", a + (k - 3) * 0.54, 2.98, -7.86, 0.54, 0.062, 3.6,
              colour, 0.92, local=ROT_X(-0.31), texture="limewash")
    fdeco(th, "box", a, 2.32, -9.56, 3.78, 0.27, 0.055, 0xA72D23, texture="metal_shutter")
    for side in (-1, 1):
        edge = a + side * 1.84
        beam(th, edge, 2.62, -6.19, edge, 2.39, -9.55, t=0.075, color=IRON, depth=0.078)
# Break the stone base and the gutter at the actual opening on the -b
# face. The exterior jambs extend 20 cm beyond the 1.4 m doorway.
# hollow() traverses this face from +a to -a, so centre -4 maps to a=+4.
for start, end in ((-9.0, 3.1), (4.9, 9.0)):
    centre = (start + end) / 2
    fdeco(th, "box", centre, 0.34, -6.205, end - start, 0.74, 0.11, 0xC5B79E, texture="concrete", period=1.55)
    fdeco(th, "box", centre, 0.73, -6.23, end - start, 0.1, 0.16, STONE, texture="sandstone")
    fdeco(th, "box", centre, 0.005, -6.48, end - start, 0.042, 0.61, 0x978775, texture="cobblestone", period=1.22)
for name, a, b in (("privet", -5.9, -6.5), ("shrub03", -2.1, -6.5), ("fern02", 3.0, -6.5), ("privet", -8.5, -6.5)):
    x, z = th.at(a, b)
    model(name, (x, MID, z), 0.6, int(a))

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

# Gameplay pass 5: power positions. Three houses open their first floor:
# a plank loft up a ladder, its unglazed windows over a lane, the loft in
# view of the doorways below, so whoever holds it can be flushed from the
# street and from inside. The rose house at the fork corner watches the
# fork and, from its north window, the Wehrgang (the attackers' counter to
# the lookout); the ochre house on the west street watches the alley from
# S5 and, from its south window, the market's north row.
fk = enterable(19, -20, 90, 10, 14, ROSE, MID, {
    "-b": [(3.0, 1.4, 0.0, 2.4, "open")],
    "+b": [(2.0, 1.4, 0.0, 2.4, "open")],
    "-a": [(0.0, 1.4, 1.0, 2.3, "glass")],
}, H=8.4, shutter=SHUTTERS[2], loft={"side": "-b", "depth": 4.0, "ladder": 1.0, "windows": (3.9, -1.3),
                                           "end": (("+a", -3.5),)})
barrel(fk, -3.8, 0.55, 5.6)
barrel(fk, -3.8, 0.55, 4.7)
wo = enterable(-44, 32, 90, 10, 15, OCHRE, MID, {
    "-a": [(-2.0, 1.4, 0.0, 2.4, "open"), (5.1, 1.1, 4.78, 5.88, "open")],
    "+b": [(-3.0, 1.4, 0.0, 2.4, "open")],
}, H=8.4, shutter=SHUTTERS[0], loft={"side": "+b", "depth": 4.0, "ladder": 1.0, "windows": (-1.3,)})
barrel(wo, 3.9, 0.55, -6.0)
barrel(wo, 3.0, 0.55, -6.2)

# Mid-tier houses (solid).
# Hero faces front the fork, the attackers' lane and the market: every bay
# glazed, geranium boxes, shop windows and a front door. Faces against the
# boundary are left bare.
house(-12, 8, 0, 12, 9, 7.6, SKY, MID, shutter=SHUTTERS[2], hero=("+a",))
house(-24, 22, 0, 13, 9, 8.2, ROSE, MID, shutter=SHUTTERS[1], hero=("+b",))
house(21, 10, 90, 10, 11, 8.4, CREAM, MID, shutter=SHUTTERS[3], hero=("-a",))
house(16, 26, 0, 13, 9, 7.8, SAGE, MID, shutter=SHUTTERS[0], hero=("-a",))
house(-10, -14, 90, 12, 11, 8.0, APRICOT, MID, shutter=SHUTTERS[0], hero=("+b",))
house(-68, 2, 90, 11, 12, 8.6, CREAM, MID, shutter=SHUTTERS[1], hero=("+b",), skip_faces=("-b",))
house(-66, -20, 0, 16, 11, 8.0, SAGE, MID, shutter=SHUTTERS[3], skip_faces=("-a",))
# Gameplay pass 5: the ochre house on the west street is open (see the
# power positions after the bakery).
house(-25, 36, 0, 12, 9, 7.6, SKY, MID, shutter=SHUTTERS[1])
house(-48, -34, 0, 12, 9, 7.4, APRICOT, MID, shutter=SHUTTERS[2])
house(-12, -32, 90, 10, 11, 7.8, CREAM, MID, shutter=SHUTTERS[3])
house(22, -33, 0, 12, 9, 7.4, SAGE, MID, shutter=SHUTTERS[1])

# --- The upper village: courtyard, winery terrace, castle gate ---------------------------------

house(-52, 56, 0, 20, 12, 9.0, CREAM, HIGH, shutter=SHUTTERS[1])
house(-24, 60, 0, 14, 10, 8.4, ROSE, HIGH, shutter=SHUTTERS[0])
house(48, 62, 0, 15, 10, 8.4, OCHRE, HIGH, shutter=SHUTTERS[2])
house(-68, 66, 90, 14, 10, 8.0, SAGE, HIGH, shutter=SHUTTERS[3], skip_faces=("-b",))
# The castle gatehouse towers on the north boundary.
for tu, ts, th_ in ((-6, 7.0, 15.0), (18, 6.0, 13.0)):
    tf = Frame(tu, 71.5, 0, HIGH)
    fbox(tf, "wall", 0, (th_ - 1) / 2, 0, ts, th_ + 1, ts, 0xD9CDB5, "paving")
    for a in (-ts / 2 + 0.6, 0, ts / 2 - 0.6):
        for b in (-1, 1):
            fbox(tf, "parapet", a, th_ + 0.55, b * (ts / 2 - 0.3), 1.0, 1.1, 0.6, 0xD9CDB5, "paving")
    # The courtyard faces +b. Dressed courses wrap both returns below the battlements.
    for y, h, lip, tint in ((0.55, 1.1, 0.14, STONE_DARK), (3.3, 0.24, 0.22, STONE),
                            (th_ - 0.36, 0.55, 0.44, STONE)):
        fdeco(tf, "box", 0, y, 0, ts + lip, h, ts + lip, tint, texture="paving")
    for side in (-1, 1):
        window_deco(tf, side * 1.65, 5.0, ts / 2, "+b", w=0.48, h=1.4, sill=False)
        window_deco(tf, side * ts / 2, 8.5, 0, "+a" if side > 0 else "-a", w=0.5, h=1.4, sill=False)
    # Suspended wine-red pennant with a gold lozenge and pointed hem.
    b = ts / 2 + 0.16
    fdeco(tf, "box", 0, th_ - 1.65, b, 2.4, 0.13, 0.14, TIMBER, texture="wood")
    fdeco(tf, "box", 0, th_ - 3.65, b, 1.7, 4, 0.06, 0x982D30)
    fdeco(tf, "box", 0, th_ - 5.65, b, 1.2, 1.2, 0.05, 0x982D30, local=ROT_Z(math.pi / 4))
    fdeco(tf, "box", 0, th_ - 3.65, b + 0.04, 0.82, 0.82, 0.04, 0xFFD063, local=ROT_Z(math.pi / 4))
    for k in range(7):
        model("privet", tf.vec(-ts / 2 + 0.28 + 0.18 * (k % 2), th_ - 1.35 - k * 0.8, ts / 2),
              0.9 - k * 0.08, k)
# Castle wall linking the towers, along the boundary.
pbox("wall", -HALF, HALF - 10, 75.2, 77.2, HIGH - 1, HIGH + 7.0, "paving", 0xD9CDB5)
for y, h, tint in ((0.52, 1.04, STONE_DARK), (6.8, 0.4, STONE)):
    pdeco("box", -5, 76.1, HIGH + y, 140, h, 2.4, tint, texture="paving")
for u in (-20, -13, 1, 9, 25, 32, 38):
    for k in range(5):
        x, z = W(u + 0.33 * (k % 2), 75.02)
        model("shrub04" if k < 2 else "privet", (x, HIGH + 6.65 - k * 0.82, z), 0.92 - k * 0.1, u + k)
    model("fern02", (x + 0.15, HIGH, z), 0.8, u)
for i in range(int(2 * HALF / 2.6) - 3):
    u = -HALF + 1.3 + i * 2.6
    if i % 2 == 0:
        pdeco("box", u, 76.2, HIGH + 7.5, 1.3, 1.0, 2.0, 0xD9CDB5, texture="paving")
# The defenders' courtyard: a linden, a well and benches.
tree(7, 64, HIGH, "birch", 1.5, 9, linden=True)
wf = Frame(-12, 54, 0, HIGH)
fbox(wf, "stone", 0, 0.45, 0, 2.2, 0.9, 2.2, STONE, "paving")
for a in (-0.9, 0.9):
    fdeco(wf, "box", a, 1.97, 0, 0.18, 2.24, 0.18, TIMBER, 0.85, texture="wood")
# Seat both rafters on the same ridge, with one eave on each side.
pitch = 0.4
ridge = 3.14
for side in (-1, 1):
    fdeco(wf, "box", 0, ridge - 0.8 * math.sin(pitch), side * 0.8 * math.cos(pitch),
          2.6, 0.12, 1.6, ROOF, 0.85, local=ROT_X(side * pitch), texture="roof_tile")
fdeco(wf, "box", 0, ridge + 0.04, 0, 2.68, 0.13, 0.19, ROOF_DARK, 0.83, texture="roof_tile")
for a in (-0.9, 0.9):
    fdeco(wf, "box", a, 2.64, 0, 0.16, 0.15, 2.18, TIMBER, 0.85, texture="wood")
# Hand-cranked windlass, hemp coil and a suspended iron-bound pail.
fdeco(wf, "cylinder", 0, 2.15, 0, 0.23, 2.24, 0.23, 0xB7854F, local=ROT_Z(math.pi / 2), texture="wood")
fdeco(wf, "cylinder", 0, 2.15, 0, 0.3, 0.46, 0.3, 0xCDB083, local=ROT_Z(math.pi / 2), texture="planks", period=0.22)
fdeco(wf, "box", 1.13, 1.96, 0, 0.065, 0.45, 0.065, IRON)
fdeco(wf, "cylinder", 1.26, 1.77, 0, 0.08, 0.28, 0.08, TIMBER, local=ROT_Z(math.pi / 2), texture="wood")
fdeco(wf, "cylinder", 0, 1.87, 0.14, 0.035, 0.56, 0.035, 0xCDB083)
for side in (-1, 1):
    beam(wf, 0, 1.6, 0.14, side * 0.19, 1.4, 0.14, 0.025, IRON, 0.025)
    fdeco(wf, "cylinder", 0, 1.24 + side * 0.14, 0.14, 0.405, 0.045, 0.405, IRON)
fdeco(wf, "cylinder", 0, 1.24, 0.14, 0.38, 0.36, 0.38, 0xB08C61, texture="planks", period=0.45)
fdeco(wf, "cylinder", 0, 1.423, 0.14, 0.32, 0.01, 0.32, 0x392F29)
for u, v in ((-12, 48), (24, 50), (-14, 66), (30, 66)):
    lamp(u, v, HIGH, light=True)
for i, (u, v) in ((3, (14, 48)),):  # pass 9: (-8, 64) and (22, 62) went for budget  # the spawn Zwinger stands at (-18, 50)
    crate_stack(u, v, HIGH, i + 11)

# Winery cellar (enterable, bombsite B).
wc = enterable(50, 21, 0, 16, 14, CHALK, HIGH, {
    "-a": [(-2.0, 1.6, 0.0, 2.5, "door"), (3.5, 1.4, 1.0, 2.4, "glass")],
    "+b": [(3.0, 1.6, 0.0, 2.5, "door")],
    "-b": [(-4.0, 1.4, 1.0, 2.4, "glass"), (4.0, 1.4, 1.0, 2.4, "glass")],
    "+a": [(0.0, 1.3, 0.0, 2.3, "open")],  # pass 5: a doorway from the shaft hatch side
}, H=8.0, roof=ROOF_OLD, shutter=SHUTTERS[3], grime=False)
for a in (-5.0, -3.4, -1.8, 1.8, 3.4, 5.0):
    barrel(wc, a, 0.55, -5.2, lying=True)
for a in (-5.0, -3.4, 3.4, 5.0):
    barrel(wc, a, 1.4, -5.2, lying=True)
# The press room: worn stone flags (clear of the stairwell at a 5..7.8,
# b 2.5..7), a boarded ceiling between the joists, a tarred dado and oak
# skirting that stop at the doors, wine and damp stains, and oak cradles
# under the two tiers of casks.
for a0_, a1_, b0_, b1_ in ((-7.8, 4.95, -6.8, 6.8), (4.95, 7.8, -6.8, 2.45)):
    fdeco(wc, "box", (a0_ + a1_) / 2, 0.036, (b0_ + b1_) / 2, a1_ - a0_, 0.012, b1_ - b0_, 0xC6AA86, 0.93,
          texture="paving", period=1.7)
fdeco(wc, "box", 0, 3.585, 0, 15.6, 0.02, 13.6, 0xB48C64, 0.85, texture="wood", period=1.9)
for face, lo, hi, doors_ in (("-a", -6.8, 6.8, ((-2.85, -1.15),)), ("+a", -6.8, 6.8, ()),
                             ("-b", -7.8, 7.8, ()), ("+b", -7.8, 7.8, ((2.15, 3.85),))):
    cuts = [lo] + [x for d in doors_ for x in d] + [hi]
    for k in range(0, len(cuts), 2):
        s0, s1 = cuts[k], cuts[k + 1]
        m, n = (s0 + s1) / 2, s1 - s0
        for y_, h_, off, col, tex, op in ((0.55, 1.0, 0.012, 0x8C7658, "limewash", 1.0),
                                          (0.09, 0.14, 0.03, 0x6A4A30, "wood", 1.0),
                                          (1.07, 0.05, 0.02, 0x5A4030, "wood", 1.0)):
            if face[1] == "a":
                fdeco(wc, "box", (7.8 - off) * (1 if face[0] == "+" else -1), y_, m, 2 * off, h_, n, col, 0.9,
                      texture=tex, period=1.5, **({"opacity": op} if op < 1 else {}))
            else:
                fdeco(wc, "box", m, y_, (6.8 - off) * (1 if face[0] == "+" else -1), n, h_, 2 * off, col, 0.9,
                      texture=tex, period=1.5, **({"opacity": op} if op < 1 else {}))
for k, (a_, b_, w_, h_) in enumerate(((-7.785, 4.5, 1.4, 1.1), (-3.0, -6.785, 1.8, 0.9), (2.5, -6.785, 1.2, 1.3),
                                      (7.785, -3.5, 1.6, 0.8), (-6.0, 6.785, 1.0, 1.0))):
    if abs(a_) > 7:
        fdeco(wc, "box", a_, 1.7 + 0.3 * (k % 2), b_, 0.01, h_, w_, 0x4A3C30, 0.95, opacity=0.3)
    else:
        fdeco(wc, "box", a_, 1.7 + 0.3 * (k % 2), b_, w_, h_, 0.01, 0x4A3C30, 0.95, opacity=0.3)
for a_, b_, r_ in ((0.6, 0.0, 1.4), (-1.2, -3.8, 0.9), (2.8, -4.4, 0.7)):
    fdeco(wc, "cylinder", a_, 0.044, b_, r_, 0.004, r_ * 0.8, 0x4A1E22, 0.4, opacity=0.4)
for y_, a0_, a1_ in ((0.1, -5.7, 5.7), (0.95, -5.7, -2.7), (0.95, 2.7, 5.7)):
    for db in (-0.32, 0.32):
        fdeco(wc, "box", (a0_ + a1_) / 2, y_, -5.2 + db, a1_ - a0_, 0.14, 0.12, 0x7A5634, 0.85, texture="wood",
              period=1.4)
for a_ in (-5.7, -4.2, -2.7, 2.7, 4.2, 5.7):
    for db in (-0.32, 0.32):
        fdeco(wc, "box", a_, 0.5, -5.2 + db, 0.12, 0.95, 0.12, 0x6E4E30, 0.85, texture="wood", period=1.4)
# Use and age: the plaster has fallen in places to show the rubble behind
# it, soot from candles and the press-room stove greys the wall heads, a
# trodden track darkens the flags from the west door to the press and the
# stair, a wagon-wheel candle crown hangs over the floor and stoneware
# stands on a shelf by the south door (all visual, on or above the walls).
for k, (a_, b_, y_, w_, h_) in enumerate(((-7.79, 1.2, 2.35, 1.2, 0.75), (-2.8, 6.79, 2.6, 1.0, 0.6),
                                          (7.79, -4.2, 1.95, 0.9, 0.55), (1.2, -6.79, 2.95, 1.3, 0.5),
                                          (-7.79, -5.0, 1.55, 0.7, 0.4))):
    on_a = abs(a_) > 7
    roll = ROT_X(0.3 * hash1(k, 95.0)) if on_a else ROT_Z(0.3 * hash1(k, 95.0))
    fdeco(wc, "box", a_, y_, b_, 0.012 if on_a else w_, h_, w_ if on_a else 0.012, 0x9C8E78, 0.97,
          texture="cobblestone", period=1.3, local=roll)
for (a_, b_, sa_, sb_) in ((-7.785, 0, 0.01, 13.6), (7.785, 0, 0.01, 13.6), (0, -6.785, 15.6, 0.01),
                           (0, 6.785, 15.6, 0.01)):
    fdeco(wc, "box", a_, 3.25, b_, sa_, 0.65, sb_, 0x3A3026, 0.97, opacity=0.2)
for (a_, b_, sa_, sb_, yw) in ((-4.0, -1.6, 7.6, 1.3, 0.12), (3.4, 3.6, 1.3, 5.0, -0.08)):
    fdeco(wc, "box", a_, 0.044, b_, sa_, 0.003, sb_, 0x3A3228, 0.5, local=yaw_q(yw), opacity=0.22)
ca, cb, cy = -3.6, -1.2, 2.95
fdeco(wc, "cylinder", ca, cy, cb, 1.35, 0.07, 1.35, 0x5A4430, 0.85, texture="wood", period=0.6)
for t in (0.0, math.pi / 2):
    fdeco(wc, "box", ca, cy, cb, 1.3, 0.05, 0.06, 0x5A4430, 0.85, local=yaw_q(t), texture="wood")
for t in (0.6, 2.2):
    fdeco(wc, "box", ca + 0.45 * math.cos(t), (cy + 3.58) / 2, cb + 0.45 * math.sin(t), 0.025,
          3.58 - cy, 0.025, IRON, 0.5, 0.6)
for k in range(4):
    t = k * math.pi / 2 + 0.4
    pa_, pb_ = ca + 0.62 * math.cos(t), cb + 0.62 * math.sin(t)
    fdeco(wc, "cylinder", pa_, cy + 0.11, pb_, 0.05, 0.16, 0.05, 0xF2EAD6, 0.7)
    fdeco(wc, "sphere", pa_, cy + 0.215, pb_, 0.03, 0.06, 0.03, 0xFFD27A, 0.3, emissive=[5.0, 2.8, 0.8])
# The candles throw a warm pool over the press-room floor.
_cx, _cz = wc.at(ca, cb)
lights.append({"pos": [r4(_cx), r4(wc.y + cy + 0.3), r4(_cz)], "color": [1.0, 0.66, 0.36], "intensity": 90000.0,
               "range": 10.0, "radius": 0.4})
fdeco(wc, "box", -3.9, 1.72, 6.62, 3.6, 0.05, 0.32, 0x7A5634, 0.85, texture="wood", period=1.2,
      local=ROT_X(0.012))
for a_ in (-5.3, -2.5):
    fdeco(wc, "box", a_, 1.6, 6.7, 0.05, 0.2, 0.18, IRON, 0.5, 0.6)
for k, (a_, h_, d_, c_) in enumerate(((-5.4, 0.34, 0.22, 0xB09A78), (-5.0, 0.26, 0.18, 0x8A6A4A),
                                      (-4.5, 0.4, 0.2, 0xC8B89A), (-3.9, 0.3, 0.24, 0x7E6650),
                                      (-3.3, 0.36, 0.17, 0xA89070), (-2.7, 0.28, 0.2, 0x6E5A48))):
    fdeco(wc, "rounded_cylinder", a_, 1.745 + h_ / 2, 6.62, d_, h_, d_, c_, 0.7)
fbox(wc, "wood", 0, 0.75, 1.5, 2.6, 1.5, 2.6, 0xA88660, "planks")  # wine press
fdeco(wc, "cylinder", 0, 2.1, 1.5, 0.3, 1.4, 0.3, IRON, 0.5, 0.6)
# The press reads as a basket press: a slatted cage in hoops on a stone
# tray, the screw through an oak crossbeam on two cheeks, a lever bar.
fdeco(wc, "cylinder", 0, 1.505, 1.5, 2.75, 0.05, 2.75, 0x6E6456, 0.9, texture="paving", period=1.2)
fdeco(wc, "cylinder", 0, 1.98, 1.5, 1.7, 0.9, 1.7, 0x8A6440, 0.85, texture="planks", period=0.32)
for yy in (1.68, 2.3):
    fdeco(wc, "cylinder", 0, yy, 1.5, 1.74, 0.07, 1.74, 0x3A3430, 0.5, 0.6)
for a_ in (-1.15, 1.15):
    fdeco(wc, "box", a_, 2.35, 1.5, 0.28, 1.7, 0.32, 0x5E4026, 0.85, texture="wood")
fdeco(wc, "box", 0, 3.05, 1.5, 2.7, 0.34, 0.36, 0x5E4026, 0.85, texture="wood")
fdeco(wc, "box", 0.2, 2.62, 1.5, 0.08, 0.08, 1.9, 0x6A4A30, 0.85, texture="wood", local=ROT_X(0.25))
fdeco(wc, "cylinder", 0, 2.55, 1.5, 1.3, 0.12, 1.3, 0x5A4030, 0.85, texture="wood")  # the follower block
# The walls above the dado: old lime over rubble, smoke-yellowed under
# the joists and peeled back in places to the stone; a summer beam under
# the joists carried on wall posts with knee braces.
OPEN = {"-a": ((-2.8, -1.2), (2.8, 4.2)), "+a": ((-0.6, 0.6),), "-b": ((-4.7, -3.3), (3.3, 4.7)),
        "+b": ((2.2, 3.8),)}
for face, lo, hi in (("-a", -6.8, 6.8), ("+a", -6.8, 6.8), ("-b", -7.8, 7.8), ("+b", -7.8, 7.8)):
    sgn = 1 if face[0] == "+" else -1
    cuts = [lo] + [x for d in OPEN[face] for x in d] + [hi]
    for (y_, h_, segs, col) in ((1.8, 1.4, list(zip(cuts[::2], cuts[1::2])), 0xEADCC0),
                                (3.0, 1.0, [(lo, hi)], 0xCCB690)):
        for s0, s1 in segs:
            m, n = (s0 + s1) / 2, s1 - s0
            if face[1] == "a":
                fdeco(wc, "box", (7.8 - 0.01) * sgn, y_, m, 0.02, h_, n, col, 0.95, texture="limewash",
                      period=2.2)
            else:
                fdeco(wc, "box", m, y_, (6.8 - 0.01) * sgn, n, h_, 0.02, col, 0.95, texture="limewash",
                      period=2.2)
for k, (face, c, y_, w_, h_) in enumerate((("-a", -5.0, 1.6, 1.3, 0.8), ("-a", 1.0, 2.9, 0.9, 0.5),
                                            ("+b", -0.5, 2.2, 1.1, 0.7), ("+a", -4.5, 1.5, 1.4, 0.6),
                                            ("+a", 4.2, 2.6, 0.8, 0.9), ("-b", 0.2, 2.9, 1.2, 0.45))):
    sgn = 1 if face[0] == "+" else -1
    if face[1] == "a":
        fdeco(wc, "box", (7.8 - 0.025) * sgn, y_, c, 0.02, h_, w_, 0x9C8C74, 0.97, texture="cobblestone",
              period=1.3)
    else:
        fdeco(wc, "box", c, y_, (6.8 - 0.025) * sgn, w_, h_, 0.02, 0x9C8C74, 0.97, texture="cobblestone",
              period=1.3)
fdeco(wc, "box", 0, 3.33, 0, 15.6, 0.34, 0.36, 0x5A3E28, 0.85, texture="wood", period=2.4)  # summer beam
for a_ in (-7.62, 7.62):
    if a_ > 0:
        continue  # the +a wall's opening sits under the beam's end
    fdeco(wc, "box", a_, 1.7, 0, 0.3, 3.4, 0.32, 0x5A3E28, 0.85, texture="wood")
    fdeco(wc, "box", a_ + 0.45, 3.0, 0, 1.0, 0.18, 0.2, 0x5A3E28, 0.85, texture="wood", local=ROT_Z(0.75))
for a_ in (-6.0, -1.0):  # posts and braces on the +b wall
    fdeco(wc, "box", a_, 1.75, 6.68, 0.26, 3.5, 0.2, 0x5E4026, 0.85, texture="wood")
    fdeco(wc, "box", a_ + 0.4, 3.05, 6.68, 0.95, 0.16, 0.16, 0x5E4026, 0.85, texture="wood", local=ROT_Z(0.7))
# A bottle rack against the +b wall: oak uprights, four shelves of laid
# bottles showing their dark green ends and the odd foil cap.
for a_ in (-7.0, -5.3, -3.6):
    fdeco(wc, "box", a_, 1.0, 6.5, 0.08, 2.0, 0.42, 0x6A4A30, 0.85, texture="wood")
for k in range(4):
    yy = 0.25 + k * 0.5
    fdeco(wc, "box", -5.3, yy - 0.06, 6.5, 3.5, 0.04, 0.42, 0x7A5634, 0.85, texture="wood")
    fdeco(wc, "box", -5.3, yy + 0.1, 6.48, 3.36, 0.26, 0.36, 0x16241A, 0.3, 0.2)
    for j in range(6):
        aa = -6.85 + j * 0.62 + 0.1 * hash1(j, k, 61.0)
        fdeco(wc, "cylinder", aa, yy + 0.1, 6.3, 0.09, 0.05, 0.09,
              (0x24402C, 0x2A3A24, 0xB89A4A, 0x5A1A22)[(j + k) % 4], 0.25, 0.3, local=ROT_X(math.pi / 2))
signs.append({"pos": [r4(c) for c in wc.vec(-8.2, 3.0, 0)], "yaw": r4(wc.yaw + math.pi / 2 + math.pi),
              "size": [2.6, 0.5], "text": "WEINKELLER", "paper": 0xF2E6C8, "ink": 0x5A1A2A})
# Vineyard rows on the terrace: posts, wires and vines.
# (Gameplay pass 4: a headland (XA0..XA1) crosses the rows half way, so
# the defenders can cut from the second gate across to the Winery Stairs.)
XA0, XA1 = 38.0, 40.4
# The vines stand in the ground, not in the setts: a grass sward over the
# whole vineyard and its headland, hoed earth ridged along each row and a
# path trodden bare across the headland (visual skins, 1-2 cm thick).
pdeco("box", 47.9, 38.95, HIGH + 0.008, 27.8, 0.016, 16.5, 0xB8C890, 0.97, texture="soil", period=5.0)
for r in range(8):
    u = 36.0 + r * 3.4 + 0.06 * hash1(r, 51.0)
    for (p0, p1) in ((30.9, XA0 - 0.15), (XA1 + 0.15, 47.1)):
        pdeco("box", u, (p0 + p1) / 2, HIGH + 0.02, 1.15 + 0.1 * abs(hash1(r, p0)), 0.03, p1 - p0, 0x7A6248, 0.98,
              texture="soil", period=2.2, rot=yaw_q(0.006 * hash1(r, p0, 52.0)))
pdeco("box", 46.0, (XA0 + XA1) / 2 + 0.1, HIGH + 0.018, 24.0, 0.012, 0.9, 0x8A7458, 0.98, texture="soil",
      period=1.8, rot=yaw_q(0.012))
for r in range(8):
    u = 36.0 + r * 3.4
    v0, v1 = 31.0, 47.0
    for (p0, p1) in ((v0, XA0), (XA1, v1)):
        pbox("post", u - 0.1, u + 0.1, p0, p1, HIGH, HIGH + 1.15, visible=False)
        pdeco("box", u, (p0 + p1) / 2, HIGH + 1.2, 0.03, 0.03, p1 - p0, IRON, 0.5, 0.6)
    n = 7
    for k in range(0, n + 1, 3 if r % 2 else 2):
        v = v0 + (v1 - v0) * k / n
        if XA0 - 0.2 < v < XA1 + 0.2:
            v = XA0 if v < (XA0 + XA1) / 2 else XA1
        pdeco("box", u, v, HIGH + 0.75, 0.1, 1.5, 0.1, 0x6A5034, texture="wood")
    for k in range(14):
        v = v0 + 0.6 + (v1 - v0 - 1.2) * k / 13
        if XA0 - 0.3 < v < XA1 + 0.3:
            continue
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

# Gameplay pass 5: the blue house on the river lane is open: a doorway
# at each end and a loft whose two windows look down the lane.
rl = enterable(37, -27, 90, 16, 10, SKY, LOW, {
    "+a": [(0.0, 1.4, 0.0, 2.4, "open")],
    "+b": [(-5.0, 1.4, 0.0, 2.4, "open")],
}, H=8.4, shutter=SHUTTERS[1], loft={"side": "+b", "depth": 3.8, "ladder": 1.2, "windows": (4.69, -2.34)})
barrel(rl, -6.6, 0.55, -3.6)
barrel(rl, -5.7, 0.55, -3.7)
house(66, -32, 90, 14, 9, 7.6, CREAM, LOW, shutter=SHUTTERS[2])
# Houses facing the promenade, screening the mid tier.
house(-38, -49, 0, 16, 8, 7.0, ROSE, LOW, shutter=SHUTTERS[0])
house(-14, -48, 0, 14, 8, 7.2, OCHRE, LOW, shutter=SHUTTERS[3])
house(24, -48, 0, 14, 9, 7.4, CREAM, LOW, shutter=SHUTTERS[1])
house(-70.5, -52, 90, 8, 8, 6.6, SKY, LOW, shutter=SHUTTERS[2], skip_faces=("-b",))
house(48, -50, 0, 12, 9, 7.2, SAGE, LOW, shutter=SHUTTERS[0])
# Cart ruts worn into the river lane: two polished, darker tracks that
# wander a little, in four runs.
for k in range(4):
    va, vb = -39.0 + 10.2 * k, -39.0 + 10.2 * (k + 1)
    du = 0.15 * hash1(k, 11.0)
    for side in (-1, 1):
        pdeco("box", 45.0 + du + side * 0.72, (va + vb) / 2, LOW + 0.009, 0.34, 0.012, vb - va + 0.1, 0x3A342C, 0.55,
              texture="cobblestone", period=0.9, opacity=0.4, rot=yaw_q(0.012 * hash1(k, side)))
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
# (Pass 3 moved the u = 32 and 50 planters clear of the attacker spawns.)
for i, u in enumerate((-66, -50, -30, -12, 24, 57, 64)):
    v = -64.0
    pbox("stone", u - 2.2, u + 2.2, v - 1.0, v + 1.0, LOW, LOW + 0.6, "paving", STONE)
    pbox("lawn", u - 1.9, u + 1.9, v - 0.7, v + 0.7, LOW + 0.6, LOW + 0.65)
    tree(u, v, LOW + 0.6, "birch", 1.0 + 0.1 * (i % 3), i, linden=True)
for u in (-57, -38, -17, 6, 28, 48, 66):
    lamp(u, -72.5, LOW, light=u in (6, 48))  # the third light now fills the cellar gallery
    f = Frame(u + 3.0, -72.2, 0, LOW)
    fbox(f, "board", 0, 0.45, 0, 1.8, 0.08, 0.5, 0xB08A62, "planks")
    # A park bench: three reclined back slats on cast-iron ends with
    # scrolled arms, the seat boards worn pale where people sit.
    for k, yy in enumerate((0.66, 0.82, 0.98)):
        fdeco(f, "box", 0, yy, -0.24 - 0.035 * k, 1.84, 0.11, 0.045, 0xB08A62, 0.85, local=ROT_X(-0.22),
              texture="wood", period=0.8)
    for a in (-0.82, 0.82):
        fdeco(f, "box", a, 0.22, 0, 0.07, 0.45, 0.45, IRON, 0.5, 0.6)
        fdeco(f, "box", a, 0.8, -0.24, 0.06, 0.72, 0.06, IRON, 0.5, 0.6, local=ROT_X(-0.22))
        fdeco(f, "box", a, 0.68, -0.02, 0.06, 0.05, 0.46, IRON, 0.5, 0.6)
        fdeco(f, "sphere", a, 0.62, 0.22, 0.09, 0.14, 0.09, IRON, 0.5, 0.6)
railing(-HALF, -74.0, HALF, -74.0, LOW)
sx_, sz_ = W(-3.0, -40.08)
signs.append({"pos": [sx_, -1.2, sz_], "yaw": r4(math.pi / 2),
              "size": [2.6, 0.45], "text": "SEEPROMENADE"})

# --- West gates: barricaded streets out of town ----------------------------------------------

for gv in (12.0, -8.0):
    gf = Frame(-HALF - 3.0, gv, 90, MID)
    for side in (-1, 1):
        fbox(gf, "wall", side * 3.6, 6.0, 0, 2.4, 12.0, 6.0, 0xE0D2B6, "limewash")
    fbox(gf, "arch", 0, 9.0, 0, 4.8, 6.0, 6.0, 0xE0D2B6, "limewash")
    gable_roof(gf, 9.6, 6.0, 12.0, 0xE0D2B6, ROOF, False, overhang=0.3, fascia=False)
    # Barricade: carts, beams and sandbags across the arch.
    for k in range(4):
        fdeco(gf, "box", 0, 0.4 + 0.55 * k, 1.5, 4.8, 0.3, 0.3, 0x6A5034, 0.85, local=ROT_Z(0.12 * (-1) ** k),
              texture="wood")
    fsolid(gf, "wood", 0, 3.0, 1.5, 4.8, 6.0, 0.8)
    for k in range(6):
        fdeco(gf, "sphere", -2.0 + 0.8 * k, 0.3, 2.5, 0.9, 0.45, 0.6, 0xA89A78, 0.95)

# --- Routes, cover and risky shortcuts (gameplay pass) ----------------------------------------


def cart(u, v, y, phi, load="hay"):
    """A farm cart: a chest-high plank bed on two spoked wheels with its
    shafts on the ground. Its bed and load are cover; the wheels are dressing."""
    f = Frame(u, v, phi, y)
    oak = 0xA88B6A  # sun-greyed oak boards
    fsolid(f, "wood", 0, 0.75, 0, 3.2, 1.5, 1.5)
    fdeco(f, "box", 0, 0.78, 0, 3.2, 0.1, 1.5, shade(oak, 0.8), 0.85, texture="planks")
    for side in (-1, 1):
        # Side and tail boards with their dark iron corner straps.
        fdeco(f, "box", 0, 1.05, side * 0.72, 3.2, 0.5, 0.07, oak, 0.85, texture="planks", period=0.9)
        fdeco(f, "box", side * 1.57, 1.05, 0, 0.07, 0.5, 1.5, shade(oak, 0.92), 0.85, texture="planks", period=0.9)
        for a in (-1.45, 1.45):
            fdeco(f, "box", a, 1.05, side * 0.765, 0.07, 0.56, 0.03, 0x3A332C, 0.55, 0.5)
        # A spoked wheel: an iron-shod rim of ten short felloes (round at
        # play distance), six spokes through a turned hub, so the ground
        # shows between the spokes.
        wa, wy, wb = 0.2, 0.62, side * 0.86
        for k in range(10):
            ang = k * math.pi / 5 + math.pi / 10
            ca, cy = math.cos(ang) * 0.56, math.sin(ang) * 0.56
            fdeco(f, "box", wa + ca, wy + cy, wb, 0.39, 0.09, 0.1, 0x4E4034, 0.7, 0.2,
                  local=ROT_Z(ang + math.pi / 2), texture="wood")
        for k in range(3):
            fdeco(f, "box", wa, wy, wb, 1.1, 0.055, 0.06, 0x6E5A44, 0.8, local=ROT_Z(k * math.pi / 3),
                  texture="wood")
        fdeco(f, "cylinder", wa, wy, wb + side * 0.02, 0.24, 0.2, 0.24, 0x4A3A2C, 0.7, local=ROT_X(math.pi / 2),
              texture="wood")
        fdeco(f, "box", 2.55, 0.32, side * 0.5, 2.0, 0.09, 0.09, oak, 0.85, local=ROT_Z(-0.28), texture="wood")
    fdeco(f, "cylinder", 0.2, 0.62, 0, 0.12, 1.85, 0.12, 0x3A2E24, 0.7, local=ROT_X(math.pi / 2))
    if load == "hay":
        fsolid(f, "wood", -0.1, 1.75, 0, 2.6, 0.7, 1.3)
        # Loose straw: a pale, streaky mound built up in overlapping
        # forkfuls of stalk-grained straw, ragged tufts standing out of the
        # top and wisps hanging over the side boards.
        straw = (0xF2E2A0, 0xE6D088, 0xF6EAB4, 0xDCC47A)
        # The load: forkfuls of streaky straw heaped into the bed, each
        # lying a little askew (the cracked render stretched into stalks).
        for k, (a_, y_, b_, la, ha, da, tw) in enumerate(((-0.1, 1.42, 0, 3.0, 0.75, 1.42, 0.0),
                                                          (0.5, 1.85, 0.1, 1.5, 0.5, 1.1, 0.12),
                                                          (-0.75, 1.82, -0.12, 1.3, 0.45, 1.0, -0.15))):
            fdeco(f, "box", a_, y_, b_, la, ha, da, straw[k], 0.98, texture="concrete",
                  repeats=(la / 0.25, 1.0, da / 1.5), local=q_mul(ROT_Y(tw), ROT_X(0.08 * (k - 1))))
        for k, (a_, b_) in enumerate(((-0.9, -0.3), (-0.5, 0.35), (0.6, 0.3), (1.0, -0.25), (-0.2, 0.05))):
            fdeco(f, "box", a_, 2.1 + 0.08 * (k % 2), b_, 0.55, 0.26, 0.4, 0xF0CC78, 0.95, texture="reed_bed",
                  period=0.22)
        for side in (-1, 1):
            for k in range(3):
                fdeco(f, "box", -1.0 + 0.95 * k, 1.28, side * 0.8, 0.6, 0.3, 0.05, straw[(k + side) % 4], 0.97,
                      texture="reed_bed", period=0.22, local=ROT_X(side * 0.35))
    else:
        for k, (a, b) in enumerate(((-0.9, -0.35), (-0.9, 0.35), (0.0, -0.35), (0.0, 0.35), (0.9, 0.0))):
            # Bellied oak casks: a rounded stave body, hoops and a head.
            fdeco(f, "rounded_cylinder", a, 1.27, b, 0.66, 0.84, 0.66, shade(0x8A6A4E, 0.9 + 0.1 * (k % 3) / 2), 0.8,
                  texture="planks")
            for h in (0.95, 1.6):
                fdeco(f, "cylinder", a, h, b, 0.69, 0.06, 0.69, 0x4A4038, 0.5, 0.6)
            fdeco(f, "cylinder", a, 1.69, b, 0.5, 0.02, 0.5, 0x3A2C20, 0.85, texture="wood", repeats=(0.6, 0.6, 0.6))
        fsolid(f, "wood", 0, 1.27, 0, 2.6, 0.84, 1.3)


def wall_ladder(u, v, y, height, normal_plan):
    """A climbable ladder on a wall face; normal_plan points from the wall to
    the climber in plan (du, dv). The client draws the rails and rungs."""
    x, z = W(u, v)
    nu, nv = normal_plan
    nx, nz = W(nu, nv)
    ladders.append({"pos": [r4(x), r4(y), r4(z)], "height": r4(height), "normal": [r4(nx), r4(nz)]})


# The fork well-house. A Brunnenhaus of red sandstone under a tile roof
# stands in the fork, so neither spawn can hold the 120 m line up R1 and
# through the gate arch. It leaves a 4 m lane west of it and 6 m east.
bh = Frame(1.8, -6.0, 0, MID)
fbox(bh, "stone", 0, 1.35, 0, 6.6, 2.7, 3.6, 0xC9967A, "sandstone")
fdeco(bh, "box", 0, 0.2, 0, 6.8, 0.4, 3.8, 0x8E7460, 0.95, texture="sandstone")
for side in (-1, 1):
    # Arched niches with the spouts, and a stone trough at waist height.
    fdeco(bh, "box", 0, 1.3, side * 1.81, 1.4, 1.7, 0.06, 0x3A3430, 0.9)
    fdeco(bh, "cylinder", 0, 2.15, side * 1.81, 1.4, 0.06, 1.4, 0x3A3430, 0.9, local=ROT_X(math.pi / 2))
    fdeco(bh, "cylinder", 0, 1.4, side * 1.95, 0.08, 0.35, 0.08, 0x8C6A3A, 0.4, 0.8,
          local=ROT_X(math.pi / 2))
    fbox(bh, "stone", 0, 0.45, side * 2.45, 3.0, 0.9, 1.0, 0xB58A70, "sandstone")
    fdeco(bh, "box", 0, 0.86, side * 2.45, 2.7, 0.04, 0.7, 0x3E5A58, 0.15, 0.1, opacity=0.85)
    for a in (-3.1, 3.1):  # quoins
        fdeco(bh, "box", a, 1.35, side * 1.6, 0.5, 2.7, 0.5, 0xDCC0A8, 0.9, texture="sandstone")
gable_roof(bh, 7.0, 4.0, 2.7, 0xC9967A, ROOF_OLD, False, overhang=0.45, fascia=True, solid_body=True)

# Defenders' second stair (S5) from the courtyard down past the rose house
# towards the town hall, so the west site is contested from both sides.
steps(-36, -32, 44 - 15 * TREAD, 44, MID, "n", 15)
for u0 in (-36.3, -31.7):
    parapet(u0, 44 - 15 * TREAD, u0, 44, MID)

# Risky shortcut L1: a 7.5 m ladder up the winery terrace wall from the
# river lane. Climbing it is slow and in full view of the lane and the
# terrace, but it lands 9 m behind the winery's south door, looking
# straight through it into site B and flanking everyone holding S3 and S4.
L1U = 52.4  # gameplay pass 4: in line with the winery's south door, 9 m behind its threshold
wall_ladder(L1U, 4.0 - 0.12, LOW, HIGH - LOW, (0, -1))

# Risky shortcut L2: a 3 m ladder from the promenade straight up to the
# town hall (site A). It is the attackers' only short way onto A: one
# climber at a time, its head 9 m from the cafe's south windows (pass 9:
# the south door is a window now; the hall is entered east, west or north).
wall_ladder(-27.5, -40.0 - 0.06, LOW, MID - LOW, (0, -1))

# Cover rhythm on the main lanes: carts and stacks every 10-15 m.
# (Pass 9: the courtyard cart went to the pass 9 budget; it blocked no line.)
# River lane crates (pass 9: staggered at v -36, -21 and -9 under the
# terrace parapet, so a runner up the lane has a waist-high box every ~12 m).
crate_stack(45.6, -21.0, LOW, 39)
crate_stack(44.5, -8.6, LOW, 35)
crate_stack(51.0, -35.5, LOW, 37)

# ---- Gameplay pass 2: walls, sheds and the risky routes ----


def wall_box(u0, u1, v0, v1, y, h, color=0xEDE3CF, texture="limewash", cap=True):
    """A free-standing plan-aligned wall of rendered rubble: a rubble
    socle, old lime render spalled in irregular patches down to the stone,
    rain streaks under a tiled coping that has settled in short lengths,
    and green-black grime and weeds along its foot."""
    pbox("wall", u0, u1, v0, v1, y, y + h, visible=False)
    pdeco("box", (u0 + u1) / 2, (v0 + v1) / 2, y + h / 2, u1 - u0, h, v1 - v0, shade(color, 0.97), 0.95,
          texture="concrete", period=4.6 + 0.9 * abs(hash1(u0, v0, 30.0)))
    pdeco("box", (u0 + u1) / 2, (v0 + v1) / 2, y + 0.35, u1 - u0 + 0.04, 0.7, v1 - v0 + 0.04, shade(WALLSTONE, 0.86),
          0.96, texture=RUBBLE, period=3.4)
    along_u = (u1 - u0) > (v1 - v0)
    lo, hi = (u0, u1) if along_u else (v0, v1)
    c0, c1 = (v0, v1) if along_u else (u0, u1)
    cm = (c0 + c1) / 2

    def at(t, n):
        return (t, n) if along_u else (n, t)

    # The coping: lengths of about 3.5 m, each sagging between its ends and
    # set a little higher or lower than its neighbour, so a 30 m run steps
    # and dips instead of running dead level.
    run = hi - lo + 0.16
    ncap = max(1, round(run / 3.5)) if run > 3.0 else 1
    ls = run / ncap
    ends = [0.03 * hash1(lo, cm, k, 31.0) - (0.04 if 0 < k < ncap else 0.0) * abs(hash1(lo, k, 32.0))
            for k in range(ncap + 1)]
    for k in range(ncap if cap else 0):
        ya, yb = ends[k] + 0.012 * hash1(lo, k, 33.0), ends[k + 1] - 0.012 * hash1(lo, k + 1, 33.0)
        m = (yb - ya) / ls
        rot = axis_q((1, 0, 0), math.atan(m)) if along_u else axis_q((0, 0, 1), -math.atan(m))
        t = lo - 0.08 + ls * (k + 0.5)
        u_, v_ = at(t, cm)
        x, z = W(u_, v_)
        wide = (c1 - c0) + 0.16 + 0.03 * hash1(lo, k, 34.0)
        size = (wide, 0.14, ls + 0.01) if along_u else (ls + 0.01, 0.14, wide)
        deco("box", (x, y + h + 0.07 + (ya + yb) / 2, z), size, shade(ROOF_OLD, 0.88 + 0.16 * abs(hash1(lo, k, 35.0))),
             0.85, rot=rot, texture="roof_tile", period=1.2)
        # Rain run-off stains the render below each joint and sag.
        if run > 3.0:
            side = 1 if (k + int(lo)) % 2 else -1
            hs = 0.5 + 0.8 * abs(hash1(lo, k, 36.0))
            n = (c1 + 0.008) if side > 0 else (c0 - 0.008)
            u_, v_ = at(t + 0.5 * ls * hash1(lo, k, 37.0), n)
            ws = 0.35 + 0.5 * abs(hash1(lo, k, 38.0))
            pdeco("box", u_, v_, y + h - hs / 2, ws if along_u else 0.01, hs, 0.01 if along_u else ws,
                  0x4A4A3A, 0.97, opacity=0.3)
    if hi - lo < 3.0:
        return

    def put(t, side, off, yy, st, sy, sn, col, tex=None, period=None, **extra):
        n = (c1 + off) if side > 0 else (c0 - off)
        if along_u:
            pdeco("box", t, n, yy, st, sy, sn, col, 0.95, texture=tex, period=period, **extra)
        else:
            pdeco("box", n, t, yy, sn, sy, st, col, 0.95, texture=tex, period=period, **extra)

    # Shallow render piers every few metres, a ragged damp tide line and
    # grime and moss along the foot. (The render's own texture carries the
    # spalls: irregular, of every size, with the stone showing through.)
    nb = max(1, round((hi - lo) / 4.4))
    for side in (-1, 1):
        put((lo + hi) / 2, side, 0.007, y + 0.78, hi - lo, 0.16, 0.01, 0x2E3420, opacity=0.4)  # green-black grime
        for i in range(nb + 1):
            t = lo + (hi - lo) * i / nb
            if 0 < i < nb:
                put(t, side, 0.08, y + (h - 0.2) / 2, 0.55, h - 0.2, 0.16, shade(color, 0.94), "concrete", 4.0)
                put(t, side, 0.1, y + 0.4, 0.66, 0.8, 0.2, shade(WALLSTONE, 0.8), RUBBLE, 3.0)
            if i == nb:
                break
            ta, tb = t, lo + (hi - lo) * (i + 1) / nb
            for j in range(2):  # the damp tide line, ragged along its top
                hj = 0.45 + 0.4 * abs(hash1(ta, j, side, 5.0))
                put(ta + (tb - ta) * (j + 0.5) / 2 + 0.3 * hash1(ta, j, 6.0), side, 0.006 + 0.002 * j, y + 0.7 + hj / 2,
                    (tb - ta) / 2 * (0.8 + 0.4 * abs(hash1(ta, j, 7.0))), hj, 0.01, shade(color, 0.6), opacity=0.3)
            r = hash1(ta, side, 7.0)
            if hash1(ta, side, 11.0) > 0.2:  # ivy climbing from the foot
                n = (c1 + 0.25) if side > 0 else (c0 - 0.25)
                tt = (ta + tb) / 2 - 0.6 * r
                x, z = W(tt, n) if along_u else W(n, tt)
                model(("shrub04", "privet")[i % 2], (x, y + 0.05, z), 0.9 + 0.3 * abs(r), i + side)
            # Weeds and grass tufts in the angle at the foot.
            n = (c1 + 0.12) if side > 0 else (c0 - 0.12)
            for q in range(2):
                tt = ta + (tb - ta) * (0.25 + 0.5 * q) + 0.4 * hash1(ta, q, side)
                x, z = W(tt, n) if along_u else W(n, tt)
                scenery.append({"name": ("grass", "ground_cover")[q], "pos": [r4(x), r4(y), r4(z)],
                                "rot": yaw_q(i + q), "scale": [0.5 + 0.2 * q] * 3})


def shed(u, v, phi, L, D, H, color, roof=ROOF_OLD, sign=None, front_open=False):
    """A full-height kiosk, boathouse or shed: a solid plank body under a
    tiled roof, with a shuttered counter (or barn doors) on its +b face."""
    f = Frame(u, v, phi, LOW if v < -40 or (u > 30 and v < 4) else MID)
    # Vertical board-and-batten: the skin is turned a quarter about b so
    # the weathered board texture runs upright on all four walls, with a
    # batten over every other joint on the long faces.
    fsolid(f, "wood", 0, H / 2, 0, L, H, D)
    bright = tuple(min(255, int((color >> sh & 255) * 0.95 + 46)) for sh in (16, 8, 0))
    skin = (bright[0] << 16) | (bright[1] << 8) | bright[2]
    fdeco(f, "box", 0, H / 2, 0, H, L, D, skin, 0.9, local=ROT_Z(math.pi / 2), texture="wood", period=2.1)
    nbat = max(2, int(L / 1.6))
    for sb in (-1, 1):
        if front_open and sb > 0:
            continue
        for i in range(1, nbat):
            a = -L / 2 + L * i / nbat
            fdeco(f, "box", a, H / 2 - 0.05, sb * (D / 2 + 0.018), 0.07, H - 0.3, 0.035, shade(skin, 0.9), 0.9,
                  texture="wood", period=1.3)
    # A rough stone sill under the boards.
    fdeco(f, "box", 0, 0.12, 0, L + 0.08, 0.24, D + 0.08, STONE_DARK, 0.95, texture="cobblestone", period=1.1)
    gable_roof(f, L + 0.2, D + 0.2, H, shade(skin, 0.95), roof, False, overhang=0.35, fascia=False,
               solid_body=True, sag_scale=1.0, gable_tex="wood", gable_at=L)
    for side in (-1, 1):  # corner posts
        for sb in (-1, 1):
            fdeco(f, "box", side * (L / 2 + 0.02), H / 2, sb * (D / 2 + 0.02), 0.16, H, 0.16, 0xC8A27A, 0.85,
                  texture="wood")
    if front_open:
        for side in (-1, 1):  # ledged and braced barn doors, one ajar
            leaf = L * 0.42
            ca = side * L * 0.22
            ang = 0.0 if side < 0 else 0.35
            fdeco(f, "box", ca, H * 0.42, D / 2 + 0.05, H * 0.8, leaf, 0.07, shade(skin, 0.92), 0.85,
                  local=ROT_Z(math.pi / 2), texture="wood", period=2.1)
            for yy in (0.35, 0.75):
                fdeco(f, "box", ca, H * 0.8 * yy + 0.05, D / 2 + 0.1, leaf - 0.1, 0.14, 0.04, shade(skin, 0.8), 0.85,
                      texture="wood", period=1.2)
            fdeco(f, "box", ca, H * 0.8 * 0.55 + 0.05, D / 2 + 0.1, math.hypot(leaf - 0.2, H * 0.32), 0.12, 0.035,
                  shade(skin, 0.8), 0.85, local=ROT_Z(side * math.atan2(H * 0.32, leaf - 0.2)), texture="wood",
                  period=1.2)
            fdeco(f, "box", ca - side * (leaf / 2 - 0.12), H * 0.62, D / 2 + 0.12, 0.05, 0.04, 0.03, IRON, 0.5, 0.6)
        fdeco(f, "box", 0, H * 0.84, D / 2 + 0.06, L * 0.9, 0.12, 0.06, IRON, 0.6, 0.5)  # the door track
    else:
        fdeco(f, "box", 0, 1.55, D / 2 + 0.04, L * 0.6, 1.0, 0.05, 0x2E2A26, 0.8)
        fdeco(f, "box", 0, 2.15, D / 2 + 0.3, L * 0.66, 0.06, 0.62, shade(color, 0.85), 0.85, texture="planks",
              local=ROT_X(0.35))
        fdeco(f, "box", 0, 1.02, D / 2 + 0.18, L * 0.64, 0.08, 0.4, 0x8A6440, 0.85, texture="planks")
        hs = hash1(u, v, 41.0)
        for side in (-1, 1):
            # Ledged side shutters swung open, the counter on
            # its brackets, the top flap held up on iron stays.
            lw, ang = L * 0.28, side * (0.95 + 0.35 * hash1(u, v, side, 42.0))
            ha = side * L * 0.3
            fdeco(f, "box", ha + side * lw / 2 * math.cos(ang), 1.55, D / 2 + 0.06 + lw / 2 * abs(math.sin(ang)),
                  lw, 1.02, 0.045, shade(skin, 0.86), 0.9, local=axis_q((0, 1, 0), -ang), texture="wood",
                  period=1.1)
            fdeco(f, "box", side * L * 0.24, 0.84, D / 2 + 0.17, 0.05, 0.05, 0.38, 0x5A4430, 0.9,
                  local=ROT_X(-0.6), texture="wood")
            fdeco(f, "box", side * L * 0.28, 2.42, D / 2 + 0.33, 0.02, 0.02, 0.62, IRON, 0.6, 0.5,
                  local=ROT_X(0.9))
        # Goods on the counter: a crate of fruit, jars and a stack of papers.
        fdeco(f, "box", -L * 0.17 + 0.1 * hs, 1.17, D / 2 + 0.2, 0.46, 0.22, 0.32, 0x9A7048, 0.9, texture="planks",
              period=0.6)
        fdeco(f, "sphere", -L * 0.17 + 0.1 * hs, 1.27, D / 2 + 0.2, 0.42, 0.12, 0.28,
              (0xD8862A, 0xB83A2A, 0x9AA83A)[int(abs(hs) * 3) % 3], 0.6)
        for kk in (0, 1):
            fdeco(f, "cylinder", L * 0.08 + kk * 0.16, 1.16, D / 2 + 0.16, 0.11, 0.2, 0.11,
                  (0xB8C4A8, 0xC89A5A)[kk], 0.25, opacity=0.85)
        fdeco(f, "box", L * 0.2, 1.1, D / 2 + 0.22, 0.34, 0.08, 0.26, 0xE6E0D0, 0.9, local=axis_q((0, 1, 0), 0.2))
    if sign:
        signs.append({"pos": [r4(c) for c in f.vec(0, H - 0.35, D / 2 + 0.06)], "yaw": r4(f.yaw + math.pi),
                      "size": [r4(min(L * 0.8, 0.2 * len(sign) + 0.4)), 0.38], "text": sign,
                      "paper": 0xF2E6C8, "ink": 0x2A3A2A})
    return f


def woodpile(u, v, y, phi, L, h=2.2):
    """A head-high stack of split logs under a little pent roof."""
    f = Frame(u, v, phi, y)
    fsolid(f, "wood", 0, h / 2, 0, L, h, 1.3)
    # The stack face is painted billet by billet (log_ends texture, with
    # its own normals and parallax depth): one settled block almost to the
    # roof, and on one side a last run a little higher and out of line, so
    # the top is ragged. The only course line sits in the roof's shadow.
    s = [hash1(u, v, k, 5.0) for k in range(12)]
    tall = s[5] > 0
    low = h - 0.06 - (0.05 + 0.08 * abs(s[5 + tall]))
    fdeco(f, "box", 0.02 * s[1], low / 2, 0.015 * s[2], L - 0.03, low, 1.26, 0xF4EEE6, 0.95,
          texture="log_ends", period=1.2, local=ROT_Y(0.006 * s[3]))
    split = L * (0.45 + 0.12 * s[4])
    a0, a1 = (-L / 2 + split + 0.03, L / 2 - 0.05) if tall else (-L / 2 + 0.04, -L / 2 + split)
    fdeco(f, "box", (a0 + a1) / 2, (low + h - 0.06) / 2 - 0.02, 0.03 * s[7 + tall], a1 - a0, h - 0.06 - low + 0.04,
          1.24, 0xF0E8DE, 0.95, texture="log_ends", period=1.2,
          local=q_mul(ROT_Y(0.012 * s[8 - tall]), ROT_Z(0.012 * s[9])))
    # A few billets stand proud of the face, and one has rolled off.
    for k, (fa, fy, side) in enumerate(((0.3, 0.35, 1), (-0.25, 0.7, -1))):
        dia = 0.17 + 0.05 * abs(s[10 - k])
        fdeco(f, "cylinder", fa * L + 0.2 * s[k], fy * h, side * (0.66 + 0.04 * abs(s[k + 2])), dia, 0.3, dia,
              (0xE2C08E, 0xD0AE7C, 0xC4B49C)[k], 0.95, local=ROT_X(math.pi / 2))
    fdeco(f, "cylinder", 0.25 * L * s[11], 0.09, 0.95, 0.17, 0.62, 0.17, 0x6A5440, 0.95,
          local=q_mul(ROT_Y(0.8 * s[6]), ROT_Z(math.pi / 2)), texture="wood", period=0.6)
    fdeco(f, "box", 0, h + 0.12, -0.1, L + 0.4, 0.08, 1.7, ROOF_OLD, 0.85,
          local=q_mul(ROT_Z(0.01 * s[3]), ROT_X(-0.18)), texture="roof_tile")
    for k, a in enumerate((-L / 2 - 0.05, L / 2 + 0.05)):
        fdeco(f, "box", a, h / 2 + 0.1, 0, 0.12, h + 0.2, 1.3, TIMBER, 0.85, texture="wood",
              local=ROT_Z(0.025 * s[k + 4]))
    # Nobody sweeps a woodshed roof: moss has crept over the tiles and grass
    # has seeded in it, thickest towards the damp back edge.
    def on_roof(a, b):
        return h + 0.165 + (b + 0.1) * math.tan(0.18)
    tilt = ROT_X(-0.18)
    ma = 0.25 * L * s[6]
    spots = []
    for k in range(7):
        r = [hash1(u, v, 50 + 3 * k + j, 5.0) for j in range(3)]
        a = min(max(ma + L * (0.15 * r[0] + 0.45 * ((k + 0.5) / 7 - 0.5)), 0.2 - L / 2), L / 2 - 0.2)
        b = 0.2 + 0.25 * r[1]
        w = 0.16 + 0.1 * abs(r[2])
        spots.append((a, b, r[2]))
        fdeco(f, "sphere", a, on_roof(a, b), b, w * 1.6, 0.06, w, (0x587A2C, 0x6A8834, 0x4C6A28)[k % 3], 1.0,
              local=q_mul(tilt, ROT_Y(1.7 * r[2])), texture="soil", period=0.4)
    # Grass has seeded in the moss, a tuft or two in most clumps.
    for k, (a, b, r) in enumerate(spots + spots[::2]):
        a, b = a + 0.06 * math.sin(7 * k + r), b + 0.04 * math.cos(5 * k + r)
        x, y, z = f.vec(a, on_roof(a, b), b)
        kind = ("tall_grass", "grass")[k % 2]
        scenery.append({"name": kind, "pos": [r4(x), r4(y + 0.01), r4(z)],
                        "rot": q_mul(f.rot(tilt), yaw_q(2.3 * k + 3.1 * r)),
                        "scale": [r4((0.8 if kind == "tall_grass" else 1.3) * (1 + 0.2 * r))] * 3})


def barrel_rack(u, v, y, phi, n=3):
    """Wine barrels lying two high on a plank rack: chest-high cover."""
    f = Frame(u, v, phi, y)
    fdeco(f, "box", 0, 0.06, 0, n * 0.85 + 0.2, 0.12, 1.2, 0x6A5034, 0.85, texture="planks")
    for k in range(n):
        barrel(f, (k - (n - 1) / 2) * 0.85, 0.52, 0, lying=True)
    for k in range(n - 1):
        barrel(f, (k - (n - 2) / 2) * 0.85, 1.22, 0, lying=True)


def booth(u, v, phi, canopy):
    """A closed wooden market booth (head-high cover) with a striped awning."""
    f = Frame(u, v, phi, MID)
    fbox(f, "wood", 0, 1.25, 0, 3.0, 2.5, 2.2, 0xB08458, "planks")
    fdeco(f, "box", 0, 2.62, 0.1, 3.3, 0.12, 2.6, ROOF_DARK, 0.85, local=ROT_X(-0.12), texture="roof_tile")
    fdeco(f, "box", 0, 1.45, 1.12, 2.4, 0.9, 0.04, 0x3A3026, 0.8)
    fdeco(f, "box", 0, 2.1, 1.45, 2.8, 0.04, 0.8, canopy, 0.9, local=ROT_X(0.3), texture="metal_shutter",
          period=0.6)
    fdeco(f, "box", 0, 0.95, 1.25, 2.6, 0.08, 0.32, 0x8A6440, 0.85, texture="planks")
    for a, c in ((-0.8, 0xC8402E), (0.0, 0xE2A93C), (0.8, 0x7AA03A)):
        fdeco(f, "sphere", a, 1.06, 1.25, 0.5, 0.16, 0.26, c, 0.7)


# Priority 1: the defenders no longer walk onto the winery terrace from
# their courtyard. A 3 m vineyard wall closes the terrace off at v = 47.6
# with one gate at the head of a vine aisle, so every defender rotation to
# the winery funnels through one 3 m gap the attackers can watch.
# (Pass 3 moved the gate west to the first vine aisle, u = 37.7, so the
# defenders' rotation to the winery is a little shorter than the attackers'.)
TV0, TV1 = 47.25, 47.95
VG = 37.7  # the gate's centre
wall_box(30.05, VG - 1.9, TV0, TV1, HIGH, 3.0)
# Gameplay pass 4: a second gate (VG2) at the head of the vine aisle in
# line with the winery, so the defenders reach the Winery Stairs' head
# and the winery's north door before the attackers climb from the lane.
VG2 = 44.5
wall_box(VG + 1.9, VG2 - 1.9, TV0, TV1, HIGH, 3.0)
wall_box(VG2 + 1.9, HALF, TV0, TV1, HIGH, 3.0)
wall_box(30.05, 30.65, 44.05, TV0, HIGH, 3.0)  # return over the terrace corner
PIER = 0xBDB7AC  # the weathered grey-buff Main sandstone of the wall's dressings
for g_ in (VG, VG2):
    for u0 in (g_ - 2.1, g_ + 1.5):  # gate piers in coursed ashlar, a lintel and a carved board
        pbox("wall", u0, u0 + 0.6, TV0 - 0.15, TV1 + 0.15, HIGH, HIGH + 3.7, DRESSED, PIER)
        decorations[-1]["texture_repeats"] = [r4(1.0 / 2.0), r4(3.7 / 2.0), r4(0.6 / 2.0)]  # 33 cm blocks
        uc, vc = u0 + 0.3, (TV0 + TV1) / 2
        lean = ROT_X(0.006 * hash1(u0, 1.0))
        # A plinth with a chamfered weathering, a damp foot and a moulded cap
        # (fillet, ovolo and abacus) under the ball finial on its neck.
        pdeco("box", uc, vc, HIGH + 0.3, 0.74, 0.6, 1.14, shade(PIER, 0.9), 0.94, texture=DRESSED, period=1.5)
        pdeco("box", uc, vc, HIGH + 0.63, 0.7, 0.08, 1.1, shade(PIER, 0.96), 0.92, texture="paving", period=1.2,
              rot=ROT_Z(0.0))
        pdeco("box", uc, vc, HIGH + 0.2, 0.76, 0.4, 1.16, 0x4A463C, 0.97, opacity=0.35)
        pdeco("box", uc, vc, HIGH + 3.36, 0.66, 0.1, 1.06, shade(PIER, 1.04), 0.92, texture="paving", period=1.2,
              rot=lean)
        pdeco("cylinder", uc, vc, HIGH + 3.49, 0.76, 0.16, 1.16, shade(PIER, 0.98), 0.92, texture="paving",
              period=1.2, rot=lean)
        pdeco("box", uc, vc, HIGH + 3.63, 0.82, 0.12, 1.22, shade(PIER, 1.02), 0.92, texture="paving", period=1.2,
              rot=lean)
        pdeco("cylinder", uc, vc, HIGH + 3.74, 0.26, 0.12, 0.26, shade(PIER, 0.94), 0.92, texture="paving",
              period=0.8)
        pdeco("sphere", uc, vc, HIGH + 3.99, 0.46, 0.44, 0.46, shade(PIER, 1.0), 0.93, texture="sandstone", period=0.9)
        pdeco("box", uc + 0.31, vc, HIGH + 2.2, 0.01, 1.6, 0.4, 0x4E4A40, 0.97, opacity=0.16)  # rain streak
    # The lintel has sagged a little between the piers.
    pbox("wall", g_ - 1.5, g_ + 1.5, TV0 - 0.05, TV1 + 0.05, HIGH + 3.05, HIGH + 3.6, DRESSED, PIER, visible=False)
    for e in (-1, 1):
        pdeco("box", g_ + e * 0.76, (TV0 + TV1) / 2, HIGH + 3.325 - 0.022, 1.52, 0.55, TV1 - TV0 + 0.1,
              shade(PIER, 0.97 + 0.04 * e), 0.93, texture=DRESSED, period=1.6,
              rot=q_mul(ROT_X(e * 0.026), yaw_q(0.012 * e * hash1(g_, 5.0))))
    pdeco("box", g_, (TV0 + TV1) / 2, HIGH + 3.62, 3.1, 0.06, TV1 - TV0 + 0.22, shade(PIER, 0.92), 0.92,
          texture="paving", period=1.2)
signs.append({"pos": [r4(c) for c in (*W(VG, TV1 + 0.1)[:1], HIGH + 3.32, W(VG, TV1 + 0.1)[1])],
              "yaw": r4(-math.pi / 2), "size": [2.4, 0.4], "text": "WEINBERG", "paper": 0xF2E6C8,
              "ink": 0x5A1A2A})
for k, u in enumerate((33.0, 42.5, 47.5, 53.0, 62.5, 68.0, 73.0)):  # ivy over the coping
    for j in range(3):
        x, z = W(u + 0.4 * j, TV0 - 0.05)
        model(("shrub04", "privet", "fern02")[j], (x, HIGH + 2.9 - 1.1 * j, z), 0.7 - 0.12 * j, 70 + k * 3 + j)
# Chest-high wine barrels and a head-high woodpile along the terrace edge,
# so attackers climbing S4 or L1 have something to fight from.
barrel_rack(35.0, 9.0, HIGH, 90, 3)
barrel_rack(46.0, 7.5, HIGH, 0, 3)
# Pass 8: the same wine casks lie by the light-shaft hatch as by the cellar
# mouth on the river lane below, so the two ends read as one cellar loop.
barrel_rack(63.0, 9.0, HIGH, 90, 2)
barrel_rack(59.2, 2.8, LOW, 0, 2)  # took over from the river lane crates at (52, -2)
crate_stack(61.0, 31.0, HIGH, 41)
# Full-height cover in the river lane: a woodshed and a log pile.
shed(61.5, -2.5, 0, 4.0, 3.0, 2.6, 0x8C6A4A, front_open=True)
woodpile(45.0, -17.3, LOW, 0, 6.4)  # pass 6: across the lane's west half, closing its 72 m line south; pass 9: the whole west channel, so B runners take the inn or the east channel

# Priority 2: the defenders' spawn Zwinger is built in gameplay pass 3.
# The promenade is broken into short fights: kiosks, shelters and
# boathouses staggered across its three bands, two of them screening the
# attackers' spawns from the R1 head.
# (Pass 3 moved two kiosks and a shelter east, in front of the moved
# attacker spawns, to close the river lane's lines into them.)
for (u, v, phi, L, D, sign) in ((33.0, -56.5, 0, 5.0, 4.0, "KIOSK"), (44.5, -58.0, 0, 5.0, 4.0, "FAHRKARTEN"),
                                (-44.0, -59.25, 90, 8.5, 4.0, "EIS"), (-17.0, -59.25, 90, 8.5, 4.0, "ZEITUNGEN"),
                                (37.5, -59.25, 90, 8.5, 4.0, "KIOSK"), (-38.0, -66.8, 90, 6.4, 3.0, None),
                                (10.5, -67.6, 90, 6.4, 3.0, None)):  # pass 9: the shelter at (55, -59.5) became a log stack
    shed(u, v, phi, L, D, 3.1, (0x4F7A5A, 0x6A8EA0, 0xB8645A)[int(abs(u)) % 3], ROOF, sign)
# (Pass 4 drew the boat-hire shed up onto the promenade between the R1
# foot and the west attacker spawn, which it now hides from the R1 head.)
woodpile(55.5, -59.5, LOW, 90, 5.0, h=2.4)  # hides the east spawn from the quay edge (74, -40)
for (u, v) in ((-22.0, -72.3), (23.0, -62.6), (58.0, -72.3)):  # pass 9: (-64, -72.3) went; it closed no line
    shed(u, v, 0, 6.0, 5.4, 3.4, 0x7E6448, ROOF_OLD, "BOOTSVERLEIH" if u == 23.0 else None,
         front_open=True)

# Priority 3: S1 is gone (see L2), so the attackers' quick way onto A is a
# ladder; the walking routes are R1 through the fork and R2 via the market.
# Priority 4: the market square gets a covered hall, closed booths and
# wagon walls, so it is a set of 10-15 m fights instead of a field.
MH = Frame(-28.0, -1.0, 0, MID)
for i, a in enumerate((-5.7, 0.0, 5.7)):
    for b in (-3.2, 3.2):
        # Sandstone piers, each settled a degree or so off plumb, on a
        # chamfered base and under an oak bolster that carries the bearers.
        fsolid(MH, "stone", a, 1.75, b, 0.6, 3.5, 0.6)
        lean = q_mul(ROT_Z(0.022 * hash1(a, b, 1.0)), ROT_X(0.018 * hash1(a, b, 2.0)))
        fdeco(MH, "box", a + 0.03 * hash1(a, b, 1.0), 1.75, b, 0.56, 3.2, 0.56, 0xCCE4FF, 0.92, local=lean,
              texture="sandstone", period=1.1)
        fdeco(MH, "box", a, 0.2, b, 0.74, 0.4, 0.74, 0xC8B49A, 0.93, texture="sandstone", period=1.2)
        fdeco(MH, "box", a, 0.42, b, 0.66, 0.08, 0.66, 0xD0BCA0, 0.9, texture="sandstone", period=1.2,
              local=ROT_X(0.02))
        fdeco(MH, "box", a, 0.012, b, 1.1, 0.012, 1.1, 0x2A261E, 0.97, opacity=0.4)  # damp and boots
        fdeco(MH, "box", a, 3.38, b, 1.3, 0.24, 0.5, 0x7E5E40, 0.85, texture="wood", local=ROT_Z(0.01 * hash1(a, b)))
fsolid(MH, "wood", 0, 3.75, 0, 12.2, 0.5, 7.2)
# (Round 10) The timber deck drawn as the carpenter built it, not as one
# ruled slab: a boarded ceiling on ten hewn joists that sag between the
# bearers, under wall plates that sag and wind along the eaves.
fdeco(MH, "box", 0, 3.53, 0, 12.1, 0.06, 7.1, 0xB89A78, 0.88, texture="planks", period=1.6)
for k in range(10):
    u_ = -28.0 - 5.6 + k * 1.245 + 0.06 * hash1(k, 81.0)
    hewn(u_ - 0.1, u_ + 0.1, -1.0 - 3.55, -1.0 + 3.55, 3.26, 3.5, 0x8A6A4A, seed=k, n=2, amp=0.035)
for e in (-1, 1):
    hewn(-28.0 - 6.1, -28.0 + 6.1, -1.0 + e * 3.6 - 0.08, -1.0 + e * 3.6 + 0.08, 3.5, 4.02, TIMBER, seed=e,
         n=4, amp=0.07)
    hewn(-28.0 + e * 6.1 - 0.08, -28.0 + e * 6.1 + 0.08, -1.0 - 3.6, -1.0 + 3.6, 3.5, 4.0, TIMBER, seed=e + 3,
         n=2, amp=0.04)
for b in (-3.2, 3.2):  # the two long bearers sag between the piers
    for a0_, a1_ in ((-6.3, 0.0), (0.0, 6.3)):
        beam(MH, a0_, 3.4, b, a1_, 3.4, b, t=0.34, color=0x6E5036, depth=0.4, n=2)
    for a in (-5.7, 0.0, 5.7):  # knee braces from the piers
        for e in (-1, 1):
            if abs(a + e * 1.0) > 6.2:
                continue
            beam(MH, a + e * 0.32, 2.65, b, a + e * 1.05, 3.27, b, t=0.15, color=0x6E5036, depth=0.2)
pitch = 0.5
# The roof has settled between the gables: each slope and the ridge are
# drawn in three lengths that dip up to 9 cm mid-span (collision unchanged).
_mh_sag = (0.0, -0.075, -0.09, -0.06, 0.0)
_mh_nodes = [(-6.4 + 12.8 * i / 3, sag_dy(-6.4 + 12.8 * i / 3, 12.8, _mh_sag)) for i in range(4)]
for side in (-1, 1):
    run = 3.9 / math.cos(pitch)
    fsolid(MH, "roof", 0, 4.0 + 1.95 * math.tan(pitch), side * 1.95, 12.8, 0.25, run,
           local=ROT_X(side * pitch))  # pass 5: the slabs had folded into a V
    for (a0_, y0_), (a1_, y1_) in zip(_mh_nodes, _mh_nodes[1:]):
        fdeco(MH, "box", (a0_ + a1_) / 2, 4.0 + 1.95 * math.tan(pitch) + (y0_ + y1_) / 2, side * 1.95,
              math.hypot(a1_ - a0_, y1_ - y0_) + 0.04, 0.25, run, ROOF_OLD, 0.8, texture="roof_tile",
              local=q_mul(ROT_Z(math.atan2(y1_ - y0_, a1_ - a0_)), ROT_X(side * pitch)))
for (a0_, y0_), (a1_, y1_) in zip(_mh_nodes, _mh_nodes[1:]):
    fdeco(MH, "box", (a0_ + a1_) / 2, 4.0 + 3.9 * math.tan(pitch) + 0.1 + (y0_ + y1_) / 2, 0,
          math.hypot(a1_ - a0_, y1_ - y0_) + 0.08, 0.18, 0.3, ROOF_DARK, 0.85, texture="roof_tile",
          local=ROT_Z(math.atan2(y1_ - y0_, a1_ - a0_)))
for a in (-3.0, 3.0):  # stone troughs: waist cover under the roof
    # Dressed sandstone walls on a plinth, a rounded lip worn smooth by
    # hands, dark still water inside, and the damp, moss and drip stains
    # of a stone that is always wet.
    fsolid(MH, "stone", a, 0.5, 0, 3.4, 1.0, 1.1)
    stone_ = shade(0xDCD6C6, 1.0 + 0.04 * (a > 0))  # grey shell limestone
    fdeco(MH, "box", a, 0.07, 0, 3.52, 0.14, 1.22, 0xA8A496, 0.93, texture="cobblestone", period=0.9)
    for e in (-1, 1):
        fdeco(MH, "box", a, 0.5, e * 0.47, 3.4, 0.86, 0.16, stone_, 0.9, texture=DRESSED, period=1.2)
        fdeco(MH, "box", a + e * 1.62, 0.5, 0, 0.16, 0.86, 0.78, shade(stone_, 0.96), 0.9, texture=DRESSED,
              period=1.2)
        fdeco(MH, HALF_CYL, a, 0.93, e * 0.47, 0.14, 3.42, 0.2, shade(stone_, 1.08), 0.7,
              local=ROT_Z(math.pi / 2), texture=DRESSED, period=0.9)
        fdeco(MH, HALF_CYL, a + e * 1.62, 0.93, 0, 0.14, 0.78, 0.2, shade(stone_, 1.08), 0.7,
              local=q_mul(yaw_q(math.pi / 2), ROT_Z(math.pi / 2)), texture=DRESSED, period=0.9)
    fdeco(MH, "box", a, 0.4, 0, 3.08, 0.02, 0.78, 0x1E2624, 0.9)  # the trough's floor, under the water
    fdeco(MH, "box", a, 0.8, 0, 3.1, 0.016, 0.8, 0x26403E, 0.06, 0.15, opacity=0.82)  # still water
    fdeco(MH, "box", a, 0.82, 0, 3.1, 0.004, 0.8, 0x8AA8A0, 0.04, 0.3, opacity=0.12)  # sky sheen
    fdeco(MH, "box", a, 0.3, 0, 3.43, 0.44, 1.13, 0x2E3A2A, 0.97, texture="concrete", period=0.9, opacity=0.3)
    for e in (-1, 1):  # moss at the foot on the shaded side, a drip streak under the lip
        fdeco(MH, "box", a - 0.6 * e, 0.22, e * 0.566, 1.6, 0.3, 0.012, 0x4E6A34, 0.97, texture="soil", period=0.6,
              opacity=0.55)
        fdeco(MH, "box", a + 0.9 * e, 0.62, e * 0.568, 0.22, 0.56, 0.01, 0x3A3A30, 0.97, opacity=0.3)
fbox(MH, "stone", -5.7, 0.55, 0, 0.5, 1.1, 5.8, 0xCCC0AC, RUBBLE)  # half wall, west end, in rubble
fdeco(MH, "box", -5.7, 1.12, 0, 0.62, 0.1, 5.92, 0xC8BCA6, 0.9, texture="sandstone", period=1.2,
      local=ROT_X(0.006))  # under a worn sandstone coping
signs.append({"pos": [r4(c) for c in MH.vec(0, 3.75, 3.62)], "yaw": r4(MH.yaw + math.pi), "size": [3.4, 0.4],
              "text": "SCHRANNE", "paper": 0xF2E6C8, "ink": 0x3A2A1A})
# (Gameplay pass 5: the four closed booths are folded into the two rows.)
# (Pass 9: the hay cart off the Schranne went to the pass 9 budget.)
# An advertising column breaks the promenade west of the boat-hire shed.
lx_, lz_ = W(14.5, -61.4)
solid("wood", (lx_, LOW + 1.6, lz_), (1.25, 3.2, 1.25), collision_only=True)
deco("cylinder", (lx_, LOW + 1.5, lz_), (1.3, 3.0, 1.3), 0xE8DCC0, 0.9, texture="concrete")
for k, c in enumerate((0xC8402E, 0x2F5A44, 0xE2A93C)):
    deco("cylinder", (lx_, LOW + 0.9 + 0.75 * k, lz_), (1.33, 0.6, 1.33), c, 0.85, rot=yaw_q(k * 1.3))
deco("cylinder", (lx_, LOW + 3.1, lz_), (1.5, 0.2, 1.5), 0x33463C, 0.6, 0.3)
deco("sphere", (lx_, LOW + 3.3, lz_), (1.3, 0.5, 1.3), 0x33463C, 0.6, 0.3)

# Risky route (a): the winery cellar passage. A 2.8 m vault opens in the
# terrace wall on the river lane, runs 6.5 m in, then 25 steps climb
# inside it to a stairwell in the winery floor (site B). Fast and hidden,
# but one way, dark and a perfect grenade trap.
CV0, CV1 = 10.5, 10.5 + 25 * TREAD
pbox("cobble", CU0, CU1, 4.0, CV0, LOW - 0.5, LOW)
# The roof over the passage and the stepped ceiling over its stair are
# collision only; the vault below draws them (the steps never show).
pbox("stone", CU0, CU1, 4.0, CV0, LOW + 2.6, HIGH, visible=False)
steps(CU0, CU1, CV0, CV1, LOW, "n", 25)
for i in range(25):
    v0, v1 = CV0 + TREAD * i, min(13.8, CV0 + TREAD * (i + 1))
    ceil = max(LOW + 2.6, LOW + RISE * (i + 1) + 2.45)
    if v0 < 13.8 and ceil < HIGH:
        pbox("stone", CU0, CU1, v0, v1, ceil, HIGH, visible=False)
pbox("stone", CU0, CU1, 13.8, 14.0, 3.9, HIGH, visible=False)
pbox("cobble", CU0, CU1, CV1, HALF + 6, LOW - 0.5, HIGH)
# Cut the stairwell out of the winery floor and rail its open side.
floor = [s_ for s_ in solids if s_["name"] == "wood" and s_["size"][0] == 15.95 and s_["size"][2] == 13.95]
assert len(floor) == 1
solids.remove(floor[0])
pbox("wood", 42.025, CU0, 14.025, 27.975, HIGH - 0.2, HIGH + 0.03)
pbox("wood", CU0, 57.975, CV1, 27.975, HIGH - 0.2, HIGH + 0.03)
pbox("rail", CU0 - 0.16, CU0, 14.2, CV1, HIGH, HIGH + 1.0, visible=False)
pdeco("box", CU0 - 0.08, (14.2 + CV1) / 2, HIGH + 0.98, 0.12, 0.08, CV1 - 14.2, 0x6A4426, 0.85, texture="wood")
for v in (14.4, 15.8, 17.2, CV1 - 0.1):
    pdeco("box", CU0 - 0.08, v, HIGH + 0.5, 0.09, 1.0, 0.09, 0x6A4426, 0.85, texture="wood")
# A knee rail between the posts, a newel cap at the stair head, and an oak
# handrail on iron brackets down the east lining, following the flight.
pdeco("box", CU0 - 0.08, (14.2 + CV1) / 2, HIGH + 0.48, 0.06, 0.07, CV1 - 14.3, 0x5E3C22, 0.85, texture="wood",
      rot=ROT_X(0.004))
pdeco("box", CU0 - 0.08, CV1 - 0.1, HIGH + 1.05, 0.15, 0.06, 0.15, 0x5A3A20, 0.85, texture="wood")
_hr = Frame(0, 0, 0, 0)
_hv = (CV0 + 0.6, (CV0 + CV1) / 2 + 0.4, CV1 - 0.05)


def _hy(v):
    return LOW + RISE * (v - CV0) / TREAD + 0.92


for (v0, v1), sag in zip(zip(_hv, _hv[1:]), (0.015, -0.01)):
    strut(_hr, (CU1 - 0.1, _hy(v0) + (0 if v0 == _hv[0] else sag), -v0), (CU1 - 0.1, _hy(v1) + sag, -v1), 0.06, 0.05,
          0x6A4426, 0.8)
for v in (CV0 + 1.0, (CV0 + CV1) / 2, CV1 - 0.6):
    pdeco("box", CU1 - 0.06, v, _hy(v) - 0.05, 0.1, 0.03, 0.03, IRON, 0.5, 0.6)
# The vault: a sooty brick barrel vault springing from rubble side walls,
# one continuous raking vault over the stair, dressed sandstone jambs,
# voussoirs and transverse ribs, a floor of worn flags and treads with
# polished nosings. An iron grille hangs folded back inside the mouth, and
# a candle lantern on an iron arm throws a warm pool half way in; beyond
# it the passage falls dark.
CUM = (CU0 + CU1) / 2
for k, u in enumerate((CU0 - 0.25, CU1 + 0.25)):
    for i in range(4):
        w_ = 0.5 if (i + k) % 2 else 0.62
        pdeco("box", u + (w_ - 0.5) / 2 * (1 if k else -1), 3.9, LOW + 0.34 + 0.66 * i, w_, 0.64, 0.34,
              (0xF0E6D6, 0xE6DCCB, 0xF4ECDD, 0xE2D8C6)[(i + k) % 4], 0.92, texture="paving", period=2.4)
for i in range(7):  # a flat arch of voussoirs over the mouth, the keystone proud
    t = (i - 3) / 3
    pdeco("box", CUM + t * (CU1 - CU0 + 0.9) / 2, 3.9 - (0.04 if i == 3 else 0.0), LOW + 2.86 + (0.05 if i == 3 else 0.0),
          (CU1 - CU0 + 1.0) / 7 - 0.03, 0.56 + (0.1 if i == 3 else 0.0), 0.34 + (0.08 if i == 3 else 0.0),
          (0xEEE4D2, 0xE4DAC8)[i % 2], 0.92, texture="paving", period=2.4, rot=ROT_X(-0.12 * t))
# The grille: hung on two pintles in the east jamb and swung right back
# into the mouth, lying a hand off the east lining.
for h in (0.35, 2.05):
    pdeco("box", CU1 - 0.07, 4.08, LOW + h, 0.12, 0.05, 0.08, IRON, 0.5, 0.6)
gr = Frame(CU1 - 0.09, 4.1, 96, LOW)
for k in range(6):
    fdeco(gr, "box", 0.06 + 0.25 * k, 1.17, 0, 0.035, 2.3, 0.035, IRON, 0.5, 0.6)
for h in (0.15, 1.2, 2.25):
    fdeco(gr, "box", 0.68, h, 0, 1.36, 0.06, 0.03, IRON, 0.5, 0.6)
# Rubble linings, darker and damp towards the floor, carried on up the
# stair to the winery floor.
for u in (CU0 + 0.02, CU1 - 0.02):
    # The east lining stays open at the side niche.
    for (v0, v1) in (((4.0, 13.8),) if u < CUM else ((4.0, DV0), (DV1, NI0), (NI1, 13.8))):
        pdeco("box", u, (v0 + v1) / 2, LOW + 1.4, 0.04, 2.8, v1 - v0, 0x7A7468, 0.97, texture=RUBBLE, period=3.1)
        pdeco("box", u + (0.012 if u < CUM else -0.012), (v0 + v1) / 2, LOW + 0.3, 0.02, 0.6, v1 - v0, 0x3E3a34,
              0.98, texture=RUBBLE, period=2.6, opacity=0.75)
    pdeco("box", u, (CV0 + CV1) / 2, (LOW + 2.8 + HIGH) / 2, 0.04, HIGH - LOW - 2.8, CV1 - CV0, 0x7A7468, 0.97,
          texture=RUBBLE, period=3.1)
# Moulded springer ledges where the vaults rise off the walls, so no
# vault simply runs into a wall face.
for u_, spans_ in ((CU0 + 0.06, ((4.0, CV0),)), (CU1 - 0.06, ((4.0, DV0 - 0.13), (DV1 + 0.13, NI0), (NI1, CV0)))):
    for v0_, v1_ in spans_:
        pdeco("box", u_, (v0_ + v1_) / 2, LOW + 1.88, 0.12, 0.11, v1_ - v0_, 0x857D70, 0.93, texture="sandstone",
              period=1.2)
for u0_, u1_, v_ in ((GU0, GU1, GV0 + 0.07), (GU0, GT, XV0 - 0.07), (GU0, GT, XV1 + 0.07), (GU0, GU1, GV1 - 0.07)):
    pdeco("box", (u0_ + u1_) / 2, v_, LOW + 2.2, u1_ - u0_, 0.1, 0.12, 0x857D70, 0.93, texture="sandstone",
          period=1.2)
# The gallery door: a ledged oak door hung in the south opening of the pier.
dx_, dz_ = W(CU1 + 0.3, DV1)
doors.append({"hinge": [r4(dx_), LOW, r4(dz_)], "yaw": 0.0, "size": [r4(DV1 - DV0 - 0.04), 2.36, 0.08],
              "swing": -1.55, "color": 0x8A6A4A, "style": "boarded"})
# Its frame: dressed sandstone jambs and a cambered lintel on the passage
# face of the pier, with a worn oak threshold.
for e, vj in ((-1, DV0 - 0.11), (1, DV1 + 0.11)):
    pdeco("box", CU1 - 0.04, vj, LOW + 1.22, 0.1, 2.44, 0.22, shade(0xCFC4B0, 0.95 + 0.05 * e), 0.93,
          texture="sandstone", period=1.6)
pdeco("box", CU1 - 0.05, (DV0 + DV1) / 2, LOW + 2.53, 0.12, 0.26, DV1 - DV0 + 0.5, 0xC8BCA6, 0.93,
      texture="sandstone", period=1.6, rot=ROT_X(0.012))
pdeco("box", CU1 + 0.3, (DV0 + DV1) / 2, LOW + 0.02, 0.62, 0.04, DV1 - DV0, 0x6A4E36, 0.8, texture="wood",
      period=0.9)
# The gallery: coursed sandstone walls, brown with damp at the foot and
# patched with old limewash, under shallow brick vaults; a floor of worn
# flags; and the light shaft, a limewashed well that daylight fills from
# above, pooling on the floor under a coarse iron grille (visual only: the
# lining stands 2 cm off the collision faces).
GALLERY_WALLS = (  # (u0, u1, v0, v1, the side the room is on)
    (GU0, GU1, GV0 + 0.02, GV0 + 0.02, 1), (GU0, GU1, GV1 - 0.02, GV1 - 0.02, -1),
    (GU0, GT, XV0 - 0.02, XV0 - 0.02, -1), (GU0, GT, XV1 + 0.02, XV1 + 0.02, 1),
    (GU1 - 0.02, GU1 - 0.02, GV0, GV1, -1), (GT + 0.02, GT + 0.02, XV0, XV1, 1),
    (GU0 + 0.02, GU0 + 0.02, GV0, DV0, 1), (GU0 + 0.02, GU0 + 0.02, DV1, XV0, 1),
    (GU0 + 0.02, GU0 + 0.02, XV1, NI0, 1), (GU0 + 0.02, GU0 + 0.02, NI1, GV1, 1))
for k, (u0_, u1_, v0_, v1_, side) in enumerate(GALLERY_WALLS):
    along_u = v0_ == v1_
    n_ = (u1_ - u0_) if along_u else (v1_ - v0_)
    if n_ <= 0.05:
        continue  # the niche opens straight off the cross wall's end
    cu, cv = (u0_ + u1_) / 2, (v0_ + v1_) / 2
    def gw(off, y, h, col, tex, per, **ex):
        if along_u:
            pdeco("box", cu, cv + side * off, y, n_, h, 0.02, col, 0.95, texture=tex, period=per, **ex)
        else:
            pdeco("box", cu + side * off, cv, y, 0.02, h, n_, col, 0.95, texture=tex, period=per, **ex)
    gw(0.0, LOW + 1.3, 2.6, shade(0xA49A88, 0.92 + 0.1 * abs(hash1(k, 91.0))), "sandstone", 1.9)
    gw(0.012, LOW + 0.32, 0.64 + 0.2 * abs(hash1(k, 92.0)), 0x3E382E, None, None, opacity=0.6)
    if n_ > 2.0:
        gw(0.014, LOW + 1.5 + 0.2 * hash1(k, 93.0), 1.1, 0xE8E2D2, "limewash", 2.2, opacity=0.45)
for (v0_, v1_) in ((GV0, XV0), (XV1, GV1)):  # two shallow brick vaults
    w_, vc_ = v1_ - v0_, (v0_ + v1_) / 2
    rise = 0.36
    R = (w_ * w_ / 4 + rise * rise) / (2 * rise)
    half_ = math.asin(w_ / 2 / R)
    yc_ = LOW + 2.58 - R
    spans = ((GU0, SHU0), (SHU1, GU1)) if v0_ < SHV0 else ((GU0, GU1),)  # open under the shaft
    for i, (ua_, ub_) in ((i, sp) for i in range(5) for sp in spans):
        t = -half_ + (i + 0.5) * 2 * half_ / 5
        pdeco("box", (ua_ + ub_) / 2, vc_ + R * math.sin(t), yc_ + R * math.cos(t) - 0.05, ub_ - ua_,
              0.1, 2 * R * math.sin(half_ / 5) + 0.05, (0x7E6A60, 0x86726A, 0x7A665C, 0x82706A, 0x7E6A60)[(i + int(v0_)) % 5], 0.97, texture="red_brick",
              period=1.4, rot=axis_q((0, 0, 1), t))
        # (Round 10) Lamp soot blackening the crown, and white saltpetre
        # bloom creeping up the springing courses, so no length of vault
        # repeats the brick alone.
        if i == 2:
            pdeco("box", (ua_ + ub_) / 2 + 0.4 * hash1(v0_, ua_), vc_ + R * math.sin(t),
                  yc_ + R * math.cos(t) - 0.106, (ub_ - ua_) * 0.7, 0.01, 0.9, 0x14100C, 0.97, opacity=0.55,
                  rot=axis_q((0, 0, 1), t))
        elif i in (0, 4):
            pdeco("box", (ua_ + ub_) / 2 - 0.5 * hash1(v0_, ua_, i), vc_ + (R - 0.006) * math.sin(t),
                  yc_ + (R - 0.006) * math.cos(t) - 0.114, (ub_ - ua_) * 0.45, 0.01, 0.5, 0xE8E4DA, 0.97,
                  texture="limewash", period=1.1, opacity=0.35, rot=axis_q((0, 0, 1), t))
pdeco("box", (GT + GU1) / 2, (XV0 + XV1) / 2, LOW + 2.55, GU1 - GT, 0.08, XV1 - XV0 + 0.1, 0x7A665C, 0.97,
      texture="red_brick", period=1.4)
for (u0_, u1_, v0_, v1_) in ((GU0, GU1, GV0, XV0), (GU0, GU1, XV1, GV1), (GT, GU1, XV0, XV1)):
    pdeco("box", (u0_ + u1_) / 2, (v0_ + v1_) / 2, LOW + 0.008, u1_ - u0_, 0.016, v1_ - v0_, 0x7E766A, 0.9,
          texture="paving", period=1.5)
# The shaft: a rubble-lined well, its lower courses old brick, black with
# soot and damp where the cellar breathes up it, green with moss towards
# the light, only faintly brighter where the sky reaches down.
for k, (u0_, u1_, v0_, v1_, side) in enumerate(((SHU0, SHU1, SHV0 + 0.02, SHV0 + 0.02, 1),
                                                 (SHU0, SHU1, SHV1 - 0.02, SHV1 - 0.02, -1),
                                                 (SHU0 + 0.02, SHU0 + 0.02, SHV0, SHV1, 1),
                                                 (SHU1 - 0.02, SHU1 - 0.02, SHV0, SHV1, -1))):
    along_u = v0_ == v1_
    cu, cv, n_ = (u0_ + u1_) / 2, (v0_ + v1_) / 2, (u1_ - u0_) if along_u else (v1_ - v0_)

    def sh(off, y0_, y1_, col, tex, per, **ex):
        du, dv = (0.0, side * off) if along_u else (side * off, 0.0)
        pdeco("box", cu + du, cv + dv, (y0_ + y1_) / 2, n_ if along_u else 0.02, y1_ - y0_,
              0.02 if along_u else n_, col, 0.95, texture=tex, period=per, **ex)

    # Rubble all the way, darkening course by course with depth: no flat
    # self-lit panel, the sky alone lights the well from its mouth.
    sh(0.0, LOW + 2.45, 1.0, 0x5A4A42, "red_brick", 1.2)
    sh(0.0, 1.0, 3.0, 0x6A6458, RUBBLE, 1.1)
    sh(0.0, 3.0, HIGH + 0.86, 0x9A9282, RUBBLE, 1.1)
    sh(0.006, LOW + 2.45, 2.2 + 0.4 * hash1(k, 3.0), 0x1E1A16, None, None, opacity=0.5)  # soot and damp
    sh(0.008, HIGH - 0.6 + 0.2 * hash1(k, 4.0), HIGH + 0.8, 0x4A6A30, "soil", 0.5, opacity=0.5)  # moss
    sh(0.01, 0.8, HIGH, 0x2E2A24, None, None, opacity=0.22)  # rain streaks
    # (Round 10) Skylight on the upper courses: the sky lights the top of
    # the well, so from the gallery the shaft brightens towards a daylit mouth
    # rather than ending in black.
    sh(0.012, HIGH - 2.2, HIGH + 0.84, 0xE8F0FA, None, None, opacity=0.3, emissive=[0.55, 0.6, 0.68])
shu, shv = (SHU0 + SHU1) / 2, (SHV0 + SHV1) / 2
for e in (-1, 1):  # an iron frame round the shaft's mouth; the hatch ladder climbs through it
    pdeco("box", shu + e * (SHU1 - SHU0) / 2, shv, LOW + 2.57, 0.06, 0.06, SHV1 - SHV0 + 0.12, IRON, 0.6, 0.5)
    pdeco("box", shu, shv + e * (SHV1 - SHV0) / 2, LOW + 2.57, SHU1 - SHU0 + 0.12, 0.06, 0.06, IRON, 0.6, 0.5)
# Daylight falling through: a pale pool on the flags.
pdeco("box", shu - 0.15, shv + 0.1, LOW + 0.02, SHU1 - SHU0 + 0.2, 0.006, SHV1 - SHV0 + 0.1, 0xFFF6E6, 0.9,
      opacity=0.45, emissive=[3.0, 2.8, 2.3])
# A floor of big, worn limestone flags, dark with damp and boots.
pdeco("box", CUM, (4.0 + CV0) / 2 + 0.05, LOW + 0.006, CU1 - CU0 - 0.02, 0.012, CV0 - 4.0 + 0.1, 0x8A8274, 0.9,
      texture="paving", period=1.5)
pdeco("box", CU1 + 0.7, (NI0 + NI1) / 2, LOW + 0.006, 1.38, 0.012, NI1 - NI0, 0x6E675C, 0.9, texture="paving",
      period=1.5)
# Polished nosings on the treads: pale where the boots have worn them.
for i in range(25):
    pdeco("box", CUM, CV0 + TREAD * i + 0.05, LOW + RISE * (i + 1) - 0.035, CU1 - CU0 - 0.03, 0.08, 0.12,
          shade(0xA8A090, 0.92 + 0.12 * abs(hash1(i, 43.0))), 0.7, texture="paving", period=1.1)
# The barrel vault, five rings of brick on a 1.78 m radius from springers
# at 1.9 m, carried on as one raking vault up the stair, with dressed
# transverse ribs at the mouth, at the foot of the stair and at its head.
VR, VC = 1.78, LOW + 0.8
half = math.asin(1.4 / VR)
SLOPE = math.atan2(RISE, TREAD)
q_rake = axis_q((0, 0, 1), -SLOPE)  # the vault's axis climbs north (world -x)
up = q_rot(q_rake, (0.0, 1.0, 0.0))
along = q_rot(q_rake, (1.0, 0.0, 0.0))
L_rake = (13.85 - CV0 + 0.25) / math.cos(SLOPE)
crown0 = LOW + RISE + 2.45 + 0.04  # over the first tread's front edge
for i in range(5):
    t = -half + (i + 0.5) * 2 * half / 5
    u_, y_ = CUM + VR * math.sin(t), VC + VR * math.cos(t)
    w_ = 2 * VR * math.sin(half / 5) + 0.04
    roll = axis_q((1, 0, 0), -t)
    pdeco("box", u_, 7.2, y_ + 0.07, w_, 0.14, 6.45, BRICK_VAULT[i], 0.97, texture="red_brick", period=1.4,
          rot=roll)
    for v_ in (4.25, 10.38):
        pdeco("box", u_, v_, y_ + 0.04, w_ - 0.02, 0.2, 0.3 if v_ < 5 else 0.42, 0xA8A092, 0.93,
              texture="paving", period=2.0, rot=roll)
    # The raking length: the same ring, its axis climbing with the stair.
    off = VR * (math.cos(t) - 1.0)
    mx, mz = W(u_, CV0 - 0.25 + (13.85 - CV0 + 0.25) / 2)
    cy = crown0 + (13.85 - CV0 - 0.25) / 2 * math.tan(SLOPE) + off * up[1]
    deco("box", (mx + off * up[0], cy, mz), (L_rake, 0.14, w_), BRICK_VAULT[(i + 2) % 5], 0.97,
         rot=q_mul(q_rake, roll), texture="red_brick", period=1.4)
    if i in (1, 2, 3):  # soot from the stair lamps up the raking crown, heaviest at its head
        deco("box", (mx + (off - 0.085) * up[0], cy - 0.085 * up[1], mz), (L_rake * 0.55, 0.01, w_ * 0.9),
             0x14100C, 0.97, rot=q_mul(q_rake, roll), opacity=0.4 + 0.12 * (i == 2))
# The head of the raking vault: a dressed lintel course under the winery
# floor, where the stair comes up into the light.
# It runs back to the winery wall's inner face, so the render of the wall
# foot under the floor never shows as a pale band at the stairwell's end,
# and darkens towards the foot where the stair's light gives out.
pdeco("box", CUM, 14.005, (2.7 + HIGH) / 2, CU1 - CU0 - 0.004, HIGH - 2.7 - 0.01, 0.42, 0x7A7366, 0.95, texture=RUBBLE)
pdeco("box", CUM, 14.219, 2.7 + 0.45, CU1 - CU0 - 0.01, 0.9, 0.006, 0x1E1A16, 0.97, opacity=0.5)
pdeco("box", CUM, 13.78, 2.78, CU1 - CU0, 0.18, 0.06, 0x9E9484, 0.92, texture="sandstone", period=1.2)
# Soot over the lantern, and damp bleeding down from the vault.
pdeco("sphere", CU0 + 0.25, 9.0, LOW + 2.25, 0.12, 0.9, 1.1, 0x1A1612, 0.95, opacity=0.55)
# The lantern: an iron arm from the west wall, a hooded cage of four posts,
# warm horn panes and a candle flame inside.
la_u, la_v, la_y = CU0 + 0.42, 9.0, LOW + 1.95
pdeco("box", CU0 + 0.2, la_v, la_y + 0.42, 0.42, 0.04, 0.04, IRON, 0.5, 0.6)
pdeco("box", CU0 + 0.05, la_v, la_y + 0.3, 0.06, 0.32, 0.12, IRON, 0.5, 0.6)
pdeco("box", la_u, la_v, la_y + 0.34, 0.015, 0.12, 0.015, IRON, 0.5, 0.6)
pdeco("cone", la_u, la_v, la_y + 0.23, 0.26, 0.12, 0.26, IRON, 0.5, 0.6)
pdeco("box", la_u, la_v, la_y - 0.14, 0.2, 0.03, 0.2, IRON, 0.5, 0.6)
for du in (-0.085, 0.085):
    for dv in (-0.085, 0.085):
        pdeco("box", la_u + du, la_v + dv, la_y + 0.03, 0.018, 0.34, 0.018, IRON, 0.5, 0.6)
pdeco("box", la_u, la_v, la_y + 0.03, 0.16, 0.3, 0.16, 0xF2C887, 0.35, opacity=0.45, emissive=[0.5, 0.3, 0.1])
pdeco("cylinder", la_u, la_v, la_y - 0.07, 0.05, 0.12, 0.05, 0xF4EEDC, 0.7)
pdeco("sphere", la_u, la_v, la_y + 0.02, 0.035, 0.07, 0.035, 0xFFD27A, 0.3, emissive=[6.0, 3.4, 0.9])
# Daylight down the shaft fills the gallery (the promenade's third lamp light).
gx_, gz_ = W((SHU0 + SHU1) / 2, (SHV0 + SHV1) / 2)
lights.append({"pos": [r4(gx_), LOW + 2.2, r4(gz_)], "color": [1.0, 0.95, 0.86], "intensity": 110000.0,
               "range": 9.0, "radius": 0.6})
lx_, lz_ = W(la_u, la_v)
lights.append({"pos": [r4(lx_), r4(la_y + 0.05), r4(lz_)], "color": [1.0, 0.6, 0.28], "intensity": 85000.0,
               "range": 9.0, "radius": 0.05})
signs.append({"pos": [r4(c) for c in (*W((CU0 + CU1) / 2, 3.6)[:1], LOW + 2.85, W((CU0 + CU1) / 2, 3.6)[1])],
              "yaw": r4(math.pi / 2), "size": [1.6, 0.36], "text": "KELLER", "paper": 0xF2E6C8, "ink": 0x5A1A2A})

# Risky routes (b) and (c): the Wehrgang. A timber gallery hangs across
# the gate tower's south face at courtyard height, over the R4 arch. A
# plank bridge joins it to the clocktower lookout's north door, and a
# 4.5 m ladder climbs to its east end from the fork. It commands the
# fork, the R4 ramp and the clocktower, behind a chest-high breastwork,
# and it is in plain view of the R1 head and every window in the fork.
GW0, GW1, GB0, GB1 = -10.8, 8.9, 27.9, 29.5
OAK = 0x7A5A3C
# Sun-silvered oak on the weathered board texture: the gallery reads as
# timber in the fork's shade, not as a black slab. The collision slabs keep
# a dark skin that only shows as the shadowed gaps between the boards.
WB = 0xFFE8C4
GAP = 0x4A3A2C
pbox("board", GW0, GW1, GB0, GB1, HIGH - 0.22, HIGH, "wood", 0xE2C8A2)
for (a0, a1) in ((GW0, -10.6), (-9.4, -8.6), (-7.4, 6.9), (8.1, GW1)):
    pbox("wood", a0, a1, GB0, GB0 + 0.16, HIGH, HIGH + 1.1, "planks", GAP)
    # Four courses of hand-sawn boards on each face, each length nailed
    # to the studs on its own and a little out of level, 3 cm gaps between.
    span = a1 - a0
    nb = max(1, round(span / 3.3))
    for fv in (GB0 - 0.017, GB0 + 0.177):
        for r in range(4):
            for i in range(nb):
                c0, c1 = a0 + span * i / nb, a0 + span * (i + 1) / nb
                h = hash1(a0, r, i, fv)
                x, z = W((c0 + c1) / 2, fv)
                # The whole gallery has settled 6 cm towards its middle.
                # (Round 10: 11 cm, and each board tips on its own nails.)
                sg_ = -0.11 * math.sin(math.pi * ((c0 + c1) / 2 - GW0) / (GW1 - GW0))
                deco("box", (x, HIGH + 0.19 + r * 0.25 + 0.04 * h + sg_, z), (0.03, 0.215, c1 - c0 - 0.025),
                     shade(WB, 0.86 + 0.14 * hash1(r, i, fv)), 0.9, rot=ROT_X(0.028 * hash1(i, r, a0)),
                     texture="wood", period=1.4)
for a0 in (GW0, GW1 - 0.16):
    pbox("wood", a0, a0 + 0.16, GB0, GB1, HIGH, HIGH + 1.1, "planks", GAP)
    for r in range(4):
        x, z = W(a0 + 0.08 + (0.097 if a0 > 0 else -0.097), (GB0 + GB1) / 2)
        deco("box", (x, HIGH + 0.19 + r * 0.25, z), (GB1 - GB0 - 0.02, 0.215, 0.03), shade(WB, 0.9), 0.9,
             texture="wood", period=1.4)
for (a0, a1) in ((GW0, -6.0), (7.0, GW1)):  # the back rail past the tower's corners (pass 8: open by the east one)
    pbox("wood", a0, a1, GB1 - 0.16, GB1, HIGH, HIGH + 1.1, "wood", 0xC8AA82)
# The cap rail sags between the posts, in lengths scarfed over each stud.
for k in range(5):
    c0, c1 = GW0 + (GW1 - GW0) * k / 5, GW0 + (GW1 - GW0) * (k + 1) / 5
    y0_, y1_ = (HIGH + 1.15 - 0.13 * math.sin(math.pi * ((c - GW0) / (GW1 - GW0))) - 0.04 * hash1(c) for c in (c0, c1))
    x, z = W((c0 + c1) / 2, GB0 + 0.08)
    deco("box", (x, (y0_ + y1_) / 2, z), (0.3, 0.09, c1 - c0 + 0.04), 0xC6A47A, 0.85,
         rot=ROT_X(math.atan2(y0_ - y1_, c1 - c0)), texture="wood", period=1.2)
# The fascia board in three lengths, each sagging with the gallery and
# nailed up a little out of level.
for k in range(3):
    c0, c1 = GW0 + (GW1 - GW0) * k / 3, GW0 + (GW1 - GW0) * (k + 1) / 3
    y0_, y1_ = (HIGH - 0.14 - 0.11 * math.sin(math.pi * (c - GW0) / (GW1 - GW0)) + 0.02 * hash1(c, k, 7.0)
                for c in (c0, c1))
    x, z = W((c0 + c1) / 2, GB0 - 0.03 - 0.006 * k)
    deco("box", (x, (y0_ + y1_) / 2, z), (0.05, 0.28 + 0.02 * k, c1 - c0 + 0.03), shade(0xC49A6A, 0.94 + 0.05 * k),
         0.85, rot=ROT_X(math.atan2(y0_ - y1_, c1 - c0)), texture="wood", period=1.05)
for k in range(int((GW1 - GW0) / 1.6) + 1):  # studs on the breastwork, a little out of true
    u = GW0 + 0.1 + k * 1.6
    if -10.6 < u < -7.4 or 6.9 < u < 8.1:
        continue
    x, z = W(u, GB0 - 0.045)
    deco("box", (x, HIGH + 0.55, z), (0.07, 1.12, 0.13), 0x9C7A56, 0.85,
         rot=q_mul(yaw_q(math.pi / 2), ROT_Z(0.04 * math.sin(k * 2.3))), texture="wood")
    if k % 2 == 0 and u < 6.0:
        # A raking brace from the stud's foot to the cap, every other bay.
        x, z = W(u + 0.7, GB0 - 0.06)
        deco("box", (x, HIGH + 0.55, z), (0.04, 0.1, 1.75), 0x9C7A56, 0.85, rot=ROT_X(0.62), texture="wood")
for u in (-10.65, -6.3, 4.0, 8.75):  # posts where the ground is not the ramp
    pbox("wood", u - 0.11, u + 0.11, GB0 + 0.05, GB0 + 0.27, MID, HIGH - 0.22, "wood", visible=False)
    hewn(u - 0.11, u + 0.11, GB0 + 0.05, GB0 + 0.27, MID, HIGH - 0.22, 0xC09468, seed=u, n=3, amp=0.05, lean=0.03)
for u in (-5.0, -3.0, 3.0, 5.0):  # brackets into the tower
    x, z = W(u, GB1 - 0.75)
    deco("box", (x, HIGH - 0.95, z), (1.6, 0.16, 0.16), TIMBER, 0.85, rot=q_mul(yaw_q(-math.pi / 2), ROT_Z(0.75)),
         texture="wood")
pbox("board", -10.6, -9.4, 25.7, GB0, HIGH - 0.15, HIGH, "wood", 0xD8BC94)
for u in (-10.55, -9.45):  # hemp hand lines on the bridge, slack between the posts
    for k in range(3):
        va, vb = 25.7 + (GB0 - 25.7) * k / 3, 25.7 + (GB0 - 25.7) * (k + 1) / 3
        ya, yb = (HIGH + 0.98 - 0.16 * math.sin(math.pi * (vv - 25.7) / (GB0 - 25.7)) for vv in (va, vb))
        x, z = W(u, (va + vb) / 2)
        deco("cylinder", (x, (ya + yb) / 2, z), (0.035, math.hypot(vb - va, yb - ya) + 0.02, 0.035), 0x7E6A4C,
             0.95, rot=axis_q((0, 0, 1), math.atan2(vb - va, yb - ya)), texture="wood", period=0.3)
wall_ladder(7.5, GB0 - 0.06, MID, HIGH - MID, (0, -1))

# Risky route (d) is L2 above. The well-house east bypass: a tall tool
# shed in the road before the yellow house closes the diagonal from the
# R1 head through the fork up to the gate arch.
shed(4.0, 9.0, 90, 3.6, 2.1, 3.4, 0x8C6A4A, front_open=True)

# ---- Gameplay pass 3: spawns, timings and counterplay ----
# Walking times on the collision (tmp/waldau/walker.py) set the spawns.
# The defenders spawn west of centre, by the rose house, and the attackers
# on the east promenade, so each team is about as far from the town hall
# (A) as from the winery (B), the defenders arrive a few seconds first at
# both and the two teams reach the fork together. (Pass 9: both teams sit
# deeper, the defenders at the Zwinger's west and east ends and the attackers
# 3.5 m further back on the promenade, so the defenders lead by ~1.25x at
# each site and the fork stays even.)
DEF_SPAWNS = [(-30.0, 51.0, 1.0, 0.0), (-11.0, 49.3, -1.0, 0.0)]  # (u, v, facing du, dv)
ATT_SPAWNS = [(32.0, -70.5, -0.1, 1.0), (48.0, -70.5, 0.05, 1.0)]

# The spawn Zwinger: a walled yard against the rose house. Its south wall
# hides both spawns from the gate arch and the S5 head; the defenders
# leave west through a timber gate towards S5 (the A route), north round
# the well towards R4, or (pass 9) east through a screened gap at the east
# wall's south end towards the winery.
wall_box(-31.6, -10.0, 47.0, 47.6, HIGH, 2.6)
wall_box(-31.6, -31.0, 47.6, 51.0, HIGH, 2.6)
wall_box(-10.6, -10.0, 49.8, 55.5, HIGH, 2.6)  # pass 9: a gap at its south end, the B way out
woodpile(-8.2, 49.0, HIGH, 90, 2.6)  # its screen: the yard does not see out through the gap
zg = Frame(-31.3, 53.0, 0, HIGH)
for b in (-1.95, 1.95):
    beam(zg, 0, 0.0, b, 0, 3.05, b, 0.22, 0x6A4A30, 0.24, plane="a")
beam(zg, 0, 3.05, -2.25, 0, 2.98, 2.25, 0.24, 0x6A4A30, 0.26)
for side in (-1, 1):  # knee braces
    beam(zg, 0, 2.35, side * 1.95, 0, 2.98, side * 1.3, 0.12, 0x6A4A30, 0.16)
# A little saddle of old tiles over the lintel, so the gate reads as a
# gateway from outside the wall rather than a loose timber.
for side in (-1, 1):
    fdeco(zg, "box", side * 0.3, 3.32, 0, 0.72, 0.07, 5.0, ROOF_OLD, 0.85, local=q_mul(ROT_Z(-side * 0.55), ROT_X(0.012)),
          texture="roof_tile")
# Hard cover where R4 tops out under the gate arch, so the arch does not
# look straight up the courtyard.
woodpile(0.0, 46.6, HIGH, 0, 3.6)


STRAWS = (0xFFEDB8, 0xF8E6B0, 0xF0E4C0, 0xFFF2C8)  # fresh, sunned, greyed and pale straw (over the cracked render)


def hay_rick(u, v, phi, L=3.2, D=2.0, h=2.4):
    """A head-high Franconian straw rick (a Feim): a loaf of pressed straw
    with rounded ends that bellies out at the shoulders under a weathered
    thatched cap, a ridge roll along the top and a fieldstone hung on
    a rope to weight it. Soft-looking, but solid cover.

    The collision is the L x D x h box. The straw is drawn opaque (the
    reed_bed texture is a see-through grass cutout, so it only fringes the
    foot): the body covers the box's sides and the rounded ends its
    corners to within ~9 cm, and the cap covers its top."""
    f = Frame(u, v, phi, HIGH if v > 44 else MID)
    fsolid(f, "wood", 0, h / 2, 0, L, h, D)
    k = hash1(u, v, 3.0)
    straw = STRAWS[int(abs(k) * 7) % 4]
    lean = ROT_Z(0.012 * k)
    # The straw stack: pressed stalks read as upright streaks (the cracked
    # render stretched twelvefold up the face, its cracks become stalks).
    e, rb = 0.3, D / 2 + 0.06  # the end's set-back and the body's half width
    fdeco(f, "box", 0, h / 2, 0, L - 2 * e, h, 2 * rb, straw, 0.98, local=lean, texture="concrete",
          repeats=((L - 2 * e) / 0.3, h / 3.4, 2 * rb / 0.3))
    for s in (-1, 1):  # the rounded ends
        fdeco(f, "cylinder", s * (L / 2 - e), h / 2, 0, 1.04, h, 2 * rb, shade(straw, 0.97), 0.98, local=lean,
              texture="concrete", repeats=(16.0, h / 3.4, 1.0))
    # The thatched top: a short skirt flaring over the shoulders, its
    # ragged eave hung with loose stalks, and above it a steep beehive
    # cone drawn up to a twisted top-knot. Each rick is a little
    # different: taller or squatter, more or less overhang.
    tall = 1.0 + 0.35 * hash1(u, v, 7.0)
    over = 0.22 + 0.1 * hash1(u, v, 8.0)
    cap = shade(0xFFE6A8, 0.9 + 0.08 * hash1(u, v, 4.0))
    ax, bz = L / 2 + 0.2 + over, D / 2 + 0.24 + over
    fdeco(f, "cone", 0, h - 0.1, 0, 2 * ax, 0.5, 2 * bz, shade(cap, 0.92), 0.98, local=lean,
          texture="metal_shutter")
    fdeco(f, "cone", 0.04 * k, h + 0.05 + 0.75 * tall, 0, 2 * ax - 0.5, 1.5 * tall + 0.2, 2 * bz - 0.45, cap, 0.98,
          local=q_mul(lean, ROT_X(0.03 * k)), texture="metal_shutter")
    fdeco(f, "sphere", 0.04 * k, h + 0.12 + 1.5 * tall, 0, 0.34, 0.42, 0.34, shade(cap, 0.66), 0.98,
          texture="metal_shutter")
    # The ragged eave: loose stalks hang under the skirt's long edges.
    for side in (-1, 1):
        fdeco(f, "box", 0.1 * k * side, h - 0.38, side * (bz - 0.12), 2 * ax - 0.6, 0.36, 0.06, shade(straw, 0.9),
              0.98, local=lean, texture="reed_bed", repeats=((2 * ax - 0.6) / 0.5, 1.0, 1.0))
    # A fieldstone hung on a rope weights the skirt down.
    s = 1 if hash1(u, v, 6.0) > 0 else -1
    ar = 0.15 * L * (1 if k > 0 else -1)
    fdeco(f, "box", ar, h - 0.42, s * (bz - 0.1), 0.02, 0.5, 0.02, 0x6A5A40, 0.9)
    fdeco(f, "sphere", ar, h - 0.75, s * (bz - 0.1), 0.3, 0.24, 0.27,
          shade(0xB4AA98, 1.0 + 0.08 * hash1(u, v, s)), 0.92, texture="sandstone", period=0.6)
    # Loose straw at the foot, where the stack was pulled from, and a mat
    # of trodden stalks on the ground round it.
    sk = 1 if hash1(u, v, 5.0) > 0 else -1
    fdeco(f, "box", sk * (L / 2 - 0.35), 0.2, -sk * (rb + 0.12), 0.9, 0.42, 0.55, straw, 0.95, texture="reed_bed",
          period=0.6)
    fdeco(f, "box", -sk * (L / 2 + 0.25), 0.16, 0.3 * sk, 0.5, 0.32, 0.8, shade(straw, 0.92), 0.95,
          texture="reed_bed", period=0.6, local=ROT_Y(0.4))
    fdeco(f, "box", 0, 0.012, 0, L + 0.9, 0.02, D + 0.8, shade(straw, 0.78), 0.98, texture="concrete",
          repeats=((L + 0.9) / 0.25, 1.0, (D + 0.8) / 2.0), local=ROT_Y(0.05 * k))


# The west courtyard is broken up: ricks in the alley between the cream
# and rose houses, west of the cream house and behind the rose house.
# pass 9: the ricks at (-37.5, 56.5), (-67.5, 52) and (-27, 69) went; they
# closed no line, and their budget pays for the market cover.
hay_rick(-47.0, 47.0, 0, L=3.0, D=1.8)  # also closes the S2 head's line into the west spawn; pass 9: 1.7 m south, mid-strip, so the edge's 75 m line west ends at it
# A group of market lindens west of the fountain: trunks to fight from,
# crowns that break the long lines across the west market.
for k, (u, v, sc) in enumerate(((-57.0, 5.0, 1.7), (-59.5, -1.5, 1.9), (-55.0, -6.5, 1.6), (-53.5, 1.0, 1.5))):
    tree(u, v, MID, "birch", sc, 40 + k, linden=True)

# The Winery Stairs: two staggered sandstone buttresses narrow the flight
# to a 4.4 m slalom and give a climber chest-high cover half way up.
for (u0, u1, v0, v1) in ((70.3, 72.0, 6.4, 7.1), (66.0, 67.7, 9.3, 10.0)):
    pbox("stone", u0, u1, v0, v1, LOW, stair_y(v1) + 1.15, WALLTEX, WALLSTONE)
    pdeco("box", (u0 + u1) / 2, (v0 + v1) / 2, stair_y(v1) + 1.2, u1 - u0 + 0.12, 0.1, v1 - v0 + 0.12,
          STONE_DARK, 0.9, texture="paving")

# The Wehrgang's west ladder, beside the clocktower bridge: a second way
# up for attackers, in view of the lookout.
wall_ladder(-8.0, GB0 - 0.06, MID, HIGH - MID, (0, -1))

# The mouth of the L1 slot reads from the river lane and the R3 ramp: an
# iron cage lantern hung from a scrolled wall bracket beside the ladder,
# clear of the climb line. Unlit by day: dark horn panes and a cold candle.
lu, lv, ly = L1U + 1.25, 3.5, LOW + 3.25  # the cage centre
pdeco("box", lu, 3.955, ly + 0.5, 0.14, 0.34, 0.03, IRON, 0.55, 0.55)  # wall plate
pdeco("box", lu, (3.95 + lv) / 2, ly + 0.58, 0.035, 0.035, 3.95 - lv + 0.04, IRON, 0.5, 0.6)  # arm
pdeco("box", lu, 3.95 - 0.16, ly + 0.44, 0.025, 0.025, 0.36, IRON, 0.5, 0.6,
      rot=axis_q((0, 0, 1), -0.75))  # the brace under the arm
pdeco("box", lu, lv, ly + 0.47, 0.012, 0.22, 0.012, IRON, 0.5, 0.6)  # hook and ring
pdeco("cone", lu, lv, ly + 0.28, 0.27, 0.15, 0.27, IRON, 0.55, 0.55)  # the hood
pdeco("box", lu, lv, ly + 0.19, 0.22, 0.03, 0.22, IRON, 0.55, 0.55)
pdeco("box", lu, lv, ly - 0.17, 0.21, 0.035, 0.21, IRON, 0.55, 0.55)  # the base
for du in (-0.09, 0.09):
    for dv in (-0.09, 0.09):
        pdeco("box", lu + du, lv + dv, ly + 0.01, 0.02, 0.36, 0.02, IRON, 0.55, 0.55)
pdeco("box", lu, lv, ly + 0.01, 0.165, 0.33, 0.165, 0x8A7450, 0.3, 0.05, opacity=0.5)  # sooty horn panes
pdeco("cylinder", lu, lv, ly - 0.09, 0.05, 0.12, 0.05, 0xE8E0CC, 0.7)  # the candle

# ---- Gameplay pass 4: sightlines, spawn screens and the risky routes ----
# Closed stands, log stores, ricks and laid-up boats break the long lines:
# the market now tops out at ~60 m (was 78), the mid tier at ~72 m (was
# 102), the promenade at ~62 m (was 89) and the river lane at ~63 m (was
# 72). The S5 head no longer covers the market, the R1 head no longer sees
# the attacker spawns, and the risky routes each buy a position (L1, L2)
# or cost time (the cellar loop).


def overbau(u0, u1, v0, v1, y0, y1, wall, seed=0, light=False):
    """A timber-framed room bridging an alley between two houses (a
    Schwibbogen), its plastered underside clear of the street: a solid
    body from y0 to y1 under a small tiled saddle roof running across the
    alley. Its long faces are framed in hewn oak; a light one (a narrow
    gallery) keeps the posts and rails and drops the braces."""
    f = Frame((u0 + u1) / 2, (v0 + v1) / 2, 0, MID)
    L, D = u1 - u0, v1 - v0
    fsolid(f, "wall", 0, (y0 + y1) / 2, 0, L, y1 - y0, D)
    if light:
        # A gallery is weatherboarded, not plastered: grey, sun-bleached
        # boards, each house's length its own shade, on a frame of posts.
        fdeco(f, "box", 0, (y0 + y1) / 2, 0, L, y1 - y0, D, shade((0xE0D2BC, 0xD4CCBE, 0xE4D4BA, 0xCCC2B4, 0xDACCB8)[seed % 5], 1.0), 0.9,
              texture="planks", period=1.3)
    else:
        fdeco(f, "box", 0, (y0 + y1) / 2, 0, L, y1 - y0, D, wall, 0.92, texture="limewash")
    fdeco(f, "box", 0, y0 - 0.06, 0, L - 0.05, 0.12, D + 0.1, TIMBER, 0.85, texture="planks")  # the soffit boards
    for side in (-1, 1):
        off = side * (D / 2 + 0.035)
        # The bridging sill and the head rail each sag in two lengths
        # between the posts, and the posts lean (beam()'s bow and lean).
        for h0, h1 in ((-L / 2 + 0.1, 0.0), (0.0, L / 2 - 0.1)):
            beam(f, h0, y0 + 0.12, off, h1, y0 + 0.12, off, t=0.26, n=2)
            beam(f, h0, y1 - 0.1, off, h1, y1 - 0.1, off, t=0.2, n=1)
        posts = (-L / 6, L / 6) if L < 7 else tuple(-L / 2 + L * (i + 0.5) / round(L / 2.2) for i in range(round(L / 2.2)))
        for a in posts:
            beam(f, a, y0 + 0.2, off, a, y1 - 0.2, off, plane="b", n=2 if not light else 1)
        if light:
            continue
        for corner in (-1, 1):  # the "Mann" braces in the end panels
            beam(f, corner * (L / 2 - 0.15), y0 + 0.3, off, corner * L / 6, y1 - 0.3, off, t=0.13)
        # The room is lived in: a small shuttered window in the middle panel.
        yw = (y0 + y1) / 2 + 0.15
        window_deco(f, 0, yw, side * D / 2, ("+" if side > 0 else "-") + "b", w=0.7, h=0.85,
                    shutter=0x5E6E5A if seed % 2 else 0x7A4A36)
    _timber[0] = TIMBERS[seed % len(TIMBERS)]
    gable_roof(f, L + 0.2, D + 0.3, y1, wall, ROOF_OLD, False, overhang=0.3, fascia=False, solid_body=True,
               sag_scale=0.6, gable_at=L)
    return f


# The S5 head no longer looks 60 m down the alley into the market: a
# Schwibbogen room bridges the alley between the two houses below it, its
# soffit 2.7 m over the setts, so the head covers only the alley itself.
overbau(-36.35, -31.3, 33.0, 36.6, 2.7, 6.3, CREAM, 5)
# The NW plateau no longer looks 90 m down into the town hall square: a
# narrow gallery bridges the gap between the bakery and the ochre house,
# 3 m over the street, across every line from the plateau's edge.
overbau(-59.8, -51.75, 26.85, 28.6, 3.0, 6.3, CHALK, 2, light=True)

# ---- Gameplay pass 5: the market, its stands and the laid-up boats ----
# Round 4's twenty identical plank boxes made the square a cover forest.
# The market is now read as two rows of stands, north and south of the
# fountain, with one diagonal lane (~35 m, SW entry to the S5 alley mouth)
# cut through both rows and the fountain, and the Schranne's loading dock
# as the one piece of high cover to fight over in the middle.

BOARDS = (0x9C8368, 0x8C7B69, 0xA68866, 0x857160, 0x96806C)
# Capped halves of the unit primitives: a cylinder turned ROT_Z(pi/2)
# keeps its upper half, a sphere keeps its upper half.


def stand(u, v, phi, canopy, y=MID, L=3.0, D=2.2, H=2.5, goods=None, canvas=False):
    """A market stand of weathered board-and-batten between four oak
    corner posts that stand proud of the boards, each a little out of
    plumb, under a pent roof (old tiles, oak shingles or a canvas cover)
    that sits on the posts 0.2 m clear of the boards. A shut stand has its
    two ledged shutter leaves barred and padlocked; an open one has its
    counter let down, the upper flap propped up as an awning over the
    wares. Collision: the board body and the let-down counter."""
    f = Frame(u, v, phi, y)
    k = hash1(u, v, 21.0)
    ki = int(abs(k) * 997)
    fsolid(f, "wood", 0, H / 2, 0, L, H, D)
    # Painted stands fade to a chalky tint of their canopy; the rest are
    # bare oak gone silver.
    if ki % 3 != 1:
        r_, g_, b_ = canopy >> 16 & 255, canopy >> 8 & 255, canopy & 255
        m_ = (r_ + g_ + b_) / 3
        body = (int(min(255, (r_ * 0.45 + m_ * 0.25 + 190 * 0.3) * 1.15)) << 16) | \
            (int(min(255, (g_ * 0.45 + m_ * 0.25 + 182 * 0.3) * 1.15)) << 8) | int(min(255, (b_ * 0.45 + m_ * 0.25 + 168 * 0.3) * 1.15))
    else:
        body = WEATHERED[ki % len(WEATHERED)]
    # Upright boards on all four walls (the skin turned a quarter about b).
    fdeco(f, "box", 0, H / 2, 0, H, L, D, body, 0.9, local=ROT_Z(math.pi / 2), texture="wood", period=1.9)
    # Battens over the joints on the long faces, a little proud, so the
    # boards cast lines (the ends are dressed by the corner posts).
    bat = shade(body, 0.86)
    for sb in (-1,):  # the front is hidden by the leaves or the booth
        n = max(2, int(L / 1.5))
        for i in range(1, n):
            a = -L / 2 + L * i / n + 0.03 * hash1(u, v, i, sb)
            fdeco(f, "box", a, H / 2, sb * (D / 2 + 0.016), 0.07, H - 0.08, 0.032, bat, 0.9, texture="wood",
                  period=1.4, local=ROT_Z(0.006 * hash1(u, i, sb)))
    # A rotting, splashed bottom board all round.
    fdeco(f, "box", 0, 0.14, 0, L + 0.045, 0.28, D + 0.045, shade(body, 0.62), 0.95, texture="wood", period=1.1)
    fdeco(f, "box", 0, 0.006, 0, L + 0.5, 0.012, D + 0.5, 0x2A261E, 0.97, opacity=0.34)  # contact grime
    rise = 0.34 + 0.12 * abs(k)  # the roof's fall from the back to the front
    for i, (sa, sb) in enumerate(((-1, -1), (1, -1), (-1, 1), (1, 1))):
        ph = H + 0.22 + (rise if sb < 0 else 0.0)
        lean = 0.026 * hash1(u, v, i, 3.0)
        fdeco(f, "box", sa * (L / 2 + 0.05), ph / 2, sb * (D / 2 + 0.05), 0.15, ph, 0.15, 0x9A7C5E, 0.85,
              texture="wood", local=q_mul(ROT_Z(lean), ROT_X(0.018 * hash1(u, v, i, 4.0))))
    # The roof: rafters over the posts, then tiles, shingles or canvas.
    slope = math.atan2(rise, D + 0.1)
    run = (D + 0.95) / math.cos(slope)
    yr = H + 0.27 + rise / 2
    kind = ("tiles", "shingles", "canvas")[ki % 3] if goods is not None else ("tiles", "shingles")[ki % 2]
    if canvas or kind == "canvas":
        # Oiled canvas over the rafters, sagging between them, a scalloped
        # valance hanging off the front.
        for side in (-1, 1):
            fdeco(f, "box", side * (L + 0.4) / 4, yr - 0.04, 0.12, (L + 0.4) / 2 + 0.02, 0.03, run,
                  shade(canopy, 1.12), 0.95, local=q_mul(ROT_Z(side * 0.05), ROT_X(slope)), texture="limewash",
                  period=0.9)
        fb_ = D / 2 + 0.55
        fdeco(f, "box", 0, yr - 0.04 - (fb_ - 0.12) * math.tan(slope) - 0.16, fb_, L + 0.42, 0.3, 0.02,
              shade(canopy, 0.95), 0.95, texture="limewash", period=0.6)
        for j in range(int(L / 0.9)):
            fdeco(f, "box", -L / 2 + 0.3 + j * 0.9, yr - 0.04 - (fb_ - 0.12) * math.tan(slope) - 0.33, fb_,
                  0.2, 0.06, 0.02, 0xF2E8D2 if j % 2 else shade(canopy, 0.95), 0.95)
    else:
        col = (ROOF_OLD if k > 0 else ROOF_DARK) if kind == "tiles" else 0xB4A088
        per = 1.2 if kind == "tiles" else 0.55
        fdeco(f, "box", 0, yr, 0.12, L + 0.5, 0.08, run, col, 0.85,
              local=q_mul(ROT_Z(0.02 * k), ROT_X(slope)), texture="roof_tile", period=per)
        # The barge board along the low eave.
        fb_ = D / 2 + 0.52
        fdeco(f, "box", 0, yr - (fb_ - 0.12) * math.tan(slope) - 0.08, fb_, L + 0.55, 0.16, 0.04, 0x7A5E44, 0.85,
              texture="wood")
    fb = D / 2
    if goods is None:
        # Two ledged leaves over the hatch, barred, hinged and padlocked.
        lw = (L - 0.5) / 2
        for e in (-1, 1):
            ca = e * (lw / 2 + 0.02)
            fdeco(f, "box", ca, 1.45, fb + 0.035, 1.05, lw, 0.045, shade(body, 0.93 + 0.05 * e), 0.88,
                  local=ROT_Z(math.pi / 2), texture="wood", period=1.0)
            strut(f, (ca - e * (lw / 2 - 0.12), 1.14, fb + 0.07), (ca + e * (lw / 2 - 0.12), 1.76, fb + 0.07), 0.03,
                  0.1, shade(body, 0.8), up=(0.0, 1.0, 0.0))  # the brace
            fdeco(f, "box", ca + e * (lw / 2 - 0.22), 1.82, fb + 0.09, 0.42, 0.05, 0.012, IRON, 0.55, 0.5)  # strap hinge
        fdeco(f, "box", 0, 1.47, fb + 0.105, L - 0.15, 0.07, 0.04, 0x4E4438, 0.6, 0.45)  # the drop bar
        fdeco(f, "box", 0.12, 1.38, fb + 0.135, 0.1, 0.12, 0.05, 0x5A5046, 0.45, 0.6)  # the padlock
        return f
    fsolid(f, "counter", 0, 0.98, fb + 0.28, L - 0.4, 0.06, 0.56)
    fdeco(f, "box", 0, 0.98, fb + 0.28, L - 0.4, 0.06, 0.56, shade(body, 0.92), 0.85, texture="wood", period=0.9)
    for e in (-1, 1):  # the counter's brackets
        strut(f, (e * (L / 2 - 0.4), 0.6, fb + 0.02), (e * (L / 2 - 0.4), 0.94, fb + 0.45), 0.05, 0.06,
              shade(body, 0.75))
    fdeco(f, "box", 0, 1.5, fb + 0.012, L - 0.5, 0.9, 0.02, 0x2A2119, 0.95)  # the dark booth through the hatch
    t = 1.2  # the upper flap, propped out and up on two sticks
    fdeco(f, "box", 0, 1.96 + 0.43 * math.cos(t), fb + 0.43 * math.sin(t), 0.86, L - 0.4, 0.05, shade(body, 0.95),
          0.85, local=q_mul(ROT_X(t), ROT_Z(math.pi / 2)), texture="wood", period=1.0)
    for e in (-1, 1):
        strut(f, (e * (L / 2 - 0.35), 1.02, fb + 0.5), (e * (L / 2 - 0.35), 2.0, fb + 0.8), 0.035, 0.035, 0x6A5440)
    yb = 1.01  # the counter top
    cb = fb + 0.28

    def crate(a, w, d, h, rot=0.0):
        fdeco(f, "box", a, yb + h / 2, cb, w, h, d, 0xD8BC94, 0.88, texture="wood", period=0.5, local=yaw_q(rot))
        fdeco(f, "box", a, yb + h - 0.015, cb, w - 0.06, 0.03, d - 0.06, 0x3A2E22, 0.95, local=yaw_q(rot))

    def heap(a, w, d, hd, col, base, rot=0.0):
        fdeco(f, HALF_EGG, a, yb + base, cb, w, 2 * hd, d, col, 0.6, local=yaw_q(rot))

    if goods == "apples":
        for j, (a, col) in enumerate(((-0.75, 0xB8342A), (0.05, 0x9AAE3A), (0.8, 0xC8502E))):
            crate(a, 0.6, 0.42, 0.18, 0.06 * j)
            heap(a, 0.54, 0.36, 0.1, col, 0.14, 0.06 * j)
            fdeco(f, "sphere", a + 0.12, yb + 0.25, cb + 0.1, 0.085, 0.08, 0.085, shade(col, 1.1), 0.55)
    elif goods == "cabbage":
        crate(-0.6, 0.8, 0.46, 0.16)
        for i in range(6):
            fdeco(f, "sphere", -0.85 + 0.25 * (i % 3) + 0.05 * hash1(i, u), yb + 0.24 + 0.08 * (i // 3),
                  cb + (0.08 if i // 3 == 0 else -0.08), 0.24, 0.21, 0.24,
                  (0x7AA046, 0x8AB056, 0x6E9440, 0xA8B870)[i % 4], 0.75, texture="metal_shutter",
                  local=q_mul(ROT_X(math.pi / 2), yaw_q(1.3 * i)))  # leaf veins running from the stalk
        fdeco(f, "cylinder", 0.6, yb + 0.16, cb, 0.55, 0.3, 0.55, 0xC8A468, 0.95, texture="reed_bed", period=0.3)
        heap(0.6, 0.5, 0.5, 0.09, 0xC8783A, 0.26)  # onions
    elif goods == "bread":
        for i in range(5):
            a = -0.95 + 0.36 * i
            fdeco(f, HALF_EGG, a, yb, cb + 0.05 * hash1(i, v), 0.3, 0.2, 0.2,
                  (0xB87A40, 0xC8904E, 0xA86A36)[i % 3], 0.8, local=yaw_q(0.4 * hash1(i, u)))
        fdeco(f, "cylinder", 0.75, yb + 0.11, cb, 0.55, 0.2, 0.42, 0xC8A468, 0.95, texture="reed_bed", period=0.3)
        for i in range(3):  # long loaves standing in the basket
            fdeco(f, "rounded_cylinder", 0.65 + 0.1 * i, yb + 0.3, cb - 0.05 + 0.05 * i, 0.08, 0.55, 0.08,
                  0xD09A58, 0.8, local=ROT_X(-0.3 + 0.2 * i))
    elif goods == "pots":
        for i, (a, hh, ww) in enumerate(((-0.95, 0.36, 0.22), (-0.6, 0.28, 0.26), (-0.25, 0.42, 0.2))):
            fdeco(f, "rounded_cylinder", a, yb + hh / 2, cb, ww, hh, ww, (0xA85A36, 0xB86E44, 0x8E4A2E)[i], 0.75)
        for i in range(2):
            fdeco(f, HALF_EGG, 0.35 + 0.4 * i, yb + 0.1, cb, 0.36, 0.2, 0.36, (0xC07848, 0x6E7A6A)[i], 0.7,
                  local=ROT_X(math.pi))
        fdeco(f, "cylinder", 0.95, yb + 0.12, cb, 0.3, 0.24, 0.3, 0xB0603A, 0.8)
    elif goods == "cheese":
        for i, (a, d_, h_) in enumerate(((-0.8, 0.5, 0.15), (-0.8, 0.44, 0.13), (-0.15, 0.56, 0.18), (0.55, 0.4, 0.12))):
            fdeco(f, "cylinder", a, yb + h_ / 2 + (0.15 if i == 1 else 0.0), cb, d_, h_, d_,
                  (0xE0B850, 0xD8A840, 0xE8C868, 0xC89A38)[i], 0.7)
        fdeco(f, "wedge", 0.95, yb + 0.08, cb, 0.25, 0.16, 0.18, 0xEAC860, 0.7)
        fdeco(f, "box", 0.4, yb + 0.012, cb, 1.6, 0.024, 0.5, 0xB89068, 0.8, texture="wood", period=0.4)
    elif goods == "flowers":
        for i in range(4):
            a = -0.9 + 0.6 * i
            fdeco(f, "cylinder", a, yb + 0.14, cb, 0.3, 0.28, 0.3, (0xB0603A, 0xC07848, 0x9A5234)[i % 3], 0.85)
            fdeco(f, "box", a, yb + 0.45, cb, 0.5, 0.42, 0.012, 0xFFFFFF, 0.8, texture="geranium",
                  local=yaw_q(0.5 * i))
    else:  # fish on ice in a shallow tray, a scale beside it
        fdeco(f, "box", -0.1, yb + 0.05, cb, L - 1.0, 0.1, 0.46, 0xC8B494, 0.85, texture="wood", period=0.4)
        fdeco(f, "box", -0.1, yb + 0.1, cb, L - 1.1, 0.012, 0.38, 0xDCE6EA, 0.3)
        for i in range(6):
            fdeco(f, "sphere", -0.95 + 0.34 * i, yb + 0.14, cb + 0.05 * hash1(i, u), 0.36, 0.07, 0.1,
                  (0x8A9AA0, 0x7A8A90, 0xA8B0B0)[i % 3], 0.3, 0.25, local=yaw_q(0.25 * hash1(i, v)))
        fdeco(f, "cylinder", L / 2 - 0.4, yb + 0.12, cb, 0.12, 0.24, 0.12, IRON, 0.5, 0.5)
        fdeco(f, "cylinder", L / 2 - 0.4, yb + 0.26, cb, 0.3, 0.02, 0.3, 0xB89A5A, 0.4, 0.6)
    return f


def lean_to(u, v, phi, L, D, H, y=MID):
    """A log store: split logs stacked to the eaves on its open +b face
    between three oak posts, under a pent roof falling to the street from
    the wall behind. A few rounds and a chopping block lie in front.
    Collision: the stack and the plank back, the block and the rounds."""
    f = Frame(u, v, phi, y)
    fsolid(f, "wood", 0, H / 2, 0, L, H, D)
    fdeco(f, "box", 0, H / 2, -0.04, H, L, D - 0.08, 0xC4B49C, 0.9, local=ROT_Z(math.pi / 2), texture="wood",
          period=1.9)
    # The stack's face: a dark, packed bed of small split ends behind the
    # big rounds that stand proud of it.
    fdeco(f, "box", 0, (H - 0.1) / 2, D / 2 - 0.05, L - 0.3, H - 0.1, 0.1, 0xB89470, 0.95,
          texture="cobblestone", period=0.3)
    log_ends(f, -L / 2 + 0.12, L / 2 - 0.12, 0.05, H - 0.12, D / 2 - 0.02, 1, int(u * 7 + v), density=1.15,
             rim=True)
    fall = min(0.55, 0.3 * D + 0.1)
    # Boards close the back and the two ends up under the falling roof.
    fdeco(f, "box", 0, H + (fall + 0.12) / 2, -D / 2 + 0.04, fall + 0.12, L, 0.08, 0xB8A890, 0.9,
          local=ROT_Z(math.pi / 2), texture="wood", period=1.9)
    for sa in (-1, 1):
        fdeco(f, "wedge", sa * (L / 2 - 0.03), H + (fall + 0.08) / 2, 0, D, fall + 0.08, 0.06, 0xB0A088, 0.9,
              local=yaw_q(-math.pi / 2), texture="wood")
    for i, a in enumerate((-L / 2, 0.0, L / 2)):
        lean = 0.03 * hash1(u, v, i, 5.0)
        fdeco(f, "box", a, (H + 0.12) / 2, D / 2 + 0.07, 0.17, H + 0.12, 0.17, 0x9A7A58, 0.85, texture="wood",
              local=ROT_Z(lean))
    beam(f, -L / 2 - 0.1, H + 0.03, D / 2 + 0.07, L / 2 + 0.1, H + 0.03, D / 2 + 0.07, t=0.2, color=0x8A6A4C, n=2)
    # A pent roof from the back wall's head down onto the front plate,
    # straight across the posts with a short overhang at each end.
    slope = math.atan2(fall, D + 0.07)
    run = (D + 0.55) / math.cos(slope)
    yc = H + 0.16 + fall / 2 - 0.12 * math.sin(slope)
    for side in (-1, 1):
        fdeco(f, "box", side * (L / 2 + 0.07), yc - 0.08, 0.15, 0.09, 0.14, run, 0x8A6A4C, 0.85,
              local=ROT_X(slope), texture="wood")
    fdeco(f, "box", 0, yc, 0.15, L + 0.3, 0.1, run, ROOF_OLD, 0.85, local=ROT_X(slope), texture="roof_tile",
          period=1.3)
    fdeco(f, "box", 0, yc - (run / 2 - 0.05) * math.sin(slope) - 0.07, 0.15 + (run / 2 - 0.05) * math.cos(slope),
          L + 0.32, 0.15, 0.04, 0x6A5038, 0.85, texture="wood")  # barge board
    for k, (a, b) in enumerate(((-L / 4, D / 2 + 0.4), (-L / 4 + 0.55, D / 2 + 0.55))):
        fsolid(f, "wood", a, 0.11, b, 0.85, 0.22, 0.24)
        fdeco(f, "cylinder", a, 0.11, b, 0.23, 0.85, 0.23, 0xB48A60, 0.9, local=q_mul(yaw_q(0.2 * k), ROT_Z(math.pi / 2)),
              texture="wood", period=0.4)
    fsolid(f, "wood", L / 2 - 0.7, 0.23, D / 2 + 0.75, 0.46, 0.46, 0.46)
    fdeco(f, "cylinder", L / 2 - 0.7, 0.23, D / 2 + 0.75, 0.5, 0.46, 0.5, 0x8E6A48, 0.9, texture="wood", period=0.5)
    fdeco(f, "cylinder", L / 2 - 0.7, 0.465, D / 2 + 0.75, 0.46, 0.012, 0.46, 0xD8B888, 0.9)  # the cut top
    fdeco(f, "box", L / 2 - 0.62, 0.62, D / 2 + 0.75, 0.04, 0.32, 0.12, 0x7A6A5A, 0.5, 0.5,
          local=ROT_Z(-0.3))  # the axe head
    strut(f, (L / 2 - 0.6, 0.55, D / 2 + 0.75), (L / 2 - 0.2, 1.0, D / 2 + 0.95), 0.04, 0.04, 0xA88458)
    return f


def boat(f, a0, y0, L, beam_, depth, paint):
    """Build the upturned hull from a single shell. Follow its elliptical
    sections with the keel and rubbing rail so neither splits at the bow."""
    fdeco(f, HALF_EGG, a0, y0, 0, L, 2 * depth, beam_, paint, 0.85,
          texture="limewash", period=1.2)
    for i in range(16):
        t, end = math.pi * i / 16, math.pi * (i + 1) / 16
        keel = [(a0 + (L / 2 + 0.025) * math.cos(a), y0 + (depth + 0.025) * math.sin(a), 0)
                for a in (t, end)]
        strut(f, *keel, 0.085, 0.085, 0x594634, up=(0, 0, 1))
        for side in (-1, 1):
            rail = [(a0 + L / 2 * math.cos(a), y0 + 0.025, side * beam_ / 2 * math.sin(a))
                    for a in (t, end)]
            strut(f, *rail, 0.065, 0.075, 0xDFCAA3, tex="limewash")
            # Narrow lap seams sit on the shell, never carrying the hull silhouette.
            for height in (0.32, 0.63, 0.85):
                scale = math.sqrt(1 - height * height)
                seam = [(a0 + (L / 2 * scale + 0.01) * math.cos(a), y0 + depth * height,
                         side * (beam_ / 2 * scale + 0.006) * math.sin(a)) for a in (t, end)]
                strut(f, *seam, 0.024, 0.017, shade(paint, 0.65), tex="limewash")
    for side in (-1, 1):
        fdeco(f, "cylinder", a0 + side * (L / 2 + 0.07), y0 + 0.04, 0,
              0.045, 0.025, 0.045, IRON, 0.5, 0.6, local=ROT_Z(math.pi / 2))


BOATS = (0x8FA6A8, 0xB07A62, 0xA8B28E, 0xC9BFA8)


def boat_stack(u, v, phi, L=4.6, seed=0):
    """Two rowing boats laid up keel-up for the winter, the larger on two
    trestles and the smaller resting on its keel: chest-high cover on the
    quay that tapers to the bows. Collision follows the hulls in three
    stepped boxes, capped at 1.71 m."""
    f = Frame(u, v, phi, LOW)
    y1, d1, b1 = 0.62, 0.5, 1.4
    L2, y2, d2, b2, a2 = L - 0.7, 1.2, 0.44, 1.2, -0.15
    lb = 0.36 * L
    aj = L / 2 - lb
    fsolid(f, "wood", (-L / 2 + aj) / 2, (y1 + d1 + 0.07) / 2, 0, aj + L / 2, y1 + d1 + 0.07, b1)
    fsolid(f, "wood", (aj + L / 2 - 0.35) / 2, 0.475, 0, L / 2 - 0.35 - aj, 0.95, 0.86)
    s2, j2 = a2 - L2 / 2, a2 + L2 / 2 - 0.36 * L2
    fsolid(f, "wood", (s2 + j2) / 2, (y2 + y2 + d2 + 0.07) / 2 - 0.01, 0, j2 - s2, d2 + 0.09, b2)
    for a in (-L / 2 + 0.8, L / 2 - 1.5):  # the trestles: a bearer on two splayed pairs of legs
        fdeco(f, "box", a, y1 - 0.06, 0, 0.12, 0.12, b1 + 0.3, 0x6A5644, 0.85, texture="wood")
        for sb in (-1, 1):
            fdeco(f, "box", a, (y1 - 0.12) / 2, sb * (b1 / 2 - 0.05), 0.1, y1 - 0.08, 0.09, 0x6A5644, 0.85,
                  local=ROT_X(-sb * 0.2), texture="wood")
    # Bearers carry the upper gunwale just clear of the lower keel.
    for a in (-1.0, 1.0):
        bottom = y1 + d1 * math.sqrt(1 - (2 * a / L) ** 2) + 0.055
        fdeco(f, "box", a, (bottom + y2) / 2, 0, 0.14, y2 - bottom, b2 + 0.08,
              0x987456, 0.85, texture="wood")
    boat(f, 0.0, y1, L, b1, d1, BOATS[seed % 4])
    boat(f, a2, y2, L2, b2, d2, BOATS[(seed + 1) % 4])


# The two rows. North row: counters facing south over the fountain.
# (Pass 8: two stands in the north row, one in the south row and both in
# the south entry gave way to crates
# a man shoots over; see the pass 8 section.)
# South row: counters facing north. The diagonal lane runs from the SW
# entry (-56, -13) through the fountain to the S5 alley mouth (-38, 17).
for (u, v, phi, c, L, H, goods) in (
        (-55.1, 10.5, 180, 0xC8402E, 3.8, 2.45, "apples"),  # pass 7: longer, 1.9 m east, on the west street's line
        (-37.5, 10.2, 180, 0x5A7EA8, 3.0, 2.6, "pots"),
        (-34.8, 14.4, 180, 0xB8645A, 3.0, 2.8, None),  # breaks the S5 foot's line down the west street
        (-48.5, -8.0, 0, 0xE2A93C, 3.2, 2.4, "cheese"),
        (-42.0, -8.6, 0, 0xC8402E, 2.8, 2.7, None),
        (-37.2, -8.0, 0, 0x6A8EA0, 3.0, 2.5, "flowers")):
    stand(u, v, phi, c, L=L, H=H, goods=goods)
# Off the square: two stands staggered on the street to the fork and one on
# the town hall's north side. (Pass 8: the two at the R1 head and the two
# in the south entry between the town hall and the sage house gave way to
# low cover, see the pass 8 section.)
for (u, v, phi, c, L, H, goods) in (
        (-19.0, -3.0, 90, 0x5A7EA8, 3.0, 2.5, None),
        (-21.3, -6.0, 90, 0x6E8A2E, 3.0, 2.8, "bread")):
    stand(u, v, phi, c, L=L, H=H, goods=goods)
stand(-26.6, -11.3, 90, 0xB8402E, L=4.6, D=2.4, H=2.7, goods="cabbage")

# The Schranne's loading dock: a 1.2 m stone stage along the hall's north
# side with steps at both ends and a stack of grain sacks on it. From the
# stage a player sees over the stands, and is seen from the whole square.
dk = Frame(-30.0, 4.0, 0, MID)
fbox(dk, "stone", 0, 0.6, 0, 7.0, 1.2, 2.6, 0xC9B79A, "sandstone")
fdeco(dk, "box", 0, 1.17, 0, 7.12, 0.08, 2.72, 0xB4A48A, 0.9, texture="paving", period=1.3)  # the worn coping
steps(-34.78, -33.5, 2.9, 5.1, MID, "e", 4)
steps(-26.5, -25.22, 2.9, 5.1, MID, "w", 4)
fsolid(dk, "wood", -2.15, 1.7, -0.45, 1.7, 1.0, 1.5)  # the sacks (breaks the S5 foot's line south)
fdeco(dk, "rounded_cylinder", -2.15, 1.68, -0.45, 1.78, 1.04, 1.56, 0xD6C8A8, 0.95, texture="plaster", period=0.6)
fdeco(dk, "rounded_cylinder", -1.9, 2.32, -0.5, 1.1, 0.5, 1.0, 0xE0D4B6, 0.95, texture="plaster", period=0.5)
# The hoist: a post at the stage's corner and a jib under the hall's eaves.
fsolid(dk, "post", 3.2, 2.6, 1.05, 0.2, 2.8, 0.2)
fdeco(dk, "box", 3.2, 2.6, 1.05, 0.2, 2.8, 0.2, OAK, 0.85, texture="wood", local=ROT_Z(0.02))
fdeco(dk, "box", 3.2, 3.85, 0.2, 0.14, 0.14, 1.9, OAK, 0.85, texture="wood", local=ROT_X(0.12))

# A log store against the house on the fork-market street breaks the
# 100 m mid-tier line from the R3 head across the fork to the west gate.
# A second log store fills the back alley behind the house east of the
# town hall: R1 now reaches A round the house to the north door, and the
# L2 ladder is the attackers' only way in at the hall's back.
lean_to(-19.5, -38.75, 0, 5.0, 2.6, 2.6)
# A third stands on the defenders' courtyard edge above the east street:
# the corner no longer looks 95 m down the street into the attackers'
# side of the mid tier (pass 5).
woodpile(26.55, 45.45, HIGH, 180, 7.1, h=2.4)  # pass 7: an open log pile, not a twin store
# Its twin on the terrace's north-west corner, against the parapet, cuts the
# 108 m line along the tier edge from the terrace to the west street.
woodpile(31.25, 42.4, HIGH, 90, 3.6, h=2.4)
# A log store against the house on the S5 street's east side: with the
# stand at the street's mouth it breaks the 80 m line from the S5 foot
# down through the Schranne to the town hall's south side.
lean_to(-31.85, 19.7, 270, 3.6, 2.6, 2.7)
# Hard cover at the R2 head, and a rick off the west lane below it.
woodpile(-60.0, -35.5, MID, 0, 3.2)
hay_rick(-68.0, -31.5, 20)
# A log pile in the narrow street north of the fork cuts the R3 head's line
# west along it to the market.
woodpile(-6.0, 16.0, MID, 90, 4.6, h=1.9)
# Promenade stalls: shut fish and ferry stands staggered between the
# kiosks and the boat-hire shed, so lines along the promenade stop at
# about 60 m instead of running its whole length.
for (u, v, phi, c, goods) in ((-25.0, -55.0, 90, 0xC8402E, "fish"), (19.0, -70.4, 180, 0x6A8EA0, None),
                              (16.0, -72.0, 0, 0xB8645A, None),  # pass 6: 16,-72 (was 27,-73)
                              (-3.0, -66.3, 90, 0xE2A93C, None),
                              (5.0, -61.7, 270, 0x5A7EA8, "fish"), (64.0, -66.3, 90, 0x2F5A44, None)):
    stand(u, v, phi, c, LOW, goods=goods)

# The river lane loses its 72 m diagonal from the spawn quay to the R3
# foot: boats laid up across it and at the east quay edge.
boat_stack(48.0, -26.0, 20, seed=0)
crate_stack(55.5, -27.5, LOW, 44)  # pass 9: crates in place of the second boat stack
# (Pass 9: the quay-edge boats gave way to a boathouse and a net loft, see pass 9.)

# The Wehrgang rests on a deep oak bearer over the R4 ramp, carried on two
# short braces from the gate tower's jambs. Its boarded face closes the 110 m
# slot under the gallery from the north courtyard to the fork's south end.
# (Pass 6 runs the bearer the gallery's whole length: the open slots under its
# wings let the courtyard edge see 55 m down both fork streets.)
pbox("wood", -10.5, 8.6, 28.75, 29.5, 3.62, HIGH - 0.22, "wood", visible=False)
hewn(-10.5, 8.6, 28.75, 29.5, 3.62, HIGH - 0.22, 0x8E6E4C, n=5, amp=0.12)
# Its face is boarded over in dark, tarred oak, so no light shows under the
# gallery: three boards, each nailed up a little out of level on the bow.
for k, (c0, c1) in enumerate(((-3.3, -1.05), (-1.15, 1.15), (1.05, 3.3))):
    y0_, y1_ = (3.94 - 0.12 * math.cos(math.pi * c / 21.0) + 0.02 * hash1(c, 91.0) for c in (c0, c1))
    x, z = W((c0 + c1) / 2, 28.72 - 0.004 * k)
    deco("box", (x, (y0_ + y1_) / 2 + 0.1, z), (0.04, 0.42, c1 - c0), shade(0x5A4030, 0.92 + 0.08 * k), 0.85,
         rot=ROT_X(math.atan2(y0_ - y1_, c1 - c0)), texture="planks", period=1.2)
for sg in (-1, 1):
    beam(Frame(0, 29.2, 0, MID), sg * 3.45, 2.85, -0.15, sg * 2.75, 3.62, -0.15, t=0.22, color=OAK, n=2)

# A wayside shrine (Bildstock) on the parapet over the promenade breaks
# the 93 m line along the south edge: a round sandstone column on a
# square foot, a moulded capital, a stone house with an arched niche in
# which a painted Madonna stands, and a little tiled saddle roof with an
# iron cross on its ridge, leaning out over the wall.
bs = Frame(-12.0, -40.3, 0, MID)
fsolid(bs, "stone", 0, 1.55, 0, 0.42, 1.1, 0.42)
fdeco(bs, "box", 0, 1.1, 0, 0.5, 0.2, 0.5, 0xB8A080, 0.9, texture="sandstone", period=0.9)  # the foot
fdeco(bs, "cylinder", 0, 1.62, 0, 0.5, 0.96, 0.5, 0xC4AC8A, 0.92, texture="sandstone", period=0.9,
      local=ROT_Z(0.015))
fdeco(bs, "box", 0, 2.13, 0, 0.62, 0.08, 0.62, 0xB49C7A, 0.9, texture="sandstone", period=1.2)
fbox(bs, "stone", 0, 2.6, -0.1, 0.9, 0.85, 1.25, 0xC8B090, "sandstone")
fdeco(bs, "box", 0, 2.53, -0.735, 0.5, 0.5, 0.04, 0x2A2420, 0.9)  # the niche, in shadow
fdeco(bs, "cylinder", 0, 2.78, -0.735, 0.5, 0.04, 0.5, 0x2A2420, 0.9, local=ROT_X(math.pi / 2))
fdeco(bs, "cylinder", 0, 2.53, -0.74, 0.6, 0.05, 0.6, 0xD8C4A0, 0.9, texture="sandstone", period=0.6,
      local=ROT_X(math.pi / 2))  # its moulded surround, standing proud
fdeco(bs, "cone", 0, 2.49, -0.77, 0.17, 0.4, 0.12, 0x4E6A9A, 0.6)  # the Madonna's blue mantle
fdeco(bs, "sphere", 0, 2.73, -0.77, 0.09, 0.1, 0.09, 0xE0B89A, 0.6)
fdeco(bs, "cylinder", 0, 2.75, -0.745, 0.18, 0.01, 0.18, 0xD8B060, 0.4, 0.5, local=ROT_X(math.pi / 2))  # halo
fdeco(bs, "box", 0, 3.06, -0.1, 1.02, 0.08, 1.37, 0xA89070, 0.9, texture="sandstone", period=1.0)
for e in (-1, 1):  # the saddle roof, its tiles mossy and dark
    fdeco(bs, "box", e * 0.3, 3.27, -0.1, 0.72, 0.06, 1.5, 0x8A5A44, 0.85, texture="roof_tile", period=0.8,
          local=ROT_Z(-e * 0.62))
fdeco(bs, "box", 0, 3.53, -0.1, 0.06, 0.26, 0.06, 0x4A4038, 0.5, 0.6)  # the iron cross
fdeco(bs, "box", 0, 3.58, -0.1, 0.18, 0.05, 0.05, 0x4A4038, 0.5, 0.6)

# The cellar loop's own way out: a ladder up the light shaft to a hatch on
# the terrace, 15 m south of the winery's new east doorway. A rubble pier
# under the hatch carries the ladder down to the gallery, where its foot
# stands on a stone step: a player walking the gallery passes under it,
# one stepping up onto the step takes the ladder.
pbox("stone", SHU0 + 0.3, SHU1 - 0.3, SHV1, XV0, LOW, LOW + 2.6, texture=RUBBLE, color=0x8C8478)
pbox("stone", SHU0 + 0.35, SHU1 - 0.35, SHV1 - 0.5, SHV1, LOW, LOW + 0.33, texture="sandstone", color=0xB8A890)
wall_ladder((SHU0 + SHU1) / 2, SHV1, LOW + 0.33, HIGH - LOW - 0.33, (0, -1))
hf = Frame((SHU0 + SHU1) / 2, SHV1 + 0.15, 0, HIGH)
# The shaft's iron grate thrown back over the sill: a forged frame of
# flat bar with round bars through it, a cross bar to stiffen it, two
# hinge knuckles round the pintles and a ring to haul it by. Through it the
# ladder's stiles rise as grab-hoops over the sill.
# Thrown right back past upright, it lies flat on the setts north of the
# sill, its hinge edge on the sill and its far bar on the paving.
lid_t = -(math.pi / 2 + 0.15)
lw_ = SHU1 - SHU0 - 0.1


def lid(off, y_, sx, sy, sz, col, rough, metal=0.0, a_=0.0, shape="box"):
    """A part of the grate, `off` out from its face and `y_` up it from its foot."""
    c, s_ = math.cos(lid_t), math.sin(lid_t)
    b_ = -0.763 + (y_ - 0.6) * s_ + off * c
    yy = 0.13 + (y_ - 0.6) * c - off * s_
    fdeco(hf, shape, a_, yy, b_, sx, sy, sz, col, rough, metal, local=ROT_X(lid_t))


for y_ in (0.03, 1.17):
    lid(0.0, y_, lw_, 0.06, 0.03, 0x2A2622, 0.5, 0.7)
for a_ in (-lw_ / 2 + 0.03, lw_ / 2 - 0.03):
    lid(0.0, 0.6, 0.06, 1.2, 0.03, 0x2A2622, 0.5, 0.7, a_)
for k in range(5):
    lid(0.0, 0.6, 0.025, 1.14, 0.025, (0x3A302A, 0x4A3A2E)[k % 2], 0.55, 0.6, (k - 2) * lw_ / 6, "cylinder")
lid(0.02, 0.62, lw_ - 0.04, 0.04, 0.02, 0x2A2622, 0.5, 0.7)
lid(0.03, 0.95, 0.12, 0.12, 0.02, 0x3A3530, 0.5, 0.6, 0.0, "cylinder")  # the ring
for a_ in (-0.5, 0.5):
    fdeco(hf, "cylinder", a_, 0.22, -0.17, 0.06, 0.12, 0.06, 0x332E2A, 0.5, 0.6, local=ROT_Z(math.pi / 2))
for a_ in (-0.24, 0.24):  # the ladder's grab-hoops
    fdeco(hf, "box", a_, 0.62, -0.2, 0.05, 0.84, 0.03, 0x4A4038, 0.55, 0.6, local=ROT_X(0.08))
fdeco(hf, "box", 0, 1.03, -0.235, 0.53, 0.05, 0.03, 0x4A4038, 0.55, 0.6)
fdeco(hf, "box", 0, 0.24, 0.02, SHU1 - SHU0 + 0.1, 0.03, 0.06, 0x2E2A26, 0.6, 0.4)  # the iron rebate on the sill

# ---- Gameplay pass 6: spawn screens, the R4 kink and the long diagonals ----
# Measured with tmp/waldau/sight.py: no line from the far courtyard into the
# defenders' spawn (was 102 m), none from the river lane's north end to the
# attackers' spawn quay (was 72 m) and none from the east spawn into the mid
# tier (was 76 m); the R4 axis from the courtyard to the fork tops out at
# ~40 m (was 67 m), the Wehrgang keeping its view; the west street and the
# market diagonals stop at ~60 m (were 70-81 m).
# Ricks outside the Zwinger's north-east gap: the far courtyard and the
# vineyard no longer look through it at the spawns.
hay_rick(-6.0, 57.2, 90)
hay_rick(0.0, 62.6, 90)
# Two log piles staggered up the R4 ramp: a kink, not a wall. A climber
# weaves between them; the arch no longer frames the fork from the courtyard.
R4Y = lambda v: HIGH * (v - 20.0) / 24.2  # the ramp's surface
woodpile(1.75, 42.65, R4Y(42.0), 0, 3.5, h=1.0)  # pass 8: waist-high, the lit courtyard shows over it
woodpile(-1.75, 38.15, R4Y(37.5), 0, 3.5)
# The attackers' east spawn no longer looks up the R1 ramp into the mid
# tier: a tall closed stand between the boat-hire shed and the kiosk.
stand(28.0, -61.0, 0, 0x6A8EA0, LOW, H=2.9)
# The promenade's north band and south edge stop at ~65 m (were 88 m).
stand(15.0, -56.0, 90, 0x5A7EA8, LOW, goods="fish")
# Gameplay pass 7: the long diagonals stay cut, but by what a working town
# leaves in its streets rather than a row of identical ricks. Head-high
# where a sightline depends on it, crouch-high elsewhere, and pushed up
# against the facades where the line allows.
# Market and its edges.
woodpile(-56.0, -2.6, MID, 45, 4.0, h=2.3)  # the west houses' winter logs
stand(-40.5, 6.5, 0, 0x995240, canvas=True, L=5.0, D=1.3, H=2.2)
stand(-37.3, -16.25, 0, 0x687C53, canvas=True, L=5.0, D=1.3, H=2.2)
woodpile(-60.9, 7.0, MID, 90, 3.4, h=2.0)  # against the west house
barrel_rack(-50.6, -24.0, MID, 90, 2)  # the cafe's casks by the hall's west door
woodpile(-20.0, -17.0, MID, 90, 4.2, h=2.0)
# The west street.
woodpile(-53.7, 24.0, MID, 0, 4.6, h=2.2)
woodpile(-47.0, 21.6, MID, 0, 3.2, h=1.9)
barrel_rack(-59.3, 31.4, MID, 12, 2)  # flour casks at the bakery's back door
# The fork streets.
woodpile(-2.9, -18.2, MID, 0, 3.0, h=1.3)  # a low log pile, crouch cover
# pass 9: the A street is an S-bend of two log piles (it was a crate stack),
# entered at its north side and left at its south side, so attackers off R1
# lose about two seconds to the hall and no longer see down the street.
woodpile(-7.3, -24.7, MID, 90, 4.6)
woodpile(-11.5, -22.3, MID, 90, 4.6)
# The fork kink, north of where R1's street to A turns west: a log wall
# off the east house closes the street's east side, then a second one off
# the low pile above closes its west side 6 m on, so a player coming up
# from R1 snakes west, then east, into the fork (about 2 s). Pass 8 made
# both waist-high (they were a head-high store and a cart, casks, crates
# and a stand): the kink costs the walk, not the view.
woodpile(5.95, -23.0, MID, 0, 10.5, h=1.0)
woodpile(2.2, -17.3, MID, 0, 7.6, h=1.0)  # pass 9: 2 m shorter, so the kink costs less
# The courtyard's back band (v 64-70) ran 136 m from the west houses to the
# river: a log pile off the west house's corner, a log pile and a rick
# across the middle and a stack against the east house break it. (Pass 9:
# the rick is a tall log stack.)
woodpile(-15.6, 67.9, HIGH, 90, 6.2, h=2.2)
woodpile(12.0, 63.0, HIGH, 90, 6.4, h=2.0)
woodpile(12.0, 68.3, HIGH, 90, 3.2, h=2.4)
woodpile(39.4, 69.4, HIGH, 90, 5.6, h=2.2)
# Low cover on the winery terrace, pulled back to 7.7 m from the L1 head
# (pass 8): a climber tops out in the open.
crate_stack(47.6, 10.0, HIGH, 42)

# ---- Gameplay pass 8: readable cover heights, sniper lanes and the risky routes ----
# Round 7 left the mid tier a forest of head-high boxes of one footprint:
# only 1 in 300 eye pairs 50 m apart was clear and nothing told a player
# which box he could shoot over. Pass 8 thins it by a third, makes most of
# what is left waist-high (log walls, crates, casks) and keeps head-high
# blocks only where they break a line. Measured with tmp/waldau/sight.py.
# The R1 lane: from the R1 head the fork street is one deliberate ~45 m
# lane north to a shut stand in the shed slot, broken only by low cover
# (crates, the low log wall, a crate stack) a defender at the fork can
# shoot over and an attacker can crouch behind. A hay rick in the shed
# slot ends it.
crate_stack(8.0, -34.0, MID, 2)
hay_rick(6.15, 13.0, 90)
# The Schranne's east bay is boarded up for the grain store: the hall no
# longer frames an 88 m line from the R3 head through the fork to the west
# market, and the street splits into a ~40 m fight each side of it.
# (Pass 9 opened the bay again: the market hall's lane is back, and the
# long line through it is cut at the tithe barn in the fork plaza.)
# The courtyard's south edge ran 93-115 m from the vineyard to the west
# houses: a rick by the R4 head and one by the vineyard gate split it
# into ~40 m lanes.
hay_rick(-7.0, 46.15, 90)
hay_rick(27.0, 50.6, 90)
# pass 9: log piles break the courtyard's east-west band (78-88 m from the
# spawn Zwinger to the north-east corner): mid-yard, at its east end, and a
# pair before the west vineyard gate, which they screen without closing.
woodpile(9.5, 56.5, HIGH, 90, 6.4)
woodpile(66.0, 53.0, HIGH, 90, 8.6, h=2.4)
woodpile(36.4, 50.7, HIGH, 0, 3.2, h=2.4)
woodpile(39.5, 53.5, HIGH, 90, 4.4, h=2.4)
woodpile(12.0, 51.0, HIGH, 0, 6.0, h=2.4)
woodpile(20.0, 47.6, HIGH, 0, 3.6, h=2.4)
# The courtyard edge no longer looks 84 m down over S5 along the alley north
# of the west street house: the house's east wall runs on beside the stair
# as a high garden wall to the tier wall.
wall_box(-36.75, -36.25, 37.2, 44.05, MID, 5.5)
# The east street (80 m from the courtyard corner to the R1 street's end)
# kinks between a shut stand and a log stack (pass 9: it was a hay rick),
# one off each wall, 4 m apart, at the narrow beside the fork house.
stand(29.15, 6.6, 90, 0x5A7EA8, L=2.4, D=1.85, H=2.6)
woodpile(27.4, 10.8, MID, 90, 3.2, h=2.4)
# The terrace no longer looks straight down the Winery Stairs and the river
# lane (75 m): casks at the stair head, and a chest-high log stack on the
# terrace's south-east corner leaves one peek spot by the stairs.
barrel_rack(70.6, 13.4, HIGH, 90, 2)
woodpile(73.65, 5.55, HIGH, 0, 2.9, h=1.6)
# The Wehrgang's second exit: its back rail is open for a metre by the
# tower's east corner (not in line with the ladder) and a log pile stands
# under it in the slot behind the gate tower, a 2.3 m drop
# and then another, into the north street (towards S3 and the winery).
woodpile(7.0, 30.2, MID, 0, 1.8, h=2.2)
# A shut stand takes over from round 7's log pile across the fork-market
# street (with the pile low, its line ran 88 m).
stand(-9.5, 0.75, 90, 0x6A8EA0, L=4.4, D=2.2, H=2.6)  # pass 9: 1.25 m north, closing the street's north side
# The A lane: from the square at the town hall's west door a sniper looks
# through the hall's two doors and down the A street (45-56 m) to a shut
# stand on the R1 street's west side.
stand(3.5, -21.5, 90, 0x2F5A44, L=2.4, D=2.0, H=2.5)
# The market thins out: five of its shut stands are now waist-high crate
# stacks, so the square reads as low cover with head-high stands between.
for (u, v, seed) in ((-46.0, 10.6, 4), (-51.5, 11.0, 10), (-57.5, -9.5, 6), (-46.5, -21.0, 8), (-55.2, -21.0, 12)):
    crate_stack(u, v, MID, seed)
# Stone piers at the heads of R1 and R2 stop the 68 m line along the
# outside of the mid tier's south parapet from one ramp head to the other.
for (u0, u1) in ((-0.55, -0.05), (-55.95, -55.45)):
    pbox("stone", u0, u1, -41.4, -40.3, MID - 0.2, MID + 2.1, WALLTEX, WALLSTONE)

# ---- Gameplay pass 9: an exhaustive sightline scan, a defenders' lead and a second way onto B ----
# Round 8 checked six named lines and the judges found others through the
# gaps. Pass 9 scans every standing eye the walker reaches on a 3 m grid
# over the whole map against every other (tmp/waldau/r9/scan.py) and cuts
# the longest lines towards ~55 m on the mid tier, ~60 m on the high tier
# and ~45 m from high to mid outside the deliberate lanes.
# The north band: a vineyard wall head on the terrace's west edge, over the
# east street. The courtyard's south edge no longer looks 140 m east along
# the tier wall to the winery terrace.
wall_box(30.6, 31.2, 20.4, 40.7, HIGH, 3.8)
# The fork plaza: a tall barn (the town's tithe barn) in the middle of the
# plaza between the fork and the R3 head, against the house on its north
# side. The street from the river lane up R3, across the plaza and on past
# the Schranne to the west market was one 85-135 m axis at every height;
# now a player walks round the barn's south end.
shed(23.0, -2.2, 90, 13.6, 5.0, 5.4, 0x8C6A4A)
# A tall log store against the fork house's north wall: with the barn it
# turns the plaza into an S, so the winery terrace's south edge no longer
# looks 70-100 m down across the plaza into the fork and the A street.
woodpile(15.75, -14.15, MID, 0, 5.5, h=4.3)
# The north street: a second room across it between the bakery and the
# gate-tower house, so the winery's west door no longer looks 117 m west
# down the street to the town's edge.
overbau(15.5, 19.5, 15.35, 21.15, 2.7, 6.3, OCHRE, 4, light=True)
# The fork street: a narrow timber gallery over it where the shed slot
# meets the north street. The R1 lane runs on under it at eye height to
# the rick, but the Wehrgang no longer looks 70 m over the fork down to
# the R1 head: it covers the R4 foot and the north street.
overbau(-5.65, 6.9, 11.0, 12.8, 2.7, 5.9, CHALK, 1, light=True)
# L3, the second way onto B from the east street: a 4.5 m ladder up the
# terrace wall at the street's dead north end, behind the stand and the
# rick, through a gap in the terrace parapet. Its head is in view of the
# winery's south door and the terrace's west half.
wall_ladder(30.0 - 0.06, 13.4, MID, HIGH - MID, (-1, 0))
# Closed market stands screen the square’s last long
# lines (65-83 m) running out through its side streets.
stand(-52.2, -6.0, 90, 0x526F83, L=4.2, D=1.3, H=3.4)
stand(-58.0, 16.8, 90, 0x906839, L=4.4, D=1.3, H=2.2)
stand(-45.0, 17.0, 60, 0x5D7551, canvas=True, L=3.4, D=1.3, H=2.2)
stand(-55.5, -26.0, 0, 0x9F5446, L=5.4, D=1.3, H=2.2)
woodpile(-2.8, 13.4, MID, 0, 5.4)
stand(-51.0, 6.0, 75, 0x74815D, canvas=True, L=3.4, D=1.3, H=2.2)
stand(-33.0, 7.0, 90, 0x956A47, L=3.6, D=1.3, H=2.2)
# The fork street: two piles across its middle, so the square no longer
# sees down it into the plaza (75-78 m).
woodpile(-3.0, -4.0, MID, 90, 3.0)
woodpile(-16.0, 0.0, MID, 90, 3.4)
# The town hall's bar: a tall dresser on the counter facing the east door.
# The A lane from the west square ends at it (~25 m) instead of running on
# through both doors and down the A street (70 m).
fbox(th, "wood", 6.75, 1.75, -1.5, 0.35, 1.3, 2.8, 0x6A4426, "planks")
# The east quay: a tall open boathouse on the river edge off the inn. The
# terrace's east end no longer looks 104 m down the quay to the lake, nor
# the R3 head 81 m across the lane to it.
shed(72.0, -21.0, 90, 4.0, 3.4, 5.5, 0x7E6448, ROOF_OLD, front_open=True)
# A net loft off the house at (48, -50): it shuts the
# quay's long diagonal from the promenade's east end to the plaza (93 m),
# leaving a 10 m quay passage to its east.
shed(59.1, -43.0, 0, 9.0, 4.0, 4.4, 0x7E6448, ROOF_OLD, front_open=True)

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
        h = MID - 0.6 + smoothstep(-HALF - 50, -HALF - 95, u) * (20.0 + 1.5 * h)
        # (Round 10) The bank climbs to within a few centimetres of the mid
        # tier's edge (which runs on 6 m under it), so the town meets the
        # meadow without a shadowed step along its whole west side.
        if -40.0 < v:
            h += 0.56 * smoothstep(-HALF - 18.0, -HALF - 7.0, u) * smoothstep(-44.0, -38.0, v)
    # East: a river gorge, and wooded slopes on the far bank.
    if u > HALF:
        d = u - river_u(v)
        bank = LOW - 0.6 if d < 0 else LOW + 2 + smoothstep(8, 40, d) * (14.0 + h)
        bed = LOW - 6.0
        h_e = bed + (bank - bed) * smoothstep(5.0, 14.0, abs(d))
        if v > HALF:
            h_e = max(h_e, HIGH - 1 + 30.0 * smoothstep(HALF + 2, HALF + 40, v) * smoothstep(5, 30, abs(d)))
        h = h_e
    # South: the lake, closed by a wooded far shore about 90 m out. A quay
    # wall drops straight into deep water under the promenade, the far
    # side shelves up through reeds, and the ridge crests well inside the
    # terrain so the skyline is the hill and never the heightfield's edge.
    if v < -HALF:
        lake = LOW - 7.0
        d = shore_v(u) - v  # metres past the far waterline
        if d < 0:
            # Deep off the quay wall, shelving up to the far waterline
            # instead of standing there as a drowned cliff.
            h_s = lake + (WATER_Y - 0.35 - lake) * smoothstep(-26.0, 0.0, d)
        else:
            crest = 24.0 + 9.0 * math.sin(u / 41.0 + 0.7) + 5.0 * math.sin(u / 13.0) + 0.8 * h
            h_s = (WATER_Y - 0.35 + 0.9 * smoothstep(0.0, 9.0, d)
                   + crest * smoothstep(12.0, 52.0, d) - 0.2 * crest * smoothstep(58.0, 78.0, d))
            for (pu, pv, pr, py) in HAMLET_PADS:
                k = smoothstep(pr + 7.0, pr, math.hypot(u - pu, v - pv))
                h_s += (py - h_s) * k
        if u < -HALF:
            # The west bank shelves down to the water instead of ending in a cliff.
            h = h + (h_s - h) * smoothstep(-HALF + 1, -HALF - 18, v)
        elif u > HALF:
            # The river's banks run on past the town and slope down into
            # the lake along a wandering line, not a ruled step.
            wob = 3.0 * math.sin(u / 7.0) + 1.5 * math.sin(u / 2.9 + 1.3)
            h = h + (min(h, h_s) - h) * smoothstep(-HALF - 1.0 + wob, -HALF - 11.0 + wob, v)
        else:
            h = h_s
    return h


def shore_v(u):
    """Plan v of the lake's far waterline."""
    return -HALF - 90.0 + 9.0 * math.sin(u / 37.0 + 1.1) + 4.0 * math.sin(u / 13.0)


# Terraces for the far-shore hamlet: plan centre, radius and level.
HAMLET = [(-22, 14, 0, 11, 8, 7.5, CREAM, 1.2), (-7, 13, 90, 10, 8, 8.0, ROSE, 1.2),
          (9, 15, 0, 12, 8, 7.5, OCHRE, 1.4), (24, 17, 90, 9, 7, 7.0, SKY, 1.8),
          (-15, 27, 0, 10, 8, 8.0, APRICOT, 3.2), (5, 29, 90, 11, 8, 8.0, SAGE, 3.8)]
# Drawn taller than street scale: across 90 m of water the houses read
# as a village at the right size against the hill instead of cut-outs.
HAMLET = [(u, off, phi, L * 1.0, D * 1.0, H * 1.0, c, lvl) for (u, off, phi, L, D, H, c, lvl) in HAMLET]
HAMLET_CHURCH = (-4.0, 41.0, 6.4)
HAMLET_PADS = [(u, shore_v(u) - off, max(L, D) * 0.62, WATER_Y + lvl) for (u, off, _p, L, D, _h, _c, lvl) in HAMLET]
HAMLET_PADS.append((HAMLET_CHURCH[0], shore_v(HAMLET_CHURCH[0]) - HAMLET_CHURCH[1], 6.5, WATER_Y + HAMLET_CHURCH[2]))


# One continuous surface across the river mouth and lake. The ground
# outside those two channels is above the waterline and hides the sheet.
# The sheet is opaque: a translucent sheet let the screen-space shading of
# the bed below print the banks and shelves on the surface as humps and
# steps. Deep lake water reads dark and green, its colour from the sky.
pdeco("box", 0, 0, WATER_Y, 2 * EDGE, 0.04, 2 * EDGE,
      0x2C4846, 0.13, 0.0, texture="pool", period=7.9)

# The lake quay: a dressed-stone face from the promenade down into deep
# water, a darker wet band and weed at the waterline, a projecting coping
# and mooring rings, so the cobbles no longer end as a slab over the lake.
qv = -HALF - 1.0
# The wall was built and rebuilt in lengths: each has settled and bellied
# out on its own, so the quay line wanders by a hand or two and the coping
# steps from length to length instead of running one ruled edge for 160 m.
_qk = 0
_qu = -HALF - 6.0
QUAY = []  # (u0, u1, out, yaw) per length, for the bollards and slips
while _qu < HALF + 6.0 - 0.1:
    _ql = min(7.0 + 5.0 * abs(hash1(_qk, 61.0)), HALF + 6.0 - _qu)
    if HALF + 6.0 - _qu - _ql < 3.0:
        _ql = HALF + 6.0 - _qu
    um = _qu + _ql / 2
    # Most lengths stand a hand or two proud of the next; every few a
    # rebuilt length or an old landing juts a metre or more into the lake,
    # so the waterline steps in and out instead of running one ruled edge.
    jut = abs(hash1(_qk, 62.0))
    out = 0.15 + 0.5 * jut if _qk % 4 != 2 else 1.1 + 0.5 * jut
    if any(_qu - 2.0 < x_ < _qu + _ql + 2.0 for x_ in (-52.5, -41.0, 12.0, 27.0, 44.0)):
        out = 0.12 + 0.1 * jut  # the slips, water steps and landing stage keep to the old line
    yw = 0.03 * hash1(_qk, 63.0)
    sag = 0.05 * hash1(_qk, 64.0)
    QUAY.append((_qu, _qu + _ql, out, yw))
    deep = 0.9 + out  # the wall's back runs 0.3 m into the promenade's own slab
    # Weathered, darker stone than the town's walls: a lake wall is never
    # bright, and its reflection must not lay a pale band along the water.
    pdeco("box", um, qv + 0.3 - deep / 2, (LOW + WATER_Y - 2.5) / 2, _ql + 0.02, LOW - WATER_Y + 2.5, deep,
          shade(0x9A9282, 0.8 + 0.2 * abs(hash1(_qk, 65.0))), 0.95, texture=RUBBLE, rot=yaw_q(yw))
    # Green slime and weed at the waterline, a dark wet band over it where
    # the swell slaps, and the dry stone above.
    pdeco("box", um, qv - 0.62 - out, WATER_Y + 0.38 + 0.08 * hash1(_qk, 66.0), _ql + 0.03,
          0.95 + 0.25 * abs(hash1(_qk, 67.0)), 0.05, 0x3E4A30, 0.8, texture="sandstone", period=2.4, rot=yaw_q(yw))
    pdeco("box", um, qv - 0.63 - out, WATER_Y + 1.12 + 0.06 * hash1(_qk, 69.0), _ql + 0.03, 0.45, 0.04, 0x4A463A,
          0.75, texture="concrete", period=3.0, opacity=0.7, rot=yaw_q(yw))
    pdeco("box", um, qv - 0.35 - out / 2 + 0.15, LOW - 0.08 + sag, _ql - 0.015, 0.18, 0.8 + out + 0.3,
          shade(STONE_DARK, 0.86 + 0.14 * abs(hash1(_qk, 68.0))), 0.9, texture="paving", rot=yaw_q(yw))
    _qu += _ql
    _qk += 1


def quay_out(u):
    """How far the quay length at plan u stands proud of the old line."""
    for (u0_, u1_, out_, yw_) in QUAY:
        if u0_ <= u < u1_:
            return out_
    return 0.0


# Squat sandstone bollards along the coping, each worn to a waist by the
# ropes, at the lengths' midpoints clear of the steps and the slip.
for k, (u0_, u1_, out_, yw_) in enumerate(QUAY):
    um_ = (u0_ + u1_) / 2 + 1.3 * hash1(k, 91.0)
    if any(abs(um_ - x_) < 3.5 for x_ in (-52.5, -41.0, 12.0, 27.0, 44.0)) or abs(um_) > HALF + 4:
        continue
    bv_ = qv - 0.45 - out_
    pdeco("rounded_cylinder", um_, bv_, LOW + 0.26, 0.34, 0.52, 0.34, shade(0xA8A498, 0.88 + 0.1 * hash1(k, 92.0)),
          0.95, texture="paving", period=0.5, rot=axis_q((1, 0, 0), 0.04 * hash1(k, 93.0)))
    pdeco("cylinder", um_, bv_, LOW + 0.3, 0.3, 0.12, 0.3, 0x5E5A50, 0.95, texture="paving", period=0.4)
# The river quay: the promenade's east end and the river lane stand over
# the river mouth on a battered sandstone wall down into the water, wet and
# weedy at the waterline, in settled lengths (visual only; the lane and
# promenade beyond the bounds are scenery).
_qv = -HALF - 1.6
_qk = 0
while _qv < -3.2:
    _ql = min(5.5 + 2.5 * abs(hash1(_qk, 71.0)), -3.2 - _qv)
    vm = _qv + _ql / 2
    out = 0.12 * abs(hash1(_qk, 72.0))
    yw = 0.006 * hash1(_qk, 73.0)
    batter = ROT_Z(0.035)  # leans back into the bank
    pdeco("box", HALF + 6.3 + out / 2, vm, (LOW + WATER_Y - 2.0) / 2, 0.7 + out, LOW - WATER_Y + 2.0, _ql + 0.02,
          shade(0x958C7C, 0.9 + 0.12 * abs(hash1(_qk, 74.0))), 0.95, texture="sandstone", period=2.2,
          rot=q_mul(yaw_q(yw), batter))
    pdeco("box", HALF + 6.67 + out, vm, WATER_Y + 0.4 + 0.1 * hash1(_qk, 75.0), 0.05, 0.9 + 0.3 * abs(hash1(_qk, 76.0)),
          _ql + 0.03, 0x4A5240, 0.85, texture="sandstone", period=2.4, rot=yaw_q(yw))
    pdeco("box", HALF + 6.3 + out / 2, vm, LOW - 0.08 + 0.03 * hash1(_qk, 77.0), 0.9 + out, 0.18, _ql - 0.015,
          shade(STONE_DARK, 0.92 + 0.1 * abs(hash1(_qk, 78.0))), 0.9, texture="paving", rot=yaw_q(yw))
    _qv += _ql
    _qk += 1
# A cobbled slipway runs down the quay into the lake west of the boat
# shed, and a timber landing stage stands out on piles further east: the
# promenade's edge is a working waterfront, not one ruled line.
for (su, sw) in ((-52.5, 3.2), (44.0, 2.6)):
    sl = 6.5
    ang = math.atan2(LOW - WATER_Y + 0.6, sl)
    pdeco("box", su, qv - 0.6 - sl / 2, (LOW + WATER_Y - 0.6) / 2 - 0.12, sw, 0.3, math.hypot(sl, LOW - WATER_Y + 0.6),
          0x9A8C78, 0.92, texture="cobblestone", period=1.6, rot=ROT_Z(-ang))
    for side in (-1, 1):
        pdeco("box", su + side * (sw / 2 + 0.2), qv - 0.6 - sl / 2, (LOW + WATER_Y - 0.6) / 2 + 0.05, 0.4, 0.7,
              math.hypot(sl, LOW - WATER_Y + 0.6), 0xA0968A, 0.93, texture="sandstone", period=2.0, rot=ROT_Z(-ang))
    pdeco("box", su, qv - 0.6 - sl * 0.72, WATER_Y + 0.01, sw + 0.6, 0.02, sl * 0.5, 0x3A4A30, 0.9, opacity=0.55)
    if su > 0:
        continue  # the second slip lies empty
    bx_, bz_ = W(su + 0.4, qv - 3.0)
    deco("sphere", (bx_, WATER_Y + 0.55, bz_), (1.2, 0.5, 3.9), 0x6E5038, 0.8, rot=yaw_q(0.12), texture="planks")
_ls_u, _ls_v = 27.0, qv - 0.6
for k in range(4):  # the stage: four bays of grey, sun-split boards on oak piles
    v_ = _ls_v - 0.9 - 1.8 * k
    pdeco("box", _ls_u + 0.03 * hash1(k, 81.0), v_, LOW - 0.35 + 0.02 * hash1(k, 82.0), 2.6, 0.1, 1.82, 0x9A8E7E,
          0.9, texture="planks", period=1.3, rot=yaw_q(0.01 * hash1(k, 83.0)))
    for side in (-1, 1):
        pdeco("cylinder", _ls_u + side * 1.18, v_ - 0.85, (LOW - 0.4 + WATER_Y - 1.0) / 2, 0.24,
              LOW - 0.4 - WATER_Y + 1.0, 0.24, 0x5E4E3C, 0.95, texture="wood", period=1.0,
              rot=axis_q((1, 0, 0), 0.03 * hash1(k, side)))
pdeco("cylinder", _ls_u, _ls_v - 7.9, WATER_Y + 0.12, 3.4, 0.3, 0.5, 0x2E3424, 0.98, opacity=0.6)
# Deep, still water in the lee of the quay: darker and less glassy in
# three soft steps, so the wall's mirror image does not lay a hard-edged
# pale band along the promenade.
for k, (w_, op) in enumerate(((2.0, 0.42), (4.0, 0.28), (6.5, 0.16))):
    pdeco("box", 0, qv - 0.65 - w_ / 2, WATER_Y + 0.025 + 0.004 * k, 2 * HALF + 12, 0.01, w_, 0x23403F, 0.5,
          opacity=op)
for k in range(9):
    u = -60 + k * 15
    pdeco("cylinder", u, qv - 0.62 - quay_out(u) - 0.06, LOW - 0.8, 0.32, 0.05, 0.32, IRON, 0.5, 0.7,
          rot=axis_q((1, 0, 0), math.pi / 2))
# Timber mooring piles off the quay, leaning and weed-dark at the water,
# with iron caps; and two flights of water steps down the wall face.
for k in range(11):
    u = -66.0 + k * 13.0 + 2.5 * hash1(k, 21.0)
    if 20 < u < 34:
        continue
    pv = qv - 1.25 - quay_out(u) - 0.3 * abs(hash1(k, 22.0))
    top = LOW + 0.35 + 0.3 * hash1(k, 23.0)
    bot = WATER_Y - 1.2
    lean = q_mul(axis_q((1, 0, 0), 0.05 * hash1(k, 24.0)), axis_q((0, 0, 1), 0.06 * hash1(k, 25.0)))
    pdeco("cylinder", u, pv, (top + bot) / 2, 0.3, top - bot, 0.3, 0x6E5A44, 0.95, texture="wood", period=1.1,
          rot=lean)
    pdeco("cylinder", u, pv, WATER_Y + 0.15, 0.32, 0.5, 0.32, 0x2E3424, 0.98, rot=lean, opacity=0.8)
    pdeco("cylinder", u, pv, top + 0.02, 0.33, 0.05, 0.33, IRON, 0.6, 0.5, rot=lean)
for (su0, sdir) in ((-41.0, 1), (12.0, -1)):
    n = 7
    for i in range(n):
        y_top = LOW - 0.08 - i * (LOW - 0.08 - WATER_Y + 0.25) / n
        uu = su0 + sdir * (i * 0.34 + 0.17)
        pdeco("box", uu, qv - 0.6 - 0.55, (y_top + WATER_Y - 1.0) / 2, 0.36, y_top - WATER_Y + 1.0, 1.1,
              shade(0x8E8676, 0.9 + 0.1 * abs(hash1(i, su0))), 0.95, texture="paving", period=1.6)
        pdeco("box", uu + sdir * 0.15, qv - 0.6 - 0.55, y_top - 0.02, 0.08, 0.05, 1.12, 0xB2AA98, 0.9,
              texture="paving", period=1.2)
    pdeco("box", su0 + sdir * 1.2, qv - 0.6 - 1.13, WATER_Y + 0.2, n * 0.34 + 0.4, 0.6, 0.06, 0x3A4230, 0.95,
          opacity=0.7)  # weed at the waterline
    for i in range(3):  # an iron handrail down the wall
        pdeco("box", su0 + sdir * (i * 1.1 + 0.2), qv - 0.65, LOW + 0.3 - i * 0.55, 0.03, 0.04, 0.12, IRON,
              0.6, 0.5)
    rl = math.hypot(n * 0.34, LOW - WATER_Y)
    pdeco("box", su0 + sdir * n * 0.17, qv - 0.72, (LOW + WATER_Y) / 2 + 0.55, rl, 0.035, 0.035, IRON, 0.6, 0.5,
          rot=axis_q((1, 0, 0), sdir * math.atan2(LOW - WATER_Y, n * 0.34)))
# A narrow riverside garden beyond the quay rail breaks up the exposed
# edge of the cobbled platform. Leave the broken bridge approach open.
for u in (75.35, 80.4):
    pdeco("box", u, -21.7, LOW + 0.13, 0.38, 0.34, 36.2, STONE_DARK, texture="sandstone")
pdeco("box", 77.9, -21.7, LOW + 0.07, 4.9, 0.19, 36.2, 0x918953, texture="soil")
for k in range(72):
    v = -39.35 + k * 0.49
    u = 76.1 + (k * 7 % 13) * 0.28
    x, z = W(u, v)
    model(("fern02", "shrub02", "shrub04", "privet")[k % 4], (x, LOW + 0.12, z), 0.61 + 0.11 * (k % 5), k)
    if k % 8 == 0:
        pdeco("box", 75.72, v, LOW + 0.51, 0.015, 0.68, 1.24, 0xFFFFFF, texture="geranium")
        x, z = W(75.88, v)
        model("shrub04", (x, LOW + 0.13, z), 0.72, k)

# Mossy boulders breaking the river's surface, as in the reference stream.
for k, (dv, du, s) in enumerate(((-52, -3.0, 1.6), (-31, 2.5, 1.2), (-12, -4.0, 1.4), (22, 3.5, 1.7),
                                 (38, -2.0, 1.1), (55, 1.5, 1.5))):
    u = river_u(dv) + du
    pdeco("sphere", u, dv, WATER_Y + 0.1, s * 1.4, s * 0.8, s, 0x8E9078, 0.95, texture="sandstone",
          rot=yaw_q(k * 1.1))
# A broken, rocky waterline instead of a ruled edge: tumbled boulders
# along the far shore of the lake and down the east bank of the river
# mouth, each with a darker wet foot and a mossy crown.
def boulder(u, v, y, s, k, wet=False):
    """A tumbled, weathered rock bedded into the bank at the waterline."""
    x, z = W(u, v)
    sc = 4.0 * s * (0.75 + 0.25 * abs(hash1(u, k)))  # rock.glb is a 0.3 m stone
    top = y - 0.1 * sc + 0.13 * sc
    if WATER_Y - 0.1 < top < WATER_Y + 0.45:
        if sc > 5.0:
            return  # a big flat slab awash reads as a floating log
        y += WATER_Y + 0.45 - top  # a sliver awash reads as a floating log: show its shoulder
    scenery.append({"name": "rock", "pos": [r4(x), r4(y - 0.1 * sc), r4(z)],
                    "rot": q_mul(yaw_q(k * 1.7), axis_q((1, 0, 0), 0.25 * hash1(k, 5.0))), "scale": [r4(sc)] * 3})
    if wet and y - 0.1 * sc < WATER_Y + 0.05:
        # Bedded in the water: a dark wet collar where the stone goes under
        # and a broken lip of foam on its upstream side.
        r_ = 0.2 * sc
        deco("cylinder", (x, WATER_Y + 0.03, z), (r_ * 2.0, 0.012, r_ * 1.7), 0x1E2A26, 0.6,
             rot=yaw_q(k * 1.7), opacity=0.4)
        fx_, fz_ = W(u - 0.5 * r_, v + 0.3 * r_)
        deco("box", (fx_, WATER_Y + 0.036, fz_), (r_ * 1.4, 0.01, r_ * 0.35), 0xB8C4BE, 0.7,
             rot=yaw_q(k * 1.7 + 0.6), opacity=0.16)


# The town's west edge meets the meadow in a ragged fringe of tall
# grass, bushes and fern instead of a ruled line, and the bank at the
# quay's west end is bedded with fallen stones.
for k in range(40):
    v = -HALF + 1.0 + k * 1.9 + 0.6 * hash1(k, 81.0)
    u = -HALF - 1.3 - 2.0 * abs(hash1(k, 82.0))
    kind = ("tall_grass", "bush", "tall_grass", "fern", "shrub", "grass")[k % 6]
    x, z = W(u, v)
    scenery.append({"name": kind, "pos": [r4(x), r4(height(u, v) - 0.05), r4(z)], "rot": yaw_q(k * 2.3),
                    "scale": [r4(0.8 + 0.5 * abs(hash1(k, 83.0)))] * 3})
# Outside the paving the meadow is let grow rank against the town's edge,
# in clumps of uneven depth, so from the hill and the lake the west side
# is a soft green margin rather than a ruled cut.
for k in range(56):
    v = -39.0 + k * 1.5 + 0.7 * hash1(k, 181.0)
    u = -HALF - 6.4 - 2.6 * abs(hash1(k, 182.0)) ** 1.5
    kind = ("bush", "tall_grass", "shrub", "tall_grass", "bush", "fern", "grass")[k % 7]
    x, z = W(u, v)
    scenery.append({"name": kind, "pos": [r4(x), r4(height(u, v) - 0.08), r4(z)], "rot": yaw_q(k * 1.9),
                    "scale": [r4(0.9 + 0.9 * abs(hash1(k, 183.0)))] * 3})
for k in range(6):
    u = -HALF - 1.5 - 2.0 * k
    bv = -HALF - 1.6 - 0.8 * abs(hash1(k, 84.0))
    boulder(u, bv, max(WATER_Y - 0.15, height(u, bv) - 0.1), 0.7 + 0.4 * abs(hash1(k, 85.0)), k + 90)
# Find the real waterline on a 2 m grid south of the quay and keep
# every few metres of it.
_shore = []
for i in range(-80, 101):
    for j in range(-110, -37):
        u, v = i * 2.0, j * 2.0
        if max(abs(u), abs(v)) <= HALF + 3 or height(u, v) >= WATER_Y - 0.1:
            continue
        if any(height(u + du, v + dv) >= WATER_Y + 0.05 for du, dv in ((2, 0), (-2, 0), (0, 2), (0, -2))):
            if all(math.hypot(u - pu, v - pv) > 6.5 for pu, pv in _shore):
                _shore.append((u, v))
# Stone fallen from the quay lies in heaps at its foot, with reed and
# sedge rooted in the silt between: the waterline wanders in and out
# instead of running ruled along the town's edge.
_u = -HALF - 4.0
_k = 0
while _u < HALF + 4.0:
    _u += 3.0 + 7.0 * abs(hash1(_k, 401.0))
    _k += 1
    if any(abs(_u - x_) < 3.0 for x_ in (-52.5, -41.0, 12.0, 27.0, 44.0)):
        continue  # the slips, the steps and the landing stage
    _qo = quay_out(_u)
    heap = 1 + int(abs(hash1(_k, 402.0)) * 3)
    for j in range(heap):
        boulder(_u + 1.1 * j + 0.4 * hash1(_k, j, 403.0), qv - 1.0 - _qo - 0.9 * abs(hash1(_k, j, 404.0)), WATER_Y - 0.15,
                0.45 + 0.45 * abs(hash1(_k, j, 405.0)), 500 + 7 * _k + j)
    if hash1(_k, 406.0) > -0.6:
        # A reed bank rooted in the silt at the wall's foot.
        for j in range(3 + int(abs(hash1(_k, 407.0)) * 5)):
            x, z = W(_u - 1.8 + 0.55 * j + 0.3 * hash1(_k, j, 408.0),
                     qv - 0.75 - _qo - 0.9 * abs(hash1(_k, j, 409.0)))
            scenery.append({"name": "tall_grass", "pos": [r4(x), r4(WATER_Y - 0.1), r4(z)], "rot": yaw_q(_k * 1.3 + j),
                            "scale": [r4(1.0 + 0.5 * abs(hash1(_k, j, 410.0)))] * 3})
_v = -HALF - 1.0
_k = 0
while _v < -6.0:  # and along the river quay's foot
    _v += 4.0 + 6.0 * abs(hash1(_k, 411.0))
    _k += 1
    for j in range(1 + int(abs(hash1(_k, 412.0)) * 2)):
        boulder(HALF + 7.4 + 0.8 * abs(hash1(_k, j, 413.0)), _v + 1.0 * j, WATER_Y - 0.15,
                0.45 + 0.4 * abs(hash1(_k, j, 414.0)), 700 + 5 * _k + j)
# The gravel spit at the river mouth is grown over with reed and sedge,
# with a stone or two, so it reads as a bank and not a lawn afloat.
for k in range(42):
    u = 73.6 + 0.85 * (k % 6) + 0.35 * hash1(k, 301.0)
    v = -76.4 - 0.8 * (k // 6) + 0.3 * hash1(k, 302.0)
    if height(u, v) < WATER_Y - 0.2:
        continue
    x, z = W(u, v)
    # Reed and sedge only: broad fern leaves would float over the water.
    scenery.append({"name": "tall_grass",
                    "pos": [r4(x), r4(max(WATER_Y, height(u, v)) - 0.05), r4(z)], "rot": yaw_q(k * 2.1),
                    "scale": [r4(1.0 + 0.6 * abs(hash1(k, 303.0)))] * 3})
for k, (u, v) in enumerate(_shore[:70]):
    boulder(u + 0.8 * hash1(k, 1.0), v + 0.8 * hash1(k, 2.0), WATER_Y - 0.1, 1.4 + 1.4 * abs(hash1(k, 3.0)), k)
for k in range(10):  # rubble shed off the quay's east end into the river mouth
    u = HALF + 2.0 + 1.8 * k + hash1(k, 7.0)
    bv = -HALF - 2.2 - 1.2 * abs(hash1(k, 8.0))
    boulder(u, bv, max(WATER_Y - 0.15, height(u, bv) - 0.1), 0.6 + 0.5 * abs(hash1(k, 9.0)), k + 70, wet=True)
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
    hf = house(u, v, phi, L, D, H, c, height(u, v) + 0.3, timbered=False, chimney=False, detail=False)
    # Farmhouses, not blank boxes: a pair of dark upper windows on the face
    # that looks back over the river, and an orchard half screening the
    # ground storey, so they sit in the forest shot as lived-in steadings.
    normal = "-a" if phi == 0 else "-b"
    for s in (-1, 1):
        if phi == 0:
            window_deco(hf, -L / 2, 5.6, s * D / 4, normal, w=0.9, h=1.2, sill=False)
        else:
            window_deco(hf, s * L / 4, 5.6, -D / 2, normal, w=0.9, h=1.2, sill=False)
    for k in range(5):
        tu = u - L / 2 - 4.0 - 2.2 * (k % 2)
        tv = v + (k - 2) * 3.4
        tree(tu, tv, height(tu, tv) - 0.3, "birch" if k % 2 else "pine", 0.8 + 0.07 * k, k + int(v))
# A fishing hamlet on the far shore of the lake: a church tower for the
# skyline, roofs stepping up from the water on their own terraces and a
# jetty, so the view south ends in a place rather than a wall of trees.
for (u, off, phi, L, D, H, c, lvl) in HAMLET:
    v = shore_v(u) - off
    house(u, v, phi, L, D, H, c, WATER_Y + lvl, timbered=(c in (CREAM, OCHRE, SAGE)), chimney=True,
          shutter=SHUTTERS[int(abs(u)) % 4], far=True)
ch_u, ch_v = HAMLET_CHURCH[0], shore_v(HAMLET_CHURCH[0]) - HAMLET_CHURCH[1]
ch_y = WATER_Y + HAMLET_CHURCH[2]
house(ch_u + 8.5, ch_v, 0, 13, 8, 8.5, 0xEDE3D0, ch_y, roof=ROOF_OLD, timbered=False, chimney=False, jetty=False)
ch = Frame(ch_u, ch_v, 0, ch_y)
fdeco(ch, "box", 0, 7.5, 0, 5.2, 15.0, 5.2, 0xEDE3D0, texture="limewash")
fdeco(ch, "box", 0, 0.6, 0, 5.5, 1.2, 5.5, STONE_DARK, texture="sandstone")
for y in (5.2, 10.4):
    fdeco(ch, "box", 0, y, 0, 5.36, 0.22, 5.36, STONE, texture="sandstone")
for (a, b, sa, sb) in ((0, -2.62, 0.9, 0.06), (2.62, 0, 0.06, 0.9), (0, 2.62, 0.9, 0.06), (-2.62, 0, 0.06, 0.9)):
    fdeco(ch, "box", a, 12.8, b, sa, 1.8, sb, 0x2B2620)
fdeco(ch, "box", 0, 15.3, 0, 5.7, 0.6, 5.7, STONE_DARK, texture="sandstone")
fdeco(ch, "sphere", 0, 17.4, 0, 4.4, 3.6, 4.4, 0x4D5B57, 0.55, 0.35)  # copper onion
fdeco(ch, "cylinder", 0, 19.6, 0, 1.1, 1.4, 1.1, 0x4D5B57, 0.55, 0.35)
fdeco(ch, "cone", 0, 22.5, 0, 1.6, 4.6, 1.6, 0x4D5B57, 0.55, 0.35)
fdeco(ch, "sphere", 0, 24.95, 0, 0.32, 0.32, 0.32, 0xC9A55A, 0.35, 0.8)
for k in range(6):
    v = shore_v(9) + 1.2 - k * 2.4
    pdeco("box", 9, v, WATER_Y + 0.55, 2.2, 0.12, 2.3, 0x8A6E52, texture="planks")
    for side in (-1, 1):
        pdeco("cylinder", 9 + side * 1.0, v, WATER_Y - 0.3, 0.18, 1.8, 0.18, 0x5E4A38, texture="wood")
# Two rowing boats drawn up at the jetty.
for (bu, dv, yaw) in ((11.6, -3.0, 0.15), (6.6, -6.0, -0.2)):
    bx, bz = W(bu, shore_v(9) + dv)
    deco("sphere", (bx, WATER_Y + 0.12, bz), (1.3, 0.55, 4.2), 0x6E5038, 0.8, rot=yaw_q(math.pi / 2 + yaw),
         texture="planks")
# The castle on the hill above the cliffs: two round flanking towers in
# weathered sandstone under steep slate cones, a tall gabled keep between
# them and a crenellated curtain wall stepping over the hill between.
CASTLE_STONE = 0xCDBC9E
CASTLE = [(-30, 118, 9, 22), (10, 122, 12, 28), (46, 116, 9, 20)]


def castle_tower(cf, s, h, seed):
    r = s / 2
    fdeco(cf, "cylinder", 0, 1.5, 0, s + 1.4, 3.0, s + 1.4, shade(CASTLE_STONE, 0.82), 0.95,
          texture="sandstone", period=3.2)  # a battered, darker footing
    fdeco(cf, "cylinder", 0, h / 2, 0, s, h, s, CASTLE_STONE, 0.95, texture="sandstone", period=3.4)
    fdeco(cf, "cylinder", 0, h * 0.62, 0, s + 0.3, 0.35, s + 0.3, shade(CASTLE_STONE, 1.08), 0.9,
          texture="sandstone", period=1.5)
    # The corbelled wall-walk, its parapet and the merlons on top.
    fdeco(cf, "cylinder", 0, h - 0.4, 0, s + 0.6, 0.6, s + 0.6, shade(CASTLE_STONE, 0.9), 0.95,
          texture="sandstone", period=1.5)
    fdeco(cf, "cylinder", 0, h + 0.7, 0, s + 1.0, 1.6, s + 1.0, CASTLE_STONE, 0.95, texture="sandstone",
          period=2.6)
    for k in range(10):
        ang = (k + 0.5) * 2 * math.pi / 10
        a, b = math.cos(ang) * (r + 0.3), math.sin(ang) * (r + 0.3)
        fdeco(cf, "box", a, h + 2.05, b, 0.9, 1.1, 1.3, CASTLE_STONE, 0.95, local=yaw_q(-ang),
              texture="sandstone", period=1.6)
    # Arrow slits up the shaft.
    for k in range(4):
        ang = k * math.pi / 2 + 0.6 * seed
        a, b = math.cos(ang) * (r + 0.01), math.sin(ang) * (r + 0.01)
        fdeco(cf, "box", a, h * (0.35 + 0.12 * (k % 3)), b, 0.25, 1.5, 0.25, 0x2A2622, 0.9)
    # A steep slate cone set in behind the parapet, with an iron finial.
    ch = s * 1.25
    fdeco(cf, "cone", 0, h + 1.2 + ch / 2, 0, s - 0.2, ch, s - 0.2, 0x5E5A5C, 0.75, texture="roof_tile",
          period=1.6)
    fdeco(cf, "cylinder", 0, h + 1.2 + ch + 0.6, 0, 0.08, 1.4, 0.08, IRON, 0.5, 0.6)
    fdeco(cf, "sphere", 0, h + 1.2 + ch + 0.5, 0, 0.3, 0.3, 0.3, 0xB89048, 0.45, 0.6)


for i, (u, v, s, h) in enumerate(CASTLE):
    cf = Frame(u, v, 0, height(u, v) - 1)
    if i != 1:
        # The roof proxy the old square tower carried (backdrop collision).
        sq = (s + 0.4) / math.sqrt(2)
        fsolid(cf, "roof", 0, h, 0, s + 0.4, sq, sq, ROT_X(math.pi / 4))
        castle_tower(cf, s, h, i)
        continue
    # The keep: a tall square Palas with corner quoins, a string course,
    # a few small windows and a steep slate gable roof.
    fdeco(cf, "box", 0, h / 2, 0, s, h, s, CASTLE_STONE, 0.95, texture="sandstone", period=3.4)
    fdeco(cf, "box", 0, 1.5, 0, s + 1.2, 3.0, s + 1.2, shade(CASTLE_STONE, 0.82), 0.95, texture="sandstone",
          period=3.2)
    for yy in (h * 0.45, h - 0.6):
        fdeco(cf, "box", 0, yy, 0, s + 0.3, 0.35, s + 0.3, shade(CASTLE_STONE, 1.08), 0.9, texture="sandstone",
              period=1.5)
    for sa in (-1, 1):
        for sb in (-1, 1):
            fdeco(cf, "box", sa * (s / 2 - 0.3), h / 2, sb * (s / 2 - 0.3), 0.75, h, 0.75,
                  shade(CASTLE_STONE, 1.1), 0.9, texture="sandstone", period=1.2)
    for side in (-1, 1):
        for k, aa in enumerate((-s / 4, 0.0, s / 4)):
            for yy in (h * 0.6, h * 0.8):
                fdeco(cf, "box", aa, yy, side * (s / 2 + 0.01), 0.7, 1.3 - 0.4 * (k % 2), 0.1, 0x2A2622, 0.9)
    gable_roof(cf, s + 0.4, s + 0.4, h, CASTLE_STONE, 0x5E5A5C, False, overhang=0.4, fascia=False)

# The curtain wall: one length per stretch of hill between the towers,
# its foot buried in the slope, crenellated along the top.
for (u0, v0, s0, _h0), (u1, v1, s1, _h1) in zip(CASTLE, CASTLE[1:]):
    a0, a1 = u0 + s0 / 2, u1 - s1 / 2
    for k in range(3):
        ua, ub = a0 + (a1 - a0) * k / 3, a0 + (a1 - a0) * (k + 1) / 3
        va = v0 + (v1 - v0) * k / 3
        vb = v0 + (v1 - v0) * (k + 1) / 3
        um, vm = (ua + ub) / 2, (va + vb) / 2
        ground = min(height(ua, va), height(ub, vb), height(um, vm))
        top = max(height(ua, va), height(ub, vb), height(um, vm)) + 7.5
        ln = math.hypot(ub - ua, vb - va) + 0.6
        wf = Frame(um, vm, math.degrees(math.atan2(vb - va, ub - ua)), 0)
        fdeco(wf, "box", 0, (ground - 2 + top) / 2, 0, ln, top - ground + 2, 2.6, CASTLE_STONE, 0.95,
              texture="sandstone", period=3.4)
        fdeco(wf, "box", 0, ground + 1.0, 0, ln, 4.0, 3.4, shade(CASTLE_STONE, 0.8), 0.95, texture="sandstone",
              period=3.0)
        nm = int(ln / 2.2)
        for m in range(nm):
            fdeco(wf, "box", -ln / 2 + (m + 0.5) * ln / nm, top + 0.55, 0, 1.1, 1.1, 2.6, CASTLE_STONE, 0.95,
                  texture="sandstone", period=1.6)
# Overlapping stands follow the northern escarpment behind the gate
# and the far ridge seen between the market gables across the river.
for row in (0, 2):
    for i in range(22):
        u = -42 + i * 4.1 + 1.65 * math.sin(i * 5 + row * 2)
        v = 94 + row * 8 + 2.4 * math.cos(i * 3.7 + row)
        scale = 0.88 + 0.38 * math.sin(i * 1.63 + row * 2) + 0.13 * row
        tree(u, v, height(u, v) - 0.48, "pine" if i % 4 == 2 else "fir", scale, 11 * row + i)
for row in (0,):
    for i in range(28):
        v = -63 + i * 4.8 + 1.8 * math.sin(i * 4 + row)
        u = 151 + 12 * row + 3.4 * math.sin(i * 2.7 + row * 4)
        scale = 1.52 + 0.29 * math.cos(i * 0.45) + 0.32 * math.sin(i * 3.2 + row * 1.3)
        tree(u, v, height(u, v) - 0.44, "pine" if i % 3 else "fir", scale, i + 13 * row)
# Forests: firs on the cliffs and the far banks.
rnd = 748
placed = 0
while placed < 560:
    rnd = (rnd * 1103515245 + 12345) % 2 ** 31
    u = -EDGE + 8 + ((rnd >> 8) % 10000) / 10000 * (2 * EDGE - 16)
    rnd = (rnd * 1103515245 + 12345) % 2 ** 31
    v = -EDGE + 8 + ((rnd >> 8) % 10000) / 10000 * (2 * EDGE - 16)
    north = v > HALF + 4 and not (-40 < u < 56 and v > 108)
    east = u > river_u(v) + 10
    south = v < -HALF - 10 and shore_v(u) - v > 5
    west = u < -HALF - 62  # wooded hills behind the old town
    if not (north or east or south or west):
        continue
    if height(u, v) < WATER_Y + 0.9:
        continue  # never in the lake, the river or its shallows
    if any(math.hypot(u - pu, v - pv) < pr + 3.0 for (pu, pv, pr, _y) in HAMLET_PADS):
        continue
    s = 0.9 + ((rnd >> 3) % 100) / 160
    tree(u, v, height(u, v) - 0.2, "fir" if (rnd >> 5) % 3 else "pine", s, rnd % 9)
    placed += 1
# A close-set mixed wood on the far shore of the lake, thinning towards
# the reeds and parting round the hamlet, so the hills read as forest.
rnd = 1748
placed = 0
while placed < 420:
    rnd = (rnd * 1103515245 + 12345) % 2 ** 31
    u = -EDGE + 4 + ((rnd >> 8) % 10000) / 10000 * (2 * EDGE - 8)
    rnd = (rnd * 1103515245 + 12345) % 2 ** 31
    d = 7.0 + ((rnd >> 8) % 10000) / 10000 * 70.0
    v = shore_v(u) - d
    if v < -EDGE + 4 or height(u, v) < WATER_Y + 0.9:
        continue
    if any(math.hypot(u - pu, v - pv) < pr + 4.0 for (pu, pv, pr, _y) in HAMLET_PADS):
        continue
    if d < 14 and (rnd >> 4) % 3:
        continue  # a ragged edge at the shore
    s = 0.85 + ((rnd >> 3) % 100) / 140
    kind = ("fir", "pine", "fir", "birch")[(rnd >> 6) % 4] if d > 14 else "birch"
    tree(u, v, height(u, v) - 0.25, kind, s, rnd % 9)
    placed += 1
# Reeds along the far waterline.
for k in range(150):
    u = -EDGE + 10 + k * (2 * EDGE - 20) / 150 + 1.3 * math.sin(k * 7.1)
    if abs(u - 9) < 4:
        continue  # the jetty
    v = shore_v(u) + 0.6 + 0.9 * math.sin(k * 3.3)
    x, z = W(u, v)
    scenery.append({"name": "tall_grass", "pos": [r4(x), WATER_Y - 0.05, r4(z)], "rot": yaw_q(k * 0.9),
                    "scale": [1.3, 1.5, 1.3]})

# Locate the actual waterline rather than placing trunks in the river.
# The two banks have different slopes, and the river bends at the quay.
for side in (-1, 1):
    for k in range(112):
        v = -71 + k * 1.25
        if abs(v) < 3.6:
            continue
        wet, dry = 0.0, 17.0
        for _ in range(9):
            mid = (wet + dry) / 2
            if height(river_u(v) + side * mid, v) < WATER_Y:
                wet = mid
            else:
                dry = mid
        u = river_u(v) + side * dry
        if u < 81.2:
            continue
        x, z = W(u, v)
        scenery.append({"name": "tall_grass", "pos": [r4(x), WATER_Y - 0.04, r4(z)], "rot": yaw_q(k * 0.9),
                        "scale": [1.2, 1.4, 1.2]})
        inset = u + side * (0.45 + 0.17 * (k % 5))
        x, z = W(inset, v)
        model(("fern02", "shrub02", "privet", "shrub04")[k % 4],
              (x, height(inset, v) - 0.1, z), 0.78 + 0.12 * (k % 5), k)
        if k % 9 == 2:
            bank = u + side * 2.5
            if bank > 81:
                tree(bank, v, height(bank, v) - 0.18, "birch", 0.78 + 0.08 * (k % 4), k)
        if side > 0 and -35 < v < 5 and k % 3 == 0:
            pdeco("sphere", u - 0.42, v, WATER_Y - 0.09, 1.3, 0.8, 2.1, 0xACAA92,
                  texture="sandstone", rot=yaw_q(k * 0.72))

# Warm light in the enterable rooms, so their windows and doorways read from the street.
for f_, a, b in ((th, 0.0, 0.0), (bk, -2.0, 0.0), (inn, 0.0, 0.0), (wc, 0.0, -1.0)):
    # The press room is big and deep: its candles and stove fill it warmer.
    lights.append({"pos": [r4(c) for c in f_.vec(a, 3.0, b)], "color": [1.0, 0.74, 0.46],
                   "intensity": 58000.0 if f_ is wc else 30000.0,
                   "range": 12.0, "radius": 0.1})

# --- Spawns and the day ---------------------------------------------------------------------

# Each spawn faces its way out: plan (du, dv) is yaw atan2(dv, du).
spawns = []
for (u, v, du, dv) in DEF_SPAWNS + ATT_SPAWNS:  # defenders north (Gold, -X), attackers south (Blue, +X)
    x, z = W(u, v)
    spawns.append({"pos": [r4(x), r4(z)], "yaw": r4(math.atan2(dv, du))})

for sg in signs:
    sg["pos"] = [r4(c) for c in sg["pos"]]
    sg["yaw"] = r4(math.atan2(math.sin(sg["yaw"]), math.cos(sg["yaw"])))
for d in doors:
    d["yaw"] = r4(math.atan2(math.sin(d["yaw"]), math.cos(d["yaw"])))

CELL = 2.0
N = int(2 * EDGE / CELL) + 1


def _buried():
    """Indices of decorations sealed inside an opaque skin box or a drawn
    solid: they can never be seen, so they only spend the budget."""
    def corners(pos, size, q):
        return [tuple(p + o for p, o in zip(pos, q_rot(q, (a * size[0], b * size[1], c * size[2]))))
                for a in (-0.5, 0.5) for b in (-0.5, 0.5) for c in (-0.5, 0.5)]
    shells = [(d["pos"], d["size"], d["rot"]) for d in decorations
              if d["shape"] == "box" and d["material"].get("texture") != "pool"
              and d["material"].get("opacity", 1.0) >= 1.0 and max(d["size"]) > 1.5 and min(d["size"]) > 0.3]
    shells += [(s["pos"], s["size"], s["rot"]) for s in solids if not s.get("collision_only")]
    grid = {}
    for k, (pos, size, q) in enumerate(shells):
        cs = corners(pos, size, q)
        for gx in range(int(min(c[0] for c in cs) // 4), int(max(c[0] for c in cs) // 4) + 1):
            for gz in range(int(min(c[2] for c in cs) // 4), int(max(c[2] for c in cs) // 4) + 1):
                grid.setdefault((gx, gz), []).append(k)
    out = set()
    for i, d in enumerate(decorations):
        cs = corners(d["pos"], d["size"], d["rot"])
        for k in grid.get((int(d["pos"][0] // 4), int(d["pos"][2] // 4)), ()):
            pos, size, q = shells[k]
            if pos == d["pos"] and size == d["size"]:
                continue  # a skin over its own solid
            iq = [-q[0], -q[1], -q[2], q[3]]
            if all(all(abs(l) < h / 2 - 0.005 for l, h in zip(q_rot(iq, tuple(a - b for a, b in zip(c, pos))), size))
                   for c in cs):
                out.add(i)
                break
    return out


_gone = _buried()
decorations[:] = [d for i, d in enumerate(decorations) if i not in _gone]



def _notch_at_ladders():
    """A ladder's rails pass a coping or string course through a notch cut
    for them: split any thin axis-aligned course the rails would run through."""
    for lad in ladders:
        lx, ly, lz = lad["pos"]
        nx, nz = lad["normal"]
        rx, rz = -nz, nx  # along the wall
        top = ly + lad["height"] + 0.85
        for d in list(decorations):
            if d["shape"] != "box" or d["rot"] != IDENTITY or d["size"][1] > 0.45:
                continue
            (px, py, pz), (sx, sy, sz) = d["pos"], d["size"]
            if py + sy / 2 < ly or py - sy / 2 > top:
                continue
            along_x = abs(rx) > 0.5
            if (sx if along_x else sz) < 1.2:
                continue
            # The rails' outward extent overlaps the course's depth?
            o, ho = (pz, sz / 2) if along_x else (px, sx / 2)
            lo_ = lz if along_x else lx
            if abs(o - lo_) > ho + 0.03:
                continue
            c, hl = (px, sx / 2) if along_x else (pz, sz / 2)
            lc = lx if along_x else lz
            g0, g1 = lc - 0.33, lc + 0.33
            if not (c - hl < g0 and g1 < c + hl):
                continue
            decorations.remove(d)
            for a0, a1 in ((c - hl, g0), (g1, c + hl)):
                if a1 - a0 < 0.05:
                    continue
                e = json.loads(json.dumps(d))
                m_ = (a0 + a1) / 2
                if along_x:
                    e["pos"][0], e["size"][0] = r4(m_), r4(a1 - a0)
                else:
                    e["pos"][2], e["size"][2] = r4(m_), r4(a1 - a0)
                if "texture_repeats" in e:
                    i_ = 0 if along_x else 2
                    e["texture_repeats"][i_] = r4(max(0.05, d["texture_repeats"][i_] * (a1 - a0) / (2 * hl)))
                decorations.append(e)


_notch_at_ladders()

def _okey(d):
    shape = d["shape"] if isinstance(d["shape"], str) else "x"
    return "%s|%.2f,%.2f,%.2f|%.2f,%.2f,%.2f" % (shape, *d["pos"], *d["size"])


# Parts no player can ever see: a ray survey (scripts/waldau-occluded.txt,
# from standing eyes on a 3 m grid over every floor and up every ladder to
# each part's centre and face centres) found them behind opaque walls,
# roofs and terrace masonry. A part that has since moved or changed size
# no longer matches its key and is kept.
_occ = set(Path("scripts/waldau-occluded.txt").read_text().split("\n")) if Path(
    "scripts/waldau-occluded.txt").exists() else set()
decorations[:] = [d for d in decorations if _okey(d) not in _occ]
heights = []
for row in range(N):
    zz = -EDGE + row * CELL
    for col in range(N):
        xx = -EDGE + col * CELL
        heights.append(round(height(-zz, -xx), 2))

# Every board is signwritten in a vector face, never the blocky pixel
# font: a flowing script over the bakers', cafés' and florists' fronts,
# a shaded serif on every other fascia, plate and board.
for sg in signs:
    sg.setdefault("style", "script" if sg["text"] in ("BAECKEREI", "KAFFEEHAUS", "KONDITOREI", "BLUMEN",
                                                       "WEINSTUBE") else "serif")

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
    # A warm late-day sun low in the plan south-west, raking the market and
    # fork facades as in the Ploenlein reference; cool sky fill in the shade
    # and a golden haze over the hills.
    # Sun strength follows the server's time of day; the sky and haze are
    # a touch greyer so views into the low sun over the lake keep detail.
    "environment": {"fog_color": 0xD9C8B3, "fog_start": 140.0, "fog_end": 620.0,
                    "sun_direction": [0.6, 0.52, 0.62], "sun_color": 0xFFD6A6,
                    "ambient_tint": 0xEFF5FF, "sky_tint": 0xEDE7DA},
    "doors": doors,
    "windows": windows,
    "fountains": fountains,
    "signs": signs,
    "ladders": ladders,
}
assert len(decorations) <= 13312, len(decorations)
assert len(lights) <= 24, len(lights)
OUT.write_text(json.dumps(m, separators=(",", ":")) + "\n")
print(f"solids {len(solids)} decorations {len(decorations)} scenery {len(scenery)} models {len(models)} "
      f"lights {len(lights)} doors {len(doors)} windows {len(windows)} signs {len(signs)} "
      f"bytes {OUT.stat().st_size}")
