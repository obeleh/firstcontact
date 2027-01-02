#!/usr/bin/env python3
"""Makes the M18 pistol in green camouflage.

    pip install bpy numpy pillow
    python3 scripts/make-m18-pistol.py [--preview DIR --view NAME]

Writes assets/kit/pistol-m18.glb and magazine-m18.glb. The sights look along
the z axis, as the rifles' do, and the pistol stands at arm's length from the
eye, so the game draws it where it lies. Sizes follow the real M18: 183 mm
long, 140 mm tall with its flush 17-round magazine.
"""

import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import weapon_kit as wk  # noqa: E402
from weapon_kit import MATS, block, pipe, screw, slab, tag, turned, wire  # noqa: E402
import vehicle_kit as kit  # noqa: E402
from mathutils import Matrix  # noqa: E402

REAR = -0.3920  # the back of the slide
BORE = -0.0205
SEAT = (0, -0.105, -0.412)  # where the game seats the magazine
wk.DUST[0] = 0.04
GREENS = (0x525C38, 0x2C3725, 0x43382A, 0x6E7048)
wk.CAMO.update({"slide": (GREENS, 30.0), "frame": (GREENS, 30.0), "grip": (GREENS, 30.0)})
wk.FINISH.update({
    "slide": (0x59603F, 0.05, 0.58, 0.9, 0x7E8183, 0.9, 1700, 0.05),
    "frame": (0x59603F, 0.0, 0.66, 0.3, 0x3B3D3A, 0.0, 2200, 0.12),
    "grip": (0x59603F, 0.0, 0.80, 0.2, 0x3B3D3A, 0.0, 1250, 0.55),
    "black": (0x1C1D1E, 0.35, 0.52, 0.9, 0x85888A, 0.9, 1800, 0.05),
    "steel": (0x55585A, 0.85, 0.36, 0.7, 0xA9ACAD, 1.0, 1800, 0.03),
    "magazine": (0x232526, 0.55, 0.42, 0.8, 0x9DA09F, 0.9, 1500, 0.04),
    "polymer": (0x1D1E1E, 0.0, 0.72, 0.3, 0x434545, 0.0, 2600, 0.20),
    "void": (0x070707, 0.0, 0.95, 0.0, 0x070707, 0.0, 900, 0.0),
    "white": (0xC9C9BD, 0.0, 0.6, 0.0, 0xC9C9BD, 0.0, 900, 0.0),
    "vial": (0x7FAE5A, 0.0, 0.35, 0.0, 0x7FAE5A, 0.0, 900, 0.0),
})
wk.COAT.update({"slide": "Baked receiver", "frame": "Baked polymer", "grip": "Baked polymer", "polymer": "Baked polymer",
                "magazine": "Baked magazine"})


def side(points, half, mat, bevel=0.001, x=0.0, detail=1.0):
    """A plate from a (distance from the rear, y) outline."""
    return slab([(REAR - d, y) for d, y in points], kit.side(x), (-half, half), mat, bevel, detail)


def along(points, d0, d1, mat, bevel=0.001, detail=1.0):
    """An (x, y) section from `d0` to `d1` metres from the rear."""
    return slab(points, lambda u, v, d: (u, v, d), (REAR - d1, REAR - d0), mat, bevel, detail)


def chunk(x, y, d, size, mat, bevel=0.0005, turn=None, detail=1.0):
    return block((x, y, REAR - d), size, mat, bevel, turn, detail)


def cut(obj, tools):
    """Takes `tools` out of `obj` and keeps its texture sharpness."""
    detail = obj.get("detail", 1.0)
    out = kit.boolean(obj, tools) or obj
    return tag(out, detail)


def slide():
    half, top, low = 0.0128, -0.0064, -0.0352
    section = [(-half, low), (half, low), (half, -0.0135), (0.0096, -0.0078), (0.0070, top),
               (-0.0070, top), (-0.0096, -0.0078), (-half, -0.0135)]
    body = along(section, 0.0, 0.1810, "slide", 0.0009, 1.3)
    tools = []
    # Slanted gripping cuts behind and in front.
    lean = Matrix.Rotation(math.radians(-14), 3, "X")
    for s in (-1, 1):
        for d in [0.0085 + 0.0036 * i for i in range(9)] + [0.1330 + 0.0036 * i for i in range(8)]:
            tools.append(chunk(s * 0.0130, -0.0236, d, (0.0018, 0.0215, 0.0017), "slide", 0, lean))
        # The nose narrows toward the muzzle.
        tools.append(chunk(s * 0.0168, -0.0290, 0.1815, (0.0100, 0.0200, 0.0260), "slide", 0, Matrix.Rotation(s * math.radians(9), 3, "Y")))
    # Ejection port, cut through the top and the right side.
    tools.append(chunk(0.0060, -0.0100, 0.0800, (0.0270, 0.0178, 0.0330), "slide", 0))
    tools.append(kit.rod((0, BORE, REAR - 0.1740), (0, BORE, REAR - 0.1830), 0.0081, MATS["slide"], 40))
    tools.append(kit.rod((0, -0.0322, REAR - 0.1740), (0, -0.0322, REAR - 0.1830), 0.0044, MATS["slide"], 28))
    body = cut(body, tools)
    out = [body]
    # Barrel: its hood in the port, its crown at the muzzle, the guide rod.
    out.append(chunk(0, -0.0144, 0.0800, (0.0158, 0.0132, 0.0322), "steel", 0.0007, detail=1.2))
    out.append(chunk(0.0062, -0.0084, 0.0640, (0.0040, 0.0012, 0.0016), "black", 0.0002))
    z = REAR - 0.1830
    out.append(pipe([(z + 0.0300, 0.0072), (z + 0.0008, 0.0072), (z, 0.0066)], [(z + 0.0280, 0.0045), (z + 0.0010, 0.0045), (z, 0.0051)],
                    "steel", at=(0, BORE), sides=48, detail=1.3))
    out.append(tag(kit.rod((0, BORE, z + 0.0285), (0, BORE, z + 0.0280), 0.0046, MATS["void"], 28)))
    out.append(turned([(REAR - 0.1740, 0.0040), (REAR - 0.1804, 0.0040), (REAR - 0.1810, 0.0034), (REAR - 0.1810, 0.0018), (REAR - 0.1790, 0.0016)],
                      "black", (0, -0.0322), sides=28, detail=1.2))
    # Extractor, its pin and the plate closing the back.
    out.append(chunk(0.0124, -0.0158, 0.0520, (0.0016, 0.0042, 0.0230), "black", 0.0004, detail=1.2))
    out.append(along([(-0.0088, -0.0330), (0.0088, -0.0330), (0.0088, -0.0150), (0.0062, -0.0110), (-0.0062, -0.0110), (-0.0088, -0.0150)], -0.0006, 0.0020, "black", 0.0005, 1.2))
    out.append(turned([(REAR + 0.0004, 0.0024), (REAR + 0.0010, 0.0022), (REAR + 0.0010, 0.0001)], "steel", (0, -0.0190), sides=20))
    # The cover over the optic cut, held by two screws.
    out.append(along([(-0.0092, -0.0080), (0.0092, -0.0080), (0.0074, -0.0056), (-0.0074, -0.0056)], 0.0220, 0.0565, "black", 0.0005, 1.3))
    for d in (0.0270, 0.0515):
        out.append(screw((0, -0.0057, REAR - d), "+y", 0.0024, "steel", 0.0003))
    return out


def sights():
    """Three-dot night sights, a hair under the line of sight."""
    top = -0.0004
    low, n, w = -0.0074, 0.0019, 0.0092
    rear = [(-w - 0.0012, low), (w + 0.0012, low), (w, -0.0010), (w - 0.0012, top), (n, top), (n, -0.0038), (-n, -0.0038), (-n, top), (-w + 0.0012, top), (-w, -0.0010)]
    out = [along(rear, 0.0090, 0.0190, "black", 0.0003, 1.6)]
    post = [(-0.0030, low), (0.0030, low), (0.0018, -0.0040), (0.0017, top), (-0.0017, top), (-0.0018, -0.0040)]
    out.append(along(post, 0.1660, 0.1760, "black", 0.0002, 1.6))
    for x, y, d in ((-0.0054, -0.0026, 0.0090), (0.0054, -0.0026, 0.0090), (0, -0.0022, 0.1660)):
        z = REAR - d
        r = 0.00125 if d > 0.1 else 0.00110
        out.append(tag(kit.rod((x, y, z - 0.0004), (x, y, z + 0.00008), r, MATS["white"], 24), 1.6))
        out.append(tag(kit.rod((x, y, z - 0.0004), (x, y, z + 0.00012), r * 0.55, MATS["vial"], 20), 1.6))
    return out


def frame():
    body = [(-0.0035, -0.0400), (0.0030, -0.0354), (0.1690, -0.0354), (0.1705, -0.0372), (0.1700, -0.0490), (0.1680, -0.0502),
            (0.1180, -0.0502), (0.1120, -0.0530), (0.0560, -0.0560), (0.0140, -0.0580), (0.0060, -0.0500), (-0.0035, -0.0440)]
    base = side(body, 0.0124, "frame", 0.0022, detail=1.2)
    tools = []
    # The accessory rail: a long groove each side and slots across below.
    for s in (-1, 1):
        tools.append(chunk(s * 0.0130, -0.0442, 0.1450, (0.0048, 0.0030, 0.0620), "frame", 0))
    for d in (0.1290, 0.1420, 0.1550):
        tools.append(chunk(0, -0.0510, d, (0.0400, 0.0062, 0.0054), "frame", 0))
    out = [cut(base, tools)]
    guard = side([(0.0560, -0.0500), (0.1180, -0.0490), (0.1205, -0.0540), (0.1185, -0.0745), (0.1130, -0.0800), (0.0900, -0.0812), (0.0600, -0.0760), (0.0540, -0.0700)],
                 0.0060, "frame", 0.0018, detail=1.1)
    hole = side([(0.0500, -0.0450), (0.1080, -0.0450), (0.1130, -0.0500), (0.1118, -0.0700), (0.1070, -0.0745), (0.0880, -0.0752), (0.0660, -0.0720), (0.0500, -0.0620)],
                0.0200, "frame", 0.0)
    out.append(cut(guard, [hole]))
    for i in range(5):
        out.append(chunk(0, -0.0575 - 0.0032 * i, 0.1206 - 0.0004 * i, (0.0100, 0.0014, 0.0012), "frame", 0.0003))
    # Grip: palm swell, undercut below the guard, a beaver tail at the web.
    rings, n, steps = [], 48, 48
    for i in range(steps + 1):
        t = i / steps
        y = -0.0400 - 0.0945 * t
        z = REAR - 0.0335 + 0.0235 * t
        deep = 0.0258 - 0.0026 * math.sin(math.pi * min(1, t * 1.25)) + 0.0010 * t
        wide = 0.0136 + 0.0020 * math.sin(math.pi * min(1, 0.15 + t * 0.8))
        ring = []
        for k in range(n):
            a = math.tau * k / n
            c, s = math.cos(a), math.sin(a)
            u = math.copysign(abs(c) ** 0.72, c) * wide
            v = math.copysign(abs(s) ** 0.80, s) * deep
            if v > 0:  # the back strap hugs the web of the hand and the palm
                v += 0.0050 * math.exp(-((t - 0.02) / 0.07) ** 2) + 0.0016 * math.exp(-((t - 0.55) / 0.22) ** 2)
            else:
                v += 0.0026 * math.exp(-((t - 0.30) / 0.10) ** 2)
            ring.append((u, y + v * 0.24, z + v))
        rings.append(ring)
    out.append(tag(kit.loft(rings, MATS["grip"], caps=True, smooth=60), 1.3))
    # Smooth band where the grip meets the frame.
    out.append(side([(0.0140, -0.0420), (0.0560, -0.0420), (0.0560, -0.0560), (0.0130, -0.0560)], 0.0139, "frame", 0.0026))
    return out


def controls():
    out = []
    # The trigger, slightly curved.
    d = [(0, -0.0480, REAR - 0.0800), (0, -0.0570, REAR - 0.0815), (0, -0.0640, REAR - 0.0790), (0, -0.0705, REAR - 0.0815)]
    for x in (-0.0022, 0, 0.0022):
        out.append(wire([(x, y, z) for _, y, z in d], 0.0026, "black", 10, detail=1.2))
    for s in (-1, 1):
        face = ("+" if s > 0 else "-") + "x"
        # Manual safety: a pivot and a thumb pad.
        out.append(turned([(s * 0.0120, 0.0042), (s * 0.0146, 0.0042), (s * 0.0152, 0.0035)], "black", (-0.0412, REAR - 0.0150), "x", 24, detail=1.4))
        out.append(side([(0.0135, -0.0375), (0.0340, -0.0372), (0.0360, -0.0390), (0.0350, -0.0415), (0.0150, -0.0440)], 0.0012, "black", 0.0006, s * 0.0144, 1.4))
        for i in range(5):
            out.append(chunk(s * 0.0158, -0.0393, 0.0240 + 0.0023 * i, (0.0012, 0.0034, 0.0010), "black", 0.0002, detail=1.3))
        # Slide catch.
        out.append(side([(0.0440, -0.0372), (0.0660, -0.0378), (0.0680, -0.0400), (0.0440, -0.0412)], 0.0010, "black", 0.0005, s * 0.0136, 1.4))
        for i in range(4):
            out.append(chunk(s * 0.0148, -0.0390, 0.0465 + 0.0024 * i, (0.0010, 0.0030, 0.0010), "black", 0.0002, detail=1.3))
        # Magazine release, in its shallow scallop.
        out.append(turned([(s * 0.0130, 0.0052), (s * 0.0154, 0.0052), (s * 0.0160, 0.0044), (s * 0.0158, 0.0001)], "black", (-0.0660, REAR - 0.0440), "x", 28, detail=1.4))
        for y, dd in ((-0.0445, 0.0760), (-0.0470, 0.0390)):
            out.append(screw((s * 0.0122, y, REAR - dd), face, 0.0019, "black", 0.0006))
    # Takedown lever on the left.
    out.append(turned([(-0.0120, 0.0056), (-0.0146, 0.0056), (-0.0152, 0.0048), (-0.0150, 0.0001)], "black", (-0.0418, REAR - 0.1010), "x", 30, detail=1.4))
    out.append(side([(0.0990, -0.0385), (0.1030, -0.0385), (0.1190, -0.0400), (0.1200, -0.0425), (0.1180, -0.0440), (0.1010, -0.0450)], 0.0011, "black", 0.0006, -0.0142, 1.4))
    # White safe mark and the plate with the serial number.
    out.append(chunk(-0.0126, -0.0470, 0.0240, (0.0006, 0.0016, 0.0016), "white", 0))
    out.append(chunk(0.0126, -0.0405, 0.0880, (0.0006, 0.0040, 0.0150), "steel", 0.0002, detail=1.3))
    return out


def pistol():
    return slide() + sights() + frame() + controls()


def magazine():
    """Seventeen rounds, flush with the grip."""
    rings = []
    for i in range(13):
        t = i / 12
        y = -0.0620 - 0.0740 * t
        z = REAR - 0.0335 + 0.0235 * (y + 0.0400) / -0.0945
        rings.append([(u, y + v * 0.24, z + v) for u, v in kit.rounded(-0.0100, -0.0185, 0.0100, 0.0185, 0.0042, 5)])
    out = [tag(kit.loft(rings, MATS["magazine"], caps=True))]
    z = REAR - 0.0100
    foot = [[(u, y + v * 0.24, z + 0.0006 * k + v) for u, v in kit.rounded(-half, -0.0262, half, 0.0280, 0.0085, 6)]
            for k, (y, half) in enumerate(((-0.1335, 0.0140), (-0.1345, 0.0148), (-0.1385, 0.0148), (-0.1398, 0.0138)))]
    out.append(tag(kit.loft(foot, MATS["polymer"], caps=True), 1.2))
    for i in range(6):
        y = -0.0800 - 0.0080 * i
        out.append(tag(kit.rod((-0.0102, y, REAR - 0.0220), (-0.0095, y, REAR - 0.0220), 0.0014, MATS["void"], 12)))
    # The top round between the lips.
    out.append(tag(kit.rod((0, -0.0600, REAR - 0.0180), (0, -0.0560, REAR - 0.0420), 0.0048, MATS["steel"], 20)))
    return out


VIEWS = {
    "left": ((-0.62, 0.10, -0.56), (0, -0.068, -0.480), 92),
    "right": ((0.56, 0.16, -0.30), (0, -0.066, -0.480), 86),
    "front": ((-0.28, 0.06, -0.96), (0, -0.060, -0.480), 86),
    "hip": ((-0.150, 0.110, -0.010), (0.00, -0.020, -0.60), 40),
}


def main():
    wk.run(__doc__, [("pistol-m18", pistol, 2048, (0, 0, 0)), ("magazine-m18", magazine, 512, SEAT)], VIEWS)


main()
