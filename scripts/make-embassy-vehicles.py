#!/usr/bin/env python3
"""Makes the Embassy's recovery truck (#814).

    pip install bpy numpy
    python3 scripts/make-embassy-vehicles.py truck SCRIPT_FONT.ttf

Run it from the repository root. The truck is a 1960s American heavy wrecker
with a twin-boom crane, measured from photographs of one from every side. The
bundled model used Lobster (SIL Open Font License) for its brush lettering.
Pass --preview PATH for renders instead of the asset.
"""

import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import vehicle_kit as kit  # noqa: E402  (loads bpy, which brings mathutils)
from mathutils import Matrix, Vector  # noqa: E402
from vehicle_kit import (Surface, ball, beam, boolean, both, box, chevrons, curve, front, inset,  # noqa: E402
                         join, lathe, lettering, level, loft, mirrored, prism, rod, rounded,
                         side, tube, tyre)

FONT = None


def paints(body):
    m = kit.material
    return {
        "body": m(*body),
        "white": m("White enamel", 0xE9E8E2, 0.12, 0.3),
        "black": m("Black enamel", 0x15171A, 0.2, 0.34),
        "frame": m("Suspension and chassis", 0x1B1C1E, 0.26, 0.68),
        "plate": m("Chequer plate", 0x232528, 0.5, 0.42),
        "chrome": m("Chrome", 0xD9DDE0, 0.97, 0.09),
        "steel": m("Brushed alloy and brightwork", 0xA9ADB0, 0.62, 0.3),
        "rope": m("Wire rope", 0x2A2622, 0.45, 0.6),
        "rubber": m("Road rubber", 0x17181A, 0.01, 0.83),
        "seal": m("Window gaskets", 0x101113, 0.01, 0.74),
        "trim": m("Padded seat vinyl", 0x18191C, 0.05, 0.55),
        "glass": m("Reflective cab glass", 0x1A2A33, 0.24, 0.04, 0.5),
        "lens": m("Lamp lenses", 0xE6ECEF, 0.27, 0.15, glow=(0.2, 0.19, 0.16)),
        "amber": m("Amber lens", 0xE07A12, 0.15, 0.2, glow=(0.148, 0.047, 0.003)),
        "ruby": m("Ruby lens", 0x8E1512, 0.17, 0.2, glow=(0.092, 0.003, 0.001)),
        "ink": m("Signwriting black", 0x111214, 0.05, 0.4),
    }


# --------------------------------------------------------------- recovery truck

AXLES = (2.0, -2.0)
TYRE = 0.53


def truck():
    p = paints(("Classic blue enamel", 0x17507D, 0.4, 0.2))
    truck_front(p)
    truck_cab(p)
    truck_running_gear(p)
    truck_bed(p)
    truck_crane(p)


def truck_front(p):
    blue, chrome, black, white = p["body"], p["chrome"], p["black"], p["white"]

    # Bonnet: a crowned top that widens from the radiator to the cowl.
    rings = []
    for z, w, top, low, square in ((2.44, 0.445, 1.845, 1.36, 2.7), (2.2, 0.455, 1.86, 1.36, 2.7),
                                   (1.9, 0.475, 1.875, 1.36, 2.7), (1.6, 0.51, 1.89, 1.36, 2.7),
                                   (1.3, 0.56, 1.905, 1.36, 2.7), (1.1, 0.6, 1.915, 1.36, 2.7)):
        ring = []
        for k in range(41):
            t = math.pi * k / 40
            c, s = math.cos(t), math.sin(t)
            ring.append((math.copysign(abs(c) ** (2 / square), c) * w,
                         low + abs(s) ** (2 / square) * (top - low), z))
        rings.append(ring)
    hood = loft(rings, blue, closed=False, caps=False)
    skin = Surface(hood)
    # Chrome flashes, the shut line and spring catches on both sides.
    for s in (1, -1):
        for y, z0, z1 in ((1.665, 2.3, 1.62), (1.595, 2.32, 1.55)):
            tube(skin.trace([(s * 2, y, z0), (s * 2, y, z1)], (-s, 0, 0), 0.003, closed=False),
                 0.008, chrome, 8)
        tube(skin.trace([(s * 2, 1.5, 2.42), (s * 2, 1.5, 1.32)], (-s, 0, 0), 0, closed=False),
             0.004, p["seal"], 6)
        for z in (2.36, 1.5):
            a = skin.hit((s * 2, 1.60, z), (-s, 0, 0), 0.012)
            b = skin.hit((s * 2, 1.47, z), (-s, 0, 0), 0.014)
            rod(a, b, 0.011, chrome, 10)
            ball(a, 0.02, chrome)
            ball(b, 0.017, chrome)
    tube([(0, 1.852, 2.42), (0, 1.88, 1.9), (0, 1.92, 1.12)], 0.007, chrome, 8)

    # Radiator shell with its rounded shoulders and slatted grille.
    def arch(w, low, top, r, z):
        return [(x, y, z) for x, y in rounded(-w, low, w, top, (0.05, 0.05, r, r), 12)]

    loft([arch(0.448, 1.0, 1.85, 0.25, 2.40), arch(0.462, 0.99, 1.875, 0.26, 2.42),
          arch(0.466, 0.985, 1.885, 0.26, 2.5), arch(0.46, 0.985, 1.875, 0.255, 2.555),
          arch(0.44, 0.99, 1.85, 0.24, 2.59), arch(0.41, 1.0, 1.815, 0.215, 2.604),
          arch(0.365, 1.035, 1.765, 0.13, 2.598), arch(0.348, 1.05, 1.745, 0.11, 2.58),
          arch(0.342, 1.055, 1.74, 0.105, 2.50)], chrome, smooth=60, name="shell")
    prism(rounded(-0.35, 1.04, 0.35, 1.75, 0.1), front(2.47), (0, 0.02), p["frame"])
    for k in range(13):
        x = -0.312 + 0.052 * k
        top = 1.735 - (0.03 if abs(x) > 0.27 else 0)
        box((x - 0.012, 1.06, 2.5), (x + 0.012, top, 2.575), blue, 0.007, 2)
    # Name plate and streamlined mascot.
    prism([(-0.21, 1.785), (-0.1, 1.775), (0.1, 1.775), (0.21, 1.785), (0.1, 1.825), (-0.1, 1.825)],
          front(2.6), (0, 0.014), chrome, 0.004)
    lettering("JOE'S", 0.042, lambda u, v, d: (u, 1.80 + v, 2.6145 + d), p["ink"], FONT, fit=0.17)
    tube([(0, 1.80, 2.606), (0, 1.86, 2.585), (0, 1.895, 2.53), (0, 1.90, 2.44)], 0.014, chrome, 10)
    ornament = [(0.0, 0.0), (0.05, 0.035), (0.11, 0.075), (0.02, 0.07), (-0.10, 0.11), (-0.04, 0.045),
                (-0.05, 0.0)]
    prism([(2.5 + z, 1.9 + y) for z, y in ornament], side(-0.012), (0, 0.024), chrome, 0.007)

    # Front wings: the crown rolls over into a deep side round the wheel.
    outer = curve([(0, 0.93, 2.665), (0, 1.09, 2.715), (0, 1.26, 2.70), (0, 1.40, 2.60),
                   (0, 1.475, 2.38), (0, 1.49, 2.05), (0, 1.445, 1.72), (0, 1.29, 1.45),
                   (0, 1.02, 1.27), (0, 0.76, 1.16), (0, 0.58, 1.10)], 7)
    inner = curve([(0, 0.93, 2.52), (0, 1.0, 2.505), (0, 1.075, 2.46), (0, 1.16, 2.36),
                   (0, 1.225, 2.2), (0, 1.25, 2.0), (0, 1.215, 1.78), (0, 1.09, 1.60),
                   (0, 0.91, 1.505), (0, 0.72, 1.45), (0, 0.58, 1.43)], 7)
    rings = []
    for a, b in zip(outer, inner):
        root = 0.40 + 0.24 * max(0, min(1, (2.3 - a.z) / 0.9))
        ring = [(root, a.y, a.z), ((root + 0.86) / 2, a.y + 0.006, a.z), (0.86, a.y, a.z)]
        reach = 0.62
        for k in range(1, 9):
            u = math.pi / 2 * k / 8
            q = a.lerp(b, reach * (1 - math.cos(u)))
            ring.append((0.86 + 0.29 * math.sin(u), q.y, q.z))
        for u in (0.8, 0.95, 1.0):
            q = a.lerp(b, u)
            ring.append((1.15 + 0.006 * (u > 0.9), q.y, q.z))
        q = a.lerp(b, 1.0)
        ring.append((1.135, q.y, q.z))
        q = a.lerp(b, 0.93)
        ring.append((1.13, q.y, q.z))
        ring.append((0.62, a.lerp(b, 0.8).y - 0.0, a.lerp(b, 0.8).z))
        rings.append(ring)
    wing = loft(rings, blue, closed=False, smooth=40, name="wing")
    mirrored(wing)
    # Bead where the wing meets the bonnet, and an inner splash panel.
    for s in (1, -1):
        box((s * 0.40, 0.95, 1.12), (s * 0.44, 1.5, 2.5), p["frame"], 0.004)
        tube([(s * (0.40 + 0.24 * max(0, min(1, (2.3 - q.z) / 0.9)) + 0.004), q.y + 0.002, q.z)
              for q in outer[18:52]], 0.007, p["seal"], 6)
    skin = Surface(wing)
    for s in (1, -1):
        # Headlamps sunk in the wing's face, with a small lamp below.
        lathe([(0.0, -0.06), (0.128, -0.06), (0.13, 0.0), (0.124, 0.022), (0.106, 0.03), (0.1, 0.012)],
              (s * 0.69, 1.265, 2.70), (0, 0, 1), black, 40)
        lathe([(0.102, 0.018), (0.098, 0.028), (0.09, 0.026)], (s * 0.69, 1.265, 2.70), (0, 0, 1),
              chrome, 40)
        lathe([(0.0, 0.05), (0.03, 0.048), (0.06, 0.041), (0.082, 0.03), (0.092, 0.02), (0.092, 0.0)],
              (s * 0.69, 1.265, 2.70), (0, 0, 1), p["lens"], 36, 60)
        for k in range(7):
            x = -0.06 + 0.02 * k
            h = math.sqrt(max(0, 0.082 ** 2 - x * x)) * 0.9
            box((s * 0.69 + x - 0.0015, 1.265 - h, 2.738), (s * 0.69 + x + 0.0015, 1.265 + h,
                2.752 - abs(x) * 0.22), p["lens"], 0)
        lathe([(0, 0.03), (0.03, 0.024), (0.042, 0.01), (0.045, -0.03)], (s * 0.66, 1.075, 2.70),
              (0, 0, 1), p["lens"], 24, 60)
        # Indicator on a chrome stalk.
        foot = skin.hit((0.95, 2, 2.42), (0, -1, 0))
        lathe([(0.03, 0.0), (0.024, 0.015), (0.012, 0.03), (0.012, 0.06)],
              (s * 0.95, foot.y - 0.005, 2.42), (0, 1, 0), chrome, 20)
        ball((s * 0.95, foot.y + 0.095, 2.42), 0.052, p["amber"], (1, 1, 0.75))
        lathe([(0.05, -0.012), (0.055, -0.004), (0.055, 0.004), (0.05, 0.012)],
              (s * 0.95, foot.y + 0.095, 2.42), (0, 0, 1), chrome, 28)

    # Push bumper with its hazard chevrons, tow hooks and grille guard.
    shape = [(-1.12, 0.50), (1.12, 0.50), (1.2, 0.60), (1.2, 0.95), (-1.2, 0.95), (-1.2, 0.60)]
    plate = [(x, y, 0) for x, y in shape]
    prism([(x, y) for x, y, _ in plate], front(2.90), (0, 0.03), black, 0.006)
    box((-1.2, 0.925, 2.72), (1.2, 0.955, 2.93), black, 0.006)
    for s in (1, -1):
        beam((s * 0.38, 0.72, 2.3), (s * 0.38, 0.72, 2.9), 0.09, 0.2, p["frame"])
        prism([(2.72, 0.955), (2.9, 0.955), (2.9, 0.55), (2.84, 0.55)], side(s * 1.19 - 0.01), (0, 0.02),
              black, 0.004)
    stripes = chevrons(-1.18, 0.515, 1.18, 0.925, 0.135, 0.62, front(2.931), white, 0.0)
    for stripe in stripes:
        for v in stripe.data.vertices:
            if v.co.y < 0.6 and abs(v.co.x) > 1.11 + (v.co.y - 0.515) * 0.8:
                v.co.x = math.copysign(1.11 + (v.co.y - 0.515) * 0.8, v.co.x)
    for s in (1, -1):
        for x in (0.1, 0.55, 1.0):
            for y in (0.55, 0.89):
                lathe([(0.0, 0.008), (0.008, 0.007), (0.013, 0.0)], (s * x, y, 2.932), (0, 0, 1),
                      p["steel"], 12, 60)
        hook = curve([(s * 0.66, 0.95, 2.86), (s * 0.66, 1.03, 2.86), (s * 0.66, 1.075, 2.90),
                      (s * 0.66, 1.06, 2.96), (s * 0.66, 1.01, 2.985)], 6)
        tube(hook, [0.03 - 0.012 * i / (len(hook) - 1) for i in range(len(hook))], white, 12)
        box((s * 0.66 - 0.05, 0.945, 2.8), (s * 0.66 + 0.05, 0.965, 2.92), white, 0.005)
    guard = [(-0.97, 0.95, 2.86)] + curve([(-0.97, 1.25, 2.86), (-0.95, 1.36, 2.86), (-0.86, 1.42, 2.86)], 6)
    guard += [(-q[0], q[1], q[2]) for q in reversed(guard)]
    tube(guard, 0.014, black, 10)
    for x in (-0.535, -0.40, -0.267, -0.133, 0, 0.133, 0.267, 0.40, 0.535):
        box((x - 0.0065, 0.95, 2.838), (x + 0.0065, 1.42, 2.882), black, 0.003, 1)


def cab_ring(y, back, ahead, wide, rf, rb, bow=0.0):
    """A plan section of the cab, bowed at the windscreen."""
    out = []
    for x, z in rounded(-wide, back, wide, ahead, (rb, rb, rf, rf), 10):
        u = max(0.0, 1 - (x / wide) ** 2)
        if z > (back + ahead) / 2:
            z += bow * u * (z - (back + ahead) / 2) / ((ahead - back) / 2)
        out.append((x, y, z))
    return out


def truck_cab(p):
    blue, chrome, seal = p["body"], p["chrome"], p["seal"]
    levels = [(0.965, 0.17, 1.30, 0.80, 0.10, 0.22, 0.0), (0.985, 0.165, 1.315, 0.82, 0.10, 0.23, 0.0),
              (1.2, 0.16, 1.325, 0.85, 0.10, 0.24, 0.0), (1.5, 0.16, 1.325, 0.865, 0.11, 0.25, 0.0),
              (1.72, 0.16, 1.315, 0.86, 0.12, 0.26, 0.015), (1.84, 0.162, 1.29, 0.85, 0.13, 0.27, 0.03),
              (1.88, 0.163, 1.265, 0.845, 0.135, 0.27, 0.04), (2.0, 0.168, 1.185, 0.82, 0.15, 0.28, 0.05),
              (2.12, 0.176, 1.10, 0.79, 0.17, 0.29, 0.055), (2.22, 0.195, 1.02, 0.75, 0.19, 0.30, 0.06),
              (2.29, 0.225, 0.955, 0.705, 0.21, 0.30, 0.06), (2.34, 0.275, 0.88, 0.64, 0.22, 0.29, 0.055),
              (2.375, 0.345, 0.79, 0.54, 0.20, 0.24, 0.04), (2.395, 0.43, 0.69, 0.40, 0.125, 0.125, 0.03),
              (2.402, 0.52, 0.60, 0.2, 0.035, 0.035, 0.01)]
    keys = [list(row) for row in levels]
    dense = []
    for i in range(len(keys) - 1):
        a, b, c, d = keys[max(0, i - 1)], keys[i], keys[i + 1], keys[min(len(keys) - 1, i + 2)]
        for k in range(3):
            t = k / 3
            dense.append([0.5 * (2 * q + (r - o) * t + (2 * o - 5 * q + 4 * r - s) * t * t
                                 + (3 * q - o - 3 * r + s) * t ** 3) for o, q, r, s in zip(a, b, c, d)])
    dense.append(keys[-1])
    cab = loft([cab_ring(*row) for row in dense], blue, caps=True, smooth=40, name="cab")
    outer = Surface(cab)
    pane = inset(cab, 0.022, p["glass"])
    core = inset(cab, 0.032, p["trim"])
    hollow = inset(cab, 0.035)
    boolean(pane, [core])
    boolean(cab, [hollow])

    screen = [(x, y) for x, y in rounded(-0.70, 1.915, 0.70, 2.245, (0.09, 0.09, 0.12, 0.12), 8)]
    screen = [(x * (1 - 0.10 * (y - 1.915) / 0.33), y - 0.035 * (x / 0.7) ** 2) for x, y in screen]
    door_glass = [(1.115, 1.83), (1.09, 1.90), (0.90, 2.17), (0.845, 2.215), (0.76, 2.23), (0.50, 2.225),
                  (0.435, 2.20), (0.405, 2.13), (0.405, 1.87), (0.425, 1.835), (0.46, 1.82), (1.08, 1.815)]
    rear = rounded(-0.40, 1.93, 0.40, 2.17, 0.07, 6)
    cutters = [prism(screen, front(0.75), (0, 1.2), None),
               prism(door_glass, side(0.45), (0, 1), None), prism(door_glass, side(-1.45), (0, 1), None),
               prism(rear, front(-0.3), (0, 0.8), None)]
    boolean(cab, [kit.copy(c) for c in cutters])
    panes = []
    for c in cutters:
        panes.append(boolean(kit.copy(pane), [c], "INTERSECT"))
    mesh = pane.data
    kit.bpy.data.objects.remove(pane)
    kit.bpy.data.meshes.remove(mesh)

    loop = outer.trace([(x, y, 3) for x, y in screen], (0, 0, -1), 0.001, 0.025)
    tube(loop, 0.017, seal, 8, closed=True)
    tube(outer.trace([(x, y, -2) for x, y in rear], (0, 0, 1), 0.001, 0.025), 0.014, seal, 8, closed=True)
    # Divider, wipers and sun-visor lip on the windscreen.
    tube(outer.trace([(0, 1.90, 3), (0, 2.25, 3)], (0, 0, -1), 0.0, closed=False), 0.014, seal, 8)
    for s in (1, -1):
        foot = outer.hit((s * 0.27, 1.885, 3), (0, 0, -1), 0.02)
        tip = outer.hit((s * 0.12, 2.16, 3), (0, 0, -1), 0.02)
        ball(foot, 0.017, chrome)
        rod(foot, tip, 0.007, chrome, 8, 0.004)
        blade = outer.trace([(s * 0.215, 1.95, 3), (s * 0.075, 2.21, 3)], (0, 0, -1), 0.006, closed=False)
        tube(blade, 0.0055, seal, 6)
        # Side windows: seal, quarter light bar and the winding pane's rail.
        tube(outer.trace([(s * 2, y, z) for z, y in door_glass], (-s, 0, 0), 0.001, 0.025), 0.013, seal, 8,
             closed=True)
        tube(outer.trace([(s * 2, 1.82, 0.93), (s * 2, 2.15, 0.90)], (-s, 0, 0), -0.004, closed=False),
             0.011, chrome, 8)
        # Door: shut lines, handle, hinges and grab handle.
        door = [(1.2, 1.03), (1.205, 1.72), (1.165, 1.86), (0.92, 2.235), (0.85, 2.27), (0.47, 2.275),
                (0.39, 2.24), (0.36, 2.16), (0.355, 1.08), (0.375, 1.035), (0.41, 1.02), (1.17, 1.015)]
        tube(outer.trace([(s * 2, y, z) for z, y in door], (-s, 0, 0), 0.0, 0.03), 0.005, seal, 6, closed=True)
        a, b = outer.hit((s * 2, 1.655, 0.52), (-s, 0, 0), 0.035), outer.hit((s * 2, 1.66, 0.38), (-s, 0, 0), 0.032)
        rod(a, b, 0.011, chrome, 10, 0.013)
        ball(b, 0.018, chrome)
        lathe([(0.02, 0), (0.017, 0.035)], outer.hit((s * 2, 1.66, 0.38), (-s, 0, 0)), (s, 0, 0), chrome, 16)
        for y in (1.18, 1.74):
            q = outer.hit((s * 2, y, 1.215), (-s, 0, 0), 0.008)
            rod(q - Vector((0, 0.04, 0)), q + Vector((0, 0.04, 0)), 0.013, blue, 10)
        grab = [outer.hit((s * 2, y, 0.29), (-s, 0, 0), lift) for y, lift in
                ((1.80, 0.0), (1.81, 0.045), (1.90, 0.05), (1.99, 0.045), (2.0, 0.0))]
        tube(curve(grab, 5), 0.011, chrome, 10)
        for y in (1.80, 2.0):
            lathe([(0.026, 0), (0.022, 0.012), (0.0, 0.014)], outer.hit((s * 2, y, 0.29), (-s, 0, 0)), (s, 0, 0),
                  chrome, 16)
        # West Coast mirror, its arms and the round spotter below.
        x = s * 1.10
        z = 0.98
        prism(rounded(-0.075, 1.84, 0.075, 2.25, 0.06, 6), lambda u, v, d, x=x, z=z, s=s:
              (x + u, v, z + d + u * s * 0.25), (0, 0.035), chrome, 0.008)
        prism(rounded(-0.064, 1.852, 0.064, 2.238, 0.05, 6), lambda u, v, d, x=x, z=z, s=s:
              (x + u, v, z - d + u * s * 0.25), (0, 0.003), p["lens"])
        loop = [(x + u, v, z + 0.018 + u * s * 0.25) for u, v in rounded(-0.095, 1.80, 0.095, 2.29, 0.07, 6)]
        tube(loop, 0.009, chrome, 8, closed=True)
        for y0, y1, z0 in ((2.27, 2.29, 0.95), (1.80, 1.80, 1.12)):
            tube([outer.hit((s * 2, y0, z0), (-s, 0, 0), -0.004) or (s * 0.72, y0, z0),
                  (x, y1, z + 0.018)], 0.009, chrome, 8)
        rod(outer.hit((s * 2, 2.0, 1.12), (-s, 0, 0)) or (s * 0.8, 2.0, 1.1), (x, 1.80, z + 0.018), 0.007, chrome, 8)
        lathe([(0.0, 0.03), (0.04, 0.026), (0.068, 0.008), (0.07, 0.0), (0.0, -0.002)], (x, 1.74, z), (0, 0, 1),
              chrome, 28, 50)
        # Door lettering.
        def on_door(u, v, d, s=s):
            q = outer.hit((s * 2, 1.455 + v, 0.78 - s * u), (-s, 0, 0), 0.0015 + d)
            return q
        lettering("Joe's", 0.36, on_door, p["white"], FONT, fit=0.62)
        swash = curve([(0.30, 0.035), (0.10, -0.015), (-0.24, -0.055)], 6)
        low = curve([(-0.24, -0.055), (-0.15, -0.085), (-0.12, -0.135), (-0.06, -0.085), (0.12, -0.065),
                     (0.30, 0.035)], 6)
        ribbon = [(q.x, q.y) for q in swash] + [(q.x, q.y) for q in low[1:-1]]

        def on_ribbon(u, v, d, s=s):
            return outer.hit((s * 2, 1.32 + v, 0.78 - s * u), (-s, 0, 0), 0.0015 + d)
        kit.add("ribbon", [on_ribbon(u, v, 0) for u, v in ribbon], [tuple(range(len(ribbon)))], p["white"], 60)
        face_out(kit.bpy.context.scene.objects[-1], (s, 0, 0))

        def on_ribbon_text(u, v, d, s=s):
            t = 0.12
            return outer.hit((s * 2, 1.277 + v + (u * t), 0.78 - s * u), (-s, 0, 0), 0.003 + d)
        lettering("GARAGE", 0.042, on_ribbon_text, p["ink"], bold=0.001, spacing=1.15)

        def on_door_low(u, v, d, s=s):
            return outer.hit((s * 2, 1.12 + v, 0.78 - s * u), (-s, 0, 0), 0.0015 + d)
        lettering("Wrecker Service", 0.105, on_door_low, p["white"], FONT, fit=0.6)

    # Body seams pressed round the back of the cab.
    for y in (2.03, 2.06):
        tube(outer.trace([(-2, y, 0.3), (-2, y, 0.17)], (1, 0, 0), 0.001, closed=False), 0.005, blue, 6)
        tube(outer.trace([(2, y, 0.3), (2, y, 0.17)], (-1, 0, 0), 0.001, closed=False), 0.005, blue, 6)
        tube(outer.trace([(-0.72, y, -2), (0.72, y, -2)], (0, 0, 1), 0.001, closed=False), 0.005, blue, 6)
    # Cab marker lamps and a pair of air horns.
    for x in (-0.50, -0.13, 0, 0.13, 0.50):
        q = outer.hit((x, 2.315 - 0.12 * x * x, 3), (0, 0, -1))
        d = Vector((x * 0.25, 0.75, 0.65)).normalized()
        lathe([(0.036, -0.012), (0.036, 0.006), (0.03, 0.012)], q, d, chrome, 20)
        lathe([(0.029, 0.010), (0.024, 0.035), (0.013, 0.052), (0.0, 0.055)], q, d, p["amber"], 20, 60)
    for x, r, y in ((0.40, 1.0, 2.42), (0.50, 0.8, 2.385)):
        lathe([(0.0, 0.0), (0.022, 0.0), (0.024, 0.05), (0.014, 0.07), (0.016, 0.24 * r), (0.024, 0.32 * r),
               (0.05, 0.40 * r), (0.054, 0.402 * r), (0.046, 0.395 * r), (0.02, 0.32 * r), (0.0, 0.3 * r)],
              (x, y + 0.02, 0.52), (0.03, -0.02, 1), chrome, 28, 50)
        rod((x, y - 0.09, 0.62), (x, y + 0.02, 0.62), 0.012, chrome, 10)

    # Interior: floor, seats, dashboard, wheel, gear levers and headlining.
    trim = p["trim"]
    box((-0.78, 1.0, 0.24), (0.78, 1.03, 1.26), trim, 0.004)
    for s in (1, -1):
        box((s * 0.42 - 0.24, 1.28, 0.42), (s * 0.42 + 0.24, 1.44, 0.88), trim, 0.05, 4)
        box((s * 0.42 - 0.23, 1.40, 0.30), (s * 0.42 + 0.23, 1.99, 0.44), trim, 0.05, 4,
            Matrix.Rotation(-0.1, 3, "X"))
        box((s * 0.42 - 0.2, 1.03, 0.45), (s * 0.42 + 0.2, 1.3, 0.82), p["frame"], 0.01)
    box((-0.76, 1.55, 1.12), (0.76, 1.84, 1.25), p["black"], 0.04, 4)
    for x, y, r in ((0.42, 1.76, 0.045), (0.31, 1.76, 0.03), (0.53, 1.76, 0.03), (0.36, 1.67, 0.028),
                    (0.48, 1.67, 0.028)):
        lathe([(0.0, 0.003), (r * 0.85, 0.004), (r, 0.008), (r * 1.08, 0.0)], (x, y, 1.12), (0, 0, -1), p["steel"], 24)
    wheel, tilt = Vector((0.42, 1.80, 0.93)), Vector((0, 0.72, -0.69)).normalized()
    u = Vector((1, 0, 0))
    v = tilt.cross(u)
    tube([wheel + (u * math.cos(t) + v * math.sin(t)) * 0.22 for t in
          [math.tau * k / 40 for k in range(40)]], 0.013, p["white"], 10, closed=True)
    for t in (0.5, 2.64, 4.71):
        rod(wheel - tilt * 0.02, wheel + (u * math.cos(t) + v * math.sin(t)) * 0.215, 0.012, p["white"], 8)
    lathe([(0.045, -0.03), (0.045, 0.012), (0.035, 0.02), (0.0, 0.022)], wheel, tilt, p["black"], 24)
    rod(wheel - tilt * 0.03, (0.42, 1.1, 1.24), 0.022, blue, 12)
    for x in (0.06, 0.14):
        tube([(x, 1.03, 0.86), (x + 0.02, 1.35, 0.88), (x, 1.58, 0.82)], 0.009, blue, 8)
        ball((x, 1.6, 0.815), 0.024, p["white"])


def face_out(obj, direction):
    """Winds a thin sheet to face `direction`."""
    normal = sum((q.normal * q.area for q in obj.data.polygons), Vector())
    if normal.dot(Vector(direction)) < 0:
        obj.data.flip_normals()


def star_wheel(p, x, z, s, front_wheel):
    """A cast-spoke wheel: painted star, white rim and wheel studs."""
    white, blue = p["white"], p["body"]
    y = TYRE
    c = (x, y, z)
    a = (s, 0, 0)
    lathe([(0.30, -0.10), (0.335, -0.115), (0.335, 0.10), (0.35, 0.115), (0.345, 0.125), (0.315, 0.122),
           (0.30, 0.10), (0.285, 0.03), (0.28, -0.05), (0.265, -0.06), (0.265, -0.075), (0.30, -0.09)],
          c, a, white, 64, 35, closed=True)
    lathe([(0.0, -0.09), (0.26, -0.09), (0.26, -0.075), (0.0, -0.07)], c, a, p["frame"], 40)
    depth = 0.075 if front_wheel else 0.03
    lathe([(0.0, -0.08), (0.12, -0.08), (0.125, depth - 0.03), (0.11, depth), (0.085, depth + 0.02),
           (0.0, depth + 0.022)], c, a, blue, 36)
    for k in range(6):
        t = math.tau * (k + 0.5) / 6
        out = Vector((0, math.cos(t), math.sin(t)))
        base = Vector(c)
        beam(base + out * 0.08 + Vector((s * (depth - 0.045), 0, 0)),
             base + out * 0.262 + Vector((s * 0.02, 0, 0)), 0.085, 0.085, blue, (0.055, 0.075), 0.018,
             up=(1, 0, 0))
        beam(base + out * 0.245 + Vector((s * 0.02, 0, 0)), base + out * 0.29 + Vector((s * 0.03, 0, 0)),
             0.07, 0.05, blue, None, 0.012, up=(1, 0, 0))
        lathe([(0.017, 0.0), (0.017, 0.028), (0.011, 0.032), (0.011, 0.045), (0.0, 0.046)],
              base + out * 0.262 + Vector((s * 0.045, 0, 0)), a, p["frame"], 6, 20)
    if front_wheel:
        lathe([(0.092, depth), (0.094, depth + 0.035), (0.085, depth + 0.06), (0.055, depth + 0.075),
               (0.0, depth + 0.08)], c, a, p["chrome"], 40, 60)
    else:
        for k in range(8):
            t = math.tau * k / 8
            q = Vector(c) + Vector((s * (depth + 0.018), math.cos(t) * 0.07, math.sin(t) * 0.07))
            lathe([(0.009, 0.0), (0.009, 0.012), (0.0, 0.013)], q, a, p["frame"], 6, 20)


def truck_running_gear(p):
    frame = p["frame"]
    for s in (1, -1):
        box((s * 0.40 - 0.04, 0.66, -2.92), (s * 0.40 + 0.04, 0.88, 2.55), frame, 0.008)
        tyre((s * 0.985, TYRE, AXLES[0]), TYRE, 0.27, 0.335, p["rubber"], 0, 4).name = "tyre"
        star_wheel(p, s * 0.985, AXLES[0], s, True)
        tyre((s * 1.02, TYRE, AXLES[1]), TYRE, 0.255, 0.335, p["rubber"], 44, 3).name = "tyre"
        star_wheel(p, s * 1.02, AXLES[1], s, False)
        tyre((s * 0.735, TYRE, AXLES[1]), TYRE, 0.255, 0.335, p["rubber"], 44, 1).name = "tyre"
        lathe([(0.32, -0.11), (0.335, -0.11), (0.335, 0.11), (0.32, 0.11)], (s * 0.735, TYRE, AXLES[1]),
              (1, 0, 0), p["white"], 48, closed=True)
        lathe([(0.0, -0.02), (0.32, -0.02), (0.32, 0.02), (0.0, 0.02)], (s * 0.735, TYRE, AXLES[1]), (1, 0, 0),
              frame, 40)
        # Leaf springs.
        for z, long in ((AXLES[0], 0.55), (AXLES[1], 0.62)):
            for k in range(4):
                r = long * (1 - k * 0.2)
                y = TYRE + 0.13 - k * 0.02
                tube([(s * 0.40, y + 0.09 * (q ** 2) * (r / long) ** 2, z + r * q) for q in
                      [i / 5 - 1 for i in range(11)]], 0.007, frame, 6, flat=5)
        # Fuel tanks behind chequer-plate steps, held by painted straps.
        for z0, z1 in ((0.10, 0.52), (0.58, 1.02)):
            box((s * 0.50, 0.50, z0), (s * 1.07, 0.93, z1), p["black"], 0.05, 4)
        box((s * 0.56, 0.62, 0.48), (s * 0.99, 0.65, 0.62), p["plate"], 0.004)
        box((s * 0.55, 0.905, 0.08), (s * 1.075, 0.94, 1.04), p["plate"], 0.006)
        chequer(p, s, 0.12, 0.50)
        chequer(p, s, 0.60, 1.00)
        for z in (0.21, 0.85):
            loop = [(s * u, v, z) for u, v in rounded(0.495, 0.49, 1.08, 0.945, 0.05, 5)]
            strap = []
            for q in loop:
                strap.append(q)
            band(strap, z, 0.05, p["body"])
            box((s * 1.0, 0.44, z - 0.03), (s * 1.06, 0.50, z + 0.03), p["body"], 0.006)
    rod((-0.95, TYRE, AXLES[0]), (0.95, TYRE, AXLES[0]), 0.05, frame)
    rod((-0.95, TYRE, AXLES[1]), (0.95, TYRE, AXLES[1]), 0.075, frame, 20)
    ball((0, TYRE, AXLES[1]), 0.21, frame, (1, 1, 0.9), 24)
    rod((0, TYRE, AXLES[1] + 0.15), (0, 0.72, 0.6), 0.045, p["steel"], 16)
    box((-0.2, 0.52, 0.55), (0.2, 0.9, 1.3), frame, 0.05, 3)
    box((-0.24, 0.55, 1.3), (0.24, 1.35, 2.3), frame, 0.04, 3)
    for z in (-2.85, -1.2, -0.2, 0.9):
        box((-0.4, 0.70, z - 0.04), (0.4, 0.84, z + 0.04), frame, 0.006)
    for z, r in ((-0.55, 0.13), (-0.95, 0.13)):
        lathe([(0.0, 0.0), (r * 0.8, 0.0), (r, 0.03), (r, 0.42), (r * 0.8, 0.45), (0.0, 0.45)],
              (-0.225, 0.52, z), (1, 0, 0), p["black"], 32)


def band(loop, z, width, mat):
    """A flat strap that follows a loop across the vehicle."""
    n = len(loop)
    c = Vector((sum(q[0] for q in loop) / n, sum(q[1] for q in loop) / n, z))
    rings = []
    for q in loop:
        q = Vector(q)
        out = (q - c)
        out = Vector((math.copysign(0.006, out.x), math.copysign(0.004, out.y), 0))
        rings.append([(q.x, q.y, z - width / 2), (q.x + out.x, q.y + out.y, z - width / 2),
                      (q.x + out.x, q.y + out.y, z + width / 2), (q.x, q.y, z + width / 2)])
    rings.append(rings[0])
    loft(rings, mat, smooth=30, name="strap")


def chequer(p, s, z0, z1):
    """Raised diamonds on the outer face of a step box."""
    verts, faces = [], []
    row = 0
    y = 0.56
    while y < 0.885:
        z = z0 + 0.03 + (0.0225 if row % 2 else 0)
        while z < z1 - 0.02:
            lean = 1 if row % 2 else -1
            a = Vector((0, 0.011, 0.011 * lean))
            b = Vector((0, -0.003 * lean, 0.003)) * 1.0
            q = Vector((s * 1.0702, y, z))
            top = q + Vector((s * 0.003, 0, 0))
            i = len(verts)
            verts += [q - a, q + b, q + a, q - b, top]
            faces += [(i, i + 1, i + 4), (i + 1, i + 2, i + 4), (i + 2, i + 3, i + 4), (i + 3, i, i + 4)]
            z += 0.045
        y += 0.0225
        row += 1
    obj = kit.bpy.data.meshes.new("chequer")
    obj.from_pydata([tuple(v) for v in verts], [], faces)
    obj.materials.append(p["plate"])
    out = kit.bpy.data.objects.new("chequer", obj)
    kit.bpy.context.collection.objects.link(out)
    for poly in obj.polygons:
        if poly.normal.x * s < 0:
            poly.flip()
    out["smooth"] = 10


BED = (0.0, -3.0)


def truck_bed(p):
    blue, white, chrome, seal = p["body"], p["white"], p["chrome"], p["seal"]
    top, step = 1.35, 1.47
    arch = [(AXLES[1] + math.cos(t) * 0.62, TYRE + 0.02 + math.sin(t) * 0.62)
            for t in [math.pi * (0.045 + 0.91 * k / 24) for k in range(25)]]
    outline = [(-3.0, 0.66), (-3.0, top), (-0.46, top), (-0.33, step), (0.0, step), (0.0, 0.67)]
    outline += [(z, max(y, 0.665)) for z, y in arch]
    for s in (1, -1):
        prism(outline, lambda u, v, d, s=s: (s * (1.2 - d), v, u), (0, 0.30), blue, 0.012)
        # Dark liner so the wheel arch reads as an opening.
        rings = [[(s * 1.17, y, z), (s * 0.55, y, z)] for z, y in
                 [(AXLES[1] + math.cos(t) * 0.605, TYRE + 0.02 + math.sin(t) * 0.605)
                  for t in [math.pi * k / 20 for k in range(21)]]]
        loft(rings, p["frame"], closed=False, smooth=60)
        # White capping, and chrome rails over it.
        cap = [(-3.0, top), (-0.46, top), (-0.33, step), (0.0, step)]
        for a, b in zip(cap, cap[1:]):
            beam((s * 1.10, a[1] + 0.008, a[0]), (s * 1.10, b[1] + 0.008, b[0]), 0.215, 0.022, white, None, 0.005)
        for z0, z1, y, posts in ((-1.0, -2.55, top, (-1.05, -1.75, -2.5)), (-0.05, -0.29, step, (-0.09, -0.25))):
            rod((s * 1.13, y + 0.075, z0), (s * 1.13, y + 0.075, z1), 0.015, chrome, 12)
            for z in (z0, z1):
                ball((s * 1.13, y + 0.075, z), 0.024, chrome)
            for z in posts:
                lathe([(0.026, 0.0), (0.02, 0.012), (0.011, 0.02), (0.011, 0.055), (0.021, 0.062), (0.021, 0.09)],
                      (s * 1.13, y + 0.015, z), (0, 1, 0), chrome, 16)
        # Locker doors, paddle latches and lamps.
        x = s * 1.2015
        for z0, z1, y0, y1 in ((-0.05, -0.76, 0.70, 1.30), (-0.80, -1.33, 0.70, 1.02)):
            tube([(x, y, z) for z, y in rounded(z1, y0, z0, y1, 0.015, 3)], 0.004, seal, 6, closed=True)
        for z, y in ((-0.67, 0.97), (-1.07, 0.94)):
            box((x - 0.004, y - 0.052, z - 0.052), (x + 0.004, y + 0.052, z + 0.052), chrome, 0.004)
            box((x - 0.002, y - 0.038, z - 0.036), (x + 0.007, y + 0.03, z + 0.036), p["steel"], 0.006)
        box((x - 0.004, 0.705, -0.09), (x + 0.012, 0.755, -0.22), p["amber"], 0.006)
        box((x - 0.004, 0.72, -2.74), (x + 0.012, 0.77, -2.87), p["ruby"], 0.006)
        # Chain-hook slot near the tail.
        box((x - 0.004, 0.83, -2.89), (x + 0.007, 1.24, -2.71), white, 0.004)
        box((x, 0.88, -2.845), (x + 0.0085, 1.19, -2.755), p["ink"], 0.002)
        tube([(x + 0.012, 0.90 + 0.27 * k / 10, -2.80 + 0.022 * math.sin(math.pi * k / 10)) for k in range(11)],
             0.012, white, 8)

        # Signwriting.
        def on_side(y, z, s=s):
            return lambda u, v, d: (s * (1.2 + d), y + v, z - s * u)
        lettering("HEAVY DUTY TOWING & RECOVERY", 0.125, on_side(1.235, -1.52), white, shear=0.22, bold=0.0035,
                  spacing=1.05, fit=2.22)
        lettering("JOE'S GARAGE", 0.1, on_side(1.115, -0.98 if s > 0 else -0.98), white, bold=0.002, spacing=1.12,
                  fit=0.68)
        lettering("DIAL", 0.045, on_side(0.86, -0.83), white, spacing=1.1)
        lettering("555-0163", 0.1, on_side(0.775, -1.075), white, bold=0.0025, spacing=1.2, fit=0.48)
        # Mud flaps.
        box((s * 0.60, 0.17, -2.70), (s * 1.18, 0.70, -2.685), p["seal"], 0.003)
        lettering("JOE'S", 0.15, lambda u, v, d, s=s: (s * 0.89 - u, 0.42 + v, -2.7005 - d), white, FONT, fit=0.42)

    # Deck, front bulkhead and striped tail.
    box((-0.92, 1.10, -2.97), (0.92, 1.125, -0.02), p["plate"], 0.004)
    for k in range(34):
        z = -0.12 - k * 0.083
        box((-0.9, 1.124, z - 0.009), (0.9, 1.131, z + 0.009), p["plate"], 0, 1)
    box((-1.19, 0.70, -0.035), (1.19, 1.33, -0.005), blue, 0.008)
    box((-1.2, 0.66, -3.03), (1.2, 1.36, -2.985), blue, 0.01)
    rear = lambda u, v, d: (-u, v, -3.03 - d)  # noqa: E731
    chevrons(-1.185, 0.68, 1.185, 1.345, 0.118, 0.60, rear, white, 0.0)
    box((-0.42, 1.255, -3.045), (0.42, 1.345, -3.03), blue, 0.004)
    lettering("JOE'S 750", 0.052, lambda u, v, d: (-u, 1.30 + v, -3.0455 - d), white, bold=0.0015, spacing=1.2)
    for s in (1, -1):
        for y in (1.10, 0.87):
            lathe([(0.075, 0.0), (0.075, 0.016), (0.066, 0.024), (0.062, 0.018)], (s * 0.985, y, -3.03), (0, 0, -1),
                  p["steel"], 32)
            lathe([(0.062, 0.016), (0.05, 0.03), (0.0, 0.036)], (s * 0.985, y, -3.03), (0, 0, -1), p["ruby"], 32, 60)
        # Tie-down eyes, stiff legs, reversing lamps and hooks.
        prism([(s * 0.74 + u, v) for u, v in ((-0.07, 1.36), (0.07, 1.36), (0.075, 1.29), (0.04, 1.24), (-0.04, 1.24),
                                              (-0.075, 1.29))], front(-3.10), (0, 0.075), blue, 0.012)
        box((s * 0.74 - 0.035, 1.285, -3.103), (s * 0.74 + 0.035, 1.325, -3.09), p["ink"], 0.008)
        box((s * 0.70 - 0.075, 0.47, -3.10), (s * 0.70 + 0.075, 0.75, -2.97), blue, 0.012)
        lathe([(0.11, 0.0), (0.11, 0.02), (0.0, 0.022)], (s * 0.70, 0.45, -3.035), (0, 1, 0), blue, 28)
        rod((s * 0.6, 0.56, -3.05), (s * 0.86, 0.56, -3.05), 0.022, blue)
        lathe([(0.0, 0.0), (0.055, 0.0), (0.062, 0.05), (0.055, 0.055)], (s * 0.30, 0.60, -2.98), (0, 0, -1), p["black"], 28)
        lathe([(0.053, 0.05), (0.03, 0.064), (0.0, 0.068)], (s * 0.30, 0.60, -2.98), (0, 0, -1), p["lens"], 28, 60)
        rod((s * 0.30, 0.65, -3.0), (s * 0.30, 0.72, -3.0), 0.016, p["frame"])
        hook = curve([(s * 0.70, 0.86, -3.03), (s * 0.70, 0.85, -3.09), (s * 0.70, 0.80, -3.10), (s * 0.70, 0.765, -3.07),
                      (s * 0.70, 0.79, -3.05)], 5)
        tube(hook, 0.016, blue, 10)
    # Pintle hitch.
    box((-0.13, 0.55, -3.07), (0.13, 0.76, -3.02), blue, 0.012)
    tube(curve([(0, 0.70, -3.07), (0, 0.72, -3.14), (0, 0.67, -3.19), (0, 0.60, -3.17), (0, 0.585, -3.12)], 5), 0.026,
         blue, 12)
    lathe([(0.075, 0.0), (0.085, 0.02), (0.085, 0.07), (0.06, 0.10), (0.0, 0.105)], (1.08, 1.29, -3.03), (0, 0, -1),
          p["black"], 32)


def chain(a, b, mat, link=0.075, wire=0.0095):
    a, b = Vector(a), Vector(b)
    axis = (b - a).normalized()
    count = max(1, round((b - a).length / (link * 0.72)))
    u = axis.cross(Vector((0.3, 0.1, 1))).normalized()
    v = axis.cross(u)
    for k in range(count):
        c = a.lerp(b, (k + 0.5) / count)
        w = u if k % 2 else v
        loop = [c + axis * (math.sin(t) * link * 0.5) + w * (math.cos(t) * link * 0.3) for t in
                [math.tau * i / 12 for i in range(12)]]
        tube(loop, wire, mat, 6, closed=True)


def hook(eye, mat, size=0.1, turn=1):
    """A forged hook hanging from an eye."""
    e = Vector(eye)
    tube([e + Vector((math.cos(t) * size * 0.26, math.sin(t) * size * 0.26 - size * 0.2, 0)) for t in
          [math.tau * i / 16 for i in range(16)]], size * 0.1, mat, 8, closed=True)
    pts = [(0, -0.42), (0.02, -0.75), (0.32, -1.05), (0.30, -1.45), (-0.05, -1.62), (-0.38, -1.45), (-0.45, -1.15)]
    path = curve([e + Vector((turn * x * size, y * size, 0)) for x, y in pts], 5)
    n = len(path)
    tube(path, [size * (0.11 + 0.09 * math.sin(math.pi * min(1, i / (n * 0.8)))) for i in range(n)], mat, 10)


def sheave(c, axis, r, mat, metal, width=0.035):
    w = width / 2
    lathe([(0.0, -w), (r * 0.98, -w), (r, -w * 0.8), (r * 0.8, -w * 0.15), (r * 0.8, w * 0.15), (r, w * 0.8), (r * 0.98, w),
           (0.0, w)], c, axis, mat, 32)
    a = Vector(axis).normalized()
    rod(Vector(c) - a * (w + 0.035), Vector(c) + a * (w + 0.035), r * 0.22, metal, 12)


def truck_crane(p):
    white, blue, rope = p["white"], p["body"], p["rope"]
    # Mast: two posts, braces, a crosshead and front stays.
    for s in (1, -1):
        box((s * 0.66 - 0.085, 1.12, -0.60), (s * 0.66 + 0.085, 2.46, -0.40), white, 0.014)
        rod((s * 0.66, 1.13, -0.665), (s * 0.66, 2.36, -0.665), 0.055, white, 24)
        beam((s * 0.66, 1.13, -0.12), (s * 0.66, 2.42, -0.30), 0.10, 0.12, white)
        beam((s * 0.56, 2.38, -0.62), (s * 0.44, 1.14, -1.50), 0.11, 0.12, white)
        beam((s * 0.12, 2.40, -0.52), (s * 0.40, 1.14, -0.52), 0.07, 0.09, white)
        for y in (1.13, 2.30):
            box((s * 0.66 - 0.12, y, -0.75), (s * 0.66 + 0.12, y + 0.05, -0.36), white, 0.01)
        # Swivel head with its upper arm and lead sheaves.
        box((s * 0.66 - 0.10, 2.44, -0.74), (s * 0.66 + 0.10, 2.56, -0.34), white, 0.016)
        lathe([(0.10, 0.0), (0.10, 0.03), (0.075, 0.05), (0.075, 0.09)], (s * 0.66, 2.55, -0.54), (0, 1, 0), white, 28)
        for x, y0, y1, z0, z1 in ((0.64, 2.60, 2.73, -0.38, -1.05), (0.50, 2.76, 2.90, -0.46, -1.10)):
            for d in (-0.038, 0.038):
                prism([(z0, y0), (z0 - 0.02, y1), (z0 - 0.22, y1), (z1, y1 - 0.02), (z1, y1 - 0.075), (z0 - 0.30, y0)],
                      side(s * x + d - 0.008), (0, 0.016), white, 0.004)
            sheave((s * x, (y0 + y1) / 2, z0 - 0.14), (1, 0, 0), 0.066, blue, p["steel"])
        beam((s * 0.55, 2.60, -0.50), (s * 0.50, 2.80, -0.52), 0.13, 0.12, white)
        # Flood lamp.
        rod((s * 0.68, 2.6, -0.36), (s * 0.68, 2.83, -0.34), 0.011, p["frame"], 8)
        lathe([(0.0, 0.085), (0.035, 0.08), (0.062, 0.058), (0.076, 0.025), (0.08, -0.01), (0.078, -0.02)],
              (s * 0.68, 2.90, -0.36), (0, 0, 1), p["black"], 28, 60)
        lathe([(0.074, -0.018), (0.05, -0.034), (0.0, -0.04)], (s * 0.68, 2.90, -0.36), (0, 0, 1), p["lens"], 28, 60)
        tube(curve([(s * 0.68, 2.84, -0.34), (s * 0.60, 2.72, -0.32), (s * 0.45, 2.70, -0.33), (s * 0.2, 2.68, -0.36)], 6),
             0.007, p["seal"], 6)
        lathe([(0.055, 0.0), (0.055, 0.02), (0.03, 0.022), (0.03, -0.002)], (s * 0.56, 2.32, -0.80), (1, 0, 0), white, 20,
              closed=True)
    box((-0.76, 2.38, -0.62), (0.76, 2.52, -0.42), white, 0.014)
    box((-0.40, 2.52, -0.60), (0.40, 2.70, -0.44), white, 0.012)
    prism([(-0.62, 2.52), (0.62, 2.52), (0.42, 2.70), (-0.42, 2.70)], front(-0.55), (0, 0.06), white, 0.006)
    box((-0.31, 2.555, -0.438), (0.31, 2.665, -0.430), p["ink"], 0.003)
    lettering("JOE'S 750", 0.088, lambda u, v, d: (u, 2.61 + v, -0.430 + d), white, bold=0.002, spacing=1.35)
    box((-0.31, 2.555, -0.608), (0.31, 2.665, -0.600), p["ink"], 0.003)
    lettering("JOE'S 750", 0.088, lambda u, v, d: (-u, 2.61 + v, -0.608 - d), white, bold=0.002, spacing=1.35)
    box((-0.15, 2.425, -0.64), (0.15, 2.465, -0.62), p["ink"], 0.004)
    for x in (-0.11, 0, 0.11):
        ball((x, 2.445, -0.642), 0.021, p["ruby"], (1, 1, 0.7))
    # Winch gearbox and bull gears between the posts.
    box((-0.30, 1.13, -0.72), (0.30, 1.62, -0.22), white, 0.03, 3)
    for s in (1, -1):
        lathe([(0.0, -0.02), (0.30, -0.02), (0.30, 0.02), (0.24, 0.025), (0.22, 0.008), (0.08, 0.008), (0.07, 0.05), (0.0, 0.05)],
              (s * 0.47, 1.60, -0.16), (s, 0, 0), white, 48)
        for k in range(44):
            t = math.tau * k / 44
            q = Vector((s * 0.47, 1.60 + math.cos(t) * 0.307, -0.16 + math.sin(t) * 0.307))
            box(q - Vector((0.02, 0.012, 0.009)), q + Vector((0.02, 0.012, 0.009)), p["frame"], 0, 1,
                Matrix.Rotation(t, 3, "X"))
        lathe([(0.15, -0.16), (0.17, -0.155), (0.17, -0.14), (0.10, -0.13), (0.10, 0.0), (0.17, 0.01), (0.17, 0.025), (0.15, 0.03)],
              (s * 0.44, 1.42, -0.52), (s, 0, 0), white, 32)
        lathe([(0.10, -0.13), (0.125, -0.12), (0.125, -0.01), (0.10, 0.0)], (s * 0.44, 1.42, -0.52), (s, 0, 0), rope, 28)

    # Twin booms, their outer sections and head sheaves.
    for s in (1, -1):
        base, tip = Vector((s * 0.60, 1.30, -0.72)), Vector((s * 0.21, 2.66, -2.80))
        way = (tip - base).normalized()
        beam(base, base.lerp(tip, 0.93), 0.16, 0.225, white, (0.135, 0.185), 0.012)
        rod(base.lerp(tip, 0.90), tip + way * 0.02, 0.066, white, 24)
        box((s * 0.60 - 0.10, 1.125, -0.84), (s * 0.60 + 0.10, 1.30, -0.62), white, 0.012)
        rod((s * 0.60 - 0.13, 1.26, -0.72), (s * 0.60 + 0.13, 1.26, -0.72), 0.032, p["steel"], 16)
        across = way.cross(Vector((0, 1, 0))).normalized()
        high = across.cross(way)
        if across.x * s < 0:
            across = -across
        for d in (-0.05, 0.05):
            c = tip + across * d
            pts = [(-0.16, -0.05), (0.02, -0.15), (0.13, -0.10), (0.17, 0.03), (0.10, 0.14), (-0.02, 0.13), (-0.16, 0.06)]
            prism(pts, lambda u, v, w, c=c, a=across, f=way, h=high: c + f * u + h * v + a * w, (-0.009, 0.009), white, 0.004)
        sheave(tip + way * 0.055 + high * 0.02, across, 0.10, blue, p["steel"], 0.05)
        # Topping-lift blocks along the boom.
        mid = base.lerp(tip, 0.80)
        for k, off in enumerate((0.0, 0.19)):
            c = mid + way * off + high * (0.23 + 0.02 * k)
            sheave(c, across, 0.07, blue, p["steel"], 0.04)
            for d in (-0.033, 0.033):
                beam(c + across * d, tip + across * d + high * 0.09 - way * 0.05, 0.012, 0.055, white, None, 0.003,
                     up=tuple(high))
        for off, y, x in ((0.0, 2.66, 0.62), (0.03, 2.69, 0.66), (0.19, 2.80, 0.51), (0.22, 2.84, 0.49)):
            c = mid + way * off + high * (0.23 if off < 0.1 else 0.25)
            for d in (-0.012, 0.014):
                rod((s * x + d, y, -0.98 if y < 2.75 else -1.05), c + high * (0.06 if d < 0 else -0.055), 0.0075, rope, 6)
        rod((s * 0.50, 2.87, -0.72), tip + way * 0.05 + high * 0.115, 0.0085, rope, 6)
        # Boom lettering reads along its outer face.
        q = base.lerp(tip, 0.475)

        def on_boom(u, v, d, q=q, along=way * s, high=high, across=across):
            return q + along * u + high * v + across * (0.0767 + d)
        art = lettering("Heavy Duty Recovery", 0.185, on_boom, p["ink"], FONT, fit=1.3)
        slide(art, way * -0.24)
        art = lettering("- 25 TONS", 0.12, on_boom, p["ink"], shear=0.2, bold=0.002, spacing=1.05, fit=0.55)
        slide(art, way * 0.76)
        # Load line, chain and hook to the tow bar.
        fall = tip + way * 0.055 + high * 0.02 + Vector((0, -0.02, -0.105))
        eye = Vector((s * 0.36, 2.14, -3.06))
        rod(fall, eye, 0.009, rope, 8)
        lathe([(0.012, 0.0), (0.022, 0.02), (0.022, 0.07), (0.012, 0.09)], eye + Vector((0, -0.05, 0)), (fall - eye), white, 14)
        chain(eye + Vector((0, -0.03, 0)), eye + Vector((0, -0.12, 0)), white, 0.075, 0.011)
        hook(eye + Vector((0, -0.12, 0)), white, 0.11, s)
        # Tow bar A-frame.
        beam((s * 0.44, 1.33, -3.05), (s * 0.13, 1.70, -3.14), 0.085, 0.085, white, None, 0.01, up=(0, 0, 1))
        box((s * 0.44 - 0.10, 1.28, -3.10), (s * 0.44 + 0.10, 1.38, -3.03), white, 0.01)
        rod((s * 0.44 - 0.12, 1.33, -3.075), (s * 0.44 + 0.12, 1.33, -3.075), 0.02, p["steel"])
        lathe([(0.052, 0.0), (0.06, 0.02), (0.06, 0.04), (0.04, 0.05), (0.0, 0.05)], (s * 0.60, 1.80, -3.18), (s, 0, 0), white, 20)
        tube(curve([(s * 0.63, 1.80, -3.18), (s * 0.70, 1.78, -3.18), (s * 0.71, 1.71, -3.18), (s * 0.66, 1.68, -3.18),
                    (s * 0.62, 1.71, -3.18)], 5), 0.02, white, 10)
        ball((s * 0.13, 1.70, -3.14), 0.062, white)
    rod((-0.62, 1.80, -3.18), (0.62, 1.80, -3.18), 0.045, white, 24)
    box((-0.17, 1.66, -3.20), (0.17, 1.80, -3.12), white, 0.014)
    box((-0.58, 1.66, -3.285), (0.58, 1.95, -3.235), white, 0.01)
    chevrons(-0.575, 1.665, 0.575, 1.945, 0.105, 0.45, lambda u, v, d: (-u, v, -3.285 - d), p["ink"], 0.10)
    beam((-0.17, 2.64, -2.78), (0.17, 2.64, -2.78), 0.10, 0.09, white, None, 0.012)
    rod((0, 2.60, -2.78), (0, 2.50, -2.78), 0.03, white)
    rod((0, 2.50, -2.78), (0, 2.12, -2.78), 0.005, rope, 6)
    lathe([(0.0, 0.0), (0.03, 0.0), (0.024, 0.018), (0.008, 0.03)], (0, 2.10, -2.78), (0, 1, 0), rope, 16)

    # Deck winch: a big drum of rope between capstans.
    c = Vector((0, 1.44, -1.86))
    lathe([(0.0, -0.25), (0.20, -0.25), (0.21, -0.24), (0.21, -0.225), (0.12, -0.215)], c, (1, 0, 0), white, 40)
    lathe([(0.12, 0.215), (0.21, 0.225), (0.21, 0.24), (0.20, 0.25), (0.0, 0.25)], c, (1, 0, 0), white, 40)
    coil = [(0.0, -0.215)]
    for k in range(17):
        x = -0.205 + 0.0256 * k
        coil += [(0.150, x - 0.0125), (0.163, x - 0.006), (0.163, x + 0.006), (0.150, x + 0.0125)]
    lathe(coil + [(0.0, 0.215)], c, (1, 0, 0), rope, 24, 60)
    for s in (1, -1):
        box((s * 0.28, 1.12, -2.02), (s * 0.46, 1.62, -1.70), white, 0.035, 3)
        rod((s * 0.44, 1.44, -1.86), (s * 0.60, 1.44, -1.86), 0.045, white, 20)
        lathe([(0.0, 0.0), (0.125, 0.0), (0.13, 0.015), (0.10, 0.04), (0.078, 0.075), (0.08, 0.11), (0.115, 0.15), (0.12, 0.165),
               (0.07, 0.17), (0.0, 0.165)], (s * 0.55, 1.44, -1.86), (s, 0, 0), white, 36)
        box((s * 0.52, 1.11, -1.98), (s * 0.30, 1.16, -1.74), white, 0.01)
    beam((0.78, 1.13, -2.12), (0.78, 1.72, -2.34), 0.012, 0.05, blue, None, 0.003)
    chain((-0.5, 1.15, -2.3), (0.1, 1.15, -2.45), p["steel"], 0.07, 0.010)
    chain((0.1, 1.15, -2.45), (0.4, 1.15, -2.25), p["steel"], 0.07, 0.010)

    # Air cleaner and its hose on the right, exhaust stack behind the cab.
    c = (-0.885, 1.36, 1.38)
    lathe([(0.0, 0.0), (0.15, 0.0), (0.165, 0.02), (0.165, 0.04), (0.158, 0.05), (0.158, 0.30), (0.164, 0.31), (0.164, 0.33),
           (0.158, 0.34), (0.158, 0.545), (0.165, 0.555), (0.165, 0.575), (0.14, 0.60), (0.085, 0.61), (0.085, 0.655),
           (0.175, 0.66), (0.178, 0.675), (0.178, 0.72), (0.17, 0.735), (0.06, 0.755), (0.0, 0.757)], c, (0, 1, 0), blue, 48)
    lathe([(0.088, 0.605), (0.092, 0.61), (0.092, 0.625), (0.088, 0.63)], c, (0, 1, 0), p["steel"], 36)
    for t in (0.6, 2.7, 4.8):
        q = Vector((c[0] + math.cos(t) * 0.166, c[1] + 0.565, c[2] + math.sin(t) * 0.166))
        box(q - Vector((0.012, 0.04, 0.012)), q + Vector((0.012, 0.03, 0.012)), p["steel"], 0.003)
    box((-0.76, 1.36, 1.27), (-0.60, 1.44, 1.35), blue, 0.01)
    box((-1.046, 1.74, 1.33), (-1.041, 1.84, 1.43), p["steel"], 0.001)
    hose = curve([(-0.84, 1.81, 1.50), (-0.80, 1.82, 1.60), (-0.74, 1.79, 1.71), (-0.68, 1.67, 1.77), (-0.62, 1.55, 1.74),
                  (-0.50, 1.50, 1.68)], 9)
    tube(hose, [0.063 + (0.005 if k % 3 == 0 else 0) for k in range(len(hose))], p["seal"], 20)
    for i in (5, 33):
        a = (hose[i + 1] - hose[i]).normalized()
        lathe([(0.067, -0.012), (0.072, -0.010), (0.072, 0.010), (0.067, 0.012)], hose[i], a, p["steel"], 28)
    s = Vector((-0.965, 0, 0.06))
    lathe([(0.0, 0.98), (0.105, 0.98), (0.108, 0.99), (0.108, 1.925), (0.105, 1.935), (0.075, 1.94)], s, (0, 1, 0), p["steel"], 40)
    dots(p, s, 0.1085, 1.03, 1.88)
    pipe = [s + Vector((0, y, 0)) for y in (1.90, 2.2, 2.52)] + curve(
        [s + Vector((0, 2.56, 0)), s + Vector((0, 2.68, -0.02)), s + Vector((0, 2.78, -0.09)), s + Vector((0, 2.82, -0.17))], 6)
    tube(pipe, 0.056, p["chrome"], 28, caps=False)
    tube(pipe[1:], 0.050, p["frame"], 24, caps=True)
    tube(curve([s + Vector((0, 1.0, 0)), s + Vector((0, 0.80, 0)), s + Vector((0.05, 0.70, 0.0)), s + Vector((0.3, 0.68, 0.05))], 6),
         0.05, p["steel"], 20)
    box((-0.96, 1.45, 0.05), (-0.78, 1.50, 0.12), p["frame"], 0.006)
    box((-0.96, 1.84, 0.05), (-0.70, 1.88, 0.14), p["frame"], 0.006)


def slide(obj, by):
    for v in obj.data.vertices:
        v.co += by


def dots(p, c, r, y0, y1):
    """The punched holes of the heat shield."""
    verts, faces = [], []
    row = 0
    y = y0
    while y < y1:
        for k in range(26):
            t = math.tau * (k + 0.5 * (row % 2)) / 26
            i = len(verts)
            for a in range(6):
                u = math.tau * a / 6
                w = t + math.cos(u) * 0.0085 / r
                verts.append((c.x + math.cos(w) * (r + 0.0006), y + math.sin(u) * 0.0085, c.z + math.sin(w) * (r + 0.0006)))
            faces.append(tuple(range(i + 5, i - 1, -1)))
        y += 0.0235
        row += 1
    kit.add("holes", verts, faces, p["ink"], 60)
    obj = kit.bpy.context.scene.objects[-1]
    for poly in obj.data.polygons:
        out = Vector((poly.center.x - c.x, 0, poly.center.z - c.z))
        if poly.normal.dot(out) < 0:
            poly.flip()


VIEWS = {
    "truck": [((7.6, 1.55, -0.2), (0, 1.35, -0.15)), ((-4.8, 1.7, 6.6), (-0.1, 1.2, 0.3)), ((4.9, 2.2, -6.6), (0, 1.3, -0.4)),
              ((0, 1.45, 8.2), (0, 1.35, 0))],
}


def main():
    global FONT
    what, FONT = sys.argv[1], Path(sys.argv[2]).resolve()
    kit.reset()
    {"truck": truck}[what]()
    if "--preview" in sys.argv:
        views = VIEWS[what]
        kit.preview(Path(sys.argv[sys.argv.index("--preview") + 1]).resolve(), [v[0] for v in views], [v[1] for v in views])
    else:
        name = {"truck": "embassy-recovery-truck"}[what]
        kit.export(Path("assets") / f"{name}.glb", name, ("tyre",))


if __name__ == "__main__":
    main()
