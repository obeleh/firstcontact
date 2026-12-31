#!/usr/bin/env python3
"""The classic coupe on the lift in Joe's Garage: assets/embassy-classic-car.glb.

    python3 scripts/make-embassy-classic-car.py   (numpy and pillow; from the repository root)

A red coupe of the sixties, of no make, seen mostly from below: under a lofted
body with twin lamps and bright trim hang its engine, gearbox, axles, springs
and exhaust, the wheels at the end of their travel. The nose points to -z, the
origin lies on the floor between the wheels. In metres. The tools for cutting
panels, lamps and seams out of a body serve make-embassy-taxi.py too.
"""

import importlib.util
import io
import math
from pathlib import Path

import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("bookstore", HERE / "make-embassy-bookstore.py")
kit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(kit)
V, Y, rot = kit.V, kit.Y, kit.rot
kit.OUT = HERE.parent / "assets" / "embassy-classic-car.glb"
kit.ORIGIN = np.zeros(3)
kit.MATERIALS = {
    "paint": (None, 0.15, 0.16, None), "chrome": (None, 1.0, 0.18, None), "dark": (None, 0, 0.7, None), "rubber": (None, 0, 0.85, None), "alloy": (None, 0.85, 0.36, None),
    "hide": (None, 0, 0.5, None), "lens": (None, 0.1, 0.07, None), "window": ("window", 0.0, 0.04, None, True),
}
PAINT, CHROME, DARK, SEAL = (0.50, 0.022, 0.026), (0.62, 0.63, 0.65), (0.035, 0.036, 0.04), (0.085, 0.083, 0.08)
TAN, RED, AMBER, IRON, ALLOY = (0.50, 0.33, 0.20), (0.52, 0.025, 0.025), (0.80, 0.34, 0.03), (0.20, 0.19, 0.185), (0.56, 0.57, 0.58)
FRONT, REAR, TRACK, TYRE, ARCH, DROOP = -1.22, 1.16, 0.655, 0.305, 0.348, 0.045


def curve(*points):
    """A smooth curve through (z, value) points."""
    zs, vs = np.array(points, float).T
    m = np.gradient(vs, zs)

    def f(z):
        z = np.clip(z, zs[0], zs[-1])
        i = np.clip(np.searchsorted(zs, z) - 1, 0, len(zs) - 2)
        h = zs[i + 1] - zs[i]
        t = (z - zs[i]) / h
        return (vs[i] * (1 + 2 * t) * (1 - t) ** 2 + m[i] * h * t * (1 - t) ** 2 + vs[i + 1] * t * t * (3 - 2 * t) - m[i + 1] * h * t * t * (1 - t))
    return f


NOSE, TAIL = -2.03, 2.05
top = curve((-2.03, .60), (-2.005, .70), (-1.95, .755), (-1.8, .785), (-1.4, .825), (-.9, .868), (-.4, .885), (.6, .885), (1.3, .880), (1.75, .855), (1.95, .825), (2.02, .765), (2.05, .66))
low = curve((-2.03, .43), (-2.0, .335), (-1.92, .27), (-1.7, .225), (-1.2, .20), (.9, .20), (1.5, .235), (1.85, .30), (2.0, .37), (2.05, .47))
wide = curve((-2.0, .765), (-1.22, .800), (-.3, .797), (.4, .800), (1.16, .805), (2.0, .755))
roof = curve((-.72, .83), (-.58, .915), (-.38, 1.050), (-.18, 1.170), (.02, 1.243), (.25, 1.280), (.55, 1.290), (.85, 1.262), (1.08, 1.195), (1.30, 1.080), (1.52, .945), (1.66, .84))


def half(z):
    """Half the body's width: the plan closes in tight curves at both ends."""
    t = np.where(z < 0, z / NOSE, z / TAIL)
    return wide(z) * (1 - np.clip(t, 0, 1) ** 14.0) ** (1 / 2.5)


def body(z, a):
    """A point of the body at z and angle a: -90 degrees under the floor, 90 on the centre line."""
    w, t, b = half(z), top(z), low(z)
    waist = b + (t - b) * 0.55
    c, s = np.abs(np.cos(a)), np.sin(a)
    x = w * c ** (2 / 3.8)
    y = np.where(s > 0, waist + (t - waist) * np.abs(s) ** (2 / 3.2), waist - (waist - b) * np.abs(s) ** (2 / 4.2))
    # A crisp edge along the shoulder, a second low down, and lips round the wheels.
    x = x + 0.010 * np.exp(-((y - 0.735) / 0.022) ** 2) * c + 0.007 * np.exp(-((y - 0.42) / 0.03) ** 2) * c - 0.030 * np.clip((0.32 - y) / 0.12, 0, 1) ** 2
    for q in (FRONT, REAR):
        x = x + 0.016 * np.exp(-((np.hypot(z - q, y - TYRE) - ARCH - 0.008) / 0.038) ** 2) * c * (np.abs(z - q) < 0.6)
    return np.maximum(x, 0), y


class Skin:
    """Triangles that can be cut along the zero line of a function."""

    def __init__(self, P, N, T):
        self.P, self.N, self.T = P, N, T

    @staticmethod
    def grid(P):
        n, m = P.shape[:2]
        du, dv = np.gradient(P, axis=0), np.gradient(P, axis=1)
        N = np.cross(du, dv)
        L = np.linalg.norm(N, axis=2, keepdims=True)
        N = N / np.maximum(L, 1e-12)
        i = np.arange((n - 1) * m).reshape(n - 1, m)[:, :-1].ravel()
        T = np.concatenate([np.stack([i, i + 1, i + m + 1], 1), np.stack([i, i + m + 1, i + m], 1)])
        return Skin(P.reshape(-1, 3), N.reshape(-1, 3), T)

    def cut(self, f):
        """The part where f(x, y, z) > 0."""
        d = f(*self.P.T)
        d = np.where(np.abs(d) < 1e-7, 1e-7, d)
        P, N, D, T, made = list(self.P), list(self.N), d, [], {}

        def edge(a, b):
            k = (min(a, b), max(a, b))
            if k not in made:
                t = D[a] / (D[a] - D[b])
                made[k] = len(P)
                P.append(self.P[a] + (self.P[b] - self.P[a]) * t)
                n = self.N[a] + (self.N[b] - self.N[a]) * t
                N.append(n / max(np.linalg.norm(n), 1e-9))
            return made[k]

        for t in self.T:
            s = [D[q] > 0 for q in t]
            if all(s):
                T.append(tuple(t))
            elif any(s):
                k = s.index(True) if sum(s) == 1 else s.index(False)
                a, b, c = t[k], t[(k + 1) % 3], t[(k + 2) % 3]
                e, g = edge(a, b), edge(a, c)
                T += [(a, e, g)] if sum(s) == 1 else [(e, b, c), (e, c, g)]
        return Skin(np.array(P), np.array(N), np.array(T, int).reshape(-1, 3))

    def shift(self, d):
        return Skin(self.P + self.N * d, self.N, self.T)

    def both(self, z, mat, col, flip=False):
        """Adds this half and its mirror image."""
        if not len(self.T):
            return
        used, back = np.unique(self.T, return_inverse=True)
        P, N, T = self.P[used], self.N[used], back.reshape(-1, 3)
        if flip:
            N = -N
        for s in (1, -1):
            m = V(s, 1, 1)
            z._closed(mat, [p * m for p in P], [n * m for n in N], col, [t for t in T if np.linalg.norm(np.cross(P[t[1]] - P[t[0]], P[t[2]] - P[t[0]])) > 1e-11])


def hull(long=118, round_=74):
    zs = np.concatenate([NOSE + 0.30 * (1 - np.cos(np.linspace(0, math.pi / 2, 26))), np.linspace(NOSE + 0.30, TAIL - 0.30, long)[1:-1], TAIL - 0.30 * (1 - np.cos(np.linspace(math.pi / 2, 0, 24)))])
    an = np.radians(np.linspace(-90, 90, round_))
    P = np.zeros((len(zs), len(an), 3))
    for i, z in enumerate(zs):
        x, y = body(np.full(len(an), z), an)
        P[i] = np.stack([x, y, np.full(len(an), z)], 1)
    s = Skin.grid(P)
    middle = np.array([0, 0.55, 0]) + s.P * V(0, 0, 0.8)
    s.N *= np.sign(np.sum(s.N * (s.P - middle), 1))[:, None]
    return s


def meet(*fs, k=0.030):
    """A region bounded by several lines, its corners rounded; negative inside."""
    f = np.stack(np.broadcast_arrays(*fs))
    m = f.max(0)
    return m + k * np.log(np.exp((f - m) / k).sum(0)) - k * 0.35


def piece(skin, fs, levels=2):
    """The part of a skin where all of `fs` are negative, on a mesh refined around it."""
    near = lambda P, T: np.all([(f(*P.T)[T] < 0.05).any(1) for f in fs], 0)  # noqa: E731
    P, N, T = skin.P, skin.N, skin.T
    for _ in range(levels):
        T = T[near(P, T)]
        a, b, c = T.T
        n, m = len(P), len(T)
        P = np.concatenate([P, (P[a] + P[b]) / 2, (P[b] + P[c]) / 2, (P[c] + P[a]) / 2])
        N = np.concatenate([N, N[a] + N[b], N[b] + N[c], N[c] + N[a]])
        N = N / np.maximum(np.linalg.norm(N, axis=1, keepdims=True), 1e-9)
        x, y, w = n + np.arange(m), n + m + np.arange(m), n + 2 * m + np.arange(m)
        T = np.concatenate([np.stack(q, 1) for q in ((a, x, w), (x, b, y), (w, y, c), (x, y, w))])
        _, first, back = np.unique(P.round(7), axis=0, return_index=True, return_inverse=True)  # one vertex where edges meet
        P, N, T = P[first], N[first], back.reshape(-1)[T]
    out = Skin(P, N, T[near(P, T)])
    for f in fs:
        out = out.cut(lambda x, y, q, f=f: -f(x, y, q))
    return out


def band(f, w):
    """Both sides of the line f = 0, `w` to each side."""
    return [lambda *p: f(*p) - w, lambda *p: -f(*p) - w]


def rounded(u, v, cu, cv, hu, hv, r):
    """Signed distance to a rounded rectangle, positive outside."""
    a, b = np.abs(u - cu) - hu + r, np.abs(v - cv) - hv + r
    return np.hypot(np.maximum(a, 0), np.maximum(b, 0)) + np.minimum(np.maximum(a, b), 0) - r


def turned(z, mat, prof, c, R, col, sides=20):
    """A lathe about local z."""
    c, P, N, T = np.asarray(c, float), [], [], []
    for i, (r, t) in enumerate(prof):
        a, b = prof[max(i - 1, 0)], prof[min(i + 1, len(prof) - 1)]
        dr, dt = b[0] - a[0], b[1] - a[1]
        L = math.hypot(dr, dt) or 1
        for k in range(sides):
            q = math.tau * k / sides
            P.append(c + R @ V(r * math.cos(q), r * math.sin(q), t))
            N.append(R @ V(dt / L * math.cos(q), dt / L * math.sin(q), -dr / L))
    for i in range(len(prof) - 1):
        for k in range(sides):
            a, b = i * sides + k, i * sides + (k + 1) % sides
            for t in ((a, b, a + sides), (b, b + sides, a + sides)):
                if np.linalg.norm(np.cross(P[t[1]] - P[t[0]], P[t[2]] - P[t[0]])) > 1e-10:
                    T.append(t)
    z._closed(mat, P, N, col, T)


def cabin():
    zs = 0.47 - 1.19 * np.cos(np.linspace(0, math.pi, 116))
    zs = zs[(zs > -0.715) & (zs < 1.655)]
    an = np.radians(np.linspace(0, 90, 60))
    P = np.zeros((len(zs), len(an), 3))
    for i, z in enumerate(zs):
        t = np.clip((z - 0.47) / 1.19, -1, 1)
        w = 0.700 * (1 - abs(t) ** (5.0 if t < 0 else 6.0)) ** (1 / 2.5)
        y = 0.80 + (roof(z) - 0.80) * np.sin(an) ** (2 / 3.3)
        P[i] = np.stack([w * np.cos(an) ** (2 / 3.5) * (1 - 0.21 * np.clip((y - 0.86) / 0.43, 0, 1) ** 1.1), y, np.full(len(an), z)], 1)
    s = Skin.grid(P)
    s.N *= np.sign(np.sum(s.N * (s.P - V(0, 0.6, 0.47)), 1))[:, None]
    return s


def wheel(z, x, zz):
    """An eight-spoke light alloy wheel with its tyre, brake and nuts."""
    s = 1 if x > 0 else -1
    c, R = V(x, TYRE - DROOP, zz), rot(s * math.pi / 2)  # local z points outward
    w = 0.092
    turned(z, "rubber", [(0.196, w * 0.70), (0.206, w * 0.90), (0.222, w), (0.262, w), (0.288, w * 0.88), (0.302, w * 0.56), (0.305, w * 0.3), (0.305, -w * 0.3), (0.302, -w * 0.56), (0.288, -w * 0.9), (0.222, -w), (0.196, -w * 0.8)][::-1], c, R, (0.042, 0.042, 0.045), 56)
    for r in (0.232, 0.268):  # rings moulded into the wall
        turned(z, "rubber", [(r - 0.003, w), (r, w + 0.0018), (r + 0.003, w)][::-1], c, R, (0.06, 0.06, 0.063), 48)
    for t in (-0.052, -0.018, 0.018, 0.052):
        turned(z, "dark", [(0.3062, t - 0.0035), (0.3062, t + 0.0035)], c, R, (0.01, 0.01, 0.011), 56)
    for k in range(42):  # the tread's cross cuts
        a = math.tau * k / 42
        for t, q in ((0.035, 0.0), (-0.035, 0.06), (0.0, 0.03)):
            z.box("dark", c + R @ V(0.3054 * math.cos(a + q), 0.3054 * math.sin(a + q), t), (0.004, 0.0035, 0.030), (0.01, 0.01, 0.011), R @ rot(0, 0, a + q), faces="X")
    turned(z, "alloy", [(0.180, -w * 0.86), (0.182, -0.03), (0.186, 0.030), (0.190, 0.058), (0.199, 0.068), (0.208, 0.074), (0.211, 0.066), (0.200, 0.058)], c, R, ALLOY, 56)
    turned(z, "alloy", [(0.200, -0.058), (0.211, -0.066), (0.208, -0.074), (0.196, -0.070), (0.180, -0.055)], c, R, ALLOY, 48)
    for side in (1, -1):  # brake disc, both faces
        turned(z, "alloy", [(0.148, -0.012 - side * 0.006), (0.05, -0.012 - side * 0.006)][::side], c, R, (0.38, 0.37, 0.36), 40)
    turned(z, "alloy", [(0.148, -0.018), (0.148, -0.006)], c, R, (0.30, 0.28, 0.27), 40)
    z.soft("alloy", c + R @ rot(0, 0, 0.35) @ V(0.118, 0, -0.012), (0.070, 0.115, 0.062), 0.012, IRON, R @ rot(0, 0, 0.35), 4)
    turned(z, "dark", [(0.180, -0.052), (0.150, -0.052)], c, R, DARK, 36)
    for k in range(8):
        a = math.tau * k / 8
        Q = R @ rot(0, 0, a)
        z.soft("alloy", c + Q @ V(0.124, 0, 0.034), (0.136, 0.036, 0.030), 0.011, ALLOY, Q @ rot(0.10), 4)
        z.soft("alloy", c + Q @ V(0.182, 0, 0.032), (0.026, 0.070, 0.032), 0.010, ALLOY, Q, 3)
    turned(z, "alloy", [(0.078, 0.012), (0.078, 0.048), (0.070, 0.054), (0.036, 0.055)], c, R, ALLOY, 36)
    turned(z, "chrome", [(0.034, 0.050), (0.034, 0.068), (0.027, 0.074), (0.0, 0.076)], c, R, CHROME, 28)
    for k in range(4):
        a = math.tau * (k + 0.5) / 4
        turned(z, "chrome", [(0.0105, 0.050), (0.0105, 0.064), (0.006, 0.068), (0.0, 0.068)], c + R @ V(0.053 * math.cos(a), 0.053 * math.sin(a), 0), R, CHROME, 6)


def blade(z, path, end, s):
    """A bumper: a rounded chrome section swept along `path`, narrowing at its tip."""
    n, m, P, N, T = len(path), 13, [], [], []
    for i, p in enumerate(path):
        d = path[min(i + 1, n - 1)] - path[max(i - 1, 0)]
        out = np.cross(d, Y) * s * end
        out = out / np.linalg.norm(out)
        k = 1.0 if i < n - 2 else (0.85 if i == n - 2 else 0.45)
        for j in range(m):
            a = math.pi * (j / (m - 1) - 0.5)
            u, v = math.sin(a), math.cos(a)
            P.append(p + Y * 0.036 * k * u + out * (0.020 * k * abs(v) ** 0.6 - 0.012))
            q = Y * u ** 3 * 1.0 + out * max(v, 0.02) ** 0.8
            N.append(q / np.linalg.norm(q))
    for i in range(n - 1):
        for j in range(m - 1):
            a = i * m + j
            T += [(a, a + 1, a + m), (a + 1, a + m + 1, a + m)]
    z._closed("chrome", P, N, CHROME, T)
    z._closed("dark", [p for i in range(n) for p in (P[i * m], P[i * m + m - 1])], [-N[i * m + m // 2] for i in range(n) for _ in range(2)], DARK, [t for i in range(n - 1) for t in ((2 * i, 2 * i + 1, 2 * i + 2), (2 * i + 1, 2 * i + 3, 2 * i + 2))])


GLYPHS = {"J": ((0.012, 0, 0.007, 0.052), (0, -0.0235, 0.03, 0.007), (-0.014, -0.016, 0.007, 0.018)), "O": ((-0.014, 0, 0.007, 0.052), (0.014, 0, 0.007, 0.052), (0, 0.0235, 0.03, 0.007), (0, -0.0235, 0.03, 0.007)),
          "E": ((-0.013, 0, 0.007, 0.052), (0.002, 0.0235, 0.03, 0.007), (0, 0, 0.024, 0.007), (0.002, -0.0235, 0.03, 0.007)), "6": ((-0.013, 0, 0.007, 0.052), (0.013, -0.012, 0.007, 0.028), (0.001, 0.0235, 0.028, 0.007), (0, 0, 0.028, 0.006), (0, -0.0235, 0.028, 0.007)),
          "2": ((0.013, 0.012, 0.007, 0.026), (-0.013, -0.012, 0.007, 0.026), (0, 0.0235, 0.030, 0.007), (0, 0, 0.030, 0.006), (0, -0.0235, 0.030, 0.007))}


def main():
    skin = hull(92, 64)
    front, back = skin.P[:, 2] < -1.0, skin.P[:, 2] > 1.0

    def along(x, y, key):
        """The point and normal of the nose or the tail at x, y."""
        i = np.argmin(np.sum((skin.P[key][:, :2] - np.array([abs(x), y])) ** 2, 1))
        q, n = skin.P[key][i], skin.N[key][i]
        d = V(abs(x) - q[0], y - q[1], 0)
        q = q + d - V(0, 0, (n @ d) / n[2]) if abs(n[2]) > 0.2 else q
        m = V(1 if x >= 0 else -1, 1, 1)
        return q * m, n * m

    def flank(y, q):
        a = np.radians(np.linspace(-80, 85, 400))
        x, h = body(np.full(400, q), a)
        k = np.argsort(h)
        return float(np.interp(y, h[k], x[k]))

    def lid(x, q):
        a = np.radians(np.linspace(8, 90, 200))
        u, h = body(np.full(200, q), a)
        k = np.argsort(u)
        return float(np.interp(abs(x), u[k], h[k]))

    z = kit.Zone("classic car body")
    layers = []

    def patch(fs, mat, col, d=0.0025, levels=1):
        layers.append(mat)  # each lies a hair above the last, so none share a surface
        piece(skin, fs if isinstance(fs, list) else [fs], levels).shift(d + 0.00003 * len(layers)).both(z, mat, col)

    nose = lambda f: lambda x, y, q: np.where(q < -1.2, f(x, y, q), 1.0)  # noqa: E731
    tail = lambda f: lambda x, y, q: np.where(q > 1.4, f(x, y, q), 1.0)  # noqa: E731
    side = lambda f: lambda x, y, q: np.where((x > 0.45) & (np.abs(q) < 1.97), f(x, y, q), 1.0)  # noqa: E731
    arch = lambda zz: lambda x, y, q: np.where(x > 0.40, np.hypot(q - zz, y - TYRE) - ARCH, 1.0)  # noqa: E731
    well = lambda x, y, q: np.where(y > 0.78, rounded(x, q, 0, 0.45, 0.60, 1.00, 0.20), 1.0)  # noqa: E731
    bay = lambda x, y, q: np.where(y < 0.35, rounded(x, q, 0, -1.08, 0.35, 0.56, 0.05), 1.0)  # noqa: E731
    tunnel = lambda x, y, q: np.where(y < 0.35, rounded(x, q, 0, 0.20, 0.105, 0.80, 0.04), 1.0)  # noqa: E731
    rear_bay = lambda x, y, q: np.where(y < 0.40, rounded(x, q, 0, 1.17, 0.395, 0.24, 0.05), 1.0)  # noqa: E731
    shell = skin
    for f in (arch(FRONT), arch(REAR), well, bay, tunnel, rear_bay):
        shell = shell.cut(f)
    seal = lambda x, y, q: y - 0.262 - 0.10 * np.clip((np.abs(q) - 1.6) / 0.4, 0, 1)  # noqa: E731
    shell.cut(seal).both(z, "paint", PAINT)
    shell.cut(lambda *p: -seal(*p)).both(z, "dark", SEAL)
    # The bays' inner walls and lids, so nobody looks through the car.
    for lo, hi in (((-0.42, 0.24, -1.66), (0.42, 0.66, -0.50)), ((-0.125, 0.24, -0.62), (0.125, 0.415, 1.02)), ((-0.42, 0.26, 0.91), (0.42, 0.56, 1.43))):
        lo, hi = V(*lo), V(*hi)
        c, s = (lo + hi) / 2, hi - lo
        z.box("dark", (c[0], hi[1], c[2]), (s[0], 0.012, s[2]), SEAL)
        for q in (-1, 1):
            z.box("dark", (q * hi[0], c[1], c[2]), (0.012, s[1], s[2]), SEAL)
            z.box("dark", (0, c[1], c[2] + q * s[2] / 2), (s[0], s[1], 0.012), SEAL)
    for zz in (FRONT, REAR):
        for s in (-1, 1):
            an = np.linspace(-0.27, math.pi + 0.27, 34)
            lip = [V(s * (flank(TYRE + ARCH * math.sin(a), zz + ARCH * math.cos(a)) - 0.004), TYRE + ARCH * math.sin(a), zz + ARCH * math.cos(a)) for a in an]
            z.tube("chrome", lip, 0.0065, CHROME, 8)
            deep = [V(s * 0.43, p[1], p[2]) for p in lip]
            n, hub = len(lip), V(0, TYRE, zz)
            z._closed("dark", lip + deep, [(hub - p * V(0, 1, 1)) / np.linalg.norm(hub - p * V(0, 1, 1)) for p in lip + deep], SEAL, [t for i in range(n - 1) for t in ((i, i + 1, i + n), (i + 1, i + n + 1, i + n))])
            z._closed("dark", [V(s * 0.43, TYRE, zz)] + deep, [V(s, 0, 0)] * (n + 1), SEAL, [(0, i, i + 1) for i in range(1, n)])

    # ------------------------------------------------------------ the nose
    grille = lambda x, y, q: rounded(x, y, 0, 0.578, 0.640, 0.088, 0.060)  # noqa: E731
    patch(nose(grille), "dark", (0.02, 0.02, 0.022), 0.001)
    for k in range(-5, 6):  # thin bars across the opening
        patch([nose(lambda x, y, q: rounded(x, y, 0, 0.578, 0.63, 0.079, 0.052)), lambda x, y, q: 0.055 - x, *band(lambda x, y, q, h=0.578 + k * 0.0142: y - h, 0.0021)], "chrome", CHROME, 0.006)
    patch([nose(lambda *p: grille(*p) - 0.007), lambda *p: -grille(*p) - 0.006], "chrome", CHROME, 0.008)
    # The heart of the grille, upright, with a plain badge above it.
    heart = lambda x, y, q: rounded(x, y, 0, 0.560, 0.058 + 0.25 * np.clip(y - 0.56, 0, 1), 0.105, 0.030)  # noqa: E731
    patch(nose(heart), "dark", (0.02, 0.02, 0.022), 0.010)
    patch([nose(lambda *p: heart(*p) - 0.006), lambda *p: -heart(*p) - 0.004], "chrome", CHROME, 0.013)
    for k in range(-6, 7):
        patch([nose(lambda *p: heart(*p) + 0.004), *band(lambda x, y, q, h=0.560 + k * 0.0145: y - h, 0.0022)], "chrome", CHROME, 0.0135)
    q, n = along(0, 0.705, front)
    turned(z, "chrome", [(0.028, -0.010), (0.031, 0.003), (0.026, 0.008), (0.022, 0.006)], q, rot(math.pi, -math.asin(np.clip(n[1], -1, 1))), CHROME, 28)
    turned(z, "lens", [(0.023, 0.006), (0.0, 0.009)], q, rot(math.pi, -math.asin(np.clip(n[1], -1, 1))), (0.03, 0.10, 0.22), 24)
    for s in (-1, 1):
        for x, r in ((0.520, 0.0800), (0.335, 0.0690)):  # twin lamps
            c, R = along(s * x, 0.578, front)[0] - V(0, 0, 0.004), rot(math.pi)
            if x > 0.5:
                c = c + V(0, 0, 0.010)
            turned(z, "chrome", [(r * 1.03, -0.055), (r * 1.10, 0.002), (r * 1.10, 0.012), (r * 1.02, 0.018), (r * 0.94, 0.010)], c, R, CHROME, 44)
            turned(z, "chrome", [(r * 0.95, 0.008), (r * 0.80, -0.018), (r * 0.45, -0.040), (0.0, -0.046)], c, R, (0.80, 0.81, 0.82), 36)
            turned(z, "lens", [(0.013, -0.040), (0.015, -0.018), (0.009, -0.008), (0.0, -0.006)], c, R, (0.95, 0.93, 0.85), 14)
            turned(z, "window", [(r * 0.96, 0.009), (r * 0.72, 0.022), (r * 0.36, 0.029), (0.0, 0.031)], c, R, (1, 1, 1), 36)
            for k in range(-4, 5):  # the ribs of the glass
                h = r * 0.9 * math.sqrt(1 - (k / 5) ** 2)
                z.tube("window", [c + R @ V(k * r / 5, u * h, 0.029 - 0.020 * ((k / 5) ** 2 + (u * h / r) ** 2)) for u in np.linspace(-1, 1, 7)], 0.0014, (1, 1, 1), 4, False)
        q, n = along(s * 0.545, 0.440, front)
        patch_at = q + n * 0.004
        z.soft("lens", patch_at, (0.105, 0.036, 0.020), 0.009, AMBER, rot(math.atan2(-n[0], -n[2])), 4)
        z.soft("chrome", patch_at - n * 0.006, (0.117, 0.047, 0.018), 0.008, CHROME, rot(math.atan2(-n[0], -n[2])), 3)
    patch(nose(lambda x, y, q: rounded(x, y, 0, 0.352, 0.36, 0.024, 0.014)), "dark", DARK)
    # Bumpers: a rounded blade each end that turns the corner, with overriders.
    for end, y, key in ((-1, 0.462, front), (1, 0.500, back)):
        for s in (-1, 1):
            path = [V(s * x, y, along(x, y, key)[0][2] + end * 0.052) for x in np.linspace(0.0 if end > 0 else 0.13, 0.665, 16)]
            last = path[-1]
            path += [last + V(s * u, 0, -end * v) for u, v in ((0.040, 0.008), (0.074, 0.026), (0.102, 0.054), (0.121, 0.092), (0.132, 0.138), (0.138, 0.190), (0.141, 0.245), (0.141, 0.300))]
            for _ in range(2):  # ease the corner
                path = [path[0]] + [(a + 2 * b + c) / 4 for a, b, c in zip(path, path[1:], path[2:])] + [path[-1]]
            blade(z, path, end, s)
            q = V(s * 0.30, y, along(0.30, y, key)[0][2] + end * 0.060)
            z.soft("chrome", q + Y * 0.006, (0.036, 0.130, 0.050), 0.017, CHROME, n=6)
            z.soft("rubber", q + V(0, 0.006, end * 0.024), (0.016, 0.100, 0.012), 0.005, DARK, n=3)
            z.tube("dark", [q, q - V(0, 0, end * 0.14)], 0.013, DARK, 8)
    # Plates.
    for face, y, key, w in ((-1, 0.352, front, 0.40), (1, 0.665, back, 0.44)):
        d = along(0, y, key)[0][2] + face * 0.016
        z.box("lens", (0, y, d), (w, 0.090, 0.010), (0.03, 0.03, 0.035))
        for a, b, u, v in ((0, 0.041, w - 0.01, 0.0035), (0, -0.041, w - 0.01, 0.0035), (-w / 2 + 0.007, 0, 0.0035, 0.082), (w / 2 - 0.007, 0, 0.0035, 0.082)):
            z.box("alloy", (a, y + b, d + face * 0.0055), (u, v, 0.002), (0.75, 0.75, 0.74))
        for x, t in ((-0.115, "J"), (-0.070, "O"), (-0.022, "E"), (0.055, "6"), (0.102, "2")):
            for a, b, u, v in GLYPHS[t]:
                z.box("alloy", (face * (x + a), y + b, d + face * 0.0058), (u, v, 0.002), (0.78, 0.78, 0.76))

    # ------------------------------------------------------------ the tail
    lamp = lambda x, y, q: rounded(x, y, 0.560, 0.668, 0.135, 0.052, 0.026)  # noqa: E731
    patch([tail(lamp), lambda x, y, q: 0.545 - x], "lens", RED, 0.006)
    patch([tail(lamp), lambda x, y, q: x - 0.541, lambda x, y, q: 0.478 - x], "lens", AMBER, 0.006)
    patch([tail(lamp), lambda x, y, q: x - 0.474], "lens", (0.80, 0.79, 0.76), 0.006)
    patch([tail(lambda *p: lamp(*p) - 0.007), lambda *p: -lamp(*p) - 0.004], "chrome", CHROME, 0.009)
    for k in range(3):  # ribs in the lenses
        patch([tail(lambda *p: lamp(*p) + 0.004), *band(lambda x, y, q, h=0.645 + k * 0.023: y - h, 0.0016)], "lens", kit.shade(RED, 0.55), 0.008)
    patch([tail(lambda x, y, q: x - 0.405), *band(lambda x, y, q: y - 0.735, 0.006)], "chrome", CHROME, 0.005)
    for s in (-1, 1):
        q, n = along(s * 0.10, 0.752, back)
        z.soft("chrome", q + n * 0.010, (0.055, 0.020, 0.026), 0.008, CHROME, n=4)  # plate lamps
    q, n = along(0, 0.790, back)
    turned(z, "chrome", [(0.020, -0.006), (0.021, 0.008), (0.015, 0.012), (0.0, 0.012)], q, rot(0, -math.asin(np.clip(n[1], -1, 1))), CHROME, 24)

    # ------------------------------------------------------- seams and trim
    seam = lambda fs: patch(fs, "dark", DARK, 0.0010)  # noqa: E731
    lean = lambda y: 0.050 * np.clip((0.62 - y) / 0.4, 0, 1) ** 2  # noqa: E731
    span = [side(lambda x, y, q: 0.285 - y), lambda x, y, q: y - 0.885]
    seam(span + band(lambda x, y, q: q + 0.560 - lean(y), 0.0030))
    seam(span + band(lambda x, y, q: q - 0.520 + lean(y), 0.0030))
    seam([side(lambda x, y, q: -0.515 - q), lambda x, y, q: q - 0.475, *band(lambda x, y, q: y - 0.285, 0.0030)])
    over = lambda x, y, q: 0.70 - y  # noqa: E731
    bonnet = lambda x, y, q: np.where(q < -0.55, rounded(x, q, 0, -1.29, 0.590 + 0.04 * (q + 1.3), 0.590, 0.06), 1.0)  # noqa: E731
    seam([over, *band(bonnet, 0.0032)])
    boot = lambda x, y, q: np.where(q > 1.40, rounded(x, q, 0, 1.79, 0.560, 0.165, 0.05), 1.0)  # noqa: E731
    seam([lambda x, y, q: 0.745 - y, *band(boot, 0.0032)])
    patch([side(lambda x, y, q: np.abs(q) - 1.93), *band(lambda x, y, q: y - 0.735, 0.0050)], "chrome", CHROME, 0.006)
    patch([side(lambda x, y, q: -0.83 - q), lambda x, y, q: q - 0.775, *band(lambda x, y, q: y - 0.292, 0.012)], "chrome", CHROME, 0.004)
    scoop = lambda x, y, q: rounded(x, q, 0, -0.83, 0.20, 0.045, 0.02)  # noqa: E731
    patch([lambda x, y, q: 0.80 - y, scoop], "dark", DARK, 0.0016)  # the air intake before the screen
    for k in range(-3, 4):
        patch([lambda x, y, q: 0.80 - y, scoop, *band(lambda x, y, q, h=-0.83 + k * 0.0125: q - h, 0.0022)], "chrome", CHROME, 0.004)
    for s in (-1, 1):
        at = lambda y, q, d=0.0, s=s: V(s * (flank(y, q) + d), y, q)  # noqa: E731
        z.soft("dark", at(0.676, 0.385, 0.001), (0.010, 0.030, 0.135), 0.004, DARK, n=3)
        z.tube("chrome", [at(0.680, 0.320, 0.004), at(0.680, 0.335, 0.019), at(0.680, 0.425, 0.021), at(0.680, 0.440, 0.004)], [0.005, 0.007, 0.007, 0.005], CHROME, 8)
        turned(z, "chrome", [(0.011, -0.004), (0.012, 0.004), (0.0, 0.005)], at(0.640, 0.40, 0.001), rot(s * math.pi / 2), CHROME, 16)
        turned(z, "lens", [(0.017, 0.0), (0.014, 0.012), (0.0, 0.017)], at(0.625, -0.70, 0.001), rot(s * math.pi / 2), AMBER, 18)
        turned(z, "chrome", [(0.023, -0.003), (0.024, 0.004), (0.017, 0.006)], at(0.625, -0.70, 0.001), rot(s * math.pi / 2), CHROME, 20)
        # A door mirror on its stalk.
        c = V(s * 0.800, 0.985, -0.455)
        z.tube("chrome", [V(s * 0.735, 0.845, -0.43), V(s * 0.775, 0.905, -0.440), c - V(0, 0.030, 0)], [0.013, 0.008, 0.008], CHROME, 10)
        turned(z, "chrome", [(0.0, -0.046), (0.030, -0.040), (0.050, -0.018), (0.056, 0.004), (0.052, 0.009), (0.048, 0.006)], c, rot(-s * 0.12), CHROME, 32)
        turned(z, "lens", [(0.049, 0.006), (0.0, 0.0065)], c, rot(-s * 0.12), (0.40, 0.44, 0.48), 28)
        z.tube("paint", [V(s * (0.23 + 0.04 * t), lid(0.23 + 0.04 * t, q) - 0.003, q) for t, q in zip(np.linspace(0, 1, 20), np.linspace(-1.78, -0.93, 20))], 0.0065, PAINT, 6)
        z.tube("chrome", [V(s * 0.13 - 0.12, 0.880, -0.700), V(s * 0.13 - 0.02, 0.925, -0.610), V(s * 0.13 + 0.24, 0.950, -0.555)], [0.007, 0.0045, 0.004], CHROME, 6)
    cap = lambda x, y, q: np.hypot(q - 1.60, y - 0.655) - 0.052  # noqa: E731
    seam([side(lambda x, y, q: cap(x, y, q) - 0.0025), lambda x, y, q: -cap(x, y, q) - 0.0025])  # the fuel flap

    # ------------------------------------------------------------ the cabin
    g = kit.Zone("classic car cabin")
    dome = cabin()
    screen = lambda x, y, q: np.where(q < 0.30, meet(x - (0.560 - 0.34 * (y - 0.9)), 0.905 - y, y - 1.215), 1.0)  # noqa: E731
    line = lambda q: 1.213 - 0.35 * np.clip(q - 0.62, 0, 2) ** 1.6 - 0.36 * np.clip(0.26 - q, 0, 1) ** 1.3  # noqa: E731
    slant = lambda y: -0.455 + 1.42 * (y - 0.90)  # noqa: E731
    door = lambda x, y, q: np.where(x > 0.36, meet((slant(y) - q) * 0.58, q - 0.500, 0.897 - y, y - line(q), k=0.016), 1.0)  # noqa: E731
    quarter = lambda x, y, q: np.where(x > 0.36, meet(0.545 - q, (q - 1.135 + 1.10 * (y - 0.90)) * 0.70, 0.897 - y, y - line(q), k=0.018), 1.0)  # noqa: E731
    rear = lambda x, y, q: np.where(q > 0.90, meet(x - (0.545 - 0.30 * (y - 0.9)), 0.925 - y, y - 1.185), 1.0)  # noqa: E731
    paint = dome
    for i, f in enumerate((screen, door, quarter, rear)):
        paint.cut(lambda x, y, q, f=f: -f(x, y, q)).shift(-0.004).both(g, "window", (1, 1, 1))
        piece(dome, band(f, 0.0085), 1).shift(0.0030 + 0.0004 * i).both(g, "chrome", CHROME)
        piece(dome, [lambda *p, f=f: f(*p) + 0.007, lambda *p, f=f: -f(*p) - 0.016], 1).shift(0.0008 + 0.0002 * i).both(g, "rubber", DARK)
        paint = paint.cut(f)
    paint.both(g, "paint", PAINT)
    paint.shift(-0.014).both(g, "hide", (0.52, 0.49, 0.43), True)
    g.box("dark", (0, 0.42, 0.40), (1.26, 0.012, 1.90), (0.09, 0.06, 0.05))
    for s in (-1, 1):
        g.box("hide", (s * 0.610, 0.62, 0.40), (0.03, 0.40, 1.44), kit.shade(TAN, 0.8))
        for c, w, h in ((V(s * 0.31, 0.56, 0.10), 0.46, 0.50), (V(s * 0.28, 0.58, 0.84), 0.50, 0.36)):
            g.soft("hide", c, (w, 0.16, 0.46), 0.055, TAN, n=6)
            g.soft("hide", c + V(0, h / 2 + 0.02, 0.26), (w, h, 0.13), 0.06, TAN, rot(0, -0.27), 7)
            for k in range(-3, 4):
                g.tube("hide", [c + V(k * 0.050, 0.083, -0.17), c + V(k * 0.050, 0.083, 0.16)], 0.0045, kit.shade(TAN, 0.72), 4)
                g.tube("hide", [c + V(k * 0.050, 0.11, 0.150), c + V(k * 0.050, h - 0.04, 0.150 + (h - 0.15) * 0.277)], 0.0045, kit.shade(TAN, 0.72), 4)
    g.box("hide", (0, 0.855, 1.32), (1.10, 0.02, 0.42), kit.shade(TAN, 0.7))
    g.soft("hide", (0, 0.835, -0.42), (1.12, 0.14, 0.24), 0.05, (0.06, 0.055, 0.05), n=5)
    g.box("hide", (0, 0.805, -0.295), (1.06, 0.065, 0.012), (0.26, 0.12, 0.05))
    for x, r in ((-0.40, 0.048), (-0.28, 0.048), (-0.10, 0.027), (-0.03, 0.027), (0.04, 0.027)):
        turned(g, "chrome", [(r * 1.08, 0.0), (r * 1.08, 0.008), (r * 0.96, 0.010)], V(x, 0.822, -0.290), rot(0, -0.1), CHROME, 24)
        turned(g, "lens", [(r * 0.96, 0.006), (0.0, 0.006)], V(x, 0.822, -0.290), rot(0, -0.1), (0.03, 0.03, 0.03), 20)
        g.box("lens", V(x + r * 0.2, 0.822 + r * 0.25, -0.2825), (0.0025, r * 0.9, 0.001), (0.85, 0.85, 0.8), rot(0, 0, -0.6))
    hub, tilt = V(-0.33, 0.845, -0.12), rot(0, -0.42)
    g.tube("hide", [hub + tilt @ V(0.185 * math.cos(a), 0.185 * math.sin(a), 0) for a in np.linspace(0, math.tau, 41)], 0.0115, (0.28, 0.13, 0.05), 10, False)
    for a in (-math.pi / 2, 0.22, math.pi - 0.22):
        g.box("alloy", hub + tilt @ V(0.095 * math.cos(a), 0.095 * math.sin(a), -0.008), (0.175, 0.020, 0.004), ALLOY, tilt @ rot(0, 0, a))
    turned(g, "hide", [(0.034, -0.03), (0.032, -0.004), (0.0, 0.002)], hub, tilt, DARK, 20)
    g.tube("dark", [hub, hub + tilt @ V(0, 0, -0.22)], 0.018, DARK, 10)
    g.tube("chrome", [V(0, 0.44, -0.10), V(0, 0.66, -0.04)], 0.006, CHROME, 8)
    turned(g, "hide", [(0.0, -0.022), (0.018, -0.012), (0.022, 0.004), (0.014, 0.018), (0.0, 0.022)], V(0, 0.675, -0.035), rot(0, -math.pi / 2), (0.28, 0.13, 0.05), 16)
    g.box("dark", (0, 1.185, -0.045), (0.17, 0.045, 0.016), DARK)

    # -------------------------------------------------- what the lift shows
    u = kit.Zone("classic car underside")
    ax = TYRE - DROOP
    bolt = lambda p, r=0.008, h=0.010: turned(u, "alloy", [(r, 0.0), (r, h), (0.0, h)], p, rot(0, math.pi / 2), (0.42, 0.41, 0.39), 6)  # noqa: E731
    for s in (-1, 1):
        for x, q0, q1 in ((0.50, -0.44, 0.80), (0.255, -0.44, 0.88)):  # floor ribs and chassis legs
            u.soft("dark", (s * x, 0.194, (q0 + q1) / 2), (0.075 if x < 0.4 else 0.030, 0.034, q1 - q0), 0.010, kit.shade(SEAL, 1.35), n=4)
        for k in range(7):
            u.box("dark", (s * 0.378, 0.1965, -0.36 + k * 0.18), (0.17, 0.010, 0.022), kit.shade(SEAL, 1.25))
        for q in (-0.52, 0.72):  # jacking points
            u.soft("dark", (s * 0.56, 0.196, q), (0.10, 0.030, 0.12), 0.008, (0.13, 0.13, 0.13), n=3)
        for k in range(5):
            turned(u, "rubber", [(0.026, 0.0), (0.024, 0.006), (0.0, 0.007)], V(s * 0.40, 0.1985, -0.27 + k * 0.27), rot(0, math.pi / 2), DARK, 16)
    # Engine: a ribbed alloy sump, the block above it, bell housing and gearbox.
    u.soft("alloy", (0, 0.40, -1.10), (0.30, 0.34, 0.66), 0.03, IRON, n=4)
    u.soft("alloy", (0, 0.205, -1.20), (0.27, 0.150, 0.42), 0.028, ALLOY, n=6)
    u.soft("alloy", (0, 0.258, -0.92), (0.25, 0.060, 0.22), 0.016, ALLOY, n=4)
    for k in range(9):
        u.box("alloy", (-0.104 + k * 0.026, 0.129, -1.20), (0.005, 0.012, 0.33), ALLOY)
    for k in range(10):
        for s in (-1, 1):
            bolt(V(s * 0.147, 0.276, -1.39 + k * 0.064))
    u.soft("alloy", (0, 0.283, -1.10), (0.315, 0.014, 0.64), 0.005, kit.shade(ALLOY, 0.85), n=3)
    turned(u, "alloy", [(0.019, 0.0), (0.019, 0.012), (0.0, 0.012)], V(0.05, 0.131, -1.05), rot(0, math.pi / 2), (0.50, 0.42, 0.22), 6)
    turned(u, "paint", [(0.0, -0.075), (0.040, -0.072), (0.046, -0.062), (0.046, 0.055), (0.038, 0.062), (0.0, 0.062)][::-1], V(0.215, 0.300, -1.02), rot(0, math.pi / 2), (0.75, 0.38, 0.04), 24)
    turned(u, "alloy", [(0.165, -0.10), (0.172, -0.06), (0.150, 0.02), (0.105, 0.10), (0.098, 0.12)], V(0, 0.330, -0.66), rot(0), ALLOY, 32)
    u.soft("alloy", (0, 0.315, -0.38), (0.185, 0.165, 0.42), 0.035, ALLOY, n=5)
    for k in range(6):
        u.box("alloy", (0, 0.2305, -0.54 + k * 0.062), (0.150, 0.010, 0.006), ALLOY)
    turned(u, "alloy", [(0.075, -0.10), (0.060, 0.02), (0.046, 0.10), (0.046, 0.13)], V(0, 0.315, -0.10), rot(0), ALLOY, 24)
    u.soft("dark", (0, 0.205, -0.26), (0.46, 0.022, 0.075), 0.008, (0.10, 0.10, 0.10), n=3)  # the gearbox's cross member
    for s in (-1, 1):
        bolt(V(s * 0.205, 0.194, -0.26), 0.011)
    # Fan and pulley, seen past the sump.
    turned(u, "alloy", [(0.062, -0.012), (0.062, 0.012), (0.0, 0.012)], V(0, 0.290, -1.455), rot(math.pi), IRON, 24)
    for k in range(6):
        a = math.tau * k / 6
        u.box("alloy", V(0.105 * math.cos(a), 0.400 + 0.105 * math.sin(a), -1.500), (0.13, 0.050, 0.004), (0.62, 0.50, 0.08), rot(0, 0, a) @ rot(0, 0.5))
    # Propeller shaft with its joints.
    u.tube("alloy", [V(0, 0.295, 0.05), V(0, 0.268, 1.00)], 0.031, (0.15, 0.15, 0.155), 20)
    for q, y in ((0.045, 0.297), (0.985, 0.268)):
        turned(u, "alloy", [(0.0, -0.04), (0.044, -0.036), (0.044, -0.012), (0.022, -0.008), (0.022, 0.010), (0.044, 0.014), (0.044, 0.034), (0.0, 0.036)][::-1], V(0, y, q), rot(0), IRON, 16)
    u.box("alloy", (0.031, 0.285, 0.42), (0.004, 0.018, 0.05), ALLOY)  # its balance weight
    # Live rear axle: a cast housing, tubes, leaf springs, dampers, brakes.
    turned(u, "alloy", [(0.0, -0.125), (0.050, -0.120), (0.095, -0.080), (0.122, -0.020), (0.122, 0.030), (0.095, 0.085), (0.0, 0.100)][::-1], V(0, ax, REAR), rot(0), ALLOY, 32)
    for k in range(10):
        a = math.tau * k / 10
        turned(u, "alloy", [(0.007, 0.0), (0.007, 0.010), (0.0, 0.010)], V(0.104 * math.cos(a), ax + 0.104 * math.sin(a), REAR + 0.030), rot(0), IRON, 6)
        u.box("alloy", V(0.112 * math.cos(a), ax + 0.112 * math.sin(a), REAR - 0.045), (0.018, 0.005, 0.10), ALLOY, rot(0, 0, a))
    u.tube("alloy", [V(-0.57, ax, REAR), V(-0.10, ax, REAR), V(0.10, ax, REAR), V(0.57, ax, REAR)], [0.034, 0.042, 0.042, 0.034], IRON, 20)
    for s in (-1, 1):
        for k in range(4):  # leaves, each shorter than the one above
            r = 0.42 - 0.095 * k
            pts = [V(s * 0.455, ax - 0.052 - 0.0095 * k + 0.105 * (t * r / 0.42) ** 2, REAR + 0.02 + t * r) for t in np.linspace(-1, 1, 15)]
            for a, b in zip(pts, pts[1:]):
                d = b - a
                u.box("dark", (a + b) / 2, (0.050, 0.0075, np.linalg.norm(d) + 0.002), (0.11, 0.105, 0.10), rot(0, -math.atan2(d[1], d[2])))
        for q in (-0.028, 0.028):  # U-bolts over the axle
            u.tube("alloy", [V(s * (0.455 - 0.029), ax - 0.100, REAR + q), V(s * (0.455 - 0.029), ax + 0.045, REAR + q), V(s * (0.455 + 0.029), ax + 0.045, REAR + q), V(s * (0.455 + 0.029), ax - 0.100, REAR + q)], 0.0055, ALLOY, 8)
        u.box("dark", (s * 0.455, ax - 0.092, REAR), (0.085, 0.008, 0.095), IRON)
        for q in (REAR - 0.40, REAR + 0.44):
            u.tube("rubber", [V(s * 0.425, ax + 0.055, q), V(s * 0.485, ax + 0.055, q)], 0.021, DARK, 14)
            u.box("dark", (s * 0.455, ax + 0.095, q), (0.072, 0.085, 0.036), SEAL)
        u.tube("paint", [V(s * 0.335, ax - 0.055, REAR + 0.075), V(s * 0.300, ax + 0.105, REAR + 0.130)], 0.024, (0.70, 0.55, 0.05), 16)  # dampers
        u.tube("chrome", [V(s * 0.300, ax + 0.105, REAR + 0.130), V(s * 0.280, ax + 0.240, REAR + 0.165)], 0.010, CHROME, 12)
        # Front: a pressed cross member, lower wishbones, coils, steering.
        a, b = V(s * 0.235, 0.235, FRONT - 0.12), V(s * 0.235, 0.235, FRONT + 0.15)
        ball = V(s * 0.560, ax - 0.085, FRONT)
        for q in (a, b):
            u.tube("dark", [q, ball], [0.021, 0.015], IRON, 12)
            u.tube("rubber", [q - V(0, 0, 0.026), q + V(0, 0, 0.026)], 0.026, DARK, 14)
        turned(u, "rubber", [(0.024, -0.02), (0.027, 0.0), (0.016, 0.022), (0.0, 0.024)], ball, rot(0, -math.pi / 2), DARK, 16)
        u.box("dark", (a + b) / 2 * 0.52 + ball * 0.48 + V(0, 0.012, 0), (0.13, 0.010, 0.135), IRON, rot(0, 0, s * 0.10))
        c, d = V(s * 0.395, 0.225, FRONT), V(s * 0.345, 0.500, FRONT)
        u.tube("paint", [c + (d - c) * t + 0.052 * V(math.cos(w), 0, math.sin(w)) for t, w in zip(np.linspace(0, 1, 100), np.linspace(0, math.tau * 6.5, 100))], 0.0072, (0.04, 0.12, 0.30), 6)
        u.tube("paint", [c, c + (d - c) * 0.6], 0.020, (0.70, 0.55, 0.05), 14)
        u.box("dark", (s * 0.575, ax, FRONT), (0.045, 0.19, 0.075), IRON)  # the upright
        u.tube("alloy", [V(s * 0.20, 0.258, FRONT + 0.225), V(s * 0.555, ax - 0.02, FRONT + 0.135)], [0.010, 0.009], ALLOY, 10)
        u.tube("rubber", [V(s * 0.17, 0.258, FRONT + 0.228), V(s * 0.215, 0.258, FRONT + 0.222), V(s * 0.255, 0.255, FRONT + 0.212)], [0.027, 0.022, 0.014], DARK, 14)
        u.tube("alloy", [V(s * 0.0, 0.200, FRONT - 0.265), V(s * 0.36, 0.200, FRONT - 0.265), V(s * 0.43, 0.205, FRONT - 0.23), V(s * 0.47, 0.205, FRONT - 0.03)], 0.0095, (0.12, 0.12, 0.125), 10)  # anti-roll bar
        u.tube("rubber", [V(s * 0.525, 0.36, FRONT + 0.10), V(s * 0.50, 0.30, FRONT + 0.15), V(s * 0.44, 0.31, FRONT + 0.13)], 0.0055, DARK, 8)
    u.tube("alloy", [V(-0.17, 0.258, FRONT + 0.228), V(0.17, 0.258, FRONT + 0.228)], 0.024, ALLOY, 16)
    u.soft("dark", (0, 0.265, FRONT + 0.02), (0.56, 0.055, 0.085), 0.016, (0.12, 0.12, 0.12), n=5)
    # Tank, with straps and a drain plug, left of the silencer.
    u.soft("dark", (-0.19, 0.262, 1.665), (0.52, 0.095, 0.38), 0.035, (0.14, 0.14, 0.14), n=6)
    for q in (-0.35, -0.03):
        u.box("alloy", (q, 0.2125, 1.665), (0.026, 0.004, 0.385), ALLOY)
    bolt(V(-0.19, 0.215, 1.60), 0.014, 0.012)
    # The exhaust: twin down pipes, a silencer amidships, a box at the back.
    steel = (0.46, 0.43, 0.39)
    for q in (0.0, 0.055):
        u.tube("alloy", [V(0.165 + q * 0.4, 0.39, -1.18 + q * 3), V(0.205 + q * 0.4, 0.27, -1.02 + q * 2), V(0.215 + q * 0.3, 0.175, -0.80 + q), V(0.200, 0.155, -0.50)], 0.017, (0.38, 0.30, 0.24), 12)
    u.tube("alloy", [V(0.200, 0.155, -0.52), V(0.180, 0.150, -0.25), V(0.170, 0.150, 0.02)], 0.023, steel, 16)
    u.tube("alloy", [V(0.170, 0.150, 0.00), V(0.170, 0.150, 0.03), V(0.170, 0.150, 0.51), V(0.170, 0.150, 0.54)], [0.026, 0.060, 0.060, 0.026], steel, 24)
    for q in (0.06, 0.48):
        u.tube("alloy", [V(0.170, 0.150, q - 0.004), V(0.170, 0.150, q + 0.004)], 0.063, kit.shade(steel, 0.8), 24)
    u.tube("alloy", [V(0.170, 0.150, 0.52), V(0.185, 0.152, 0.80), V(0.215, 0.140, 1.00), V(0.235, 0.135, 1.16), V(0.260, 0.165, 1.34), V(0.290, 0.225, 1.46)], 0.022, steel, 16)
    u.tube("alloy", [V(0.290, 0.235, 1.43), V(0.290, 0.235, 1.46), V(0.290, 0.235, 1.80), V(0.290, 0.235, 1.83)], [0.026, 0.072, 0.072, 0.026], steel, 26)
    for x in (0.262, 0.318):
        u.tube("chrome", [V(x, 0.232, 1.82), V(x, 0.232, 2.055)], 0.019, CHROME, 18, False)
        u.tube("dark", [V(x, 0.232, 1.90), V(x, 0.232, 2.040)], 0.0165, DARK, 14)
    for q, x in ((0.66, 0.178), (1.78, 0.290)):  # rubber hangers
        u.tube("rubber", [V(x - 0.022, 0.215, q), V(x - 0.026, 0.150 if q < 1 else 0.20, q), V(x + 0.026, 0.150 if q < 1 else 0.20, q), V(x + 0.022, 0.215, q)], 0.005, DARK, 6)
    # Brake and fuel lines along the floor, and the hand brake's cable.
    for x, col in ((-0.150, (0.52, 0.30, 0.16)), (-0.166, (0.42, 0.43, 0.43))):
        u.tube("alloy", [V(x, 0.30, -0.70), V(x, 0.194, -0.52), V(x, 0.190, 0.2), V(x, 0.190, 0.80), V(x, 0.24, 0.95)], 0.0035, col, 6)
    for k in range(5):
        u.box("alloy", (-0.158, 0.1885, -0.40 + k * 0.28), (0.036, 0.006, 0.012), ALLOY)
    for s in (-1, 1):
        u.tube("dark", [V(0, 0.215, 0.55), V(s * 0.07, 0.195, 0.80), V(s * 0.30, 0.225, 1.02), V(s * 0.52, ax, REAR - 0.03)], 0.004, DARK, 6)

    w = kit.Zone("classic car wheels")
    for zz in (FRONT, REAR):
        for s in (-1, 1):
            wheel(w, s * TRACK, zz)
    buffer = io.BytesIO()
    Image.new("RGBA", (8, 8), (84, 100, 100, 84)).save(buffer, "PNG")
    kit.write({"window": buffer.getvalue()}, "scripts/make-embassy-classic-car.py")


if __name__ == "__main__":
    main()
