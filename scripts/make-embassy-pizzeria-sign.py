#!/usr/bin/env python3
"""Makes the sign over Luigi's Pizza at the Embassy (#814).

    pip install bpy numpy
    python3 scripts/make-embassy-pizzeria-sign.py SCRIPT_FONT.ttf

Run it from the repository root. The bundled sign used Lobster (SIL Open Font
License). The model's origin is on the wall face under the middle of the sign,
at pavement level; it faces the street along -z.
"""

import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import vehicle_kit as kit  # noqa: E402  (loads bpy, which brings mathutils)
from mathutils import Vector  # noqa: E402
from vehicle_kit import box, curve, lathe, lettering, prism, rounded, tube  # noqa: E402

MIDDLE = 4.10  # height of the board's centre


def paints():
    m = kit.material
    return {
        "green": m("Signboard green", 0x173F27, 0.12, 0.38),
        "deep": m("Deep green line", 0x0D2917, 0.1, 0.45),
        "gold": m("Gold leaf", 0xD9A53A, 0.72, 0.3),
        "cream": m("Cream enamel", 0xF6EBD0, 0.06, 0.36),
        "red": m("Tomato enamel", 0xB3231A, 0.12, 0.3),
        "flag": m("Flag green", 0x1F8A45, 0.05, 0.5),
        "white": m("White enamel", 0xEDEAE2, 0.08, 0.32),
        "crust": m("Baked crust", 0xC07F35, 0.0, 0.7),
        "char": m("Oven char", 0x7A431B, 0.0, 0.78),
        "cheese": m("Melted mozzarella", 0xF0BE52, 0.0, 0.42),
        "milk": m("Fresh mozzarella", 0xF7EBCB, 0.0, 0.42),
        "sauce": m("Tomato sauce", 0xAF2A14, 0.0, 0.45),
        "salami": m("Pepperoni", 0x9A2417, 0.0, 0.46),
        "basil": m("Basil", 0x2F6B2A, 0.0, 0.55),
        "iron": m("Black iron", 0x191B1A, 0.45, 0.42),
        "shade": m("Lamp shade enamel", 0x1E4D2B, 0.3, 0.26),
        "bulb": m("Warm bulb", 0xFFE9BF, 0.0, 0.3, glow=(1.0, 0.74, 0.42)),
    }


def at(x, y):
    """Signs read from the street, so u runs along -x and depth along -z."""
    return lambda u, v, d: (x - u, y + v, -d)


def board_outline(grow=0.0):
    """A long panel with scooped shoulders and pointed ends."""
    w, h = 3.42 + grow, 0.70 + grow
    half = [(w - 0.62, h), (w - 0.60, h - 0.13), (w - 0.52, h - 0.24), (w - 0.40, h - 0.30), (w - 0.27, h - 0.32),
            (w - 0.20, h - 0.38), (w - 0.13, h - 0.52)]
    right = [half[0]] + [(q.x, q.y) for q in curve([(x, y, 0) for x, y in half[1:]], 5)] + [(w, 0.0)]
    right += [(x, -y) for x, y in reversed(right[:-1])]
    return right + [(-x, -y) for x, y in right]


def raised(text, size, place, front, side, font, lift, deep, fit=None, spacing=1.0, bold=0.0):
    """Letters cut from thick board: painted face, contrasting returns."""
    lettering(text, size, lambda u, v, d: place(u, v, lift + d), side, font, bold=bold, spacing=spacing, depth=deep,
              fit=fit, back=0.0)
    lettering(text, size, lambda u, v, d: place(u, v, lift + deep + d), front, font, bold=bold - size * 0.012,
              spacing=spacing, fit=fit)


def pizza(p, x, y, r, lift):
    """The house emblem: a pizza with one slice pulled out."""
    put = at(x, y)
    lathe([(0.0, 0.0), (r * 1.22, 0.0), (r * 1.25, 0.012), (r * 1.25, 0.032), (r * 1.18, 0.04), (0.0, 0.04)], put(0, 0, lift),
          (0, 0, -1), p["gold"], 72)
    lathe([(0.0, 0.03), (r * 1.17, 0.03), (r * 1.17, 0.046), (0.0, 0.046)], put(0, 0, lift), (0, 0, -1), p["red"], 72)
    lathe([(r * 1.09, 0.04), (r * 1.09, 0.052), (r * 1.115, 0.052), (r * 1.115, 0.04)], put(0, 0, lift), (0, 0, -1), p["cream"],
          72, closed=True)
    n = 8
    lift += 0.046
    for k in range(n):
        a0, a1 = math.tau * k / n, math.tau * (k + 1) / n
        mid = (a0 + a1) / 2
        slide = 0.20 * r if k == 0 else 0.0
        ox, oy = math.cos(mid) * slide, math.sin(mid) * slide
        gap = 0.012
        arc = [(math.cos(a0 + gap + (a1 - a0 - 2 * gap) * i / 10), math.sin(a0 + gap + (a1 - a0 - 2 * gap) * i / 10))
               for i in range(11)]
        tip = (ox + math.cos(mid) * 0.02 * r, oy + math.sin(mid) * 0.02 * r)

        def wedge(q, d0, d1, mat, bevel=0.0):
            prism([tip] + [(ox + c * r * q, oy + s * r * q) for c, s in arc], put, (lift + d0, lift + d1), mat, bevel)

        wedge(0.95, 0.0, 0.018, p["crust"])
        wedge(0.90, 0.016, 0.024, p["sauce"])
        wedge(0.855, 0.020, 0.034, p["cheese"], 0.004)
        rim = [Vector(put(ox + c * r * 0.945, oy + s * r * 0.945, lift + 0.024)) for c, s in arc]
        tube(rim, [r * (0.062 + 0.010 * math.sin(k * 2.7 + i * 1.3)) for i in range(11)], p["crust"], 10)
        for i in (2, 7):
            c, s = arc[(i + k) % 11]
            kit.ball(put(ox + c * r * 0.955, oy + s * r * 0.955, lift + 0.056), r * 0.045, p["char"], (1, 0.7, 0.35), 10)
        flip = 1 if k % 2 == 0 else -1
        for q, turn in ((0.74, 0.30 * flip), (0.36, 0.10 * flip)):
            c, s = math.cos(mid + turn * 0.8), math.sin(mid + turn * 0.8)
            m = put(ox + c * r * q, oy + s * r * q, lift + 0.032)
            lathe([(0.0, 0.009), (r * 0.075, 0.008), (r * 0.098, 0.013), (r * 0.104, 0.006), (r * 0.10, 0.0)], m, (0, 0, -1),
                  p["salami"], 20)
        if k % 2 == 0:
            c, s = math.cos(mid - 0.2), math.sin(mid - 0.2)
            m = put(ox + c * r * 0.50, oy + s * r * 0.50, lift + 0.033)
            kit.ball(m, r * 0.075, p["milk"], (1.2, 0.9, 0.14), 12)
        else:
            t = mid + 0.16
            c, s = math.cos(t) * r * 0.54, math.sin(t) * r * 0.54
            lean = t + 1.0
            leaf = [(0.0, 0.0), (0.05, 0.035), (0.11, 0.045), (0.17, 0.03), (0.215, 0.0), (0.17, -0.03), (0.11, -0.045), (0.05, -0.035)]
            prism([(ox + c + (a * math.cos(lean) - b * math.sin(lean)) * r, oy + s + (a * math.sin(lean) + b * math.cos(lean)) * r)
                   for a, b in leaf], put, (lift + 0.034, lift + 0.042), p["basil"], 0.003)


def ribbon(p, x, y, w, h, lift):
    """A banner with folded tails that carries the second word."""
    put = at(x, y)

    def wave(u):
        return -0.10 * (u / w) ** 2

    n = 24
    top = [(-w + 2 * w * i / n, h / 2 + wave(-w + 2 * w * i / n)) for i in range(n + 1)]
    low = [(u, v - h) for u, v in reversed(top)]
    for s in (1, -1):
        drop = wave(w) - 0.075
        tail = [(s * (w - 0.17), h / 2 + drop), (s * (w + 0.24), h / 2 + drop - 0.03), (s * (w + 0.12), drop - 0.03),
                (s * (w + 0.24), -h / 2 + drop - 0.03), (s * (w - 0.17), -h / 2 + drop)]
        prism(tail, put, (lift, lift + 0.014), p["red"], 0.003)
        fold = [(s * (w - 0.17), -h / 2 + drop), (s * w, -h / 2 + wave(w)), (s * (w - 0.17), -h / 2 + wave(w - 0.17))]
        prism(fold, put, (lift + 0.012, lift + 0.02), p["deep"])
    prism(top + low, put, (lift + 0.018, lift + 0.036), p["red"], 0.003)
    for edge in (0.042, h - 0.042):
        tube([put(u, v - edge, lift + 0.037) for u, v in top[1:-1]], 0.0065, p["gold"], 6)
    return lambda u, v, d: put(u, v + wave(u) - 0.002, lift + 0.036 + d)


def lamp(p, x, y):
    """A swan-neck lamp that washes the board."""
    lathe([(0.0, 0.0), (0.06, 0.0), (0.06, 0.012), (0.03, 0.026), (0.0, 0.026)], (x, y, 0.0), (0, 0, -1), p["iron"], 24)
    arm = curve([(x, y, -0.01), (x, y + 0.03, -0.16), (x, y + 0.07, -0.36), (x, y + 0.03, -0.52), (x, y - 0.06, -0.58)], 8)
    tube(arm, 0.0125, p["iron"], 10)
    aim = Vector((0, -0.86, 0.5)).normalized()
    top = arm[-1] - aim * 0.02
    lathe([(0.0, 0.0), (0.03, 0.0), (0.034, 0.05), (0.05, 0.075), (0.115, 0.125), (0.13, 0.16), (0.126, 0.162), (0.108, 0.13),
           (0.045, 0.085), (0.0, 0.08)], top, aim, p["shade"], 32, 50)
    lathe([(0.0, 0.085), (0.02, 0.09), (0.038, 0.115), (0.034, 0.138), (0.015, 0.152), (0.0, 0.153)], top, aim, p["bulb"], 18, 60)


def sign(font):
    p = paints()
    put = at(0, MIDDLE)
    prism(board_outline(0.045), put, (0.0, 0.045), p["gold"], 0.012)
    prism(board_outline(), put, (0.03, 0.062), p["green"], 0.006)
    line = board_outline(-0.085)
    tube([put(u, v, 0.062) for u, v in line], 0.0085, p["gold"], 6, closed=True)

    pizza(p, 2.36, MIDDLE, 0.60, 0.060)
    script = at(-0.42, MIDDLE + 0.185)
    # A dark drop shade first, then the raised cream letters.
    lettering("Luigi's", 1.3, lambda u, v, d: script(u + 0.032, v - 0.034, 0.0635 + d), p["deep"], font, fit=2.9)
    raised("Luigi's", 1.3, script, p["cream"], p["red"], font, 0.064, 0.042, fit=2.9)
    on_banner = ribbon(p, -0.42, MIDDLE - 0.435, 1.22, 0.33, 0.064)
    lettering("PIZZA", 0.25, on_banner, p["cream"], bold=0.008, spacing=1.7, fit=1.22, depth=0.006)
    for u in (-0.86, 0.86):
        star(p, on_banner, u)
    # Italian colours fly from the board's far end.
    for k, mat in enumerate((p["flag"], p["white"], p["red"])):
        flag = [(2.38 + 0.17 * k + 0.17 * i / 4, 0.0) for i in range(5)]
        wave = [0.018 * math.sin((u - 2.38) * 11) for u, _ in flag]
        verts = [put(u, v0 + w, 0.075 + 0.010 * math.sin((u - 2.38) * 13)) for v0 in (0.24, -0.06) for (u, _), w in zip(flag, wave)]
        faces = [(i, i + 5, i + 6, i + 1) for i in range(4)]
        kit.add("flag", verts, faces, mat, 60)
        cloth = kit.bpy.context.scene.objects[-1]
        if cloth.data.polygons[0].normal.z > 0:
            cloth.data.flip_normals()
    tube([put(2.375, 0.30, 0.076), put(2.375, -0.33, 0.076)], 0.011, p["gold"], 10)
    kit.ball(put(2.375, 0.315, 0.076), 0.022, p["gold"])

    # The fascia below fits between the flower boxes of the outer windows.
    box((-4.62, 2.76, -0.055), (4.62, 3.24, 0.0), p["green"], 0.006)
    for y in (2.79, 3.21):
        box((-4.62, y - 0.018, -0.075), (4.62, y + 0.018, -0.05), p["gold"], 0.007)
    for x in (-4.62, 4.62):
        box((x - 0.03, 2.745, -0.085), (x + 0.03, 3.255, 0.0), p["gold"], 0.01)
    words = ("WOOD-FIRED OVEN", "FRESH PASTA", "ESPRESSO BAR")
    for x, text, wide in zip((3.05, -0.18, -3.2), words, (2.55, 1.95, 2.1)):
        lettering(text, 0.205, lambda u, v, d, x=x: (x - u, 3.0 + v, -0.0562 - d), p["cream"], bold=0.004, spacing=1.25, fit=wide,
                  depth=0.010)
    for x in (1.33, -1.63):
        star(p, lambda u, v, d, x=x: (x - u, 3.0 + v, -0.0562 - d), 0.0, 0.07)
    for x in (-1.9, 0.0, 1.9):
        lamp(p, x, 4.93)


def star(p, place, u, r=0.05):
    pts = []
    for k in range(10):
        q = r if k % 2 == 0 else r * 0.42
        t = math.tau * k / 10
        pts.append((u + math.sin(t) * q, math.cos(t) * q))
    prism(pts, place, (0.0, 0.007), p["gold"], 0.0)


def main():
    kit.reset()
    sign(Path(sys.argv[1]).resolve())
    if "--preview" in sys.argv:
        kit.preview(Path(sys.argv[sys.argv.index("--preview") + 1]).resolve(),
                    [(0, 1.7, -8.0), (5.5, 1.7, -6.0), (1.9, 3.2, -2.6), (-1.5, 3.4, -3.2)],
                    [(0, 3.9, 0), (0, 3.8, 0), (1.6, 4.05, 0), (-0.6, 4.0, 0)])
    else:
        kit.export(Path("assets/embassy-pizzeria-sign.glb"), "embassy-pizzeria-sign")


if __name__ == "__main__":
    main()
