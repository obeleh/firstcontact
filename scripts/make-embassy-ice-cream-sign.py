#!/usr/bin/env python3
"""Makes the sign over Scoop & Swirl at the Embassy: assets/embassy-ice-cream-sign.glb.

    pip install bpy numpy
    python3 scripts/make-embassy-ice-cream-sign.py SLAB.ttf SCRIPT.ttf [--preview FILE]

Run it from the repository root. The bundled sign used Alfa Slab One and
Lobster (both SIL Open Font License). It is cut to the measure of its
neighbour's, make-embassy-brew-sign.py. The origin is on the wall face under
the middle of the sign, at pavement level; it faces -z, and the map turns it.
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
ball, lettering, prism, tube = kit.ball, kit.lettering, kit.prism, kit.tube
MIDDLE = 3.80


def emblem(p, x, y, r, lift):
    """A waffle cone with three scoops, a cherry and a run of sauce."""
    put = at(x, y)
    lift = disc(put, r, lift, p["gold"], p["cream"], p["berry"])
    flat = lambda u, v, d: put(u * r, v * r, lift + d)  # noqa: E731
    prism([(0.0, -0.76), (0.30, -0.06), (-0.30, -0.06)], flat, (0.0, 0.050), p["wafer"], 0.010)
    for k in range(-2, 3):
        for s in (-1, 1):
            a, b = (k * 0.115, -0.09), (k * 0.115 + s * 0.30, -0.80)
            pts = [(a[0] + (b[0] - a[0]) * t / 20, a[1] + (b[1] - a[1]) * t / 20) for t in range(21)]
            pts = [q for q in pts if abs(q[0]) < 0.30 * (q[1] + 0.76) / 0.70 - 0.015]
            if len(pts) > 1:
                tube([flat(u, v, 0.051) for u, v in pts], 0.013 * r, p["crust"], 6)
    for u, v, q, c in ((-0.19, 0.08, 0.24, "pink"), (0.19, 0.08, 0.24, "mint"), (0.0, 0.36, 0.25, "white")):
        ball(flat(u, v, 0.030), q * r, p[c], (1.0, 0.96, 0.42), 28)
        for k in range(7):
            t = math.radians(200 + k * 23.3)
            ball(flat(u + math.cos(t) * q * 0.93, v + math.sin(t) * q * 0.80, 0.036), q * r * (0.26 + 0.05 * (k % 2)), p[c], (1.0, 0.85, 0.7), 12)
    prism([(-0.33, -0.10), (0.33, -0.10), (0.33, -0.03), (-0.33, -0.03)], flat, (0.0, 0.076), p["crust"], 0.010)
    ball(flat(0.0, 0.55, 0.036), 0.10 * r, p["sauce"], (1.7, 0.75, 0.7), 18)
    for u, v in ((-0.13, 0.49), (0.0, 0.45), (0.13, 0.50)):
        tube([flat(u, 0.56, 0.060), flat(u * 1.1, v, 0.074), flat(u * 1.15, v - 0.07, 0.080)], 0.035 * r, p["sauce"], 8)
    ball(flat(0.0, 0.68, 0.045), 0.085 * r, p["red"], (1, 1, 1), 18)
    tube([flat(0.0, 0.74, 0.045), flat(0.04, 0.82, 0.048), flat(0.11, 0.86, 0.046)], 0.014 * r, p["sauce"], 6)


def main():
    kit.reset()
    slab, script = (Path(a).resolve() for a in sys.argv[1:3])
    m = kit.material
    p = signs.paints()
    p.update(berry=m("Raspberry", 0x9C2048, 0.1, 0.34), wine=m("Deep wine", 0x4A0C1E, 0.08, 0.45), pink=m("Strawberry", 0xF08AA0, 0.02, 0.40), mint=m("Mint", 0x9AD2BC, 0.02, 0.40),
             wafer=m("Waffle", 0xDCA05C, 0.0, 0.6), crust=m("Waffle rim", 0xB87434, 0.0, 0.6), sauce=m("Chocolate sauce", 0x3A1A10, 0.02, 0.28), shade=m("Lamp wine", 0x5A1228, 0.2, 0.34))
    put = at(0, MIDDLE)
    signs.board(signs.scooped(3.64, 0.47, 0.09), put, p["berry"], p["gold"], 0.06)
    emblem(p, 2.86, MIDDLE + 0.02, 0.56, 0.058)
    lean = lambda u, v: at(u, MIDDLE + v)  # noqa: E731
    slope = lambda put: lambda u, v, d: put(u + 0.16 * v, v, d)  # noqa: E731
    for text, x, face, fit, size, font in (("Scoop", 1.02, "white", 2.35, 0.96, slab), ("&", -0.48, "gold", 0.60, 1.0, script), ("Swirl", -2.02, "mint", 2.20, 0.96, slab)):
        word = slope(lean(x, 0.10))
        lettering(text, size, lambda u, v, d, w=word: w(u + 0.024, v - 0.026, 0.0635 + d), p["wine"], font, fit=fit)
        raised(text, size, word, p[face], p["wine"], font, 0.063, 0.040, fit=fit)
    lettering("GELATO  +  SUNDAES", 0.135, lambda u, v, d: at(-0.52, MIDDLE - 0.35)(u, v, 0.063 + d), p["cream"], slab, spacing=1.25, fit=2.6, depth=0.006)
    for s, x in ((1, 1.0), (-1, -2.04)):
        path = [put(-x - s * 0.95 * i / 16, -0.35 + 0.012 * math.sin(i * 0.4), 0.066) for i in range(17)]
        tube(path, [0.013 * (1 - i / 17) + 0.002 for i in range(17)], p["mint"], 8)
    for x in (-2.4, 0.0, 2.4):
        lamp(p, x, 4.60)
    if "--preview" in sys.argv:
        kit.preview(Path(sys.argv[sys.argv.index("--preview") + 1]).resolve(), [(0.6, 3.4, -8.5)], [(0, 3.9, 0)])
    else:
        kit.export(Path("assets/embassy-ice-cream-sign.glb"), "embassy-ice-cream-sign")


if __name__ == "__main__":
    main()
