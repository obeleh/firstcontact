#!/usr/bin/env python3
"""The Embassy's yellow city car: assets/embassy-taxi.glb.

    python3 scripts/make-embassy-taxi.py   (numpy and pillow; from the repository root)

A small round car of no make: a lofted body, a domed
cabin with a tall hatch, lamps that follow the skin and finned wheels. The nose
points to -z, the origin lies on the road between the wheels. In metres.
"""

import importlib.util
import io
import math
from pathlib import Path

import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("classic", HERE / "make-embassy-classic-car.py")
base = importlib.util.module_from_spec(spec)
spec.loader.exec_module(base)
kit, V, Y, rot, curve, turned = base.kit, base.V, base.Y, base.rot, base.curve, base.turned
meet, piece, band = base.meet, base.piece, base.band
kit.OUT = HERE.parent / "assets" / "embassy-taxi.glb"
kit.MATERIALS = {
    "paint": (None, 0.1, 0.22, None), "chrome": (None, 1.0, 0.16, None), "dark": (None, 0, 0.6, None), "rubber": (None, 0, 0.85, None), "alloy": (None, 0.85, 0.32, None),
    "seat": (None, 0, 0.75, None), "lens": (None, 0.1, 0.08, None), "window": ("window", 0.0, 0.04, None, True),
}
YELLOW, CHROME, DARK, WHITE = (0.93, 0.63, 0.06), (0.86, 0.87, 0.88), (0.035, 0.036, 0.04), (0.93, 0.94, 0.95)
FRONT, REAR, TRACK, TYRE, ARCH = -1.17, 1.15, 0.715, 0.310, 0.352
NOSE, TAIL = -1.82, 1.81

top = curve((-1.82, .60), (-1.775, .735), (-1.68, .815), (-1.5, .885), (-1.2, .950), (-.9, .985), (-.4, 1.0), (.6, 1.0), (1.2, .985), (1.55, .955), (1.70, .885), (1.775, .775), (1.81, .62))
low = curve((-1.82, .45), (-1.79, .32), (-1.70, .235), (-1.5, .20), (-.8, .185), (.8, .185), (1.5, .215), (1.70, .27), (1.78, .36), (1.81, .48))
wide = curve((-1.8, .775), (-1.17, .825), (-.3, .805), (.4, .812), (1.15, .838), (1.8, .79))
roof = curve((-.98, .93), (-.80, 1.045), (-.55, 1.205), (-.30, 1.345), (-.05, 1.435), (.25, 1.488), (.6, 1.505), (1.0, 1.485), (1.30, 1.430), (1.45, 1.345), (1.58, 1.175), (1.69, .97), (1.74, .86))


def half(z):
    t = np.where(z < 0, z / NOSE, z / TAIL)
    return wide(z) * (1 - np.clip(t, 0, 1) ** 7.5) ** (1 / 2.5)


def body(z, a):
    w, t, b = half(z), top(z), low(z)
    waist = b + (t - b) * 0.50
    c, s = np.abs(np.cos(a)), np.sin(a)
    x = w * c ** (2 / 3.1)
    y = np.where(s > 0, waist + (t - waist) * np.abs(s) ** (2 / 2.9), waist - (waist - b) * np.abs(s) ** (2 / 3.6))
    # A shoulder line under the windows, a hollow below it, and lips round the wheels.
    x = x + 0.010 * np.exp(-((y - 0.86) / 0.035) ** 2) * c - 0.012 * np.exp(-((y - 0.50) / 0.13) ** 2) * np.exp(-(z / 0.62) ** 4) * c - 0.045 * np.clip((0.33 - y) / 0.15, 0, 1) ** 2
    for q in (FRONT, REAR):
        x = x + 0.022 * np.exp(-((np.hypot(z - q, y - TYRE) - ARCH - 0.01) / 0.055) ** 2) * c * (np.abs(z - q) < 0.6)
    return np.maximum(x, 0), y


for name in ("top", "low", "wide", "roof", "half", "body", "NOSE", "TAIL"):
    setattr(base, name, globals()[name])


def cabin():
    zs = 0.38 - 1.36 * np.cos(np.linspace(0, math.pi, 124))
    zs = zs[(zs > -0.975) & (zs < 1.735)]
    an = np.radians(np.linspace(0, 90, 60))
    P = np.zeros((len(zs), len(an), 3))
    for i, z in enumerate(zs):
        t = np.clip((z - 0.38) / 1.36, -1, 1)
        w = 0.735 * (1 - abs(t) ** (3.6 if t < 0 else 8.0)) ** (1 / 2.4)
        h = roof(z) - 0.86
        y = 0.86 + h * np.sin(an) ** (2 / 2.9)
        P[i] = np.stack([w * np.cos(an) ** (2 / 3.3) * (1 - 0.20 * np.clip((y - 0.95) / 0.55, 0, 1) ** 1.2), y, np.full(len(an), z)], 1)
    s = base.Skin.grid(P)
    s.N *= np.sign(np.sum(s.N * (s.P - V(0, 0.7, 0.38)), 1))[:, None]
    return s


def breadth(y, z):
    """Half the cabin's width at a height."""
    t = np.clip((z - 0.38) / 1.36, -1, 1)
    w = 0.735 * (1 - np.abs(t) ** np.where(t < 0, 3.6, 8.0)) ** (1 / 2.4)
    sine = np.clip((y - 0.86) / np.maximum(roof(z) - 0.86, 1e-3), 0, 1) ** 1.45
    return w * np.sqrt(1 - sine**2) ** (2 / 3.3) * (1 - 0.20 * np.clip((y - 0.95) / 0.55, 0, 1) ** 1.2)


POST = 0.095  # between the windscreen and the door's window, with their frames


def side_of_screen(y):
    return 0.580 - 0.47 * (y - 1.0)


def behind_screen():
    """Where the door's window starts at each height: the post before it is as
    wide at the roof as at its foot."""
    q = np.linspace(-0.97, 0.5, 3000)
    heights, starts = np.linspace(0.95, 1.42, 48), []
    for y in heights:
        x = np.where(roof(q) > y, breadth(np.full_like(q, y), q), 0)
        i = int(np.argmax(x > side_of_screen(y)))
        far = np.concatenate([[0], np.cumsum(np.hypot(np.diff(q[i:]), np.diff(x[i:])))])
        starts.append(q[i:][int(np.argmax(far > POST))])
    return heights, np.array(starts)


def even(f):
    """The region `f` measured in metres along the cabin, so a frame round it
    is as wide where the glass lies flat as where it stands."""
    def g(x, y, q):
        e, v = 1e-4, f(x, y, q)
        n = np.stack([np.ones_like(y), -(breadth(y + e, q) - breadth(y - e, q)) / (2 * e), -(breadth(y, q + e) - breadth(y, q - e)) / (2 * e)])
        n = np.nan_to_num(n, posinf=1e6, neginf=-1e6)
        n /= np.linalg.norm(n, axis=0)
        d = np.stack([f(x + e, y, q) - f(x - e, y, q), f(x, y + e, q) - f(x, y - e, q), f(x, y, q + e) - f(x, y, q - e)]) / (2 * e)
        d = np.where(np.abs(d).max(0) > 5, 0, d)  # the edge of where f is defined
        along = np.linalg.norm(d - n * (d * n).sum(0), axis=0)
        return np.where(v < 0.99, v / np.clip(along, 0.25, 1.2), v)
    return g


def wheel(z, x, zz):
    s = 1 if x > 0 else -1
    c, R = V(x, TYRE, zz), rot(s * math.pi / 2)
    w = 0.092
    turned(z, "rubber", [(0.205, w * 0.72), (0.216, w * 0.90), (0.232, w), (0.272, w), (0.296, w * 0.88), (0.308, w * 0.55), (0.310, w * 0.3), (0.310, -w * 0.3), (0.308, -w * 0.55), (0.296, -w * 0.9), (0.2, -w)][::-1], c, R, (0.045, 0.045, 0.048), 48)
    for t in (-0.034, 0.0, 0.034):
        turned(z, "dark", [(0.3112, t - 0.004), (0.3112, t + 0.004)], c, R, (0.01, 0.01, 0.011), 48)
    turned(z, "alloy", [(0.198, 0.0), (0.199, 0.050), (0.208, 0.070), (0.217, 0.076), (0.219, 0.068), (0.206, 0.062)], c, R, (0.72, 0.73, 0.74), 48)
    turned(z, "dark", [(0.20, 0.012), (0.0, 0.012)], c, R, (0.03, 0.03, 0.032), 36)
    turned(z, "alloy", [(0.135, 0.020), (0.135, 0.026), (0.05, 0.026)], c, R, (0.33, 0.33, 0.33), 36)  # the brake
    for k in range(26):  # fins
        a = math.tau * k / 26
        r, q = V(math.cos(a), math.sin(a), 0), V(-math.sin(a), math.cos(a), 0)
        pts = [c + R @ (r * 0.050 + V(0, 0, 0.060)), c + R @ (r * 0.125 + q * 0.004 + V(0, 0, 0.066)), c + R @ (r * 0.204 + q * 0.010 + V(0, 0, 0.064))]
        z.tube("alloy", pts, [0.0048, 0.0070, 0.0088], (0.78, 0.79, 0.80), 6)
    turned(z, "alloy", [(0.058, 0.030), (0.058, 0.066), (0.050, 0.073), (0.0, 0.076)], c, R, (0.62, 0.63, 0.64), 28)
    turned(z, "dark", [(0.034, 0.074), (0.034, 0.079), (0.0, 0.080)], c, R, DARK, 24)


def main():
    skin = base.hull(76, 56)
    front, back = skin.P[:, 2] < -1.0, skin.P[:, 2] > 1.0

    def along(points, sign, key):
        i = np.argmin(np.sum((skin.P[key][:, :2] - np.array([abs(points[0]), points[1]])) ** 2, 1))
        q, n = skin.P[key][i], skin.N[key][i]
        d = V(abs(points[0]) - q[0], points[1] - q[1], 0)
        q = q + d - V(0, 0, (n @ d) / n[2])  # slide along the skin to the exact spot
        m = V(1 if points[0] >= 0 else -1, 1, 1)
        return q * m, n * m

    def flank(y, q):
        a = np.radians(np.linspace(-80, 85, 400))
        x, h = body(np.full(400, q), a)
        k = np.argsort(h)
        return float(np.interp(y, h[k], x[k]))

    z = kit.Zone("city car body")
    arch = lambda zz, r: lambda x, y, q: np.where(x > 0.30, np.hypot(q - zz, y - TYRE) - r, 1.0)  # noqa: E731
    well = lambda x, y, q: np.where(y > 0.84, base.rounded(x, q, 0, 0.36, 0.63, 1.18, 0.30), 1.0)  # noqa: E731
    shell = skin
    for f in (arch(FRONT, ARCH), arch(REAR, ARCH), well):
        shell = shell.cut(f)
    # The sills and the skirt under the hatch are bare black plastic.
    skirt = lambda x, y, q: np.where(q > 1.35, y - (0.335 + 0.10 * np.clip((x - 0.50) / 0.2, 0, 1) * -1), y - 0.235)  # noqa: E731
    shell.cut(skirt).both(z, "paint", YELLOW)
    shell.cut(lambda *p: -skirt(*p)).both(z, "dark", (0.055, 0.056, 0.06))
    for zz in (FRONT, REAR):
        for s in (-1, 1):
            an = np.linspace(-0.36, math.pi + 0.36, 32)
            lip = [V(s * (flank(TYRE + ARCH * math.sin(a), zz + ARCH * math.cos(a)) - 0.004), TYRE + ARCH * math.sin(a), zz + ARCH * math.cos(a)) for a in an]
            z.tube("paint", lip, 0.007, YELLOW, 6)
            deep = [V(s * 0.45, p[1], p[2]) for p in lip]
            n, hub = len(lip), V(0, TYRE, zz)
            z._closed("dark", lip + deep, [(hub - p * V(0, 1, 1)) / np.linalg.norm(hub - p * V(0, 1, 1)) for p in lip + deep], DARK, [t for i in range(n - 1) for t in ((i, i + 1, i + n), (i + 1, i + n + 1, i + n))])
            z._closed("dark", [V(s * 0.45, TYRE, zz)] + deep, [V(s, 0, 0)] * (n + 1), DARK, [(0, i, i + 1) for i in range(1, n)])
    z.box("dark", (0, 0.225, 0), (1.0, 0.03, 2.6), DARK)

    layers = []

    def patch(fs, mat, col, d=0.0025, on=skin):
        """A piece of the skin where every one of `fs` is negative, laid just over the paint."""
        fs = fs if isinstance(fs, list) else [fs]
        layers.append(mat)  # each lies a hair above the last, so none share a surface
        piece(on, fs).shift(d + 0.00003 * len(layers)).both(z, mat, col)

    nose = lambda f: lambda x, y, q: np.where(q < -1.05, f(x, y, q), 1.0)  # noqa: E731
    tail = lambda f: lambda x, y, q: np.where(q > 1.2, f(x, y, q), 1.0)  # noqa: E731
    side = lambda f: lambda x, y, q: np.where((x > 0.45) & (np.abs(q) < 1.7), f(x, y, q), 1.0)  # noqa: E731
    # The seam of the bonnet runs across the nose, over the lamps and back to the screen.
    seam = lambda q: 0.742 + 0.155 * np.clip((q + 1.80) / 0.95, 0, 1) ** 0.75  # noqa: E731
    patch([lambda x, y, q: q + 1.0, *band(lambda x, y, q: y - seam(q), 0.0032)], "dark", DARK, 0.0010)
    # Lamps: an oval eye below the seam with a ring of light, its brow on the bonnet, a round one under it.
    eye = lambda x, y, q: (np.sqrt(((x - 0.605) / 0.104) ** 2 + ((y - 0.728) / 0.088) ** 2) - 1) * 0.10  # noqa: E731
    under = lambda x, y, q: y - (seam(q) - 0.008)  # noqa: E731
    patch([nose(eye), under], "lens", (0.05, 0.055, 0.065), 0.003)
    patch([nose(eye), lambda *p: -eye(*p) - 0.016, under], "lens", WHITE, 0.0055)
    patch([nose(eye), lambda *p: -eye(*p) - 0.013, lambda x, y, q: seam(q) + 0.012 - y], "lens", WHITE, 0.004)
    small = lambda x, y, q: np.hypot(x - 0.605, (y - 0.525) * 1.08) - 0.068  # noqa: E731
    patch(nose(small), "lens", (0.10, 0.11, 0.12), 0.003)
    patch([nose(small), lambda *p: -small(*p) - 0.018], "lens", WHITE, 0.0055)
    for s in (-1, 1):
        for x in (0.570, 0.638):
            q, n = along((s * x, 0.705), s, front)
            turned(z, "chrome", [(0.024, -0.004), (0.026, 0.003), (0.020, 0.006), (0.0, 0.0055)], q + n * 0.004, rot(math.atan2(n[0], n[2])), (0.55, 0.60, 0.68), 20)
    # The slot, the bright whiskers and a plain round badge between them.
    patch(nose(lambda x, y, q: base.rounded(x, y, 0, 0.628, 0.30, 0.017, 0.012)), "dark", DARK)
    for y in (0.676, 0.692):
        patch([nose(lambda x, y, q: x - 0.33), *band(lambda x, y, q, h=y: y - h, 0.0035)], "chrome", CHROME, 0.004)
    q, n = along((0, 0.684), 1, front)
    turned(z, "chrome", [(0.052, -0.012), (0.056, 0.004), (0.050, 0.012), (0.046, 0.009)], q, rot(math.pi), CHROME, 36)
    turned(z, "lens", [(0.047, 0.009), (0.0, 0.011)], q, rot(math.pi), (0.06, 0.065, 0.075), 32)
    # The lower grille: a dark band full of studs, and a slash at each end.
    mouth = lambda x, y, q: base.rounded(x, y, 0, 0.375 + 0.02 * (x / 0.5) ** 2, 0.52 - 0.35 * np.clip(0.42 - y, 0, 1), 0.052, 0.022)  # noqa: E731
    patch(nose(mouth), "dark", DARK)
    for j in range(5):
        for i in range(-23, 24):
            x, y = (i + 0.5 * (j % 2)) * 0.0215, 0.338 + j * 0.0185 + 0.02 * ((i * 0.0215) / 0.5) ** 2
            if mouth(abs(x), y, -1.8) < -0.009:
                q, n = along((x, y), 1, front)
                z.box("paint", q + n * 0.004, (0.011, 0.0085, 0.008), YELLOW, rot(math.atan2(-n[0], -n[2])), faces="xXyYz")
    patch(nose(lambda x, y, q: base.rounded(x + (y - 0.38) * 0.45, y, 0.655, 0.385, 0.027, 0.055, 0.018)), "dark", DARK)
    # Plates, with nothing on them that anybody drives under.
    z.box("lens", (0, 0.545, -1.832), (0.42, 0.095, 0.014), WHITE)
    z.box("lens", (0, 0.715, 1.822), (0.46, 0.105, 0.014), WHITE)
    glyph = {"C": ((-0.013, 0, 0.007, 0.052), (0.002, 0.023, 0.028, 0.007), (0.002, -0.023, 0.028, 0.007)), "A": ((-0.013, 0, 0.007, 0.052), (0.013, 0, 0.007, 0.052), (0, 0.023, 0.028, 0.007), (0, -0.002, 0.026, 0.006)),
             "B": ((-0.013, 0, 0.007, 0.052), (0.012, 0.012, 0.007, 0.018), (0.013, -0.012, 0.007, 0.018), (0, 0.023, 0.024, 0.007), (0, 0, 0.024, 0.006), (0, -0.023, 0.024, 0.007)),
             "7": ((0.012, 0, 0.007, 0.052), (0, 0.023, 0.030, 0.007))}
    for face, y, d in ((-1, 0.545, -1.8395), (1, 0.715, 1.8295)):
        for x, t in ((-0.125, "B"), (-0.080, "A"), (-0.005, "7"), (0.040, "7"), (0.115, "C")):
            for a, b, w, h in glyph[t]:
                z.box("dark", (face * (x + a), y + b, d), (w, h, 0.002), DARK)
    # Tail lamps, hatch, black skirt with its lamp, reflectors.
    lamp = lambda x, y, q: base.rounded(x, y, 0.655, 0.775, 0.066, 0.108, 0.050)  # noqa: E731
    patch(tail(lamp), "lens", (0.10, 0.012, 0.014), 0.004)
    patch([tail(lamp), lambda *p: lamp(*p) + 0.007, lambda *p: -lamp(*p) - 0.026], "lens", (0.62, 0.03, 0.03), 0.007)
    patch(tail(lambda x, y, q: base.rounded(x, y, 0.655, 0.775, 0.028, 0.012, 0.006)), "lens", (0.88, 0.86, 0.82), 0.007)
    patch([tail(lambda x, y, q: x - 0.60), *band(lambda x, y, q: y - 0.560, 0.0032)], "dark", DARK, 0.0010)
    patch([tail(lambda x, y, q: 0.56 - y), lambda x, y, q: y - 0.95, *band(lambda x, y, q: x - 0.572 - 0.02 * (y - 0.56), 0.0032)], "dark", DARK, 0.0010)
    q, n = along((0, 0.845), 1, back)
    turned(z, "chrome", [(0.036, -0.010), (0.040, 0.004), (0.034, 0.010), (0.0, 0.011)], q, rot(0, -math.asin(np.clip(n[1], -1, 1))), CHROME, 30)
    z.box("lens", (0, 0.300, along((0, 0.30), 1, back)[0][2] + 0.004), (0.16, 0.026, 0.014), (0.55, 0.03, 0.03))
    z.tube("chrome", [along((x, 0.905), 1, back)[0] + V(0, 0, 0.004) for x in np.linspace(-0.14, 0.14, 9)], 0.004, CHROME, 6)
    for s in (-1, 1):
        q, n = along((s * 0.60, 0.42), 1, back)
        z.box("lens", q + n * 0.003, (0.10, 0.022, 0.010), (0.5, 0.03, 0.03), rot(math.atan2(n[0], n[2])))
    # Flanks: doors and the bright line under the windows, which stays below the
    # cabin's foot at 0.86 and meets the seam of the bonnet.
    trim = lambda q: 0.846 + (seam(-1.02) - 0.846) * np.clip((-0.55 - q) / 0.47, 0, 1) ** 2  # noqa: E731
    edge = lambda q0, lean: [side(lambda x, y, q: 0.265 - y), lambda x, y, q: y - 0.955, *band(lambda x, y, q: q - q0 - lean * np.clip(0.55 - y, 0, 1) ** 2, 0.0032)]  # noqa: E731
    patch(edge(-0.70, 0.9), "dark", DARK, 0.0010)
    patch(edge(0.535, -0.5), "dark", DARK, 0.0010)
    patch([side(lambda x, y, q: -0.63 - q), lambda x, y, q: q - 0.495, *band(lambda x, y, q: y - 0.265, 0.0032)], "dark", DARK, 0.0010)
    patch([side(lambda x, y, q: -1.02 - q), lambda x, y, q: q - 1.50, *band(lambda x, y, q: y - trim(q), 0.0058)], "chrome", CHROME, 0.004)
    for s in (-1, 1):
        at = lambda y, q, d=0.0: V(s * (flank(y, q) + d), y, q)  # noqa: E731
        patch_box = at(0.806, 0.415, 0.002)
        z.soft("dark", patch_box, (0.012, 0.030, 0.120), 0.005, DARK, n=3)
        z.tube("chrome", [at(0.810, 0.365, 0.004), at(0.810, 0.380, 0.015), at(0.810, 0.450, 0.015), at(0.810, 0.465, 0.004)], 0.0055, CHROME, 6)
        # Mirrors on the corners of the doors.
        c = V(s * 0.835, 1.005, -0.565)
        z.soft("paint", c, (0.155, 0.120, 0.105), 0.050, YELLOW, rot(-s * 0.16), 7)
        z.soft("lens", c + V(0, 0, 0.049), (0.120, 0.088, 0.012), 0.005, (0.42, 0.47, 0.52), rot(-s * 0.16), 3)
        z.tube("dark", [V(s * 0.70, 0.940, -0.585), V(s * 0.79, 0.965, -0.570)], [0.020, 0.024], DARK, 10)
    # Wipers at the foot of the screen.
    for s, x in ((1, -0.05), (1, -0.56)):
        z.tube("dark", [V(x, 1.000, -0.915), V(x + 0.12, 1.040, -0.860), V(x + 0.46, 1.055, -0.800 - 0.05 * abs(x))], [0.009, 0.006, 0.005], DARK, 6)
    patch([side(lambda x, y, q: np.hypot(q - 1.12, y - 0.762) - 0.066), lambda x, y, q: 0.062 - np.hypot(q - 1.12, y - 0.762)], "dark", DARK, 0.0010)  # the fuel flap
    z.tube("chrome", [V(-0.45, 0.245, 1.45), V(-0.45, 0.245, 1.70)], 0.022, CHROME, 14, False)

    # The cabin: windows cut from the dome, black frames, a yellow roof.
    g = kit.Zone("city car cabin")
    dome = cabin()
    screen = lambda x, y, q: np.where(q < 0.25, meet(x - side_of_screen(y), 0.985 - y, y - 1.405), 1.0)  # noqa: E731
    line = lambda q: 1.400 - 0.16 * np.clip(q - 0.55, 0, 2) ** 1.5 - 0.02 * np.clip(-q, 0, 1)  # noqa: E731
    post = behind_screen()
    slant = lambda y: np.interp(y, *post)  # noqa: E731
    door = lambda x, y, q: np.where(x > 0.40, meet((slant(y) - q) * 0.67, q - 0.505, 0.972 - y, y - line(q)), 1.0)  # noqa: E731
    quarter = lambda x, y, q: np.where(x > 0.40, meet(0.575 - q, (q - 1.16 + 0.55 * (y - 0.97)) * 0.88, 0.972 - y, y - line(q)), 1.0)  # noqa: E731
    rear = lambda x, y, q: np.where(q > 1.15, meet(x - (0.575 - 0.22 * (y - 1.0)), 1.005 - y, y - 1.345), 1.0)  # noqa: E731
    paint = dome
    screen, door, quarter, rear = (even(f) for f in (screen, door, quarter, rear))
    for i, (f, rim) in enumerate(((screen, "dark"), (door, "chrome"), (quarter, "chrome"), (rear, "dark"))):
        paint.cut(lambda x, y, q, f=f: -f(x, y, q)).shift(-0.004).both(g, "window", (1, 1, 1))
        piece(dome, band(f, 0.017 if rim == "dark" else 0.0075), 1).shift(0.0025 + 0.0004 * i).both(g, rim, DARK if rim == "dark" else CHROME)
        paint = paint.cut(f)
    paint.both(g, "paint", YELLOW)
    paint.shift(-0.014).both(g, "seat", (0.60, 0.59, 0.56), True)
    # A lip over the hatch with the third brake lamp.
    ridge = [(x, max(p[1] for p in dome.P if abs(p[0] - x) < 0.03 and abs(p[2] - 1.42 + 0.12 * x * x) < 0.03)) for x in np.linspace(0, 0.44, 12)]
    fit = np.polyfit([x * x for x, _ in ridge], [y for _, y in ridge], 2)
    crest = lambda x: float(np.polyval(fit, x * x)) - 0.006  # noqa: E731
    g.tube("paint", [V(x, crest(x) - 0.004, 1.42 - 0.12 * x * x) for x in np.linspace(-0.44, 0.44, 23)], [0.006, 0.012] + [0.018] * 19 + [0.012, 0.006], YELLOW, 10)
    g.box("lens", (0, crest(0) - 0.004, 1.434), (0.20, 0.012, 0.008), (0.5, 0.02, 0.02))
    g.tube("dark", [V(0, 1.480, 1.12), V(0, 1.60, 1.24)], [0.006, 0.003], DARK, 6)

    # Inside.
    g.box("dark", (0, 0.40, 0.395), (1.24, 0.02, 2.38), DARK)
    for at in (-0.79, 1.58):  # the cabin is closed under the dashboard and behind the seats
        g.box("dark", (0, 0.64, at), (1.24, 0.48, 0.02), DARK)
    for s in (-1, 1):
        g.box("seat", (s * 0.615, 0.64, 0.395), (0.03, 0.48, 2.38), (0.10, 0.10, 0.11))
        for c, tall in ((V(s * 0.33, 0.62, 0.02), 0.56), (V(s * 0.30, 0.64, 0.86), 0.44)):
            g.soft("seat", c, (0.46, 0.16, 0.48), 0.055, (0.17, 0.17, 0.185), n=5)
            g.soft("seat", c + V(0, tall / 2 + 0.02, 0.27), (0.45, tall, 0.13), 0.06, (0.17, 0.17, 0.185), rot(0, -0.24), 6)
            g.soft("seat", c + V(0, 0.09, 0.0), (0.22, 0.02, 0.34), 0.009, (0.72, 0.60, 0.30), n=3)
            g.soft("seat", c + V(0, tall + 0.085, 0.27 + tall * 0.20), (0.25, 0.15, 0.09), 0.040, (0.14, 0.14, 0.155), rot(0, -0.16), 5)
    g.soft("seat", (0, 0.905, -0.60), (1.22, 0.16, 0.34), 0.055, (0.09, 0.09, 0.10), n=5)
    g.box("paint", (0, 0.905, -0.4255), (1.08, 0.055, 0.006), YELLOW)
    g.soft("dark", (0.0, 1.000, -0.47), (0.24, 0.13, 0.02), 0.009, DARK, rot(0, -0.12), 3)
    g.box("dark", (0, 1.335, -0.215), (0.20, 0.055, 0.02), DARK)
    hub, tilt = V(-0.33, 0.95, -0.33), rot(0, -0.42)
    g.tube("seat", [hub + tilt @ V(0.18 * math.cos(a), 0.18 * math.sin(a), 0) for a in np.linspace(0, math.tau, 33)], 0.014, DARK, 8, False)
    for a in (-math.pi / 2, 0.15, math.pi - 0.15):
        g.tube("seat", [hub, hub + tilt @ V(0.175 * math.cos(a), 0.175 * math.sin(a), 0)], 0.014, DARK, 6)
    turned(g, "seat", [(0.060, -0.02), (0.055, 0.010), (0.0, 0.016)], hub, tilt, DARK, 20)
    g.tube("dark", [hub, hub + tilt @ V(0, 0, -0.24)], 0.026, DARK, 8)
    g.box("dark", (0, 0.875, 1.32), (1.16, 0.02, 0.50), (0.08, 0.08, 0.085))

    w = kit.Zone("city car wheels")
    for zz in (FRONT, REAR):
        for s in (-1, 1):
            wheel(w, s * TRACK, zz)
    buffer = io.BytesIO()
    Image.new("RGBA", (8, 8), (38, 47, 49, 140)).save(buffer, "PNG")
    kit.write({"window": buffer.getvalue()}, "scripts/make-embassy-taxi.py")


if __name__ == "__main__":
    main()
