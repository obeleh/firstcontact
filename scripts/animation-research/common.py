import os, sys, math
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fbxparse as F

FPS = 30.0


def pos(W):
    return (W[0][3], W[1][3], W[2][3])


def sample(path, names, fps=FPS):
    s = F.Scene(path)
    lo, hi = s.time_range()
    n = int(round((hi - lo) * fps)) + 1
    frames = []
    ids = {nm: s.by_name[nm] for nm in names if nm in s.by_name}
    for i in range(n):
        t = lo + i / fps
        cache = {}
        fr = {}
        for nm, mid in ids.items():
            fr[nm] = s.world(mid, t, cache)
        frames.append(fr)
    return s, frames


def yaw_of(v):
    # heading in the horizontal XZ plane (Y up), degrees; 0 = +Z, +90 = +X
    return math.degrees(math.atan2(v[0], v[2]))


def sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def facing(left, right):
    # forward = up x (right - left)?  With Y up: fwd = cross(lr, up) where lr = left - right
    lr = sub(left, right)
    f = cross((0, 1, 0), lr)
    # cross(up, left-right): for a figure facing +Z with left at +X, lr=+X, up x X = -Z -> flip
    return (-f[0], -f[1], -f[2])


def unwrap(seq):
    out, off, prev = [], 0.0, None
    for a in seq:
        if prev is not None:
            d = a + off - prev
            if d > 180:
                off -= 360
            elif d < -180:
                off += 360
        out.append(a + off)
        prev = out[-1]
    return out


def stats(xs):
    m = sum(xs) / len(xs)
    return min(xs), max(xs), m, max(xs) - min(xs)


def dominant_period(xs, fps=FPS, lo=0.3, hi=20.0):
    # crude autocorrelation period estimate
    n = len(xs)
    m = sum(xs) / n
    x = [v - m for v in xs]
    var = sum(v * v for v in x) or 1e-9
    best, bl = None, None
    prev = 1.0
    peaks = []
    ac = []
    for lag in range(1, n // 2):
        c = sum(x[i] * x[i + lag] for i in range(n - lag)) / var * n / (n - lag)
        ac.append((lag, c))
    for i in range(1, len(ac) - 1):
        lag, c = ac[i]
        if ac[i - 1][1] < c >= ac[i + 1][1] and c > 0.2 and lo <= lag / fps <= hi:
            peaks.append((lag / fps, c))
    return peaks[:3]
