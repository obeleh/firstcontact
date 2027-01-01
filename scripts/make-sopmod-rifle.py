#!/usr/bin/env python3
"""Makes the suppressed M4A1 with its SOPMOD kit.

    pip install bpy numpy pillow
    python3 scripts/make-sopmod-rifle.py [--preview DIR --view NAME]

Writes assets/kit/rifle-sopmod.glb and magazine-sopmod.glb. The bore runs along -z at height B, in the game's first-person rifle frame.
"""

import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import weapon_kit as wk  # noqa: E402
from weapon_kit import MATS, block, knurled, pipe, screw, slab, tag, turned, wire  # noqa: E402
import vehicle_kit as kit  # noqa: E402
import bpy  # noqa: E402
import numpy as np  # noqa: E402
from mathutils import Matrix, Vector  # noqa: E402

B = -0.075
MAG = (0, -0.121, -0.404)  # where the game seats the magazine
RAILS = -0.6340  # where the rails end
KIT = Path(__file__).parent.parent / "assets" / "kit"
wk.DUST[0] = 0.05
wk.FINISH.update({
    "anodised": (0x26282A, 0.25, 0.56, 0.9, 0x8E9193, 0.9, 1700, 0.06),
    "rail": (0x222426, 0.25, 0.60, 1.0, 0x989B9D, 0.9, 1700, 0.06),
    "steel": (0x2C2E30, 0.75, 0.45, 0.9, 0xA9ACAD, 1.0, 1800, 0.03),
    "can": (0x34332F, 0.45, 0.60, 0.8, 0x8F8E88, 1.0, 1300, 0.08),
    "polymer": (0x1D1E1E, 0.0, 0.74, 0.3, 0x434545, 0.0, 2600, 0.22),
    "rubber": (0x131414, 0.0, 0.90, 0.2, 0x303130, 0.0, 1300, 0.10),
    "magazine": (0x4A4D4B, 0.35, 0.55, 0.8, 0x9DA09F, 0.9, 1500, 0.05),
    "tan": (0x8A7650, 0.0, 0.70, 0.4, 0xA8987A, 0.0, 1800, 0.12),
    "black": (0x070707, 0.0, 0.95, 0.0, 0x070707, 0.0, 900, 0.0),
    "white": (0x77776F, 0.0, 0.7, 0.2, 0x777777, 0.0, 900, 0.0),
})
wk.COAT.update({"anodised": "Baked receiver", "rail": "Baked metal", "can": "Baked metal", "polymer": "Baked polymer",
                "magazine": "Baked magazine"})


def side(points, half, mat, bevel=0.001, x=0.0, detail=1.0):
    """A plate from a (z, height over the bore) outline, `half` wide each way."""
    return slab([(z, B + y) for z, y in points], kit.side(x), (-half, half), mat, bevel, detail)


def along(points, z0, z1, mat, bevel=0.001, turn=0.0, detail=1.0):
    """An (x, height over the bore) section pushed along the bore."""
    c, s = math.cos(math.radians(turn)), math.sin(math.radians(turn))
    place = lambda u, v, d: (u * c + v * s, B + v * c - u * s, d)  # noqa: E731
    return slab(points, place, (z0, z1), mat, bevel, detail)


def tube(profile, mat, y=0.0, x=0.0, **kw):
    """Turned about a line along the bore; the profile is (z, radius)."""
    return turned(profile, mat, at=(x, B + y), **kw)


def rail(z0, z1, base, turn=0.0, mat="rail", detail=1.2):
    """A Picatinny rail whose foot lies `base` from the bore."""
    foot = [(-0.0078, base), (0.0078, base), (0.0078, base + 0.0022), (0.0102, base + 0.0046),
            (0.0102, base + 0.0060), (-0.0102, base + 0.0060), (-0.0102, base + 0.0046), (-0.0078, base + 0.0022)]
    tooth = [(-0.0102, base + 0.0044), (0.0102, base + 0.0044), (0.0106, base + 0.0050), (0.0106, base + 0.0062),
             (0.0078, base + 0.0092), (-0.0078, base + 0.0092), (-0.0106, base + 0.0062), (-0.0106, base + 0.0050)]
    out = [along(foot, z0, z1, mat, 0.0003, turn, detail)]
    n = int((z1 - z0 - 0.0048) / 0.010) + 1
    first = (z0 + z1) / 2 - (n - 1) * 0.005
    for i in range(n):
        z = first + i * 0.010
        out.append(along(tooth, z - 0.0024, z + 0.0024, mat, 0.0004, turn, detail))
    return out


def pill(y, z, length, height, x, turn=0.0, mat="black"):
    """A dark slot lying on a surface."""
    pts = kit.rounded(z - length / 2, y - height / 2, z + length / 2, y + height / 2, height * 0.499, 5)
    c, s = math.cos(math.radians(turn)), math.sin(math.radians(turn))
    return slab(pts, lambda u, v, d: ((x + d) * c + v * s, B + v * c - (x + d) * s, u), (-0.0004, 0.0003), mat, 0)


# ---------------------------------------------------------------- receivers


def upper():
    section = [(-0.0125, -0.0130), (0.0125, -0.0130), (0.0148, -0.0085), (0.0152, 0.0), (0.0140, 0.0080),
               (0.0112, 0.0145), (0.0082, 0.0205), (-0.0082, 0.0205), (-0.0112, 0.0145), (-0.0140, 0.0080),
               (-0.0152, 0.0), (-0.0148, -0.0085)]
    out = [along(section, -0.466, -0.268, "anodised", 0.0012)]
    out += rail(-0.466, -0.270, 0.0202)
    # Ejection port, its closed cover with the hinge below.
    out.append(side(kit.rounded(-0.4270, -0.0100, -0.3620, 0.0105, 0.0022, 3), 0.0012, "anodised", 0.0005, 0.0154))
    out.append(side(kit.rounded(-0.4240, -0.0080, -0.3650, 0.0085, 0.0025, 3), 0.0010, "steel", 0.0006, 0.0166, 1.3))
    for z in (-0.4110, -0.3780):
        out.append(side(kit.rounded(z - 0.009, -0.0050, z + 0.009, 0.0055, 0.002, 3), 0.0008, "steel", 0.0005, 0.0174, 1.3))
    out.append(wire([(0.0168, B - 0.0112, -0.4290), (0.0168, B - 0.0112, -0.3600)], 0.0016, "steel", 8))
    # Brass deflector and forward assist.
    wedge = kit.add("wedge", [(0.0125, B - 0.0040, -0.3580), (0.0125, B + 0.0125, -0.3580), (0.0232, B + 0.0085, -0.3510),
                              (0.0232, B - 0.0015, -0.3510), (0.0125, B - 0.0050, -0.3370), (0.0125, B + 0.0115, -0.3370)],
                    [(0, 1, 2, 3), (3, 2, 5, 4), (0, 3, 4), (1, 5, 2), (0, 4, 5, 1)], MATS["anodised"])
    out.append(tag(wedge))
    a = Vector((0.0115, B + 0.0025, -0.3270))
    d = Vector((0.50, 0.10, 0.86)).normalized()
    out.append(tag(kit.rod(a, a + d * 0.021, 0.0072, MATS["anodised"], 24)))
    out.append(tag(kit.rod(a + d * 0.020, a + d * 0.026, 0.0052, MATS["steel"], 20), 1.3))
    out.append(tag(kit.rod(a + d * 0.0255, a + d * 0.0290, 0.0066, MATS["steel"], 24), 1.3))
    # Charging handle.
    out.append(block((0, B + 0.0155, -0.2620), (0.0130, 0.0070, 0.0140), "anodised", 0.0010))
    out.append(slab([(-0.0205, -0.2680), (0.0205, -0.2680), (0.0195, -0.2590), (0.0100, -0.2555), (-0.0100, -0.2555), (-0.0195, -0.2590)],
                    kit.level(B + 0.0120), (0, 0.0072), "anodised", 0.0011, 1.2))
    out.append(block((-0.0178, B + 0.0158, -0.2685), (0.0090, 0.0050, 0.0120), "steel", 0.0009, detail=1.2))
    for i in range(5):
        out.append(block((-0.0226, B + 0.0158, -0.2720 + i * 0.0022), (0.0012, 0.0050, 0.0011), "steel", 0.0002, detail=1.2))
    return out


def lower():
    body = [(-0.4640, -0.0135), (-0.4640, -0.0215), (-0.4590, -0.0260), (-0.4420, -0.0290), (-0.3660, -0.0290),
            (-0.3640, -0.0330), (-0.3130, -0.0330), (-0.2960, -0.0320), (-0.2680, -0.0300), (-0.2610, -0.0240),
            (-0.2590, -0.0120), (-0.2590, 0.0060), (-0.2660, 0.0060), (-0.2700, -0.0135)]
    out = [side(body, 0.0113, "anodised", 0.0014)]
    well = [(-0.4430, -0.0190), (-0.4405, -0.0660), (-0.4360, -0.0690), (-0.3720, -0.0610), (-0.3685, -0.0570), (-0.3670, -0.0190)]
    out.append(side(well, 0.0142, "anodised", 0.0024))
    flare = [(-0.4430, -0.0600), (-0.4425, -0.0665), (-0.4380, -0.0702), (-0.3705, -0.0622), (-0.3668, -0.0575), (-0.3672, -0.0530)]
    out.append(side(flare, 0.0152, "anodised", 0.0016))
    # Lightly recessed panels on the well.
    for x in (-0.0143, 0.0143):
        out.append(side([(-0.4350, -0.0255), (-0.4335, -0.0560), (-0.3770, -0.0495), (-0.3750, -0.0255)], 0.0007, "anodised", 0.0006, x))
    # Trigger guard and trigger.
    out.append(wire([(0, B - 0.0610, -0.3690), (0, B - 0.0640, -0.3640), (0, B - 0.0650, -0.3440), (0, B - 0.0600, -0.3200), (0, B - 0.0540, -0.3100)], 0.0034, "anodised", 8))
    out.append(wire([(0, B - 0.0300, -0.3380), (0, B - 0.0400, -0.3405), (0, B - 0.0480, -0.3375), (0, B - 0.0540, -0.3405)], 0.0030, "steel", 8, detail=1.2))
    # Right: magazine release in its fence, pins. Left: bolt catch, selector.
    out.append(side(kit.rounded(-0.3700, -0.0285, -0.3480, -0.0165, 0.004, 4), 0.0018, "anodised", 0.0010, 0.0118))
    out.append(turned([(0.0120, 0.0046), (0.0158, 0.0046), (0.0164, 0.0040)], "steel", (B - 0.0225, -0.3590), "x", 24, detail=1.4))
    for s in (-1, 1):
        for y, z in ((-0.0195, -0.4565), (-0.0195, -0.2745)):
            out.append(screw((s * 0.0113, B + y, z), ("+" if s > 0 else "-") + "x", 0.0042))
        for y, z in ((-0.0230, -0.3370), (-0.0200, -0.3160)):
            out.append(screw((s * 0.0113, B + y, z), ("+" if s > 0 else "-") + "x", 0.0026, lift=0.0008))
        # Selector: drum and lever, with its marks.
        out.append(turned([(s * 0.0110, 0.0060), (s * 0.0142, 0.0060), (s * 0.0148, 0.0052)], "steel", (B - 0.0215, -0.2960), "x", 24, detail=1.4))
    out.append(side([(-0.2985, -0.0245), (-0.2975, -0.0180), (-0.2800, -0.0190), (-0.2780, -0.0212), (-0.2800, -0.0236)], 0.0014, "steel", 0.0007, -0.0152, 1.4))
    out.append(side([(-0.3700, -0.0160), (-0.3560, -0.0160), (-0.3560, -0.0245), (-0.3625, -0.0265), (-0.3625, -0.0365), (-0.3700, -0.0365)], 0.0014, "steel", 0.0007, -0.0135, 1.4))
    for z in (-0.3160,):
        out.append(block((-0.0116, B - 0.0215, z + 0.005), (0.0006, 0.0010, 0.0034), "white", 0))
    # The grip, raked back, with a finger ridge and grooves.
    rings, n, steps = [], 32, 34
    for i in range(steps + 1):
        t = i / steps
        y = B - 0.0285 - 0.0870 * t
        z = -0.2935 + 0.0265 * t
        deep = 0.0215 - 0.0035 * math.sin(math.pi * min(t * 1.4, 1)) + 0.0015 * t
        wide = 0.0128 + 0.0014 * math.sin(math.pi * t)
        ring = []
        for k in range(n):
            a = math.tau * k / n
            c, s = math.cos(a), math.sin(a)
            u = math.copysign(abs(c) ** 0.75, c) * wide
            v = math.copysign(abs(s) ** 0.85, s) * deep
            if v < 0:  # the front strap
                v -= 0.0045 * math.exp(-((t - 0.40) / 0.045) ** 2) * abs(s)
            if 0.12 < t < 0.93 and v > 0 and i % 2:
                v -= 0.0007
            ring.append((u, y + v * 0.28, z + v))
        rings.append(ring)
    out.append(tag(kit.loft(rings, MATS["polymer"], caps=True, smooth=50), 1.2))
    return out


def stock():
    out = [tube([(-0.2660, 0.0190), (-0.2600, 0.0195), (-0.2560, 0.0190)], "anodised")]
    out.append(knurled((0, B), "z", -0.2560, -0.2500, 0.0182, "steel", 12))
    out.append(tube([(-0.2520, 0.0147), (-0.0980, 0.0147), (-0.0970, 0.0135)], "anodised"))
    body = [(-0.2260, 0.0175), (-0.0560, 0.0195), (-0.0510, 0.0160), (-0.0490, -0.1000), (-0.0530, -0.1060), (-0.0680, -0.1060),
            (-0.0800, -0.0960), (-0.1130, -0.0560), (-0.1500, -0.0320), (-0.2000, -0.0265), (-0.2260, -0.0220)]
    out.append(side(body, 0.0118, "polymer", 0.0035))
    # The battery tubes either side, with their round caps.
    for s in (-1, 1):
        pts = [(s * 0.0080, 0.0185), (s * 0.0220, 0.0135), (s * 0.0305, 0.0010), (s * 0.0270, -0.0110), (s * 0.0100, -0.0200)]
        out.append(along(pts, -0.2160, -0.0560, "polymer", 0.0035))
        out.append(tube([(-0.2215, 0.0080), (-0.2205, 0.0092), (-0.2120, 0.0095)], "rubber", 0.0005, s * 0.0195))
        for z in (-0.185, -0.150, -0.115):
            out.append(pill(0.0010, z, 0.020, 0.0030, 0.0302, 180 if s < 0 else 0, "rubber"))
        out.append(pill(-0.0700, -0.0660, 0.0080, 0.0260, s * 0.0120))
    pad = [(-0.0535, 0.0190), (-0.0440, 0.0175), (-0.0425, -0.0980), (-0.0460, -0.1075), (-0.0540, -0.1080)]
    out.append(side(pad, 0.0140, "rubber", 0.0030))
    for i in range(12):
        out.append(block((0, B + 0.0080 - i * 0.0085, -0.0424), (0.0240, 0.0032, 0.0024), "rubber", 0.0006))
    out.append(side([(-0.2160, -0.0240), (-0.1720, -0.0275), (-0.1700, -0.0330), (-0.1780, -0.0350), (-0.2120, -0.0310)], 0.0060, "polymer", 0.0014))
    return out


# ---------------------------------------------------------------- front end


def front():
    out = [tube([(-0.4660, 0.0170), (-0.4675, 0.0215), (-0.4740, 0.0238), (-0.4800, 0.0225), (-0.4860, 0.0205)], "steel")]
    # The rail system: a square tube with four rails and cooling slots.
    core = [(-0.0110, -0.0205), (0.0110, -0.0205), (0.0205, -0.0110), (0.0205, 0.0110), (0.0110, 0.0205), (-0.0110, 0.0205), (-0.0205, 0.0110), (-0.0205, -0.0110)]
    out.append(along(core, RAILS, -0.4860, "rail", 0.0010))
    for turn in (0, 90, 180, 270):
        out += rail(RAILS + 0.002, -0.4880, 0.0202, turn)
        for i in range(6):
            out.append(pill(0, -0.6150 + i * 0.0215, 0.0130, 0.0062, 0.02232, turn + 45))
    out.append(tube([(RAILS - 0.004, 0.0140), (RAILS - 0.004, 0.0195), (RAILS, 0.0205)], "steel"))
    # Ribbed covers on the sides and below.
    for turn, z0, z1 in ((90, -0.6200, -0.5000), (180, -0.6280, -0.5760)):
        cover = [(-0.0128, 0.0262), (-0.0128, 0.0290), (-0.0095, 0.0322), (0.0095, 0.0322), (0.0128, 0.0290), (0.0128, 0.0262)]
        out.append(along(cover, z0, z1, "polymer", 0.0009, turn, 1.1))
        for i in range(int((z1 - z0) / 0.0062) - 1):
            z = z0 + 0.0062 * (i + 1)
            out.append(along([(-0.0100, 0.0316), (-0.0100, 0.0331), (0.0100, 0.0331), (0.0100, 0.0316)], z - 0.0017, z + 0.0017, "polymer", 0.0005, turn, 1.1))
    # Barrel with its launcher cut, gas tube, front sight base.
    out.append(tube([(-0.6300, 0.0092), (-0.7340, 0.0092), (-0.7350, 0.0076), (-0.7560, 0.0076), (-0.7570, 0.0092), (-0.8000, 0.0092)], "steel"))
    out.append(tube([(-0.6300, 0.0024), (-0.6500, 0.0024)], "steel", 0.0165, sides=12))
    # The bands of the front sight's base, whose uprights are the M16A4's.
    for z in (-0.6480, -0.6710):
        out.append(tube([(z - 0.0055, 0.0125), (z - 0.0050, 0.0132), (z + 0.0050, 0.0132), (z + 0.0055, 0.0125)], "steel"))
        out.append(block((0, B - 0.0135, z), (0.0095, 0.0060, 0.0110), "steel", 0.0008))
    out.append(block((0, B + 0.0120, -0.6595), (0.0370, 0.0060, 0.0360), "steel", 0.0012))
    out.append(side([(-0.7050, -0.0085), (-0.6850, -0.0085), (-0.6850, -0.0215), (-0.6930, -0.0225), (-0.6990, -0.0180), (-0.7050, -0.0185)], 0.0042, "steel", 0.0007))
    return out


def suppressor():
    out = [pipe([(-0.7700, 0.0125), (-0.7705, 0.0165), (-0.7730, 0.0180), (-0.7770, 0.0185), (-0.7780, 0.0190), (-0.9290, 0.0190),
                 (-0.9330, 0.0184), (-0.9345, 0.0172)], [(-0.7700, 0.0092), (-0.9300, 0.0070), (-0.9345, 0.0050)], "can", at=(0, B), sides=64)]
    # The latch collar and its lever, weld lines, spanner cuts at the front.
    out.append(knurled((0, B), "z", -0.7900, -0.7795, 0.0203, "steel", 28))
    out.append(block((0.0010, B + 0.0207, -0.7855), (0.0110, 0.0046, 0.0190), "steel", 0.0010, detail=1.2))
    out.append(screw((0.0010, B + 0.0228, -0.7900), "+y", 0.0022))
    for z in (-0.8030, -0.9170):
        out.append(tube([(z - 0.0016, 0.0189), (z - 0.0008, 0.0194), (z + 0.0008, 0.0194), (z + 0.0016, 0.0189)], "can", sides=64))
    for k in range(6):
        t = math.tau * k / 6
        out.append(tag(kit.rod((math.cos(t) * 0.0125, B + math.sin(t) * 0.0125, -0.9330), (math.cos(t) * 0.0125, B + math.sin(t) * 0.0125, -0.9347), 0.0021, MATS["black"], 12)))
    return out


def foregrip():
    z, top = -0.5480, B - 0.0262
    out = [block((0, top - 0.0055, z), (0.0290, 0.0120, 0.0420), "polymer", 0.0022)]
    prof = [(top - 0.0100, 0.0150), (top - 0.0160, 0.0142)]
    for i in range(9):
        y = top - 0.0210 - i * 0.0078
        prof += [(y, 0.0148), (y - 0.0050, 0.0148), (y - 0.0056, 0.0138), (y - 0.0072, 0.0138)]
    prof += [(top - 0.0930, 0.0156), (top - 0.0990, 0.0156), (top - 0.1010, 0.0140)]
    out.append(turned(prof, "polymer", (0, z), "y", 40, smooth=30, detail=1.2))
    out.append(knurled((B - 0.0260, z + 0.0120), "x", 0.0140, 0.0200, 0.0060, "steel", 14))
    return out


def laser():
    """The infrared aiming laser on the left rail."""
    x, z, y = -0.0445, -0.5650, 0.0020
    out = [block((x, B + y, z), (0.0270, 0.0600, 0.1180), "polymer", 0.0045)]
    out.append(block((x - 0.0140, B + y + 0.0030, z + 0.0060), (0.0030, 0.0440, 0.0800), "polymer", 0.0012))
    out.append(block((-0.0310, B + y - 0.0010, z), (0.0060, 0.0340, 0.0500), "anodised", 0.0012))
    for dy, r in ((0.0170, 0.0095), (-0.0060, 0.0082), (-0.0225, 0.0062)):
        out.append(tube([(z - 0.0660, r * 0.78), (z - 0.0668, r), (z - 0.0580, r)], "anodised", y + dy, x, sides=28))
        out.append(tube([(z - 0.0671, 0.0001), (z - 0.0671, r * 0.72)], "black", y + dy, x, sides=24))
    out.append(knurled((x, B + y + 0.0170), "z", z + 0.0580, z + 0.0670, 0.0098, "polymer", 16))
    out.append(turned([(x - 0.0150, 0.0075), (x - 0.0190, 0.0075), (x - 0.0196, 0.0066)], "polymer", (B + y - 0.0060, z + 0.0330), "x", 24, detail=1.3))
    out.append(block((x - 0.0190, B + y - 0.0060, z + 0.0330), (0.0036, 0.0030, 0.0130), "polymer", 0.0006, detail=1.3))
    out.append(turned([(x - 0.0150, 0.0050), (x - 0.0172, 0.0050)], "rubber", (B + y + 0.0170, z + 0.0360), "x", 20))
    out.append(block((x - 0.0157, B + y + 0.0080, z - 0.0100), (0.0006, 0.0150, 0.0340), "white", 0, detail=1.2))
    # Two adjusters above, and the switch cable along the rail.
    for dz in (-0.0350, -0.0150):
        out.append(turned([(B + y + 0.0290, 0.0050), (B + y + 0.0330, 0.0050), (B + y + 0.0338, 0.0042)], "anodised", (x, z + dz), "y", 18))
    out.append(wire([(x, B + y + 0.0050, z + 0.0600), (x + 0.004, B + y + 0.0120, z + 0.0730), (-0.0330, B + 0.0130, z + 0.0820), (-0.0310, B + 0.0040, z + 0.0760)], 0.0020, "rubber", 8))
    out.append(block((-0.0312, B - 0.0005, -0.5120), (0.0044, 0.0170, 0.0300), "rubber", 0.0014))
    return out


def magazine():
    """Curved thirty-round box, in the seat's place."""
    rows, out = [], []
    n = 22
    for i in range(n + 1):
        t = i / n
        y = 0.0200 - 0.1830 * t
        bend = 0.0 if t < 0.32 else -0.0330 * ((t - 0.32) / 0.68) ** 1.7
        rows.append((B - 0.0460 + y, -0.4060 + bend, 0.30 * max(0, t - 0.32)))
    rings = []
    for y, z, lean in rows:
        ring = [(u, y - v * lean, z + v) for u, v in kit.rounded(-0.0112, -0.0300, 0.0112, 0.0300, 0.0030, 4)]
        rings.append(ring)
    out.append(tag(kit.loft(rings, MATS["magazine"], caps=True)))
    for s in (-1, 1):
        for v0 in (-0.0150, 0.0, 0.0150):
            pts = [(s * 0.0112, y - v0 * lean, z + v0) for y, z, lean in rows[8:-1]]
            out.append(wire(pts, 0.0021, "magazine", 6, 2))
    y, z, lean = rows[-1]
    out.append(block((0, y - 0.0020, z), (0.0262, 0.0062, 0.0660), "magazine", 0.0012, Matrix.Rotation(lean, 3, "X")))
    return out


# ---------------------------------------------------------------- sights


def sights():
    """The M16A4's own carry handle, rear aperture and front post.

    They are taken from its model where they stand, so both rifles show the
    same picture when aimed. Pieces are kept whole: those above the receiver
    and those of the front sight.
    """
    doc, data = wk.read_glb(KIT / "rifle-charcoal.glb")
    looks = {"Sight index": "white", "Oxidized recess": "black", "Brushed fasteners": "steel", "Machined lip": "steel",
             "Front sight index": "steel", "Satin charcoal bridge": "anodised"}
    out = []
    for mesh in doc["meshes"]:
        name = mesh.get("name", "Oiled fittings")
        for part in mesh["primitives"]:
            spots = wk.accessor(doc, data, part["attributes"]["POSITION"])
            faces = wk.accessor(doc, data, part["indices"]).reshape(-1, 3)
            for verts, tris in wk.pieces(spots, faces):
                low, high = verts.min(0), verts.max(0)
                rear = high[1] > -0.045 and low[2] > -0.465 and high[2] < -0.2 and low[1] > -0.062
                charging = low[2] > -0.254 and high[1] < -0.038
                front = low[2] > -0.68 and high[2] < -0.63 and high[1] > -0.012
                if front or rear and not charging:
                    out.append(tag(kit.add("sight", [tuple(v) for v in verts], [tuple(t) for t in tris], MATS[looks.get(name, "steel")], 35), 1.3))
    return out


def rifle():
    return upper() + lower() + stock() + front() + suppressor() + foregrip() + laser() + sights()


VIEWS = {
    "left": ((-1.25, 0.22, -0.66), (0, -0.115, -0.490), 46),
    "right": ((0.95, 0.24, -0.20), (0, -0.095, -0.480), 58),
    "sight": ((-0.34, 0.17, -0.05), (0, -0.040, -0.395), 60),
    "hip": ((-0.150, 0.110, -0.010), (0.00, -0.020, -0.60), 24),
}


def main():
    wk.run(__doc__, [("rifle-sopmod", rifle, 2048, (0, 0, 0)), ("magazine-sopmod", magazine, 512, MAG)], VIEWS)


main()
