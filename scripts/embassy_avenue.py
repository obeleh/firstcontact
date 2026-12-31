"""The streets one sees from the open west end of Main Street.

make-embassy-avenue.py builds them. Players stop at x -51.5, so nothing here
is closer than 20 m, and detail falls with the distance from there. Terraces
of whole houses (embassy_houses.py) line the boulevard on either side of Main
Street and turn the corner into it. Behind them, and along the boulevard's
next blocks, stand plainer ones with their windows on the wall. The city
(make-embassy-city.py) takes over where these end.
"""

import math
import random
from types import SimpleNamespace

import embassy_houses as near
from embassy_hospital import Lot
from embassy_houses import ORANGE, PLUM, RED, UMBER
from embassy_office import Side

LINE = -73.5  # the terraces' fronts on the boulevard; Main Street's stand at z -9 and 10
KERB, FLOOR = -71.0, -0.03  # the boulevard's far kerb and the level of the streets
DEEP = near.FRONT - near.BACK
WALL = near.WALL

# Whole houses on the boulevard, from south to north. `deep` where a house of the city stands closer behind.
SOUTH_ROW = [
    dict(wide=7.0, wall=RED, floors=4, storey=3.35, bays=3, door=1, head="keystone", trim="lime", paint="navy", roof="flat", cornice="brackets", quoins=True, deep=7.5),
    dict(wide=6.4, wall="sage", floors=3, storey=3.25, bays=3, door=0, head="hood", trim="white", paint="plum", roof="flat", cornice="dentils", balcony=True, rustic=True),
    dict(wide=6.4, wall=PLUM, floors=3, storey=3.3, bays=3, door=2, head="arch", trim="lime", paint="teal", bay=0, roof="mansard", cornice="brackets"),
    dict(wide=6.0, wall="cream", floors=3, storey=3.2, bays=3, door=0, head="hood", trim="white", paint="oxide", roof="flat", cornice="brackets", shutters="moss", rustic=True),
    dict(wide=7.2, wall=ORANGE, floors=3, storey=3.4, bays=3, door=2, head="keystone", trim="lime", paint="moss", bay=0, roof="mansard", cornice="dentils", quoins=True),
]
NORTH_ROW = [
    dict(wide=7.4, wall=UMBER, floors=3, storey=3.4, bays=3, door=0, head="keystone", trim="lime", paint="oxide", bay=2, roof="mansard", cornice="brackets", quoins=True),
    dict(wide=6.2, wall="mist", floors=3, storey=3.25, bays=3, door=2, head="hood", trim="white", paint="navy", roof="flat", cornice="dentils", balcony=True, rustic=True),
    dict(wide=6.4, wall=RED, floors=4, storey=3.2, bays=3, door=0, head="arch", trim="lime", paint="oak", roof="flat", cornice="brackets", stoop=True),
    dict(wide=6.0, wall=ORANGE, floors=2, storey=3.4, bays=3, door=2, head="flat", trim="white", paint="slateblue", roof="mansard", cornice="dentils", shutters="slateblue"),
    dict(wide=7.0, wall=PLUM, floors=3, storey=3.35, bays=3, door=1, head="keystone", trim="lime", paint="mustard", roof="flat", cornice="brackets", quoins=True),
]
# Whole houses along Main Street, by their west and east ends.
MAIN = [
    (-1, -91.37, -82.4, dict(wall="cream", floors=3, storey=3.3, bays=4, door=1, head="hood", trim="white", paint="moss", roof="flat", cornice="brackets", shutters="slateblue", rustic=True)),
    (-1, -97.48, -91.37, dict(wall=RED, floors=3, storey=3.35, bays=3, door=0, head="arch", trim="lime", paint="teal", bay=2, roof="mansard", cornice="dentils")),
    (1, -89.92, -82.4, dict(wall=UMBER, floors=3, storey=3.3, bays=3, door=0, head="keystone", trim="lime", paint="oxide", bay=2, roof="flat", cornice="brackets")),
    (1, -95.76, -89.92, dict(wall="sage", floors=3, storey=3.35, bays=3, door=2, head="hood", trim="white", paint="plum", roof="mansard", cornice="dentils", rustic=True)),
]
# The plainer ones: ends, floors, wall, trim, door and what sets them apart.
FURTHER = [
    (-1, -104.84, -97.48, 3, ORANGE, "lime", "navy", "bay"), (-1, -111.5, -104.84, 3, "mist", "white", "oxide", "shutters"), (-1, -117.69, -111.5, 4, PLUM, "lime", "moss", ""),
    (-1, -124.58, -117.69, 3, RED, "lime", "oak", "mansard"), (-1, -131.85, -124.58, 3, UMBER, "brown", "teal", "bay"),
    (1, -101.96, -95.76, 4, RED, "lime", "navy", ""), (1, -108.25, -101.96, 2, "cream", "white", "moss", "mansard"), (1, -115.28, -108.25, 3, PLUM, "lime", "oxide", "bay"), (1, -122.35, -115.28, 4, ORANGE, "lime", "plum", ""),
]
# The next blocks on the boulevard, from south to north, with each house's depth.
BLOCKS = [
    (95.0, [(6.8, 3, RED, "lime", "navy", "", 5.33), (6.4, 3, "mist", "white", "oxide", "bay", 5.1), (6.6, 3, PLUM, "lime", "teal", "mansard", 5.1), (6.2, 4, ORANGE, "lime", "moss", "", 5.1), (7.0, 3, "cream", "white", "plum", "shutters", 5.19)]),
    (-61.0, [(7.0, 4, ORANGE, "lime", "oxide", "bay", 6.21), (6.2, 3, "sage", "white", "navy", "shutters", 5.1), (6.6, 3, RED, "lime", "moss", "mansard", 5.1), (6.4, 4, UMBER, "brown", "oak", "", 5.1), (6.8, 3, PLUM, "lime", "teal", "bay", 6.66)]),
]
# Bare gables of the city's houses, where a lower one used to hide them.
GABLES = [(-81.02, 31.0, 43.0, 13.97), (-79.71, -73.0, -61.0, 13.88), (-80.16, -94.0, -82.0, 10.54), (-78.83, 83.0, 95.0, 10.8)]

# Lamps, and the trees and cars for the map and make-avenue-cars.py: (x, z).
LAMPS = [(-71.5, -33.5), (-71.5, -13.0), (-71.5, 14.0), (-71.5, 34.0), (-93.0, -7.0), (-81.0, 8.0), (-111.0, -7.0), (-101.0, 8.0), (-56.4, -31.0), (-56.4, 25.0)]
TREES = [(-71.95, -39.0), (-71.95, -26.6), (-71.95, -20.0), (-71.95, 20.6), (-71.95, 27.6), (-71.95, 39.6), (-86.5, -7.45), (-99.5, -7.45), (-117.0, -7.45), (-87.5, 8.45), (-107.0, 8.45), (-119.5, 8.45)]


def turned(kit, objects, solids, way, x, z):
    """Moves a house from embassy_houses' own place, where it faces +x, to
    stand at (x, z) and face +x (0), +z (-1) or -z (1)."""
    from mathutils import Matrix

    spin = {0: 0.0, -1: -math.pi / 2, 1: math.pi / 2}[way]
    pose = Matrix.Translation((x, 0, z)) @ Matrix.Rotation(spin, 4, "Y") @ Matrix.Translation((-near.FRONT, 0, 0))
    for o in objects:
        o.data.transform(pose)
    for s in solids:
        s["pos"] = [round(v, 4) for v in pose @ kit_vector(s["pos"])]
        if way:
            s["size"] = s["size"][::-1]


def kit_vector(v):
    from mathutils import Vector

    return Vector(v)


def make(env, p):
    """Returns the brick walls, which are solids of the map."""
    import bpy

    e = SimpleNamespace(**env)
    near.materials(e, p)
    walls, scene = [], bpy.context.scene
    state = SimpleNamespace(lot=None, solids=[])

    def solid(name, lo, hi, color, hidden=False):
        if name == "stone" and not hidden:  # doorsteps: nobody climbs these
            state.lot.box(lo, hi, p["lime"], ("-y",))
        elif not hidden:
            state.solids.append({"name": name, "pos": [round((a + b) / 2, 4) for a, b in zip(lo, hi)], "rot": [0.0, 0.0, 0.0, 1.0], "size": [round(b - a, 4) for a, b in zip(lo, hi)], "color": color})

    e.solid, e.wall = solid, lambda lo, hi: None

    def stand(build, way, x, z, back=DEEP):
        state.lot, state.solids = Lot(bpy), []
        old, near.BACK = near.BACK, near.FRONT - back
        there = set(scene.objects)
        build(state.lot)
        state.lot.flush()
        near.BACK = old
        turned(e.kit, [o for o in scene.objects if o not in there], state.solids, way, x, z)
        walls.extend(state.solids)

    def whole(spec, name, number, wide, corner=False, north=False):
        h = dict(near.DEFAULTS, **{k: v for k, v in spec.items() if k != "deep"})
        h.update(wide=wide, z1=0.0, z0=-wide, number=number, corner=corner, north=north)
        return lambda lot: near.house(e, p, lot, SimpleNamespace(**h), random.Random(name))

    for name, z, row in (("south", 43.0, SOUTH_ROW), ("north", -9.0, NORTH_ROW)):
        for i, spec in enumerate(row):
            stand(whole(spec, f"{name} {i}", 21 + 2 * i, spec["wide"], i == 0, i == len(row) - 1), 0, LINE, z, spec.get("deep", DEEP))
            z -= spec["wide"]
    for i, (way, a, b, spec) in enumerate(MAIN):
        stand(whole(spec, f"main {i}", 30 + i, b - a), way, *((a, -9.0) if way < 0 else (b, 10.0)))
    for i, (way, a, b, *spec) in enumerate(FURTHER):
        stand(lambda lot: plain(e, p, lot, b - a, *spec, 12.0, "", random.Random(f"further {i}")), way, *((a, -9.0) if way < 0 else (b, 10.0)), 12.0)
    for k, (z, row) in enumerate(BLOCKS):
        for i, (wide, *spec) in enumerate(row):
            ends = ("s" if i == 0 else "") + ("n" if i == len(row) - 1 else "")
            stand(lambda lot: plain(e, p, lot, wide, *spec, ends, random.Random(f"block {k} {i}")), 0, LINE, z, spec[-1])
            z -= wide
    lot = Lot(bpy)
    for x, z0, z1, high in GABLES:
        lot.box((x - 0.05, 0.0, z0), (x + 0.02, high, z1), p["clay"], ("-y",))
    markings(p, lot)
    for x, z in TREES:  # an iron grating in the pavement
        for a, b, c, d in ((-0.62, 0.62, -0.62, -0.5), (-0.62, 0.62, 0.5, 0.62), (-0.62, -0.5, -0.5, 0.5), (0.5, 0.62, -0.5, 0.5)):
            lot.box((x + a, 0.0, z + c), (x + b, 0.1, z + d), p["iron"], ("-y",))
        lot.box((x - 0.5, 0.0, z - 0.5), (x + 0.5, 0.088, z + 0.5), p["loam"], ("-y",))
    lot.flush()
    for x, z in LAMPS:
        lamp(e, p, x, z)
    return walls


# --- The plainer houses ------------------------------------------------------
def openings(side, p, rng, centres, floors, storey, trim, skip=(), shut=None):
    """Windows laid on the wall: a dark room, curtains, a frame, sill and head."""
    for k in range(floors):
        for i, c in enumerate(centres):
            if (k, i) in skip:
                continue
            y0 = 1.15 + k * storey
            y1, a, b = y0 + (1.95 if k == 0 else 1.75), c - 0.47, c + 0.47
            side.pane(a, b, y0, y1, 0.012, p["lamplit" if rng.random() < 0.18 else "room"])
            if rng.random() < 0.6:
                cloth, w = rng.choice(p["drapes"]), rng.uniform(0.16, 0.3)
                side.pane(a, a + w, y0, y1, 0.018, cloth)
                side.pane(b - w, b, y0, y1, 0.018, cloth)
            else:
                side.pane(a, b, y1 - rng.uniform(0.3, 0.9), y1, 0.018, p["blind"])
            side.pane(a, b, y0, y1, 0.03, p["panes"])
            for u0, u1, v0, v1, d in ((a - 0.06, a, y0, y1, 0.07), (b, b + 0.06, y0, y1, 0.07), (a, b, y1 - 0.06, y1, 0.07), (a, b, (y0 + y1) / 2 - 0.03, (y0 + y1) / 2 + 0.03, 0.055), (c - 0.014, c + 0.014, y0, y1, 0.045)):
                side.box(u0, u1, v0, v1, 0.0, d, p["sashwork"])
            side.box(a - 0.14, b + 0.14, y0 - 0.13, y0, 0.0, 0.13, trim)
            side.box(a - 0.14, b + 0.14, y1, y1 + 0.2, 0.0, 0.09, trim)
            side.box(a - 0.18, b + 0.18, y1 + 0.2, y1 + 0.27, 0.0, 0.17, trim)
            if shut and k:
                for u in (a - 0.36, b + 0.08):
                    side.box(u, u + 0.28, y0, y1, 0.0, 0.05, p[shut])


def plain(e, p, lot, wide, floors, wall, trim, paint, kind, deep, ends, rng):
    storey = 3.35
    top = 1.15 + (floors - 1) * storey + 2.85
    x0, x1 = near.FRONT - deep, near.FRONT
    trim = p[trim]
    brick = wall if isinstance(wall, int) else PLUM
    e.solid("facade", (x0, 0.0, -wide), (x1, top, 0.0), brick)
    front = Side(lot, (x1, 0.0), (x1, -wide))
    if not isinstance(wall, int):  # paint over the brick
        front.box(0.0, wide, 0.0, top, 0.0, 0.01, p[wall])
        front = Side(lot, (x1 + 0.01, 0.0), (x1 + 0.01, -wide))
    centres = [0.62 + (i + 0.5) * (wide - 1.24) / 3 for i in range(3)]
    door, bay = rng.choice((0, 2)), None
    skip = {(0, door)}
    if kind == "bay":
        bay = 2 - door
        skip |= {(0, bay), (1, bay)}
    openings(front, p, rng, centres, floors, storey, trim, skip, "moss" if kind == "shutters" else None)
    sides = [front]
    if "s" in ends:
        sides.append(Side(lot, (x0, 0.0), (x1, 0.0)))
    if "n" in ends:
        sides.append(Side(lot, (x1, -wide), (x0, -wide)))
    for s in sides[1:]:
        if not isinstance(wall, int):
            s.box(0.0, deep, 0.0, top, 0.0, 0.01, p[wall])
            s.a = tuple(s.at(0.0, 0.0, 0.01)[i] for i in (0, 2))
        openings(s, p, rng, [deep * 0.27, deep * 0.73], floors, storey, trim)
    for s in sides:
        s.box(0.0, s.long, 0.0, 0.5, 0.0, 0.06, trim)
        s.box(0.0, s.long, 1.15 + storey - 0.55, 1.15 + storey - 0.38, 0.0, 0.08, trim)
        near.cornice(s, p, "brackets", top, trim, -0.1 if len(sides) > 1 else 0.0, s.long + (0.1 if len(sides) > 1 else 0.0))
    # The door, two steps up between pilasters.
    c = centres[door]
    front.box(c - 0.47, c + 0.47, 0.34, 2.5, 0.0, 0.05, p[paint])
    for q in (c - 0.33, c + 0.05):
        for v0, v1 in ((0.55, 1.15), (1.35, 2.3)):
            front.box(q, q + 0.28, v0, v1, 0.05, 0.07, p[paint])
    front.pane(c - 0.47, c + 0.47, 2.56, 2.98, 0.03, p["lamplit"])
    for q in (c - 0.72, c + 0.5):
        front.box(q, q + 0.22, 0.0, 3.0, 0.0, 0.16, trim)
    front.box(c - 0.8, c + 0.8, 3.0, 3.3, 0.0, 0.2, trim)
    front.box(c - 0.88, c + 0.88, 3.3, 3.42, 0.0, 0.4, trim)
    front.box(c - 0.75, c + 0.75, 0.0, 0.17, 0.0, 0.7, p["lime"])
    front.box(c - 0.7, c + 0.7, 0.17, 0.34, 0.0, 0.4, p["lime"])
    if bay is not None:
        c, end = centres[bay], 1.15 + storey + 2.2
        pts = [front.at(u, 0.0, d) for u, d in ((c - 1.15, 0.0), (c - 0.6, 0.66), (c + 0.6, 0.66), (c + 1.15, 0.0))]
        ring = [(q[0], q[2]) for q in pts]
        for q0, q1 in zip(ring, ring[1:]):
            s = Side(lot, q0, q1)
            s.box(0.0, s.long, 0.0, end, -0.05, 0.0, p["sashwork"])
            s.box(0.0, s.long, end - 0.1, end + 0.05, -0.05, 0.12, p["sashwork"])
            for y in (1.15, 1.15 + storey):
                s.box(0.0, s.long, y - 0.1, y, 0.0, 0.07, p["sashwork"])
                a, b = 0.1, s.long - 0.1
                s.pane(a, b, y + 0.04, y + 1.85, 0.008, p["room"])
                s.pane(a, b, y + 0.04, y + 1.85, 0.02, p["panes"])
                s.box(a, b, y + 0.92, y + 0.98, 0.0, 0.04, p["sashwork"])
                s.box(s.long / 2 - 0.02, s.long / 2 + 0.02, y, y + 1.85, 0.0, 0.035, p["sashwork"])
        lid = [(x, end + 0.05, z) for x, z in ring] + [front.at(c - 0.8, end + 0.4, 0.0), front.at(c + 0.8, end + 0.4, 0.0)]
        lot.faces(p["lead"], lid, [(0, 1, 4), (1, 2, 5, 4), (2, 3, 5)])
    if kind == "mansard":
        a, b = x1 - 0.05, x1 - 1.0
        lot.faces(p["slate"][0], [(a, top, 0.0), (a, top, -wide), (b, top + 2.4, -wide), (b, top + 2.4, 0.0)], [(0, 1, 2, 3)])
        lot.box((x0, top, -wide), (b, top + 2.4, 0.0), p["clay"], ("-y",))
        lot.box((x0, top + 2.4, -wide), (b + 0.05, top + 2.5, 0.0), p["lead"], ("-y",))
        for z in (0.0, -wide + 0.24):
            lot.faces(p["clay"], [(a + 0.1, top, z), (b, top + 2.7, z), (b, top, z), (a + 0.1, top, z - 0.24), (b, top + 2.7, z - 0.24), (b, top, z - 0.24)], [(0, 1, 2), (3, 5, 4), (0, 3, 4, 1)])
        s = Side(lot, (x1 - 0.2, 0.0), (x1 - 0.2, -wide))
        for c in (wide * 0.27, wide * 0.73):
            s.box(c - 0.6, c + 0.6, top + 0.35, top + 1.95, -0.9, 0.0, p["sashwork"])
            s.pane(c - 0.44, c + 0.44, top + 0.5, top + 1.8, 0.01, p["room"])
            s.pane(c - 0.44, c + 0.44, top + 0.5, top + 1.8, 0.02, p["panes"])
            s.box(c - 0.44, c + 0.44, top + 1.12, top + 1.18, 0.0, 0.035, p["sashwork"])
            s.box(c - 0.7, c + 0.7, top + 1.95, top + 2.05, -0.95, 0.12, p["lead"])
        ridge = top + 3.4
    else:
        for lo, hi in (((x0, -wide), (x1, -wide + 0.2)), ((x0, -0.2), (x1, 0.0)), ((x0, -wide + 0.2), (x0 + 0.2, -0.2)), ((x1 - 0.2, -wide + 0.2), (x1, -0.2))):
            lot.box((lo[0], top, lo[1]), (hi[0], top + 0.4, hi[1]), p["lime"], ("-y",))
        lot.box((x0 + 0.2, top, -wide + 0.2), (x1 - 0.2, top + 0.03, -0.2), p["roofing"], ("-y",))
        ridge = top + 1.3
    z = -wide + 0.5
    lot.box((x1 - 3.4, top, z - 0.45), (x1 - 2.8, ridge, z + 0.45), p["stack"], ("-y",))
    lot.box((x1 - 3.46, ridge, z - 0.5), (x1 - 2.74, ridge + 0.09, z + 0.5), p["lime"])
    for q in (-0.25, 0.25):
        lot.box((x1 - 3.2, ridge + 0.09, z + q - 0.1), (x1 - 3.0, ridge + 0.45, z + q + 0.1), p["pot"], ("-y",))


# --- The street --------------------------------------------------------------
def markings(p, lot):
    y = FLOOR
    mark = lambda x0, x1, z0, z1: lot.box((x0, y, z0), (x1, y + 0.013, z1), p["mark"], ("-y",))  # noqa: E731
    for i in range(12):  # zebra crossings on three sides of the junction
        z = -5.9 + i * 1.12
        mark(-74.6, -72.2, z, z + 0.55)
    for z in (-9.6, 7.9):
        for i in range(12):
            x = -70.2 + i * 1.12
            mark(x, x + 0.55, z, z + 2.4)
    mark(-75.6, -75.25, 0.75, 7.2)  # stop lines, on the right of each street
    mark(-70.7, -64.1, -10.6, -10.25)
    mark(-63.8, -57.2, 11.3, 11.65)
    for k in range(16):
        x = -79.5 - k * 7
        mark(x - 3, x, 0.44, 0.56)
    # On Main Street itself, where the road slopes down from the boulevard.
    def lie(x0, x1, z0, z1):
        up = lambda x: FLOOR - 0.06 * min(1.0, max(0.0, (x + 55.0) / 3.5))  # noqa: E731
        cuts = [x0, -55.0, x1] if x0 < -55.0 < x1 else [x0, x1]
        for a, b in zip(cuts, cuts[1:]):
            ring = [(a, z0), (a, z1), (b, z1), (b, z0)]
            verts = [(x, up(x) + h, z) for h in (0.0, 0.013) for x, z in ring]
            lot.faces(p["mark"], verts, [(4, 5, 6, 7)] + [(i, (i + 1) % 4, 4 + (i + 1) % 4, 4 + i) for i in range(4)])

    for i in range(11):
        lie(-55.35, -52.95, -5.55 + i * 1.12, -5.0 + i * 1.12)
    lie(-52.45, -52.1, -5.6, 0.1)


def lamp(e, p, x, z):
    """A cast-iron street lamp with a glazed lantern."""
    iron, kit = p["iron"], e.kit
    y = 0.02 if x > -60 else 0.08
    kit.lathe([(0.2, 0.0), (0.2, 0.14), (0.15, 0.2), (0.13, 0.7), (0.09, 0.82), (0.07, 0.9), (0.05, 3.5), (0.08, 3.56), (0.045, 3.64), (0.045, 3.72)], (x, y, z), (0, 1, 0), iron, sides=8)
    kit.rod((x - 0.32, y + 3.35, z), (x + 0.32, y + 3.35, z), 0.018, iron, 6)
    lot = Lot(__import__("bpy"))
    at = lambda r, h: [(x - r, y + h, z - r), (x + r, y + h, z - r), (x + r, y + h, z + r), (x - r, y + h, z + r)]  # noqa: E731
    band = [(i, 4 + i, 4 + (i + 1) % 4, (i + 1) % 4) for i in range(4)]
    lot.faces(p["lamp_on"], at(0.1, 3.75) + at(0.19, 4.2), band)
    lot.faces(iron, at(0.25, 4.2) + at(0.06, 4.42), [*band, (0, 1, 2, 3), (7, 6, 5, 4)])
    lot.box((x - 0.12, y + 3.7, z - 0.12), (x + 0.12, y + 3.75, z + 0.12), iron)
    lot.box((x - 0.025, y + 4.42, z - 0.025), (x + 0.025, y + 4.55, z + 0.025), iron)
    for sx in (-1, 1):
        for sz in (-1, 1):
            kit.rod((x + 0.105 * sx, y + 3.75, z + 0.105 * sz), (x + 0.195 * sx, y + 4.2, z + 0.195 * sz), 0.01, iron, 5)
    lot.flush()
