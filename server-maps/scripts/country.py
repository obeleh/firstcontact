"""Generate The Country, a timber settlement on the two banks of a mountain creek."""

import hashlib
import json
import random
import random
import subprocess
import sys
import zipfile
from math import acos, atan2, cos, pi, sin, sqrt, tau
from pathlib import Path

from country_art import Valley
from kestrel_art import tint

R = random.Random(701)
root = Path(__file__).resolve().parents[1] / "the-country" / "assets"
(root / "maps").mkdir(parents=True, exist_ok=True)
m = {
    "schema": 2,
    "id": "the-country",
    "spawns": [],
    "solids": [],
    "scene_objects": {},
    "decorations": [],
    "models": [],
    "scenery": [],
    "lights": [],
    "environment": {
        "sun_direction": [1, 9, -10],
        "sun_illuminance": 120000,
        "sun_color": 0xFFE2B8,
        "ambient_brightness": 8500,
        "fog_color": 0xA6BFCB,
        "fog_start": 61,
        "fog_end": 560,
    },
}
art = Valley()


def v(*xs):
    return [round(x, 5) for x in xs]


def rot(angle=0, axis=1):
    q = [0.0, 0.0, 0.0, cos(angle / 2)]
    q[axis] = sin(angle / 2)
    return v(*q)


def solid(name, x, y, z, w, h, d, c=0x594937, a=0, hide=False):
    m["solids"].append(
        {
            "name": name,
            "pos": v(x, y + art.lift, z),
            "size": v(w, h, d),
            "rot": rot(a),
            "color": c,
            "collision_only": hide,
        }
    )


def spin(cx, cz, A, build):
    """Run build(), then turn everything it added by A about (cx, cz)."""
    lists = {k: len(m[k]) for k in ("solids", "decorations", "models", "lights")}
    sizes = {k: len(vs) for k, (vs, _) in art.groups.items()}
    n0 = len(art.positions)
    build()
    if not A:
        return
    ca, sa = cos(A), sin(A)

    def turn(x, z):
        dx, dz = x - cx, z - cz
        return cx + dx * ca + dz * sa, cz - dx * sa + dz * ca

    qy = (0.0, sin(A / 2), 0.0, cos(A / 2))

    def qmul(a, b):
        ax, ay, az, aw = a
        bx, by, bz, bw = b
        return (
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
            aw * bw - ax * bx - ay * by - az * bz,
        )

    for k, n in lists.items():
        for item in m[k][n:]:
            x, y, z = item["pos"]
            X, Z = turn(x, z)
            item["pos"] = v(X, y, Z)
            if "rot" in item:
                item["rot"] = v(*qmul(qy, item["rot"]))
    for name, (vs, _) in art.groups.items():
        for i in range(sizes.get(name, 0), len(vs)):
            (x, y, z), (nx, ny, nz), *rest = vs[i]
            X, Z = turn(x, z)
            vs[i] = ((X, y, Z), (nx * ca + nz * sa, ny, -nx * sa + nz * ca), *rest)
    items = list(art.positions.items())
    art.positions.clear()
    for key, i in items:
        if i >= n0:
            X, Z = turn(key[0], key[2])
            key = (round(X, 5), key[1], round(Z, 5))
            while key in art.positions:
                key = (key[0] + 1e-5, key[1], key[2])
        art.positions[key] = i


def deco(x, y, z, w, h, d, c, tex=None, a=0, axis=1, opacity=None, shape="box"):
    mat = {"color": c, "roughness": 0.84, "metallic": 0.0}
    if not tex and not opacity:
        # No flat-tinted primitives: paint sits on grained wood, iron and
        # enamel on a fine cast grain.
        r, g, b = (c >> 16) & 255, (c >> 8) & 255, c & 255
        iron = max(r, g, b) < 0x50 and max(r, g, b) - min(r, g, b) < 0x14
        tex = "concrete" if iron else "wood"
        if tex == "concrete":
            mat.update(roughness=0.62, metallic=0.35)
    if tex:
        mat["texture"] = tex
    if opacity:
        mat["opacity"] = opacity
    obj = {
        "pos": v(x, y, z),
        "size": v(w, h, d),
        "rot": rot(a, axis),
        "shape": shape,
        "material": mat,
    }
    if tex:
        obj["texture_repeats"] = v(
            max(0.02, w / 2.5), max(0.02, h / 2.5), max(0.02, d / 2.5)
        )
    m["decorations"].append(obj)


def bush(x, y, z, height):
    # The bundled privet is 1.65 m high with a 1.2 m crown radius. Both
    # levels of detail have real branches and folded leaves.
    angle = art.r.uniform(0, tau)
    radius = height * art.r.uniform(0.57, 1.03)
    # Preserve the forest seed: the old clump sampled one tint and five
    # offsets, headings, widths and heights before placing the next plant.
    art.r.randrange(4)
    for _ in range(26):
        art.r.random()
    m["models"].append({
        "name": "privet",
        "pos": v(x, y, z),
        "rot": rot(angle),
        "scale": v(radius / 1.2, height / 1.65, radius / 1.2),
    })


def model(name, x, y, z, s):
    if name.startswith("shrub"):
        if abs(x - river(z)) < 9 and min(abs(z - q) for q in BRIDGES) < 3:
            return
        bush(x, y - 0.16, z, s * (0.63 if abs(x - river(z)) < 9 else 1.18))
        return
    if name == "fern02" and R.random() > 0.13:
        art.grove("tuft", x, y - 0.07, z, s * 0.53)
        return
    m["models"].append(
        {
            "name": name,
            "pos": v(x, y, z),
            "rot": rot(R.uniform(0, tau)),
            "scale": v(s, s, s),
        }
    )


# Crossings: the covered bridge on the symmetry centre, footbridges at the ends.
BRIDGES = (-67, 0, 67)


def river(z):
    return 3.2 * sin(z / 17) + 1.4 * sin(z / 9)


def smooth(t):
    t = min(1, max(0, t))
    return t * t * (3 - 2 * t)


# A different covered approach on each side of the water.
huts = [
    (-64, -56),
    (-49, 11),
    (-24, 52),
    (-20, -26),
    (64, 56),
    (49, -11),
    (24, -52),
    (20, 26),
]
towers = [(-42, -64), (42, 64)]
# Two cabins per bank turn their doors up or down the valley, away from each
# other, so cabin fronts stop staring at each other across the creek.
HUT_YAW = {1: pi / 2, 5: pi / 2, 2: -pi / 2, 6: -pi / 2}


def hut_box(i, half_x, half_z):
    """Footprint half-extents of hut i on the world axes."""
    return (half_z, half_x) if i in HUT_YAW else (half_x, half_z)


def door(i):
    """Unit world direction the door of hut i faces."""
    x, z = huts[i]
    side = 1 if x > 0 else -1
    A = HUT_YAW.get(i, 0)
    return -side * cos(A), side * sin(A)

anchors = [(82 * a, 32 * b) for a in (-1, 1) for b in (-1, 1)]
# Reserve pockets on the flanks, used only when no home spawn is safe.
pockets = [(84 * a, 55 * b) for a in (-1, 1) for b in (-1, 1)]
pads = huts + towers + anchors + pockets


def hills(x, z):
    u = abs(x - river(z))
    return 0.13 * max(0, u - 4) + smooth((u - 5) / 13) * (
        0.7
        + 1.13 * sin(x * 0.103 + z * 0.074)
        + 0.81 * cos(z * 0.14)
        + 0.32 * sin(x * 0.18 - z * 0.1)
    )


# The creek runs in a cut channel. Its bed stays at y=0 and the banks rise
# BANK metres over 2.5 m, so crossing on foot means dropping out of sight.
BANK = 2.0
# The cut bank is a wall except at these climb-out ramps (and under the decks).
RAMPS = (-67, -55, -40, -20, -10, 0, 10, 20, 40, 55, 67)
# Staggered berms on each bank break the long cross-valley sight lines.
# (row distance from the creek, z phase, crest); the gaps of the rows alternate.
# The inner row is only a chest-high fold, so the bridge exits are no rampart.
BERMS = ((24, 0.0, 1.6), (38, 7.5, 2.6), (52, 15.5, 2.8))
# Cross-valley spurs (per-bank z, mirrored) split each bank into rooms; each
# has one walk-through gap, alternating between u = 30 and u = 55.
SPURS = ((-30, 30), (16, 55), (41, 30), (84, 55))


def berm(x, z, u):
    side = 1 if x > river(z) else -1
    zz = z * side
    best = 0.0
    for u0, phase, crest in BERMS:
        d = abs(u - u0)
        if d > 5:
            continue
        p = (zz + phase + 200) % 31
        if p > 22:
            continue
        along = smooth(p / 4) * smooth((22 - p) / 4)
        best = max(best, crest * smooth(1 - d / 5) * along)
    for z0, gap in SPURS:
        d = abs(zz - z0)
        if d > 6:
            continue
        span = smooth((u - 12) / 5) * smooth((72 - u) / 5)
        span *= 1 - smooth(1 - abs(u - gap) / 6)
        best = max(best, 3.0 * smooth(1 - d / 6) * span)
    # Rear spurs across the spawn flanks close the long corner-to-corner lanes.
    for z0 in (62, -62):
        d = abs(zz - z0)
        if d < 5:
            span = smooth((u - 45) / 4) * smooth((97 - u) / 3)
            best = max(best, 4.0 * smooth(1 - d / 5) * span)
    # A creek-side screen below the outer knolls, and a rear-corner spur.
    if 34 <= zz <= 52 or 30 < zz < 56:
        d = abs(u - 44)
        if d < 4.5:
            along = smooth((zz - 30) / 4) * smooth((56 - zz) / 4)
            best = max(best, 2.4 * smooth(1 - d / 4.5) * along)
    d = abs(zz - 78)
    if d < 4.5:
        span = smooth((u - 46) / 4) * smooth((74 - u) / 4)
        best = max(best, 3.0 * smooth(1 - d / 4.5) * span)
    # A spawn bench: a bank in front of the spawn slope with egress at the
    # centre and both ends, and the ground behind it dropped into defilade.
    if abs(zz) < 58:
        d = abs(u - 64)
        along = smooth((abs(zz) - 4) / 4) * smooth((58 - abs(zz)) / 4)
        best = max(best, 3.0 * smooth(1 - d / 7) * along)
    # The covered-bridge exits sit in a shallow bowl rather than on a knoll.
    bowl = 1.8 * smooth((11 - abs(zz)) / 4) * smooth((u - 14) / 4) * smooth((33 - u) / 4)
    return best - 2.0 * smooth((u - 67) / 7) - bowl

def bank_run(z):
    # 1.0 m run on the cut bank; 7 m ramps at the exits.
    near = min(abs(z - r) for r in RAMPS)
    return 1.0 + 6.0 * smooth((9.0 - near) / 3.0)


def slope(x, z):
    # Point symmetric about the centre crossing: (x, z) mirrors (-x, -z).
    u = abs(x - river(z))
    return (
        0.5 * (hills(x, z) + hills(-x, -z))
        + BANK * smooth((u - 3) / bank_run(z))
        + berm(x, z, u)
    )


def ground(x, z):
    # Blend every pad in reach, weakest first, so overlapping pads (a hut
    # beside a tower) meet in a slope rather than a seam cliff.
    y = slope(x, z)
    near = []
    for a, b in pads:
        r = ((a - x) ** 6 + (b - z) ** 6) ** (1 / 6)
        if r < 15:
            near.append((1 - smooth((r - 6.6) / 8.4), slope(a, b)))
    for w, flat in sorted(near):
        y = y + (flat - y) * w
    return y


m["terrain"] = {
    "origin": [-100, -100],
    "cell_size": 1,
    "cols": 201,
    "rows": 201,
    "heights": [
        round(ground(x, z), 3) for z in range(-100, 101) for x in range(-100, 101)
    ],
    # Soil enables wind-animated grass on the walkable meadow beneath the GLB.
    "texture": "soil",
    "color": 0xC8BC9C,
    "uv_scale": 6.0,
}
# Keep the entire walkable square on the heightfield.
for sign in [-1, 1]:
    for x, z, w, d in [(100.1 * sign, 0, 0.2, 201), (0, 100.1 * sign, 201, 0.2)]:
        solid("stone", x, 13, z, w, 35, d, hide=True)
m["fallback_spawns"] = [[x, z] for x, z in pockets]
for x, z in anchors + pockets:
    sign = 1 if x > 0 else -1
    if (x, z) in anchors:
        yaw = sign * pi / 2 + 0.78 * sign * (1 if z > 0 else -1)
        m["spawns"].append({"pos": [x, z], "yaw": round(yaw, 5)})
    y = ground(x, z)
    # A chest-high log crib shields each spawn: a front wall toward the
    # creek and two return arms, open toward the map edge behind.
    X0 = x - 4 * sign
    for off in [-2, 0, 2]:
        solid("timber", X0, y + 0.78, z + off, 0.64, 1.56, 2, 0x69472D, hide=True)
    for e in (-1, 1):
        solid("timber", X0 + 1.9 * sign, y + 0.66, z + e * 3.05, 3.8, 1.32, 0.5, hide=True)
    crib = random.Random(int(x * 7 + z))
    seat = min(ground(X0, z + e) for e in (-3.5, -1.7, 0, 1.7, 3.5))
    for j in range(6):
        # The ground course is bedded in the soil; each course nests on the last.
        H = seat - 0.02 + 0.27 * j
        col = crib.choice([0xC8BCAC, 0xB8AE9E, 0xD0C2AE, 0xB0A492, 0xC4BAAE])
        if j == 0:
            col = crib.choice([0x9CAA78, 0x94A27C, 0xA4AC80])
        r = crib.uniform(0.135, 0.185)
        sway = crib.uniform(-0.06, 0.06)
        art.roundlog(
            (X0 + sway, H, z - 3.45 - crib.uniform(0, 0.3)),
            (X0 - sway, H + crib.uniform(-0.03, 0.03), z + 3.45 + crib.uniform(0, 0.3)),
            r,
            col,
            crib,
            crib.uniform(0.8, 0.95),
            mat="bark",
        )
        for e in (-1, 1) if j < 5 else ():
            art.roundlog(
                (X0 - sign * (0.3 + crib.uniform(0, 0.2)), H + 0.145, z + e * 3.05 + crib.uniform(-0.05, 0.05)),
                (X0 + sign * (3.8 + crib.uniform(0, 0.25)), H + 0.145, z + e * 3.05 + crib.uniform(-0.05, 0.05)),
                crib.uniform(0.135, 0.18),
                col,
                crib,
                crib.uniform(0.8, 0.95),
                mat="bark",
            )
# The heightfield steps a 2 m cut into climbable stairs where the creek
# bends; a revetment of hidden solids keeps the bank a wall between ramps.
for z2 in range(-198, 199):
    z = z2 / 2
    if min(abs(z - r) for r in RAMPS) < 3.2:
        continue
    for side in (-1, 1):
        a = atan2(river(z + 0.5) - river(z - 0.5), 1)
        x = river(z) + side * 3.55
        solid("stone", x, (BANK + 0.15) / 2, z, 0.5, BANK + 0.15, 0.62, a=a, hide=True)
# Continuous wet bed, paired mud lips, shallows and wavelets.
for z in range(-99, 100, 2):
    x = river(z)
    a = atan2(river(z + 1) - river(z - 1), 2)
    solid("water", x, 0.015, z, 6, 0.10, 2.52, a=a, hide=True)
    for side in (-1, 1):
        for j in range(11):
            dz = z + art.r.uniform(-1, 1)
            dx = river(dz) + side * art.r.uniform(2.42, 4.1)
            r = art.r.uniform(0.07, 0.38)
            sink = (
                0.50
                if min(abs(dz - b) for b in BRIDGES) < 1.78
                else 0.053 + 0.105 * max(0, sin(dz * 0.42 + side))
            )
            hr = r * art.r.uniform(0.34, 1.1)
            # Clump the bank stones: long bare runs between dense bars, so
            # the margin is never one even row of pebbles.
            clump = sin(dz * 0.31 + side * 2.1) + 0.7 * sin(dz * 0.117 - side)
            if clump < -0.2 and j % 4:
                continue
            art.crag(dx, ground(dx, dz) - sink, dz, r, hr, True)
# Bars of gravel are densest on the inside bends. Keep the centre fordable.
saved = art.r.getstate()
for i in range(220):
    z = art.r.uniform(-99, 99)
    shift = art.r.uniform(-2.95, 2.95)
    for k in range(9):
        dz = z + art.r.uniform(-0.72, 0.72)
        dx = river(dz) + shift + art.r.uniform(-0.46, 0.46)
        size = art.r.uniform(0.042, 0.23)
        height = art.r.uniform(0.025, 0.083)
        # The bed texture carries the fine gravel; model only the larger stones.
        if size < 0.11:
            continue
        art.crag(dx, -0.03, dz, size, height, True)
art.r.setstate(saved)
# Shallow gravel tongues and low stones interrupt the long runs of water.
# Keep the riffles below boot height, with a clear strip under every deck.
for i in range(-96, 99, 5):
    bank = art.r.choice((-1, 1))
    dz = i + art.r.uniform(-1.7, 1.7)
    if min(abs(dz - j) for j in BRIDGES) < 3:
        continue
    for j in range(13):
        t = dz + art.r.uniform(-1.25, 1.25)
        u = river(t) + bank * art.r.uniform(1.16, 2.81)
        width = art.r.uniform(0.09, 0.31)
        art.crag(u, 0.018, t, width, width * art.r.uniform(0.26, 0.65), True)
        if width > 0.228:
            art.froth(u, t + 0.16, width * 1.21, 0.45 * sin(t))
art.r.setstate(saved)
# Gravel fans and small wakes break up the surface away from bridge decks.
for j in range(-96, 99, 3):
    if min(abs(j - t) for t in BRIDGES) < 3:
        continue
    for side in (-1, 1):
        for k in range(6):
            t = j + art.r.uniform(-1.6, 1.6)
            u = river(t) + side * art.r.uniform(0.63, 2.77)
            r = wake_radius = art.r.uniform(0.08, 0.255)
            # Group darker gravel toward the banks. Remain below the 0.33 m
            # collision threshold and leave the centre of the crossing open.
            if abs(u - river(t)) > 1.65 and k % 3 != 1:
                r = min(0.32, r * 1.7)
            art.crag(u, 0.04, t, r, r * 0.69, True)
            if wake_radius > 0.2:
                art.froth(u, t + 0.22, 2.25 * r, sin(t) * 0.43)
art.r.setstate(saved)
art.floor(ground, river, huts, [door(i) for i in range(len(huts))])
# Alternating open spans and single-sided rope rails. The decks span the
# cut channel at bank height.
art.lift = BANK
for j, z in enumerate(BRIDGES):
    x = river(z)
    solid("wood", x, 0.154, z, 10.8, 0.17, 2.5, hide=True)
    for side in (-1, 1):
        # Sawn bearer and bank sill logs carry each deck end. Bed them in
        # the turf below the planks so their rings show past the deck edge.
        for reach, height in ((4.32, 0.03), (5.08, 0.035)):
            for d in (-1, 1):
                art.log(
                    z,
                    z + d * 1.47,
                    height,
                    x + side * reach,
                    -d,
                    0xB89670,
                    corner=True,
                    along_z=True,
                )
    for k in range(30):
        X = x - 5.22 + k * 0.36
        length = R.uniform(2.42, 2.58)
        col = R.choice([0xC0B9A1, 0xE5C199, 0xCAB896])
        # Grain runs along each plank at the wall texel density. Boots polish
        # the middle, grime and lichen gather under the rails, ends are dark.
        half = length / 2
        top = 0.2405 - 0.005 * (k % 4 == 2)
        lip = 0.1675
        shift = k * 0.61
        band = (k * 3 % 8) / 8
        pts, tris = [], []

        def quad(corners, normal, colour, uvs, pts=pts, tris=tris):
            i = len(pts)
            pts.extend((p, normal, colour, q) for p, q in zip(corners, uvs))
            tris.extend((i, i + 1, i + 2, i, i + 2, i + 3))

        for i, t in enumerate((-half, 0.42 - half, -0.5, 0.5, half - 0.42, half)):
            wear = abs(t) / half
            c = tint(col, 1.1 - 0.4 * wear**3 + 0.05 * sin(k * 2.7 + i))
            moss = 0.3 * max(0, (wear - 0.75) * 4)
            c = tuple(
                min(255, round(q * (1 - moss) + g * moss))
                for q, g in zip(c[:3], (107, 110, 79))
            ) + (255,)
            for e in (0, 1):
                pts.append(
                    (
                        (X + (e - 0.5) * 0.351, top, z + t),
                        (0, 1, 0),
                        c,
                        ((t + shift) / 2.86, band + e * 0.122),
                    )
                )
            if i:
                n = 2 * i
                tris.extend((n - 2, n, n - 1, n - 1, n, n + 1))
        for s in (-1, 1):
            edge = X + s * 0.1755
            quad(
                [
                    (edge, lip, z - half),
                    (edge, lip, z + half),
                    (edge, top, z + half),
                    (edge, top, z - half),
                ],
                (s, 0, 0),
                tint(col, 0.58),
                [
                    ((shift - half) / 2.86, band),
                    ((shift + half) / 2.86, band),
                    ((shift + half) / 2.86, band + 0.03),
                    ((shift - half) / 2.86, band + 0.03),
                ],
            )
            end = z + s * half
            quad(
                [
                    (X - 0.1755, lip, end),
                    (X + 0.1755, lip, end),
                    (X + 0.1755, top, end),
                    (X - 0.1755, top, end),
                ],
                (0, 0, s),
                tint(col, 0.4),
                [(band, 0), (band + 0.12, 0), (band + 0.12, 0.03), (band, 0.03)],
            )
        art.add("board", pts, tris)
        for side in [-1, 1]:
            art.tube(
                (X + 0.05 * sin(X * 7.3 + side), 0.243, z + side * (0.98 + 0.03 * cos(X * 5.1))),
                (X + 0.05 * sin(X * 7.3 + side), 0.249, z + side * (0.98 + 0.03 * cos(X * 5.1))),
                0.011,
                0.011,
                0x5C564C,
                5,
            )
    for side in [-1, 1]:
        solid("beam", x, 0.103, z + side * 1.03, 11, 0.16, 0.21, hide=True)
        art.timber(x, 0.103, z + side * 1.03, 11, 0.16, 0.21, 0x7A6852)
        # Board parapets on both sides: crouch cover, head-high slot under the rail.
        solid("wood", x, 0.73, z + side * 1.27, 9.78, 1.0, 0.1, hide=True)
        for row, (y0, h0) in enumerate(((0.355, 0.2), (0.585, 0.2), (0.815, 0.2), (1.045, 0.18))):
            for k in range(3):
                art.timber(
                    x - 3.2 + k * 3.2 + R.uniform(-0.02, 0.02),
                    y0 + R.uniform(-0.008, 0.008),
                    z + side * (1.27 + 0.045),
                    3.18,
                    h0 - R.uniform(0.0, 0.025),
                    0.05,
                    R.choice([0xBDA88C, 0xAE9A80, 0xC4B49A]),
                )
        # Trestle bents carry the deck from the creek bed.
        for bx in (-2.5, 2.5) if side == 1 else ():
            for bz in (-1.0, 1.0):
                art.timber(x + bx, -BANK / 2, z + bz, 0.24, BANK + 0.1, 0.24, 0x8A7860)
            art.timber(x + bx, 0.0, z, 0.26, 0.16, 2.6, 0x7E6C55)
            art.tube((x + bx, -BANK + 0.1, z - 1.0), (x + bx, -0.05, z + 1.0), 0.05, 0.05, 0x6F604C, 6)
            solid("post", x + bx, -BANK / 2, z, 0.24, BANK, 2.2, hide=True)
        for k in [-4.8, -1.6, 1.6, 4.8]:
            solid("post", x + k, 0.73, z + side * 1.27, 0.14, 1.46, 0.14, hide=True)
        solid("rail", x, 1.42, z + side * 1.27, 9.78, 0.11, 0.14, hide=True)
        art.timber(x, 1.42, z + side * 1.27, 9.81, 0.128, 0.16, 0xB0A08A)
        for k in [-4.8, -1.6, 1.6, 4.8]:
            art.timber(x + k, 0.73, z + side * 1.27, 0.151, 1.48, 0.153, 0xA89880)
            for dy in [1.04, 1.36]:
                art.block(x + k, dy, z + side * 1.27, 0.172, 0.037, 0.179, 0x484539)

# The centre crossing is a covered bridge: a landmark from either bank and
# a roofed fight across the creek, open between the parapet and the eaves.
z = 0
x = river(z)
for k in (-4.8, -1.6, 1.6, 4.8):
    for side in (-1, 1):
        art.timber(x + k, 1.56, z + side * 1.27, 0.16, 2.64, 0.16, 0xA08C72)
        solid("post", x + k, 1.56, z + side * 1.27, 0.16, 2.64, 0.16, hide=True)
        # Knee braces under the eave beam.
        for e in (-1, 1):
            if abs(k + e * 0.5) < 5.2:
                art.tube((x + k, 2.3, z + side * 1.27), (x + k + e * 0.55, 2.8, z + side * 1.27), 0.05, 0.05, 0x8E7C64, 8)
    art.timber(x + k, 2.92, z, 0.14, 0.16, 2.9, 0x8E7C64)
for side in (-1, 1):
    art.timber(x, 2.88, z + side * 1.27, 11.0, 0.18, 0.18, 0x9A866C)
    # A boarded skirt below the eaves frames the shooting slot.
    for k in range(4):
        art.timber(x - 4.05 + k * 2.7, 2.6, z + side * 1.31, 2.68, 0.36, 0.05, R.choice([0xBDA88C, 0xAE9A80, 0xC4B49A]))
# Chest-to-eye board walls above the rail, broken by two firing gaps a side.
for side in (-1, 1):
    for a, b in ((-4.8, -2.3), (-0.8, 0.8), (2.3, 4.8)):
        solid("wood", x + (a + b) / 2, 1.55, z + side * 1.29, b - a, 0.7, 0.08, hide=True)
        for row in range(3):
            art.timber(
                x + (a + b) / 2 + R.uniform(-0.02, 0.02),
                1.32 + row * 0.225,
                z + side * 1.3,
                b - a,
                0.215,
                0.045,
                R.choice([0xBDA88C, 0xAE9A80, 0xC4B49A]),
            )
ridge = 3.65
for f in (-1, 1):
    pts = [(x - 5.7, ridge, z), (x + 5.7, ridge, z), (x + 5.7, 2.86, z + f * 1.85), (x - 5.7, 2.86, z + f * 1.85)]
    art.panel("tin", pts[::-1] if f > 0 else pts, tint(0x8C8076), [(0, 0), (4.4, 0), (4.4, 0.75), (0, 0.75)])
    under = [(p[0], p[1] - 0.03, p[2]) for p in pts]
    art.panel("board", under if f > 0 else under[::-1], tint(0x9C8A72), [(0, 0), (4.4, 0), (4.4, 0.75), (0, 0.75)])
    art.timber(x, 2.84, z + f * 1.83, 11.5, 0.07, 0.12, 0x6E604E)
art.timber(x, ridge - 0.04, z, 11.5, 0.12, 0.16, 0x84745F)
# Gable boards close each end above the portal.
for e in (-1, 1):
    for k in range(5):
        hz = 1.25 - k * 0.27
        art.timber(x + e * 5.45, 3.0 + k * 0.13, z, 0.05, 0.16, 2 * hz, 0xB3A08A)
solid("wood", x, 3.2, z, 11.4, 0.16, 3.4, hide=True)
art.lift = 0.0
# Dry-stone abutments seat each deck end in its cut bank.
for z in BRIDGES:
    for side in (-1, 1):
        for dz in (-1.15, 0, 1.15):
            x = river(z) + side * (4.75 + art.r.uniform(-0.1, 0.1))
            art.crag(x, min(BANK, ground(x, z + dz)) - 0.8, z + dz, art.r.uniform(0.5, 0.62), 0.88, True)


# Cabins face the creek. Their narrow wood walls are penetrable. The
# door and the full-height missing rear panel are always clear routes.
def cabin(idx, x, z):
    y = ground(x, z) + 0.12
    side = 1 if x > 0 else -1
    # West bank logs have silvered in the weather, east bank logs are oiled
    # honey brown, so a glance at any wall tells a player which side it is.
    paint = [0xD2CCC2, 0xC4BFB6][idx % 2] if x < 0 else [0xE6C7A2, 0xDDB993][idx % 2]
    dark = 0x503B2A
    trim = 0x74503A

    def panel(u, h, t, w, b, d, c=paint, tex="planks"):
        solid("wood", x + u, y + h, z + t, w, b, d, hide=True)
        art.timber(x + u, y + h, z + t, w, b, d, c if tex == "planks" else 0xBFAB92)

        if tex == "planks" and b > 0.32 and min(w, d) < 0.2:
            axis = 2 if d < w else 0
            art.cladding(
                x + u,
                y + h,
                z + t,
                w,
                b,
                d,
                c,
                axis,
                1 if (t if axis == 2 else u) > 0 else -1,
            )

    # Split fieldstone plinth, dark sill plate and the inner floor.
    for f in (-1, 1):
        for (u, t), (du, dt), n in [
            ((-4.55, 4.24 * f), (1, 0), 10),
            ((4.55 * f, -4.24), (0, 1), 9),
        ]:
            for j in range(n):
                a = j * 0.91
                b = a + 0.907
                if dt:
                    if a + t < -2.9:
                        b = min(b, -2.9 - t)
                    elif b + t > -1.18:
                        a = max(a, -1.18 - t)
                    else:
                        continue

                def foot(o, h, u=u, t=t, du=du, dt=dt):
                    return (x + u + o * du, y + h, z + t + o * dt)

                art.panel(
                    "stone",
                    [foot(a, -0.42), foot(b, -0.42), foot(b, 0.27), foot(a, 0.27)],
                    tint(0xE9E3D8, 0.83 + 0.15 * sin(7 * j + idx)),
                    [(a, 1), (b, 1), (b, 0.52), (a, 0.52)],
                    (dt * f, 0, du * f),
                )
        for start, end in ((-4.25, -2.9), (-1.18, 4.25)):
            art.timber(
                x + 4.42 * f,
                y + 0.306,
                z + (start + end) / 2,
                0.34,
                0.115,
                end - start,
                0x806248,
            )
        art.timber(x, y + 0.306, z + 4.11 * f, 8.73, 0.115, 0.33, 0x806248)
        for t in [-2.91, -1.16]:
            art.timber(x + 4.38 * f, y + 1.184, z + t, 0.34, 2.38, 0.115, 0x987653)
        art.timber(x + 4.38 * f, y + 2.36, z - 2.04, 0.36, 0.19, 2.06, 0x79614C)
    art.boards(x, y, z, side)
    panel(0, -0.085, 0, 9, 0.17, 8.4)
    m["lights"].append(
        {
            "pos": v(x, y + 2.55, z),
            "color": [1.0, 0.68, 0.37],
            "intensity": 1950000,
            "range": 6,
            "radius": 0.18,
        }
    )
    m["lights"].append(
        {
            "pos": v(x - side * 3.35, y + 1.91, z - 0.16),
            "color": [1.0, 0.83, 0.63],
            "intensity": 820000,
            "range": 3.92,
            "radius": 0.37,
        }
    )
    for f in [-1, 1]:
        # Short end walls with paired shooting openings.
        for u, w in [(-3.55, 1.9), (0, 2.4), (3.55, 1.9)]:
            panel(u, 1.52, 4 * f, w, 3.04, 0.13)
        for u in [-1.9, 1.9]:
            panel(u, 0.43, 4 * f, 1.4, 0.86, 0.13)
            panel(u, 2.59, 4 * f, 1.4, 0.9, 0.13)
            panel(u, 0.86, 4 * f, 1.57, 0.087, 0.32, trim, "wood")
            for k in [-1, 1]:
                deco(x + u + k * 0.73, y + 1.52, z + 4 * f, 0.09, 1.44, 0.2, dark)
        # Long walls. Door on the opposite end from the inner shelves.
        for t, l in [(-3.43, 1.14), (-0.74, 0.94), (2.65, 2.70)]:
            panel(f * 4.38, 1.52, t, 0.15, 3.04, l)
        panel(f * 4.38, 2.69, -2.04, 0.15, 0.7, 1.72)
        panel(f * 4.38, 0.43, 0.52, 0.15, 0.86, 1.64)
        panel(f * 4.38, 2.62, 0.52, 0.15, 0.84, 1.64)
        panel(f * 4.38, 0.86, 0.52, 0.37, 0.09, 1.79, trim, "wood")
        for t in [-3.88, -2.89, -1.23, 1.32, 3.88]:
            panel(f * 4.38, 1.57, t, 0.22, 3.14, 0.16, dark, "wood")
        for k in range(7):
            deco(
                x,
                y + 3.16 + 0.255 * k,
                z + 4 * f,
                8.62 - 1.25 * k,
                0.257,
                0.16,
                paint,
                "planks",
            )
        # Paired pitched roofs, barge boards, ridge cap and rafter tails.
        roof = [0x685D52, 0x575F5A, 0x756755, 0x514E49][idx % 4]
        deco(
            x + 2.55 * f, y + 3.91, z, 5.55, 0.18, 9.5, roof, "roof_tile", -f * 0.397, 2
        )
        # Weathered corrugated sheets running down the slope.
        for j in range(8):
            a = z - 4.74 + j * 1.185
            b = a + 1.184
            col = tint(
                [0xB8805F, 0x86A07E, 0xCDA663, 0x8C9CB2][idx % 4],
                art.r.uniform(0.85, 1.08),
            )
            # Team read: west-bank roofs are tin, east-bank roofs cedar
            # shake; each cabin's own colour gives it a callout name.
            if x < 0:
                art.panel(
                    "tin",
                    [
                        (x, y + 5.101, a),
                        (x, y + 5.101, b),
                        (x + f * 5.1, y + 2.962, b),
                        (x + f * 5.1, y + 2.962, a),
                    ],
                    col,
                    [(0, 0), (1, 0), (1, 3), (0, 3)],
                    (0.386 * f, 0.922, 0),
                )
        if x > 0:
            # Hand-split cedar shakes, offset joints and a projecting lower
            # lip per course. A private seed keeps later scenery identical.
            shake = random.Random(1903 + idx * 7 + f)
            for course in range(15):
                u = 5.12 * course / 15
                end = u + 5.12 / 15 + 0.025
                a = z - 4.74
                while a < z + 4.739:
                    b = min(z + 4.74, a + shake.uniform(0.35, 0.62))
                    lip = end + shake.uniform(-0.02, 0.02)
                    top = (x + f*u, y + 5.114 - u*0.419)
                    low = (x + f*lip, y + 5.157 - lip*0.419)
                    grade = [0xADA898, 0x93A6BC, 0xCFA17A, 0x9EAE8A][idx % 4]
                    # Streaks follow roof drainage and collect beneath the ridge.
                    patina = sin(2.8*a + 0.6*u + idx) + cos(5*a + 0.4*u)
                    if patina > 1.05:
                        grade = 0x86985A
                    elif patina < -0.75:
                        grade = 0xBECBDD
                    pts = [(*top,a), (*top,b), (*low,b), (*low,a)]
                    if f < 0:
                        pts.reverse()
                    art.panel("board", pts, tint(grade, shake.uniform(0.62,1.28)),
                              [(0,0),(0,0.27),(0.5,0.27),(0.5,0)], (0.32*f,0.947,0))
                    a = b
        for t in [-4.77, 4.77]:
            deco(
                x + 2.55 * f,
                y + 3.86,
                z + t,
                5.61,
                0.24,
                0.14,
                dark,
                "wood",
                -f * 0.397,
                2,
            )
        for t in range(-4, 5):
            deco(
                x + 4.76 * f,
                y + 2.84,
                z + t,
                0.86,
                0.14,
                0.13,
                dark,
                "wood",
                -f * 0.397,
                2,
            )
        deco(x + 4.75 * f, y + 2.78, z, 0.2, 0.17, 9.5, trim)
        # Continuous fascia over exposed rafter ends.
        art.timber(x + 5.19 * f, y + 2.797, z, 0.102, 0.286, 9.52, 0xCDA77E)
    # Board the underside of the loft at the existing ceiling. Vary joints
    # and keep the exposed underside of the tie beams below the boarding.
    for i in range(34):
        plank = 8.68 / 34
        X = x - 4.34 + (i + 0.5) * plank
        joint = [-1.0, 1.8, -1.0][i % 3]
        for lo, hi in [(-3.98, joint), (joint, 3.98)]:
            art.timber(X, y + 3.065, z + (hi+lo)/2, plank - 0.006, 0.052,
                       hi-lo-0.01, [0xD5C2A7,0xCDB496,0xB5987F,0xCEBAA8][(i+int(hi))%4])
    solid("wood", x, y + 3.12, z, 9, 0.14, 8, hide=True)
    deco(x, y + 4.997, z, 0.29, 0.2, 9.67, dark, "wood")
    for t in [-3.86, -1, 1.8, 3.86]:
        deco(x, y + 2.94, z + t, 8.75, 0.2, 0.16, trim, "wood")
    for f in (-1, 1):
        # Timber bargeboards, window casings, shutters and steel straps.
        X = x + f * 4.38
        art.timber(X, y + 2.18, z + 0.5, 0.29, 0.135, 2.01, 0xFFEDD3)
        for t in [-0.32, 1.35]:
            art.timber(X, y + 1.53, z + t, 0.265, 1.36, 0.108, 0xF9D8AF)
        art.timber(X, y + 1.06, z + 0.52, 0.16, 0.054, 1.56, 0xDBBB88)
        for u in [-1.9, 1.9]:
            art.timber(x + u, y + 2.21, z + f * 4, 1.63, 0.14, 0.27, 0xF8DCAE)
        # Rebated teal casings and drip caps around each opening.
        enamel = [0x8AC5B1, 0xFFE0AA, 0xDFE6BC, 0xA8DABC][idx % 4]
        for face in (-1, 1):
            for off in (-0.37, 1.405):
                art.timber(
                    X + face * 0.165, y + 1.51, z + off, 0.088, 1.38, 0.111, enamel
                )
            for h in (0.88, 2.185):
                art.timber(X + face * 0.17, y + h, z + 0.52, 0.16, 0.108, 1.99, enamel)
            for u in (-1.9, 1.9):
                for off in (-0.76, 0.76):
                    art.timber(
                        x + u + off,
                        y + 1.51,
                        z + f * 4 + face * 0.146,
                        0.109,
                        1.36,
                        0.083,
                        enamel,
                    )
                for h in (0.88, 2.185):
                    art.timber(
                        x + u, y + h, z + f * 4 + face * 0.15, 1.78, 0.11, 0.14, enamel
                    )
        for j in range(4):
            art.timber(
                X + f * 0.235,
                y + 1.53,
                z + 1.51 + j * 0.106,
                0.055,
                1.32,
                0.102,
                0x929E83,
            )
        for b in [1.09, 1.97]:
            art.block(X + f * 0.278, y + b, z + 1.68, 0.041, 0.065, 0.44, 0x36382F)
        # Fixed panes in the upper sash keep the middle of the opening clear.
        for axis, offset in [(0, 0.52), (2, -1.9), (2, 1.9)]:

            def at(u, b, axis=axis, offset=offset, f=f):
                return (
                    (x + 4.38 * f, y + b, z + offset + u)
                    if axis == 0
                    else (x + offset + u, y + b, z + 4 * f)
                )

            # Three small fixed panes sit above the open firing aperture.
            span = 0.78 if axis == 0 else 0.69
            for k in range(3):
                a = (2 * k / 3 - 1) * span
                b = a + span * 2 / 3
                art.panel(
                    "pane",
                    [at(a, 1.96), at(b, 1.96), at(b, 2.14), at(a, 2.14)],
                    tint([0xC4E6F3, 0xF6F0D8, 0xB4D3D7][(idx + k) % 3]),
                    n=(f, 0, 0) if axis == 0 else (0, 0, f),
                )
                if k:
                    art.timber(
                        *at(a, 2.05),
                        0.058 if axis == 0 else 0.032,
                        0.186,
                        0.032 if axis == 0 else 0.058,
                        0xE5C193,
                    )
            art.timber(
                *at(0, 0.914),
                0.46 if axis == 0 else 1.66,
                0.034,
                1.91 if axis == 0 else 0.43,
                0xFBEBC5,
            )
            art.timber(
                *at(0, 1.956),
                0.089 if axis == 0 else 1.41,
                0.039,
                1.62 if axis == 0 else 0.089,
                0x92755B,
            )
        # Open, painted timber shutters with battens and forged hinges.
        # One strong paint per cabin pair so players can call "the red cabin";
        # the weathering pass greys it about halfway back.
        paint_shutter = [0xB8382A, 0x2F8A43, 0x2E5FA8, 0xD89A1C][idx % 4]
        for offset in (-1.9, 1.9):
            for d in (-1, 1):
                center = x + offset + d * 1.066
                for j in range(5):
                    art.timber(
                        center + (j - 2) * 0.119,
                        y + 1.50,
                        z + f * 4.178,
                        0.113,
                        1.202,
                        0.061,
                        paint_shutter,
                        upright=True,
                    )
                for b in (1.053, 1.945):
                    art.timber(
                        center, y + b, z + f * 4.217, 0.59, 0.074, 0.032, 0x887861
                    )
                    art.block(
                        center - d * 0.165,
                        y + b,
                        z + f * 4.245,
                        0.32,
                        0.048,
                        0.023,
                        0x423F36,
                    )
        # Deep casings outside the siding. Leave clear openings for the rifles.
        for t in (-0.318, 1.34):
            art.timber(x + f * 4.52, y + 1.52, z + t, 0.157, 1.385, 0.116, 0xE2B475)
        art.timber(x + f * 4.52, y + 2.18, z + 0.51, 0.168, 0.135, 1.89, 0xBC996E)
        art.timber(x + f * 4.54, y + 0.863, z + 0.51, 0.28, 0.118, 1.97, 0xBC996E)
        for u in (-1.9, 1.9):
            for d in (-1, 1):
                art.timber(
                    x + u + d * 0.74,
                    y + 1.52,
                    z + f * 4.14,
                    0.097,
                    1.375,
                    0.15,
                    0xD5B185,
                )
            art.timber(x + u, y + 0.859, z + f * 4.12, 1.732, 0.112, 0.32, 0xE3B882)
        # Sloped braces, trim and outriggers beneath the eaves.
        for t in (-3.82, 3.84):
            art.tube(
                (x + 4.49 * f, y + 2.18, z + t),
                (x + 4.99 * f, y + 2.83, z + t),
                0.105,
                0.105,
                0x5D4230,
                4,
            )
        for t in range(-4, 5):
            art.timber(x + f * 4.78, y + 2.795, z + t, 0.57, 0.125, 0.11, 0x83563A)
        # Rafter fascia and roofing ribs.
        art.timber(x + f * 5.09, y + 2.88, z, 0.14, 0.226, 9.52, 0xE2C79F)
        for j in (range(9) if idx % 4 == 1 else ()):
            art.tube(
                (x, y + 5.109, z - 4.74 + j * 1.185),
                (x + 5.12 * f, y + 2.964, z - 4.74 + j * 1.185),
                0.031,
                0.031,
                0x605147,
                5,
            )
    # Heavy uprights, corner braces and light-coloured interior casings.
    for f in (-1, 1):
        for t in [-3.88, -1.23, 1.39, 3.88]:
            art.timber(x + f * 4.25, y + 1.49, z + t, 0.18, 2.98, 0.16, 0xAC9679)
        art.timber(x + f * 4.22, y + 2.88, z, 0.22, 0.21, 7.8, 0x967B61)
        for u in (-1.9, 1.9):
            for d in (-1, 1):
                art.timber(
                    x + u + d * 0.74, y + 1.52, z + f * 3.94, 0.09, 1.41, 0.2, 0xE7CCA5
                )
            art.timber(x + u, y + 0.862, z + f * 3.91, 1.65, 0.116, 0.39, 0xD7BD92)
    # A bracket and a pierced metal cap around the porch lamp.
    px = x - side * 4.66
    for dy in (2.18, 2.53):
        art.block(px, y + dy, z - 1.14, 0.32, 0.052, 0.32, 0x372F29)
    for dx in (-0.11, 0.11):
        for dz in (-0.11, 0.11):
            art.block(px + dx, y + 2.35, z - 1.14 + dz, 0.023, 0.34, 0.023, 0x3D342D)
    # Ambient occlusion at wall junctions and inside corners.
    art.wall_shading(x, y, z)
    # Interlocking courses project past the sill at alternating corners.
    for a in (-1, 1):
        for b in (-1, 1):
            for j in range(11):
                h = y + 0.421 + 0.246 * j
                reach = 0.39 + 0.05 * sin(11 * j + idx + a + 4 * b)
                if j % 2:
                    art.log(
                        z + b * 3.92,
                        z + b * (4 + reach),
                        h,
                        x + a * 4.38,
                        -b,
                        0xFFE6B2,
                        corner=True,
                        along_z=True,
                    )
                else:
                    art.log(
                        x + a * 4.29,
                        x + a * (4.38 + reach),
                        h,
                        z + b * 4,
                        -a,
                        0xFFE6B2,
                        corner=True,
                    )
    # Dark, rough sawn soffits close the gaps between rafter tails.
    for sign in (-1, 1):
        for j in range(3):
            art.timber(
                x + sign * (4.56 + 0.234 * j),
                y + 2.966 - 0.098 * j,
                z,
                0.232,
                0.057,
                9.43,
                0x936E50,
            )
    # Split logs sit under the eaves alongside the front window.
    for j in range(5):
        for k in range(8 - j):
            dz = z + 1.65 + 0.137 * j + 0.271 * k
            dy = y + 0.11 + j * 0.231
            end = x - side * art.r.uniform(5.18, 5.38)
            art.log(
                x - side * 4.44,
                end,
                dy,
                dz,
                side,
                art.r.choice([0xC8B496, 0xB09878, 0xBCA888]),
            )
    solid("wood", x - side * 4.9, y + 0.4, z + 2.6, 0.8, 1.05, 1.86, hide=True)
    # Raised loading apron, lamp, iron stovepipe, supply boxes and work table.
    panel(-side * 5.29, -0.075, -1.72, 1.65, 0.14, 4.1)
    for t in [-3.58, 0.18]:
        panel(-side * 6, 1.34, t, 0.16, 2.68, 0.16, trim, "wood")
    deco(
        x - side * 5.28,
        y + 2.75,
        z - 1.7,
        2.1,
        0.13,
        4.43,
        trim,
        "planks",
        side * 0.17,
        2,
    )
    m["lights"].append(
        {
            "pos": v(x - side * 4.93, y + 2.36, z - 1.14),
            "color": [1.0, 0.68, 0.37],
            "intensity": 460000,
            "range": 6,
            "radius": 0.2,
        }
    )
    deco(x - side * 4.65, y + 2.36, z - 1.14, 0.19, 0.3, 0.2, 0xFFD88F)
    # Keep both sections of flue on the stove centreline, including in
    # mirrored cabins. Seat a stepped collar on the 1.336 m cooktop.
    stove = 2.6 * side
    X, Z = x + stove, z + 2.81
    deco(X, y + 4.49, Z, 0.19, 2.6, 0.19, 0x463D34, shape="cylinder")
    deco(X, y + 5.8, Z, 0.31, 0.1, 0.31, 0x302A27, shape="cylinder")
    art.batch = "Hearth"
    art.tube((X, y + 1.33, Z), (X, y + 1.37, Z), 0.25, 0.25, 0x393834, 20)
    art.tube((X, y + 1.37, Z), (X, y + 1.46, Z), 0.18, 0.15, 0x494740, 20)
    art.tube((X, y + 1.46, Z), (X, y + 3.32, Z), 0.108, 0.108, 0x332D28, 16)
    art.tube((X, y + 2.65, Z), (X, y + 2.73, Z), 0.139, 0.139, 0x554634, 16)
    # A folded contour sheet, a pinned track and a pencil on the workbench.
    X = x - side * 3.05
    art.block(X, y + 0.872, z + 1.54, 0.8, 0.013, 0.59, 0xCFCA9E)
    for k in range(-2, 3):
        deco(X + 0.147 * k, y + 0.88, z + 1.54, 0.004, 0.002, 0.53, 0x928E6B)
        deco(X, y + 0.881, z + 1.54 + 0.11 * k, 0.75, 0.002, 0.004, 0x938C74)
    for k in range(6):
        a = 0.47 * k + idx
        deco(
            X - 0.28 + 0.112 * k,
            y + 0.884,
            z + 1.54 + 0.19 * sin(a),
            0.148,
            0.003,
            0.016,
            0x426B70,
            a=-0.68 * cos(a),
        )
    deco(X - 0.16, y + 0.891, z + 1.19, 0.28, 0.014, 0.014, 0xC08833, a=0.25)
    for j in range(3):
        px = X + 0.28 - 0.22 * j
        pz = z + 2.15 + 0.09 * j
        art.tube(
            (px, y + 0.87, pz),
            (px, y + 1.09, pz),
            0.072,
            0.072,
            [0x777454, 0x908578, 0x665640][j],
            10,
            mat="tin",
        )
        art.tube((px, y + 1.09, pz), (px, y + 1.115, pz), 0.076, 0.076, 0xAFA885, 10, mat="tin")
    art.tube(
        (X, y + 0.86, z + 0.48), (X, y + 1.28, z + 0.48), 0.115, 0.115, 0x4C5842, 10, mat="tin"
    )
    art.tube(
        (X, y + 1.28, z + 0.48), (X, y + 1.35, z + 0.48), 0.091, 0.091, 0xAFA691, 10, mat="tin"
    )
    # Enamel flask handle, cap and raised bands.
    for h in (0.905, 1.215, 1.266, 1.35):
        art.tube(
            (X, y + h, z + 0.48),
            (X, y + h + 0.018, z + 0.48),
            0.121,
            0.121,
            0x453A2F,
            16,
            mat="tin",
        )
    for h in (0.975, 1.19):
        art.block(X, y + h, z + 0.632, 0.035, 0.025, 0.112, 0x312A23)
    art.block(X, y + 1.08, z + 0.68, 0.035, 0.23, 0.033, 0x382F25)
    # Field receiver on the crate beside the rear doorway.
    rx, rz = x - 2.87 * side, z - 3.18
    art.block(rx, y + 1.122, rz, 0.52, 0.318, 0.24, 0x43483B)
    art.block(rx, y + 1.127, rz + 0.123, 0.47, 0.27, 0.013, 0x28251D)
    for j in range(11):
        deco(
            rx - 0.09, y + 1.016 + 0.022 * j, rz + 0.135, 0.235, 0.009, 0.012, 0x84775D
        )
    # Backlit tuning scale, needle and an olive canvas case strap.
    deco(rx + 0.127, y + 1.189, rz + 0.142, 0.148, 0.044, 0.004, 0xD6B674)
    m["decorations"][-1]["material"]["emissive"] = [2.4, 1.25, 0.18]
    for k in range(7):
        deco(rx + 0.067 + k * 0.02, y + 1.2, rz + 0.146, 0.003, 0.014, 0.003, 0x513E22)
    deco(rx + 0.105, y + 1.189, rz + 0.149, 0.006, 0.042, 0.003, 0x983229)
    for k in (-1, 1):
        deco(rx + 0.242 * k, y + 1.132, rz, 0.027, 0.326, 0.255, 0x736344)
    for d in (-1, 1):
        art.block(rx + 0.2 * d, y + 0.953, rz, 0.064, 0.026, 0.148, 0x25231D)
        art.block(rx + 0.16 * d, y + 1.322, rz, 0.019, 0.084, 0.026, 0x27241E)
        art.tube(
            (rx + 0.127 + d * 0.046, y + 1.063, rz + 0.13),
            (rx + 0.127 + d * 0.046, y + 1.063, rz + 0.17),
            0.034,
            0.032,
            0xC5AC85,
            10,
        )
    art.block(rx + 0.127, y + 1.189, rz + 0.136, 0.164, 0.061, 0.009, 0xDFC68F)
    art.block(rx, y + 1.365, rz, 0.34, 0.026, 0.033, 0x48362C)
    art.tube(
        (rx - 0.217, y + 1.28, rz - 0.08),
        (rx - 0.32, y + 1.851, rz - 0.08),
        0.009,
        0.004,
        0x928879,
        6,
    )
    for u, t, h in [
        (stove, 2.8, 1.28),
        (1.4 * side, 2.8, 0.81),
        (-2.87 * side, -3.18, 0.94),
    ]:
        if u == stove:
            # Keep the existing cover collider but enclose the firebox
            # in iron instead of rendering a slatted crate inside it.
            solid("wood", x + u, y + h / 2, z + t, 1.14, h, 1.04, hide=True)
            deco(x + u, y + 0.65, Z, 1.16, 1.3, 1.18, 0x37362F)
            continue
        panel(u, h / 2, t, 1.14, h, 1.04, 0xA29B75 if idx % 2 else 0xBA9B63)
        for f in [-1, 1]:
            for height in [0.055, h - 0.055]:
                art.timber(
                    x + u, y + height, z + t + 0.542 * f, 1.18, 0.093, 0.05, 0xE2D3AF
                )
                art.timber(
                    x + u + 0.589 * f, y + height, z + t, 0.047, 0.093, 1.04, 0xE2D3AF
                )
            art.block(
                x + u + 0.39 * f, y + h + 0.012, z + t, 0.058, 0.021, 1.05, 0x44433A
            )
            art.block(
                x + u + 0.39 * f, y + h / 2, z + t - 0.57, 0.058, h, 0.014, 0x454239
            )
            art.block(
                x + u + 0.39 * f, y + h / 2, z + t + 0.57, 0.058, h, 0.014, 0x454239
            )
            for j in range(5):
                art.timber(
                    x + u + f * 0.577,
                    y + (j + 0.5) * h / 5,
                    z + t,
                    0.038,
                    h / 5 - 0.009,
                    1.05,
                    0x918E70 if idx % 2 else 0xD6B581,
                )
            for d in (-1, 1):
                art.timber(
                    x + u + f * 0.58,
                    y + h / 2,
                    z + t + d * 0.497,
                    0.089,
                    h,
                    0.082,
                    0x6E5541,
                )
            art.block(
                x + u + f * 0.605, y + h * 0.63, z + t, 0.016, 0.112, 0.355, 0x352D23
            )
        for k in [-0.43, 0.43]:
            deco(x + u + k, y + h / 2, z + t, 0.07, h + 0.03, 1.075, 0x625648)
    panel(-side * 3.05, 0.81, 1.37, 1.14, 0.11, 2.47, trim, "wood")
    for u in [-0.45, 0.45]:
        for t in [-1, 1]:
            panel(-side * 3.05 + u, 0.4, 1.37 + t, 0.09, 0.8, 0.09)

    # Visual joinery only. Positive u faces the porch, t follows the ridge.
    def detail(u, h, t, width, height, depth, colour, **kw):
        deco(x - side * u, y + h, z + t, width, height, depth, colour, **kw)

    iron, brass, ash = 0x37362F, 0xB6975E, 0xC7AC7F
    stain = [0x385F59, 0x674D41, 0x56614A, 0x52636A][idx % 4]
    # The outer canopy is pitched. Follow its underside with a pair of
    # knee braces, end grain blocks, iron shoes and a drip edge.
    detail(6.31, 2.562, -1.7, 0.108, 0.198, 4.52, 0xAA8765, tex="wood")
    detail(6.36, 2.635, -1.7, 0.061, 0.056, 4.54, iron)
    detail(6, 2.48, -1.7, 0.209, 0.17, 4.24, 0x957151, tex="wood")
    for t, inward in [(-3.58, 1), (0.18, -1)]:
        detail(
            6,
            2.105,
            t + inward * 0.315,
            0.133,
            0.142,
            0.9,
            0xAF8A64,
            tex="wood",
            a=-inward * 0.82,
            axis=0,
        )
        detail(
            5.69,
            2.205,
            t,
            1.15,
            0.12,
            0.115,
            0xA58965,
            tex="wood",
            a=side * 0.82,
            axis=2,
        )
        detail(
            5.32,
            2.657,
            t,
            1.57,
            0.125,
            0.137,
            0x916D51,
            tex="wood",
            a=side * 0.17,
            axis=2,
        )
        for h in (0.095, 1.82, 2.355):
            detail(6, h, t, 0.181, 0.104, 0.182, iron)
            detail(6.094, h, t, 0.017, 0.044, 0.044, brass, shape="sphere")
        detail(6, 0.284, t, 0.172, 0.254, 0.172, stain)
    # Split the solid-looking apron into planks over a darker joist.
    detail(6.135, -0.085, -1.72, 0.075, 0.125, 4.125, 0x634936, tex="wood")
    for k in range(16):
        detail(5.32, -0.003, -3.64 + k * 0.255, 1.58, 0.008, 0.012, 0x39271E)
    # Shallow cornices, a painted bead and two metal catches around
    # each long-wall window. The projecting sill casts a deep shadow.
    for f in (-1, 1):
        for face, extent in ((1, 4.64), (-1, 4.12)):
            detail(f * extent, 2.225, 0.52, 0.109, 0.122, 2.06, stain)
            detail(f * (extent + face * 0.031), 2.267, 0.52, 0.109, 0.021, 2.15, ash)
            detail(f * extent, 0.852, 0.52, 0.168, 0.081, 2.045, stain)
            detail(f * (extent + face * 0.03), 0.914, 0.52, 0.199, 0.04, 2.095, ash)
            for k in (-1, 1):
                detail(
                    f * (extent - 0.042 * face),
                    1.545,
                    0.52 + k * 0.882,
                    0.072,
                    1.25,
                    0.101,
                    stain,
                )
                detail(
                    f * (extent + 0.004 * face),
                    1.548,
                    0.52 + k * 0.846,
                    0.025,
                    1.25,
                    0.021,
                    ash,
                )
                detail(
                    f * (extent + 0.031 * face),
                    1.049,
                    0.52 + k * 0.885,
                    0.02,
                    0.118,
                    0.058,
                    iron,
                )
                detail(
                    f * (extent + 0.046 * face),
                    1.049,
                    0.52 + k * 0.885,
                    0.016,
                    0.035,
                    0.035,
                    brass,
                    shape="sphere",
                )
        # A boot board beside the open doorway, with directional grain.
        detail(f * 4.18, 0.126, 2.65, 0.105, 0.21, 2.48, 0xA67F56, tex="wood")
        detail(f * 4.155, 0.242, 2.65, 0.121, 0.036, 2.49, ash)
        for t in (-3.82, -1.205):
            detail(f * 4.171, 1.09, t, 0.086, 0.068, 0.17, iron)
        detail(f * 4.165, 2.408, -2.04, 0.114, 0.138, 1.994, 0xBE9667, tex="wood")
        detail(f * 4.18, 2.513, -2.04, 0.165, 0.061, 2.053, stain)
        # Recessed panelling and picture rail between the short-wall windows.
        detail(0, 0.104, f * 3.896, 8.29, 0.166, 0.076, stain)
        detail(0, 0.205, f * 3.873, 8.29, 0.033, 0.083, 0xC4A67C)
        detail(0, 2.465, f * 3.899, 8.32, 0.082, 0.085, 0x966B49, tex="wood")
        for u in (-1.9, 1.9):
            detail(u, 2.211, f * 3.804, 1.84, 0.117, 0.127, stain)
            detail(u, 0.912, f * 3.782, 1.768, 0.037, 0.222, ash)
            for k in (-1, 1):
                detail(u + k * 0.765, 1.54, f * 3.828, 0.105, 1.253, 0.091, stain)
    # Sheet-metal rain hood above the porch lamp. Carry the weight
    # back to the jamb with a hooked bracket, leaving the door clear.
    detail(4.611, 2.625, -1.14, 0.429, 0.045, 0.047, iron)
    detail(4.656, 2.578, -1.14, 0.051, 0.101, 0.051, brass)
    detail(4.652, 2.172, -1.14, 0.148, 0.042, 0.148, brass, shape="cylinder")
    for h in (2.264, 2.461):
        detail(4.773, h, -1.14, 0.017, 0.018, 0.226, iron)
    # An old wood rack holds both ends of the pile under the eave.
    for t in (1.45, 3.72):
        detail(4.965, 0.311, t, 0.835, 0.07, 0.071, 0xA57B51, tex="wood")
        detail(5.297, 0.37, t, 0.085, 0.955, 0.081, 0xAA865F, tex="wood")
        for h in (0.285, 0.796):
            detail(5.297, h, t, 0.099, 0.057, 0.099, iron)
    detail(5.32, -0.013, 2.581, 0.086, 0.137, 2.37, 0x9E7851, tex="wood")

    # Woven wool runner with a stepped border. Avoid covering the open
    # doorway thresholds or projecting into any furniture.
    rug = [0x6E3C32, 0x4A5146, 0x553832, 0x374D53][idx % 4]
    detail(0.15, 0.014, -1.614, 4.16, 0.013, 1.65, rug, tex="damask")
    for f in (-1, 1):
        for inset, colour, width in [(0.064, ash, 0.024), (0.12, stain, 0.047)]:
            detail(
                0.15,
                0.022,
                -1.614 + f * (0.825 - inset),
                4.16 - 2 * inset,
                0.003,
                width,
                colour,
            )
            detail(
                0.15 + f * (2.08 - inset),
                0.022,
                -1.614,
                width,
                0.003,
                1.65 - 2 * inset - width,
                colour,
            )
    # A framed, faded tapestry hung on the short wall.
    detail(0, 1.678, -3.89, 1.6, 1.036, 0.099, 0x603E27, tex="wood")
    detail(0, 1.678, -3.834, 1.501, 0.949, 0.036, brass)
    detail(
        0,
        1.678,
        -3.809,
        1.422,
        0.888,
        0.025,
        0x6E6656,
        tex="damask",
    )
    # Field maps pinned to a corkboard above the wireless.
    detail(3.399, 1.88, -3.885, 1.01, 0.905, 0.114, 0x856649, tex="wood")
    for k in (-1, 1):
        u = 3.399 + k * 0.217
        detail(u, 1.879, -3.818, 0.395, 0.644, 0.008, 0xD1BE92, a=k * 0.061, axis=2)
        detail(u, 2.15, -3.802, 0.029, 0.029, 0.024, 0x934032, shape="sphere")
        for j in range(5):
            detail(
                u,
                2.045 - 0.049 * j,
                -3.81,
                0.185 + 0.047 * (j % 3),
                0.011,
                0.005,
                0x665136,
            )
    # Rubber isolation pad, steel lifting handle and worn crate stencils.
    detail(2.87, 0.951, -3.185, 0.647, 0.019, 0.38, 0x332D28)
    detail(2.87, 0.592, -2.596, 0.545, 0.148, 0.021, 0x403E31)
    for u in (2.648, 3.092):
        detail(u, 0.592, -2.571, 0.031, 0.032, 0.042, brass, shape="sphere")
    detail(2.87, 0.596, -2.557, 0.419, 0.036, 0.04, 0x95816A)
    for j in range(3):
        detail(
            2.87, 0.236 + 0.037 * j, -2.634, 0.24 - j * 0.044, 0.014, 0.015, 0xC3AD87
        )
    # Corner gussets and thin ferrules meet the existing worktable legs.
    for k in (-1, 1):
        detail(3.05 + k * 0.45, 0.658, 1.37, 0.073, 0.144, 2.155, 0x8D6C43, tex="wood")
        for end in (-1, 1):
            detail(3.05 + k * 0.45, 0.075, 1.37 + end, 0.1, 0.11, 0.1, iron)
            detail(
                3.05 + k * 0.45,
                0.694,
                1.37 + end * 0.81,
                0.071,
                0.083,
                0.511,
                0xC9945D,
                a=end * 0.68,
                axis=0,
            )
    # The tall chest under the stovepipe is clad in riveted cast iron.
    # Stay on its existing footprint and leave room for the lower chest.
    detail(-2.6, 0.66, 2.194, 1.165, 1.315, 0.077, iron)
    detail(-2.6, 1.308, 2.81, 1.263, 0.056, 1.279, 0x535550)
    detail(-2.595, 0.791, 2.138, 0.861, 0.598, 0.052, 0x615B4C)
    detail(-2.595, 0.791, 2.104, 0.744, 0.48, 0.042, 0x262625)
    detail(-2.552, 0.31, 2.139, 0.655, 0.208, 0.056, 0x594F40)
    for k in range(6):
        detail(-2.775 + 0.089 * k, 0.318, 2.104, 0.041, 0.085, 0.017, 0x211E1C)
    for k in (-1, 1):
        detail(-2.985, 0.785 + k * 0.188, 2.081, 0.141, 0.069, 0.07, iron)
    detail(-2.208, 0.78, 2.062, 0.092, 0.092, 0.123, brass, shape="sphere")
    detail(-2.208, 0.708, 2.024, 0.039, 0.185, 0.04, brass)
    # Suspended brass lamp corresponding to the existing point light.
    detail(0, 2.944, 0.4, 0.119, 0.131, 2.802, 0xA17D56, tex="wood")
    detail(0, 2.862, 0, 0.152, 0.041, 0.152, iron, shape="cylinder")
    detail(0, 2.793, 0, 0.041, 0.119, 0.041, iron, shape="cylinder")
    detail(0, 2.738, 0, 0.218, 0.067, 0.218, brass, shape="cylinder")
    detail(0, 2.686, 0, 0.435, 0.05, 0.435, iron, shape="cylinder")
    detail(0, 2.55, 0, 0.201, 0.235, 0.201, 0xFFE6AD, shape="cylinder")
    m["decorations"][-1]["material"]["emissive"] = [61.0, 34.0, 12.0]
    detail(0, 2.424, 0, 0.218, 0.023, 0.218, brass, shape="cylinder")
    for a in range(4):
        detail(
            0.111 * sin(a * pi / 2),
            2.55,
            0.111 * cos(a * pi / 2),
            0.012,
            0.234,
            0.012,
            iron,
        )


for idx, (x, z) in enumerate(huts):
    spin(x, z, HUT_YAW.get(idx, 0), lambda: cabin(idx, x, z))


# A timber lookout on each bank, point-mirrored, overwatches one crossing
# from between the berm rows. The stair climbs from the side away from the
# creek. Kneel behind the 0.95 m board parapet, stand to fire over it.
def lookout(cx, cz, face):
    rng = random.Random(int(cx * 31 + cz))
    base = min(ground(cx + i, cz + k) for i in (-2, 2) for k in (-2, 2))
    risers = 11
    deck = base + 0.29 * risers
    wood = [0xB9AC98, 0xAA9C86, 0xC2B49C]
    # Corner posts run on up to carry the roof.
    for i in (-1.9, 1.9):
        for k in (-1.9, 1.9):
            g = ground(cx + i, cz + k)
            top = deck + 2.35
            solid("post", cx + i, (g + top) / 2, cz + k, 0.26, top - g, 0.26, hide=True)
            art.timber(cx + i, (g + top) / 2, cz + k, 0.26, top - g, 0.26, rng.choice(wood))
            # Diagonal braces between the posts below the deck.
        for k in (-1.9, 1.9):
            art.tube((cx - 1.9, base + 0.4, cz + k), (cx + 1.9, deck - 0.3, cz + k), 0.06, 0.06, 0x8F806B, 8)
    for i in (-1.9, 1.9):
        art.tube((cx + i, base + 0.4, cz - 1.9), (cx + i, deck - 0.3, cz + 1.9), 0.06, 0.06, 0x8F806B, 8)
    solid("wood", cx, deck - 0.08, cz, 4.2, 0.16, 4.2, hide=True)
    for j in range(12):
        art.timber(cx - 2.1 + 0.175 + j * 0.35, deck - 0.06, cz, 0.34, 0.06, 4.2, rng.choice(wood))
    art.timber(cx, deck - 0.2, cz, 4.3, 0.18, 0.2, 0x7E6E5A)
    # Parapet on all four sides, with the stair opening on the outer face.
    for side in (-1, 1):
        for along_z in (True, False):
            gap = along_z and side == face
            creek = along_z and side == -face
            segs = ((-2.1, -0.55), (0.55, 2.1)) if gap else ((-2.1, -0.8), (-0.8, 0.8), (0.8, 2.1)) if creek else ((-2.1, 2.1),)
            for seg in segs:
                a, b = seg
                L = b - a
                mid = (a + b) / 2
                if along_z:
                    px, pz, w, d = cx + side * 2.05, cz + mid, 0.09, L
                else:
                    px, pz, w, d = cx + mid, cz + side * 2.05, L, 0.09
                # Kneeling cover toward the creek; the other faces are
                # boarded to head height so the deck is not a 360° perch.
                tall = 1.9
                # The creek face is boarded to head height with one
                # firing slit, so the deck is a slit, not a balcony.
                slit = creek and seg == (-0.8, 0.8)
                for lo, hi in ((0, 1.225), (1.475, tall)) if slit else ((0, tall),):
                    solid("wood", px, deck + (lo + hi) / 2, pz, w, hi - lo, d, hide=True)
                if slit:
                    for e in (-0.5, 0.5):
                        sx, sz = (px, pz + e * 1.0) if along_z else (px + e * 1.0, pz)
                        sw, sd = (w, 0.6) if along_z else (0.6, d)
                        solid("wood", sx, deck + 1.35, sz, sw, 0.25, sd, hide=True)
                        art.timber(sx, deck + 1.35, sz, sw, 0.25, sd, rng.choice(wood))
                for row in range(round((tall - 0.1) / 0.235)):
                    y0 = 0.12 + row * 0.235
                    if slit and 1.1 < y0 + 0.11 < 1.6:
                        continue
                    art.timber(px, deck + y0, pz, w, 0.22, d, rng.choice(wood))
                art.timber(px, deck + tall + 0.02, pz, w + 0.06 * (not along_z), 0.07, d + 0.06 * along_z, 0x8A7B66)
    # Straight stair of 0.29 m risers, landing at the parapet opening.
    for n in range(1, risers + 1):
        sx = cx + face * (2.1 + risers * 0.35 - (n - 0.5) * 0.35)
        g = ground(sx, cz)
        top = base + 0.29 * n
        if top <= g + 0.05:
            continue
        solid("wood", sx, (g + top) / 2, cz, 0.35, top - g, 1.0, hide=True)
        art.timber(sx, top - 0.03, cz, 0.36, 0.06, 1.0, rng.choice(wood))
        for e in (-0.52, 0.52):
            art.timber(sx, (g + top) / 2, cz + e, 0.36, top - g, 0.05, 0x8F806B)
    # Shallow pitched tin roof, open on all sides for the view.
    ridge = deck + 2.75
    for f in (-1, 1):
        art.panel(
            "tin",
            [
                (cx - 2.6, ridge, cz),
                (cx + 2.6, ridge, cz),
                (cx + 2.6, ridge - 0.75, cz + f * 2.7),
                (cx - 2.6, ridge - 0.75, cz + f * 2.7),
            ],
            tint(0x9D8E80),
            [(0, 0), (2.6, 0), (2.6, 1.35), (0, 1.35)],
            (0, 0.964, 0.268 * f),
        )
        art.timber(cx, ridge - 0.75 - 0.03, cz + f * 2.68, 5.3, 0.06, 0.12, 0x6E604E)
    for i in (-1.9, 1.9):
        art.timber(cx + i, deck + 2.38, cz, 0.18, 0.18, 4.1, 0x84745F)
    art.timber(cx, ridge - 0.05, cz, 5.2, 0.12, 0.14, 0x84745F)


for cx, cz in towers:
    face = 1 if cx > 0 else -1
    lookout(cx, cz, face)
    # Two spruce screen the deck from the far bank.
    for X, Z in ((cx - 6, cz + 4 * face), (cx + 6, cz + 4 * face), (cx - 12 * face, cz - 3), (cx - 12 * face, cz + 3)):
        art.spruce(X, ground(X, Z) - 0.65, Z, 13)
        solid("trunk", X, ground(X, Z) + 3, Z, 0.4, 7, 0.4, hide=True)


def clear(x, z):
    return all(max(abs(x - u), abs(z - t)) > 9 for u, t in pads) and not (
        abs(x - river(z)) < 9 and min(abs(z - q) for q in BRIDGES) < 4
    )


# Retain the cover layout. Use a separate art seed so each stone can
# change its silhouette without re-rolling subsequent placements.
rocks = []


RING = [
    (ax + rr * cos(tau * k / n), az + rr * sin(tau * k / n))
    for ax, az in anchors
    for rr, n in ((8, 8), (16, 12))
    for k in range(n)
]


def rock(x, z, r, h):
    # Push a stone off any spawn ring site so no site lands inside it.
    for _ in range(3):
        for a, b in RING:
            d = sqrt((x - a) ** 2 + (z - b) ** 2)
            if d < r * 1.35 + 1.1:
                k = (r * 1.35 + 1.2 - d) / max(d, 0.1)
                x, z = x + (x - a) * k, z + (z - b) * k
    for ax, az in anchors:
        if any((x - a) ** 2 + (z - b) ** 2 < (r * 1.35 + 1.1) ** 2 for a, b in RING):
            d = max(0.1, sqrt((x - ax) ** 2 + (z - az) ** 2))
            if d < 24:
                f = (16 + r * 1.35 + 1.2) / d
                x, z = ax + (x - ax) * f, az + (z - az) * f
    y = ground(x, z)
    rocks.append((x, z, r))
    if h > 1.5 * r:
        # A tor, not a standing stone: a broad seated block with a capstone.
        art.boulder(x, y, z, min(2.65, r * 1.2), h * 0.6, ground)
        top = y + h * 0.51
        t = random.Random(round(x * 13 + z * 7)).uniform(0, tau)
        art.boulder(x + r * 0.22 * cos(t), top, z + r * 0.22 * sin(t), r * 0.8, h * 0.49, lambda a, b: top)
    else:
        art.boulder(x, y, z, r, h, ground)
    if abs(x - river(z)) < r + 2.9:
        for j in range(9):
            a = tau * j / 9
            u = x + cos(a) * r
            w = z + sin(a) * r * 0.86
            if abs(u - river(w)) < 2.93:
                art.froth(u, w, 0.31 + 0.11 * r, a)
    for _ in range(art.r.randrange(2, 7)):
        a = art.r.uniform(0, tau)
        u = x + r * cos(a)
        v = z + r * 0.8 * sin(a)
        size = r * art.r.uniform(0.09, 0.31)
        if any((u - a) ** 2 + (v - b) ** 2 < (size + 1.2) ** 2 for a, b in RING):
            continue
        art.crag(u, ground(u, v) - 0.04, v, size, size * 0.84, True)


# Fixed x, z, radius and height from the original cover layout.
# Keep the west bank's stones and mirror them through the centre crossing
# so both teams fight over the same cover.
west = [
    q
    for q in json.loads((Path(__file__).parent / "country/cover.json").read_bytes())
    if q[0] < river(q[1])
]
for x, z, r, h in west + [(-x, -z, r, h) for x, z, r, h in west]:
    if all((x - a) ** 2 + (z - b) ** 2 > (r + 6) ** 2 for a, b in towers):
        rock(x, z, r, h)
# Boulders in the creek bed break the channel into short sections, so the
# cut bank is cover rather than a 95 m gallery. Point mirrored.
bed = [(14, 1, 1.4, 1.5), (22, -1, 1.25, 1.35), (36, 1, 1.55, 1.7), (52, -1, 1.3, 1.45), (86, 1, 1.45, 1.6)]
for z, e, r, h in bed + [(-z, -e, r, h) for z, e, r, h in bed]:
    rock(river(z) + 1.4 * e, z, r, h)
# Open pockets on each bank get a waist-high outcrop.
for x, z, r, h in [(38, 7, 1.4, 1.5), (41, 50, 1.6, 1.7), (-30, -18, 1.35, 1.4)]:
    for k in (1, -1):
        rock(k * x, k * z, r, h)
def crib_wall(x, z, length, height, along_z, seed, backing=0, trunks=0):
    """A stacked round-log crib wall; optional trunks `backing` metres behind."""
    ends = ((x, z - length / 2), (x, z + length / 2)) if along_z else ((x - length / 2, z), (x + length / 2, z))
    # Seat the bottom log on the lowest ground so no end hangs over a slope.
    y = min(ground(x, z), *(ground(a, b) for a, b in ends)) - 0.05
    w, d = (0.7, length) if along_z else (length, 0.7)
    top = ground(x, z) + height
    solid("timber", x, (y + top) / 2, z, w, top - y, d, hide=True)
    rng = random.Random(seed)
    rows = max(2, round((top - y - 0.1) / 0.31))
    # The bottom course sits a hand's depth in the soil.
    h = y - 0.06
    for j in range(rows):
        col = rng.choice([0xC8BCAC, 0xB8AE9E, 0xD0C2AE, 0xB0A492, 0xC4BAAE])
        if j == 0:
            # Damp ground course: moss and soil stain.
            col = rng.choice([0x9CAA78, 0x94A27C, 0xA4AC80])
        elif j == 1:
            col = rng.choice([0xB0B08E, 0xB4AC90])
        r = rng.uniform(0.14, 0.19)
        h += r if j == 0 else r * 0.88
        a = length / 2 + rng.uniform(-0.1, 0.45)
        b = length / 2 + rng.uniform(-0.1, 0.45)
        sway = rng.uniform(-0.07, 0.07)
        if along_z:
            art.roundlog((x + sway, h, z - a), (x - sway, h + rng.uniform(-0.04, 0.04), z + b), r, col, rng, rng.uniform(0.8, 0.95), mat="bark")
        else:
            art.roundlog((x - a, h, z + sway), (x + b, h + rng.uniform(-0.04, 0.04), z - sway), r, col, rng, rng.uniform(0.8, 0.95), mat="bark")
        h += r * 0.88
    # A stake pins each end of the stack, on alternating faces.
    for sgn in (-1, 1) if length >= 4.5 else ():
        off = 0.42 * sgn * (1 if seed % 2 else -1)
        if along_z:
            X, Z = x + off, z + sgn * (length / 2 - 0.25)
        else:
            X, Z = x + sgn * (length / 2 - 0.25), z + off
        g = ground(X, Z)
        lean = rng.uniform(-0.06, 0.06)
        art.tube((X, g - 0.2, Z), (X + lean, top + 0.1, Z - lean), 0.06, 0.05, rng.choice([0x5E5446, 0x665A4A]), 6, caps=False, mat="log", exact=True)
    for e in range(trunks):
        t = (e - (trunks - 1) / 2) * min(2.6, length / max(1, trunks - 1))
        X, Z = (x + backing, z + t) if along_z else (x + t, z + backing)
        art.spruce(X, ground(X, Z) - 0.65, Z, rng.uniform(9, 14))
        solid("trunk", X, ground(X, Z) + 3, Z, 0.4, 7, 0.4, hide=True)


# Close the bench-to-bench lanes: cribs on the creek side of each crest.
for n, zz in enumerate((12, 17, 23, 40)):
    for side in (-1, 1):
        z = zz * side
        x = river(z) + side * 59
        crib_wall(x, z, 4.0, 1.9, True, 900 + n * 3 + side, backing=-side * 2.4, trunks=2)
# Corner overwatch near (±55, ±78): an outcrop and a spruce stand.
for k in (1, -1):
    rock(50 * k, 74 * k, 1.5, 2.6)
    corner = random.Random(950)
    for j in range(5):
        X, Z = k * (56 + corner.uniform(-3, 3)), k * (80 + corner.uniform(-3, 3))
        art.spruce(X, ground(X, Z) - 0.65, Z, corner.uniform(10, 16))
        solid("trunk", X, ground(X, Z) + 3, Z, 0.4, 7, 0.4, hide=True)
# Close the 185 m diagonal between the spawns at (-87,32) and (87,-32).
for k in (1, -1):
    crib_wall(-63.3 * k, 23.3 * k, 5.0, 2.5, True, 940 + k)
# Hard cover on the creek-side meadows, every ~11 m at 14-30 m from the water.
meadow_cover = random.Random(4243)
for n, zz in enumerate(range(-90, 91, 11)):
    for reach in (17, 27):
        z = zz + (5 if reach == 27 else 0) + meadow_cover.uniform(-2, 2)
        u = reach + meadow_cover.uniform(-2, 2)
        kind = (n + reach) % 2
        for side in (1, -1):
            Z = z * side
            X = river(Z) + side * u
            if abs(X) > 94 or abs(Z) > 94 or not clear(X, Z):
                continue
            if min(abs(Z - b) for b in BRIDGES) < 6 or any(
                (X - a) ** 2 + (Z - b) ** 2 < (r + 4) ** 2 for a, b, r in rocks
            ):
                continue
            if any(abs(X - a) < 8 and abs(Z - b) < 8 for a, b in towers):
                continue
            if kind:
                rock(X, Z, 1.2, 1.3)
            else:
                crib_wall(X, Z, 3.2, 1.25, (n % 3) != 0, 1000 + n * 4 + reach + side)
# Long-lane blockers: 197 m spawn-ring lanes at z = ±20.7.
for a in (1, -1):
    for b in (1, -1):
        crib_wall(58 * a, 20.7 * b, 5.0, 2.8, True, 1100 + 3 * a + b)
# Mid-bank tors 30 m from the creek break the corner-to-corner diagonals.
for n, zz in enumerate((15, 45, -15, -45)):
    for side in (1, -1):
        Z = zz * side
        rock(river(Z) + side * 30, Z, 2.3, 4.5)
# Knoll fronts at (∓20, ±32): a crib on the creek side, spruce behind.
for k in (1, -1):
    crib_wall(17 * k, -30 * k, 4.0, 2.2, True, 1120 + k, backing=3 * k, trunks=3)
# Last open patches near spawns and on the flanks.
holes = [(87, 47), (87, -47), (78, 66), (66, 87), (27, 69), (18, 63), (54, 30)]
for n, (x, z) in enumerate(holes):
    for k in (1, -1):
        X, Z = k * x, k * z
        if any((X - a) ** 2 + (Z - b) ** 2 < (r + 3) ** 2 for a, b, r in rocks):
            continue
        if n % 2:
            rock(X, Z, 1.4, 1.5)
        else:
            crib_wall(X, Z, 3.2, 1.25, n % 4 == 0, 1130 + n * 2 + k)
# Baffles off the covered-bridge portals close its 128 m axis lane.
for k in (1, -1):
    crib_wall(river(0) + 9.5 * k, 1.0 * k, 3.0, 2.2, True, 1150 + k)
    crib_wall(30 * k, 4 * k, 4.0, 1.8, True, 1152 + k)
# Valley ends: tors and a crib break the 150-175 m cross-valley lanes.
for k in (1, -1):
    rock(-22 * k, -82 * k, 2.5, 3.0)
    rock(-38 * k, -88 * k, 2.5, 3.0)
    crib_wall(-12 * k, -77 * k, 6.0, 2.0, False, 1160 + k, backing=-2.6 * k, trunks=2)
# A log screen off each footbridge head, beside the deck axis.
for bz in (-67, 67):
    for side in (-1, 1):
        crib_wall(river(bz) + side * 14, bz + side * 1.2, 4.0, 2.4, True, 1170 + bz + side)
# Creek-bed blocks break the 70 m crouched gallery under the covered bridge.
for zz in (-18, 18):
    rock(river(zz) + (0.9 if zz > 0 else -0.9), zz, 1.3, 1.3)
# Spawn-band cover at |x| 78-92.
for n, (x, z) in enumerate([(84, 12), (80, 52), (91, 22.5), (78, 44)]):
    for k in (1, -1):
        X, Z = k * x, k * z
        if any((X - a) ** 2 + (Z - b) ** 2 < (r + 3) ** 2 for a, b, r in rocks):
            continue
        if n % 2:
            rock(X, Z, 1.5, 1.5)
        else:
            crib_wall(X, Z, 3.0, 1.3, n % 4 == 0, 1180 + n * 2 + k)
# Screen the flank anchor's ring sites from the far bank.
for k in (1, -1):
    crib_wall(-68.5 * k, 51 * k, 7.0, 2.5, True, 1190 + k, backing=2.2 * k, trunks=2)


def clump(X, Z, seed, n=3, spread=2.5):
    rng = random.Random(seed)
    for _ in range(n):
        U, V = X + rng.uniform(-spread, spread), Z + rng.uniform(-spread, spread)
        art.spruce(U, ground(U, V) - 0.65, V, rng.uniform(10, 15))
        solid("trunk", U, ground(U, V) + 3, V, 0.4, 7, 0.4, hide=True)


# Cycle 11: close the boundary strips, the rear E-W lanes and the ridge lines.
for k in (1, -1):
    for n, z in enumerate((-62, -10, 44)):
        crib_wall(94.8 * k, z * k, 10.0, 2.6, False, 1300 + n * 2 + k)
    crib_wall(68 * k, 0, 6.0, 2.5, True, 1310 + k)
    crib_wall(-82 * k, -52 * k, 5.0, 1.8, False, 1312 + k)
    rock(96 * k, -17 * k, 1.5, 2.2)
    for n, (x, z) in enumerate(((-67, 88), (68, -82), (65, -94))):
        crib_wall(x * k, z * k, 4.0, 1.4, n % 2 == 0, 1320 + n * 2 + k)
    # Knoll perch: a creek-side crib and a spruce clump cut its overwatch.
    crib_wall(-36 * k, -36 * k, 4.0, 1.4, True, 1330 + k)
    clump(-33.5 * k, -41.5 * k, 1332 + k, 3, 1.8)
    # Creek-bed stone between the footbridge and the next jam.
    rock(river(60 * k), 60 * k, 1.1, 2.0)
for a in (1, -1):
    for b in (1, -1):
        crib_wall(70 * a, 50 * b, 5.0, 2.5, True, 1340 + 2 * a + b)
        rock(89 * a, 89 * b, 2.0, 3.0)
        for n, (x, z) in enumerate(((72, 78), (30, 84), (55, 90))):
            crib_wall(x * a, z * b, 5.0, 2.6, n == 1, 1350 + n * 4 + 2 * a + b)
# Footbridge exits dogleg past an offset crib.
for bz in (-67, 67):
    for side in (-1, 1):
        crib_wall(river(bz) + side * 9.5, bz + side * 1.5, 4.0, 1.6, True, 1370 + bz + side)


def platform(cx, cz, face, seed):
    """A raised log deck, 2.5 m up, with a creek-side parapet and a back stair."""
    rng = random.Random(seed)
    y0 = ground(cx, cz)
    top = y0 + 2.5
    w, d = 3.0, 4.0  # x by z
    solid("wood", cx, top - 0.15, cz, w, 0.3, d, hide=True)
    for row in range(9):
        art.timber(cx - w / 2 + 0.17 + row * 0.333, top - 0.06, cz, 0.32, 0.12, d, rng.choice([0x9C8A72, 0x8E7E68, 0xA6937A]))
    for ex in (-1, 1):
        for ez in (-1, 1):
            px, pz = cx + ex * (w / 2 - 0.15), cz + ez * (d / 2 - 0.15)
            g = ground(px, pz) - 0.3
            art.roundlog((px, g, pz), (px, top - 0.12, pz), 0.15, 0x9C8E7C, rng, 0.9)
            solid("post", px, (g + top) / 2, pz, 0.3, top - g, 0.3, hide=True)
    # Cribbed sides under the deck read as a solid log bastion.
    for row in range(7):
        h = y0 + 0.2 + row * 0.31
        for ez in (-1, 1):
            art.roundlog((cx - w / 2, h, cz + ez * (d / 2 - 0.15)), (cx + w / 2, h, cz + ez * (d / 2 - 0.15)), 0.15, 0xA89A88, rng)
        art.roundlog((cx + face * (w / 2 - 0.15), h, cz - d / 2), (cx + face * (w / 2 - 0.15), h, cz + d / 2), 0.15, 0xA89A88, rng)
    solid("wood", cx + face * (w / 2 - 0.15), y0 + 1.1, cz, 0.3, 2.2, d, hide=True)
    for ez in (-1, 1):
        solid("wood", cx, y0 + 1.1, cz + ez * (d / 2 - 0.15), w, 2.2, 0.3, hide=True)
    # Creek-face parapet, waist high, with a central firing gap.
    for a, b in ((-2.0, -0.45), (0.45, 2.0)):
        zc = cz + (a + b) / 2
        solid("wood", cx + face * (w / 2 - 0.1), top + 0.5, zc, 0.2, 1.0, b - a, hide=True)
        for r in range(3):
            art.roundlog((cx + face * (w / 2 - 0.1), top + 0.14 + 0.3 * r, cz + a), (cx + face * (w / 2 - 0.1), top + 0.14 + 0.3 * r, cz + b), 0.13, 0x9C8E7C, rng)
    # Back stair: 0.3 m risers.
    for i in range(1, 9):
        sx = cx - face * (w / 2 + 0.28 + (8 - i) * 0.55)
        st = y0 + 0.3 * i - 0.1
        g = ground(sx, cz) - 0.2
        if st <= g + 0.1:
            continue
        solid("wood", sx, (g + st) / 2, cz, 0.56, st - g, 1.2, hide=True)
        art.timber(sx, st - 0.06, cz, 0.54, 0.12, 1.2, rng.choice([0x9C8A72, 0x8E7E68]))
        art.timber(sx, (g + st) / 2, cz - 0.55, 0.5, st - g, 0.1, 0x7E6E58)
        art.timber(sx, (g + st) / 2, cz + 0.55, 0.5, st - g, 0.1, 0x7E6E58)


for k in (1, -1):
    X, Z = -60 * k, -10 * k
    near = [(a, b) for a, b, r in rocks if (X - a) ** 2 + (Z - b) ** 2 < (r + 5) ** 2]
    if near:
        print("platform near rock", X, Z, near)
    platform(X, Z, k, 1200 + k)
# Bank-top power positions: cribs, a rock and a spruce clump.
for k in (1, -1):
    crib_wall(-28 * k, 30 * k, 7.0, 1.8, True, 1210 + k)
    crib_wall(-34 * k, 4 * k, 6.0, 1.8, True, 1212 + k)
    rock(-17 * k, 33 * k, 1.6, 2.4)
    stand = random.Random(1214 + k)
    for X, Z in ((-40, 27), (-43, 31), (-41, 34)):
        X, Z = X * k + stand.uniform(-0.5, 0.5), Z * k + stand.uniform(-0.5, 0.5)
        art.spruce(X, ground(X, Z) - 0.65, Z, stand.uniform(10, 15))
        solid("trunk", X, ground(X, Z) + 3, Z, 0.4, 7, 0.4, hide=True)
# Rear rocks behind the spawn flanks, a shield for the inner ring sites,
# and two cribs on the north-west approach to the jam.
for k in (1, -1):
    rock(70 * k, -56 * k, 1.8, 2.6)
    rock(64 * k, -68 * k, 1.8, 2.6)
    crib_wall(-79 * k, 22 * k, 8.0, 1.8, False, 1220 + k)
    crib_wall(-48 * k, 38 * k, 4.0, 1.4, False, 1222 + k)
    crib_wall(-32 * k, 40 * k, 4.0, 1.4, False, 1224 + k)
    # A spruce on the exposed creek-side ring site retires it.
    X, Z = -66 * k, -32 * k
    art.spruce(X, ground(X, Z) - 0.65, Z, 13)
    solid("trunk", X, ground(X, Z) + 3, Z, 0.4, 7, 0.4, hide=True)
    crib_wall(-63.2 * k, -34 * k, 4.0, 1.8, True, 1226 + k)
# Rim-to-rim screens at u 30-46 on the long cross-valley lines.
for n, (x, z) in enumerate([(36, -66), (42, -78), (34, -90), (44, -86), (40, -40), (30, -30)]):
    for k in (1, -1):
        X, Z = k * x, k * z
        if any((X - a) ** 2 + (Z - b) ** 2 < (r + 3) ** 2 for a, b, r in rocks):
            continue
        if n % 2:
            screen = random.Random(1240 + n * 2 + k)
            for j in range(2):
                U, V = X + screen.uniform(-2.5, 2.5), Z + screen.uniform(-2.5, 2.5)
                art.spruce(U, ground(U, V) - 0.65, V, screen.uniform(10, 16))
                solid("trunk", U, ground(U, V) + 3, V, 0.4, 7, 0.4, hide=True)
        else:
            crib_wall(X, Z, 5.0, 2.0, True, 1250 + n * 2 + k)
# A ring-site screen on the 85 m lines from the far inner bank.
for k in (1, -1):
    crib_wall(-67 * k, -19 * k, 6.0, 2.0, True, 1262 + k)
# Half-channel log jams: the creek bed becomes a covered but broken route.
for n, zz in enumerate((15, 30, 45, 80)):
    for k in (1, -1):
        Z = zz * k
        bank = k * (1 if n % 2 else -1)
        X = river(Z) + bank * 0.6
        y0 = min(ground(X + e, Z) for e in (-2, 0, 2)) - 0.05
        # A dam to eye height across the bed, one 1.2 m gap at the far bank.
        H = 2.2 if n in (0, 2) else 1.8
        solid("timber", X, y0 + H / 2, Z, 4.9, H, 0.9, hide=True)
        tangle = random.Random(1270 + n * 2 + k)
        # Flood-stranded logs: crossed, tilted, one end up on the bank.
        for j in range(7 if H > 2 else 6):
            yaw = tangle.uniform(-0.45, 0.45)
            L = tangle.uniform(4.6, 6.2)
            cx, cz = X + tangle.uniform(-0.5, 0.5), Z + tangle.uniform(-0.45, 0.45)
            dx, dz = cos(yaw) * L / 2, sin(yaw) * L / 2
            ax, az, bx2, bz2 = cx - dx, cz - dz, cx + dx, cz + dz
            ya = min(y0 + H - 0.2, max(ground(ax, az), y0) + 0.18 + 0.32 * j * (0.6 + 0.4 * tangle.random()))
            yb = min(y0 + H - 0.2, max(ground(bx2, bz2), y0) + 0.18 + 0.32 * j * (0.6 + 0.4 * tangle.random()))
            r = tangle.uniform(0.15, 0.24)
            art.roundlog((ax, ya, az), (bx2, yb, bz2), r, tangle.choice([0xA89C8A, 0x968A7A, 0xB0A492, 0x8A8070]), tangle, tangle.uniform(0.7, 0.9), mat="bark")
        for j in range(6):
            a = (X + tangle.uniform(-2, 2), y0 + tangle.uniform(0.2, 1.2), Z + tangle.uniform(-0.8, 0.8))
            t = tangle.uniform(0, tau)
            ln = tangle.uniform(0.8, 2.0)
            b = (a[0] + cos(t) * ln, a[1] + tangle.uniform(-0.3, 0.6), a[2] + sin(t) * ln * 0.6)
            art.tube(a, b, tangle.uniform(0.04, 0.08), 0.02, 0x6A6052, 6, exact=True)
# Cycle 12: cover on the outer knolls and the near-bank overlook, screens in
# the berm gaps, and stubs at the open spawn-flank bins.
for k in (1, -1):
    rock(-53 * k, -45 * k, 1.4, 2.2)
    crib_wall(-49 * k, -41 * k, 4.0, 1.4, False, 1400 + k)
    rock(-11 * k, 43 * k, 2.0, 3.0)
    clump(-20 * k, 38 * k, 1402 + k, n=3, spread=1.6)
    crib_wall(-88 * k, 32 * k, 3.0, 1.6, True, 1404 + k)
    crib_wall(-88 * k, -6 * k, 3.0, 1.4, False, 1406 + k)
    crib_wall(-86 * k, -11 * k, 3.0, 1.4, True, 1408 + k)
for side in (-1, 1):
    for n, (u, zz) in enumerate(((24, -35.5), (24, 26.5), (38, 19), (38, -43))):
        z = zz * side
        crib_wall(river(z) + side * u, z, 3.5, 2.0, True, 1410 + n * 2 + side)
# Staggered hard cover through the mid-bank gallery: cribs and boulder
# pairs alternate between u = 22 and u = 38, so no two line up across the
# creek. Point mirrored.
for n, (x, z) in enumerate([(44, 4), (54, -76), (-45, 64), (-45, 55), (35, -60), (12, -60)]):
    for k in (1, -1):
        X, Z = k * x, k * z
        if not clear(X, Z) and n not in (0,):
            continue
        if n % 2 == 0:
            crib_wall(X, Z, 6.0, 2.2, True, 2100 + n * 2 + k)
        else:
            rock(X, Z, 1.3, 2.0)
            rock(X + 2.6 * k, Z + 1.8 * k, 1.1, 1.6)
# Rim clumps break the corner-to-corner lanes where they leave the rim.
for n, (x, z) in enumerate([(70, 62), (60, 82), (40, 84)]):
    for k in (1, -1):
        X, Z = k * x, k * z
        rock(X, Z, 1.8, 2.5)
        stand = random.Random(2200 + n * 2 + k)
        for e in range(2):
            a = pi * e + stand.uniform(0, 1)
            TX, TZ = X + 3.4 * cos(a), Z + 3.4 * sin(a)
            art.spruce(TX, ground(TX, TZ) - 0.65, TZ, stand.uniform(11, 15))
            solid("trunk", TX, ground(TX, TZ) + 3, TZ, 0.6, 7, 0.6, hide=True)
# A crouch lip at the top of every climb-out, off the ramp axis.
for z0 in RAMPS:
    if z0 in BRIDGES:
        continue
    for side in (-1, 1):
        Z = z0 + 2 * side
        X = river(Z) + side * 10.5
        g = ground(X, Z)
        solid("timber", X, g + 0.55, Z, 0.7, 1.1, 4.0, hide=True)
        lip = random.Random(2300 + z0 * 3 + side)
        for j in range(3):
            r = lip.uniform(0.17, 0.21)
            h = g - 0.04 + r + j * 0.36
            art.roundlog((X, h, Z - 2.1), (X + lip.uniform(-0.06, 0.06), h, Z + 2.1), r, lip.choice([0xC8BCAC, 0xB8AE9E, 0xB0A492]), lip, mat="bark")
# Break the 64 m lane between the two spawns of a bank.
for k in (1, -1):
    crib_wall(86 * k, 0, 6.0, 2.0, False, 960 + k)
# Fill the open patches that are far from any cover.
for n, (x, z) in enumerate([(-82, -55), (-62, 72), (-38, 62), (-16, -72), (-54, -9)]):
    for k in (1, -1):
        X, Z = k * x, k * z
        if n % 2:
            crib_wall(X, Z, 3.6, 1.3, n % 4 == 1, 970 + n * 2 + k, backing=0, trunks=0)
        else:
            rock(X, Z, 1.4, 1.5)
# Staggered bank-head walls at both ends of every crossing.
for j, bz in enumerate(BRIDGES):
    for side in (-1, 1):
        for reach, dz in ((7, 3), (10, -3)):
            Z = bz + dz * side
            crib_wall(river(Z) + side * reach, Z, 3.0, 1.15, True, 980 + j * 8 + reach + side)
    # A channel boulder up- and downstream of each deck.
    for dz in (-4.5, 4.5):
        Z = bz + dz
        rock(river(Z) + 0.6 * (1 if dz > 0 else -1), Z, 0.95, 1.4)
# A broken screen along the spawn bench crest: outcrops alternate with log
# cribs backed by a few spruce, so the two benches cannot duel end to end.
for n, zz in enumerate(range(-54, 55, 6)):
    if abs(zz) < 6:
        continue
    for side in (-1, 1):
        z = zz * side
        u = 64 + 1.5 * (-1) ** n
        x = river(z) + side * u
        if n % 2:
            rock(x, z, 1.8, 2.6)
            continue
        y = ground(x, z)
        solid("timber", x, y + 1.1, z, 0.7, 2.2, 4.5, hide=True)
        crib = random.Random(n * 31 + side)
        for j in range(7):
            col = crib.choice([0xC8BCAC, 0xB8AE9E, 0xD0C2AE, 0xB0A492]) if j else crib.choice([0x9CAA78, 0x94A27C])
            art.roundlog(
                (x, y + 0.1 + 0.31 * j, z - 2.25 - crib.uniform(0, 0.3)),
                (x, y + 0.1 + 0.31 * j, z + 2.25 + crib.uniform(0, 0.3)),
                0.165, col, crib, mat="bark",
            )
        for e in (-1.4, 1.4):
            X, Z = x + side * 2.6, z + e + crib.uniform(-0.5, 0.5)
            for a, b in RING:
                d = sqrt((X - a) ** 2 + (Z - b) ** 2)
                if d < 1.8:
                    X, Z = (a + (X - a) * 1.8 / d, b + (Z - b) * 1.8 / d) if d > 0.05 else (a + side * 1.8, b)
            art.spruce(X, ground(X, Z) - 0.65, Z, crib.uniform(9, 14))
            solid("trunk", X, ground(X, Z) + 3, Z, 0.4, 7, 0.4, hide=True)

# The middle berm is the grandstand row: break its crest with alternating
# outcrops and log cribs, each crib backed by two trunks.
_, phase, _ = BERMS[1]
for n, zz in enumerate(range(-94, 95, 7)):
    p = (zz + phase + 200) % 31
    if not 3 < p < 19 or min(abs(zz - b) for b in BRIDGES) < 7:
        continue
    for side in (-1, 1):
        z = zz * side
        x = river(z) + side * 38
        if abs(x) > 95 or any(
            abs(x - a) < 9.5 and abs(z - b) < 9.5 for a, b in huts + towers
        ):
            continue
        if n % 2:
            rock(x, z, 1.6, 2.2)
            continue
        y = ground(x, z)
        solid("timber", x, y + 1.0, z, 0.6, 2.0, 4.0, hide=True)
        crib = random.Random(n * 37 + side + 500)
        for j in range(6):
            col = crib.choice([0xC8BCAC, 0xB8AE9E, 0xD0C2AE, 0xB0A492]) if j else crib.choice([0x9CAA78, 0x94A27C])
            art.roundlog(
                (x, y + 0.1 + 0.31 * j, z - 2.0 - crib.uniform(0, 0.3)),
                (x, y + 0.1 + 0.31 * j, z + 2.0 + crib.uniform(0, 0.3)),
                0.16, col, crib, mat="bark",
            )
        for e in (-1.3, 1.3):
            X, Z = x + side * 2.4, z + e + crib.uniform(-0.4, 0.4)
            for a, b in RING:
                d = sqrt((X - a) ** 2 + (Z - b) ** 2)
                if d < 1.8:
                    X, Z = (a + (X - a) * 1.8 / d, b + (Z - b) * 1.8 / d) if d > 0.05 else (a + side * 1.8, b)
            art.spruce(X, ground(X, Z) - 0.65, Z, crib.uniform(9, 14))
            solid("trunk", X, ground(X, Z) + 3, Z, 0.4, 7, 0.4, hide=True)
# Small trunk stands on the slope ramparts the berm screen does not reach.
for i, (x, z) in enumerate([(45, 42), (39, 42), (36, -3), (18, 42)]):
    stand_rng = random.Random(700 + i)
    spots = [(stand_rng.uniform(-3, 3), stand_rng.uniform(-3, 3)) for _ in range(3)]
    heights = [stand_rng.uniform(10, 16) for _ in spots]
    for k in (1, -1):
        for (dx, dz), h in zip(spots, heights):
            X, Z = k * (x + dx), k * (z + dz)
            if any(abs(X - a) < 7 and abs(Z - b) < 7 for a, b in huts):
                continue
            art.spruce(X, ground(X, Z) - 0.65, Z, h)
            solid("trunk", X, ground(X, Z) + 3, Z, 0.4, 7, 0.4, hide=True)


def woodpile(x, z, along_z, seed, cols=11):
    """A stacked cord of split firewood between two stakes."""
    y = ground(x, z)
    w = 0.3 * cols
    rows = 5
    # Match the 27 cm course pitch. Five rows clear a crouched head
    # (1.25 m) while leaving room under the standing sight line (1.55 m).
    height = rows * 0.27
    width, depth = (1.15, w) if along_z else (w, 1.15)
    object_id = f"woodpile-{seed}"
    assert object_id not in m["scene_objects"], object_id
    m["scene_objects"][object_id] = {"solid": len(m["solids"]), "label": "Log pile"}
    solid("wood", x, y + height / 2, z, width, height, depth, hide=True)
    with art.scene_object(object_id):
        pile = random.Random(seed)
        for j in range(rows):
            for k in range(cols - (j == rows - 1) * pile.randrange(0, 2)):
                o = -w / 2 + 0.15 + 0.3 * k + 0.13 * (j % 2) - 0.065
                if o > w / 2 - 0.1:
                    continue
                h = y + 0.13 + 0.27 * j
                near = -0.55 - pile.uniform(0, 0.08)
                far = 0.55 + pile.uniform(0, 0.08)
                shade = pile.choice([0xC8B496, 0xB09878, 0xBCA888])
                # Two halves from the middle, so both faces of the cord show end grain.
                for end, e in ((far, -1), (near, 1)):
                    if along_z:
                        art.log(x, x + end, h, z + o, e, shade)
                    else:
                        art.log(z, z + end, h, x + o, e, shade, along_z=True)
        for e in (-1, 1):
            if along_z:
                art.timber(x, y + height / 2, z + e * (w / 2 + 0.06), 0.09, height + 0.2, 0.09, 0x7E6C55)
            else:
                art.timber(x + e * (w / 2 + 0.06), y + height / 2, z, 0.09, height + 0.2, 0.09, 0x7E6C55)


def shed(x, z, seed, pile_offset):
    """A small plank woodshed, 3 x 4 m, with a lean-to tin roof."""
    y = ground(x, z)
    side = 1 if x > 0 else -1
    solid("wood", x, y + 1.2, z, 3.0, 2.4, 4.0, hide=True)
    rng = random.Random(seed)
    for u in (-1.45, 1.45):
        for k in range(8):
            t = -1.75 + k * 0.5
            art.timber(x + u, y + 1.15, z + t, 0.06, 2.3 + 0.2 * u * side, 0.49, rng.choice([0xBDA88C, 0xAE9A80, 0xC4B49A]))
    for t in (-1.95, 1.95):
        for k in range(6):
            u = -1.25 + k * 0.5
            art.timber(x + u, y + 1.2, z + t, 0.49, 2.4, 0.06, rng.choice([0xBDA88C, 0xAE9A80, 0xC4B49A]))
    lo, hi = y + 2.35, y + 2.75
    pts = [(x - 1.75, lo if side > 0 else hi, z - 2.25), (x - 1.75, lo if side > 0 else hi, z + 2.25),
           (x + 1.75, hi if side > 0 else lo, z + 2.25), (x + 1.75, hi if side > 0 else lo, z - 2.25)]
    art.panel("tin", pts if side > 0 else pts[::-1], tint(0x8C8076), [(0, 0), (4.5, 0), (4.5, 3.5), (0, 3.5)])
    art.panel("board", pts[::-1] if side > 0 else pts, tint(0x9C8A72), [(0, 0), (4.5, 0), (4.5, 3.5), (0, 3.5)])
    # Freestanding on the flatter end of each shed, with room to fire
    # from the gap between the wall and the stack.
    dx, dz = pile_offset
    woodpile(x + side * dx, z + side * dz, False, seed + 1, cols=7)


def fence(x, z, a, seed):
    """A 6 m stacked-log fence, 1.2 m high, turned by a radians."""
    y = ground(x, z)
    solid("timber", x, y + 0.6, z, 6, 1.2, 0.4, a=a, hide=True)
    ca, sa = cos(a), sin(a)
    rng = random.Random(seed)
    for j in range(4):
        h = y + 0.16 + 0.3 * j
        art.roundlog(
            (x - 3.1 * ca, h, z + 3.1 * sa),
            (x + 3.1 * ca, h, z - 3.1 * sa),
            0.155, rng.choice([0xC8BCAC, 0xB8AE9E, 0xD0C2AE, 0xB0A492]), rng, mat="bark",
        )
    for e in (-2.6, 2.6):
        art.timber(x + e * ca, y + 0.75, z - e * sa, 0.14, 1.5, 0.14, 0x7E6C55)


def wheel(z):
    """NE landmark: an overshot water wheel on the east bank with its flume."""
    cx, cy, R = river(z) + 2.4, 1.6, 1.9
    solid("wood", cx, cy, z, 0.9, 2 * R, 2 * R, hide=True)
    rim = [0x8E7A64, 0x7F6C58]
    for e in (-0.36, 0.36):
        pts = [(cx + e, cy + R * cos(tau * k / 20), z + R * sin(tau * k / 20)) for k in range(21)]
        for a, b in zip(pts, pts[1:]):
            art.tube(a, b, 0.07, 0.07, rim[0], 6)
        for k in range(8):
            t = tau * k / 8 + 0.2
            art.tube((cx + e, cy, z), (cx + e, cy + R * cos(t), z + R * sin(t)), 0.06, 0.05, rim[1], 6)
    for k in range(20):
        t = tau * (k + 0.5) / 20
        c, s = cos(t), sin(t)
        quad = [
            (cx - 0.4, cy + (R - 0.55) * c, z + (R - 0.55) * s),
            (cx + 0.4, cy + (R - 0.55) * c, z + (R - 0.55) * s),
            (cx + 0.4, cy + (R + 0.05) * c, z + (R + 0.05) * s),
            (cx - 0.4, cy + (R + 0.05) * c, z + (R + 0.05) * s),
        ]
        shade = tint(0xA08C74, 0.8 + 0.25 * sin(k * 2.3))
        art.panel("board", quad, shade, [(0, 0), (0.3, 0), (0.3, 0.25), (0, 0.25)])
        art.panel("board", quad[::-1], shade, [(0, 0), (0.3, 0), (0.3, 0.25), (0, 0.25)])
    art.tube((cx - 0.8, cy, z), (cx + 3.4, cy, z), 0.11, 0.11, 0x4A4440, 10)
    bank = river(z) + 5.6
    by = min(ground(bank, z), cy - 0.2)
    for t in (-0.5, 0.5):
        art.timber(bank - 0.6, (by + cy + 0.2) / 2, z + t, 0.3, cy + 0.2 - by + 0.4, 0.3, 0x7E6C55)
    art.timber(bank - 0.6, cy + 0.25, z, 0.5, 0.3, 1.4, 0x6E5C48)
    solid("wood", bank - 0.6, (by + cy) / 2, z, 0.5, cy - by + 0.6, 1.4, hide=True)
    # The flume feeds the top of the wheel from upstream on trestles.
    top = cy + R + 0.25
    a, b = z + 0.3, z + 10
    art.timber(cx, top, (a + b) / 2, 0.9, 0.08, b - a, 0x8A765E)
    for e in (-0.45, 0.45):
        art.timber(cx + e, top + 0.22, (a + b) / 2, 0.08, 0.45, b - a, 0x927E66)
    for zz in (z + 4, z + 7, z + 10):
        for e in (-0.5, 0.5):
            art.tube((cx + e, -0.1, zz), (cx + e, top - 0.05, zz), 0.09, 0.08, 0x7A6852, 8)
            solid("trunk", cx + e, top / 2, zz, 0.18, top, 0.18, hide=True)
        art.tube((cx - 0.5, 0.4, zz), (cx + 0.5, top - 0.4, zz), 0.05, 0.05, 0x7A6852, 6)


def sawmill(z):
    """SW landmark: a log deck in the shallows under a circular-saw frame."""
    cx = river(z) - 2.4
    solid("timber", cx, 0.8, z, 1.3, 1.6, 4.4, hide=True)
    deck = random.Random(611)
    for j, (dx, dy) in enumerate([(-0.33, 0.3), (0.33, 0.3), (0, 0.85), (-0.33, 1.38), (0.33, 1.38)]):
        art.roundlog(
            (cx + dx, dy, z - 2.2 - deck.uniform(0, 0.4)),
            (cx + dx, dy + 0.05, z + 2.2 + deck.uniform(0, 0.4)),
            0.31, deck.choice([0x9C8E7C, 0xA89A88, 0x8E8170]), deck, 0.85,
        )
    bank = river(z) - 6.2
    by = ground(bank, z)
    # Carriage rails, two frame posts with a header and the blade.
    for e in (-0.6, 0.6):
        art.timber(bank + e, by + 0.12, z, 0.2, 0.24, 9, 0x6E5C48)
    for t in (-0.9, 0.9):
        art.timber(bank - 1.1, by + 1.6, z + t, 0.28, 3.2, 0.28, 0x7E6C55)
        solid("trunk", bank - 1.1, by + 1.6, z + t, 0.28, 3.2, 0.28, hide=True)
    art.timber(bank - 1.1, by + 3.3, z, 0.34, 0.3, 2.4, 0x6E5C48)
    art.tube((bank - 0.15, by + 1.05, z), (bank + 0.15, by + 1.05, z), 0.78, 0.78, 0x5E5A56, 28, mat="tin")
    art.tube((bank - 0.35, by + 1.05, z), (bank - 1.1, by + 1.05, z), 0.07, 0.07, 0x3E3A36, 8, mat="tin")
    woodpile(bank - 5.2, z - 0.5, False, 612, cols=8)
    solid("timber", bank, by + 0.55, z, 1.6, 1.1, 2.2, hide=True)
    art.roundlog((bank, by + 0.55, z - 2.6), (bank, by + 0.6, z + 2.6), 0.42, 0x9A8C78, deck, 0.9)


def belfry(x, z):
    """NW landmark: a tall timber bell frame with a corrugated metal cap."""
    y = ground(x, z)
    H = 7.0
    for dx in (-1.1, 1.1):
        for dz in (-1.1, 1.1):
            art.tube((x + dx * 1.25, y - 0.2, z + dz * 1.25), (x + dx, y + H, z + dz), 0.13, 0.11, 0x7A6852, 8)
            solid("trunk", x + dx * 1.1, y + H / 2, z + dz * 1.1, 0.26, H, 0.26, hide=True)
    for h in (2.4, 4.8):
        for a, b in [((-1, -1), (1, -1)), ((1, -1), (1, 1)), ((1, 1), (-1, 1)), ((-1, 1), (-1, -1))]:
            k = 1.25 - 0.15 * h / H
            art.tube((x + a[0] * k, y + h, z + a[1] * k), (x + b[0] * k, y + h + 1.1, z + b[1] * k), 0.06, 0.06, 0x7A6852, 6)
    art.timber(x, y + H - 0.1, z, 2.6, 0.24, 2.6, 0x6E5C48)
    # Both materials are double-sided. Separate the decking from the
    # corrugated skin and close the exposed edges so they never fight.
    base = y + H
    uv = [(0, 0), (3, 0), (3, 1.5), (0, 1.5)]
    for f in (-1, 1):
        eave = z + 1.6 * f
        top = [(x - 1.6, base + 0.1, eave), (x + 1.6, base + 0.1, eave),
               (x + 1.6, base + 1.4, z), (x - 1.6, base + 1.4, z)]
        deck = [(a, b - 0.14, c) for a, b, c in top]
        art.panel("tin", top[::f], tint(0xA8735A), uv)
        art.panel("board", deck[::-f], tint(0x8C7A62), uv)
        for i, j in ((0, 1), (1, 2), (3, 0)):
            edge = [top[i], deck[i], deck[j], top[j]]
            art.panel("board", edge[::f], tint(0x776047), [(0, 0), (0, 0.1), (2, 0.1), (2, 0)])
        # Wall plates carry the slopes at the edge of the bell platform.
        art.timber(x, base + 0.15, z + f * 1.2, 2.58, 0.3, 0.18, 0x735A40)
        art.timber(x + f * 1.15, base + 0.64, z, 0.15, 1.28, 0.15, 0x775E45)
    art.tube((x - 1.64, base + 1.39, z), (x + 1.64, base + 1.39, z),
             0.055, 0.055, 0x805241, 12, mat="tin")
    art.timber(x, y + H - 0.55, z, 2.4, 0.18, 0.2, 0x5E4C3A)
    art.tube((x, y + H - 0.65, z), (x, y + H - 1.55, z), 0.22, 0.48, 0x6A5A3A, 20, mat="tin")
    art.tube((x, y + H - 1.6, z), (x, y + 1.0, z), 0.015, 0.015, 0xB8A47C, 5)


def tank(x, z):
    """SE landmark: a stave water tank on a braced timber tower."""
    y = ground(x, z)
    H = 5.2
    for dx in (-1, 1):
        for dz in (-1, 1):
            art.tube((x + dx * 1.5, y - 0.2, z + dz * 1.5), (x + dx * 1.15, y + H, z + dz * 1.15), 0.14, 0.12, 0x7A6852, 8)
            solid("trunk", x + dx * 1.3, y + H / 2, z + dz * 1.3, 0.28, H, 0.28, hide=True)
    for a, b in [((-1, -1), (1, -1)), ((1, -1), (1, 1)), ((1, 1), (-1, 1)), ((-1, 1), (-1, -1))]:
        for h in (0.6, 2.9):
            k = 1.5 - 0.35 * h / H
            art.tube((x + a[0] * k, y + h, z + a[1] * k), (x + b[0] * k, y + h + 2.1, z + b[1] * k), 0.06, 0.06, 0x7A6852, 6)
    art.timber(x, y + H, z, 3.0, 0.22, 3.0, 0x6E5C48)
    art.tube((x, y + H + 0.1, z), (x, y + H + 2.7, z), 1.45, 1.38, 0x9A846A, 30, mat="board")
    for h in (0.45, 1.25, 2.05):
        art.tube((x, y + H + h, z), (x, y + H + h + 0.06, z), 1.47, 1.47, 0x4A4440, 30, caps=False, mat="tin")
    for k in range(12):
        t0, t1 = tau * k / 12, tau * (k + 1) / 12
        apex = (x, y + H + 3.5, z)
        p0 = (x + 1.55 * cos(t0), y + H + 2.7, z + 1.55 * sin(t0))
        p1 = (x + 1.55 * cos(t1), y + H + 2.7, z + 1.55 * sin(t1))
        art.panel("tin", [p1, p0, apex, apex], tint(0x8C9088), [(0, 0), (1, 0), (0.5, 1), (0.5, 1)])
    art.tube((x + 1.4, y + H + 0.3, z), (x + 1.4, y + 0.3, z), 0.05, 0.05, 0x4A4440, 8, mat="tin")
    solid("wood", x, y + H + 1.4, z, 2.8, 2.6, 2.8, hide=True)


wheel(54)
sawmill(-54)
for name, (x, z) in [("belfry", (-34, 63)), ("tank", (34, -63))]:
    print(name, x, z, "clear", clear(x, z), "ground", round(ground(x, z), 2), "dh", round(ground(x + 2, z) - ground(x - 2, z), 2), round(ground(x, z + 2) - ground(x, z - 2), 2))
belfry(-34, 63)
tank(34, -63)


# Close cover where the covered bridge unloads onto each bank.
for k in (1, -1):
    shed(k * 14, -k * 2, 70 + k, (-2, -4))
    fence(k * 22, -k * 8, 0.52, 80 + k)
    fence(k * 26, k * 6, -0.52, 90 + k)
    rock(k * 30, -k * 1, 1.6, 1.8)
    # A grove, two rocks and a fence fill the bowl at each exit.
    exit_rng = random.Random(90 + k)
    for dz in (-5, -2.5, 0, 2.5, 5):
        X, Z = k * (25 + exit_rng.uniform(-1, 1)), k * dz
        art.spruce(X, ground(X, Z) - 0.65, Z, exit_rng.uniform(9, 15))
        solid("trunk", X, ground(X, Z) + 3, Z, 0.4, 7, 0.4, hide=True)
    rock(k * 21, k * 5, 1.3, 1.5)
    rock(k * 28, -k * 4, 1.4, 1.6)
    fence(k * 31, k * 9.5, 0.0, 95 + k)
# A cord of firewood in front of every cabin screens the cabin-to-cabin lanes.
# The cord shields the approach; the creek-facing cabins also get a shed off
# a window wall so their fronts do not rake the neighbouring cabins.
for idx, (hx, hz) in enumerate(huts):
    side = 1 if hx > 0 else -1
    dx, dz = door(idx)
    # Offset toward the window to clear the porch posts and leave the
    # entrance open. Rotate this offset with the cabin, like its porch.
    yaw = HUT_YAW.get(idx, 0)
    woodpile(hx + dx * 7.1 + 1.5 * sin(yaw), hz + dz * 7.1 + 1.5 * cos(yaw), abs(dx) > 0.5, 100 + idx)
    if idx not in HUT_YAW:
        offset = (2, 3.45) if abs(hx) > 60 else (0, -3.6)
        shed(hx - side * 1.5, hz + 9.5 * side * (1 if idx % 2 else -1), 120 + idx, offset)
# Fractured talus caught at the feet of the largest outcrops.
saved = art.r.getstate()
for x, z, r in rocks:
    if r < 1.38:
        continue
    for j in range(9):
        a = art.r.uniform(0, tau)
        u = x + cos(a) * (r + art.r.uniform(-0.27, 0.64))
        t = z + sin(a) * (r * 0.86 + art.r.uniform(-0.3, 0.51))
        if min(abs(t - k) for k in BRIDGES) < 2.1 and abs(u - river(t)) < 7:
            continue
        if any(abs(u - i) < hut_box(n, 6.8, 4.8)[0] and abs(t - k) < hut_box(n, 6.8, 4.8)[1] for n, (i, k) in enumerate(huts)):
            continue
        q = art.r.uniform(0.13, 0.32)
        art.crag(u, ground(u, t) - 0.015, t, q, q * 0.74, True)
art.r.setstate(saved)
m["collision_mesh"] = {
    "vertices": list(art.positions),
    "indices": art.faces,
    "materials": ["stone"],
    "tri_materials": [0] * len(art.faces),
}
# Two log jams lie across the creek, mirrored, waist high in the channel.
jam = random.Random(40)
for z in (40, -40):
    x = river(z)
    for j, (dy, dz, r) in enumerate([(0.32, 0, 0.36), (0.86, 0.18, 0.3), (0.5, -0.62, 0.27)]):
        lean = jam.uniform(-0.35, 0.35)
        art.roundlog((x - 4.2, dy, z + dz + lean), (x + 4.2, dy + 0.12, z + dz - lean), r, jam.choice([0xB0A492, 0xA09482, 0xB8AC9A]), jam, 0.7, mat="bark")
    # Snagged branches and drift wedged against the logs.
    for k in range(9):
        a = (x + jam.uniform(-3.8, 3.8), jam.uniform(0.1, 0.9), z + jam.uniform(-1.2, 1.0))
        t = jam.uniform(0, tau)
        n = jam.uniform(0.9, 2.4)
        b = (a[0] + cos(t) * n, a[1] + jam.uniform(-0.3, 0.5), a[2] + sin(t) * n * 0.5)
        art.tube(a, b, jam.uniform(0.05, 0.09), 0.025, 0x766C5E, 7, exact=True)
    solid("timber", x, 0.6, z, 8.4, 1.2, 1.1, hide=True)
# Cap tree draws at 96. Keep large trunks at the limits of play.
for i in [-1, 1]:
    for j in range(24):
        t = -95 + j * 8 + R.uniform(-2, 2)
        for x, z in [(i * R.uniform(93, 99), t), (t, i * R.uniform(93, 99))]:
            s = R.uniform(1.18, 2.02)
            if abs(x - river(z)) < 5 or any((x - a) ** 2 + (z - b) ** 2 < 2.2**2 for a, b in RING):
                continue
            model("distant_fir", x, ground(x, z) - 0.23, z, s)
            solid("trunk", x, ground(x, z) + 2, z, 0.33 * s, 5, 0.33 * s, hide=True)
assert sum(k["name"] == "distant_fir" for k in m["models"]) <= 96
for i in range(610):
    z = R.uniform(-98, 98)
    x = R.choice([-1, 1]) * R.uniform(4.3, 12 if i < 240 else 94) + river(z)
    if not clear(x, z):
        continue
    model(
        "grass" if i % 7 else "fern02", x, ground(x, z) - 0.04, z, R.uniform(0.6, 1.28)
    )
# Break up the hillside in stands, with the low ground kept open.
for x, z, r in rocks:
    for j in range(5):
        a = art.r.uniform(0, tau)
        dx = x + cos(a) * (r + 0.3)
        dz = z + sin(a) * (r + 0.3)
        if abs(dx - river(dz)) > 3.9 and clear(dx, dz):
            model(
                art.r.choice(["shrub", "shrub02", "shrub03", "shrub04", "fern02"]),
                dx,
                ground(dx, dz) - 0.06,
                dz,
                art.r.uniform(0.65, 1.54),
            )
for j in range(1340):
    z = art.r.uniform(-99, 99)
    x = river(z) + art.r.choice([-1, 1]) * art.r.uniform(3.43, 7.6 if j < 550 else 92)
    if abs(x) > 99 or any(abs(x - u) < hut_box(n, 5, 4.5)[0] and abs(z - v) < hut_box(n, 5, 4.5)[1] for n, (u, v) in enumerate(huts)):
        continue
    if abs(x - river(z)) < 8 and min(abs(z - q) for q in BRIDGES) < 1.6:
        continue
    model(
        art.r.choice(["grass", "grass", "grass", "fern02", "shrub04"]),
        x,
        ground(x, z) - 0.06,
        z,
        art.r.uniform(0.73, 1.54),
    )
# Interior spruce are placed on the west half and point-mirrored, so both
# teams have the same trunks to fight from.
stand = []
for i in range(44):
    x = -art.r.uniform(26, 97)
    z = art.r.uniform(-96, 96)
    stand += [(x, z), (-x, -z)]
for x, z in stand:
    if not clear(x, z) or any(
        abs(x - u) < r + 0.4 and abs(z - v) < r for u, v, r in rocks
    ) or any((x - a) ** 2 + (z - b) ** 2 < 1.8**2 for a, b in RING):
        continue
    y = ground(x, z)
    h = art.r.uniform(8, 17)
    art.spruce(x, y - 0.65, z, h)
    solid("trunk", x, y + 3, z, 0.38, 7, 0.38, hide=True)
    for j in range(6):
        dx = x + art.r.uniform(-2.2, 2.2)
        dz = z + art.r.uniform(-2.2, 2.2)
        model(
            art.r.choice(["shrub03", "shrub", "fern02"]),
            dx,
            ground(dx, dz) - 0.06,
            dz,
            art.r.uniform(0.65, 1.6),
        )
# Forest-floor litter: sawn stumps and wind-thrown deadfall between the
# trunks, point-mirrored like the stand. Deadfall is low crouch cover.
litter = random.Random(4417)
for i in range(30):
    x, z = stand[2 * i]
    a = litter.uniform(0, tau)
    d = litter.uniform(2.6, 5.5)
    fall = litter.uniform(0, pi)
    length = litter.uniform(4.5, 8.0)
    r = litter.uniform(0.17, 0.27)
    stump = i % 3 == 0
    shade = litter.choice([0x8E8170, 0x9A8C78, 0x857868])
    for k in (1, -1):
        X, Z = k * (x + d * cos(a)), k * (z + d * sin(a))
        if not clear(X, Z) or abs(X - river(Z)) < 8 or any(
            (X - u) ** 2 + (Z - v) ** 2 < (rr + 1.5) ** 2 for u, v, rr in rocks
        ):
            continue
        Y = ground(X, Z)
        if stump:
            art.roundlog((X, Y - 0.2, Z), (X, Y + litter.uniform(0.35, 0.6), Z), r * 1.5, shade, litter)
            continue
        ca, sa = cos(fall) * length / 2, sin(fall) * length / 2
        if k < 0:
            ca, sa = -ca, -sa
        y0, y1 = ground(X - ca, Z - sa), ground(X + ca, Z + sa)
        if abs(y0 - y1) > 1.2:
            continue
        art.roundlog((X - ca, y0 + r * 0.6, Z - sa), (X + ca, y1 + r * 0.6, Z + sa), r, shade, litter, 0.72)
        solid("timber", X, (y0 + y1) / 2 + r * 0.6, Z, length, 2 * r, 2 * r, a=-fall if k > 0 else -(fall + pi), hide=True)
# Small stands of pine on alternating meanders shelter the open meadow.
grove_seed = art.r.getstate()
groves = []
for i in range(9):
    z = -93 + 11 * i
    side = (-1) ** i
    for j in range(3):
        Z = z + art.r.uniform(-5, 5)
        X = river(Z) + side * art.r.uniform(11, 24)
        groves += [(X, Z), (-X, -Z)]
for X, Z in groves:
    if abs(Z) > 98 or not clear(X, Z) or min(abs(Z - b) for b in BRIDGES) < 5:
        continue
    if any(
        (u - X) ** 2 + (bank_z - Z) ** 2 < (r + 0.55) ** 2 for u, bank_z, r in rocks
    ):
        continue
    if any(
        (q["pos"][0] - X) ** 2 + (q["pos"][2] - Z) ** 2 < 5
        for q in m["solids"]
        if q["name"] == "trunk"
    ):
        continue
    h = art.r.uniform(10, 21)
    Y = ground(X, Z)
    # Use slender spruce crowns by the ford to open the view to the far bank.
    art.spruce(X, Y - 0.49, Z, h, crown=0.59)
    solid("trunk", X, Y + 3, Z, 0.40, 7, 0.40, hide=True)
    for k in range(5):
        a = art.r.uniform(0, tau)
        u = X + 1.93 * cos(a)
        bank_z = Z + 1.93 * sin(a)
        bush(u, ground(u, bank_z) - 0.24, bank_z, art.r.uniform(0.67, 1.58))
art.r.setstate(grove_seed)
# Grassy banks, with short worn approaches at the bridges.
for meadow_i in range(11900):
    z = art.r.uniform(-99, 99)
    x = art.r.uniform(-99, 99)
    if abs(x - river(z)) < 3.25 or any(
        abs(x - u) < hut_box(n, 6.2, 4.4)[0] and abs(z - v) < hut_box(n, 6.2, 4.4)[1] for n, (u, v) in enumerate(huts)
    ):
        continue
    if abs(x - river(z)) < 11 and min(abs(z - q) for q in BRIDGES) < 1.6:
        continue
    for k in range(2):
        X = x + art.r.uniform(-0.42, 0.42)
        Z = z + art.r.uniform(-0.42, 0.42)
        size = art.r.uniform(0.26, 0.65)
        # The engine's own wind grass covers the meadow; keep every third pair.
        if (k and meadow_i % 5) or (not k and meadow_i % 3):
            continue
        art.grove("tuft", X, ground(X, Z) - 0.11, Z, size)
# Drifts of tall grass and broad leaves at the edge of the forest.
seed = art.r.getstate()
for i in range(650):
    x = art.r.uniform(-96, 96)
    z = art.r.uniform(-96, 96)
    for j in range(10):
        u = x + art.r.uniform(-2.2, 2.2)
        t = z + art.r.uniform(-1.3, 1.3)
        if abs(u - river(t)) < 3.6 or not clear(u, t) or j > 2:
            continue
        art.grove(
            "fern" if j == 0 else "tuft",
            u,
            ground(u, t) - 0.062,
            t,
            art.r.uniform(0.37, 0.83),
        )
art.r.setstate(seed)
# Patches of reeds take root just above the wet line, clear of the decks.
seed = art.r.getstate()
for i in range(190):
    z = art.r.uniform(-98, 98)
    if min(abs(z - j) for j in BRIDGES) < 2:
        continue
    side = art.r.choice((-1, 1))
    for j in range(11):
        Z = z + art.r.uniform(-0.85, 0.85)
        X = river(Z) + side * art.r.uniform(3.14, 4.52)
        art.grove("tuft", X, ground(X, Z) - 0.02, Z, art.r.uniform(0.37, 0.84))
art.r.setstate(seed)
# Sedges grow in irregular clumps on either side of the waterline.
for k in range(175):
    t = art.r.uniform(-97, 97)
    if min(abs(t - j) for j in BRIDGES) < 3:
        continue
    sign = art.r.choice((-1, 1))
    for j in range(7):
        z = t + art.r.uniform(-1.05, 1.05)
        x = river(z) + sign * art.r.uniform(2.61, 3.98)
        art.grove("tuft" if j else "fern", x, 0.055, z, art.r.uniform(0.16, 0.51))
art.r.setstate(seed)
# Bracken and scree accumulate at the shaded foot of cover, leaving
# open lanes between the groups. Do not change the terrain or trunk seed.
for x, z, r in rocks:
    start = art.r.uniform(0, tau)
    for j in range(12):
        t = start + art.r.uniform(-1.3, 1.3)
        u = x + cos(t) * (r + art.r.uniform(-0.13, 1.22))
        bank = z + sin(t) * (0.79 * r + art.r.uniform(0, 1.14))
        if abs(u - river(bank)) < 3.12 or not clear(u, bank):
            continue
        art.grove(
            "fern" if j % 3 else "tuft",
            u,
            ground(u, bank) - 0.075,
            bank,
            art.r.uniform(0.37, 0.99),
        )
def hut_ferns(x, z):
    for side in (-1, 1):
        for j in range(26):
            u = x + art.r.uniform(-4.42, 4.42)
            bank = z + side * art.r.uniform(4.28, 5.35)
            art.grove(
                "fern" if j % 2 else "tuft",
                u,
                ground(u, bank) - 0.07,
                bank,
                art.r.uniform(0.28, 0.78),
            )


for i, (x, z) in enumerate(huts):
    spin(x, z, HUT_YAW.get(i, 0), lambda: hut_ferns(x, z))
art.r.setstate(seed)
# Mark the existing invisible perimeter with an open pasture fence.
# Use integer heightfield samples and shorten spans on broken ground.
def meadow_fence():
    rng = random.Random(847)
    posts = set()
    for side in (-100, 100):
        for along_x in (True, False):
            last = None
            for t in range(-100, 101):
                x, z = (t, side) if along_x else (side, t)
                if along_x and abs(x - river(z)) < 4:
                    last = None
                    continue
                y = ground(x, z)
                if last:
                    a, b, c = last
                    if t < 100 and t % 3:
                        # Keep a post wherever the slope changes abruptly.
                        dx, dz = (1, 0) if along_x else (0, 1)
                        adjacent = ground(x - dx, z - dz) + ground(x + dx, z + dz)
                        if abs(2 * y - adjacent) < 0.13:
                            continue
                    for h in (0.42, 0.87):
                        art.tube((a, b + h, c), (x, y + h, z), 0.055, 0.05,
                                 rng.choice((0xB49A7C, 0xAE9678, 0xC0A687)), 7, False,
                                 mat="log", uv0=(rng.random(), 0), exact=True)
                if (x, z) not in posts:
                    posts.add((x, z))
                    height = rng.uniform(1.02, 1.12)
                    art.timber(x, y + height / 2 - 0.12, z, 0.15, height + 0.24, 0.15, 0x927D64)
                last = (x, y, z)


meadow_fence()


# Layered skirts close the foot of the boundary firs: tall bush against the
# trunks, low bracken and tufts stepping out into the meadow. Leave ragged
# gaps so the forest edge breaks up instead of reading as a clipped hedge.
saved = art.r.getstate()
skirt = random.Random(2203)
for fir in [k for k in m["models"] if k["name"] == "distant_fir"]:
    fx, _, fz = fir["pos"]
    if abs(fx - river(fz)) < 9 or skirt.random() < 0.18:
        continue
    if abs(fx) > abs(fz):
        nx, nz = (-1 if fx > 0 else 1), 0
    else:
        nx, nz = 0, (-1 if fz > 0 else 1)
    for j in range(9):
        depth = skirt.uniform(0.4, 1.6) if j < 3 else skirt.uniform(1.3, 3.9)
        along = skirt.uniform(-2.7, 2.7)
        u = max(-98.6, min(98.6, fx + nx * depth + nz * along))
        t = max(-98.6, min(98.6, fz + nz * depth + nx * along))
        size = skirt.uniform(1.05, 1.7) if j < 3 else skirt.uniform(0.42, 0.88)
        if abs(u - river(t)) < 8 or any(
            (u - a) ** 2 + (t - b) ** 2 < (r + 0.35) ** 2 for a, b, r in rocks
        ):
            continue
        if j < 3:
            bush(u, ground(u, t) - 0.2, t, size * (1.1 - 0.12 * depth))
        else:
            art.grove("fern" if j % 2 else "tuft", u, ground(u, t) - 0.07, t, size)
art.r.setstate(saved)
# Distant folded hills, with the low notch at each end of the stream.
art.batch = "Watershed"
last = None
for k in range(9):
    row = []
    for i in range(176):
        a = tau * i / 176
        r = 100 / max(abs(cos(a)), abs(sin(a))) + k * 9
        height = (
            13 * abs(cos(a))
            + max(0, k - 6) * (3 + 2.6 * cos(a * 5) + 1.4 * sin(11 * a))
            + (k - 1) * (2.2 + 3.1 * abs(cos(a)))
            + sin(7 * a + 0.3 * k) * k
            + sin(15 * a) * k * 0.5
            + R.uniform(-1, 1) * k * 0.54
        )
        row.append((r * cos(a), height * 0.71 if k else -1, r * sin(a)))
    if 1 <= k <= 7:
        for i, (x, y, z) in enumerate(row):
            if k > 3 and art.r.random() < 0.36:
                continue
            if abs(x) < 5 and k < 3:
                continue
            art.spruce(x, y - 2, z, art.r.uniform(10, 24), True)
    if last:
        for i in range(len(row)):
            c = 0x354736 if k < 5 else 0x565D56 if k < 10 else 0x838579
            art.panel(
                "stone" if k >= 8 else "grass",
                [last[i - 1], last[i], row[i], row[i - 1]],
                tint(0xD5D5CA if k >= 8 else 0x779063, R.uniform(0.61, 1.23)),
                n=(0, 1, 0),
            )
    last = row


# High ridges beyond the three-dimensional tree line. Mirror alternating
# sections so both silhouettes join without a vertical seam.
def ridge(t, v):
    a = t * tau / 6 + 0.47
    radius = 258 + 9 * cos(5 * a)
    y = -14 + v * (154 + 18 * sin(3 * a) + 9 * cos(7 * a))
    return (radius * cos(a), y, radius * sin(a))


for i in range(192):
    u = i / 32
    w = (i + 1) / 32
    left = abs(u % 2 - 1)
    right = abs(w % 2 - 1)
    art.panel(
        "alpine",
        [ridge(u, 0), ridge(w, 0), ridge(w, 1), ridge(u, 1)],
        tint(0xF5FAFC),
        [(left, 1), (right, 1), (right, 0), (left, 0)],
    )
# Snapped windfall at the foot of the pines. Stay within the root zone
# and below ankle height, outside the three clear bridge approaches.
for trunk in m["solids"]:
    if trunk["name"] != "trunk":
        continue
    x, _, z = trunk["pos"]
    if abs(x) > 92 or abs(z) > 92 or not clear(x, z):
        continue
    for j in range(4):
        a = art.r.uniform(0, tau)
        u = x + 0.53 * cos(a)
        t = z + 0.53 * sin(a)
        length = art.r.uniform(0.78, 1.73)
        end = u + length * cos(a + 0.77)
        tip = t + length * sin(a + 0.77)
        if abs(ground(end, tip) - ground(u, t)) > 0.35:
            continue
        art.tube(
            (u, ground(u, t) + 0.04, t),
            (end, ground(end, tip) + 0.035, tip),
            0.052,
            0.019,
            0x684732,
            5,
        )


# Drip-line gravel and half-sunk fieldstone footings bed each plinth into
# the turf. Stay two metres clear of both door openings and the porch.
def footing(x, z, along_z, sign, s, off):
    if along_z:
        return x + sign * (4.55 + off), z + s
    return x + s, z + sign * (4.24 + off)


saved = art.r.getstate()
lay = random.Random(1709)
def footings(x, z):
    side = 1 if x > 0 else -1
    g = ground(x, z)
    for along_z, sign, a, b in [
        (False, -1, -2.8, 2.8),
        (False, 1, min(-4 * side, 4.6 * side), max(-4 * side, 4.6 * side)),
        (True, side, 1.3, 4.3),
    ]:
        count = max(2, round((b - a) / 0.9))
        verts, faces = [], []
        for i in range(count + 1):
            s = a + (b - a) * i / count
            for j, (off, col, alpha) in enumerate(
                ((-0.02, 0x5B4F40, 220), (0.34, 0x76664E, 150), (0.92, 0x8C7B5E, 0))
            ):
                px, pz = footing(
                    x, z, along_z, sign, s, off + j * 0.07 * sin(2.3 * s + x)
                )
                verts.append(
                    (
                        (px, g + 0.026, pz),
                        (0, 1, 0),
                        tint(col, 0.9 + 0.12 * sin(5 * s + z))[:3] + (alpha,),
                        (px / 1.76, pz / 1.76),
                    )
                )
            if i:
                for q in (3 * i, 3 * i + 1):
                    faces.extend((q - 3, q, q - 2, q - 2, q, q + 1))
        art.add("path", verts, faces)
        s = a + lay.uniform(0.05, 0.3)
        while s < b:
            r = lay.uniform(0.16, 0.32)
            h = r * lay.uniform(0.5, 0.8)
            px, pz = footing(x, z, along_z, sign, s, 1.45 * r + lay.uniform(0.02, 0.1))
            art.crag(px, g - 0.22 * h, pz, r, h, True)
            s += lay.uniform(1.05, 1.5)


for i, (x, z) in enumerate(huts):
    spin(x, z, HUT_YAW.get(i, 0), lambda: footings(x, z))
art.r.setstate(saved)
trunks = [(q["pos"][0], q["pos"][2]) for q in m["solids"] if q["name"] == "trunk"]
art.forest_floor(ground, river, huts, rocks, trunks)
# Sun-cured dry patches break the meadow into olive, straw and green.
drypick = random.Random(777)
art.dry = []
while len(art.dry) < 44:
    x, z = drypick.uniform(-92, 92), drypick.uniform(-92, 92)
    if abs(x - river(z)) < 9 or not clear(x, z):
        continue
    if any((x - a) ** 2 + (z - b) ** 2 < 36 for a, b in trunks) or any((x - a) ** 2 + (z - b) ** 2 < 25 for a, b, _ in art.dry):
        continue
    art.dry.append((x, z, drypick.uniform(2.6, 4.6)))
art.contact(rocks, huts, trunks)
# Needle duff under the conifers: buried track slabs stop the engine's
# meadow blades there, so the stand floor shows instead of a lime carpet.
def bury(x, z, half):
    e = 0.5
    nx = (ground(x - e, z) - ground(x + e, z)) / (2 * e)
    nz = (ground(x, z - e) - ground(x, z + e)) / (2 * e)
    n = (nx, 1.0, nz)
    ln = sqrt(sum(q * q for q in n))
    n = tuple(q / ln for q in n)
    g = ground(x, z)
    dev = max(
        abs(ground(x + i * half, z + k * half) - (g - (nx * i * half + nz * k * half)))
        for i in (-1, 0, 1)
        for k in (-1, 0, 1)
    )
    if dev > 0.16:
        if half > 0.9:
            for i in (-0.5, 0.5):
                for k in (-0.5, 0.5):
                    bury(x + i * half, z + k * half, half / 2)
        return
    ang = acos(max(-1.0, min(1.0, n[1])))
    ax = (n[2], 0.0, -n[0])
    al = sqrt(ax[0] ** 2 + ax[2] ** 2)
    q = [0.0, 0.0, 0.0, 1.0] if al < 1e-6 else [ax[0] / al * sin(ang / 2), 0.0, ax[2] / al * sin(ang / 2), cos(ang / 2)]
    d = 0.11
    m["decorations"].append(
        {
            "shape": "box",
            "material": {"color": 0x6B5A40, "roughness": 1.0, "metallic": 0.0, "texture": "track"},
            "pos": v(x - n[0] * d, g - n[1] * d, z - n[2] * d),
            "size": v(2 * half - 0.5, 0.08, 2 * half - 0.5),
            "rot": [round(c, 5) for c in q],
            "texture_repeats": [1.0, 0.04, 1.0],
        }
    )


duff_cells = set()
for x, z in trunks:
    if abs(x) > 96 or abs(z) > 96 or abs(x - river(z)) < 6:
        continue
    if any(abs(x - a) < 7 and abs(z - b) < 7 for a, b in huts):
        continue
    for i in (-3, 0, 3):
        for k in (-3, 0, 3):
            if i * i + k * k <= 18:
                X, Z = round((x + i) / 3) * 3, round((z + k) / 3) * 3
                if abs(X - river(Z)) > 5.5 and not any(abs(X - a) < 6.5 and abs(Z - b) < 6.5 for a, b in huts):
                    duff_cells.add((X, Z))
for x, z, r in art.dry:
    for i in range(-2, 3):
        for k in range(-2, 3):
            if (i * 1.5) ** 2 + (k * 1.5) ** 2 <= (r - 0.6) ** 2:
                duff_cells.add((round(x + i * 1.5, 1), round(z + k * 1.5, 1)))
for cx, cz in sorted(duff_cells):
    bury(cx, cz, 1.6)
windows = []
for i, (hx, hz) in enumerate(huts):
    A = HUT_YAW.get(i, 0)
    for u, t in [(-1.9, 4.18), (1.9, 4.18), (-1.9, -4.18), (1.9, -4.18), (4.52, 0.51), (-4.52, 0.51)]:
        windows.append((hx + u * cos(A) + t * sin(A), ground(hx, hz) + 1.55, hz - u * sin(A) + t * cos(A)))
art.weather(ground, river, [(hx, hz, *hut_box(i, 4.4, 4.1)) for i, (hx, hz) in enumerate(huts)], windows)
data = art.encode()
scene = "fc-" + hashlib.sha256(data).hexdigest() + ".glb"
(root / scene).write_bytes(data)
m["visual_scene"] = scene
out = root / "maps/the-country.map.json"
out.write_text(json.dumps(m, separators=(",", ":")))
print(scene, len(m["solids"]), len(m["decorations"]), len(m["models"]))
if len(sys.argv) > 1:
    subprocess.run([sys.argv[1], "--add-minimap", "--input", str(out)], check=True)
    out.write_text(json.dumps(json.loads(out.read_bytes()), separators=(",", ":")))
    with zipfile.ZipFile(
        root.parents[1] / "the-country.zip", "w", zipfile.ZIP_DEFLATED
    ) as z:
        for f in [out, root / scene]:
            z.write(f, f.relative_to(root.parent))
