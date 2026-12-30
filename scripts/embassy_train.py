"""The train at the Embassy's station: a three-car electric unit that has seen some years.

make-embassy-railway.py builds it with `make(env)`, where `env` is that
script's own namespace: its paints, its measures and its lists of lamps and
collision boxes.
"""

import math
import random
from types import SimpleNamespace

LONG, GAP, HALF, SOUTH, TALL = 17.2, 0.7, 1.38, -45.5, 2.94
WAIST = 1.10  # above it the nose rakes back
YELLOW, NAVY, GREY, SKIRT = 0xE2AC1C, 0x1B2F6B, 0x7C8084, 0x33363A


def linear(rgb):
    return [((c / 255 + 0.055) / 1.055) ** 2.4 if c > 10 else c / 255 / 12.92 for c in ((rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255)]


def step(a, b, x):
    t = min(1, max(0, (x - a) / (b - a)))
    return t * t * (3 - 2 * t)


def make(env, p):
    e = SimpleNamespace(**env)
    from mathutils import Vector, noise

    kit, box, rod, tube, lathe, add = e.kit, e.box, e.rod, e.tube, e.lathe, e.add
    rng = random.Random(1964)
    track, low = e.TRACK, e.RAIL + 0.78
    m = kit.material
    p.update(body=m("Train bodywork", YELLOW, 0.05, 0.42), gasket=m("Window rubber", 0x141516, 0.0, 0.75), chrome=m("Lamp bezel", 0xB9BCBE, 0.9, 0.22),
             lens=m("Lamp lens", 0xDDE4E8, 0.1, 0.08), ruby=m("Tail lens", 0x7A0D12, 0.0, 0.12), rusty=m("Rust streak", 0x7A4A22, 0.0, 0.9), soot=m("Soot streak", 0x8A6A20, 0.0, 0.85),
             primer=m("Bare primer", 0x8B8474, 0.0, 0.8), decal=m("Train lettering", 0x16275C, 0.0, 0.45), cream=m("Train lettering light", 0xE9E4D2, 0.0, 0.45), hose=m("Brake hose", 0x18191A, 0.0, 0.8),
             bellows=m("Gangway bellows", 0x202224, 0.0, 0.9), saloon=m("Saloon dusk", 0x1A2023, 0.0, 0.9), tubes=m("Saloon lamps", 0x8C8A78, 0.0, 0.8), seat=m("Seat plush", 0x24407A, 0.0, 0.95), cloth=m("Headrest cloth", 0x8B8E86, 0.0, 0.95),
             tinted=m("Dusty glass", 0x0E1416, 0.0, 0.06, 0.42), spring=m("Springs", 0x54483A, 0.3, 0.8), tread=m("Wheel tread", 0x8A8580, 0.85, 0.3), hazard=m("Step yellow", 0xD9A514, 0.0, 0.6))
    dust, rust, deep, chalk = (Vector(linear(c)) for c in (0x4A3A2B, 0x7A4522, 0x2B2824, 0xD8CDA8))

    def wear(base, seed):
        base = Vector(linear(base))
        s = Vector((seed * 5.1, seed * 2.3, seed * 9.7))

        def colour(v):
            y = v.y - low
            q = Vector(v) + s
            broad = noise.fractal(q * 0.55, 0.9, 2.0, 4)
            fine = noise.fractal(q * 3.6, 0.9, 2.0, 3)
            run = noise.fractal(Vector((q.x * 0.6, q.y * 0.35, q.z * 3.4)), 0.9, 2.0, 3)
            c = base * (1.0 + 0.16 * broad + 0.05 * fine)
            c = c.lerp(chalk, 0.16 * step(-0.1, 0.6, broad) * step(0.4, 2.2, y))  # bleached by the sun
            c = c.lerp(dust, 0.62 * step(0.85, -0.25, y + 0.35 * broad + 0.16 * fine))  # brake dust from the wheels
            c = c.lerp(deep, 0.46 * step(0.10, 0.55, run) * step(0.25, 2.3, y))  # dirt washed down from the roof
            c = c.lerp(rust, 0.75 * step(0.42, 0.68, fine * 0.6 + broad * 0.3 + 0.38 * step(0.25, -0.3, y)))
            return c

        return colour

    def paint(obj, colour):
        layer = obj.data.attributes.new("paint", "FLOAT_VECTOR", "POINT")
        for v, d in zip(obj.data.vertices, layer.data):
            d.vector = colour(v.co)
        return obj

    # Half a cross-section from the skirt to the crown: (x, y above the floor).
    r, cx, cy = 0.60, HALF - 0.60, TALL - 0.60 - 0.10
    curve = [(cx + r * math.cos(math.radians(a)), cy + r * math.sin(math.radians(a))) for a in range(0, 91, 9)]
    crown = [(cx * (1 - k / 6), TALL - 0.10 + 0.10 * math.sin(math.pi / 2 * k / 6)) for k in range(1, 7)]

    def line(a, b, n):
        return [(a[0] + (b[0] - a[0]) * k / n, a[1] + (b[1] - a[1]) * k / n) for k in range(n + 1)]

    bands = [
        (SKIRT, line((HALF - 0.12, -0.34), (HALF - 0.012, -0.02), 3)),
        (NAVY, line((HALF, -0.02), (HALF, 0.42), 4)),
        (YELLOW, line((HALF, 0.42), (HALF, 0.98), 5)),
        (NAVY, line((HALF, 0.98), (HALF, 1.06), 1)),
        (YELLOW, line((HALF, 1.06), (HALF, cy), 10) + curve[1:4]),
        (GREY, curve[3:] + crown),
    ]

    def rake(x, y, d):
        """The body `d` behind the tip of a nose, narrowed and laid back."""
        u = max(0.0, 1 - d / 2.1)
        x *= 1 - 0.27 * u ** 2.6
        if y > WAIST:
            y = WAIST + (y - WAIST) * (1 - 0.66 * u ** 3.4)
        return x, y

    for c in range(3):
        z1 = SOUTH - c * (LONG + GAP)
        z0 = z1 - LONG
        nose = {0: 1, 2: -1}.get(c, 0)
        tip = z1 if nose > 0 else z0
        far = lambda z, nose=nose, tip=tip: abs(tip - z) if nose else 9.0  # noqa: E731
        stops = [z0 + LONG * k / 116 for k in range(117)]
        if nose:
            stops = sorted(stops + [tip - nose * d for d in (0.03, 0.09, 0.22, 0.37, 0.52, 0.66)])
        for s in (-1, 1):
            for b, (tone, pts) in enumerate(bands):
                rows = []
                for z in stops:
                    d = far(z)
                    ring = [rake(x, y, d) for x, y in pts]
                    rows.append([(track + s * x, low + y, z) for x, y in ring])
                n = len(rows[0])
                verts = [q for row in rows for q in row]
                faces = [(i * n + j, i * n + j + 1, (i + 1) * n + j + 1, (i + 1) * n + j) for i in range(len(rows) - 1) for j in range(n - 1)]
                obj = add("skin", verts, faces, p["body"], 50)
                inside = Vector((track, low + 1.2, (z0 + z1) / 2))
                if sum((f.center - inside).dot(Vector((f.normal.x, f.normal.y, 0))) * f.area for f in obj.data.polygons) < 0:
                    obj.data.flip_normals()
                paint(obj, wear(tone, c * 3 + s + 2))
        a, b = z0 + (2.3 if nose < 0 else 0.25), z1 - (2.3 if nose > 0 else 0.25)
        ends = [z for z in (z0, z1) if not nose or z != tip]
        for z in ends:  # flat ends with a bellows between the cars
            w = 1 if z == z1 else -1
            outline = [(HALF - 0.12, -0.34), (HALF, 0.0), (HALF, cy)] + curve[1:] + crown
            ring = [(track + x, low + y, z) for x, y in outline] + [(track - x, low + y, z) for x, y in reversed(outline[:-1])]
            cap = add("end", ring, [tuple(range(len(ring)))], p["under"], 20)
            if cap.data.polygons[0].normal.z * w < 0:
                cap.data.flip_normals()
            if (c, w) in ((0, -1), (1, -1), (1, 1), (2, 1)):
                for k in range(3):
                    q0, q1 = sorted((z + w * (0.02 + k * 0.115), z + w * (0.10 + k * 0.115)))
                    box((track - 0.72, low - 0.12, q0), (track + 0.72, low + 2.42, q1), p["bellows"], 0.03, 1)
                box((track - 0.66, low - 0.06, min(z, z + w * 0.35)), (track + 0.66, low + 2.34, max(z, z + w * 0.35)), p["gasket"], 0.0)
                for s in (-1, 1):
                    tube([(track + s * 1.0, low - 0.25, z), (track + s * 1.02, low - 0.42, z + w * 0.18), (track + s * 1.0, low - 0.36, z + w * 0.35)], 0.025, p["hose"], 8)

        for s in (-1, 1):
            side(e, p, kit, rng, s, c, z0, z1, a, b, track, low, nose)
        if nose:
            front(e, p, kit, tip, nose, track, low, rake, wear, paint, curve, crown)
        roof(e, p, z0, z1, a, b, track, low, c)
        under(e, p, kit, z0, z1, track, low)
        e.solid("metal", (track - HALF, e.RAIL + 0.3, z0), (track + HALF, low + TALL, z1), 0x42484A, True)


def side(e, p, kit, rng, s, c, z0, z1, a, b, track, low, nose):
    """Doors, windows, seams, lettering and the marks of use on one side of a car."""
    turn = 1 if s < 0 else -1  # what a passer-by reads left to right
    at = lambda u, v, d: (track + s * (HALF + d), low + v, u)  # noqa: E731

    def plate(u0, u1, v0, v1, d0, d1, mat, r=0.0, bevel=0.0):
        pts = kit.rounded(u0, v0, u1, v1, r, 4) if r else [(u0, v0), (u1, v0), (u1, v1), (u0, v1)]
        return kit.prism(pts, at, (d0, d1), mat, bevel) if bevel else kit.prism(pts, at, (d0, d1), mat)

    def window(u0, u1, v0, v1, d=0.0, hopper=True):
        plate(u0 - 0.035, u1 + 0.035, v0 - 0.035, v1 + 0.035, d - 0.005, d + 0.014, p["gasket"], 0.10)
        # A dim saloon behind the glass: seat backs, and lamps along the ceiling.
        plate(u0, u1, v0, v1, d, d + 0.015, p["saloon"], 0.07)
        if hopper:
            plate(u0 + 0.06, u1 - 0.06, v1 - 0.10, v1 - 0.07, d, d + 0.0165, p["tubes"])
            seats = max(1, round((u1 - u0) / 0.62))
            for k in range(seats):
                q = u0 + (u1 - u0) * (k + 0.5) / seats
                plate(q - 0.20, q + 0.20, v0 + 0.004, v0 + 0.36, d, d + 0.0165, p["seat"], (0, 0, 0.09, 0.09))
                plate(q - 0.15, q + 0.15, v0 + 0.21, v0 + 0.33, d, d + 0.018, p["cloth"], 0.04)
        plate(u0, u1, v0, v1, d + 0.015, d + 0.021, p["tinted"], 0.07)
        if hopper:
            y = v0 + (v1 - v0) * 0.70
            plate(u0 + 0.01, u1 - 0.01, y - 0.014, y + 0.014, d, d + 0.026, p["shade"])
            plate((u0 + u1) / 2 - 0.05, (u0 + u1) / 2 + 0.05, y + 0.02, y + 0.045, d, d + 0.034, p["steel"])

    def flake(u, v, w, h, d, mat, jag=0.4, n=9):
        ring = []
        for k in range(n):
            t, q = math.tau * k / n, 1 - jag * rng.random()
            ring.append(at(u + math.cos(t) * q * w / 2, v + math.sin(t) * q * h / 2, d))
        obj = e.add("flake", ring, [tuple(range(n))], mat, 60)
        if obj.data.polygons and obj.data.polygons[0].normal.x * s < 0:
            obj.data.flip_normals()

    doors = [z0 + LONG * 0.30, z0 + LONG * 0.70]
    for d in doors:
        plate(d - 0.80, d + 0.80, -0.06, 2.10, -0.02, 0.006, p["gasket"], 0.05)
        for q in (-1, 1):
            u0, u1 = sorted((d + q * 0.012, d + q * 0.74))
            plate(u0, u1, -0.02, 2.04, 0.0, 0.026, p["navy"], 0.04, 0.008)
            m = (u0 + u1) / 2
            window(m - 0.23, m + 0.23, 0.78, 1.78, 0.026, False)
            for v in (0.22, 0.50):  # pressed ribs in the lower panel
                plate(m - 0.26, m + 0.26, v - 0.03, v + 0.03, 0.024, 0.034, p["navy"], 0.02, 0.004)
            e.tube([at(d + q * 0.10, 0.95, 0.03), at(d + q * 0.10, 0.95, 0.07), at(d + q * 0.10, 1.40, 0.07), at(d + q * 0.10, 1.40, 0.03)], 0.012, p["steel"], 8)
            e.tube([at(d + q * 0.88, 0.70, 0.0), at(d + q * 0.88, 0.72, 0.07), at(d + q * 0.88, 1.62, 0.07), at(d + q * 0.88, 1.64, 0.0)], 0.016, p["hazard"], 8)
        plate(d - 0.012, d + 0.012, -0.02, 2.04, 0.0, 0.030, p["gasket"])
        plate(d - 0.62 * turn - 0.05, d - 0.62 * turn + 0.05, 0.60, 0.70, 0.026, 0.040, p["steel"], 0.02)
        plate(d + 1.02, d + 1.12, 1.02, 1.20, 0.0, 0.022, p["gasket"], 0.02)
        e.rod(at(d + 1.07, 1.12, 0.02), at(d + 1.07, 1.12, 0.034), 0.030, p["green"], 14)
        plate(d - 0.84, d + 0.84, 2.13, 2.19, 0.0, 0.05, p["shade"], 0.0, 0.006)  # a rain strip
        # A folding step with a worn yellow edge.
        e.box(sorted_box(at(d - 0.78, -0.20, 0.0), at(d + 0.78, -0.14, 0.17))[0], sorted_box(at(d - 0.78, -0.20, 0.0), at(d + 0.78, -0.14, 0.17))[1], p["under"], 0.008, 1)
        lo, hi = sorted_box(at(d - 0.78, -0.145, 0.13), at(d + 0.78, -0.135, 0.172))
        e.box(lo, hi, p["hazard"], 0.0)
        for q in (-0.6, 0.6):
            e.beam(at(d + q, -0.17, 0.02), at(d + q, -0.42, -0.10), 0.03, 0.05, p["under"], bevel=0.004)
        for _ in range(9):  # paint knocked off round the opening
            u = d + rng.choice((-1, 1)) * rng.uniform(0.81, 0.90)
            flake(u, rng.uniform(-0.0, 1.9), rng.uniform(0.012, 0.045), rng.uniform(0.02, 0.10), 0.0085, rng.choice((p["primer"], p["rusty"], p["primer"])))
        for _ in range(8):
            flake(d + rng.uniform(-0.7, 0.7), rng.uniform(0.02, 0.45), rng.uniform(0.02, 0.12), rng.uniform(0.008, 0.03), 0.0365, p["primer"], 0.5)

    edges = [a] + [q for d in doors for q in (d - 0.95, d + 1.18)] + [b]
    for q0, q1 in zip(edges[::2], edges[1::2]):
        count = max(1, round((q1 - q0) / 1.62))
        for i in range(count):
            u0, u1 = q0 + (q1 - q0) * i / count + 0.14, q0 + (q1 - q0) * (i + 1) / count - 0.14
            window(u0, u1, 0.78, 1.66)
            for u in (u0 - 0.02, u1 + 0.02):  # rusty tears from the corners
                for _ in range(rng.choice((1, 2, 3))):
                    h = rng.uniform(0.10, 0.42)
                    flake(u + rng.uniform(-0.05, 0.05), 0.75 - h / 2, rng.uniform(0.010, 0.026), h, 0.0035, rng.choice((p["rusty"], p["soot"], p["soot"])), 0.25)
    # Panel seams, a sill moulding and rows of rivets.
    count = 12
    for i in range(1, count):
        u = a + (b - a) * i / count
        if min(abs(u - d) for d in doors) > 0.95:
            plate(u - 0.004, u + 0.004, -0.02, 0.72, -0.004, 0.0025, p["gasket"])
            for k in range(6):
                for q in (-0.03, 0.03):
                    e.ball(at(u + q, 0.05 + k * 0.125, 0.0), 0.007, p["shade"], (1, 1, 1), 6)
    marks = [a] + [q for d in doors for q in (d - 0.80, d + 0.80)] + [b]
    for q0, q1 in zip(marks[::2], marks[1::2]):
        plate(q0, q1, -0.035, -0.005, 0.0, 0.016, p["under"], 0.0, 0.004)
        plate(q0, q1, 0.412, 0.428, 0.0, 0.008, p["cream"])
    for _ in range(34):  # stone chips and scrapes along the bottom
        u = rng.uniform(a, b)
        if min(abs(u - d) for d in doors) > 0.95:
            flake(u, rng.choice((rng.uniform(0.0, 0.3), rng.uniform(0.0, 0.7))), rng.uniform(0.012, 0.07), rng.uniform(0.010, 0.035), 0.0032, rng.choice((p["primer"], p["rusty"])), 0.45)
    for _ in range(5):
        u, v = rng.uniform(a + 1, b - 1), rng.uniform(0.15, 0.62)
        if min(abs(u - d) for d in doors) > 1.6:
            flake(u, v, rng.uniform(0.5, 1.3), rng.uniform(0.006, 0.014), 0.0034, p["primer"], 0.6, 13)
    # Numbers, class marks and the line's name.
    place = lambda u0, v0: lambda u, v, d: at(u0 + turn * u, v0 + v, 0.003 + d)  # noqa: E731
    kit.lettering(f"82{c + 1}4", 0.20, place((doors[0] + doors[1]) / 2, 0.20), p["cream"], bold=0.004, depth=0.002)
    kit.lettering("EMBASSY LINE", 0.26, place((doors[0] + doors[1]) / 2, 1.90), p["decal"], bold=0.008, depth=0.002, spacing=1.06)
    for d in doors:
        kit.lettering("1" if c == 1 else "2", 0.30, place(d - turn * 1.12, 1.90), p["decal"], bold=0.012, depth=0.002)
    if nose:  # the driver's door and its window, with steps below
        tip = z1 if nose > 0 else z0
        u0, u1 = sorted((tip - nose * 2.20, tip - nose * 1.62))
        for q in (u0, u1):
            plate(q - 0.006, q + 0.006, -0.02, 1.95, -0.004, 0.003, p["gasket"])
        window(u0 + 0.10, u1 - 0.08, 1.12, 1.70, 0.0, False)
        for q in (u0 - 0.05, u1 + 0.03):
            e.tube([at(q, 0.45, -0.01), at(q, 0.47, 0.06), at(q, 1.45, 0.06), at(q, 1.47, -0.01)], 0.014, p["steel"], 8)
        for v in (-0.48, -0.78):
            lo, hi = sorted_box(at(u0 + 0.05, v, -0.12), at(u1 - 0.05, v + 0.03, 0.02))
            e.box(lo, hi, p["under"], 0.004, 1)


def sorted_box(a, b):
    return tuple(min(x, y) for x, y in zip(a, b)), tuple(max(x, y) for x, y in zip(a, b))


def front(e, p, kit, tip, nose, track, low, rake, wear, paint, curve, crown):
    """The driver's end: a rounded face, a wrapped windscreen, lamps and coupler."""
    upper = [(HALF, WAIST)] + list(curve) + list(crown)

    def crest(x, d):
        """The height of the raked body over `x`, `d` behind the tip."""
        pts = [rake(a, b, d) for a, b in upper]
        for (x1, y1), (x2, y2) in zip(pts, pts[1:]):
            if x2 <= abs(x) <= x1 and x1 > x2:
                return y1 + (y2 - y1) * (x1 - abs(x)) / (x1 - x2)
        return pts[-1][1] if abs(x) < 0.01 else pts[0][1]

    swell = lambda x, y: 0.16 * (1 - (x / 1.02) ** 2) * max(0.0, 1 - ((y - 0.55) / 1.25) ** 4)  # noqa: E731
    levels = [(-0.34, 0xDEAD, -0.02), (-0.02, NAVY, 0.42), (0.42, YELLOW, 0.98), (0.98, NAVY, 1.06), (1.06, YELLOW, None)]
    for v0, tone, v1 in levels:
        n, k = 26, 8
        verts, faces = [], []
        for j in range(k + 1):
            for i in range(n + 1):
                u = 2 * i / n - 1
                if v1 is None:
                    wide = rake(HALF, 0, 0)[0]
                    x = u * wide
                    y = v0 + (crest(x, 0.0) - v0) * j / k
                else:
                    y = v0 + (v1 - v0) * j / k
                    x = u * rake(HALF - (0.12 * (-0.02 - y) / 0.32 if y < -0.02 else 0), y, 0)[0]
                verts.append((track + x, low + y, tip + nose * swell(x, y)))
        for j in range(k):
            for i in range(n):
                q = j * (n + 1) + i
                faces.append((q, q + 1, q + n + 2, q + n + 1))
        obj = e.add("face", verts, faces, p["body"], 50)
        if sum(f.normal.z * f.area for f in obj.data.polygons) * nose < 0:
            obj.data.flip_normals()
        paint(obj, wear(SKIRT if tone == 0xDEAD else tone, 11 + nose))

    def screen(x0, x1, d0, d1, lift, mat):
        n, k = 18, 8
        verts = []
        for j in range(k + 1):
            d = d0 + (d1 - d0) * j / k
            for i in range(n + 1):
                x = x0 + (x1 - x0) * i / n
                verts.append((track + x, low + crest(x, d) + lift, tip - nose * d + nose * lift * 0.6))
        obj = e.add("screen", verts, [(j * (n + 1) + i, j * (n + 1) + i + 1, (j + 1) * (n + 1) + i + 1, (j + 1) * (n + 1) + i) for j in range(k) for i in range(n)], mat, 60)
        if sum(f.normal.y * f.area for f in obj.data.polygons) < 0:
            obj.data.flip_normals()

    screen(-0.98, 0.98, 0.05, 0.76, 0.010, p["gasket"])
    for s in (-1, 1):
        screen(min(s * 0.03, s * 0.93), max(s * 0.03, s * 0.93), 0.09, 0.70, 0.020, p["pane"])
        pivot = (s * 0.30, 0.075)
        blade = [(track + x, low + crest(x, d) + 0.05, tip - nose * d + nose * 0.02) for x, d in ((pivot[0], pivot[1]), (s * 0.44, 0.22), (s * 0.56, 0.36))]
        e.tube(blade, 0.010, p["iron"], 6)
        e.tube([(track + x, low + crest(x, d) + 0.034, tip - nose * d + nose * 0.01) for x, d in ((s * 0.38, 0.40), (s * 0.56, 0.36), (s * 0.74, 0.30))], 0.009, p["hose"], 6)
    z = lambda x, y, d=0.0: tip + nose * (swell(x, y) + d)  # noqa: E731
    for s in (-1, 1):  # lamps: a big one, a red one beside it, in one housing
        x, y = s * 0.70, 0.68
        pts = kit.rounded(x - 0.24, y - 0.15, x + 0.24, y + 0.15, 0.13, 6)
        kit.prism(pts, lambda u, v, d: (track + u, low + v, tip + nose * (swell(0.70, 0.68) - 0.05 + d)), (0.0, 0.075), p["gasket"])
        for dx, r, glass in ((0.06, 0.105, "lens"), (-0.13, 0.060, "ruby")):
            q = x + s * dx
            base = tip + nose * (swell(0.70, 0.68) + 0.02)
            e.lathe([(r, 0.0), (r + 0.016, 0.004), (r + 0.016, 0.022), (r - 0.004, 0.026)], (track + q, low + y, base), (0, 0, nose), p["chrome"], 28)
            e.lathe([(r, 0.010), (r * 0.6, 0.022), (0.0, 0.028)], (track + q, low + y, base), (0, 0, nose), p[glass], 24)
        lit = x + s * (0.06 if nose > 0 else -0.13)
        e.glow("sphere", (track + lit, low + y, tip + nose * (swell(0.70, 0.68) + 0.045)), (0.16, 0.16, 0.04) if nose > 0 else (0.09, 0.09, 0.03), (1.0, 0.93, 0.8) if nose > 0 else (1.0, 0.04, 0.02), 6.0 if nose > 0 else 3.0)
        e.tube([(track + s * 0.95, low + 0.25, z(0.95, 0.25)), (track + s * 0.95, low + 0.27, z(0.95, 0.25, 0.07)), (track + s * 0.95, low + 0.95, z(0.95, 0.9, 0.07)), (track + s * 0.95, low + 0.97, z(0.95, 0.9))], 0.014, p["steel"], 8)
        for k in range(2):  # brake and heating hoses
            q = s * (0.42 + k * 0.16)
            e.tube([(track + q, low - 0.25, z(q, -0.25)), (track + q, low - 0.27, z(q, -0.25, 0.14)), (track + q + s * 0.03, low - 0.52, z(q, -0.25, 0.17)), (track + q, low - 0.62, z(q, -0.25, 0.08))], 0.024, p["hose"], 10)
            e.rod((track + q, low - 0.25, z(q, -0.25, -0.02)), (track + q, low - 0.25, z(q, -0.25, 0.05)), 0.036, p["red"] if k else p["shade"], 12)
    # Anti-climb ribs, the coupler and the plough.
    for k in range(3):
        y = 0.04 + k * 0.075
        lo, hi = sorted_box((track - 0.52, low + y, tip), (track + 0.52, low + y + 0.032, z(0, 0.1, 0.045)))
        e.box(lo, hi, p["under"], 0.008, 1)
    e.rod((track, low - 0.20, tip - nose * 0.2), (track, low - 0.20, z(0, 0, 0.32)), 0.075, p["under"], 14)
    lo, hi = sorted_box((track - 0.19, low - 0.38, z(0, 0, 0.26)), (track + 0.19, low - 0.02, z(0, 0, 0.46)))
    e.box(lo, hi, p["steel"], 0.03, 2)
    e.lathe([(0.0, 0.0), (0.085, 0.0), (0.045, 0.10), (0.0, 0.11)], (track + 0.08, low - 0.20, z(0, 0, 0.45)), (0, 0, nose), p["rust"], 18)
    e.lathe([(0.10, 0.012), (0.07, 0.004), (0.0, 0.002)], (track - 0.09, low - 0.20, z(0, 0, 0.46)), (0, 0, nose), p["under"], 18)
    lo, hi = sorted_box((track - 0.16, low - 0.50, z(0, 0, 0.28)), (track + 0.16, low - 0.40, z(0, 0, 0.42)))
    e.box(lo, hi, p["under"], 0.012, 1)
    pts = [(-1.02, -0.36), (1.02, -0.36), (0.92, -0.70), (-0.92, -0.70)]
    verts = [(track + x, low + y, tip + nose * (0.02 + 0.10 * (1 - abs(x)) - q)) for q in (0.0, 0.03) for x, y in pts]
    e.add("plough", verts, [(0, 1, 2, 3), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)], p["under"], 20)
    # The destination in its lit box, and the number beneath the screen.
    reads = nose
    kit.lettering("8214", 0.13, lambda u, v, d: (track + reads * u, low + 0.80 + v, tip + nose * (0.160 + d)), p["decal"], bold=0.003, depth=0.003)
    d0 = 0.86
    y = low + crest(0, d0) + 0.03
    lo, hi = sorted_box((track - 0.62, y - 0.10, tip - nose * (d0 + 0.42)), (track + 0.62, y + 0.17, tip - nose * d0))
    e.box(lo, hi, p["roof"], 0.03, 2)
    e.glow("box", (track, y + 0.045, tip - nose * (d0 - 0.006)), (1.08, 0.17, 0.012), (1.0, 0.55, 0.1), 2.0)
    kit.lettering("NOT IN SERVICE", 0.105, lambda u, v, d: (track + reads * u, y + 0.045 + v, tip - nose * (d0 - 0.014 - d)), p["gasket"], bold=0.004, depth=0.002, fit=1.0)
    for s in (-1, 1):
        e.lathe([(0.02, 0.0), (0.03, 0.10), (0.06, 0.18)], (track + s * 0.78, low + crest(0.78, 1.0) + 0.07, tip - nose * 1.02), (0, 0, nose), p["steel"], 14)


def roof(e, p, z0, z1, a, b, track, low, c):
    """Ribs, coolers with their fans, vents, cables and on the middle car the pantograph."""
    high = low + TALL
    for x in (-0.55, -0.33, -0.11, 0.11, 0.33, 0.55):
        e.box((track + x - 0.012, high - 0.05, a + 0.2), (track + x + 0.012, high + 0.018, b - 0.2), p["roof"], 0.0)
    for s in (-1, 1):
        e.tube([(track + s * 1.17, high - 0.40, a), (track + s * 1.17, high - 0.40, b)], 0.022, p["shade"], 6)
    spots = (0.22, 0.78) if c == 1 else (0.27, 0.72)
    for t in spots:
        q = z0 + LONG * t
        e.box((track - 0.68, high - 0.03, q - 1.15), (track + 0.68, high + 0.25, q + 1.15), p["roof"], 0.07, 3)
        for k in (-0.55, 0.55):
            e.lathe([(0.36, 0.0), (0.36, 0.035), (0.32, 0.035), (0.32, 0.0)], (track, high + 0.25, q + k), (0, 1, 0), p["under"], 28)
            e.lathe([(0.32, 0.004), (0.0, 0.004)], (track, high + 0.25, q + k), (0, 1, 0), p["gasket"], 24)
            for i in range(5):
                x = -0.24 + i * 0.12
                w = math.sqrt(0.33 ** 2 - x * x)
                e.rod((track + x, high + 0.275, q + k - w), (track + x, high + 0.275, q + k + w), 0.006, p["steel"], 5)
        for s in (-1, 1):
            for i in range(11):
                e.box((track + s * 0.68 - 0.012, high + 0.03, q - 0.95 + i * 0.18), (track + s * 0.68 + 0.012, high + 0.19, q - 0.85 + i * 0.18), p["under"], 0.0)
    for t in (0.42, 0.50, 0.58) if c != 1 else (0.08, 0.92):
        q = z0 + LONG * t
        e.box((track - 0.28, high - 0.02, q - 0.22), (track + 0.28, high + 0.11, q + 0.22), p["shade"], 0.03, 2)
    for x in (-0.80, 0.80):
        e.tube([(track + x, high - 0.075, a + 0.5), (track + x, high - 0.075, b - 0.5)], 0.020, p["hose"], 6)
        for i in range(9):
            q = a + 0.6 + (b - a - 1.2) * i / 8
            e.box((track + x - 0.04, high - 0.11, q - 0.02), (track + x + 0.04, high - 0.045, q + 0.02), p["steel"], 0.0)
    if c != 1:
        return
    q, top = (z0 + z1) / 2, e.RAIL + 5.42
    for sx in (-1, 1):  # its base frame on insulators
        e.box((track + sx * 0.55 - 0.03, high + 0.17, q - 1.15), (track + sx * 0.55 + 0.03, high + 0.23, q + 1.15), p["red"], 0.006, 1)
        for sz in (-1, 1):
            e.box((track - 0.55, high + 0.17, q + sz * 0.95 - 0.03), (track + 0.55, high + 0.23, q + sz * 0.95 + 0.03), p["red"], 0.006, 1)
            e.lathe([(0.05, 0.0)] + [(0.05 + 0.025 * (k % 2), 0.02 + k * 0.022) for k in range(7)] + [(0.0, 0.18)], (track + sx * 0.55, high - 0.01, q + sz * 0.95), (0, 1, 0), p["porcelain"], 14)
    e.rod((track - 0.45, high + 0.24, q - 0.9), (track + 0.45, high + 0.24, q - 0.9), 0.04, p["red"], 12)
    knee = (high + 0.80, q + 0.85)
    for s in (-1, 1):
        e.rod((track + s * 0.40, high + 0.24, q - 0.9), (track + s * 0.24, knee[0], knee[1]), 0.034, p["red"], 10)
        e.rod((track + s * 0.24, knee[0], knee[1]), (track + s * 0.40, top - 0.07, q - 0.1), 0.022, p["red"], 8)
    e.rod((track, high + 0.20, q - 0.55), (track, knee[0] - 0.05, knee[1] + 0.06), 0.016, p["steel"], 8)
    e.rod((track - 0.30, knee[0], knee[1]), (track + 0.30, knee[0], knee[1]), 0.028, p["steel"], 10)
    for dz in (-0.22, 0.02):  # two carbon strips with horns
        e.tube([(track - 0.95, top - 0.26, q + dz), (track - 0.80, top - 0.09, q + dz), (track - 0.62, top - 0.02, q + dz), (track + 0.62, top - 0.02, q + dz), (track + 0.80, top - 0.09, q + dz), (track + 0.95, top - 0.26, q + dz)], 0.018, p["under"], 8)
        e.box((track - 0.60, top - 0.022, q + dz - 0.02), (track + 0.60, top + 0.0, q + dz + 0.02), p["copper"], 0.0)
    for s in (-1, 1):
        e.rod((track + s * 0.40, top - 0.07, q - 0.24), (track + s * 0.40, top - 0.07, q + 0.04), 0.016, p["steel"], 8)
    for t in (0.36, 0.64):  # a bank of braking resistors either side
        z = z0 + LONG * t
        e.box((track - 0.58, high - 0.02, z - 0.55), (track + 0.58, high + 0.20, z + 0.55), p["under"], 0.02, 1)
        for i in range(12):
            e.box((track - 0.56, high + 0.20, z - 0.50 + i * 0.088), (track + 0.56, high + 0.215, z - 0.47 + i * 0.088), p["rust"], 0.0)


def under(e, p, kit, z0, z1, track, low):
    """Two bogies and the gear between them."""
    rail = e.RAIL
    e.box((track - 1.10, low - 0.42, z0 + 0.4), (track + 1.10, low - 0.30, z1 - 0.4), p["under"], 0.0)
    for t in (0.16, 0.84):
        q = z0 + LONG * t
        for s in (-1, 1):
            x = track + s * 1.0
            # A cranked side frame, dropped between the axles.
            pts = [(-1.62, 0.50), (-1.62, 0.66), (-0.62, 0.70), (-0.42, 0.56), (0.42, 0.56), (0.62, 0.70), (1.62, 0.66), (1.62, 0.50), (0.80, 0.50), (0.45, 0.34), (-0.45, 0.34), (-0.80, 0.50)]
            kit.prism(pts, lambda u, v, d, x=x, s=s, q=q: (x + s * d, rail + v, q + u), (-0.07, 0.07), p["under"], 0.012)
            for w in (-1.12, 1.12):
                e.lathe([(0.0, -0.06), (0.44, -0.06), (0.47, -0.05), (0.47, -0.025), (0.43, -0.02), (0.425, 0.07), (0.36, 0.075), (0.34, 0.045), (0.14, 0.055), (0.12, 0.10), (0.0, 0.10)],
                        (track + s * 0.76, rail + 0.43, q + w), (s, 0, 0), p["rust"], 36)
                e.lathe([(0.4305, -0.018), (0.4305, 0.066)], (track + s * 0.76, rail + 0.43, q + w), (s, 0, 0), p["tread"], 36)
                e.box((x - 0.10, rail + 0.26, q + w - 0.17), (x + 0.10, rail + 0.60, q + w + 0.17), p["under"], 0.03, 2)
                e.lathe([(0.12, 0.0), (0.12, 0.05), (0.09, 0.07), (0.0, 0.07)], (x + s * 0.10, rail + 0.43, q + w), (s, 0, 0), p["shade"], 20)
                for b in range(4):
                    g = math.tau * b / 4 + 0.78
                    e.rod((x + s * 0.165, rail + 0.43 + math.sin(g) * 0.07, q + w + math.cos(g) * 0.07), (x + s * 0.182, rail + 0.43 + math.sin(g) * 0.07, q + w + math.cos(g) * 0.07), 0.012, p["steel"], 6)
                for d in (-0.27, 0.27):  # primary springs
                    coil = [(x + s * 0.03 + math.cos(k * 0.9) * 0.055, rail + 0.40 + k * 0.0068, q + w + d + math.sin(k * 0.9) * 0.055) for k in range(32)]
                    e.tube(coil, 0.012, p["spring"], 6)
                    e.box((x - 0.05, rail + 0.36, q + w + d - 0.07), (x + 0.11, rail + 0.40, q + w + d + 0.07), p["under"], 0.004, 1)
                e.box((x - 0.13, rail + 0.30, q + w * 0.56 - 0.05), (x - 0.02, rail + 0.56, q + w * 0.56 + 0.05), p["rust"], 0.01, 1)  # a brake block
            e.lathe([(0.20, 0.0), (0.24, 0.05), (0.24, 0.13), (0.19, 0.19), (0.0, 0.19)], (x - s * 0.10, rail + 0.55, q), (0, 1, 0), p["hose"], 24)
            e.rod((x + s * 0.10, rail + 0.45, q - 0.38), (x + s * 0.10, rail + 0.72, q - 0.24), 0.032, p["shade"], 12)
            e.rod((x + s * 0.10, rail + 0.60, q + 0.95), (x + s * 0.10, rail + 0.62, q + 0.32), 0.028, p["shade"], 12)
            e.tube([(x + s * 0.06, rail + 0.70, q - 1.3), (x + s * 0.07, rail + 0.74, q - 0.6), (x + s * 0.07, rail + 0.62, q), (x + s * 0.07, rail + 0.74, q + 0.7), (x + s * 0.06, rail + 0.70, q + 1.3)], 0.012, p["hose"], 6)
        for w in (-1.12, 1.12):
            e.rod((track - 0.72, rail + 0.43, q + w), (track + 0.72, rail + 0.43, q + w), 0.075, p["rust"], 14)
        e.box((track - 0.95, rail + 0.42, q - 0.22), (track + 0.95, rail + 0.62, q + 0.22), p["under"], 0.02, 1)
    # Lockers, air tanks and a compressor hang from the floor.
    mid = (z0 + z1) / 2
    for s in (-1, 1):
        x = track + s * 0.80
        for u0, u1, kind in ((-2.9, -1.55, "locker"), (-1.4, 0.3, "tank"), (0.45, 1.75, "grille"), (1.9, 2.9, "locker")):
            u0, u1 = mid + u0 * s, mid + u1 * s
            u0, u1 = min(u0, u1), max(u0, u1)
            if kind == "tank":
                for k, y in enumerate((0.30, 0.30)):
                    a, b = u0 + k * 0.88, u0 + 0.80 + k * 0.88
                    e.lathe([(0.0, 0.0), (0.12, 0.02), (0.17, 0.08), (0.17, 0.72), (0.12, 0.78), (0.0, 0.80)], (x + s * 0.10, rail + y + 0.02, a), (0, 0, 1), p["shade"], 24)
                    for g in (0.18, 0.62):
                        e.lathe([(0.172, -0.02), (0.180, -0.02), (0.180, 0.02), (0.172, 0.02)], (x + s * 0.10, rail + y + 0.02, a + g), (0, 0, 1), p["steel"], 24)
                continue
            e.box((min(x - 0.25, x + 0.25), rail + 0.10, u0), (max(x - 0.25, x + 0.25), low - 0.36, u1), p["under"], 0.02, 1)
            face = x + s * 0.25
            if kind == "grille":
                for i in range(9):
                    lo, hi = sorted_box((face, rail + 0.14 + i * 0.027, u0 + 0.08), (face + s * 0.012, rail + 0.152 + i * 0.027, u1 - 0.08))
                    e.box(lo, hi, p["steel"], 0.0)
            else:
                for k in range(2):
                    c0 = u0 + (u1 - u0) * k / 2 + 0.03
                    lo, hi = sorted_box((face, rail + 0.13, c0), (face + s * 0.012, low - 0.40, c0 + (u1 - u0) / 2 - 0.06))
                    e.box(lo, hi, p["shade"], 0.004, 1)
                    e.box(*sorted_box((face + s * 0.010, rail + 0.24, c0 + 0.05), (face + s * 0.028, rail + 0.27, c0 + 0.13)), p["steel"], 0.0)
