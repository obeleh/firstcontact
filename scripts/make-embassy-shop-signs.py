#!/usr/bin/env python3
"""Makes the signs of five Main Street businesses at the Embassy (#814).

    pip install bpy numpy
    python3 scripts/make-embassy-shop-signs.py SLAB.ttf SERIF.ttf SCRIPT.ttf BRUSH.ttf

Run it from the repository root. The bundled signs used Alfa Slab One, Playfair
Display SC Bold, Pacifico and Lobster (all SIL Open Font License). Like the sign over
Luigi's, they face the street along -z. The origin is on the wall face at
pavement level, at x 0 of the map.
"""

import importlib.util
import math
import random
import sys
from pathlib import Path

HERE = Path(__file__).parent
sys.path.insert(0, str(HERE))
import vehicle_kit as kit  # noqa: E402  (loads bpy, which brings mathutils)
from mathutils import Vector  # noqa: E402
from vehicle_kit import ball, box, curve, lathe, lettering, prism, rounded, tube  # noqa: E402

spec = importlib.util.spec_from_file_location("pizzeria", HERE / "make-embassy-pizzeria-sign.py")
luigi = importlib.util.module_from_spec(spec)
spec.loader.exec_module(luigi)
at, raised, ribbon, lamp, star = luigi.at, luigi.raised, luigi.ribbon, luigi.lamp, luigi.star

GRILL, LAW, LOAF, BOOKS, GARAGE = -27.0, -0.76, 4.667, 21.0, -37.0  # sign centres along the street


def paints():
    m = kit.material
    return {
        "gold": m("Gold leaf", 0xD9A53A, 0.72, 0.3),
        "cream": m("Cream enamel", 0xF3E8CF, 0.06, 0.36),
        "iron": m("Black iron", 0x191B1A, 0.45, 0.42),
        "bulb": m("Warm bulb", 0xFFE9BF, 0.0, 0.3, glow=(1.0, 0.74, 0.42)),
        "steel": m("Brushed steel", 0xB9BDBE, 0.85, 0.34),
        "red": m("Signal red", 0xA8281C, 0.1, 0.34),
        "wine": m("Burgundy enamel", 0x5C1B1C, 0.1, 0.36),
        "maroon": m("Deep burgundy", 0x351011, 0.08, 0.45),
        "bottle": m("Bottle green", 0x18352A, 0.12, 0.34),
        "pine": m("Pine green", 0x20402D, 0.08, 0.45),
        "night": m("Dark green line", 0x0E2018, 0.08, 0.5),
        "blue": m("Wrecker blue", 0x1C4F8C, 0.2, 0.3),
        "navy": m("Deep blue line", 0x0C2342, 0.1, 0.45),
        "blood": m("Deep red", 0x5E140E, 0.08, 0.45),
        "white": m("White enamel", 0xE9E8E2, 0.12, 0.3),
        "rubber": m("Tyre rubber", 0x17181A, 0.0, 0.85),
        "teal": m("Library green", 0x1F4A45, 0.12, 0.34),
        "ink": m("Deep teal", 0x0E2725, 0.08, 0.45),
        "planks": [m(f"Stained plank {i}", c, 0.0, 0.74) for i, c in enumerate((0x7A5230, 0x6C4728, 0x845A36, 0x734B2B))],
        "endgrain": m("Dark timber", 0x3A2516, 0.0, 0.8),
        "leaf": [m(f"Ghillie leaf {i}", c, 0.0, 0.8) for i, c in enumerate((0x5E7A36, 0x47632B, 0x7F8C45, 0x34502A, 0x8A7844))],
        "skin": m("Face shadow", 0x15180F, 0.0, 0.9),
        "crust": m("Baked crust", 0xB8712C, 0.0, 0.62),
        "bake": m("Dark crust", 0x8A4B1B, 0.0, 0.7),
        "crumb": m("Floury crumb", 0xF0D9A6, 0.0, 0.75),
        "wheat": m("Wheat gold", 0xDDB04C, 0.35, 0.4),
        "page": m("Ivory page", 0xF2EAD6, 0.0, 0.6),
        "edge": m("Page edges", 0xCDBE9C, 0.0, 0.75),
        "print": m("Printed line", 0x6D6656, 0.0, 0.7),
    }


def tinted(p, **names):
    """The shared Luigi's parts, painted in this shop's colours."""
    return {**p, **{k: p[v] for k, v in names.items()}}


def scooped(w, h, r=0.16):
    """A panel whose corners are scooped inwards."""
    corner = [(w - r * math.cos(t), h - r * math.sin(t)) for t in [math.pi / 2 * i / 8 for i in range(9)]]
    out = corner + [(x, -y) for x, y in reversed(corner)]
    return out + [(-x, -y) for x, y in out]


def arched(w, h, rise):
    """A panel with an arched head and scooped lower corners."""
    top = [(w * (1 - 2 * i / 24), h + rise * (1 - (1 - 2 * i / 24) ** 2)) for i in range(25)]
    low = [(-w, -h + 0.14)] + [(-w + 0.14 * math.sin(t), -h + 0.14 * math.cos(t)) for t in [math.pi / 2 * i / 6 for i in range(1, 7)]]
    return top + low + [(-x, y) for x, y in reversed(low)]


def shrink(outline, by):
    """An outline moved inwards by `by`, for the gilt line."""
    n = len(outline)
    area = sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(outline, outline[1:] + outline[:1]))
    out = []
    for i, (x, y) in enumerate(outline):
        (ax, ay), (bx, by_) = outline[i - 1], outline[(i + 1) % n]
        d1, d2 = Vector((x - ax, y - ay)), Vector((bx - x, by_ - y))
        d1, d2 = (d.normalized() if d.length > 1e-6 else Vector((0, 0)) for d in (d1, d2))
        k = 1 if area > 0 else -1
        n1, n2 = Vector((-d1.y, d1.x)) * k, Vector((-d2.y, d2.x)) * k
        t = (n1 + n2).normalized()
        out.append((x + t.x * by / max(0.6, t.dot(n1)), y + t.y * by / max(0.6, t.dot(n1))))
    return out


def board(outline, put, face, trim, line=0.075, back=0.0):
    """A moulded signboard: gilt frame, painted field and a gilt line."""
    prism(shrink(outline, -0.045), put, (back, 0.045), trim, 0.012)
    prism(outline, put, (0.03, 0.062), face, 0.006)
    tube([put(u, v, 0.062) for u, v in shrink(outline, line)], 0.0075, trim, 6, closed=True)


def fascia(x, y, w, h, words, face, trim, ink, size, font=None, off=0.055, stars=None):
    """A long moulded board with the trade lettered along it."""
    box((x - w / 2, y - h / 2, -off), (x + w / 2, y + h / 2, 0.02), face, 0.006)
    for s in (1, -1):
        v = y + s * (h / 2 - 0.022)
        box((x - w / 2, v - 0.015, -off - 0.018), (x + w / 2, v + 0.015, -off + 0.005), trim, 0.006)
        e = x + s * w / 2
        box((e - 0.026, y - h / 2 - 0.012, -off - 0.026), (e + 0.026, y + h / 2 + 0.012, 0.02), trim, 0.008)
    for u, text, fit in words:
        lettering(text, size, lambda a, b, d, u=u: (x - u - a, y + b, -off - 0.001 - d), ink, font, bold=0.002, spacing=1.18,
                  fit=fit, depth=0.012, back=0.0)
    for u in stars or ():
        star({"gold": trim}, lambda a, b, d, u=u: (x - u - a, y + b, -off - 0.001 - d), 0.0, h * 0.15)


def disc(put, r, lift, rim, field, line):
    lathe([(0.0, 0.0), (r, 0.0), (r * 1.02, 0.012), (r * 1.02, 0.034), (r * 0.95, 0.044), (0.0, 0.044)], put(0, 0, lift),
          (0, 0, -1), rim, 64)
    lathe([(0.0, 0.03), (r * 0.94, 0.03), (r * 0.94, 0.05), (0.0, 0.05)], put(0, 0, lift), (0, 0, -1), field, 64)
    lathe([(r * 0.865, 0.045), (r * 0.865, 0.056), (r * 0.885, 0.056), (r * 0.885, 0.045)], put(0, 0, lift), (0, 0, -1), line, 64,
          closed=True)
    return lift + 0.05


def turned(points, angle, u, v):
    c, s = math.cos(angle), math.sin(angle)
    return [(u + x * c - y * s, v + x * s + y * c) for x, y in points]


def ghillie(p, x, y, r, lift):
    """The house emblem: a leafy hood over crossed grill tools."""
    put = at(x, y)
    lift = disc(put, r, lift, p["gold"], p["night"], p["gold"])
    for s in (1, -1):
        lean = -s * 0.80
        shaft = [(-0.020, -0.74), (0.020, -0.74), (0.015, 0.40), (-0.015, 0.40)]
        place = lambda pts: [(a * r, b * r) for a, b in turned(pts, lean, 0, -0.04)]  # noqa: E731
        prism(place(shaft), put, (lift, lift + 0.014 + 0.008 * s), p["steel"], 0.002)
        grip = [(-0.045, -0.80), (0.045, -0.80), (0.052, -0.44), (0.034, -0.40), (-0.034, -0.40), (-0.052, -0.44)]
        prism(place(grip), put, (lift, lift + 0.026 + 0.008 * s), p["planks"][2], 0.004)
        if s > 0:  # the spatula
            blade = [(-0.03, 0.34), (0.03, 0.34), (0.125, 0.45), (0.125, 0.76), (-0.125, 0.76), (-0.125, 0.45)]
            prism(place(blade), put, (lift, lift + 0.018), p["steel"], 0.002)
            for a in (-0.06, 0.0, 0.06):
                slot = [(a - 0.013, 0.52), (a + 0.013, 0.52), (a + 0.013, 0.70), (a - 0.013, 0.70)]
                prism(place(slot), put, (lift + 0.016, lift + 0.0195), p["night"])
        else:  # the fork
            neck = [(-0.09, 0.42), (0.09, 0.42), (0.09, 0.47), (-0.09, 0.47)]
            prism(place(neck), put, (lift, lift + 0.012), p["steel"], 0.002)
            for a in (-0.074, 0.074):
                tine = [(a - 0.017, 0.44), (a + 0.017, 0.44), (a + 0.012, 0.72), (a, 0.79), (a - 0.012, 0.72)]
                prism(place(tine), put, (lift, lift + 0.012), p["steel"], 0.002)
    # Shoulders, hood and the dark gap for the face.
    body = [(-0.60, -0.62), (0.60, -0.62), (0.56, -0.36), (0.38, -0.16), (0.34, 0.12), (0.22, 0.36), (0.0, 0.46), (-0.22, 0.36),
            (-0.34, 0.12), (-0.38, -0.16), (-0.56, -0.36)]
    prism([(a * r, b * r) for a, b in body], put, (lift + 0.012, lift + 0.034), p["leaf"][3], 0.006)
    rng = random.Random(814)
    n = 15
    for row in range(n):
        v = -0.66 + 1.10 * row / (n - 1)
        half = 0.60 if v < -0.34 else 0.60 - 0.24 * min(1, (v + 0.34) / 0.2) if v < 0.1 else 0.36 * math.sqrt(max(0.05, 1 - ((v - 0.1) / 0.40) ** 2))
        count = max(3, round(half * 2 / 0.085))
        for i in range(count):
            u = -half + 2 * half * (i + rng.uniform(0.2, 0.8)) / count
            if abs(u) < 0.21 and -0.10 < v < 0.24:
                continue
            size = rng.uniform(0.10, 0.155)
            shape = [(0, 0.35 * size), (0.30 * size, 0), (0.24 * size, -0.55 * size), (0, -1.1 * size), (-0.24 * size, -0.55 * size),
                     (-0.30 * size, 0)]
            angle = u * 1.1 + rng.uniform(-0.35, 0.35)
            d = lift + 0.036 + 0.010 * rng.random() + 0.022 * (1 - (u / 0.62) ** 2) * (1 - row / n * 0.4)
            mat = p["leaf"][rng.choice((0, 0, 1, 1, 2, 3, 4))]
            prism([(a * r, b * r) for a, b in turned(shape, angle, u, v)], put, (d - 0.006, d), mat)
    gap = [(math.cos(math.tau * i / 28) * 0.205, 0.075 + math.sin(math.tau * i / 28) * 0.135) for i in range(28)]
    prism([(a * r, b * r) for a, b in gap], put, (lift + 0.03, lift + 0.046), p["skin"], 0.004)
    for s in (1, -1):
        eye = put(s * 0.088 * r, 0.10 * r, lift + 0.046)
        ball(eye, 0.047 * r, p["cream"], (1.15, 0.8, 0.35), 14)
        ball((eye[0], eye[1], eye[2] - 0.012 * r), 0.026 * r, p["skin"], (1, 1, 0.4), 12)


def grill_sign(p, slab):
    y, w, h = 4.05, 1.63, 0.80
    put = at(GRILL, y)
    # Four stained planks on battens, held by iron straps.
    for s in (1, -1):
        box((GRILL + s * 0.95 - 0.06, y - h + 0.06, -0.03), (GRILL + s * 0.95 + 0.06, y + h - 0.06, 0.0), p["endgrain"], 0.004)
    rng = random.Random(27)
    for k in range(4):
        v0, v1 = -h + 2 * h * k / 4 + 0.006, -h + 2 * h * (k + 1) / 4 - 0.006
        a, b = w + rng.uniform(-0.05, 0.0), w + rng.uniform(-0.05, 0.0)
        prism(rounded(-a, v0, b, v1, [0.03] * 4, 4), put, (0.028, 0.072 + rng.uniform(-0.004, 0.004)), p["planks"][k], 0.007)
        for _ in range(7):  # shallow grain and checks
            u, v = rng.uniform(-w + 0.1, w - 0.7), rng.uniform(v0 + 0.05, v1 - 0.05)
            n = rng.uniform(0.25, 0.6)
            tube([put(u + n * i / 4, v + 0.008 * math.sin(i * 1.7 + k), 0.0755) for i in range(5)], 0.0022, p["endgrain"], 4)
    for s in (1, -1):
        u = s * (w - 0.10)
        prism([(u - 0.034, -h - 0.02), (u + 0.034, -h - 0.02), (u + 0.034, h + 0.02), (u - 0.034, h + 0.02)], put, (0.02, 0.086),
              p["iron"], 0.006)
        for k in range(4):
            ball(put(u, -h + 2 * h * (k + 0.5) / 4, 0.087), 0.020, p["iron"], (1, 1, 0.55), 12)
    ghillie(p, GRILL + 0.98, y, 0.60, 0.074)
    for text, size, u, v, fit, face in (("GHILLIE", 0.64, 0.575, 0.335, 1.80, p["cream"]), ("GRILL", 0.60, 0.80, -0.335, 1.36, p["cream"])):
        place = at(GRILL - u, y + v)
        lettering(text, size, lambda a, b, d, q=place: q(a + 0.020, b - 0.022, 0.0765 + d), p["endgrain"], slab, fit=fit)
        raised(text, size, place, face, p["red"], slab, 0.074, 0.036, fit=fit)
    raised("&", 0.50, at(GRILL + 0.10, y - 0.335), p["gold"], p["endgrain"], slab, 0.074, 0.032)
    fascia(GRILL, 2.91, 9.66, 0.42, ((-3.2, "OUTDOOR GEAR", 2.4), (0.0, "CAMP KITCHEN", 2.4), (3.2, "TENTS & TARPS", 2.4)), p["pine"],
           p["gold"], p["cream"], 0.21, slab, 0.095, (-1.62, 1.62))
    for x in (-0.8, 0.8):
        lamp(tinted(p, shade="pine"), GRILL + x, 5.0)


def scales(p, x, y, r, lift):
    """The house emblem: the scales of justice."""
    put = at(x, y)
    lift = disc(put, r, lift, p["gold"], p["night"], p["gold"])
    d = lift + 0.022
    m = p["gold"]
    lathe([(0.0, 0.0), (0.27, 0.0), (0.27, 0.05), (0.21, 0.07), (0.19, 0.12), (0.07, 0.16), (0.045, 0.22), (0.06, 0.30), (0.036, 0.36),
           (0.032, 0.95), (0.055, 1.0), (0.03, 1.05), (0.03, 1.22), (0.0, 1.22)], put(0, -0.68 * r, d), (0, 1, 0), m, 24)
    parts = kit.bpy.context.scene.objects[-1]
    k = Vector(put(0, -0.68 * r, d))
    for v in parts.data.vertices:  # sized to the disc and flattened like a relief
        q = Vector(v.co) - k
        v.co = k + Vector((q.x * r, q.y * r, q.z * r * 0.35))
    ball(put(0, 0.60 * r, d), 0.062 * r, m, (1, 1, 0.6), 16)
    arm = curve([(s * a * r, b * r, 0) for s, a, b in ((-1, 0.60, 0.37), (-1, 0.42, 0.45), (-1, 0.14, 0.40), (1, 0.0, 0.43), (1, 0.14, 0.40),
                                                      (1, 0.42, 0.45), (1, 0.60, 0.37))], 6)
    tube([put(q.x, q.y, d + 0.006) for q in arm], 0.027 * r, m, 10)
    for s in (1, -1):
        hook = (s * 0.60 * r, 0.37 * r)
        ball(put(*hook, d + 0.006), 0.045 * r, m, (1, 1, 0.7), 12)
        for a in (-0.24, 0.0, 0.24):
            tube([put(*hook, d + 0.004), put(hook[0] + a * r, -0.17 * r, d + 0.004)], 0.0095 * r, m, 6)
        pan = [(-0.29, 0.0), (0.29, 0.0)] + [(0.27 * math.cos(t), -0.02 - 0.135 * math.sin(t)) for t in [math.pi * i / 14 for i in range(15)]]
        prism([(hook[0] + a * r, (-0.17 + b) * r) for a, b in pan], put, (lift, lift + 0.036), m, 0.006)


def law_sign(p, serif):
    y = 4.02
    put = at(LAW, y)
    board(scooped(1.52, 0.72), put, p["bottle"], p["gold"])
    scales(p, LAW + 0.93, y, 0.50, 0.060)
    name = at(LAW - 0.47, y + 0.20)
    lettering("Sue Yoo", 0.56, lambda u, v, d: name(u + 0.018, v - 0.02, 0.0635 + d), p["night"], serif, fit=1.72)
    raised("Sue Yoo", 0.56, name, p["gold"], p["night"], serif, 0.063, 0.030, fit=1.72)
    rule = at(LAW - 0.47, y - 0.115)
    for s in (1, -1):
        tube([rule(s * 0.09, 0, 0.066), rule(s * 0.80, 0, 0.066)], 0.007, p["gold"], 6)
    star(p, lambda u, v, d: rule(u, v, 0.063 + d), 0.0, 0.05)
    second = at(LAW - 0.47, y - 0.33)
    raised("& Associates", 0.27, second, p["cream"], p["night"], serif, 0.063, 0.020, fit=1.74)
    fascia(-3.35, 2.46, 4.34, 0.42, ((0.0, "Attorneys at Law", 3.0),), p["bottle"], p["gold"], p["gold"], 0.27, serif, 0.055, (-1.8, 1.8))
    for x in (-0.75, 0.75):
        lamp(tinted(p, shade="bottle"), LAW + x, 4.97)


def ear(p, path, put, size):
    """An ear of wheat along a stalk."""
    line = curve([(u, v, 0) for u, v in path], 8)
    tube([put(q.x, q.y, 0) for q in line], size * 0.10, p["wheat"], 6)
    n = 7
    for k in range(n):
        q = line[-1 - round(k * (len(line) * 0.55) / n)]
        before = line[max(0, len(line) - 3 - round(k * (len(line) * 0.55) / n))]
        way = math.atan2(q.y - before.y, q.x - before.x) - math.pi / 2
        for s in (1, -1):
            grain = [(0, 0), (0.42, 0.35), (0.40, 0.85), (0, 1.5), (-0.22, 0.85), (-0.2, 0.35)]
            shape = turned([(a * size * s, b * size) for a, b in grain], way - s * 0.42, q.x, q.y)
            prism(shape, put, (0.002, 0.016), p["wheat"], 0.003)


def heart(u, v, size, n=28):
    pts = []
    for i in range(n):
        t = math.tau * i / n
        pts.append((u + size * math.sin(t) ** 3, v + size * (13 * math.cos(t) - 5 * math.cos(2 * t) - 2 * math.cos(3 * t) - math.cos(4 * t)) / 16))
    return pts


def bread(p, x, y, r, lift):
    """The house emblem: a scored loaf, a heart and two ears of wheat."""
    put = at(x, y)
    lift = disc(put, r, lift, p["gold"], p["cream"], p["wine"])
    flat = lambda u, v, d: put(u, v, lift + 0.004 + d)  # noqa: E731
    for s in (1, -1):
        ear(p, [(s * 0.02 * r, -0.72 * r), (s * 0.40 * r, -0.60 * r), (s * 0.66 * r, -0.28 * r), (s * 0.70 * r, 0.10 * r)], flat, 0.085 * r)
    c = put(0, -0.12 * r, lift + 0.004)
    ball(c, 0.52 * r, p["crust"], (1.0, 0.60, 0.20), 40)
    ball((c[0], c[1] - 0.02 * r, c[2]), 0.525 * r, p["bake"], (1.0, 0.585, 0.17), 40)
    for k in (-1, 0, 1):
        # Slashes opened in the oven follow the crust's curve.
        u0, tilt = k * 0.26 * r, 0.42
        pts = [(u0 + math.sin(tilt) * q * r, math.cos(tilt) * q * r) for q in [-0.17 + 0.34 * i / 8 for i in range(9)]]
        path, radii = [], []
        for i, (u, v) in enumerate(pts):
            e = max(0.0, 1 - (u / (0.52 * r)) ** 2 - (v / (0.312 * r)) ** 2)
            path.append(put(u, -0.12 * r + v, lift + 0.004 + 0.104 * r * math.sqrt(e)))
            radii.append(0.040 * r * math.sin(math.pi * (i + 0.6) / 9.2))
        tube(path, radii, p["crumb"], 10, flat=0.8)
    prism(heart(0, 0.44 * r, 0.21 * r), put, (lift, lift + 0.030), p["red"], 0.008)


def loaf_sign(p, script, slab):
    y = 4.0
    put = at(LOAF, y)
    q = tinted(p, deep="maroon")
    board(arched(1.72, 0.72, 0.20), put, p["wine"], p["gold"])
    bread(p, LOAF + 1.03, y + 0.02, 0.56, 0.060)
    word = at(LOAF - 0.56, y + 0.27)
    lettering("Loaf", 1.30, lambda u, v, d: word(u + 0.026, v - 0.028, 0.0635 + d), p["maroon"], script, fit=1.85)
    raised("Loaf", 1.30, word, p["cream"], p["gold"], script, 0.063, 0.036, fit=1.85)
    band = ribbon(tinted(q, red="cream", deep="crust"), LOAF - 0.56, y - 0.42, 0.80, 0.25, 0.064)
    lettering("at first sight", 0.27, band, p["wine"], script, fit=1.36, depth=0.006)
    fascia(6.3, 2.46, 6.06, 0.42, ((-1.95, "FRESH BREAD", 1.6), (0.0, "PASTRIES", 1.3), (1.95, "WEDDING CAKES", 1.6)), p["wine"], p["gold"],
           p["cream"], 0.19, slab, 0.055, (-0.92, 0.92))
    for x in (-0.85, 0.85):
        lamp(tinted(p, shade="wine"), LOAF + x, 5.02)


def book(p, x, y, r, lift):
    """The house emblem: an open folio with a ribbon marker."""
    put = at(x, y)

    def bow(t):  # how far a page stands off at t from the spine to its edge
        return 0.13 * math.sin(math.pi * min(1, t * 1.25) ** 0.7) + 0.035 * (1 - t)

    for s in (1, -1):
        cover = [(0, -0.60), (s * 1.02, -0.52), (s * 1.02, 0.66), (0, 0.58)]
        prism([(a * r, b * r) for a, b in cover], put, (lift, lift + 0.022), p["red"], 0.006)
        n = 14
        for layer, (grow, mat) in enumerate(((1.0, "edge"), (0.985, "edge"), (0.965, "page"))):
            rise = 0.024 + 0.014 * layer
            verts, faces = [], []
            for i in range(n + 1):
                t = i / n
                u, sag = s * 0.95 * t * grow, 0.075 * t
                d = lift + rise + bow(t) * r * (0.55 + 0.22 * layer)
                for v, back in ((-0.53 + sag, 0), (0.53 + sag, 0), (0.53 + sag, 1), (-0.53 + sag, 1)):
                    verts.append(put(u * r, v * grow * r, lift + 0.02 if back else d))
            for i in range(n):
                a, b = 4 * i, 4 * i + 4
                quads = [(a, b, b + 1, a + 1), (a + 1, b + 1, b + 2, a + 2), (b, a, a + 3, b + 3)]
                faces += quads if s < 0 else [q[::-1] for q in quads]
            end = 4 * n
            faces.append((end, end + 3, end + 2, end + 1) if s < 0 else (end, end + 1, end + 2, end + 3))
            kit.add("pages", verts, faces, p[mat], 50)
            sheet = kit.bpy.context.scene.objects[-1]
            if sheet.data.polygons[0].normal.z > 0:
                sheet.data.flip_normals()

        def on_page(t, v):
            return put(s * 0.95 * t * 0.965 * r, (v + 0.075 * t) * r, lift + 0.0535 + bow(t) * r * 0.99)

        for k in range(7):
            v = 0.36 - 0.115 * k
            last = 0.58 if k == 6 else 0.86
            if s > 0 and k < 3:
                continue  # a plate stands here
            tube([on_page(0.16 + (last - 0.16) * i / 8, v) for i in range(9)], 0.0085 * r, p["print"], 5)
        if s > 0:
            frame = [on_page(0.22, 0.42), on_page(0.52, 0.42), on_page(0.80, 0.42), on_page(0.80, 0.10), on_page(0.52, 0.10), on_page(0.22, 0.10)]
            tube(frame, 0.011 * r, p["gold"], 6, closed=True)
            star(p, lambda a, b, d: (lambda o: (o[0] - a, o[1] + b, o[2] - d))(on_page(0.51, 0.26)), 0.0, 0.11 * r)
    mark = [(0.0, 0.50), (0.02, 0.1), (-0.02, -0.4), (0.03, -0.78)]
    line = curve([(a * r, b * r, 0) for a, b in mark], 6)
    tube([put(q.x, q.y, lift + 0.066) for q in line], 0.030 * r, p["gold"], 8, flat=0.4)


def folio_sign(p, serif):
    y = 3.70
    put = lambda u, v, d: (BOOKS - u, y + v, -d - 0.052)  # noqa: E731
    board(scooped(2.35, 0.62, 0.18), put, p["teal"], p["gold"], back=-0.14)
    # `book` and the letters stand on the same forward-set board.
    lift = 0.052
    book(p, BOOKS + 1.42, y - 0.02, 0.56, 0.062 + lift)
    name = at(BOOKS - 0.62, y + 0.13)
    lettering("Folio", 0.86, lambda u, v, d: name(u + 0.024, v - 0.026, 0.0635 + lift + d), p["ink"], serif, fit=2.35)
    raised("Folio", 0.86, name, p["cream"], p["gold"], serif, 0.063 + lift, 0.040, fit=2.35)
    line = at(BOOKS - 0.62, y - 0.385)
    lettering("Books  ·  Maps  ·  Prints", 0.20, lambda u, v, d: line(u, v, 0.063 + lift + d), p["gold"], serif, fit=2.4, depth=0.012,
              back=0.0)
    for x in (-1.35, 0.0, 1.35):
        lathe([(0.0, 0.0), (0.06, 0.0), (0.06, 0.11), (0.0, 0.11)], (BOOKS + x, 4.44, 0.105), (0, 0, -1), p["iron"], 24)
        lamp(tinted(p, shade="teal"), BOOKS + x, 4.44)


def wrench(angle, r):
    """An open-ended spanner's outline, jaw up, through the origin."""
    half = [(0.055, -0.40), (0.055, 0.38), (0.15, 0.47), (0.17, 0.60), (0.13, 0.74), (0.075, 0.78), (0.075, 0.58), (0.0, 0.53)]
    top = half + [(-x, y) for x, y in reversed(half[:-1])]
    ring = [(0.135 * math.cos(t), -0.52 + 0.135 * math.sin(t)) for t in [math.radians(114 + 312 * i / 20) for i in range(21)]]
    return [(x * r, y * r) for x, y in turned(top + ring, angle, 0, 0)]


def tyre(p, x, y, r, lift):
    """The house emblem: crossed wrenches in a whitewall tyre."""
    put = at(x, y)
    lathe([(r * 0.70, 0.0), (r * 0.98, 0.0), (r * 1.02, 0.03), (r * 1.02, 0.07), (r * 0.97, 0.10), (r * 0.84, 0.112), (r * 0.72, 0.095)],
          put(0, 0, lift), (0, 0, -1), p["rubber"], 72, closed=True)
    n = 40
    for k in range(n):  # tread blocks round the shoulder
        t = math.tau * k / n
        block = [(-0.05, 0.985), (0.05, 0.985), (0.045, 1.06), (-0.045, 1.06)]
        prism([(a * r, b * r) for a, b in turned(block, t, 0, 0)], put, (lift, lift + 0.074), p["rubber"], 0.003)
    lathe([(r * 0.735, 0.09), (r * 0.745, 0.114), (r * 0.85, 0.119), (r * 0.86, 0.10)], put(0, 0, lift), (0, 0, -1), p["white"], 72,
          closed=True)
    lathe([(0.0, 0.0), (r * 0.72, 0.0), (r * 0.72, 0.04), (0.0, 0.04)], put(0, 0, lift), (0, 0, -1), p["red"], 64)
    lathe([(r * 0.67, 0.035), (r * 0.67, 0.10), (r * 0.73, 0.10), (r * 0.73, 0.035)], put(0, 0, lift), (0, 0, -1), p["steel"], 64,
          closed=True)
    for s in (1, -1):
        d = lift + (0.050 if s > 0 else 0.076)
        prism(wrench(s * 0.76, r * 0.80), put, (d, d + 0.024), p["steel"], 0.004)
    ball(put(0, 0, lift + 0.102), 0.05 * r, p["gold"], (1, 1, 0.5), 16)


def garage_sign(p, brush, slab):
    known = set(kit.bpy.context.scene.objects)
    y = 5.32
    put = at(GARAGE, y)
    board(arched(1.86, 0.80, 0.20), put, p["blue"], p["white"])
    tyre(p, GARAGE + 1.13, y + 0.06, 0.56, 0.060)
    word = at(GARAGE - 0.55, y + 0.24)
    lettering("Joe's", 1.25, lambda u, v, d: word(u + 0.030, v - 0.032, 0.0635 + d), p["navy"], brush, fit=1.95)
    raised("Joe's", 1.25, word, p["white"], p["red"], brush, 0.063, 0.040, fit=1.95)
    band = ribbon(tinted(p, deep="blood", gold="white"), GARAGE - 0.55, y - 0.50, 0.88, 0.29, 0.064)
    lettering("GARAGE", 0.20, band, p["white"], slab, spacing=1.35, fit=1.15, depth=0.006)
    fascia(GARAGE, 3.76, 4.06, 0.42, ((-1.36, "REPAIRS", 0.95), (0.0, "TYRES", 0.75), (1.36, "TOWING", 0.95)), p["blue"], p["white"],
           p["white"], 0.21, slab, 0.055, (-0.63, 0.63))
    for x in (-0.95, 0.95):
        lamp(tinted(p, shade="blue"), GARAGE + x, 6.60)
    # The garage stands 22 cm behind the row of shops.
    for obj in set(kit.bpy.context.scene.objects) - known:
        for v in obj.data.vertices:
            v.co.z += 0.22


def main():
    kit.reset()
    slab, serif, script, brush = (Path(a).resolve() for a in sys.argv[1:5])
    p = paints()
    grill_sign(p, slab)
    law_sign(p, serif)
    loaf_sign(p, script, slab)
    folio_sign(p, serif)
    garage_sign(p, brush, slab)
    if "--preview" in sys.argv:
        spots = [(GRILL, 4.0), (LAW, 3.8), (LOAF, 3.8), (BOOKS, 3.7), (GARAGE, 5.0)]
        kit.preview(Path(sys.argv[sys.argv.index("--preview") + 1]).resolve(), [(x + 0.6, 3.0, -4.6) for x, _ in spots],
                    [(x, y, 0) for x, y in spots])
    else:
        kit.export(Path("assets/embassy-shop-signs.glb"), "embassy-shop-signs")


if __name__ == "__main__":
    main()
