#!/usr/bin/env python3
"""Makes the sign over Brew & Chew at the Embassy: assets/embassy-brew-sign.glb.

    pip install bpy numpy
    python3 scripts/make-embassy-brew-sign.py SLAB.ttf SCRIPT.ttf [--preview FILE]

Run it from the repository root. The bundled sign used Alfa Slab One and
Lobster (both SIL Open Font License). It shares the parts of the other shops'
signs. The origin is on the wall face under the middle of the sign, at
pavement level; it faces -z, and the map turns it round.
"""

import importlib.util
import math
import sys
from pathlib import Path

HERE = Path(__file__).parent
sys.path.insert(0, str(HERE))
spec = importlib.util.spec_from_file_location("signs", HERE / "make-embassy-shop-signs.py")
signs = importlib.util.module_from_spec(spec)
spec.loader.exec_module(signs)
kit, at, raised, lamp, disc = signs.kit, signs.at, signs.raised, signs.lamp, signs.disc
ball, curve, lathe, lettering, prism, tube = kit.ball, kit.curve, kit.lathe, kit.lettering, kit.prism, kit.tube
MIDDLE = 3.80


def rounded_slab(u0, v0, u1, v1, r, n=6):
    out = []
    for cu, cv, a0 in ((u1 - r, v1 - r, 0), (u0 + r, v1 - r, 90), (u0 + r, v0 + r, 180), (u1 - r, v0 + r, 270)):
        out += [(cu + r * math.cos(math.radians(a0 + 90 * i / n)), cv + r * math.sin(math.radians(a0 + 90 * i / n))) for i in range(n + 1)]
    return out


def emblem(p, x, y, r, lift):
    """A steaming cup standing on a filled sandwich."""
    put = at(x, y)
    lift = disc(put, r, lift, p["gold"], p["cream"], p["green"])
    flat = lambda u, v, d: put(u * r, v * r, lift + d)  # noqa: E731
    # The cup, with its band, coffee and handle.
    prism([(-0.25, -0.12), (0.25, -0.12), (0.36, 0.36), (-0.36, 0.36)], flat, (0.0, 0.045), p["white"], 0.008)
    prism([(-0.285, 0.02), (0.285, 0.02), (0.327, 0.21), (-0.327, 0.21)], flat, (0.044, 0.052), p["green"], 0.002)
    prism(rounded_slab(-0.40, 0.33, 0.40, 0.42, 0.04), flat, (0.0, 0.058), p["coffee"], 0.006)
    tube(curve([flat(0.31, 0.27, 0.02), flat(0.50, 0.27, 0.025), flat(0.53, 0.10, 0.025), flat(0.29, 0.02, 0.02)], 8), 0.040 * r, p["white"], 10)
    for s in (-1, 0, 1):
        tube(curve([flat(s * 0.17 + 0.05 * math.sin(k * 1.7), 0.48 + k * 0.075, 0.018) for k in range(5)], 6),
             [0.026 * r * math.sin(math.pi * (i + 0.7) / 25.4) + 0.002 for i in range(25)], p["coffee"], 8)
    # The sandwich: bun, lettuce, tomato and cheese, bun.
    prism(rounded_slab(-0.60, -0.62, 0.60, -0.45, 0.07), flat, (0.0, 0.052), p["crust"], 0.014)
    prism(rounded_slab(-0.63, -0.46, 0.63, -0.405, 0.02), flat, (0.0, 0.060), p["yellow"], 0.004)
    for k in range(5):
        prism(rounded_slab(-0.57 + k * 0.235, -0.41, -0.37 + k * 0.235, -0.35, 0.025), flat, (0.0, 0.062), p["red"], 0.004)
    wave = [(-0.66 + 1.32 * i / 44, -0.33 + 0.028 * math.sin(i * 1.25)) for i in range(45)]
    tube([flat(u, v, 0.045) for u, v in wave], 0.036 * r, p["lettuce"], 8)
    top = [(0.62 * math.cos(math.pi * i / 24), -0.30 + 0.20 * math.sin(math.pi * i / 24) ** 0.6) for i in range(25)]
    prism(top, flat, (0.0, 0.056), p["crust"], 0.018)
    for k in range(9):
        ball(flat(-0.44 + k * 0.11, -0.17 + 0.035 * math.sin(k * 2.4), 0.056), 0.020 * r, p["cream"], (1.5, 0.8, 0.5), 8)


def main():
    kit.reset()
    slab, script = (Path(a).resolve() for a in sys.argv[1:3])
    m = kit.material
    p = signs.paints()
    p.update(green=m("Brew green", 0x0C5A34, 0.1, 0.34), forest=m("Deep brew green", 0x06321D, 0.08, 0.45), yellow=m("Mustard yellow", 0xF2BE22, 0.04, 0.34),
             coffee=m("Roast brown", 0x4A2A18, 0.05, 0.45), lettuce=m("Lettuce", 0x6FA834, 0.0, 0.5), shade=m("Lamp green", 0x0B3D26, 0.2, 0.34))
    put = at(0, MIDDLE)
    signs.board(signs.scooped(3.64, 0.47, 0.09), put, p["green"], p["gold"], 0.06)
    emblem(p, 2.78, MIDDLE + 0.02, 0.56, 0.058)
    lean = lambda u, v: at(u, MIDDLE + v)  # noqa: E731
    slope = lambda put: lambda u, v, d: put(u + 0.16 * v, v, d)  # noqa: E731
    for text, x, face, fit, size, font in (("Brew", 0.98, "white", 2.25, 1.02, slab), ("&", -0.50, "gold", 0.62, 1.0, script), ("Chew", -2.02, "yellow", 2.35, 1.02, slab)):
        word = slope(lean(x, 0.10))
        lettering(text, size, lambda u, v, d, w=word: w(u + 0.024, v - 0.026, 0.0635 + d), p["forest"], font, fit=fit)
        raised(text, size, word, p[face], p["forest"], font, 0.063, 0.040, fit=fit)
    # A swash under the name, thick to thin, and the trade along it.
    lettering("SANDWICHES  +  COFFEE", 0.135, lambda u, v, d: at(-0.52, MIDDLE - 0.35)(u, v, 0.063 + d), p["cream"], slab, spacing=1.25, fit=2.6, depth=0.006)
    for s, x in ((1, 1.0), (-1, -2.04)):
        path = [put(-x - s * 0.95 * i / 16, -0.35 + 0.012 * math.sin(i * 0.4), 0.066) for i in range(17)]
        tube(path, [0.013 * (1 - i / 17) + 0.002 for i in range(17)], p["yellow"], 8)
    for x in (-2.4, 0.0, 2.4):
        lamp(p, x, 4.60)
    if "--preview" in sys.argv:
        kit.preview(Path(sys.argv[sys.argv.index("--preview") + 1]).resolve(), [(0.6, 3.4, -8.5)], [(0, 3.9, 0)])
    else:
        kit.export(Path("assets/embassy-brew-sign.glb"), "embassy-brew-sign")


if __name__ == "__main__":
    main()
