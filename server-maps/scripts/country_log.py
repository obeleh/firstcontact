#!/usr/bin/env python3
"""Apply the play-test edits to The Country.

Removes the log walls, the log shelters and one shed listed in
country/removed.json, then replaces the footbridge log over the creek with a
broken, mossy trunk. Boulders stay off the minimap. Writes the new GLB and layout into assets/. See
country/README.md for the inputs.

    python country_log.py SCAN_DIR BASE_MAP BASE_SCENE FC_MAP_CONVERT
"""

import hashlib
import io
import json
import struct
import subprocess
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
M = "dead_tree_trunk_02"  # CC0 scan from Poly Haven, 2K glTF
SZ = 2048  # size of the baked colour textures
TRI = 20000  # triangles per half
LIMIT = 64 * 1024 * 1024  # the game rejects larger scenes


def load(scan):
    j = json.load(open(scan / f"{M}.gltf"))
    B = (scan / f"{M}.bin").read_bytes()

    def a(i):
        a = j["accessors"][i]
        v = j["bufferViews"][a["bufferView"]]
        n = {"SCALAR": 1, "VEC2": 2, "VEC3": 3}[a["type"]]
        t = {5123: "u2", 5125: "u4", 5126: "f4"}[a["componentType"]]
        return (
            np.frombuffer(B, t, a["count"] * n, v.get("byteOffset", 0) + a.get("byteOffset", 0))
            .reshape(-1, n)
            .astype(float if t == "f4" else int)
        )

    p = j["meshes"][0]["primitives"][0]
    A = p["attributes"]
    return a(A["POSITION"]), a(A["NORMAL"]), a(A["TEXCOORD_0"]), a(p["indices"]).reshape(-1, 3)


# scan centre line (read from the measured slices)
CX = [-1.95, -1.43, -1.1, -0.85, -0.59, -0.28, 0.1, 0.4, 1.1, 2.15]
CY = [0.53, 0.39, 0.26, 0.15, 0.20, 0.32, 0.385, 0.40, 0.44, 0.46]
CZ = [0.30, 0.27, 0.15, 0.0, -0.12, -0.15, -0.15, -0.08, -0.03, -0.02]
CR = [0.15, 0.16, 0.165, 0.17, 0.17, 0.17, 0.19, 0.205, 0.21, 0.215]
xs = np.linspace(-1.95, 2.15, 200)
K = np.exp(-0.5 * (np.arange(-12, 13) / 5) ** 2)
K /= K.sum()
sm = lambda v: np.convolve(np.pad(np.interp(xs, CX, v), 12, "edge"), K, "valid")
cy, cz, cr = sm(CY), sm(CZ), sm(CR)


def vnoise(p, s, seed):
    r = np.random.default_rng(seed).random(4096)
    q = p / s
    i = np.floor(q).astype(int)
    f = q - i
    f = f * f * (3 - 2 * f)
    o = 0
    for a in (0, 1):
        for b in (0, 1):
            for c in (0, 1):
                h = (
                    (i[:, 0] + a) * 73856093 ^ (i[:, 1] + b) * 19349663 ^ (i[:, 2] + c) * 83492791
                ) & 4095
                o = o + r[h] * np.where(a, f[:, 0], 1 - f[:, 0]) * np.where(
                    b, f[:, 1], 1 - f[:, 1]
                ) * np.where(c, f[:, 2], 1 - f[:, 2])
    return o


fbm = lambda p, s, seed: (
    (
        vnoise(p, s, seed)
        + 0.5 * vnoise(p, s / 2.1, seed + 1)
        + 0.25 * vnoise(p, s / 4.3, seed + 2)
        + 0.12 * vnoise(p, s / 9, seed + 3)
    )
    / 1.87
)
# the two halves: bank point -> break point for the AXIS, radii, roll, which scan end lies at the break
H = [
    dict(
        a=(-12.15, 2.86, -36.95),
        b=(-0.45, 0.30, -37.78),
        ra=0.80,
        rb=0.70,
        roll=65,
        rev=False,
        belly=-0.10,
        bow=-0.16,
    ),
    dict(
        a=(9.9, 3.08, -37.02),
        b=(-0.62, 0.27, -38.12),
        ra=0.60,
        rb=0.74,
        roll=-62,
        rev=True,
        belly=-0.06,
        bow=0.14,
    ),
]


def axis(h, t):
    a, b = np.array(h["a"]), np.array(h["b"])
    s = np.sin(np.pi * np.clip(t, 0, 1))
    p = a + (b - a) * t[:, None]
    p[:, 1] += h["belly"] * s
    p[:, 2] += h["bow"] * s
    return p


def deform(h, Q):
    x = Q[:, 0]
    r = np.radians(h["roll"])
    dy = Q[:, 1] - np.interp(x, xs, cy)
    dz = Q[:, 2] - np.interp(x, xs, cz)
    u = (x - P[:, 0].min()) / np.ptp(P[:, 0])
    t = u if h["rev"] else 1 - u  # 1 = at the break
    k = (h["ra"] + (h["rb"] - h["ra"]) * t) / np.interp(x, xs, cr)
    up = (dy * np.cos(r) + dz * np.sin(r)) * k
    sd = (-dy * np.sin(r) + dz * np.cos(r)) * k
    if not h["rev"]:
        sd = -sd  # keeps the scan un-mirrored
    R = np.hypot(up, sd)
    lim = 1.15
    f = np.where(R > lim, (lim + (R - lim) * 0.55) / np.maximum(R, 1e-6), 1)
    up, sd = up * f, sd * f
    o = axis(h, t)
    d = axis(h, t + 0.004) - axis(h, t - 0.004)
    d /= np.linalg.norm(d, axis=1)[:, None]
    s = np.cross(d, [0, 1.0, 0])
    s /= np.linalg.norm(s, axis=1)[:, None]
    w = np.cross(s, d)
    ra = h["ra"] + (h["rb"] - h["ra"]) * t
    bins = np.linspace(0, 1, 90)
    tp = np.full(90, np.nan)
    for i, b in enumerate(bins):
        q = (np.abs(t - b) < 0.012) & (np.abs(sd) < 0.30) & (up > 0)
        if q.sum() > 4:
            tp[i] = np.percentile(up[q], 94)
    ok = ~np.isnan(tp)
    tp = np.interp(bins, bins[ok], tp[ok])
    kk = np.exp(-0.5 * (np.arange(-6, 7) / 2) ** 2)
    kk /= kk.sum()
    tp = np.convolve(np.pad(tp, 6, "edge"), kk, "valid")
    ttop = np.interp(t, bins, tp)
    up = np.where(
        up > 0, up * (1 + (np.clip(0.93 * ra / np.maximum(ttop, 0.15), 0.6, 1.9) - 1) * 0.88), up
    )
    c = np.column_stack([up, sd, np.full(len(up), 3.1 + h["rev"])])
    e = np.clip((t - 0.90) / 0.10, 0, 1) ** 1.3
    jag = (
        (vnoise(c, 0.19, 61) - 0.5) * 0.85
        + (vnoise(c, 0.075, 62) - 0.5) * 0.75
        + (vnoise(c, 0.032, 63) - 0.5) * 0.40
    )
    o = o + d * (e * (jag * 0.95 - 0.10 * np.clip(up, 0, 1)))[:, None]
    return o + w * up[:, None] + s * (sd * (1 if d[0, 0] > 0 else -1))[:, None], t


def vnorm(X, I):
    n = np.cross(X[I[:, 1]] - X[I[:, 0]], X[I[:, 2]] - X[I[:, 0]])
    key = np.unique(np.round(P, 5), axis=0, return_inverse=True)[1].ravel()
    o = np.zeros((key.max() + 1, 3))
    for c in range(3):
        np.add.at(o, key[I[:, c]], n)
    o = o[key]
    return o / np.maximum(np.linalg.norm(o, axis=1), 1e-12)[:, None]


def moss(X, n, t, rev):
    """One thin blanket on top, fading down the sides; about half of the upper side."""
    f = fbm(X * np.array([0.75, 1, 1]), 1.5, 11 + rev) + 0.35 * (fbm(X, 0.16, 31) - 0.5)
    up = n[:, 1]
    return np.clip(
        (0.62 * up + f - 0.5 - 0.62 + 0.24 - 0.30 * np.clip((t - 0.72) / 0.28, 0, 1)) / 0.10, 0, 1
    ) * np.clip((up + 0.05) / 0.25, 0, 1)


def bake(job):
    """Bend one half of the scan and bake its wood, moss, grain and wear."""
    global P
    hi, scan, work = job
    scan, work = Path(scan), Path(work)
    P, N, U, I = load(scan)
    h = H[hi]
    rng = np.random.default_rng(7)
    DIF = (
        np.asarray(
            Image.open(scan / f"textures/{M}_diff_2k.jpg")
            .convert("RGB")
            .resize((SZ, SZ), Image.LANCZOS)
        ).astype(float)
        / 255
    )
    MI = (np.asarray(Image.open(HERE / "country/moss.jpg").convert("RGB")) / 255.0) ** 2.2

    def mosscol(Y):
        a = MI[
            ((Y[:, 2] + 0.6 * Y[:, 1]) / 0.9 % 1 * MI.shape[0]).astype(int) % MI.shape[0],
            (Y[:, 0] / 0.9 % 1 * MI.shape[1]).astype(int) % MI.shape[1],
        ]
        return a * (0.75 + 0.5 * fbm(Y, 0.5, 71))[:, None]

    X, t = deform(h, P)
    n = vnorm(X, I)
    print(
        "half",
        hi,
        "x",
        X[:, 0].min().round(2),
        X[:, 0].max().round(2),
        "y",
        X[:, 1].min().round(2),
        X[:, 1].max().round(2),
    )
    # Normals must point away from the axis.
    ax = axis(h, t)
    flip = np.mean(np.einsum("ij,ij->i", n, X - ax)) < 0
    if flip:
        n = -n
    J = I[:, ::-1] if flip else I
    m = moss(X, n, t, h["rev"])
    X = X + n * (m * (0.018 + 0.03 * vnoise(X, 0.07, 5)))[:, None]
    # Bake: scatter samples of every triangle into the atlas, then fill the gaps
    uv = U[J]
    D1, D2 = uv[:, 1] - uv[:, 0], uv[:, 2] - uv[:, 0]
    A = np.abs(D1[:, 0] * D2[:, 1] - D1[:, 1] * D2[:, 0]) * 0.5 * SZ * SZ
    cnt = np.ceil(A * 3 + 3).astype(int)
    ti = np.repeat(np.arange(len(J)), cnt)
    q = rng.random((len(ti), 2))
    q = np.where(q.sum(1, keepdims=True) > 1, 1 - q, q)
    w = np.column_stack([1 - q.sum(1), q])
    e = lambda V: np.einsum("ij,ijk->ik", w, V.reshape(len(V), -1)[J[ti]])
    u2 = e(U)
    px = np.clip((u2[:, 0] * SZ).astype(int), 0, SZ - 1)
    py = np.clip((u2[:, 1] * SZ).astype(int), 0, SZ - 1)
    ix = py * SZ + px
    o = np.full(SZ * SZ, -1)
    o[ix] = np.arange(len(ix))
    have = np.flatnonzero(o >= 0)
    s = o[have]
    Y, nn, tt = e(X)[s], e(n)[s], e(t)[s, 0]
    nn /= np.linalg.norm(nn, axis=1)[:, None]
    c = DIF.reshape(-1, 3)[have] ** 2.2
    lum = c.mean(1, keepdims=True)
    black = np.clip((0.045 - lum) / 0.03, 0, 1)
    c = (
        c * (1 - black) + np.array([0.085, 0.066, 0.050]) * (0.55 + 6 * lum) * black
    )  # burnt-looking patch of the scan -> old wood
    grey = np.clip(
        nn[:, 1:2] * 0.55 + 0.42 + 0.5 * (fbm(Y * np.array([0.4, 1, 1]), 0.5, 81)[:, None] - 0.5),
        0.38,
        0.92,
    )
    c = c * (1 - grey) + lum * np.array([1.02, 1.0, 0.95]) * grey
    c *= np.array([0.84, 0.83, 0.80]) * (
        0.72 + 0.5 * fbm(Y * np.array([0.35, 1, 1]), 0.30, 91)[:, None]
    )
    rel = Y - axis(h, tt)
    L = 11.0
    G = lambda sc, st, sd: vnoise(
        np.column_stack([tt * L / st + 0.15 * rel[:, 1], rel[:, 1], rel[:, 2]]), sc, sd
    )
    g1, g2, g3 = G(0.050, 9, 101), G(0.019, 11, 102), G(0.0085, 9, 103)
    r1 = np.abs(G(0.11, 16, 104) - 0.5)
    crack = np.clip((0.030 - r1) / 0.022, 0, 1) * np.clip(
        (vnoise(Y, 0.55, 105) - 0.42) / 0.15, 0, 1
    )
    grain = np.clip((0.45 * g1 + 0.35 * g2 + 0.20 * g3 - 0.5) * 2.3 + 0.5, 0, 1)
    r2 = np.abs(G(0.23, 22, 108) - 0.5)
    crack = np.maximum(
        crack,
        np.clip((0.022 - r2) / 0.014, 0, 1) * np.clip((vnoise(Y, 0.8, 109) - 0.35) / 0.15, 0, 1),
    )
    bare = 1 - moss(Y, nn, tt, h["rev"])
    c *= ((0.44 + 1.0 * grain) * (1 - 0.80 * crack))[:, None] ** (0.35 + 0.65 * bare[:, None])
    ht = np.zeros(SZ * SZ)
    ht[have] = (grain * 0.8 - 1.1 * crack) * bare + (1 - bare) * (
        0.7 * vnoise(Y, 0.022, 106) + 0.5 * vnoise(Y, 0.010, 107)
    )
    rot = np.clip((tt - 0.86) / 0.12 + 1.2 * (fbm(Y, 0.35, 51) - 0.5), 0, 1)[:, None] * 0.75
    c = c * (1 - rot) + (lum * np.array([1.25, 0.80, 0.52]) + 0.006) * rot
    mm = moss(Y, nn, tt, h["rev"])[:, None]
    lum2 = np.clip(lum / 0.12, 0.45, 1.25)
    c = c * (1 - mm) + mosscol(Y) * (0.55 + 0.45 * lum2) * mm
    edge = (mm * (1 - mm) * 4) * 0.35
    c *= 1 - edge
    wet = np.clip((0.42 - Y[:, 1:2]) / 0.25, 0, 1)
    c *= 1 - 0.55 * wet
    under = np.clip(-nn[:, 1:2], 0, 1)
    c *= 1 - 0.25 * under
    im = np.zeros((SZ * SZ, 3))
    im[have] = np.clip(c, 0, 1) ** (1 / 2.2)
    mask = np.zeros(SZ * SZ, bool)
    mask[have] = 1
    im = im.reshape(SZ, SZ, 3)
    mask = mask.reshape(SZ, SZ)
    for _ in range(10):
        a = np.zeros_like(im)
        k = np.zeros((SZ, SZ))
        for dy, dx in ((0, 1), (0, -1), (1, 0), (-1, 0)):
            r = np.roll(mask, (dy, dx), (0, 1))
            a += np.roll(im, (dy, dx), (0, 1)) * r[..., None]
            k += r
        add = ~mask & (k > 0)
        im[add] = a[add] / k[add][:, None]
        mask |= add
    im[~mask] = [0.2, 0.17, 0.13]
    Image.fromarray((im * 255).round().astype("u1")).save(work / f"half{hi}.png")
    ht = ht.reshape(SZ, SZ)
    mk = np.zeros(SZ * SZ, bool)
    mk[have] = 1
    mk = mk.reshape(SZ, SZ)
    NM = 1536
    gx = np.where(np.roll(mk, 1, 1) & np.roll(mk, -1, 1), np.roll(ht, -1, 1) - np.roll(ht, 1, 1), 0)
    gy = np.where(np.roll(mk, 1, 0) & np.roll(mk, -1, 0), np.roll(ht, -1, 0) - np.roll(ht, 1, 0), 0)
    nm = (
        np.asarray(Image.open(scan / f"textures/{M}_nor_gl_2k.jpg").convert("RGB")).astype(float)
        / 127.5
        - 1
    )
    nm = nm / np.maximum(nm[..., 2:], 0.15)
    nm[..., 0] -= 0.85 * gx
    nm[..., 1] += 0.85 * gy
    nm[..., 2] = 1
    nm /= np.linalg.norm(nm, axis=2, keepdims=True)
    Image.fromarray(((nm + 1) * 127.5).clip(0, 255).astype("u1")).resize(
        (NM, NM), Image.LANCZOS
    ).save(work / f"nrm{hi}.png")
    print("moss share of the upper side", round(float(mm[nn[:, 1] > 0.5].mean()), 2))
    np.savez(work / f"half{hi}.npz", X=X, J=J, U=U)


def light(X, J, U, name):
    import bpy

    """Collapse to TRI triangles; keeps the texture layout."""
    Q, key = np.unique(np.round(X, 5), axis=0, return_inverse=True)
    key = key.ravel()
    F = key[J]
    ok = (F[:, 0] != F[:, 1]) & (F[:, 1] != F[:, 2]) & (F[:, 0] != F[:, 2])
    F = F[ok]
    C = U[J[ok]]
    me = bpy.data.meshes.new(name)
    me.from_pydata(Q.tolist(), [], F.tolist())
    l = me.uv_layers.new(name="u")
    l.data.foreach_set("uv", C.reshape(-1).astype("f4"))
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    m = ob.modifiers.new("d", "DECIMATE")
    m.ratio = TRI / len(F)
    m.use_collapse_triangulate = True
    e = ob.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
    n = len(e.polygons)
    V = np.empty(len(e.vertices) * 3, "f4")
    e.vertices.foreach_get("co", V)
    V = V.reshape(-1, 3)
    L = np.empty(n * 3, "i4")
    e.loops.foreach_get("vertex_index", L)
    uv = np.empty(n * 6, "f4")
    e.uv_layers[0].data.foreach_get("uv", uv)
    uv = uv.reshape(-1, 2)
    F = L.reshape(-1, 3)
    fn = np.cross(V[F[:, 1]] - V[F[:, 0]], V[F[:, 2]] - V[F[:, 0]])
    N = np.zeros_like(V)
    for c in range(3):
        np.add.at(N, F[:, c], fn)
    N /= np.maximum(np.linalg.norm(N, axis=1), 1e-12)[:, None]
    rec = np.column_stack([L, np.round(uv * 65535)]).astype("i8")
    u, f, inv = np.unique(rec, axis=0, return_index=True, return_inverse=True)
    print(name, "tris", n, "verts", len(u))
    return (
        V[u[:, 0]],
        N[u[:, 0]],
        u[:, 1:].astype("u2"),
        np.full((len(u), 4), 255, "u1"),
        inv.ravel().astype("u2"),
    )


R = np.random.default_rng(23)
FV, FN, FU, FC, FI = [], [], [], [], []


def shard(p, d, L, w, th, bend, tint):
    """Tapered, slightly curved fibre with a ragged end: 5 rings of 4 corners."""
    d = d / np.linalg.norm(d)
    a = np.cross(d, R.normal(size=3))
    a /= np.linalg.norm(a)
    b = np.cross(d, a)
    k = 6
    u0 = R.random() * 0.9
    v0 = R.random() * 0.6
    pts = []
    for i in range(k):
        t = i / (k - 1)
        c = p + d * L * t + bend * L * t * t
        s = (1 - t**1.6) * (0.85 + 0.3 * R.random()) + 0.03
        pts.append(
            [c + a * w * s * x + b * th * s * y for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
        )
    for f in range(4):
        st = len(FV)
        q = [[pts[i][f], pts[i][(f + 1) % 4]] for i in range(k)]
        n = np.cross(q[1][0] - q[0][0], q[0][1] - q[0][0])
        n /= max(np.linalg.norm(n), 1e-9)
        mid = (pts[0][f] + pts[0][(f + 1) % 4]) / 2 - p
        if n @ mid < 0:
            n = -n
        for i in range(k):
            for e in (0, 1):
                FV.append(q[i][e])
                FN.append(n)
                FU.append((v0 + i / (k - 1) * min(L * 0.35, 0.39), u0 + 0.1 * e * min(1, w / 0.05)))
                FC.append(
                    [*(np.clip(tint * (0.5 + 0.5 * min(1, i / 2)), 0, 1) * 255).astype(int), 255]
                )
        for i in range(k - 1):
            a0 = st + 2 * i
            FI.extend([a0, a0 + 2, a0 + 1, a0 + 1, a0 + 2, a0 + 3])


def bundle(c, d, rx, ry, count, lmin, lmax, seed):
    d = np.array(d, float)
    d /= np.linalg.norm(d)
    s = np.cross(d, [0, 1, 0])
    s /= np.linalg.norm(s)
    u = np.cross(s, d)
    ph = R.random(5) * 6.28
    for i in range(count):
        a = R.random() * 6.283
        r = np.sqrt(R.uniform(0.12, 1))
        clump = 0.5 + 0.5 * np.sin(a * 3 + ph[0]) * np.cos(a * 2 + ph[1])
        p = np.array(c) + s * np.cos(a) * r * rx + u * np.sin(a) * r * ry - d * 0.35
        up = np.sin(a) * r
        L = (lmin + (lmax - lmin) * clump * R.random() ** 0.7) * (
            0.45 if up > 0.35 else 1
        )  # short on top, so the crossing stays clear
        dd = d + 0.16 * (s * np.cos(a) + u * np.sin(a)) * r + R.normal(size=3) * 0.10
        w = R.uniform(0.006, 0.024) * (2.4 if R.random() < 0.14 else 1)
        col = np.array(
            [
                [0.95, 0.90, 0.82],
                [0.70, 0.63, 0.55],
                [0.50, 0.43, 0.36],
                [0.36, 0.31, 0.27],
                [0.78, 0.60, 0.46],
            ][R.integers(5)]
        ) * R.uniform(0.55, 1.0)
        shard(
            p,
            dd,
            L + 0.35,
            w,
            w * R.uniform(0.25, 0.6),
            R.normal(size=3) * 0.10 + np.array([0, -0.06, 0]),
            col,
        )


def strands():
    global FV, FN, FU, FC, FI
    bundle((-1.15, 0.50, -37.80), (0.975, -0.215, -0.06), 0.52, 0.50, 210, 0.15, 1.0, 1)
    bundle((-0.15, 0.38, -38.10), (-0.96, -0.22, 0.05), 0.56, 0.54, 210, 0.15, 0.95, 2)
    for n_ in range(
        64
    ):  # torn strands and slabs still hanging between the halves, where you step across
        e = R.random() < 0.5
        z = R.uniform(-0.46, 0.46)
        y = 0.88 - 0.6 * z * z - R.uniform(0, 0.34)
        big = n_ < 20
        w = R.uniform(0.045, 0.10) if big else R.uniform(0.010, 0.032)
        th = R.uniform(0.016, 0.040) if big else R.uniform(0.006, 0.016)
        L = R.uniform(0.45, 1.45)
        c = (
            np.array([0.50, 0.455, 0.40])
            * R.uniform(0.45, 1.25)
            * (np.array([1.1, 0.92, 0.78]) if R.random() < 0.25 else 1)
        )
        dv = np.array([0, -0.10 + R.normal() * 0.09, (-0.16 if e else 0.16) + R.normal() * 0.17])
        dv[0] = 1.0 if e else -1.0
        shard(
            np.array([-1.25 - R.random() * 0.25, y + 0.06, -37.84 + z])
            if e
            else np.array([0.15 + R.random() * 0.25, y + 0.06, -38.06 + z]),
            dv,
            L,
            w,
            th,
            R.normal(size=3) * 0.10,
            c,
        )
    FV = np.array(FV, "f4")
    FN = np.array(FN, "f4")
    FU = np.round(np.clip(np.array(FU), 0, 1) * 65535).astype("u2")
    FC = np.array(FC, "u1")
    FI = np.array(FI, "u2")
    return FV, FN, FU, FC, FI


def jpg(im, q):
    b = io.BytesIO()
    im.convert("RGB").save(b, "JPEG", quality=q, optimize=True)
    return b.getvalue()


def fibre_texture():
    r = np.random.default_rng(3)
    h, w = 512, 512
    f = np.zeros((h, w))
    yy = np.arange(h)[:, None]
    for s, a in ((3, 0.5), (8, 0.6), (24, 0.5), (1, 0.35)):
        line = r.normal(size=h // s + 3)
        wob = np.cumsum(r.normal(size=(1, w)) * 0.10, 1)
        wob -= np.linspace(0, 1, w) * wob[:, -1:]
        f += a * np.interp(((yy + wob * 3) % h) / s, np.arange(len(line)), line)
    f += 0.25 * np.repeat(r.normal(size=(h, w // 16)), 16, 1)
    f = (f - f.min()) / np.ptp(f)
    col = (
        np.array([0.15, 0.112, 0.085]) * (1 - f[..., None])
        + np.array([0.60, 0.54, 0.46]) * f[..., None]
    )
    return jpg(Image.fromarray((col * 255).astype("u1")), 80)


CT = {5121: "u1", 5123: "<u2", 5125: "<u4", 5126: "<f4"}
NC = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}
WELD = {"stone", "Bedded limestone", "board", "log", "bark", "end", "Mineral"}


class Scene:
    """The map GLB with one array per accessor."""

    def __init__(self, path):
        b = path.read_bytes()
        n = struct.unpack("<I", b[12:16])[0]
        self.j = j = json.loads(b[20 : 20 + n])
        B = b[28 + n :]
        view = lambda i: B[j["bufferViews"][i].get("byteOffset", 0) :][
            : j["bufferViews"][i]["byteLength"]
        ]
        self.data = [
            np.frombuffer(
                view(a["bufferView"]),
                CT[a["componentType"]],
                a["count"] * NC[a["type"]],
                a.get("byteOffset", 0),
            ).reshape(a["count"], -1)
            for a in j["accessors"]
        ]
        self.images = [view(i["bufferView"]) for i in j["images"]]

    def add(self, d, t, ct, **x):
        self.j["accessors"].append({"componentType": ct, "type": t, **x})
        self.data.append(d.reshape(len(d), -1))
        return len(self.data) - 1

    def texture(self, b):
        j = self.j
        self.images.append(b)
        j["images"].append({"mimeType": "image/jpeg"})
        s = j["textures"][0].get("sampler")
        j["textures"].append(
            {"source": len(j["images"]) - 1, **({} if s is None else {"sampler": s})}
        )
        return len(j["textures"]) - 1

    def prune(self, cut):
        """Drop the removed nodes and triangles, then share identical vertices."""
        j = self.j
        gone = set(cut["nodes"])
        use = {}
        for p in (p for m in j["meshes"] for p in m["primitives"]):
            for a in (*p["attributes"].values(), p["indices"]):
                use[a] = use.get(a, 0) + 1
        changed = set()
        for c in cut["triangles"]:
            nd = j["nodes"][c["node"]]
            assert nd["name"] == c["name"]
            p = j["meshes"][nd["mesh"]]["primitives"][c["primitive"]]
            i = p["indices"]
            assert all(use[a] == 1 for a in (i, *p["attributes"].values()))
            F = self.data[i].reshape(-1, 3)
            k = np.ones(len(F), bool)
            for s, e in c["ranges"]:
                k[s:e] = False
            self.data[i] = F[k].reshape(-1, 1)
            changed.add(i)
        for p in (p for m in j["meshes"] for p in m["primitives"]):
            A = list(p["attributes"].values())
            i = p["indices"]
            if (
                i not in changed
                and j["materials"][p["material"]]["name"] not in WELD
                or any(use[a] != 1 for a in (i, *A))
            ):
                continue
            used = np.unique(self.data[i])
            D = np.column_stack(
                [
                    np.ascontiguousarray(self.data[a][used]).view("u1").reshape(len(used), -1)
                    for a in A
                ]
            )
            D = np.ascontiguousarray(D)
            _, first, inv = np.unique(
                D.view(f"V{D.shape[1]}").ravel(), return_index=True, return_inverse=True
            )
            o = np.argsort(first)
            rank = np.empty(len(o), int)
            rank[o] = np.arange(len(o))
            to = np.zeros(used.max() + 1, int)
            to[used] = rank[inv.ravel()]
            self.data[i] = to[self.data[i]].astype(self.data[i].dtype)
            for a in A:
                self.data[a] = self.data[a][used[first[o]]]
            q = j["accessors"][p["attributes"]["POSITION"]]
            d = self.data[p["attributes"]["POSITION"]]
            q["min"], q["max"] = d.min(0).tolist(), d.max(0).tolist()
        assert gone <= {n.get("name") for n in j["nodes"]}
        keep = [i for i, n in enumerate(j["nodes"]) if n.get("name") not in gone]
        assert len(j["nodes"]) - len(keep) == len(gone) and not any(
            "children" in n for n in j["nodes"]
        )
        to = {o: n for n, o in enumerate(keep)}
        j["nodes"] = [j["nodes"][i] for i in keep]
        j["scenes"][0]["nodes"] = [to[i] for i in j["scenes"][0]["nodes"] if i in to]
        ms = sorted({n["mesh"] for n in j["nodes"] if "mesh" in n})
        to = {o: n for n, o in enumerate(ms)}
        j["meshes"] = [j["meshes"][i] for i in ms]
        for n in j["nodes"]:
            if "mesh" in n:
                n["mesh"] = to[n["mesh"]]

    def pack(self):
        """Serialise the accessors still in use, storing identical data once."""
        j = self.j
        order = []
        prims = [p for m in j["meshes"] for p in m["primitives"]]
        for p in prims:
            order += [a for a in (*p["attributes"].values(), p["indices"]) if a not in order[-9:]]
        order = list(dict.fromkeys(order))
        to = {o: n for n, o in enumerate(order)}
        seen = {}
        out = bytearray()
        views = []

        def put(b):
            k = hashlib.sha256(b).digest()
            if k not in seen:
                out.extend(b"\0" * (-len(out) % 4))
                seen[k] = len(views)
                views.append({"buffer": 0, "byteOffset": len(out), "byteLength": len(b)})
                out.extend(b)
            return seen[k]

        acc = []
        for o in order:
            q = dict(j["accessors"][o])
            q.pop("byteOffset", None)
            d = self.data[o]
            acc.append({**q, "bufferView": put(d.tobytes()), "count": len(d)})
        for p in prims:
            p["attributes"] = {k: to[v] for k, v in p["attributes"].items()}
            p["indices"] = to[p["indices"]]
        for im, b in zip(j["images"], self.images):
            im["bufferView"] = put(bytes(b))
        out.extend(b"\0" * (-len(out) % 4))
        j["accessors"], j["bufferViews"], j["buffers"] = acc, views, [{"byteLength": len(out)}]
        js = json.dumps(j, separators=(",", ":")).encode()
        js += b" " * (-len(js) % 4)
        total = 28 + len(js) + len(out)
        if total > LIMIT:
            raise SystemExit(f"scene is {total - LIMIT} bytes over the limit")
        return (
            b"glTF"
            + struct.pack("<II", 2, total)
            + struct.pack("<I", len(js))
            + b"JSON"
            + js
            + struct.pack("<I", len(out))
            + b"BIN\0"
            + bytes(out)
        )


def add_log(s, parts, images):
    west, east, fibres = images
    j = s.j
    for name, (V, N, T, C, F), (col, nrm) in zip(
        ("creeklog-west", "creeklog-east", "creeklog-fibres"), parts, (west, east, (fibres, None))
    ):
        m = {
            "name": name,
            "doubleSided": True,
            "pbrMetallicRoughness": {
                "baseColorTexture": {"index": s.texture(col)},
                "metallicFactor": 0,
                "roughnessFactor": 0.93,
            },
        }
        if nrm:
            m["normalTexture"] = {"index": s.texture(nrm)}
        j["materials"].append(m)
        V = V.astype("<f4")
        T = T.astype("<u2")
        p = {
            "attributes": {
                "POSITION": s.add(V, "VEC3", 5126, min=V.min(0).tolist(), max=V.max(0).tolist()),
                "NORMAL": s.add(N.astype("<f4"), "VEC3", 5126),
                "TEXCOORD_0": s.add(T, "VEC2", 5123, normalized=True),
                "COLOR_0": s.add(C, "VEC4", 5121, normalized=True),
            },
            "indices": s.add(F.astype("<u2").reshape(-1, 1), "SCALAR", 5123),
            "material": len(j["materials"]) - 1,
        }
        j["meshes"].append({"name": name, "primitives": [p]})
        j["nodes"].append({"name": name, "mesh": len(j["meshes"]) - 1})
        j["scenes"][0]["nodes"].append(len(j["nodes"]) - 1)


def quat(m):
    w = np.sqrt(max(0, 1 + m[0, 0] + m[1, 1] + m[2, 2])) / 2
    return [
        round(float(v), 5)
        for v in (
            (m[2, 1] - m[1, 2]) / (4 * w),
            (m[0, 2] - m[2, 0]) / (4 * w),
            (m[1, 0] - m[0, 1]) / (4 * w),
            w,
        )
    ]


def walkway(trunks):
    """Twenty collision boxes along the smoothed top of the finished trunks."""
    pts = []
    for V, _, _, _, F in trunks:
        V = V.astype(float)
        T = V[F.reshape(-1, 3).astype(int)]
        n = np.cross(T[:, 1] - T[:, 0], T[:, 2] - T[:, 0])
        a = np.linalg.norm(n, axis=1) / 2
        r = np.random.default_rng(1)
        c = np.ceil(a * 900 + 1).astype(int)
        k = np.repeat(np.arange(len(T)), c)
        q = r.random((len(k), 2))
        q = np.where(q.sum(1, keepdims=True) > 1, 1 - q, q)
        pts.append(np.einsum("ij,ijk->ik", np.column_stack([1 - q.sum(1), q]), T[k]))
    P = np.vstack(pts)

    def czl(x):  # middle of the walking line: west half, blend over the break, east half
        w = (
            -37.05
            + (-37.78 + 37.05) * np.clip((x + 12.15) / 11.7, 0, 1)
            - 0.16 * np.sin(np.pi * np.clip((x + 12.15) / 11.7, 0, 1))
        )
        e = (
            -37.02
            + (-38.12 + 37.02) * np.clip((9.75 - x) / 10.37, 0, 1)
            + 0.14 * np.sin(np.pi * np.clip((9.75 - x) / 10.37, 0, 1))
        )
        t = np.clip((x + 1.3) / 1.6, 0, 1)
        t = t * t * (3 - 2 * t)
        return w * (1 - t) + e * t

    xs = np.arange(-12.2, 9.81, 0.1)
    h = []
    for x in xs:
        m = (abs(P[:, 0] - x) < 0.12) & (abs(P[:, 2] - czl(x)) < 0.24)
        h.append(np.percentile(P[m][:, 1], 96) if m.sum() > 5 else np.nan)
    h = np.array(h)
    ok = ~np.isnan(h)
    h = np.interp(xs, xs[ok], h[ok])
    k = np.exp(-0.5 * (np.arange(-9, 10) / 4) ** 2)
    k /= k.sum()
    sm = np.convolve(np.pad(h, 9, "edge"), k, "valid")
    knots = np.linspace(-12.2, 9.8, 21)
    ky = np.interp(knots, xs, sm)
    boxes = []
    for i in range(20):
        a = np.array([knots[i], ky[i], czl(knots[i])])
        b = np.array([knots[i + 1], ky[i + 1], czl(knots[i + 1])])
        v = b - a
        L = np.linalg.norm(v)
        v /= L
        s = np.cross(v, [0, 1, 0])
        s /= np.linalg.norm(s)
        u = np.cross(s, v)
        c = (a + b) / 2 - u * 0.28
        boxes.append(
            {
                "name": "timber",
                "pos": [round(float(q), 5) for q in c],
                "rot": quat(np.column_stack([v, u, s])),
                "size": [round(float(L) + 0.10, 5), 0.56, 0.94],
                "color": 5851447,
                "collision_only": True,
            }
        )
    return boxes


def chart(layout, converter):
    """Bake the minimap without the collision mesh, which holds only boulders."""
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "the-country.map.json"
        bare = {k: v for k, v in layout.items() if k not in ("collision_mesh", "minimap")}
        path.write_text(json.dumps(bare), encoding="utf8")
        subprocess.run([converter, "--add-minimap", "--input", str(path)], check=True)
        return json.loads(path.read_text(encoding="utf8"))["minimap"]


def main():
    scan, base_map, base_scene = map(Path, sys.argv[1:4])
    cut = json.loads((HERE / "country/removed.json").read_text())
    assert base_scene.name == cut["base_scene"]
    layout = json.loads(base_map.read_text(encoding="utf8"))
    scene = Scene(base_scene)
    scene.prune(cut)
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        with ProcessPoolExecutor(2) as pool:
            list(pool.map(bake, [(i, str(scan), tmp) for i in (0, 1)]))
        halves = [np.load(work / f"half{i}.npz") for i in (0, 1)]
        trunks = [light(z["X"], z["J"], z["U"], n) for z, n in zip(halves, "we")]
        pics = [
            [jpg(Image.open(work / f"half{i}.png"), 78), jpg(Image.open(work / f"nrm{i}.png"), 72)]
            for i in (0, 1)
        ]
        for z in halves:
            z.close()
    add_log(scene, [*trunks, strands()], [*pics, fibre_texture()])
    glb = scene.pack()
    name = "fc-" + hashlib.sha256(glb).hexdigest() + ".glb"
    solids = layout["solids"]
    old = [
        i
        for i, s in enumerate(solids)
        if s["name"] == "timber"
        and s.get("collision_only")
        and abs(s["pos"][0]) < 11
        and -39 < s["pos"][2] < -36
    ]
    assert len(old) == 20 and old[-1] - old[0] == 19
    solids[old[0] : old[-1] + 1] = walkway(trunks)
    gone = cut["solids"]
    assert not set(gone) & set(old)
    for o in layout["scene_objects"].values():
        assert o["solid"] not in gone
        o["solid"] -= sum(g < o["solid"] for g in gone)
    layout["solids"] = [s for i, s in enumerate(solids) if i not in set(gone)]
    layout["visual_scene"] = name
    layout["minimap"] = chart(layout, str(Path(sys.argv[4]).resolve()))
    (ROOT / "assets" / name).write_bytes(glb)
    (ROOT / "assets/maps/the-country.map.json").write_text(
        json.dumps(layout, separators=(",", ":")), encoding="utf8", newline="\n"
    )
    print(name, len(glb), "bytes,", (LIMIT - len(glb)) // 1024, "KB below the limit")


if __name__ == "__main__":
    main()
