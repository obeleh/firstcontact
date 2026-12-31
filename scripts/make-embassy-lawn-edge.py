#!/usr/bin/env python3
"""Where the Embassy's forecourt ends: assets/embassy-lawn-edge.glb.

    python3 scripts/make-embassy-lawn-edge.py   (numpy and pillow; from the repository root)

In coordinates round the Embassy's centre line, which the map puts at x 7. A flush limestone threshold, 10 cm wide and 1 cm proud of
the ground, runs along both sides of the cobbles and parts them cleanly from
the grass. Another lies between the gate's pillars, where the pavement starts.
Fallen leaves lie on the lawns, most of them along the outer walls.
Longer grass stands where the mower cannot reach: along the walls, the planters,
the tree pits and the stepping stones, read from the map. Shares the stone and the helpers of make-embassy-stonework.py.
"""

import importlib.util
import json
import math
import random
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("stonework", HERE / "make-embassy-stonework.py")
stonework = importlib.util.module_from_spec(spec)
spec.loader.exec_module(stonework)
kit, V, Y, shade = stonework.kit, stonework.V, stonework.Y, stonework.shade
kit.OUT = HERE.parent / "assets" / "embassy-lawn-edge.glb"
kit.ORIGIN = np.zeros(3)
# The kit draws "leaf" from both sides.
kit.MATERIALS = {"limestone": ("limestone", 0, 0.86, None), "leaf": (None, 0, 1.0, None)}
CENTRE = 7.0  # where the map puts this model

EDGE, Z0, Z1 = 8.2, -17.80, -10.19      # the paving's sides, back and front
GATE, PIER = -10.0, 1.99                # the pavement's edge and the pillars' feet
GROUND, HIGH, WIDE = 0.006, 0.010, 0.10
JOINT, ARRIS = 0.004, 0.003
STONE = (0.90, 0.87, 0.80)
rng = random.Random(411)


def strip(z, place, t0, t1, count, ground):
    """A row of slabs from t0 to t1. `place` turns (across, height, along) into
    map coordinates."""
    top, low, half = ground + HIGH, ground - 0.008, WIDE / 2
    # Mortar shows in the joints, just below the stones.
    e = half - 0.004
    z.quad("limestone", [place(a, top - 0.004, t) for a, t in ((-e, t0), (e, t0), (e, t1), (-e, t1))], [(0, 0), (0.1, 0), (0.1, 1), (0, 1)], shade(STONE, 0.42), Y)
    cuts = [t0 + (t1 - t0) * (k + (rng.uniform(-0.10, 0.10) if 0 < k < count else 0)) / count for k in range(count + 1)]
    for c0, c1 in zip(cuts, cuts[1:]):
        # One length of the threshold, its arrises worn off.
        tone = shade(STONE, rng.uniform(0.90, 1.04))
        shift = (rng.random(), rng.random())
        a, b = c0 + JOINT / 2, c1 - JOINT / 2
        inner = [(-half + ARRIS, a + ARRIS), (half - ARRIS, a + ARRIS), (half - ARRIS, b - ARRIS), (-half + ARRIS, b - ARRIS)]
        outer = [(-half, a), (half, a), (half, b), (-half, b)]
        uv = lambda p, y=0.0: (p[0] + shift[0] + y, p[1] + shift[1] + y)
        z.quad("limestone", [place(p[0], top, p[1]) for p in inner], [uv(p) for p in inner], tone, Y)
        for i in range(4):
            j = (i + 1) % 4
            out = place((outer[i][0] + outer[j][0]) / 2, 0, (outer[i][1] + outer[j][1]) / 2) - place(0, 0, (a + b) / 2)
            out = out / np.linalg.norm(out)
            z.quad("limestone", [place(outer[i][0], top - ARRIS, outer[i][1]), place(outer[j][0], top - ARRIS, outer[j][1]), place(inner[j][0], top, inner[j][1]), place(inner[i][0], top, inner[i][1])],
                   [uv(outer[i]), uv(outer[j]), uv(inner[j]), uv(inner[i])], shade(tone, 0.95), out + Y)
            z.quad("limestone", [place(outer[i][0], low, outer[i][1]), place(outer[j][0], low, outer[j][1]), place(outer[j][0], top - ARRIS, outer[j][1]), place(outer[i][0], top - ARRIS, outer[i][1])],
                   [uv(outer[i]), uv(outer[j]), uv(outer[j], 0.02), uv(outer[i], 0.02)], shade(tone, 0.70), out)


def tufts():
    """Uncut grass round everything that stands in or beside the lawns."""
    level = json.loads((HERE.parent / "assets" / "maps" / "embassy.map.json").read_text(encoding="utf8"))
    span = lambda o: [o["pos"][i] + s * o["size"][i] / 2 for s in (-1, 1) for i in (0, 2)]
    lawns = [span(o) for o in level["solids"] if o["name"] == "lawn" and o["pos"][2] > -48.9]
    x0, z0, x1, z1 = min(a[0] for a in lawns), min(a[1] for a in lawns), max(a[2] for a in lawns), max(a[3] for a in lawns)
    rims = []
    pits = [d for d in level["decorations"] if max(d["size"][0], d["size"][2]) < 1.3]
    for o in [s for s in level["solids"] if s["name"] != "lawn" and not s.get("collision_only")] + pits:
        low, high = (o["pos"][1] + s * o["size"][1] / 2 for s in (-1, 1))
        a = span(o)
        if low < 0.03 and high > 0.007 and a[0] < x1 + 0.3 and a[2] > x0 - 0.3 and a[1] < z1 + 0.3 and a[3] > z0 - 0.3:
            rims.append((a, high))
    inside = lambda x, z, a, by=0.0: a[0] - by < x < a[2] + by and a[1] - by < z < a[3] + by
    zones, count = {}, 0
    for a, high in rims:
        # Shorter beside a flat stone than against a wall.
        tall = 0.12 if high > 0.3 else 0.065
        for (px, pz), (qx, qz), (nx, nz) in (((a[0], a[1]), (a[2], a[1]), (0, -1)), ((a[0], a[3]), (a[2], a[3]), (0, 1)), ((a[0], a[1]), (a[0], a[3]), (-1, 0)), ((a[2], a[1]), (a[2], a[3]), (1, 0))):
            length = math.hypot(qx - px, qz - pz)
            for _ in range(int(length * 13)):
                t, off = rng.random(), 0.012 + abs(rng.gauss(0, 0.028))
                x, z = px + (qx - px) * t + nx * off, pz + (qz - pz) * t + nz * off
                # Thick in some stretches, gone in others.
                if math.sin(x * 1.7 + 1.3 * math.sin(z * 0.9)) + math.sin(z * 2.1 + x * 0.6) + rng.gauss(0, 0.5) < -0.25:
                    continue
                if not any(inside(x, z, b) for b in lawns) or any(inside(x, z, b, 0.004) for b, _ in rims):
                    continue
                key = (int((x - x0) // 9), int((z - z0) // 9))
                if key not in zones:
                    zones[key] = kit.Zone(f"tufts {key[0]} {key[1]}")
                tuft(zones[key], x - CENTRE, z, tall * rng.uniform(0.6, 1.25))
                count += 1
    print(count, "tufts")
    for _ in range(900):
        x, z = rng.uniform(x0, x1), rng.uniform(z0, z1)
        outer = min(x - x0, x1 - x, z - z0, z1 - z)
        if rng.random() > 0.04 + 0.9 * math.exp(-outer * 1.6) or not any(inside(x, z, a) for a in lawns) or any(inside(x, z, a, 0.04) for a, _ in rims):
            continue
        key = (int((x - x0) // 9), int((z - z0) // 9))
        if key not in zones:
            zones[key] = kit.Zone(f"tufts {key[0]} {key[1]}")
        leaf(zones[key], x - CENTRE, z)


def leaf(zone, x, z):
    """A dry leaf, folded along its rib and curled at the tip."""
    a, long, wide = rng.uniform(0, math.tau), rng.uniform(0.035, 0.065), rng.uniform(0.35, 0.5)
    u, v = V(math.cos(a), 0, math.sin(a)), V(-math.sin(a), 0, math.cos(a))
    tone = shade(rng.choice(((0.50, 0.36, 0.18), (0.42, 0.27, 0.14), (0.58, 0.47, 0.22), (0.36, 0.25, 0.15))), rng.uniform(0.75, 1.1))
    at, lift = V(x, rng.uniform(0.010, 0.024), z), rng.uniform(0.1, 0.35) * long
    rib = [at + u * long * t + Y * lift * (abs(t) * 2) ** 2 * 0.6 for t in (-0.5, -0.15, 0.2, 0.5)]
    sides = [[at + u * long * t + v * s * long * wide * w + Y * lift for t, w in ((-0.2, 0.42), (0.15, 0.5))] for s in (-1, 1)]
    pts = rib + sides[0] + sides[1]
    tris = [(0, 4, 1), (1, 4, 5), (1, 5, 2), (2, 5, 3), (0, 1, 6), (1, 7, 6), (1, 2, 7), (2, 3, 7)]
    zone.mesh("leaf", pts, [Y] * 8, [(0, 0)] * 8, [shade(tone, 0.8)] * 4 + [tone] * 4, tris)


def tuft(zone, x, z, tall):
    green, straw = (0.33, 0.43, 0.19), (0.60, 0.56, 0.35)
    mix = rng.random() ** 2.5
    tone = tuple(a + (b - a) * mix for a, b in zip(green, straw))
    for _ in range(rng.randint(4, 7)):
        turn = rng.uniform(0, math.tau)
        out, side = V(math.cos(turn), 0, math.sin(turn)), V(-math.sin(turn), 0, math.cos(turn))
        h, w, lean = tall * rng.uniform(0.6, 1.1), rng.uniform(0.0016, 0.0030), rng.uniform(0.15, 0.8)
        foot = V(x + rng.gauss(0, 0.012), 0.002, z + rng.gauss(0, 0.012))
        mid = foot + Y * h * 0.55 + out * lean * h * 0.22
        tip = foot + Y * h * (1 - 0.2 * lean) + out * lean * h * 0.8
        c = shade(tone, rng.uniform(0.8, 1.15))
        # Lit like the turf they stand in, whichever way they face.
        zone.mesh("leaf", [foot - side * w, foot + side * w, mid - side * w * 0.8, mid + side * w * 0.8, tip], [Y] * 5, [(0, 0)] * 5,
                  [shade(c, 0.6)] * 2 + [shade(c, 0.9)] * 2 + [c], [(0, 1, 3), (0, 3, 2), (2, 3, 4)])


def main():
    for side, name in ((-1, "west"), (1, "east")):
        strip(kit.Zone(name), lambda a, y, t, x=side * EDGE: V(x + a, y, t), Z0, Z1, 8, GROUND)
    # Between the feet of the gate's pillars, on the pavement's level.
    strip(kit.Zone("gate"), lambda a, y, t: V(t, y, GATE - a), -PIER, PIER, 4, 0.008)
    tufts()
    kit.write({"limestone": kit.jpeg(stonework.limestone())}, "scripts/make-embassy-lawn-edge.py")


if __name__ == "__main__":
    main()
