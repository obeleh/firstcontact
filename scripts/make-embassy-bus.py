#!/usr/bin/env python3
"""Build the Main Street transit bus for the Embassy.

The bus was assembled from map boxes, spheres and cylinders: a flat beige
block, disc wheels and stripes stuck on its sides. This script writes an
original rigid model in its cream and green livery instead: a lofted body
with rounded corners and wheel arches, lathed tyres on steel rims, flush
glazing in rubber seals, folding doors, lamps, bumpers, mirrors, a roof
air-conditioning pod and a lit destination sign.

    python3 scripts/make-embassy-bus.py

Writes assets/embassy-bus.glb. Needs numpy. Run
scripts/upholster-vehicle-seats.py afterwards for the seats and glass. The
origin is on the ground at the centre of the footprint; +X is the front and
+Z the kerb side.
"""

import json
import math
import struct
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "embassy-bus.glb"

LENGTH, WIDTH, HEIGHT = 10.0, 2.44, 2.95
HALF_L, HALF_W = LENGTH / 2, WIDTH / 2
CLEAR = 0.3  # body underside above the road
AXLES = (3.05, -2.25)
WHEEL_R, TYRE_W = 0.5, 0.3
ARCH_R = 0.56
WINDOW = (1.34, 2.42)
BAND = (1.1, 1.26)
PIN = (1.285, 1.31)
SKIRT = 0.5
# Kerb-side doorways (x0, x1): the front one clears the front wheel arch.
DOORS = ((3.66, 4.72), (-0.95, 0.25))
DOOR_TOP = WINDOW[1] + 0.06
STEP = 0.95  # inner edge of the entrance step, as far in as the cab lining

CREAM = (0.83, 0.80, 0.72)
GREEN = (0.32, 0.40, 0.34)
DEEP = (0.21, 0.30, 0.33)
GOLD = (0.80, 0.69, 0.47)
CHARCOAL = (0.13, 0.14, 0.15)
# Wheel wells are near black, as on a working bus, so the body's shadow
# across them shows no edge.
WELL = (0.045, 0.045, 0.05)
# The rear window is opaque smoked glass, kept under 0.35 metallic so the
# client does not give it the brushed kit finish (src/surfaces.rs). The
# windscreen, driver's window, doors and saloon windows are clear, onto the
# cab and a lined interior.
GLASS_TINT = (0.15, 0.19, 0.21)
CLEAR_TINT = (0.55, 0.62, 0.64)
# The saloon: window band cut out of the shell between these ends.
SALOON = (-4.62, 3.27)
# Windscreen opening in the front cap: half-width and sill/head heights.
SCREEN_HW = 0.88
SCREEN = (1.04, 2.38)
CAB = 0.95
FLOOR = 0.62
CEILING = 2.74  # below where the roof rolls in far enough to cut the lining
MOQUETTE = (0.16, 0.27, 0.36)
LINING = (0.72, 0.71, 0.66)
POLE = (0.86, 0.64, 0.1)


def linear(c):
    c = np.asarray(c, dtype=np.float64)
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


MATERIALS = [
    ("Cream and green enamel", 0.12, 0.36, None, False),
    ("Tinted bus glass", 0.3, 0.03, None, False),
    ("Rubber seals and black trim", 0.0, 0.72, None, False),
    ("Bright steel", 0.85, 0.3, None, False),
    ("Tyre rubber", 0.0, 0.88, None, False),
    ("Headlamp lens", 0.1, 0.12, (0.11, 0.1, 0.08), False),
    ("Tail lamp lens", 0.1, 0.2, (0.09, 0.004, 0.002), False),
    ("Destination blind", 0.0, 0.4, (0.32, 0.2, 0.04), False),
    ("Chassis and wheel wells", 0.1, 0.8, None, False),
    ("Amber lamp lens", 0.1, 0.2, (0.15, 0.05, 0.004), False),
    ("Saloon window glass", 0.0, 0.04, None, 0.28),
    ("Seat moquette and lining", 0.0, 0.82, None, False),
    ("Mirror glass", 1.0, 0.02, None, False),
]
PAINT, GLASS, SEAL, STEEL, TYRE, HEAD, TAIL, SIGN, CHASSIS, AMBER, CLEAR_GLASS, FABRIC, MIRROR = range(13)


class Mesh:
    """Triangles per material, with per-vertex colour."""

    def __init__(self):
        self.parts = {}

    def add(self, material, positions, normals, colors, indices):
        p, n, c, i = self.parts.setdefault(material, ([], [], [], []))
        base = sum(len(x) for x in p)
        p.append(np.asarray(positions, np.float32))
        n.append(np.asarray(normals, np.float32))
        c.append(np.asarray(colors, np.float32))
        i.append(np.asarray(indices, np.uint32) + base)


def unit(v):
    v = np.asarray(v, dtype=np.float64)
    length = np.linalg.norm(v, axis=-1, keepdims=True)
    return v / np.where(length == 0, 1, length)


def grid_indices(rows, cols, closed_cols=False):
    out = []
    span = cols if closed_cols else cols - 1
    for r in range(rows - 1):
        for c in range(span):
            a = r * cols + c
            b = r * cols + (c + 1) % cols
            out += [a, b, a + cols, b, b + cols, a + cols]
    return out


def smooth_normals(positions, indices):
    normals = np.zeros_like(positions)
    tri = positions[np.asarray(indices).reshape(-1, 3)]
    face = np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0])
    for k in range(3):
        np.add.at(normals, np.asarray(indices).reshape(-1, 3)[:, k], face)
    return unit(normals)


def flat_color(color, n):
    return np.tile(np.append(linear(color), 1.0), (n, 1))


def rounded_box(mesh, material, center, size, radius, color, seg=6, rotation=None):
    """A box with every edge and corner rounded, smooth-shaded."""
    radius = min(radius, *(s / 2 for s in size))
    inner = np.array(size) / 2 - radius
    # Duplicate the equator rows so flat faces stay flat between rounded rims.
    lat = [(-math.pi / 2 + math.pi / 2 * k / seg) for k in range(seg + 1)]
    lat = lat + [-x for x in reversed(lat)]
    lon = [2 * math.pi * k / (4 * seg) for k in range(4 * seg)]
    # Split each quadrant boundary, where a vertex moves to the next corner, so
    # the flat faces run straight between two rims instead of twisting.
    lon = sorted(lon + [math.pi / 2 * q + 1e-4 * s for q in range(4) for s in (-1, 1)])
    positions, normals = [], []
    for r, phi in enumerate(lat):
        sign_y = -1 if r <= seg else 1
        for theta in lon:
            n = np.array([math.cos(phi) * math.cos(theta), math.sin(phi), math.cos(phi) * math.sin(theta)])
            sx = 1 if math.cos(theta) >= 0 else -1
            sz = 1 if math.sin(theta) >= 0 else -1
            corner = np.array([sx * inner[0], sign_y * inner[1], sz * inner[2]])
            positions.append(corner + radius * n)
            normals.append(n)
    positions = np.array(positions)
    normals = np.array(normals)
    if rotation is not None:
        positions = positions @ rotation.T
        normals = normals @ rotation.T
    positions += np.asarray(center)
    idx = grid_indices(len(lat), len(lon), closed_cols=True)
    # Winding: outward faces counter-clockwise.
    idx = np.asarray(idx).reshape(-1, 3)[:, ::-1]
    # Drop the slivers of no area where the split rows meet at a pole.
    tri = positions[idx]
    area = np.linalg.norm(np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0]), axis=1)
    idx = idx[area > 1e-12].ravel()
    colors = color(positions) if callable(color) else flat_color(color, len(positions))
    mesh.add(material, positions, normals, colors, idx)


def lathe(mesh, material, profile, center, axis_z_sign, color, seg=48):
    """Revolve (radius, offset) pairs around a Z-parallel axle at `center`."""
    profile = np.asarray(profile, dtype=np.float64)
    positions = []
    for r, dz in profile:
        for k in range(seg):
            a = 2 * math.pi * k / seg
            positions.append((center[0] + r * math.cos(a), center[1] + r * math.sin(a), center[2] + axis_z_sign * dz))
    positions = np.array(positions)
    idx = grid_indices(len(profile), seg, closed_cols=True)
    if axis_z_sign < 0:
        idx = np.asarray(idx).reshape(-1, 3)[:, ::-1].ravel()
    normals = smooth_normals(positions, idx)
    colors = color(positions) if callable(color) else flat_color(color, len(positions))
    mesh.add(material, positions, normals, colors, idx)


def quad(mesh, material, corners, normal, color):
    mesh.add(material, corners, [normal] * 4, flat_color(color, 4), [0, 1, 2, 0, 2, 3])


def side_panel(mesh, material, x0, x1, y0, y1, z, color, outward):
    """A flat rectangle on a body side, facing +Z or -Z."""
    if outward > 0:
        c = [(x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z)]
    else:
        c = [(x1, y0, z), (x0, y0, z), (x0, y1, z), (x1, y1, z)]
    quad(mesh, material, c, (0, 0, outward), color)


def end_panel(mesh, material, x, z0, z1, y0, y1, color, outward):
    if outward > 0:
        c = [(x, y0, z1), (x, y0, z0), (x, y1, z0), (x, y1, z1)]
    else:
        c = [(x, y0, z0), (x, y0, z1), (x, y1, z1), (x, y1, z0)]
    quad(mesh, material, c, (outward, 0, 0), color)


# ---------------------------------------------------------------- body shell


def arch_floor(x):
    floor = CLEAR
    for ax in AXLES:
        d = abs(x - ax)
        if d < ARCH_R:
            floor = max(floor, WHEEL_R + math.sqrt(ARCH_R**2 - d**2))
    return floor


def plan_inset(x):
    """How far the sides pull in at the rounded front and rear corners."""
    r = 0.22
    d = abs(x) - (HALF_L - r)
    return r - math.sqrt(max(r * r - d * d, 0)) if d > 0 else 0.0


def roof_drop(x):
    """The roof rolls over at the front dome and the rear."""
    r = 0.3
    d = abs(x) - (HALF_L - r)
    return r - math.sqrt(max(r * r - d * d, 0)) if d > 0 else 0.0


SIDE_Y = [SKIRT, BAND[0], BAND[1], PIN[0], PIN[1], WINDOW[0], WINDOW[1]]


def section(x):
    """Closed cross-section ring (y, z): bottom centre, kerb side, roof, far side."""
    floor = arch_floor(x)
    hw = HALF_W - plan_inset(x)
    top = HEIGHT - roof_drop(x)
    rb, rt = 0.05, 0.26
    lower, upper = floor + rb, top - rt
    # Fixed heights keep the livery edges crisp; over an arch they collapse
    # onto the raised floor in order.
    side = [min(max(y, lower + 1e-4 * (k + 1)), upper - 1e-4 * (8 - k)) for k, y in enumerate(SIDE_Y)]
    half = [(floor, (hw - rb) * t) for t in np.linspace(0, 1, 5)[:-1]]
    half += [(lower + rb * math.sin(a), hw - rb + rb * math.cos(a)) for a in np.linspace(-math.pi / 2, 0, 5)[:-1]]
    half += [(lower, hw)] + [(y, hw) for y in sorted(side)]
    half += [(upper + rt * math.sin(a), hw - rt + rt * math.cos(a)) for a in np.linspace(0, math.pi / 2, 9)]
    half += [(top, (hw - rt) * (1 - t)) for t in np.linspace(0, 1, 6)[1:]]
    far = [(y, -z) for y, z in reversed(half[1:-1])]
    return half + far


def body(mesh):
    xs = set(np.linspace(-HALF_L, HALF_L, 81).tolist())
    for ax in AXLES:
        xs |= set(np.linspace(ax - ARCH_R, ax + ARCH_R, 29).tolist())
        # Step straight down at the arch ends instead of ramping to the next ring.
        xs |= {ax - ARCH_R - 1e-3, ax + ARCH_R + 1e-3}
    for end in (-1, 1):
        xs |= set((end * (HALF_L - np.linspace(0, 0.32, 17))).tolist())
    xs |= set(SALOON)
    xs |= {x for door in DOORS for x in door}
    xs = sorted(xs)
    rings = [section(x) for x in xs]
    cols = len(rings[0])
    positions = np.array([(x, y, z) for x, ring in zip(xs, rings) for y, z in ring])
    idx = grid_indices(len(xs), cols, closed_cols=True)
    idx = np.asarray(idx).reshape(-1, 3)[:, ::-1]
    normals = smooth_normals(positions, idx.ravel())
    # Open the saloon's window band; pillars and glass fill it (glazing()).
    c = positions[idx].mean(1)
    band = (
        (c[:, 0] > SALOON[0]) & (c[:, 0] < SALOON[1])
        & (c[:, 1] > WINDOW[0]) & (c[:, 1] < WINDOW[1])
        & (np.abs(c[:, 2]) > HALF_W - 0.01)
    )
    # Open the doorways on the kerb side, from the skirt to the window head.
    for x0, x1 in DOORS:
        band |= (
            (c[:, 0] > x0) & (c[:, 0] < x1)
            & (c[:, 1] > SKIRT) & (c[:, 1] < WINDOW[1])
            & (c[:, 2] > HALF_W - 0.01)
        )
    idx = idx[~band].ravel()
    # Over each arch the underside is the arch's roof: dark like the well.
    def tone(x, y):
        floor = arch_floor(x)
        return WELL if floor > CLEAR + 1e-6 and y < floor + 0.025 else CREAM

    colors = np.array([np.append(linear(tone(x, y)), 1.0) for x, y, _ in positions])
    mesh.add(PAINT, positions, normals, colors, idx)
    # Flat rear cap, fanned from its centre.
    x = xs[0]
    ring = np.array([(x, y, z) for y, z in section(x)])
    positions = np.vstack([ring.mean(0), ring])
    tris = []
    for k in range(len(ring)):
        tris += [0, 1 + (k + 1) % len(ring), 1 + k]
    colors = flat_color(CREAM, len(positions))
    mesh.add(PAINT, positions, [(-1, 0, 0)] * len(positions), colors, tris)
    # The front cap is a ring round the windscreen opening: each rim point
    # joins its radial projection onto the opening's edge.
    x = xs[-1]
    ring = np.array([(y, z) for y, z in section(x)])
    hw = SCREEN_HW
    cy, cz = (SCREEN[0] + SCREEN[1]) / 2, 0.0
    inner = []
    for y, z in ring:
        dy, dz = y - cy, z - cz
        t = min(
            (SCREEN[1] - cy) / dy if dy > 0 else (SCREEN[0] - cy) / dy if dy < 0 else np.inf,
            hw / abs(dz) if dz else np.inf,
        )
        inner.append((cy + dy * t, cz + dz * t))
    n = len(ring)
    positions = [(x, y, z) for y, z in ring] + [(x, y, z) for y, z in inner]
    tris = []
    for k in range(n):
        a, b = k, (k + 1) % n
        tris += [a, n + a, b, b, n + a, n + b]
    mesh.add(PAINT, positions, [(1, 0, 0)] * len(positions), flat_color(CREAM, len(positions)), tris)


def livery_panels(mesh):
    """Skirt, waist band and pinstripe, painted crisp over the flat sides."""
    flat = HALF_L - 0.22
    eps = 0.0025
    for side in (1, -1):
        z = side * (HALF_W + eps)
        cuts = sorted(DOORS) if side > 0 else []
        edges = [-flat] + [e for door in cuts for e in door] + [flat]
        for x0, x1 in zip(edges[::2], edges[1::2]):
            side_panel(mesh, PAINT, x0, x1, BAND[0], BAND[1], z, GREEN, side)
            side_panel(mesh, PAINT, x0, x1, PIN[0], PIN[1], z, GOLD, side)
        edges = [-flat] + [e for ax in sorted(AXLES) for e in (ax - ARCH_R, ax + ARCH_R)] + [flat]
        for x0, x1 in zip(edges[::2], edges[1::2]):
            side_panel(mesh, PAINT, x0, x1, CLEAR + 0.05, SKIRT, z, DEEP, side)
    # Round the back: the band carries across the rear panel.
    x = -HALF_L - eps
    hw = HALF_W - plan_inset(HALF_L) - 0.02
    end_panel(mesh, PAINT, x, -hw, hw, BAND[0], BAND[1], GREEN, -1)
    end_panel(mesh, PAINT, x, -hw, hw, PIN[0], PIN[1], GOLD, -1)
    end_panel(mesh, PAINT, x, -hw, hw, CLEAR + 0.05, SKIRT, DEEP, -1)


def wheel_wells(mesh):
    for ax in AXLES:
        # The well stays above the arch ends so no edge shows at hub height.
        # Inboard of the tyres below their tops, full width above them, so no
        # face of the well cuts through a wheel.
        inner = 2 * (HALF_W - 0.2 - TYRE_W / 2 - 0.02)
        rounded_box(mesh, CHASSIS, (ax, 0.9, 0), (2 * ARCH_R - 0.04, 0.6, inner), 0.06, WELL)
        top = WHEEL_R * 2 + 0.03
        rounded_box(mesh, CHASSIS, (ax, (top + 1.2) / 2, 0), (2 * ARCH_R - 0.04, 1.2 - top, WIDTH - 0.36), 0.04, WELL)
        # End walls close the body cavity behind each end of the arch.
        for end in (-1, 1):
            rounded_box(mesh, CHASSIS, (ax + end * (ARCH_R - 0.012), 0.92, 0), (0.02, 0.6, WIDTH - 0.06), 0.008, WELL, seg=2)
    # Inboard of the tyres, so its top never shows through the arches.
    rounded_box(mesh, CHASSIS, (0.4, 0.42, 0), (LENGTH - 1.2, 0.24, WIDTH - 0.9), 0.05, CHARCOAL)


# --------------------------------------------------------------- running gear


def wheel(mesh, ax, side):
    z = side * (HALF_W - 0.2)
    c = (ax, WHEEL_R, z)
    r, w = WHEEL_R, TYRE_W
    tyre = [
        (0.30, -w / 2 + 0.02),
        (0.42, -w / 2),
        (r - 0.05, -w / 2 + 0.005),
        (r - 0.012, -w / 2 + 0.03),
        (r, -w / 2 + 0.07),
        (r, w / 2 - 0.07),
        (r - 0.012, w / 2 - 0.03),
        (r - 0.05, w / 2 - 0.005),
        (0.42, w / 2),
        (0.30, w / 2 - 0.02),
    ]
    lathe(mesh, TYRE, tyre, c, side, (0.05, 0.05, 0.055), seg=56)
    rim = [
        (0.30, w / 2 - 0.02),
        (0.285, w / 2 - 0.035),
        (0.22, w / 2 - 0.06),
        (0.14, w / 2 - 0.05),
        (0.12, w / 2 - 0.02),
        (0.07, w / 2 - 0.015),
        (0.05, w / 2 + 0.03),
        (0.0, w / 2 + 0.032),
    ]
    lathe(mesh, STEEL, rim, c, side, (0.62, 0.63, 0.62), seg=56)
    for k in range(10):
        a = 2 * math.pi * k / 10
        nut = (ax + 0.095 * math.cos(a), WHEEL_R + 0.095 * math.sin(a), z + side * (w / 2 - 0.005))
        rounded_box(mesh, STEEL, nut, (0.026, 0.026, 0.03), 0.008, (0.55, 0.55, 0.53), seg=2)


# ------------------------------------------------------------------- glazing


def seal_frame(mesh, x0, x1, y0, y1, z, side):
    """A rubber seal round a clear pane, open in the middle."""
    w = 0.035
    # Each bar laps 1 cm over the pane, so no gap shows round the opening.
    lap = 0.01
    for a, b, c, d in ((x0 - w, x1 + w, y0 - w, y0 + lap), (x0 - w, x1 + w, y1 - lap, y1 + w),
                       (x0 - w, x0 + lap, y0, y1), (x1 - lap, x1 + w, y0, y1)):
        side_panel(mesh, SEAL, a, b, c, d, z, CHARCOAL, side)


def interior(mesh):
    """Floor, lining, ceiling, seats and grab poles seen through the glass."""
    # Ends stay clear of the rounded corners, where the shell pulls in.
    x0, x1 = SALOON[0] - 0.14, SALOON[1] + 0.25
    hw = HALF_W - 0.01
    # Floor and ceiling.
    # Over the arches the floor stops inboard of the tyres and the lining
    # starts above the wheel wells, so neither shows through an arch.
    arches = sorted((ax - ARCH_R, ax + ARCH_R) for ax in AXLES)
    spans, x = [], x0
    for a0, a1 in arches:
        spans.append((x, max(x, min(a0, x1)), False))
        spans.append((max(x, a0), min(a1, x1), True))
        x = min(a1, x1)
    spans.append((x, x1, False))
    spans = [(a, b, over) for a, b, over in spans if b > a]
    well = HALF_W - 0.2 - TYRE_W / 2 - 0.02
    cuts = sorted({e for door in DOORS for e in door if x0 < e < x1})
    pieces = []
    for a, b, over in spans:
        bounds = [a] + [e for e in cuts if a < e < b] + [b]
        pieces += [(p, q, over) for p, q in zip(bounds, bounds[1:])]
    for a, b, over in pieces:
        w = well if over else hw
        mid = (a + b) / 2
        kerb = STEP if any(d0 < mid < d1 for d0, d1 in DOORS) else w
        quad(mesh, SEAL, [(a, FLOOR, kerb), (b, FLOOR, kerb), (b, FLOOR, -w), (a, FLOOR, -w)], (0, 1, 0), (0.17, 0.17, 0.18))
    quad(mesh, FABRIC, [(x0, CEILING, -hw), (x1, CEILING, -hw), (x1, CEILING, hw), (x0, CEILING, hw)], (0, -1, 0), (0.86, 0.85, 0.8))
    for side in (1, -1):
        # Lining below and above the windows, facing in.
        for a, b, over in spans:
            side_panel(mesh, FABRIC, a, b, 1.2 if over else FLOOR, WINDOW[0], side * hw, LINING, -side)
        # From a little under the window head to a little over the ceiling,
        # so neither edge lines up with the opening or the ceiling.
        side_panel(mesh, FABRIC, x0, x1, WINDOW[1] - 0.015, CEILING + 0.01, side * hw, LINING, -side)
        # Lit strip along the ceiling edge.
        side_panel(mesh, SIGN, x0 + 0.2, x1 - 0.2, CEILING - 0.1, CEILING - 0.015, side * (hw - 0.25), (1.0, 0.95, 0.85), -side)
    for x, out in ((x0, 1), (x1, -1)):
        end_panel(mesh, FABRIC, x, -hw, hw, FLOOR, CEILING + 0.01, LINING, out)
    cab(mesh, x1)
    # Forward-facing double seats in pairs along both sides.
    rows = [x for x in np.arange(-4.25, 3.0, 0.78) if not -1.05 < x < 0.4]
    for side in (1, -1):
        zc = side * (hw - 0.07 - 0.42)
        for x in rows:
            # Over a wheel arch the seat stands on the lined arch housing,
            # clear of the arch, instead of on a pedestal.
            arch = any(abs(x - ax) < ARCH_R + 0.25 for ax in AXLES)
            lift = 0.16 if arch else 0.0
            rounded_box(mesh, FABRIC, (x, FLOOR + 0.42 + lift, zc), (0.46, 0.1, 0.82), 0.04, MOQUETTE, seg=3)
            rounded_box(mesh, FABRIC, (x - 0.21, FLOOR + 0.78 + lift, zc), (0.07, 0.66, 0.82), 0.03, MOQUETTE, seg=3)
            rounded_box(mesh, STEEL, (x - 0.2, FLOOR + 1.14 + lift, zc - side * 0.36), (0.04, 0.04, 0.12), 0.015, (0.7, 0.7, 0.68), seg=2)
            if arch:
                # A hair under the cushion, so the two stay separate pieces.
                top = FLOOR + 0.366 + lift
                rounded_box(mesh, FABRIC, (x, (FLOOR + top) / 2, zc), (0.5, top - FLOOR, 0.84), 0.02, LINING, seg=2)
            else:
                rounded_box(mesh, CHASSIS, (x, FLOOR + 0.18, zc), (0.06, 0.36, 0.5), 0.02, (0.2, 0.2, 0.2), seg=2)
    # Yellow grab poles at the aisle edge of every other row, and a rail.
    for x in rows[::2]:
        for side in (1, -1):
            rounded_box(mesh, PAINT, (x + 0.25, (FLOOR + CEILING) / 2, side * 0.32), (0.035, CEILING - FLOOR, 0.035), 0.017, POLE, seg=2)
    for side in (1, -1):
        rounded_box(mesh, STEEL, ((x0 + x1) / 2, CEILING - 0.2, side * 0.32), (x1 - x0 - 0.4, 0.03, 0.03), 0.014, (0.7, 0.7, 0.68), seg=2)


def cab(mesh, x0):
    """The driver's cab seen through the windscreen: lined box, dash, wheel, seat."""
    x1, hw, top = HALF_L - 0.005, CAB, SCREEN[1] + 0.06
    dark = (0.2, 0.2, 0.21)
    # Over the arches the floor stops inboard of the tyres and the lining
    # starts above the wheel wells, so neither shows through an arch.
    arches = sorted((ax - ARCH_R, ax + ARCH_R) for ax in AXLES)
    spans, x = [], x0
    for a0, a1 in arches:
        spans.append((x, max(x, min(a0, x1)), False))
        spans.append((max(x, a0), min(a1, x1), True))
        x = min(a1, x1)
    spans.append((x, x1, False))
    spans = [(a, b, over) for a, b, over in spans if b > a]
    well = HALF_W - 0.2 - TYRE_W / 2 - 0.02
    for a, b, over in spans:
        w = well if over else hw
        quad(mesh, SEAL, [(a, FLOOR, w), (b, FLOOR, w), (b, FLOOR, -w), (a, FLOOR, -w)], (0, 1, 0), (0.17, 0.17, 0.18))
    quad(mesh, FABRIC, [(x0, top, -hw), (x1, top, -hw), (x1, top, hw), (x0, top, hw)], (0, -1, 0), (0.86, 0.85, 0.8))
    side_panel(mesh, FABRIC, x0, x1, FLOOR, top, hw, LINING, -1)
    # The driver's side lining stops round the clear side window, so the
    # windscreen looks through the cab and out to the street.
    w0, w1, wa, wb = WINDOW[0] - 0.2, WINDOW[1], 3.4, 4.6
    for a, b, y0, y1 in ((x0, x1, FLOOR, w0), (x0, wa, w0, top), (wb, x1, w0, top), (wa, wb, w1, top)):
        if b > a and y1 > y0:
            side_panel(mesh, FABRIC, a, b, y0, y1, -hw, LINING, 1)
    # Partition behind the driver, facing the windscreen.
    end_panel(mesh, FABRIC, x0 + 0.001, -HALF_W + 0.01, HALF_W - 0.01, FLOOR, CEILING, LINING, 1)
    # Dash under the screen, with a darker cowl over the instruments.
    rounded_box(mesh, CHASSIS, (HALF_L - 0.28, 0.86, 0), (0.46, 0.5, 2 * hw - 0.02), 0.04, dark, seg=3)
    rounded_box(mesh, SEAL, (HALF_L - 0.5, 1.12, -0.5), (0.22, 0.08, 0.5), 0.03, CHARCOAL, seg=3)
    # Steering wheel tilted back towards the driver, on its column.
    zc, cy, cx, r, tube = -0.5, 1.22, HALF_L - 0.72, 0.21, 0.018
    # Rim low towards the driver, high towards the dash.
    tilt = math.radians(125)
    pos, nor, idx = [], [], []
    seg, ring = 40, 10
    for i in range(seg):
        a = 2 * math.pi * i / seg
        for j in range(ring):
            b = 2 * math.pi * j / ring
            centre = np.array([0.0, r * math.cos(a), r * math.sin(a)])
            n = np.array([math.sin(b), math.cos(b) * math.cos(a), math.cos(b) * math.sin(a)])
            pos.append(centre + tube * n)
            nor.append(n)
    for i in range(seg):
        for j in range(ring):
            a, b = i * ring + j, ((i + 1) % seg) * ring + j
            c, d = i * ring + (j + 1) % ring, ((i + 1) % seg) * ring + (j + 1) % ring
            idx += [a, b, d, a, d, c]
    rot = np.array([[math.cos(tilt), -math.sin(tilt), 0], [math.sin(tilt), math.cos(tilt), 0], [0, 0, 1]])
    pos = np.array(pos) @ rot.T + (cx, cy, zc)
    nor = np.array(nor) @ rot.T
    tri = np.asarray(idx).reshape(-1, 3)
    p0 = pos[tri[0]]
    if np.dot(np.cross(p0[1] - p0[0], p0[2] - p0[0]), nor[tri[0][0]]) < 0:
        tri = tri[:, ::-1]
    mesh.add(SEAL, pos, nor, flat_color(CHARCOAL, len(pos)), tri.ravel())
    d = np.array([math.cos(tilt), math.sin(tilt), 0.0])
    col_mid = np.array([cx, cy, zc]) - d * 0.24
    yaw_rot = np.array([[d[0], -d[1], 0], [d[1], d[0], 0], [0, 0, 1]])
    rounded_box(mesh, SEAL, col_mid, (0.44, 0.06, 0.06), 0.025, CHARCOAL, seg=3, rotation=yaw_rot)
    # Driver's seat on its pedestal.
    sx = HALF_L - 1.1
    rounded_box(mesh, FABRIC, (sx, FLOOR + 0.48, zc), (0.5, 0.11, 0.5), 0.045, MOQUETTE, seg=3)
    rounded_box(mesh, FABRIC, (sx - 0.24, FLOOR + 0.9, zc), (0.1, 0.75, 0.5), 0.04, MOQUETTE, seg=3)
    rounded_box(mesh, CHASSIS, (sx, FLOOR + 0.21, zc), (0.12, 0.42, 0.12), 0.03, dark, seg=2)
    # Ticket machine on a post at the dash's door side, its face to the door:
    # a display, a keypad and the ticket slot.
    mx, my, face = HALF_L - 0.75, 1.24, 0.55 + 0.12
    rounded_box(mesh, CHASSIS, (mx, my, 0.55), (0.22, 0.26, 0.24), 0.03, (0.3, 0.32, 0.34), seg=2)
    rounded_box(mesh, CHASSIS, (mx, (FLOOR + my - 0.13) / 2, 0.55), (0.05, my - 0.13 - FLOOR, 0.05), 0.02, dark, seg=2)
    rounded_box(mesh, SIGN, (mx, my + 0.06, face + 0.004), (0.15, 0.07, 0.01), 0.003, (0.35, 0.75, 0.55), seg=2)
    for r in range(2):
        for c in range(4):
            rounded_box(mesh, CHASSIS, (mx - 0.06 + 0.04 * c, my - 0.02 - 0.035 * r, face + 0.006), (0.028, 0.022, 0.012), 0.004, (0.75, 0.74, 0.7), seg=2)
    rounded_box(mesh, SEAL, (mx, my - 0.105, face + 0.003), (0.12, 0.012, 0.01), 0.003, (0.03, 0.03, 0.03), seg=2)


def glazing(mesh):
    eps = 0.004
    y0, y1 = WINDOW
    # Saloon windows: equal bays between the doors, with rubber seals.
    bays = [(-4.55, -3.3), (-3.18, -1.93), (-1.81, -0.95), (0.25, 1.1), (1.22, 2.07), (2.19, 3.2)]
    for side in (1, -1):
        z = side * (HALF_W + eps)
        for x0, x1 in bays:
            if side < 0 and (x0, x1) == (0.25, 1.1):
                x0 = -0.95 + 0.12
            seal_frame(mesh, x0, x1, y0, y1, z, side)
            side_panel(mesh, CLEAR_GLASS, x0, x1, y0, y1, z + side * 0.002, CLEAR_TINT, side)
        # The far side has no rear door: its middle window runs on.
        glazed = [(-0.95 + 0.12, x1) if side < 0 and x0 == 0.25 else (x0, x1) for x0, x1 in bays]
        # Body-coloured pillars between the bays, inside and out.
        edges = [SALOON[0]] + [e for b in sorted(glazed) for e in b] + [SALOON[1]]
        for a, b in zip(edges[::2], edges[1::2]):
            if side > 0 and any(d0 <= a and b <= d1 for d0, d1 in DOORS):
                continue
            if b > a:
                side_panel(mesh, PAINT, a, b, y0, y1, side * HALF_W, CREAM, side)
                side_panel(mesh, FABRIC, a, b, y0, y1, side * (HALF_W - 0.01), LINING, -side)
        if side < 0:
            # Driver's side window.
            side_panel(mesh, SEAL, 3.4, 4.6, y0 - 0.2 - 0.035, y1 + 0.035, z, CHARCOAL, side)
            side_panel(mesh, CLEAR_GLASS, 3.435, 4.565, y0 - 0.2, y1, z + side * 0.002, CLEAR_TINT, side)
    # Windscreen in two clear panes onto the cab, destination blind above.
    x = HALF_L + eps
    hw, (s0, s1) = SCREEN_HW, SCREEN
    for z0, z1, y0, y1 in ((-hw - 0.04, hw + 0.04, s1, 2.62), (-hw - 0.04, hw + 0.04, s0 - 0.04, s0),
                           (-hw - 0.04, -hw, s0, s1), (hw, hw + 0.04, s0, s1), (-0.03, 0.03, s0, s1)):
        end_panel(mesh, SEAL, x, z0, z1, y0, y1, CHARCOAL, 1)
    end_panel(mesh, CLEAR_GLASS, x, -hw, -0.03, s0, s1, CLEAR_TINT, 1)
    end_panel(mesh, CLEAR_GLASS, x, 0.03, hw, s0, s1, CLEAR_TINT, 1)
    end_panel(mesh, SIGN, x + 0.002, -hw + 0.08, hw - 0.08, 2.42, 2.58, (0.95, 0.72, 0.22), 1)
    destination(mesh, x + 0.004, 2.5, 0.0, 1)
    # Rear window.
    x = -HALF_L - eps
    end_panel(mesh, SEAL, x, -0.9, 0.9, 1.75, 2.45, CHARCOAL, -1)
    end_panel(mesh, GLASS, x - 0.002, -0.86, 0.86, 1.79, 2.41, GLASS_TINT, -1)
    # Side destination blind by the front door.
    z = HALF_W + eps
    # Clear of the window seal below it.
    side_panel(mesh, SEAL, 2.25, 3.15, 2.5, 2.7, z, CHARCOAL, 1)
    side_panel(mesh, SIGN, 2.28, 3.12, 2.53, 2.67, z + 0.002, (0.95, 0.72, 0.22), 1)
    destination(mesh, z + 0.004, 2.6, 2.7, 1, side=True)


def destination(mesh, x, y, z, outward, side=False, text="7 EMBASSY", font=None):
    """`text` ('7 EMBASSY' by default) in block strokes on a blind or plate.

    On the front blind `x` is the plane and `z` the text centre. With `side`,
    `x` is the z plane and `z` the text centre along the bus.
    """
    strokes = {
        "7": [((0, 1), (1, 1)), ((1, 1), (0.35, 0))],
        "E": [((0, 0), (0, 1)), ((0, 1), (0.9, 1)), ((0, 0.5), (0.7, 0.5)), ((0, 0), (0.9, 0))],
        "M": [((0, 0), (0, 1)), ((0, 1), (0.5, 0.4)), ((0.5, 0.4), (1, 1)), ((1, 1), (1, 0))],
        "B": [((0, 0), (0, 1)), ((0, 1), (0.8, 0.9)), ((0.8, 0.9), (0.8, 0.6)), ((0.8, 0.6), (0, 0.5)),
              ((0, 0.5), (0.9, 0.4)), ((0.9, 0.4), (0.9, 0.1)), ((0.9, 0.1), (0, 0))],
        "A": [((0, 0), (0.5, 1)), ((0.5, 1), (1, 0)), ((0.22, 0.42), (0.78, 0.42))],
        "S": [((1, 1), (0, 1)), ((0, 1), (0, 0.5)), ((0, 0.5), (1, 0.5)), ((1, 0.5), (1, 0)), ((1, 0), (0, 0))],
        "Y": [((0, 1), (0.5, 0.5)), ((1, 1), (0.5, 0.5)), ((0.5, 0.5), (0.5, 0))],
        " ": [],
    }
    h, w, gap, stroke = font or ((0.09, 0.06, 0.03, 0.012) if side else (0.1, 0.07, 0.035, 0.014))
    # Reading direction along the plane: the front reads towards -Z, the rear
    # and the kerb side towards +Z / +X.
    sign = 1 if side or outward < 0 else -1
    total = len(text) * (w + gap) - gap
    z0 = z - sign * total / 2
    for i, ch in enumerate(text):
        left = z0 + sign * i * (w + gap)
        for (u0, v0), (u1, v1) in strokes[ch]:
            a = np.array([left + sign * u0 * w, y - h / 2 + v0 * h])
            b = np.array([left + sign * u1 * w, y - h / 2 + v1 * h])
            d = b - a
            n = np.array([-d[1], d[0]])
            n = n / (np.linalg.norm(n) or 1) * stroke / 2
            ext = d / (np.linalg.norm(d) or 1) * stroke / 2
            a, b = a - ext, b + ext
            corners = [a + n, b + n, b - n, a - n]
            axis = 2 if side else 0
            pts = [(c[0], c[1], x) if side else (x, c[1], c[0]) for c in corners]
            tri = np.cross(np.subtract(pts[1], pts[0]), np.subtract(pts[2], pts[0]))
            if tri[axis] * outward < 0:
                pts = pts[::-1]
            normal = (0, 0, outward) if side else (outward, 0, 0)
            quad(mesh, SEAL, pts, normal, (0.03, 0.03, 0.03))


def doors(mesh):
    """Glazed folding doors over open doorways, with a step well behind."""
    z = HALF_W + 0.005
    frame = (0.08, 0.08, 0.08)
    kick, rail = (CLEAR + 0.08, SKIRT + 0.02), (CLEAR + 0.42, CLEAR + 0.5)
    for x0, x1 in DOORS:
        # A rubber-lipped frame stands proud of the bodywork round the opening.
        for fx in (x0 - 0.015, x1 + 0.015):
            rounded_box(mesh, SEAL, (fx, (CLEAR + 0.08 + DOOR_TOP) / 2, z + 0.012), (0.04, DOOR_TOP - CLEAR - 0.08, 0.03), 0.012, frame, seg=2)
        rounded_box(mesh, SEAL, ((x0 + x1) / 2, DOOR_TOP + 0.015, z + 0.012), (x1 - x0 + 0.07, 0.04, 0.03), 0.012, frame, seg=2)
        # Leaves: a solid kick panel, a mid rail and a head rail, with stiles
        # at the edges and the meeting line; everything else is glass.
        mid = (x0 + x1) / 2
        # The head rail laps a little below the doorway head, over the join.
        for y0, y1 in (kick, rail, (WINDOW[1] - 0.01, DOOR_TOP)):
            side_panel(mesh, SEAL, x0, x1, y0, y1, z, CHARCOAL, 1)
        for y0, y1 in ((kick[1], rail[0]), (rail[1], WINDOW[1])):
            for a, b in ((x0, x0 + 0.05), (mid - 0.02, mid + 0.02), (x1 - 0.05, x1)):
                side_panel(mesh, SEAL, a, b, y0, y1, z, CHARCOAL, 1)
        for a, b in ((x0 + 0.05, mid - 0.02), (mid + 0.02, x1 - 0.05)):
            for y0, y1 in ((kick[1], rail[0]), (rail[1], WINDOW[1])):
                side_panel(mesh, CLEAR_GLASS, a, b, y0, y1, z + 0.002, CLEAR_TINT, 1)
            rounded_box(mesh, STEEL, ((a + b) / 2, 1.2, z + 0.02), (b - a - 0.1, 0.03, 0.03), 0.012, (0.7, 0.7, 0.68), seg=3)
        # Step well: a ribbed tread at the sill, a riser up to the floor,
        # cheeks at both ends and a lined head over the opening.
        tread = SKIRT
        quad(mesh, SEAL, [(x0, tread, HALF_W), (x1, tread, HALF_W), (x1, tread, STEP), (x0, tread, STEP)], (0, 1, 0), (0.12, 0.12, 0.13))
        quad(mesh, PAINT, [(x0, tread + 0.003, HALF_W - 0.005), (x1, tread + 0.003, HALF_W - 0.005), (x1, tread + 0.003, HALF_W - 0.045), (x0, tread + 0.003, HALF_W - 0.045)], (0, 1, 0), POLE)
        side_panel(mesh, STEEL, x0, x1, tread, FLOOR, STEP, (0.55, 0.56, 0.55), 1)
        quad(mesh, PAINT, [(x0, FLOOR + 0.003, STEP + 0.035), (x1, FLOOR + 0.003, STEP + 0.035), (x1, FLOOR + 0.003, STEP - 0.005), (x0, FLOOR + 0.003, STEP - 0.005)], (0, 1, 0), POLE)
        end_panel(mesh, FABRIC, x0, STEP, HALF_W, tread, FLOOR, LINING, 1)
        end_panel(mesh, FABRIC, x1, STEP, HALF_W, tread, FLOOR, LINING, -1)
        quad(mesh, FABRIC, [(x0, WINDOW[1], STEP), (x1, WINDOW[1], STEP), (x1, WINDOW[1], HALF_W), (x0, WINDOW[1], HALF_W)], (0, -1, 0), LINING)
        # A grab pole just inside each doorway.
        rounded_box(mesh, PAINT, (x0 + 0.08, (FLOOR + WINDOW[1]) / 2, STEP + 0.05), (0.035, WINDOW[1] - FLOOR, 0.035), 0.017, POLE, seg=2)


def lamps(mesh):
    front = HALF_L
    for side in (1, -1):
        z = side * 0.86
        rounded_box(mesh, SEAL, (front + 0.01, 0.66, z), (0.05, 0.24, 0.42), 0.04, CHARCOAL)
        for dz in (-0.1, 0.1):
            head_lamp(mesh, front + 0.035, 0.66, z + dz)
        rounded_box(mesh, AMBER, (front + 0.03, 0.85, side * 0.98), (0.04, 0.07, 0.16), 0.025, (1.0, 0.6, 0.1))
        # Rear clusters: stop, indicator, reverse.
        rear = -HALF_L - 0.01
        rounded_box(mesh, SEAL, (rear, 0.95, side * 1.0), (0.05, 0.62, 0.2), 0.03, CHARCOAL)
        rounded_box(mesh, TAIL, (rear - 0.02, 1.1, side * 1.0), (0.03, 0.22, 0.15), 0.03, (0.75, 0.06, 0.05))
        rounded_box(mesh, AMBER, (rear - 0.02, 0.86, side * 1.0), (0.03, 0.14, 0.15), 0.03, (1.0, 0.6, 0.1))
        rounded_box(mesh, HEAD, (rear - 0.02, 0.72, side * 1.0), (0.03, 0.08, 0.15), 0.025, (0.9, 0.9, 0.88))
        # Side marker lamps along the skirt.
        # Clear of the front door on the kerb side.
        for x in (-3.6, 0.9, 2.0 if side > 0 else 4.2):
            rounded_box(mesh, AMBER, (x, 0.62, side * (HALF_W + 0.006)), (0.12, 0.05, 0.02), 0.01, (1.0, 0.6, 0.1), seg=2)


def head_lamp(mesh, x, y, z):
    # Chrome bezel and a domed lens, facing +X.
    bezel = [(0.0, 0.0), (0.085, 0.0), (0.09, 0.012), (0.08, 0.02), (0.07, 0.022)]
    lens = [(0.07, 0.018), (0.055, 0.03), (0.03, 0.037), (0.0, 0.04)]
    for profile, material, color in ((bezel, STEEL, (0.75, 0.75, 0.72)), (lens, HEAD, (0.96, 0.94, 0.86))):
        positions = []
        seg = 32
        for r, dx in profile:
            for k in range(seg):
                a = 2 * math.pi * k / seg
                positions.append((x + dx, y + r * math.cos(a), z + r * math.sin(a)))
        positions = np.array(positions)
        idx = grid_indices(len(profile), seg, closed_cols=True)
        idx = np.asarray(idx).reshape(-1, 3)[:, ::-1].ravel()
        mesh.add(material, positions, smooth_normals(positions, idx), flat_color(color, len(positions)), idx)


def bumpers(mesh):
    for end in (1, -1):
        x = end * (HALF_L + 0.06)
        rounded_box(mesh, SEAL, (x, 0.42, 0), (0.16, 0.26, WIDTH - 0.06), 0.07, (0.09, 0.09, 0.1), seg=5)
        rounded_box(mesh, STEEL, (x + end * 0.075, 0.47, 0), (0.02, 0.04, WIDTH - 0.3), 0.01, (0.7, 0.7, 0.68), seg=2)
    # Number plates.
    rounded_box(mesh, PAINT, (HALF_L + 0.145, 0.38, 0), (0.012, 0.11, 0.52), 0.004, (0.92, 0.9, 0.82), seg=2)
    rounded_box(mesh, PAINT, (-HALF_L - 0.145, 0.38, 0), (0.012, 0.11, 0.52), 0.004, (0.92, 0.9, 0.82), seg=2)
    for end in (1, -1):
        destination(mesh, end * (HALF_L + 0.153), 0.38, 0.0, end, text="EMB 77", font=(0.07, 0.045, 0.022, 0.01))
    # Rear engine grille louvres.
    for k in range(6):
        y = 0.62 + 0.065 * k
        rounded_box(mesh, SEAL, (-HALF_L - 0.012, y, 0), (0.02, 0.03, 1.2), 0.01, (0.08, 0.08, 0.09), seg=2)


def mirrors(mesh):
    for side in (1, -1):
        z = side * (HALF_W + 0.2)
        # The arm leaves the front corner pillar outboard of the windscreen
        # and runs out and forward, clear of the screen and the doorway.
        arm = [(HALF_L - 0.04, 2.2, side * (SCREEN_HW + 0.14)), (HALF_L + 0.12, 2.12, z)]
        a, b = np.array(arm[0]), np.array(arm[1])
        mid, d = (a + b) / 2, b - a
        yaw = math.atan2(-d[2], d[0])
        rot = np.array([[math.cos(yaw), 0, math.sin(yaw)], [0, 1, 0], [-math.sin(yaw), 0, math.cos(yaw)]])
        rounded_box(mesh, SEAL, mid, (np.hypot(d[0], d[2]), 0.035, 0.035), 0.015, CHARCOAL, seg=3, rotation=rot)
        rounded_box(mesh, SEAL, (HALF_L + 0.15, 1.9, z), (0.07, 0.46, 0.24), 0.05, CHARCOAL, seg=4)
        rounded_box(mesh, MIRROR, (HALF_L + 0.112, 1.9, z), (0.01, 0.4, 0.19), 0.004, (0.15, 0.15, 0.16), seg=2)
        mirror_face(mesh, z)


def mirror_face(mesh, z):
    """The street a door mirror shows: road below, a band of buildings, then sky.

    Without screen-space reflections the polished face only picks up the
    even environment light and reads as a blank plate, so the view is laid
    on the glass as rows of colour, just proud of it."""
    x, half = HALF_L + 0.1055, 0.09
    stops = [(1.705, (0.1, 0.1, 0.1)), (1.82, (0.2, 0.2, 0.19)), (1.86, (0.5, 0.45, 0.4)),
             (1.95, (0.42, 0.4, 0.37)), (2.0, (0.5, 0.62, 0.8)), (2.095, (0.62, 0.74, 0.9))]
    positions, colors, idx = [], [], []
    for k, (y, color) in enumerate(stops):
        positions += [(x, y, z - half), (x, y, z + half)]
        colors += [np.append(linear(color), 1.0)] * 2
        if k:
            a = 2 * (k - 1)
            idx += [a, a + 1, a + 3, a, a + 3, a + 2]
    mesh.add(MIRROR, positions, [(-1, 0, 0)] * len(positions), colors, idx)


def roof(mesh):
    rounded_box(mesh, PAINT, (-1.2, HEIGHT + 0.12, 0), (2.6, 0.26, 1.7), 0.11, (0.8, 0.79, 0.74), seg=6)
    for k in range(5):
        rounded_box(mesh, SEAL, (-2.2 + 0.5 * k, HEIGHT + 0.255, 0), (0.32, 0.015, 1.2), 0.006, (0.2, 0.2, 0.21), seg=2)
    # Gutter rails along the roof edge.
    for side in (1, -1):
        rounded_box(mesh, STEEL, (0, HEIGHT - 0.1, side * (HALF_W - 0.02)), (LENGTH - 0.7, 0.02, 0.02), 0.009, (0.68, 0.68, 0.66), seg=2)
    # Wipers parked along the screen base.
    for z in (-0.55, 0.5):
        rot = np.array([[1, 0, 0], [0, math.cos(0.08), -math.sin(0.08)], [0, math.sin(0.08), math.cos(0.08)]])
        rounded_box(mesh, SEAL, (HALF_L + 0.03, 1.08, z), (0.02, 0.02, 0.8), 0.008, (0.04, 0.04, 0.04), seg=2, rotation=rot)


def write(mesh, path):
    doc = {
        "asset": {"version": "2.0", "generator": "First Contact scripts/make-embassy-bus.py"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"name": "Main Street bus", "mesh": 0}],
        "materials": [],
        "meshes": [{"name": "Bus", "primitives": []}],
        "accessors": [],
        "bufferViews": [],
    }
    for name, metallic, rough, emissive, alpha in MATERIALS:
        m = {
            "name": name,
            "pbrMetallicRoughness": {
                "baseColorFactor": [1, 1, 1, alpha or 1],
                "metallicFactor": metallic,
                "roughnessFactor": rough,
            },
        }
        if emissive:
            m["emissiveFactor"] = list(emissive)
        if alpha:
            m["alphaMode"] = "BLEND"
        doc["materials"].append(m)
    blob = bytearray()

    def push(array, target, comp, kind, normalized=False, bounds=False):
        while len(blob) % 4:
            blob.append(0)
        raw = np.ascontiguousarray(array).tobytes()
        doc["bufferViews"].append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(raw), "target": target})
        blob.extend(raw)
        acc = {"bufferView": len(doc["bufferViews"]) - 1, "componentType": comp, "count": len(array), "type": kind}
        if normalized:
            acc["normalized"] = True
        if bounds:
            acc["min"] = array.min(0).tolist()
            acc["max"] = array.max(0).tolist()
        doc["accessors"].append(acc)
        return len(doc["accessors"]) - 1

    tris = 0
    for material in sorted(mesh.parts):
        p, n, c, i = (np.concatenate(x) for x in mesh.parts[material])
        colors = (np.clip(c, 0, 1) * 65535).astype(np.uint16)
        prim = {
            "attributes": {
                "POSITION": push(p.astype(np.float32), 34962, 5126, "VEC3", bounds=True),
                "NORMAL": push(unit(n).astype(np.float32), 34962, 5126, "VEC3"),
                "COLOR_0": push(colors, 34962, 5123, "VEC4", normalized=True),
            },
            "indices": push(i.astype(np.uint32), 34963, 5125, "SCALAR"),
            "material": material,
        }
        doc["meshes"][0]["primitives"].append(prim)
        tris += len(i) // 3
    while len(blob) % 4:
        blob.append(0)
    doc["buffers"] = [{"byteLength": len(blob)}]
    text = json.dumps(doc, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    out = struct.pack("<III", 0x46546C67, 2, 28 + len(text) + len(blob))
    out += struct.pack("<II", len(text), 0x4E4F534A) + text
    out += struct.pack("<II", len(blob), 0x004E4942) + bytes(blob)
    path.write_bytes(out)
    return tris


def main():
    mesh = Mesh()
    body(mesh)
    livery_panels(mesh)
    wheel_wells(mesh)
    for ax in AXLES:
        for side in (1, -1):
            wheel(mesh, ax, side)
    interior(mesh)
    glazing(mesh)
    doors(mesh)
    lamps(mesh)
    bumpers(mesh)
    mirrors(mesh)
    roof(mesh)
    tris = write(mesh, OUT)
    print(f"wrote {OUT.relative_to(ROOT)}: {tris} triangles")


if __name__ == "__main__":
    main()
