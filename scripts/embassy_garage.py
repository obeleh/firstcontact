"""The parking garage at the end of West Road's cobbled lane.

make-embassy-railway.py builds it with `make(env, p)`, where `env` is that
script's own namespace. Open decks in dark steel stand behind galvanised fins,
with a glazed stair tower beside the entrance. The south side faces the
distillery and carries the detail; players can look into the ground floor from
the barriers but not walk in. The other sides are plain; at the back the ramps
show as they climb. Cars stand on the ground floor and along the front.
"""

import math
import random
from types import SimpleNamespace

from embassy_hospital import Lot
from embassy_office import Side, car

X0, X1, Z0, Z1 = -54.4, -19.6, -94.6, -65.6
FLOOR, DECKS, THICK = 0.14, (3.95, 6.95, 9.95), 0.24
GATE = (-42.85, -39.95, -39.05, -36.15)  # the two lanes and the pier between
ENTRY = -64.5  # the face of the stone round the entrance
OPEN, BAND = 2.62, 3.72  # headroom, and the top of the sign
STONE_W, STONE_E = -46.0, -34.7
TOWER = (-34.5, -30.1, -69.0, -63.95)
AISLE, AISLE2 = (-75.9, -70.4), (-87.85, -81.3)
# The ramps lie one above the other in a strip along the back, from FOOT up to HEAD.
RAMP, FOOT, HEAD = (-94.1, -88.4), -49.0, -24.5
CONCRETE = 0x909090
# The ground floor's cars, (x, z, nose, paint): make-parked-cars.py builds them.
CARS = ((-47.625, -78.55, -1, "white"), (-42.525, -78.42, -1, "green"), (-37.425, -78.47, -1, "red"),
        (-34.875, -78.5, -1, "silver"), (-27.225, -78.4, -1, "blue"),
        (-47.625, -68.1, 1, "silver"), (-45.075, -68.22, 1, "blue"), (-28.525, -68.08, 1, "green"), (-23.425, -68.2, 1, "white"))
COLUMNS = (-54.1, -46.6, -43.4, -35.3, -29.6, -24.7, -19.9)


def make(env, p):
    e = SimpleNamespace(**env)
    import bpy

    m = e.kit.material
    p.update(
        deck=m("Garage concrete", 0xA9A79F, 0.0, 0.92), soffit=m("Garage ceiling", 0xB4B2AA, 0.0, 0.9, glow=(0.022, 0.02, 0.016)),
        coat=m("Garage walls", 0xC4C0B4, 0.0, 0.85, glow=(0.03, 0.026, 0.018)), floor2=m("Garage floor", 0x77766F, 0.0, 0.55),
        steel2=m("Garage steel", 0x2B3034, 0.4, 0.5), zinc=m("Galvanised steel", 0x9AA1A5, 0.75, 0.42), panel=m("Sign panels", 0x5A626B, 0.35, 0.45), panel2=m("Sign panels, lighter", 0x67707A, 0.35, 0.45),
        seam=m("Panel joints", 0x2C3136, 0.2, 0.7), letter=m("Garage letters", 0xF4F4F0, 0.0, 0.45, glow=(0.16, 0.16, 0.15)),
        tube=m("Garage lamps", 0xF7EFD6, 0.0, 0.4, glow=(1.1, 0.95, 0.66)), warm=m("Stair walls", 0xE0C46A, 0.0, 0.8, glow=(0.24, 0.17, 0.04)),
        ledge=[m(f"Ledge stone {i}", c, 0.0, 0.92) for i, c in enumerate((0xB99B6B, 0xA88A5E, 0xC7AC7E, 0x967B57, 0xB08F66))], bed=m("Ledge stone joints", 0x5F5140, 0.0, 0.95),
        cap=m("Garage coping", 0xCFC6B0, 0.0, 0.88), hazard=m("Hazard yellow", 0xE3B21C, 0.0, 0.5), bar=m("Barrier white", 0xF0EFEA, 0.0, 0.45), alarm=m("Barrier red", 0xC2231F, 0.0, 0.45),
        sky=m("Parking sign blue", 0x1D5FB4, 0.0, 0.4, glow=(0.02, 0.09, 0.26)), glazing=m("Tower glass", 0xA9C4C8, 0.0, 0.04, 0.16),
        line=m("Bay lines", 0xD9D6C8, 0.0, 0.8), oil=m("Oil on the floor", 0x4A4944, 0.0, 0.4), tyre=m("Garage tyres", 0x17181A, 0.0, 0.9), screen=m("Garage car glass", 0x1B2429, 0.1, 0.08),
        cars=[m(f"Garage car {i}", c, 0.25, 0.35) for i, c in enumerate((0x24272B, 0xC9CBCC, 0x8C9094, 0x6E1F1E, 0x25405F, 0xE3E3DF, 0x3D4A40, 0x8A5A2B))],
        green3=m("Green bay wall", 0x4F8A3F, 0.0, 0.8, glow=(0.012, 0.03, 0.008)),
    )
    lot = Lot(bpy)
    rng = random.Random("garage")
    structure(e, p, lot)
    ground_floor(e, p, lot, rng)
    south = Side(lot, (X0, Z1), (X1, Z1))
    east, west = Side(lot, (X1, Z1), (X1, Z0)), Side(lot, (X0, Z0), (X0, Z1))
    north = Side(lot, (X1, Z0), (X0, Z0))
    edges(e, p, south, True)
    edges(e, p, east, False)
    edges(e, p, west, False)
    edges(e, p, north, False, [(0.0, X1 - HEAD), (X1 - FOOT, north.long)])
    for x in COLUMNS[1:]:
        if not TOWER[0] < x < TOWER[1]:
            fin(e, p, south, x - X0)
    fin(e, p, south, -39.5 - X0)
    entrance(e, p, lot, rng)
    tower(e, p, lot)
    top_deck(e, p, lot, rng)
    lot.flush()
    # Nobody walks in, whichever way they come; shots fly on.
    e.wall((X0, -1.0, Z0), (X1, 60.0, Z1))
    e.wall((STONE_W, -1.0, Z1), (TOWER[1], 60.0, ENTRY - 0.35))


def hidden(e, lo, hi, name="stone"):
    e.solid(name, lo, hi, CONCRETE, True)


def cast(e, p, lot, lo, hi, mat="deck"):
    """A piece of plain concrete that stops rounds."""
    hidden(e, lo, hi)
    lot.box(lo, hi, p[mat])


def height(k, x):
    """How high the ramp that leaves level k is at x."""
    y0, y1 = (FLOOR, *DECKS)[k : k + 2]
    return y0 + (y1 - y0) * (x - FOOT) / (HEAD - FOOT)


def slope(lot, mat, x0, x1, z0, z1, low, high, skip=()):
    """A bar that climbs with a ramp: `low` and `high` give its underside and top at x."""
    v = [(x, y(x), z) for z in (z0, z1) for y in (low, high) for x in (x0, x1)]
    sides = {"+z": (4, 5, 7, 6), "-z": (1, 0, 2, 3), "+y": (6, 7, 3, 2), "-y": (0, 1, 5, 4), "-x": (0, 4, 6, 2), "+x": (5, 1, 3, 7)}
    lot.faces(mat, v, [f for s, f in sides.items() if s not in skip])


def structure(e, p, lot):
    cast(e, p, lot, (X0, -0.4, Z0), (X1, FLOOR, Z1), "floor2")
    for y in DECKS:
        # Every deck leaves the strip along the back open for the ramps.
        for a, b, c, d in ((X0, FOOT, Z0, Z1), (HEAD, X1, Z0, Z1), (FOOT, HEAD, RAMP[1] + 0.2, Z1)):
            hidden(e, (a, y - THICK, c), (b, y, d))
            lot.box((a, y - THICK, c), (b, y, d), p["deck"], ("-y",))
            lot.box((a, y - THICK - 0.004, c), (b, y - THICK, d), p["soffit"], ("+y", "-x", "+x", "-z", "+z"))
        x = X0 + 2.4
        while x < X1 - 1:  # beams across, under the slab
            c = RAMP[1] + 0.2 if FOOT < x < HEAD else Z0 + 0.1
            lot.box((x - 0.16, y - THICK - 0.36, c), (x + 0.16, y - THICK, Z1 - 0.1), p["soffit"], ("+y",))
            x += 5.0
    for x in COLUMNS:
        for z in (Z1 - 0.32, AISLE[1] + 0.1, AISLE[0] - 0.1, AISLE2[1] - 0.05, AISLE2[0] - 0.05, Z0 + 0.22):
            if z > AISLE[1] + 1 and (GATE[0] - 0.2 < x < GATE[3] + 0.2):
                continue
            if x == -24.7 and AISLE2[0] - 1 < z < AISLE[0]:
                continue  # the way round at the east end
            cast(e, p, lot, (x - 0.21, FLOOR, z - 0.21), (x + 0.21, DECKS[-1] - THICK, z + 0.21))
            lot.box((x - 0.225, FLOOR, z - 0.225), (x + 0.225, FLOOR + 0.9, z + 0.225), p["hazard"], ("-y", "+y"))
            for i in range(3):
                lot.box((x - 0.243, FLOOR + 0.12 + i * 0.28, z - 0.243), (x + 0.243, FLOOR + 0.26 + i * 0.28, z + 0.243), p["steel2"], ("-y", "+y"))
    ramps(e, p, lot)
    # The walls that close the back and the ends below the first deck.
    top = DECKS[0] - THICK
    cast(e, p, lot, (X0, FLOOR, Z0), (X1, top, Z0 + 0.14))
    lot.box((X0, FLOOR, Z0 + 0.14), (X1, top, Z0 + 0.16), p["coat"], ("-z",))
    cast(e, p, lot, (X1 - 0.2, FLOOR, Z0), (X1, top, Z1))
    lot.box((X1 - 0.22, FLOOR, Z0), (X1 - 0.2, top, Z1), p["coat"], ("+x",))
    cast(e, p, lot, (X0, FLOOR, Z0), (X0 + 0.2, top, Z1))
    lot.box((X0 + 0.2, FLOOR, Z0), (X0 + 0.22, top, Z1), p["coat"], ("-x",))
    # The south wall below the first deck, behind the houses and the garden wall.
    for a, b in ((X0, STONE_W), (TOWER[1] - 0.1, X1)):
        cast(e, p, lot, (a, FLOOR, Z1 - 0.16), (b, top, Z1))
        lot.box((a, FLOOR, Z1 - 0.18), (b, top, Z1 - 0.16), p["coat"], ("+z",))


def ramps(e, p, lot):
    """One ramp above the other along the back, all climbing east. At the top a
    car turns round the east end and drives back along the second aisle to the
    foot of the next."""
    z0, z1 = RAMP
    n = 16
    step = (HEAD - FOOT) / n
    for k in range(3):
        y = lambda d, k=k: lambda x: height(k, x) + d  # noqa: E731
        e.slab("stone", (FOOT, height(k, FOOT)), (HEAD, height(k, HEAD)), z0, z1, 0.24, CONCRETE, True)
        slope(lot, p["floor2"], FOOT, HEAD, z0, z1, y(-0.1), y(0.004), ("-y",))
        slope(lot, p["soffit"], FOOT, HEAD, z0, z1, y(-0.24), y(-0.1), ("+y",))
        # The low wall on the garage's side, with a striped edge.
        slope(lot, p["coat"], FOOT, HEAD, z1, z1 + 0.12, y(-0.24), y(0.95))
        for i in range(n):
            a = FOOT + i * step
            slope(lot, p["hazard" if i % 2 else "steel2"], a, a + step, z1 + 0.12, z1 + 0.134, y(0.65), y(0.83), ("-z", "+x", "-x"))
        # Two lanes: up beside the garage, down along the outside.
        mid = (z0 + z1) / 2
        for i in range(8):
            a = FOOT + 0.8 + i * (HEAD - FOOT - 1.0) / 8
            slope(lot, p["line"], a, a + 1.5, mid - 0.05, mid + 0.05, y(0.004), y(0.02), ("-y",))
        for z, way in ((mid + 1.45, 1), (mid - 1.45, -1)):
            for x in (FOOT + 6, HEAD - 6):
                a, b, tip = x - 0.9 * way, x + 0.3 * way, x + 1.2 * way
                slope(lot, p["line"], min(a, b), max(a, b), z - 0.08, z + 0.08, y(0.004), y(0.02), ("-y",))
                v = [(tip, y(0.02)(tip), z), (b, y(0.02)(b), z - 0.34), (b, y(0.02)(b), z + 0.34)]
                lot.faces(p["line"], v, [(0, 1, 2) if way > 0 else (0, 2, 1)])
        if k == 0:
            # Below the first ramp the floor is walled off.
            slope(lot, p["coat"], FOOT + 1.6, HEAD, z1 + 0.02, z1 + 0.12, lambda x: FLOOR, y(-0.2), ("+y", "-z"))
            slope(lot, p["green3"], FOOT + 8, HEAD, z1 + 0.12, z1 + 0.128, lambda x: FLOOR + 0.45, lambda x: FLOOR + 1.1, ("-z",))
            lot.box((HEAD - 0.12, FLOOR, z0), (HEAD, height(0, HEAD) - 0.2, z1 + 0.12), p["coat"], ("-x",))
            e.kit.lettering("P1", 0.95, lambda u, v, d: (-34.8 + u, 1.95 + v, z1 + 0.135 + d), p["steel2"], bold=0.02, depth=0.004, back=0.0)
            continue
        # Outside, the steel beam and the railing climb with the ramp.
        slope(lot, p["steel2"], FOOT, HEAD, Z0 - 0.1, z0, y(-0.46), y(0.14))
        slope(lot, p["steel2"], FOOT, HEAD, Z0 - 0.17, Z0 - 0.1, y(0.08), y(0.14), ("+z",))
        slope(lot, p["steel2"], FOOT, HEAD, Z0 - 0.17, Z0 - 0.1, y(-0.46), y(-0.4), ("+z",))
        slope(lot, p["zinc"], FOOT, HEAD, Z0 - 0.07, Z0, y(1.08), y(1.15))
        for i in range(5):
            slope(lot, p["zinc"], FOOT, HEAD, Z0 - 0.05, Z0 - 0.02, y(0.26 + i * 0.17), y(0.3 + i * 0.17))
        for i in range(11):
            x = FOOT + (HEAD - FOOT) * i / 10
            slope(lot, p["steel2"], x - 0.035, x + 0.035, Z0 - 0.02, Z0 + 0.04, y(0.14), y(1.08), ("-y", "+y"))
    # The rail that guards the open strip on each deck, all round on the roof.
    z = z1 + 0.24
    for k, y in enumerate(DECKS):
        lot.box((FOOT, y, z - 0.03), (HEAD, y + 0.14, z + 0.05), p["steel2"], ("-y",))
        for i in range(5):
            lot.box((FOOT, y + 0.28 + i * 0.18, z), (HEAD, y + 0.32 + i * 0.18, z + 0.03), p["zinc"])
        lot.box((FOOT, y + 1.08, z - 0.02), (HEAD, y + 1.15, z + 0.05), p["zinc"])
        for i in range(11):
            x = FOOT + (HEAD - FOOT) * i / 10
            lot.box((x - 0.035, y, z - 0.05), (x + 0.035, y + 1.08, z), p["steel2"], ("-y",))
    y = DECKS[-1]
    lot.box((FOOT - 0.14, y, Z0), (FOOT, y + 1.0, z1 + 0.29), p["deck"], ("-y",))
    # A beam ties the columns together over the last ramp.
    lot.box((FOOT, y - 0.5, Z0), (HEAD, y - 0.1, Z0 + 0.3), p["steel2"])


def ground_floor(e, p, lot, rng):
    y = FLOOR
    paint = lambda a, b, c, d, mat="line": lot.box((a, y, c), (b, y + 0.016, d), p[mat], ("-y",))  # noqa: E731
    wide = 2.55
    def bays(first, last, a, b, nose):
        n = int((last - first) / wide)
        for i in range(n + 1):
            x = first + i * wide
            paint(x - 0.05, x + 0.05, a, b)
            if i == n:
                break
            c = x + wide / 2
            stop = b - 0.55 if nose > 0 else a + 0.55
            lot.box((c - 0.85, y, stop - 0.08), (c + 0.85, y + 0.11, stop + 0.08), p["hazard"], ("-y",))
            if rng.random() < 0.6:
                r, w = rng.uniform(0.2, 0.42), rng.uniform(-0.3, 0.3)
                v = [(c + w + r * math.cos(t * math.tau / 11) * rng.uniform(0.7, 1.1), y + 0.011, (a + b) / 2 - nose * 1.1 + r * math.sin(t * math.tau / 11)) for t in range(11)]
                lot.faces(p["oil"], v, [tuple(reversed(range(11)))])
    bays(-48.9, -25.9, -81.1, AISLE[0], -1)
    bays(-54.0, -43.5, AISLE[1], Z1 - 0.3, 1)
    bays(-29.8, -20.0, AISLE[1], Z1 - 0.3, 1)
    for x, z, nose, _ in CARS:  # what stops a round in the cars
        e.solid("metal", (x - 0.885, y + 0.17, z - 2.1), (x + 0.885, y + 0.88, z + 2.1), 0x4A5F58, True)
        low, high = sorted((z - 1.2 * nose, z + 1.0 * nose))
        e.solid("glass", (x - 0.72, y + 0.88, low), (x + 0.72, y + 1.34, high), 0x3B5760, True)
    for x, turn in ((-41.4, -1), (-37.6, 1)):  # out under the cross, in under the arrow
        z = -68.0
        paint(x - 0.07, x + 0.07, z - 0.9, z + 0.7)
        tip = z - 1.5 * turn if turn > 0 else z + 1.3
        base = tip + 0.6 * turn
        v = [(x, y + 0.016, tip), (x - 0.3, y + 0.016, base), (x + 0.3, y + 0.016, base)]
        lot.faces(p["line"], v, [(0, 1, 2) if turn > 0 else (0, 2, 1)])
    # Lamps along the aisle and by the way in, pipes under the ceiling.
    top = DECKS[0] - THICK
    for z in (AISLE[1] - 0.6, AISLE[0] + 0.6, AISLE2[1] - 0.6, AISLE2[0] + 0.6):
        for i in range(12):
            x = X0 + 2.0 + i * 2.85
            lot.box((x - 0.62, top - 0.44, z - 0.075), (x + 0.62, top - 0.4, z + 0.075), p["steel2"])
            lot.box((x - 0.58, top - 0.475, z - 0.05), (x + 0.58, top - 0.44, z + 0.05), p["tube"], ("+y",))
    for x in (-41.4, -37.6):
        lot.box((x - 0.05, top - 0.44, -69.0), (x + 0.05, top - 0.4, -67.6), p["tube"], ("+y",))
    for z, r, mat in ((AISLE[0] - 0.4, 0.07, "alarm"), (AISLE[0] - 0.62, 0.05, "zinc")):
        lot.box((X0 + 0.3, top - 0.6, z - r), (X1 - 0.3, top - 0.6 + 2 * r, z + r), p[mat])
    e.light((-39.5, 2.9, -73.5), (1.0, 0.9, 0.7), 1600000, 14.0, 0.5)
    e.light((-46.0, 2.9, -84.5), (1.0, 0.9, 0.7), 1500000, 15.0, 0.5)
    e.light((-31.0, 2.9, -82.5), (1.0, 0.9, 0.7), 1500000, 15.0, 0.5)


def edges(e, p, side, fine, spans=None):
    """The front of each deck: a steel beam and a railing."""
    long = side.long
    for k, y in enumerate(DECKS):
        gaps = spans or [(0.0, long)]
        if fine:
            gaps = [(0.0, TOWER[0] - X0), (TOWER[1] - X0, long)]
        for a, b in gaps:
            side.box(a, b, y - 0.46, y + 0.14, -0.05, 0.1, p["steel2"])
            side.box(a, b, y + 0.08, y + 0.14, 0.1, 0.17, p["steel2"])
            side.box(a, b, y - 0.46, y - 0.4, 0.1, 0.17, p["steel2"])
            side.box(a, b, y + 1.08, y + 1.15, 0.0, 0.07, p["zinc"])
            lo, hi = side.at(a, y - 0.46, -0.05), side.at(b, y + 0.14, 0.1)
            hidden(e, [min(q) for q in zip(lo, hi)], [max(q) for q in zip(lo, hi)], "metal")
            if fine:
                side.box(a, b, y + 0.2, y + 0.23, 0.01, 0.05, p["zinc"])
                n = round((b - a) / 0.13)
                for i in range(n + 1):  # a galvanised grille
                    u = a + (b - a) * i / n
                    side.box(max(a, u - 0.009), min(b, u + 0.009), y + 0.23, y + 1.08, 0.02, 0.038, p["zinc"])
                for t in (0.45, 0.66, 0.87):
                    side.box(a, b, y + t - 0.008, y + t + 0.008, 0.038, 0.05, p["zinc"])
            else:
                for i in range(5):
                    side.box(a, b, y + 0.26 + i * 0.17, y + 0.3 + i * 0.17, 0.02, 0.05, p["zinc"])
            n = max(2, round((b - a) / 2.5))
            for i in range(n + 1):
                u = min(max(a + (b - a) * i / n, a + 0.04), b - 0.04)
                side.box(u - 0.035, u + 0.035, y + 0.14, y + 1.08, -0.04, 0.02, p["steel2"])


def fin(e, p, side, u):
    """A leaning galvanised frame that climbs past the decks, twisting as it goes."""
    beam = e.kit.beam
    ys = [DECKS[0] + 0.1, DECKS[1] - 0.45, DECKS[1] + 0.1, DECKS[2] - 0.45, DECKS[2] + 0.1, DECKS[2] + 2.1]
    out = [0.18, 0.75, 0.22, 0.75, 0.22, 0.9]
    lean = [-0.12, 0.3, -0.3, 0.3, -0.3, 0.42]
    for i in range(0, 6, 2):
        q = [side.at(u + s * 0.2 + lean[j], ys[j], out[j] + s * 0.05) for j in (i, i + 1) for s in (-1, 1)]
        inner = [side.at(u + s * 0.2, ys[j], 0.12) for j in (i, i + 1) for s in (-1, 1)]
        for a, b in ((q[0], q[2]), (q[1], q[3])):
            beam(a, b, 0.07, 0.07, p["zinc"], bevel=0)
        for t in range(6):
            r = t / 5
            a, b = ([v + (w - v) * r for v, w in zip(q[s], q[s + 2])] for s in (0, 1))
            beam(a, b, 0.035, 0.035, p["zinc"], bevel=0)
        beam(q[0], q[3], 0.03, 0.03, p["zinc"], bevel=0)
        for s in (0, 1):  # brackets back to the beams
            beam(q[s], inner[s], 0.05, 0.05, p["steel2"], bevel=0)
            if i < 4:
                beam(q[s + 2], inner[s + 2], 0.05, 0.05, p["steel2"], bevel=0)
    side.box(u - 0.09, u + 0.09, DECKS[0] - 0.46, DECKS[-1] + 0.14, 0.1, 0.19, p["steel2"])


def ledges(side, p, rng, u0, u1, y0, y1, d=0.0):
    """Layered stone: thin courses of uneven blocks."""
    y = y0
    while y < y1 - 0.02:
        h = min(rng.choice((0.07, 0.09, 0.11, 0.14)), y1 - y)
        if y1 - y - h < 0.05:
            h = y1 - y
        u = u0
        while u < u1 - 0.01:
            w = min(rng.uniform(0.18, 0.62), u1 - u)
            if u1 - u - w < 0.12:
                w = u1 - u
            side.box(u + 0.004, u + w - 0.004, y + 0.004, y + h - 0.004, d, d + rng.uniform(0.02, 0.07), rng.choice(p["ledge"]))
            u += w
        y += h


def portal(e, p, side, rng, gate, y1, sign):
    """Two lanes with a panel pier between them and the sign above."""
    a, b, c, d = gate
    pn, seam = p["panel"], p["seam"]
    left, right = a - 0.35, d + 0.35
    n = round((right - left) / 0.62)
    side.box(left, right, OPEN, y1, -0.3, 0.02, seam)
    for i in range(n):  # upright panels with joints between
        u0, u1 = left + (right - left) * i / n, left + (right - left) * (i + 1) / n
        side.box(u0 + 0.008, u1 - 0.008, OPEN + 0.1, y1 - 0.01, 0.02, 0.05, p["panel2" if i % 3 == 1 else "panel"])
    for u0, u1 in ((left, a), (b, c), (d, right)):
        side.box(u0, u1, -0.1, OPEN, -0.55, 0.02, seam)
        for k in range(3):
            y = 0.02 + k * (OPEN + 0.06) / 3
            side.box(u0 + 0.008, u1 - 0.008, y, y + (OPEN + 0.06) / 3 - 0.015, 0.02, 0.045, pn)
        side.box(u0 - 0.03, u1 + 0.03, -0.1, 0.24, -0.6, 0.09, p["deck"])
        for q in (u0, u1):  # striped corners
            if left < q < right:
                for k in range(8):
                    side.box(q - 0.035, q + 0.035, 0.24 + k * 0.14, 0.38 + k * 0.14, -0.02, 0.055, p["hazard" if k % 2 else "steel2"])
    for u0, u1 in ((a, b), (c, d)):  # the striped edge that gives the headroom
        k = round((u1 - u0) / 0.16)
        for i in range(k):
            q0, q1 = u0 + (u1 - u0) * i / k, u0 + (u1 - u0) * (i + 1) / k
            v = [side.at(q0, OPEN - 0.02, 0.07), side.at(q1, OPEN - 0.02, 0.07), side.at(min(u1, q1 + 0.08), OPEN + 0.12, 0.07), side.at(min(u1, q0 + 0.08), OPEN + 0.12, 0.07)]
            side.lot.faces(p["hazard" if i % 2 else "steel2"], v, [(0, 1, 2, 3)])
        side.box(u0, u1, OPEN - 0.02, OPEN + 0.12, 0.0, 0.055, p["steel2"])
    mid = (OPEN + 0.1 + y1) / 2
    centre = (a + d) / 2
    at = lambda q: lambda u, v, w: side.at(q + u, mid + v, 0.05 + w)  # noqa: E731
    e.kit.lettering("PARKING", 0.78 * sign, at(centre), p["letter"], bold=0.02, spacing=1.08, depth=0.1, back=0.02)
    q = a + 0.42 * sign
    for s in (-1, 1):  # a cross over the way out, an arrow over the way in
        e.kit.beam(side.at(q - 0.24 * s, mid - 0.24, 0.1), side.at(q + 0.24 * s, mid + 0.24, 0.1 + 0.004 * s), 0.12, 0.08, p["letter"], bevel=0)
    q = d - 0.42 * sign
    e.kit.beam(side.at(q, mid + 0.3, 0.1), side.at(q, mid - 0.24, 0.1), 0.11, 0.08, p["letter"], bevel=0, up=(0.3, 0, 1))
    for s in (-1, 1):
        e.kit.beam(side.at(q + 0.28 * s, mid - 0.02, 0.1), side.at(q, mid - 0.3, 0.1 + 0.004 * s), 0.11, 0.08, p["letter"], bevel=0)


def barrier(e, p, side, u, reach, d, y):
    """A post with a striped arm across the lane."""
    s = 1 if reach > 0 else -1
    side.box(u - 0.17, u + 0.17, y, y + 1.05, d - 0.17, d + 0.17, p["bar"])
    side.box(u - 0.18, u + 0.18, y + 1.05, y + 1.1, d - 0.18, d + 0.18, p["steel2"])
    side.box(u - 0.18, u + 0.18, y, y + 0.12, d - 0.18, d + 0.18, p["steel2"])
    side.box(u - 0.1, u + 0.1, y + 0.7, y + 0.95, d + 0.17, d + 0.18, p["steel2"])
    side.box(u - 0.05, u + 0.05, y + 1.1, y + 1.2, d - 0.05, d + 0.05, p["alarm"])
    n = 8
    for i in range(n):
        a, b = u + s * 0.17 + (reach - s * 0.17) * i / n, u + s * 0.17 + (reach - s * 0.17) * (i + 1) / n
        side.box(min(a, b), max(a, b), y + 0.86, y + 0.96, d + 0.19, d + 0.235, p["alarm" if i % 2 else "bar"])
    lo, hi = side.at(u - 0.17, y, d - 0.17), side.at(u + 0.17, y + 1.1, d + 0.17)
    e.solid("metal", [min(q) for q in zip(lo, hi)], [max(q) for q in zip(lo, hi)], 0xE8E8E4, True)


def entrance(e, p, lot, rng):
    side = Side(lot, (STONE_W, ENTRY), (STONE_E, ENTRY))
    gate = [x - STONE_W for x in GATE]
    left, right = gate[0] - 0.35, gate[3] + 0.35
    top = 4.35
    # Stone on either side and over the sign, a coping, and the roof behind it.
    for u0, u1, y0, y1 in ((0.0, left, -0.1, BAND), (right, side.long, -0.1, BAND), (0.0, side.long, BAND + 0.17, top)):
        side.box(u0, u1, y0, y1, -0.45, 0.0, p["bed"])
        ledges(side, p, rng, u0, u1, max(0.0, y0), y1)
        lo, hi = side.at(u0, y0, -0.45), side.at(u1, y1, 0.05)
        hidden(e, [min(q) for q in zip(lo, hi)], [max(q) for q in zip(lo, hi)])
    side.box(0.0, side.long, BAND, BAND + 0.17, -0.4, 0.13, p["cap"])
    side.box(0.0, side.long, top, top + 0.13, -1.1, 0.12, p["cap"])
    lo, hi = side.at(left, OPEN, -0.3), side.at(right, BAND + 0.17, 0.05)
    hidden(e, [min(q) for q in zip(lo, hi)], [max(q) for q in zip(lo, hi)])
    for u0, u1 in ((left, gate[0]), (gate[1], gate[2]), (gate[3], right)):
        lo, hi = side.at(u0, -0.1, -0.55), side.at(u1, OPEN, 0.05)
        hidden(e, [min(q) for q in zip(lo, hi)], [max(q) for q in zip(lo, hi)])
    portal(e, p, side, rng, gate, BAND, 1.0)
    # From the lane up to the garage's floor.
    for a, b in ((GATE[0], GATE[1]), (GATE[2], GATE[3])):
        n = 6
        z0, z1 = Z1 - 0.02, ENTRY + 0.35
        for i in range(n):
            c, d = z1 + (z0 - z1) * i / n, z1 + (z0 - z1) * (i + 1) / n
            y0, y1 = (-0.09 + (FLOOR + 0.09) * k / n for k in (i, i + 1))
            lot.faces(p["floor2"], [(a, y0, c), (b, y0, c), (b, y1, d), (a, y1, d)], [(0, 1, 2, 3)])
            hidden(e, (a, -0.4, d), (b, y0, c))
    lot.box((GATE[0] - 0.02, FLOOR - 0.1, Z1 - 0.06), (GATE[3] + 0.02, FLOOR + 0.014, Z1 + 0.012), p["steel2"], ("-y",))
    # Barriers just inside, and the island with its sign in front of the pier.
    barrier(e, p, side, gate[1] + 0.02, -(gate[1] - gate[0]) + 0.1, -0.86, 0.0)
    barrier(e, p, side, gate[2] - 0.02, gate[3] - gate[2] - 0.1, -0.86, 0.0)
    c = (GATE[1] + GATE[2]) / 2
    z0, z1 = ENTRY + 0.1, ENTRY + 3.1
    cast(e, p, lot, (c - 0.4, -0.3, z0), (c + 0.4, 0.06, z1))
    lot.box((c - 0.27, 0.05, z0 + 0.1), (c + 0.27, 0.075, z1 - 0.14), p["earth"], ("-y",))
    for i in range(7):
        e.PLANTS.append({"name": "privet", "pos": [round(c + rng.uniform(-0.08, 0.08), 3), 0.0, round(z0 + 0.35 + i * 0.36, 3)], "scale": round(rng.uniform(0.3, 0.45), 3), "yaw": rng.uniform(0, math.tau)})
    e.kit.rod((c, 0.05, z1 - 0.2), (c, 2.45, z1 - 0.2), 0.032, p["zinc"], 12)
    e.kit.lathe([(0.0, 0.0), (0.33, 0.0), (0.33, 0.02), (0.0, 0.02)], (c, 2.15, z1 - 0.165), (0, 0, 1), p["alarm"], sides=36)
    lot.box((c - 0.23, 2.09, z1 - 0.145), (c + 0.23, 2.21, z1 - 0.128), p["bar"])
    e.solid("metal", (c - 0.05, 0.05, z1 - 0.25), (c + 0.05, 2.45, z1 - 0.15), 0x9AA1A5, True)
    # The ticket machine, a notice and the tariff.
    u = right + 0.55
    side.box(u - 0.3, u + 0.3, 1.25, 2.15, 0.06, 0.1, p["sky"])
    e.kit.lettering("P", 0.72, lambda a, b, d: side.at(u + a, 1.7 + b, 0.1 + d), p["letter"], bold=0.02, depth=0.012, back=0.0)
    u = gate[1] + 0.45
    side.box(u - 0.28, u + 0.28, 1.45, 2.05, 0.045, 0.065, p["bar"])
    for k, (w, t) in enumerate(((0.4, 0.05), (0.3, 0.03), (0.36, 0.03), (0.26, 0.03), (0.34, 0.03))):
        side.box(u - 0.22, u - 0.22 + w, 1.93 - k * 0.095, 1.93 - k * 0.095 + t, 0.065, 0.077, p["steel2"])


def tower(e, p, lot):
    """The glazed stairs: flights zigzag up behind the glass, lit at night."""
    x0, x1, z0, z1 = TOWER
    top = DECKS[-1] + 3.6
    steel, glass = p["steel2"], p["glazing"]
    south = Side(lot, (x0, z1), (x1, z1))
    west, east = Side(lot, (x0, z0), (x0, z1)), Side(lot, (x1, z1), (x1, z0))
    w = south.long
    lot.box((x0 + 0.1, FLOOR, z0), (x1 - 0.1, top - 0.2, z0 + 0.12), p["warm"], ("-y",))
    levels = (0.02, *DECKS)
    for x in (x0, x1 - 0.14):  # corner posts
        for z in (z0, z1 - 0.14):
            lot.box((x, 0.0, z), (x + 0.14, top, z + 0.14), steel)
    lot.box((x0 - 0.12, top, z0 - 0.1), (x1 + 0.12, top + 0.16, z1 + 0.12), steel)
    lot.box((x0 + 0.1, top - 0.03, z0 + 0.1), (x1 - 0.1, top, z1 - 0.1), p["soffit"], ("+y",))
    for k, y in enumerate(levels):
        nxt = levels[k + 1] if k < 3 else top
        half = (y + nxt) / 2
        for s, long in ((south, w), (west, west.long), (east, east.long)):
            s.box(0.14, long - 0.14, nxt - 0.12, nxt, -0.12, 0.02, steel)
            if k < 3:
                s.box(0.14, long - 0.14, half - 0.04, half + 0.04, -0.1, 0.0, steel)
            n = 4
            for i in range(1, n):
                s.box(long * i / n - 0.025, long * i / n + 0.025, y, nxt - 0.12, -0.1, 0.0, steel)
            s.pane(0.14, long - 0.14, y, nxt - 0.12, -0.05, glass)
        lot.box((x0 + 0.14, y - 0.16, z0 + 0.12), (x1 - 0.14, y, z0 + 1.7), p["deck"])  # the landing at the back
        for i in range(3):
            q = x0 + 0.9 + i * 1.3
            lot.box((q - 0.45, nxt - 0.22, z0 + 0.8), (q + 0.45, nxt - 0.17, z0 + 0.9), p["tube"])
        if k == 3:
            break
        # Two flights along the glass, with a turn halfway.
        for flight, (a, b, y0, y1, d0) in enumerate(((x0 + 1.0, x1 - 1.1, y, half, z1 - 1.35), (x1 - 1.1, x0 + 1.0, half, nxt, z1 - 2.6))):
            n = 10
            for i in range(n):
                q0, q1 = a + (b - a) * i / n, a + (b - a) * (i + 1) / n
                yy = y0 + (y1 - y0) * (i + 1) / n
                lot.box((min(q0, q1), yy - 0.06, d0), (max(q0, q1), yy, d0 + 1.15), p["deck"])
            for d in (d0 - 0.03, d0 + 1.15):  # dark strings, and rails above them
                v = [(a, y0 - 0.22, d), (b, y1 - 0.22, d), (b, y1 + 0.1, d), (a, y0 + 0.1, d)]
                v += [(q[0], q[1], q[2] + 0.04) for q in v]
                faces = [(4, 5, 6, 7), (1, 0, 3, 2), (7, 6, 2, 3), (0, 1, 5, 4)]
                lot.faces(steel, v, faces if b > a else [tuple(reversed(f)) for f in faces])
                e.kit.beam((a, y0 + 0.95, d + 0.02), (b, y1 + 0.95, d + 0.02), 0.045, 0.045, p["zinc"], bevel=0)
                for i in range(0, 11, 2):
                    q, yy = a + (b - a) * i / 10, y0 + (y1 - y0) * i / 10
                    lot.box((q - 0.012, yy, d + 0.008), (q + 0.012, yy + 0.95, d + 0.032), p["zinc"])
        lot.box((x1 - 1.1, half - 0.14, z1 - 2.6), (x1 - 0.14, half, z1 - 0.16), p["deck"])
        lot.box((x0 + 0.14, nxt - 0.14, z1 - 2.6), (x0 + 1.0, nxt, z1 - 0.16), p["deck"])
        # A panel climbs the glass with the flights, as a dark zigzag.
        for s0, s1, y0, y1 in ((0.14, w - 0.14, y + 0.12, half + 0.12),):
            v = [south.at(s0, y0 - 0.4, 0.0), south.at(s1, y1 - 0.4, 0.0), south.at(s1, y1 + 0.18, 0.0), south.at(s0, y0 + 0.18, 0.0)]
            v += [south.at(s0, y0 - 0.4, 0.05), south.at(s1, y1 - 0.4, 0.05), south.at(s1, y1 + 0.18, 0.05), south.at(s0, y0 + 0.18, 0.05)]
            if k:
                lot.faces(p["panel"], v, [(4, 5, 6, 7), (1, 0, 3, 2), (7, 6, 2, 3), (0, 1, 5, 4)])
    # Doors at the foot, and the blue sign that lights up.
    for a in (w / 2 - 0.92, w / 2 + 0.02):
        for q0, q1, r0, r1 in ((a, a + 0.08, 0.02, 2.2), (a + 0.82, a + 0.9, 0.02, 2.2), (a + 0.08, a + 0.82, 0.02, 0.2), (a + 0.08, a + 0.82, 2.1, 2.2)):
            south.box(q0, q1, r0, r1, 0.0, 0.06, steel)
    for q in (w / 2 - 0.1, w / 2 + 0.06):
        south.box(q, q + 0.04, 0.85, 1.35, 0.09, 0.12, p["zinc"])
    south.box(w / 2 - 1.2, w / 2 + 1.2, 2.3, 2.38, 0.0, 1.0, steel)
    c = w / 2
    south.box(c - 0.62, c + 0.62, top - 1.75, top - 0.5, 0.02, 0.16, p["sky"])
    e.kit.lettering("P", 1.15, lambda a, b, d: south.at(c + a, top - 1.12 + b, 0.16 + d), p["letter"], bold=0.03, depth=0.03, back=0.0)
    e.light(((x0 + x1) / 2, 5.4, z1 - 1.6), (1.0, 0.86, 0.5), 700000, 9.0, 0.5)
    for lo, hi in (((x0, 0.0, z1 - 0.1), (x1, top, z1)), ((x0, 0.0, z0), (x0 + 0.1, top, z1)), ((x1 - 0.1, 0.0, z0), (x1, top, z1))):
        hidden(e, lo, hi, "metal")
    e.wall((x0, -1.0, Z1), (x1, 60.0, z1))
    cast(e, p, lot, (x0, -0.4, z0), (x1, 0.02, z1))


def top_deck(e, p, lot, rng):
    y = DECKS[-1]
    line = lambda a, b, c, d, q: lot.box((a, q, c), (b, q + 0.012, d), p["line"], ("-y",))  # noqa: E731
    for q in DECKS:  # bays along the front and down the middle
        for first, last, a, b in ((-53.7, TOWER[0] - 0.4, AISLE[1] + 0.2, Z1 - 0.3), (-27.7, X1, AISLE[1] + 0.2, Z1 - 0.3), (-48.9, -25.9, -81.1, AISLE[0])):
            for i in range(int((last - first) / 2.6) + 1):
                line(first + i * 2.6 - 0.05, first + i * 2.6 + 0.05, a, b, q)
    for i in range(12):
        x = X0 + 2.0 + i * 2.6
        if x < TOWER[0] - 1.5 or x > TOWER[1] + 1.5:
            for level in DECKS:  # cars nose up to the rail at the front of every deck
                if rng.random() < 0.55:
                    car(lot, p, rng, x, Z1 - 3.1, 1, level)
    for k, level in enumerate(DECKS[:2]):  # lamps under the decks above
        t = DECKS[k + 1] - THICK
        for i in range(9):
            x = X0 + 3.0 + i * 3.7
            for z in (Z1 - 2.6, -73.0, -84.5):
                lot.box((x - 0.6, t - 0.42, z - 0.05), (x + 0.6, t - 0.37, z + 0.05), p["tube"], ("+y",))
    for x in (-47.0, -26.0):  # lamp posts on the roof
        for z in (-73.1, -86.0):
            lot.box((x - 0.05, y, z - 0.05), (x + 0.05, y + 4.0, z + 0.05), p["steel2"])
            lot.box((x - 0.9, y + 4.0, z - 0.1), (x + 0.9, y + 4.07, z + 0.1), p["steel2"])
            for s in (-0.7, 0.7):
                lot.box((x + s - 0.18, y + 3.97, z - 0.08), (x + s + 0.18, y + 4.0, z + 0.08), p["tube"], ("+y",))
