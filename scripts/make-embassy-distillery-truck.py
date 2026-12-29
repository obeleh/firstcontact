#!/usr/bin/env python3
"""Makes the Dunmore Distillery's electric delivery truck (#814).

    pip install bpy numpy
    python3 scripts/make-embassy-distillery-truck.py SCRIPT_FONT.ttf SERIF_FONT.ttf

Run it from the repository root. The bundled model used Lobster for the slogan
and Playfair Display SC Bold for the name, both SIL Open Font License. The
truck is a narrow electric city truck with a roller-shutter box, drawn from
two photographs. Game axes: x is the truck's left, z is ahead.
"""

import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import vehicle_kit as kit  # noqa: E402  (loads bpy, which brings mathutils)
from mathutils import Matrix, Vector  # noqa: E402
from vehicle_kit import (Surface, ball, beam, boolean, box, curve, front, inset, lathe, lettering, loft,  # noqa: E402
                         prism, rod, rounded, side, tube, tyre)

AXLES = (1.39, -0.88)
WHEEL = 0.31
BACK, SPLIT, NOSE = -2.25, 1.05, 2.27
SCRIPT = SERIF = None


def paints():
    m = kit.material
    return {
        "green": m("Bottle green enamel", 0x17402C, 0.35, 0.2),
        "cream": m("Cream enamel", 0xEDE6D3, 0.12, 0.3),
        "shutter": m("Shutter slats", 0xF1ECDD, 0.1, 0.42),
        "alloy": m("Brushed alloy and brightwork", 0xB4B8BA, 0.62, 0.3),
        "copper": m("Copper leaf", 0xB4652C, 0.66, 0.3),
        "amber_ink": m("Amber lettering", 0xC98A2B, 0.2, 0.36),
        "ink": m("Green lettering", 0x17402C, 0.05, 0.42),
        "paper": m("Cream lettering", 0xF4ECD8, 0.04, 0.42),
        "skirt": m("Charcoal panels", 0x26292C, 0.12, 0.46),
        "gloss": m("Gloss black frame", 0x0D0F11, 0.3, 0.16),
        "seal": m("Window gaskets", 0x101113, 0.01, 0.74),
        "frame": m("Suspension and chassis", 0x1B1C1E, 0.26, 0.68),
        "rubber": m("Road rubber", 0x17181A, 0.01, 0.83),
        "chrome": m("Chrome", 0xD9DDE0, 0.97, 0.09),
        "trim": m("Cab trim", 0x2A2D30, 0.05, 0.6),
        "glass": m("Reflective cab glass", 0x1A2A33, 0.24, 0.04, 0.45),
        "lens": m("Lamp lenses", 0xE6ECEF, 0.27, 0.15, glow=(0.24, 0.23, 0.2)),
        "amber": m("Amber lens", 0xE07A12, 0.15, 0.2, glow=(0.148, 0.047, 0.003)),
        "ruby": m("Ruby lens", 0x8E1512, 0.17, 0.2, glow=(0.12, 0.003, 0.001)),
        "tag": m("Number plate", 0xE2B52B, 0.05, 0.45),
        "dark": m("Black lettering", 0x111214, 0.05, 0.42),
    }


def plan(y, back, ahead, wide, rf, bow):
    """A plan section of the cab with a bowed nose."""
    out = []
    for x, z in rounded(-wide, back, wide, ahead, (0.02, 0.02, rf, rf), 10):
        if z > (back + ahead) / 2:
            z += bow * (1 - (x / wide) ** 2) * (z - (back + ahead) / 2) / ((ahead - back) / 2)
        out.append((x, y, z))
    return out


def dense(rows, per=3):
    out = []
    for i in range(len(rows) - 1):
        a, b, c, d = rows[max(0, i - 1)], rows[i], rows[i + 1], rows[min(len(rows) - 1, i + 2)]
        for k in range(per):
            t = k / per
            out.append([0.5 * (2 * q + (r - o) * t + (2 * o - 5 * q + 4 * r - s) * t * t + (3 * q - o - 3 * r + s) * t ** 3)
                        for o, q, r, s in zip(a, b, c, d)])
    return out + [rows[-1]]


def face_out(obj, direction):
    normal = sum((q.normal * q.area for q in obj.data.polygons), Vector())
    if normal.dot(Vector(direction)) < 0:
        obj.data.flip_normals()


def patch(skin, outline, direction, mat, lift=0.003, rings=5):
    """A thin panel that hugs the cab inside an outline, seen along `direction`."""
    d = Vector(direction)

    def put(u, v):
        start = (u, v, 4) if abs(d.z) > 0.5 else (-d.x * 2.5, v, u)
        return skin.hit(start, d, lift) or Vector(start) + d * 1.7

    loop = []
    for i, a in enumerate(outline):
        b = outline[(i + 1) % len(outline)]
        n = max(1, int(math.dist(a, b) / 0.04))
        loop += [(a[0] + (b[0] - a[0]) * k / n, a[1] + (b[1] - a[1]) * k / n) for k in range(n)]
    cu, cv = (sum(q[i] for q in loop) / len(loop) for i in (0, 1))
    sheets = [[put(u + (cu - u) * k / rings, v + (cv - v) * k / rings) for u, v in loop] for k in range(rings)]
    sheets.append([put(cu, cv)] * len(loop))
    obj = loft(sheets, mat, smooth=60, name="patch")
    face_out(obj, -d)


SCREEN = [(-0.665, 1.17), (0.665, 1.17), (0.625, 1.86), (0.58, 1.93), (-0.58, 1.93), (-0.625, 1.86)]
DOOR_GLASS = [(1.235, 1.17), (1.235, 1.86), (1.265, 1.895), (1.50, 1.895), (1.56, 1.86), (1.925, 1.21), (1.90, 1.17)]


def cab(p):
    green, cream, gloss, seal, chrome = p["green"], p["cream"], p["gloss"], p["seal"], p["chrome"]
    lower = loft([plan(*row) for row in dense([(0.33, 1.06, 2.13, 0.775, 0.13, 0.05), (0.36, 1.06, 2.175, 0.79, 0.14, 0.06),
                                             (0.50, 1.06, 2.205, 0.80, 0.15, 0.06), (0.80, 1.06, 2.21, 0.80, 0.15, 0.06),
                                             (0.95, 1.06, 2.20, 0.80, 0.15, 0.06), (1.0, 1.06, 2.19, 0.797, 0.15, 0.06)])],
                 green, caps=True, smooth=40, name="lower cab")
    upper = loft([plan(*row) for row in dense([(1.004, 1.06, 2.187, 0.796, 0.15, 0.06), (1.12, 1.06, 2.15, 0.792, 0.15, 0.06),
                                             (1.40, 1.06, 2.02, 0.78, 0.15, 0.06), (1.70, 1.06, 1.88, 0.764, 0.15, 0.06),
                                             (1.92, 1.06, 1.765, 0.75, 0.15, 0.06), (2.02, 1.06, 1.695, 0.735, 0.15, 0.055),
                                             (2.08, 1.06, 1.60, 0.70, 0.14, 0.05), (2.12, 1.06, 1.46, 0.64, 0.12, 0.04),
                                             (2.135, 1.06, 1.30, 0.55, 0.08, 0.02)])], cream, caps=True, smooth=40, name="upper cab")
    skin, low = Surface(upper), Surface(lower)
    pane = inset(upper, 0.016, p["glass"])
    boolean(pane, [inset(upper, 0.024, p["trim"])])
    boolean(upper, [inset(upper, 0.03)])
    cutters = [prism(SCREEN, front(1.4), (0, 1.2), None), prism(DOOR_GLASS, side(0.4), (0, 1), None),
               prism(DOOR_GLASS, side(-1.4), (0, 1), None)]
    # Gloss black surrounds are cut from the shell itself, so they fit it.
    black = [prism([(-0.70, 1.03), (0.70, 1.03), (0.72, 1.12), (0.672, 1.89), (0.61, 1.972), (-0.61, 1.972), (-0.672, 1.89),
                    (-0.72, 1.12)], front(1.68), (0, 1.0), None),
             *(prism([(1.165, 1.03), (1.165, 1.92), (1.20, 1.955), (1.53, 1.955), (1.60, 1.92), (2.02, 1.17), (2.03, 1.03)],
                     side(0.55 if s > 0 else -1.55), (0, 1), None) for s in (1, -1))]
    boolean(upper, [kit.copy(c) for c in cutters])
    for c in black:
        boolean(kit.copy(upper, gloss), [kit.copy(c)], "INTERSECT")
    boolean(upper, black)
    for c in cutters:
        boolean(kit.copy(pane), [c], "INTERSECT")
    mesh = pane.data
    kit.bpy.data.objects.remove(pane)
    kit.bpy.data.meshes.remove(mesh)
    tube(skin.trace([(x, y, 4) for x, y in SCREEN], (0, 0, -1), 0.0, 0.03), 0.011, seal, 8, closed=True)

    # A green peak over the screen, and wipers.
    patch(skin, [(-0.60, 2.0), (0.60, 2.0), (0.55, 2.075), (-0.55, 2.075)], (0, 0, -1), green, 0.004)
    for x0, x1 in ((0.10, 0.44), (-0.34, 0.02)):
        foot = skin.hit((x0, 1.12, 4), (0, 0, -1), 0.02)
        tip = skin.hit((x1, 1.56, 4), (0, 0, -1), 0.018)
        ball(foot, 0.018, seal)
        rod(foot, tip, 0.007, seal, 8, 0.005)
        blade = skin.trace([(x1 - 0.13, 1.33, 4), (x1 + 0.09, 1.77, 4)], (0, 0, -1), 0.008, closed=False)
        tube(blade, 0.006, seal, 6)
    # Belt seal between the two halves, and the badge under the screen.
    tube([(x, 1.002, z) for x, _, z in plan(1.002, 1.07, 2.189, 0.797, 0.15, 0.06)], 0.006, seal, 6, closed=True)
    still(p, lambda u, v, d: (skin.hit((u, 1.085 + v, 4), (0, 0, -1), 0.003 + d)), 0.052, p["copper"])

    for s in (1, -1):
        d = (-s, 0, 0)
        tube(skin.trace([(s * 2, y, z) for z, y in DOOR_GLASS], d, 0.0, 0.03), 0.009, seal, 8, closed=True)
        tube(skin.trace([(s * 2, 1.18, 1.60), (s * 2, 1.79, 1.60)], d, -0.004, closed=False), 0.008, seal, 6)
        # Door shut line, handle in its black cup, hinges and step panel.
        for who, pts in ((skin, [(1.135, 1.01), (1.135, 1.95), (1.17, 1.985), (1.545, 1.985), (1.63, 1.94), (2.065, 1.16), (2.07, 1.01)]),
                         (low, [(1.135, 0.99), (1.135, 0.80)]), (low, [(2.07, 0.99), (2.05, 0.80), (1.88, 0.66)])):
            tube(who.trace([(s * 2, y, z) for z, y in pts], d, 0.0, closed=False), 0.0045, seal, 6)
        patch(low, [(1.17, 0.93), (1.35, 0.93), (1.35, 0.84), (1.17, 0.84)], d, p["skirt"], 0.002, 2)
        a, b = low.hit((s * 2, 0.885, 1.19), d, 0.02), low.hit((s * 2, 0.885, 1.33), d, 0.02)
        tube([low.hit((s * 2, 0.885, 1.185), d), a, b, low.hit((s * 2, 0.885, 1.335), d)], 0.010, gloss, 8)
        for y in (0.92, 0.72):
            q = low.hit((s * 2, y, 2.055), d, 0.006)
            rod(q - Vector((0, 0.03, 0)), q + Vector((0, 0.03, 0)), 0.011, p["skirt"], 10)
        # Wing mirrors.
        x, z = s * 0.965, 1.86
        prism(rounded(-0.075, 1.30, 0.075, 1.58, 0.045, 6), lambda u, v, w, x=x, z=z, s=s: (x + u, v, z + w + u * s * 0.3), (0, 0.075),
              gloss, 0.02)
        prism(rounded(-0.062, 1.315, 0.062, 1.565, 0.035, 6), lambda u, v, w, x=x, z=z, s=s: (x + u, v, z - w + u * s * 0.3),
              (0, 0.003), chrome)
        for y in (1.36, 1.52):
            q = skin.hit((s * 2, y, 1.80 - (y - 1.36) * 0.5), d)
            tube([q, (x - s * 0.05, y, z + 0.03)], 0.012, gloss, 8)
        # Round lamps: headlamp over indicator, deep set in black rings.
        for y, r, lens in ((0.86, 0.068, p["lens"]), (0.66, 0.056, p["lens"]), (0.52, 0.030, p["amber"])):
            q = low.hit((s * 0.615, y, 4), (0, 0, -1), 0.0)
            n = Vector((s * 0.16, 0, 1)).normalized()
            lathe([(0.0, -0.05), (r * 1.18, -0.05), (r * 1.20, 0.006), (r * 1.10, 0.012), (r * 1.02, 0.002)], q, n, gloss, 32)
            lathe([(r * 1.04, 0.0), (r * 1.02, 0.009), (r * 0.93, 0.007)], q, n, chrome, 32)
            lathe([(0.0, 0.022), (r * 0.4, 0.020), (r * 0.75, 0.013), (r * 0.95, 0.004), (r * 0.95, -0.01)], q, n, lens, 28, 60)
    # Lower grille, bumper lip, towing eye cap and number plate.
    put = lambda u, v, w: low.hit((u, v, 4), (0, 0, -1), 0.002 + w)  # noqa: E731
    patch(low, [(-0.44, 0.44), (0.44, 0.44), (0.40, 0.365), (-0.40, 0.365)], (0, 0, -1), gloss, 0.003, 3)
    for k in range(3):
        tube([put(-0.40 + 0.08 * i, 0.385 + 0.02 * k, 0.004) for i in range(11)], 0.004, p["alloy"], 6)
    plate = low.hit((0, 0.60, 4), (0, 0, -1)).z
    number_plate(p, (0, 0.60, plate), 1)
    lettering("DUNMORE", 0.075, lambda u, v, w: put(u, 0.80 + v, w), p["paper"], SERIF, fit=0.44)
    # Aerial.
    rod((0.45, 2.10, 1.42), (0.45, 2.52, 1.20), 0.0035, seal, 6, 0.002)
    ball((0.45, 2.10, 1.42), 0.016, seal)
    interior(p)
    # The dark flank round the wheel is cut from the shell, then the arch
    # from both.
    z = AXLES[0]
    hoop = [(z + math.cos(t) * 0.385, WHEEL + 0.02 + math.sin(t) * 0.385) for t in [math.pi * k / 22 for k in range(23)]]
    for s in (1, -1):
        def flank(a, b):
            return lambda u, v, d: (s * (a + d * (b - a)), v, u)
        panel = prism([(1.03, 0.795), (1.86, 0.795), (1.95, 0.70), (1.99, 0.25), (1.03, 0.25)], flank(0.5, 1.2), (0, 1), None)
        dark = boolean(kit.copy(lower, p["skirt"]), [kit.copy(panel)], "INTERSECT")
        boolean(lower, [panel])
        arch = prism([(z + 0.385, 0.2)] + hoop + [(z - 0.385, 0.2)], flank(0.45, 1.05), (0, 1), None)
        boolean(dark, [kit.copy(arch)])
        boolean(lower, [arch])
        loft([[(s * 0.795, b, a), (s * 0.45, b, a)] for a, b in hoop], p["frame"], closed=False, smooth=60)
        tube([(s * 0.803, b, a) for a, b in hoop], 0.012, p["skirt"], 8)


def number_plate(p, c, facing):
    x, y, z = c
    box((x - 0.24, y - 0.052, z - 0.01 if facing > 0 else z - 0.014), (x + 0.24, y + 0.052, z + 0.014 if facing > 0 else z + 0.01), p["dark"],
        0.003)
    f = facing
    box((x - 0.232, y - 0.045, z + f * 0.012), (x + 0.232, y + 0.045, z + f * 0.017), p["tag"], 0.002)
    lettering("DRAM-68", 0.085, lambda u, v, d: (x + f * u, y + v, z + f * (0.0175 + d)), p["dark"], bold=0.0015, spacing=1.15, fit=0.36)


def interior(p):
    trim = p["trim"]
    for s in (1, -1):
        box((s * 0.36 - 0.21, 1.0, 1.20), (s * 0.36 + 0.21, 1.10, 1.60), trim, 0.03, 3)
        box((s * 0.36 - 0.20, 1.06, 1.10), (s * 0.36 + 0.20, 1.62, 1.20), trim, 0.035, 3)
        box((s * 0.36 - 0.12, 1.64, 1.10), (s * 0.36 + 0.12, 1.80, 1.18), trim, 0.03, 3)
    box((-0.74, 1.0, 1.80), (0.74, 1.14, 2.06), p["skirt"], 0.04, 3)
    wheel, tilt = Vector((0.36, 1.24, 1.68)), Vector((0, 0.80, -0.60)).normalized()
    u, v = Vector((1, 0, 0)), tilt.cross(Vector((1, 0, 0)))
    tube([wheel + (u * math.cos(t) + v * math.sin(t)) * 0.17 for t in [math.tau * k / 28 for k in range(28)]], 0.012, p["gloss"], 8,
         closed=True)
    for t in (0.0, math.pi, -math.pi / 2):
        rod(wheel - tilt * 0.015, wheel + (u * math.cos(t) + v * math.sin(t)) * 0.165, 0.013, p["gloss"], 8)
    rod(wheel, (0.36, 1.08, 1.90), 0.022, p["gloss"], 12)
    box((-0.12, 1.13, 1.86), (0.12, 1.28, 1.885), p["gloss"], 0.008)


STILL = [(-0.62, -0.80), (0.62, -0.80), (0.62, -0.68), (0.54, -0.66), (0.60, -0.42), (0.52, -0.16), (0.30, 0.04), (0.16, 0.14), (0.13, 0.30),
         (0.20, 0.38), (0.18, 0.48), (0.11, 0.54), (0.10, 0.70), (0.20, 0.735), (0.66, 0.50), (0.72, 0.59), (0.20, 0.88), (0.02, 0.88),
         (-0.08, 0.80), (-0.11, 0.54), (-0.18, 0.48), (-0.20, 0.38), (-0.13, 0.30), (-0.16, 0.14), (-0.30, 0.04), (-0.52, -0.16),
         (-0.60, -0.42), (-0.54, -0.66), (-0.62, -0.68)]


def still(p, place, r, mat):
    """The distillery's mark: a copper pot still with its swan neck."""
    kit.add("still", [place(u * r, v * r, 0.0) for u, v in STILL], [tuple(range(len(STILL)))], mat, 60)
    obj = kit.bpy.context.scene.objects[-1]
    face_out(obj, Vector(place(0, 0, 1)) - Vector(place(0, 0, 0)))


def badge(p, place, r):
    """The still inside a ring, with barley either side."""
    n = 56
    ring = [(math.cos(math.tau * k / n), math.sin(math.tau * k / n)) for k in range(n)]

    def disc(q, d, mat):
        kit.add("disc", [place(c * q, s * q, d) for c, s in ring], [tuple(range(n))], mat, 60)
        face_out(kit.bpy.context.scene.objects[-1], Vector(place(0, 0, 1)) - Vector(place(0, 0, 0)))

    disc(r, 0.0, p["ink"])
    disc(r * 0.93, 0.0008, p["amber_ink"])
    disc(r * 0.89, 0.0016, p["ink"])
    still(p, lambda u, v, d: place(u, v + r * 0.06, 0.0024 + d), r * 0.62, p["copper"])
    for s in (1, -1):
        for k in range(7):
            t = -math.pi / 2 + s * (0.32 + 0.21 * k)
            for o in (-1, 1):
                a = t + s * 0.5 * o + (math.pi / 2 if s > 0 else -math.pi / 2)
                c = Vector((math.cos(t), math.sin(t))) * r * (0.76 + 0.045 * o)
                e, f = Vector((math.cos(a), math.sin(a))) * r * 0.085, Vector((-math.sin(a), math.cos(a))) * r * 0.028
                pts = [c - e, c - e * 0.2 + f, c + e, c - e * 0.2 - f]
                kit.add("grain", [place(q.x, q.y, 0.0024) for q in pts], [(0, 1, 2, 3)], p["amber_ink"], 60)
                face_out(kit.bpy.context.scene.objects[-1], Vector(place(0, 0, 1)) - Vector(place(0, 0, 0)))


def sheet(outline, place, d, mat):
    kit.add("sheet", [place(u, v, d) for u, v in outline], [tuple(range(len(outline)))], mat, 60)
    face_out(kit.bpy.context.scene.objects[-1], Vector(place(0, 0, 1)) - Vector(place(0, 0, 0)))


def slats(y0, y1, count):
    """The outline of a roller shutter: flat slats with narrow grooves."""
    out = []
    h = (y1 - y0) / count
    for k in range(count):
        y = y0 + h * k
        out += [(0.0, y + 0.0035), (0.0, y + h - 0.0035), (-0.005, y + h - 0.0015), (-0.005, y + h + 0.0015 if k < count - 1 else y + h)]
    return out + [(-0.02, y1), (-0.02, y0), (-0.005, y0)]


def cargo_box(p):
    cream, alloy, green, skirt, seal = p["cream"], p["alloy"], p["green"], p["skirt"], p["seal"]
    y0, y1, w = 0.80, 2.28, 0.84
    # Core, corner posts, sill and roof rails.
    box((-w + 0.03, y0, BACK + 0.03), (w - 0.03, y1 - 0.03, SPLIT - 0.02), cream, 0.004)
    for s in (1, -1):
        box((s * (w - 0.07), y0, SPLIT - 0.085), (s * w, y1, SPLIT), cream, 0.018, 3)
        box((s * (w - 0.07), y0, BACK), (s * w, y1, BACK + 0.085), green, 0.018, 3)
        box((s * (w - 0.075), y1 - 0.075, BACK + 0.003), (s * (w - 0.001), y1 - 0.001, SPLIT - 0.003), cream, 0.018, 3)
        box((s * (w - 0.05), y0, BACK + 0.02), (s * w, y0 + 0.045, SPLIT - 0.01), alloy, 0.006)
        # The side is one long roller shutter.
        z0, z1, x = BACK + 0.085, SPLIT - 0.085, w - 0.010
        prism(slats(y0 + 0.045, y1 - 0.075, 27), lambda u, v, d, s=s, x=x, z0=z0: (s * (x + u), v, z0 + d), (0, z1 - z0), p["shutter"])
        box((s * (x - 0.002), y0 + 0.047, z0 + 0.01), (s * (x + 0.006), y0 + 0.083, z1 - 0.01), alloy, 0.003)
        box((s * (x + 0.004), y0 + 0.055, -0.70), (s * (x + 0.018), y0 + 0.075, -0.40), p["gloss"], 0.005)
        for z in (z0 + 0.003, z1 - 0.003):
            rod((s * (x + 0.001), y0 + 0.045, z), (s * (x + 0.001), y1 - 0.075, z), 0.006, seal, 6)
        livery(p, s, x + 0.0012)
    box((-w + 0.01, y1 - 0.035, BACK + 0.01), (w - 0.01, y1 + 0.004, SPLIT - 0.01), cream, 0.012)
    box((-w + 0.03, y0 + 0.002, SPLIT - 0.04), (w - 0.03, y1 - 0.02, SPLIT - 0.006), cream, 0.004)
    # A fairing eases the roof down on to the cab.
    prism([(SPLIT - 0.01, 2.10), (SPLIT + 0.30, 2.12), (SPLIT + 0.16, 2.20), (SPLIT - 0.01, 2.262)], side(-0.62), (0, 1.24), cream, 0.012)

    # Charcoal skirt with the rear wheel arch.
    z = AXLES[1]
    arch = [(z + math.cos(t) * 0.40, max(0.30, WHEEL + 0.02 + math.sin(t) * 0.40)) for t in [math.pi * k / 22 for k in range(23)]]
    outline = [(BACK, 0.36), (BACK, y0 + 0.004), (SPLIT, y0 + 0.004), (SPLIT, 0.34)]
    outline += [(a, max(b, 0.34)) for a, b in arch]
    for s in (1, -1):
        prism(outline, lambda u, v, d, s=s: (s * (0.835 - d), v, u), (0, 0.16), skirt, 0.008)
        loft([[(s * 0.82, b, a), (s * 0.45, b, a)] for a, b in arch], p["frame"], closed=False, smooth=60)
        x = s * 0.8362
        for q0, q1 in ((0.98, 0.10), (0.06, -0.42)):
            tube([(x, y, q) for q, y in rounded(q1, 0.40, q0, 0.765, 0.02, 3)], 0.0035, seal, 6, closed=True)
        lathe([(0.0, 0.006), (0.014, 0.006), (0.017, 0.0)], (x, 0.72, 0.55), (s, 0, 0), alloy, 16)
        box((x - 0.004, 0.40, -2.16), (x + 0.008, 0.445, -2.06), p["ruby"], 0.004)
        box((x - 0.004, 0.40, -0.40), (x + 0.008, 0.44, -0.30), p["amber"], 0.004)
        on_skirt = lambda u, v, d, s=s: (s * (0.8355 + d), 0.585 + v, 0.55 - s * u)  # noqa: E731
        bolt = [(-0.30, -0.075), (-0.275, 0.012), (-0.315, 0.012), (-0.265, 0.10), (-0.225, 0.10), (-0.25, 0.038), (-0.212, 0.038)]
        sheet(bolt, on_skirt, 0.002, p["amber_ink"])
        lettering("100% ELECTRIC", 0.072, lambda u, v, d: on_skirt(u + 0.075, v + 0.026, d), p["paper"], bold=0.0015, spacing=1.12, fit=0.50)
        lettering("ZERO EMISSIONS. 46% ABV.", 0.036, lambda u, v, d: on_skirt(u + 0.075, v - 0.04, d), p["paper"], spacing=1.12, fit=0.50)
    # Charging flap on the left.
    prism(rounded(-1.86, 0.52, -1.66, 0.70, 0.025, 4), side(0.832), (0, 0.010), skirt, 0.004)
    lathe([(0.0, 0.004), (0.028, 0.004), (0.032, 0.0)], (0.842, 0.61, -1.76), (1, 0, 0), p["amber_ink"], 20)

    # Rear: roller door in green posts, lamps, plate and folded ramp.
    prism(slats(y0 + 0.05, y1 - 0.12, 26), lambda u, v, d: (-0.72 + d, v, -(-BACK - 0.012 + u)), (0, 1.44), p["shutter"])
    box((-w + 0.01, y1 - 0.125, BACK - 0.004), (w - 0.01, y1 - 0.005, BACK + 0.05), green, 0.012)
    box((-0.72, y0 + 0.005, BACK - 0.006), (0.72, y0 + 0.052, BACK + 0.03), alloy, 0.006)
    box((-0.12, y0 + 0.07, BACK - 0.010), (0.12, y0 + 0.095, BACK + 0.01), p["gloss"], 0.006)
    lettering("DUNMORE DISTILLERY CO", 0.075, lambda u, v, d: (-u, y1 - 0.065 + v, BACK - 0.0045 - d), p["paper"], SERIF, spacing=1.05, fit=1.25)
    behind = lambda u, v, d: (-u, v, BACK + 0.011 - d)  # noqa: E731
    badge(p, lambda u, v, d: behind(u, 1.86 + v, d), 0.235)
    lettering("Caution:", 0.20, lambda u, v, d: behind(u, 1.50 + v, d), p["amber_ink"], SCRIPT, fit=0.6)
    lettering("High spirits", 0.26, lambda u, v, d: behind(u, 1.28 + v, d), p["ink"], SCRIPT, fit=1.2)
    lettering("on board.", 0.24, lambda u, v, d: behind(u, 1.05 + v, d), p["ink"], SCRIPT, fit=1.0)
    box((-0.82, 0.38, BACK - 0.02), (0.82, y0, BACK + 0.06), skirt, 0.012)
    box((-0.80, 0.32, BACK - 0.05), (0.80, 0.42, BACK + 0.02), p["gloss"], 0.02, 3)
    for s in (1, -1):
        for y, mat in ((0.72, p["ruby"]), (0.635, p["amber"]), (0.55, p["lens"])):
            lathe([(0.0, 0.016), (0.020, 0.013), (0.034, 0.004), (0.034, -0.002)], (s * 0.70, y, BACK - 0.021), (0, 0, -1), mat, 24, 60)
            lathe([(0.034, 0.0), (0.040, 0.005), (0.040, -0.003)], (s * 0.70, y, BACK - 0.021), (0, 0, -1), p["gloss"], 24)
        for y in (1.05, 1.95):
            box((s * 0.765, y - 0.05, BACK - 0.009), (s * 0.80, y + 0.05, BACK), alloy, 0.004)
        box((s * 0.55, 0.14, -1.33), (s * 0.80, 0.42, -1.32), seal, 0.002)
    number_plate(p, (0, 0.60, BACK - 0.022), -1)
    prism(rounded(-0.50, 0.46, 0.50, 0.53, 0.01, 3), lambda u, v, d: (u, v, BACK - 0.05 + d), (0, 0.04), alloy, 0.004)


def livery(p, s, x):
    """The side's artwork, printed over the slats."""
    zc = -0.27

    def on(u, v, d):
        return (s * (x + d), v, zc - s * u)

    def fixed(z, v, d):
        return (s * (x + d), v, z)

    # Sweeping bands at the tail.
    low, high = 0.895, 2.198
    bow = [(low + (high - low) * k / 16) for k in range(17)]
    bend = [-1.60 - 0.22 * ((v - low) / (high - low)) ** 1.7 for v in bow]
    edge = BACK + 0.095
    sheet([(edge, low)] + list(zip(bend, bow)) + [(edge, high)], fixed, 0.0, p["ink"])
    for a, b, mat in ((0.0, 0.055, p["amber_ink"]), (0.075, 0.105, p["copper"])):
        sheet([(z + a, v) for z, v in zip(bend, bow)] + [(z + b, v) for z, v in reversed(list(zip(bend, bow)))], fixed, 0.0006, mat)
    badge(p, lambda u, v, d: on(u - 0.80, 1.79 + v, d), 0.34)
    lettering("DUNMORE", 0.36, lambda u, v, d: on(u + 0.42, 1.90 + v, d), p["ink"], SERIF, fit=1.42)
    lettering("DISTILLERY CO", 0.13, lambda u, v, d: on(u + 0.42, 1.665 + v, d), p["copper"], SERIF, spacing=1.18, fit=1.36)
    lettering("FINE HIGHLAND MALT SINCE 1868", 0.06, lambda u, v, d: on(u + 0.42, 1.545 + v, d), p["ink"], spacing=1.2, fit=1.36)
    sheet([(-1.08, 1.392), (1.12, 1.392), (1.12, 1.404), (-1.08, 1.404)], on, 0.0006, p["amber_ink"])
    lettering("Caution: High spirits on board.", 0.29, lambda u, v, d: on(u - 0.02, 1.15 + v, d), p["ink"], SCRIPT, fit=2.16)


def wheels(p):
    for z in AXLES:
        for s in (1, -1):
            c, a = Vector((s * 0.705, WHEEL, z)), (s, 0, 0)
            tyre(c, WHEEL, 0.19, 0.205, p["rubber"], 0, 3).name = "tyre"
            lathe([(0.19, -0.08), (0.207, -0.085), (0.207, 0.075), (0.214, 0.085), (0.205, 0.092), (0.19, 0.082), (0.175, 0.045),
                   (0.13, 0.03), (0.09, 0.058), (0.055, 0.062), (0.0, 0.062), (0.0, 0.05), (0.10, 0.02), (0.18, 0.02)], c, a, p["alloy"], 44,
                  closed=True)
            for k in range(12):
                t = math.tau * k / 12
                q = c + Vector((s * 0.0385, math.cos(t) * 0.153, math.sin(t) * 0.153))
                lathe([(0.0, 0.003), (0.013, 0.003), (0.015, -0.01)], q, (s, math.cos(t) * -0.3, math.sin(t) * -0.3), p["frame"], 10)
            lathe([(0.034, 0.06), (0.034, 0.082), (0.026, 0.09), (0.0, 0.092)], c, a, p["skirt"], 20)
            for k in range(5):
                t = math.tau * k / 5
                q = c + Vector((s * 0.058, math.cos(t) * 0.062, math.sin(t) * 0.062))
                lathe([(0.0, 0.016), (0.008, 0.015), (0.0095, 0.0)], q, a, p["chrome"], 6, 20)
        rod((-0.66, WHEEL, z), (0.66, WHEEL, z), 0.04, p["frame"], 12)
    box((-0.42, 0.26, -2.15), (0.42, 0.44, 2.0), p["frame"], 0.02)
    # Battery pack between the axles.
    box((-0.60, 0.24, -0.38), (0.60, 0.60, 0.90), p["frame"], 0.02)


def truck():
    p = paints()
    cab(p)
    cargo_box(p)
    wheels(p)


def main():
    global SCRIPT, SERIF
    SCRIPT, SERIF = (Path(a).resolve() for a in sys.argv[1:3])
    kit.reset()
    truck()
    if "--preview" in sys.argv:
        kit.preview(Path(sys.argv[sys.argv.index("--preview") + 1]).resolve(),
                    [(-4.0, 1.5, 4.9), (6.2, 1.5, -0.6), (3.5, 1.7, -5.0), (0.6, 1.4, 5.6)],
                    [(-0.1, 1.1, 0.4), (0, 1.15, 0.0), (0, 1.15, -0.4), (0, 1.1, 1)])
    else:
        kit.export(Path("assets/embassy-distillery-truck.glb"), "embassy-distillery-truck", ("tyre",))


if __name__ == "__main__":
    main()
